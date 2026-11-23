//! The panels other than the event list: the Overview and Summary page (the root node) and
//! the folder view (the logs in a folder, with their sizes), plus opening tree nodes.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use evtcore::channels::{self, ChannelType};
use evtcore::{Target, time};
use windows_collections::IObservableVector;
use windows_core::{IInspectable, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{Grid, ListBox, ScrollViewer};
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

use crate::nav::{Node, NodeKind, thousands};
use crate::rt::{self, bbox, bstr};
use crate::settings;
use crate::strings;
use crate::table::{Base, Current};
use crate::window::{Main, app};
use crate::xaml::{self, Row, esc, find, load};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    None,
    Table,
    Folder,
    Overview,
    Subscriptions,
}

pub struct Overview {
    pub panel: Cell<Panel>,
    folder_panel: Grid,
    overview_panel: ScrollViewer,
    folder_list: RefCell<Option<ListBox>>,
    folder_items: IObservableVector<IInspectable>,
    folder_nodes: RefCell<Vec<(Rc<Node>, Row)>>,
    folder_version: Cell<u64>,
    summary_version: Cell<u64>,
    top: RefCell<Vec<SummaryRow>>,
    /// What the Overview was last drawn from, and for which width (`overview_layout`): it
    /// is drawn again when the width asks for another layout.
    data: RefCell<Option<(Vec<SummaryRow>, Rc<crate::history::History>)>>,
    layout: Cell<(usize, bool)>,
}

/// The Overview's widths (DIPs, at the standard text size): from `TILES_6` the six tiles
/// are in one line, from `TILES_3` three to a line, from `TILES_2` two; and below `TABLES`
/// the tables' rows are stacked (a table's columns no longer have room).
const TILES_6: f64 = 950.0;
const TILES_3: f64 = 520.0;
const TILES_2: f64 = 300.0;
const TABLES: f64 = 780.0;

/// A row of a table in a narrow page: its icon, its main text with a short text at the end
/// of the line, and the other cells on lines of their own under it.
#[allow(clippy::too_many_arguments)]
pub fn stacked_row(name: &str, say: &str, help: &str, glyph: &str, brush: &str, primary: &str, aside: &str, lines: &[&str]) -> String {
    let lines: String = lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| {
            format!(
                r#"<TextBlock Text="{l}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" TextTrimming="CharacterEllipsis"
                              Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" ToolTipService.ToolTip="{l}" />"#,
                l = esc(l)
            )
        })
        .collect();
    format!(
        r#"<Button x:Name="{name}" Style="{{StaticResource HeaderButton}}" FontSize="13" Padding="10,5,8,6" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch"
                AutomationProperties.Name="{say}"{help}>
            <Grid ColumnSpacing="10">
                <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" MinWidth="20" /><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="12" Foreground="{{ThemeResource {brush}}}" />
                <TextBlock Grid.Column="1" Text="{primary}" TextTrimming="CharacterEllipsis" ToolTipService.ToolTip="{primary}" />
                <TextBlock Grid.Column="2" Text="{aside}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" VerticalAlignment="Center"
                           Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                <StackPanel Grid.Row="1" Grid.Column="1" Grid.ColumnSpan="2">{lines}</StackPanel>
            </Grid>
        </Button>"#,
        say = esc(say),
        help = if help.is_empty() { String::new() } else { format!(r#" AutomationProperties.HelpText="{help}""#) },
        glyph = esc(glyph),
        primary = esc(primary),
        aside = esc(aside),
    )
}

#[derive(Clone, Debug)]
struct SummaryRow {
    class: usize,
    event_id: u16,
    provider: String,
    channel: String,
    counts: [u64; 3],
}

/// The folder view. `{W1}`… are the column widths, which follow the system's text size.
const FOLDER: &str = include_str!("markup/folder_view.xaml");

/// A log saved by Windows XP or Server 2003 (.evt). Windows no longer reads them, and says
/// only "The request is not supported", so they are refused with a message that says why.
fn is_old_log_file(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("evt"))
}

/// A file's name without its folder, for dialog titles.
fn file_name(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// A file size as Windows writes it.
pub fn size_text(bytes: u64) -> String {
    strings::size(bytes)
}

/// The name of a summary class: the levels 1 to 4, then 5 Audit Success and 6 Audit Failure.
fn class_name(class: usize) -> &'static str {
    match class {
        5 => strings::level(6),
        6 => strings::level(7),
        c => strings::level(c),
    }
}

