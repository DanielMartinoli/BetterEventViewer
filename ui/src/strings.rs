//! Localization. Every user-visible string comes from a string table: `Strings/en-US/
//! Resources.resw` is the source text (embedded at build time, with any translations beside
//! it), and a `Strings\<language>\Resources.resw` next to the executable adds or replaces a
//! language without rebuilding.
//!
//! - `tr!("key")`, `tr!("key", name = value)` and `trn!("key", count)` look text up in code;
//!   `$(key)` does in XAML markup (see `xaml`).
//! - Values are named (`{name}`), so a translation can reorder them. Counted text has one
//!   entry per plural form (`key.one`, `key.other`, and `zero`/`two`/`few`/`many` where the
//!   language has them).
//! - Numbers, sizes and dates use the user's regional format; sorting uses its collation.
//! - `/lang:<tag>` on the command line (or the `Language` setting) overrides the Windows
//!   display language. `qps-ploc` is a pseudo-translation made from the English text, for
//!   spotting text that is not in the table or does not fit; `qps-plocm` also mirrors the
//!   layout like a right-to-left language.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

use evtcore::wevt::{from_wide, wz};

// LANGUAGES: &[(tag, resw text)], every Strings/<tag>/Resources.resw found at build time.
include!(concat!(env!("OUT_DIR"), "/languages.rs"));

pub const SOURCE_LANGUAGE: &str = "en-US";

type Table = HashMap<&'static str, &'static str>;

struct Catalog {
    language: String,
    strings: Table,
    english: Table,
    rtl: bool,
    thousands: String,
    decimal: String,
    /// Digit group sizes from the right; `repeat` when the last size repeats.
    grouping: Vec<usize>,
    repeat: bool,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(build)
}

/// Loads the language. Call it first thing, before any text is shown or events are read.
pub fn init() {
    catalog();
    evtcore::text::set_translator(lookup);
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Reads a .resw document: `<data name="key"><value>text</value></data>` entries.
fn parse(resw: &str) -> Table {
    let mut table = Table::new();
    if let Some(root) = evtcore::xml::parse(resw) {
        for d in root.children_named("data") {
            if let (Some(name), Some(value)) = (d.attr("name"), d.child("value")) {
                table.insert(leak(name.to_string()), leak(value.all_text()));
            }
        }
    }
    table
}

fn embedded(tag: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag)).map(|(_, text)| *text)
}

fn strings_dir() -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("Strings"))
}

/// A language's table: the file beside the executable if there is one, else the embedded one.
fn load(tag: &str) -> Option<Table> {
    let external = strings_dir().map(|d| d.join(tag).join("Resources.resw")).and_then(|p| std::fs::read_to_string(p).ok());
    let mut table = embedded(tag).map(parse).unwrap_or_default();
    if let Some(text) = external {
        table.extend(parse(text.trim_start_matches('\u{FEFF}')));
    }
    (!table.is_empty()).then_some(table)
}

/// Every language there is a table for.
fn available() -> Vec<String> {
    let mut tags: Vec<String> = LANGUAGES.iter().map(|(t, _)| t.to_string()).collect();
    if let Some(entries) = strings_dir().and_then(|d| std::fs::read_dir(d).ok()) {
        for e in entries.flatten() {
            if e.path().join("Resources.resw").is_file() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !tags.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
                    tags.push(name);
                }
            }
        }
    }
    tags
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

/// The languages to try, best first: `/lang:`, the Language setting, then Windows' list.
fn requested() -> Vec<String> {
    let mut out = Vec::new();
    for a in std::env::args().skip(1) {
        if a.len() > 6 && a[..6].eq_ignore_ascii_case("/lang:") {
            out.push(a[6..].trim_matches('"').to_string());
        }
    }
    if let Some(l) = crate::settings::get(crate::settings::key::LANGUAGE).filter(|l| !l.trim().is_empty()) {
        out.push(l.trim().to_string());
    }
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut len) = (0u32, 0u32);
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut len) != 0 && len > 0 {
            let mut buf = vec![0u16; len as usize];
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buf.as_mut_ptr(), &mut len) != 0 {
                out.extend(buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy));
            }
        }
    }
    out
}

