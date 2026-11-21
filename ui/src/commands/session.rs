//! The session and the application: connecting to another computer (with the Windows
//! credential prompt), restarting as administrator, Help and About.

use crate::overview::Panel;
use crate::platform::{self};
use crate::rt::{self};
use crate::window::Main;
use std::rc::Rc;
use std::sync::Arc;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ACCOUNT_DISABLED, ERROR_ACCOUNT_LOCKED_OUT, ERROR_ACCOUNT_RESTRICTION, ERROR_INVALID_PASSWORD,
    ERROR_LOGON_FAILURE, ERROR_PASSWORD_EXPIRED, ERROR_PASSWORD_MUST_CHANGE,
};

/// The errors that mean the account was refused: access denied, wrong user name or password,
/// password expired or must change, account restricted, locked or disabled.
const LOGON_ERRORS: [u32; 8] = [
    ERROR_ACCESS_DENIED,
    ERROR_LOGON_FAILURE,
    ERROR_INVALID_PASSWORD,
    ERROR_ACCOUNT_RESTRICTION,
    ERROR_PASSWORD_EXPIRED,
    ERROR_PASSWORD_MUST_CHANGE,
    ERROR_ACCOUNT_DISABLED,
    ERROR_ACCOUNT_LOCKED_OUT,
];

impl Main {
    pub async fn connect(self: Rc<Self>) {
        let Some((computer, other_user)) = self.dialogs.connect(self.hwnd).await else { return };
        self.connect_to(&computer, other_user).await;
    }

    /// Connects to another computer and shows its logs; false when that did not happen
    /// (cancelled, or the computer could not be reached).
    pub async fn connect_to(&self, computer: &str, other_user: bool) -> bool {
        let computer = computer.to_string();
        // With "Connect as another user", ask first; otherwise try the current account and
        // ask only if it is refused. The prompt shows why it is asking again.
        let mut creds: Option<Arc<platform::Credentials>> = None;
        if other_user {
            match self.ask_credentials(&computer, 0).await {
                Some(c) => creds = Some(c),
                None => return false,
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
                Ok(s) => {
                    self.switch_session(s).await;
                    return true;
                }
                // Access denied, wrong user name or password, password expired or must change,
                // account locked or disabled: ask for (other) credentials.
                Err(e) if LOGON_ERRORS.contains(&e.0) => {
                    // The prompt explains a wrong password as a failed logon.
                    let reason = if e.0 == ERROR_INVALID_PASSWORD { ERROR_LOGON_FAILURE } else { e.0 };
                    match self.ask_credentials(&computer, reason).await {
                        Some(c) => creds = Some(c),
                        None => return false,
                    }
                }
                Err(e) => {
                    self.dialogs.message(&tr!("connect.error", computer = computer), &e.to_string()).await;
                    return false;
                }
            }
        }
    }

    /// The Windows Security credential prompt, on its own thread, owned by the main window.
    async fn ask_credentials(&self, computer: &str, reason: u32) -> Option<Arc<platform::Credentials>> {
        if self.system_dialog_open.replace(true) {
            return None;
        }
        let (owner, c) = (self.hwnd, computer.to_string());
        let (caption, message) = (tr!("credentials.caption", computer = c), tr!("credentials.message", computer = c));
        let r = rt::sta(move || platform::prompt_credentials(owner, &caption, &message, reason).map(|o| o.map(Arc::new))).await;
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
        *self.session.borrow_mut() = session;
        *self.nav.root.borrow_mut() = None;
        self.set_text(&self.view_title, "");
        self.update_title();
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

    pub async fn show_command_line(self: Rc<Self>) {
        self.dialogs.command_line(None).await;
    }

    pub(super) async fn about(self: Rc<Self>) {
        self.dialogs.about(self.is_elevated).await;
    }
}