/// What a screen reader says for a row of the folder view.
fn folder_row_name(name: &str, kind: &str, count: &str, size: &str, modified: &str) -> String {
    let mut parts = vec![name.to_string(), kind.to_string()];
    if !count.is_empty() {
        parts.push(tr!("folder.say.count", count = count));
    }
    if !size.is_empty() {
        parts.push(size.to_string());
    }
    if !modified.is_empty() {
        parts.push(tr!("folder.say.modified", time = modified));
    }
    parts.join(", ")
}

const CLASS_GLYPHS: [&str; 7] = ["", "\u{EB90}", "\u{E783}", "\u{E7BA}", "\u{E946}", "\u{E8FB}", "\u{E711}"];
const CLASS_BRUSHES: [&str; 7] = [
    "",
    "SystemFillColorCriticalBrush",
    "SystemFillColorCriticalBrush",
    "SystemFillColorCautionBrush",
    "InfoBrush",
    "SystemFillColorSuccessBrush",
    "SystemFillColorCriticalBrush",
];

impl Overview {
    pub fn new(fe: &FrameworkElement) -> Overview {
        Overview {
            panel: Cell::new(Panel::None),
            folder_panel: find(fe, "FolderPanel"),
            overview_panel: find(fe, "OverviewPanel"),
            folder_list: RefCell::new(None),
            folder_items: IObservableVector::<IInspectable>::from(Vec::new()),
            folder_nodes: RefCell::new(Vec::new()),
            folder_version: Cell::new(0),
            summary_version: Cell::new(0),
            top: RefCell::new(Vec::new()),
            data: RefCell::new(None),
            layout: Cell::new((6, false)),
        }
    }
}

impl Main {
    pub fn show_panel(&self, panel: Panel) {
        if panel != Panel::Table {
            self.stop_background();
            self.table.generation.set(self.table.generation.get() + 1);
            *self.table.current.borrow_mut() = None;
            self.preview.view.clear();
        }
        self.overview.panel.set(panel);
        self.apply_preview_layout();
        let v = |b: bool| if b { Visibility::Visible } else { Visibility::Collapsed };
        let _ = self.table.scroller.SetVisibility(v(panel == Panel::Table));
        let _ = self.overview.folder_panel.SetVisibility(v(panel == Panel::Folder));
        let _ = self.overview.overview_panel.SetVisibility(v(matches!(panel, Panel::Overview | Panel::Subscriptions)));
        let _ = self.content_message.SetVisibility(Visibility::Collapsed);
        self.show_notice(None);
        if panel != Panel::Table {
            let _ = self.progress.SetVisibility(Visibility::Collapsed);
            self.set_text(&self.view_info, "");
        }
        // The level chips and the search box.
        self.apply_search_layout();
        self.update_log_commands();
    }

    /// Opens a tree node in the content area.
    pub fn open_node(&self, node: &Rc<Node>) {
        settings::set(settings::key::LAST_NODE, &node.key());
        match &node.kind {
            NodeKind::Overview => {
                self.set_view_title(tr!("overview.title"));
                self.show_panel(Panel::Overview);
                rt::spawn(async { app().show_overview().await });
            }
            NodeKind::Folder | NodeKind::CustomViews | NodeKind::SavedLogs => self.show_folder(node),
            NodeKind::Subscriptions => {
                self.set_view_title(tr!("nav.subscriptions"));
                self.show_panel(Panel::Subscriptions);
                rt::spawn(async { app().show_subscriptions().await });
            }
            NodeKind::Channel(c) => self.show_events(Current {
                key: node.key(),
                title: match node.parent() {
                    Some(p) if node.depth > 2 => format!("{} \u{203A} {}", p.name(), node.name()),
                    _ => node.name(),
                },
                base: Base::Channel(c.clone()),
                filter: Default::default(),
                custom_xml: None,
            }),
            NodeKind::AdminEvents => {
                let channels = self.nav.admin_channels();
                self.show_events(Current {
                    key: node.key(),
                    title: tr!("nav.adminevents").into(),
                    base: Base::List(evtcore::filter::administrative_events(&channels)),
                    filter: Default::default(),
                    custom_xml: None,
                });
            }
            NodeKind::View(v) => self.show_events(Current {
                key: node.key(),
                title: v.name.clone(),
                base: Base::List(v.query.clone()),
                filter: Default::default(),
                custom_xml: None,
            }),
            NodeKind::SavedLog(p) => self.show_events(Current {
                key: node.key(),
                title: node.name(),
                base: Base::File(p.clone()),
                filter: Default::default(),
                custom_xml: None,
            }),
        }
    }

