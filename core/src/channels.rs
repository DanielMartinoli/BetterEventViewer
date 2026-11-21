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

/// What the log tree needs to know about every channel.
#[derive(Clone, Debug, Default)]
pub struct TreeInfo {
    pub kind: ChannelType,
    pub enabled: bool,
    pub classic: bool,
    pub owning_publisher: String,
}

pub fn tree_info(session: &Session, channel: &str) -> Option<TreeInfo> {
    let name = wz(channel);
    let h = Handle::new(unsafe { EvtOpenChannelConfig(session.raw(), name.as_ptr(), 0) }).ok()?;
    let flag = |id| cfg_prop(&h, id).and_then(|v| v.u64()).unwrap_or(0) != 0;
    Some(TreeInfo {
        kind: channel_type(cfg_prop(&h, CFG_TYPE)),
        enabled: flag(CFG_ENABLED),
        classic: flag(CFG_CLASSIC),
        owning_publisher: cfg_string(&h, CFG_OWNING_PUBLISHER),
    })
}

/// What a publisher's metadata says about its logs: what Event Viewer files them by.
#[derive(Clone, Debug, Default)]
pub struct PublisherLogs {
    /// The publisher's localized name, else its name.
    pub display: String,
    /// The logs it declares (not the ones it imports from other publishers): each one's path
    /// and its localized name, else its path.
    pub declared: Vec<(String, String)>,
}

