//! What the integration tests share. (Each file in `tests/` is a test program of its own, and
//! uses only some of this.)
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// The repository: where it was built, or BETTEREVENTVIEWER_REPO, for a test program run on
/// another machine (`tools\tests\run-tests.ps1 -Sandbox` runs them in Windows Sandbox, with a
/// copy of the repository's files).
pub fn repo() -> PathBuf {
    match std::env::var_os("BETTEREVENTVIEWER_REPO") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf(),
    }
}

/// A file of the tests' own, in %TEMP%\evtcore-tests.
pub fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("evtcore-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}
