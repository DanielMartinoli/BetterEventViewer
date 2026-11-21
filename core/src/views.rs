//! Custom views, stored as Event Viewer stores them: one `ViewerConfig` XML file per view.
//! Views in `%ProgramData%\Microsoft\Event Viewer\Views` are shared with Event Viewer (and
//! writable by administrators); views saved without that right go to
//! `%LOCALAPPDATA%\BetterEventViewer\Views`.

use std::path::{Path, PathBuf};

use crate::filter::Filter;
use crate::xml::{self, escape};

#[derive(Clone, Debug, Default)]
pub struct CustomView {
    pub file: PathBuf,
    pub name: String,
    pub description: String,
    /// The `<QueryList>` XML.
    pub query: String,
    /// The filter the view was built from, when it was built with the filter dialog.
    pub filter: Option<Filter>,
    /// Folder under Custom Views ("Server Roles"), if any.
    pub group: Option<String>,
}

pub fn shared_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join(r"Microsoft\Event Viewer\Views")
}

pub fn user_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(r"BetterEventViewer\Views")
}

const FILTER_MARK: &str = "BetterEventViewer-Filter:";

/// Reads a view file.
pub fn read(path: &Path) -> Option<CustomView> {
    let text = read_text(path)?;
    let root = xml::parse(&text)?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // A query file: a QueryList on its own, named after the file.
    if root.name.eq_ignore_ascii_case("QueryList") {
        return Some(CustomView { file: path.to_path_buf(), name: stem, query: xml::to_string(&root), ..Default::default() });
    }
    let node = root.child("QueryConfig").and_then(|q| q.child("QueryNode")).or_else(|| root.child("QueryNode"))?;
    let query = node.child("QueryList").map(xml::to_string)?;
    let filter = text
        .find(FILTER_MARK)
        .map(|i| &text[i + FILTER_MARK.len()..])
        .and_then(|rest| rest.split("-->").next())
        .map(|s| Filter::decode(&s.trim().replace("%2D%2D", "--")));
    Some(CustomView {
        file: path.to_path_buf(),
        name: node.child("Name").map(|n| n.all_text().trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(stem),
        description: node.child("Description").map(|n| n.all_text().trim().to_string()).unwrap_or_default(),
        query,
        filter,
        group: None,
    })
}

fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    // Event Viewer writes UTF-16 with a byte order mark.
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let w: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&w));
    }
    let s = String::from_utf8_lossy(&bytes).into_owned();
    Some(s.trim_start_matches('\u{feff}').to_string())
}

/// Every custom view: shared ones and the user's, sorted by group and name.
pub fn load_all() -> Vec<CustomView> {
    let mut out = Vec::new();
    for dir in [shared_dir(), user_dir()] {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let group = p.file_name().map(|n| {
                    if n == "ServerRoles" { crate::text::t("nav.serverroles").to_string() } else { n.to_string_lossy().into_owned() }
                });
                if let Ok(sub) = std::fs::read_dir(&p) {
                    for f in sub.flatten() {
                        if let Some(mut v) = read_view(&f.path()) {
                            v.group = group.clone();
                            out.push(v);
                        }
                    }
                }
            } else if let Some(v) = read_view(&p) {
                out.push(v);
            }
        }
    }
    out.sort_by_key(|v| (v.group.clone(), v.name.to_lowercase()));
    out
}

fn read_view(p: &Path) -> Option<CustomView> {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")) { read(p) } else { None }
}

pub fn to_xml(view: &CustomView) -> String {
    let mut s = String::from("<ViewerConfig>\r\n  <QueryConfig>\r\n    <QueryParams>\r\n      <UserQuery />\r\n    </QueryParams>\r\n");
    s.push_str("    <QueryNode>\r\n");
    s.push_str(&format!("      <Name>{}</Name>\r\n", escape(&view.name)));
    s.push_str(&format!("      <Description>{}</Description>\r\n", escape(&view.description)));
    for line in view.query.lines() {
        s.push_str("      ");
        s.push_str(line);
        s.push_str("\r\n");
    }
    s.push_str("    </QueryNode>\r\n  </QueryConfig>\r\n");
    if let Some(f) = &view.filter {
        s.push_str(&format!("  <!-- {FILTER_MARK} {} -->\r\n", f.encode().replace("--", "%2D%2D")));
    }
    s.push_str("</ViewerConfig>\r\n");
    s
}

fn write_utf16(path: &Path, text: &str) -> std::io::Result<()> {
    let mut bytes = vec![0xFF, 0xFE];
    for u in text.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(path, bytes)
}

/// Saves a view. A view with no file yet gets a new "View_N.xml" in the shared folder when
/// that is writable, otherwise in the user's folder. Returns the file.
pub fn save(view: &mut CustomView) -> std::io::Result<PathBuf> {
    if view.file.as_os_str().is_empty() {
        let mut last_err = None;
        for dir in [shared_dir(), user_dir()] {
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            let path = (0..100_000).map(|i| dir.join(format!("View_{i}.xml"))).find(|p| !p.exists()).unwrap();
            match write_utf16(&path, &to_xml(view)) {
                Ok(()) => {
                    view.file = path.clone();
                    return Ok(path);
                }
                Err(e) => last_err = Some(e),
            }
        }
        return Err(last_err.unwrap_or_else(|| std::io::Error::other("no folder for custom views")));
    }
    write_utf16(&view.file, &to_xml(view))?;
    Ok(view.file.clone())
}

pub fn delete(view: &CustomView) -> std::io::Result<()> {
    std::fs::remove_file(&view.file)
}

/// Writes a copy of a view to any file (Export Custom View).
pub fn export(view: &CustomView, path: &Path) -> std::io::Result<()> {
    write_utf16(path, &to_xml(view))
}

/// Reads a view file from anywhere and saves it as a new custom view (Import Custom View).
pub fn import(path: &Path) -> Option<CustomView> {
    let mut v = read(path)?;
    v.file = PathBuf::new();
    save(&mut v).ok()?;
    Some(v)
}
