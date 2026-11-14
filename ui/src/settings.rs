//! App settings, stored as strings in HKCU\Software\BetterEventViewer.

use evtcore::wevt::wz;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW};

/// The names of the settings. Everything the app remembers between runs is listed here.
pub mod key {
    /// The window's size when it is not maximized, as "WIDTHxHEIGHT" in pixels.
    pub const WINDOW_SIZE: &str = "WindowSize";
    /// Whether the window was maximized.
    pub const MAXIMIZED: &str = "Maximized";
    /// Whether the log tree is shown.
    pub const TREE_PANE: &str = "TreePane";
    /// The width of the log tree.
    pub const TREE_WIDTH: &str = "TreeWidth";
    /// Whether the status bar is shown.
    pub const STATUS_BAR: &str = "StatusBar";
    /// Whether the preview pane is shown.
    pub const PREVIEW_PANE: &str = "PreviewPane";
    /// Whether the preview pane is to the right of the list (else below it).
    pub const PREVIEW_RIGHT: &str = "PreviewRight";
    /// The preview pane's height when it is below the list.
    pub const PREVIEW_HEIGHT: &str = "PreviewHeight";
    /// The preview pane's width when it is to the right of the list.
    pub const PREVIEW_WIDTH: &str = "PreviewWidth";
    /// "Default" (follow Windows), "Light" or "Dark".
    pub const THEME: &str = "Theme";
    /// A language tag that overrides the Windows display language (see `strings`).
    pub const LANGUAGE: &str = "Language";
    /// The list's columns in order, as "Key=width,Key=width" (see `table::Col::key`).
    pub const COLUMNS: &str = "Columns";
    /// The sort column and direction, as "Key:asc" or "Key:desc".
    pub const SORT: &str = "Sort";
    /// Whether live updates are on.
    pub const LIVE: &str = "Live";
    /// Whether times show milliseconds.
    pub const SHOW_MILLISECONDS: &str = "ShowMilliseconds";
    /// Whether times are shown in UTC.
    pub const UTC_TIMES: &str = "UtcTimes";
    /// Whether Analytic and Debug logs are in the tree.
    pub const SHOW_ANALYTIC: &str = "ShowAnalytic";
    /// Whether logs with no events are left out of the tree.
    pub const HIDE_EMPTY: &str = "HideEmpty";
    /// The keys of the expanded tree nodes, one per line (see `nav::Node::key`).
    pub const EXPANDED_NODES: &str = "ExpandedNodes";
    /// The key of the tree node that was open last.
    pub const LAST_NODE: &str = "LastNode";
    /// The paths of the saved logs that are open, one per line.
    pub const SAVED_LOGS: &str = "SavedLogs";
    /// The recent searches, most recent first, one per line.
    pub const SEARCH_HISTORY: &str = "SearchHistory";
    /// The search box's Match Case option.
    pub const SEARCH_MATCH_CASE: &str = "SearchMatchCase";
    /// The search box's Match Whole Word option.
    pub const SEARCH_WHOLE_WORD: &str = "SearchWholeWord";
    /// The tab of the event details that was open last (0 General, 1 Details, 2 XML).
    pub const DETAILS_TAB: &str = "DetailsTab";
}

const KEY: &str = r"Software\BetterEventViewer";

pub fn get(name: &str) -> Option<String> {
    let (key, value) = (wz(KEY), wz(name));
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        ) != 0
        {
            return None;
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        size = (buf.len() * 2) as u32;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        ) != 0
        {
            return None;
        }
        Some(evtcore::wevt::from_wide(&buf))
    }
}

pub fn set(name: &str, data: &str) {
    let (key, value, d) = (wz(KEY), wz(name), wz(data));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, d.as_ptr() as *const _, (d.len() * 2) as u32);
    }
}

pub fn get_bool(name: &str, default: bool) -> bool {
    match get(name).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

pub fn set_bool(name: &str, v: bool) {
    set(name, if v { "1" } else { "0" });
}

pub fn get_f64(name: &str) -> Option<f64> {
    get(name).and_then(|s| s.parse().ok())
}

/// A list stored as lines.
pub fn get_list(name: &str) -> Vec<String> {
    get(name).map(|s| s.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

pub fn set_list(name: &str, items: &[String]) {
    set(name, &items.join("\n"));
}