fn locale_info(locale: Option<&str>, lctype: u32) -> String {
    use windows_sys::Win32::Globalization::GetLocaleInfoEx;
    let name = locale.map(wz);
    let mut buf = [0u16; 96];
    let n = unsafe { GetLocaleInfoEx(name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()), lctype, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 1 { String::new() } else { from_wide(&buf[..n as usize - 1]) }
}

fn build() -> Catalog {
    let english = embedded(SOURCE_LANGUAGE).map(parse).unwrap_or_default();
    let tags = available();
    let mut language = SOURCE_LANGUAGE.to_string();
    let mut strings = Table::new();
    let mut mirrored = false;
    for want in requested() {
        let lower = want.to_ascii_lowercase();
        if lower.starts_with("qps-ploc") {
            strings = english.iter().map(|(k, v)| (*k, leak(pseudo(v)))).collect();
            mirrored = lower == "qps-plocm";
            language = want;
            break;
        }
        // The exact language, else the same language for another region.
        let found = tags
            .iter()
            .find(|t| t.eq_ignore_ascii_case(&want))
            .or_else(|| tags.iter().find(|t| t.eq_ignore_ascii_case(&primary(&want))))
            .or_else(|| tags.iter().find(|t| primary(t) == primary(&want)));
        if let Some(tag) = found {
            if !tag.eq_ignore_ascii_case(SOURCE_LANGUAGE) {
                strings = load(tag).unwrap_or_default();
            }
            language = tag.clone();
            break;
        }
    }
    use windows_sys::Win32::Globalization::{LOCALE_IREADINGLAYOUT, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_STHOUSAND};
    let rtl = mirrored || (!language.to_ascii_lowercase().starts_with("qps") && locale_info(Some(&language), LOCALE_IREADINGLAYOUT) == "1");
    // "3;0" groups by threes; "3;2;0" is 12,34,567; "3" groups once; "0" does not group.
    let spec = locale_info(None, LOCALE_SGROUPING);
    let mut grouping: Vec<usize> = spec.split(';').filter_map(|p| p.trim().parse().ok()).collect();
    let repeat = grouping.len() > 1 && grouping.last() == Some(&0);
    grouping.retain(|&g| g > 0);
    let or = |s: String, default: &str| if s.is_empty() { default.to_string() } else { s };
    Catalog {
        language,
        strings,
        english,
        rtl,
        thousands: or(locale_info(None, LOCALE_STHOUSAND), ","),
        decimal: or(locale_info(None, LOCALE_SDECIMAL), "."),
        grouping,
        repeat,
    }
}

/// The English text made to look translated: accented letters (still readable), about a
/// third longer, in brackets that show when text is cut off. `{values}` and `&` access keys
/// are kept.
fn pseudo(s: &str) -> String {
    const FROM: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const TO: &str = "áƀçđéƒĝĥíĵķļɱñöþǫŕšţüṽŵẋýžÅƁÇÐÉƑĜĤÎĴĶĻṀÑÖÞǪŔŠŢÛṼŴẊÝŽ";
    let to: Vec<char> = TO.chars().collect();
    let mut out = String::from("[");
    let mut letters = 0usize;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                out.push(c);
                for d in chars.by_ref() {
                    out.push(d);
                    if d == '}' {
                        break;
                    }
                }
            }
            '&' => {
                out.push(c);
                if let Some(d) = chars.next() {
                    out.push(d);
                }
            }
            _ => match FROM.find(c) {
                Some(i) => {
                    out.push(to[i]);
                    letters += 1;
                }
                None => out.push(c),
            },
        }
    }
    let pad = letters.div_ceil(3).min(40);
    if pad > 0 {
        out.push(' ');
        out.push_str(&"!".repeat(pad));
    }
    out.push(']');
    out
}

// VISUALS: &[(name, XML)], every definition in src/visuals. VISUAL_STRINGS: &[(tag, name, resw
// text)], every Strings/<tag>/Visualisations/<name>.resw. Both found at build time.
include!(concat!(env!("OUT_DIR"), "/visuals.rs"));

