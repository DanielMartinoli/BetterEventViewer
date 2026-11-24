//! The Subscriptions page (the tree's Subscriptions node): this computer's event
//! subscriptions, with their status, and what stops them being shown (administrator rights,
//! the Windows Event Collector service). The commands on a subscription are in
//! `commands::subscriptions`; the settings come from `evtcore::subscriptions`.

use std::cell::Cell;

use evtcore::subscriptions::{self, Kind, ServiceState, Status, Subscription};
use winui3::Microsoft::UI::Xaml::Controls::Button;
use winui3::Microsoft::UI::Xaml::FrameworkElement;

use crate::dialogs::status_text;
use crate::rt;
use crate::window::{Main, app};
use crate::xaml::{esc, find, load};

/// One subscription: its settings and status, or why they could not be read.
pub struct Entry {
    pub name: String,
    pub settings: Result<Subscription, String>,
    pub status: Option<Status>,
}

/// What the page shows.
pub enum Page {
    Reading,
    /// Subscriptions can be read and changed only by an administrator.
    NotElevated,
    /// The Windows Event Collector service is not running (or not installed).
    Service(ServiceState),
    Error(String),
    List(Vec<Entry>),
}

thread_local! {
    /// Bumped each time the page is shown, so that an older read does not replace a newer one.
    static VERSION: Cell<u64> = const { Cell::new(0) };
    /// Whether a subscription can be created: the page's Create button shows it, and the tree
    /// row's button and context menu follow it (`can_create`). Set each time the page is
    /// read, and at start-up (`Main::check_subscriptions`).
    static CAN_CREATE: Cell<bool> = const { Cell::new(false) };
}

/// Whether a subscription can be created, as the Subscriptions page last found.
pub fn can_create() -> bool {
    CAN_CREATE.with(Cell::get)
}

/// What stops subscriptions being shown or created, found without reading them: administrator
/// rights and the Windows Event Collector service. (Quick: it asks the service manager.)
fn blocker() -> Option<Page> {
    if !crate::platform::is_elevated() {
        return Some(Page::NotElevated);
    }
    match subscriptions::service_state() {
        ServiceState::Running | ServiceState::Unknown => None,
        s => Some(Page::Service(s)),
    }
}

/// Reads the page (on a background thread), once `blocker` has found nothing in the way.
fn read_page() -> Page {
    match subscriptions::list() {
        Err(e) if e.is_access_denied() => Page::NotElevated,
        Err(e) => Page::Error(e.to_string()),
        Ok(names) => Page::List(
            names
                .into_iter()
                .map(|name| Entry {
                    settings: subscriptions::read(&name).map_err(|e| e.to_string()),
                    status: subscriptions::status(&name).ok(),
                    name,
                })
                .collect(),
        ),
    }
}

fn type_text(k: Kind) -> &'static str {
    tr!(match k {
        Kind::CollectorInitiated => "subs.type.collector.short",
        Kind::SourceInitiated => "subs.type.source.short",
    })
}

impl Main {
    /// Shows the Subscriptions page, reading it again.
    pub async fn show_subscriptions(&self) {
        let version = VERSION.with(|v| {
            v.set(v.get() + 1);
            v.get()
        });
        if let Some(page) = blocker() {
            self.render_subscriptions(&page);
            return;
        }
        self.render_subscriptions(&Page::Reading);
        let page = rt::background(read_page).await;
        if VERSION.with(|v| v.get()) == version && self.overview.panel.get() == crate::overview::Panel::Subscriptions {
            self.render_subscriptions(&page);
        }
    }

    /// Finds whether a subscription can be created before the page is first shown, for the
    /// tree row's button.
    pub fn check_subscriptions(&self) {
        self.set_can_create_subscription(blocker().is_none());
    }

    fn set_can_create_subscription(&self, can: bool) {
        if CAN_CREATE.replace(can) != can
            && let Some(node) = self.nav.find_key("subscriptions")
        {
            node.refresh_row();
        }
    }

