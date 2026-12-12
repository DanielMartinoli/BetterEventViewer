//! What the list shows of the loaded events: sort order, the search box (with Find Next),
//! the level chips, and the counts beside the title.

use super::view::row_name;
use super::{Col, Search, SearchOptions, level_class};
use crate::a11y;
use crate::rt::{self};
use crate::settings;
use crate::strings;
use crate::window::{Main, app};
use crate::xaml::{text_of, visibility};
use evtcore::EventRecord;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows_core::HSTRING;
use winui3::Microsoft::UI::Xaml::{FrameworkElement, Visibility};

/// Between facts shown on one line (update_view_info).
const SEPARATOR: &str = "  ·  ";

/// The text a column sorts by, for the columns that sort as text.
fn sort_text(col: Col, e: &EventRecord) -> Option<&str> {
    Some(match col {
        Col::Source => &e.provider,
        Col::Task => &e.task_name,
        Col::Keywords => &e.keywords_name,
        Col::User => e.user.as_deref().unwrap_or(""),
        Col::Opcode => &e.opcode_name,
        Col::Log => &e.channel,
        Col::Computer => &e.computer,
        Col::Message => e.first_line(),
        _ => return None,
    })
}

/// The order of two events in a column that does not sort as text.
fn sort_cmp(col: Col, a: &EventRecord, b: &EventRecord) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match col {
        Col::Level => a.level_class().cmp(&b.level_class()),
        Col::EventId => a.event_id.cmp(&b.event_id),
        Col::Pid => a.pid.cmp(&b.pid),
        Col::Tid => a.tid.cmp(&b.tid),
        Col::Record => a.record_id.cmp(&b.record_id),
        Col::Activity => a.activity.cmp(&b.activity),
        Col::Related => a.related.cmp(&b.related),
        _ => Ordering::Equal,
    }
}

impl Main {
    pub fn sort_by(&self, col: Col) {
        let (c, asc) = self.table.sort.get();
        let new = if c == col {
            (col, !asc)
        } else {
            (
                col,
                matches!(col, Col::Source | Col::Task | Col::Log | Col::User | Col::Computer | Col::Message | Col::Keywords | Col::Opcode),
            )
        };
        self.table.sort.set(new);
        self.apply_filter(false);
        self.update_sort_glyphs();
        let key = if new.1 { "column.sorted.asc" } else { "column.sorted.desc" };
        self.announce(&tr!(key, column = col.caption()), "sort", false);
    }

    pub(super) fn update_sort_glyphs(&self) {
        let (col, asc) = self.table.sort.get();
        let cols = self.table.columns.borrow();
        let headers = self.table.headers.borrow();
        for (i, g) in self.table.glyphs.borrow().iter().enumerate() {
            let on = cols.get(i).is_some_and(|c| c.col == col);
            let _ = g.SetText(&HSTRING::from(if on { if asc { "\u{E70E}" } else { "\u{E70D}" } } else { "" }));
            // The arrow is only visual: the header's name says how the column is sorted.
            if let (Some(h), Some(c)) = (headers.get(i), cols.get(i)) {
                let caption = c.col.caption();
                let name = match (on, asc) {
                    (false, _) => caption.to_string(),
                    (true, true) => tr!("column.sorted.asc", column = caption),
                    (true, false) => tr!("column.sorted.desc", column = caption),
                };
                a11y::set_name(h, &name);
            }
        }
    }

