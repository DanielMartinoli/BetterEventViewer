//! The selected events: Event Properties, copying, quick filters, events around a time,
//! and asking Copilot or the web about an event.

use super::CopyFormat;
use crate::details::DetailsView;
use crate::platform::{self};
use crate::rt::{self, Local};
use crate::table::{Base, Current};
use crate::window::{Main, app};
use evtcore::filter::Filter;
use evtcore::{EventRecord, Origin, export};
use std::rc::Rc;
use windows_core::Interface;
use winui3::Microsoft::UI::Xaml::Controls::ContentDialogResult;
use winui3::Microsoft::UI::Xaml::FrameworkElement;

impl Main {
    pub async fn event_properties(self: Rc<Self>) {
        let Some(idx) = self.table.selected_event.get() else { return };
        let Some(e) = self.table.event(idx) else { return };
        let Some(cur) = self.current() else { return };
        if self.dialogs.is_open() {
            return;
        }
        let Ok(view) = DetailsView::new() else { return };
        let _ = view.prev.SetVisibility(winui3::Microsoft::UI::Xaml::Visibility::Visible);
        let _ = view.next.SetVisibility(winui3::Microsoft::UI::Xaml::Visibility::Visible);
        // (The dialog is over the list: the commands that change the list, or open another
        // dialog, stay with the preview pane.)
        for b in [&view.open, &view.filter, &view.more] {
            let _ = b.SetVisibility(winui3::Microsoft::UI::Xaml::Visibility::Collapsed);
        }
        if let Ok(fe) = view.root.cast::<FrameworkElement>() {
            // As large as the window has room for (this dialog has no title of its own above
            // the view, so it can be taller than `room` allows for).
            let (width, _) = self.dialogs.room(820.0, 540.0);
            let height = (self.root.ActualHeight().unwrap_or(800.0) - 170.0).clamp(200.0, 540.0);
            let _ = fe.SetWidth(width);
            let _ = fe.SetHeight(height);
        }
        let me = app();
        view.show(&e, cur.origin(&e), &|t| me.format_time(t));
        view.ensure_xml();
        *self.preview.dialog_view.borrow_mut() = Some(view.clone());
        self.highlight_preview();
        rt::keep(view.copilot.Click(|_, _| {
            app().ask_copilot();
            Ok(())
        }));
        for delta in [-1i32, 1] {
            let v = Local::new(Rc::downgrade(&view));
            let b = if delta < 0 { view.prev.clone() } else { view.next.clone() };
            rt::keep(b.Click(move |_, _| {
                let m = app();
                if let (Some(v), Some(idx)) = (v.get().upgrade(), m.step_selection(delta))
                    && let (Some(e), Some(cur)) = (m.table.event(idx), m.current())
                {
                    v.show(&e, cur.origin(&e), &|t| m.format_time(t));
                    v.ensure_xml();
                    m.highlight_preview();
                }
                Ok(())
            }));
        }
        {
            let v = Local::new(Rc::downgrade(&view));
            rt::keep(view.copy.Click(move |_, _| {
                if let Some(v) = v.get().upgrade()
                    && let Some(e) = v.event()
                {
                    platform::copy_text(&export::details_text(&e, v.xml().as_deref()));
                }
                Ok(())
            }));
        }
        // The event header in the view is the title; the dialog adds none of its own.
        view.use_as_title();
        let d = self.dialogs.create("", &view.root, None, tr!("button.close"), Some(900.0));
        let r = self.dialogs.show(&d).await;
        let _ = r == ContentDialogResult::None;
        *self.preview.dialog_view.borrow_mut() = None;
        self.table.focus();
    }

