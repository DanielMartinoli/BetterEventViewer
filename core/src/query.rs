//! Reading events: running a query, rendering each event's system properties into a compact
//! record, resolving display names through per-session caches, and formatting messages.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Foundation::{ERROR_NOT_SUPPORTED, ERROR_TIMEOUT};
use windows_sys::Win32::System::Diagnostics::TraceLogging::{WINEVENT_KEYWORD_AUDIT_FAILURE, WINEVENT_KEYWORD_AUDIT_SUCCESS};
use windows_sys::Win32::System::EventLog::*;

use crate::channels;
use crate::session::{NameKind, Session};
use crate::users;
use crate::wevt::*;

/// One event, rendered for the list. Strings that repeat across events are shared.
#[derive(Clone, Debug)]
pub struct EventRecord {
    pub record_id: u64,
    /// UTC FILETIME.
    pub time: u64,
    pub event_id: u16,
    pub qualifiers: Option<u16>,
    pub version: u8,
    pub level: u8,
    pub opcode: u8,
    pub task: u16,
    pub keywords: u64,
    pub pid: u32,
    pub tid: u32,
    pub provider: Arc<str>,
    pub channel: Arc<str>,
    pub computer: Arc<str>,
    pub user: Option<Arc<str>>,
    pub user_sid: Option<Arc<str>>,
    pub level_name: Arc<str>,
    pub task_name: Arc<str>,
    pub opcode_name: Arc<str>,
    pub keywords_name: Arc<str>,
    pub activity: Option<u128>,
    pub related: Option<u128>,
    pub message: Box<str>,
}

impl EventRecord {
    /// The level as Event Viewer groups it: 1 Critical, 2 Error, 3 Warning, 4 Information
    /// (also level 0), 5 Verbose. Audit events are Information.
    pub fn level_class(&self) -> u8 {
        match self.level {
            0 | 4 => 4,
            1..=5 => self.level,
            _ => 5,
        }
    }

    pub fn first_line(&self) -> &str {
        self.message.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("")
    }

    pub fn is_audit_failure(&self) -> bool {
        self.keywords & KEYWORD_AUDIT_FAILURE != 0
    }
}

/// What a query reads.
#[derive(Clone, Debug)]
pub enum Target {
    /// A channel, with an XPath filter ("*" for everything).
    Channel { name: String, xpath: String },
    /// A saved log file (.evtx, .etl), with an XPath filter.
    File { path: String, xpath: String },
    /// A structured query: `<QueryList>` XML.
    List(String),
}

impl Target {
    pub fn channel(name: &str) -> Target {
        Target::Channel { name: name.into(), xpath: "*".into() }
    }
    pub fn file(path: &str) -> Target {
        Target::File { path: path.into(), xpath: "*".into() }
    }
}

/// The standard Audit Success and Audit Failure keywords (winmeta.xml).
pub const KEYWORD_AUDIT_SUCCESS: u64 = WINEVENT_KEYWORD_AUDIT_SUCCESS as u64;
pub const KEYWORD_AUDIT_FAILURE: u64 = WINEVENT_KEYWORD_AUDIT_FAILURE as u64;

/// The name of a standard level, 0 to 5 (0, Log Always, is shown as Information), in the
/// language of Windows.
pub fn level_name(level: u8) -> String {
    match crate::names::level(level) {
        Some(n) => n.to_string(),
        None => {
            const KEYS: [&str; 6] =
                ["level.information", "level.critical", "level.error", "level.warning", "level.information", "level.verbose"];
            crate::text::t(KEYS[(level as usize).min(5)]).to_string()
        }
    }
}

/// The standard keywords Windows names (winmeta.xml: bits 48 to 55), by name: each one's mask
/// and name. The Filter dialog's Keywords.
pub fn standard_keywords() -> Vec<(u64, Arc<str>)> {
    let mut list: Vec<(u64, Arc<str>)> = (48..64).map(|bit| 1u64 << bit).filter_map(|m| crate::names::keyword(m).map(|n| (m, n))).collect();
    list.sort_by_key(|(_, n)| n.to_lowercase());
    list
}