    pub(super) fn sort_view(&self, view: &mut [u32]) {
        let (col, asc) = self.table.sort.get();
        let events = self.table.events.borrow();
        let tie = |a: u32, b: u32| {
            let (x, y) = (&events[a as usize], &events[b as usize]);
            x.time.cmp(&y.time).then(x.record_id.cmp(&y.record_id))
        };
        let dir = |o: std::cmp::Ordering| if asc { o } else { o.reverse() };
        let as_text =
            matches!(col, Col::Source | Col::Task | Col::Keywords | Col::User | Col::Opcode | Col::Log | Col::Computer | Col::Message);
        if !as_text {
            view.sort_by(|&a, &b| dir(sort_cmp(col, &events[a as usize], &events[b as usize]).then_with(|| tie(a, b))));
            return;
        }
        // Text sorts in the user's language. Each distinct text gets a sort key once (most
        // columns repeat a few values), and the keys are compared as bytes.
        let mut seen: HashMap<&str, u32> = HashMap::new();
        let mut keys: Vec<Vec<u8>> = Vec::new();
        let mut keyed: Vec<(u32, u32)> = view
            .iter()
            .map(|&i| {
                let text = sort_text(col, &events[i as usize]).unwrap_or("");
                let k = *seen.entry(text).or_insert_with(|| {
                    keys.push(crate::platform::sort_key(text));
                    keys.len() as u32 - 1
                });
                (k, i)
            })
            .collect();
        keyed.sort_by(|a, b| dir(keys[a.0 as usize].cmp(&keys[b.0 as usize]).then_with(|| tie(a.1, b.1))));
        for (slot, (_, i)) in view.iter_mut().zip(keyed) {
            *slot = i;
        }
    }

    /// Recomputes the visible rows from the loaded events, keeping the selection.
    pub fn apply_filter(&self, keep_scroll_top: bool) {
        let search = self.table.search.borrow().clone();
        let levels = self.table.levels.get();
        let mut counts = [0u64; 6];
        let mut view: Vec<u32> = {
            let events = self.table.events.borrow();
            let mut v = Vec::with_capacity(events.len());
            for (i, e) in events.iter().enumerate() {
                if search.is_empty() || search.matches(e) {
                    counts[level_class(e)] += 1;
                    if levels == 0 || levels & (1 << level_class(e)) != 0 {
                        v.push(i as u32);
                    }
                }
            }
            v
        };
        self.sort_view(&mut view);
        *self.table.view.borrow_mut() = view;
        self.table.level_counts.set(counts);
        self.update_chips();
        let selected = self.table.selected_event.get();
        self.reset_list();
        match selected {
            Some(s) if self.table.view.borrow().contains(&s) => {
                if !keep_scroll_top {
                    self.select_event(s, false);
                }
            }
            // The selected event was filtered out: follow the first result instead.
            _ => {
                let first = self.table.view.borrow().first().copied();
                match first {
                    Some(f) => self.select_event(f, false),
                    None => {
                        self.table.selected_event.set(None);
                        self.show_preview(None);
                        self.update_event_commands();
                    }
                }
            }
        }
        self.show_empty_message();
        self.visual_search();
        self.highlight_preview();
        self.update_view_info();
    }

    pub(super) fn reset_list(&self) {
        self.table.suppress_selection.set(true);
        self.table.vlist.reset(self.table.view.borrow().len());
        self.table.last_reset.set(Some(Instant::now()));
        self.table.suppress_selection.set(false);
    }

    pub fn search_changed(&self) {
        let v = self.table.search_version.get() + 1;
        self.table.search_version.set(v);
        rt::spawn(async move {
            rt::sleep(Duration::from_millis(140)).await;
            let m = app();
            if m.table.search_version.get() != v {
                return;
            }
            let text = text_of(&m.search);
            *m.table.search.borrow_mut() = Search::parse_with(&text, m.table.search_options.get());
            *m.table.applied_text.borrow_mut() = text.clone();
            m.apply_filter(false);
            // Focus is in the search box, away from the list: say how many events are left.
            if !m.table.view.borrow().is_empty() {
                m.announce(&m.count_text(), "search", false);
            }
        });
    }

    pub fn set_search_text(&self, text: &str) {
        let _ = self.search.SetText(&HSTRING::from(text));
        *self.table.applied_text.borrow_mut() = text.to_string();
        *self.table.search.borrow_mut() = Search::parse_with(text, self.table.search_options.get());
        self.apply_filter(false);
        self.remember_search(text);
    }

    pub fn wire_chips(&self, _fe: &FrameworkElement) -> windows_core::Result<()> {
        for (i, chip) in self.table.chips.iter().enumerate() {
            let class = (i + 1) as u8;
            chip.Click(move |_, _| {
                app().chip_clicked(class);
                Ok(())
            })?
            .forget();
        }
        Ok(())
    }