    fn render_subscriptions(&self, page: &Page) {
        // InfoBars, as a log that can't be read shows (main_window.xaml), with the button beside
        // the message.
        let message = |severity: &str, text: &str, button: Option<(&str, &str)>| {
            let button = button.map_or(String::new(), |(name, label)| {
                format!(r#"<InfoBar.ActionButton><Button x:Name="{name}" Content="{}" /></InfoBar.ActionButton>"#, esc(label))
            });
            format!(
                r#"<InfoBar Severity="{severity}" IsOpen="True" IsClosable="False" HorizontalAlignment="Left" Message="{}">{button}</InfoBar>"#,
                esc(text)
            )
        };
        let mut names = Vec::new();
        let body = match page {
            Page::Reading => format!(
                r#"<TextBlock Text="{}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                esc(tr!("overview.reading"))
            ),
            Page::NotElevated => message("Warning", tr!("subs.admin"), Some(("Elevate", tr!("props.elevate")))),
            Page::Service(ServiceState::NotInstalled) => message("Warning", tr!("subs.service.missing"), None),
            Page::Service(_) => message("Informational", tr!("subs.service.stopped"), Some(("SetUp", tr!("subs.service.setup")))),
            Page::Error(e) => message("Error", &tr!("subs.error", error = e), None),
            Page::List(list) if list.is_empty() => {
                format!(
                    r#"<TextBlock Text="{}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                    esc(tr!("subs.none"))
                )
            }
            Page::List(list) => {
                let scale = self.text_scale.get();
                let columns = format!(
                    r#"<ColumnDefinition Width="20" /><ColumnDefinition Width="*" MinWidth="160" /><ColumnDefinition Width="{:.0}" />
                       <ColumnDefinition Width="{:.0}" /><ColumnDefinition Width="{:.0}" /><ColumnDefinition Width="{:.0}" />"#,
                    120.0 * scale,
                    160.0 * scale,
                    90.0 * scale,
                    180.0 * scale
                );
                let header = |key: &str, col: usize, right: bool| {
                    format!(
                        r#"<TextBlock Grid.Column="{col}" Text="{}" FontSize="12" TextTrimming="CharacterEllipsis" {} Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                        esc(crate::strings::t(key)),
                        if right { r#"TextAlignment="Right""# } else { "" }
                    )
                };
                let mut rows = format!(
                    r#"<Grid ColumnSpacing="4" Padding="10,0,0,4"><Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="36" /></Grid.ColumnDefinitions>
                        <Grid ColumnSpacing="10"><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>{}{}{}{}{}</Grid></Grid>"#,
                    header("subs.col.name", 1, false),
                    header("subs.col.status", 2, false),
                    header("subs.col.type", 3, false),
                    header("subs.col.computers", 4, true),
                    header("subs.col.log", 5, false),
                );
                for (i, e) in list.iter().enumerate() {
                    let (enabled, cells) = match &e.settings {
                        Ok(s) => (
                            s.enabled,
                            [
                                status_text(e.status.as_ref(), s.enabled).to_string(),
                                type_text(s.kind).to_string(),
                                if s.kind == Kind::CollectorInitiated {
                                    crate::strings::number(s.sources.len() as u64)
                                } else {
                                    "—".into()
                                },
                                evtcore::channels::display_name(&s.log),
                            ],
                        ),
                        Err(err) => (true, [err.clone(), String::new(), String::new(), String::new()]),
                    };
                    let description = e.settings.as_ref().map(|s| s.description.clone()).unwrap_or_default();
                    let (glyph, brush) = match (&e.settings, e.status.as_ref().map(|s| s.active)) {
                        (Err(_), _) => ("\u{E783}", "SystemFillColorCriticalBrush"),
                        _ if !enabled => ("\u{E711}", "TextFillColorSecondaryBrush"),
                        (_, Some(evtcore::subscriptions::Active::Active)) => ("\u{E73E}", "SystemFillColorSuccessBrush"),
                        _ => ("\u{E7BA}", "SystemFillColorCautionBrush"),
                    };
                    let say = std::iter::once(e.name.clone())
                        .chain(cells.iter().filter(|c| !c.is_empty()).cloned())
                        .chain((!description.is_empty()).then(|| description.clone()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let cell = |c: usize, t: &str, right: bool| {
                        format!(
                            r#"<TextBlock Grid.Column="{c}" Text="{t}" TextTrimming="CharacterEllipsis" ToolTipService.ToolTip="{t}" {} />"#,
                            if right { r#"TextAlignment="Right""# } else { "" },
                            t = esc(t)
                        )
                    };
                    let name_cell = if description.is_empty() {
                        format!(r#"<TextBlock Grid.Column="1" Text="{}" TextTrimming="CharacterEllipsis" />"#, esc(&e.name))
                    } else {
                        format!(
                            r#"<TextBlock Grid.Column="1" TextTrimming="CharacterEllipsis" ToolTipService.ToolTip="{d}"><Run Text="{n}" /><Run Text="  {d}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" /></TextBlock>"#,
                            n = esc(&e.name),
                            d = esc(&description)
                        )
                    };
                    rows.push_str(&format!(
                        r#"<Grid ColumnSpacing="4"><Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="36" /></Grid.ColumnDefinitions>
                            <Button x:Name="Sub{i}" Style="{{StaticResource HeaderButton}}" MinHeight="30" FontSize="13" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch"
                                    AutomationProperties.Name="{say}" AutomationProperties.HelpText="$(subs.row.hint)">
                                <Grid ColumnSpacing="10"><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>
                                    <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="12" Foreground="{{ThemeResource {brush}}}" />
                                    {name_cell}{c1}{c2}{c3}{c4}
                                </Grid>
                            </Button>
                            <Button x:Name="More{i}" Grid.Column="1" Style="{{StaticResource HeaderButton}}" MinHeight="30" HorizontalAlignment="Stretch"
                                    AutomationProperties.Name="{more}" ToolTipService.ToolTip="{more}">
                                <TextBlock Text="&#xE712;" Style="{{StaticResource Glyph}}" />
                            </Button>
                        </Grid>"#,
                        say = esc(&say),
                        more = esc(&tr!("subs.more", name = e.name)),
                        c1 = cell(2, &cells[0], false),
                        c2 = cell(3, &cells[1], false),
                        c3 = cell(4, &cells[2], true),
                        c4 = cell(5, &cells[3], false),
                    ));
                    names.push((e.name.clone(), enabled));
                }
                format!(r#"<StackPanel Spacing="2">{rows}</StackPanel>"#)
            }
        };
        let can_create = matches!(page, Page::List(_));
        if !matches!(page, Page::Reading) {
            self.set_can_create_subscription(can_create);
        }
        let xaml = format!(
            r#"<StackPanel {{NS}} Padding="22,18,22,24" Spacing="14" MaxWidth="1200" HorizontalAlignment="Stretch">
                <StackPanel Spacing="2">
                    <TextBlock Text="$(nav.subscriptions)" FontSize="20" FontWeight="SemiBold" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level1" />
                    <TextBlock Text="$(subs.intro)" FontSize="12" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                </StackPanel>
                <StackPanel Orientation="Horizontal" Spacing="8">
                    <Button x:Name="Create" IsEnabled="{can_create}" AutomationProperties.Name="$(subs.create.button)">
                        <StackPanel Orientation="Horizontal" Spacing="8">
                            <TextBlock Text="&#xE710;" Style="{{StaticResource Glyph}}" />
                            <TextBlock Text="$(subs.create.button)" />
                        </StackPanel>
                    </Button>
                    <Button x:Name="RefreshSubs" AutomationProperties.Name="$(toolbar.refresh)" ToolTipService.ToolTip="$(toolbar.refresh)">
                        <TextBlock Text="&#xE72C;" Style="{{StaticResource Glyph}}" />
                    </Button>
                </StackPanel>
                {body}
            </StackPanel>"#,
            can_create = if can_create { "True" } else { "False" },
        );
        let Ok(panel) = load::<FrameworkElement>(&xaml) else { return };
        let click = |name: &str, f: fn()| {
            if let Ok(b) = find_opt(&panel, name) {
                rt::keep(b.Click(move |_, _| {
                    f();
                    Ok(())
                }));
            }
        };
        click("Create", || rt::spawn(async { app().create_subscription().await }));
        click("RefreshSubs", || rt::spawn(async { app().show_subscriptions().await }));
        click("Elevate", || app().elevate());
        click("SetUp", || rt::spawn(async { app().set_up_collector().await }));
        for (i, (name, enabled)) in names.into_iter().enumerate() {
            let row: Button = find(&panel, &format!("Sub{i}"));
            let more: Button = find(&panel, &format!("More{i}"));
            let _ = row.SetContextFlyout(&self.subscription_menu(&name, enabled));
            let _ = more.SetFlyout(&self.subscription_menu(&name, enabled));
            rt::keep(row.Click(move |_, _| {
                let n = name.clone();
                rt::spawn(async move { app().subscription_properties(n).await });
                Ok(())
            }));
        }
        self.show_page(&panel);
    }
}

/// A named button, when the page has it.
fn find_opt(root: &FrameworkElement, name: &str) -> windows_core::Result<Button> {
    use windows_core::Interface;
    root.FindName(&windows_core::HSTRING::from(name))?.cast::<Button>()
}
