//! Win32 and shell services the app uses directly, behind plain Rust functions (no XAML here):
//!
//! - `dialogs`: the standard Open/Save, Select Computer and Windows Security dialogs. They
//!   block, so callers run them through `rt::sta`;
//! - `shell`: elevation, package identity, the clipboard, opening URLs and protocol handlers;
//! - `text`: comparing and sorting text in the user's language;
//! - `window`: key state, DPI, the window's icon and right-to-left frame.

mod dialogs;
mod shell;
pub mod tasks;
mod text;
mod window;

pub use dialogs::{Credentials, Filter, filter, pick_computer, pick_file_typed, prompt_credentials};
pub use shell::{copy_text, is_elevated, is_packaged, open_url, package_family_name, protocol_handler, restart_elevated};
pub use text::{compare_text, sort_key};
pub use window::{alt_down, app_icon, ctrl_down, dpi_scale, mirror_window, shift_down};
