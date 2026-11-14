//! Files: the Open and Save dialogs, opening a saved log, and saving events as .evtx, XML,
//! text, CSV or JSON.

use crate::platform::{self, filter};
use crate::rt::{self};
use crate::window::Main;
use evtcore::channels::{self, ExportSource};
use evtcore::{EventRecord, Origin, Target, export};
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A file type for the Open and Save dialogs: its name from the string table, then the
/// pattern in brackets, as Windows lists file types.
pub(super) fn file_type(key: &str, pattern: &str) -> platform::Filter {
    filter(&format!("{} ({pattern})", tr!(key)), pattern)
}

/// XPath for a set of record IDs, compressed into ranges.
fn record_xpath(ids: &mut [u64]) -> Vec<String> {
    ids.sort_unstable();
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for &id in ids.iter() {
        match ranges.last_mut() {
            Some((_, b)) if *b + 1 == id => *b = id,
            _ => ranges.push((id, id)),
        }
    }
    ranges
        .chunks(40)
        .map(|chunk| {
            let parts: Vec<String> =
                chunk
                    .iter()
                    .map(|&(a, b)| {
                        if a == b { format!("EventRecordID={a}") } else { format!("(EventRecordID &gt;= {a} and EventRecordID &lt;= {b})") }
                    })
                    .collect();
            format!("*[System[{}]]", parts.join(" or "))
        })
        .collect()
}

impl Main {
    pub(super) async fn pick(&self, save: bool, title: &str, filters: Vec<platform::Filter>, ext: &str, name: &str) -> Option<String> {
        self.pick_typed(save, title, filters, ext, name).await.map(|p| p.0)
    }

    async fn pick_typed(&self, save: bool, title: &str, filters: Vec<platform::Filter>, ext: &str, name: &str) -> Option<(String, usize)> {
        if self.system_dialog_open.replace(true) {
            return None;
        }
        let (owner, title, ext, name) = (self.hwnd, title.to_string(), ext.to_string(), name.to_string());
        let r = rt::sta(move || platform::pick_file_typed(owner, save, &title, &filters, &ext, &name)).await;
        self.system_dialog_open.set(false);
        r
    }

    pub async fn open_saved_log(self: Rc<Self>) {
        let filters = vec![file_type("file.type.logs", "*.evtx;*.evt;*.etl"), file_type("file.type.all", "*.*")];
        if let Some(path) = self.pick(false, tr!("file.open.title"), filters, "", "").await {
            self.open_log_file(&path);
        }
    }

