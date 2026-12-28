//! Tests of the visualisation engine, over event XML written for them, and of every
//! definition that ships with the app.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::definition::{Definition, VOCABULARY};
use super::event::{Context, Event, Value};
use super::model::{Item, TableModel, build, build_with};
use super::rows::Rows;
use super::{Label, Tone};
use crate::xml;

fn key(k: &str) -> String {
    // The app's list pattern, which names flags with; any other key in brackets.
    if k == "visual.list" { "{list}, {item}".to_string() } else { format!("[{k}]") }
}

/// An event's XML: its ID, level, the second it was logged at, and its data.
fn event(id: u32, level: u8, second: u32, data: &[(&str, &str)]) -> Event {
    let data: String = data.iter().map(|(n, v)| format!("<Data Name='{n}'>{v}</Data>")).collect();
    let xml = format!(
        "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Test'/>\
         <EventID>{id}</EventID><Level>{level}</Level><TimeCreated SystemTime='2026-01-01T00:{:02}:{:02}.000Z'/>\
         <EventRecordID>{second}</EventRecordID><Correlation ActivityID='{{A}}'/><Execution ProcessID='7' ThreadID='8'/>\
         <Channel>Test/Operational</Channel><Computer>pc</Computer></System><EventData>{data}</EventData></Event>",
        second / 60,
        second % 60
    );
    Event::parse(&xml).expect("the test event")
}

const LOOKUPS: &str = r#"<Visualisation name="$(name)">
  <AppliesTo channel="Test/*" />
  <Events ids="1-3" />
  <Field name="Name" data="QueryName, Host" />
  <Field name="Status" data="Status" as="win32">
    <Value is="0" tone="good" />
    <Value is="5, 0x57" text="$(refused)" tone="info" />
    <Otherwise tone="bad" />
  </Field>
  <Field name="Step" of="EventID">
    <Value is="2" text="$(asked)" />
  </Field>
  <Spans name="Lookups" start="1" end="3" key="Name" include="Name" tone="Status" unfinished="warning" />
  <Groups name="Names" of="Lookups" by="Name">
    <Count name="Lookups" />
    <Count name="Failed" tone="bad" />
    <Max name="Slowest" field="Duration" />
    <Last name="LastSeen" field="Start" />
  </Groups>
  <Page>
    <Tiles>
      <Tile label="$(names)" icon="globe" count="Names" />
      <Tile label="$(failed)" count="Lookups" tone="bad" />
    </Tiles>
    <Table of="Names" sort="Failed desc, Lookups desc">
      <Column field="Name" label="$(col.name)" />
      <Column field="Lookups" label="$(col.lookups)" />
      <Column field="Failed" label="$(failed)" />
      <Row sort="Start desc">
        <Column field="Start" />
        <Column field="Status" />
        <Row>
          <Column field="Step" />
        </Row>
      </Row>
    </Table>
  </Page>
</Visualisation>"#;

fn lookups() -> Vec<Event> {
    vec![
        event(1, 4, 1, &[("QueryName", "a.example")]),
        event(1, 4, 2, &[("QueryName", "b.example")]),
        event(2, 4, 3, &[("Host", "A.EXAMPLE")]),
        event(2, 4, 4, &[("QueryName", "b.example")]),
        event(3, 4, 5, &[("QueryName", "a.example"), ("Status", "0")]),
        event(3, 4, 9, &[("QueryName", "b.example"), ("Status", "9003")]),
        event(1, 4, 10, &[("QueryName", "a.example")]),
        event(3, 4, 11, &[("QueryName", "a.example"), ("Status", "87")]),
        event(1, 4, 12, &[("QueryName", "c.example")]),
        event(3, 4, 13, &[("QueryName", "never.started"), ("Status", "0")]),
    ]
}

fn table(item: &Item) -> &TableModel {
    match item {
        Item::Table(t) => t,
        other => panic!("not a table: {other:?}"),
    }
}

#[test]
fn spans_pair_starts_and_ends_by_key() {
    let def = Definition::parse(LOOKUPS).unwrap();
    let events = lookups();
    let rows = Rows::new(&def, &events, &key);
    // a (ok), b (failed), a again (refused: info), c (never ended). The end with no start is dropped.
    assert_eq!(rows.len("Lookups"), 4);
    let tones: Vec<Tone> = (0..4).map(|i| rows.tone("Lookups", i)).collect();
    assert_eq!(tones, [Tone::Good, Tone::Bad, Tone::Info, Tone::Warning]);
    // Overlapping spans each get the events with their own name, whatever its case or field.
    assert_eq!(rows.detail("Lookups", 0), [2]);
    assert_eq!(rows.detail("Lookups", 1), [3]);
    assert_eq!(rows.cell("Lookups", 0, "Duration").value, Value::Duration(4 * 10_000_000));
    assert_eq!(rows.cell("Lookups", 3, "End").value, Value::Empty);
    assert_eq!(rows.cell("Lookups", 3, "Duration").value, Value::Empty);
    // A span's fields come from its end event, else its start event.
    assert_eq!(rows.cell("Lookups", 1, "Status").value, Value::Number(9003));
    assert_eq!(rows.cell("Lookups", 3, "Name").value, Value::Text("c.example".into()));
}

#[test]
fn values_get_their_names_and_tones() {
    let def = Definition::parse(LOOKUPS).unwrap();
    let events = lookups();
    let rows = Rows::new(&def, &events, &key);
    let refused = rows.cell("Lookups", 2, "Status");
    assert_eq!((refused.text.as_deref(), refused.tone), (Some("[refused]"), Some(Tone::Info)));
    // A field of another field names that field's values.
    assert_eq!(rows.cell("events", 2, "Step").text.as_deref(), Some("[asked]"));
    assert_eq!(rows.cell("events", 0, "Step").text, None);
    // A code with no name has Windows' text for it, and Otherwise's tone.
    let failed = rows.cell("Lookups", 1, "Status");
    assert!(failed.text.is_some_and(|t| !t.is_empty()) && failed.hex);
    assert_eq!(failed.tone, Some(Tone::Bad));
    // Every event has its system fields.
    assert_eq!(rows.cell("events", 0, "ProcessID").value, Value::Number(7));
    assert_eq!(rows.cell("events", 0, "Log").value, Value::Text("Test/Operational".into()));
}

