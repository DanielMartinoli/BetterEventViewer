//! What to draw, as plain data: a definition's page with its numbers and rows filled in from
//! the events read. The app draws a model; nothing here knows about the UI.

use super::definition::{Definition, Level, Show, Tone};
use super::event::{Cell, Event};
use super::rows::Rows;

/// The most rows one table holds, the rows it opens to included. A table that hits it says so.
pub const MAX_ROWS: usize = 200_000;

#[derive(Debug, Clone)]
pub struct TileModel {
    pub label: String,
    pub value: u64,
    pub tone: Option<Tone>,
}

/// The event a row stands for, to show in the preview pane or go to in the event list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRef {
    pub channel: String,
    pub record_id: u64,
}

#[derive(Debug, Clone)]
pub struct RowModel {
    pub tone: Tone,
    /// One cell per column of the row's level.
    pub cells: Vec<Cell>,
    pub event: Option<EventRef>,
    /// The rows this one opens to, drawn with the next level's columns.
    pub children: Vec<RowModel>,
}

#[derive(Debug, Clone)]
pub struct TableModel {
    /// The headings of the table's own columns.
    pub columns: Vec<String>,
    pub rows: Vec<RowModel>,
    /// Whether rows were left out because the table hit `MAX_ROWS`.
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub enum Item {
    Section(String),
    Text(String),
    Tiles(Vec<TileModel>),
    Table(TableModel),
}

#[derive(Debug, Clone)]
pub struct Model {
    /// The tab's name.
    pub name: String,
    pub items: Vec<Item>,
    /// How many events were read.
    pub events: usize,
    /// Whether reading stopped at the definition's cap, with older events unread.
    pub capped: bool,
}

/// Builds the model of a definition from the events read for it (oldest first, see
/// `visual::read`). `translate` turns a string key into its text.
pub fn build(def: &Definition, events: &[Event], capped: bool, translate: &dyn Fn(&str) -> String) -> Model {
    let rows = Rows::new(def, events, translate);
    let items = def
        .page
        .iter()
        .map(|show| match show {
            Show::Section(l) => Item::Section(l.text(translate)),
            Show::Text(l) => Item::Text(l.text(translate)),
            Show::Tiles(tiles) => Item::Tiles(
                tiles
                    .iter()
                    .map(|t| {
                        let counted = (0..rows.len(&t.count))
                            .filter(|&i| rows.passes(&t.count, i, &t.filter) && t.tone.is_none_or(|least| rows.tone(&t.count, i) >= least));
                        let value = match &t.distinct {
                            None => counted.count(),
                            Some(field) => {
                                let mut seen: Vec<String> = counted
                                    .map(|i| rows.cell(&t.count, i, field))
                                    .filter(|c| !c.is_empty())
                                    .map(|c| c.key().to_lowercase())
                                    .collect();
                                seen.sort();
                                seen.dedup();
                                seen.len()
                            }
                        };
                        TileModel { label: t.label.text(translate), value: value as u64, tone: t.tone }
                    })
                    .collect(),
            ),
            Show::Table(t) => {
                let top: Vec<usize> = (0..rows.len(&t.of)).filter(|&i| rows.passes(&t.of, i, &t.filter)).collect();
                let mut budget = MAX_ROWS;
                let made = level_rows(&rows, &t.of, &top, &t.level, &mut budget);
                Item::Table(TableModel {
                    columns: t.level.columns.iter().map(|c| c.label.as_ref().map(|l| l.text(translate)).unwrap_or_default()).collect(),
                    rows: made,
                    truncated: budget == 0,
                })
            }
        })
        .collect();
    Model { name: def.name.text(translate), items, events: events.len(), capped }
}

/// The rows of one level: `indexes` of `set`, in the level's order, each with the rows it
/// opens to. `budget` is how many more rows the table may hold.
fn level_rows(rows: &Rows, set: &str, indexes: &[usize], level: &Level, budget: &mut usize) -> Vec<RowModel> {
    let mut order: Vec<usize> = indexes.to_vec();
    if !level.sort.is_empty() {
        // The sort is stable, so rows equal in every field keep their order (oldest first).
        let keys: Vec<Vec<Cell>> = order.iter().map(|&i| level.sort.iter().map(|(f, _)| rows.cell(set, i, f)).collect()).collect();
        let mut at: Vec<usize> = (0..order.len()).collect();
        at.sort_by(|&a, &b| {
            level
                .sort
                .iter()
                .enumerate()
                .map(|(k, (_, desc))| {
                    let o = keys[a][k].order(&keys[b][k]);
                    if *desc { o.reverse() } else { o }
                })
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        order = at.into_iter().map(|a| order[a]).collect();
    }
    let mut out = Vec::new();
    for i in order {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let children = match (&level.row, rows.def.detail_of(set)) {
            (Some(next), Some(detail)) => level_rows(rows, detail, rows.detail(set, i), next, budget),
            _ => Vec::new(),
        };
        out.push(RowModel {
            tone: rows.tone(set, i),
            cells: level.columns.iter().map(|c| rows.cell(set, i, &c.field)).collect(),
            event: rows.event_of(set, i).map(|e| EventRef { channel: e.channel.clone(), record_id: e.record_id }),
            children,
        });
    }
    out
}
