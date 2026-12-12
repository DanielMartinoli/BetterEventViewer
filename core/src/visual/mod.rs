//! Visualisations: other ways to look at one log (a grouped table, a timeline), each described
//! by a definition, an XML file that ships with the app (`ui/src/visuals`). This module reads
//! a definition (`definition`), reads the values it names from events (`event`), turns events
//! into rows (`rows`) and into what to draw (`model`). It has no UI: the app draws the model.
//!
//! `docs/VISUALISATIONS.md` is the reference for the definition format.

pub mod definition;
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

/// Reads the events a definition uses from `target`, newest first, back to `since` (a file
/// time; 0 for everything). Returns them oldest first, and whether the cap cut the reading
/// short.
pub fn read(session: &Session, target: &Target, def: &Definition, since: u64) -> Result<(Vec<Event>, bool)> {
    let rs = query::open(session, target, true)?;
    let mut out = Vec::new();
    let mut capped = false;
    'reading: loop {
        let batch = rs.next(256, u32::MAX)?;
        if batch.is_empty() {
            break;
        }
        for h in &batch {
            let Some(e) = query::event_xml(h.raw()).ok().and_then(|x| Event::parse(&x)) else { continue };
            if e.time < since && !rs.forward_only {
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
