//! Low-level helpers over wevtapi: owned handles, errors, EVT_VARIANT decoding and the
//! "call twice to size the buffer" pattern most Evt* property functions use.

use std::fmt;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::EventLog::EvtClose;

// The Win32 error codes the engine looks for, re-exported for the app.
pub use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_EVT_CHANNEL_NOT_FOUND, ERROR_EVT_INVALID_QUERY, ERROR_EVT_MAX_INSERTS_REACHED,
    ERROR_EVT_MESSAGE_ID_NOT_FOUND, ERROR_EVT_MESSAGE_LOCALE_NOT_FOUND, ERROR_EVT_MESSAGE_NOT_FOUND, ERROR_EVT_UNRESOLVED_PARAMETER_INSERT,
    ERROR_EVT_UNRESOLVED_VALUE_INSERT, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS,
};

/// A Win32 error code from the event log API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(pub u32);

impl Error {
    pub fn last() -> Error {
        Error(unsafe { GetLastError() })
    }
    pub fn is_access_denied(&self) -> bool {
        self.0 == ERROR_ACCESS_DENIED
    }
    pub fn is_cancelled(&self) -> bool {
        self.0 == ERROR_CANCELLED
    }
    /// From saving a subscription: it was saved, but the collector could not start it (its
    /// runtime status says why).
    pub fn is_not_activated(&self) -> bool {
        self.0 == windows_sys::Win32::Foundation::ERROR_EC_SUBSCRIPTION_CANNOT_ACTIVATE
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", system_message(self.0))
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// The system's text for a Win32 error code; "Error <code>" when it has none.
pub fn system_message(code: u32) -> String {
    system_text(code).unwrap_or_else(|| crate::text::tf("error.code", &[("code", &code.to_string())]))
}

/// The system's text for a Win32 error code (or an HRESULT), when it has some. Some codes'
/// text is in the module that uses them, not the system's table:
/// - WinINet's errors (12000 to 12199: a server that can't be reached, a name that doesn't
///   resolve) are Win32 codes, with their text in wininet.dll. Any log can hold them.
/// - BITS's own HRESULTs (facility 0x20: 0x8020002E, the connection closed too soon) and the
///   HTTP statuses it reports as HRESULTs (facility 0x19: 0x80190194, a 404) have theirs in
///   qmgr.dll, the BITS service. Device management's app downloads use BITS too.
pub fn system_text(code: u32) -> Option<String> {
    static WININET: OnceLock<usize> = OnceLock::new();
    static QMGR: OnceLock<usize> = OnceLock::new();
    let from = |cell: &'static OnceLock<usize>, name: &str| messages(cell, name).and_then(|m| format_message(code, Some(m)));
    use windows_sys::Win32::Networking::WinInet::{INTERNET_ERROR_BASE, INTERNET_ERROR_LAST};
    use windows_sys::Win32::System::Diagnostics::Debug::{FACILITY_BACKGROUNDCOPY, FACILITY_HTTP};
    // An HRESULT's facility: 13 bits over its 16-bit code.
    const FACILITY_SHIFT: u32 = 16;
    const FACILITY_MASK: u32 = 0x1FFF;
    let facility = (code >> FACILITY_SHIFT) & FACILITY_MASK;
    format_message(code, None)
        .or_else(|| (INTERNET_ERROR_BASE..=INTERNET_ERROR_LAST).contains(&code).then(|| from(&WININET, "wininet.dll")).flatten())
        .or_else(|| matches!(facility, FACILITY_HTTP | FACILITY_BACKGROUNDCOPY).then(|| from(&QMGR, "qmgr.dll")).flatten())
}

/// A system module with messages, loaded once to read them (as resources only: no code of it
/// runs); kept in `cell`.
fn messages(cell: &'static OnceLock<usize>, name: &str) -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW};
    let m = *cell.get_or_init(|| unsafe {
        LoadLibraryExW(wz(name).as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE) as usize
    });
    (m != 0).then_some(m)
}

/// A message's text from the system's table, or from a module's.
fn format_message(code: u32, module: Option<usize>) -> Option<String> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
    };
    let from = if module.is_some() { FORMAT_MESSAGE_FROM_HMODULE } else { FORMAT_MESSAGE_FROM_SYSTEM };
    let mut buf = [0u16; 1024];
    let n = unsafe {
        FormatMessageW(
            from | FORMAT_MESSAGE_IGNORE_INSERTS,
            module.unwrap_or(0) as *const std::ffi::c_void,
            code,
            0,
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null(),
        )
    };
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    let s = s.trim_end();
    (!s.is_empty()).then(|| s.to_string())
}

