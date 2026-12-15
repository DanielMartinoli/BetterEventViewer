//! Visualisations: other ways to look at the open log, each in a tab beside its list of
//! events. A visualisation is described by a definition (`src/visuals/*.xml`, see
//! `docs/VISUALISATIONS.md`); the engine (`evtcore::visual`) turns it and the log's events
//! into a model, and this module draws the model: tiles, and tables whose rows open.
//!
//! The tab reads what the Events tab reads (the open view's query, with its filter), for a
//! time range of its own, and again when the log gets new events (while Live Updates is on).
//! Its page is built once and then filled with each model, so reading again moves nothing:
//! rows stay open and selected, by what they are (`RowModel::id`), not where they are.
//!
//! A table is a virtual list of the rows now visible, as the event list is: opening a row
//! adds its rows under it, and a row is made when it scrolls into view.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use evtcore::visual::model::EventRef;
use evtcore::visual::{self, Context, Definition, Icon, Item, Model, RowModel, TableModel, Tone, Value};
use evtcore::{Origin, time};
use windows::System::VirtualKey;
use windows_core::{IInspectable, Interface};
use winui3::Microsoft::UI::Xaml::Controls::{ComboBox, Control, Grid, ListBox, RadioButton, TextBlock};
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement, Thickness, Visibility};

use crate::a11y;
use crate::rt::{self, bbox, bstr, unbox_i64};
use crate::strings;
use crate::table::{Base, Search, SearchOptions};
use crate::vlist::Virtual;
use crate::window::{Main, ROW_HEIGHT, app};
use crate::xaml::{self, Row, esc, find, load, visibility};

/// The most columns a row has: the row template has this many cells.
const MAX_COLUMNS: usize = 8;
/// Between the tabs (header.rs fits them to the toolbar's row).
pub(crate) const TAB_SPACING: f64 = 2.0;
/// How far a row inside another is moved in.
const INDENT: f64 = 18.0;
/// The width a tile needs (at the standard text size): fewer fit on a line in a narrow tab.
/// Its icon and padding take 86 of it.
const TILE_WIDTH: f64 = 200.0;
/// The widest a tile grows (at the standard text size).
const TILE_WIDEST: f64 = 320.0;
/// The width a chart needs to be read: two sit side by side in a tab twice as wide.
const CHART_WIDTH: f64 = 340.0;
/// The fewest rows' height a table is left (its headings and five rows): a page shorter
/// than that scrolls instead.
const TABLE_LEAST: f64 = 6.5;
/// Room at the page's right for its scroll bar, so that it covers nothing (and as wide as
/// the tab's padding at its left).
const GUTTER: f64 = 12.0;
/// How long new events are waited for before the tab is read again: a burst is one reading.
const LIVE_DELAY: Duration = Duration::from_millis(1500);
/// The days of the "Last 7 days" and "Last 30 days" ranges.
const WEEK_DAYS: u64 = 7;
const MONTH_DAYS: u64 = 30;
/// A column's width is measured from this many of each level's first rows.
const WIDTH_SAMPLE_ROWS: usize = 200;
/// A column's width from its longest text: about this much a character (at the standard text
/// size) and this much padding, between a least width and a most; the last column may be
/// wider, since nothing is beside it to push off the page.
const CHARACTER_WIDTH: f64 = 7.4;
const COLUMN_PADDING: f64 = 22.0;
const COLUMN_NARROWEST: f64 = 64.0;
const COLUMN_WIDEST: f64 = 340.0;
const LAST_COLUMN_WIDEST: f64 = 900.0;
/// A heading's width before its table's rows are measured.
const COLUMN_WIDTH: f64 = 80.0;
/// Before a row's cells: its arrow and its icon, and the padding at each side of a row.
const ROW_ARROW: f64 = 16.0;
const ROW_ICON: f64 = 20.0;
const ROW_PADDING: f64 = 8.0 + 34.0;
/// The padding at the sides of the tiles' line.
const TILES_PADDING: f64 = 20.0;
/// With several tables on a page, the most rows' height each has before it scrolls.
const TABLE_MOST_ROWS: f64 = 12.0;
/// Between the page's items, and under the page.
const PAGE_SPACING: f64 = 8.0;
/// The height of a chart's bars (at the standard text size).
const CHART_HEIGHT: f64 = 148.0;
/// A chart with no more bars than this has each one's label under it.
const CHART_LABELLED_BARS: usize = 12;
/// How tall a timeline's bar is: a problem's is taller than one that went well.
const BAR_HEIGHT: i32 = 12;
const BAR_HEIGHT_PROBLEM: i32 = 20;
/// Durations are written in the largest unit they have one of; under this many milliseconds,
/// to a tenth of one.
const MS_PER_SECOND: f64 = 1000.0;
const MS_TO_A_TENTH: f64 = 10.0;
/// Bytes in a kilobyte, and the largest unit a chart's axis is in (a terabyte).
const KILOBYTE: i64 = 1024;
const LARGEST_SIZE_UNIT: i64 = 1 << 40;

const CHEVRON_RIGHT: &str = "\u{E76C}";
const CHEVRON_LEFT: &str = "\u{E76B}";
const CHEVRON_DOWN: &str = "\u{E70D}";

/// How far back a visualisation reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Range {
    Hour,
    Day,
    Week,
    Month,
    All,
}

impl Range {
    const EVERY: [Range; 5] = [Range::Hour, Range::Day, Range::Week, Range::Month, Range::All];

    fn ms(self) -> Option<u64> {
        match self {
            Range::Hour => Some(time::MS_PER_HOUR),
            Range::Day => Some(time::MS_PER_DAY),
            Range::Week => Some(WEEK_DAYS * time::MS_PER_DAY),
            Range::Month => Some(MONTH_DAYS * time::MS_PER_DAY),
            Range::All => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Range::Hour => tr!("visual.range.hour"),
            Range::Day => tr!("visual.range.day"),
            Range::Week => tr!("visual.range.week"),
            Range::Month => tr!("visual.range.month"),
            Range::All => tr!("visual.range.all"),
        }
    }

    /// The shortest range that covers a definition's own (`Events last="…"`).
    fn covering(ms: Option<u64>) -> Range {
        let Some(ms) = ms else { return Range::All };
        Range::EVERY.into_iter().find(|r| r.ms().is_none_or(|have| have >= ms)).unwrap_or(Range::All)
    }
}

/// A table of the model on the page.
struct TableView {
    /// Which of the model's items this table is.
    item: usize,
    list: ListBox,
    /// The list's items: the visible rows, each made when the list asks for it.
    vlist: Virtual,
    /// The visible rows, as paths into the model's rows (`[2, 0]` is the first row under the
    /// third).
    flat: RefCell<Vec<Vec<usize>>>,
    /// The rows that are open, as paths of row identities.
    open: RefCell<HashSet<Vec<String>>>,
    /// The rows made so far, by position.
    rows: RefCell<HashMap<u32, Row>>,
    /// Column widths for each level of rows.
    widths: RefCell<Vec<Vec<f64>>>,
    headings: Vec<TextBlock>,
    /// Whether the keyboard focus is in the list: it is put back on the selected row when the
    /// rows are listed again.
    focused: Cell<bool>,
    /// The table (its headings and list) and what scrolls it sideways when it is wider than
    /// the tab.
    frame: Grid,
    scroller: FrameworkElement,
}

/// The page on the tab: built for one definition and one layout, then filled with each model.
struct Page {
    definition: usize,
    /// What the page was built for: the kinds of its items and how many tiles fit on a line.
    shape: String,
    root: FrameworkElement,
    tables: Vec<Rc<TableView>>,
    /// A page of one table: its grid, and the row of the table, which takes the room left.
    fill: Option<(Grid, u32)>,
}

pub struct Visual {
    tabs_host: Grid,
    panel: Grid,
    /// Every definition that ships with the app, by name.
    definitions: Vec<(&'static str, Definition)>,
    /// The definitions for the open view (indexes into `definitions`), in tab order.
    applicable: RefCell<Vec<usize>>,
    /// The tabs: Events, then one per visualisation (in the toolbar's row, fitted by header.rs).
    pub(crate) tabs: RefCell<Vec<RadioButton>>,
    /// The visualisations' tabs' names, for the More tabs menu.
    pub(crate) tab_names: RefCell<Vec<String>>,
    /// The count beside the Events tab's name: how many events the list shows.
    events_count: RefCell<Option<TextBlock>>,
    /// The definition whose tab is selected; None on the Events tab.
    active: Cell<Option<usize>>,
    range: Cell<Range>,
    /// Counts reads, so that a slow one that is no longer wanted is dropped.
    version: Cell<u64>,
    model: RefCell<Option<Rc<Model>>>,
    /// The events the model was made from, kept so that a search needs no second reading,
    /// and whether reading them stopped at the cap.
    events: RefCell<Option<(Arc<Vec<visual::Event>>, bool)>>,
    /// The search the model was made with: its text and options.
    searched: RefCell<(String, SearchOptions)>,
    /// Counts searches, so that one overtaken by another is dropped.
    search_version: Cell<u64>,
    /// When the events were read.
    read_at: Cell<u64>,
    page: RefCell<Option<Page>>,
    /// The bars of each timeline and chart on the page, by the item they are.
    bars: RefCell<HashMap<usize, Bars>>,
    info: RefCell<Option<TextBlock>>,
    body: RefCell<Option<Grid>>,
    /// Set while code changes a list's selection.
    suppress: Cell<bool>,
    /// New events have come and the tab will be read again shortly.
    live_pending: Cell<bool>,
    /// The event the preview pane was last asked to show, so a slower answer is dropped.
    preview_version: Cell<u64>,
}

impl Visual {
    pub fn new(fe: &FrameworkElement) -> Visual {
        // The definitions are part of the app: a test reads every one, so a mistake in one
        // fails the build, not this.
        let definitions = strings::visual_definitions()
            .iter()
            .map(|(name, xml)| (*name, Definition::parse(xml).unwrap_or_else(|e| panic!("src/visuals/{name}.xml: {e}"))))
            .collect();
        Visual {
            tabs_host: find(fe, "ContentTabs"),
            panel: find(fe, "VisualPanel"),
            definitions,
            applicable: RefCell::new(Vec::new()),
            tabs: RefCell::new(Vec::new()),
            tab_names: RefCell::new(Vec::new()),
            events_count: RefCell::new(None),
            active: Cell::new(None),
            range: Cell::new(Range::All),
            version: Cell::new(0),
            model: RefCell::new(None),
            events: RefCell::new(None),
            searched: RefCell::new((String::new(), SearchOptions::default())),
            search_version: Cell::new(0),
            read_at: Cell::new(0),
            page: RefCell::new(None),
            bars: RefCell::new(HashMap::new()),
            info: RefCell::new(None),
            body: RefCell::new(None),
            suppress: Cell::new(false),
            live_pending: Cell::new(false),
            preview_version: Cell::new(0),
        }
    }

    /// Whether a visualisation's tab is showing, not the list of events.
    pub fn is_active(&self) -> bool {
        self.active.get().is_some()
    }

    fn tables(&self) -> Vec<Rc<TableView>> {
        self.page.borrow().as_ref().map(|p| p.tables.clone()).unwrap_or_default()
    }

    fn table(&self, item: usize) -> Option<Rc<TableView>> {
        self.page.borrow().as_ref().and_then(|p| p.tables.iter().find(|t| t.item == item).cloned())
    }
}

/// The model of a definition for the events read, with the search in force and SIDs as the
/// accounts `computer` (None for this one) knows them by.
fn visual_model(
    name: &'static str,
    definition: &Definition,
    events: &[visual::Event],
    capped: bool,
    search: &Search,
    computer: Option<&str>,
) -> Model {
    let translate = |key: &str| strings::visual(name, key);
    let account = |sid: &str| evtcore::users::account_of(computer, sid);
    let wanted = |e: &visual::Event, text: &str| search.matches_visual(e, text);
    let ctx = Context { translate: &translate, account: Some(&account), wanted: if search.is_empty() { None } else { Some(&wanted) } };
    visual::build_with(definition, events, capped, &ctx)
}

fn chevron(open: bool) -> &'static str {
    match (open, strings::rtl()) {
        (true, _) => CHEVRON_DOWN,
        (false, false) => CHEVRON_RIGHT,
        (false, true) => CHEVRON_LEFT,
    }
}

