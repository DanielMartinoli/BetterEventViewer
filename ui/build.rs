//! Embeds the executable's resources: the application manifest (Common Controls 6 for the
//! standard dialogs, per-monitor DPI awareness, long paths), the icon and the version
//! information, with the version and author from Cargo.toml. Also embeds the string tables:
//! every `Strings/<language>/Resources.resw` becomes part of the executable (see
//! src/strings.rs). The visualisation definitions (src/visuals) and their string files are
//! embedded the same way.
//!
//! The Windows SDK's rc.exe compiles app.rc into a .res file that is given to the linker, with
//! /MANIFEST:NO so the linker adds no manifest of its own. The build needs the MSVC toolchain.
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

/// Writes visuals.rs: `VISUALS`, the (name, XML) of every visualisation definition in
/// src/visuals, and `VISUAL_STRINGS`, the (language, name, resw text) of every
/// `Strings/<language>/Visualisations/<name>.resw`.
fn embed_visuals() {
    println!("cargo:rerun-if-changed=src/visuals");
    let ui = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let files = |dir: PathBuf, extension: &str| -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == extension))
            .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), p))
            .collect();
        out.sort();
        out
    };
    let mut code = String::from("pub const VISUALS: &[(&str, &str)] = &[\n");
    for (name, path) in files(ui.join("src/visuals"), "xml") {
        println!("cargo:rerun-if-changed={}", path.display());
        code.push_str(&format!("    ({name:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    code.push_str("];\npub const VISUAL_STRINGS: &[(&str, &str, &str)] = &[\n");
    let mut tags: Vec<PathBuf> = std::fs::read_dir(ui.join("Strings")).expect("the Strings folder").flatten().map(|e| e.path()).collect();
    tags.sort();
    for tag in tags.iter().filter(|t| t.is_dir()) {
        for (name, path) in files(tag.join("Visualisations"), "resw") {
            println!("cargo:rerun-if-changed={}", path.display());
            let tag = tag.file_name().unwrap().to_string_lossy();
            code.push_str(&format!("    ({tag:?}, {name:?}, include_str!({:?})),\n", path.display().to_string()));
        }
    }
    code.push_str("];\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("visuals.rs"), code).unwrap();
}

/// The year of first publication, for the copyright in the executable's version information
/// (the same notice as LICENSE). The author is the package's `authors` in Cargo.toml.
const COPYRIGHT_YEAR: &str = "2026";

fn main() {
    embed_languages();
    embed_visuals();
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=packaging/app.ico");
    assert!(
        std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc",
        "BetterEventViewer builds with the MSVC toolchain (see rust-toolchain.toml and docs/BUILDING.md)"
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    // The version, author and copyright year, for app.rc and the manifest.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers: Vec<&str> = version.split(['.', '-', '+']).take(3).collect();
    let author = std::env::var("CARGO_PKG_AUTHORS").unwrap();
    let year = COPYRIGHT_YEAR;
    let header = format!(
        "#define VER_NUMBERS {},0\n#define VER_STRING \"{version}\"\n#define VER_AUTHOR \"{author}\"\n#define VER_COPYRIGHT \"Copyright (C) {year} {author}\"\n",
        numbers.join(",")
    );
    std::fs::write(out.join("version.h"), header).unwrap();
    let manifest =
        std::fs::read_to_string("app.manifest").unwrap().replace("version=\"0.0.0.0\"", &format!("version=\"{}.0\"", numbers.join(".")));
    std::fs::write(out.join("versioned.manifest"), manifest).unwrap();

    let (rc, include) = windows_sdk();
    let res = out.join("app.res");
    let mut command = Command::new(&rc);
    command.args(["/nologo", "/I"]).arg(&out);
    for dir in &include {
        command.arg("/I").arg(dir);
    }
    let status = command.arg("/fo").arg(&res).arg("app.rc").status().unwrap_or_else(|e| panic!("{}: {e}", rc.display()));
    assert!(status.success(), "rc.exe failed");
    println!("cargo:rustc-link-arg-bins={}", res.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
}

/// The Windows SDK's rc.exe (for this PC's architecture) and the include folders app.rc needs
/// (winresrc.h): from a Visual Studio developer prompt's environment, or else the
/// newest SDK in its default place. RC overrides rc.exe.
fn windows_sdk() -> (PathBuf, Vec<PathBuf>) {
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    println!("cargo:rerun-if-env-changed=WindowsSDKVersion");
    let root = std::env::var_os("WindowsSdkDir").map(PathBuf::from).unwrap_or_else(|| {
        let x86 = std::env::var_os("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into());
        PathBuf::from(x86).join(r"Windows Kits\10")
    });
    let version = match std::env::var("WindowsSDKVersion") {
        Ok(v) => v.trim_end_matches('\\').to_owned(),
        // The newest version that has the headers.
        Err(_) => {
            let mut versions: Vec<String> = std::fs::read_dir(root.join("Include"))
                .unwrap_or_else(|_| panic!("no Windows SDK in {}: install it with Visual Studio", root.display()))
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|v| root.join("Include").join(v).join(r"um\winuser.h").is_file())
                .collect();
            versions.sort_by_key(|v| v.split('.').map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
            versions.pop().unwrap_or_else(|| panic!("no Windows SDK headers in {}", root.display()))
        }
    };
    let host = if std::env::var("PROCESSOR_ARCHITECTURE").as_deref() == Ok("ARM64") { "arm64" } else { "x64" };
    let rc = std::env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| root.join("bin").join(&version).join(host).join("rc.exe"));
    let include = root.join("Include").join(&version);
    (rc, vec![include.join("um"), include.join("shared")])
}
