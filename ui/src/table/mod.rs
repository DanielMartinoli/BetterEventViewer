//! The event list. This module holds its state (`Table`) and what it shows (`Current`);
//! the behaviour is in `impl Main` blocks, one file per concern:
//!
//! - `columns`: the columns, their widths and order;
//! - `search`: the search box's language (parsing and matching, no UI);
//! - `view`: the list control: its markup, the bound rows, selection and keys;
//! - `filtering`: what is shown of the loaded events: sorting, search, level chips, counts;
//! - `loading`: reading a log (a fast pass for the columns, a parallel pass for the messages)
//!   and live updates.

use crate::settings;
use crate::vlist::Virtual;
use crate::window::app;
use crate::xaml::{Row, find};
use evtcore::filter::Filter;
use evtcore::{EventRecord, Origin, Target};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::Primitives::ScrollBar;
use winui3::Microsoft::UI::Xaml::Controls::Primitives::ToggleButton;
use winui3::Microsoft::UI::Xaml::Controls::{Button, Control, Grid, ListBox, ScrollViewer, TextBlock};
use winui3::Microsoft::UI::Xaml::{FocusState, FrameworkElement};

mod columns;
mod filtering;
mod loading;
mod search;
mod view;

use columns::load_columns;
pub use columns::{Col, ColState, DEFAULT_COLUMNS, add_column};
pub use search::{Search, SearchOptions};

/// What the list shows: a log, a saved file or a structured query, with a filter on top.
#[derive(Clone, Debug)]
pub enum Base {
    Channel(String),
    File(String),
    List(String),
}

#[derive(Clone, Debug)]
pub struct Current {
    pub key: String,
    pub title: String,
    pub base: Base,
    pub filter: Filter,
    /// A hand-written query replacing the filter ("Edit query manually").
    pub custom_xml: Option<String>,
}

impl Current {
    pub fn is_filtered(&self) -> bool {
        !self.filter.is_empty() || self.custom_xml.is_some()
    }

    /// Whether the view may leave out events of its logs: a filter is on, or it is a custom
    /// view whose own query asks for only some.
    pub fn leaves_out_events(&self) -> bool {
        self.is_filtered() || matches!(&self.base, Base::List(x) if evtcore::filter::query_list_narrows(x))
    }

    pub fn paths(&self) -> Vec<(String, bool)> {
        match &self.base {
            Base::Channel(c) => vec![(c.clone(), false)],
            Base::File(f) => vec![(f.clone(), true)],
            Base::List(x) => evtcore::filter::query_list_paths(x),
        }
    }

    /// The query to run.
    pub fn target(&self, server: Option<&str>) -> Result<Target, String> {
        if let Some(x) = &self.custom_xml {
            return Ok(Target::List(x.clone()));
        }
        let resolve = |u: &str| evtcore::users::name_to_sid(server, u);
        if self.filter.is_empty() {
            return Ok(match &self.base {
                Base::Channel(c) => Target::channel(c),
                Base::File(f) => Target::file(f),
                Base::List(x) => Target::List(x.clone()),
            });
        }
        let (select, suppress) = self.filter.xpath(&resolve)?;
        Ok(match (&self.base, suppress) {
            (Base::Channel(c), None) => Target::Channel { name: c.clone(), xpath: xml_unescape(&select) },
            (Base::File(f), None) => Target::File { path: f.clone(), xpath: xml_unescape(&select) },
            (_, suppress) => Target::List(evtcore::filter::query_list(&self.paths(), &select, suppress.as_deref())),
        })
    }

    /// Where an event shown in this view can be read again.
    pub fn origin(&self, e: &EventRecord) -> Origin {
        match &self.base {
            Base::File(f) => Origin::File(f.clone()),
            Base::List(_) => {
                let files: Vec<String> = self.paths().into_iter().filter(|p| p.1).map(|p| p.0).collect();
                if files.len() == 1 { Origin::File(files[0].clone()) } else { Origin::Channel(e.channel.to_string()) }
            }
            Base::Channel(_) => Origin::Channel(e.channel.to_string()),
        }
    }