    /// A chip shows only its level; Ctrl+click adds levels; clicking the only active chip
    /// shows everything again.
    fn chip_clicked(&self, class: u8) {
        let bit = 1u8 << class;
        let current = self.table.levels.get();
        let ctrl = crate::platform::ctrl_down();
        let new = if ctrl {
            current ^ bit
        } else if current == bit {
            0
        } else {
            bit
        };
        self.table.levels.set(new);
        for (i, chip) in self.table.chips.iter().enumerate() {
            let on = new & (1 << (i + 1)) != 0;
            let _ = chip.SetIsChecked(Some(on));
        }
        self.apply_filter(false);
    }

    /// The level chips: their counts, and which levels have a chip at all. In a narrow window
    /// (`compact`) a chip shows its icon only, and its tooltip gives the count.
    pub fn update_chips(&self) {
        const TIPS: [&str; 5] = ["chip.tip.critical", "chip.tip.error", "chip.tip.warning", "chip.tip.information", "chip.tip.verbose"];
        let counts = self.table.level_counts.get();
        let compact = self.compact.get().chip_icons;
        for (i, t) in self.table.chip_counts.iter().enumerate() {
            let _ = t.SetText(&HSTRING::from(strings::number(counts[i + 1])));
            let _ = t.SetVisibility(visibility(!compact));
        }
        for (i, chip) in self.table.chips.iter().enumerate() {
            let tip = if compact {
                tr!("chip.tip.count", count = trn!("chip.name", counts[i + 1], level = strings::level(i + 1)), tip = tr!(TIPS[i]))
            } else {
                tr!(TIPS[i]).to_string()
            };
            let _ = winui3::Microsoft::UI::Xaml::Controls::ToolTipService::SetToolTip(chip, &rt::bstr(&tip));
        }
        for (i, chip) in self.table.chips.iter().enumerate() {
            let on = self.table.levels.get() & (1 << (i + 1)) != 0;
            let any = counts[i + 1] > 0 || on;
            let _ = chip.SetVisibility(visibility(any));
            // The chip shows an icon and a number: its name says the level and the count.
            a11y::set_name(chip, &trn!("chip.name", counts[i + 1], level = strings::level(i + 1)));
        }
    }

    /// "1,234 events" or "56 of 1,234 events": what the list shows.
    pub(crate) fn count_text(&self) -> String {
        let total = self.table.events.borrow().len() as u64;
        let shown = self.table.view.borrow().len() as u64;
        if shown == total { trn!("status.events", total) } else { trn!("status.shown", total, shown = strings::number(shown)) }
    }

    /// What is said of the open view, as separate facts, each a whole string of its own,
    /// joined by a middle dot. Beside its title: how many events the list shows (on the
    /// Events tab instead, when it has tabs) and whether it is filtered, which goes for its
    /// visualisations too. In the status bar: what it is doing (loading, reading messages)
    /// and the events that have come in since it was read.
    pub fn update_view_info(&self) {
        let tabs = self.update_events_tab();
        // A view that could not be read has no count: the list says why.
        if self.table.failed.get() {
            self.set_text(&self.view_info, "");
            self.set_text(&self.status_mid, "");
            return;
        }
        let filtered = self.table.current.borrow().as_ref().is_some_and(|c| c.is_filtered());
        let mut about = Vec::new();
        if !tabs {
            about.push(self.count_text());
        }
        if filtered {
            about.push(tr!("status.filtered").to_string());
        }
        self.set_text(&self.view_info, &about.join(SEPARATOR));
        let mut doing = Vec::new();
        if self.table.loading.get() {
            doing.push(tr!("status.loading").to_string());
        } else if !self.table.messages_done.get() {
            doing.push(tr!("status.messages").to_string());
        }
        let new = self.table.new_events.get();
        if new > 0 {
            doing.push(trn!("status.new", new));
        }
        self.set_text(&self.status_mid, &doing.join(SEPARATOR));
    }
}