    /// Opens what the command line asks for (the same as Event Viewer's, see `cmdline`),
    /// else the node shown last time.
    pub async fn open_startup(&self) {
        let raw: Vec<String> = std::env::args().skip(1).collect();
        // Help, with why the command line was not used when it cannot be.
        let (args, help) = match crate::cmdline::Args::parse(&raw, |a| std::path::Path::new(a).is_file()) {
            Ok(a) => {
                let help = a.help.then_some(None);
                (a, help)
            }
            Err(p) => {
                let why = match p {
                    crate::cmdline::Problem::Unknown(a) => tr!("cmdline.error.unknown", arg = a),
                    crate::cmdline::Problem::Exclusive => tr!("cmdline.error.exclusive").to_string(),
                    crate::cmdline::Problem::Filter => tr!("cmdline.error.filter").to_string(),
                };
                (crate::cmdline::Args::default(), Some(Some(why)))
            }
        };
        self.open_args(&args).await;
        // Over the logs shown meanwhile.
        if let Some(problem) = help {
            self.dialogs.help(1, problem.as_deref(), self.is_elevated).await;
        }
    }

    /// A file named on the command line that is not there: says so, over the node shown last
    /// time.
    async fn file_missing(&self, path: &str) -> bool {
        if std::path::Path::new(path).is_file() {
            return false;
        }
        self.open_last_node();
        self.dialogs.message(&tr!("file.open.error", name = file_name(path)), &tr!("cmdline.file.missing", path = path)).await;
        true
    }

    /// The tree node of the log /c: names. An analytic or debug log is hidden until those are
    /// shown: asked for by name, it shows them (as Settings' Show Analytic and Debug Logs does).
    fn find_log(&self, log: &str) -> Option<Rc<Node>> {
        if let Some(n) = self.nav.find_channel(log) {
            return Some(n);
        }
        let hidden =
            !self.nav.show_trace.get() && self.nav.channels.borrow().iter().any(|(n, t, ..)| n.eq_ignore_ascii_case(log) && t.is_trace());
        if !hidden {
            return None;
        }
        self.nav.show_trace.set(true);
        self.build_tree();
        self.nav.find_channel(log)
    }

    async fn open_args(&self, args: &crate::cmdline::Args) {
        let remote = args.computer.as_deref().filter(|c| !crate::cmdline::is_this_computer(c));
        if let Some(c) = remote
            && !self.connect_to(c, false).await
        {
            // Not connected: this computer's logs, without the rest of the command line.
            return self.open_last_node();
        }
        let filter = args.filter.as_deref();
        if let Some(c) = &args.channel {
            match self.find_log(c) {
                Some(n) => {
                    self.select_node(&n, true);
                    self.apply_startup_filter(filter);
                }
                None => {
                    self.open_last_node();
                    return self.dialogs.message(tr!("cmdline.log.title"), &tr!("cmdline.log.missing", log = c)).await;
                }
            }
        } else if let Some(f) = &args.log_file {
            if self.file_missing(f).await {
                return;
            }
            if is_old_log_file(f) {
                // Refused: says why over the node shown last time.
                self.open_last_node();
            }
            if self.open_log_file(f).await {
                self.apply_startup_filter(filter);
            }
        } else if let Some(f) = &args.view_file {
            if self.file_missing(f).await {
                return;
            }
            match evtcore::views::read(std::path::Path::new(f)) {
                Some(v) => self.show_events(Current {
                    key: format!("view:{}", v.file.display()),
                    title: v.name.clone(),
                    base: Base::List(v.query.clone()),
                    filter: v.filter.clone().unwrap_or_default(),
                    custom_xml: None,
                }),
                None => {
                    self.open_last_node();
                    self.dialogs.message(&tr!("file.open.error", name = file_name(f)), tr!("cmdline.view.invalid")).await;
                }
            }
        } else if let Some(q) = filter {
            // A query on its own.
            self.show_events(Current {
                key: "query:cmdline".into(),
                title: tr!("cmdline.query").into(),
                base: Base::List(q.to_string()),
                filter: Default::default(),
                custom_xml: None,
            });
        } else if remote.is_none() {
            // (Connecting opened the other computer's overview already.)
            self.open_last_node();
        }
        self.focus_tree();
    }

