//! Event subscriptions (event forwarding), over the Windows Event Collector API (wecapi):
//! listing, reading, creating, changing, enabling, retrying and deleting subscriptions, and
//! their runtime status. Subscriptions are always this computer's (the collector is the
//! computer the app runs on), and the API needs administrator rights and the Windows Event
//! Collector service (`service_state`).

use std::ptr;

use windows_sys::Win32::System::EventCollector::*;

use crate::wevt::{ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, Error, Result, from_wide, wz};

/// The resource URI of event log subscriptions.
pub const EVENT_LOG_URI: &str = "http://schemas.microsoft.com/wbem/wsman/1/windows/EventLog";
/// The log forwarded events go to unless another is chosen.
pub const DEFAULT_LOG: &str = "ForwardedEvents";
/// Who may send events to a source-initiated subscription unless others are chosen: the
/// domain's computers (and Network Service).
pub const DEFAULT_SOURCE_SDDL: &str = "O:NSG:BAD:P(A;;GA;;;DC)(A;;GA;;;NS)S:";

/// Who starts the subscription.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    /// The collector connects to the computers listed.
    #[default]
    CollectorInitiated,
    /// The computers (set up by Group Policy) connect to the collector.
    SourceInitiated,
}

/// Event delivery optimization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Delivery {
    #[default]
    Normal,
    MinimizeBandwidth,
    MinimizeLatency,
    /// Set with wecutil; kept as it is.
    Custom,
}

/// A computer a collector-initiated subscription collects from.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Source {
    pub address: String,
    pub enabled: bool,
}

/// A subscription's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub kind: Kind,
    /// The log the events are written to.
    pub log: String,
    /// The events, as a QueryList.
    pub query: String,
    pub delivery: Delivery,
    /// Also forward the events already in the source logs.
    pub read_existing: bool,
    /// HTTP or HTTPS.
    pub https: bool,
    pub port: Option<u32>,
    /// Collector-initiated: the account to connect with; None for the collector's computer
    /// account.
    pub user: Option<String>,
    /// Collector-initiated: the computers.
    pub sources: Vec<Source>,
    /// Source-initiated: who may send events, as a security descriptor (SDDL).
    pub allowed_sources: String,
}

impl Default for Subscription {
    fn default() -> Self {
        Subscription {
            name: String::new(),
            description: String::new(),
            enabled: true,
            kind: Kind::CollectorInitiated,
            log: DEFAULT_LOG.into(),
            query: String::new(),
            delivery: Delivery::Normal,
            read_existing: false,
            https: false,
            port: None,
            user: None,
            sources: Vec::new(),
            allowed_sources: DEFAULT_SOURCE_SDDL.into(),
        }
    }
}

/// How a subscription, or one of its sources, is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    Active,
    Disabled,
    Inactive,
    Trying,
    Unknown,
}

/// The runtime status of one source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceStatus {
    pub name: String,
    pub active: Active,
    pub last_error: u32,
    pub message: Option<String>,
    /// FILETIMEs.
    pub last_error_time: Option<u64>,
    pub next_retry: Option<u64>,
    pub last_heartbeat: Option<u64>,
}

/// The runtime status of a subscription.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub active: Active,
    pub last_error: u32,
    pub message: Option<String>,
    pub sources: Vec<SourceStatus>,
}

/// The Windows Event Collector service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    /// Installed, not running (it is set up with `wecutil qc`).
    Stopped,
    NotInstalled,
    /// Its state could not be read.
    Unknown,
}

/// A wecapi handle, closed when dropped.
struct EcHandle(isize);

impl Drop for EcHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { EcClose(self.0) };
        }
    }
}

fn ok(b: i32) -> Result<()> {
    if b != 0 { Ok(()) } else { Err(Error::last()) }
}

/// An EC_VARIANT in a buffer aligned for it.
struct Value(Vec<u64>);

