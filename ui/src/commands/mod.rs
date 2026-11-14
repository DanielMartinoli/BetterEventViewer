//! The commands behind the menus, toolbar and shortcuts, as `impl Main` blocks by subject:
//!
//! - `menus`: the menu bar, context menus and the search box's menu;
//! - `views`: Filter Current Log and custom views;
//! - `files`: opening saved logs and saving events;
//! - `logs`: clearing, enabling and configuring logs;
//! - `events`: event properties, copying, quick filters, Copilot and web search;
//! - `session`: connecting to computers, elevation, Help and About.

mod events;
mod files;
mod logs;
mod menus;
mod session;
mod views;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CopyFormat {
    Details,
    Xml,
    Json,
    Message,
}
