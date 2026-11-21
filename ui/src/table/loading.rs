//! Loading a view: a fast first pass reads the columns in batches, a parallel pass fills in
//! the messages, and a subscription adds new events while live updates are on. Results are
//! posted to the UI thread with the view's generation number, so those of a view that has
//! since been replaced are dropped.

use super::view::row_name;
use super::{Base, Col, Current, level_class};
use crate::a11y;
use crate::rt::{self, bbox, bstr};
use crate::strings::{self};
use crate::window::{Main, app};
use crate::xaml::{self};
use evtcore::filter::Filter;
use evtcore::query::{self, MessageUpdate};
use evtcore::{EventRecord, Target};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_core::HSTRING;
use winui3::Microsoft::UI::Xaml::Visibility;

impl Main {
    pub fn stop_background(&self) {
        self.table.cancel.borrow().store(true, Ordering::Relaxed);
        self.table.live_cancel.borrow().store(true, Ordering::Relaxed);
    }

    /// Opens a view in the table and starts loading it.
    pub fn show_events(&self, current: Current) {
        let remembered = self.table.filters.borrow().get(&current.key).cloned();
        let mut current = current;
        if let Some((f, x)) = remembered
            && current.filter.is_empty()
            && current.custom_xml.is_none()
        {
            current.filter = f;
            current.custom_xml = x;
        }
        self.set_view_title(&current.title);
        *self.table.current.borrow_mut() = Some(current);
        self.show_panel(crate::overview::Panel::Table);
        self.start_load();
    }

    pub fn current(&self) -> Option<Current> {
        self.table.current.borrow().clone()
    }

    /// Changes the filter of the open view and reloads it.
    pub fn set_filter(&self, filter: Filter, custom_xml: Option<String>) {
        let key = {
            let mut cur = self.table.current.borrow_mut();
            let Some(c) = cur.as_mut() else { return };
            c.filter = filter.clone();
            c.custom_xml = custom_xml.clone();
            c.key.clone()
        };
        if filter.is_empty() && custom_xml.is_none() {
            self.table.filters.borrow_mut().remove(&key);
        } else {
            self.table.filters.borrow_mut().insert(key, (filter, custom_xml));
        }
        self.start_load();
    }

    pub fn start_load(&self) {
        let Some(current) = self.current() else { return };
        self.stop_background();
        let generation = self.table.generation.get() + 1;
        self.table.generation.set(generation);
        let cancel = Arc::new(AtomicBool::new(false));
        *self.table.cancel.borrow_mut() = cancel.clone();

        self.table.events.borrow_mut().clear();
        self.table.view.borrow_mut().clear();
        self.table.rows.borrow_mut().clear();
        self.table.index.borrow_mut().clear();
        self.table.pending_live.borrow_mut().clear();
        self.table.selected_event.set(None);
        self.table.level_counts.set([0; 6]);
        self.table.new_events.set(0);
        self.table.loading.set(true);
        self.table.messages_done.set(false);
        self.table.failed.set(false);
        self.table.last_reset.set(None);
        self.reset_list();
        self.update_chips();
        self.show_preview(None);
        let _ = self.progress.SetVisibility(Visibility::Visible);
        let _ = self.content_message.SetVisibility(Visibility::Collapsed);
        let _ = self.content_elevate.SetVisibility(Visibility::Collapsed);
        self.update_filter_commands();
        self.update_view_info();
        self.table.load_started.set(Some(Instant::now()));

        let session = self.session();
        let target = match current.target(session.computer.as_deref()) {
            Ok(t) => t,
            Err(e) => {
                self.load_failed(generation, e, false);
                return;
            }
        };

        if self.table.live.get() && current.is_live_capable() {
            self.start_live(generation, &target);
        }

        let poster = self.poster.clone();
        let (t, s, c) = (target.clone(), session.clone(), cancel.clone());
        std::thread::Builder::new()
            .name("Load events".into())
            .spawn(move || {
                let p = poster.clone();
                let r = query::load(&s, &t, true, false, &c, move |batch| {
                    p.post(move || app().on_batch(generation, batch));
                    true
                });
                let result = r.map(|stats| stats.events).map_err(|e| e.0);
                let loaded = result.is_ok();
                poster.post(move || app().on_load_done(generation, result));
                // Messages: formatted in parallel, newest first.
                if loaded && !c.load(Ordering::Relaxed) {
                    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
                    let p = poster.clone();
                    let _ = query::fill_messages(&s, &t, true, workers, &c, move |updates| {
                        let p2 = p.clone();
                        p2.post_low(move || app().on_messages(generation, updates));
                    });
                    poster.post_low(move || app().on_messages_done(generation));
                }
            })
            .ok();
    }

