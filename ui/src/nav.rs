//! The log tree: Event Viewer's console tree (Custom Views, Windows Logs, Applications and
//! Services Logs, Saved Logs), shown as a flat list of the visible nodes so expanding a
//! folder of hundreds of logs is one list update. A search box filters it instantly; typing
//! in the tree goes there.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use evtcore::channels::{self, ChannelType};
use evtcore::views::CustomView;
use windows::System::VirtualKey;
use windows_collections::IObservableVector;
use windows_core::{HSTRING, IInspectable, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{Control, ListBox, TextBox};
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, Thickness};

use crate::rt::{self, bbox, bstr, unbox_i64};
use crate::strings;
use crate::window::{Main, app};
use crate::xaml::{self, Row, find, visibility};
use crate::{platform, settings};

/// The local root node's key name. Keys are not display text: this one is kept as it was
/// first written, so the folders saved as expanded still match.
const ROOT_KEY: &str = "Event Viewer (Local)";

const CHEVRON_RIGHT: &str = "\u{E76C}";
const CHEVRON_LEFT: &str = "\u{E76B}";
const CHEVRON_DOWN: &str = "\u{E70D}";

/// The arrow before a folder: down when expanded, else pointing the way the text reads.
fn chevron(expanded: bool) -> &'static str {
    match (expanded, strings::rtl()) {
        (true, _) => CHEVRON_DOWN,
        (false, false) => CHEVRON_RIGHT,
        (false, true) => CHEVRON_LEFT,
    }
}

/// What the search box filters the tree by.
fn search_query(search: &TextBox) -> String {
    xaml::text_of(search).trim().to_lowercase()
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Overview,
    Folder,
    CustomViews,
    AdminEvents,
    View(Rc<CustomView>),
    Channel(String),
    SavedLogs,
    SavedLog(String),
    /// Event subscriptions (this computer's only).
    Subscriptions,
}

/// A command shown as a button on a tree row (and in the row's context menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAction {
    Connect,
    Local,
    CreateView,
    ImportView,
    OpenLog,
    Subscribe,
}

impl NodeAction {
    /// Whether the command can be used now: a subscription can be created only when the
    /// Subscriptions page's Create button is enabled.
    pub fn enabled(self) -> bool {
        self != NodeAction::Subscribe || crate::subscriptions::can_create()
    }
}

pub struct Node {
    pub id: i64,
    pub kind: NodeKind,
    pub depth: usize,
    parent: Option<Weak<Node>>,
    pub name: RefCell<String>,
    /// The name used in the node's key when it differs from the one shown (the built-in
    /// folders, whose names are translated): keys stay the same in every language.
    key_name: OnceCell<&'static str>,
    pub children: RefCell<Vec<Rc<Node>>>,
    expanded: Cell<bool>,
    pub channel_type: Cell<ChannelType>,
    pub enabled: Cell<bool>,
    pub count: Cell<Option<u64>>,
    row: OnceCell<Row>,
}

thread_local! {
    static NEXT_ID: Cell<i64> = const { Cell::new(1) };
}

fn vis(v: bool) -> IInspectable {
    bbox(visibility(v))
}

impl Node {
    pub fn new(name: &str, parent: Option<&Rc<Node>>, kind: NodeKind) -> Rc<Node> {
        let id = NEXT_ID.with(|n| {
            let id = n.get();
            n.set(id + 1);
            id
        });
        Rc::new(Node {
            id,
            kind,
            depth: parent.map_or(0, |p| p.depth + 1),
            parent: parent.map(Rc::downgrade),
            name: RefCell::new(name.to_string()),
            key_name: OnceCell::new(),
            children: RefCell::new(Vec::new()),
            expanded: Cell::new(false),
            channel_type: Cell::new(ChannelType::Admin),
            enabled: Cell::new(true),
            count: Cell::new(None),
            row: OnceCell::new(),
        })
    }

    pub fn add(self: &Rc<Self>, name: &str, kind: NodeKind) -> Rc<Node> {
        let n = Node::new(name, Some(self), kind);
        self.children.borrow_mut().push(n.clone());
        n
    }

    /// Adds a built-in folder: `name` is shown, `key_name` identifies it.
    pub fn add_fixed(self: &Rc<Self>, name: &str, key_name: &'static str, kind: NodeKind) -> Rc<Node> {
        let n = self.add(name, kind);
        let _ = n.key_name.set(key_name);
        n
    }

    fn key_name(&self) -> String {
        self.key_name.get().map_or_else(|| self.name(), |k| k.to_string())
    }

    pub fn parent(&self) -> Option<Rc<Node>> {
        self.parent.as_ref().and_then(Weak::upgrade)
    }

    pub fn name(&self) -> String {
        self.name.borrow().clone()
    }

    pub fn is_container(&self) -> bool {
        matches!(self.kind, NodeKind::Folder | NodeKind::CustomViews | NodeKind::SavedLogs | NodeKind::Overview)
    }

    pub fn has_children(&self) -> bool {
        !self.children.borrow().is_empty()
    }