    /// /f: with /c: or /l:: filters the log just opened with an XPath query (or a whole
    /// QueryList), as a custom filter that Clear Filter removes.
    fn apply_startup_filter(&self, filter: Option<&str>) {
        let (Some(f), Some(cur)) = (filter, self.current()) else { return };
        let xml = if crate::cmdline::is_query_list(f) {
            f.to_string()
        } else {
            evtcore::filter::query_list(&cur.paths(), &evtcore::xml::escape(f), None)
        };
        self.set_filter(Default::default(), Some(xml));
    }

    fn open_last_node(&self) {
        let last = settings::get(settings::key::LAST_NODE).unwrap_or_else(|| "overview".into());
        let node = self.nav.find_key(&last).or_else(|| self.nav.root.borrow().clone());
        if let Some(n) = node {
            self.select_node(&n, true);
            self.focus_tree();
        }
    }

    /// Opens a saved log file and adds it to Saved Logs; false when it is refused.
    pub async fn open_log_file(&self, path: &str) -> bool {
        if is_old_log_file(path) {
            self.dialogs.message(&tr!("file.open.error", name = file_name(path)), tr!("file.open.evt")).await;
            return false;
        }
        let full = std::fs::canonicalize(path)
            .map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string())
            .unwrap_or_else(|_| path.to_string());
        if let Some(n) = self.add_saved_log(&full) {
            self.select_node(&n, true);
        }
        true
    }

    // -----------------------------------------------------------------------------------------
    // Folder view
    // -----------------------------------------------------------------------------------------

    fn ensure_folder_list(&self) -> Option<ListBox> {
        if let Some(l) = self.overview.folder_list.borrow().clone() {
            return Some(l);
        }
        // Column widths at the standard text size, scaled with the system's text size.
        let scale = self.text_scale.get();
        let mut markup = FOLDER.to_string();
        for (i, w) in [120.0, 130.0, 100.0, 170.0].iter().enumerate() {
            markup = markup.replace(&format!("{{W{}}}", i + 1), &format!("{:.0}", w * scale));
        }
        let grid: Grid = load(&markup).ok()?;
        let fe: FrameworkElement = grid.cast().ok()?;
        let list: ListBox = find(&fe, "FolderList");
        list.SetItemsSource(&self.overview.folder_items).ok()?;
        rt::keep(list.DoubleTapped(|_, _| {
            app().open_folder_item();
            Ok(())
        }));
        rt::keep(list.KeyDown(|_, args| {
            if let Some(a) = args.as_ref()
                && a.Key().unwrap_or_default() == windows::System::VirtualKey::Enter
            {
                app().open_folder_item();
                let _ = a.SetHandled(true);
            }
            Ok(())
        }));
        let _ = self.overview.folder_panel.Children().and_then(|c| c.Append(&grid));
        *self.overview.folder_list.borrow_mut() = Some(list.clone());
        Some(list)
    }

    fn open_folder_item(&self) {
        let Some(list) = self.overview.folder_list.borrow().clone() else { return };
        let idx = list.SelectedIndex().unwrap_or(-1);
        let node = (idx >= 0).then(|| self.overview.folder_nodes.borrow().get(idx as usize).map(|n| n.0.clone())).flatten();
        if let Some(n) = node {
            self.select_node(&n, true);
        }
    }

    pub fn show_folder(&self, node: &Rc<Node>) {
        self.set_view_title(&node.name());
        self.show_panel(Panel::Folder);
        if self.ensure_folder_list().is_none() {
            return;
        }
        let children: Vec<Rc<Node>> = node.children.borrow().clone();
        let version = self.overview.folder_version.get() + 1;
        self.overview.folder_version.set(version);
        let mut rows = Vec::new();
        for c in &children {
            let (ty, glyph) = match &c.kind {
                NodeKind::Channel(_) => (c.channel_type.get().name().to_string(), "\u{E7C3}"),
                NodeKind::SavedLog(_) => (tr!("logtype.saved").to_string(), "\u{E8E5}"),
                NodeKind::View(_) | NodeKind::AdminEvents => (tr!("logtype.view").to_string(), "\u{E71C}"),
                _ => (tr!("logtype.folder").to_string(), "\u{E8B7}"),
            };
            let count = c.count.get().map(thousands).unwrap_or_default();
            let row = xaml::row(&[
                ("Id", bbox(c.id)),
                ("Glyph", bstr(glyph)),
                ("Name", bstr(&c.name())),
                ("Type", bstr(&ty)),
                ("Count", bstr(&count)),
                ("Say", bstr(&folder_row_name(&c.name(), &ty, &count, "", ""))),
                ("Size", bstr("")),
                ("Modified", bstr("")),
                ("Opacity", bbox(if c.enabled.get() { 1.0f64 } else { 0.55 })),
            ]);
            rows.push((c.clone(), row));
        }
        let boxed: Vec<Option<IInspectable>> = rows.iter().map(|(_, r)| r.cast().ok()).collect();
        *self.overview.folder_nodes.borrow_mut() = rows;
        let _ = self.overview.folder_items.ReplaceAll(&boxed);
        let n = children.len();
        self.set_text(&self.view_info, &trn!("folder.items", n));

        // Sizes and dates, read in the background.
        let logs: Vec<(i64, String, bool)> = children
            .iter()
            .filter_map(|c| match &c.kind {
                NodeKind::Channel(ch) => Some((c.id, ch.clone(), false)),
                NodeKind::SavedLog(p) => Some((c.id, p.clone(), true)),
                _ => None,
            })
            .collect();
        if logs.is_empty() {
            return;
        }
        let session = self.session();
        rt::spawn(async move {
            let info = rt::background(move || {
                logs.into_iter().map(|(id, p, f)| (id, channels::log_info(&session, &p, f).ok())).collect::<Vec<_>>()
            })
            .await;
            let m = app();
            if m.overview.folder_version.get() != version {
                return;
            }
            let rows = m.overview.folder_nodes.borrow();
            for (id, i) in info {
                let Some((node, row)) = rows.iter().find(|(n, _)| n.id == id) else { continue };
                if let Some(i) = i {
                    let (count, size) = (thousands(i.records), size_text(i.file_size));
                    let modified = if i.written > 0 { m.format_time(i.written) } else { String::new() };
                    xaml::set(row, "Count", &bstr(&count));
                    xaml::set(row, "Size", &bstr(&size));
                    xaml::set(row, "Modified", &bstr(&modified));
                    let kind = match &node.kind {
                        NodeKind::Channel(_) => node.channel_type.get().name(),
                        _ => tr!("logtype.saved"),
                    };
                    xaml::set(row, "Say", &bstr(&folder_row_name(&node.name(), kind, &count, &size, &modified)));
                    node.set_count(Some(i.records));
                }
            }
        });
    }

    // -----------------------------------------------------------------------------------------
    // Overview and Summary
    // -----------------------------------------------------------------------------------------

    pub async fn show_overview(&self) {
        let version = self.overview.summary_version.get() + 1;
        self.overview.summary_version.set(version);
        *self.overview.data.borrow_mut() = None;
        self.render_overview(None, None);
        let _ = self.progress.SetVisibility(Visibility::Visible);
        let mut channels = self.nav.admin_channels();
        if !self.is_elevated {
            channels.retain(|c| !c.eq_ignore_ascii_case("Security"));
        }
        let session = self.session();
        let started = std::time::Instant::now();
        let (summary, history) = rt::background(move || (summarize(&session, &channels), crate::history::read(&session))).await;
        if self.overview.summary_version.get() != version || self.overview.panel.get() != Panel::Overview {
            return;
        }
        let _ = self.progress.SetVisibility(Visibility::Collapsed);
        let history = Rc::new(history);
        *self.overview.data.borrow_mut() = Some((summary.clone(), history.clone()));
        self.render_overview(Some(summary), Some(&history));
        self.set_status_quiet(&tr!("status.summary", seconds = strings::seconds(started.elapsed())));
    }

    /// How the Overview is laid out at the width it has: how many tiles to a line, and
    /// whether the tables' rows are stacked.
    fn overview_layout(&self) -> (usize, bool) {
        let width = self.overview.overview_panel.ActualWidth().unwrap_or(0.0) / self.text_scale.get().max(1.0);
        if width <= 0.0 {
            // Not laid out yet: as it was.
            return self.overview.layout.get();
        }
        let tiles = match width {
            w if w >= TILES_6 => 6,
            w if w >= TILES_3 => 3,
            w if w >= TILES_2 => 2,
            _ => 1,
        };
        (tiles, width < TABLES)
    }

    /// Draws the Overview again if its width now asks for another layout (after each layout
    /// pass, from compact.rs; it does nothing unless a threshold was crossed).
    pub fn fit_overview(&self) {
        if self.overview.panel.get() != Panel::Overview || self.overview_layout() == self.overview.layout.get() {
            return;
        }
        let data = self.overview.data.borrow().clone();
        match data {
            Some((summary, history)) => self.render_overview(Some(summary), Some(&history)),
            None => self.render_overview(None, None),
        }
    }

    fn render_overview(&self, summary: Option<Vec<SummaryRow>>, history: Option<&crate::history::History>) {
        let (tiles, stacked) = self.overview_layout();
        self.overview.layout.set((tiles, stacked));
        let mut totals = [[0u64; 3]; 7];
        if let Some(s) = &summary {
            for r in s {
                for k in 0..3 {
                    totals[r.class][k] += r.counts[k];
                }
            }
        }
        let mut cards = String::new();
        for (i, class) in (1..=6).enumerate() {
            let t = totals[class];
            let value = |k: usize| if summary.is_some() { thousands(t[k]) } else { "…".into() };
            cards.push_str(&format!(
                r#"<Border Grid.Row="{row}" Grid.Column="{column}" Background="{{ThemeResource CardBackgroundFillColorDefaultBrush}}" BorderBrush="{{ThemeResource CardStrokeColorDefaultBrush}}"
                           BorderThickness="1" CornerRadius="6" Padding="12,10">
                    <StackPanel Spacing="6">
                        <StackPanel Orientation="Horizontal" Spacing="8">
                            <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" Foreground="{{ThemeResource {brush}}}" />
                            <TextBlock Text="{name}" FontWeight="SemiBold" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level3" />
                        </StackPanel>
                        <!-- (One text, so that it wraps in a narrow tile and is read as one.) -->
                        <TextBlock TextWrapping="Wrap"><Run Text="{week}" FontSize="22" FontWeight="SemiBold" /><Run Text=" " /><Run Text="$(overview.card.week)" FontSize="12" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" /></TextBlock>
                        <TextBlock FontSize="12" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" Text="{detail}" TextWrapping="Wrap" />
                    </StackPanel>
                </Border>"#,
                row = i / tiles,
                column = i % tiles,
                glyph = esc(CLASS_GLYPHS[class]),
                brush = CLASS_BRUSHES[class],
                name = esc(class_name(class)),
                week = value(2),
                detail = esc(&tr!("overview.card.detail", hour = value(0), day = value(1))),
            ));
        }
        let mut top_rows = String::new();
        let top: Vec<SummaryRow> =
            summary.clone().unwrap_or_default().into_iter().filter(|r| r.class != 4 && r.class != 5).take(40).collect();
        // Column widths at the standard text size, scaled with the system's text size.
        let scale = self.text_scale.get();
        // (Source and log share what the fixed columns leave, and are cut short with an ellipsis.)
        let columns = format!(
            r#"<ColumnDefinition Width="{:.0}" /><ColumnDefinition Width="{:.0}" /><ColumnDefinition Width="2*" MinWidth="140" /><ColumnDefinition Width="1.4*" MinWidth="110" />
                            <ColumnDefinition Width="{w:.0}" /><ColumnDefinition Width="{w:.0}" /><ColumnDefinition Width="{w:.0}" />"#,
            20.0 * scale,
            70.0 * scale,
            w = 72.0 * scale
        );
        for (i, r) in top.iter().enumerate() {
            let say = tr!(
                "overview.row",
                level = class_name(r.class),
                id = r.event_id,
                source = r.provider,
                log = channels::display_name(&r.channel),
                hour = thousands(r.counts[0]),
                day = thousands(r.counts[1]),
                week = thousands(r.counts[2])
            );
            if stacked {
                top_rows.push_str(&stacked_row(
                    &format!("Top{i}"),
                    &say,
                    "",
                    CLASS_GLYPHS[r.class],
                    CLASS_BRUSHES[r.class],
                    &r.provider,
                    &tr!("overview.stack.week", week = thousands(r.counts[2])),
                    &[
                        &tr!("overview.stack.event", id = r.event_id, log = channels::display_name(&r.channel)),
                        &tr!("overview.card.detail", hour = thousands(r.counts[0]), day = thousands(r.counts[1])),
                    ],
                ));
                continue;
            }
            top_rows.push_str(&format!(
                r#"<Button x:Name="Top{i}" Style="{{StaticResource HeaderButton}}" MinHeight="28" FontSize="13" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch"
                        AutomationProperties.Name="{say}">
                    <Grid ColumnSpacing="10">
                        <Grid.ColumnDefinitions>
                            {columns}
                        </Grid.ColumnDefinitions>
                        <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="12" Foreground="{{ThemeResource {brush}}}" />
                        <TextBlock Grid.Column="1" Text="{id}" />
                        <TextBlock Grid.Column="2" Text="{src}" TextTrimming="CharacterEllipsis" />
                        <TextBlock Grid.Column="3" Text="{log}" TextTrimming="CharacterEllipsis" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="4" Text="{h}" TextAlignment="Right" />
                        <TextBlock Grid.Column="5" Text="{d}" TextAlignment="Right" />
                        <TextBlock Grid.Column="6" Text="{w}" TextAlignment="Right" />
                    </Grid>
                </Button>"#,
                say = esc(&say),
                glyph = esc(CLASS_GLYPHS[r.class]),
                brush = CLASS_BRUSHES[r.class],
                id = r.event_id,
                src = esc(&r.provider),
                log = esc(&channels::display_name(&r.channel)),
                h = thousands(r.counts[0]),
                d = thousands(r.counts[1]),
                w = thousands(r.counts[2]),
            ));
        }
        let status = match &summary {
            None => tr!("overview.reading").to_string(),
            Some(_) => tr!("overview.refreshed", time = time::display_local(time::now(), false)),
        };
        let top_section = if summary.is_some() && top.is_empty() {
            r#"<TextBlock Text="$(overview.none)" TextWrapping="Wrap" Foreground="{ThemeResource TextFillColorSecondaryBrush}" />"#
                .to_string()
        } else if stacked {
            format!(r#"<StackPanel Spacing="2">{top_rows}</StackPanel>"#)
        } else {
            format!(
                r#"<StackPanel Spacing="2">
                    <Grid ColumnSpacing="10" Padding="10,0,6,4">
                        <Grid.ColumnDefinitions>
                            {columns}
                        </Grid.ColumnDefinitions>
                        <TextBlock Grid.Column="1" Text="$(col.eventid)" FontSize="12" TextTrimming="CharacterEllipsis" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="2" Text="$(col.source)" FontSize="12" TextTrimming="CharacterEllipsis" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="3" Text="$(col.log)" FontSize="12" TextTrimming="CharacterEllipsis" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="4" Text="$(overview.hour)" FontSize="12" TextAlignment="Right" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="5" Text="$(overview.day)" FontSize="12" TextAlignment="Right" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                        <TextBlock Grid.Column="6" Text="$(overview.week)" FontSize="12" TextAlignment="Right" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                    </Grid>
                    {top_rows}
                </StackPanel>"#
            )
        };
        // (Stacked rows have the time at the end of their first line while there is room.)
        let stack = stacked.then_some(tiles >= 3);
        let (shutdowns, crashes) = (self.shutdowns_section(history, stack), self.crashes_section(history, stack));
        let tile_columns = r#"<ColumnDefinition Width="*" />"#.repeat(tiles);
        let tile_rows = r#"<RowDefinition Height="Auto" />"#.repeat(6usize.div_ceil(tiles));
        // (Less padding at the sides when there is little width to give away.)
        let side = if tiles <= 2 { 14 } else { 22 };
        let xaml = format!(
            r#"<StackPanel {{NS}} Padding="{side},18,{side},24" Spacing="14" MaxWidth="1200" HorizontalAlignment="Stretch">
                <StackPanel Spacing="2">
                    <TextBlock Text="$(overview.title)" FontSize="20" FontWeight="SemiBold" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level1" />
                    <TextBlock Text="{status}" FontSize="12" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                </StackPanel>
                <TextBlock Text="$(overview.summary)" Style="{{StaticResource Section}}" Margin="0,6,0,0" />
                <Grid ColumnSpacing="8" RowSpacing="8">
                    <Grid.ColumnDefinitions>{tile_columns}</Grid.ColumnDefinitions>
                    <Grid.RowDefinitions>{tile_rows}</Grid.RowDefinitions>
                    {cards}
                </Grid>
                {shutdowns}
                {crashes}
                <TextBlock Text="$(overview.problems)" Style="{{StaticResource Section}}" Margin="0,6,0,0" />
                <TextBlock Text="$(overview.problems.hint)" FontSize="12" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" Margin="0,-10,0,0" />
                {top_section}
            </StackPanel>"#,
            status = esc(&status),
            shutdowns = shutdowns.xaml,
            crashes = crashes.xaml,
        );
        let Ok(panel) = load::<FrameworkElement>(&xaml) else { return };
        // Each history row opens the event it was read from.
        for (name, event) in shutdowns.links.into_iter().chain(crashes.links) {
            let b: winui3::Microsoft::UI::Xaml::Controls::Button = find(&panel, &name);
            rt::keep(b.Click(move |_, _| {
                app().reveal_event(&event.channel, event.record_id);
                Ok(())
            }));
        }
        for i in 0..top.len() {
            let b: winui3::Microsoft::UI::Xaml::Controls::Button = find(&panel, &format!("Top{i}"));
            rt::keep(b.Click(move |_, _| {
                app().open_summary_row(i);
                Ok(())
            }));
        }
        *self.overview.top.borrow_mut() = top;
        let _ = self.overview.overview_panel.SetContent(&panel);
    }

    /// Shows a page (such as Subscriptions) in the scrolling panel the overview uses.
    pub fn show_page(&self, page: &FrameworkElement) {
        let _ = self.overview.overview_panel.SetContent(page);
    }

    fn open_summary_row(&self, i: usize) {
        let Some(r) = self.overview.top.borrow().get(i).cloned() else { return };
        let Some(node) = self.nav.find_channel(&r.channel) else { return };
        self.select_node(&node, true);
        let q = if r.provider.contains(' ') {
            format!("id:{} source:\"{}\"", r.event_id, r.provider)
        } else {
            format!("id:{} source:{}", r.event_id, r.provider)
        };
        self.set_search_text(&q);
    }
}