    pub fn copy_events(&self, format: CopyFormat) {
        let ids = self.selected_events();
        let Some(cur) = self.current() else { return };
        let events: Vec<EventRecord> = {
            let all = self.table.events.borrow();
            ids.iter().filter_map(|&i| all.get(i as usize).cloned()).collect()
        };
        if events.is_empty() {
            return;
        }
        match format {
            CopyFormat::Json => {
                let text = if events.len() == 1 {
                    export::json(&events[0])
                } else {
                    let mut v = Vec::new();
                    let refs: Vec<&EventRecord> = events.iter().collect();
                    let _ = export::write_json(&mut v, &refs);
                    String::from_utf8_lossy(&v).into_owned()
                };
                platform::copy_text(&text);
            }
            CopyFormat::Message => {
                platform::copy_text(&events.iter().map(|e| e.message.to_string()).collect::<Vec<_>>().join("\r\n\r\n"));
            }
            CopyFormat::Details | CopyFormat::Xml => {
                // The XML is read again for each event (in the background).
                let session = self.session();
                let origins: Vec<(EventRecord, Origin)> = events
                    .into_iter()
                    .map(|e| {
                        let o = cur.origin(&e);
                        (e, o)
                    })
                    .collect();
                let n = origins.len();
                rt::spawn(async move {
                    let text = rt::background(move || {
                        let mut out = Vec::new();
                        for (e, o) in origins.iter().take(500) {
                            let xml =
                                evtcore::query::fetch(&session, o, e.record_id).ok().and_then(|h| evtcore::query::event_xml(h.raw()).ok());
                            out.push(match format {
                                CopyFormat::Xml => xml.map(|x| evtcore::xml::pretty(&x).replace('\n', "\r\n")).unwrap_or_default(),
                                _ => export::details_text(e, xml.as_deref()),
                            });
                        }
                        out.join("\r\n")
                    })
                    .await;
                    platform::copy_text(&text);
                    app().set_status(&trn!("status.copied", n.min(500)));
                });
            }
        }
    }

    pub fn quick_filter(&self, which: u8) {
        let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) else { return };
        let source = if e.provider.contains(' ') { format!("source:\"{}\"", e.provider) } else { format!("source:{}", e.provider) };
        let current = self.search.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
        let text = match which {
            0 => format!("id:{}", e.event_id),
            1 => source,
            _ => format!("{} -id:{}", current.trim(), e.event_id).trim().to_string(),
        };
        self.set_search_text(&text);
        let idx = self.table.selected_event.get();
        if let Some(i) = idx {
            self.select_event(i, false);
        }
    }

    /// Everything logged within five minutes of the selected event: a search for that time in
    /// the open view, or (`windows_logs`) in a view of all the Windows logs with the event's own
    /// log. The view holds the whole logs, so the range in the search box can be widened.
    pub fn events_around(&self, windows_logs: bool) {
        let Some(index) = self.table.selected_event.get() else { return };
        let Some(e) = self.table.event(index) else { return };
        let span = 5 * 60 * 10_000_000u64;
        let (from, to) = (e.time.saturating_sub(span), e.time + span);
        let search = format!("time:{}..{}", evtcore::time::search_local(from), evtcore::time::search_local(to));
        // A saved log's events have nothing to do with this computer's logs.
        if !windows_logs || matches!(self.current().map(|c| c.base), Some(Base::File(_))) {
            self.set_search_text(&search);
            self.select_event(index, false);
            return;
        }
        let mut logs: Vec<String> = ["Application", "System", "Setup"].iter().map(|s| s.to_string()).collect();
        if self.is_elevated {
            logs.push("Security".into());
        }
        let own = !logs.iter().any(|l| l.eq_ignore_ascii_case(&e.channel));
        if own {
            logs.push(e.channel.to_string());
        }
        let paths: Vec<(String, bool)> = logs.into_iter().map(|l| (l, false)).collect();
        let q = evtcore::filter::query_list(&paths, "*", None);
        let record = e.record_id;
        let channel = e.channel.clone();
        self.set_search_text(&search);
        self.show_events(Current {
            key: if own { format!("around:{}", e.channel) } else { "around".into() },
            title: if own { tr!("around.title.with", log = e.channel) } else { tr!("nav.windowslogs").into() },
            base: Base::List(q),
            filter: Filter::default(),
            custom_xml: None,
        });
        // Select the event the view was opened from once it is loaded.
        self.select_record_when_loaded(channel.to_string(), record, false);
    }

    /// Opens an event's log and selects the event in it: the links of the overview's history.
    /// The search and the log's filter are cleared so that nothing hides it.
    pub fn reveal_event(&self, channel: &str, record_id: u64) {
        let Some(node) = self.nav.find_channel(channel) else {
            self.set_status(&tr!("status.log.missing", log = channel));
            return;
        };
        self.set_search_text("");
        self.select_node(&node, true);
        if self.current().is_some_and(|c| c.is_filtered()) {
            self.clear_filter();
        }
        self.select_record_when_loaded(channel.to_string(), record_id, true);
    }

    /// Waits (up to a minute) for the open view to finish loading, then selects one event in
    /// it; not when another view has been opened meanwhile.
    fn select_record_when_loaded(&self, channel: String, record_id: u64, focus: bool) {
        let view = self.current().map(|c| c.key);
        rt::spawn(async move {
            for _ in 0..600 {
                rt::sleep(std::time::Duration::from_millis(100)).await;
                let m = app();
                if m.current().map(|c| c.key) != view {
                    break;
                }
                if m.table.loading.get() {
                    continue;
                }
                let idx = m.table.events.borrow().iter().position(|x| x.record_id == record_id && x.channel.eq_ignore_ascii_case(&channel));
                match idx {
                    Some(i) => m.select_event(i as u32, focus),
                    None => m.set_status(tr!("status.event.missing")),
                }
                break;
            }
        });
    }

    pub fn search_web(&self) {
        let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) else { return };
        let q = format!("\"Event ID {}\" \"{}\"", e.event_id, e.provider);
        platform::open_url(&format!("https://www.bing.com/search?q={}", crate::details::url_encode(&q)));
    }
}

