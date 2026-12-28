//! App settings: strings by name, in a settings file in the app's data folder (`data_folder`),
//! as Microsoft recommends for packaged apps: the package's own LocalState folder, so they are
//! kept across updates, removed with the app, and never mixed with settings outside the
//! package (a packaged app's HKCU writes go to a private copy that reads blend with the real
//! registry). Run from a build folder, the app uses %LOCALAPPDATA%\BetterEventViewer instead,
//! so a development build and the installed app never share settings. A test run keeps its own
//! file (BETTEREVENTVIEWER_SETTINGS, see `file`). Settings an earlier version kept in the
//! registry are read once, when there is no file yet.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use evtcore::wevt::wz;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ};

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
    /// Whether the preview pane is to the right of the list (the default) or below it.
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
    /// Whether AI insights (Summarise, Explain) are offered where Windows has the model.
    pub const AI_INSIGHTS: &str = "AiInsights";
    /// Whether the person agreed that Windows may download its language model. Forgotten when
    /// the model won't start and Windows says it isn't ready, so that they are asked again.
    pub const AI_DOWNLOAD_AGREED: &str = "AiDownloadAgreed";
}

/// The settings file: `settings.ini` in the app's data folder, or `settings-<name>.ini` when
/// BETTEREVENTVIEWER_SETTINGS names another (tools/ui-test uses "Test").
fn file() -> Option<PathBuf> {
    // Unit tests keep settings in memory only: they never touch a person's.
    if cfg!(test) {
        return None;
    }
    let name = match std::env::var("BETTEREVENTVIEWER_SETTINGS") {
        Ok(n) if !n.trim().is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
            format!("settings-{n}.ini")
        }
        _ => "settings.ini".to_string(),
    };
    Some(data_folder()?.join(name))
}

/// Where the app keeps its data. Installed from its package: the package's LocalState folder,
/// which is what ApplicationData.LocalFolder is (kept across updates, removed with the app, and
/// not mixed with anything outside the package). Run from a build folder:
/// %LOCALAPPDATA%\BetterEventViewer, the folder the Windows App SDK maps LocalFolder to for an
/// app without a package.
pub fn data_folder() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(match crate::platform::package_family_name() {
        Some(family) => local.join("Packages").join(family).join("LocalState"),
        None => local.join("BetterEventViewer"),
    })
}

/// The settings, read once from the file and written back whenever one changes.
struct Store {
    path: Option<PathBuf>,
    values: BTreeMap<String, String>,
}

fn store() -> MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE
        .get_or_init(|| {
            let path = file();
            let values = match path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
                Some(text) => parse(&text),
                // No file yet: start from the settings an earlier version kept in the registry.
                None => legacy_registry(),
            };
            let store = Store { path, values };
            if !store.values.is_empty() {
                store.save();
            }
            Mutex::new(store)
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl Store {
    /// Writes the file whole, through a temporary file, so it is never left half written.
    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("ini.tmp");
        if std::fs::write(&tmp, format(&self.values)).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// One setting per line, "name=value"; a value's backslashes and line breaks are escaped.
fn format(values: &BTreeMap<String, String>) -> String {
    let mut out = String::from("; BetterEventViewer settings\r\n");
    for (k, v) in values {
        let v = v.replace('\\', "\\\\").replace('\r', "\\r").replace('\n', "\\n");
        out.push_str(&format!("{k}={v}\r\n"));
    }
    out
}

fn parse(text: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let mut value = String::with_capacity(v.len());
        let mut chars = v.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                value.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => value.push('\n'),
                Some('r') => value.push('\r'),
                Some(other) => value.push(other),
                None => {}
            }
        }
        values.insert(k.trim().to_string(), value);
    }
    values
}

/// The settings of versions that kept them in HKCU\Software\BetterEventViewer (strings only).
fn legacy_registry() -> BTreeMap<String, String> {
    use windows_sys::Win32::System::Registry::{HKEY, KEY_READ, RegCloseKey, RegEnumValueW, RegOpenKeyExW};
    let mut values = BTreeMap::new();
    // A test run starts from nothing, not from someone's settings.
    if cfg!(test) || std::env::var("BETTEREVENTVIEWER_SETTINGS").is_ok_and(|n| !n.trim().is_empty()) {
        return values;
    }
    let path = wz(r"Software\BetterEventViewer");
    let mut key: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return values;
        }
        for i in 0.. {
            let mut name = vec![0u16; 256];
            let mut name_len = name.len() as u32;
            let mut ty = 0u32;
            let mut data = vec![0u8; 64 * 1024];
            let mut data_len = data.len() as u32;
            let r = RegEnumValueW(key, i, name.as_mut_ptr(), &mut name_len, std::ptr::null(), &mut ty, data.as_mut_ptr(), &mut data_len);
            if r != 0 {
                break;
            }
            if ty == REG_SZ {
                let wide: Vec<u16> = data[..data_len as usize].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                values.insert(String::from_utf16_lossy(&name[..name_len as usize]), evtcore::wevt::from_wide(&wide));
            }
        }
        RegCloseKey(key);
    }
    values
}

pub fn get(name: &str) -> Option<String> {
    store().values.get(name).cloned()
}

pub fn set(name: &str, data: &str) {
    let mut s = store();
    if s.values.get(name).map(String::as_str) != Some(data) {
        s.values.insert(name.to_string(), data.to_string());
        s.save();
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

#[cfg(test)]
mod tests {
    use super::{format, parse};
    use std::collections::BTreeMap;

    #[test]
    fn values_survive_the_file() {
        let mut v = BTreeMap::new();
        v.insert("ExpandedNodes".to_string(), "overview\nfolder:A\\B".to_string());
        v.insert("Theme".to_string(), "Dark".to_string());
        v.insert("Empty".to_string(), String::new());
        assert_eq!(parse(&format(&v)), v);
        assert!(format(&v).lines().all(|l| l.starts_with(';') || l.contains('=')), "one setting per line");
    }
}
