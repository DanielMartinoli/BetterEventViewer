//! Filters as Event Viewer writes them: event ID lists, the XPath of a filter, and times.

use evtcore::filter::{Filter, Logged, level, parse_ids, query_list, query_list_narrows};

#[test]
fn ids_parse_like_event_viewer() {
    let s = parse_ids("1,3, 5-99,-76").unwrap();
    assert!(s.matches(1) && s.matches(3) && s.matches(50) && !s.matches(76) && !s.matches(2));
    assert!(parse_ids("abc").is_err());
    assert!(parse_ids("10-5").is_err());
}

#[test]
fn filter_builds_event_viewer_xpath() {
    let f =
        Filter { levels: level::ERROR | level::INFORMATION, ids: "7036,-7040".into(), logged: Logged::Last24Hours, ..Default::default() };
    let (select, suppress) = f.xpath(&|_| None).unwrap();
    assert_eq!(
        select,
        "*[System[(Level=2 or Level=4 or Level=0) and (EventID=7036) and TimeCreated[timediff(@SystemTime) &lt;= 86400000]]]"
    );
    assert_eq!(suppress.as_deref(), Some("*[System[(EventID=7040)]]"));
    let q = query_list(&[("System".into(), false)], &select, suppress.as_deref());
    assert!(q.contains("<Suppress Path=\"System\">"));
    // Round trip through the compact encoding used for custom views.
    assert_eq!(Filter::decode(&f.encode()), f);
}

#[test]
fn a_query_narrows_unless_it_asks_for_everything() {
    let logs = [("System".into(), false), (r"C:\Logs\a & b.evtx".into(), true)];
    assert!(!query_list_narrows(&query_list(&logs, "*", None)));
    assert!(query_list_narrows(&query_list(&logs, "*[System[(EventID=3008)]]", None)));
    assert!(query_list_narrows(&query_list(&logs, "*", Some("*[System[(EventID=3008)]]"))));
    // One log whole, the other in part.
    assert!(query_list_narrows(
        r#"<QueryList><Query Id="0" Path="System"><Select> * </Select><Select Path="Setup">*[System[(Level=2)]]</Select></Query></QueryList>"#
    ));
    assert!(!query_list_narrows(r#"<QueryList><Query Id="0" Path="System"><Select> * </Select></Query></QueryList>"#));
}

#[test]
fn time_round_trip() {
    let now = evtcore::time::now();
    let iso = evtcore::time::iso8601(now);
    assert_eq!(evtcore::time::parse_iso8601(&iso), Some(now));
    let local = evtcore::time::edit_local(now);
    let parsed = evtcore::time::parse_local(&local).unwrap();
    assert!(now.abs_diff(parsed) < 10_000_000, "{local}");
}
