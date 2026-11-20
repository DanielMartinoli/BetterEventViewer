//! Subscription Properties (and Create Subscription): name, destination log, the computers
//! and events to collect, and the delivery settings. Choosing the events closes this dialog
//! for the filter dialog (only one dialog can be open); the command then shows it again.
//! Also the Runtime Status dialog of a subscription.

use std::cell::Cell;
use std::rc::Rc;

use evtcore::subscriptions::{Active, Delivery, Kind, Source, Status, Subscription};
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{Button, CheckBox, ComboBox, ContentDialogResult, RadioButton, StackPanel, TextBlock, TextBox};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

use super::{Dialogs, checked, focus_select, set_checked, set_text, text_of};
use crate::rt::{self, Local};
use crate::xaml::{esc, find, load};

/// What the Properties dialog was closed with.
pub enum SubscriptionChoice {
    Save(Subscription),
    /// "Select Events…": the settings so far, to show again after the filter dialog.
    SelectEvents(Subscription),
}

/// The logs a query reads, for showing what a subscription collects.
pub fn query_logs(query: &str) -> String {
    let logs: Vec<String> = evtcore::filter::query_list_paths(query).into_iter().map(|(p, _)| p).collect();
    logs.join(", ")
}

fn active_text(a: Active) -> &'static str {
    tr!(match a {
        Active::Active => "subs.status.active",
        Active::Disabled => "subs.status.disabled",
        Active::Inactive => "subs.status.inactive",
        Active::Trying => "subs.status.trying",
        Active::Unknown => "subs.status.unknown",
    })
}

/// The status of a subscription as shown in its row: "Active", "Disabled"…
pub fn status_text(s: Option<&Status>, enabled: bool) -> &'static str {
    match s {
        _ if !enabled => tr!("subs.status.disabled"),
        Some(s) => active_text(s.active),
        None => tr!("subs.status.unknown"),
    }
}

