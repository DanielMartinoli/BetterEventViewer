//! The computer's history: when it shut down or restarted and why, and which applications
//! crashed. Read from the well-known events Windows logs for them, and pieced together so each
//! start of the computer is explained by what ended the session before it.
//!
//! | Event | Means |
//! | --- | --- |
//! | User32 1074 | A process asked for a restart or shutdown (who, why, comment). |
//! | User32 1076 | Someone gave the reason for an unexpected shutdown. |
//! | Kernel-Power 109 | Windows began to shut down: to restart, or to power off. |
//! | Kernel-General 13 / EventLog 6006 | Windows shut down cleanly. |
//! | Kernel-General 12 / EventLog 6005 | Windows started. |
//! | Kernel-Power 41 / EventLog 6008 | The previous session ended without a clean shutdown. |
//! | WER-SystemErrorReporting 1001 | It ended in a crash (bug check, "blue screen"). |
//! | Application Error 1000 | An application crashed. |
//! | Application Hang 1002 | An application stopped responding and was closed. |
//! | .NET Runtime 1026 | A .NET application ended with an unhandled exception. |
//!
//! The data fields are read by the names the publishers declare in their event templates
//! (`Session::event_fields`), also for events logged without names. Bug check and exception
//! codes are named by Windows itself (`names`).

use std::collections::HashMap;

use windows_sys::Win32::System::Power::{PowerActionShutdown, PowerActionShutdownOff, PowerActionShutdownReset};

use crate::query::{self, Target};
use crate::session::Session;
use crate::xml;
use crate::{Result, time};

/// Where an event can be read again: its log and record number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRef {
    pub channel: String,
    pub record_id: u64,
}

/// How a session of the computer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// A restart someone or something asked for.
    Restart,
    /// A shutdown someone or something asked for (or a clean shutdown with no request logged).
    Shutdown,
    /// The computer stopped without shutting down: power loss, a hang, the power button held.
    Unexpected,
    /// Windows stopped with a bug check (a "blue screen").
    Crash,
    /// The computer started again, but nothing in the log says how the session before ended.
    Unknown,
}

/// One end of a session, and the start that followed it.
#[derive(Clone, Debug)]
pub struct Shutdown {
    pub ending: Ending,
    /// When it happened, when the log records it (the request, or the clean shutdown).
    pub time: Option<u64>,
    /// For an unexpected shutdown: the time Windows gives for it, written as it writes it.
    pub time_text: Option<String>,
    /// The process that asked for it, and on whose behalf.
    pub process: Option<String>,
    pub user: Option<String>,
    /// The reason chosen, and the comment typed, when there are any.
    pub reason: Option<String>,
    pub comment: Option<String>,
    /// The bug check (stop) code of a crash, and Windows' name for it, such as
    /// DRIVER_POWER_STATE_FAILURE for 0x9f.
    pub bugcheck: Option<u32>,
    pub bugcheck_name: Option<String>,
    /// The power button was held down.
    pub power_button: bool,
    /// The event that tells most about it.
    pub event: Option<EventRef>,
    /// When Windows started again, and that event.
    pub started: u64,
    pub start_event: EventRef,
}

/// How an application ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashKind {
    Crash,
    Hang,
    /// A .NET application that ended with an unhandled exception (and no Application Error event).
    UnhandledException,
}

/// One application crash or hang.
#[derive(Clone, Debug)]
pub struct AppCrash {
    pub time: u64,
    pub kind: CrashKind,
    pub app: String,
    pub version: Option<String>,
    pub path: Option<String>,
    /// The module (DLL or executable) the crash happened in.
    pub module: Option<String>,
    /// The exception code, such as 0xc0000005 (see `names::exception`).
    pub exception: Option<u32>,
    /// The .NET exception, such as "System.NullReferenceException".
    pub dotnet_exception: Option<String>,
    pub event: EventRef,
}

/// An event's system fields and data, as read for this module.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub provider: String,
    pub id: u32,
    pub version: u8,
    pub time: u64,
    pub record_id: u64,
    pub channel: String,
    /// Event data: named values (`<Data Name="…">`), and unnamed ones in order (from a
    /// publisher with no template: a classic event).
    pub named: Vec<(String, String)>,
    pub unnamed: Vec<String>,
}

