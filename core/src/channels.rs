//! Channels (logs): enumeration, configuration, log file information, clearing and export.

use windows_sys::Win32::System::EventLog::{
    EvtArchiveExportedLog, EvtClearLog, EvtExportLog, EvtGetChannelConfigProperty, EvtGetLogInfo, EvtNextChannelPath, EvtNextPublisherId,
    EvtOpenChannelConfig, EvtOpenChannelEnum, EvtOpenLog, EvtOpenPublisherEnum, EvtSaveChannelConfig, EvtSetChannelConfigProperty,
};

use crate::session::Session;
use crate::wevt::{ERROR_NO_MORE_ITEMS, Error, Handle, Result, Variant, property, string_call, vt, wz};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ChannelType {
    #[default]
    Admin,
    Operational,
    Analytic,
    Debug,
}

impl ChannelType {
    pub fn name(self) -> &'static str {
        match self {
            ChannelType::Admin => crate::text::t("logtype.admin"),
            ChannelType::Operational => crate::text::t("logtype.operational"),
            ChannelType::Analytic => crate::text::t("logtype.analytic"),
            ChannelType::Debug => crate::text::t("logtype.debug"),
        }
    }
    pub fn is_trace(self) -> bool {
        matches!(self, ChannelType::Analytic | ChannelType::Debug)
    }
}

