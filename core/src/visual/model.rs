//! What to draw, as plain data: a definition's page with its numbers and rows filled in from
//! the events read. The app draws a model; nothing here knows about the UI.

use super::definition::{Chart, Definition, Icon, Level, Show, Timeline, Tone};
use super::event::{Cell, Context, Event, SortKey};
use super::rows::Rows;
use crate::time::{MS_PER_MINUTE, TICKS_PER_MS};

/// The most rows one table holds, the rows it opens to included. A table that hits it says so.
pub const MAX_ROWS: usize = 200_000;

#[derive(Debug, Clone)]
pub struct TileModel {
    pub label: String,
    pub value: u64,
    pub tone: Option<Tone>,
    /// The picture beside the label.
    pub icon: Icon,
}

/// The event a row stands for, to show in the preview pane or go to in the event list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRef {
    pub channel: String,
    pub record_id: u64,
}

#[derive(Debug, Clone)]
pub struct RowModel {
    /// What tells the row from the others beside it, the same each time the log is read:
    /// for keeping a row open or selected when the page is drawn again.
    pub id: String,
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
    /// The headings of the columns of the rows inside, level by level (the rows a row opens
    /// to, then the rows those open to). A heading the definition doesn't give is empty.
    pub inner: Vec<Vec<String>>,
    pub rows: Vec<RowModel>,
    /// Whether rows were left out because the table hit `MAX_ROWS`.
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub enum Item {
    Section(String),
    Text(String),
    Tiles(Vec<TileModel>),
    Timeline(TimelineModel),
    Chart(ChartModel),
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
    /// With a search: how many of the events read it wants.
    pub wanted: Option<usize>,
}

/// Builds the model of a definition from the events read for it (oldest first, see
/// `visual::read`). `translate` turns a string key into its text.
pub fn build(def: &Definition, events: &[Event], capped: bool, translate: &dyn Fn(&str) -> String) -> Model {
    build_with(def, events, capped, &Context::new(translate))
}

/// `build`, with account names and a search (see `Context`).
pub fn build_with(def: &Definition, events: &[Event], capped: bool, ctx: &Context) -> Model {
    let translate = ctx.translate;
    let rows = Rows::with(def, events, ctx);
    let items = def
        .page
        .iter()
        .map(|show| match show {
            Show::Section(l) => Item::Section(l.text(translate)),
            Show::Text(l) => Item::Text(l.text(translate)),
            Show::Timeline(t) => Item::Timeline(timeline(&rows, t)),
            Show::Chart(c) => Item::Chart(chart(&rows, c, translate)),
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
                        TileModel { label: t.label.text(translate), value: value as u64, tone: t.tone, icon: t.icon }
                    })
                    .collect(),
            ),
            Show::Table(t) => {
                let top: Vec<usize> = (0..rows.len(&t.of)).filter(|&i| rows.passes(&t.of, i, &t.filter)).collect();
                let mut budget = MAX_ROWS;
                let made = level_rows(&rows, &t.of, &top, &t.level, &mut budget);
                let headings = |level: &Level| -> Vec<String> {
                    level.columns.iter().map(|c| c.label.as_ref().map(|l| l.text(translate)).unwrap_or_default()).collect()
                };
                let inner = std::iter::successors(t.level.row.as_deref(), |l| l.row.as_deref()).map(headings).collect();
                Item::Table(TableModel { columns: headings(&t.level), inner, rows: made, truncated: budget == 0 })
            }
        })
        .collect();
    Model { name: def.name.text(translate), items, events: events.len(), capped, wanted: rows.wanted() }
}

