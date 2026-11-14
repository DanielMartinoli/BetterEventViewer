//! Logs: Clear Log, Log Properties, and enabling or disabling a log.

use super::files::file_type;
use crate::dialogs::PropsAction;
use crate::rt::{self};
use crate::table::Base;
use crate::window::{Main, app};
use evtcore::channels::{self};
use std::rc::Rc;

impl Main {
    pub async fn clear_log(self: Rc<Self>) {
        let Some(Base::Channel(channel)) = self.current().map(|c| c.base) else { return };
        let display = channels::display_name(&channel);
        let count = self.nav.find_channel(&channel).and_then(|n| n.count.get()).unwrap_or(self.table.events.borrow().len() as u64);
        // One whole text per case, so each can be worded naturally in any language.
        let text = if count == 0 { tr!("clear.text.empty").to_string() } else { trn!("clear.text", count) };
        let choice = self
            .dialogs
            .choose(&tr!("clear.title", name = display), &text, tr!("clear.save"), tr!("button.clear"), tr!("button.cancel"))
            .await;
        if choice == 0 {
            return;
        }
        let backup = if choice == 1 {
            let name = format!(
                "{}-{}",
                display.replace(['/', '\\'], "-"),
                evtcore::time::edit_local(evtcore::time::now()).replace([':', ' '], "-")
            );
            match self.pick(true, tr!("file.saveas.title"), vec![file_type("file.type.evtx", "*.evtx")], "evtx", &name).await {
                Some(p) => Some(p),
                None => return,
            }
        } else {
            None
        };
        let session = self.session();
        let (c, b) = (channel.clone(), backup.clone());
        let r = self.dialogs.run_with_progress(tr!("progress.clearing"), None, move || channels::clear(&session, &c, b.as_deref())).await;
        match r {
            Ok(()) => {
                self.update_count(&channel, 0);
                self.start_load();
            }
            Err(e) if e.is_access_denied() && !self.is_elevated => self.dialogs.message(tr!("clear.error"), tr!("clear.error.admin")).await,
            Err(e) => self.dialogs.message(tr!("clear.error"), &e.to_string()).await,
        }
    }

    pub async fn log_properties(self: Rc<Self>) {
        let Some(cur) = self.current() else { return };
        let session = self.session();
        let me = app();
        match cur.base.clone() {
            Base::Channel(c) => {
                let (s, c2) = (session.clone(), c.clone());
                let (info, config) =
                    rt::background(move || (channels::log_info(&s, &c2, false).ok(), channels::config(&s, &c2).ok())).await;
                let editable = self.is_elevated || !session.is_local();
                let action = self
                    .dialogs
                    .log_properties(
                        &channels::display_name(&c),
                        &c,
                        info.as_ref(),
                        config.as_ref(),
                        editable,
                        &|t| me.format_time(t),
                        Some(Rc::new(|| app().elevate()) as Rc<dyn Fn()>),
                    )
                    .await;
                match action {
                    Some(PropsAction::Apply { enabled, max_size, policy }) => {
                        let (s, c2) = (session.clone(), c.clone());
                        match rt::background(move || channels::set_config(&s, &c2, enabled, max_size, policy)).await {
                            Ok(()) => {
                                if let Some(n) = self.nav.find_channel(&c) {
                                    n.enabled.set(enabled);
                                    n.refresh_row();
                                }
                                self.set_status(tr!("status.settings"));
                            }
                            Err(e) => self.dialogs.message(tr!("props.error"), &e.to_string()).await,
                        }
                    }
                    Some(PropsAction::Clear) => self.clone().clear_log().await,
                    None => {}
                }
            }
            Base::File(f) => {
                let (s, f2) = (session.clone(), f.clone());
                let info = rt::background(move || channels::log_info(&s, &f2, true).ok()).await;
                let display = std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialogs.log_properties(&display, &f, info.as_ref(), None, false, &|t| me.format_time(t), None).await;
            }
            Base::List(x) => {
                let logs: Vec<String> = evtcore::filter::query_list_paths(&x).into_iter().map(|p| p.0).collect();
                let text = trn!("props.view.text", logs.len(), logs = logs.join("\n"));
                self.dialogs.message(&tr!("props.title", name = cur.title), &text).await;
            }
        }
    }

    pub async fn set_log_enabled(self: Rc<Self>, channel: &str, enabled: bool) {
        let session = self.session();
        let c = channel.to_string();
        let r = rt::background(move || {
            let cfg = channels::config(&session, &c)?;
            channels::set_config(&session, &c, enabled, cfg.max_size, cfg.full_policy())
        })
        .await;
        match r {
            Ok(()) => {
                if let Some(n) = self.nav.find_channel(channel) {
                    n.enabled.set(enabled);
                    n.refresh_row();
                }
                if let Some(entry) = self.nav.channels.borrow_mut().iter_mut().find(|c| c.0 == channel) {
                    entry.2 = enabled;
                }
            }
            Err(e) if e.is_access_denied() && !self.is_elevated => self.dialogs.message(tr!("log.error"), tr!("log.error.admin")).await,
            Err(e) => self.dialogs.message(tr!("log.error"), &e.to_string()).await,
        }
    }
}