    fn on_batch(&self, generation: u64, batch: Vec<EventRecord>) {
        if generation != self.table.generation.get() {
            return;
        }
        let was_empty = self.table.view.borrow().is_empty();
        self.append_events(batch, false);
        let due = self.table.last_reset.get().is_none_or(|t| t.elapsed() > Duration::from_millis(600));
        if was_empty || due {
            self.flush_view();
        } else if !self.table.reset_scheduled.replace(true) {
            rt::spawn(async move {
                rt::sleep(Duration::from_millis(600)).await;
                let m = app();
                m.table.reset_scheduled.set(false);
                if m.table.generation.get() == generation {
                    m.flush_view();
                }
            });
        }
    }

    /// Adds events to the store and to the view (when they pass the quick filters).
    /// `sorted` tells whether the view must be re-sorted.
    fn append_events(&self, batch: Vec<EventRecord>, live: bool) -> Vec<u32> {
        let search = self.table.search.borrow().clone();
        let levels = self.table.levels.get();
        let mut counts = self.table.level_counts.get();
        let mut added = Vec::new();
        {
            let mut events = self.table.events.borrow_mut();
            let mut index = self.table.index.borrow_mut();
            let mut view = self.table.view.borrow_mut();
            for e in batch {
                let key = (e.channel.clone(), e.record_id);
                if live && index.contains_key(&key) {
                    continue;
                }
                let idx = events.len() as u32;
                index.insert(key, idx);
                if search.is_empty() || search.matches(&e) {
                    counts[level_class(&e)] += 1;
                    if levels == 0 || levels & (1 << level_class(&e)) != 0 {
                        if !live {
                            view.push(idx);
                        }
                        added.push(idx);
                    }
                }
                events.push(e);
            }
        }
        self.table.level_counts.set(counts);
        added
    }

    /// Publishes the view to the list (sorting it unless it is already in load order).
    fn flush_view(&self) {
        let (col, asc) = self.table.sort.get();
        let merged = self.current().is_some_and(|c| matches!(c.base, Base::List(_)));
        if col != Col::Time || asc || merged {
            let mut view = std::mem::take(&mut *self.table.view.borrow_mut());
            self.sort_view(&mut view);
            *self.table.view.borrow_mut() = view;
        }
        let selected = self.table.selected_event.get();
        self.reset_list();
        if let Some(s) = selected {
            self.select_event(s, false);
        }
        self.update_chips();
        self.update_view_info();
    }