#[test]
fn values_can_be_named_by_what_they_contain() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="By" data="CallingProcess">
    <Value is="powershell.exe" text="shell" />
    <Value contains="EntAppSvc, InstallService" text="service" tone="good" />
    <Otherwise text="other" />
  </Field>
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let events = vec![
        event(1, 4, 1, &[("CallingProcess", "svchost.exe,EntAppSvc,StateRepository")]),
        event(1, 4, 2, &[("CallingProcess", "svchost.exe,installservice")]),
        event(1, 4, 3, &[("CallingProcess", "PowerShell.exe")]),
        event(1, 4, 4, &[("CallingProcess", "svchost.exe,AppReadiness")]),
    ];
    let rows = Rows::new(&def, &events, &key);
    let named = |i: usize| {
        let c = rows.cell("events", i, "By");
        (c.text, c.tone)
    };
    // Any of the texts, in either case, anywhere in the value; the value itself is kept.
    assert_eq!(named(0), (Some("service".into()), Some(Tone::Good)));
    assert_eq!(named(1), (Some("service".into()), Some(Tone::Good)));
    assert_eq!(named(2), (Some("shell".into()), None));
    assert_eq!(named(3), (Some("other".into()), None));
    assert_eq!(rows.cell("events", 0, "By").value, Value::Text("svchost.exe,EntAppSvc,StateRepository".into()));
    for (bad, says) in [
        (r#"<Value text="x" />"#, "needs is="),
        (r#"<Value is="a" contains="b" text="x" />"#, "needs is="),
        (r#"<Value contains=" , " text="x" />"#, "names no value"),
    ] {
        let source = format!(r#"<Visualisation name="x"><AppliesTo channel="a" /><Field name="A" data="x">{bad}</Field></Visualisation>"#);
        let e = Definition::parse(&source).unwrap_err();
        assert!(e.message.contains(says), "{bad}: {}", e.message);
    }
}

#[test]
fn data_without_names_is_read_by_its_place() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Product" data="%1" />
  <Field name="Status" data="%4" as="win32" />
  <Field name="Missing" data="%9" />
  <Field name="Named" data="Version, %2" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // A classic source's data: values with no names, as Windows Installer logs them.
    let events = vec![event(1033, 4, 1, &[("", "Sample App"), ("", "1.2.0"), ("", "1033"), ("", "1603"), ("", "Sample Co")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 0, "Product").value, Value::Text("Sample App".into()));
    assert_eq!(rows.cell("events", 0, "Status").value, Value::Number(1603));
    assert!(rows.cell("events", 0, "Missing").is_empty());
    assert_eq!(rows.cell("events", 0, "Named").value, Value::Text("1.2.0".into()));
}

#[test]
fn an_event_can_take_its_tone_from_its_fields() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Events tone="Status" />
  <Field name="Product" data="%1" />
  <Field name="Status" data="%4" as="win32">
    <Value is="0" tone="good" />
    <Value is="3010" tone="warning" />
    <Otherwise tone="bad" />
  </Field>
  <Groups name="Products" of="events" by="Product" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // Windows Installer logs every install as information, whether it worked or not.
    let msi = |n, product, status| event(1033, 4, n, &[("", product), ("", "1.0"), ("", "1033"), ("", status)]);
    let events = vec![msi(1, "Reader", "0"), msi(2, "Agent", "1603"), msi(3, "Tool", "3010"), event(1, 2, 4, &[])];
    let rows = Rows::new(&def, &events, &key);
    let tones: Vec<Tone> = (0..4).map(|i| rows.tone("events", i)).collect();
    // An event without the field (an error, by its level) is information.
    assert_eq!(tones, [Tone::Good, Tone::Bad, Tone::Warning, Tone::Info]);
    assert_eq!(rows.tone("Products", 1), Tone::Bad);

    let unknown = Definition::parse(
        r#"<Visualisation name="x"><AppliesTo channel="T" /><Events tone="Nope" /><Page><Table of="events"><Column field="Time" label="t" /></Table></Page></Visualisation>"#,
    );
    assert!(unknown.unwrap_err().to_string().contains("Nope"));
}

#[test]
fn codes_written_as_signed_numbers_are_the_same_codes() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Error" data="Error" pick="%%{}, {}" as="hresult" />
  <Field name="Count" data="Error" pick="%%{}, {}" as="number" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // As the Service Control Manager writes a service's own error: "%%" and a signed number.
    let events = vec![event(7024, 2, 1, &[("Error", "%%-2147418113")]), event(7024, 2, 2, &[("Error", "-5")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 0, "Error").value, Value::Number(0x8000_FFFF));
    assert!(rows.cell("events", 0, "Error").hex);
    // A number that isn't a code keeps its sign.
    assert_eq!(rows.cell("events", 1, "Count").value, Value::Number(-5));
}

#[test]
fn an_address_in_a_number_is_shown_as_the_address() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Address" data="Address" as="ipv4" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // As the DHCP client writes one (192.168.1.23); one written as text stays as it is.
    let events = vec![event(1000, 4, 1, &[("Address", "385984704")]), event(1000, 4, 2, &[("Address", "192.0.2.1")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 0, "Address").value, Value::Text("192.168.1.23".into()));
    assert_eq!(rows.cell("events", 1, "Address").value, Value::Text("192.0.2.1".into()));
}

#[test]
fn an_address_in_bytes_is_shown_as_the_address() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Address" data="Address" as="ipv6" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // Binary data as Windows writes it: 16 bytes in hex. Anything else stays as it is.
    let events =
        vec![event(51061, 2, 1, &[("Address", "FE80000000000000025A11FFFE223344")]), event(51061, 2, 2, &[("Address", "2001:db8::1")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 0, "Address").value, Value::Text("fe80::25a:11ff:fe22:3344".into()));
    assert_eq!(rows.cell("events", 1, "Address").value, Value::Text("2001:db8::1".into()));
}

#[test]
fn an_event_windows_could_not_lay_out_is_read_by_place() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Service" data="param1, %1" />
  <Field name="Now" data="param3, %3" />
  <Field name="Key" data="param4, %4" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // As Windows gives such an event: no EventData, the bytes as written. Four strings, the
    // second one empty: "Sample Agent", "", "disabled", "SampleAgent".
    let hex: String = "Sample Agent\0\0disabled\0SampleAgent\0".encode_utf16().map(|u| format!("{:02X}{:02X}", u & 0xFF, u >> 8)).collect();
    let xml = format!(
        "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Test'/>\
         <EventID>7040</EventID><Level>4</Level><TimeCreated SystemTime='2026-01-01T00:00:01.000Z'/>\
         <EventRecordID>1</EventRecordID><Channel>Test/Operational</Channel><Computer>pc</Computer></System>\
         <ProcessingErrorData><ErrorCode>13</ErrorCode><DataItemName></DataItemName><EventPayload>{hex}</EventPayload></ProcessingErrorData></Event>"
    );
    let events = vec![Event::parse(&xml).unwrap(), event(7040, 4, 2, &[("param1", "Sample Viewer"), ("param3", "auto start")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 0, "Service").value, Value::Text("Sample Agent".into()));
    assert_eq!(rows.cell("events", 0, "Now").value, Value::Text("disabled".into()));
    assert_eq!(rows.cell("events", 0, "Key").value, Value::Text("SampleAgent".into()));
    // An event with its data is read by name, as ever.
    assert_eq!(rows.cell("events", 1, "Service").value, Value::Text("Sample Viewer".into()));
    // Bytes that aren't text in pairs are left alone.
    let odd = xml.replace(&hex, "ABC");
    assert!(Event::parse(&odd).unwrap().data("%1").is_none());
}

#[test]
fn a_definition_gives_windows_a_query_for_its_events() {
    let query = |events: &str, since: u64| {
        let xml = format!(
            r#"<Visualisation name="x"><AppliesTo channel="Test/*" />{events}
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page></Visualisation>"#
        );
        Definition::parse(&xml).unwrap().events.xpath(since)
    };
    // IDs that touch are one range; a time is the oldest wanted.
    assert_eq!(query(r#"<Events ids="7,3-5,6,20" />"#, 0).as_deref(), Some("*[System[((EventID>=3 and EventID<=7) or EventID=20)]]"));
    let since = crate::time::parse_iso8601("2026-01-02T03:04:05Z").unwrap();
    assert_eq!(query("", since).as_deref(), Some("*[System[TimeCreated[@SystemTime>='2026-01-02T03:04:05.0000000Z']]]"));
    // Every source's IDs, unless one takes all of its provider's events.
    let sources = |second: &str| format!(r#"<Events><From provider="A" ids="1,2" /><From provider="B" {second}/></Events>"#);
    assert_eq!(query(&sources(r#"ids="2-3" "#), 0).as_deref(), Some("*[System[((EventID>=1 and EventID<=3))]]"));
    assert_eq!(query(&sources(""), 0), None);
    // Nothing to narrow by.
    assert_eq!(query("", 0), None);
}

#[test]
fn from_pairs_providers_with_their_own_ids() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Events levels="error, information">
    <From provider="Crashes" ids="1000" />
    <From provider="Runtime" ids="1023-1026" />
    <From provider="Everything" />
  </Events>
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let from = |provider: &str, id: u32, level: u8| Event { provider: provider.to_string(), ..event(id, level, 1, &[]) };
    // Another provider's event with the same ID isn't one of them.
    assert!(def.events.wants(&from("crashes", 1000, 2)));
    assert!(!def.events.wants(&from("Runtime", 1000, 4)));
    assert!(def.events.wants(&from("Runtime", 1026, 2)));
    assert!(!def.events.wants(&from("Crashes", 1026, 2)));
    // A provider without IDs: all of its events; and the other settings still hold.
    assert!(def.events.wants(&from("Everything", 7, 4)));
    assert!(!def.events.wants(&from("Everything", 7, 3)));
    assert!(!def.events.wants(&from("Other", 1000, 2)));
    // A From needs its provider.
    let bad = r#"<Visualisation name="x"><AppliesTo channel="T" /><Events><From ids="1" /></Events><Page /></Visualisation>"#;
    assert!(Definition::parse(bad).unwrap_err().to_string().contains("needs provider"));
}

#[test]
fn pick_keeps_a_part_of_a_value() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Path" data="Path" />
  <Field name="Area" of="Path" pick="*/Config/{}/*" />
  <Field name="Item" of="Path" pick="*/Items/{}/*, */Others/{}" />
  <Field name="Name" data="Package" pick="{}_*" />
  <Field name="Version" data="Package" pick="*_{}_*" as="text" />
  <Field name="App" data="Text" pick="Application: {} *" />
  <Field name="Server" data="Server" pick="{},,0x* (*, {} (*, {},,0x*, {}" />
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let events = vec![
        event(
            1,
            4,
            1,
            &[
                ("Path", "./Device/Vendor/Config/Camera/AllowCamera"),
                ("Package", "Sample.App_1.2.0.0_neutral__abc"),
                ("Text", "Application: sample.exe&#13;&#10;Framework Version: v4.0"),
            ],
        ),
        event(
            1,
            4,
            2,
            &[("Path", "./device/vendor/config/Camera/x/y"), ("Server", "time.windows.com,0x9 (ntp.m|0x9|0.0.0.0:123->192.0.2.1:123)")],
        ),
        event(1, 4, 3, &[("Path", "./A/Others/Thing"), ("Server", "time.windows.com,0x9")]),
        event(1, 4, 4, &[("Path", "./A/Items/One/Two"), ("Package", "NoUnderscore"), ("Server", "VM IC Time Provider")]),
        event(1, 4, 5, &[("Path", "./A/Config//Empty")]),
    ];
    let rows = Rows::new(&def, &events, &key);
    let text = |i: usize, f: &str| match rows.cell("events", i, f).value {
        Value::Text(t) => Some(t),
        Value::Empty => None,
        other => panic!("{other:?}"),
    };
    // The kept part, as little as it can be; text matched in either case.
    assert_eq!(text(0, "Area").as_deref(), Some("Camera"));
    assert_eq!(text(1, "Area").as_deref(), Some("Camera"));
    assert_eq!(text(0, "Name").as_deref(), Some("Sample.App"));
    assert_eq!(text(0, "Version").as_deref(), Some("1.2.0.0"));
    // A space matches any white space, a line break too.
    assert_eq!(text(0, "App").as_deref(), Some("sample.exe"));
    // The first pattern that matches; none matching (or an empty part) is no value.
    assert_eq!(text(2, "Item").as_deref(), Some("Thing"));
    assert_eq!(text(3, "Item").as_deref(), Some("One"));
    assert_eq!(text(0, "Item"), None);
    assert_eq!(text(3, "Name"), None);
    assert_eq!(text(4, "Area"), None);
    // A comma written twice is a comma in a pattern; one is between patterns.
    assert_eq!(text(1, "Server").as_deref(), Some("time.windows.com"));
    assert_eq!(text(2, "Server").as_deref(), Some("time.windows.com"));
    assert_eq!(text(3, "Server").as_deref(), Some("VM IC Time Provider"));
    let bad = r#"<Visualisation name="x"><AppliesTo channel="a" /><Field name="A" data="x" pick="*/{}/{}" /></Visualisation>"#;
    assert!(Definition::parse(bad).unwrap_err().message.contains("is not a pattern"));
}

#[test]
fn flags_are_named_bit_by_bit() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Type" data="Server" pick="*,,{} (*, *,,{}" as="hex">
    <Value bits="0x8" text="$(client)" />
    <Value bits="0x4" text="$(symmetric)" />
    <Value bits="0x2" text="$(fallback)" tone="warning" />
    <Value bits="0x1" text="$(special)" />
    <Otherwise text="$(none)" />
  </Field>
  <Page><Table of="events"><Column field="Time" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    // As Windows Time names its servers: the flags after the name, a source with its address.
    let events = vec![
        event(1, 4, 1, &[("Server", "time.windows.com,0x9 (ntp.m|0x9|0.0.0.0:123->192.0.2.1:123)")]),
        event(1, 4, 2, &[("Server", "ntp.sample.test,0xA")]),
        event(1, 4, 3, &[("Server", "ntp.sample.test,0x8")]),
        event(1, 4, 4, &[("Server", "old.sample.test,0x0")]),
        event(1, 4, 5, &[("Server", "Local CMOS Clock")]),
    ];
    let rows = Rows::new(&def, &events, &key);
    let cell = |i: usize| rows.cell("events", i, "Type");
    // Every bit named, in the definition's order, as a list; the value itself stays the number.
    assert_eq!((cell(0).value, cell(0).text.as_deref()), (Value::Number(9), Some("[client], [special]")));
    assert_eq!(cell(0).tone, None);
    // The worst tone of the bits it has.
    assert_eq!((cell(1).text.as_deref(), cell(1).tone), (Some("[client], [fallback]"), Some(Tone::Warning)));
    assert_eq!(cell(2).text.as_deref(), Some("[client]"));
    // None of the bits: Otherwise. No flags at all: no value.
    assert_eq!(cell(3).text.as_deref(), Some("[none]"));
    assert!(cell(4).is_empty());

    let bad = |values: &str| {
        let xml = format!(
            r#"<Visualisation name="x"><AppliesTo channel="a" /><Field name="A" data="x" as="hex">{values}</Field></Visualisation>"#
        );
        Definition::parse(&xml).unwrap_err().message
    };
    assert!(bad(r#"<Value bits="0x1" text="a" /><Value is="2" text="b" />"#).contains("all of them, or none"));
    assert!(bad(r#"<Value bits="0" text="a" />"#).contains("is not a number of one or more bits"));
    assert!(bad(r#"<Value bits="0x1" is="1" text="a" />"#).contains("one of them"));
}

#[test]
fn a_field_defined_again_reads_other_events() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Setting" data="Message1" ids="1-5" />
  <Field name="Setting" data="Message2" ids="6" />
  <Field name="Named" of="Setting" />
  <Groups name="Settings" of="events" by="Setting"><Count name="Times" /></Groups>
  <Page><Table of="Settings"><Column field="Setting" label="s" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let events =
        vec![event(1, 4, 1, &[("Message1", "On"), ("Message2", "Area")]), event(6, 4, 2, &[("Message1", "Area"), ("Message2", "On")])];
    let rows = Rows::new(&def, &events, &key);
    assert_eq!(rows.cell("events", 1, "Setting").value, Value::Text("On".into()));
    assert_eq!(rows.cell("events", 1, "Named").value, Value::Text("On".into()));
    assert_eq!((rows.len("Settings"), rows.cell("Settings", 0, "Times").value), (1, Value::Number(2)));
    let start = r#"<Visualisation name="x"><AppliesTo channel="a" />"#;
    for (fields, message) in [
        (r#"<Field name="A" data="x" /><Field name="A" data="y" ids="2" />"#, "two fields named"),
        (r#"<Field name="A" data="x" ids="1-3" /><Field name="A" data="y" ids="3" />"#, "both read event 3"),
        (r#"<Field name="A" data="x" ids="1" /><Field name="A" of="A" ids="2" />"#, "is not a field"),
    ] {
        let e = Definition::parse(&format!("{start}{fields}</Visualisation>")).unwrap_err();
        assert!(e.message.contains(message), "{fields}: {e}");
    }
}

#[test]
fn groups_by_several_fields_share_all_of_them() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/*" />
  <Field name="Area" data="Area" />
  <Field name="Setting" data="Setting" />
  <Groups name="Settings" of="events" by="Area, Setting"><Count name="Times" /></Groups>
  <Page><Table of="Settings"><Column field="Setting" label="s" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let events = vec![
        event(1, 4, 1, &[("Area", "A"), ("Setting", "On")]),
        event(1, 4, 2, &[("Area", "B"), ("Setting", "On")]),
        event(1, 4, 3, &[("Area", "a"), ("Setting", "ON")]),
        event(1, 4, 4, &[("Setting", "On")]),
    ];
    let rows = Rows::new(&def, &events, &key);
    // The same setting in two areas is two groups; a row without an area is in none.
    assert_eq!(rows.len("Settings"), 2);
    assert_eq!(rows.cell("Settings", 0, "Times").value, Value::Number(2));
    assert_eq!(rows.cell("Settings", 1, "Area").value, Value::Text("B".into()));
    assert_ne!(rows.id("Settings", 0), rows.id("Settings", 1));
    let twice = r#"<Visualisation name="x"><AppliesTo channel="a" /><Field name="A" data="x" /><Groups name="G" of="events" by="A, A" /></Visualisation>"#;
    assert!(Definition::parse(twice).unwrap_err().message.contains("twice"));
}

#[test]
fn groups_total_their_rows_and_the_model_orders_them() {
    let def = Definition::parse(LOOKUPS).unwrap();
    let events = lookups();
    let model = build(&def, &events, false, &key);
    assert_eq!(model.name, "[name]");
    let Item::Tiles(tiles) = &model.items[0] else { panic!("tiles first") };
    assert_eq!(tiles.iter().map(|t| (t.label.as_str(), t.value)).collect::<Vec<_>>(), [("[names]", 3), ("[failed]", 1)]);
    let t = table(&model.items[1]);
    assert_eq!(t.columns, ["[col.name]", "[col.lookups]", "[failed]"]);
    // Failures first, then the busiest: b (1 failed), a (2 lookups), c.
    let names: Vec<String> = t.rows.iter().map(|r| r.cells[0].key()).collect();
    assert_eq!(names, ["b.example", "a.example", "c.example"]);
    assert_eq!(t.rows[1].cells[1].value, Value::Number(2));
    assert_eq!(t.rows[0].tone, Tone::Bad);
    // A name opens to its lookups, newest first, and a lookup to its events.
    let a = &t.rows[1];
    assert_eq!(a.children.len(), 2);
    assert!(a.children[0].cells[0].numeric() > a.children[1].cells[0].numeric());
    assert_eq!(a.children[1].children.len(), 1);
    assert_eq!(a.children[1].children[0].cells[0].text.as_deref(), Some("[asked]"));
    // A row knows the event it stands for: a span, its end.
    assert_eq!(a.children[1].event.as_ref().map(|e| e.record_id), Some(5));
    assert!(t.rows[0].event.is_none());
    // Rows are told apart by what they are, not where they are.
    assert_eq!(t.rows[0].id, "b.example");
    assert_eq!(a.children[1].id, "Test/Operational#1");
}

#[test]
fn paths_read_nested_data_and_where_filters() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/Operational" />
  <Field name="Subject" path="UserData/*/Certificate/@subjectName" />
  <Field name="Result" path="UserData/*/Result/@value" as="hresult" />
  <Field name="Took" path="UserData/*/Took" as="duration" />
  <Groups name="Slow" of="events" by="Subject" where="Took > 100 and Result != 0">
    <Sum name="Total" field="Took" />
    <Distinct name="Results" field="Result" />
  </Groups>
  <Page><Table of="Slow"><Column field="Subject" label="s" /><Column field="Total" label="t" /></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let make = |n: u32, subject: &str, result: &str, took: u32| {
        let mut e = event(11, 2, n, &[]);
        let user = format!(
            "<UserData><CertGetCertificateChain><Certificate subjectName='{subject}'/><Result value='{result}'>text</Result>\
             <Took>{took}</Took><CertificateChain><ChainElement><Certificate subjectName='deeper'/></ChainElement></CertificateChain>\
             </CertGetCertificateChain></UserData>"
        );
        e.root.children.push(xml::parse(&user).unwrap());
        e
    };
    let events =
        vec![make(1, "one", "80092013", 150), make(2, "one", "800B0109", 200), make(3, "one", "0", 900), make(4, "two", "80092013", 50)];
    let rows = Rows::new(&def, &events, &key);
    // The first match of a path is used: the certificate itself, not one deeper in the chain.
    assert_eq!(rows.cell("events", 0, "Subject").key(), "one");
    // Eight hexadecimal digits are a code without 0x.
    assert_eq!(rows.cell("events", 0, "Result").value, Value::Number(0x8009_2013));
    assert_eq!(rows.len("Slow"), 1);
    assert_eq!(rows.cell("Slow", 0, "Total").value, Value::Duration(350 * 10_000));
    assert_eq!(rows.cell("Slow", 0, "Results").value, Value::Number(2));
}

#[test]
fn spans_without_a_key_and_with_all_events() {
    let def = Definition::parse(
        r#"<Visualisation name="x">
  <AppliesTo channel="Test/Operational" />
  <Field name="Result" data="HRESULT" ids="209" as="hresult" />
  <Spans name="Sessions" start="208" end="209" include="all" where="Duration >= 2000" />
  <Page><Table of="Sessions"><Column field="Start" label="s" /><Row><Column field="EventID" /></Row></Table></Page>
</Visualisation>"#,
    )
    .unwrap();
    let events = vec![
        event(208, 4, 1, &[]),
        event(200, 4, 2, &[("HRESULT", "5")]),
        event(204, 2, 3, &[]),
        event(209, 4, 4, &[("HRESULT", "0x80072EE7")]),
        event(208, 4, 5, &[]),
        event(209, 4, 6, &[("HRESULT", "0")]),
    ];
    let rows = Rows::new(&def, &events, &key);
    // The second session took a second, and `where` leaves it out.
    assert_eq!(rows.len("Sessions"), 1);
    assert_eq!(rows.detail("Sessions", 0), [1, 2]);
    // A field that is there but empty is no value: the next name is read.
    let named = Definition::parse(
        r#"<Visualisation name="x"><AppliesTo channel="a" /><Field name="Who" data="FriendlyName, Name" />
           <Page><Table of="events"><Column field="Who" label="w" /></Table></Page></Visualisation>"#,
    )
    .unwrap();
    let blank = [event(1, 4, 1, &[("FriendlyName", " "), ("Name", "file.exe")])];
    assert_eq!(Rows::new(&named, &blank, &key).cell("events", 0, "Who").key(), "file.exe");
    // With no tone named, a span has the worst level among its events.
    assert_eq!(rows.tone("Sessions", 0), Tone::Bad);
    // A field for some IDs only is empty for the others.
    assert!(rows.cell("events", 1, "Result").is_empty());
    assert_eq!(rows.cell("Sessions", 0, "Result").value, Value::Number(0x8007_2EE7));
    // A WinINet error (a name that didn't resolve) has its text, which is in wininet.dll.
    assert!(rows.cell("Sessions", 0, "Result").text.is_some());
}

#[test]
fn mistakes_are_errors_with_their_line() {
    let page = "<Page><Table of=\"events\"><Column field=\"Time\" label=\"t\" /></Table></Page>";
    let cases: &[(&str, usize, &str)] = &[
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Field name=\"A\" dat=\"x\" />\nPAGE</Visualisation>",
            3,
            "no attribute \"dat\"",
        ),
        ("<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Fields />\nPAGE</Visualisation>", 3, "<Fields> can't be inside"),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Field name=\"A\" />\nPAGE</Visualisation>",
            3,
            "where its value comes from",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Field name=\"Time\" data=\"x\" />\nPAGE</Visualisation>",
            3,
            "already has",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Field name=\"A\" of=\"B\" />\nPAGE</Visualisation>",
            3,
            "of=\"B\" is not a field",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Field name=\"A\" data=\"x\" as=\"date\" />\nPAGE</Visualisation>",
            3,
            "not a kind of value",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Events ids=\"1,x\" />\nPAGE</Visualisation>",
            3,
            "not a list of event IDs",
        ),
        ("<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Events last=\"soon\" />\nPAGE</Visualisation>", 3, "not a time span"),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n\n<Spans name=\"S\" start=\"1\" end=\"2\" key=\"Nme\" />\nPAGE</Visualisation>",
            4,
            "\"Nme\" is not a field",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Groups name=\"G\" of=\"Spans\" by=\"Time\" />\nPAGE</Visualisation>",
            3,
            "not a row set",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Groups name=\"G\" of=\"events\" by=\"Time\"><Max name=\"M\" /></Groups>\nPAGE</Visualisation>",
            3,
            "needs field",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Table of=\"events\">\n<Column field=\"Time\" />\n</Table></Page></Visualisation>",
            5,
            "need label",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Table of=\"events\"><Column field=\"Time\" label=\"t\" />\n<Row><Column field=\"Time\" /></Row></Table></Page></Visualisation>",
            5,
            "open to nothing",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Tiles><Tile label=\"l\" icon=\"file\" count=\"events\" where=\"Level is 2\" /></Tiles></Page></Visualisation>",
            4,
            "not a comparison",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Tiles><Tile label=\"l\" count=\"events\" /></Tiles></Page></Visualisation>",
            4,
            "has no icon",
        ),
        (
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Tiles><Tile label=\"l\" icon=\"smile\" count=\"events\" /></Tiles></Page></Visualisation>",
            4,
            "icon=\"smile\" is not an icon",
        ),
        ("<Visualisation name=\"x\">\nPAGE</Visualisation>", 1, "for no log"),
        ("<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n</Visualisation>", 1, "shows nothing"),
        ("<Visualisation name=\"x\"><AppliesTo channel=\"a\" />", 1, "not well-formed"),
    ];
    for (source, line, message) in cases {
        let source = source.replace("PAGE", page);
        let e = Definition::parse(&source).expect_err(&source);
        assert!(e.line == *line && e.message.contains(message), "{source}\n  gave: {e}\n  wanted line {line}: {message}");
    }
}

/// The repository: where it was built, or BETTEREVENTVIEWER_REPO, for a test program run on
/// another machine (as `core/tests/common/mod.rs` explains).
fn repo() -> PathBuf {
    match std::env::var_os("BETTEREVENTVIEWER_REPO") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf(),
    }
}

/// The keys of a .resw file.
fn resw_keys(path: &Path) -> HashSet<String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let root = xml::parse(text.trim_start_matches('\u{FEFF}')).unwrap_or_else(|| panic!("{} is not XML", path.display()));
    root.children_named("data").filter_map(|d| d.attr("name").map(str::to_string)).collect()
}

/// Every definition that ships with the app: (its name, its text).
fn definitions() -> Vec<(String, String)> {
    let dir = repo().join("ui/src/visuals");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .expect("ui/src/visuals")
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "xml"))
        .map(|e| (e.path().file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap()))
        .collect();
    out.sort();
    assert!(!out.is_empty(), "no definitions in {}", dir.display());
    out
}

#[test]
fn every_definition_is_valid_and_has_its_text() {
    let app = resw_keys(&repo().join("ui/Strings/en-US/Resources.resw"));
    for (name, source) in definitions() {
        let def = Definition::parse(&source).unwrap_or_else(|e| panic!("ui/src/visuals/{name}.xml: {e}"));
        assert!(matches!(def.name, Label::Key(_)), "{name}: the visualisation's name must be a string key");
        let own = resw_keys(&repo().join(format!("ui/Strings/en-US/Visualisations/{name}.resw")));
        let used: HashSet<&str> = def.keys().into_iter().collect();
        for k in &used {
            assert!(own.contains(*k) || app.contains(*k), "{name}.xml uses $({k}), which is in neither {name}.resw nor Resources.resw");
        }
        for k in &own {
            assert!(!app.contains(k), "\"{k}\" is in both {name}.resw and Resources.resw: a key must mean one thing");
            assert!(used.contains(k.as_str()), "{name}.resw has \"{k}\", which {name}.xml doesn't use");
        }
    }
}

#[test]
fn translations_have_no_keys_of_their_own() {
    let strings = repo().join("ui/Strings");
    for (name, _) in definitions() {
        let source = resw_keys(&strings.join(format!("en-US/Visualisations/{name}.resw")));
        for language in std::fs::read_dir(&strings).unwrap().flatten() {
            let file = language.path().join(format!("Visualisations/{name}.resw"));
            if file.is_file() {
                for k in resw_keys(&file) {
                    assert!(source.contains(&k), "{} has \"{k}\", which the English file doesn't", file.display());
                }
            }
        }
    }
}

#[test]
fn the_reference_page_lists_every_element_and_attribute() {
    let page = std::fs::read_to_string(repo().join("docs/VISUALISATIONS.md")).expect("docs/VISUALISATIONS.md");
    for (element, attributes) in VOCABULARY {
        let heading = format!("### `{element}`");
        let Some(start) = page.find(&heading) else { panic!("docs/VISUALISATIONS.md has no section {heading}") };
        let section = &page[start + heading.len()..];
        let section = &section[..section.find("\n### ").unwrap_or(section.len())];
        for a in *attributes {
            assert!(section.contains(&format!("`{a}`")), "docs/VISUALISATIONS.md: the {element} section doesn't mention `{a}`");
        }
    }
}

const SESSIONS: &str = r#"<Visualisation name="x">
  <AppliesTo channel="Test/Operational" />
  <Field name="Server" data="Server" />
  <Field name="Result" data="Result" as="win32">
    <Value is="0" tone="good" />
    <Otherwise tone="bad" />
  </Field>
  <Field name="Took" data="Took" as="duration" />
  <Spans name="Sessions" start="208" end="209" key="Server" tone="Result" unfinished="warning" />
  <Groups name="Servers" of="Sessions" by="Server"><Count name="Count" /></Groups>
  <Page>
    <Timeline of="Sessions" lane="Server" label="Result" />
    <Timeline of="events" where="EventID = 300" />
    <Chart of="events" where="EventID = 300" value="Took" label="Server" title="$(took)" />
    <Chart of="events" />
    <Chart of="Servers" value="Count" label="Server" />
    <Table of="Sessions"><Column field="Start" label="s" /></Table>
  </Page>
</Visualisation>"#;

fn sessions() -> Vec<Event> {
    vec![
        event(208, 4, 0, &[("Server", "one")]),
        event(208, 4, 10, &[("Server", "two")]),
        event(209, 4, 60, &[("Server", "one"), ("Result", "0")]),
        event(300, 3, 70, &[("Server", "one"), ("Took", "1500")]),
        event(209, 4, 90, &[("Server", "two"), ("Result", "5")]),
        event(300, 2, 100, &[("Server", "two"), ("Took", "250")]),
        event(300, 4, 110, &[("Server", "two")]),
        event(208, 4, 3000, &[("Server", "one")]),
    ]
}

#[test]
fn timelines_place_rows_in_lanes() {
    let def = Definition::parse(SESSIONS).unwrap();
    let model = build(&def, &sessions(), false, &key);
    let Item::Timeline(t) = &model.items[0] else { panic!("a timeline") };
    // A lane for each server, in the order they first appear; bars oldest first.
    let lanes: Vec<(String, usize)> = t.lanes.iter().map(|l| (l.name.key(), l.bars.len())).collect();
    assert_eq!(lanes, [("one".to_string(), 2), ("two".to_string(), 1)]);
    let (first, open) = (&t.lanes[0].bars[0], &t.lanes[0].bars[1]);
    assert_eq!((first.tone, first.end.map(|e| e - first.start)), (Tone::Good, Some(60 * 10_000_000)));
    assert_eq!(t.lanes[1].bars[0].tone, Tone::Bad);
    // Several tone fields: the worst of their tones. Here the result is fine and the time
    // it took is not.
    let both = SESSIONS
        .replace(
            r#"<Field name="Took" data="Took" as="duration" />"#,
            r#"<Field name="Took" data="Took" as="duration"><Otherwise tone="warning" /></Field>"#,
        )
        .replace(r#"tone="Result""#, r#"include="all" tone="Result, Took""#);
    let slow = [
        event(208, 4, 0, &[("Server", "one")]),
        event(300, 4, 5, &[("Took", "9")]),
        event(209, 4, 9, &[("Server", "one"), ("Result", "0")]),
    ];
    let worst = build(&Definition::parse(&both).unwrap(), &slow, false, &key);
    let Item::Timeline(w) = &worst.items[0] else { panic!("a timeline") };
    assert_eq!(w.lanes[0].bars[0].tone, Tone::Warning);
    // A span that has not ended has no end, and is still a span: it runs on to the axis's end.
    assert_eq!((open.end, open.span, open.tone), (None, true, Tone::Warning));
    assert_eq!((t.start, t.end), (first.start, open.start));
    assert!(first.event.is_some() && !t.truncated);
    // Events are marks: no end, not spans. `where` leaves rows out, and no `lane` is one lane.
    let Item::Timeline(marks) = &model.items[1] else { panic!("a timeline") };
    assert_eq!(marks.lanes.len(), 1);
    assert!(marks.lanes[0].bars.len() == 3 && marks.lanes[0].bars.iter().all(|b| b.end.is_none() && !b.span));
}

#[test]
fn timelines_keep_the_newest_bars_and_a_few_lanes() {
    let def = Definition::parse(SESSIONS).unwrap();
    let many: Vec<Event> =
        (0..super::model::MAX_LANES as u32 + 3).map(|n| event(208, 4, n, &[("Server", &format!("server {n}"))])).collect();
    let Item::Timeline(t) = &build(&def, &many, false, &key).items[0] else { panic!("a timeline") };
    assert_eq!((t.lanes.len(), t.truncated), (super::model::MAX_LANES, true));
    let marks: Vec<Event> = (0..super::model::MAX_BARS as u32 + 5).map(|n| event(300, 4, n, &[])).collect();
    let Item::Timeline(t) = &build(&def, &marks, false, &key).items[1] else { panic!("a timeline") };
    assert_eq!((t.lanes[0].bars.len(), t.truncated), (super::model::MAX_BARS, true));
    // The oldest are the ones left out.
    assert_eq!(t.lanes[0].bars[0].id, "Test/Operational#5");
}

#[test]
fn charts_show_a_value_per_row_or_count_rows_over_time() {
    let def = Definition::parse(SESSIONS).unwrap();
    let model = build(&def, &sessions(), false, &key);
    // With a value: a bar for each row that has it, as tall as it, in the row's tone.
    let Item::Chart(values) = &model.items[2] else { panic!("a chart") };
    assert_eq!((values.title.as_str(), values.counts, values.columns.len()), ("[took]", false, 2));
    assert_eq!(values.max, 1500 * 10_000);
    let bars: Vec<(i64, Tone, String)> = values.columns.iter().map(|b| (b.height, b.tone, b.label.key())).collect();
    assert_eq!(bars, [(1500 * 10_000, Tone::Warning, "one".to_string()), (250 * 10_000, Tone::Bad, "two".to_string())]);
    assert!(values.columns[0].event.is_some());
    // Without: rows counted over time. Fifty minutes are too many bars of a minute, so each
    // stands for five, the empty ones too.
    let Item::Chart(counts) = &model.items[3] else { panic!("a chart") };
    assert!(counts.counts && counts.columns.len() == 11, "{} bars", counts.columns.len());
    assert_eq!(counts.columns.iter().map(|b| b.height).sum::<i64>(), 8);
    // The first has everything but the last start, split by tone with the worst first.
    assert_eq!(counts.columns[0].parts, [(Tone::Bad, 1), (Tone::Warning, 1), (Tone::Info, 5)]);
    assert_eq!((counts.columns[0].tone, counts.columns[0].height, counts.max), (Tone::Bad, 7, 7));
    assert!(counts.columns[1].height == 0 && counts.columns[1].until - counts.columns[1].time == 300 * 10_000_000);
    assert_eq!(counts.columns[10].height, 1);
    // Groups can be charted by a value: a bar for each.
    let Item::Chart(groups) = &model.items[4] else { panic!("a chart") };
    assert_eq!(
        groups.columns.iter().map(|b| (b.label.key(), b.height)).collect::<Vec<_>>(),
        [("one".to_string(), 2), ("two".to_string(), 1)]
    );
}

#[test]
fn timelines_and_charts_are_checked() {
    let cases: &[(&str, &str)] = &[
        (r#"<Timeline of="Servers" />"#, "groups, which are at no one time"),
        (r#"<Chart of="Servers" />"#, "counts rows over time"),
        (r#"<Chart of="events" label="Server" />"#, "none to name"),
        (r#"<Timeline of="Sessions" lane="Nothing" />"#, "\"Nothing\" is not a field"),
        (r#"<Chart of="events" value="Count" />"#, "\"Count\" is not a field"),
        (r#"<Timeline of="Sessions" colour="red" />"#, "no attribute \"colour\""),
    ];
    for (element, message) in cases {
        let source = SESSIONS.replace("<Page>", &format!("<Page>\n{element}"));
        let e = Definition::parse(&source).expect_err(element);
        assert!(e.message.contains(message), "{element}\n  gave: {e}");
    }
}

#[test]
fn an_unfinished_span_is_a_problem_only_when_the_definition_says_so() {
    let events = lookups();
    // LOOKUPS says `unfinished="warning"`: the span that never ended is one (see above).
    // Without it, a span with no end has the tone it would have anyway.
    let quiet = Definition::parse(&LOOKUPS.replace(r#" unfinished="warning""#, "")).unwrap();
    assert_eq!(Rows::new(&quiet, &events, &key).tone("Lookups", 3), Tone::Info);
    // It is the least bad such a span is: its own tone still counts when it is worse.
    let bad = Definition::parse(&LOOKUPS.replace(r#"unfinished="warning""#, r#"unfinished="bad""#)).unwrap();
    assert_eq!(Rows::new(&bad, &events, &key).tone("Lookups", 3), Tone::Bad);
    let e = Definition::parse(&LOOKUPS.replace(r#"unfinished="warning""#, r#"unfinished="late""#)).unwrap_err();
    assert!(e.message.contains("is not a tone"), "{e}");
}

/// The engine and the tab know no log: everything about one is in its definition. This reads
/// their source for the logs, providers and names of the definitions that ship.
#[test]
fn nothing_about_a_log_is_in_the_engine() {
    let sources =
        ["core/src/visual/mod.rs", "definition.rs", "event.rs", "rows.rs", "model.rs", "digest.rs", "ui/src/visual.rs"].map(|f| {
            let path = if f.contains('/') { repo().join(f) } else { repo().join("core/src/visual").join(f) };
            (f, std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).to_lowercase())
        });
    for (name, source) in definitions() {
        let def = Definition::parse(&source).unwrap();
        // (The System and Security logs share their names with two elements of every event's
        // XML, which the engine does read: those two words alone say nothing about a log.)
        let element = |a: &str| a.eq_ignore_ascii_case("System") || a.eq_ignore_ascii_case("Security");
        let mut words: Vec<String> = def.applies.iter().filter(|a| !element(a)).map(|a| a.trim_end_matches('*').to_lowercase()).collect();
        words.extend(def.events.providers.iter().map(|p| p.to_lowercase()));
        words.extend(def.events.from.iter().map(|s| s.provider.to_lowercase()));
        words.push(format!("\"{name}\""));
        words.push(format!("{name}.xml"));
        for (file, text) in &sources {
            for w in &words {
                assert!(!text.contains(w.as_str()), "{file} mentions \"{w}\": what is particular to a log belongs in {name}.xml");
            }
            assert!(!text.contains("microsoft-windows-"), "{file} names a Windows log or provider");
        }
    }
}

/// The reference page's worked example is a whole definition for a log the engine has never
/// heard of: it must be valid, and give a page from that log's events.
#[test]
fn the_reference_pages_example_works() {
    let page = std::fs::read_to_string(repo().join("docs/VISUALISATIONS.md")).unwrap();
    let start = page.find("```xml\n<!-- Backups").expect("the example in docs/VISUALISATIONS.md") + "```xml\n".len();
    let source = &page[start..start + page[start..].find("```").unwrap()];
    let def = Definition::parse(source).unwrap_or_else(|e| panic!("the example in docs/VISUALISATIONS.md: {e}"));
    assert!(def.applies_to("Contoso-Backup/Operational"));
    let events = vec![
        event(10, 4, 1, &[("JobId", "1"), ("Folder", "Documents")]),
        event(20, 3, 2, &[("JobId", "1"), ("File", "open.docx")]),
        event(11, 4, 30, &[("JobId", "1"), ("Folder", "Documents"), ("Result", "0"), ("Bytes", "4096")]),
        event(10, 4, 40, &[("JobId", "2"), ("Folder", "Pictures")]),
        event(11, 2, 45, &[("JobId", "2"), ("Folder", "Pictures"), ("Result", "5"), ("Bytes", "0")]),
        event(10, 4, 50, &[("JobId", "3"), ("Folder", "Documents")]),
    ];
    let model = build(&def, &events, false, &key);
    let Item::Tiles(tiles) = &model.items[0] else { panic!("tiles first") };
    assert_eq!(tiles.iter().map(|t| t.value).collect::<Vec<_>>(), [3, 1]);
    let folders = table(model.items.last().unwrap());
    // Pictures failed, so it is first; Documents opens to its two backups, the newest (still
    // running, which this log does not call a problem) first.
    assert_eq!(folders.rows.iter().map(|r| r.cells[0].key()).collect::<Vec<_>>(), ["Pictures", "Documents"]);
    assert_eq!(folders.rows[0].tone, Tone::Bad);
    let documents = &folders.rows[1];
    assert_eq!(documents.children.iter().map(|r| r.tone).collect::<Vec<_>>(), [Tone::Info, Tone::Good]);
    assert_eq!(documents.children[1].children.len(), 1, "the file that was skipped");
}

#[test]
fn a_search_narrows_every_row_set() {
    let def = Definition::parse(LOOKUPS).unwrap();
    let events = lookups();
    // The search is the caller's: it is asked about each event, with its fields' text.
    let wanted = |e: &Event, text: &str| text.contains("b.example") && e.id != 0;
    let ctx = Context { wanted: Some(&wanted), ..Context::new(&key) };
    let rows = Rows::with(&def, &events, &ctx);
    // One lookup of b.example is left, whole: its start, its end and the event between.
    assert_eq!(rows.len("Lookups"), 1);
    assert_eq!(rows.detail("Lookups", 0), [3]);
    assert_eq!(rows.len("Names"), 1);
    assert_eq!(rows.cell("Names", 0, "Lookups").value, Value::Number(1));
    // Events are told apart one by one.
    let passing = (0..events.len()).filter(|&i| rows.passes("events", i, &[])).count();
    assert_eq!(passing, 3);
    // Everything on the page is made of those rows.
    let model = build_with(&def, &events, false, &ctx);
    let Item::Tiles(tiles) = &model.items[0] else { panic!("tiles") };
    assert_eq!(tiles.iter().map(|t| t.value).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(table(&model.items[1]).rows.len(), 1);
    // A span is wanted for any of its events: here only the one between its start and end
    // has the text (a name the search finds, not a value).
    let asked = |_: &Event, text: &str| text.contains("[asked]");
    let rows = Rows::with(&def, &events, &Context { wanted: Some(&asked), ..Context::new(&key) });
    assert_eq!(rows.len("Lookups"), 2);
}

#[test]
fn sids_are_shown_as_accounts() {
    let def = Definition::parse(
        r#"<Visualisation name="x"><AppliesTo channel="a" />
           <Field name="Who" data="TargetSid" as="sid" />
           <Groups name="People" of="events" by="Who"><Count name="Events" /></Groups>
           <Page><Table of="People"><Column field="Who" label="w" /></Table></Page></Visualisation>"#,
    )
    .unwrap();
    let events = [
        event(1, 4, 1, &[("TargetSid", "S-1-5-18")]),
        event(1, 4, 2, &[("TargetSid", "S-1-5-18")]),
        event(1, 4, 3, &[("TargetSid", "S-1-5-21-9")]),
    ];
    let account = |sid: &str| (sid == "S-1-5-18").then(|| "NT AUTHORITY/SYSTEM".to_string());
    let ctx = Context { account: Some(&account), ..Context::new(&key) };
    let rows = Rows::with(&def, &events, &ctx);
    // The SID stays the value (what rows are grouped by); the account is what is shown. A SID
    // with no account is shown as it is.
    assert_eq!(rows.len("People"), 2);
    let who = rows.cell("People", 0, "Who");
    assert_eq!((who.key(), who.text.as_deref()), ("S-1-5-18".to_string(), Some("NT AUTHORITY/SYSTEM")));
    assert_eq!(rows.cell("People", 1, "Who").text, None);
    // Without anything to ask, SIDs are shown as they are.
    assert_eq!(Rows::new(&def, &events, &key).cell("events", 0, "Who").text, None);
    // A search finds the account's name.
    let named = |_: &Event, text: &str| text.contains("SYSTEM");
    let found = Rows::with(&def, &events, &Context { account: Some(&account), wanted: Some(&named), translate: &key });
    assert_eq!(found.cell("People", 0, "Events").value, Value::Number(2));
    assert_eq!(found.len("People"), 1);
}

/// The app's own texts (`ui/Strings/en-US/Resources.resw`), with any other key in brackets:
/// the words a page is written in for the language model.
fn app_text() -> impl Fn(&str) -> String {
    let path = repo().join("ui/Strings/en-US/Resources.resw");
    let text = std::fs::read_to_string(&path).unwrap();
    let root = xml::parse(text.trim_start_matches('\u{FEFF}')).unwrap();
    let table: std::collections::HashMap<String, String> =
        root.children_named("data").filter_map(|d| Some((d.attr("name")?.to_string(), d.child("value")?.all_text()))).collect();
    move |k: &str| table.get(k).cloned().unwrap_or_else(|| key(k))
}

fn plain(c: &super::Cell) -> String {
    c.text.clone().unwrap_or_else(|| c.key())
}

#[test]
fn a_page_as_text_has_its_problems_first_and_says_what_it_leaves_out() {
    use super::digest::{self, Page, Words};
    let def = Definition::parse(LOOKUPS).unwrap();
    let model = build(&def, &lookups(), false, &key);
    let text = app_text();
    let words = Words { translate: &text, cell: &plain, number: &|n| n.to_string(), time: &|t| t.to_string() };
    let page = Page { model: &model, log: "Test/Operational", range: "Any time", search: None, about: Some("What was looked up.") };
    let all = digest::page(&page, &words, usize::MAX);
    assert!(all.whole && all.rows_left_out == 0, "{all:?}");
    let lines: Vec<&str> = all.text.lines().collect();
    assert_eq!(
        lines[..5],
        ["Page: [name]", "Log: Test/Operational", "Time range: Any time", "Events read: 10", "About this log: What was looked up."]
    );
    assert!(lines.contains(&"[names]: 3"), "a tile: {lines:?}");
    // The failed lookups' tile counts problems: it says so.
    assert!(lines.contains(&"[failed]: 1 (problem)"), "{lines:?}");
    // The row with a failure comes first, then the warning (a lookup that never ended), then
    // the rest in the table's order.
    let rows: Vec<&&str> = lines.iter().filter(|l| l.starts_with("- ") && l.contains("[col.name]")).collect();
    assert!(rows[0].starts_with("- (problem) [col.name]: b.example"), "{rows:?}");
    assert!(rows[1].starts_with("- (warning) [col.name]: c.example"), "{rows:?}");
    assert!(rows[2].contains("[col.name]: a.example; [col.lookups]: 2"), "{rows:?}");
    // The rows a row opens to are under it, a level in; their columns have no headings.
    assert!(lines.iter().any(|l| l.starts_with("  - ") && l.contains("[refused]")), "{lines:?}");
    // A value that is empty is left out, not shown as nothing.
    assert!(!all.text.contains(": ;") && !all.text.contains("; ;"), "{}", all.text);

    // Shorter: rows go, whole ones, and the text says how many.
    let short = digest::page(&page, &words, all.text.chars().count() - 1);
    assert!(short.whole && short.rows_left_out > 0, "{short:?}");
    assert!(short.text.chars().count() < all.text.chars().count());
    assert!(short.text.contains("more rows not shown"), "{}", short.text);
    assert!(short.text.contains("[failed]: 1 (problem)"), "the tiles stay: {}", short.text);

    // Shorter than the page with no rows: whole lines from the start, and it says it isn't whole.
    let tiny = digest::page(&page, &words, 60);
    assert!(!tiny.whole && tiny.text.chars().count() <= 60, "{tiny:?}");
    assert!(all.text.starts_with(&tiny.text) && tiny.text.lines().all(|l| lines.contains(&l)), "{tiny:?}");
}

#[test]
fn an_event_as_text_has_its_publishers_words_and_what_a_definition_makes_of_it() {
    use super::digest::{self, Known, Words};
    use crate::query::EventRecord;
    let xml = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Test'/>\
               <EventID>3</EventID><Level>2</Level><TimeCreated SystemTime='2026-01-01T00:00:11.000Z'/>\
               <EventRecordID>11</EventRecordID><Channel>Test/Operational</Channel><Computer>pc</Computer></System>\
               <EventData><Data Name='QueryName'>a.example</Data><Data Name='Status'>87</Data><Data Name='Empty'></Data></EventData></Event>";
    let e = Event::parse(xml).unwrap();
    let rec = EventRecord {
        record_id: 11,
        time: e.time,
        event_id: 3,
        qualifiers: None,
        version: 0,
        level: 2,
        opcode: 0,
        task: 0,
        keywords: 0,
        pid: 7,
        tid: 8,
        provider: "Test".into(),
        channel: "Test/Operational".into(),
        computer: "pc".into(),
        user: None,
        user_sid: None,
        level_name: "Error".into(),
        task_name: "".into(),
        opcode_name: "".into(),
        keywords_name: "".into(),
        activity: None,
        related: None,
        message: "The lookup of a.example failed.\r\n\r\n  Status: 87  ".into(),
    };
    let def = Definition::parse(LOOKUPS).unwrap();
    let other = Definition::parse(&LOOKUPS.replace(r#"channel="Test/*""#, r#"channel="Elsewhere""#)).unwrap();
    let known = [Known { def: &def, translate: &key }, Known { def: &other, translate: &key }];
    let text = app_text();
    let words = Words { translate: &text, cell: &plain, number: &|n| n.to_string(), time: &|_| "the time".to_string() };
    let out = digest::event(&rec, xml, &known, None, &words);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        [
            "Log: Test/Operational",
            "Source: Test",
            "Event ID: 3",
            "Level: Error",
            "Logged: the time",
            "Message:",
            "The lookup of a.example failed.",
            "Status: 87",
            "Event data:",
            "- QueryName: a.example",
            "- Status: 87",
            // The definition for its log names the status; the one for another log says nothing.
            "What the visualisation \"[name]\" makes of it:",
            "- Status: [refused]",
        ],
        "{out}"
    );

    // An event whose publisher's words are missing: not what Event Viewer says of that, but the
    // event's own values, once.
    let missing = format!("{}\r\n\r\nThe event includes this information:\r\n\r\na.example\r\n87", crate::query::no_description("Test", 3));
    let rec = EventRecord { message: missing.into(), ..rec };
    let out = digest::event(&rec, xml, &known, None, &words);
    let without: Vec<&str> =
        lines.iter().copied().filter(|l| !["Message:", "The lookup of a.example failed.", "Status: 87"].contains(l)).collect();
    assert_eq!(out.lines().collect::<Vec<_>>(), without, "{out}");
}

/// Every text the page and the event are written in is in the app's string table.
#[test]
fn the_words_of_a_page_as_text_are_in_the_string_table() {
    let source = std::fs::read_to_string(repo().join("core/src/visual/digest.rs")).unwrap();
    let keys = resw_keys(&repo().join("ui/Strings/en-US/Resources.resw"));
    let mut used = 0;
    for part in source.split("\"ai.digest.").skip(1) {
        let k = format!("ai.digest.{}", part.split('"').next().unwrap());
        assert!(keys.contains(&k), "{k} is not in Resources.resw");
        used += 1;
    }
    assert!(used > 30, "the keys are found ({used})");
}
