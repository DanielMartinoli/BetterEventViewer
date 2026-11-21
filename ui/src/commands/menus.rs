//! The menu bar, the context menus (log tree, event list, column headers) and the search
//! box's menu. Menu texts are string-table keys; `&` in a text marks its access key.

use super::CopyFormat;
use crate::nav::{Node, NodeKind};
use crate::overview::Panel;
use crate::platform::{self};
use crate::rt::{self, Local};
use crate::settings;
use crate::strings;
use crate::table::{Base, Col, ColState};
use crate::window::{Main, app};
use crate::xaml::find;
use std::rc::Rc;
use windows_collections::IVector;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{
    Button, MenuBarItem, MenuFlyout, MenuFlyoutItem, MenuFlyoutItemBase, MenuFlyoutSeparator, MenuFlyoutSubItem, RadioMenuFlyoutItem,
    ToggleMenuFlyoutItem,
};
use winui3::Microsoft::UI::Xaml::FrameworkElement;

/// A menu item whose text is the string `key`. In the string, `&` comes before the access
/// key: the letter that chooses the item while its menu is open (and, on the menu bar, with
/// Alt). `accelerator` is the shortcut shown beside it, named as the language names keys.
fn item(key: &str, enabled: bool, accelerator: Option<&str>, action: impl Fn() + 'static) -> MenuFlyoutItem {
    let (text, access) = strings::access(key);
    let i = text_item(&text, enabled, accelerator, action);
    if let Some(a) = access {
        let _ = i.SetAccessKey(&HSTRING::from(a));
    }
    i
}

/// A menu item whose text has values in it ("Show Only Event ID 7036").
fn item_with(key: &str, args: &[(&str, &dyn std::fmt::Display)], action: impl Fn() + 'static) -> MenuFlyoutItem {
    let (text, access) = strings::access_with(key, args);
    let i = text_item(&text, true, None, action);
    if let Some(a) = access {
        let _ = i.SetAccessKey(&HSTRING::from(a));
    }
    i
}

/// A menu item with text that is not from the string table (a column, a recent search).
fn text_item(text: &str, enabled: bool, accelerator: Option<&str>, action: impl Fn() + 'static) -> MenuFlyoutItem {
    let i = MenuFlyoutItem::new().expect("menu item");
    let _ = i.SetText(&HSTRING::from(text));
    let _ = i.SetIsEnabled(enabled);
    if let Some(a) = accelerator {
        let _ = i.SetKeyboardAcceleratorTextOverride(&HSTRING::from(strings::keys(a)));
    }
    let action = Local::new(action);
    rt::keep(i.Click(move |_, _| {
        (action.get())();
        Ok(())
    }));
    i
}

fn toggle(key: &str, on: bool, action: impl Fn(bool) + 'static) -> ToggleMenuFlyoutItem {
    let (text, access) = strings::access(key);
    let t = text_toggle(&text, on, action);
    if let Some(a) = access {
        let _ = t.SetAccessKey(&HSTRING::from(a));
    }
    t
}

fn text_toggle(text: &str, on: bool, action: impl Fn(bool) + 'static) -> ToggleMenuFlyoutItem {
    let t = ToggleMenuFlyoutItem::new().expect("toggle item");
    let _ = t.SetText(&HSTRING::from(text));
    let _ = t.SetIsChecked(on);
    let action = Local::new(action);
    let me = Local::new(t.clone());
    rt::keep(t.Click(move |_, _| {
        (action.get())(me.get().IsChecked().unwrap_or(false));
        Ok(())
    }));
    t
}

fn add(items: &IVector<MenuFlyoutItemBase>, i: &impl Interface) {
    if let Ok(b) = i.cast::<MenuFlyoutItemBase>() {
        let _ = items.Append(&b);
    }
}

fn separator(items: &IVector<MenuFlyoutItemBase>) {
    if let Ok(s) = MenuFlyoutSeparator::new() {
        add(items, &s);
    }
}