impl Dialogs {
    /// The Properties of `s` (`new` for Create Subscription), with `logs` to choose the
    /// destination from and `error` (why saving failed) when there is one.
    pub async fn subscription(
        &self,
        owner: isize,
        s: &Subscription,
        new: bool,
        logs: &[String],
        error: Option<&str>,
    ) -> Option<SubscriptionChoice> {
        let mut log_items: Vec<String> = logs.to_vec();
        if !log_items.iter().any(|l| l.eq_ignore_ascii_case(&s.log)) {
            log_items.insert(0, s.log.clone());
        }
        let log_xaml: String = log_items.iter().map(|l| format!(r#"<ComboBoxItem Content="{}" />"#, esc(l))).collect();
        // "Custom" is a setting wecutil makes: offered only when the subscription has it.
        let delivery_keys: &[&str] = if s.delivery == Delivery::Custom {
            &["subs.delivery.normal", "subs.delivery.bandwidth", "subs.delivery.latency", "subs.delivery.custom"]
        } else {
            &["subs.delivery.normal", "subs.delivery.bandwidth", "subs.delivery.latency"]
        };
        // Advanced opens by itself when something in it is not the default.
        let advanced = s.delivery != Delivery::Normal || s.https || s.port.is_some() || s.user.is_some();
        let delivery_xaml: String =
            delivery_keys.iter().map(|k| format!(r#"<ComboBoxItem Content="{}" />"#, esc(crate::strings::t(k)))).collect();
        let events = if s.query.trim().is_empty() {
            tr!("subs.events.none").to_string()
        } else {
            tr!("subs.events.from", logs = query_logs(&s.query))
        };
        let panel: StackPanel = load(&format!(
            r#"<StackPanel {{NS}} Spacing="14" Width="480">
                <Grid x:Name="ErrorRow" ColumnSpacing="8" Visibility="Collapsed">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBlock Text="&#xE783;" Style="{{StaticResource Glyph}}" VerticalAlignment="Top" Margin="0,3,0,0" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" />
                    <TextBlock x:Name="Error" Grid.Column="1" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" TextWrapping="Wrap"
                               IsTextSelectionEnabled="True" AutomationProperties.LiveSetting="Assertive" />
                </Grid>
                <Grid ColumnSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBox x:Name="Name" Header="$(subs.name)" IsSpellCheckEnabled="False" AutomationProperties.IsRequiredForForm="True" />
                    <ComboBox x:Name="Log" Grid.Column="1" Header="$(subs.log)" HorizontalAlignment="Stretch">{log_xaml}</ComboBox>
                </Grid>
                <TextBox x:Name="Description" Header="$(subs.description)" PlaceholderText="$(filter.optional)" />
                <StackPanel Spacing="6">
                    <TextBlock Text="$(subs.type)" Style="{{StaticResource FieldLabel}}" />
                    <RadioButton x:Name="Collector" GroupName="Kind" AutomationProperties.Name="$(subs.type.collector.short)"
                                 AutomationProperties.HelpText="$(subs.type.collector)">
                        <StackPanel>
                            <TextBlock Text="$(subs.type.collector.short)" />
                            <TextBlock Text="$(subs.type.collector)" Style="{{StaticResource Hint}}" TextWrapping="Wrap" />
                        </StackPanel>
                    </RadioButton>
                    <StackPanel x:Name="CollectorPane" Spacing="6" Margin="28,0,0,0">
                        <Grid ColumnSpacing="8">
                            <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                            <TextBox x:Name="Computers" AcceptsReturn="True" TextWrapping="Wrap" MinHeight="64" MaxHeight="120" IsSpellCheckEnabled="False"
                                     PlaceholderText="$(subs.computers.placeholder)" AutomationProperties.Name="$(subs.computers)" />
                            <Button x:Name="AddComputer" Grid.Column="1" Content="$(subs.computers.add)" MinWidth="96" VerticalAlignment="Top"
                                    AutomationProperties.Name="$(subs.computers.add.name)" />
                        </Grid>
                        <TextBlock Style="{{StaticResource Hint}}" Text="$(subs.computers.hint)" />
                    </StackPanel>
                    <RadioButton x:Name="Source" GroupName="Kind" AutomationProperties.Name="$(subs.type.source.short)"
                                 AutomationProperties.HelpText="$(subs.type.source)">
                        <StackPanel>
                            <TextBlock Text="$(subs.type.source.short)" />
                            <TextBlock Text="$(subs.type.source)" Style="{{StaticResource Hint}}" TextWrapping="Wrap" />
                        </StackPanel>
                    </RadioButton>
                    <StackPanel x:Name="SourcePane" Spacing="6" Margin="28,0,0,0">
                        <!-- The header is an element so that it keeps the dialog's font and reading direction, not the code's. -->
                        <TextBox x:Name="Sddl" IsSpellCheckEnabled="False" FontFamily="Cascadia Mono, Consolas" FlowDirection="LeftToRight" AutomationProperties.Name="$(subs.sddl)">
                            <TextBox.Header>
                                <TextBlock Text="$(subs.sddl)" FontFamily="{{ThemeResource ContentControlThemeFontFamily}}" TextWrapping="Wrap" {{FLOW}} />
                            </TextBox.Header>
                        </TextBox>
                        <TextBlock Style="{{StaticResource Hint}}" Text="$(subs.sddl.hint)" />
                    </StackPanel>
                </StackPanel>
                <StackPanel Spacing="6">
                    <TextBlock Text="$(subs.events)" Style="{{StaticResource FieldLabel}}" />
                    <Grid ColumnSpacing="8">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                        <TextBlock x:Name="Events" Text="{events}" TextWrapping="Wrap" VerticalAlignment="Center" IsTextSelectionEnabled="True" />
                        <Button x:Name="SelectEvents" Grid.Column="1" Content="$(subs.events.select)" MinWidth="96" />
                    </Grid>
                    <CheckBox x:Name="Existing" Content="$(subs.existing)" />
                </StackPanel>
                <Expander Header="$(subs.advanced)" IsExpanded="{advanced}" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch">
                <Grid ColumnSpacing="12" RowSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                    <ComboBox x:Name="Delivery" Header="$(subs.delivery)" HorizontalAlignment="Stretch">{delivery_xaml}</ComboBox>
                    <Grid Grid.Column="1" ColumnSpacing="8">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                        <ComboBox x:Name="Protocol" Header="$(subs.protocol)" HorizontalAlignment="Stretch">
                            <ComboBoxItem Content="HTTP" /><ComboBoxItem Content="HTTPS" />
                        </ComboBox>
                        <TextBox x:Name="Port" Grid.Column="1" Header="$(subs.port)" PlaceholderText="$(subs.port.default)" IsSpellCheckEnabled="False" InputScope="Number" />
                    </Grid>
                    <StackPanel x:Name="AccountPane" Grid.Row="1" Grid.ColumnSpan="2" Spacing="6">
                        <TextBlock Text="$(subs.account)" />
                        <RadioButton x:Name="Machine" GroupName="Account" Content="$(subs.account.machine)" />
                        <RadioButton x:Name="SpecificUser" GroupName="Account" Content="$(subs.account.user)" />
                        <TextBox x:Name="User" Margin="28,0,0,0" PlaceholderText="CONTOSO\collector" IsSpellCheckEnabled="False"
                                 AutomationProperties.Name="$(subs.account.username)" AutomationProperties.HelpText="$(subs.account.hint)" />
                        <TextBlock Style="{{StaticResource Hint}}" Margin="28,0,0,0" Text="$(subs.account.hint)" />
                    </StackPanel>
                </Grid>
                </Expander>
            </StackPanel>"#,
            events = esc(&events),
            advanced = if advanced { "True" } else { "False" },
        ))
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let name: TextBox = find(&fe, "Name");
        let log: ComboBox = find(&fe, "Log");
        let description: TextBox = find(&fe, "Description");
        let collector: RadioButton = find(&fe, "Collector");
        let source: RadioButton = find(&fe, "Source");
        let collector_pane: FrameworkElement = find(&fe, "CollectorPane");
        let source_pane: FrameworkElement = find(&fe, "SourcePane");
        let account_pane: FrameworkElement = find(&fe, "AccountPane");
        let computers: TextBox = find(&fe, "Computers");
        let sddl: TextBox = find(&fe, "Sddl");
        let existing: CheckBox = find(&fe, "Existing");
        let delivery: ComboBox = find(&fe, "Delivery");
        let protocol: ComboBox = find(&fe, "Protocol");
        let port: TextBox = find(&fe, "Port");
        let machine: RadioButton = find(&fe, "Machine");
        let specific: RadioButton = find(&fe, "SpecificUser");
        let user: TextBox = find(&fe, "User");

        set_text(&name, &s.name);
        let _ = name.SetIsReadOnly(!new);
        set_text(&description, &s.description);
        let _ = log.SetSelectedIndex(log_items.iter().position(|l| l.eq_ignore_ascii_case(&s.log)).unwrap_or(0) as i32);
        set_checked(&collector, s.kind == Kind::CollectorInitiated);
        set_checked(&source, s.kind == Kind::SourceInitiated);
        // The type is chosen when the subscription is created.
        let _ = collector.SetIsEnabled(new);
        let _ = source.SetIsEnabled(new);
        set_text(&computers, &s.sources.iter().map(|s| s.address.as_str()).collect::<Vec<_>>().join("\r"));
        set_text(&sddl, &s.allowed_sources);
        set_checked(&existing, s.read_existing);
        let _ = delivery.SetSelectedIndex(match s.delivery {
            Delivery::Normal => 0,
            Delivery::MinimizeBandwidth => 1,
            Delivery::MinimizeLatency => 2,
            Delivery::Custom => 3,
        });
        let _ = protocol.SetSelectedIndex(s.https as i32);
        set_text(&port, &s.port.map(|p| p.to_string()).unwrap_or_default());
        set_checked(&machine, s.user.is_none());
        set_checked(&specific, s.user.is_some());
        set_text(&user, s.user.as_deref().unwrap_or(""));
        if let Some(e) = error {
            let _ = find::<TextBlock>(&fe, "Error").SetText(&HSTRING::from(e));
            let _ = find::<FrameworkElement>(&fe, "ErrorRow").SetVisibility(Visibility::Visible);
        }

        // The settings of the other type, and the user name of the computer account, are hidden.
        let update = {
            let (collector, collector_pane, source_pane, account_pane, specific, user) =
                (collector.clone(), collector_pane.clone(), source_pane.clone(), account_pane.clone(), specific.clone(), user.clone());
            Rc::new(move || {
                let v = |b: bool| if b { Visibility::Visible } else { Visibility::Collapsed };
                let c = checked(&collector);
                let _ = collector_pane.SetVisibility(v(c));
                let _ = source_pane.SetVisibility(v(!c));
                let _ = account_pane.SetVisibility(v(c));
                let _ = user.SetIsEnabled(checked(&specific));
            })
        };
        update();
        for r in [&collector, &source, &machine, &specific] {
            let u = Local::new(update.clone());
            rt::keep(r.Checked(move |_, _| {
                (u.get())();
                Ok(())
            }));
        }
        {
            let c = Local::new(computers.clone());
            let b: Button = find(&fe, "AddComputer");
            rt::keep(b.Click(move |_, _| {
                let c = c.get().clone();
                rt::spawn(async move {
                    let picked = rt::sta(move || crate::platform::pick_computer(owner)).await;
                    if let Ok(Some(n)) = picked {
                        let mut list = evtcore::subscriptions::parse_sources(&text_of(&c));
                        list.push(n.trim_start_matches('\\').to_string());
                        set_text(&c, &evtcore::subscriptions::parse_sources(&list.join("\n")).join("\r"));
                    }
                });
                Ok(())
            }));
        }

        let title = if new { tr!("subs.create.title") } else { tr!("subs.properties.title") };
        let d = self.create(title, &panel.cast().unwrap(), Some(tr!("button.save")), tr!("button.cancel"), None);
        let select = Rc::new(Cell::new(false));
        {
            let (select, d) = (Local::new(select.clone()), Local::new(d.clone()));
            let b: Button = find(&fe, "SelectEvents");
            rt::keep(b.Click(move |_, _| {
                select.get().set(true);
                let _ = d.get().Hide();
                Ok(())
            }));
        }
        let _ = d.SetIsPrimaryButtonEnabled(!s.name.trim().is_empty());
        {
            local!(name, d);
            rt::keep(name.get().clone().TextChanged(move |_, _| {
                let _ = d.get().SetIsPrimaryButtonEnabled(!text_of(name.get()).trim().is_empty());
                Ok(())
            }));
        }
        {
            local!(name, computers);
            rt::keep(d.Opened(move |_, _| {
                focus_select(if new { name.get() } else { computers.get() });
                Ok(())
            }));
        }
        let result = self.show(&d).await;
        if result != ContentDialogResult::Primary && !select.get() {
            return None;
        }

        let mut out = s.clone();
        out.name = text_of(&name).trim().to_string();
        out.description = text_of(&description).trim().to_string();
        if let Some(l) = usize::try_from(log.SelectedIndex().unwrap_or(-1)).ok().and_then(|i| log_items.get(i)) {
            out.log = l.clone();
        }
        out.kind = if checked(&source) { Kind::SourceInitiated } else { Kind::CollectorInitiated };
        let addresses = evtcore::subscriptions::parse_sources(&text_of(&computers));
        out.sources = addresses
            .into_iter()
            .map(|a| {
                let enabled = s.sources.iter().find(|o| o.address.eq_ignore_ascii_case(&a)).is_none_or(|o| o.enabled);
                Source { address: a, enabled }
            })
            .collect();
        out.allowed_sources = text_of(&sddl).trim().to_string();
        out.read_existing = checked(&existing);
        out.delivery = match delivery.SelectedIndex().unwrap_or(0) {
            1 => Delivery::MinimizeBandwidth,
            2 => Delivery::MinimizeLatency,
            3 => Delivery::Custom,
            _ => Delivery::Normal,
        };
        out.https = protocol.SelectedIndex().unwrap_or(0) == 1;
        out.port = text_of(&port).trim().parse().ok().filter(|&p: &u32| p > 0 && p < 65536);
        let u = text_of(&user).trim().to_string();
        out.user = (checked(&specific) && !u.is_empty()).then_some(u);
        Some(if select.get() { SubscriptionChoice::SelectEvents(out) } else { SubscriptionChoice::Save(out) })
    }

    /// Runtime Status: how the subscription and each computer are doing. True for "Retry".
    pub async fn subscription_status(&self, name: &str, status: &Status, format_time: &dyn Fn(u64) -> String) -> bool {
        let mut rows = String::new();
        if status.sources.is_empty() {
            rows.push_str(r#"<TextBlock Text="$(subs.status.nosources)" TextWrapping="Wrap" Foreground="{ThemeResource TextFillColorSecondaryBrush}" />"#);
        }
        for s in &status.sources {
            let (glyph, brush) = match s.active {
                Active::Active => ("\u{E73E}", "SystemFillColorSuccessBrush"),
                Active::Trying | Active::Inactive => ("\u{E7BA}", "SystemFillColorCautionBrush"),
                Active::Disabled => ("\u{E711}", "TextFillColorSecondaryBrush"),
                Active::Unknown => ("\u{E9CE}", "TextFillColorSecondaryBrush"),
            };
            let mut details = Vec::new();
            if s.last_error != 0 {
                let message = s.message.clone().unwrap_or_else(|| evtcore::wevt::system_message(s.last_error));
                details.push(tr!("subs.status.error", code = s.last_error, message = message.trim()));
            }
            if let Some(t) = s.last_error_time {
                details.push(tr!("subs.status.errortime", time = format_time(t)));
            }
            if let Some(t) = s.next_retry {
                details.push(tr!("subs.status.retry", time = format_time(t)));
            }
            if let Some(t) = s.last_heartbeat {
                details.push(tr!("subs.status.heartbeat", time = format_time(t)));
            }
            let say = std::iter::once(format!("{}, {}", s.name, active_text(s.active)))
                .chain(details.iter().cloned())
                .collect::<Vec<_>>()
                .join(", ");
            rows.push_str(&format!(
                r#"<Grid ColumnSpacing="10" AutomationProperties.Name="{say}">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" Margin="0,3,0,0" VerticalAlignment="Top" Foreground="{{ThemeResource {brush}}}" />
                    <StackPanel Grid.Column="1" Spacing="2">
                        <TextBlock TextWrapping="Wrap"><Run Text="{name}" FontWeight="SemiBold" /><Run Text="  {state}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" /></TextBlock>
                        {details}
                    </StackPanel>
                </Grid>"#,
                say = esc(&say),
                name = esc(&s.name),
                state = esc(active_text(s.active)),
                details = details
                    .iter()
                    .map(|d| format!(r#"<TextBlock Text="{}" FontSize="12" TextWrapping="Wrap" IsTextSelectionEnabled="True" />"#, esc(d)))
                    .collect::<String>(),
            ));
        }
        let overall = match (&status.message, status.last_error) {
            (Some(m), _) => format!("{} – {}", active_text(status.active), m.trim()),
            (None, 0) => active_text(status.active).to_string(),
            (None, e) => format!("{} – {}", active_text(status.active), evtcore::wevt::system_message(e).trim()),
        };
        let Ok(panel) = load::<StackPanel>(&format!(
            r#"<StackPanel {{NS}} Spacing="12" Width="480">
                <TextBlock Text="{overall}" TextWrapping="Wrap" IsTextSelectionEnabled="True" />
                <TextBlock Text="$(subs.status.sources)" Style="{{StaticResource FieldLabel}}" />
                <StackPanel Spacing="10">{rows}</StackPanel>
            </StackPanel>"#,
            overall = esc(&overall),
        )) else {
            return false;
        };
        let d =
            self.create(&tr!("subs.status.title", name = name), &panel.cast().unwrap(), Some(tr!("subs.retry")), tr!("button.close"), None);
        self.show(&d).await == ContentDialogResult::Primary
    }
}
