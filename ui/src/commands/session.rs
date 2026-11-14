//! The session and the application: connecting to another computer (with the Windows
//! credential prompt), restarting as administrator, Help and About.

use crate::overview::Panel;
use crate::platform::{self};
use crate::rt::{self};
use crate::window::Main;
use std::rc::Rc;
use std::sync::Arc;

impl Main {
    pub async fn connect(self: Rc<Self>) {
        let Some((computer, other_user)) = self.dialogs.connect(self.hwnd).await else { return };
        // With "Connect as another user", ask first; otherwise try the current account and
        // ask only if it is refused. The prompt shows why it is asking again.
        let mut creds: Option<Arc<platform::Credentials>> = None;
        if other_user {
            match self.ask_credentials(&computer, 0).await {
                Some(c) => creds = Some(c),
                None => return,
            }
        }
        loop {
            let (c, login) = (computer.clone(), creds.clone());
            let r = self
                .dialogs
                .run_with_progress(&tr!("progress.connecting", computer = computer), None, move || {
                    let l = login.as_ref().map(|l| (l.user.as_str(), l.domain.as_str(), l.password.as_str()));
                    evtcore::Session::remote(&c, l)
                })
                .await;
            match r {
                Ok(s) => return self.switch_session(s).await,
                // Access denied, wrong user name or password, password expired or must change,
                // account locked or disabled: ask for (other) credentials.
                Err(e) if [5, 1326, 1327, 1330, 1331, 1907, 1909, 86].contains(&e.0) => {
                    let reason = if e.0 == 86 { 1326 } else { e.0 };
                    match self.ask_credentials(&computer, reason).await {
                        Some(c) => creds = Some(c),
                        None => return,
                    }
                }
                Err(e) => return self.dialogs.message(&tr!("connect.error", computer = computer), &e.to_string()).await,
            }
        }
    }

    /// The Windows Security credential prompt, on its own thread, owned by the main window.
    async fn ask_credentials(&self, computer: &str, reason: u32) -> Option<Arc<platform::Credentials>> {
        if self.system_dialog_open.replace(true) {
            return None;
        }
        let (owner, c) = (self.hwnd, computer.to_string());
        let r = rt::sta(move || platform::prompt_credentials(owner, &c, reason).map(|o| o.map(Arc::new))).await;
        self.system_dialog_open.set(false);
        match r {
            Ok(c) => c,
            Err(e) => {
                self.dialogs.message(tr!("credentials.error"), &e).await;
                None
            }
        }
    }

    pub async fn connect_local(self: Rc<Self>) {
        if self.session().is_local() {
            return;
        }
        self.switch_session(evtcore::Session::local()).await;
    }

    async fn switch_session(&self, session: Arc<evtcore::Session>) {
        self.stop_background();
        self.show_panel(Panel::None);
        let name = session.computer.clone();
        *self.session.borrow_mut() = session;
        *self.nav.root.borrow_mut() = None;
        self.set_text(
            &self.title_sub,
            &match (&name, self.is_elevated) {
                (Some(c), _) => c.clone(),
                (None, true) => tr!("app.admin").into(),
                (None, false) => String::new(),
            },
        );
        self.load_tree().await;
        if let Some(r) = self.nav.root.borrow().clone() {
            self.select_node(&r, true);
        }
    }

    pub fn elevate(&self) {
        self.save_settings();
        if platform::restart_elevated() {
            let _ = self.window.Close();
        }
    }

    pub async fn show_help(self: Rc<Self>) {
        self.dialogs.search_help().await;
    }

    pub(super) async fn about(self: Rc<Self>) {
        self.dialogs.about(self.is_elevated).await;
    }
}