fn sub(key: &str) -> (MenuFlyoutSubItem, IVector<MenuFlyoutItemBase>) {
    let (text, access) = strings::access(key);
    let s = MenuFlyoutSubItem::new().expect("sub menu");
    let _ = s.SetText(&HSTRING::from(text));
    if let Some(a) = access {
        let _ = s.SetAccessKey(&HSTRING::from(a));
    }
    let items = s.Items().expect("sub items");
    (s, items)
}

fn spawn_cmd<F: std::future::Future<Output = ()> + 'static>(f: fn(Rc<Main>) -> F) -> impl Fn() + 'static {
    move || rt::spawn(f(app()))
}

/// A command on a subscription, started with the app and the subscription's name.
type Command = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

impl Main {
    fn bar_item(&self, key: &str) -> windows_core::Result<(MenuBarItem, IVector<MenuFlyoutItemBase>)> {
        let (title, access) = strings::access(key);
        let b = MenuBarItem::new()?;
        b.SetTitle(&HSTRING::from(title))?;
        // Alt, then the letter, opens the menu.
        if let Some(a) = access {
            b.SetAccessKey(&HSTRING::from(a))?;
            // Below the title, not over it: WinUI places a top-level item's tip above it, which on a
            // menu bar right under the title bar covers the window's title.
            b.SetKeyTipPlacementMode(winui3::Microsoft::UI::Xaml::Input::KeyTipPlacementMode::Bottom)?;
        }
        self.menu.Items()?.Append(&b)?;
        let items = b.Items()?;
        Ok((b, items))
    }