/// Counts events of the last 7 days in the administrative logs by type, ID, source and log.
/// Each log is read on its own, a few at a time, and in brief: one query of them all takes
/// Windows twice as long, and nothing here needs an event's names or account.
fn summarize(session: &Arc<evtcore::Session>, channels: &[String]) -> Vec<SummaryRow> {
    let now = time::now();
    let hour = now.saturating_sub(3600 * 10_000_000);
    let day = now.saturating_sub(86400 * 10_000_000);
    // (class, event ID, source, log) -> counts for the last hour, 24 hours and 7 days.
    type Key = (usize, u16, Arc<str>, Arc<str>);
    let cancel = AtomicBool::new(false);
    let counted = evtcore::par::map(channels, |channel| {
        let mut map: HashMap<Key, [u64; 3]> = HashMap::new();
        let xpath = "*[System[TimeCreated[timediff(@SystemTime) <= 604800000]]]".to_string();
        // (A log that cannot be read counts nothing, like one with no events.)
        let _ = evtcore::query::scan(session, &Target::Channel { name: channel.clone(), xpath }, true, &cancel, |e| {
            let class = if e.keywords & evtcore::query::KEYWORD_AUDIT_SUCCESS != 0 {
                5
            } else if e.keywords & evtcore::query::KEYWORD_AUDIT_FAILURE != 0 {
                6
            } else {
                (e.level_class() as usize).min(4)
            };
            let c = map.entry((class, e.event_id, e.provider, e.channel)).or_default();
            c[2] += 1;
            if e.time >= day {
                c[1] += 1;
            }
            if e.time >= hour {
                c[0] += 1;
            }
            true
        });
        map
    });
    let mut map: HashMap<Key, [u64; 3]> = HashMap::new();
    for (key, counts) in counted.into_iter().flatten() {
        let c = map.entry(key).or_default();
        for i in 0..3 {
            c[i] += counts[i];
        }
    }
    let mut rows: Vec<SummaryRow> = map
        .into_iter()
        .map(|((class, event_id, provider, channel), counts)| SummaryRow {
            class,
            event_id,
            provider: provider.to_string(),
            channel: channel.to_string(),
            counts,
        })
        .collect();
    let severity = |c: usize| match c {
        1 => 0,
        2 => 1,
        6 => 2,
        3 => 3,
        _ => 4,
    };
    rows.sort_by(|a, b| severity(a.class).cmp(&severity(b.class)).then(b.counts[1].cmp(&a.counts[1])).then(b.counts[2].cmp(&a.counts[2])));
    let _ = ChannelType::Admin;
    rows
}