impl Main {
    /// The message in the middle of the list when nothing is shown.
    pub fn show_empty_message(&self) {
        // (A visualisation says for itself when a search leaves it nothing.)
        if self.table.loading.get()
            || self.table.failed.get()
            || self.overview.panel.get() != crate::overview::Panel::Table
            || self.visual.is_active()
        {
            return;
        }
        let total = self.table.events.borrow().len();
        let shown = self.table.view.borrow().len();
        if shown > 0 {
            let _ = self.content_message.SetVisibility(Visibility::Collapsed);
            return;
        }
        let text = text_of(&self.search);
        let msg = if total == 0 {
            tr!("empty.none").to_string()
        } else if !text.trim().is_empty() {
            tr!("empty.search", text = text.trim(), key = strings::keys("Esc"))
        } else {
            tr!("empty.levels").to_string()
        };
        self.set_text(&self.content_message, &msg);
        let _ = self.content_message.SetVisibility(Visibility::Visible);
        self.announce(&msg, "search", false);
    }

    /// Keeps a search in the recent searches (most recent first).
    pub fn remember_search(&self, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        let mut h = self.table.search_history.borrow_mut();
        h.retain(|s| s != t);
        h.insert(0, t.to_string());
        h.truncate(12);
        settings::set_list(settings::key::SEARCH_HISTORY, &h);
    }

    pub fn clear_search_history(&self) {
        self.table.search_history.borrow_mut().clear();
        settings::set_list(settings::key::SEARCH_HISTORY, &[]);
    }

    pub fn set_search_options(&self, options: SearchOptions) {
        self.table.search_options.set(options);
        settings::set_bool(settings::key::SEARCH_MATCH_CASE, options.match_case);
        settings::set_bool(settings::key::SEARCH_WHOLE_WORD, options.whole_word);
        let text = text_of(&self.search);
        *self.table.search.borrow_mut() = Search::parse_with(&text, options);
        *self.table.applied_text.borrow_mut() = text.clone();
        self.table.step_text.borrow_mut().clear();
        self.update_search_button();
        self.apply_filter(false);
    }
}

impl Main {
    /// Find Next for the search box: the first Enter after a search selects the first result,
    /// each further Enter the next one (wrapping at the end); `forward` false goes back.
    /// Focus stays where it is, so Enter can be pressed again.
    pub fn search_step(&self, forward: bool) {
        let text = text_of(&self.search);
        if text.trim().is_empty() {
            self.focus_search();
            return;
        }
        // Apply the search now if the typing delay has not yet.
        if *self.table.applied_text.borrow() != text {
            self.table.search_version.set(self.table.search_version.get() + 1);
            *self.table.applied_text.borrow_mut() = text.clone();
            *self.table.search.borrow_mut() = Search::parse_with(&text, self.table.search_options.get());
            self.apply_filter(false);
        }
        // A visualisation has no next result to go to: the search narrows it, and that is all.
        if self.visual.is_active() {
            self.remember_search(&text);
            return;
        }
        let first = *self.table.step_text.borrow() != text;
        *self.table.step_text.borrow_mut() = text.clone();
        self.remember_search(&text);

        let len = self.table.view.borrow().len();
        if len == 0 {
            self.set_status(&tr!("status.nomatch", text = text.trim()));
            return;
        }
        let Some(list) = self.table.list() else { return };
        let pos = list.SelectedIndex().unwrap_or(-1);
        let mut wrapped = false;
        let target = if first || pos < 0 || pos as usize >= len {
            if forward { 0 } else { len - 1 }
        } else if forward {
            if pos as usize + 1 >= len {
                wrapped = true;
                0
            } else {
                pos as usize + 1
            }
        } else if pos == 0 {
            wrapped = true;
            len - 1
        } else {
            pos as usize - 1
        };
        let idx = self.table.view.borrow()[target];
        self.select_event(idx, false);
        let key = match (wrapped, forward) {
            (false, _) => "status.result",
            (true, true) => "status.result.wrapped.end",
            (true, false) => "status.result.wrapped.start",
        };
        let status = tr!(key, n = strings::number(target as u64 + 1), total = strings::number(len as u64));
        self.set_status_quiet(&status);
        // Focus stays in the search box, so say which event is now selected.
        let row = self.table.event(idx).map(|e| row_name(&e, &self.format_time(e.time))).unwrap_or_default();
        self.announce(&tr!("status.result.say", status = status, event = row), "find", false);
    }
}
