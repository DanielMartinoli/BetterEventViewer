//! The commands behind the buttons, menus and shortcuts, as `impl Main` blocks by subject:
//!
//! - `menus`: the toolbar's and the preview pane's menus, the context menus and the search
//!   box's menu;
//! - `views`: Filter Current Log and custom views;
//! - `files`: opening saved logs and saving events;
//! - `logs`: clearing, enabling and configuring logs;
//! - `events`: event properties, copying, quick filters, Copilot and web search;
//! - `tasks`: Attach Task To This Event / To This Log;
//! - `subscriptions`: creating, changing and managing event subscriptions;
//! - `session`: connecting to computers, elevation and Help;
//! - `settings`: the Settings dialog.

mod events;
mod files;
mod logs;
pub(crate) mod menus;
mod session;
mod settings;
mod subscriptions;
mod tasks;
mod views;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyFormat {
    Details,
    Xml,
    Json,
    Message,
}