    pub fn is_live_capable(&self) -> bool {
        !self.paths().iter().any(|p| p.1)
    }
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

pub struct Table {
    pub scroller: ScrollViewer,
    pub grid: RefCell<Option<Grid>>,
    pub list: RefCell<Option<ListBox>>,
    /// The list's vertical scroll bar (from its template, once loaded) and how far it is
    /// moved to stay at the pane's edge while the table scrolls sideways.
    vbar: RefCell<Option<ScrollBar>>,
    vbar_shift: Cell<f32>,
    holders: RefCell<Vec<FrameworkElement>>,
    headers: RefCell<Vec<Button>>,
    glyphs: RefCell<Vec<TextBlock>>,
    pub columns: RefCell<Vec<ColState>>,
    pub vlist: Virtual,
    pub events: RefCell<Vec<EventRecord>>,
    pub view: RefCell<Vec<u32>>,
    rows: RefCell<HashMap<u32, Row>>,
    index: RefCell<HashMap<(Arc<str>, u64), u32>>,
    pub sort: Cell<(Col, bool)>,
    pub levels: Cell<u8>,
    pub search: RefCell<Search>,
    pub search_options: Cell<SearchOptions>,
    pub search_history: RefCell<Vec<String>>,
    /// The search text the list is filtered by now.
    pub applied_text: RefCell<String>,
    /// The search text Enter last stepped through (Find Next).
    step_text: RefCell<String>,
    search_version: Cell<u64>,
    pub generation: Cell<u64>,
    cancel: RefCell<Arc<AtomicBool>>,
    live_cancel: RefCell<Arc<AtomicBool>>,
    pub current: RefCell<Option<Current>>,
    pub loading: Cell<bool>,
    pub messages_done: Cell<bool>,
    /// The view could not be read: the list shows why, whatever the search.
    pub failed: Cell<bool>,
    pending_live: RefCell<Vec<EventRecord>>,
    last_reset: Cell<Option<Instant>>,
    reset_scheduled: Cell<bool>,
    pub level_counts: Cell<[u64; 6]>,
    pub suppress_selection: Cell<bool>,
    pub selected_event: Cell<Option<u32>>,
    pub live: Cell<bool>,
    pub new_events: Cell<u64>,
    pub chips: Vec<ToggleButton>,
    chip_counts: Vec<TextBlock>,
    pub load_started: Cell<Option<Instant>>,
    /// Filters remembered per log while the app runs.
    pub filters: RefCell<HashMap<String, (Filter, Option<String>)>>,
}

fn level_class(e: &EventRecord) -> usize {
    e.level_class() as usize
}

impl Table {
    pub fn new(fe: &FrameworkElement) -> Table {
        let vlist = Virtual::new(|i| app().row_at(i), |item| app().position_of(item));
        let columns = load_columns();
        let sort = settings::get(settings::key::SORT)
            .and_then(|s| {
                let (c, d) = s.split_once(':')?;
                Some((Col::from_key(c)?, d == "asc"))
            })
            .unwrap_or((Col::Time, false));
        Table {
            scroller: find(fe, "TableScroller"),
            grid: RefCell::new(None),
            list: RefCell::new(None),
            vbar: RefCell::new(None),
            vbar_shift: Cell::new(0.0),
            holders: RefCell::new(Vec::new()),
            headers: RefCell::new(Vec::new()),
            glyphs: RefCell::new(Vec::new()),
            columns: RefCell::new(columns),
            vlist,
            events: RefCell::new(Vec::new()),
            view: RefCell::new(Vec::new()),
            rows: RefCell::new(HashMap::new()),
            index: RefCell::new(HashMap::new()),
            sort: Cell::new(sort),
            levels: Cell::new(0),
            search: RefCell::new(Search::default()),
            search_options: Cell::new(SearchOptions {
                match_case: settings::get_bool(settings::key::SEARCH_MATCH_CASE, false),
                whole_word: settings::get_bool(settings::key::SEARCH_WHOLE_WORD, false),
            }),
            search_history: RefCell::new(settings::get_list(settings::key::SEARCH_HISTORY)),
            applied_text: RefCell::new(String::new()),
            step_text: RefCell::new(String::new()),
            search_version: Cell::new(0),
            generation: Cell::new(0),
            cancel: RefCell::new(Arc::new(AtomicBool::new(false))),
            live_cancel: RefCell::new(Arc::new(AtomicBool::new(false))),
            current: RefCell::new(None),
            loading: Cell::new(false),
            messages_done: Cell::new(true),
            failed: Cell::new(false),
            pending_live: RefCell::new(Vec::new()),
            last_reset: Cell::new(None),
            reset_scheduled: Cell::new(false),
            level_counts: Cell::new([0; 6]),
            suppress_selection: Cell::new(false),
            selected_event: Cell::new(None),
            live: Cell::new(settings::get_bool(settings::key::LIVE, true)),
            new_events: Cell::new(0),
            chips: (1..=5).map(|i| find(fe, &format!("Chip{i}"))).collect(),
            chip_counts: (1..=5).map(|i| find(fe, &format!("ChipCount{i}"))).collect(),
            load_started: Cell::new(None),
            filters: RefCell::new(HashMap::new()),
        }
    }

    pub fn list(&self) -> Option<ListBox> {
        self.list.borrow().clone()
    }

    pub fn focus(&self) {
        let Some(list) = self.list() else { return };
        let _ = list.UpdateLayout();
        let mut idx = list.SelectedIndex().unwrap_or(-1);
        if idx < 0 && self.vlist.len() > 0 {
            idx = 0;
            self.suppress_selection.set(false);
            let _ = list.SetSelectedIndex(0);
        }
        if idx >= 0
            && let Ok(c) = list.ContainerFromIndex(idx).and_then(|c| c.cast::<Control>())
        {
            let _ = c.Focus(FocusState::Keyboard);
            return;
        }
        let _ = list.Focus(FocusState::Keyboard);
    }

    pub fn event(&self, idx: u32) -> Option<EventRecord> {
        self.events.borrow().get(idx as usize).cloned()
    }
}