/// An owned EVT_HANDLE, closed on drop.
#[derive(Debug)]
pub struct Handle(pub isize);

impl Handle {
    pub fn new(h: isize) -> Result<Handle> {
        if h == 0 { Err(Error::last()) } else { Ok(Handle(h)) }
    }
    pub fn raw(&self) -> isize {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { EvtClose(self.0) };
        }
    }
}

/// NUL-terminated UTF-16 copy of a string.
pub fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads a NUL-terminated UTF-16 string.
///
/// # Safety
/// `p` must be null or point to a NUL-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// Text as the bytes of a UTF-16 (little-endian) file with a byte order mark, as Event Viewer
/// writes custom views and schtasks reads task definitions.
pub fn utf16_file(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

/// Text from a UTF-16 buffer, stopping at the first NUL.
pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

// ---------------------------------------------------------------------------------------------
// EVT_VARIANT
// ---------------------------------------------------------------------------------------------

/// The EVT_VARIANT types (EVT_VARIANT_TYPE), under short names for matching on.
pub mod vt {
    use windows_sys::Win32::System::EventLog::*;
    pub const NULL: u32 = EvtVarTypeNull as u32;
    pub const STRING: u32 = EvtVarTypeString as u32;
    pub const ANSI_STRING: u32 = EvtVarTypeAnsiString as u32;
    pub const SBYTE: u32 = EvtVarTypeSByte as u32;
    pub const BYTE: u32 = EvtVarTypeByte as u32;
    pub const INT16: u32 = EvtVarTypeInt16 as u32;
    pub const UINT16: u32 = EvtVarTypeUInt16 as u32;
    pub const INT32: u32 = EvtVarTypeInt32 as u32;
    pub const UINT32: u32 = EvtVarTypeUInt32 as u32;
    pub const INT64: u32 = EvtVarTypeInt64 as u32;
    pub const UINT64: u32 = EvtVarTypeUInt64 as u32;
    pub const SINGLE: u32 = EvtVarTypeSingle as u32;
    pub const DOUBLE: u32 = EvtVarTypeDouble as u32;
    pub const BOOLEAN: u32 = EvtVarTypeBoolean as u32;
    pub const BINARY: u32 = EvtVarTypeBinary as u32;
    pub const GUID: u32 = EvtVarTypeGuid as u32;
    pub const SIZE_T: u32 = EvtVarTypeSizeT as u32;
    pub const FILETIME: u32 = EvtVarTypeFileTime as u32;
    pub const SYSTIME: u32 = EvtVarTypeSysTime as u32;
    pub const SID: u32 = EvtVarTypeSid as u32;
    pub const HEX_INT32: u32 = EvtVarTypeHexInt32 as u32;
    pub const HEX_INT64: u32 = EvtVarTypeHexInt64 as u32;
    pub const EVT_HANDLE: u32 = EvtVarTypeEvtHandle as u32;
    pub const XML: u32 = EvtVarTypeEvtXml as u32;
    pub const ARRAY: u32 = EVT_VARIANT_TYPE_ARRAY;
    pub const MASK: u32 = EVT_VARIANT_TYPE_MASK;
}

/// EVT_VARIANT, with the value union read as raw bits.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub bits: u64,
    pub count: u32,
    pub ty: u32,
}

impl Variant {
    pub fn null() -> Variant {
        Variant { bits: 0, count: 0, ty: vt::NULL }
    }
    pub fn base(&self) -> u32 {
        self.ty & vt::MASK
    }
    pub fn is_array(&self) -> bool {
        self.ty & vt::ARRAY != 0
    }
    pub fn is_null(&self) -> bool {
        self.ty == vt::NULL
    }

    pub fn string(&self) -> Option<String> {
        if self.is_array() || self.bits == 0 {
            return None;
        }
        match self.base() {
            vt::STRING | vt::XML => Some(unsafe { from_wide_ptr(self.bits as *const u16) }),
            vt::ANSI_STRING => unsafe {
                let p = self.bits as *const u8;
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                Some(String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned())
            },
            _ => None,
        }
    }

