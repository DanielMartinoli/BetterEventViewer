//! The AI insights trial (docs/specs/ai-insights.md, "The trial"): asks Windows' language model
//! about every item of a set (`tools/ai-trial/make-set.ps1`) with the app's own instructions,
//! and writes each answer, how long it took and why there was none, for people to judge.
//!
//! `BetterEventViewer.exe /ai-trial:<set folder>`, in the Dev package (or a debug build, with
//! the stand-in model): no window opens; the answers go to `<set folder>-answers` (or
//! `-answers-elevated` when run as administrator), and a message says when it is done. The set
//! is synthetic, so the answers can be kept in the repository.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::ai;
use crate::platform;

/// The set folder, when the command line asks for the trial.
pub fn requested() -> Option<PathBuf> {
    std::env::args().skip(1).find_map(|a| {
        let (switch, rest) = a.split_at_checked(10)?;
        switch.eq_ignore_ascii_case("/ai-trial:").then(|| PathBuf::from(rest.trim_matches('"')))
    })
}

/// Whether this copy may run the trial: the Dev package (not the Store's), or a debug build.
fn allowed() -> bool {
    cfg!(debug_assertions) || platform::package_family_name().is_some_and(|f| f.starts_with("BetterEventViewer_"))
}

/// One item of the set: its file's header lines, then the text given to the model.
struct Item {
    id: String,
    kind: String,
    group: String,
    source: String,
    text: String,
}

fn read_item(path: &Path) -> Option<Item> {
    let file = std::fs::read_to_string(path).ok()?.replace("\r\n", "\n");
    let (header, text) = file.split_once("\n\n")?;
    let field = |name: &str| header.lines().find_map(|l| l.strip_prefix(&format!("{name}: "))).unwrap_or_default().to_string();
    Some(Item {
        id: path.file_stem()?.to_string_lossy().into_owned(),
        kind: field("kind"),
        group: field("group"),
        source: field("source"),
        text: text.trim_end().to_string(),
    })
}

/// The model's instructions with the item's text, as Summarise or Explain would give them.
fn prompt(item: &Item) -> String {
    if item.kind == "page" { tr!("ai.prompt.page", page = item.text) } else { tr!("ai.prompt.event", event = item.text) }
}

/// Runs the trial and says so when it is done. Called instead of starting the window.
pub fn run(set: &Path) {
    if !allowed() {
        crate::log("AI trial: only the Dev package runs it");
        return;
    }
    let elevated = platform::is_elevated();
    let name = set.file_name().map_or("set".into(), |n| n.to_string_lossy().into_owned());
    let out = set.with_file_name(format!("{name}-answers{}", if elevated { "-elevated" } else { "" }));
    // (On a thread of its own, in the multithreaded apartment: the main thread is single-
    // threaded and pumps no messages, so the model's progress could not reach it.)
    let worker = {
        let set = set.to_path_buf();
        std::thread::spawn(move || {
            use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            trial(&set, &out, elevated)
        })
    };
    let message = match worker.join() {
        Ok(Ok(summary)) => summary,
        Ok(Err(why)) => format!("The AI trial stopped: {why}"),
        Err(_) => "The AI trial stopped: it failed (see BetterEventViewer.log)".into(),
    };
    crate::log(&format!("AI trial: {message}"));
    show(&message);
}

