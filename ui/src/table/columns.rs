//! The event list's columns: which there are, which are shown, how wide, in what order.

use crate::settings;
use crate::window::Main;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col {
    Level,
    Time,
    Source,
    EventId,
    Task,
    Keywords,
    User,
    Opcode,
    Log,
    Computer,
    Pid,
    Tid,
    Record,
    Activity,
    Related,
    Message,
}

impl Col {
    pub const ALL: [Col; 16] = [
        Col::Level,
        Col::Time,
        Col::Source,
        Col::EventId,
        Col::Task,
        Col::Keywords,
        Col::User,
        Col::Opcode,
        Col::Log,
        Col::Computer,
        Col::Pid,
        Col::Tid,
        Col::Record,
        Col::Activity,
        Col::Related,
        Col::Message,
    ];

    pub fn caption(self) -> &'static str {
        tr!(match self {
            Col::Level => "col.level",
            Col::Time => "col.time",
            Col::Source => "col.source",
            Col::EventId => "col.eventid",
            Col::Task => "col.task",
            Col::Keywords => "col.keywords",
            Col::User => "col.user",
            Col::Opcode => "col.opcode",
            Col::Log => "col.log",
            Col::Computer => "col.computer",
            Col::Pid => "col.pid",
            Col::Tid => "col.tid",
            Col::Record => "col.record",
            Col::Activity => "col.activity",
            Col::Related => "col.related",
            Col::Message => "col.message",
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            Col::Level => "Level",
            Col::Time => "Time",
            Col::Source => "Source",
            Col::EventId => "EventId",
            Col::Task => "Task",
            Col::Keywords => "Keywords",
            Col::User => "User",
            Col::Opcode => "Opcode",
            Col::Log => "Log",
            Col::Computer => "Computer",
            Col::Pid => "Pid",
            Col::Tid => "Tid",
            Col::Record => "Record",
            Col::Activity => "Activity",
            Col::Related => "Related",
            Col::Message => "Message",
        }
    }

    pub fn from_key(k: &str) -> Option<Col> {
        Col::ALL.into_iter().find(|c| c.key().eq_ignore_ascii_case(k))
    }

    pub fn default_width(self) -> f64 {
        match self {
            Col::Level => 118.0,
            Col::Time => 170.0,
            Col::Source => 210.0,
            Col::EventId => 78.0,
            Col::Task => 150.0,
            Col::Keywords => 140.0,
            Col::User => 170.0,
            Col::Opcode => 90.0,
            Col::Log => 180.0,
            Col::Computer => 150.0,
            Col::Pid | Col::Tid | Col::Record => 90.0,
            Col::Activity | Col::Related => 280.0,
            Col::Message => 400.0,
        }
    }

    pub(super) fn numeric(self) -> bool {
        matches!(self, Col::EventId | Col::Pid | Col::Tid | Col::Record)
    }
}

/// The columns of a first run: Event Viewer's, without Message, which the preview pane (to
/// the right of the list by default) shows in full.
pub const DEFAULT_COLUMNS: [Col; 5] = [Col::Level, Col::Time, Col::Source, Col::EventId, Col::Task];

#[derive(Clone, Copy, Debug)]
pub struct ColState {
    pub col: Col,
    pub width: f64,
}

/// Adds column `c` at its default width, unless it is there: before Message, which stays the
/// last column.
pub fn add_column(cols: &mut Vec<ColState>, c: Col) {
    if !cols.iter().any(|s| s.col == c) {
        let at = if c == Col::Message { cols.len() } else { cols.iter().position(|s| s.col == Col::Message).unwrap_or(cols.len()) };
        cols.insert(at, ColState { col: c, width: c.default_width() });
    }
}