fn keyword_names(k: u64) -> String {
    (48..64).map(|bit| 1u64 << bit).filter(|m| k & m != 0).filter_map(crate::names::keyword).collect::<Vec<_>>().join(", ")
}

// The system properties, in the order of the render context (EVT_SYSTEM_PROPERTY_ID).
const SYS_PROVIDER: usize = EvtSystemProviderName as usize;
const SYS_EVENT_ID: usize = EvtSystemEventID as usize;
const SYS_QUALIFIERS: usize = EvtSystemQualifiers as usize;
const SYS_LEVEL: usize = EvtSystemLevel as usize;
const SYS_TASK: usize = EvtSystemTask as usize;
const SYS_OPCODE: usize = EvtSystemOpcode as usize;
const SYS_KEYWORDS: usize = EvtSystemKeywords as usize;
const SYS_TIME: usize = EvtSystemTimeCreated as usize;
const SYS_RECORD: usize = EvtSystemEventRecordId as usize;
const SYS_ACTIVITY: usize = EvtSystemActivityID as usize;
const SYS_RELATED: usize = EvtSystemRelatedActivityID as usize;
const SYS_PID: usize = EvtSystemProcessID as usize;
const SYS_TID: usize = EvtSystemThreadID as usize;
const SYS_CHANNEL: usize = EvtSystemChannel as usize;
const SYS_COMPUTER: usize = EvtSystemComputer as usize;
const SYS_USER: usize = EvtSystemUserID as usize;
const SYS_VERSION: usize = EvtSystemVersion as usize;

/// Renders events. Keeps its render contexts, buffers and string table across events, so
/// use one per thread and feed it many events.
pub struct Renderer {
    session: Arc<Session>,
    log_file: Option<String>,
    sys_ctx: Handle,
    user_ctx: Handle,
    buf: Vec<u64>,
    msg: Vec<u16>,
    strings: HashMap<Vec<u16>, Arc<str>>,
    users: HashMap<Vec<u8>, (Arc<str>, Arc<str>)>,
    pub messages: bool,
}

unsafe impl Send for Renderer {}

impl Renderer {
    /// `log_file` is the saved log being read, if any (for archived display information).
    pub fn new(session: Arc<Session>, log_file: Option<&str>) -> Result<Renderer> {
        let sys_ctx = Handle::new(unsafe { EvtCreateRenderContext(0, std::ptr::null(), 1) })?;
        let user_ctx = Handle::new(unsafe { EvtCreateRenderContext(0, std::ptr::null(), 2) })?;
        Ok(Renderer {
            session,
            log_file: log_file.map(str::to_string),
            sys_ctx,
            user_ctx,
            buf: vec![0; 512],
            msg: vec![0; 4096],
            strings: HashMap::new(),
            users: HashMap::new(),
            messages: true,
        })
    }

    pub fn session(&self) -> &Arc<Session> {
        &self.session
    }

    fn intern_wide(&mut self, p: *const u16) -> Arc<str> {
        if p.is_null() {
            return self.intern_wide_slice(&[]);
        }
        let s = unsafe {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            std::slice::from_raw_parts(p, n)
        };
        self.intern_wide_slice(s)
    }

    fn intern_wide_slice(&mut self, s: &[u16]) -> Arc<str> {
        if let Some(a) = self.strings.get(s) {
            return a.clone();
        }
        let a: Arc<str> = String::from_utf16_lossy(s).into();
        self.strings.insert(s.to_vec(), a.clone());
        a
    }