    pub fn expanded(&self) -> bool {
        self.expanded.get()
    }

    pub fn set_expanded(&self, v: bool) {
        if self.expanded.replace(v) != v {
            self.update("Chevron", bstr(chevron(v)));
            self.update("Say", bstr(&self.say()));
        }
    }

    /// The channel name, for channel nodes.
    pub fn channel(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Channel(c) => Some(c),
            _ => None,
        }
    }

    /// A stable key for remembering the node across runs.
    pub fn key(&self) -> String {
        match &self.kind {
            NodeKind::Overview => "overview".into(),
            NodeKind::AdminEvents => "admin".into(),
            NodeKind::Channel(c) => format!("channel:{c}"),
            NodeKind::SavedLog(p) => format!("file:{p}"),
            NodeKind::Subscriptions => "subscriptions".into(),
            NodeKind::View(v) => format!("view:{}", v.file.display()),
            _ => {
                let mut path = self.key_name();
                let mut p = self.parent();
                while let Some(n) = p {
                    path = format!("{}\\{path}", n.key_name());
                    p = n.parent();
                }
                format!("folder:{path}")
            }
        }
    }

    fn glyph(&self) -> &'static str {
        match &self.kind {
            NodeKind::Overview => "\u{E977}",
            NodeKind::Folder | NodeKind::CustomViews | NodeKind::SavedLogs => "\u{E8B7}",
            NodeKind::AdminEvents | NodeKind::View(_) => "\u{E71C}",
            NodeKind::Channel(_) => "\u{E7C3}",
            NodeKind::SavedLog(_) => "\u{E8E5}",
            NodeKind::Subscriptions => "\u{E968}",
        }
    }

    /// The commands that are buttons on the row (two at most): what the folder is for.
    /// Each has its icon and its tooltip.
    pub fn actions(&self) -> Vec<(NodeAction, &'static str, String)> {
        match &self.kind {
            NodeKind::Overview => {
                let mut a = vec![(NodeAction::Connect, "\u{E703}", tr!("tree.act.connect").to_string())];
                // (Only the local root has a fixed key: the other computer's is its name.)
                if self.key_name.get().is_none() {
                    a.push((NodeAction::Local, "\u{E80F}", tr!("tree.act.local").to_string()));
                }
                a
            }
            NodeKind::CustomViews => vec![
                (NodeAction::CreateView, "\u{E710}", tr!("tree.act.createview").to_string()),
                (NodeAction::ImportView, "\u{E8B5}", tr!("tree.act.importview").to_string()),
            ],
            NodeKind::SavedLogs => vec![(NodeAction::OpenLog, "\u{E8E5}", tr!("tree.act.open", key = strings::keys("Ctrl+O")))],
            NodeKind::Subscriptions => vec![(NodeAction::Subscribe, "\u{E710}", tr!("tree.act.subscribe").to_string())],
            _ => Vec::new(),
        }
    }

    fn tip(&self) -> String {
        match &self.kind {
            NodeKind::Channel(c) => {
                let mut tip = format!("{c}\n{}", tr!("tree.tip.type", kind = self.channel_type.get().name()));
                if !self.enabled.get() {
                    tip.push('\n');
                    tip.push_str(tr!("tree.tip.disabled"));
                }
                tip
            }
            NodeKind::SavedLog(p) => p.clone(),
            NodeKind::View(v) if !v.description.is_empty() => v.description.clone(),
            _ => self.name(),
        }
    }

    fn count_text(&self) -> String {
        self.count.get().map(strings::number).unwrap_or_default()
    }

    /// What a screen reader says for the row: the list has no tree semantics of its own, so
    /// the name carries the event count, whether a folder is open, and a disabled log.
    pub fn say(&self) -> String {
        let mut parts = vec![self.name()];
        if let (Some(n), true) = (self.count.get(), self.channel().is_some()) {
            parts.push(trn!("status.events", n));
        }
        if self.has_children() {
            parts.push(tr!(if self.expanded.get() { "tree.expanded" } else { "tree.collapsed" }).to_string());
        }
        if !self.enabled.get() {
            parts.push(tr!("tree.disabled").to_string());
        }
        parts.join(", ")
    }

    pub fn set_count(&self, n: Option<u64>) {
        if self.count.replace(n) != n {
            self.update("Count", bstr(&self.count_text()));
            self.update("Say", bstr(&self.say()));
        }
    }

    pub fn refresh_row(&self) {
        self.update("Name", bstr(&self.name()));
        self.update("Tip", bstr(&self.tip()));
        self.update("Opacity", bbox(if self.enabled.get() { 1.0f64 } else { 0.55 }));
        self.update("ChevronVis", vis(self.has_children()));
        self.update("Say", bstr(&self.say()));
        self.update("Act1On", bbox(self.action_enabled(0)));
        self.update("Act2On", bbox(self.action_enabled(1)));
    }

    fn action_enabled(&self, i: usize) -> bool {
        self.actions().get(i).is_some_and(|(a, ..)| a.enabled())
    }

    fn update(&self, key: &str, value: IInspectable) {
        if let Some(row) = self.row.get() {
            xaml::set(row, key, &value);
        }
    }

    pub fn row(&self) -> &Row {
        self.row.get_or_init(|| {
            let actions = self.actions();
            let act = |i: usize| actions.get(i).map(|(_, glyph, tip)| (*glyph, tip.as_str()));
            xaml::row(&[
                ("Act1", bstr(act(0).map_or("", |a| a.0))),
                ("Act1Tip", bstr(act(0).map_or("", |a| a.1))),
                ("Act1Vis", vis(act(0).is_some())),
                ("Act1On", bbox(self.action_enabled(0))),
                ("Act2", bstr(act(1).map_or("", |a| a.0))),
                ("Act2Tip", bstr(act(1).map_or("", |a| a.1))),
                ("Act2Vis", vis(act(1).is_some())),
                ("Act2On", bbox(self.action_enabled(1))),
                ("Id", bbox(self.id)),
                ("Name", bstr(&self.name())),
                ("Indent", bbox(Thickness { Left: self.depth as f64 * 14.0, Top: 0.0, Right: 0.0, Bottom: 0.0 })),
                ("Chevron", bstr(chevron(self.expanded.get()))),
                ("Say", bstr(&self.say())),
                ("ChevronVis", vis(self.has_children())),
                ("Glyph", bstr(self.glyph())),
                ("Count", bstr(&self.count_text())),
                ("Opacity", bbox(if self.enabled.get() { 1.0f64 } else { 0.55 })),
                ("Tip", bstr(&self.tip())),
            ])
        })
    }

    pub fn item(&self) -> IInspectable {
        self.row().cast().expect("row is inspectable")
    }

    fn sort_children(&self) {
        self.children.borrow_mut().sort_by(|a, b| crate::platform::compare_text(&a.name(), &b.name()));
        for c in self.children.borrow().iter() {
            if matches!(c.kind, NodeKind::Folder) {
                c.sort_children();
            }
        }
    }

    pub fn walk(self: &Rc<Self>, f: &mut impl FnMut(&Rc<Node>)) {
        f(self);
        for c in self.children.borrow().iter() {
            c.walk(f);
        }
    }
}