    pub fn build_menus(&self) -> windows_core::Result<()> {
        let mut mi = crate::window::MenuItems::default();

        // File
        let (_, file) = self.bar_item("menu.file")?;
        add(&file, &item("menu.file.open", true, Some("Ctrl+O"), spawn_cmd(|m| m.open_saved_log())));
        let save = item("menu.file.saveall", false, Some("Ctrl+S"), || rt::spawn(async { app().save_events(false).await }));
        add(&file, &save);
        mi.log_commands.push(save);
        let save_sel = item("menu.file.saveselected", false, None, || rt::spawn(async { app().save_events(true).await }));
        add(&file, &save_sel);
        mi.event_commands.push(save_sel);
        separator(&file);
        add(&file, &item("menu.file.connect", true, None, spawn_cmd(|m| m.connect())));
        add(&file, &item("menu.file.local", true, None, spawn_cmd(|m| m.connect_local())));
        separator(&file);
        add(&file, &item("menu.file.import", true, None, spawn_cmd(|m| m.import_view())));
        separator(&file);
        let elevate = item("menu.file.elevate", true, None, || app().elevate());
        add(&file, &elevate);
        mi.elevate = Some(elevate);
        add(
            &file,
            &item("menu.file.exit", true, None, || {
                let _ = app().window.Close();
            }),
        );

        // Action
        let (_, action) = self.bar_item("menu.action")?;
        let f = item("menu.action.filter", false, Some("Ctrl+Shift+F"), spawn_cmd(|m| m.filter_current()));
        add(&action, &f);
        mi.log_commands.push(f);
        let cf = item("menu.action.clearfilter", false, None, || app().clear_filter());
        add(&action, &cf);
        mi.log_commands.push(cf);
        separator(&action);
        add(&action, &item("menu.action.createview", true, None, spawn_cmd(|m| m.create_custom_view())));
        let ev = item("menu.action.editview", false, None, spawn_cmd(|m| m.edit_view()));
        let dv = item("menu.action.deleteview", false, None, spawn_cmd(|m| m.delete_view()));
        let xv = item("menu.action.exportview", false, None, spawn_cmd(|m| m.export_view()));
        for i in [&ev, &dv, &xv] {
            add(&action, i);
        }
        mi.view_commands.extend([ev, dv, xv]);
        separator(&action);
        let clear = item("menu.action.clearlog", false, None, spawn_cmd(|m| m.clear_log()));
        add(&action, &clear);
        mi.channel_commands.push(clear);
        let attach = item("menu.action.attachtask", false, None, spawn_cmd(|m| m.attach_task_to_log()));
        add(&action, &attach);
        mi.channel_commands.push(attach);
        let props = item("menu.action.properties", false, None, spawn_cmd(|m| m.log_properties()));
        add(&action, &props);
        mi.log_commands.push(props);
        separator(&action);
        add(&action, &item("menu.action.refresh", true, Some("F5"), || app().refresh()));
        let live = toggle("menu.action.live", self.table.live.get(), |_| app().toggle_live());
        add(&action, &live);
        mi.live = Some(live);

        // Event
        let (_, event) = self.bar_item("menu.event")?;
        let props = item("menu.event.properties", false, Some("Enter"), spawn_cmd(|m| m.event_properties()));
        add(&event, &props);
        mi.event_commands.push(props);
        let (copy, copy_items) = sub("menu.event.copy");
        for (label, fmt, accel) in [
            ("menu.event.copy.text", CopyFormat::Details, Some("Ctrl+C")),
            ("menu.event.copy.xml", CopyFormat::Xml, None),
            ("menu.event.copy.json", CopyFormat::Json, None),
            ("menu.event.copy.message", CopyFormat::Message, None),
        ] {
            add(&copy_items, &item(label, true, accel, move || app().copy_events(fmt)));
        }
        add(&event, &copy);
        separator(&event);
        for (label, which) in [("menu.event.onlyid", 0u8), ("menu.event.onlysource", 1), ("menu.event.hideid", 2)] {
            let i = item(label, false, None, move || app().quick_filter(which));
            add(&event, &i);
            mi.event_commands.push(i);
        }
        let (around, around_items) = sub("menu.event.around");
        for (label, all) in [("menu.event.around.current", false), ("menu.event.around.windows", true)] {
            let i = item(label, false, None, move || app().events_around(all));
            add(&around_items, &i);
            mi.event_commands.push(i);
        }
        add(&event, &around);
        let attach = item("menu.event.attachtask", false, None, spawn_cmd(|m| m.attach_task_to_event()));
        add(&event, &attach);
        mi.event_commands.push(attach);
        separator(&event);
        let copilot = item("menu.event.copilot", false, None, || app().ask_copilot());
        add(&event, &copilot);
        mi.event_commands.push(copilot);
        let web = item("menu.event.web", false, None, || app().search_web());
        add(&event, &web);
        mi.event_commands.push(web);

        // View
        let (_, view) = self.bar_item("menu.view")?;
        let tree = toggle("menu.view.tree", settings::get_bool(settings::key::TREE_PANE, true), |_| app().apply_view_toggles());
        add(&view, &tree);
        mi.tree_pane = Some(tree);
        let pv = toggle("menu.view.preview", settings::get_bool(settings::key::PREVIEW_PANE, true), |on| {
            let m = app();
            // Turned on in a window too small for it: shown all the same (it was asked for).
            m.preview_forced.set(on && m.compact.get().preview);
            m.apply_view_toggles();
        });
        add(&view, &pv);
        mi.preview_pane = Some(pv);
        let pr = toggle("menu.view.previewright", self.preview_right.get(), |on| {
            let m = app();
            m.preview_right.set(on);
            // Whether the pane fits depends on which side it is on.
            m.apply_compact();
            m.apply_preview_layout();
        });
        add(&view, &pr);
        mi.preview_right = Some(pr);
        let sb = toggle("menu.view.statusbar", settings::get_bool(settings::key::STATUS_BAR, true), |_| app().apply_view_toggles());
        add(&view, &sb);
        mi.status_bar = Some(sb);
        separator(&view);
        let an = toggle("menu.view.analytic", self.nav.show_trace.get(), |on| {
            let m = app();
            m.nav.show_trace.set(on);
            m.build_tree();
        });
        add(&view, &an);
        mi.analytic = Some(an);
        let he = toggle("menu.view.hideempty", self.nav.hide_empty.get(), |on| {
            let m = app();
            m.nav.hide_empty.set(on);
            m.rebuild_flat();
        });
        add(&view, &he);
        mi.hide_empty = Some(he);
        separator(&view);
        add(&view, &item("menu.view.columns", true, None, spawn_cmd(|m| m.choose_columns())));
        let (sort, sort_items) = sub("menu.view.sort");
        for c in Col::ALL {
            add(&sort_items, &text_item(c.caption(), true, None, move || app().sort_by(c)));
        }
        add(&view, &sort);
        separator(&view);
        let ms = toggle("menu.view.ms", self.show_ms.get(), |on| {
            let m = app();
            m.show_ms.set(on);
            settings::set_bool(settings::key::SHOW_MILLISECONDS, on);
            m.refresh_rows();
        });
        add(&view, &ms);
        mi.show_ms = Some(ms);
        let utc = toggle("menu.view.utc", self.utc.get(), |on| {
            let m = app();
            m.utc.set(on);
            settings::set_bool(settings::key::UTC_TIMES, on);
            m.refresh_rows();
        });
        add(&view, &utc);
        mi.utc = Some(utc);
        separator(&view);
        let (theme, theme_items) = sub("menu.view.theme");
        for (key, tag) in [("menu.view.theme.system", "Default"), ("menu.view.theme.light", "Light"), ("menu.view.theme.dark", "Dark")] {
            let (label, access) = strings::access(key);
            let r = RadioMenuFlyoutItem::new()?;
            r.SetText(&HSTRING::from(label))?;
            if let Some(a) = access {
                r.SetAccessKey(&HSTRING::from(a))?;
            }
            r.SetGroupName(&HSTRING::from("Theme"))?;
            r.SetIsChecked(tag == "Default")?;
            r.Click(move |_, _| {
                app().apply_theme(tag);
                settings::set(settings::key::THEME, tag);
                Ok(())
            })?
            .forget();
            add(&theme_items, &r);
            mi.themes.push((tag.to_string(), r));
        }
        add(&view, &theme);

        // Help
        let (_, help) = self.bar_item("menu.help")?;
        add(&help, &item("menu.help.search", true, Some("F1"), spawn_cmd(|m| m.show_help())));
        add(&help, &item("menu.help.cmdline", true, None, spawn_cmd(|m| m.show_command_line())));
        add(&help, &item("menu.help.about", true, None, spawn_cmd(|m| m.about())));

        *self.menu_items.borrow_mut() = mi;
        Ok(())
    }