pub(super) fn load_columns() -> Vec<ColState> {
    let saved = settings::get(settings::key::COLUMNS).unwrap_or_default();
    let mut cols: Vec<ColState> = saved
        .split(',')
        .filter_map(|p| {
            let (k, w) = p.split_once('=')?;
            Some(ColState { col: Col::from_key(k)?, width: w.parse::<f64>().ok()?.clamp(30.0, 2000.0) })
        })
        .collect();
    if cols.is_empty() {
        cols = DEFAULT_COLUMNS.iter().map(|&c| ColState { col: c, width: c.default_width() }).collect();
    }
    cols
}

impl Main {
    pub fn set_columns(&self, cols: Vec<ColState>) {
        let mut cols = cols;
        if cols.is_empty() {
            cols = DEFAULT_COLUMNS.iter().map(|&c| ColState { col: c, width: c.default_width() }).collect();
        }
        *self.table.columns.borrow_mut() = cols;
        let selected = self.table.selected_event.get();
        let _ = self.build_table();
        self.table.vlist.reset(self.table.view.borrow().len());
        if let Some(s) = selected {
            self.select_event(s, false);
        }
        self.save_table_settings();
    }

    pub(super) fn resize_column(&self, i: usize, dx: f64) {
        {
            let mut cols = self.table.columns.borrow_mut();
            if let Some(c) = cols.get_mut(i) {
                c.width = (c.width + dx).clamp(30.0, 2000.0);
            }
        }
        self.apply_column_widths();
    }

    pub(super) fn apply_column_widths(&self) {
        let cols = self.table.columns.borrow();
        let holders = self.table.holders.borrow();
        let headers = self.table.headers.borrow();
        for (i, c) in cols.iter().enumerate() {
            if let Some(h) = holders.get(i) {
                let _ = h.SetWidth(c.width);
            }
            if i + 1 < cols.len()
                && let Some(b) = headers.get(i)
            {
                let _ = b.SetWidth((c.width - 8.0).max(10.0));
            }
        }
        drop((cols, holders, headers));
        self.fit_table_width();
    }

    /// The table is as wide as the pane, or wider (scrolling sideways) when the columns need it.
    pub(super) fn fit_table_width(&self) {
        let Some(grid) = self.table.grid.borrow().clone() else { return };
        let cols = self.table.columns.borrow();
        let fixed: f64 = cols.iter().take(cols.len().saturating_sub(1)).map(|c| c.width).sum();
        let last_min = cols.last().map_or(0.0, |c| if c.col == Col::Message { 160.0 } else { c.width });
        let needed = fixed + last_min + 14.0;
        let viewport = self.table.scroller.ViewportWidth().unwrap_or(0.0).max(self.table.scroller.ActualWidth().unwrap_or(0.0));
        let w = needed.max(viewport).max(100.0);
        let current = grid.Width().unwrap_or(f64::NAN);
        if current.is_nan() || (current - w).abs() > 0.5 {
            let _ = grid.SetWidth(w);
        }
    }

    pub fn save_table_settings(&self) {
        let cols: Vec<String> = self.table.columns.borrow().iter().map(|c| format!("{}={}", c.col.key(), c.width as i32)).collect();
        settings::set(settings::key::COLUMNS, &cols.join(","));
        let (c, asc) = self.table.sort.get();
        settings::set(settings::key::SORT, &format!("{}:{}", c.key(), if asc { "asc" } else { "desc" }));
        settings::set_bool(settings::key::LIVE, self.table.live.get());
    }
}

#[cfg(test)]
mod tests {
    use super::{Col, DEFAULT_COLUMNS};

    #[test]
    fn column_keys_round_trip() {
        for c in Col::ALL {
            assert_eq!(Col::from_key(c.key()), Some(c), "{c:?}");
            assert!(c.default_width() >= 30.0);
        }
        assert_eq!(Col::from_key("eventid"), Some(Col::EventId), "saved settings are matched whatever their case");
        assert_eq!(Col::from_key("Nope"), None);
        assert!(!DEFAULT_COLUMNS.contains(&Col::Message), "the preview shows the message");
        assert!(Col::ALL.contains(&Col::Message), "the Message column can still be added");
    }
}
