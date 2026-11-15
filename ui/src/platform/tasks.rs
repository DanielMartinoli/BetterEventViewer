//! Scheduled tasks triggered by events ("Attach Task To This Event"), created with the
//! system's own schtasks.exe from a Task Scheduler XML definition. Tasks go in the
//! "Event Viewer Tasks" folder of Task Scheduler, as the Windows Event Viewer puts them, and
//! run as the signed-in user while they are signed in.

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

/// The Task Scheduler folder for tasks attached to events.
pub const FOLDER: &str = r"\Event Viewer Tasks";

/// What starts the task: every event in a log, or the events of one source and ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventTrigger {
    pub log: String,
    pub source: Option<String>,
    pub event_id: Option<u32>,
}

/// The program the task runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Action {
    pub program: String,
    pub arguments: String,
    pub start_in: String,
}

fn escape(s: &str) -> String {
    evtcore::xml::escape(s)
}

/// An XPath string literal: in apostrophes, or in quotes when it has an apostrophe.
fn literal(s: &str) -> String {
    if s.contains('\'') { format!("\"{}\"", s.replace('"', "")) } else { format!("'{s}'") }
}

impl EventTrigger {
    /// The event query of the trigger, as a QueryList.
    pub fn query(&self) -> String {
        let mut conditions = Vec::new();
        if let Some(s) = &self.source {
            conditions.push(format!("Provider[@Name={}]", literal(s)));
        }
        if let Some(id) = self.event_id {
            conditions.push(format!("EventID={id}"));
        }
        let select = if conditions.is_empty() { "*".to_string() } else { format!("*[System[{}]]", conditions.join(" and ")) };
        let log = escape(&self.log);
        format!(r#"<QueryList><Query Id="0" Path="{log}"><Select Path="{log}">{}</Select></Query></QueryList>"#, escape(&select))
    }

    /// The task name the Windows Event Viewer suggests: "Log_Source_ID", or the log alone.
    pub fn default_name(&self) -> String {
        let mut parts = vec![self.log.clone()];
        parts.extend(self.source.clone());
        parts.extend(self.event_id.map(|i| i.to_string()));
        clean_name(&parts.join("_"))
    }
}

/// A task name with the characters Task Scheduler does not allow replaced.
pub fn clean_name(name: &str) -> String {
    name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect::<String>().trim().to_string()
}

/// The task's definition, in Task Scheduler's XML schema (version 1.2).
pub fn task_xml(name: &str, description: &str, trigger: &EventTrigger, action: &Action) -> String {
    let optional =
        |tag: &str, value: &str| if value.trim().is_empty() { String::new() } else { format!("<{tag}>{}</{tag}>", escape(value.trim())) };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    {description}
    <URI>{uri}</URI>
  </RegistrationInfo>
  <Triggers>
    <EventTrigger>
      <Enabled>true</Enabled>
      <Subscription>{subscription}</Subscription>
    </EventTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT72H</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      {arguments}
      {start_in}
    </Exec>
  </Actions>
</Task>
"#,
        description = optional("Description", description),
        uri = escape(&format!(r"{FOLDER}\{name}")),
        subscription = escape(&trigger.query()),
        command = escape(action.program.trim()),
        arguments = optional("Arguments", &action.arguments),
        start_in = optional("WorkingDirectory", &action.start_in),
    )
}

fn schtasks() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    root.join(r"System32\schtasks.exe")
}

/// Runs schtasks.exe without a console window; Ok with its output, or Err with its message.
fn run(args: &[&std::ffi::OsStr]) -> Result<String, String> {
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let out =
        Command::new(schtasks()).args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    let text = |b: &[u8]| oem_text(b).trim().to_string();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        let message = text(&out.stderr);
        Err(if message.is_empty() { text(&out.stdout) } else { message })
    }
}