/// A channel: its name, type, enabled state, and where it goes under "Applications and
/// Services Logs" (folders, then its name there).
pub type ChannelEntry = (String, ChannelType, bool, Vec<String>);

pub struct Nav {
    pub list: ListBox,
    pub search: TextBox,
    pub items: IObservableVector<IInspectable>,
    pub root: RefCell<Option<Rc<Node>>>,
    pub flat: RefCell<Vec<Rc<Node>>>,
    pub selected: RefCell<Option<Rc<Node>>>,
    pub suppress: Cell<bool>,
    pub channels: RefCell<Vec<ChannelEntry>>,
    pub saved_logs: RefCell<Vec<String>>,
    pub show_trace: Cell<bool>,
    pub hide_empty: Cell<bool>,
    pub admin_events: RefCell<Option<Rc<Node>>>,
    pub custom_views: RefCell<Option<Rc<Node>>>,
    pub saved: RefCell<Option<Rc<Node>>>,
    /// The character a numpad +, - or * the tree has used will also send: not typed.
    numpad: Cell<u16>,
    /// The first half of a character typed as two UTF-16 units, waiting for the second.
    high: Cell<u16>,
    /// The search the rows were last built for.
    query: RefCell<String>,
}

impl Nav {
    pub fn new(fe: &FrameworkElement) -> Nav {
        Nav {
            list: find(fe, "Tree"),
            search: find(fe, "TreeSearch"),
            items: IObservableVector::<IInspectable>::from(Vec::new()),
            root: RefCell::new(None),
            flat: RefCell::new(Vec::new()),
            selected: RefCell::new(None),
            suppress: Cell::new(false),
            channels: RefCell::new(Vec::new()),
            saved_logs: RefCell::new(settings::get_list(settings::key::SAVED_LOGS)),
            show_trace: Cell::new(settings::get_bool(settings::key::SHOW_ANALYTIC, false)),
            hide_empty: Cell::new(settings::get_bool(settings::key::HIDE_EMPTY, false)),
            admin_events: RefCell::new(None),
            custom_views: RefCell::new(None),
            saved: RefCell::new(None),
            numpad: Cell::new(0),
            high: Cell::new(0),
            query: RefCell::new(String::new()),
        }
    }

    pub fn node_from(&self, source: &IInspectable) -> Option<Rc<Node>> {
        let fe: FrameworkElement = source.cast().ok()?;
        let row: Row = fe.DataContext().ok()?.cast().ok()?;
        let id = unbox_i64(&xaml::get(&row, "Id")?)?;
        self.flat.borrow().iter().find(|n| n.id == id).cloned()
    }

    pub fn selected(&self) -> Option<Rc<Node>> {
        self.selected.borrow().clone()
    }