impl Raw {
    fn get(&self, name: &str) -> Option<&str> {
        self.named.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).map(str::trim).filter(|v| !v.is_empty())
    }
    fn nth(&self, i: usize) -> Option<&str> {
        self.unnamed.get(i).map(|v| v.trim()).filter(|v| !v.is_empty())
    }
    /// A field that is a number, in decimal or hexadecimal ("0x…"; `hex` for hexadecimal
    /// without the prefix). Only its first word is read: "0x0000009f (0x3, …)".
    fn number(&self, name: &str, hex: bool) -> Option<u32> {
        let v = self.get(name)?.split_whitespace().next()?;
        match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
            Some(h) => u32::from_str_radix(h, 16).ok(),
            None if hex => u32::from_str_radix(v, 16).ok(),
            None => v.parse().ok(),
        }
    }
    fn is(&self, provider: &str, id: u32) -> bool {
        self.id == id && self.provider.eq_ignore_ascii_case(provider)
    }
    fn reference(&self) -> EventRef {
        EventRef { channel: self.channel.clone(), record_id: self.record_id }
    }

    /// Reads an event's XML.
    pub fn parse(event_xml: &str) -> Option<Raw> {
        let root = xml::parse(event_xml)?;
        let system = root.child("System")?;
        let mut raw = Raw {
            provider: system.child("Provider")?.attr("Name")?.to_string(),
            id: system.child("EventID")?.all_text().trim().parse().ok()?,
            version: system.child("Version").and_then(|v| v.all_text().trim().parse().ok()).unwrap_or(0),
            time: time::parse_iso8601(system.child("TimeCreated")?.attr("SystemTime")?)?,
            record_id: system.child("EventRecordID")?.all_text().trim().parse().ok()?,
            channel: system.child("Channel").map(|c| c.all_text().trim().to_string()).unwrap_or_default(),
            ..Default::default()
        };
        if let Some(data) = root.child("EventData") {
            for d in data.children_named("Data") {
                let value = d.all_text();
                match d.attr("Name") {
                    Some(name) => raw.named.push((name.to_string(), value)),
                    None => raw.unnamed.push(value),
                }
            }
        }
        Some(raw)
    }

    /// Names unnamed data by the fields of the event's template.
    fn name_by(&mut self, fields: &[String]) {
        if self.named.is_empty() {
            self.named = fields.iter().cloned().zip(std::mem::take(&mut self.unnamed)).collect();
        }
    }
}

const SYSTEM_EVENTS: &str = "(Provider[@Name='User32'] and (EventID=1074 or EventID=1076)) \
    or (Provider[@Name='EventLog'] and (EventID=6005 or EventID=6006 or EventID=6008)) \
    or (Provider[@Name='Microsoft-Windows-Kernel-General'] and (EventID=12 or EventID=13)) \
    or (Provider[@Name='Microsoft-Windows-Kernel-Power'] and (EventID=41 or EventID=109)) \
    or (Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'] and EventID=1001)";

const APPLICATION_EVENTS: &str = "(Provider[@Name='Application Error'] and EventID=1000) \
    or (Provider[@Name='Application Hang'] and EventID=1002) \
    or (Provider[@Name='.NET Runtime'] and EventID=1026)";

fn read(session: &Session, channel: &str, select: &str, days: u32) -> Result<Vec<Raw>> {
    let ms = u64::from(days) * 86_400_000;
    let xpath = format!("*[System[({select}) and TimeCreated[timediff(@SystemTime) <= {ms}]]]");
    let rs = query::open(session, &Target::Channel { name: channel.to_string(), xpath }, false)?;
    let mut out = Vec::new();
    loop {
        let batch = rs.next(64, u32::MAX)?;
        if batch.is_empty() {
            break;
        }
        out.extend(batch.iter().filter_map(|h| query::event_xml(h.raw()).ok()).filter_map(|x| Raw::parse(&x)));
    }
    // Events logged without field names get them from their publisher's template.
    let mut templates: HashMap<(String, u32, u8), Option<Vec<String>>> = HashMap::new();
    for r in out.iter_mut().filter(|r| r.named.is_empty() && !r.unnamed.is_empty()) {
        let fields =
            templates.entry((r.provider.clone(), r.id, r.version)).or_insert_with(|| session.event_fields(&r.provider, r.id, r.version));
        if let Some(f) = fields {
            r.name_by(f);
        }
    }
    out.sort_by_key(|r| (r.time, r.record_id));
    Ok(out)
}