fn trial(set: &Path, out: &Path, elevated: bool) -> Result<String, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(set)
        .map_err(|e| format!("{}: {e}", set.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    let items: Vec<Item> = files.iter().filter_map(|p| read_item(p)).collect();
    if items.is_empty() {
        return Err(format!("{} has no items", set.display()));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;

    // What the run was: no names, nothing of the computer but Windows' build and the model's state.
    let model_state = || ai::language_model_state().map_or_else(|e| e, |s| format!("{s:?}"));
    let mut run = String::new();
    let _ = writeln!(run, "BetterEventViewer {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(run, "Windows build: {}", windows_build());
    let _ = writeln!(run, "Language: {}", crate::strings::language());
    let _ = writeln!(run, "Elevated: {}", if elevated { "yes" } else { "no" });
    let _ = writeln!(run, "Items: {}", items.len());
    let _ = writeln!(run, "Model: {}", model_state());
    write(&out.join("run.txt"), &run)?;

    let mut table = String::from("id\tkind\tgroup\toutcome\tprompt chars\tusable chars\tanswer chars\tmark chars\tfirst text ms\tms\n");
    // (Nobody is asked here: whoever runs the trial wants the model started.)
    ai::allow_when_not_ready();
    let (mut answered, mut refused) = (0, 0);
    for item in &items {
        let prompt = prompt(item);
        let usable = ai::usable_length(&prompt);
        let started = Instant::now();
        let first = std::sync::Arc::new(std::sync::OnceLock::new());
        let written = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let result = {
            let (first, written) = (first.clone(), written.clone());
            ai::generate(&prompt, &AtomicBool::new(false), move |text| {
                let _ = first.set(started.elapsed().as_millis());
                *written.lock().unwrap() = text.to_string();
            })
        };
        let ms = started.elapsed().as_millis();
        let first = first.get().map_or(String::new(), |ms| ms.to_string());
        let usable = usable.map_or(String::new(), |n| n.to_string());
        let (outcome, answer, raw) = match &result {
            Ok(raw) => {
                answered += 1;
                ("answer".to_string(), ai::visible(raw), raw.clone())
            }
            Err(why) => {
                refused += 1;
                (format!("{why:?}"), String::new(), String::new())
            }
        };
        let mark = raw.chars().count().saturating_sub(answer.chars().count());
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{usable}\t{}\t{mark}\t{first}\t{ms}",
            item.id,
            item.kind,
            item.group,
            outcome,
            prompt.chars().count(),
            answer.chars().count()
        );

        let mut md = String::new();
        let _ = writeln!(md, "# {}\n", item.id);
        let _ = writeln!(md, "- Kind: {} ({})", item.kind, item.group);
        let _ = writeln!(md, "- From: {}", item.source);
        let _ = writeln!(md, "- Outcome: {outcome}");
        let _ = writeln!(
            md,
            "- Prompt: {} characters; the model reads {}",
            prompt.chars().count(),
            if usable.is_empty() { "?".into() } else { usable.clone() }
        );
        let _ = writeln!(md, "- Time: {ms} ms{}", if first.is_empty() { String::new() } else { format!(", first text after {first} ms") });
        let _ = writeln!(md, "- Invisible mark: {mark} characters");
        let _ = writeln!(md, "\n## Answer\n\n{}\n", if answer.is_empty() { "(none)" } else { &answer });
        let _ = writeln!(md, "## What the model was given\n\n```text\n{prompt}\n```");
        // (An answer the app wouldn't show, for seeing what went wrong.)
        let written = ai::visible(&written.lock().unwrap());
        if result.is_err() && !written.is_empty() {
            let _ = writeln!(md, "\n## What it had written\n\n{written}");
        }
        write(&out.join(format!("{}.md", item.id)), &md)?;
        write(&out.join("results.tsv"), &table)?;
    }
    // (Windows has said NotReady at the start of a run whose items were all answered.)
    let _ = writeln!(run, "Model afterwards: {}", model_state());
    write(&out.join("run.txt"), &run)?;
    Ok(format!("{answered} answers and {refused} refusals for {} items, in {}", items.len(), out.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Windows' build number and revision (Insider builds differ in what the model does).
fn windows_build() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let mut build = [0u16; 32];
    let mut size = (build.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            wide("CurrentBuildNumber").as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            build.as_mut_ptr().cast(),
            &mut size,
        )
    } == 0;
    if !ok {
        return "?".into();
    }
    let build = String::from_utf16_lossy(&build[..(size as usize / 2).saturating_sub(1)]);
    let (mut revision, mut size) = (0u32, 4u32);
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            wide("UBR").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut revision as *mut u32).cast(),
            &mut size,
        )
    } == 0;
    if ok { format!("{build}.{revision}") } else { build }
}

/// Says the trial is done (there is no window to say it in).
fn show(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
    let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
    let caption: Vec<u16> = "BetterEventViewer AI trial".encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}
