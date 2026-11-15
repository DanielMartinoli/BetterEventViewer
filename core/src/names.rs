//! Names Windows itself has for codes, read from the message tables of system files (so they
//! are in the language of Windows, and new codes are covered as Windows adds them):
//!
//! | Names | From |
//! | --- | --- |
//! | Standard levels, opcodes and keywords (winmeta.xml) | wevtapi.dll |
//! | Bug check (stop code) names, such as DPC_WATCHDOG_VIOLATION | ntoskrnl.exe |
//! | Exception codes (NTSTATUS), such as 0xc0000005 | ntdll.dll, and the Win32 error it maps to |

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use windows_sys::Win32::Foundation::{ERROR_MR_MID_NOT_FOUND, HMODULE, RtlNtStatusToDosError};
use windows_sys::Win32::System::Diagnostics::Debug::{FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

use crate::wevt::wz;

/// A system file with a message table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Module {
    Wevtapi,
    Ntoskrnl,
    Ntdll,
}

impl Module {
    fn file(self) -> &'static str {
        match self {
            Module::Wevtapi => "wevtapi.dll",
            Module::Ntoskrnl => "ntoskrnl.exe",
            Module::Ntdll => "ntdll.dll",
        }
    }

    /// The module, loaded once (as a resource file: nothing in it runs).
    fn handle(self) -> HMODULE {
        static HANDLES: OnceLock<Mutex<HashMap<Module, usize>>> = OnceLock::new();
        let mut map = HANDLES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        *map.entry(self).or_insert_with(|| {
            let name = wz(self.file());
            // wevtapi and ntdll are loaded in every process that reads events; ntoskrnl is not.
            let loaded = unsafe { GetModuleHandleW(name.as_ptr()) };
            let h = if loaded.is_null() {
                unsafe {
                    LoadLibraryExW(
                        name.as_ptr(),
                        std::ptr::null_mut(),
                        LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE | LOAD_LIBRARY_SEARCH_SYSTEM32,
                    )
                }
            } else {
                loaded
            };
            h as usize
        }) as HMODULE
    }
}

/// A message from a module's message table, in the user's language, inserts left as they are
/// ("%1", "%hs"). Cached: names are asked for once per event row.
fn message(module: Module, id: u32) -> Option<Arc<str>> {
    type Messages = HashMap<(Module, u32), Option<Arc<str>>>;
    static CACHE: OnceLock<Mutex<Messages>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(m) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&(module, id)) {
        return m.clone();
    }
    let h = module.handle();
    let text = if h.is_null() {
        None
    } else {
        let mut buf = vec![0u16; 2048];
        let n = unsafe {
            FormatMessageW(
                FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS,
                h as *const _,
                id,
                0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                std::ptr::null(),
            )
        };
        let s = String::from_utf16_lossy(&buf[..n as usize]);
        let s = s.trim();
        (!s.is_empty()).then(|| Arc::from(s))
    };
    cache.lock().unwrap_or_else(|e| e.into_inner()).insert((module, id), text.clone());
    text
}

// The message IDs winmeta.xml gives the standard names.
const LEVEL_MESSAGE: u32 = 0x5000_0000;
const OPCODE_MESSAGE: u32 = 0x3000_0000;
const KEYWORD_MESSAGE: u32 = 0x1000_0000;

/// The name of a standard level (1 Critical to 5 Verbose; 0, Log Always, is shown as
/// Information, as the Windows Event Viewer shows it).
pub fn level(level: u8) -> Option<Arc<str>> {
    let level = if level == 0 { windows_sys::Win32::System::Diagnostics::TraceLogging::WINEVENT_LEVEL_INFO as u8 } else { level };
    (level <= 5).then(|| message(Module::Wevtapi, LEVEL_MESSAGE | u32::from(level))).flatten()
}

/// The name of a standard opcode (0 Info, 1 Start, … 240 Receive).
pub fn opcode(opcode: u8) -> Option<Arc<str>> {
    message(Module::Wevtapi, OPCODE_MESSAGE | (u32::from(opcode) << 16))
}

/// The name of a standard keyword, by its mask (one bit, such as Audit Failure's).
pub fn keyword(mask: u64) -> Option<Arc<str>> {
    (mask.count_ones() == 1).then(|| message(Module::Wevtapi, KEYWORD_MESSAGE | (mask.trailing_zeros() + 1))).flatten()
}

/// The symbolic name of a bug check code, such as "DPC_WATCHDOG_VIOLATION" for 0x133 (the
/// same in every language).
pub fn bugcheck(code: u32) -> Option<Arc<str>> {
    message(Module::Ntoskrnl, code).filter(|n| !n.contains(' '))
}

/// What an exception code (an NTSTATUS) means, in a short sentence: "A heap has been
/// corrupted." None for codes Windows has no text for (a C++ or .NET exception, say).
pub fn exception(code: u32) -> Option<String> {
    let first_sentence = |s: &str| -> String {
        let s = s.trim();
        match s.find(". ") {
            Some(i) => s[..=i].to_string(),
            None => s.trim_end_matches('.').to_string() + if s.ends_with('.') { "." } else { "" },
        }
    };
    if let Some(m) = message(Module::Ntdll, code) {
        // "{Title}" on the first line, then the text: "{EXCEPTION}\nIllegal Instruction\n…".
        let mut lines = m.lines().map(str::trim).filter(|l| !l.is_empty());
        let mut first = lines.next().unwrap_or_default();
        let title = first.strip_prefix('{').and_then(|t| t.strip_suffix('}'));
        if title.is_some() {
            first = lines.next().unwrap_or_default();
        }
        // An insert the crash event has no value for ("referenced memory at 0x%p") makes the
        // text unreadable: then the Win32 error the code maps to, or the title.
        if !first.is_empty() && !first.contains('%') {
            return Some(first_sentence(first));
        }
        let win32 = unsafe { RtlNtStatusToDosError(code as i32) };
        if win32 != ERROR_MR_MID_NOT_FOUND && win32 != code {
            let text = crate::wevt::system_message(win32);
            if !text.contains('%') {
                return Some(first_sentence(&text));
            }
        }
        return title.map(str::to_string);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_has_the_standard_names() {
        // The names depend on the language of Windows: only that there are some is checked.
        for l in 1..=5 {
            assert!(level(l).is_some(), "level {l}");
        }
        assert_eq!(level(0), level(4));
        assert!(opcode(0).is_some() && opcode(240).is_some());
        assert!(keyword(crate::query::KEYWORD_AUDIT_FAILURE).is_some());
        assert!(keyword(3).is_none(), "one keyword at a time");
    }

    #[test]
    fn bug_checks_and_exceptions_are_named() {
        assert_eq!(bugcheck(0x133).as_deref(), Some("DPC_WATCHDOG_VIOLATION"));
        assert_eq!(bugcheck(0x9F).as_deref(), Some("DRIVER_POWER_STATE_FAILURE"));
        for code in [0xC000_0005, 0xC000_0409, 0xC000_00FD, 0xC000_0374, 0xC000_0135, 0xC000_0142, 0xC000_001D, 0x8000_0003] {
            let text = exception(code).unwrap_or_else(|| panic!("{code:x} has a text"));
            assert!(!text.contains('%') && !text.starts_with('{') && !text.contains('\n'), "{code:x}: {text}");
        }
        assert_eq!(exception(0xE06D_7363), None, "a C++ exception is not an NTSTATUS");
    }
}