    pub fn update_log_commands(&self) {
        let cur = self.current();
        let node = self.nav.selected();
        let items = self.menu_items.borrow();
        let table = self.overview.panel.get() == Panel::Table && cur.is_some();
        for i in &items.log_commands {
            let _ = i.SetIsEnabled(table);
        }
        let channel = cur.as_ref().is_some_and(|c| matches!(c.base, Base::Channel(_)));
        for i in &items.channel_commands {
            let _ = i.SetIsEnabled(channel);
        }
        let view = node.is_some_and(|n| matches!(n.kind, NodeKind::View(_)));
        for i in &items.view_commands {
            let _ = i.SetIsEnabled(view);
        }
        drop(items);
        let fe: FrameworkElement = self.root.cast().unwrap();
        for name in ["FilterButton", "SaveButton", "PropertiesButton", "LiveButton"] {
            let _ = find::<Button>(&fe, name).SetIsEnabled(table);
        }
        self.update_filter_commands();
        self.update_event_commands();
    }

    pub fn update_filter_commands(&self) {
        let filtered = self.current().is_some_and(|c| c.is_filtered());
        let fe: FrameworkElement = self.root.cast().unwrap();
        let _ = find::<Button>(&fe, "ClearFilterButton").SetIsEnabled(filtered);
        if let Some(i) = self.menu_items.borrow().log_commands.get(2) {
            let _ = i.SetIsEnabled(filtered);
        }
    }

