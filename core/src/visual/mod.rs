//! Visualisations: other ways to look at one log (a grouped table, a timeline), each described
//! by a definition, an XML file that ships with the app (`ui/src/visuals`). This module reads
//! a definition (`definition`), reads the values it names from events (`event`), turns events
//! into rows (`rows`) and into what to draw (`model`), and writes a page or an event as text
//! for Windows' language model (`digest`). It has no UI: the app draws the model.
//!
//! `docs/VISUALISATIONS.md` is the reference for the definition format.

pub mod definition;
pub mod digest;
pub mod event;
pub mod model;
pub mod rows;

pub use definition::{Definition, Icon, Kind, Label, Tone};
pub use event::{Cell, Context, Event, Value};
pub use model::{
    BarModel, ChartModel, ColumnModel, Item, LaneModel, Model, RowModel, TableModel, TileModel, TimelineModel, build, build_with,
};

use crate::query::{self, Target};
use crate::{Result, Session};

/// The most events a visualisation reads when its definition doesn't say.
pub const DEFAULT_MAX_EVENTS: usize = 50_000;
/// How many events are asked of Windows at a time.
const READ_BATCH: usize = 256;

/// `target` with the definition's own query in place of "everything", so that Windows hands
/// over only the events the definition reads. None when there is nothing to narrow by, or the
/// target already has a query of its own (a view's): that one is kept as it is.
fn narrowed(target: &Target, def: &Definition, since: u64) -> Option<Target> {
    const EVERYTHING: &str = "*";
    let xpath = def.events.xpath(since)?;
    match target {
        Target::Channel { name, xpath: all } if all == EVERYTHING => Some(Target::Channel { name: name.clone(), xpath }),
        Target::File { path, xpath: all } if all == EVERYTHING => Some(Target::File { path: path.clone(), xpath }),
        Target::List(xml) => {
            let all = format!(">{EVERYTHING}</Select>");
            xml.contains(&all).then(|| Target::List(xml.replace(&all, &format!(">{}</Select>", crate::xml::escape(&xpath)))))
        }
        _ => None,
    }
}

/// Reads the events a definition uses from `target`, newest first, back to `since` (a file
/// time; 0 for everything). Returns them oldest first, and whether the cap cut the reading
/// short.
pub fn read(session: &Session, target: &Target, def: &Definition, since: u64) -> Result<(Vec<Event>, bool)> {
    read_as(session, target, def, since, true)
}

/// `read`, with Windows narrowing the events (`narrow`) or every event looked at here. Both
/// give the same events: what Windows lets through is checked here either way.
pub fn read_as(session: &Session, target: &Target, def: &Definition, since: u64, narrow: bool) -> Result<(Vec<Event>, bool)> {
    // A log that won't take the narrower query is read whole.
    let narrowed = if narrow { narrowed(target, def, since).and_then(|t| query::open(session, &t, true).ok()) } else { None };
    // Windows' query takes the time into account whatever order the events are stored in.
    // Without it, reading stops at the first event that is too old: the events are newest
    // first, but for one stored after a newer one (the clock set back), which is missed.
    let by_time = narrowed.is_some();
    let rs = match narrowed {
        Some(rs) => rs,
        None => query::open(session, target, true)?,
    };
    let mut out = Vec::new();
    let mut capped = false;
    'reading: loop {
        let batch = rs.next(READ_BATCH, u32::MAX)?;
        if batch.is_empty() {
            break;
        }
        for h in &batch {
            let Some(e) = query::event_xml(h.raw()).ok().and_then(|x| Event::parse(&x)) else { continue };
            if e.time < since && !rs.forward_only && !by_time {
                break 'reading;
            }
            if e.time < since || !def.events.wants(&e) {
                continue;
            }
            if out.len() >= def.events.max {
                capped = true;
                break 'reading;
            }
            out.push(e);
        }
    }
    out.sort_by_key(|e| (e.time, e.record_id));
    Ok((out, capped))
}

#[cfg(test)]
mod tests;