    /// Renders `ctx` values of `event` into `self.buf`; returns the property count.
    fn render_values(&mut self, ctx: isize, event: isize) -> Result<usize> {
        loop {
            let (mut used, mut count) = (0u32, 0u32);
            let ok =
                unsafe { EvtRender(ctx, event, 0, (self.buf.len() * 8) as u32, self.buf.as_mut_ptr() as *mut _, &mut used, &mut count) };
            if ok != 0 {
                return Ok(count as usize);
            }
            let e = unsafe { GetLastError() };
            if e == ERROR_INSUFFICIENT_BUFFER {
                self.buf.resize((used as usize).div_ceil(8) + 1, 0);
                continue;
            }
            return Err(Error(e));
        }
    }

    fn values(&self, count: usize) -> &[Variant] {
        unsafe { std::slice::from_raw_parts(self.buf.as_ptr() as *const Variant, count) }
    }

    /// Renders one event handle (from EvtNext) into a record.
    pub fn render(&mut self, event: isize) -> Option<EventRecord> {
        let n = self.render_values(self.sys_ctx.raw(), event).ok()?;
        if n < 17 {
            return None;
        }
        let v: Vec<Variant> = self.values(n).to_vec();
        let num = |i: usize| v[i].u64().unwrap_or(0);
        let provider =
            self.intern_wide(if v[SYS_PROVIDER].base() == vt::STRING { v[SYS_PROVIDER].bits as *const u16 } else { std::ptr::null() });
        let channel =
            self.intern_wide(if v[SYS_CHANNEL].base() == vt::STRING { v[SYS_CHANNEL].bits as *const u16 } else { std::ptr::null() });
        let computer =
            self.intern_wide(if v[SYS_COMPUTER].base() == vt::STRING { v[SYS_COMPUTER].bits as *const u16 } else { std::ptr::null() });
        let (user, user_sid) = match v[SYS_USER].sid() {
            Some(sid) => {
                let entry = match self.users.get(&sid) {
                    Some(e) => e.clone(),
                    None => {
                        let e = (users::account_name(self.session.computer.as_deref(), &sid), Arc::from(users::sid_string(&sid)));
                        self.users.insert(sid, e.clone());
                        e
                    }
                };
                (Some(entry.0), Some(entry.1))
            }
            None => (None, None),
        };
        let level = num(SYS_LEVEL) as u8;
        let task = num(SYS_TASK) as u16;
        let opcode = num(SYS_OPCODE) as u8;
        let keywords = num(SYS_KEYWORDS);
        let event_id = num(SYS_EVENT_ID) as u16;

        let mut rec = EventRecord {
            record_id: num(SYS_RECORD),
            time: num(SYS_TIME),
            event_id,
            qualifiers: v[SYS_QUALIFIERS].u64().map(|q| q as u16),
            version: if n > SYS_VERSION { v[SYS_VERSION].u64().unwrap_or(0) as u8 } else { 0 },
            level,
            opcode,
            task,
            keywords,
            pid: num(SYS_PID) as u32,
            tid: num(SYS_TID) as u32,
            level_name: Arc::from(""),
            task_name: Arc::from(""),
            opcode_name: Arc::from(""),
            keywords_name: Arc::from(""),
            activity: v[SYS_ACTIVITY].guid(),
            related: v[SYS_RELATED].guid(),
            provider,
            channel,
            computer,
            user,
            user_sid,
            message: Box::from(""),
        };
        self.resolve_names(&mut rec, event);
        if self.messages {
            rec.message = self.message(event, &rec.provider, rec.event_id).into_boxed_str();
        }
        Some(rec)
    }

