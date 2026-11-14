//! Keeps THIRD-PARTY-NOTICES.md honest: every crate the build locks is named in it.

use std::path::Path;

#[test]
fn every_locked_crate_is_in_the_notices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    let notices = std::fs::read_to_string(root.join("THIRD-PARTY-NOTICES.md")).unwrap();
    let ours = ["bettereventviewer", "evtcore"];
    let missing: Vec<&str> = lock
        .lines()
        .filter_map(|l| l.strip_prefix("name = \"")?.strip_suffix('"'))
        .filter(|name| !ours.contains(name) && !notices.contains(&format!("`{name}`")))
        .collect();
    assert!(missing.is_empty(), "add these crates (and their licenses) to THIRD-PARTY-NOTICES.md: {missing:?}");
}

#[test]
fn the_license_names_the_author() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let license = std::fs::read_to_string(root.join("LICENSE")).unwrap();
    assert!(license.starts_with("MIT License"));
    assert!(license.contains(env!("CARGO_PKG_AUTHORS")), "LICENSE and Cargo.toml's authors disagree");
}
