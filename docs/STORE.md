# Publishing to the Microsoft Store

How BetterEventViewer goes to the Microsoft Store, and what's already done for it. Microsoft's
own checklist: [Microsoft Store readiness checklist for MSIX apps](https://learn.microsoft.com/windows/apps/publish/store-readiness-checklist).

## Already in place

- **An MSIX package with everything in it.** The Windows App SDK runtime is part of the package,
  so it needs no framework packages or installer (`ui/packaging/package.ps1`).
- **One restricted capability: `runFullTrust`**, which every desktop (Win32) app has. There's
  no `allowElevation`: **Restart as Administrator** (the toolbar's More menu) uses the standard Windows consent
  prompt, as Run as administrator does, which doesn't need it (and the Store rarely approves it).
- **Windows 11 only** (`MinVersion` 10.0.22000.0): the app is built and tested on Windows 11.
- **Settings in the package's own data folder** (LocalState), so they survive updates and go
  with the app when it's uninstalled. See `ui/src/settings.rs`.
- **No network use of its own, no telemetry, no self-update** (the Store updates it).
- **A privacy policy**: [PRIVACY.md](../PRIVACY.md). The Store requires one for every desktop app.
- **Tested on a clean machine**: the package installs and runs in a fresh Windows Sandbox with
  no network (`sbx run`, see `tools/README.md`).

## Steps

1. **Reserve the name.** In [Partner Center](https://partner.microsoft.com/dashboard), create the
   app and reserve "BetterEventViewer" (this needs a Microsoft Store developer account).
2. **Copy the identity.** Under Product management > Product identity, copy
   `Package/Identity/Name`, `Package/Identity/Publisher` and
   `Package/Properties/PublisherDisplayName` into `ui/packaging/store-identity.json`.
3. **Choose the version.** A Store package's version can't start with 0 and must end in `.0`
   (the last number is the Store's own). It comes from `version` in `Cargo.toml` (1.0.0 for
   the first Store release), so the app, its About dialog, the exe and the package agree.
   Every later submission needs a higher version.
4. **Build the Store bundle.**

   ```powershell
   .\ui\packaging\package.ps1 -Store
   ```

   This is the only command that builds the Store package: without `-Store`, `package.ps1`
   builds a Dev package for this PC, with its own identity (see [BUILDING.md](BUILDING.md#msix-package)).
   It runs the tests and writes `dist\store\<Name>_<version>_arm64_x64.msixbundle`: x64 and arm64, so the app
   runs natively on Arm PCs too (arm64 needs the MSVC ARM64 build tools, see [BUILDING.md](BUILDING.md#arm-arm64)). The
   bundle stays unsigned: Partner Center takes it as it is, and the Store signs it when it
   publishes it.
5. **Publish the privacy policy.** The website in `site/` publishes it at `privacy.html`, rendered
   from `PRIVACY.md` (`.github/workflows/pages.yml`, on every push to main that changes them).
   Pages is on (Settings > Pages > Source: GitHub Actions). The addresses are https://danielmartinoli.github.io/BetterEventViewer/privacy.html (the privacy
   policy URL) and https://danielmartinoli.github.io/BetterEventViewer/ (the website).
6. **Fill in the submission** (below), upload the bundle under Packages, and submit.

## Submission details (draft)

**Pricing and availability**: free; all markets; Windows 11 desktop (x64 and Arm).

**Properties**

- Category: Developer tools (or Utilities & tools).
- Privacy policy URL: the website's `privacy.html`; website: its home page.
- Product declarations: the app doesn't collect personal information; it doesn't depend on
  being installed on removable storage; leave "allow backup and restore" as the default.

**Age ratings**: the questionnaire's answers are all "no" (no user interaction or sharing, no
purchases, no location, no objectionable content), which gives the lowest rating.

**Restricted capabilities (why `runFullTrust`)**:

> BetterEventViewer is a desktop (Win32) app built on WinUI 3 and the Windows Event Log API
> (wevtapi). It reads and manages Windows event logs: local, saved and remote logs, custom views
> and event subscriptions. That API is only available to full-trust desktop apps.

**Notes for certification**:

> BetterEventViewer runs as a standard user. Some logs (such as Security) and actions (clearing
> a log, changing a log's properties) need administrator rights: Restart as Administrator, in the toolbar's More (…) menu,
> restarts it elevated through the standard Windows consent prompt. To test without an account
> or network: start the app, open Windows Logs > System, select an event, and try Settings (the gear
> on the toolbar) > Preview pane on the right, and the toolbar's Filter Current Log and Save Events As buttons.

**Store listing (English)**

- Product name: BetterEventViewer
- Short description: A fast, modern viewer for Windows event logs.
- Description:

  > BetterEventViewer is a fast event log viewer for Windows, built for Windows 11 on WinUI 3.
  > It opens the same logs as Event Viewer (Windows Logs, Applications and Services Logs, saved
  > .evtx files and other computers) and reads them in moments.
  >
  > - An overview of the last week's problems, restarts, shutdowns and app crashes
  > - Search as you type, with filters by level, ID, source, keywords and time
  > - Event details with readable XML, and a preview pane beside or below the list
  > - Custom views, shared with Event Viewer
  > - Event subscriptions and Attach a Task to an event
  > - Light, dark and high-contrast themes; keyboard and screen reader support
  >
  > A native app written in Rust. Free and open source (MIT License).

- Features (up to 20, one line each): reuse the bullets above.
- Keywords (up to 7): event viewer, event log, evtx, windows logs, troubleshooting, sysadmin, diagnostics.
- Screenshots: at least one, 1366 × 768 or larger. `site/assets/events.jpg` and `overview.jpg`
  (1962 × 1251) were taken in a clean Windows Sandbox, so they show no one's own events, names or
  paths; take new ones the same way (`sbx run <bundle> --args /c:System`). At the sandbox's
  screen size the preview pane only fits beside the list at its narrowest, so for `events.jpg`
  end the app, add `PreviewWidth=340` to `settings.ini` in its package's LocalState folder and
  start it again with `BetterEventViewer.exe /c:System`.
- Copyright and trademark info: "By Daniel Martinoli, assisted by Claude".
- Developed by: Daniel Martinoli.

## Before each submission

- `build.ps1 -Check` passes, and the version is higher than the last one published.
- `package.ps1 -Store` builds without errors.
- The bundle installs and runs on a clean machine: `tools\tests\run-tests.ps1 -Sandbox -Bundle
  dist\store\<name>.msixbundle` signs a copy with a throwaway test certificate whose subject is
  the Store `Publisher`, installs it in a sandbox with no network and runs the tests there. That
  tests the package for the PC's own architecture: on an x64 PC, the x64 one; try the arm64 one on
  an Arm PC when you can (the same test-signed bundle installs there).
- Optional: run the Windows App Certification Kit (part of the Windows SDK) on the bundle.
  Partner Center runs the same tests when you submit.