impl Value {
    fn get(&self) -> &EC_VARIANT {
        unsafe { &*(self.0.as_ptr() as *const EC_VARIANT) }
    }
    fn kind(&self) -> i32 {
        (self.get().Type & EC_VARIANT_TYPE_MASK) as i32
    }
    fn string(&self) -> Option<String> {
        let v = self.get();
        if self.kind() != EcVarTypeString || v.Type & EC_VARIANT_TYPE_ARRAY != 0 {
            return None;
        }
        let p = unsafe { v.Anonymous.StringVal };
        if p.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) }))
    }
    fn strings(&self) -> Vec<String> {
        let v = self.get();
        if self.kind() != EcVarTypeString || v.Type & EC_VARIANT_TYPE_ARRAY == 0 {
            return self.string().into_iter().collect();
        }
        let arr = unsafe { v.Anonymous.StringArr };
        (0..v.Count as usize)
            .filter_map(|i| {
                let p = unsafe { *arr.add(i) };
                if p.is_null() {
                    return None;
                }
                let len = (0..).take_while(|&j| unsafe { *p.add(j) } != 0).count();
                Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) }))
            })
            .collect()
    }
    fn u32(&self) -> Option<u32> {
        (self.kind() == EcVarTypeUInt32).then(|| unsafe { self.get().Anonymous.UInt32Val })
    }
    fn bool(&self) -> Option<bool> {
        (self.kind() == EcVarTypeBoolean).then(|| unsafe { self.get().Anonymous.BooleanVal } != 0)
    }
    fn time(&self) -> Option<u64> {
        (self.kind() == EcVarTypeDateTime).then(|| unsafe { self.get().Anonymous.DateTimeVal }).filter(|&t| t != 0)
    }
    fn handle(&self) -> Option<isize> {
        (self.kind() == EcVarObjectArrayPropertyHandle).then(|| unsafe { self.get().Anonymous.PropertyHandleVal })
    }
}

/// Calls an Ec*Property function twice: once for the size, once for the value.
fn value(mut f: impl FnMut(u32, *mut EC_VARIANT, *mut u32) -> i32) -> Result<Value> {
    let mut buf = vec![0u64; 32];
    let mut used = 0u32;
    if f((buf.len() * 8) as u32, buf.as_mut_ptr() as *mut EC_VARIANT, &mut used) != 0 {
        return Ok(Value(buf));
    }
    let e = Error::last();
    if e.0 != ERROR_INSUFFICIENT_BUFFER {
        return Err(e);
    }
    buf = vec![0u64; (used as usize).div_ceil(8) + 1];
    ok(f((buf.len() * 8) as u32, buf.as_mut_ptr() as *mut EC_VARIANT, &mut used))?;
    Ok(Value(buf))
}

fn property(h: &EcHandle, id: EC_SUBSCRIPTION_PROPERTY_ID) -> Result<Value> {
    value(|size, buf, used| unsafe { EcGetSubscriptionProperty(h.0, id, 0, size, buf, used) })
}

fn array_property(array: isize, id: EC_SUBSCRIPTION_PROPERTY_ID, index: u32) -> Result<Value> {
    value(|size, buf, used| unsafe { EcGetObjectArrayProperty(array, id, index, 0, size, buf, used) })
}

/// What to set a property to.
enum Set<'a> {
    Str(&'a str),
    U32(u32),
    Bool(bool),
}

fn variant(v: &Set, wide: &mut Vec<u16>) -> EC_VARIANT {
    let mut out = EC_VARIANT { Anonymous: EC_VARIANT_0 { UInt32Val: 0 }, Count: 0, Type: 0 };
    match v {
        Set::Str(s) => {
            *wide = wz(s);
            out.Anonymous.StringVal = wide.as_ptr();
            out.Type = EcVarTypeString as u32;
        }
        Set::U32(n) => {
            out.Anonymous.UInt32Val = *n;
            out.Type = EcVarTypeUInt32 as u32;
        }
        Set::Bool(b) => {
            out.Anonymous.BooleanVal = *b as i32;
            out.Type = EcVarTypeBoolean as u32;
        }
    }
    out
}

fn set(h: &EcHandle, id: EC_SUBSCRIPTION_PROPERTY_ID, v: Set) -> Result<()> {
    let mut wide = Vec::new();
    let mut var = variant(&v, &mut wide);
    ok(unsafe { EcSetSubscriptionProperty(h.0, id, 0, &mut var) })
}

fn set_array(array: isize, id: EC_SUBSCRIPTION_PROPERTY_ID, index: u32, v: Set) -> Result<()> {
    let mut wide = Vec::new();
    let mut var = variant(&v, &mut wide);
    ok(unsafe { EcSetObjectArrayProperty(array, id, index, 0, &mut var) })
}

fn open(name: &str, access: u32, flags: u32) -> Result<EcHandle> {
    let n = wz(name);
    let h = unsafe { EcOpenSubscription(n.as_ptr(), access, flags) };
    if h == 0 { Err(Error::last()) } else { Ok(EcHandle(h)) }
}