    pub fn update_event_commands(&self) {
        let any = self.table.selected_event.get().is_some();
        for i in &self.menu_items.borrow().event_commands {
            let _ = i.SetIsEnabled(any);
        }
    }

    pub fn build_tree_menu(&self, node: &Rc<Node>) -> MenuFlyout {
        let menu = MenuFlyout::new().expect("menu");
        let items = menu.Items().expect("menu items");
        if node.has_children() {
            let n = Local::new(node.clone());
            add(
                &items,
                &item(if node.expanded() { "menu.tree.collapse" } else { "menu.tree.expand" }, true, None, move || {
                    app().toggle_node(n.get())
                }),
            );
        }
        match &node.kind {
            NodeKind::Channel(c) => {
                add(&items, &item("menu.action.filter", true, None, spawn_cmd(|m| m.filter_current())));
                add(&items, &item("menu.action.createview", true, None, spawn_cmd(|m| m.create_custom_view())));
                add(&items, &item("menu.file.saveall", true, None, || rt::spawn(async { app().save_events(false).await })));
                separator(&items);
                add(&items, &item("menu.action.clearlog", true, None, spawn_cmd(|m| m.clear_log())));
                add(&items, &item("menu.action.attachtask", true, None, spawn_cmd(|m| m.attach_task_to_log())));
                let enabled = node.enabled.get();
                let c2 = c.clone();
                add(
                    &items,
                    &item(if enabled { "menu.tree.disable" } else { "menu.tree.enable" }, true, None, move || {
                        let c = c2.clone();
                        rt::spawn(async move { app().set_log_enabled(&c, !enabled).await })
                    }),
                );
                add(&items, &item("menu.action.properties", true, None, spawn_cmd(|m| m.log_properties())));
                separator(&items);
                let name = c.clone();
                add(&items, &item("menu.tree.copyname", true, None, move || platform::copy_text(&name)));
            }
            NodeKind::SavedLog(p) => {
                add(&items, &item("menu.action.filter", true, None, spawn_cmd(|m| m.filter_current())));
                add(&items, &item("menu.file.saveall", true, None, || rt::spawn(async { app().save_events(false).await })));
                add(&items, &item("menu.action.properties", true, None, spawn_cmd(|m| m.log_properties())));
                separator(&items);
                let p2 = p.clone();
                add(
                    &items,
                    &item("menu.tree.location", true, None, move || {
                        if let Some(dir) = std::path::Path::new(&p2).parent() {
                            platform::open_url(&dir.to_string_lossy());
                        }
                    }),
                );
                let p3 = p.clone();
                add(&items, &item("menu.tree.remove", true, None, move || app().remove_saved_log(&p3)));
            }
            NodeKind::View(_) => {
                add(&items, &item("menu.action.editview", true, None, spawn_cmd(|m| m.edit_view())));
                add(&items, &item("menu.action.exportview", true, None, spawn_cmd(|m| m.export_view())));
                add(&items, &item("menu.file.saveall", true, None, || rt::spawn(async { app().save_events(false).await })));
                separator(&items);
                add(&items, &item("menu.tree.delete", true, None, spawn_cmd(|m| m.delete_view())));
            }
            NodeKind::CustomViews | NodeKind::AdminEvents => {
                add(&items, &item("menu.action.createview", true, None, spawn_cmd(|m| m.create_custom_view())));
                add(&items, &item("menu.file.import", true, None, spawn_cmd(|m| m.import_view())));
            }
            NodeKind::SavedLogs => {
                add(&items, &item("menu.file.open", true, Some("Ctrl+O"), spawn_cmd(|m| m.open_saved_log())));
            }
            NodeKind::Overview => {
                add(&items, &item("menu.file.open", true, Some("Ctrl+O"), spawn_cmd(|m| m.open_saved_log())));
                add(&items, &item("menu.file.connect", true, None, spawn_cmd(|m| m.connect())));
            }
            NodeKind::Subscriptions => {
                add(&items, &item("menu.subs.create", true, None, || rt::spawn(async { app().create_subscription().await })));
            }
            NodeKind::Folder => {}
        }
        separator(&items);
        add(&items, &item("menu.action.refresh", true, Some("F5"), || app().refresh()));
        menu
    }