/// The restarts and shutdowns of the last `days` days, newest first.
pub fn shutdowns(session: &Session, days: u32) -> Result<Vec<Shutdown>> {
    Ok(piece_together(&read(session, "System", SYSTEM_EVENTS, days)?))
}

/// The application crashes and hangs of the last `days` days, newest first.
pub fn app_crashes(session: &Session, days: u32) -> Result<Vec<AppCrash>> {
    Ok(crashes_from(&read(session, "Application", APPLICATION_EVENTS, days)?))
}

/// Explains each start of the computer by the events around it. `events` are in time order.
pub fn piece_together(events: &[Raw]) -> Vec<Shutdown> {
    let start_of = |r: &Raw| r.get("StartTime").and_then(time::parse_iso8601).unwrap_or(r.time);
    // Starts: Kernel-General 12, or EventLog 6005 where the log has no 12 at all.
    let mut starts: Vec<&Raw> = events.iter().filter(|r| r.is("Microsoft-Windows-Kernel-General", 12)).collect();
    if starts.is_empty() {
        starts = events.iter().filter(|r| r.is("EventLog", 6005)).collect();
    }
    let mut out = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let previous = if i > 0 { Some(starts[i - 1].time) } else { None };
        let next = starts.get(i + 1).map(|s| s.time).unwrap_or(u64::MAX);
        // Before this start: what was asked for, or a clean shutdown.
        let before: Vec<&Raw> = events.iter().filter(|r| r.time < start.time && previous.is_none_or(|p| r.time > p)).collect();
        // After it (logged once Windows is up again): how the previous session really ended.
        let after: Vec<&Raw> = events.iter().filter(|r| r.time >= start.time && r.time < next).collect();

        let mut s = Shutdown {
            ending: Ending::Unknown,
            time: None,
            time_text: None,
            process: None,
            user: None,
            reason: None,
            comment: None,
            bugcheck: None,
            bugcheck_name: None,
            power_button: false,
            event: None,
            started: start_of(start),
            start_event: start.reference(),
        };

        let bugcheck = after.iter().find(|r| r.is("Microsoft-Windows-WER-SystemErrorReporting", 1001));
        let kernel_power = after.iter().find(|r| r.is("Microsoft-Windows-Kernel-Power", 41));
        let unexpected = after.iter().find(|r| r.is("EventLog", 6008));
        let request = before.iter().rev().find(|r| r.is("User32", 1074));
        // What the power manager was asked to do: restart, or power off.
        let action =
            before.iter().rev().find(|r| r.is("Microsoft-Windows-Kernel-Power", 109)).and_then(|r| r.number("ShutdownActionType", false));
        let restart = action.and_then(|a| match a as i32 {
            PowerActionShutdownReset => Some(true),
            PowerActionShutdownOff | PowerActionShutdown => Some(false),
            _ => None,
        });
        let clean = before.iter().rev().find(|r| r.is("Microsoft-Windows-Kernel-General", 13) || r.is("EventLog", 6006));

        // The bug check code: in the crash report ("0x0000009f (0x3, …)"), or in decimal in
        // Kernel-Power 41.
        let code = bugcheck.and_then(|b| b.number("param1", false)).or_else(|| kernel_power.and_then(|r| r.number("BugcheckCode", false)));
        if bugcheck.is_some() || code.is_some_and(|c| c != 0) {
            s.ending = Ending::Crash;
            s.bugcheck = code.filter(|&c| c != 0);
            s.bugcheck_name = s.bugcheck.and_then(crate::names::bugcheck).map(|n| n.to_string());
            s.event = bugcheck.or(kernel_power).map(|r| r.reference());
        } else if kernel_power.is_some() || unexpected.is_some() {
            s.ending = Ending::Unexpected;
            // Newer Windows says when the button was held down; older only when it was pressed.
            s.power_button = kernel_power.is_some_and(|r| match r.get("LongPowerButtonPressDetected") {
                Some(held) => held.eq_ignore_ascii_case("true"),
                None => r.get("PowerButtonTimestamp").is_some_and(|t| t != "0"),
            });
            s.event = kernel_power.or(unexpected).map(|r| r.reference());
        } else if let Some(r) = request {
            // Without the power manager's event, a start soon after the request was a restart.
            let restart = restart.unwrap_or_else(|| start.time.saturating_sub(r.time) < 15 * 60 * 10_000_000);
            s.ending = if restart { Ending::Restart } else { Ending::Shutdown };
            s.time = Some(r.time);
            s.process = r.get("param1").map(str::to_string);
            s.reason = r.get("param3").map(str::to_string);
            s.comment = r.get("param6").map(str::to_string);
            s.user = r.get("param7").map(str::to_string);
            s.event = Some(r.reference());
        } else if let Some(r) = clean {
            s.ending = if restart == Some(true) { Ending::Restart } else { Ending::Shutdown };
            s.time = Some(r.time);
            s.event = Some(r.reference());
        } else if previous.is_none() {
            // The first start in the period, with nothing before it to explain it.
            continue;
        }
        if let Some(u) = unexpected {
            // "The previous system shutdown at 1:23:45 AM on 11/14/2026 was unexpected."
            let parts: Vec<String> = u.unnamed.iter().take(2).map(|p| p.replace('\u{200e}', "").trim().to_string()).collect();
            if parts.len() == 2 && !parts[0].is_empty() {
                s.time_text = Some(format!("{} {}", parts[1], parts[0]));
            }
        }
        // A reason someone gave afterwards for an unexpected shutdown.
        if let Some(r) = after.iter().find(|r| r.is("User32", 1076)) {
            s.reason = s.reason.or_else(|| r.get("param1").map(str::to_string));
            s.comment = s.comment.or_else(|| r.get("param6").or(r.get("param5")).map(str::to_string));
            s.user = s.user.or_else(|| r.get("param7").map(str::to_string));
        }
        out.push(s);
    }
    out.reverse();
    out
}