/// The rows of one level: `indexes` of `set`, in the level's order, each with the rows it
/// opens to. `budget` is how many more rows the table may hold.
fn level_rows(rows: &Rows, set: &str, indexes: &[usize], level: &Level, budget: &mut usize) -> Vec<RowModel> {
    let mut order: Vec<usize> = indexes.to_vec();
    if !level.sort.is_empty() {
        // The sort is stable, so rows equal in every field keep their order (oldest first).
        // Each row's keys are made once: comparing texts is Windows' work, a call a pair.
        let keys: Vec<Vec<SortKey>> =
            order.iter().map(|&i| level.sort.iter().map(|(f, _)| rows.cell(set, i, f).sort_key()).collect()).collect();
        let mut at: Vec<usize> = (0..order.len()).collect();
        at.sort_by(|&a, &b| {
            level
                .sort
                .iter()
                .enumerate()
                .map(|(k, (_, desc))| {
                    let o = keys[a][k].cmp(&keys[b][k]);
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
            id: rows.id(set, i),
            tone: rows.tone(set, i),
            cells: level.columns.iter().map(|c| rows.cell(set, i, &c.field)).collect(),
            event: rows.event_of(set, i).map(|e| EventRef { channel: e.channel.clone(), record_id: e.record_id }),
            children,
        });
    }
    out
}

/// The most lanes a timeline has, the bars it has (the newest are kept) and the bars a chart
/// has. One that hits a cap says so.
pub const MAX_LANES: usize = 12;
pub const MAX_BARS: usize = 1000;
pub const MAX_CHART_BARS: usize = 120;
/// About how many bars a chart that counts rows over time has: the time each stands for is
/// picked to give no more.
const CHART_STEPS: u64 = 48;
/// The lengths of time one such bar can stand for, in minutes: round ones a person reads at
/// a glance, from a minute to about a month.
const HOUR: u64 = 60;
const DAY: u64 = 24 * HOUR;
const CHART_STEP_MINUTES: [u64; 10] = [1, 5, 15, HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 7 * DAY, 30 * DAY];

/// A bar of a timeline: a span from its start to its end, or a mark at one moment.
#[derive(Debug, Clone)]
pub struct BarModel {
    pub id: String,
    pub tone: Tone,
    pub start: u64,
    /// None for a single event, and for a span that has not ended.
    pub end: Option<u64>,
    /// Whether the bar is a span (one with no end runs on to the end of the axis).
    pub span: bool,
    pub label: Cell,
    pub event: Option<EventRef>,
}

#[derive(Debug, Clone)]
pub struct LaneModel {
    pub name: Cell,
    /// Oldest first.
    pub bars: Vec<BarModel>,
}

#[derive(Debug, Clone)]
pub struct TimelineModel {
    pub lanes: Vec<LaneModel>,
    /// The time axis: from the first bar's start to the last one's end.
    pub start: u64,
    pub end: u64,
    /// Whether lanes or bars were left out because the timeline hit a cap.
    pub truncated: bool,
}

/// A bar of a chart.
#[derive(Debug, Clone)]
pub struct ColumnModel {
    pub id: String,
    /// The time the bar stands for: a row's own, or the start and end of the time it counts.
    pub time: u64,
    pub until: u64,
    pub label: Cell,
    /// What the bar shows: a row's value, or how many rows.
    pub value: Cell,
    /// How tall the bar is, against `ChartModel::max`.
    pub height: i64,
    /// A count's rows by tone, worst first.
    pub parts: Vec<(Tone, u64)>,
    pub tone: Tone,
    pub event: Option<EventRef>,
}

#[derive(Debug, Clone)]
pub struct ChartModel {
    pub title: String,
    /// Oldest first.
    pub columns: Vec<ColumnModel>,
    pub max: i64,
    /// Whether the bars count rows over time (else each is one row's value).
    pub counts: bool,
    pub truncated: bool,
}

fn event_ref(rows: &Rows, set: &str, i: usize) -> Option<EventRef> {
    rows.event_of(set, i).map(|e| EventRef { channel: e.channel.clone(), record_id: e.record_id })
}

fn timeline(rows: &Rows, t: &Timeline) -> TimelineModel {
    let mut lanes: Vec<LaneModel> = Vec::new();
    let mut truncated = false;
    let mut kept: Vec<usize> =
        (0..rows.len(&t.of)).filter(|&i| rows.passes(&t.of, i, &t.filter) && rows.times(&t.of, i).is_some()).collect();
    if kept.len() > MAX_BARS {
        // Rows are oldest first: the newest are kept.
        kept.drain(..kept.len() - MAX_BARS);
        truncated = true;
    }
    for i in kept {
        let Some((start, end, span)) = rows.times(&t.of, i) else { continue };
        let name = t.lane.as_ref().map(|f| rows.cell(&t.of, i, f)).unwrap_or_default();
        let at = match lanes.iter().position(|l| l.name.key().eq_ignore_ascii_case(&name.key())) {
            Some(at) => at,
            None if lanes.len() >= MAX_LANES => {
                truncated = true;
                continue;
            }
            None => {
                lanes.push(LaneModel { name, bars: Vec::new() });
                lanes.len() - 1
            }
        };
        lanes[at].bars.push(BarModel {
            id: rows.id(&t.of, i),
            tone: rows.tone(&t.of, i),
            start,
            end,
            span,
            label: t.label.as_ref().map(|f| rows.cell(&t.of, i, f)).unwrap_or_default(),
            event: event_ref(rows, &t.of, i),
        });
    }
    let bars = || lanes.iter().flat_map(|l| &l.bars);
    let start = bars().map(|b| b.start).min().unwrap_or(0);
    let end = bars().map(|b| b.end.unwrap_or(b.start)).max().unwrap_or(0);
    TimelineModel { lanes, start, end, truncated }
}

fn chart(rows: &Rows, c: &Chart, translate: &dyn Fn(&str) -> String) -> ChartModel {
    let title = c.title.as_ref().map(|l| l.text(translate)).unwrap_or_default();
    let kept: Vec<usize> = (0..rows.len(&c.of)).filter(|&i| rows.passes(&c.of, i, &c.filter)).collect();
    let Some(value) = &c.value else { return count_chart(rows, c, title, &kept) };
    // One bar per row that has the value, as tall as it.
    let mut columns: Vec<ColumnModel> = kept
        .iter()
        .filter_map(|&i| {
            let cell = rows.cell(&c.of, i, value);
            let height = cell.numeric()?.max(0);
            let time = rows.times(&c.of, i).map_or(0, |(start, _, _)| start);
            Some(ColumnModel {
                id: rows.id(&c.of, i),
                time,
                until: time,
                label: c.label.as_ref().map(|f| rows.cell(&c.of, i, f)).unwrap_or_default(),
                value: cell,
                height,
                parts: Vec::new(),
                tone: rows.tone(&c.of, i),
                event: event_ref(rows, &c.of, i),
            })
        })
        .collect();
    let truncated = columns.len() > MAX_CHART_BARS;
    if truncated {
        columns.drain(..columns.len() - MAX_CHART_BARS);
    }
    ChartModel { title, max: columns.iter().map(|b| b.height).max().unwrap_or(0), columns, counts: false, truncated }
}

/// Rows counted over time: each bar stands for the same length of time, split by tone.
fn count_chart(rows: &Rows, c: &Chart, title: String, kept: &[usize]) -> ChartModel {
    let times: Vec<(usize, u64)> = kept.iter().filter_map(|&i| rows.times(&c.of, i).map(|(start, _, _)| (i, start))).collect();
    let (Some(first), Some(last)) = (times.iter().map(|t| t.1).min(), times.iter().map(|t| t.1).max()) else {
        return ChartModel { title, columns: Vec::new(), max: 0, counts: true, truncated: false };
    };
    // The shortest of these steps that gives no more bars than a chart has room for.
    let steps = CHART_STEP_MINUTES.map(|m| m * MS_PER_MINUTE * TICKS_PER_MS);
    let step = steps.into_iter().find(|s| (last - first) / s < CHART_STEPS).unwrap_or(steps[steps.len() - 1]);
    let origin = first - first % step;
    let count = ((last - origin) / step + 1).min(MAX_CHART_BARS as u64) as usize;
    let mut columns: Vec<ColumnModel> = (0..count as u64)
        .map(|n| ColumnModel {
            id: (origin + n * step).to_string(),
            time: origin + n * step,
            until: origin + (n + 1) * step,
            label: Cell::default(),
            value: Cell::number(0),
            height: 0,
            parts: Vec::new(),
            tone: Tone::Info,
            event: None,
        })
        .collect();
    let mut truncated = false;
    for (i, time) in times {
        let Some(column) = columns.get_mut(((time - origin) / step) as usize) else {
            truncated = true;
            continue;
        };
        let tone = rows.tone(&c.of, i);
        match column.parts.iter_mut().find(|p| p.0 == tone) {
            Some(part) => part.1 += 1,
            None => column.parts.push((tone, 1)),
        }
        column.height += 1;
    }
    for column in &mut columns {
        column.parts.sort_by_key(|part| std::cmp::Reverse(part.0));
        column.tone = column.parts.first().map_or(Tone::Info, |p| p.0);
        column.value = Cell::number(column.height);
    }
    ChartModel { title, max: columns.iter().map(|b| b.height).max().unwrap_or(0), columns, counts: true, truncated }
}