    /// The commands on one subscription: the row's context menu and its More button.
    pub fn subscription_menu(&self, name: &str, enabled: bool) -> MenuFlyout {
        let menu = MenuFlyout::new().expect("menu");
        let items = menu.Items().expect("menu items");
        let cmd = |key: &str, f: fn(Rc<Main>, String) -> Command| {
            let n = name.to_string();
            item(key, true, None, move || rt::spawn(f(app(), n.clone())))
        };
        add(&items, &cmd("menu.subs.properties", |m, n| Box::pin(m.subscription_properties(n))));
        add(&items, &cmd("menu.subs.status", |m, n| Box::pin(m.subscription_runtime_status(n))));
        separator(&items);
        if enabled {
            add(&items, &cmd("menu.subs.disable", |m, n| Box::pin(m.set_subscription_enabled(n, false))));
        } else {
            add(&items, &cmd("menu.subs.enable", |m, n| Box::pin(m.set_subscription_enabled(n, true))));
        }
        add(&items, &cmd("menu.subs.retry", |m, n| Box::pin(m.retry_subscription(n))));
        separator(&items);
        add(&items, &cmd("menu.subs.delete", |m, n| Box::pin(m.delete_subscription(n))));
        menu
    }

    pub fn build_event_menu(&self) -> MenuFlyout {
        let menu = MenuFlyout::new().expect("menu");
        let items = menu.Items().expect("menu items");
        let any = self.table.selected_event.get().is_some();
        add(&items, &item("menu.event.properties", any, Some("Enter"), spawn_cmd(|m| m.event_properties())));
        let (copy, copy_items) = sub("menu.event.copy");
        for (label, fmt, accel) in [
            ("menu.event.copy.text", CopyFormat::Details, Some("Ctrl+C")),
            ("menu.event.copy.xml", CopyFormat::Xml, None),
            ("menu.event.copy.json", CopyFormat::Json, None),
            ("menu.event.copy.message", CopyFormat::Message, None),
        ] {
            add(&copy_items, &item(label, any, accel, move || app().copy_events(fmt)));
        }
        add(&items, &copy);
        add(&items, &item("menu.file.saveselected", any, None, || rt::spawn(async { app().save_events(true).await })));
        separator(&items);
        if let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) {
            add(&items, &item_with("menu.event.onlyid.n", &[("id", &e.event_id)], || app().quick_filter(0)));
            add(&items, &item_with("menu.event.onlysource.n", &[("source", &e.provider)], || app().quick_filter(1)));
            add(&items, &item_with("menu.event.hideid.n", &[("id", &e.event_id)], || app().quick_filter(2)));
            let (around, around_items) = sub("menu.event.around");
            add(&around_items, &item("menu.event.around.current", true, None, || app().events_around(false)));
            add(&around_items, &item("menu.event.around.windows", true, None, || app().events_around(true)));
            add(&items, &around);
            add(&items, &item("menu.event.attachtask", true, None, spawn_cmd(|m| m.attach_task_to_event())));
            separator(&items);
            add(&items, &item("menu.event.copilot", true, None, || app().ask_copilot()));
            add(&items, &item("menu.event.web", true, None, || app().search_web()));
        }
        menu
    }

    pub fn build_columns_menu(&self) -> MenuFlyout {
        let menu = MenuFlyout::new().expect("menu");
        let items = menu.Items().expect("menu items");
        let current: Vec<Col> = self.table.columns.borrow().iter().map(|c| c.col).collect();
        for c in Col::ALL {
            let on = current.contains(&c);
            add(&items, &text_toggle(c.caption(), on, move |show| app().toggle_column(c, show)));
        }
        separator(&items);
        add(&items, &item("menu.view.columns", true, None, spawn_cmd(|m| m.choose_columns())));
        add(&items, &item("menu.columns.restore", true, None, || app().set_columns(Vec::new())));
        menu
    }

    fn toggle_column(&self, c: Col, show: bool) {
        let mut cols = self.table.columns.borrow().clone();
        if show {
            if !cols.iter().any(|s| s.col == c) {
                let at = if c == Col::Message { cols.len() } else { cols.iter().position(|s| s.col == Col::Message).unwrap_or(cols.len()) };
                cols.insert(at, ColState { col: c, width: c.default_width() });
            }
        } else if cols.len() > 1 {
            cols.retain(|s| s.col != c);
        }
        self.set_columns(cols);
    }

    async fn choose_columns(self: Rc<Self>) {
        let current = self.table.columns.borrow().clone();
        if let Some(cols) = self.dialogs.columns(&current).await {
            self.set_columns(cols);
        }
    }
}