/// The visualisation definitions that ship with the app: (name, XML).
pub fn visual_definitions() -> &'static [(&'static str, &'static str)] {
    VISUALS
}

/// A visualisation's own text in the app's language, and in English to fall back on.
fn visual_tables() -> &'static HashMap<&'static str, (Table, Table)> {
    static TABLES: OnceLock<HashMap<&'static str, (Table, Table)>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let language = &catalog().language;
        // A language's table for one visualisation: the embedded file, with the entries of
        // one beside the executable on top (as for Resources.resw).
        let table = |tag: &str, name: &str| -> Table {
            let mut table = VISUAL_STRINGS
                .iter()
                .find(|(t, n, _)| t.eq_ignore_ascii_case(tag) && *n == name)
                .map(|(_, _, text)| parse(text))
                .unwrap_or_default();
            let external = strings_dir().map(|d| d.join(tag).join("Visualisations").join(format!("{name}.resw")));
            if let Some(text) = external.and_then(|p| std::fs::read_to_string(p).ok()) {
                table.extend(parse(text.trim_start_matches('\u{FEFF}')));
            }
            table
        };
        VISUALS
            .iter()
            .map(|(name, _)| {
                let english = table(SOURCE_LANGUAGE, name);
                let strings = if language.to_ascii_lowercase().starts_with("qps-ploc") {
                    english.iter().map(|(k, v)| (*k, leak(pseudo(v)))).collect()
                } else if language.eq_ignore_ascii_case(SOURCE_LANGUAGE) {
                    Table::new()
                } else {
                    table(language, name)
                };
                (*name, (strings, english))
            })
            .collect()
    })
}

/// The text for a key of a visualisation definition: from the definition's own string file
/// (`Strings/<language>/Visualisations/<name>.resw`), else from the app's table.
pub fn visual(name: &str, key: &str) -> String {
    let own = visual_tables().get(name).and_then(|(strings, english)| strings.get(key).or_else(|| english.get(key)).copied());
    own.unwrap_or_else(|| t(key)).to_string()
}

/// The translator given to the engine: None lets it use its own English text.
fn lookup(key: &str) -> Option<&'static str> {
    let c = catalog();
    c.strings.get(key).or_else(|| c.english.get(key)).copied()
}

/// The text for a key. A key that is not in the table shows as itself (and is logged), so a
/// missing string is obvious.
pub fn t(key: &str) -> &'static str {
    lookup(key).unwrap_or_else(|| {
        crate::log(&format!("Missing string: {key}"));
        leak(key.to_string())
    })
}

fn fill(text: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut s = text.to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), &value.to_string());
    }
    s
}

/// The text for a key with its `{name}` values filled in.
pub fn tf(key: &str, args: &[(&str, &dyn Display)]) -> String {
    fill(t(key), args)
}

/// Counted text: picks the plural form of `key` for `n` in the app's language. `{n}` is the
/// count in the user's number format.
pub fn tn(key: &str, n: u64, args: &[(&str, &dyn Display)]) -> String {
    let form = format!("{key}.{}", plural(&primary(&catalog().language), n));
    let text = lookup(&form).unwrap_or_else(|| t(&format!("{key}.other")));
    let count = number(n);
    let mut all: Vec<(&str, &dyn Display)> = vec![("n", &count)];
    all.extend_from_slice(args);
    fill(text, &all)
}