    pub fn find_key(&self, key: &str) -> Option<Rc<Node>> {
        let root = self.root.borrow().clone()?;
        let mut found = None;
        root.walk(&mut |n| {
            if found.is_none() && n.key() == key {
                found = Some(n.clone());
            }
        });
        found
    }

    pub fn find_channel(&self, channel: &str) -> Option<Rc<Node>> {
        let root = self.root.borrow().clone()?;
        let mut found = None;
        root.walk(&mut |n| {
            if found.is_none() && n.channel().is_some_and(|c| c.eq_ignore_ascii_case(channel)) {
                found = Some(n.clone());
            }
        });
        found
    }

    /// The Admin channels that are enabled: what "Administrative Events" reads.
    pub fn admin_channels(&self) -> Vec<String> {
        self.channels.borrow().iter().filter(|(_, t, e, _)| *t == ChannelType::Admin && *e).map(|(n, ..)| n.clone()).collect()
    }

    /// The enabled Admin and Operational channels: the logs a subscription can forward to.
    pub fn forwarding_logs(&self) -> Vec<String> {
        let mut logs: Vec<String> = self
            .channels
            .borrow()
            .iter()
            .filter(|(_, t, e, _)| matches!(t, ChannelType::Admin | ChannelType::Operational) && *e)
            .map(|(n, ..)| n.clone())
            .collect();
        logs.sort_by(|a, b| crate::platform::compare_text(a, b));
        logs
    }
}

impl Main {
    /// Runs a tree row's button.
    pub fn node_action(&self, action: NodeAction) {
        rt::spawn(async move {
            let m = app();
            match action {
                NodeAction::Connect => m.connect().await,
                NodeAction::Local => m.connect_local().await,
                NodeAction::CreateView => m.create_custom_view().await,
                NodeAction::ImportView => m.import_view().await,
                NodeAction::OpenLog => m.open_saved_log().await,
                NodeAction::Subscribe => m.create_subscription().await,
            }
        });
    }

    pub fn wire_tree(&self) -> windows_core::Result<()> {
        let nav = &self.nav;
        nav.list.SetItemsSource(&nav.items)?;
        nav.list
            .SelectionChanged(|_, _| {
                let m = app();
                if m.nav.suppress.get() {
                    return Ok(());
                }
                let idx = m.nav.list.SelectedIndex().unwrap_or(-1);
                let node = (idx >= 0).then(|| m.nav.flat.borrow().get(idx as usize).cloned()).flatten();
                if let Some(node) = node {
                    let same = m.nav.selected().is_some_and(|s| Rc::ptr_eq(&s, &node));
                    if !same {
                        *m.nav.selected.borrow_mut() = Some(node.clone());
                        m.open_node(&node);
                    }
                }
                Ok(())
            })?
            .forget();
        nav.list
            .Tapped(|_, args| {
                let Some(a) = args.as_ref() else { return Ok(()) };
                let src = a.OriginalSource()?;
                let m = app();
                // The parts of a row that do something of their own: its arrow and its buttons.
                if let Some(part) = crate::xaml::ancestor_name(&src, &["Chevron", "Act1", "Act2"])
                    && let Some(node) = m.nav.node_from(&src)
                {
                    match part.as_str() {
                        // Pressing the row selected it; toggling replaces the rows, the focused
                        // one too, so the focus goes back to it.
                        "Chevron" => {
                            m.toggle_node(&node);
                            m.focus_tree();
                        }
                        part => {
                            if let Some((action, ..)) = node.actions().get(if part == "Act1" { 0 } else { 1 })
                                && action.enabled()
                            {
                                m.node_action(*action);
                            }
                        }
                    }
                    a.SetHandled(true)?;
                }
                Ok(())
            })?
            .forget();
        nav.list
            .DoubleTapped(|_, args| {
                let Some(a) = args.as_ref() else { return Ok(()) };
                let m = app();
                if let Some(node) = m.nav.node_from(&a.OriginalSource()?)
                    && node.has_children()
                {
                    m.toggle_node(&node);
                    m.focus_tree();
                }
                Ok(())
            })?
            .forget();
        // The context menu: right-click a node, or Shift+F10 / the Menu key for the selected one.
        nav.list
            .ContextRequested(|_, args| {
                let Some(a) = args.as_ref() else { return Ok(()) };
                let m = app();
                let target: winui3::Microsoft::UI::Xaml::UIElement = m.nav.list.cast()?;
                let mut pos = windows::Foundation::Point::default();
                let pointer = a.TryGetPosition(&target, &mut pos).unwrap_or(false);
                let node = if pointer { a.OriginalSource().ok().and_then(|s| m.nav.node_from(&s)) } else { m.nav.selected() };
                if let Some(node) = node {
                    m.select_node(&node, true);
                    let menu = m.build_tree_menu(&node);
                    let row = m.nav.list.SelectedIndex().ok().filter(|i| *i >= 0).and_then(|i| m.nav.list.ContainerFromIndex(i).ok());
                    match row.and_then(|c| c.cast::<FrameworkElement>().ok()) {
                        Some(row) if !pointer => menu.ShowAt(&row)?,
                        _ => menu.ShowAt2(&target, pos)?,
                    }
                    *m.context_menu.borrow_mut() = Some(menu);
                    a.SetHandled(true)?;
                }
                Ok(())
            })?
            .forget();
        nav.list
            .PreviewKeyDown(|_, args| {
                if let Some(a) = args.as_ref() {
                    app().tree_key(a);
                }
                Ok(())
            })?
            .forget();
        nav.list
            .CharacterReceived(|_, args| {
                if let Some(a) = args.as_ref()
                    && app().tree_char(a.Character()?)
                {
                    a.SetHandled(true)?;
                }
                Ok(())
            })?
            .forget();
        nav.search
            .TextChanged(|_, _| {
                // Not when the rows already show this search (Esc rebuilt them at once):
                // replacing them again would take the focus from the selected row.
                let m = app();
                if search_query(&m.nav.search) != *m.nav.query.borrow() {
                    m.rebuild_flat();
                }
                Ok(())
            })?
            .forget();
        // Before the text box (PreviewKeyDown): it keeps Down for itself unless the caret is at
        // the end of the text.
        nav.search
            .PreviewKeyDown(|_, args| {
                let Some(a) = args.as_ref() else { return Ok(()) };
                let m = app();
                let key = a.Key().unwrap_or_default();
                // (Shift+Down still selects text.)
                if key == VirtualKey::Down && platform::shift_down() {
                    return Ok(());
                }
                match key {
                    VirtualKey::Escape => {
                        let _ = m.nav.search.SetText(&HSTRING::new());
                        // TextChanged comes later: the tree is rebuilt now, so the selected log,
                        // which the search may have hidden, is there to take the focus.
                        m.rebuild_flat();
                        m.focus_tree();
                        a.SetHandled(true)?;
                    }
                    VirtualKey::Enter | VirtualKey::Down => {
                        // Open the first matching log.
                        let first = m.nav.flat.borrow().iter().find(|n| !n.is_container()).cloned();
                        if let Some(n) = first {
                            m.select_node(&n, true);
                        }
                        m.focus_tree();
                        a.SetHandled(true)?;
                    }
                    _ => {}
                }
                Ok(())
            })?
            .forget();
        Ok(())
    }

