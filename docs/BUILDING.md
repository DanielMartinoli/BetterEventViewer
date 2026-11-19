# Building and packaging

How to build BetterEventViewer, package it as an MSIX, sign and install it, and where its pieces
come from. For publishing to the Microsoft Store, see [STORE.md](STORE.md).

## Requirements

- Windows 11, x64 (an Arm PC builds too, but the commands below assume x64).
- Rust, installed with [rustup](https://rustup.rs). The repository pins the GNU toolchain in
  `rust-toolchain.toml`; rustup installs it on the first build.
- MinGW-w64 binutils (`dlltool`, `as`, `windres`):

  ```
  winget install BrechtSanders.WinLibs.POSIX.UCRT
  ```

`build.ps1` and `package.ps1` find WinLibs where winget puts it and add it to PATH for the build.
Any other way of getting those tools on PATH works too; then plain `cargo build` is enough.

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

The arm64 package is cross-compiled on an x64 PC with llvm-mingw and the
`aarch64-pc-windows-gnullvm` Rust target:

```
winget install MartinStorsjo.LLVM-MinGW.UCRT
rustup target add aarch64-pc-windows-gnullvm
```

`package.ps1` finds llvm-mingw where winget puts it. A bundle with both architectures is about
47 MB; each PC installs only its own architecture's package. An x64 PC can't run the arm64 build,
so test it on an Arm PC.

## Installing a build

Windows only installs a package that is signed with a certificate it trusts. There are two ways
to install your own build:

- **Developer Mode (simplest).** Turn on *Settings > System > For developers > Developer Mode*,
  then run `.\Build-Package.cmd -Register` (or `ui\packaging\package.ps1 -Register`). This installs the package folder in place, as
  Visual Studio does when debugging packaged apps. Run it again after each change; settings and
  custom views are kept.
- **Sign the bundle.** Sign `dist\*.msixbundle` with `signtool` and a certificate whose subject
  matches `-Publisher`, trust that certificate on the PC (Trusted People), then double-click the
  bundle to install it. For a quick test on a clean machine, use a throwaway self-signed
  certificate and Windows Sandbox (`sbx run`, see [tools/README.md](../tools/README.md)).

## How the executable is put together

- **Resources.** `ui/build.rs` embeds the application manifest (Common Controls 6 for the standard
  dialogs, per-monitor DPI awareness, long paths), the icon and the version information (version
  and author from `Cargo.toml`) with windres. MinGW's GCC links its own `default-manifest.o`, so
  the build supplies ours under that name with `-B`. The arm64 build uses llvm-mingw's windres and
  links the resources directly.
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