    fn resolve_names(&mut self, rec: &mut EventRecord, event: isize) {
        let session = self.session.clone();
        let p = rec.provider.clone();
        let (level, task, op, k) = (rec.level, rec.task, rec.opcode, rec.keywords);

        rec.level_name = match session.cached_name(&p, NameKind::Level, level as u64, 0) {
            Some(n) => n,
            None => {
                let s = if level <= 5 {
                    level_name(level)
                } else {
                    self.format_meta(event, &p, EvtFormatMessageLevel)
                        .unwrap_or_else(|| crate::text::tf("level.other", &[("n", &level.to_string())]))
                };
                session.store_name(&p, NameKind::Level, level as u64, 0, s)
            }
        };
        rec.task_name = match session.cached_name(&p, NameKind::Task, task as u64, 0) {
            Some(n) => n,
            None => {
                let s = if task == 0 {
                    crate::text::t("task.none").to_string()
                } else {
                    self.format_meta(event, &p, EvtFormatMessageTask).unwrap_or_else(|| format!("({task})"))
                };
                session.store_name(&p, NameKind::Task, task as u64, 0, s)
            }
        };
        rec.opcode_name = match session.cached_name(&p, NameKind::Opcode, op as u64, task as u64) {
            Some(n) => n,
            None => {
                let s = self
                    .format_meta(event, &p, EvtFormatMessageOpcode)
                    .unwrap_or_else(|| crate::names::opcode(op).map_or_else(|| format!("({op})"), |n| n.to_string()));
                session.store_name(&p, NameKind::Opcode, op as u64, task as u64, s)
            }
        };
        // The top byte holds channel bits, which have no keyword names.
        let kw = k & 0x00FF_FFFF_FFFF_FFFF;
        rec.keywords_name = match session.cached_name(&p, NameKind::Keywords, kw, 0) {
            Some(n) => n,
            None => {
                let s = if kw == 0 {
                    String::new()
                } else {
                    self.format_meta(event, &p, EvtFormatMessageKeyword).unwrap_or_else(|| keyword_names(kw))
                };
                session.store_name(&p, NameKind::Keywords, kw, 0, s)
            }
        };
    }

    /// EvtFormatMessage for one of the name kinds; None when the publisher has no name.
    fn format_meta(&mut self, event: isize, provider: &str, flags: u32) -> Option<String> {
        let meta = self.session.metadata(provider, self.log_file.as_deref())?;
        let s = self.format(meta.raw(), event, flags).ok()?;
        // Keyword names come back as a list of NUL-separated strings.
        let s = s.split('\0').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        (!s.is_empty()).then_some(s)
    }

    /// EvtFormatMessage into the reusable buffer. Messages whose inserts cannot all be
    /// resolved still come back, as Event Viewer shows them.
    fn format(&mut self, meta: isize, event: isize, flags: u32) -> std::result::Result<String, u32> {
        loop {
            let mut used = 0u32;
            let ok = unsafe {
                EvtFormatMessage(meta, event, 0, 0, std::ptr::null(), flags, self.msg.len() as u32, self.msg.as_mut_ptr(), &mut used)
            };
            let e = if ok != 0 { 0 } else { unsafe { GetLastError() } };
            if e == ERROR_INSUFFICIENT_BUFFER {
                self.msg.resize(used as usize + 1, 0);
                continue;
            }
            if e == 0
                || ((e == ERROR_EVT_UNRESOLVED_VALUE_INSERT
                    || e == ERROR_EVT_UNRESOLVED_PARAMETER_INSERT
                    || e == ERROR_EVT_MAX_INSERTS_REACHED)
                    && used > 0)
            {
                let n = (used as usize).min(self.msg.len());
                let mut s = String::from_utf16_lossy(&self.msg[..n]);
                while s.ends_with('\0') {
                    s.pop();
                }
                return Ok(s);
            }
            return Err(e);
        }
    }