    fn on_load_done(&self, generation: u64, result: Result<u64, u32>) {
        if generation != self.table.generation.get() {
            return;
        }
        self.table.loading.set(false);
        let _ = self.progress.SetVisibility(Visibility::Collapsed);
        match result {
            Ok(_) => {
                self.flush_view();
                let pending = std::mem::take(&mut *self.table.pending_live.borrow_mut());
                if !pending.is_empty() {
                    self.on_live(generation, pending);
                }
                if self.table.view.borrow().is_empty() {
                    let total = self.table.events.borrow().len();
                    let text = if total == 0 { tr!("empty.none") } else { tr!("empty.nosearch") };
                    self.set_text(&self.content_message, text);
                    let _ = self.content_message.SetVisibility(Visibility::Visible);
                } else if self.table.selected_event.get().is_none()
                    && let Some(list) = self.table.list()
                {
                    let _ = list.SetSelectedIndex(0);
                }
                let elapsed = self.table.load_started.get().map(|t| t.elapsed()).unwrap_or_default();
                let n = self.table.events.borrow().len();
                self.set_status_quiet(&trn!("status.loaded", n, seconds = strings::seconds(elapsed)));
                // Screen readers hear the view and its count, not the timing.
                let title = self.current().map(|c| c.title).unwrap_or_default();
                self.announce(&trn!("status.loaded.say", n, view = title), "load", false);
                if let Some(Base::Channel(c)) = self.current().map(|c| c.base)
                    && !self.current().is_some_and(|c| c.is_filtered())
                {
                    self.update_count(&c, n as u64);
                }
                if n == 0 {
                    self.table.messages_done.set(true);
                }
            }
            Err(code) => {
                let e = evtcore::Error(code);
                // Without administrator rights, the button under the message restarts with them.
                let elevate = e.is_access_denied() && !self.is_elevated;
                let msg = if elevate {
                    tr!("error.log.access").to_string()
                } else if code == evtcore::wevt::ERROR_EVT_INVALID_QUERY {
                    tr!("error.query", error = e)
                } else if e.is_cancelled() {
                    return;
                } else {
                    e.to_string()
                };
                self.load_failed(generation, msg, elevate);
            }
        }
        self.update_view_info();
    }

    fn load_failed(&self, generation: u64, message: String, elevate: bool) {
        if generation != self.table.generation.get() {
            return;
        }
        self.table.loading.set(false);
        self.table.messages_done.set(true);
        self.table.failed.set(true);
        let _ = self.progress.SetVisibility(Visibility::Collapsed);
        self.set_text(&self.content_message, &message);
        let _ = self.content_message.SetVisibility(Visibility::Visible);
        let _ = self.content_elevate.SetVisibility(if elevate { Visibility::Visible } else { Visibility::Collapsed });
        self.set_status_quiet("");
        self.announce(&message, "load", true);
        self.update_view_info();
    }

    fn on_messages(&self, generation: u64, updates: Vec<MessageUpdate>) {
        if generation != self.table.generation.get() {
            return;
        }
        let selected = self.table.selected_event.get();
        let mut refresh_preview = false;
        {
            let index = self.table.index.borrow();
            let mut events = self.table.events.borrow_mut();
            let rows = self.table.rows.borrow();
            for u in updates {
                let Some(&idx) = index.get(&(u.channel, u.record_id)) else { continue };
                let Some(e) = events.get_mut(idx as usize) else { continue };
                if !e.message.is_empty() {
                    continue;
                }
                e.message = u.message;
                if let Some(r) = rows.get(&idx) {
                    xaml::set(r, "Message", &bstr(e.first_line()));
                    xaml::set(r, "MsgOpacity", &bbox(1.0f64));
                    xaml::set(r, "Say", &bstr(&row_name(e, &self.format_time(e.time))));
                }
                if selected == Some(idx) {
                    refresh_preview = true;
                }
            }
        }
        if refresh_preview {
            self.refresh_preview_message();
        }
    }

    fn on_messages_done(&self, generation: u64) {
        if generation != self.table.generation.get() {
            return;
        }
        self.table.messages_done.set(true);
        // Replace any placeholders left in the rows shown so far.
        {
            let events = self.table.events.borrow();
            for (idx, r) in self.table.rows.borrow().iter() {
                if let Some(e) = events.get(*idx as usize) {
                    xaml::set(r, "Message", &bstr(e.first_line()));
                    xaml::set(r, "MsgOpacity", &bbox(1.0f64));
                    xaml::set(r, "Say", &bstr(&row_name(e, &self.format_time(e.time))));
                }
            }
        }
        // A search typed before the messages arrived may now match more events.
        if !self.table.search.borrow().is_empty() {
            self.apply_filter(false);
        }
        self.update_view_info();
        if let Some(t) = self.table.load_started.get() {
            let n = self.table.events.borrow().len();
            if n > 0 {
                self.set_status_quiet(&trn!("status.read", n, seconds = strings::seconds(t.elapsed())));
            }
        }
    }