/// The CLDR plural category of a whole number in a language.
fn plural(language: &str, n: u64) -> &'static str {
    let (d, h) = (n % 10, n % 100);
    match language {
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" | "lo" | "km" | "my" => "other",
        "fr" | "hy" | "hi" | "bn" | "gu" | "kn" | "fa" | "am" | "zu" => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "ru" | "uk" | "be" | "sr" | "hr" | "bs" => {
            if d == 1 && h != 11 {
                "one"
            } else if (2..=4).contains(&d) && !(12..=14).contains(&h) {
                "few"
            } else {
                "many"
            }
        }
        "pl" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&d) && !(12..=14).contains(&h) {
                "few"
            } else {
                "many"
            }
        }
        "cs" | "sk" => match n {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "lt" => {
            if d == 1 && !(11..=19).contains(&h) {
                "one"
            } else if (2..=9).contains(&d) && !(11..=19).contains(&h) {
                "few"
            } else {
                "other"
            }
        }
        "lv" => {
            if d == 0 || (11..=19).contains(&h) {
                "zero"
            } else if d == 1 {
                "one"
            } else {
                "other"
            }
        }
        "ro" => {
            if n == 1 {
                "one"
            } else if n == 0 || (1..=19).contains(&h) {
                "few"
            } else {
                "other"
            }
        }
        "sl" => match h {
            1 => "one",
            2 => "two",
            3 | 4 => "few",
            _ => "other",
        },
        "ar" => match (n, h) {
            (0, _) => "zero",
            (1, _) => "one",
            (2, _) => "two",
            (_, 3..=10) => "few",
            (_, 11..=99) => "many",
            _ => "other",
        },
        "he" | "iw" => match n {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

#[macro_export]
macro_rules! tr {
    ($key:expr) => {
        $crate::strings::t($key)
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::strings::tf($key, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+])
    };
}

#[macro_export]
macro_rules! trn {
    ($key:expr, $n:expr) => {
        $crate::strings::tn($key, $n as u64, &[])
    };
    ($key:expr, $n:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::strings::tn($key, $n as u64, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+])
    };
}

// ---------------------------------------------------------------------------------------------
// Language properties
// ---------------------------------------------------------------------------------------------

/// The language in use, as a BCP-47 tag.
pub fn language() -> &'static str {
    &catalog().language
}

/// True when the language reads right to left: the layout is then mirrored.
pub fn rtl() -> bool {
    catalog().rtl
}

// ---------------------------------------------------------------------------------------------
// Numbers, sizes, times (the user's regional format)
// ---------------------------------------------------------------------------------------------

/// A whole number with the user's digit grouping: 12,345 or 12.345 or 12 345.
pub fn number(n: u64) -> String {
    let c = catalog();
    let digits = n.to_string();
    let mut parts: Vec<&str> = Vec::new();
    let (mut end, mut g) = (digits.len(), 0usize);
    loop {
        let size = match c.grouping.get(g) {
            Some(&s) => s,
            None if c.repeat => c.grouping.last().copied().unwrap_or(0),
            None => 0,
        };
        if size == 0 || end <= size {
            parts.push(&digits[..end]);
            break;
        }
        parts.push(&digits[end - size..end]);
        end -= size;
        g += 1;
    }
    parts.reverse();
    parts.join(&c.thousands)
}

/// A number with a fixed count of decimals and the user's decimal separator.
pub fn decimal(v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', &catalog().decimal)
}

/// A duration in seconds, to hundredths.
pub fn seconds(d: std::time::Duration) -> String {
    decimal(d.as_secs_f64(), 2)
}

/// A file size as Windows shows it ("1.23 MB"), in the Windows display language.
pub fn size(bytes: u64) -> String {
    use windows_sys::Win32::UI::Shell::{SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT, StrFormatByteSizeEx};
    let mut buf = [0u16; 64];
    let hr = unsafe { StrFormatByteSizeEx(bytes, SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT, buf.as_mut_ptr(), buf.len() as u32) };
    if hr < 0 { number(bytes) } else { from_wide(&buf) }
}

/// "3 minutes ago": how long ago a FILETIME was.
pub fn relative(ft: u64) -> String {
    let now = evtcore::time::now();
    let secs = now.saturating_sub(ft) / 10_000_000;
    match secs {
        0..=59 => t("time.justnow").to_string(),
        60..=3599 => tn("time.minutes", secs / 60, &[]),
        3600..=86399 => tn("time.hours", secs / 3600, &[]),
        86400..=2_591_999 => tn("time.days", secs / 86400, &[]),
        2_592_000..=31_535_999 => tn("time.months", secs / 2_592_000, &[]),
        _ => tn("time.years", secs / 31_536_000, &[]),
    }
}

// ---------------------------------------------------------------------------------------------
// Keys and menus
// ---------------------------------------------------------------------------------------------

