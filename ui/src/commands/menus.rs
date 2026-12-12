//! The menus: the toolbar's More menu, the preview pane's (filter by this event, and its
//! command bar's "…" menu),
//! the context menus (log tree, event list, column headers) and the search box's menu. There
//! is no menu bar: every command is where it applies (see docs/ARCHITECTURE.md, "Where the
//! commands are"). Menu texts are string-table keys; `&` in a text marks its access key.

use super::CopyFormat;
use crate::nav::{Node, NodeAction, NodeKind};
use crate::overview::Panel;
use crate::platform::{self};
use crate::rt::{self, Local};
use crate::strings;
use crate::table::{Base, Col, add_column};
use crate::window::{Main, app};
use crate::xaml::find;
use evtcore::EventRecord;
use std::rc::Rc;
use windows_collections::IVector;
use windows_core::{HSTRING, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{
    AppBarButton, AppBarSeparator, Button, Control, ICommandBarElement, MenuFlyout, MenuFlyoutItem, MenuFlyoutItemBase,
    MenuFlyoutSeparator, MenuFlyoutSubItem, ToggleMenuFlyoutItem,
};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, UIElement};

/// A new menu and its list of items.
pub(crate) fn menu() -> (MenuFlyout, IVector<MenuFlyoutItemBase>) {
    let menu = MenuFlyout::new().expect("menu");
    let items = menu.Items().expect("menu items");
    (menu, items)
}

/// Opens a menu under the button it belongs to.
pub(crate) fn show_under(button: &Button, menu: &MenuFlyout) {
    let target: UIElement = button.cast().unwrap();
    let h = button.ActualHeight().unwrap_or(30.0) as f32;
    let _ = menu.ShowAt2(&target, windows::Foundation::Point { X: 0.0, Y: h });
}

/// Gives a menu item, sub menu or button the access key that `strings::access` found.
fn set_access(e: &impl Interface, access: Option<String>) {
    if let (Some(a), Ok(e)) = (access, e.cast::<UIElement>()) {
        let _ = e.SetAccessKey(&HSTRING::from(a));
    }
}

/// A menu item whose text is the string `key`. In the string, `&` comes before the access
/// key: the letter that chooses the item while its menu is open. `accelerator` is the shortcut shown beside it, named as the language names keys.
fn item(key: &str, enabled: bool, accelerator: Option<&str>, action: impl Fn() + 'static) -> MenuFlyoutItem {
    let (text, access) = strings::access(key);
    let i = text_item(&text, enabled, accelerator, action);
    set_access(&i, access);
    i
}

/// A menu item whose text has values in it ("Show Only Event ID 7036").
fn item_with(key: &str, args: &[(&str, &dyn std::fmt::Display)], action: impl Fn() + 'static) -> MenuFlyoutItem {
    let (text, access) = strings::access_with(key, args);
    let i = text_item(&text, true, None, action);
    set_access(&i, access);
    i
}

/// A menu item with text that is not from the string table (a column, a recent search).
pub(crate) fn text_item(text: &str, enabled: bool, accelerator: Option<&str>, action: impl Fn() + 'static) -> MenuFlyoutItem {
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
    set_access(&t, access);
    t
}