    /// The event's message, or Event Viewer's "description cannot be found" text with the
    /// event's insertion strings when the publisher's message is unavailable.
    pub fn message(&mut self, event: isize, provider: &str, event_id: u16) -> String {
        if let Some(meta) = self.session.metadata(provider, self.log_file.as_deref()) {
            match self.format(meta.raw(), event, EvtFormatMessageEvent) {
                Ok(s) => return s.trim_end().to_string(),
                Err(e)
                    if e == ERROR_EVT_MESSAGE_NOT_FOUND
                        || e == ERROR_EVT_MESSAGE_ID_NOT_FOUND
                        || e == ERROR_EVT_MESSAGE_LOCALE_NOT_FOUND => {}
                Err(_) => {}
            }
        }
        let values = self.user_values(event);
        let mut s = crate::text::tf("message.notfound", &[("id", &event_id.to_string()), ("source", provider)]);
        if !values.is_empty() {
            s.push_str("\r\n\r\n");
            s.push_str(crate::text::t("message.included"));
            s.push_str("\r\n\r\n");
            s.push_str(&values.join("\r\n"));
        }
        s
    }

    /// The event's own data values (EventData / UserData), as text.
    pub fn user_values(&mut self, event: isize) -> Vec<String> {
        match self.render_values(self.user_ctx.raw(), event) {
            Ok(n) => self.values(n).iter().map(|v| v.display()).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// The XML of an event handle.
pub fn event_xml(event: isize) -> Result<String> {
    let mut buf: Vec<u16> = vec![0; 4096];
    loop {
        let (mut used, mut count) = (0u32, 0u32);
        let ok = unsafe { EvtRender(0, event, 1, (buf.len() * 2) as u32, buf.as_mut_ptr() as *mut _, &mut used, &mut count) };
        if ok != 0 {
            return Ok(from_wide(&buf[..(used as usize / 2).min(buf.len())]));
        }
        let e = unsafe { GetLastError() };
        if e == ERROR_INSUFFICIENT_BUFFER {
            buf.resize(used as usize / 2 + 1, 0);
            continue;
        }
        return Err(Error(e));
    }
}

/// An open query (result set).
pub struct ResultSet {
    pub handle: Handle,
    /// Oldest first although newest first was asked for: analytic and debug logs can only be
    /// read that way.
    pub forward_only: bool,
}

unsafe impl Send for ResultSet {}

/// Opens a query, newest first when `reverse` and the logs allow it (see `forward_only`).
pub fn open(session: &Session, target: &Target, reverse: bool) -> Result<ResultSet> {
    match open_in(session, target, reverse) {
        Err(e) if reverse && e.0 == ERROR_NOT_SUPPORTED => Ok(ResultSet { forward_only: true, ..open_in(session, target, false)? }),
        r => r,
    }
}

fn open_in(session: &Session, target: &Target, reverse: bool) -> Result<ResultSet> {
    let dir = if reverse { EvtQueryReverseDirection } else { 0 };
    let (path, query, flags) = match target {
        Target::Channel { name, xpath } => (Some(wz(name)), wz(xpath), EvtQueryChannelPath),
        Target::File { path, xpath } => (Some(wz(path)), wz(xpath), EvtQueryFilePath),
        // A query of several logs shows the ones that can be read when others cannot (Security
        // without administrator rights); one log's query reports why it cannot be read, which
        // tolerating errors would turn into an empty log.
        Target::List(xml) => {
            (None, wz(xml), EvtQueryTolerateQueryErrors | if xml.contains("file://") { EvtQueryFilePath } else { EvtQueryChannelPath })
        }
    };
    let h = unsafe { EvtQuery(session.raw(), path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()), query.as_ptr(), flags | dir) };
    Ok(ResultSet { handle: Handle::new(h)?, forward_only: false })
}

impl ResultSet {
    /// The next events (up to `max`); empty at the end.
    pub fn next(&self, max: usize, timeout_ms: u32) -> Result<Vec<Handle>> {
        let mut raw = vec![0isize; max];
        let mut got = 0u32;
        if unsafe { EvtNext(self.handle.raw(), max as u32, raw.as_mut_ptr(), timeout_ms, 0, &mut got) } == 0 {
            let e = Error::last();
            return if e.0 == ERROR_NO_MORE_ITEMS || e.0 == ERROR_TIMEOUT { Ok(Vec::new()) } else { Err(e) };
        }
        Ok(raw[..got as usize].iter().map(|&h| Handle(h)).collect())
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct LoadStats {
    pub events: u64,
    pub elapsed: Duration,
}

/// Runs a query and streams rendered records to `sink` in batches: a small first batch so
/// the list can show something at once, then larger ones. `sink` returns false to stop.
pub fn load(
    session: &Arc<Session>,
    target: &Target,
    reverse: bool,
    messages: bool,
    cancel: &AtomicBool,
    mut sink: impl FnMut(Vec<EventRecord>) -> bool,
) -> Result<LoadStats> {
    let start = Instant::now();
    let log_file = match target {
        Target::File { path, .. } => Some(path.as_str()),
        _ => None,
    };
    let mut r = Renderer::new(session.clone(), log_file)?;
    r.messages = messages;
    let rs = open(session, target, reverse)?;
    // A log read oldest first although newest first was asked for (analytic and debug logs,
    // .etl files): every event is read, then handed over newest first. Those logs are small (a
    // trace file of limited size). A query of several logs is not in time order either way (it
    // returns one log after another), so it is not held back.
    let hold = rs.forward_only && !matches!(target, Target::List(_));
    let mut held: Option<Vec<EventRecord>> = hold.then(Vec::new);
    let mut batch: Vec<EventRecord> = Vec::with_capacity(256);
    let mut target_len = 64usize;
    let mut last_flush = Instant::now();
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error(ERROR_CANCELLED));
        }
        let handles = rs.next(128, u32::MAX)?;
        if handles.is_empty() {
            break;
        }
        let into = held.as_mut().unwrap_or(&mut batch);
        for h in &handles {
            if let Some(rec) = r.render(h.raw()) {
                into.push(rec);
            }
        }
        drop(handles);
        if !batch.is_empty() && (batch.len() >= target_len || last_flush.elapsed() > Duration::from_millis(150)) {
            total += batch.len() as u64;
            if !sink(std::mem::take(&mut batch)) {
                return Ok(LoadStats { events: total, elapsed: start.elapsed() });
            }
            last_flush = Instant::now();
            target_len = (target_len * 4).min(4096);
        }
    }
    if let Some(mut held) = held {
        held.reverse();
        let mut rest = held.into_iter().peekable();
        while rest.peek().is_some() {
            let chunk: Vec<EventRecord> = rest.by_ref().take(target_len).collect();
            total += chunk.len() as u64;
            if !sink(chunk) {
                break;
            }
            target_len = (target_len * 4).min(4096);
        }
        return Ok(LoadStats { events: total, elapsed: start.elapsed() });
    }
    total += batch.len() as u64;
    if !batch.is_empty() {
        sink(batch);
    }
    Ok(LoadStats { events: total, elapsed: start.elapsed() })
}

/// Where a single event can be found again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Channel(String),
    File(String),
}

