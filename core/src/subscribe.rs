//! Live updates: a pull subscription to future events of a channel or QueryList.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NOT_SUPPORTED, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::EventLog::{EvtSubscribe, EvtSubscribeToFutureEvents, EvtSubscribeTolerateQueryErrors};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

use crate::query::{EventRecord, Renderer, ResultSet, Target};
use crate::session::Session;
use crate::wevt::{Error, Handle, Result, wz};
use crate::{channels, xml};

/// A QueryList without its analytic and debug logs; None when nothing else is left.
pub fn without_trace_logs(session: &Session, xml: &str) -> Option<String> {
    let mut root = xml::parse(xml)?;
    let is_trace = |p: &str| channels::tree_info(session, p).is_some_and(|i| i.kind.is_trace());
    for q in &mut root.children {
        let default = q.attr("Path").map(str::to_string);
        q.children.retain(|c| {
            let path = c.attr("Path").map(str::to_string).or(default.clone());
            !(c.local().eq_ignore_ascii_case("Select") || c.local().eq_ignore_ascii_case("Suppress")) || !path.is_some_and(|p| is_trace(&p))
        });
        // The query's own path is the default for its selects: one that is left out is
        // replaced by a path that stays.
        if default.as_deref().is_some_and(is_trace)
            && let Some(p) = q.children.iter().find_map(|c| c.attr("Path")).map(str::to_string)
            && let Some(a) = q.attrs.iter_mut().find(|(n, _)| n == "Path")
        {
            a.1 = p;
        }
    }
    root.children.retain(|q| q.children.iter().any(|c| c.local().eq_ignore_ascii_case("Select")));
    (!root.children.is_empty()).then(|| xml::to_string(&root))
}

struct Signal(HANDLE);

impl Drop for Signal {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Delivers events written after the call to `sink` until `cancel` is set. Blocks; run it on
/// its own thread.
///
/// Analytic and debug logs cannot be watched, and a QueryList that names one cannot be
/// watched at all: such a list is watched without them, and one of them alone has nothing to
/// watch (it is read while disabled, when nothing is written to it).
pub fn watch(session: &Arc<Session>, target: &Target, cancel: &AtomicBool, mut sink: impl FnMut(Vec<EventRecord>)) -> Result<()> {
    let (path, query) = match target {
        Target::Channel { name, xpath } => (Some(wz(name)), wz(xpath)),
        Target::File { .. } => return Ok(()), // saved logs do not change
        Target::List(xml) => (None, wz(xml)),
    };
    let raw = unsafe { CreateEventW(std::ptr::null(), 1, 1, std::ptr::null()) };
    if raw.is_null() {
        return Err(Error::last());
    }
    let signal = Signal(raw);
    let subscribe = |path: Option<&Vec<u16>>, query: &Vec<u16>| {
        Handle::new(unsafe {
            EvtSubscribe(
                session.raw(),
                signal.0,
                path.map_or(std::ptr::null(), |p| p.as_ptr()),
                query.as_ptr(),
                0,
                std::ptr::null(),
                None,
                EvtSubscribeToFutureEvents | EvtSubscribeTolerateQueryErrors,
            )
        })
    };
    let sub = match (subscribe(path.as_ref(), &query), target) {
        (Err(e), Target::Channel { .. }) if e.0 == ERROR_NOT_SUPPORTED => return Ok(()),
        (Err(e), Target::List(xml)) if e.0 == ERROR_NOT_SUPPORTED => match without_trace_logs(session, xml) {
            Some(x) => subscribe(None, &wz(&x))?,
            None => return Ok(()),
        },
        (r, _) => r?,
    };
    let rs = ResultSet { handle: sub, forward_only: false };
    let mut r = Renderer::new(session.clone(), None)?;
    r.messages = true;
    while !cancel.load(Ordering::Relaxed) {
        if unsafe { WaitForSingleObject(signal.0, 400) } != WAIT_OBJECT_0 {
            continue;
        }
        unsafe { ResetEvent(signal.0) };
        loop {
            let hs = rs.next(64, 0)?;
            if hs.is_empty() {
                break;
            }
            let batch: Vec<EventRecord> = hs.iter().filter_map(|h| r.render(h.raw())).collect();
            if !batch.is_empty() {
                sink(batch);
            }
        }
    }
    Ok(())
}
