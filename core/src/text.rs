//! The engine's user-visible text: level, opcode and keyword names, validation errors and the
//! labels of exported text. The English wording is here; an app that is translated installs a
//! translator, which is asked first for every key (see the app's `Strings` folder, where the
//! same keys appear so translators see them).

use std::sync::OnceLock;

/// Returns the translation of a key, or None to use the English text.
pub type Translator = fn(&str) -> Option<&'static str>;

static TRANSLATOR: OnceLock<Translator> = OnceLock::new();

/// Installs the app's translator. Call it once, before any events are read.
pub fn set_translator(f: Translator) {
    let _ = TRANSLATOR.set(f);
}

/// Every key the engine uses, with its English text. `{name}` marks a value filled in at
/// run time; translations may move these around.
pub const STRINGS: &[(&str, &str)] = &[
    ("level.critical", "Critical"),
    ("level.error", "Error"),
    ("level.warning", "Warning"),
    ("level.information", "Information"),
    ("level.verbose", "Verbose"),
    ("level.other", "Level {n}"),
    ("task.none", "None"),
    ("opcode.info", "Info"),
    ("opcode.start", "Start"),
    ("opcode.stop", "Stop"),
    ("opcode.dcstart", "DCStart"),
    ("opcode.dcstop", "DCStop"),
    ("opcode.extension", "Extension"),
    ("opcode.reply", "Reply"),
    ("opcode.resume", "Resume"),
    ("opcode.suspend", "Suspend"),
    ("opcode.send", "Send"),
    ("opcode.receive", "Receive"),
    ("keyword.auditfailure", "Audit Failure"),
    ("keyword.auditsuccess", "Audit Success"),
    ("keyword.classic", "Classic"),
    ("keyword.correlationhint", "Correlation Hint"),
    ("keyword.responsetime", "Response Time"),
    ("keyword.sqm", "Sqm"),
    ("keyword.wdicontext", "Wdi Context"),
    ("keyword.wdidiag", "Wdi Diag"),
    ("logtype.admin", "Administrative"),
    ("logtype.operational", "Operational"),
    ("logtype.analytic", "Analytic"),
    ("logtype.debug", "Debug"),
    ("channel.forwarded", "Forwarded Events"),
    ("channel.hardware", "Hardware Events"),
    ("nav.serverroles", "Server Roles"),
    ("session.local", "Local"),
    ("value.na", "N/A"),
    ("error.code", "Error {code}"),
    (
        "message.notfound",
        "No description is available for event ID {id} from source {source}. The component that logs this event is not installed on this computer, or its installation is damaged.\r\n\r\nIf the event was logged on another computer, its display information has to be saved with the event.",
    ),
    ("message.included", "The event includes this information:"),
    ("filter.error.id", "“{text}” is not an event ID or range. Use numbers and ranges separated by commas, for example 1,3,5-99,-76."),
    ("filter.error.range", "“{text}” is not a valid range. Event IDs go from 0 to 65535."),
    ("filter.error.task", "“{text}” is not a task category number."),
    ("filter.error.account", "The account “{name}” was not found."),
    ("col.level", "Level"),
    ("col.time", "Date and Time"),
    ("col.source", "Source"),
    ("col.eventid", "Event ID"),
    ("col.task", "Task Category"),
    ("col.message", "Message"),
    ("export.log", "Log Name"),
    ("export.source", "Source"),
    ("export.date", "Date"),
    ("export.eventid", "Event ID"),
    ("export.task", "Task Category"),
    ("export.level", "Level"),
    ("export.keywords", "Keywords"),
    ("export.user", "User"),
    ("export.computer", "Computer"),
    ("export.description", "Description"),
    ("export.xml", "Event Xml"),
    ("export.label", "{label}:"),
];

/// The text for a key, in the app's language.
pub fn t(key: &str) -> &'static str {
    if let Some(s) = TRANSLATOR.get().and_then(|f| f(key)) {
        return s;
    }
    STRINGS.iter().find(|(k, _)| *k == key).map(|(_, v)| *v).unwrap_or("")
}

/// The text for a key with its `{name}` values filled in.
pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    let mut s = t(key).to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}