/// Console output is in the OEM code page.
pub fn oem_text(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};
    if bytes.is_empty() {
        return String::new();
    }
    unsafe {
        let n = MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; n as usize];
        MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), bytes.len() as i32, wide.as_mut_ptr(), n);
        String::from_utf16_lossy(&wide)
    }
}

/// True when the folder already has a task of this name.
pub fn exists(name: &str) -> bool {
    let tn = format!(r"{FOLDER}\{name}");
    run(&["/Query".as_ref(), "/TN".as_ref(), tn.as_ref()]).is_ok()
}

/// Creates the task (it fails rather than replace a task of the same name). Blocks: call it
/// from a background thread.
pub fn create(name: &str, description: &str, trigger: &EventTrigger, action: &Action) -> Result<(), String> {
    if exists(name) {
        return Err(tr!("task.error.exists", name = name));
    }
    // schtasks reads the definition from a file, in UTF-16 with a byte order mark.
    let file = std::env::temp_dir().join(format!("BetterEventViewer-task-{}.xml", std::process::id()));
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(task_xml(name, description, trigger, action).encode_utf16().flat_map(|u| u.to_le_bytes()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let tn = format!(r"{FOLDER}\{name}");
    let result = run(&["/Create".as_ref(), "/TN".as_ref(), tn.as_ref(), "/XML".as_ref(), file.as_os_str()]);
    let _ = std::fs::remove_file(&file);
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trigger_query_names_the_log_source_and_id() {
        let t = EventTrigger { log: "System".into(), source: Some("Service Control Manager".into()), event_id: Some(7036) };
        assert_eq!(
            t.query(),
            r#"<QueryList><Query Id="0" Path="System"><Select Path="System">*[System[Provider[@Name=&apos;Service Control Manager&apos;] and EventID=7036]]</Select></Query></QueryList>"#
        );
        assert_eq!(t.default_name(), "System_Service Control Manager_7036");
        let all = EventTrigger { log: "Microsoft-Windows-Kernel-Power/Thermal-Operational".into(), source: None, event_id: None };
        assert!(all.query().contains(">*</Select>"));
        assert_eq!(all.default_name(), "Microsoft-Windows-Kernel-Power-Thermal-Operational");
    }

    #[test]
    fn the_task_xml_is_well_formed_and_escaped() {
        let t = EventTrigger { log: "Application".into(), source: Some("O'Brien & Co".into()), event_id: Some(1) };
        let a = Action { program: r"C:\Tools\notify.exe".into(), arguments: "--event <1>".into(), start_in: String::new() };
        let x = task_xml("Notify", "", &t, &a);
        let root = evtcore::xml::parse(&x).expect("well-formed");
        assert_eq!(
            root.child("RegistrationInfo").and_then(|r| r.child("URI")).map(|u| u.all_text()),
            Some(r"\Event Viewer Tasks\Notify".into())
        );
        assert!(root.child("RegistrationInfo").and_then(|r| r.child("Description")).is_none(), "an empty description is left out");
        let exec = root.child("Actions").and_then(|a| a.child("Exec")).unwrap();
        assert_eq!(exec.child("Arguments").map(|a| a.all_text()), Some("--event <1>".into()));
        assert!(exec.child("WorkingDirectory").is_none());
        // The subscription is a QueryList, as text: parsing the text gives back the query.
        let sub = root.child("Triggers").and_then(|t| t.child("EventTrigger")).and_then(|t| t.child("Subscription")).unwrap().all_text();
        let query = evtcore::xml::parse(&sub).expect("the subscription is a QueryList");
        assert_eq!(
            query.child("Query").and_then(|q| q.child("Select")).map(|s| s.all_text()),
            Some("*[System[Provider[@Name=\"O'Brien & Co\"] and EventID=1]]".into())
        );
    }

    #[test]
    fn names_lose_the_characters_task_scheduler_refuses() {
        assert_eq!(clean_name(r#"a\b/c:d*e?f"g<h>i|j"#), "a-b-c-d-e-f-g-h-i-j");
    }
}
