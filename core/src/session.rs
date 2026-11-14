//! Event log sessions (this computer or a remote one) and the per-session caches that make
//! rendering fast: publisher metadata handles and resolved level/task/opcode/keyword names.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows_sys::Win32::System::EventLog::{EVT_RPC_LOGIN, EvtOpenChannelEnum, EvtOpenPublisherMetadata, EvtOpenSession};

use crate::wevt::{Error, Handle, Result, wz};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NameKind {
    Level,
    Task,
    Opcode,
    Keywords,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct NameKey {
    provider: Arc<str>,
    kind: NameKind,
    value: u64,
    extra: u64,
}

/// Publisher metadata is cached per provider and, for saved logs, per log file.
type MetadataKey = (String, Option<String>);

pub struct Session {
    handle: Arc<Handle>,
    /// None for this computer.
    pub computer: Option<String>,
    metadata: Mutex<HashMap<MetadataKey, Option<Arc<Handle>>>>,
    names: Mutex<HashMap<NameKey, Arc<str>>>,
}

// EVT_HANDLEs are usable from any thread; the caches are behind mutexes.
unsafe impl Send for Session {}
unsafe impl Sync for Session {}

impl Session {
    pub fn local() -> Arc<Session> {
        Arc::new(Session { handle: Arc::new(Handle(0)), computer: None, metadata: Mutex::default(), names: Mutex::default() })
    }

    /// Connects to the event log service on another computer. With no user name, the
    /// current credentials are used.
    pub fn remote(computer: &str, user: Option<(&str, &str, &str)>) -> Result<Arc<Session>> {
        let server = wz(computer);
        let (u, d, p) = user.map(|(u, d, p)| (wz(u), wz(d), wz(p))).unwrap_or_default();
        let login = EVT_RPC_LOGIN {
            Server: server.as_ptr() as *mut _,
            User: if u.is_empty() { std::ptr::null_mut() } else { u.as_ptr() as *mut _ },
            Domain: if d.is_empty() { std::ptr::null_mut() } else { d.as_ptr() as *mut _ },
            Password: if p.is_empty() { std::ptr::null_mut() } else { p.as_ptr() as *mut _ },
            Flags: 0, // EvtRpcLoginAuthDefault
        };
        let h = Handle::new(unsafe { EvtOpenSession(1, &login as *const _ as *const _, 0, 0) })?;
        // Opening a session does not contact the server; enumerating channels does.
        let probe = unsafe { EvtOpenChannelEnum(h.raw(), 0) };
        if probe == 0 {
            return Err(Error::last());
        }
        drop(Handle(probe));
        Ok(Arc::new(Session {
            handle: Arc::new(h),
            computer: Some(computer.to_string()),
            metadata: Mutex::default(),
            names: Mutex::default(),
        }))
    }

    pub fn raw(&self) -> isize {
        self.handle.raw()
    }

    pub fn is_local(&self) -> bool {
        self.computer.is_none()
    }

    pub fn display_name(&self) -> String {
        match &self.computer {
            Some(c) => c.clone(),
            None => crate::text::t("session.local").into(),
        }
    }

    /// Publisher metadata for formatting messages. For events read from a saved log file,
    /// `log_file` lets the API use the metadata archived with it when the publisher is not
    /// installed here.
    pub fn metadata(&self, provider: &str, log_file: Option<&str>) -> Option<Arc<Handle>> {
        let key = (provider.to_string(), log_file.map(str::to_string));
        if let Some(m) = self.metadata.lock().unwrap().get(&key) {
            return m.clone();
        }
        let p = wz(provider);
        let mut h = unsafe { EvtOpenPublisherMetadata(self.raw(), p.as_ptr(), std::ptr::null(), 0, 0) };
        if h == 0
            && let Some(f) = log_file
        {
            let f = wz(f);
            h = unsafe { EvtOpenPublisherMetadata(self.raw(), p.as_ptr(), f.as_ptr(), 0, 0) };
        }
        let m = (h != 0).then(|| Arc::new(Handle(h)));
        self.metadata.lock().unwrap().insert(key, m.clone());
        m
    }

    /// A display name resolved earlier.
    pub fn cached_name(&self, provider: &Arc<str>, kind: NameKind, value: u64, extra: u64) -> Option<Arc<str>> {
        let key = NameKey { provider: provider.clone(), kind, value, extra };
        self.names.lock().unwrap().get(&key).cloned()
    }

    pub fn store_name(&self, provider: &Arc<str>, kind: NameKind, value: u64, extra: u64, name: String) -> Arc<str> {
        let key = NameKey { provider: provider.clone(), kind, value, extra };
        let n: Arc<str> = name.into();
        self.names.lock().unwrap().insert(key, n.clone());
        n
    }
}

impl Session {
    /// The same connection with its own caches. Message formatting contends on shared
    /// publisher metadata handles, so each formatting thread uses its own.
    pub fn fork(&self) -> Arc<Session> {
        Arc::new(Session {
            handle: self.handle.clone(),
            computer: self.computer.clone(),
            metadata: Mutex::default(),
            names: Mutex::new(self.names.lock().unwrap().clone()),
        })
    }
}