/// The row at a path.
fn row_at<'a>(table: &'a TableModel, path: &[usize]) -> Option<&'a RowModel> {
    let (first, rest) = path.split_first()?;
    let mut row = table.rows.get(*first)?;
    for i in rest {
        row = row.children.get(*i)?;
    }
    Some(row)
}

/// A path as the identities of its rows.
fn ids_of(table: &TableModel, path: &[usize]) -> Option<Vec<String>> {
    (1..=path.len()).map(|n| row_at(table, &path[..n]).map(|r| r.id.clone())).collect()
}

fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Good => tr!("visual.tone.good"),
        Tone::Info => "",
        Tone::Warning => tr!("visual.tone.warning"),
        Tone::Bad => tr!("visual.tone.bad"),
        Tone::Critical => tr!("visual.tone.critical"),
    }
}

/// A tone's icon and brush: the event list's level icons, and a tick for good.
fn tone_glyph(tone: Tone) -> (&'static str, &'static str) {
    match tone {
        Tone::Good => ("\u{E73E}", "SystemFillColorSuccessBrush"),
        Tone::Info => ("\u{E946}", "InfoBrush"),
        Tone::Warning => ("\u{E7BA}", "SystemFillColorCautionBrush"),
        Tone::Bad => ("\u{E783}", "SystemFillColorCriticalBrush"),
        Tone::Critical => ("\u{EB90}", "SystemFillColorCriticalBrush"),
    }
}

/// A tile's icon and its brush: a tone's mark in the tone's colour, the others in the accent
/// colour (Segoe Fluent Icons).
fn icon_glyph(icon: Icon) -> (&'static str, &'static str) {
    let glyph = match icon {
        Icon::Tone(tone) => return tone_glyph(tone),
        Icon::File => "\u{E8A5}",
        Icon::List => "\u{E8FD}",
        Icon::Eye => "\u{E890}",
        Icon::Play => "\u{E768}",
        Icon::Power => "\u{E7E8}",
        Icon::Stopwatch => "\u{E916}",
        Icon::Certificate => "\u{EB95}",
        Icon::Checklist => "\u{E9D5}",
        Icon::Sync => "\u{E895}",
        Icon::Clipboard => "\u{EADF}",
        Icon::Globe => "\u{E774}",
        Icon::Search => "\u{E721}",
        Icon::Key => "\u{E8D7}",
        Icon::Lock => "\u{E72E}",
        Icon::Person => "\u{E77B}",
        Icon::Calendar => "\u{EC92}",
        Icon::Ethernet => "\u{E839}",
        Icon::EthernetOff => "\u{E8CD}",
        Icon::Wifi => "\u{E701}",
        Icon::Link => "\u{E71B}",
        Icon::Shield => "\u{EA18}",
        Icon::Package => "\u{E7B8}",
        Icon::Drive => "\u{EDA2}",
        Icon::Printer => "\u{E749}",
        Icon::Terminal => "\u{E756}",
        Icon::Remote => "\u{E8AF}",
        Icon::Device => "\u{E772}",
        Icon::Clock => "\u{E823}",
        Icon::Network => "\u{E968}",
        Icon::Fingerprint => "\u{E928}",
    };
    (glyph, "AccentTextFillColorPrimaryBrush")
}

const TONES: [Tone; 5] = [Tone::Good, Tone::Info, Tone::Warning, Tone::Bad, Tone::Critical];

impl Main {
    /// A cell as text, with times as the app is set to write them.
    fn visual_cell(&self, c: &visual::Cell) -> String {
        let value = match &c.value {
            Value::Empty => String::new(),
            Value::Text(s) => s.clone(),
            Value::Number(n) if c.hex => format!("0x{n:X}"),
            Value::Number(n) => n.to_string(),
            Value::Time(t) => self.format_time(*t),
            Value::Duration(ticks) => {
                let ms = *ticks as f64 / time::TICKS_PER_MS as f64;
                // To a tenth, but a whole number without one: "2 s", "2.5 s".
                let tenth = |n: f64| strings::decimal(n, if (n * 10.0).round() % 10.0 == 0.0 { 0 } else { 1 });
                // By its size: a clock set back changes by a negative duration.
                let size = ms.abs();
                let (minute, hour) = (time::MS_PER_MINUTE as f64, time::MS_PER_HOUR as f64);
                if size < MS_TO_A_TENTH {
                    tr!("visual.duration.ms", n = tenth(ms))
                } else if size < MS_PER_SECOND {
                    tr!("visual.duration.ms", n = strings::decimal(ms, 0))
                } else if size < minute {
                    tr!("visual.duration.s", n = tenth(ms / MS_PER_SECOND))
                } else if size < hour {
                    tr!("visual.duration.min", n = tenth(ms / minute))
                } else {
                    tr!("visual.duration.h", n = tenth(ms / hour))
                }
            }
            Value::Size(n) => strings::size((*n).max(0) as u64),
        };
        let shown = match &c.text {
            // An error code keeps its number beside Windows' text for it.
            Some(text) if c.hex && !value.is_empty() => tr!("visual.code", text = text, code = value),
            Some(text) => text.clone(),
            None => value,
        };
        one_line(&shown)
    }

    /// Forgets the open view's visualisations: another view is being opened, or none.
    pub fn reset_visual(&self) {
        let v = &self.visual;
        v.version.set(v.version.get() + 1);
        v.active.set(None);
        v.applicable.borrow_mut().clear();
        v.tabs.borrow_mut().clear();
        v.tab_names.borrow_mut().clear();
        *v.events_count.borrow_mut() = None;
        *v.page.borrow_mut() = None;
        v.bars.borrow_mut().clear();
        *v.model.borrow_mut() = None;
        *v.events.borrow_mut() = None;
        *v.info.borrow_mut() = None;
        *v.body.borrow_mut() = None;
        let _ = v.tabs_host.Children().and_then(|c| c.Clear());
        let _ = v.panel.Children().and_then(|c| c.Clear());
        let _ = v.tabs_host.SetVisibility(Visibility::Collapsed);
        let _ = v.panel.SetVisibility(Visibility::Collapsed);
        self.apply_search_layout();
    }

    /// Shows the tabs of the open view's visualisations, if it has any. Called when a view is
    /// opened and each time it has been read: which logs a saved file or a custom view holds
    /// is only known from its events. When the tabs are as they were and a visualisation is
    /// showing, it is read again (the view was refreshed, or its filter changed).
    pub fn update_visual_tabs(&self) {
        let v = &self.visual;
        let Some(current) = self.current() else { return };
        let logs: Vec<String> = match &current.base {
            Base::Channel(c) => vec![c.clone()],
            // A view of several logs, or a file: every event must be from a log the
            // visualisation is for.
            _ => {
                if self.table.loading.get() {
                    return;
                }
                let mut logs: Vec<String> = self.table.events.borrow().iter().map(|e| e.channel.to_string()).collect();
                logs.sort();
                logs.dedup();
                logs
            }
        };
        let applicable: Vec<usize> =
            (0..v.definitions.len()).filter(|&i| !logs.is_empty() && logs.iter().all(|l| v.definitions[i].1.applies_to(l))).collect();
        if applicable == *v.applicable.borrow() {
            if v.is_active() {
                self.load_visual(false);
            }
            return;
        }
        self.reset_visual();
        let _ = self.table.scroller.SetVisibility(Visibility::Visible);
        if applicable.is_empty() {
            // The count goes back beside the view's title.
            self.update_view_info();
            return;
        }
        // The Events tab's name and the count, which its screen reader name also says
        // (update_events_tab).
        let mut tabs = format!(
            r#"<StackPanel {{NS}} Orientation="Horizontal" Spacing="{TAB_SPACING}" AutomationProperties.Name="$(visual.tabs)">
                <RadioButton x:Name="VTab0" Style="{{StaticResource Tab}}" GroupName="ContentTabs" IsChecked="True">
                    <StackPanel Orientation="Horizontal" Spacing="6">
                        <TextBlock Text="$(visual.tab.events)" AutomationProperties.AccessibilityView="Raw" />
                        <TextBlock x:Name="VTabCount" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />
                    </StackPanel>
                </RadioButton>"#
        );
        let mut names = Vec::new();
        for (n, &i) in applicable.iter().enumerate() {
            let (name, def) = &v.definitions[i];
            let text = def.name.text(&|key| strings::visual(name, key));
            tabs.push_str(&format!(
                r#"<RadioButton x:Name="VTab{}" Style="{{StaticResource Tab}}" GroupName="ContentTabs" Content="{}" />"#,
                n + 1,
                esc(&text)
            ));
            names.push(text);
        }
        tabs.push_str("</StackPanel>");
        let Ok(strip) = load::<FrameworkElement>(&tabs) else { return };
        let buttons: Vec<RadioButton> = (0..=applicable.len()).map(|n| find(&strip, &format!("VTab{n}"))).collect();
        for (n, b) in buttons.iter().enumerate() {
            rt::keep(b.Checked(move |_, _| {
                // A tab chosen from the keyboard may be one there was no room for: it is shown
                // at once, so it can take the focus.
                app().reveal_tab(n);
                app().select_visual_tab(n);
                Ok(())
            }));
        }
        xaml::wire_tabs(&buttons);
        let _ = buttons[0].SetIsTabStop(true);
        for b in &buttons[1..] {
            let _ = b.SetIsTabStop(false);
        }
        let _ = v.tabs_host.Children().and_then(|c| c.Append(&strip));
        let _ = v.tabs_host.SetVisibility(Visibility::Visible);
        *v.tabs.borrow_mut() = buttons;
        *v.tab_names.borrow_mut() = names;
        *v.events_count.borrow_mut() = Some(find(&strip, "VTabCount"));
        *v.applicable.borrow_mut() = applicable;
        // The count moves from beside the view's title to the Events tab.
        self.update_view_info();
    }

    /// Shows the count of events on the Events tab, if the view has tabs: how many the list
    /// shows, and of how many when it shows fewer. Returns whether it has tabs; if not, the
    /// count is beside the view's title (update_view_info).
    pub fn update_events_tab(&self) -> bool {
        let Some(count) = self.visual.events_count.borrow().clone() else { return false };
        let tab = self.visual.tabs.borrow().first().cloned();
        // A view that could not be read has no count: the list says why.
        if self.table.failed.get() {
            self.set_text(&count, "");
            if let Some(tab) = tab {
                a11y::set_name(&tab, tr!("visual.tab.events"));
            }
            return true;
        }
        let total = self.table.events.borrow().len() as u64;
        let shown = self.table.view.borrow().len() as u64;
        let text = if shown == total {
            strings::number(total)
        } else {
            tr!("visual.tab.events.count", n = strings::number(total), shown = strings::number(shown))
        };
        self.set_text(&count, &text);
        if let Some(tab) = tab {
            a11y::set_name(&tab, &tr!("visual.tab.events.name", count = self.count_text()));
        }
        true
    }

