//! evtcore: the Windows Event Log engine behind BetterEventViewer. Everything that talks to
//! wevtapi lives here: channels and their configuration, queries, rendering, message
//! formatting, live subscriptions, filters (XPath / QueryList), custom views and export.

pub mod channels;
pub mod export;
pub mod filter;
pub mod history;
pub mod names;
pub mod par;
pub mod query;
pub mod session;
pub mod subscribe;
pub mod subscriptions;
pub mod text;
pub mod time;
pub mod users;
pub mod views;
pub mod visual;
pub mod wevt;
pub mod xml;

pub use query::{EventRecord, Origin, Target};
pub use session::Session;
pub use wevt::{Error, Result};