/// Opens one event by record ID. Record IDs in a log are consecutive, so the event is
/// found by seeking from the oldest record; a filtered query is the fallback.
pub fn fetch(session: &Session, origin: &Origin, record_id: u64) -> Result<Handle> {
    let (path, is_file) = match origin {
        Origin::Channel(c) => (c.as_str(), false),
        Origin::File(f) => (f.as_str(), true),
    };
    let target = if is_file { Target::file(path) } else { Target::channel(path) };
    if let Ok(info) = channels::log_info(session, path, is_file)
        && record_id >= info.oldest
        && info.oldest > 0
        && let Ok(rs) = open(session, &target, false)
    {
        let ok = unsafe { EvtSeek(rs.handle.raw(), (record_id - info.oldest) as i64, 0, 0, 1) } != 0;
        if ok
            && let Ok(mut v) = rs.next(1, 5000)
            && let Some(h) = v.pop()
            && record_of(h.raw()) == Some(record_id)
        {
            return Ok(h);
        }
    }
    let xpath = format!("*[System[EventRecordID={record_id}]]");
    let target = if is_file { Target::File { path: path.into(), xpath } } else { Target::Channel { name: path.into(), xpath } };
    let rs = open(session, &target, false)?;
    rs.next(1, 30_000)?.pop().ok_or(Error(ERROR_NO_MORE_ITEMS))
}