/// The crashes among Application log events in time order, newest first. A .NET unhandled
/// exception adds its exception to the Application Error event of the same crash.
pub fn crashes_from(events: &[Raw]) -> Vec<AppCrash> {
    let mut out: Vec<AppCrash> = Vec::new();
    let mut dotnet: Vec<(&Raw, String, Option<String>)> = Vec::new();
    for r in events {
        if r.is("Application Error", 1000) {
            out.push(AppCrash {
                time: r.time,
                kind: CrashKind::Crash,
                app: r.get("AppName").unwrap_or("?").to_string(),
                version: r.get("AppVersion").map(str::to_string),
                path: r.get("AppPath").map(str::to_string),
                module: r.get("ModuleName").map(str::to_string),
                exception: r.number("ExceptionCode", true),
                dotnet_exception: None,
                event: r.reference(),
            });
        } else if r.is("Application Hang", 1002) {
            out.push(AppCrash {
                time: r.time,
                kind: CrashKind::Hang,
                app: r.get("AppName").unwrap_or("?").to_string(),
                version: r.get("AppVersion").map(str::to_string),
                path: r.get("ExeFileName").map(str::to_string),
                module: None,
                exception: None,
                dotnet_exception: None,
                event: r.reference(),
            });
        } else if r.is(".NET Runtime", 1026) {
            // A classic event with one text, which the runtime writes in English:
            // "Application: x.exe\n…\nException Info: System.Foo\n…".
            let text = r.nth(0).unwrap_or_default();
            let line = |prefix: &str| text.lines().find_map(|l| l.trim().strip_prefix(prefix)).map(|v| v.trim().to_string());
            if let Some(app) = line("Application:") {
                let exception = line("Exception Info:").map(|e| e.split([':', ' ']).next().unwrap_or(&e).to_string());
                dotnet.push((r, app, exception));
            }
        }
    }
    let tolerance = 30 * 10_000_000;
    for (r, app, exception) in dotnet {
        let same =
            out.iter_mut().find(|c| c.kind == CrashKind::Crash && c.app.eq_ignore_ascii_case(&app) && c.time.abs_diff(r.time) <= tolerance);
        match same {
            Some(c) => c.dotnet_exception = exception,
            None => out.push(AppCrash {
                time: r.time,
                kind: CrashKind::UnhandledException,
                app,
                version: None,
                path: None,
                module: None,
                exception: None,
                dotnet_exception: exception,
                event: r.reference(),
            }),
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.time));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u64 = 60 * 10_000_000;

    fn raw(provider: &str, id: u32, minute: u64, named: &[(&str, &str)], unnamed: &[&str]) -> Raw {
        Raw {
            provider: provider.into(),
            id,
            time: 1_000_000 * MINUTE + minute * MINUTE,
            record_id: minute,
            version: 0,
            channel: "System".into(),
            named: named.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            unnamed: unnamed.iter().map(|v| v.to_string()).collect(),
        }
    }

    fn start(minute: u64) -> Raw {
        raw("Microsoft-Windows-Kernel-General", 12, minute, &[], &[])
    }

    #[test]
    fn a_requested_restart_is_explained_by_its_request() {
        let events = [
            start(0),
            raw(
                "User32",
                1074,
                100,
                &[
                    ("param1", "C:\\Windows\\System32\\winlogon.exe (PC)"),
                    ("param3", "Operating System: Upgrade (Planned)"),
                    ("param6", ""),
                    ("param7", "PC\\alice"),
                ],
                &[],
            ),
            raw("Microsoft-Windows-Kernel-Power", 109, 100, &[("ShutdownActionType", "5")], &[]),
            raw("Microsoft-Windows-Kernel-General", 13, 101, &[], &[]),
            start(102),
        ];
        let s = piece_together(&events);
        assert_eq!(s.len(), 1, "the first start has nothing before it to explain");
        assert_eq!(s[0].ending, Ending::Restart);
        assert_eq!(s[0].reason.as_deref(), Some("Operating System: Upgrade (Planned)"));
        assert_eq!(s[0].user.as_deref(), Some("PC\\alice"));
        assert_eq!(s[0].comment, None, "an empty comment is no comment");
        assert_eq!(s[0].event.as_ref().map(|e| e.record_id), Some(100));
        assert_eq!(s[0].start_event.record_id, 102);
    }

    #[test]
    fn the_power_managers_action_says_restart_or_shutdown() {
        let off = raw("Microsoft-Windows-Kernel-Power", 109, 11, &[("ShutdownActionType", "6")], &[]);
        let events = [start(0), raw("User32", 1074, 10, &[], &[]), off, start(12)];
        assert_eq!(piece_together(&events)[0].ending, Ending::Shutdown, "powered off, even if started again soon");
        // Without it: a start soon after the request means a restart.
        let events = [start(0), raw("User32", 1074, 10, &[], &[]), start(12)];
        assert_eq!(piece_together(&events)[0].ending, Ending::Restart);
        let events = [start(0), raw("User32", 1074, 10, &[], &[]), start(600)];
        assert_eq!(piece_together(&events)[0].ending, Ending::Shutdown);
        // A clean shutdown with no request: the action alone.
        let reset = raw("Microsoft-Windows-Kernel-Power", 109, 11, &[("ShutdownActionType", "5")], &[]);
        let events = [start(0), reset, raw("Microsoft-Windows-Kernel-General", 13, 11, &[], &[]), start(600)];
        assert_eq!(piece_together(&events)[0].ending, Ending::Restart);
    }

    #[test]
    fn crash_and_unexpected_shutdown_come_from_events_after_the_start() {
        let events = [
            start(0),
            start(50),
            raw(
                "Microsoft-Windows-Kernel-Power",
                41,
                51,
                &[("BugcheckCode", "0"), ("PowerButtonTimestamp", "133"), ("LongPowerButtonPressDetected", "true")],
                &[],
            ),
            raw("EventLog", 6008, 51, &[], &["\u{200e}1:23:45 AM", "\u{200e}11/14/2026"]),
            start(80),
            raw("Microsoft-Windows-Kernel-Power", 41, 81, &[("BugcheckCode", "159")], &[]),
            raw("Microsoft-Windows-WER-SystemErrorReporting", 1001, 82, &[("param1", "0x0000009f (0x3, 0x0)")], &[]),
        ];
        let s = piece_together(&events);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].ending, Ending::Crash, "newest first");
        assert_eq!(s[0].bugcheck, Some(0x9f));
        assert_eq!(s[0].bugcheck_name.as_deref(), Some("DRIVER_POWER_STATE_FAILURE"), "named by ntoskrnl.exe");
        assert_eq!(s[0].event.as_ref().map(|e| e.record_id), Some(82));
        assert_eq!(s[1].ending, Ending::Unexpected);
        assert!(s[1].power_button);
        assert_eq!(s[1].time_text.as_deref(), Some("11/14/2026 1:23:45 AM"));
    }

    #[test]
    fn a_start_with_nothing_before_it_is_unknown() {
        let s = piece_together(&[start(0), start(30)]);
        assert_eq!(s[0].ending, Ending::Unknown);
    }

    #[test]
    fn crashes_merge_the_dotnet_exception() {
        let mut crash = raw(
            "Application Error",
            1000,
            10,
            &[
                ("AppName", "Tool.exe"),
                ("AppVersion", "1.2.0.0"),
                ("ModuleName", "KERNELBASE.dll"),
                ("ExceptionCode", "e0434352"),
                ("AppPath", "C:\\Tool\\Tool.exe"),
            ],
            &[],
        );
        crash.channel = "Application".into();
        let dotnet = raw(
            ".NET Runtime",
            1026,
            10,
            &[],
            &[
                "Application: Tool.exe\nCoreCLR Version: 8.0\nDescription: The process was terminated due to an unhandled exception.\nException Info: System.NullReferenceException: Object reference not set",
            ],
        );
        let lone = raw(".NET Runtime", 1026, 40, &[], &["Application: Other.exe\nException Info: System.IO.IOException: Disk full"]);
        let hang = raw(
            "Application Hang",
            1002,
            50,
            &[("AppName", "Slow.exe"), ("AppVersion", "3.0"), ("ExeFileName", "C:\\Slow\\Slow.exe")],
            &[],
        );
        let c = crashes_from(&[crash, dotnet, lone, hang]);
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].kind, c[0].app.as_str(), c[0].path.as_deref()), (CrashKind::Hang, "Slow.exe", Some("C:\\Slow\\Slow.exe")));
        assert_eq!((c[1].kind, c[1].dotnet_exception.as_deref()), (CrashKind::UnhandledException, Some("System.IO.IOException")));
        assert_eq!(c[2].dotnet_exception.as_deref(), Some("System.NullReferenceException"));
        assert_eq!(c[2].exception, Some(0xe043_4352));
        assert_eq!(c[1].exception, None);
        assert_eq!(c[2].module.as_deref(), Some("KERNELBASE.dll"));
    }

    #[test]
    fn unnamed_data_is_named_by_the_template() {
        let mut r = raw("Application Hang", 1002, 0, &[], &["Slow.exe", "3.0"]);
        r.name_by(&["AppName".into(), "AppVersion".into(), "ProcessId".into()]);
        assert_eq!((r.get("AppName"), r.get("AppVersion"), r.get("ProcessId")), (Some("Slow.exe"), Some("3.0"), None));
        assert!(r.unnamed.is_empty());
    }

    #[test]
    fn event_xml_is_read() {
        let x = r#"<Event xmlns="http://schemas.microsoft.com/win/2004/08/events/event"><System><Provider Name="User32" /><EventID Qualifiers="32768">1074</EventID><TimeCreated SystemTime="2026-11-14T02:23:05.0000000Z" /><EventRecordID>231</EventRecordID><Channel>System</Channel></System><EventData><Data Name="param5">restart</Data></EventData></Event>"#;
        let r = Raw::parse(x).unwrap();
        assert!(r.is("user32", 1074));
        assert_eq!((r.record_id, r.channel.as_str(), r.get("param5")), (231, "System", Some("restart")));
    }
}