/// Every channel name on the session's computer, sorted case-insensitively.
pub fn list(session: &Session) -> Result<Vec<String>> {
    let e = Handle::new(unsafe { EvtOpenChannelEnum(session.raw(), 0) })?;
    let mut out = Vec::new();
    loop {
        match string_call(|n, b, u| unsafe { EvtNextChannelPath(e.raw(), n, b, u) }) {
            Ok(s) => out.push(s),
            Err(Error(ERROR_NO_MORE_ITEMS)) => break,
            Err(err) => return Err(err),
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    Ok(out)
}

/// Every registered publisher (event source) name.
pub fn publishers(session: &Session) -> Result<Vec<String>> {
    let e = Handle::new(unsafe { EvtOpenPublisherEnum(session.raw(), 0) })?;
    let mut out = Vec::new();
    loop {
        match string_call(|n, b, u| unsafe { EvtNextPublisherId(e.raw(), n, b, u) }) {
            Ok(s) => out.push(s),
            Err(Error(ERROR_NO_MORE_ITEMS)) => break,
            Err(err) => return Err(err),
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    Ok(out)
}

#[derive(Clone, Debug, Default)]
pub struct ChannelConfig {
    pub enabled: bool,
    pub kind: ChannelType,
    pub classic: bool,
    pub owning_publisher: String,
    pub log_path: String,
    pub max_size: u64,
    /// Retention on: do not overwrite events when full.
    pub retention: bool,
    /// With retention on: archive the log when it is full.
    pub auto_backup: bool,
}

impl ChannelConfig {
    /// The three choices Event Viewer offers for a full log.
    pub fn full_policy(&self) -> FullPolicy {
        match (self.retention, self.auto_backup) {
            (false, _) => FullPolicy::Overwrite,
            (true, true) => FullPolicy::Archive,
            (true, false) => FullPolicy::DoNotOverwrite,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FullPolicy {
    Overwrite,
    Archive,
    DoNotOverwrite,
}

use windows_sys::Win32::System::EventLog::{
    EvtChannelConfigClassicEventlog as CFG_CLASSIC, EvtChannelConfigEnabled as CFG_ENABLED,
    EvtChannelConfigOwningPublisher as CFG_OWNING_PUBLISHER, EvtChannelConfigType as CFG_TYPE,
    EvtChannelLoggingConfigAutoBackup as CFG_AUTOBACKUP, EvtChannelLoggingConfigLogFilePath as CFG_LOG_PATH,
    EvtChannelLoggingConfigMaxSize as CFG_MAX_SIZE, EvtChannelLoggingConfigRetention as CFG_RETENTION, EvtChannelTypeAnalytic,
    EvtChannelTypeDebug, EvtChannelTypeOperational,
};

/// A channel's type, from its EvtChannelConfigType value.
fn channel_type(v: Option<Variant>) -> ChannelType {
    match v.and_then(|v| v.u64()).map(|t| t as i32) {
        Some(EvtChannelTypeOperational) => ChannelType::Operational,
        Some(EvtChannelTypeAnalytic) => ChannelType::Analytic,
        Some(EvtChannelTypeDebug) => ChannelType::Debug,
        _ => ChannelType::Admin,
    }
}

fn cfg_prop(h: &Handle, id: i32) -> Option<Variant> {
    property(|n, b, u| unsafe { EvtGetChannelConfigProperty(h.raw(), id, 0, n, b as *mut _, u) }).ok().map(|b| b.get())
}

fn cfg_string(h: &Handle, id: i32) -> String {
    property(|n, b, u| unsafe { EvtGetChannelConfigProperty(h.raw(), id, 0, n, b as *mut _, u) })
        .ok()
        .and_then(|b| b.get().string())
        .unwrap_or_default()
}

pub fn config(session: &Session, channel: &str) -> Result<ChannelConfig> {
    let name = wz(channel);
    let h = Handle::new(unsafe { EvtOpenChannelConfig(session.raw(), name.as_ptr(), 0) })?;
    let flag = |id| cfg_prop(&h, id).and_then(|v| v.u64()).unwrap_or(0) != 0;
    Ok(ChannelConfig {
        enabled: flag(CFG_ENABLED),
        kind: channel_type(cfg_prop(&h, CFG_TYPE)),
        classic: flag(CFG_CLASSIC),
        owning_publisher: cfg_string(&h, CFG_OWNING_PUBLISHER),
        log_path: expand_env(&cfg_string(&h, CFG_LOG_PATH)),
        max_size: cfg_prop(&h, CFG_MAX_SIZE).and_then(|v| v.u64()).unwrap_or(0),
        retention: flag(CFG_RETENTION),
        auto_backup: flag(CFG_AUTOBACKUP),
    })
}

/// Only the channel type and enabled state: what the log tree needs for every channel.
pub fn kind_and_enabled(session: &Session, channel: &str) -> Option<(ChannelType, bool)> {
    let name = wz(channel);
    let h = Handle::new(unsafe { EvtOpenChannelConfig(session.raw(), name.as_ptr(), 0) }).ok()?;
    let kind = channel_type(cfg_prop(&h, CFG_TYPE));
    let enabled = cfg_prop(&h, CFG_ENABLED).and_then(|v| v.u64()).unwrap_or(0) != 0;
    Some((kind, enabled))
}

/// Changes a channel's settings (needs administrator rights). `max_size` is in bytes.
pub fn set_config(session: &Session, channel: &str, enabled: bool, max_size: u64, policy: FullPolicy) -> Result<()> {
    let name = wz(channel);
    let h = Handle::new(unsafe { EvtOpenChannelConfig(session.raw(), name.as_ptr(), 0) })?;
    let current = config(session, channel)?;
    let set = |id: i32, v: Variant| -> Result<()> {
        if unsafe { EvtSetChannelConfigProperty(h.raw(), id, 0, &v as *const Variant as *const _) } == 0 {
            Err(Error::last())
        } else {
            Ok(())
        }
    };
    let boolean = |b: bool| Variant { bits: b as u64, count: 0, ty: vt::BOOLEAN };
    let (retention, backup) = match policy {
        FullPolicy::Overwrite => (false, false),
        FullPolicy::Archive => (true, true),
        FullPolicy::DoNotOverwrite => (true, false),
    };
    // Trace (analytic/debug) channels refuse size and retention changes while enabled.
    if current.kind.is_trace() && current.enabled && !enabled {
        set(CFG_ENABLED, boolean(false))?;
        save(&h)?;
    }
    if max_size != current.max_size {
        set(CFG_MAX_SIZE, Variant { bits: max_size, count: 0, ty: vt::UINT64 })?;
    }
    if retention != current.retention {
        set(CFG_RETENTION, boolean(retention))?;
    }
    if backup != current.auto_backup {
        set(CFG_AUTOBACKUP, boolean(backup))?;
    }
    if enabled != current.enabled {
        set(CFG_ENABLED, boolean(enabled))?;
    }
    save(&h)
}

fn save(h: &Handle) -> Result<()> {
    if unsafe { EvtSaveChannelConfig(h.raw(), 0) } == 0 { Err(Error::last()) } else { Ok(()) }
}

#[derive(Clone, Debug, Default)]
pub struct LogInfo {
    pub created: u64,
    pub accessed: u64,
    pub written: u64,
    pub file_size: u64,
    pub records: u64,
    pub oldest: u64,
    pub full: bool,
}

/// Size, times and record count of a channel's log or of a saved log file.
pub fn log_info(session: &Session, path: &str, is_file: bool) -> Result<LogInfo> {
    let p = wz(path);
    let h = Handle::new(unsafe { EvtOpenLog(session.raw(), p.as_ptr(), if is_file { 2 } else { 1 }) })?;
    let get = |id: i32| -> u64 {
        property(|n, b, u| unsafe { EvtGetLogInfo(h.raw(), id, n, b as *mut _, u) }).ok().and_then(|b| b.get().u64()).unwrap_or(0)
    };
    Ok(LogInfo {
        created: get(0),
        accessed: get(1),
        written: get(2),
        file_size: get(3),
        records: get(5),
        oldest: get(6),
        full: get(7) != 0,
    })
}

/// Clears a channel, saving its events to `backup` first when given.
pub fn clear(session: &Session, channel: &str, backup: Option<&str>) -> Result<()> {
    let c = wz(channel);
    let b = backup.map(wz);
    let ok = unsafe { EvtClearLog(session.raw(), c.as_ptr(), b.as_ref().map_or(std::ptr::null(), |b| b.as_ptr()), 0) };
    if ok == 0 { Err(Error::last()) } else { Ok(()) }
}

/// What `export` reads from.
pub enum ExportSource<'a> {
    Channel(&'a str),
    File(&'a str),
    /// A structured query (QueryList XML).
    QueryList,
}

/// Saves events to an .evtx file. `query` is an XPath for a channel or file, or a QueryList.
/// Display information is archived with the file afterwards, so it can be read on other
/// computers.
pub fn export(session: &Session, source: ExportSource, query: &str, target: &str) -> Result<()> {
    let (path, flags) = match source {
        ExportSource::Channel(c) => (Some(wz(c)), 1u32),
        ExportSource::File(f) => (Some(wz(f)), 2u32),
        ExportSource::QueryList => (None, 1u32),
    };
    let q = wz(query);
    let t = wz(target);
    let _ = std::fs::remove_file(target);
    let ok = unsafe {
        EvtExportLog(
            session.raw(),
            path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            q.as_ptr(),
            t.as_ptr(),
            flags | windows_sys::Win32::System::EventLog::EvtExportLogTolerateQueryErrors,
        )
    };
    if ok == 0 {
        return Err(Error::last());
    }
    // Locale metadata (LocaleMetaData\*.MTA next to the file). Failure is not fatal.
    unsafe { EvtArchiveExportedLog(session.raw(), t.as_ptr(), 0, 0) };
    Ok(())
}

fn expand_env(s: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    if !s.contains('%') {
        return s.to_string();
    }
    let src = wz(s);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize > buf.len() {
        return s.to_string();
    }
    crate::wevt::from_wide(&buf)
}

/// Splits a channel name into the folder path Event Viewer shows under "Applications and
/// Services Logs": "Microsoft-Windows-Kernel-Power/Thermal-Operational" becomes
/// ["Microsoft", "Windows", "Kernel-Power", "Thermal-Operational"].
pub fn tree_path(channel: &str) -> Vec<String> {
    // Some publishers name channels with a dash instead of a slash
    // ("Microsoft-Windows-Hyper-V-VmSwitch-Operational"); file those the same way.
    const SUFFIXES: [&str; 6] = ["-Operational", "-Admin", "-Analytic", "-Debug", "-Diagnostic", "-Trace"];
    if !channel.contains('/')
        && channel.matches('-').count() >= 3
        && let Some(s) = SUFFIXES.iter().find(|s| channel.len() > s.len() && channel[channel.len() - s.len()..].eq_ignore_ascii_case(s))
    {
        let publisher = &channel[..channel.len() - s.len()];
        let mut parts: Vec<String> = publisher.splitn(3, '-').map(str::to_string).collect();
        parts.push(s[1..].to_string());
        return parts;
    }
    match channel.split_once('/') {
        Some((publisher, leaf)) => {
            let mut parts: Vec<String> = publisher.splitn(3, '-').map(str::to_string).collect();
            parts.push(leaf.to_string());
            parts
        }
        None => vec![display_name(channel)],
    }
}

/// The names Event Viewer shows for the classic logs whose channel names differ.
pub fn display_name(channel: &str) -> String {
    match channel {
        "ForwardedEvents" => crate::text::t("channel.forwarded").into(),
        "HardwareEvents" => crate::text::t("channel.hardware").into(),
        _ => channel.to_string(),
    }
}

/// The logs shown under "Windows Logs".
pub const WINDOWS_LOGS: [&str; 5] = ["Application", "Security", "Setup", "System", "ForwardedEvents"];