    fn start_live(&self, generation: u64, target: &Target) {
        let cancel = Arc::new(AtomicBool::new(false));
        *self.table.live_cancel.borrow_mut() = cancel.clone();
        let (session, target, poster) = (self.session(), target.clone(), self.poster.clone());
        std::thread::Builder::new()
            .name("Live events".into())
            .spawn(move || {
                let _ = evtcore::subscribe::watch(&session, &target, &cancel, |batch| {
                    poster.post(move || app().on_live(generation, batch));
                });
            })
            .ok();
    }

    fn on_live(&self, generation: u64, batch: Vec<EventRecord>) {
        if generation != self.table.generation.get() {
            return;
        }
        if self.table.loading.get() {
            self.table.pending_live.borrow_mut().extend(batch);
            return;
        }
        let n_before = self.table.events.borrow().len();
        let added = self.append_events(batch, true);
        let n_new = self.table.events.borrow().len() - n_before;
        if n_new == 0 {
            return;
        }
        self.table.new_events.set(self.table.new_events.get() + n_new as u64);
        let (col, asc) = self.table.sort.get();
        if col == Col::Time && !asc {
            // Newest first: each new event goes to the top.
            let mut sorted = added.clone();
            {
                let events = self.table.events.borrow();
                sorted.sort_by(|&a, &b| events[a as usize].time.cmp(&events[b as usize].time));
            }
            for idx in sorted {
                self.table.view.borrow_mut().insert(0, idx);
                let len = self.table.view.borrow().len();
                self.table.suppress_selection.set(true);
                self.table.vlist.inserted(0, len);
                self.table.suppress_selection.set(false);
            }
        } else if !added.is_empty() {
            self.table.view.borrow_mut().extend(added);
            self.flush_view();
        }
        let _ = self.content_message.SetVisibility(Visibility::Collapsed);
        self.update_chips();
        self.update_view_info();
        if let Some(Base::Channel(c)) = self.current().map(|c| c.base)
            && let Some(node) = self.nav.find_channel(&c)
            && let Some(count) = node.count.get()
        {
            node.set_count(Some(count + n_new as u64));
        }
    }

    pub fn toggle_live(&self) {
        let on = !self.table.live.get();
        self.table.live.set(on);
        self.update_live_button();
        if on {
            self.start_load();
        } else {
            self.table.live_cancel.borrow().store(true, Ordering::Relaxed);
        }
        self.announce(if on { tr!("toolbar.live.on") } else { tr!("toolbar.live.off") }, "live", false);
    }

    pub fn update_live_button(&self) {
        let on = self.table.live.get();
        let _ = self.live_glyph.SetText(&HSTRING::from(if on { "\u{E769}" } else { "\u{E768}" }));
        let tip = if on { tr!("toolbar.live.on.tip") } else { tr!("toolbar.live.off.tip") };
        let _ = winui3::Microsoft::UI::Xaml::Controls::ToolTipService::SetToolTip(&self.live_button, &bstr(tip));
        // The icon changes between pause and play: the name says the state.
        a11y::set_name(&self.live_button, if on { tr!("toolbar.live.on") } else { tr!("toolbar.live.off") });
        if let Some(t) = &self.menu_items.borrow().live {
            let _ = t.SetIsChecked(on);
        }
    }

    pub fn refresh(&self) {
        match self.overview.panel.get() {
            crate::overview::Panel::Table => self.start_load(),
            crate::overview::Panel::Overview => rt::spawn(async { app().show_overview().await }),
            crate::overview::Panel::Subscriptions => rt::spawn(async { app().show_subscriptions().await }),
            crate::overview::Panel::Folder => {
                if let Some(n) = self.nav.selected() {
                    self.show_folder(&n);
                }
            }
            _ => {}
        }
    }
}
