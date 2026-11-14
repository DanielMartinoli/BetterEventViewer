//! Writing events to text formats: CSV and tab-separated text (as Event Viewer saves them),
//! JSON, and Event Viewer's copy-to-clipboard text.

use std::io::Write;
use std::sync::Arc;

use crate::query::EventRecord;
use crate::text::t;
use crate::time;
use crate::wevt::format_guid;

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// "Level,Date and Time,Source,Event ID,Task Category,Message" rows, like Event Viewer.
/// `sep` is ',' for CSV or '\t' for text.
pub fn write_table(out: &mut impl Write, events: &[&EventRecord], sep: char) -> std::io::Result<()> {
    let field = |s: &str| if sep == ',' { csv_field(s) } else { s.replace(['\t', '\r', '\n'], " ") };
    let sep_s = sep.to_string();
    out.write_all(b"\xEF\xBB\xBF")?;
    let header = ["col.level", "col.time", "col.source", "col.eventid", "col.task", "col.message"].map(|k| field(t(k)));
    write!(out, "{}\r\n", header.join(&sep_s))?;
    for e in events {
        let row = [
            field(&e.level_name),
            field(&time::display_local(e.time, false)),
            field(&e.provider),
            e.event_id.to_string(),
            field(&e.task_name),
            field(&e.message),
        ];
        write!(out, "{}\r\n", row.join(&sep_s))?;
    }
    Ok(())
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// One event as a JSON object.
pub fn json(e: &EventRecord) -> String {
    let opt = |s: &Option<Arc<str>>| s.as_deref().map_or("null".to_string(), json_str);
    let guid = |g: Option<u128>| g.map_or("null".to_string(), |g| json_str(&format_guid(g)));
    format!(
        concat!(
            "{{\"timeCreated\":{},\"recordId\":{},\"log\":{},\"source\":{},\"eventId\":{},\"level\":{},\"levelName\":{},",
            "\"task\":{},\"taskName\":{},\"opcode\":{},\"opcodeName\":{},\"keywords\":\"0x{:x}\",\"keywordNames\":{},",
            "\"computer\":{},\"user\":{},\"userSid\":{},\"processId\":{},\"threadId\":{},\"activityId\":{},",
            "\"relatedActivityId\":{},\"message\":{}}}"
        ),
        json_str(&time::iso8601(e.time)),
        e.record_id,
        json_str(&e.channel),
        json_str(&e.provider),
        e.event_id,
        e.level,
        json_str(&e.level_name),
        e.task,
        json_str(&e.task_name),
        e.opcode,
        json_str(&e.opcode_name),
        e.keywords,
        json_str(&e.keywords_name),
        json_str(&e.computer),
        opt(&e.user),
        opt(&e.user_sid),
        e.pid,
        e.tid,
        guid(e.activity),
        guid(e.related),
        json_str(&e.message)
    )
}

pub fn write_json(out: &mut impl Write, events: &[&EventRecord]) -> std::io::Result<()> {
    out.write_all(b"[\n")?;
    for (i, e) in events.iter().enumerate() {
        out.write_all(b"  ")?;
        out.write_all(json(e).as_bytes())?;
        out.write_all(if i + 1 < events.len() { b",\n" } else { b"\n" })?;
    }
    out.write_all(b"]\n")
}

/// The text Event Viewer's Copy command produces: the General fields, then the event XML.
pub fn details_text(e: &EventRecord, xml: Option<&str>) -> String {
    let label = |key: &str| crate::text::tf("export.label", &[("label", t(key))]);
    let fields: [(String, String); 9] = [
        (label("export.log"), e.channel.to_string()),
        (label("export.source"), e.provider.to_string()),
        (label("export.date"), time::display_local(e.time, false)),
        (label("export.eventid"), e.event_id.to_string()),
        (label("export.task"), e.task_name.to_string()),
        (label("export.level"), e.level_name.to_string()),
        (label("export.keywords"), e.keywords_name.to_string()),
        (label("export.user"), e.user.as_deref().unwrap_or(t("value.na")).to_string()),
        (label("export.computer"), e.computer.to_string()),
    ];
    // The values line up after the longest label, whatever the language.
    let width = fields.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0) + 1;
    let mut s = String::new();
    for (l, v) in &fields {
        let pad = width - l.chars().count();
        s.push_str(&format!("{l}{}{v}\r\n", " ".repeat(pad)));
    }
    s.push_str(&format!("{}\r\n{}\r\n", label("export.description"), e.message.replace("\r\n", "\n").replace('\n', "\r\n")));
    if let Some(x) = xml {
        s.push_str(&label("export.xml"));
        s.push_str("\r\n");
        s.push_str(&crate::xml::pretty(x).replace('\n', "\r\n"));
    }
    s
}
