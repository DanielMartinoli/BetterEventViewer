//! Live updates: a pull subscription to future events of a channel or QueryList.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::EventLog::{EvtSubscribe, EvtSubscribeToFutureEvents, EvtSubscribeTolerateQueryErrors};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

use crate::query::{EventRecord, Renderer, ResultSet, Target};
use crate::session::Session;
use crate::wevt::{Error, Handle, Result, wz};

struct Signal(HANDLE);

impl Drop for Signal {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Delivers events written after the call to `sink` until `cancel` is set. Blocks; run it on
/// its own thread.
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
    let sub = Handle::new(unsafe {
        EvtSubscribe(
            session.raw(),
            signal.0,
            path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            query.as_ptr(),
            0,
            std::ptr::null(),
            None,
            EvtSubscribeToFutureEvents | EvtSubscribeTolerateQueryErrors,
        )
    })?;
    let rs = ResultSet { handle: sub };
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
