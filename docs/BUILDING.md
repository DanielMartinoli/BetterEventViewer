# Building and packaging

How to build BetterEventViewer, package it as an MSIX, sign and install it, and where its pieces
come from. For publishing to the Microsoft Store, see [STORE.md](STORE.md).

## Requirements

- Windows 11, on an x64 or Arm (arm64) PC. Each builds natively for itself, and both build
  both architectures.
- Visual Studio 2022 or later (any edition, or the Build Tools) with the **Desktop development
  with C++** workload: the MSVC build tools (the linker) and a Windows 11 SDK (`rc.exe`, for the
  executable's resources). For the package, which has both architectures, add both **MSVC
  x64/x86 build tools** and **MSVC ARM64 build tools** (Individual components).
- Rust, installed with [rustup](https://rustup.rs). The repository pins the stable MSVC
  toolchain, with both targets, in `rust-toolchain.toml`; rustup installs it on the first
  build, for the PC's own architecture.

Rust finds Visual Studio itself, so no developer prompt is needed: plain `cargo build` works.
`build.ps1` and `package.ps1` check that the C++ tools are installed first, with a message
saying what to add when they aren't.

MSVC builds use the hybrid C runtime (`.cargo/config.toml`), as the Windows App SDK does: the
Visual C++ runtime is linked in, so the app needs no Visual C++ Redistributable, and the
Universal C Runtime, part of Windows, stays a DLL.

## Build and run

```
.\build.ps1 -Release -Run
```

The output is a single ~2 MB `target\release\BetterEventViewer.exe`, for the PC's own
architecture. For the other one, name its target: `cargo build --release --target
x86_64-pc-windows-msvc` (or `aarch64-pc-windows-msvc`) writes `target\<target>\release\`. Run on its own, it needs the
Windows App SDK 2 runtime, 2.7 or later (framework package `Microsoft.WindowsAppRuntime.2`; the
newest one installed is used), loaded through the dynamic dependency API; the MSIX package brings
its own copy.

Tests, lints and formatting, as every change must pass (the engine tests read this computer's
logs; no administrator rights needed):

```
.\build.ps1 -Check
```

## Visual Studio

`BetterEventViewer.sln` opens the workspace in Visual Studio (2022 or later). Cargo still does
the building: the projects are Makefile projects that hand Build, Rebuild and Clean to cargo
(`tools\build\`), naming the platform's target, so the files are in
`target\x86_64-pc-windows-msvc\` (x64) or `target\aarch64-pc-windows-msvc\` (ARM64), as
`cargo build --target …` writes them.

| Project | What it does |
| --- | --- |
| BetterEventViewer (`ui\`) | The app, and the startup project. **F5** runs the platform's `debug\BetterEventViewer.exe` under Visual Studio's native debugger: breakpoints, stepping and variables work in the Rust code. |
| evtcore (`core\`) | The event log engine. |
| Package (`ui\packaging\`) | Runs `package.ps1 -Register` for the chosen platform: the Dev package, installed for you. Not part of Build Solution; right-click it > Build. |

- **Configurations**: Debug and Release are cargo's dev and release profiles. Pick the platform
  of the PC to build natively; the other one cross-compiles (it needs that architecture's MSVC
  build tools, below). An x64 PC can't run an ARM64 build; an Arm PC runs an x64 one emulated.
- **Errors**: compiler errors and warnings appear in the Error List; a double-click opens the line.
- **Files**: the projects list the source files with wildcards, so new files show up after a
  reload. A new source folder needs a line in the project's `.vcxproj.filters`.
- **Tests and lints** have no Visual Studio integration: run `.\build.ps1 -Check` in its terminal
  (View > Terminal).
- **Editing**: Visual Studio colours Rust code but has no Rust IntelliSense of its own.
- **The installed package**: to debug it rather than the build folder's executable, use
  Debug > Other Debug Targets > Debug Installed App Package.

## MSIX package

`ui\packaging\package.ps1` (or `Build-Package.cmd`, which passes its options on) builds one of
two packages:

| Command | What it builds |
| --- | --- |
| `package.ps1 -Register` | **The Dev package**, the default: the release executable for this PC's architecture, laid out as a package folder (`target\msix\<architecture>\layout`) and installed from there. No tests, nothing packed: about half a minute after a change. |
| `package.ps1 -Bundle` | The Dev package, also packed: `dist\BetterEventViewer-Dev_<version>_<architecture>.msixbundle`, for the sandbox test or to sign and install on another PC. |
| `package.ps1 -Store` | **The Store release**: the tests, x64 and arm64, the Store identity, one bundle in `dist\store` (about 47 MB). Only for a Store release; see [STORE.md](STORE.md). |

The Dev package is a different package from the Store's app, so both can be installed: its
identity is `BetterEventViewer` (the Store's is `38560DanielMartinoli.BetterEventViewer`), Start
shows it as "BetterEventViewer Dev", and it has its own settings. Both have the command
`BetterEventViewer`: with both installed, Windows gives it to one of them (Settings > Apps >
Advanced app settings > App execution aliases).

Without `-Register`, a Dev build only writes the package folder. If a Dev copy is already
registered from that folder, the new build is registered in its place either way.

- **Self-contained.** The Windows App SDK runtime the app uses (WinUI 3, Foundation,
  InteractiveExperiences and DWriteCore, from Windows App SDK 2.7.2) is inside the package: its
  activatable classes are in the package manifest and its XAML resources are merged into
  `resources.pri`. Installing the package needs no runtime package. Run from a build folder, the
  app uses the installed runtime instead.
- **What the package adds.** A Start menu entry, the `BetterEventViewer` command (an app execution
  alias that takes the same arguments as the executable), *Open with* for `.evtx` and
  `.etl`, and Restart as Administrator (the standard consent prompt; no `allowElevation`).
  Windows 11 only. Settings and custom views written by the packaged app are kept per package.
- **Tools.** `makeappx` and `makepri` (Microsoft.Windows.SDK.BuildTools) and the runtime come from
  the NuGet cache, or are downloaded from nuget.org on first use. Their versions are pinned at the
  top of `package.ps1`.

### Options

| Option | What it does |
| --- | --- |
| `-Register` | Installs the Dev package folder for the current user (needs Developer Mode, see below). |
| `-Bundle` | Also packs the Dev build into a bundle in `dist`. |
| `-Store` | Builds the Store release instead: both architectures, the tests, the bundle for Partner Center (see [STORE.md](STORE.md)). |
| `-Version 0.2.0.0` | The package version. Default: the version in `Cargo.toml`, with `.0` added. |
| `-Publisher "CN=…"` | The publisher in the Dev package's identity; it must match the signing certificate's subject. |
| `-Architectures x64, arm64` | What to build. Default: this PC's own for a Dev build, x64 and arm64 for `-Store`. |
| `-SkipTests` | With `-Store`: skips the tests before building. A Dev build runs none (`build.ps1 -Check` does). |

To pass a list of architectures, run the script from a PowerShell prompt; `powershell -File`
(and so `Build-Package.cmd`) can't pass lists.

### x64 and Arm (arm64)

Either kind of PC builds both packages: its own natively, the other cross-compiled with MSVC.
A Dev build needs only this PC's own; the Store release needs both. Each architecture needs its **MSVC build tools** component (Visual Studio Installer > Modify >
Individual components: *MSVC x64/x86 build tools*, *MSVC ARM64 build tools*). The Rust targets
for both come with the toolchain (`rust-toolchain.toml`).

An x64 PC can't run the arm64 build, so test it on an Arm PC; an Arm PC runs both, x64
emulated.

"This PC's own" is the machine's architecture, not the shell's: on an Arm PC, a PowerShell
started from an x64 program (Git Bash, an x64 terminal or editor) runs emulated as x64, and the
scripts still build and register the arm64 package. Plain `cargo build` builds for rustup's
default host, which is the PC's own when rustup was installed for it (`rustup show` names it);
an x64 rustup on an Arm PC builds x64 by default.

## Installing a build

Windows only installs a package that is signed with a certificate it trusts. There are two ways
to install your own build:

- **Developer Mode (simplest).** Turn on *Settings > System > For developers > Developer Mode*,
  then run `.\Build-Package.cmd -Register` (or `ui\packaging\package.ps1 -Register`). This
  installs the package folder in place, as Visual Studio does when debugging packaged apps. Run
  it again after each change; settings and custom views are kept.
- **Sign the bundle.** Build it with `-Bundle` (add `-Architectures x64, arm64` for a bundle that
  installs on both kinds of PC), sign `dist\*.msixbundle` with `signtool` and a certificate whose
  subject matches `-Publisher`, trust that certificate on the PC (Trusted People), then double-click the
  bundle to install it. For a quick test on a clean machine, use a throwaway self-signed
  certificate and Windows Sandbox (`sbx run`, see [tools/README.md](../tools/README.md)).

## How the executable is put together

- **Resources.** `ui/build.rs` embeds the application manifest (Common Controls 6 for the standard
  dialogs, per-monitor DPI awareness, long paths), the icon and the version information (version
  and author from `Cargo.toml`): the Windows SDK's `rc.exe` compiles `ui/app.rc` into a `.res`
  file for the linker, with `/MANIFEST:NO` so the linker adds no manifest of its own.
- **Strings.** Every `ui/Strings/<language>/Resources.resw` is embedded in the executable (see
  [Translating](../CONTRIBUTING.md#translating)).
- **The icon.** `ui\packaging\make-assets.ps1` draws it and writes the package logos
  (`ui\packaging\Assets`) and the executable's `app.ico`. `package.ps1` runs it when they're
  missing; run it yourself after changing the drawing.

## Where the app keeps things

- Settings: `settings.ini` in `%LOCALAPPDATA%\Packages\BetterEventViewer_<id>\LocalState` when
  installed, or `%LOCALAPPDATA%\BetterEventViewer` when run from a build.
- Custom views: Event Viewer's own folder (`%ProgramData%\Microsoft\Event Viewer\Views`), shared
  with Event Viewer, or the app's folder when that one isn't writable.
- Unhandled errors: `%TEMP%\BetterEventViewer.log`.
