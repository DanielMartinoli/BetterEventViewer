//! The commands on event subscriptions: Create Subscription, Properties (with Select Events
//! through the filter dialog), Runtime Status, Enable / Disable, Retry, Delete, and setting up
//! the Windows Event Collector service.

use std::os::windows::process::CommandExt;
use std::rc::Rc;

use evtcore::filter::Filter;
use evtcore::subscriptions::{self, Kind, Subscription};

use crate::dialogs::{FilterResult, SubscriptionChoice};
use crate::platform;
use crate::rt;
use crate::window::Main;

impl Main {
    pub async fn create_subscription(self: Rc<Self>) {
        self.edit_subscription(Subscription::default(), true).await;
    }

    pub async fn subscription_properties(self: Rc<Self>, name: String) {
        let n = name.clone();
        match rt::background(move || subscriptions::read(&n)).await {
            Ok(s) => self.edit_subscription(s, false).await,
            Err(e) => self.dialogs.message(tr!("subs.properties.title"), &tr!("subs.error", error = e)).await,
        }
    }

    /// The logs a subscription can forward to: Forwarded Events first, then this computer's
    /// enabled Admin and Operational logs.
    fn forwarding_logs(&self) -> Vec<String> {
        let mut logs = vec![subscriptions::DEFAULT_LOG.to_string()];
        logs.extend(self.nav.forwarding_logs().into_iter().filter(|l| !l.eq_ignore_ascii_case(subscriptions::DEFAULT_LOG)));
        logs
    }

    /// The Properties dialog, shown again after Select Events and after a failed save.
    async fn edit_subscription(&self, mut s: Subscription, new: bool) {
        if self.dialogs.is_open() {
            return;
        }
        let original = s.clone();
        let logs = self.forwarding_logs();
        let mut filter = Filter::default();
        let mut error: Option<String> = None;
        loop {
            let Some(choice) = self.dialogs.subscription(self.hwnd, &s, new, &logs, error.as_deref()).await else { return };
            error = None;
            match choice {
                SubscriptionChoice::SelectEvents(form) => {
                    s = form;
                    if let Some((f, query)) = self.select_subscription_events(&filter, &s.query).await {
                        filter = f.unwrap_or_default();
                        s.query = query;
                    }
                }
                SubscriptionChoice::Save(form) => {
                    s = form;
                    if s.query.trim().is_empty() {
                        error = Some(tr!("subs.error.events").to_string());
                        continue;
                    }
                    // A specific account needs its password: asked for (with the standard Windows
                    // Security prompt) when the account is new or changed.
                    let mut creds: Option<std::sync::Arc<platform::Credentials>> = None;
                    if s.kind == Kind::CollectorInitiated && s.user.is_some() && (new || s.user != original.user) {
                        let owner = self.hwnd;
                        let (caption, message) =
                            (tr!("subs.credentials.caption").to_string(), tr!("subs.credentials.message", name = s.name));
                        match rt::sta(move || platform::prompt_credentials(owner, &caption, &message, 0)).await {
                            Ok(Some(c)) => {
                                s.user = Some(if c.domain.is_empty() { c.user.clone() } else { format!("{}\\{}", c.domain, c.user) });
                                creds = Some(std::sync::Arc::new(c));
                            }
                            Ok(None) => continue,
                            Err(e) => {
                                error = Some(e);
                                continue;
                            }
                        }
                    }
                    let saving = s.clone();
                    let r = rt::background(move || subscriptions::save(&saving, new, creds.as_ref().map(|c| c.password.as_str()))).await;
                    match r {
                        Ok(()) => {
                            self.set_status(&tr!(if new { "status.subs.created" } else { "status.subs.saved" }, name = s.name));
                            self.show_subscriptions().await;
                            return;
                        }
                        // Saved, but the collector could not start it: the dialog's work is done
                        // (saving again would create it twice), so close it and say why.
                        Err(e) if e.is_not_activated() => {
                            // The reason, when the collector has recorded one yet.
                            let n = s.name.clone();
                            let reason = rt::background(move || {
                                let st = subscriptions::status(&n).ok()?;
                                st.message.or_else(|| (st.last_error != 0).then(|| evtcore::wevt::system_message(st.last_error)))
                            })
                            .await;
                            self.set_status(&tr!(if new { "status.subs.created" } else { "status.subs.saved" }, name = s.name));
                            self.show_subscriptions().await;
                            let text = match reason {
                                Some(r) => tr!("subs.error.activate", name = s.name, error = r),
                                None => tr!("subs.error.activate.later", name = s.name),
                            };
                            self.dialogs.message(tr!("subs.error.activate.title"), &text).await;
                            return;
                        }
                        Err(e) => error = Some(tr!("subs.error.save", error = e)),
                    }
                }
            }
        }
    }