pub(crate) fn text_toggle(text: &str, on: bool, action: impl Fn(bool) + 'static) -> ToggleMenuFlyoutItem {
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

pub(crate) fn add(items: &IVector<MenuFlyoutItemBase>, i: &impl Interface) {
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
    set_access(&s, access);
    let items = s.Items().expect("sub items");
    (s, items)
}

/// The quick filters from an event: show only its ID, only its source, hide its ID.
fn add_quick_filters(items: &IVector<MenuFlyoutItemBase>, e: &EventRecord) {
    add(items, &item_with("menu.event.onlyid.n", &[("id", &e.event_id)], || app().quick_filter(0)));
    add(items, &item_with("menu.event.onlysource.n", &[("source", &e.provider)], || app().quick_filter(1)));
    add(items, &item_with("menu.event.hideid.n", &[("id", &e.event_id)], || app().quick_filter(2)));
}

/// Events Around This Time: in the open log or view, or in the Windows Logs.
fn around_menu() -> MenuFlyoutSubItem {
    let (around, items) = sub("menu.event.around");
    add(&items, &item("menu.event.around.current", true, None, || app().events_around(false)));
    add(&items, &item("menu.event.around.windows", true, None, || app().events_around(true)));
    around
}

fn spawn_cmd<F: std::future::Future<Output = ()> + 'static>(f: fn(Rc<Main>) -> F) -> impl Fn() + 'static {
    move || rt::spawn(f(app()))
}

/// A command on a subscription, started with the app and the subscription's name.
type Command = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

impl Main {
    /// Enables the toolbar's buttons for what is open.
    pub fn update_log_commands(&self) {
        let table = self.overview.panel.get() == Panel::Table && self.current().is_some();
        for name in ["FilterButton", "SaveButton", "PropertiesButton", "LiveButton"] {
            let _ = find::<Button>(&self.root, name).SetIsEnabled(table);
        }
        self.update_filter_commands();
        self.update_event_commands();
    }

    pub fn update_filter_commands(&self) {
        let filtered = self.current().is_some_and(|c| c.is_filtered());
        let _ = find::<Button>(&self.root, "ClearFilterButton").SetIsEnabled(filtered);
    }

    /// The preview pane's menu commands need an event: the filter button and those in the
    /// command bar's "…" menu.
    pub fn update_event_commands(&self) {
        let any = self.table.selected_event.get().is_some();
        let v = &self.preview.view;
        let _ = v.filter.SetIsEnabled(any);
        if let Ok(list) = v.bar.SecondaryCommands() {
            for c in list.into_iter().filter_map(|c| c.cast::<Control>().ok()) {
                let _ = c.SetIsEnabled(any);
            }
        }
    }

    /// The commands on the event shown that the preview pane has no button for, in its command
    /// bar's "…" menu, which also takes the buttons that do not fit.
    pub fn fill_event_bar(&self) {
        let Ok(list) = self.preview.view.bar.SecondaryCommands() else { return };
        let bar_item = |key: &str, action: fn()| -> Option<ICommandBarElement> {
            let b = AppBarButton::new().ok()?;
            let (text, access) = strings::access(key);
            let _ = b.SetLabel(&HSTRING::from(text));
            set_access(&b, access);
            rt::keep(b.Click(move |_, _| {
                action();
                Ok(())
            }));
            b.cast().ok()
        };
        // Copy, in the formats the Copy button does not use, as a menu of its own. (Named apart
        // from the Copy button, which can be in this menu too.)
        if let Some(copy) = bar_item("menu.event.copyas", || {}) {
            let (menu, items) = menu();
            for (label, fmt) in [
                ("menu.event.copy.xml", CopyFormat::Xml),
                ("menu.event.copy.json", CopyFormat::Json),
                ("menu.event.copy.message", CopyFormat::Message),
            ] {
                add(&items, &item(label, true, None, move || app().copy_events(fmt)));
            }
            if let Ok(b) = copy.cast::<Button>() {
                let _ = b.SetFlyout(&menu);
            }
            let _ = list.Append(&copy);
        }
        if let Some(b) = bar_item("menu.file.saveselected", || rt::spawn(async { app().save_events(true).await })) {
            let _ = list.Append(&b);
        }
        if let Some(s) = AppBarSeparator::new().ok().and_then(|s| s.cast::<ICommandBarElement>().ok()) {
            let _ = list.Append(&s);
        }
        if let Some(b) = bar_item("menu.event.attachtask", || rt::spawn(app().attach_task_to_event())) {
            let _ = list.Append(&b);
        }
    }

    /// Opens a menu under the button it belongs to.
    pub fn show_menu_under(&self, button: &Button, menu: MenuFlyout) {
        show_under(button, &menu);
        *self.context_menu.borrow_mut() = Some(menu);
    }

    /// The toolbar's More button: the commands on the open log or view that have no button
    /// of their own. (Those on the selected event are the preview pane's.)
    pub fn show_more_menu(&self) {
        let (menu, items) = menu();
        let cur = self.current();
        let table = self.overview.panel.get() == Panel::Table && cur.is_some();
        let channel = cur.as_ref().is_some_and(|c| matches!(c.base, Base::Channel(_)));
        let view = self.nav.selected().is_some_and(|n| matches!(n.kind, NodeKind::View(_)));
        add(&items, &item("menu.action.createview", true, None, spawn_cmd(|m| m.create_custom_view())));
        if view {
            add(&items, &item("menu.action.editview", true, None, spawn_cmd(|m| m.edit_view())));
            add(&items, &item("menu.action.exportview", true, None, spawn_cmd(|m| m.export_view())));
            add(&items, &item("menu.action.deleteview", true, None, spawn_cmd(|m| m.delete_view())));
        }
        separator(&items);
        add(&items, &item("menu.action.clearlog", channel, None, spawn_cmd(|m| m.clear_log())));
        add(&items, &item("menu.action.attachtask", channel, None, spawn_cmd(|m| m.attach_task_to_log())));
        separator(&items);
        add(&items, &item("menu.view.columns", table, None, spawn_cmd(|m| m.choose_columns())));
        if !self.is_elevated {
            separator(&items);
            add(&items, &item("menu.file.elevate", true, None, || app().elevate()));
        }
        self.show_menu_under(&find(&self.root, "MoreButton"), menu);
    }

    /// The preview pane's filter button's menu, filled as it opens: the quick filters from the
    /// event shown.
    pub fn fill_event_filter_menu(&self, menu: &MenuFlyout) {
        let Ok(items) = menu.Items() else { return };
        let _ = items.Clear();
        if let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) {
            add_quick_filters(&items, &e);
            separator(&items);
            add(&items, &around_menu());
        }
    }

    pub fn build_tree_menu(&self, node: &Rc<Node>) -> MenuFlyout {
        let (menu, items) = menu();
        if node.has_children() {
            let n = Local::new(node.clone());
            add(
                &items,
                &item(if node.expanded() { "menu.tree.collapse" } else { "menu.tree.expand" }, true, None, move || {
                    let m = app();
                    m.toggle_node(n.get());
                    m.focus_tree_later();
                }),
            );
        }
        match &node.kind {
            NodeKind::Channel(c) => {
                add(&items, &item("menu.action.filter", true, None, spawn_cmd(|m| m.filter_current())));
                add(&items, &item("menu.action.createview", true, None, spawn_cmd(|m| m.create_custom_view())));
                add(&items, &item("menu.file.saveall", true, None, spawn_cmd(|m| m.save_events(false))));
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
                add(&items, &item("menu.file.saveall", true, None, spawn_cmd(|m| m.save_events(false))));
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
                add(&items, &item("menu.file.saveall", true, None, spawn_cmd(|m| m.save_events(false))));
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
                if self.session().computer.is_some() {
                    add(&items, &item("menu.file.local", true, None, spawn_cmd(|m| m.connect_local())));
                }
            }
            NodeKind::Subscriptions => {
                add(&items, &item("menu.subs.create", NodeAction::Subscribe.enabled(), None, spawn_cmd(|m| m.create_subscription())));
            }
            NodeKind::Folder => {}
        }
        separator(&items);
        add(&items, &item("menu.action.refresh", true, Some("F5"), || app().refresh()));
        menu
    }

    /// The commands on one subscription: the row's context menu and its More button.
    pub fn subscription_menu(&self, name: &str, enabled: bool) -> MenuFlyout {
        let (menu, items) = menu();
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

    /// The event list's context menu: every command on the selected events. (The preview
    /// pane has them as buttons, its filter button's menu and its command bar's "…" menu.)
    pub fn build_event_menu(&self) -> MenuFlyout {
        let (menu, items) = menu();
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
        add(&items, &item("menu.file.saveselected", any, None, spawn_cmd(|m| m.save_events(true))));
        separator(&items);
        if let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) {
            add_quick_filters(&items, &e);
            add(&items, &around_menu());
            add(&items, &item("menu.event.attachtask", true, None, spawn_cmd(|m| m.attach_task_to_event())));
            separator(&items);
            add(&items, &item("menu.event.copilot", true, None, || app().ask_copilot()));
            add(&items, &item("menu.event.web", true, None, || app().search_web()));
        }
        menu
    }

    pub fn build_columns_menu(&self) -> MenuFlyout {
        let (menu, items) = menu();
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
            add_column(&mut cols, c);
        } else if cols.len() > 1 {
            cols.retain(|s| s.col != c);
        }
        self.set_columns(cols);
    }

    pub(crate) async fn choose_columns(self: Rc<Self>) {
        let current = self.table.columns.borrow().clone();
        if let Some(cols) = self.dialogs.columns(&current).await {
            self.set_columns(cols);
        }
    }
}

impl Main {
    pub fn show_search_menu(&self) {
        let (menu, items) = menu();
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
        self.show_menu_under(&find(&self.root, "SearchOptions"), menu);
    }

    /// The dot on the search options button shows when an option is on.
    pub fn update_search_button(&self) {
        let o = self.table.search_options.get();
        let dot: FrameworkElement = find(&self.root, "SearchOptionsDot");
        let on = o.match_case || o.whole_word;
        let _ = dot.SetVisibility(crate::xaml::visibility(on));
        // The dot is only visual: the tooltip and the button's name say which options are on.
        let tip = tr!(match (o.match_case, o.whole_word) {
            (false, false) => "search.options.tip",
            (true, false) => "search.options.tip.case",
            (false, true) => "search.options.tip.word",
            (true, true) => "search.options.tip.both",
        });
        let button: Button = find(&self.root, "SearchOptions");
        let _ = winui3::Microsoft::UI::Xaml::Controls::ToolTipService::SetToolTip(&button, &crate::rt::bstr(tip));
        crate::a11y::set_name(&button, if on { tip } else { tr!("search.options") });
    }
}