    /// Shows a tab: 0 is the list of events, the others the view's visualisations.
    fn select_visual_tab(&self, tab: usize) {
        let v = &self.visual;
        let definition = tab.checked_sub(1).and_then(|n| v.applicable.borrow().get(n).copied());
        if v.active.get() == definition {
            return;
        }
        v.active.set(definition);
        v.version.set(v.version.get() + 1);
        *v.events.borrow_mut() = None;
        // (The level chips are the event list's: they go while a visualisation shows.)
        self.apply_search_layout();
        let _ = v.panel.SetVisibility(visibility(definition.is_some()));
        let _ = self.table.scroller.SetVisibility(visibility(definition.is_none()));
        let Some(definition) = definition else {
            // The preview pane shows the list's event again.
            self.show_preview(self.table.selected_event.get());
            // Back on the list: what it says when it shows nothing.
            let empty = !self.table.loading.get() && !self.table.failed.get() && self.table.view.borrow().is_empty();
            let _ = self.content_message.SetVisibility(visibility(empty));
            // (Its text is the list's: a search made on the visualisation may have emptied it.)
            self.show_empty_message();
            if !self.table.loading.get() {
                let _ = self.progress.SetVisibility(Visibility::Collapsed);
            }
            return;
        };
        let _ = self.content_message.SetVisibility(Visibility::Collapsed);
        // The pane shows what is selected on the page, and nothing is yet.
        self.clear_visual_preview();
        // A saved log's events are as old as the log: all of it is read. A live log starts
        // with the range its definition names.
        // (So is a custom view of saved logs only.)
        let file = self.current().is_some_and(|c| {
            let paths = c.paths();
            !paths.is_empty() && paths.iter().all(|(_, file)| *file)
        });
        v.range.set(if file { Range::All } else { Range::covering(v.definitions[definition].1.events.last_ms) });
        self.build_visual_panel();
        self.load_visual(false);
    }

    /// The tab's frame: what was read and the time range, above the page.
    fn build_visual_panel(&self) {
        let v = &self.visual;
        *v.page.borrow_mut() = None;
        *v.model.borrow_mut() = None;
        let ranges: String = Range::EVERY.iter().map(|r| format!(r#"<ComboBoxItem Content="{}" />"#, esc(r.name()))).collect();
        let selected = Range::EVERY.iter().position(|r| *r == v.range.get()).unwrap_or(0);
        let markup = format!(
            r#"<Grid {{NS}} Padding="12,8,0,4" RowSpacing="8">
                <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="*" /></Grid.RowDefinitions>
                <!-- (The page has a gutter at its right for its scroll bar: this lines up with it.) -->
                <Grid ColumnSpacing="10" Margin="0,0,{GUTTER},0">
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="Auto" /></Grid.ColumnDefinitions>
                    <TextBlock x:Name="VInfo" Style="{{StaticResource CaptionTextBlockStyle}}" VerticalAlignment="Center" TextWrapping="Wrap"
                               Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                    <ComboBox x:Name="VRange" Grid.Column="1" MinWidth="150" SelectedIndex="{selected}" AutomationProperties.Name="$(visual.range)">
                        {ranges}
                    </ComboBox>
                </Grid>
                <Grid x:Name="VBody" Grid.Row="1" />
            </Grid>"#
        );
        let Ok(frame) = load::<FrameworkElement>(&markup) else { return };
        let range: ComboBox = find(&frame, "VRange");
        rt::keep(range.SelectionChanged(|sender, _| {
            let m = app();
            let index = sender.as_ref().and_then(|s| s.cast::<ComboBox>().ok()).and_then(|c| c.SelectedIndex().ok()).unwrap_or(-1);
            if let Some(r) = usize::try_from(index).ok().and_then(|i| Range::EVERY.get(i))
                && m.visual.range.replace(*r) != *r
            {
                m.load_visual(false);
            }
            Ok(())
        }));
        *v.info.borrow_mut() = Some(find(&frame, "VInfo"));
        *v.body.borrow_mut() = Some(find(&frame, "VBody"));
        let _ = v.panel.Children().and_then(|c| {
            c.Clear()?;
            c.Append(&frame)
        });
    }

    /// The open log has new events: the showing visualisation is read again shortly, once
    /// for a burst of them.
    pub fn visual_live(&self) {
        let v = &self.visual;
        if !v.is_active() || v.live_pending.replace(true) {
            return;
        }
        rt::spawn(async {
            rt::sleep(LIVE_DELAY).await;
            let m = app();
            m.visual.live_pending.set(false);
            if m.visual.is_active() && !m.table.loading.get() {
                m.load_visual(true);
            }
        });
    }

    /// Reads the open view for the selected visualisation, off the UI thread, and draws it.
    /// `quiet` for a reading nobody asked for (new events came): nothing says it is under
    /// way or done.
    pub fn load_visual(&self, quiet: bool) {
        let v = &self.visual;
        let (Some(index), Some(current)) = (v.active.get(), self.current()) else { return };
        let version = v.version.get() + 1;
        v.version.set(version);
        let (name, definition) = v.definitions[index].clone();
        let session = self.session();
        let target = match current.target(session.computer.as_deref()) {
            Ok(t) => t,
            Err(e) => return self.visual_failed(&tr!("visual.failed", error = e), false),
        };
        let since = v.range.get().ms().map_or(0, |ms| time::now().saturating_sub(ms * time::TICKS_PER_MS));
        if !quiet {
            if let Some(info) = v.info.borrow().as_ref() {
                self.set_text(info, tr!("visual.reading"));
            }
            let _ = self.progress.SetVisibility(Visibility::Visible);
        }
        let (search, searched) = self.visual_search_now();
        rt::spawn(async move {
            let result = rt::background(move || {
                let (events, capped) = visual::read(&session, &target, &definition, since)?;
                let model = visual_model(name, &definition, &events, capped, &search, session.computer.as_deref());
                Ok::<_, evtcore::Error>((Arc::new(events), capped, model))
            })
            .await;
            let m = app();
            if m.visual.version.get() != version || m.visual.active.get() != Some(index) {
                return;
            }
            if !m.table.loading.get() {
                let _ = m.progress.SetVisibility(Visibility::Collapsed);
            }
            match result {
                Ok((events, capped, model)) => {
                    *m.visual.events.borrow_mut() = Some((events, capped));
                    *m.visual.searched.borrow_mut() = searched;
                    m.visual.read_at.set(time::now());
                    m.render_visual(index, Rc::new(model), quiet);
                    // The search changed while the log was being read.
                    m.visual_search();
                }
                Err(e) => m.visual_failed(&tr!("visual.failed", error = e), e.is_access_denied() && !m.is_elevated),
            }
        });
    }

    /// The search in force: what is in the search box, once it has been applied.
    fn visual_search_now(&self) -> (Search, (String, SearchOptions)) {
        (self.table.search.borrow().clone(), (self.table.applied_text.borrow().trim().to_string(), self.table.search_options.get()))
    }

    /// The search changed: the showing visualisation is made again from the events it has,
    /// with the rows the search wants. (Called whenever the event list is filtered; nothing
    /// happens unless the search itself is another.)
    pub fn visual_search(&self) {
        let v = &self.visual;
        let (search, searched) = self.visual_search_now();
        let (Some(index), Some((events, capped))) = (v.active.get(), v.events.borrow().clone()) else { return };
        if *v.searched.borrow() == searched {
            return;
        }
        let (version, search_version) = (v.version.get(), v.search_version.get() + 1);
        v.search_version.set(search_version);
        let (name, definition) = v.definitions[index].clone();
        let computer = self.session().computer.clone();
        rt::spawn(async move {
            let model = rt::background(move || visual_model(name, &definition, &events, capped, &search, computer.as_deref())).await;
            let m = app();
            let v = &m.visual;
            if v.version.get() != version || v.search_version.get() != search_version || v.active.get() != Some(index) {
                return;
            }
            *v.searched.borrow_mut() = searched;
            m.render_visual(index, Rc::new(model), true);
        });
    }

    /// The log could not be read: nothing says "Reading…" any more, and the page gives way to
    /// why. `said` when the list of events has the same trouble and says so itself (a log that
    /// needs administrator rights: its notice has the button to restart with them), so the
    /// tab does not say it a second time underneath.
    fn visual_failed(&self, message: &str, said: bool) {
        if let Some(info) = self.visual.info.borrow().as_ref() {
            self.set_text(info, "");
        }
        if !self.table.loading.get() {
            let _ = self.progress.SetVisibility(Visibility::Collapsed);
        }
        self.show_visual_message(if said { "" } else { message });
    }

    /// Shows a line of text in place of the page.
    fn show_visual_message(&self, text: &str) {
        let v = &self.visual;
        *v.page.borrow_mut() = None;
        *v.model.borrow_mut() = None;
        let markup = format!(
            r#"<TextBlock {{NS}} Text="{}" HorizontalAlignment="Center" VerticalAlignment="Center" Margin="24,24,{right},24" TextWrapping="Wrap"
                         TextAlignment="Center" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
            esc(text),
            // (In the middle of the page, whose gutter is at its right.)
            right = 24.0 + GUTTER,
        );
        if let (Some(body), Ok(message)) = (v.body.borrow().as_ref(), load::<FrameworkElement>(&markup)) {
            let _ = body.Children().and_then(|c| {
                c.Clear()?;
                c.Append(&message)
            });
        }
    }

    /// Column widths for each level of a table's rows, from what the first rows hold.
    fn visual_widths(&self, table: &TableModel) -> Vec<Vec<f64>> {
        fn sample<'a>(rows: &'a [RowModel], depth: usize, out: &mut Vec<Vec<&'a RowModel>>) {
            if out.len() <= depth {
                out.push(Vec::new());
            }
            for r in rows {
                if out[depth].len() >= WIDTH_SAMPLE_ROWS {
                    break;
                }
                out[depth].push(r);
                sample(&r.children, depth + 1, out);
            }
        }
        let mut levels: Vec<Vec<&RowModel>> = Vec::new();
        sample(&table.rows, 0, &mut levels);
        let scale = self.text_scale.get().max(1.0);
        levels
            .iter()
            .enumerate()
            .map(|(depth, rows)| {
                let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).min(MAX_COLUMNS);
                (0..columns)
                    .map(|c| {
                        let heading = if depth == 0 { table.columns.get(c).map_or(0, |h| h.chars().count()) } else { 0 };
                        let longest = rows
                            .iter()
                            .filter_map(|r| r.cells.get(c))
                            .map(|cell| self.visual_cell(cell).chars().count())
                            .max()
                            .unwrap_or(0);
                        // The last column takes what a long text needs; the others are cut short.
                        let most = if c + 1 == columns { LAST_COLUMN_WIDEST } else { COLUMN_WIDEST };
                        (longest.max(heading) as f64 * CHARACTER_WIDTH + COLUMN_PADDING).clamp(COLUMN_NARROWEST, most) * scale
                    })
                    .collect()
            })
            .collect()
    }

    /// How many tiles fit on a line of the tab at its width.
    fn visual_tiles_per_line(&self) -> usize {
        let width = self.visual.panel.ActualWidth().unwrap_or(0.0) / self.text_scale.get().max(1.0);
        if width <= 0.0 { usize::MAX } else { ((width - TILES_PADDING) / TILE_WIDTH).floor().max(1.0) as usize }
    }

    /// Whether the tab is wide enough for two charts side by side.
    fn visual_wide(&self) -> bool {
        self.visual.panel.ActualWidth().unwrap_or(0.0) / self.text_scale.get().max(1.0) >= 2.0 * CHART_WIDTH
    }

    /// Where each item of a page goes: its row, its column and how many columns it takes. One
    /// is under the other, but two charts in a row sit side by side in a wide tab.
    fn visual_places(&self, model: &Model) -> Vec<(usize, usize, usize)> {
        let wide = self.visual_wide();
        let mut places: Vec<(usize, usize, usize)> = Vec::new();
        let mut row = 0;
        for (i, item) in model.items.iter().enumerate() {
            let chart = matches!(item, Item::Chart(_));
            let beside = wide && chart && i > 0 && matches!(model.items[i - 1], Item::Chart(_)) && places[i - 1] == (row - 1, 0, 1);
            let pair = wide && chart && !beside && matches!(model.items.get(i + 1), Some(Item::Chart(_)));
            if beside {
                places.push((row - 1, 1, 1));
            } else {
                places.push((row, 0, if pair { 1 } else { 2 }));
                row += 1;
            }
        }
        places
    }