fn record_of(event: isize) -> Option<u64> {
    let ctx = Handle::new(unsafe { EvtCreateRenderContext(0, std::ptr::null(), 1) }).ok()?;
    let mut buf = vec![0u64; 512];
    let (mut used, mut count) = (0u32, 0u32);
    let ok = unsafe { EvtRender(ctx.raw(), event, 0, (buf.len() * 8) as u32, buf.as_mut_ptr() as *mut _, &mut used, &mut count) };
    if ok == 0 || count <= SYS_RECORD as u32 {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const Variant, count as usize) };
    v[SYS_RECORD].u64()
}

/// A formatted message for the event `record_id` of `channel`.
pub struct MessageUpdate {
    pub channel: Arc<str>,
    pub record_id: u64,
    pub message: Box<str>,
}

/// Formats the messages of every event a query returns, on `workers` threads. Each thread
/// runs the query itself and formats every `workers`-th event (newest first when `reverse`),
/// with its own publisher metadata, which is what lets the work scale.
pub fn fill_messages(
    session: &Arc<Session>,
    target: &Target,
    reverse: bool,
    workers: usize,
    cancel: &Arc<AtomicBool>,
    sink: impl Fn(Vec<MessageUpdate>) + Send + Sync + 'static,
) -> Result<()> {
    let workers = workers.max(1);
    let sink = Arc::new(sink);
    let log_file = match target {
        Target::File { path, .. } => Some(path.clone()),
        _ => None,
    };
    let threads: Vec<_> = (0..workers)
        .map(|k| {
            let (session, target, cancel, sink, log_file) =
                (session.fork(), target.clone(), cancel.clone(), sink.clone(), log_file.clone());
            std::thread::Builder::new()
                .name(format!("Messages {k}"))
                .spawn(move || -> Result<()> {
                    let mut r = Renderer::new(session.clone(), log_file.as_deref())?;
                    let rs = open(&session, &target, reverse)?;
                    let mut i = 0usize;
                    let mut out = Vec::with_capacity(64);
                    let mut flush_at = 16usize;
                    loop {
                        if cancel.load(Ordering::Relaxed) {
                            return Ok(());
                        }
                        let hs = rs.next(128, u32::MAX)?;
                        if hs.is_empty() {
                            break;
                        }
                        for h in &hs {
                            if i % workers == k {
                                r.messages = true;
                                if let Some(rec) = r.render(h.raw()) {
                                    out.push(MessageUpdate { channel: rec.channel, record_id: rec.record_id, message: rec.message });
                                }
                            }
                            i += 1;
                        }
                        if out.len() >= flush_at {
                            sink(std::mem::take(&mut out));
                            flush_at = (flush_at * 2).min(1024);
                        }
                    }
                    if !out.is_empty() {
                        sink(out);
                    }
                    Ok(())
                })
                .expect("cannot start message thread")
        })
        .collect();
    let mut result = Ok(());
    for t in threads {
        if let Ok(Err(e)) = t.join() {
            result = Err(e);
        }
    }
    result
}

/// Formats the message of one event (for the selected event, ahead of the background pass).
pub fn message_of(session: &Arc<Session>, origin: &Origin, record_id: u64) -> Result<(EventRecord, String)> {
    let h = fetch(session, origin, record_id)?;
    let log_file = match origin {
        Origin::File(f) => Some(f.as_str()),
        _ => None,
    };
    let mut r = Renderer::new(session.clone(), log_file)?;
    let rec = r.render(h.raw()).ok_or(Error(ERROR_NO_MORE_ITEMS))?;
    let xml = event_xml(h.raw())?;
    Ok((rec, xml))
}
