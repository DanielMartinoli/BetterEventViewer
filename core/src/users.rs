//! Security identifiers: string form and account names (cached, since every event in the
//! Security log carries one).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::wevt::{from_wide, wz};

/// "S-1-5-18" from a SID's bytes.
pub fn sid_string(sid: &[u8]) -> String {
    if sid.len() < 8 {
        return String::new();
    }
    let rev = sid[0];
    let count = sid[1] as usize;
    let mut auth: u64 = 0;
    for b in &sid[2..8] {
        auth = (auth << 8) | *b as u64;
    }
    let mut s = format!("S-{rev}-{auth}");
    for i in 0..count {
        let o = 8 + i * 4;
        if o + 4 > sid.len() {
            break;
        }
        s.push_str(&format!("-{}", u32::from_le_bytes(sid[o..o + 4].try_into().unwrap())));
    }
    s
}

type Cache = Mutex<HashMap<(Option<String>, Vec<u8>), Arc<str>>>;

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// "DOMAIN\user" for a SID, or the SID string when it cannot be resolved. `server` resolves
/// accounts on a remote computer.
pub fn account_name(server: Option<&str>, sid: &[u8]) -> Arc<str> {
    let key = (server.map(str::to_string), sid.to_vec());
    if let Some(n) = cache().lock().unwrap().get(&key) {
        return n.clone();
    }
    let name: Arc<str> = lookup(server, sid).unwrap_or_else(|| sid_string(sid)).into();
    cache().lock().unwrap().insert(key, name.clone());
    name
}

fn lookup(server: Option<&str>, sid: &[u8]) -> Option<String> {
    use windows_sys::Win32::Security::LookupAccountSidW;
    let server_w = server.map(wz);
    let mut name = [0u16; 256];
    let mut domain = [0u16; 256];
    let (mut nn, mut dn) = (256u32, 256u32);
    let mut use_ = 0i32;
    let ok = unsafe {
        LookupAccountSidW(
            server_w.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            sid.as_ptr() as *mut _,
            name.as_mut_ptr(),
            &mut nn,
            domain.as_mut_ptr(),
            &mut dn,
            &mut use_,
        )
    };
    if ok == 0 {
        return None;
    }
    let (n, d) = (from_wide(&name), from_wide(&domain));
    Some(if d.is_empty() { n } else { format!("{d}\\{n}") })
}

/// The SID string for an account name ("DOMAIN\user", "user" or already "S-1-…").
pub fn name_to_sid(server: Option<&str>, account: &str) -> Option<String> {
    use windows_sys::Win32::Security::LookupAccountNameW;
    let account = account.trim();
    if account.to_ascii_uppercase().starts_with("S-1-") {
        return Some(account.to_string());
    }
    let server_w = server.map(wz);
    let name_w = wz(account);
    let mut sid = [0u8; 128];
    let mut sid_len = sid.len() as u32;
    let mut domain = [0u16; 256];
    let mut dn = 256u32;
    let mut use_ = 0i32;
    let ok = unsafe {
        LookupAccountNameW(
            server_w.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            name_w.as_ptr(),
            sid.as_mut_ptr() as *mut _,
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut dn,
            &mut use_,
        )
    };
    (ok != 0).then(|| sid_string(&sid[..sid_len as usize]))
}