    /// Select Events: the filter dialog with the logs to read. The filter (when the events were
    /// chosen with it rather than as XML) and the QueryList; None when cancelled.
    async fn select_subscription_events(&self, filter: &Filter, query: &str) -> Option<(Option<Filter>, String)> {
        let logs = crate::dialogs::query_logs(query);
        // A query typed as XML (or read from a saved subscription) opens on the XML tab.
        let xml = (filter.is_empty() && !query.trim().is_empty()).then_some(query);
        let (result, _) = self
            .dialogs
            .filter(tr!("subs.events.title"), tr!("button.ok"), filter, xml, Some((None, &logs)), Vec::new(), |f, logs| {
                if logs.is_empty() {
                    return Err(tr!("filter.error.logs").into());
                }
                let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                // Users are matched by name on the source computers: they are not resolved here.
                f.query_list(&paths, &|_| None)
            })
            .await?;
        match result {
            FilterResult::Filter(f, logs) => {
                let paths: Vec<(String, bool)> = logs.iter().map(|l| (l.clone(), false)).collect();
                f.query_list(&paths, &|_| None).ok().map(|q| (Some(f), q))
            }
            FilterResult::Xml(x) => Some((None, x)),
        }
    }

    pub async fn subscription_runtime_status(self: Rc<Self>, name: String) {
        let n = name.clone();
        let status = match rt::background(move || subscriptions::status(&n)).await {
            Ok(s) => s,
            Err(e) => return self.dialogs.message(tr!("subs.properties.title"), &tr!("subs.error", error = e)).await,
        };
        let me = self.clone();
        if self.dialogs.subscription_status(&name, &status, &|t| me.format_time(t)).await {
            self.retry_subscription(name).await;
        }
    }

    pub async fn set_subscription_enabled(self: Rc<Self>, name: String, enabled: bool) {
        let n = name.clone();
        match rt::background(move || subscriptions::set_enabled(&n, enabled)).await {
            Ok(()) => self.set_status(&tr!(if enabled { "status.subs.enabled" } else { "status.subs.disabled" }, name = name)),
            Err(e) => self.dialogs.message(tr!("subs.properties.title"), &tr!("subs.error.save", error = e)).await,
        }
        self.show_subscriptions().await;
    }

    pub async fn retry_subscription(self: Rc<Self>, name: String) {
        let n = name.clone();
        match rt::background(move || subscriptions::retry(&n, None)).await {
            Ok(()) => self.set_status(&tr!("status.subs.retried", name = name)),
            Err(e) => self.dialogs.message(tr!("subs.retry"), &tr!("subs.error", error = e)).await,
        }
        self.show_subscriptions().await;
    }

    pub async fn delete_subscription(self: Rc<Self>, name: String) {
        if !self.dialogs.confirm(&tr!("subs.delete.title", name = name), tr!("subs.delete.text"), tr!("button.delete")).await {
            return;
        }
        let n = name.clone();
        match rt::background(move || subscriptions::delete(&n)).await {
            Ok(()) => self.set_status(&tr!("status.subs.deleted", name = name)),
            Err(e) => self.dialogs.message(&tr!("subs.delete.title", name = name), &tr!("subs.error", error = e)).await,
        }
        self.show_subscriptions().await;
    }

    /// Starts the Windows Event Collector service and sets it to start automatically (delayed),
    /// with `wecutil qc`, as the Windows Event Viewer offers to. Needs administrator rights.
    pub async fn set_up_collector(self: Rc<Self>) {
        if !self.dialogs.confirm(tr!("subs.service.title"), tr!("subs.service.confirm"), tr!("subs.service.start")).await {
            return;
        }
        let r = rt::background(|| {
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
            let out = std::process::Command::new(root.join(r"System32\wecutil.exe"))
                .args(["qc", "/q"])
                .stdin(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                let text = platform::tasks::oem_text(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).trim().to_string();
                Err(text)
            }
        })
        .await;
        match r {
            Ok(()) => self.set_status(tr!("status.subs.service")),
            Err(e) => self.dialogs.message(tr!("subs.service.title"), &tr!("subs.error", error = e)).await,
        }
        self.show_subscriptions().await;
    }
}
