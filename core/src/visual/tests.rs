//! Tests of the visualisation engine, over event XML written for them, and of every
//! definition that ships with the app.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::definition::{Definition, VOCABULARY};
use super::event::{Event, Value};
use super::model::{Item, TableModel, build};
use super::rows::Rows;
use super::{Label, Tone};
use crate::xml;

fn key(k: &str) -> String {
    format!("[{k}]")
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
  <Spans name="Lookups" start="1" end="3" key="Name" include="Name" tone="Status" />
  <Groups name="Names" of="Lookups" by="Name">
    <Count name="Lookups" />
    <Count name="Failed" tone="bad" />
    <Max name="Slowest" field="Duration" />
    <Last name="LastSeen" field="Start" />
  </Groups>
  <Page>
    <Tiles>
      <Tile label="$(names)" count="Names" />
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
    // With no tone named, a span has the worst level among its events.
    assert_eq!(rows.tone("Sessions", 0), Tone::Bad);
    // A field for some IDs only is empty for the others.
    assert!(rows.cell("events", 1, "Result").is_empty());
    assert_eq!(rows.cell("Sessions", 0, "Result").value, Value::Number(0x8007_2EE7));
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
            "<Visualisation name=\"x\">\n<AppliesTo channel=\"a\" />\n<Page>\n<Tiles><Tile label=\"l\" count=\"events\" where=\"Level is 2\" /></Tiles></Page></Visualisation>",
            4,
            "not a comparison",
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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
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