/// Reads a publisher's localized name and the logs it declares. None when its metadata cannot
/// be read, or has no GUID (Event Viewer files no logs under such a publisher).
pub fn publisher_logs(session: &Session, publisher: &str) -> Option<PublisherLogs> {
    use windows_sys::Win32::System::EventLog::{
        EvtFormatMessage, EvtFormatMessageId, EvtGetObjectArrayProperty, EvtGetObjectArraySize, EvtGetPublisherMetadataProperty,
        EvtPublisherMetadataChannelReferenceFlags, EvtPublisherMetadataChannelReferenceMessageID, EvtPublisherMetadataChannelReferencePath,
        EvtPublisherMetadataChannelReferences, EvtPublisherMetadataPublisherGuid, EvtPublisherMetadataPublisherMessageID,
    };
    let meta = session.metadata(publisher, None)?;
    let get = |id| property(|n, b, u| unsafe { EvtGetPublisherMetadataProperty(meta.raw(), id, 0, n, b as *mut _, u) }).ok();
    get(EvtPublisherMetadataPublisherGuid).and_then(|b| b.get().guid()).filter(|g| *g != 0)?;
    // A message ID of 0 or -1 is none.
    let message = |id: Option<u64>| -> Option<String> {
        let id = id.filter(|&i| i != 0 && i != 0xFFFF_FFFF)? as u32;
        string_call(|n, b, u| unsafe { EvtFormatMessage(meta.raw(), 0, id, 0, std::ptr::null(), EvtFormatMessageId, n, b, u) })
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let display = message(get(EvtPublisherMetadataPublisherMessageID).and_then(|b| b.get().u64())).unwrap_or_else(|| publisher.to_string());
    let mut declared = Vec::new();
    if let Some(refs) = get(EvtPublisherMetadataChannelReferences)
        && refs.get().base() == vt::EVT_HANDLE
    {
        let array = refs.get().bits as isize;
        let mut n = 0u32;
        if unsafe { EvtGetObjectArraySize(array, &mut n) } != 0 {
            for i in 0..n {
                let prop = |id| property(|s, b, u| unsafe { EvtGetObjectArrayProperty(array, id as u32, i, 0, s, b as *mut _, u) }).ok();
                let Some(path) = prop(EvtPublisherMetadataChannelReferencePath).and_then(|b| b.get().string()).filter(|p| !p.is_empty())
                else {
                    continue;
                };
                // Flag 1: imported, declared by another publisher.
                if prop(EvtPublisherMetadataChannelReferenceFlags).and_then(|b| b.get().u64()).unwrap_or(0) & 1 != 0 {
                    continue;
                }
                let name = message(prop(EvtPublisherMetadataChannelReferenceMessageID).and_then(|b| b.get().u64()))
                    .unwrap_or_else(|| path.clone());
                declared.push((path, name));
            }
        }
    }
    Some(PublisherLogs { display, declared })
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

/// How Event Viewer files a log under "Applications and Services Logs".
#[derive(Clone, Copy, Debug)]
pub enum Filing<'a> {
    /// A classic log: at the top, by its name.
    Classic,
    /// A log its publisher declares: under the publisher, by the log's name as declared.
    Declared { publisher: &'a str, display: &'a str, name: &'a str },
    /// A log no publisher declares: under its owning publisher (or its own name), by its path.
    Undeclared { owner: &'a str },
}

/// The folders and name a log is shown under in "Applications and Services Logs", the way
/// Event Viewer files them: under the publisher that declares it, split at the first two
/// dashes ("Microsoft-Windows-Kernel-Power/Thermal-Operational", declared by
/// Microsoft-Windows-Kernel-Power, is Microsoft > Windows > Kernel-Power >
/// Thermal-Operational).
pub fn tree_path(channel: &str, filing: Filing) -> Vec<String> {
    let mut path: Vec<String> = match filing {
        Filing::Classic => return vec![display_name(channel)],
        Filing::Declared { publisher, display, name } => {
            let mut p = publisher_parts(display).or_else(|| publisher_parts(publisher)).map_or_else(|| vec![display], |p| p.to_vec());
            let mut leaf = name;
            for prefix in [display, publisher] {
                if let Some(rest) = strip_prefix_ignore_case(name, prefix) {
                    let rest = rest.strip_prefix('/').unwrap_or(rest);
                    let rest = rest.strip_prefix('-').unwrap_or(rest);
                    if !rest.is_empty() {
                        leaf = rest;
                    }
                    break;
                }
            }
            p.push(leaf);
            p.into_iter().map(str::to_string).collect()
        }
        Filing::Undeclared { owner } => {
            let owner = if owner.is_empty() { channel } else { owner };
            publisher_parts(owner).map_or_else(|| vec![channel.to_string()], |p| p.map(str::to_string).to_vec())
        }
    };
    if !matches!(filing, Filing::Declared { .. }) {
        path.push(channel.to_string());
    }
    path
}

#[link(name = "wevtapi", kind = "raw-dylib")]
unsafe extern "system" {
    /// Not documented, but exported by wevtapi.dll and what Event Viewer names classic logs
    /// with (their DisplayNameFile and DisplayNameID registry values).
    fn EvtIntGetClassicLogDisplayName(
        session: isize,
        log: *const u16,
        locale: u32,
        flags: u32,
        size: u32,
        buffer: *mut u16,
        used: *mut u32,
    ) -> i32;
}

/// A classic log's display name ("Microsoft Office Alerts" for OAlerts); None when it has
/// none, or the call is not there.
pub fn classic_display_name(session: &Session, log: &str) -> Option<String> {
    let l = wz(log);
    string_call(|n, b, u| unsafe { EvtIntGetClassicLogDisplayName(session.raw(), l.as_ptr(), 0, 0, n, b, u) })
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Where each channel goes in the tree ([`tree_path`]), from its settings and its owning
/// publisher's metadata. A name that would repeat in its folder gets the log's path after it,
/// as in Event Viewer.
///
/// The metadata is most of the work (opening a publisher loads its resource file, and there
/// are hundreds): each publisher is read once, on a few threads. Their metadata stays open in
/// the session, where reading a log finds it for the names of its events' tasks and opcodes.
pub fn tree_paths(session: &Session, channels: &[(String, TreeInfo)]) -> Vec<Vec<String>> {
    // (Sorted so that names differing in case are one publisher: the first spelling is read.)
    let mut owners: Vec<&str> =
        channels.iter().filter(|(_, i)| !i.classic && !i.owning_publisher.is_empty()).map(|(_, i)| i.owning_publisher.as_str()).collect();
    owners.sort_by_key(|o| o.to_lowercase());
    owners.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    let read = crate::par::map(&owners, |o| publisher_logs(session, o));
    let publishers: std::collections::HashMap<String, Option<PublisherLogs>> = owners.iter().map(|o| o.to_lowercase()).zip(read).collect();
    let mut seen = std::collections::HashSet::new();
    channels
        .iter()
        .map(|(name, info)| {
            let mut path = filed_path(session, &publishers, name, info);
            if !seen.insert(path.join("\\").to_lowercase())
                && let Some(leaf) = path.last_mut()
            {
                *leaf = format!("{leaf} ({name})");
            }
            path
        })
        .collect()
}

fn filed_path(
    session: &Session,
    publishers: &std::collections::HashMap<String, Option<PublisherLogs>>,
    name: &str,
    info: &TreeInfo,
) -> Vec<String> {
    if info.classic {
        return classic_display_name(session, name).map_or_else(|| tree_path(name, Filing::Classic), |d| vec![d]);
    }
    let owner = info.owning_publisher.as_str();
    let logs = if owner.is_empty() { None } else { publishers.get(&owner.to_lowercase()).and_then(Option::as_ref) };
    match logs.and_then(|l| l.declared.iter().find(|(p, _)| p.eq_ignore_ascii_case(name)).map(|(_, n)| (l, n))) {
        Some((l, n)) => tree_path(name, Filing::Declared { publisher: owner, display: &l.display, name: n }),
        None => tree_path(name, Filing::Undeclared { owner }),
    }
}

/// A publisher name as Company, Product and Component, split at its first two dashes; None
/// without two dashes that each follow something ("Microsoft-IE", "OpenSSH").
fn publisher_parts(name: &str) -> Option<[&str; 3]> {
    let (company, rest) = name.split_once('-').filter(|(c, _)| !c.is_empty())?;
    let (product, component) = rest.split_once('-').filter(|(p, _)| !p.is_empty())?;
    Some([company, product, component])
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return None;
    }
    s.get(..prefix.len()).filter(|h| h.eq_ignore_ascii_case(prefix)).map(|_| &s[prefix.len()..])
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