    /// Integer value of any integral type (sign-extended types are returned as their bits).
    pub fn u64(&self) -> Option<u64> {
        if self.is_array() {
            return None;
        }
        let b = self.bits;
        Some(match self.base() {
            vt::SBYTE | vt::BYTE => b & 0xFF,
            vt::INT16 | vt::UINT16 => b & 0xFFFF,
            vt::INT32 | vt::UINT32 | vt::HEX_INT32 | vt::BOOLEAN => b & 0xFFFF_FFFF,
            vt::INT64 | vt::UINT64 | vt::HEX_INT64 | vt::SIZE_T | vt::FILETIME => b,
            _ => return None,
        })
    }

    pub fn guid(&self) -> Option<u128> {
        if self.base() != vt::GUID || self.is_array() || self.bits == 0 {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(self.bits as *const u8, 16) };
        Some(u128::from_le_bytes(bytes.try_into().ok()?))
    }

    /// The raw bytes of a SID value.
    pub fn sid(&self) -> Option<Vec<u8>> {
        self.sid_bytes().map(<[u8]>::to_vec)
    }

    /// The raw bytes of a SID value, where the API put them: good until the buffer the value
    /// came in is used again.
    pub fn sid_bytes(&self) -> Option<&[u8]> {
        if self.base() != vt::SID || self.is_array() || self.bits == 0 {
            return None;
        }
        unsafe {
            let p = self.bits as *const u8;
            let sub_count = *p.add(1) as usize;
            let len = 8 + 4 * sub_count;
            Some(std::slice::from_raw_parts(p, len))
        }
    }