/// A shortcut as the language writes it: "Ctrl+Shift+F" is "Strg+Umschalt+F" in German.
/// Key names are the `key.*` entries; letters and function keys stay as they are.
pub fn keys(spec: &str) -> String {
    spec.split('+').map(|k| lookup(&format!("key.{}", k.trim().to_ascii_lowercase())).unwrap_or(k.trim())).collect::<Vec<_>>().join("+")
}

/// A menu text and its access key. In the table, `&` comes before the access key ("E&xit",
/// or "終了(&X)" where the letter is not part of the word); `&&` is a literal ampersand.
pub fn access(key: &str) -> (String, Option<String>) {
    let text = t(key);
    let mut out = String::with_capacity(text.len());
    let mut access = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => out.push('&'),
            Some(k) => {
                if access.is_none() {
                    access = Some(k.to_uppercase().to_string());
                }
                out.push(k);
            }
            None => {}
        }
    }
    (out, access)
}

/// `access` for text with `{name}` values (filled in after the access key is taken out, so
/// an ampersand in a value stays as it is).
pub fn access_with(key: &str, args: &[(&str, &dyn Display)]) -> (String, Option<String>) {
    let (text, access) = access(key);
    (fill(&text, args), access)
}

/// The names of the standard event levels and the two audit results, by the class number the
/// app uses: 1 Critical, 2 Error, 3 Warning, 4 Information, 5 Verbose, 6 Audit Success,
/// 7 Audit Failure.
pub fn level(class: usize) -> &'static str {
    const KEYS: [&str; 8] = [
        "level.information",
        "level.critical",
        "level.error",
        "level.warning",
        "level.information",
        "level.verbose",
        "keyword.auditsuccess",
        "keyword.auditfailure",
    ];
    t(KEYS[class.min(7)])
}

// ---------------------------------------------------------------------------------------------
// XAML markup
// ---------------------------------------------------------------------------------------------