impl Main {
    pub fn show_search_menu(&self) {
        let menu = MenuFlyout::new().expect("menu");
        let items = menu.Items().expect("menu items");
        let o = self.table.search_options.get();
        add(
            &items,
            &toggle("menu.search.case", o.match_case, |on| {
                let m = app();
                let mut o = m.table.search_options.get();
                o.match_case = on;
                m.set_search_options(o);
            }),
        );
        add(
            &items,
            &toggle("menu.search.word", o.whole_word, |on| {
                let m = app();
                let mut o = m.table.search_options.get();
                o.whole_word = on;
                m.set_search_options(o);
            }),
        );
        separator(&items);
        let history = self.table.search_history.borrow().clone();
        if history.is_empty() {
            add(&items, &item("menu.search.none", false, None, || {}));
        } else {
            for h in history {
                let text = h.clone();
                add(
                    &items,
                    &text_item(&h, true, None, move || {
                        let m = app();
                        m.set_search_text(&text);
                        m.table.focus();
                    }),
                );
            }
            add(&items, &item("menu.search.clear", true, None, || app().clear_search_history()));
        }
        separator(&items);
        add(&items, &item("menu.search.syntax", true, None, spawn_cmd(|m| m.show_help())));
        let fe: FrameworkElement = self.root.cast().unwrap();
        let b: Button = find(&fe, "SearchOptions");
        let target: winui3::Microsoft::UI::Xaml::UIElement = b.cast().unwrap();
        let h = b.ActualHeight().unwrap_or(30.0) as f32;
        let _ = menu.ShowAt2(&target, windows::Foundation::Point { X: 0.0, Y: h });
        *self.context_menu.borrow_mut() = Some(menu);
    }

    /// The dot on the search options button shows when an option is on.
    pub fn update_search_button(&self) {
        let o = self.table.search_options.get();
        let fe: FrameworkElement = self.root.cast().unwrap();
        let dot: FrameworkElement = find(&fe, "SearchOptionsDot");
        let on = o.match_case || o.whole_word;
        let _ = dot.SetVisibility(if on {
            winui3::Microsoft::UI::Xaml::Visibility::Visible
        } else {
            winui3::Microsoft::UI::Xaml::Visibility::Collapsed
        });
        // The dot is only visual: the tooltip and the button's name say which options are on.
        let tip = tr!(match (o.match_case, o.whole_word) {
            (false, false) => "search.options.tip",
            (true, false) => "search.options.tip.case",
            (false, true) => "search.options.tip.word",
            (true, true) => "search.options.tip.both",
        });
        let button: Button = find(&fe, "SearchOptions");
        let _ = winui3::Microsoft::UI::Xaml::Controls::ToolTipService::SetToolTip(&button, &crate::rt::bstr(tip));
        crate::a11y::set_name(&button, if on { tip } else { tr!("search.options") });
    }
}
