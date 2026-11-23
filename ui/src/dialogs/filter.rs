//! Filter Current Log, Create Custom View and Edit Custom View: one dialog with a Filter tab
//! (the fields of `evtcore::filter::Filter`) and an XML tab (the query, editable by hand).

use super::{Dialogs, FilterResult, checked, focus_select, set_checked, set_text, text_of};
use crate::rt::{self, Local};
use crate::strings;
use crate::xaml::{esc, find, load};
use evtcore::filter::{Filter, Logged, level};
use std::rc::Rc;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{
    Button, CheckBox, ComboBox, ContentDialogResult, MenuFlyout, RadioButton, StackPanel, TextBlock, TextBox, ToggleMenuFlyoutItem,
};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, UIElement, Visibility};

impl Dialogs {
    /// The filter dialog. With `view` (name, description, logs) it edits a custom view and
    /// also asks for its name, description and logs, which it returns; a view without a name
    /// (`None`) asks for the logs alone (the events of a subscription).
    /// `build` turns a filter (and logs) into the QueryList shown on the XML tab.
    #[allow(clippy::too_many_arguments)]
    pub async fn filter(
        &self,
        title: &str,
        primary: &str,
        initial: &Filter,
        initial_xml: Option<&str>,
        view: Option<(Option<(&str, &str)>, &str)>,
        sources: Vec<String>,
        build: impl Fn(&Filter, &[String]) -> Result<String, String> + 'static,
    ) -> Option<(FilterResult, Option<(String, String)>)> {
        let is_view = view.is_some_and(|v| v.0.is_some());
        let has_logs = view.is_some();
        // The standard keywords, named by Windows.
        let keyword_masks: Rc<Vec<u64>> = Rc::new(evtcore::query::standard_keywords().iter().map(|(m, _)| *m).collect());
        let kw_boxes: String = evtcore::query::standard_keywords()
            .iter()
            .enumerate()
            .map(|(i, (_, name))| {
                format!(r#"<CheckBox x:Name="Kw{i}" Grid.Row="{}" Grid.Column="{}" Content="{}" MinWidth="0" />"#, i / 4, i % 4, esc(name))
            })
            .collect();
        let level_boxes: String =
            (1..=5).map(|i| format!(r#"<CheckBox x:Name="Lv{i}" Content="{}" MinWidth="0" />"#, esc(strings::level(i)))).collect();
        let logged_items: String = (0..Logged::CHOICES)
            .map(|i| format!("<ComboBoxItem Content=\"{}\" />", esc(strings::t(&format!("filter.logged.{i}")))))
            .collect();
        let view_section = if is_view {
            r#"<Grid ColumnSpacing="12">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBox x:Name="Name" Header="$(filter.name)" IsSpellCheckEnabled="False" AutomationProperties.IsRequiredForForm="True" />
                    <TextBox x:Name="Desc" Grid.Column="1" Header="$(filter.description)" PlaceholderText="$(filter.optional)" />
                </Grid>"#
        } else {
            r#"<TextBox x:Name="Name" Visibility="Collapsed" /><TextBox x:Name="Desc" Visibility="Collapsed" />"#
        };
        let logs_section = if has_logs {
            r#"<StackPanel Spacing="4">
                    <TextBox x:Name="Logs" Header="$(filter.logs)" PlaceholderText="Application, System" IsSpellCheckEnabled="False"
                             AutomationProperties.IsRequiredForForm="True" AutomationProperties.HelpText="$(filter.logs.hint)" />
                    <TextBlock Style="{StaticResource Hint}" Text="$(filter.logs.hint)" />
                </StackPanel>"#
        } else {
            r#"<TextBox x:Name="Logs" Visibility="Collapsed" />"#
        };
        let width = self.room(600.0, 600.0).0;
        let panel: StackPanel = load(&format!(
            r#"<StackPanel {{NS}} Width="{width}" Spacing="16">
                {view_section}
                <StackPanel Orientation="Horizontal" Spacing="2" Margin="-10,0,0,-8">
                    <RadioButton x:Name="TabFilter" Style="{{StaticResource Tab}}" Content="$(filter.tab.filter)" IsChecked="True" />
                    <RadioButton x:Name="TabXml" Style="{{StaticResource Tab}}" Content="$(filter.tab.xml)" />
                </StackPanel>
                <StackPanel x:Name="FilterPane" Spacing="16">
                    <Grid ColumnSpacing="12">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="220" /><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                        <ComboBox x:Name="Logged" Header="$(filter.logged)" HorizontalAlignment="Stretch">{logged_items}</ComboBox>
                        <TextBox x:Name="From" Grid.Column="1" Header="$(filter.from)" PlaceholderText="2026-11-11 08:00" IsSpellCheckEnabled="False" Visibility="Collapsed"
                                 AutomationProperties.HelpText="$(filter.date.help)" />
                        <TextBox x:Name="To" Grid.Column="2" Header="$(filter.to)" PlaceholderText="$(filter.to.placeholder)" IsSpellCheckEnabled="False" Visibility="Collapsed"
                                 AutomationProperties.HelpText="$(filter.date.help)" />
                    </Grid>
                    <StackPanel Spacing="4">
                        <TextBlock Text="$(filter.level)" />
                        <!-- Side by side at their own widths, so a long name in one language does not run into the next. -->
                        <StackPanel Orientation="Horizontal" Spacing="20">
                            {level_boxes}
                        </StackPanel>
                    </StackPanel>
                    {logs_section}
                    <StackPanel Spacing="6">
                        <TextBlock Text="$(filter.sources)" />
                        <Grid ColumnSpacing="8">
                            <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                            <TextBox x:Name="Sources" PlaceholderText="$(filter.sources.placeholder)" IsSpellCheckEnabled="False" AutomationProperties.Name="$(filter.sources)" />
                            <Button x:Name="PickSources" Grid.Column="1" Content="$(button.choose)" MinWidth="96" VerticalAlignment="Stretch"
                                    AutomationProperties.Name="$(filter.sources.tip)" ToolTipService.ToolTip="$(filter.sources.tip)" />
                        </Grid>
                    </StackPanel>
                    <StackPanel Spacing="4">
                        <TextBox x:Name="Ids" Header="$(filter.ids)" PlaceholderText="$(filter.ids.placeholder)" IsSpellCheckEnabled="False"
                                 AutomationProperties.HelpText="$(filter.ids.hint)" />
                        <TextBlock Style="{{StaticResource Hint}}" Text="$(filter.ids.hint)" />
                    </StackPanel>
                    <StackPanel Spacing="4">
                        <TextBlock Text="$(filter.keywords)" />
                        <Grid ColumnSpacing="4">
                            <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                            <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                            {kw_boxes}
                        </Grid>
                    </StackPanel>
                    <Grid ColumnSpacing="12">
                        <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                        <TextBox x:Name="Tasks" Header="$(filter.tasks)" PlaceholderText="$(filter.tasks.placeholder)" IsSpellCheckEnabled="False" />
                        <TextBox x:Name="Users" Grid.Column="1" Header="$(filter.users)" PlaceholderText="$(filter.users.placeholder)" IsSpellCheckEnabled="False" />
                        <TextBox x:Name="Computers" Grid.Column="2" Header="$(filter.computers)" PlaceholderText="$(filter.computers.placeholder)" IsSpellCheckEnabled="False" />
                    </Grid>
                </StackPanel>
                <StackPanel x:Name="XmlPane" Visibility="Collapsed" Spacing="8">
                    <!-- The query, highlighted (an XmlView in XmlFrame) while it is read-only; the TextBox
                         holds it and is where it is edited by hand. -->
                    <Grid Height="400" FlowDirection="LeftToRight">
                        <TextBox x:Name="Xml" AcceptsReturn="True" FontFamily="Cascadia Mono, Consolas" FontSize="12" IsReadOnly="True"
                                 TextWrapping="NoWrap" IsSpellCheckEnabled="False" AutomationProperties.Name="$(filter.xml.name)"
                                 ScrollViewer.HorizontalScrollBarVisibility="Auto" ScrollViewer.VerticalScrollBarVisibility="Auto" />
                        <Grid x:Name="XmlFrame" BorderBrush="{{ThemeResource ControlStrokeColorDefaultBrush}}" BorderThickness="1" CornerRadius="4"
                              Background="{{ThemeResource ControlFillColorDefaultBrush}}" />
                    </Grid>
                    <CheckBox x:Name="Manual" Content="$(filter.manual)" AutomationProperties.HelpText="$(filter.manual.hint)" />
                    <TextBlock Style="{{StaticResource Hint}}" Text="$(filter.manual.hint)" />
                </StackPanel>
                <!-- A problem with what was typed: an icon and text (not colour alone), read out when it appears. -->
                <Grid x:Name="ErrorRow" ColumnSpacing="8" Visibility="Collapsed">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <TextBlock Text="&#xE783;" Style="{{StaticResource Glyph}}" VerticalAlignment="Top" Margin="0,3,0,0" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" />
                    <TextBlock x:Name="Error" Grid.Column="1" Foreground="{{ThemeResource SystemFillColorCriticalBrush}}" TextWrapping="Wrap"
                               AutomationProperties.LiveSetting="Assertive" />
                </Grid>
            </StackPanel>"#
        ))
        .ok()?;
        let fe: FrameworkElement = panel.cast().ok()?;
        let name_box: TextBox = find(&fe, "Name");
        let desc_box: TextBox = find(&fe, "Desc");
        let logged: ComboBox = find(&fe, "Logged");
        let from: TextBox = find(&fe, "From");
        let to: TextBox = find(&fe, "To");
        let lv: Vec<CheckBox> = (1..=5).map(|i| find(&fe, &format!("Lv{i}"))).collect();
        let logs_box: TextBox = find(&fe, "Logs");
        let src: TextBox = find(&fe, "Sources");
        let ids: TextBox = find(&fe, "Ids");
        let tasks: TextBox = find(&fe, "Tasks");
        let kws: Vec<CheckBox> = (0..keyword_masks.len()).map(|i| find(&fe, &format!("Kw{i}"))).collect();
        let users: TextBox = find(&fe, "Users");
        let computers: TextBox = find(&fe, "Computers");
        let error: TextBlock = find(&fe, "Error");
        let error_row: FrameworkElement = find(&fe, "ErrorRow");
        let xml: TextBox = find(&fe, "Xml");
        let manual: CheckBox = find(&fe, "Manual");
        let filter_pane: FrameworkElement = find(&fe, "FilterPane");
        let xml_pane: FrameworkElement = find(&fe, "XmlPane");
        // The highlighted view of the query, over the TextBox, which shows when the query is
        // edited by hand (or if the view cannot be made).
        let xml_frame: FrameworkElement = find(&fe, "XmlFrame");
        let xml_view = crate::xml_view::XmlView::new(tr!("filter.xml.name")).ok();
        match &xml_view {
            Some(v) => {
                let _ = xml_frame.cast::<winui3::Microsoft::UI::Xaml::Controls::Grid>().and_then(|g| g.Children()?.Append(&v.root));
                let _ = xml.SetVisibility(Visibility::Collapsed);
            }
            None => {
                let _ = xml_frame.SetVisibility(Visibility::Collapsed);
            }
        }
        let tabs: [RadioButton; 2] = [find(&fe, "TabFilter"), find(&fe, "TabXml")];

        if let Some((meta, l)) = view {
            if let Some((n, d)) = meta {
                set_text(&name_box, n);
                set_text(&desc_box, d);
            }
            set_text(&logs_box, l);
        }

        let show_error = {
            let (error, error_row) = (error.clone(), error_row.clone());
            Rc::new(move |e: Option<&str>| {
                let _ = error.SetText(&HSTRING::from(e.unwrap_or("")));
                let _ = error_row.SetVisibility(if e.is_some() { Visibility::Visible } else { Visibility::Collapsed });
                if let Some(e) = e {
                    crate::a11y::announce(&error, e, "error", true);
                }
            })
        };
        // From and To only matter for a custom range.
        let show_range = {
            let (from, to) = (from.clone(), to.clone());
            Rc::new(move |on: bool| {
                let v = if on { Visibility::Visible } else { Visibility::Collapsed };
                let _ = from.SetVisibility(v);
                let _ = to.SetVisibility(v);
            })
        };

        // Fill the fields from a filter.
        let fill = {
            let (logged, from, to, lv, src, ids, tasks, kws, users, computers, show_range) = (
                logged.clone(),
                from.clone(),
                to.clone(),
                lv.clone(),
                src.clone(),
                ids.clone(),
                tasks.clone(),
                kws.clone(),
                users.clone(),
                computers.clone(),
                show_range.clone(),
            );
            let keyword_masks = keyword_masks.clone();
            Rc::new(move |f: &Filter| {
                let _ = logged.SetSelectedIndex(f.logged.index() as i32);
                let (a, b) = match &f.logged {
                    Logged::Range { from, to } => (*from, *to),
                    _ => (None, None),
                };
                set_text(&from, &a.map(evtcore::time::edit_local).unwrap_or_default());
                set_text(&to, &b.map(evtcore::time::edit_local).unwrap_or_default());
                show_range(matches!(f.logged, Logged::Range { .. }));
                for (i, c) in lv.iter().enumerate() {
                    set_checked(c, f.levels & level::bit(i as u8 + 1) != 0);
                }
                set_text(&src, &f.sources.join(", "));
                set_text(&ids, &f.ids);
                set_text(&tasks, &f.tasks);
                for (c, mask) in kws.iter().zip(keyword_masks.iter()) {
                    set_checked(c, f.keywords & mask != 0);
                }
                set_text(&users, &f.users);
                set_text(&computers, &f.computers);
            })
        };
        fill(initial);

        // Read the fields into a filter.
        let read = {
            let (logged, from, to, lv, src, ids, tasks, kws, users, computers, logs_box) = (
                logged.clone(),
                from.clone(),
                to.clone(),
                lv.clone(),
                src.clone(),
                ids.clone(),
                tasks.clone(),
                kws.clone(),
                users.clone(),
                computers.clone(),
                logs_box.clone(),
            );
            let keyword_masks = keyword_masks.clone();
            Rc::new(move || -> Result<(Filter, Vec<String>), String> {
                let idx = logged.SelectedIndex().unwrap_or(0).max(0) as usize;
                let logged_v = match Logged::from_index(idx) {
                    Logged::Range { .. } => {
                        let parse = |b: &TextBox, error: &str| -> Result<Option<u64>, String> {
                            let t = text_of(b);
                            if t.trim().is_empty() {
                                return Ok(None);
                            }
                            evtcore::time::parse_local(&t).map(Some).ok_or_else(|| strings::tf(error, &[("text", &t.trim())]))
                        };
                        Logged::Range { from: parse(&from, "filter.error.from")?, to: parse(&to, "filter.error.to")? }
                    }
                    other => other,
                };
                let mut levels = 0u8;
                for (i, c) in lv.iter().enumerate() {
                    if checked(c) {
                        levels |= level::bit(i as u8 + 1);
                    }
                }
                let mut keywords = 0u64;
                for (c, mask) in kws.iter().zip(keyword_masks.iter()) {
                    if checked(c) {
                        keywords |= mask;
                    }
                }
                let f = Filter {
                    logged: logged_v,
                    levels,
                    sources: text_of(&src).split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect(),
                    ids: text_of(&ids).trim().to_string(),
                    tasks: text_of(&tasks).trim().to_string(),
                    keywords,
                    users: text_of(&users).trim().to_string(),
                    computers: text_of(&computers).trim().to_string(),
                };
                evtcore::filter::parse_ids(&f.ids)?;
                let logs: Vec<String> =
                    text_of(&logs_box).split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
                Ok((f, logs))
            })
        };

        {
            let logged_l = Local::new(logged.clone());
            let show_range = Local::new(show_range.clone());
            rt::keep(logged.SelectionChanged(move |_, _| {
                (show_range.get())(logged_l.get().SelectedIndex().unwrap_or(0) == 6);
                Ok(())
            }));
        }
        {
            let src_l = Local::new(src.clone());
            let sources = Local::new(sources);
            let b: Button = find(&fe, "PickSources");
            let b2 = Local::new(b.clone());
            rt::keep(b.Click(move |_, _| {
                let menu = MenuFlyout::new()?;
                let items = menu.Items()?;
                let current: Vec<String> = text_of(src_l.get()).split(',').map(|s| s.trim().to_lowercase()).collect();
                if sources.get().is_empty() {
                    let i = winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItem::new()?;
                    i.SetText(&HSTRING::from(tr!("filter.sources.none")))?;
                    i.SetIsEnabled(false)?;
                    items.Append(&i.cast::<winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItemBase>()?)?;
                }
                for s in sources.get().iter().take(300) {
                    let t = ToggleMenuFlyoutItem::new()?;
                    t.SetText(&HSTRING::from(s.as_str()))?;
                    t.SetIsChecked(current.contains(&s.to_lowercase()))?;
                    let (name, src_box) = (s.clone(), Local::new(src_l.get().clone()));
                    rt::keep(t.Click(move |_, _| {
                        let b = src_box.get();
                        let mut list: Vec<String> =
                            text_of(b).split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect();
                        if let Some(p) = list.iter().position(|x| x.eq_ignore_ascii_case(&name)) {
                            list.remove(p);
                        } else {
                            list.push(name.clone());
                        }
                        set_text(b, &list.join(", "));
                        Ok(())
                    }));
                    items.Append(&t.cast::<winui3::Microsoft::UI::Xaml::Controls::MenuFlyoutItemBase>()?)?;
                }
                let target: UIElement = b2.get().cast()?;
                let h = b2.get().ActualHeight().unwrap_or(32.0) as f32;
                menu.ShowAt2(&target, windows::Foundation::Point { X: 0.0, Y: h })?;
                std::mem::forget(menu);
                Ok(())
            }));
        }

        let build = Rc::new(build);
        let show_tab = {
            let xml_view = xml_view.clone();
            let (filter_pane, xml_pane, tabs, xml, read, show_error, build, manual) = (
                filter_pane.clone(),
                xml_pane.clone(),
                tabs.clone(),
                xml.clone(),
                read.clone(),
                show_error.clone(),
                build.clone(),
                manual.clone(),
            );
            Rc::new(move |tab: usize| {
                if tab == 1 && !checked(&manual) {
                    match read().and_then(|(f, l)| build(&f, &l)) {
                        Ok(q) => {
                            set_text(&xml, &q.replace('\n', "\r"));
                            if let Some(v) = &xml_view {
                                v.set_text(&q);
                            }
                            show_error(None);
                        }
                        Err(e) => {
                            // The filter cannot be shown as XML: say why and stay on the Filter tab.
                            show_error(Some(&e));
                            set_checked(&tabs[0], true);
                            return;
                        }
                    }
                }
                let _ = filter_pane.SetVisibility(if tab == 0 { Visibility::Visible } else { Visibility::Collapsed });
                let _ = xml_pane.SetVisibility(if tab == 1 { Visibility::Visible } else { Visibility::Collapsed });
                for (i, t) in tabs.iter().enumerate() {
                    if checked(t) != (i == tab) {
                        set_checked(t, i == tab);
                    }
                }
            })
        };
        // Checked rather than Click: the arrow keys select the tabs too.
        crate::xaml::wire_tabs(&tabs);
        for (tab, b) in tabs.iter().enumerate() {
            let s = Local::new(show_tab.clone());
            rt::keep(b.Checked(move |_, _| {
                (s.get())(tab);
                Ok(())
            }));
        }
        let set_manual = {
            let (xml, manual, filter_pane, xml_frame, xml_view) =
                (xml.clone(), manual.clone(), filter_pane.clone(), xml_frame.clone(), xml_view.clone());
            Rc::new(move |on: bool| {
                set_checked(&manual, on);
                let _ = xml.SetIsReadOnly(!on);
                // Edited in the TextBox; shown highlighted again, as edited, when it is not.
                if let Some(v) = &xml_view {
                    let v_on = if on { Visibility::Collapsed } else { Visibility::Visible };
                    let _ = xml.SetVisibility(if on { Visibility::Visible } else { Visibility::Collapsed });
                    let _ = xml_frame.SetVisibility(v_on);
                    if !on {
                        v.set_text(&text_of(&xml));
                    }
                }
                let _ = filter_pane.SetIsHitTestVisible(!on);
                let _ = filter_pane.SetOpacity(if on { 0.5 } else { 1.0 });
            })
        };
        {
            let (manual_l, set_manual) = (Local::new(manual.clone()), Local::new(set_manual.clone()));
            rt::keep(manual.Click(move |_, _| {
                (set_manual.get())(checked(manual_l.get()));
                Ok(())
            }));
        }
        if let Some(x) = initial_xml {
            set_text(&xml, &x.replace('\n', "\r"));
            if let Some(v) = &xml_view {
                v.set_text(x);
            }
            set_manual(true);
            (show_tab)(1);
        }

        let d = self.create(title, &panel.cast().unwrap(), Some(primary), tr!("button.cancel"), Some(680.0));
        // Clear resets the fields and keeps the dialog open.
        let _ = d.SetSecondaryButtonText(&HSTRING::from(tr!("button.clear")));
        {
            let (fill, set_manual, show_tab, show_error) =
                (Local::new(fill.clone()), Local::new(set_manual.clone()), Local::new(show_tab.clone()), Local::new(show_error.clone()));
            rt::keep(d.SecondaryButtonClick(move |_, args| {
                if let Some(a) = args.as_ref() {
                    let _ = a.SetCancel(true);
                }
                (set_manual.get())(false);
                (fill.get())(&Filter::default());
                (show_tab.get())(0);
                (show_error.get())(None);
                Ok(())
            }));
        }
        {
            let (read, show_error, manual, name_box, logs_box) = (
                Local::new(read.clone()),
                Local::new(show_error.clone()),
                Local::new(manual.clone()),
                Local::new(name_box.clone()),
                Local::new(logs_box.clone()),
            );
            rt::keep(d.PrimaryButtonClick(move |_, args| {
                let problem = if is_view && text_of(name_box.get()).trim().is_empty() {
                    Some(tr!("filter.error.name").to_string())
                } else if checked(manual.get()) {
                    None
                } else if has_logs && text_of(logs_box.get()).trim().is_empty() {
                    Some(tr!("filter.error.logs").to_string())
                } else {
                    (read.get())().err()
                };
                if let Some(p) = problem {
                    (show_error.get())(Some(&p));
                    if let Some(a) = args.as_ref() {
                        let _ = a.SetCancel(true);
                    }
                }
                Ok(())
            }));
        }
        if is_view {
            let n = Local::new(name_box.clone());
            rt::keep(d.Opened(move |_, _| {
                focus_select(n.get());
                Ok(())
            }));
        }
        if self.show(&d).await != ContentDialogResult::Primary {
            return None;
        }
        let meta = is_view.then(|| (text_of(&name_box).trim().to_string(), text_of(&desc_box).trim().to_string()));
        if checked(&manual) {
            return Some((FilterResult::Xml(text_of(&xml).replace('\r', "\n")), meta));
        }
        read().ok().map(|(f, l)| (FilterResult::Filter(f, l), meta))
    }
}