/// Fills `$(key)` in XAML markup with the key's text, escaped for an attribute value.
/// `$(key;name=value)` fills `{name}` too; a value named `key` is a shortcut, shown as the
/// language writes it: `$(toolbar.refresh.tip;key=F5)`.
pub fn xaml(markup: &str) -> String {
    let mut out = String::with_capacity(markup.len() + 512);
    let mut rest = markup;
    while let Some(i) = rest.find("$(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(end) = after.find(')') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let mut parts = after[..end].split(';');
        let key = parts.next().unwrap_or_default();
        let args: Vec<(&str, String)> =
            parts.filter_map(|p| p.split_once('=')).map(|(n, v)| (n, if n == "key" { keys(v) } else { v.to_string() })).collect();
        let dyn_args: Vec<(&str, &dyn Display)> = args.iter().map(|(n, v)| (*n, v as &dyn Display)).collect();
        out.push_str(&crate::xaml::esc(&tf(key, &dyn_args)));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_key(s: &str) -> bool {
        let mut parts = s.split('.');
        let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        // File names ("settings.ini") look like keys but are not.
        let file = s.rsplit('.').next().is_some_and(|last| ["ini", "tmp", "txt", "xml", "exe", "dll"].contains(&last));
        s.contains('.') && s.starts_with(|c: char| c.is_ascii_lowercase()) && parts.all(ok) && !file
    }

    fn placeholders(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            out.push(rest[i..i + j + 1].to_string());
            rest = &rest[i + j + 1..];
        }
        out.sort();
        out.dedup();
        out
    }

    /// Every string of the source text says, in a comment, where it is shown and what its
    /// values are: a translator sees the text without the app around it.
    #[test]
    fn every_string_has_a_translator_comment() {
        fn tables(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                if entry.path().is_dir() {
                    tables(&entry.path(), out);
                } else if entry.path().extension().is_some_and(|e| e == "resw") {
                    out.push(entry.path());
                }
            }
        }
        let mut files = Vec::new();
        tables(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Strings/", "en-US")), &mut files);
        assert!(files.len() > 1, "the source text and the visualisations' are read");
        let mut missing = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for entry in text.split("<data name=\"").skip(1) {
                let key = entry.split('"').next().unwrap_or_default();
                let entry = entry.split("</data>").next().unwrap_or_default();
                let comment = entry.split("<comment>").nth(1).and_then(|c| c.split("</comment>").next()).unwrap_or_default();
                if comment.trim().is_empty() {
                    missing.push(format!("{}: {key}", file.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        assert!(missing.is_empty(), "strings with no <comment> for the translator: {missing:?}");
    }
    /// Every key the code names (as a string literal or `$(key)` in markup) is in the table.
    #[test]
    fn keys_in_source_exist() {
        let english = parse(embedded(SOURCE_LANGUAGE).expect("en-US is embedded"));
        let has = |k: &str| english.contains_key(k) || english.contains_key(format!("{k}.other").as_str());
        let mut missing = Vec::new();
        // Every .rs and .xaml file under src, in its folders too.
        fn files(dir: &std::path::Path, out: &mut Vec<std::fs::DirEntry>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                if entry.path().is_dir() {
                    files(&entry.path(), out);
                } else if entry.path().extension().is_some_and(|e| e == "rs" || e == "xaml") {
                    out.push(entry);
                }
            }
        }
        let mut sources = Vec::new();
        files(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut sources);
        for entry in sources {
            let src = std::fs::read_to_string(entry.path()).unwrap();
            // Unit tests name files and other dotted text that are not keys.
            let src = src.split("#[cfg(test)]").next().unwrap_or_default();
            for piece in src.split('"').skip(1).step_by(2) {
                if is_key(piece) && !has(piece) {
                    missing.push(format!("{}: {piece}", entry.file_name().to_string_lossy()));
                }
            }
            let mut rest = src;
            while let Some(i) = rest.find("$(") {
                let key: String = rest[i + 2..].chars().take_while(|c| !matches!(c, ')' | ';')).collect();
                if is_key(&key) && !has(&key) {
                    missing.push(format!("{}: $({key})", entry.file_name().to_string_lossy()));
                }
                rest = &rest[i + 2..];
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "keys not in Strings/en-US/Resources.resw:\n{}", missing.join("\n"));
    }

    /// The engine's own strings are in the table too, with the same English text.
    #[test]
    fn engine_strings_are_in_the_table() {
        let english = parse(embedded(SOURCE_LANGUAGE).unwrap());
        for (key, text) in evtcore::text::STRINGS {
            assert_eq!(english.get(key).copied(), Some(*text), "{key}");
        }
    }

    /// Translations use only the values the English text has, and name only known keys.
    #[test]
    fn translations_match_the_source() {
        let english = parse(embedded(SOURCE_LANGUAGE).unwrap());
        for (tag, text) in LANGUAGES.iter().filter(|(t, _)| *t != SOURCE_LANGUAGE) {
            for (key, value) in parse(text) {
                let base = key.rsplit_once('.').map_or(key, |(b, _)| b);
                let source = english.get(key).or_else(|| english.get(format!("{base}.other").as_str()));
                let Some(source) = source else { panic!("{tag}: unknown key {key}") };
                let allowed = placeholders(source);
                for p in placeholders(value) {
                    assert!(allowed.contains(&p), "{tag}: {key} uses {p}, which the English text does not have");
                }
            }
        }
    }

    #[test]
    fn plural_forms() {
        assert_eq!(plural("en", 1), "one");
        assert_eq!(plural("en", 0), "other");
        assert_eq!(plural("fr", 0), "one");
        assert_eq!(plural("ru", 21), "one");
        assert_eq!(plural("ru", 3), "few");
        assert_eq!(plural("ru", 12), "many");
        assert_eq!(plural("pl", 22), "few");
        assert_eq!(plural("ar", 11), "many");
        assert_eq!(plural("ja", 1), "other");
    }

    #[test]
    fn pseudo_keeps_values_and_access_keys() {
        let p = pseudo("&Save {n} events");
        assert!(p.starts_with("[&S") && p.contains("{n}") && p.ends_with(']'), "{p}");
    }

    #[test]
    fn markup_is_filled_and_escaped() {
        let m = xaml(r#"<TextBlock Text="$(button.cancel)" />"#);
        assert!(m.contains(&crate::xaml::esc(t("button.cancel"))) && !m.contains("$("), "{m}");
    }
}