/// The names of this computer's subscriptions.
pub fn list() -> Result<Vec<String>> {
    let e = unsafe { EcOpenSubscriptionEnum(0) };
    if e == 0 {
        return Err(Error::last());
    }
    let e = EcHandle(e);
    let mut names = Vec::new();
    let mut buf = vec![0u16; 256];
    loop {
        let mut used = 0u32;
        if unsafe { EcEnumNextSubscription(e.0, buf.len() as u32, buf.as_mut_ptr(), &mut used) } != 0 {
            names.push(from_wide(&buf[..used as usize]));
            continue;
        }
        let err = Error::last();
        match err.0 {
            ERROR_NO_MORE_ITEMS => break,
            ERROR_INSUFFICIENT_BUFFER => buf = vec![0u16; used as usize + 1],
            _ => return Err(err),
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

/// A subscription's settings.
pub fn read(name: &str) -> Result<Subscription> {
    let h = open(name, EC_READ_ACCESS, EC_OPEN_EXISTING)?;
    let text = |id| property(&h, id).ok().and_then(|v| v.string()).unwrap_or_default();
    let number = |id| property(&h, id).ok().and_then(|v| v.u32());
    let flag = |id| property(&h, id).ok().and_then(|v| v.bool());
    let kind = match number(EcSubscriptionType) {
        Some(t) if t as i32 == EcSubscriptionTypeSourceInitiated => Kind::SourceInitiated,
        _ => Kind::CollectorInitiated,
    };
    let delivery = match number(EcSubscriptionConfigurationMode).map(|m| m as i32) {
        Some(EcConfigurationModeMinBandwidth) => Delivery::MinimizeBandwidth,
        Some(EcConfigurationModeMinLatency) => Delivery::MinimizeLatency,
        Some(EcConfigurationModeCustom) => Delivery::Custom,
        _ => Delivery::Normal,
    };
    let mut sources = Vec::new();
    if kind == Kind::CollectorInitiated
        && let Some(array) = property(&h, EcSubscriptionEventSources)?.handle()
    {
        let array = EcHandle(array);
        let mut count = 0u32;
        ok(unsafe { EcGetObjectArraySize(array.0, &mut count) })?;
        for i in 0..count {
            let address = array_property(array.0, EcSubscriptionEventSourceAddress, i)?.string().unwrap_or_default();
            let enabled = array_property(array.0, EcSubscriptionEventSourceEnabled, i).ok().and_then(|v| v.bool()).unwrap_or(true);
            sources.push(Source { address, enabled });
        }
    }
    let user = Some(text(EcSubscriptionCommonUserName)).filter(|u| !u.is_empty());
    Ok(Subscription {
        name: name.to_string(),
        description: text(EcSubscriptionDescription),
        enabled: flag(EcSubscriptionEnabled).unwrap_or(true),
        kind,
        log: Some(text(EcSubscriptionLogFile)).filter(|l| !l.is_empty()).unwrap_or_else(|| DEFAULT_LOG.into()),
        query: text(EcSubscriptionQuery),
        delivery,
        read_existing: flag(EcSubscriptionReadExistingEvents).unwrap_or(false),
        https: text(EcSubscriptionTransportName).eq_ignore_ascii_case("https"),
        port: number(EcSubscriptionTransportPort).filter(|&p| p != 0),
        user,
        sources,
        allowed_sources: text(EcSubscriptionAllowedSourceDomainComputers),
    })
}

/// Creates a subscription (`new`) or saves the changes to one. `password` is the password of
/// `s.user`; None keeps the one saved. An error for which `Error::is_not_activated` is true
/// means it was saved but could not be started.
pub fn save(s: &Subscription, new: bool, password: Option<&str>) -> Result<()> {
    let h = open(&s.name, EC_READ_ACCESS | EC_WRITE_ACCESS, if new { EC_CREATE_NEW } else { EC_OPEN_EXISTING })?;
    if new {
        set(&h, EcSubscriptionURI, Set::Str(EVENT_LOG_URI))?;
        set(
            &h,
            EcSubscriptionType,
            Set::U32(
                if s.kind == Kind::SourceInitiated { EcSubscriptionTypeSourceInitiated } else { EcSubscriptionTypeCollectorInitiated }
                    as u32,
            ),
        )?;
        set(&h, EcSubscriptionContentFormat, Set::U32(EcContentFormatRenderedText as u32))?;
    }
    set(&h, EcSubscriptionDescription, Set::Str(&s.description))?;
    set(&h, EcSubscriptionEnabled, Set::Bool(s.enabled))?;
    set(&h, EcSubscriptionLogFile, Set::Str(&s.log))?;
    set(&h, EcSubscriptionQuery, Set::Str(&s.query))?;
    set(&h, EcSubscriptionReadExistingEvents, Set::Bool(s.read_existing))?;
    let mode = match s.delivery {
        Delivery::Normal => Some(EcConfigurationModeNormal),
        Delivery::MinimizeBandwidth => Some(EcConfigurationModeMinBandwidth),
        Delivery::MinimizeLatency => Some(EcConfigurationModeMinLatency),
        Delivery::Custom => None,
    };
    if let Some(m) = mode {
        set(&h, EcSubscriptionConfigurationMode, Set::U32(m as u32))?;
    }
    set(&h, EcSubscriptionTransportName, Set::Str(if s.https { "HTTPS" } else { "HTTP" }))?;
    if let Some(p) = s.port {
        set(&h, EcSubscriptionTransportPort, Set::U32(p))?;
    }
    match s.kind {
        Kind::CollectorInitiated => {
            set(&h, EcSubscriptionCommonUserName, Set::Str(s.user.as_deref().unwrap_or("")))?;
            if s.user.is_none() {
                set(&h, EcSubscriptionCommonPassword, Set::Str(""))?;
            } else if let Some(p) = password {
                set(&h, EcSubscriptionCommonPassword, Set::Str(p))?;
            }
            set_sources(&h, &s.sources)?;
        }
        Kind::SourceInitiated => {
            let sddl = if s.allowed_sources.trim().is_empty() { DEFAULT_SOURCE_SDDL } else { s.allowed_sources.trim() };
            set(&h, EcSubscriptionAllowedSourceDomainComputers, Set::Str(sddl))?;
        }
    }
    ok(unsafe { EcSaveSubscription(h.0, 0) })
}

/// Makes the subscription's computers `sources`: the ones no longer listed are removed, new
/// ones added, and each one's enabled state set.
fn set_sources(h: &EcHandle, sources: &[Source]) -> Result<()> {
    let Some(array) = property(h, EcSubscriptionEventSources)?.handle() else { return Ok(()) };
    let array = EcHandle(array);
    let mut count = 0u32;
    ok(unsafe { EcGetObjectArraySize(array.0, &mut count) })?;
    let mut present = Vec::new();
    for i in (0..count).rev() {
        let address = array_property(array.0, EcSubscriptionEventSourceAddress, i)?.string().unwrap_or_default();
        match sources.iter().find(|s| s.address.eq_ignore_ascii_case(&address)) {
            Some(s) => {
                set_array(array.0, EcSubscriptionEventSourceEnabled, i, Set::Bool(s.enabled))?;
                present.push(address.to_lowercase());
            }
            None => ok(unsafe { EcRemoveObjectArrayElement(array.0, i) })?,
        }
    }
    ok(unsafe { EcGetObjectArraySize(array.0, &mut count) })?;
    for s in sources.iter().filter(|s| !present.contains(&s.address.to_lowercase())) {
        ok(unsafe { EcInsertObjectArrayElement(array.0, count) })?;
        set_array(array.0, EcSubscriptionEventSourceAddress, count, Set::Str(&s.address))?;
        set_array(array.0, EcSubscriptionEventSourceEnabled, count, Set::Bool(s.enabled))?;
        count += 1;
    }
    Ok(())
}

/// Turns a subscription on or off.
pub fn set_enabled(name: &str, enabled: bool) -> Result<()> {
    let h = open(name, EC_READ_ACCESS | EC_WRITE_ACCESS, EC_OPEN_EXISTING)?;
    set(&h, EcSubscriptionEnabled, Set::Bool(enabled))?;
    ok(unsafe { EcSaveSubscription(h.0, 0) })
}

pub fn delete(name: &str) -> Result<()> {
    let n = wz(name);
    ok(unsafe { EcDeleteSubscription(n.as_ptr(), 0) })
}

/// Tries the subscription's sources again (all, or one).
pub fn retry(name: &str, source: Option<&str>) -> Result<()> {
    let n = wz(name);
    let s = source.map(wz);
    ok(unsafe { EcRetrySubscription(n.as_ptr(), s.as_ref().map_or(ptr::null(), |s| s.as_ptr()), 0) })
}

fn active(n: Option<u32>) -> Active {
    match n.map(|n| n as i32) {
        Some(EcRuntimeStatusActiveStatusActive) => Active::Active,
        Some(EcRuntimeStatusActiveStatusDisabled) => Active::Disabled,
        Some(EcRuntimeStatusActiveStatusInactive) => Active::Inactive,
        Some(EcRuntimeStatusActiveStatusTrying) => Active::Trying,
        _ => Active::Unknown,
    }
}

fn runtime(name: &[u16], source: Option<&[u16]>, id: EC_SUBSCRIPTION_RUNTIME_STATUS_INFO_ID) -> Result<Value> {
    let source = source.map_or(ptr::null(), |s| s.as_ptr());
    value(|size, buf, used| unsafe { EcGetSubscriptionRunTimeStatus(name.as_ptr(), id, source, 0, size, buf, used) })
}

/// How the subscription and each of its sources are doing.
pub fn status(name: &str) -> Result<Status> {
    let n = wz(name);
    let state = runtime(&n, None, EcSubscriptionRunTimeStatusActive)?;
    let message = |source: Option<&[u16]>| {
        runtime(&n, source, EcSubscriptionRunTimeStatusLastErrorMessage).ok().and_then(|v| v.string()).filter(|m| !m.trim().is_empty())
    };
    let mut sources = Vec::new();
    if let Ok(names) = runtime(&n, None, EcSubscriptionRunTimeStatusEventSources) {
        for source in names.strings() {
            let s = wz(&source);
            let get = |id| runtime(&n, Some(&s), id).ok();
            sources.push(SourceStatus {
                active: active(get(EcSubscriptionRunTimeStatusActive).and_then(|v| v.u32())),
                last_error: get(EcSubscriptionRunTimeStatusLastError).and_then(|v| v.u32()).unwrap_or(0),
                message: message(Some(&s)),
                last_error_time: get(EcSubscriptionRunTimeStatusLastErrorTime).and_then(|v| v.time()),
                next_retry: get(EcSubscriptionRunTimeStatusNextRetryTime).and_then(|v| v.time()),
                last_heartbeat: get(EcSubscriptionRunTimeStatusLastHeartbeatTime).and_then(|v| v.time()),
                name: source,
            });
        }
    }
    Ok(Status {
        active: active(state.u32()),
        last_error: runtime(&n, None, EcSubscriptionRunTimeStatusLastError).ok().and_then(|v| v.u32()).unwrap_or(0),
        message: message(None),
        sources,
    })
}

/// Whether the Windows Event Collector service (Wecsvc) is running.
pub fn service_state() -> ServiceState {
    use windows_sys::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST;
    use windows_sys::Win32::System::Services::*;
    unsafe {
        let scm = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return ServiceState::Unknown;
        }
        let name = wz("Wecsvc");
        let svc = OpenServiceW(scm, name.as_ptr(), SERVICE_QUERY_STATUS);
        let state = if svc.is_null() {
            if Error::last().0 == ERROR_SERVICE_DOES_NOT_EXIST { ServiceState::NotInstalled } else { ServiceState::Unknown }
        } else {
            let mut st: SERVICE_STATUS = std::mem::zeroed();
            let s = if QueryServiceStatus(svc, &mut st) == 0 {
                ServiceState::Unknown
            } else if st.dwCurrentState == SERVICE_RUNNING {
                ServiceState::Running
            } else {
                ServiceState::Stopped
            };
            CloseServiceHandle(svc);
            s
        };
        CloseServiceHandle(scm);
        state
    }
}

/// The computers of a collector-initiated subscription as typed: one per line, or separated
/// by commas or semicolons; duplicates dropped, leading backslashes removed.
pub fn parse_sources(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in text.split(['\n', '\r', ',', ';']).map(|s| s.trim().trim_start_matches('\\').trim()).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_computers_are_split_and_cleaned() {
        assert_eq!(parse_sources("\\\\pc1, pc2;\r\nPC1\n\n server3.contoso.com "), vec!["pc1", "pc2", "server3.contoso.com"]);
        assert!(parse_sources(" ,;\n").is_empty());
    }

    #[test]
    fn a_new_subscription_forwards_to_forwarded_events() {
        let s = Subscription::default();
        assert_eq!(s.log, "ForwardedEvents");
        assert!(s.enabled);
        assert_eq!(s.kind, Kind::CollectorInitiated);
    }
}
