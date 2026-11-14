//! Embeds the executable's resources with MinGW's windres: the application manifest (Common
//! Controls 6 for the standard dialogs, per-monitor DPI awareness, long paths), the icon and
//! the version information, with the version and author from Cargo.toml. Also embeds the
//! string tables: every `Strings/<language>/Resources.resw` becomes part of the executable
//! (see src/strings.rs).
//!
//! MinGW's GCC links its own `default-manifest.o` into every executable, which would conflict
//! with ours. So ours is compiled under that name in a directory given to GCC with `-B`, which
//! GCC searches first: the executable gets exactly one manifest, ours.
use std::path::PathBuf;
use std::process::Command;

/// Writes languages.rs: `LANGUAGES`, the (tag, resw text) of every language in Strings/.
fn embed_languages() {
    println!("cargo:rerun-if-changed=Strings");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("Strings");
    let mut tags: Vec<String> = std::fs::read_dir(&root)
        .expect("the Strings folder")
        .flatten()
        .filter(|e| e.path().join("Resources.resw").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    tags.sort();
    assert!(tags.iter().any(|t| t == "en-US"), "Strings/en-US/Resources.resw is the source text and must exist");
    let mut code = String::from("pub const LANGUAGES: &[(&str, &str)] = &[\n");
    for tag in &tags {
        let path = root.join(tag).join("Resources.resw");
        println!("cargo:rerun-if-changed={}", path.display());
        code.push_str(&format!("    ({tag:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    code.push_str("];\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("languages.rs"), code).unwrap();
}

/// COPYRIGHT_YEAR in src/main.rs: the one place the year is written.
fn copyright_year() -> String {
    let main = std::fs::read_to_string("src/main.rs").unwrap();
    let at = main.find("COPYRIGHT_YEAR: &str = \"").expect("COPYRIGHT_YEAR in src/main.rs") + "COPYRIGHT_YEAR: &str = \"".len();
    main[at..at + 4].to_string()
}

fn main() {
    embed_languages();
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=packaging/app.ico");
    println!("cargo:rerun-if-changed=src/main.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let dir = out.join("manifest");
    std::fs::create_dir_all(&dir).unwrap();

    // The version, author and copyright year, for app.rc and the manifest.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers: Vec<&str> = version.split(['.', '-', '+']).take(3).collect();
    let author = std::env::var("CARGO_PKG_AUTHORS").unwrap();
    let year = copyright_year();
    let header = format!(
        "#define VER_NUMBERS {},0\n#define VER_STRING \"{version}\"\n#define VER_AUTHOR \"{author}\"\n#define VER_COPYRIGHT \"Copyright (C) {year} {author}\"\n",
        numbers.join(",")
    );
    std::fs::write(out.join("version.h"), header).unwrap();
    let manifest =
        std::fs::read_to_string("app.manifest").unwrap().replace("version=\"0.0.0.0\"", &format!("version=\"{}.0\"", numbers.join(".")));
    std::fs::write(out.join("app.manifest"), manifest).unwrap();

    let status = Command::new("windres")
        .args(["--input", "app.rc", "--output-format=coff", "--include-dir"])
        .arg(&out)
        .arg("--output")
        .arg(dir.join("default-manifest.o"))
        .status()
        .expect("windres not found: put MinGW-w64 binutils on PATH (see build.ps1)");
    assert!(status.success(), "windres failed");
    println!("cargo:rustc-link-arg-bins=-B{}/", dir.display().to_string().replace('\\', "/"));
}