    /// What a page for a model is built for: when it differs, the page is built again.
    fn visual_shape(&self, model: &Model) -> String {
        let per_line = self.visual_tiles_per_line();
        model
            .items
            .iter()
            .map(|item| match item {
                Item::Section(_) => "s".to_string(),
                Item::Text(_) => "x".to_string(),
                Item::Tiles(tiles) => format!("t{}/{}", tiles.len(), per_line.min(tiles.len())),
                Item::Timeline(_) => "l".to_string(),
                Item::Chart(_) => "c".to_string(),
                Item::Table(table) => format!("b{}", table.columns.len()),
            })
            .chain([format!("w{}", self.visual_wide())])
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Builds the page for a model: every element it will ever show, empty.
    fn build_visual_page(&self, definition: usize, model: &Model) -> Option<Page> {
        let row_height = ROW_HEIGHT * self.text_scale.get().max(1.0);
        let per_line = self.visual_tiles_per_line();
        let mut rows = String::new();
        let mut items = String::new();
        // One table takes the room the page has left, and scrolls its rows. With several, each
        // is as tall as its rows up to a limit, and the page scrolls.
        let several = model.items.iter().filter(|i| matches!(i, Item::Table(_))).count() > 1;
        let table_height = if several { format!(r#" MaxHeight="{:.0}""#, TABLE_MOST_ROWS * row_height) } else { String::new() };
        let places = self.visual_places(model);
        for (i, item) in model.items.iter().enumerate() {
            let (row, column, span) = places[i];
            let place = format!(r#"Grid.Row="{row}" Grid.Column="{column}" Grid.ColumnSpan="{span}""#);
            if column == 0 {
                rows.push_str(if matches!(item, Item::Table(_)) && !several {
                    r#"<RowDefinition Height="*" />"#
                } else {
                    r#"<RowDefinition Height="Auto" />"#
                });
            }
            items.push_str(&match item {
                Item::Section(text) => {
                    format!(r#"<TextBlock {place} Text="{}" Style="{{StaticResource Section}}" TextWrapping="Wrap" Margin="0,4,0,0" />"#, esc(text))
                }
                Item::Text(text) => format!(
                    r#"<TextBlock {place} Text="{}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                    esc(text)
                ),
                // Drawn again for each model: their bars are the model's.
                Item::Timeline(_) => format!(r#"<Grid x:Name="VLine{i}" {place} />"#),
                Item::Chart(_) => format!(r#"<Grid x:Name="VChart{i}" {place} />"#),
                Item::Tiles(tiles) => {
                    let per_line = per_line.min(tiles.len()).max(1);
                    // (The tiles share the tab's width, so that they line up with the cards
                    // under them, up to a width: a few tiles in a wide tab stay at the start
                    // of the line, as the WinUI Gallery's do, rather than stretch.)
                    let column = format!(r#"<ColumnDefinition Width="*" MaxWidth="{:.0}" />"#, TILE_WIDEST * self.text_scale.get().max(1.0));
                    let columns = column.repeat(per_line);
                    let lines = r#"<RowDefinition Height="Auto" />"#.repeat(tiles.len().div_ceil(per_line));
                    let cards: String = tiles
                        .iter()
                        .enumerate()
                        .map(|(n, t)| {
                            let (glyph, brush) = icon_glyph(t.icon);
                            // (As the Overview's tiles: the number at the top, beside the icon,
                            // so the numbers of a line line up however many lines a label takes.
                            // The number is named with its label, so the two are read as one:
                            // "Failed 2".)
                            format!(
                                r#"<Grid Grid.Row="{line}" Grid.Column="{column}" Style="{{StaticResource Tile}}">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                                    {icon}
                                    <StackPanel Grid.Column="1">
                                        <TextBlock x:Name="VT{i}_{n}" Style="{{StaticResource SubtitleTextBlockStyle}}" />
                                        <TextBlock Text="{label}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}"
                                                   AutomationProperties.AccessibilityView="Raw" />
                                    </StackPanel>
                                </Grid>"#,
                                icon = xaml::tile_icon(glyph, brush),
                                line = n / per_line,
                                column = n % per_line,
                                label = esc(&t.label),
                            )
                        })
                        .collect();
                    format!(
                        r#"<Grid {place} ColumnSpacing="8" RowSpacing="8">
                            <Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions><Grid.RowDefinitions>{lines}</Grid.RowDefinitions>{cards}</Grid>"#
                    )
                }
                Item::Table(table) => {
                    let headings: String = table
                        .columns
                        .iter()
                        .take(MAX_COLUMNS)
                        .enumerate()
                        .map(|(c, h)| {
                            format!(
                                r#"<TextBlock x:Name="VH{i}_{c}" Width="80" Text="{}" Style="{{StaticResource Cell}}" FontSize="12" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}"
                                           AutomationProperties.AccessibilityView="Raw" />"#,
                                esc(h)
                            )
                        })
                        .collect();
                    let cells: String = (0..MAX_COLUMNS)
                        .map(|c| format!(r#"<TextBlock Width="{{Binding [W{c}]}}" Text="{{Binding [C{c}]}}" Style="{{StaticResource Cell}}" AutomationProperties.AccessibilityView="Raw" />"#))
                        .collect();
                    let icons: String = TONES
                        .iter()
                        .enumerate()
                        .map(|(n, tone)| {
                            let (glyph, brush) = tone_glyph(*tone);
                            format!(
                                r#"<TextBlock Grid.Column="1" Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="13" Foreground="{{ThemeResource {brush}}}" Visibility="{{Binding [T{n}]}}" AutomationProperties.AccessibilityView="Raw" />"#
                            )
                        })
                        .collect();
                    format!(
                        r#"<ScrollViewer x:Name="VScroll{i}" {place} HorizontalScrollMode="Auto" HorizontalScrollBarVisibility="Auto" AutomationProperties.AccessibilityView="Raw"
                                         VerticalScrollMode="Disabled" VerticalScrollBarVisibility="Disabled">
                          <Grid x:Name="VTable{i}" HorizontalAlignment="Left">
                            <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="*" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                            <Grid BorderBrush="{{ThemeResource DividerStrokeColorDefaultBrush}}" BorderThickness="0,0,0,1" Padding="10,3,12,3" ColumnSpacing="4">
                                <Grid.ColumnDefinitions><ColumnDefinition Width="16" /><ColumnDefinition Width="20" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                                <StackPanel Grid.Column="2" Orientation="Horizontal">{headings}</StackPanel>
                            </Grid>
                            <ListBox x:Name="VList{i}" Grid.Row="1"{table_height} SelectionMode="Single" Padding="0,2,0,4" Background="Transparent"
                                     ItemContainerStyle="{{StaticResource DenseRow}}" AutomationProperties.Name="{name}"
                                     AutomationProperties.HelpText="$(visual.table.help)"
                                     ScrollViewer.HorizontalScrollBarVisibility="Disabled">
                                <ListBox.ItemContainerTransitions><TransitionCollection /></ListBox.ItemContainerTransitions>
                                <ListBox.ItemTemplate>
                                    <DataTemplate>
                                        <Grid Margin="{{Binding [Indent]}}" ColumnSpacing="4" Background="Transparent" MinHeight="{row_height}"
                                              AutomationProperties.Name="{{Binding [Say]}}" AutomationProperties.AccessibilityView="Raw">
                                            <Grid.ColumnDefinitions><ColumnDefinition Width="16" /><ColumnDefinition Width="20" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                                            <Grid x:Name="VChevron" Background="Transparent" Visibility="{{Binding [ChevronVis]}}">
                                                <TextBlock Text="{{Binding [Chevron]}}" Style="{{StaticResource Glyph}}" FontSize="9" IsHitTestVisible="False"
                                                           Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />
                                            </Grid>
                                            {icons}
                                            <StackPanel Grid.Column="2" Orientation="Horizontal">{cells}</StackPanel>
                                        </Grid>
                                    </DataTemplate>
                                </ListBox.ItemTemplate>
                            </ListBox>
                            <TextBlock x:Name="VFull{i}" Grid.Row="2" Text="$(visual.truncated)" FontSize="12" Margin="10,2" Visibility="Collapsed"
                                       Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />
                          </Grid>
                        </ScrollViewer>"#,
                        // (Named by the section it is in, when the page has sections: a page
                        // may have more than one table.)
                        name = esc(&tr!(
                            "visual.table",
                            name = model.items[..i]
                                .iter()
                                .rev()
                                .find_map(|x| if let Item::Section(s) = x { Some(s.as_str()) } else { None })
                                .unwrap_or(&model.name)
                        )),
                    )
                }
            });
        }
        // The page scrolls when the tab is too short for it. One table's row is as tall as the
        // tab leaves it (`fit_visual_height`), so that its rows scroll, not the page.
        let table_row = places.iter().zip(&model.items).find(|(_, i)| matches!(i, Item::Table(_))).map(|(p, _)| p.0);
        let fill = if several { None } else { table_row };
        let height = match fill {
            Some(_) => format!(r#" Height="{:.0}""#, self.visual_page_room().max(TABLE_LEAST * row_height)),
            None => String::new(),
        };
        let markup = format!(
            r#"<ScrollViewer {{NS}} VerticalScrollBarVisibility="Auto" HorizontalScrollMode="Disabled" HorizontalScrollBarVisibility="Disabled">
                <Grid x:Name="VPage" RowSpacing="8" ColumnSpacing="8" Margin="0,0,{GUTTER},8"{height}>
                    <Grid.ColumnDefinitions><ColumnDefinition Width="*" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                    <Grid.RowDefinitions>{rows}</Grid.RowDefinitions>{items}
                </Grid>
            </ScrollViewer>"#
        );
        let root: FrameworkElement = load(&markup).ok()?;
        let grid: Grid = find(&root, "VPage");
        let fill = fill.map(|row| (grid, row as u32));
        let mut tables = Vec::new();
        for (item, shown) in model.items.iter().enumerate() {
            let Item::Table(table) = shown else { continue };
            let view = Rc::new(TableView {
                item,
                list: find(&root, &format!("VList{item}")),
                vlist: Virtual::new(move |position| app().visual_row(item, position), move |row| app().visual_position(item, row)),
                flat: RefCell::new(Vec::new()),
                open: RefCell::new(HashSet::new()),
                rows: RefCell::new(HashMap::new()),
                widths: RefCell::new(Vec::new()),
                headings: (0..table.columns.len().min(MAX_COLUMNS)).map(|c| find(&root, &format!("VH{item}_{c}"))).collect(),
                focused: Cell::new(false),
                frame: find(&root, &format!("VTable{item}")),
                scroller: find(&root, &format!("VScroll{item}")),
            });
            let _ = view.list.SetItemsSource(&view.vlist.source);
            self.wire_visual_list(&view);
            tables.push(view);
        }
        Some(Page { definition, shape: self.visual_shape(model), root, tables, fill })
    }

    /// The height the tab has for its page.
    fn visual_page_room(&self) -> f64 {
        let body = self.visual.body.borrow().as_ref().and_then(|b| b.ActualHeight().ok()).unwrap_or(0.0);
        (body - PAGE_SPACING).floor()
    }

    /// Makes a page of one table as tall as the tab, or taller when the table would be left
    /// too few rows: then the page scrolls.
    fn fit_visual_height(&self) {
        let page = self.visual.page.borrow();
        let Some((grid, fill)) = page.as_ref().and_then(|p| p.fill.as_ref()) else { return };
        let room = self.visual_page_room();
        if room <= 0.0 {
            return;
        }
        let Ok(rows) = grid.RowDefinitions() else { return };
        let count = rows.Size().unwrap_or(0);
        let others: f64 = (0..count).filter(|r| r != fill).filter_map(|r| rows.GetAt(r).and_then(|d| d.ActualHeight()).ok()).sum();
        let spacing = PAGE_SPACING * f64::from(count.saturating_sub(1));
        let least = TABLE_LEAST * ROW_HEIGHT * self.text_scale.get().max(1.0);
        let height = room.max((others + spacing + least).ceil());
        if differs(grid.Height().unwrap_or(f64::NAN), height) {
            let _ = grid.SetHeight(height);
        }
    }

    /// Draws a model on the page (built first, if it is not the page of this model's kind).
    fn render_visual(&self, definition: usize, model: Rc<Model>, quiet: bool) {
        let v = &self.visual;
        let Some(body) = v.body.borrow().clone() else { return };
        let mut status = trn!("visual.read", model.events, time = self.format_time(v.read_at.get()));
        if model.capped {
            let cap = v.definitions[definition].1.events.max;
            status = format!("{status}  {}", tr!("visual.capped", count = strings::number(cap as u64)));
        }
        if let Some(wanted) = model.wanted {
            status = format!("{status}  {}", trn!("visual.matching", wanted));
        }
        if let Some(info) = v.info.borrow().as_ref() {
            self.set_text(info, &status);
        }
        if model.events == 0 {
            return self.show_visual_message(tr!("visual.empty"));
        }
        if model.wanted == Some(0) {
            return self.show_visual_message(tr!("visual.nomatch"));
        }
        // Events, but none that make a row: a filter (the view's, or one on the log) may have
        // left out the events that start one, such as a lookup's first.
        let tables = model.items.iter().filter_map(|i| if let Item::Table(t) = i { Some(t) } else { None }).collect::<Vec<_>>();
        if !tables.is_empty() && tables.iter().all(|t| t.rows.is_empty()) {
            return self.show_visual_message(tr!("visual.norows"));
        }
        // What is selected in each table, by identity, read from the model being replaced.
        let selected: Vec<(usize, Vec<String>)> = v
            .tables()
            .iter()
            .filter_map(|t| {
                let (path, old) = self.visual_selection(t)?;
                let Item::Table(table) = old.items.get(t.item)? else { return None };
                Some((t.item, ids_of(table, &path)?))
            })
            .collect();
        let fits = v.page.borrow().as_ref().is_some_and(|p| p.definition == definition && p.shape == self.visual_shape(&model));
        if !fits {
            // Rows that were open stay open when only the layout changes.
            let open: Vec<(usize, HashSet<Vec<String>>)> = match v.page.borrow().as_ref() {
                Some(p) if p.definition == definition => p.tables.iter().map(|t| (t.item, t.open.borrow().clone())).collect(),
                _ => Vec::new(),
            };
            let Some(page) = self.build_visual_page(definition, &model) else { return };
            for t in &page.tables {
                if let Some((_, was)) = open.iter().find(|(item, _)| *item == t.item) {
                    *t.open.borrow_mut() = was.clone();
                }
            }
            let _ = body.Children().and_then(|c| {
                c.Clear()?;
                c.Append(&page.root)
            });
            v.bars.borrow_mut().clear();
            *v.page.borrow_mut() = Some(page);
        }
        *v.model.borrow_mut() = Some(model.clone());
        let Some(root) = v.page.borrow().as_ref().map(|p| p.root.clone()) else { return };
        for (i, item) in model.items.iter().enumerate() {
            match item {
                Item::Tiles(tiles) => {
                    for (n, t) in tiles.iter().enumerate() {
                        let value: TextBlock = find(&root, &format!("VT{i}_{n}"));
                        let number = strings::number(t.value);
                        self.set_text(&value, &number);
                        crate::a11y::set_name(&value, &format!("{} {number}", t.label));
                    }
                }
                Item::Table(table) => {
                    let Some(view) = v.table(i) else { continue };
                    let widths = self.visual_widths(table);
                    for (c, h) in view.headings.iter().enumerate() {
                        let _ = h.SetWidth(widths.first().and_then(|l| l.get(c)).copied().unwrap_or(COLUMN_WIDTH));
                    }
                    *view.widths.borrow_mut() = widths;
                    self.fit_visual_table(&view);
                    let full: TextBlock = find(&root, &format!("VFull{i}"));
                    let _ = full.SetVisibility(visibility(table.truncated));
                    let select = selected.iter().find(|(item, _)| *item == i).map(|(_, ids)| ids.clone());
                    self.fill_visual_table(&view, select);
                }
                Item::Timeline(timeline) => self.draw_visual_timeline(&root, i, timeline),
                Item::Chart(chart) => self.draw_visual_chart(&root, i, chart),
                Item::Section(_) | Item::Text(_) => {}
            }
        }
        if !quiet {
            self.announce(&status, "visual", false);
        }
    }

    /// Builds the page again when the tab's width asks for another layout (after each layout
    /// pass, from compact.rs; it does nothing unless a tile more or less fits on a line).
    pub fn fit_visual(&self) {
        let v = &self.visual;
        let Some(definition) = v.active.get() else { return };
        let Some(model) = v.model.borrow().clone() else { return };
        if v.page.borrow().as_ref().is_some_and(|p| p.shape != self.visual_shape(&model)) {
            self.render_visual(definition, model, true);
        }
        for t in v.tables() {
            self.fit_visual_table(&t);
        }
        self.fit_visual_height();
    }

    /// Makes a table as wide as its widest rows need, and at least as wide as the tab: it
    /// scrolls sideways, headings and rows together, when the tab is narrower.
    fn fit_visual_table(&self, view: &TableView) {
        let around = ROW_ARROW + ROW_ICON + ROW_PADDING;
        let needed = view
            .widths
            .borrow()
            .iter()
            .enumerate()
            .map(|(depth, columns)| depth as f64 * INDENT + columns.iter().sum::<f64>() + around)
            .fold(0.0, f64::max);
        let width = needed.max(view.scroller.ActualWidth().unwrap_or(0.0)).floor();
        if width > 0.0 && differs(view.frame.Width().unwrap_or(f64::NAN), width) {
            let _ = view.frame.SetWidth(width);
        }
    }

    /// The model, when a view's item in it is a table.
    fn visual_table_model(&self, view: &TableView) -> Option<Rc<Model>> {
        self.visual.model.borrow().clone().filter(|m| matches!(m.items.get(view.item), Some(Item::Table(_))))
    }

    /// What a screen reader says for a row. A top-level row says its columns' names with their values ("name.invalid, Lookups 2,
    /// Failed 2"); the first is what the row is, and needs none. The rows inside have columns
    /// of their own, without names.
    fn visual_row_say(&self, table: &TableModel, row: &RowModel, depth: usize, open: Option<bool>) -> String {
        let mut parts: Vec<String> = Vec::new();
        let tone = tone_name(row.tone);
        if !tone.is_empty() {
            parts.push(tone.to_string());
        }
        for (c, cell) in row.cells.iter().enumerate() {
            let value = self.visual_cell(cell);
            if value.is_empty() {
                continue;
            }
            match table.columns.get(c).filter(|h| depth == 0 && c > 0 && !h.is_empty()) {
                Some(heading) => parts.push(format!("{heading} {value}")),
                None => parts.push(value),
            }
        }
        match open {
            Some(true) => parts.push(tr!("visual.row.open").to_string()),
            Some(false) => parts.push(tr!("visual.row.closed").to_string()),
            None => {}
        }
        if depth > 0 {
            parts.push(tr!("visual.row.level", level = depth + 1));
        }
        parts.join(", ")
    }

    /// The row a table's list shows at a position, made when the list first asks for it.
    fn visual_row(&self, item: usize, position: u32) -> Option<IInspectable> {
        let view = self.visual.table(item)?;
        if let Some(row) = view.rows.borrow().get(&position) {
            return row.cast().ok();
        }
        let model = self.visual_table_model(&view)?;
        let Item::Table(table) = model.items.get(item)? else { return None };
        let path = view.flat.borrow().get(position as usize)?.clone();
        let row = row_at(table, &path)?;
        let depth = path.len() - 1;
        let open = (!row.children.is_empty()).then(|| ids_of(table, &path).is_some_and(|ids| view.open.borrow().contains(&ids)));
        let widths = view.widths.borrow();
        let widths = widths.get(depth);
        let mut entries: Vec<(String, IInspectable)> = vec![
            ("Pos".into(), bbox(i64::from(position))),
            ("Indent".into(), bbox(Thickness { Left: depth as f64 * INDENT, Top: 0.0, Right: 0.0, Bottom: 0.0 })),
            ("Chevron".into(), bstr(chevron(open == Some(true)))),
            ("ChevronVis".into(), bbox(visibility(open.is_some()))),
            ("Say".into(), bstr(&self.visual_row_say(table, row, depth, open))),
        ];
        for (n, tone) in TONES.iter().enumerate() {
            // Information is the ordinary case: it has no icon.
            entries.push((format!("T{n}"), bbox(visibility(row.tone == *tone && *tone != Tone::Info))));
        }
        for c in 0..MAX_COLUMNS {
            entries.push((format!("C{c}"), bstr(&row.cells.get(c).map(|cell| self.visual_cell(cell)).unwrap_or_default())));
            entries.push((format!("W{c}"), bbox(widths.and_then(|w| w.get(c)).copied().unwrap_or(0.0))));
        }
        let entries: Vec<(&str, IInspectable)> = entries.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let made = xaml::row(&entries);
        let boxed = made.cast().ok();
        view.rows.borrow_mut().insert(position, made);
        boxed
    }

    /// Where a row made by `visual_row` is in its list.
    fn visual_position(&self, item: usize, row: &IInspectable) -> Option<u32> {
        let row: Row = row.cast().ok()?;
        let position = unbox_i64(&xaml::get(&row, "Pos")?)? as u32;
        let view = self.visual.table(item)?;
        (position < view.vlist.len()).then_some(position)
    }

    /// Lists a table's visible rows again: the top rows, and the rows under each open one.
    /// `select` is the row to select afterwards, by identity (else the selection stays where
    /// it is in the list).
    fn fill_visual_table(&self, view: &TableView, select: Option<Vec<String>>) {
        let Some(model) = self.visual_table_model(view) else { return };
        let Some(Item::Table(table)) = model.items.get(view.item) else { return };
        fn collect(
            rows: &[RowModel],
            path: &mut Vec<usize>,
            ids: &mut Vec<String>,
            open: &HashSet<Vec<String>>,
            out: &mut Vec<Vec<usize>>,
        ) {
            for (i, r) in rows.iter().enumerate() {
                path.push(i);
                ids.push(r.id.clone());
                out.push(path.clone());
                if !r.children.is_empty() && open.contains(ids) {
                    collect(&r.children, path, ids, open, out);
                }
                path.pop();
                ids.pop();
            }
        }
        let mut flat = Vec::new();
        collect(&table.rows, &mut Vec::new(), &mut Vec::new(), &view.open.borrow(), &mut flat);
        let position = select.and_then(|ids| flat.iter().position(|p| ids_of(table, p).is_some_and(|have| have == ids)));
        let count = flat.len();
        self.visual.suppress.set(true);
        view.rows.borrow_mut().clear();
        *view.flat.borrow_mut() = flat;
        // (Listing the rows again takes the focus off the row it was on.)
        let focused = view.focused.get();
        view.vlist.reset(count);
        if let Some(p) = position {
            let _ = view.list.SetSelectedIndex(p as i32);
        }
        self.visual.suppress.set(false);
        if focused && position.is_some() {
            self.focus_visual_row(view);
            view.focused.set(true);
        }
    }

    /// The path of a list's selected row, and the model it is a path into.
    fn visual_selection(&self, view: &TableView) -> Option<(Vec<usize>, Rc<Model>)> {
        let index = usize::try_from(view.list.SelectedIndex().unwrap_or(-1)).ok()?;
        let path = view.flat.borrow().get(index).cloned()?;
        Some((path, self.visual_table_model(view)?))
    }

    /// Opens or closes a row that has rows under it.
    fn toggle_visual_row(&self, view: &TableView, path: &[usize]) {
        let Some(model) = self.visual_table_model(view) else { return };
        let Some(Item::Table(table)) = model.items.get(view.item) else { return };
        let Some(row) = row_at(table, path).filter(|r| !r.children.is_empty()) else { return };
        let Some(ids) = ids_of(table, path) else { return };
        let now_open = {
            let mut open = view.open.borrow_mut();
            if open.remove(&ids) {
                // Closing a row closes the rows under it too.
                open.retain(|p| !p.starts_with(&ids));
                false
            } else {
                open.insert(ids.clone());
                true
            }
        };
        self.fill_visual_table(view, Some(ids));
        self.focus_visual_row(view);
        self.announce(&self.visual_row_say(table, row, path.len() - 1, Some(now_open)), "visual", false);
    }

    fn focus_visual_row(&self, view: &TableView) {
        let _ = view.list.UpdateLayout();
        let index = view.list.SelectedIndex().unwrap_or(-1);
        if index >= 0
            && let Ok(c) = view.list.ContainerFromIndex(index).and_then(|c| c.cast::<Control>())
        {
            let _ = c.Focus(FocusState::Keyboard);
        }
    }

    /// Where a row's event is in the list of events, if the list shows it (it may still be
    /// loading, or a search may hide it).
    fn visual_event_index(&self, event: &EventRef) -> Option<u32> {
        let index = self
            .table
            .events
            .borrow()
            .iter()
            .position(|e| e.record_id == event.record_id && e.channel.eq_ignore_ascii_case(&event.channel))? as u32;
        self.table.view.borrow().contains(&index).then_some(index)
    }

    /// Shows a row's event in the preview pane: by selecting it in the list of events when
    /// the list shows it, else by reading it from the log.
    fn preview_visual_event(&self, event: &EventRef) {
        let v = &self.visual;
        let version = v.preview_version.get() + 1;
        v.preview_version.set(version);
        if let Some(index) = self.visual_event_index(event) {
            // (Selecting the event the list has selected already changes nothing in it.)
            let already = self.table.selected_event.get() == Some(index);
            self.select_event(index, false);
            if already {
                self.show_preview(Some(index));
            }
            return;
        }
        let Some(current) = self.current() else { return };
        // From the saved log it is in (a custom view's, when the view has one), else its log.
        let files: Vec<String> = current.paths().into_iter().filter(|(_, file)| *file).map(|(path, _)| path).collect();
        let origin = match files.as_slice() {
            [file] => Origin::File(file.clone()),
            _ => Origin::Channel(event.channel.clone()),
        };
        let session = self.session();
        let record_id = event.record_id;
        rt::spawn(async move {
            let from = origin.clone();
            let read = rt::background(move || evtcore::query::message_of(&session, &from, record_id).map(|(record, _)| record).ok()).await;
            let m = app();
            if m.visual.preview_version.get() != version || !m.visual.is_active() {
                return;
            }
            match read {
                Some(record) => {
                    m.preview.view.show(&record, origin, &|t| app().format_time(t));
                    m.preview.view.ensure_xml();
                }
                None => m.preview.view.clear(),
            }
        });
    }

    /// The preview pane shows nothing: what is selected has no one event.
    fn clear_visual_preview(&self) {
        let v = &self.visual;
        v.preview_version.set(v.preview_version.get() + 1);
        self.preview.view.clear();
    }

    /// Enter or a double-click on a row: its event, in the list of events.
    fn open_visual_row(&self, view: &TableView) {
        let Some((path, model)) = self.visual_selection(view) else { return };
        let Some(Item::Table(table)) = model.items.get(view.item) else { return };
        let Some(row) = row_at(table, &path) else { return };
        match &row.event {
            Some(event) => self.open_visual_event(event),
            None => self.toggle_visual_row(view, &path),
        }
    }

    /// Goes to an event in the list of events (the Events tab), if the list shows it.
    fn open_visual_event(&self, event: &EventRef) {
        match self.visual_event_index(event) {
            Some(index) => {
                self.select_event(index, false);
                // The Events tab's Checked handler shows the list.
                let events = self.visual.tabs.borrow().first().cloned();
                if let Some(events) = events {
                    let _ = events.SetIsChecked(Some(true));
                }
                self.table.focus();
            }
            None => self.set_status(tr!("visual.event.missing")),
        }
    }

    fn wire_visual_list(&self, view: &Rc<TableView>) {
        let list = &view.list;
        let item = view.item;
        rt::keep(list.GotFocus(move |_, _| {
            if let Some(view) = app().visual.table(item) {
                view.focused.set(true);
            }
            Ok(())
        }));
        rt::keep(list.LostFocus(move |_, _| {
            if let Some(view) = app().visual.table(item) {
                view.focused.set(false);
            }
            Ok(())
        }));
        rt::keep(list.SelectionChanged(move |_, _| {
            let m = app();
            if m.visual.suppress.get() {
                return Ok(());
            }
            let Some(view) = m.visual.table(item) else { return Ok(()) };
            if let Some((path, model)) = m.visual_selection(&view)
                && let Some(Item::Table(table)) = model.items.get(item)
                && let Some(event) = row_at(table, &path).and_then(|r| r.event.as_ref())
            {
                m.preview_visual_event(event);
            } else {
                // (A row of many events, such as a name's lookups, has no one event to show.)
                m.clear_visual_preview();
            }
            Ok(())
        }));
        rt::keep(list.Tapped(move |_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            // A tap on a row's arrow opens or closes it.
            if xaml::ancestor_name(&a.OriginalSource()?, &["VChevron"]).is_some() {
                let m = app();
                if let Some(view) = m.visual.table(item)
                    && let Some((path, _)) = m.visual_selection(&view)
                {
                    m.toggle_visual_row(&view, &path);
                }
            }
            Ok(())
        }));
        rt::keep(list.DoubleTapped(move |_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            let m = app();
            if xaml::ancestor_name(&a.OriginalSource()?, &["VChevron"]).is_none()
                && let Some(view) = m.visual.table(item)
            {
                m.open_visual_row(&view);
            }
            Ok(())
        }));
        rt::keep(list.PreviewKeyDown(move |_, args| {
            let Some(a) = args.as_ref() else { return Ok(()) };
            let m = app();
            let Some(view) = m.visual.table(item) else { return Ok(()) };
            let Some((path, model)) = m.visual_selection(&view) else { return Ok(()) };
            let Some(Item::Table(table)) = model.items.get(item) else { return Ok(()) };
            let Some(row) = row_at(table, &path) else { return Ok(()) };
            // The arrow that points into the rows opens one; the other closes it, or goes to
            // the row it is under. Which is which follows the reading direction.
            let (open, close) = if strings::rtl() { (VirtualKey::Left, VirtualKey::Right) } else { (VirtualKey::Right, VirtualKey::Left) };
            let is_open = ids_of(table, &path).is_some_and(|ids| view.open.borrow().contains(&ids));
            let key = a.Key().unwrap_or_default();
            let handled = if key == open && !row.children.is_empty() && !is_open || key == close && is_open {
                m.toggle_visual_row(&view, &path);
                true
            } else if key == close && path.len() > 1 {
                let parent = &path[..path.len() - 1];
                let position = view.flat.borrow().iter().position(|p| p == parent);
                if let Some(i) = position {
                    let _ = view.list.SetSelectedIndex(i as i32);
                    m.focus_visual_row(&view);
                }
                true
            } else if key == VirtualKey::Enter {
                m.open_visual_row(&view);
                true
            } else {
                false
            };
            if handled {
                a.SetHandled(true)?;
            }
            Ok(())
        }));
    }

    /// Writes the rows again: how times are written has changed.
    pub fn refresh_visual_rows(&self) {
        for t in self.visual.tables() {
            let selected = self.visual_selection(&t).and_then(|(path, model)| match model.items.get(t.item) {
                Some(Item::Table(table)) => ids_of(table, &path),
                _ => None,
            });
            self.fill_visual_table(&t, selected);
        }
    }

    /// Moves the keyboard focus to the visualisation: its first table, else its first control.
    pub fn focus_visual(&self) {
        let first = self.visual.tables().first().cloned();
        match first {
            Some(view) if view.list.SelectedIndex().unwrap_or(-1) >= 0 => self.focus_visual_row(&view),
            Some(view) if view.vlist.len() > 0 => {
                let _ = view.list.SetSelectedIndex(0);
                self.focus_visual_row(&view);
            }
            _ => {
                use winui3::Microsoft::UI::Xaml::Input::FocusManager;
                let first = FocusManager::FindFirstFocusableElement(&self.visual.panel).and_then(|e| e.cast::<Control>());
                if let Ok(c) = first {
                    let _ = c.Focus(FocusState::Keyboard);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Timelines and charts
// ---------------------------------------------------------------------------------------------

/// The bars of a timeline or chart on the page. They are one tab stop: the arrow keys move
/// between them.
struct Bars {
    buttons: Vec<RadioButton>,
    /// Each lane's bars (indexes into `buttons`), oldest first. A chart is one lane.
    lanes: Vec<Vec<usize>>,
    ids: Vec<String>,
    starts: Vec<u64>,
    events: Vec<Option<EventRef>>,
    /// The bar the Tab key stops at: the one last focused.
    current: Cell<usize>,
}

impl Bars {
    fn lane_of(&self, bar: usize) -> Option<(usize, usize)> {
        self.lanes.iter().enumerate().find_map(|(l, bars)| bars.iter().position(|&b| b == bar).map(|p| (l, p)))
    }
}

impl Main {
    /// A duration in file time ticks, as text.
    fn visual_duration(&self, ticks: u64) -> String {
        self.visual_cell(&visual::Cell::of(Value::Duration(ticks as i64)))
    }

    /// Puts a timeline's or chart's markup on the page in place of the last one, wires its
    /// bars and keeps the keyboard on the bar it was on.
    #[allow(clippy::too_many_arguments)]
    fn show_visual_bars(
        &self,
        root: &FrameworkElement,
        host: &str,
        item: usize,
        markup: &str,
        lanes: Vec<Vec<usize>>,
        ids: Vec<String>,
        starts: Vec<u64>,
        events: Vec<Option<EventRef>>,
    ) {
        let v = &self.visual;
        let host: Grid = find(root, host);
        // Where the keyboard was, if it was on one of this item's bars.
        let (was, focused) = match v.bars.borrow().get(&item) {
            Some(old) => (
                old.ids.get(old.current.get()).cloned(),
                old.buttons.iter().any(|b| b.FocusState().is_ok_and(|s| s != FocusState::Unfocused)),
            ),
            None => (None, false),
        };
        let Ok(drawn) = load::<FrameworkElement>(markup) else { return };
        let buttons: Vec<RadioButton> = (0..ids.len()).map(|k| find(&drawn, &format!("VBar{item}_{k}"))).collect();
        let current = was.and_then(|id| ids.iter().position(|i| *i == id)).unwrap_or(ids.len().saturating_sub(1));
        for (k, b) in buttons.iter().enumerate() {
            let _ = b.SetIsTabStop(k == current);
            let _ = b.SetIsChecked(Some(k == current));
            rt::keep(b.GotFocus(move |_, _| {
                app().visual_bar_focused(item, k);
                Ok(())
            }));
            rt::keep(b.DoubleTapped(move |_, _| {
                app().open_visual_bar(item, k);
                Ok(())
            }));
            rt::keep(b.PreviewKeyDown(move |_, args| {
                let Some(a) = args.as_ref() else { return Ok(()) };
                if app().visual_bar_key(item, k, a.Key().unwrap_or_default()) {
                    a.SetHandled(true)?;
                }
                Ok(())
            }));
        }
        let _ = host.Children().and_then(|c| {
            c.Clear()?;
            c.Append(&drawn)
        });
        let bars = Bars { buttons, lanes, ids, starts, events, current: Cell::new(current) };
        if focused && let Some(b) = bars.buttons.get(current) {
            let _ = host.UpdateLayout();
            let _ = b.Focus(FocusState::Keyboard);
        }
        v.bars.borrow_mut().insert(item, bars);
    }

    /// A bar got the keyboard focus (or a click): it is the one the Tab key comes back to, and
    /// the preview pane shows its event.
    fn visual_bar_focused(&self, item: usize, bar: usize) {
        let event = {
            let all = self.visual.bars.borrow();
            let Some(bars) = all.get(&item) else { return };
            let was = bars.current.replace(bar);
            if was != bar {
                if let Some(b) = bars.buttons.get(was) {
                    let _ = b.SetIsTabStop(false);
                }
                if let Some(b) = bars.buttons.get(bar) {
                    let _ = b.SetIsTabStop(true);
                }
            }
            // The bar with the focus is the selected one (a radio button of its group).
            if let Some(b) = bars.buttons.get(bar) {
                let _ = b.SetIsChecked(Some(true));
            }
            bars.events.get(bar).cloned().flatten()
        };
        match event {
            Some(event) => self.preview_visual_event(&event),
            None => self.clear_visual_preview(),
        }
    }

    /// Enter or a double-click on a bar: its event, in the list of events.
    fn open_visual_bar(&self, item: usize, bar: usize) {
        let event = self.visual.bars.borrow().get(&item).and_then(|b| b.events.get(bar).cloned().flatten());
        if let Some(event) = event {
            self.open_visual_event(&event);
        }
    }

    /// A key on a bar: Left and Right go along its lane, Up and Down to the bar nearest in
    /// time in the lane above or below, Home and End to the lane's ends, Enter to the bar's
    /// event. True when the key was used.
    fn visual_bar_key(&self, item: usize, bar: usize, key: VirtualKey) -> bool {
        if key == VirtualKey::Enter {
            self.open_visual_bar(item, bar);
            return true;
        }
        let target = {
            let all = self.visual.bars.borrow();
            let Some(bars) = all.get(&item) else { return false };
            let Some((lane, at)) = bars.lane_of(bar) else { return false };
            let (back, forward) =
                if strings::rtl() { (VirtualKey::Right, VirtualKey::Left) } else { (VirtualKey::Left, VirtualKey::Right) };
            let in_lane = &bars.lanes[lane];
            let other = |l: usize| -> Option<usize> {
                let start = bars.starts[bar];
                bars.lanes.get(l)?.iter().copied().min_by_key(|&b| bars.starts[b].abs_diff(start))
            };
            let target = match key {
                k if k == back => at.checked_sub(1).map(|p| in_lane[p]),
                k if k == forward => in_lane.get(at + 1).copied(),
                VirtualKey::Home => in_lane.first().copied(),
                VirtualKey::End => in_lane.last().copied(),
                VirtualKey::Up => lane.checked_sub(1).and_then(other),
                VirtualKey::Down => other(lane + 1),
                _ => return false,
            };
            target.and_then(|t| bars.buttons.get(t).cloned())
        };
        // (At the end of a lane the key is still used: it must not move the focus elsewhere.)
        if let Some(b) = target {
            let _ = b.SetIsTabStop(true);
            let _ = b.Focus(FocusState::Keyboard);
        }
        true
    }

    /// A card of the page: WinUI's card look, around a timeline or chart.
    fn visual_card(name: &str, inner: &str) -> String {
        format!(
            r#"<Grid {{NS}} Background="{{ThemeResource CardBackgroundFillColorDefaultBrush}}" BorderBrush="{{ThemeResource CardStrokeColorDefaultBrush}}"
                    BorderThickness="1" CornerRadius="8" Padding="16,12,16,12" AutomationProperties.Name="{name}">{inner}</Grid>"#
        )
    }

    /// Short labels for times on an axis: the time of day when they are all on one day, else
    /// the date. (A time is written date first, then the time of day.)
    fn visual_axis_times(&self, times: &[u64]) -> Vec<String> {
        let written: Vec<String> = times.iter().map(|t| self.format_time(*t)).collect();
        let split = |s: &str| -> (String, String) {
            let (date, time) = s.split_once(' ').unwrap_or((s, ""));
            (date.to_string(), time.to_string())
        };
        let one_day = written.windows(2).all(|w| split(&w[0]).0 == split(&w[1]).0);
        written.iter().map(|s| if one_day && !split(s).1.is_empty() { split(s).1 } else { split(s).0 }).collect()
    }

    /// Draws a timeline: a card with a line per lane, each bar placed by its share of the
    /// time axis. Bars are the accent colour; one with a warning or a failure has that
    /// status's colour and is taller, so that colour is not all that tells them apart.
    fn draw_visual_timeline(&self, root: &FrameworkElement, item: usize, t: &visual::TimelineModel) {
        let length = t.end.saturating_sub(t.start).max(1) as f64;
        let mut lanes: Vec<Vec<usize>> = Vec::new();
        let (mut ids, mut starts, mut events) = (Vec::new(), Vec::new(), Vec::new());
        let mut rows = String::new();
        let mut drawn = String::new();
        for (l, lane) in t.lanes.iter().enumerate() {
            rows.push_str(r#"<RowDefinition Height="Auto" />"#);
            let name = self.visual_cell(&lane.name);
            let mut bars: Vec<(Tone, String)> = Vec::new();
            let mut in_lane = Vec::new();
            for b in &lane.bars {
                let k = ids.len();
                // A span with no end runs on to the end of the axis; an event is a mark.
                let end = match (b.end, b.span) {
                    (Some(end), _) => end,
                    (None, true) => t.end,
                    (None, false) => b.start,
                };
                let before = b.start.saturating_sub(t.start) as f64 / length;
                let width = end.saturating_sub(b.start) as f64 / length;
                let after = (1.0 - before - width).max(0.0);
                let took = match (b.end, b.span) {
                    (Some(end), _) => self.visual_duration(end.saturating_sub(b.start)),
                    (None, true) => tr!("visual.bar.unfinished").to_string(),
                    (None, false) => String::new(),
                };
                let label = self.visual_cell(&b.label);
                // (A label that already says the tone, such as "OK", is not said twice.)
                let tone = Some(tone_name(b.tone).to_string()).filter(|t| *t != label).unwrap_or_default();
                let say: Vec<String> =
                    [name.clone(), label, self.format_time(b.start), took, tone].into_iter().filter(|s| !s.is_empty()).collect();
                let say = esc(&say.join(", "));
                let (brush, height) = match b.tone {
                    Tone::Good | Tone::Info => ("MarkBrush", BAR_HEIGHT),
                    Tone::Warning => ("SystemFillColorCautionBrush", BAR_HEIGHT_PROBLEM),
                    Tone::Bad | Tone::Critical => ("SystemFillColorCriticalBrush", BAR_HEIGHT_PROBLEM),
                };
                bars.push((
                    b.tone,
                    format!(
                        r#"<Grid>
                        <Grid.ColumnDefinitions><ColumnDefinition Width="{before:.6}*" /><ColumnDefinition Width="{width:.6}*" MinWidth="6" /><ColumnDefinition Width="{after:.6}*" /></Grid.ColumnDefinitions>
                        <RadioButton x:Name="VBar{item}_{k}" Grid.Column="1" Style="{{StaticResource Bar}}" GroupName="VBars{item}" Height="{height}" VerticalAlignment="Center"
                                     AutomationProperties.Name="{say}" ToolTipService.ToolTip="{say}">
                            <Grid Background="{{ThemeResource {brush}}}" CornerRadius="3" />
                        </RadioButton>
                    </Grid>"#
                    ),
                ));
                in_lane.push(k);
                ids.push(b.id.clone());
                starts.push(b.start);
                events.push(b.event.clone());
            }
            // Bars that overlap are drawn the worse over the better (and the newer over the
            // older), so a failure among many short bars stays in sight. The keyboard still
            // goes through them in order of time.
            bars.sort_by_key(|(tone, _)| if *tone == Tone::Info { 0 } else { 1 + *tone as u8 });
            let bars: String = bars.into_iter().map(|(_, markup)| markup).collect();
            drawn.push_str(&format!(
                r#"<TextBlock Grid.Row="{l}" Text="{name}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" TextTrimming="CharacterEllipsis" MaxWidth="240"
                              VerticalAlignment="Center" ToolTipService.ToolTip="{name}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}"
                              AutomationProperties.AccessibilityView="Raw" />
                   <Grid Grid.Row="{l}" Grid.Column="1" MinHeight="28">
                       <Rectangle Height="1" VerticalAlignment="Center" Fill="{{ThemeResource ControlStrongStrokeColorDefaultBrush}}" Opacity="0.5" />
                       {bars}
                   </Grid>"#,
                name = esc(&name),
            ));
            lanes.push(in_lane);
        }
        let full = if t.truncated {
            format!(
                r#"<TextBlock Grid.Row="{}" Grid.ColumnSpan="2" Text="$(visual.timeline.full)" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                t.lanes.len() + 1
            )
        } else {
            String::new()
        };
        let axis = self.visual_axis_times(&[t.start, t.end]);
        let (from, to) =
            if axis[0] == axis[1] { (self.format_time(t.start), self.format_time(t.end)) } else { (axis[0].clone(), axis[1].clone()) };
        let inner = format!(
            r#"<Grid RowSpacing="2" ColumnSpacing="12">
                <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                <Grid.RowDefinitions>{rows}<RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                {drawn}
                <Grid Grid.Row="{axis}" Grid.Column="1" Margin="0,2,0,0">
                    <TextBlock Text="{from}" Style="{{StaticResource CaptionTextBlockStyle}}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />
                    <TextBlock Text="{to}" Style="{{StaticResource CaptionTextBlockStyle}}" HorizontalAlignment="Right" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />
                </Grid>
                {full}
            </Grid>"#,
            axis = t.lanes.len(),
            from = esc(&from),
            to = esc(&to),
        );
        let markup = Self::visual_card("$(visual.timeline)", &inner);
        self.show_visual_bars(root, &format!("VLine{item}"), item, &markup, lanes, ids, starts, events);
    }

    /// Draws a chart: a card with its heading, a value axis with grid lines, and bars side by
    /// side, each as tall as its share of the tallest, with its value over it and its time
    /// under it while there is room. A bar is the accent colour: a row's status is the icon
    /// over its bar, and a count's worse parts are in their status's colour.
    fn draw_visual_chart(&self, root: &FrameworkElement, item: usize, c: &visual::ChartModel) {
        let labelled = c.columns.len() <= CHART_LABELLED_BARS;
        let sample = c.columns.iter().find(|b| b.height > 0).map(|b| b.value.value.clone()).unwrap_or(Value::Number(0));
        // The axis goes up to a round value at or over the tallest bar, in the unit its values
        // are shown in: 50 s, not 55.6 h.
        let peak = c.max.max(0);
        let step = match sample {
            Value::Duration(_) => {
                let ms = time::TICKS_PER_MS as i64;
                let units = [time::MS_PER_HOUR as i64, time::MS_PER_MINUTE as i64, MS_PER_SECOND as i64];
                units.into_iter().map(|unit| unit * ms).find(|unit| peak >= *unit).unwrap_or(ms)
            }
            Value::Size(_) => {
                let mut unit = 1i64;
                while peak >= unit.saturating_mul(KILOBYTE) && unit < LARGEST_SIZE_UNIT {
                    unit *= KILOBYTE;
                }
                unit
            }
            _ => 1,
        };
        let axis = axis_top((peak + step - 1) / step).saturating_mul(step);
        let (max, peak) = (axis as f64, peak as f64);
        // Room over the axis for its top value, and over the tallest bar for what is written
        // over it: its value, and an icon over that when a bar has a status.
        let icons = !c.counts && c.columns.iter().any(|b| b.height > 0 && b.tone >= Tone::Warning);
        let over = if icons { 0.24 } else { 0.14 };
        let top = if labelled { ((over * max - (max - peak)) / (1.0 - over)).max(0.06 * max) } else { 0.06 * max };
        let (mut ids, mut starts, mut events, mut lane) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut bars = String::new();
        for (n, b) in c.columns.iter().enumerate() {
            if b.height <= 0 {
                continue;
            }
            let k = ids.len();
            let value = self.visual_cell(&b.value);
            let when = if c.counts {
                tr!("visual.chart.from", from = self.format_time(b.time), to = self.format_time(b.until))
            } else if b.time > 0 {
                self.format_time(b.time)
            } else {
                String::new()
            };
            let mut say = vec![when, self.visual_cell(&b.label), value.clone()];
            if c.counts {
                // What a count is made of, when it is not all ordinary: "Failed 2".
                say.extend(
                    b.parts.iter().filter(|p| p.0 != Tone::Info).map(|(tone, n)| format!("{} {}", tone_name(*tone), strings::number(*n))),
                );
            } else {
                say.push(tone_name(b.tone).to_string());
            }
            let say = esc(&say.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "));
            // The bar's own parts from the top, the worst first; a value is one part.
            let parts: Vec<(Tone, f64)> =
                if c.counts { b.parts.iter().map(|(tone, n)| (*tone, *n as f64)).collect() } else { vec![(Tone::Info, b.height as f64)] };
            let mut part_rows = String::new();
            let mut fills = String::new();
            for (p, (tone, size)) in parts.iter().enumerate() {
                part_rows.push_str(&format!(r#"<RowDefinition Height="{size:.6}*" MinHeight="2" />"#));
                let brush = match tone {
                    Tone::Good | Tone::Info => "MarkBrush",
                    Tone::Warning => "SystemFillColorCautionBrush",
                    Tone::Bad | Tone::Critical => "SystemFillColorCriticalBrush",
                };
                // The top of the bar is rounded.
                let corners = if p == 0 { r#" CornerRadius="4,4,0,0""# } else { "" };
                fills.push_str(&format!(r#"<Grid Grid.Row="{p}" Background="{{ThemeResource {brush}}}"{corners} />"#));
            }
            // Over the bar: its status as an icon (a value's own; a count's parts are its
            // colours), and its value.
            let icon = if !c.counts && b.tone >= Tone::Warning {
                let (glyph, brush) = tone_glyph(b.tone);
                format!(
                    r#"<TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="12" HorizontalAlignment="Center" Foreground="{{ThemeResource {brush}}}" AutomationProperties.AccessibilityView="Raw" />"#
                )
            } else {
                String::new()
            };
            let over = if labelled {
                format!(
                    r#"<StackPanel VerticalAlignment="Bottom" Spacing="1" Margin="0,0,0,3" AutomationProperties.AccessibilityView="Raw">
                           {icon}
                           <Border HorizontalAlignment="Center" Padding="2,0" Background="{{ThemeResource PlotLabelBackgroundBrush}}" AutomationProperties.AccessibilityView="Raw">
                               <TextBlock Text="{}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" AutomationProperties.AccessibilityView="Raw" />
                           </Border>
                       </StackPanel>"#,
                    esc(&value)
                )
            } else {
                String::new()
            };
            bars.push_str(&format!(
                r#"<Grid Grid.Column="{n}" Margin="4,0">
                       <Grid.RowDefinitions><RowDefinition Height="{space:.6}*" /><RowDefinition Height="{height:.6}*" MinHeight="2" /></Grid.RowDefinitions>
                       {over}
                       <RadioButton x:Name="VBar{item}_{k}" Grid.Row="1" Style="{{StaticResource Bar}}" GroupName="VBars{item}"
                                    AutomationProperties.Name="{say}" ToolTipService.ToolTip="{say}">
                           <Grid><Grid.RowDefinitions>{part_rows}</Grid.RowDefinitions>{fills}</Grid>
                       </RadioButton>
                   </Grid>"#,
                space = top + (max - b.height as f64).max(0.0),
                height = b.height as f64,
            ));
            lane.push(k);
            ids.push(b.id.clone());
            starts.push(b.time);
            events.push(b.event.clone());
        }
        let count = c.columns.len().max(1);
        let columns = r#"<ColumnDefinition Width="*" MaxWidth="72" />"#.repeat(count);
        // The value axis: its top, half of it and nothing, each on a line.
        let unit = |n: i64| -> String {
            self.visual_cell(&visual::Cell::of(match sample {
                Value::Duration(_) => Value::Duration(n),
                Value::Size(_) => Value::Size(n),
                _ => Value::Number(n),
            }))
        };
        let scale_rows = format!(
            r#"<RowDefinition Height="{top:.6}*" /><RowDefinition Height="{half:.6}*" /><RowDefinition Height="{half:.6}*" />"#,
            half = max / 2.0
        );
        let line = |row: usize, bottom: bool| {
            format!(
                r#"<Rectangle Grid.Row="{row}" Height="1" VerticalAlignment="{}" Fill="{{ThemeResource DividerStrokeColorDefaultBrush}}" />"#,
                if bottom { "Bottom" } else { "Top" }
            )
        };
        let mark = |row: usize, bottom: bool, text: String| {
            format!(
                r#"<TextBlock Grid.Row="{row}" Text="{}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" HorizontalAlignment="Right" VerticalAlignment="{}"
                              Margin="0,-8,0,-8" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />"#,
                esc(&text),
                if bottom { "Bottom" } else { "Top" }
            )
        };
        let marks = format!("{}{}{}", mark(1, false, unit(axis)), mark(2, false, unit(axis / 2)), mark(2, true, "0".to_string()));
        let lines = format!("{}{}{}", line(1, false), line(2, false), line(2, true));
        // Under the bars: each bar's time (or its label, for bars that are at no time) while
        // there is room for them, else the first and the last time.
        let caption = |column: usize, span: usize, align: &str, text: &str| {
            format!(
                r#"<TextBlock Grid.Column="{column}" Grid.ColumnSpan="{span}" Text="{}" Style="{{StaticResource CaptionTextBlockStyle}}" TextWrapping="NoWrap" TextTrimming="CharacterEllipsis"
                              HorizontalAlignment="{align}" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" AutomationProperties.AccessibilityView="Raw" />"#,
                esc(text)
            )
        };
        let times: Vec<u64> = c.columns.iter().map(|b| b.time).collect();
        let timed = times.first().is_some_and(|t| *t > 0);
        let names: Vec<String> =
            if timed { self.visual_axis_times(&times) } else { c.columns.iter().map(|b| self.visual_cell(&b.label)).collect() };
        let under: String = if labelled {
            names.iter().enumerate().map(|(n, name)| caption(n, 1, "Center", name)).collect()
        } else if timed && !names.is_empty() {
            // (The first and the last run over the bars beside them.)
            caption(0, count, "Left", &names[0]) + &caption(0, count, "Right", &names[names.len() - 1])
        } else {
            String::new()
        };
        let full = if c.truncated {
            r#"<TextBlock Grid.Row="3" Grid.ColumnSpan="2" Text="$(visual.chart.full)" Style="{StaticResource CaptionTextBlockStyle}" TextWrapping="Wrap" Foreground="{ThemeResource TextFillColorSecondaryBrush}" />"#
        } else {
            ""
        };
        let scale = self.text_scale.get().max(1.0);
        let name = if c.title.is_empty() { tr!("visual.chart").to_string() } else { c.title.clone() };
        let inner = format!(
            r#"<Grid RowSpacing="8" ColumnSpacing="8">
                <Grid.ColumnDefinitions><ColumnDefinition Width="Auto" /><ColumnDefinition Width="*" /></Grid.ColumnDefinitions>
                <Grid.RowDefinitions><RowDefinition Height="Auto" /><RowDefinition Height="{height:.0}" /><RowDefinition Height="Auto" /><RowDefinition Height="Auto" /></Grid.RowDefinitions>
                <TextBlock Grid.ColumnSpan="2" Text="{title}" Style="{{StaticResource BodyStrongTextBlockStyle}}" TextWrapping="Wrap" AutomationProperties.HeadingLevel="Level3" />
                <Grid Grid.Row="1" AutomationProperties.AccessibilityView="Raw"><Grid.RowDefinitions>{scale_rows}</Grid.RowDefinitions>{marks}</Grid>
                <Grid Grid.Row="1" Grid.Column="1">
                    <Grid><Grid.RowDefinitions>{scale_rows}</Grid.RowDefinitions>{lines}</Grid>
                    <Grid><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>{bars}</Grid>
                </Grid>
                <Grid Grid.Row="2" Grid.Column="1" AutomationProperties.AccessibilityView="Raw"><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>{under}</Grid>
                {full}
            </Grid>"#,
            height = CHART_HEIGHT * scale,
            title = esc(&name),
        );
        let markup = Self::visual_card(&esc(&name), &inner);
        self.show_visual_bars(root, &format!("VChart{item}"), item, &markup, vec![lane], ids, starts, events);
    }
}

/// Whether a size set on an element is not (about) the one wanted. A size never set is NaN,
/// which is not near anything.
fn differs(now: f64, wanted: f64) -> bool {
    now.is_nan() || (now - wanted).abs() >= 1.0
}

/// The top of a chart's value axis: a round value at or over the tallest bar (2, 4, 6, 8,
/// then 10, 20, 30, 40, 50, 60, 80, 100…), whose half is a whole number too.
fn axis_top(max: i64) -> i64 {
    if max <= 2 {
        return 2;
    }
    if max < 10 {
        return max + max % 2;
    }
    let mut power = 1i64;
    while power.saturating_mul(10) <= max {
        power *= 10;
    }
    [1, 2, 3, 4, 5, 6, 8, 10].iter().map(|step| step * power).find(|top| *top >= max).unwrap_or(10 * power)
}

/// A value on one line: a cell, a tile or a bar has room for one, and some values have several
/// (a script, an error's explanation). Its lines are joined with a space, without their
/// indentation; the preview pane shows the event as it is.
fn one_line(s: &str) -> String {
    if !s.contains(['\n', '\r']) {
        return s.to_string();
    }
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{axis_top, one_line};

    #[test]
    fn a_value_of_several_lines_is_shown_on_one() {
        assert_eq!(one_line("Get-Service -Name Spooler"), "Get-Service -Name Spooler");
        assert_eq!(one_line(" spaces  stay "), " spaces  stay ");
        assert_eq!(one_line("<#\r\n    UiTest: drive the app\r\n\r\n    Captures\r\n#>\r\n"), "<# UiTest: drive the app Captures #>");
        assert_eq!(one_line("The server or proxy was not found.\nTokenEndpoint"), "The server or proxy was not found. TokenEndpoint");
    }

    #[test]
    fn an_axis_ends_at_a_round_value_over_the_tallest_bar() {
        let tops: Vec<i64> = [0, 1, 2, 3, 7, 8, 9, 10, 11, 22, 44, 61, 100, 101, 44_300, 999_999].into_iter().map(axis_top).collect();
        assert_eq!(tops, [2, 2, 2, 4, 8, 8, 10, 10, 20, 30, 50, 80, 100, 200, 50_000, 1_000_000]);
        for top in tops {
            assert_eq!(top % 2, 0, "half of {top} is a whole number");
        }
    }
}
