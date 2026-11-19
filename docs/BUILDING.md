# Building and packaging

How to build BetterEventViewer, package it as an MSIX, sign and install it, and where its pieces
come from. For publishing to the Microsoft Store, see [STORE.md](STORE.md).

## Requirements

- Windows 11, x64 (an Arm PC builds too, but the commands below assume x64).
- Visual Studio 2022 or later (any edition, or the Build Tools) with the **Desktop development
  with C++** workload: the MSVC build tools (the linker) and a Windows 11 SDK (`rc.exe`, for the
  executable's resources).
- Rust, installed with [rustup](https://rustup.rs). The repository pins the MSVC toolchain in
  `rust-toolchain.toml`; rustup installs it on the first build.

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

The output is a single ~2 MB `target\release\BetterEventViewer.exe`. Run on its own, it needs the
Windows App SDK 2 runtime (framework package `Microsoft.WindowsAppRuntime.2`), loaded through the
dynamic dependency API; the MSIX package brings its own copy.

Tests, lints and formatting, as every change must pass (the engine tests read this computer's
logs; no administrator rights needed):

```
.\build.ps1 -Check
```

## Visual Studio

`BetterEventViewer.sln` opens the workspace in Visual Studio (2022 or later). Cargo still does
the building: the projects are Makefile projects that hand Build, Rebuild and Clean to cargo
(`tools\Cargo.props`, `tools\vs-cargo.ps1`), so Visual Studio and the command line produce the
same files in `target\`.

| Project | What it does |
| --- | --- |
| BetterEventViewer (`ui\`) | The app, and the startup project. **F5** runs `target\debug\BetterEventViewer.exe` under Visual Studio's native debugger: breakpoints, stepping and variables work in the Rust code. |
| evtcore (`core\`) | The event log engine. |
| Package (`ui\packaging\`) | Runs `package.ps1 -Register`: the MSIX bundle, installed for you. Not part of Build Solution; right-click it > Build. |

- **Configurations**: Debug and Release are cargo's dev and release profiles. The ARM64 platform
  cross-compiles (it needs the ARM64 build tools, below) and can't be run on an x64 PC.
- **Errors**: compiler errors and warnings appear in the Error List; a double-click opens the line.
- **Files**: the projects list the source files with wildcards, so new files show up after a
  reload. A new source folder needs a line in the project's `.vcxproj.filters`.
- **Tests and lints** have no Visual Studio integration: run `.\build.ps1 -Check` in its terminal
  (View > Terminal).
- **Editing**: Visual Studio colours Rust code but has no Rust IntelliSense of its own.
- **The installed package**: to debug it rather than the build folder's executable, use
  Debug > Other Debug Targets > Debug Installed App Package.

## MSIX package

Double-click `Build-Package.cmd`, or run `ui\packaging\package.ps1`. It runs the tests, builds the
release executable and writes `dist\BetterEventViewer_<version>_x64.msixbundle` (about 24 MB) in
about 30 seconds.

- **Self-contained.** The Windows App SDK runtime the app uses (WinUI 3, Foundation,
  InteractiveExperiences and DWriteCore, from Windows App SDK 2.5.1) is inside the package: its
  activatable classes are in the package manifest and its XAML resources are merged into
  `resources.pri`. Installing the package needs no runtime package. Run from a build folder, the
  app uses the installed runtime instead.
- **What the package adds.** A Start menu entry, the `BetterEventViewer` command (an app execution
  alias that takes the same arguments as the executable), *Open with* for `.evtx`, `.evt` and
  `.etl`, and Restart as Administrator (the standard consent prompt; no `allowElevation`).
  Windows 11 only. Settings and custom views written by the packaged app are kept per package.
- **Tools.** `makeappx` and `makepri` (Microsoft.Windows.SDK.BuildTools) and the runtime come from
  the NuGet cache, or are downloaded from nuget.org on first use. Their versions are pinned at the
  top of `package.ps1`.

### Options

| Option | What it does |
| --- | --- |
| `-Register` | Installs the built package folder for the current user (needs Developer Mode, see below). |
| `-Version 0.2.0.0` | The package version. Default: the version in `Cargo.toml`, with `.0` added. |
| `-Publisher "CN=…"` | The publisher in the package identity; it must match the signing certificate's subject. |
| `-Architectures x64, arm64` | What to build and bundle. Default: x64, or both with `-Store`. |
| `-SkipTests` | Skips the tests before building. |
| `-Store` | Builds the bundle for Partner Center (see [STORE.md](STORE.md)). |

Pass a list of architectures from a PowerShell prompt (`.\ui\packaging\package.ps1 -Architectures
x64, arm64`); `powershell -File` can't pass lists.

### Arm (arm64)

The arm64 package is cross-compiled on an x64 PC with MSVC. It needs the **MSVC ARM64 build
tools** component (Visual Studio Installer > Modify > Individual components) and the Rust target:

```
rustup target add aarch64-pc-windows-msvc
```

A bundle with both architectures is about
47 MB; each PC installs only its own architecture's package. An x64 PC can't run the arm64 build,
so test it on an Arm PC.

## Installing a build

Windows only installs a package that is signed with a certificate it trusts. There are two ways
to install your own build:

- **Developer Mode (simplest).** Turn on *Settings > System > For developers > Developer Mode*,
  then run `.\Build-Package.cmd -Register` (or `ui\packaging\package.ps1 -Register`). This
  installs the package folder in place, as Visual Studio does when debugging packaged apps. Run it again after each change; settings and
  custom views are kept.
- **Sign the bundle.** Sign `dist\*.msixbundle` with `signtool` and a certificate whose subject
  matches `-Publisher`, trust that certificate on the PC (Trusted People), then double-click the
  bundle to install it. For a quick test on a clean machine, use a throwaway self-signed
  certificate and Windows Sandbox (`sbx run`, see [tools/README.md](../tools/README.md)).

## How the executable is put together

- **Resources.** `ui/build.rs` embeds the application manifest (Common Controls 6 for the standard
  dialogs, per-monitor DPI awareness, long paths), the icon and the version information (version
  and author from `Cargo.toml`): the Windows SDK's `rc.exe` compiles `ui/app.rc` into a `.res`
  file for the linker, with `/MANIFEST:NO` so the linker adds no manifest of its own. (The GNU
  toolchain still works for x64, with MinGW-w64 on PATH: `cargo +stable-x86_64-pc-windows-gnu
  build`.)
- **Strings.** Every `ui/Strings/<language>/Resources.resw` is embedded in the executable (see
  [TRANSLATING.md](TRANSLATING.md)).
- **The icon.** `ui\packaging\make-assets.ps1` draws it and writes the package logos
  (`ui\packaging\Assets`) and the executable's `app.ico`. `package.ps1` runs it when they're
  missing; run it yourself after changing the drawing.

## Where the app keeps things

- Settings: `settings.ini` in `%LOCALAPPDATA%\Packages\BetterEventViewer_<id>\LocalState` when
  installed, or `%LOCALAPPDATA%\BetterEventViewer` when run from a build.
- Custom views: Event Viewer's own folder (`%ProgramData%\Microsoft\Event Viewer\Views`), shared
  with Event Viewer, or the app's folder when that one isn't writable.
- Unhandled errors: `%TEMP%\BetterEventViewer.log`.