impl Main {
    /// Asks Microsoft Copilot about the selected event: the question goes to the Copilot app
    /// (ms-copilot:) or, without it, to Copilot on the web. It is also put on the clipboard,
    /// so it can be pasted if Copilot does not fill it in.
    pub fn ask_copilot(&self) {
        let Some(e) = self.table.selected_event.get().and_then(|i| self.table.event(i)) else { return };
        let mut message: String = e.message.replace("\r\n", "\n").trim().to_string();
        if message.chars().count() > 1200 {
            message = message.chars().take(1200).collect::<String>() + "…";
        }
        // The question is in the app's language, so Copilot answers in it.
        let mut prompt = tr!(
            "copilot.prompt",
            log = evtcore::channels::display_name(&e.channel),
            source = e.provider,
            id = e.event_id,
            level = e.level_name,
            task = e.task_name,
            keywords = if e.keywords_name.is_empty() { tr!("task.none") } else { &e.keywords_name },
            time = evtcore::time::display_local(e.time, false),
            message = if message.is_empty() { tr!("copilot.nomessage") } else { &message },
        );
        // Copilot takes prompts of up to 2,000 characters.
        if prompt.chars().count() > 2000 {
            prompt = prompt.chars().take(1999).collect::<String>() + "…";
        }
        platform::copy_text(&prompt);
        let q = crate::details::percent_encode(&prompt);
        match platform::protocol_handler("ms-copilot") {
            Some(app_name) => {
                // The form the app declares for questions (LaunchSuggestionUri in its manifest).
                platform::open_url(&format!("ms-copilot:chat?q={q}"));
                self.set_status(&tr!("copilot.asked.app", app = app_name, id = e.event_id));
            }
            None => {
                platform::open_url(&format!("https://copilot.microsoft.com/?q={q}"));
                self.set_status(&tr!("copilot.asked.web", id = e.event_id));
            }
        }
    }
}