    /// The query and events behind "Save Events As": what the list shows (or the selection).
    pub async fn save_events(self: Rc<Self>, selected_only: bool) {
        let Some(cur) = self.current() else { return };
        let ids: Vec<u32> = if selected_only { self.selected_events() } else { self.table.view.borrow().clone() };
        if ids.is_empty() {
            return self.dialogs.message(tr!("file.save.title"), tr!("file.save.none")).await;
        }
        let all_shown = !selected_only && ids.len() == self.table.events.borrow().len();
        let filters = vec![
            file_type("file.type.evtx", "*.evtx"),
            file_type("file.type.xml", "*.xml"),
            file_type("file.type.txt", "*.txt"),
            file_type("file.type.csv", "*.csv"),
            file_type("file.type.json", "*.json"),
        ];
        let name = cur.title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
        let title = if selected_only { tr!("file.saveselected.title") } else { tr!("file.save.title") };
        let Some((path, kind)) = self.pick_typed(true, title, filters, "evtx", &name).await else { return };
        let ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = match ext.as_str() {
            "evtx" => 0,
            "xml" => 1,
            "txt" => 2,
            "csv" => 3,
            "json" => 4,
            _ => kind,
        };
        let session = self.session();
        let events: Vec<EventRecord> = {
            let all = self.table.events.borrow();
            ids.iter().filter_map(|&i| all.get(i as usize).cloned()).collect()
        };

        // The query that reads exactly these events.
        let query: Result<Target, String> = if all_shown {
            cur.target(session.computer.as_deref())
        } else {
            let mut by_source: std::collections::BTreeMap<(String, bool), Vec<u64>> = Default::default();
            for e in &events {
                let (p, f) = match cur.origin(e) {
                    Origin::File(f) => (f, true),
                    Origin::Channel(c) => (c, false),
                };
                by_source.entry((p, f)).or_default().push(e.record_id);
            }
            let mut xml = String::from("<QueryList>\n  <Query Id=\"0\">\n");
            for ((p, f), mut ids) in by_source {
                let path = evtcore::xml::escape(&evtcore::filter::query_path(&p, f));
                for x in record_xpath(&mut ids) {
                    xml.push_str(&format!("    <Select Path=\"{path}\">{x}</Select>\n"));
                }
            }
            xml.push_str("  </Query>\n</QueryList>");
            Ok(Target::List(xml))
        };
        let query = match query {
            Ok(q) => q,
            Err(e) => return self.dialogs.message(tr!("file.save.title"), &e).await,
        };

        // Text formats need messages: wait for the background pass if it is still running.
        if kind >= 2 && !self.table.messages_done.get() {
            self.set_status(tr!("status.waiting"));
            for _ in 0..600 {
                if self.table.messages_done.get() {
                    break;
                }
                rt::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
        let events: Vec<EventRecord> = {
            let all = self.table.events.borrow();
            ids.iter().filter_map(|&i| all.get(i as usize).cloned()).collect()
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (c2, p2) = (cancel.clone(), path.clone());
        let n = events.len();
        let result: Result<(), String> = self
            .dialogs
            .run_with_progress(tr!("progress.saving"), Some(cancel.clone()), move || -> Result<(), String> {
                match kind {
                    0 => {
                        let (src, q) = match &query {
                            Target::Channel { name, xpath } => (ExportSource::Channel(name), xpath.as_str()),
                            Target::File { path, xpath } => (ExportSource::File(path), xpath.as_str()),
                            Target::List(x) => (ExportSource::QueryList, x.as_str()),
                        };
                        channels::export(&session, src, q, &p2).map_err(|e| e.to_string())
                    }
                    1 => save_xml(&session, &query, &p2, &c2).map_err(|e| e.to_string()),
                    _ => {
                        let mut f = std::io::BufWriter::new(std::fs::File::create(&p2).map_err(|e| e.to_string())?);
                        let refs: Vec<&EventRecord> = events.iter().collect();
                        match kind {
                            2 => export::write_table(&mut f, &refs, '\t'),
                            3 => export::write_table(&mut f, &refs, ','),
                            _ => export::write_json(&mut f, &refs),
                        }
                        .and_then(|_| f.flush())
                        .map_err(|e| e.to_string())
                    }
                }
            })
            .await;
        match result {
            Ok(()) => self.set_status(&trn!("status.saved", n, path = path)),
            Err(_) if cancel.load(Ordering::Relaxed) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => self.dialogs.message(tr!("file.save.error"), &e).await,
        }
    }
}

/// Saves events as Event Viewer's XML format: `<Events>` with one `<Event>` per event.
fn save_xml(session: &Arc<evtcore::Session>, query: &Target, path: &str, cancel: &AtomicBool) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?>\r\n<Events>\r\n")?;
    let rs = evtcore::query::open(session, query, true).map_err(|e| std::io::Error::other(e.to_string()))?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let hs = rs.next(128, u32::MAX).map_err(|e| std::io::Error::other(e.to_string()))?;
        if hs.is_empty() {
            break;
        }
        for h in &hs {
            if let Ok(x) = evtcore::query::event_xml(h.raw()) {
                f.write_all(x.as_bytes())?;
                f.write_all(b"\r\n")?;
            }
        }
    }
    f.write_all(b"</Events>\r\n")?;
    f.flush()
}

#[cfg(test)]
mod tests {
    use super::record_xpath;

    #[test]
    fn record_ids_become_ranges() {
        let mut ids = [9, 3, 1, 2, 7];
        assert_eq!(
            record_xpath(&mut ids),
            vec!["*[System[(EventRecordID &gt;= 1 and EventRecordID &lt;= 3) or EventRecordID=7 or EventRecordID=9]]"]
        );
    }

    #[test]
    fn long_selections_are_split_into_several_queries() {
        // 100 separate IDs: no ranges to merge, 40 conditions per query.
        let mut ids: Vec<u64> = (0..100).map(|i| i * 2).collect();
        assert_eq!(record_xpath(&mut ids).len(), 3);
    }
}