    fn tree_key(&self, e: &winui3::Microsoft::UI::Xaml::Input::KeyRoutedEventArgs) {
        let key = e.Key().unwrap_or_default();
        // The numpad's +, - and * are the tree's, as in Event Viewer's tree; the character
        // they also send is not typed into the search box (`tree_char`).
        let numpad = match key {
            VirtualKey::Add => '+',
            VirtualKey::Subtract => '-',
            VirtualKey::Multiply => '*',
            _ => '\0',
        };
        self.nav.numpad.set(numpad as u16);
        let Some(node) = self.nav.selected() else { return };
        // The arrow that points into the tree opens a folder; the other one closes it. Which
        // is which follows the reading direction.
        let (open, close) = if strings::rtl() { (VirtualKey::Left, VirtualKey::Right) } else { (VirtualKey::Right, VirtualKey::Left) };
        let folder = node.has_children();
        // Expanding or collapsing replaces the rows, and the focused one with them: the focus
        // goes back to the selected row, or it would leave the tree.
        let toggle = |expand: Option<bool>| {
            if expand.is_none_or(|e| e != node.expanded()) {
                self.toggle_node(&node);
            }
            self.focus_tree();
        };
        let handled = match key {
            VirtualKey::Add | VirtualKey::Subtract => {
                if folder {
                    toggle(Some(key == VirtualKey::Add));
                }
                true
            }
            VirtualKey::Multiply => {
                self.expand_all(&node);
                self.focus_tree();
                true
            }
            k if k == open && folder && !node.expanded() => {
                toggle(Some(true));
                true
            }
            k if k == close && folder && node.expanded() => {
                toggle(Some(false));
                true
            }
            k if k == close => match node.parent() {
                Some(p) => {
                    self.select_node(&p, true);
                    true
                }
                None => false,
            },
            VirtualKey::Enter if folder => {
                toggle(None);
                true
            }
            VirtualKey::Enter => {
                self.table.focus();
                true
            }
            _ => false,
        };
        if handled {
            let _ = e.SetHandled(true);
        }
    }

