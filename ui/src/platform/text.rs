//! Text in the user's language: comparison and sort keys (linguistic, ignoring case).

/// A key that sorts as `compare_text` orders: compare the bytes. For sorting many strings.
pub fn sort_key(s: &str) -> Vec<u8> {
    use windows_sys::Win32::Globalization::{LCMAP_SORTKEY, LCMapStringEx, LINGUISTIC_IGNORECASE};
    if s.is_empty() {
        return Vec::new();
    }
    let w: Vec<u16> = s.encode_utf16().collect();
    let flags = LCMAP_SORTKEY | LINGUISTIC_IGNORECASE;
    unsafe {
        let n = LCMapStringEx(
            std::ptr::null(),
            flags,
            w.as_ptr(),
            w.len() as i32,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if n <= 0 {
            return s.to_lowercase().into_bytes();
        }
        // For sort keys the size is in bytes.
        let mut key = vec![0u8; n as usize];
        let n = LCMapStringEx(
            std::ptr::null(),
            flags,
            w.as_ptr(),
            w.len() as i32,
            key.as_mut_ptr() as *mut u16,
            n,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        key.truncate(n.max(0) as usize);
        key
    }
}

/// Culture-aware, case-insensitive comparison (the order users expect for display text).
pub fn compare_text(a: &str, b: &str) -> std::cmp::Ordering {
    evtcore::text::compare(&evtcore::text::wide(a), &evtcore::text::wide(b))
}