    /// Display text for a value, the way Event Viewer shows event data.
    pub fn display(&self) -> String {
        if self.is_array() {
            return self.display_array();
        }
        let b = self.bits;
        match self.base() {
            vt::NULL => String::new(),
            vt::STRING | vt::ANSI_STRING | vt::XML => self.string().unwrap_or_default(),
            vt::SBYTE => (b as i8).to_string(),
            vt::BYTE => (b as u8).to_string(),
            vt::INT16 => (b as i16).to_string(),
            vt::UINT16 => (b as u16).to_string(),
            vt::INT32 => (b as i32).to_string(),
            vt::UINT32 => (b as u32).to_string(),
            vt::INT64 => (b as i64).to_string(),
            vt::UINT64 | vt::SIZE_T => b.to_string(),
            vt::SINGLE => f32::from_bits(b as u32).to_string(),
            vt::DOUBLE => f64::from_bits(b).to_string(),
            vt::BOOLEAN => {
                if b as u32 != 0 {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            vt::HEX_INT32 => format!("0x{:x}", b as u32),
            vt::HEX_INT64 => format!("0x{b:x}"),
            vt::GUID => self.guid().map(format_guid).unwrap_or_default(),
            vt::FILETIME => crate::time::iso8601(b),
            vt::SYSTIME => unsafe {
                let st = &*(b as *const windows_sys::Win32::Foundation::SYSTEMTIME);
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
                    st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
                )
            },
            vt::SID => self.sid().map(|s| crate::users::sid_string(&s)).unwrap_or_default(),
            vt::BINARY => {
                let bytes = unsafe { std::slice::from_raw_parts(b as *const u8, self.count as usize) };
                bytes.iter().map(|x| format!("{x:02X}")).collect()
            }
            _ => String::new(),
        }
    }

    fn display_array(&self) -> String {
        let n = self.count as usize;
        if self.bits == 0 || n == 0 {
            return String::new();
        }
        let p = self.bits as *const u8;
        let item = |i: usize| -> String {
            unsafe {
                match self.base() {
                    vt::STRING => from_wide_ptr(*(p as *const *const u16).add(i)),
                    vt::BYTE => (*p.add(i)).to_string(),
                    vt::SBYTE => (*(p as *const i8).add(i)).to_string(),
                    vt::UINT16 => (*(p as *const u16).add(i)).to_string(),
                    vt::INT16 => (*(p as *const i16).add(i)).to_string(),
                    vt::UINT32 => (*(p as *const u32).add(i)).to_string(),
                    vt::INT32 => (*(p as *const i32).add(i)).to_string(),
                    vt::HEX_INT32 => format!("0x{:x}", *(p as *const u32).add(i)),
                    vt::UINT64 => (*(p as *const u64).add(i)).to_string(),
                    vt::INT64 => (*(p as *const i64).add(i)).to_string(),
                    vt::HEX_INT64 => format!("0x{:x}", *(p as *const u64).add(i)),
                    vt::GUID => {
                        let g = std::slice::from_raw_parts(p.add(i * 16), 16);
                        format_guid(u128::from_le_bytes(g.try_into().unwrap()))
                    }
                    _ => String::new(),
                }
            }
        };
        (0..n).map(item).collect::<Vec<_>>().join(", ")
    }
}

/// {XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}, from a GUID's in-memory (little-endian) bytes.
pub fn format_guid(g: u128) -> String {
    let b = g.to_le_bytes();
    let d1 = u32::from_le_bytes(b[0..4].try_into().unwrap());
    let d2 = u16::from_le_bytes(b[4..6].try_into().unwrap());
    let d3 = u16::from_le_bytes(b[6..8].try_into().unwrap());
    format!(
        "{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

/// A buffer of EVT_VARIANTs (8-byte aligned) filled by one of the Evt*Property functions.
pub struct VariantBuf(pub Vec<u64>);

impl VariantBuf {
    pub fn get(&self) -> Variant {
        if self.0.len() < 2 {
            return Variant::null();
        }
        unsafe { *(self.0.as_ptr() as *const Variant) }
    }
}

/// Calls `f(size, buffer, used)` with an 8-byte-aligned buffer of `T` (size in bytes): once,
/// and again with a buffer of the size it asked for when the first was too small.
pub fn buffer_call<T>(mut f: impl FnMut(u32, *mut T, *mut u32) -> i32) -> Result<Vec<u64>> {
    let mut used = 0u32;
    let mut buf: Vec<u64> = vec![0; 32];
    if f((buf.len() * 8) as u32, buf.as_mut_ptr() as *mut T, &mut used) != 0 {
        return Ok(buf);
    }
    let e = Error::last();
    if e.0 != ERROR_INSUFFICIENT_BUFFER {
        return Err(e);
    }
    buf = vec![0; (used as usize).div_ceil(8) + 1];
    if f((buf.len() * 8) as u32, buf.as_mut_ptr() as *mut T, &mut used) == 0 {
        return Err(Error::last());
    }
    Ok(buf)
}

/// Reads a property of variants (an Evt*Property function) with `buffer_call`.
pub fn property(f: impl FnMut(u32, *mut Variant, *mut u32) -> i32) -> Result<VariantBuf> {
    buffer_call(f).map(VariantBuf)
}

/// Calls a string-returning function (buffer in UTF-16 units) with a growing buffer.
pub fn string_call(mut f: impl FnMut(u32, *mut u16, *mut u32) -> i32) -> Result<String> {
    let mut used = 0u32;
    let mut buf = vec![0u16; 512];
    if f(buf.len() as u32, buf.as_mut_ptr(), &mut used) != 0 {
        return Ok(from_wide(&buf));
    }
    let e = Error::last();
    if e.0 != ERROR_INSUFFICIENT_BUFFER {
        return Err(e);
    }
    buf = vec![0u16; used as usize + 1];
    if f(buf.len() as u32, buf.as_mut_ptr(), &mut used) == 0 {
        return Err(Error::last());
    }
    Ok(from_wide(&buf))
}

#[cfg(test)]
mod tests {
    use super::system_text;

    #[test]
    fn codes_have_text_from_the_module_that_uses_them() {
        // The system's table; WinINet's (12029, a server that can't be reached).
        assert!(system_text(5).is_some() && system_text(12029).is_some());
        // BITS's own (a connection closed too soon; files deleted as incomplete, a success
        // code) and an HTTP status it reports (404), from qmgr.dll.
        for code in [0x8020_002E, 0x0020_0017, 0x8019_0194] {
            assert!(system_text(code).is_some_and(|t| !t.is_empty()), "{code:#010X} has text");
        }
        assert!(system_text(0x8019_0194).is_some_and(|t| t.contains("404")));
        // A code in those facilities that no one has text for.
        assert_eq!(system_text(0x8020_FFFF), None);
    }
}