    /// A character typed in the tree goes into its search box, which takes the focus: typing a
    /// log's name finds it, as it does in Event Viewer's tree. The first character starts a new
    /// search. Returns whether the character was used.
    fn tree_char(&self, unit: u16) -> bool {
        if unit != 0 && self.nav.numpad.replace(0) == unit {
            return true;
        }
        // Ctrl or Alt alone makes a shortcut, not text; both together are AltGr, which types.
        if platform::ctrl_down() != platform::alt_down() {
            return false;
        }
        let text = match unit {
            0xD800..=0xDBFF => {
                self.nav.high.set(unit);
                return true;
            }
            0xDC00..=0xDFFF => String::from_utf16(&[self.nav.high.replace(0), unit]).unwrap_or_default(),
            _ => String::from_utf16_lossy(&[unit]),
        };
        // Enter, Tab, Esc, Backspace and Space stay with the tree.
        if text.is_empty() || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return false;
        }
        let search = &self.nav.search;
        let _ = search.Focus(FocusState::Keyboard);
        let _ = search.SetText(&HSTRING::from(text.as_str()));
        let _ = search.Select(text.encode_utf16().count() as i32, 0);
        true
    }

    /// Numpad *: expands a folder and every folder under it.
    fn expand_all(&self, node: &Rc<Node>) {
        if !node.has_children() {
            return;
        }
        node.walk(&mut |n| {
            if n.has_children() {
                n.set_expanded(true);
            }
        });
        self.rebuild_flat();
        self.announce(&node.say(), "tree", false);
    }

    pub fn focus_tree(&self) {
        // The selected row may be out of view (Esc in the search box shows every log again),
        // and a row out of view has no container to focus.
        let idx = self.nav.list.SelectedIndex().unwrap_or(-1);
        let row = (idx >= 0).then(|| self.nav.flat.borrow().get(idx as usize).map(|n| n.item())).flatten();
        if let Some(row) = row {
            let _ = self.nav.list.ScrollIntoView(&row);
        }
        let _ = self.nav.list.UpdateLayout();
        if idx >= 0
            && let Ok(c) = self.nav.list.ContainerFromIndex(idx).and_then(|c| c.cast::<Control>())
        {
            let _ = c.Focus(FocusState::Programmatic);
            return;
        }
        let _ = self.nav.list.Focus(FocusState::Programmatic);
    }

    /// `focus_tree` once what is happening now is done: a menu closes and gives the focus
    /// back to the row it was opened from, which expanding or collapsing has replaced.
    pub fn focus_tree_later(&self) {
        rt::poster().post(|| app().focus_tree());
    }

    pub fn toggle_node(&self, node: &Rc<Node>) {
        if !node.has_children() {
            return;
        }
        node.set_expanded(!node.expanded());
        self.rebuild_flat();
        self.announce(&node.say(), "tree", false);
    }

    /// Rebuilds the visible rows from the tree, the search text and the view options.
    pub fn rebuild_flat(&self) {
        let Some(root) = self.nav.root.borrow().clone() else { return };
        let query = search_query(&self.nav.search);
        self.nav.query.replace(query.clone());
        let hide_empty = self.nav.hide_empty.get();
        let mut out = Vec::new();
        fn visible(node: &Rc<Node>, hide_empty: bool) -> bool {
            !(hide_empty && node.channel().is_some() && node.count.get() == Some(0))
        }
        fn collect(node: &Rc<Node>, q: &str, hide_empty: bool, out: &mut Vec<Rc<Node>>) -> bool {
            if !visible(node, hide_empty) {
                return false;
            }
            if q.is_empty() {
                out.push(node.clone());
                if node.expanded() {
                    for c in node.children.borrow().iter() {
                        collect(c, q, hide_empty, out);
                    }
                }
                return true;
            }
            let me = node.name().to_lowercase().contains(q) || node.channel().is_some_and(|c| c.to_lowercase().contains(q));
            let at = out.len();
            out.push(node.clone());
            let mut any = false;
            for c in node.children.borrow().iter() {
                any |= collect(c, q, hide_empty, out);
            }
            if !(me || any) || (node.is_container() && !any && node.depth > 0) {
                out.truncate(at);
                return false;
            }
            if any && !node.expanded() {
                node.set_expanded(true);
            }
            true
        }
        collect(&root, &query, hide_empty, &mut out);
        let boxed: Vec<Option<IInspectable>> = out.iter().map(|n| Some(n.item())).collect();
        let selected = self.nav.selected();
        *self.nav.flat.borrow_mut() = out;
        self.nav.suppress.set(true);
        let _ = self.nav.items.ReplaceAll(&boxed);
        if let Some(s) = selected {
            let idx = self.nav.flat.borrow().iter().position(|n| Rc::ptr_eq(n, &s));
            if let Some(i) = idx {
                let _ = self.nav.list.SetSelectedIndex(i as i32);
            }
        }
        self.nav.suppress.set(false);
    }

    /// Selects a node (expanding its parents) and opens it when `open`.
    pub fn select_node(&self, node: &Rc<Node>, open: bool) {
        let mut p = node.parent();
        let mut changed = false;
        while let Some(n) = p {
            if !n.expanded() {
                n.set_expanded(true);
                changed = true;
            }
            p = n.parent();
        }
        if changed {
            self.rebuild_flat();
        }
        let idx = self.nav.flat.borrow().iter().position(|n| Rc::ptr_eq(n, node));
        let Some(idx) = idx else { return };
        let was = self.nav.selected();
        *self.nav.selected.borrow_mut() = Some(node.clone());
        self.nav.suppress.set(true);
        let _ = self.nav.list.SetSelectedIndex(idx as i32);
        let _ = self.nav.list.ScrollIntoView(&node.item());
        self.nav.suppress.set(false);
        if open && !was.is_some_and(|w| Rc::ptr_eq(&w, node)) {
            self.open_node(node);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Building the tree
    // -----------------------------------------------------------------------------------------

    pub async fn load_tree(&self) {
        let session = self.session();
        self.set_status(tr!("status.reading"));
        let s = session.clone();
        let channels = rt::background(move || {
            let names = channels::list(&s).unwrap_or_default();
            let infos: Vec<(String, channels::TreeInfo)> = names
                .into_iter()
                .map(|n| {
                    let i = channels::tree_info(&s, &n).unwrap_or(channels::TreeInfo {
                        kind: ChannelType::Operational,
                        enabled: true,
                        ..Default::default()
                    });
                    (n, i)
                })
                .collect();
            // Filed the way Event Viewer files them: under the publisher that declares each.
            let paths = channels::tree_paths(&s, &infos);
            infos.into_iter().zip(paths).map(|((n, i), p)| (n, i.kind, i.enabled, p)).collect::<Vec<_>>()
        })
        .await;
        *self.nav.channels.borrow_mut() = channels;
        self.build_tree();
        self.set_status_quiet("");
        self.load_counts();
    }

    /// (Re)builds every node from the channel list, the custom views and the saved logs,
    /// keeping the expanded folders and the selection.
    pub fn build_tree(&self) {
        let old_root = self.nav.root.borrow().clone();
        let mut expanded: Vec<String> = Vec::new();
        if let Some(r) = &old_root {
            r.walk(&mut |n| {
                if n.expanded() {
                    expanded.push(n.key());
                }
            });
        } else {
            expanded = settings::get_list(settings::key::EXPANDED_NODES);
            if expanded.is_empty() {
                expanded = vec!["overview".into(), format!("folder:{ROOT_KEY}\\Windows Logs")];
            }
        }
        // The selected node, then its parents: the nearest one still there is selected again.
        let mut selected_keys: Vec<String> = Vec::new();
        let mut s = self.nav.selected();
        while let Some(n) = s {
            selected_keys.push(n.key());
            s = n.parent();
        }
        let counts: HashMap<String, Option<u64>> = {
            let mut m = HashMap::new();
            if let Some(r) = &old_root {
                r.walk(&mut |n| {
                    m.insert(n.key(), n.count.get());
                });
            }
            m
        };

        let session = self.session();
        let root_name = match &session.computer {
            Some(c) => tr!("nav.root.remote", computer = c),
            None => tr!("nav.root.local").to_string(),
        };
        let root = Node::new(&root_name, None, NodeKind::Overview);
        if session.computer.is_none() {
            let _ = root.key_name.set(ROOT_KEY);
        }
        let custom = root.add_fixed(tr!("nav.customviews"), "Custom Views", NodeKind::CustomViews);
        let windows = root.add_fixed(tr!("nav.windowslogs"), "Windows Logs", NodeKind::Folder);
        let apps = root.add_fixed(tr!("nav.appslogs"), "Applications and Services Logs", NodeKind::Folder);
        let saved = root.add_fixed(tr!("nav.savedlogs"), "Saved Logs", NodeKind::SavedLogs);
        // Subscriptions are the collector's: the computer the app runs on.
        if session.computer.is_none() {
            root.add_fixed(tr!("nav.subscriptions"), "Subscriptions", NodeKind::Subscriptions);
        }

        // Custom views: groups (Server Roles), the built-in view, then the user's.
        let views = evtcore::views::load_all();
        let mut groups: HashMap<String, Rc<Node>> = HashMap::new();
        for v in views.iter().filter(|v| v.group.is_some()) {
            let g = v.group.clone().unwrap();
            let parent = groups.entry(g.clone()).or_insert_with(|| custom.add(&g, NodeKind::Folder)).clone();
            parent.add(&v.name, NodeKind::View(Rc::new(v.clone())));
        }
        let admin = custom.add(tr!("nav.adminevents"), NodeKind::AdminEvents);
        let mut user_views: Vec<Rc<Node>> = Vec::new();
        for v in views.into_iter().filter(|v| v.group.is_none()) {
            let n = Node::new(&v.name.clone(), Some(&custom), NodeKind::View(Rc::new(v)));
            user_views.push(n);
        }
        user_views.sort_by(|a, b| crate::platform::compare_text(&a.name(), &b.name()));
        custom.children.borrow_mut().extend(user_views);

        let show_trace = self.nav.show_trace.get();
        let channels = self.nav.channels.borrow().clone();
        for name in channels::WINDOWS_LOGS {
            if let Some((n, t, e, _)) = channels.iter().find(|(c, ..)| c.eq_ignore_ascii_case(name)) {
                let node = windows.add(&channels::display_name(n), NodeKind::Channel(n.clone()));
                node.channel_type.set(*t);
                node.enabled.set(*e);
            }
        }
        let mut folders: HashMap<String, Rc<Node>> = HashMap::new();
        for (name, kind, enabled, path) in &channels {
            if channels::WINDOWS_LOGS.iter().any(|w| w.eq_ignore_ascii_case(name)) || path.is_empty() {
                continue;
            }
            if kind.is_trace() && !show_trace {
                continue;
            }
            let mut parent = apps.clone();
            let mut key = String::new();
            for part in &path[..path.len() - 1] {
                key.push('\\');
                key.push_str(&part.to_lowercase());
                parent = match folders.get(&key) {
                    Some(f) => f.clone(),
                    None => {
                        let f = parent.add(part, NodeKind::Folder);
                        folders.insert(key.clone(), f.clone());
                        f
                    }
                };
            }
            let leaf = parent.add(path.last().unwrap(), NodeKind::Channel(name.clone()));
            leaf.channel_type.set(*kind);
            leaf.enabled.set(*enabled);
        }
        apps.sort_children();

        for path in self.nav.saved_logs.borrow().iter() {
            let name = std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            saved.add(&name, NodeKind::SavedLog(path.clone()));
        }

        root.walk(&mut |n| {
            if expanded.contains(&n.key()) {
                n.expanded.set(true);
            }
            if let Some(c) = counts.get(&n.key()) {
                n.count.set(*c);
            }
        });
        root.expanded.set(true);

        *self.nav.admin_events.borrow_mut() = Some(admin);
        *self.nav.custom_views.borrow_mut() = Some(custom);
        *self.nav.saved.borrow_mut() = Some(saved);
        *self.nav.root.borrow_mut() = Some(root.clone());
        *self.nav.selected.borrow_mut() = None;
        self.rebuild_flat();
        if let Some((i, n)) = selected_keys.iter().enumerate().find_map(|(i, k)| self.nav.find_key(k).map(|n| (i, n))) {
            self.select_node(&n, false);
            // A folder's list shows the old nodes: open it again. So too a parent selected
            // in place of a node that is gone (an analytic log, once they are hidden).
            if i > 0 || self.overview.panel.get() == crate::overview::Panel::Folder {
                self.open_node(&n);
            }
        }
    }

    /// Reads every log's record count in the background and shows it next to the log.
    pub fn load_counts(&self) {
        let session = self.session();
        let names: Vec<String> = self.nav.channels.borrow().iter().map(|c| c.0.clone()).collect();
        let poster = self.poster.clone();
        std::thread::spawn(move || {
            let mut batch = Vec::new();
            let mut last = std::time::Instant::now();
            for n in names {
                let count = channels::log_info(&session, &n, false).ok().map(|i| i.records);
                batch.push((n, count));
                if last.elapsed() > std::time::Duration::from_millis(250) {
                    let b = std::mem::take(&mut batch);
                    poster.post(move || app().apply_counts(b, false));
                    last = std::time::Instant::now();
                }
            }
            poster.post(move || app().apply_counts(batch, true));
        });
    }

    fn apply_counts(&self, counts: Vec<(String, Option<u64>)>, last: bool) {
        let Some(root) = self.nav.root.borrow().clone() else { return };
        let map: HashMap<String, Option<u64>> = counts.into_iter().map(|(n, c)| (n.to_lowercase(), c)).collect();
        root.walk(&mut |n| {
            if let Some(c) = n.channel()
                && let Some(v) = map.get(&c.to_lowercase())
            {
                n.set_count(*v);
            }
        });
        if last && self.nav.hide_empty.get() {
            self.rebuild_flat();
        }
    }

    pub fn update_count(&self, channel: &str, count: u64) {
        if let Some(n) = self.nav.find_channel(channel) {
            n.set_count(Some(count));
        }
    }

    pub fn add_saved_log(&self, path: &str) -> Option<Rc<Node>> {
        {
            let mut logs = self.nav.saved_logs.borrow_mut();
            if !logs.iter().any(|p| p.eq_ignore_ascii_case(path)) {
                logs.push(path.to_string());
            }
            settings::set_list(settings::key::SAVED_LOGS, &logs);
        }
        self.build_tree();
        self.nav.find_key(&format!("file:{path}"))
    }

    pub fn remove_saved_log(&self, path: &str) {
        {
            let mut logs = self.nav.saved_logs.borrow_mut();
            logs.retain(|p| !p.eq_ignore_ascii_case(path));
            settings::set_list(settings::key::SAVED_LOGS, &logs);
        }
        self.build_tree();
    }

    pub fn save_nav_settings(&self) {
        let Some(root) = self.nav.root.borrow().clone() else { return };
        let mut expanded = Vec::new();
        root.walk(&mut |n| {
            if n.expanded() && n.has_children() {
                expanded.push(n.key());
            }
        });
        settings::set_list(settings::key::EXPANDED_NODES, &expanded);
        if let Some(s) = self.nav.selected() {
            settings::set(settings::key::LAST_NODE, &s.key());
        }
        settings::set_bool(settings::key::SHOW_ANALYTIC, self.nav.show_trace.get());
        settings::set_bool(settings::key::HIDE_EMPTY, self.nav.hide_empty.get());
    }
}
