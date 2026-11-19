# Contributing

Thank you for helping. BetterEventViewer is MIT licensed; by contributing you agree that your
contribution is under the same license.

1. **Set up.** Install Rust with rustup and Visual Studio's C++ build tools (the *Desktop
   development with C++* workload). `.\build.ps1 -Release -Run` builds and starts the app.
   `docs/BUILDING.md` has the details, the Visual Studio solution, the MSIX package and how to
   install your build.
2. **Find your way.** `docs/ARCHITECTURE.md` explains how the code is organised.
   `AGENTS.md` has the commands, the conventions (text, accessibility, layout, errors) and
   the known traps. They apply to every change, whoever or whatever writes it.
3. **Check your change.** `.\build.ps1 -Check` must pass: formatting, clippy with no
   warnings, and the tests. For anything visible, run the app and look; `AGENTS.md` shows how
   to do that without taking over the screen.
4. **Dependencies.** New crates must be MIT-compatible and listed in `THIRD-PARTY-NOTICES.md`.

Bug reports are most useful with the Windows version, what you did, what happened, and the
contents of `%TEMP%\BetterEventViewer.log` if it exists.

## Translating

All text is in `ui/Strings/en-US/Resources.resw` (a standard .resw file; the comment at its top
explains the conventions). To add a language, copy it to `ui/Strings/<language>/Resources.resw`
and translate the values: the build embeds every language it finds there, and a
`Strings\<language>\Resources.resw` beside the executable is picked up without rebuilding. The
app follows the Windows display language; `/lang:<tag>` on the command line or the `Language`
setting overrides it. Only English ships so far.

- Values are named (`{count}`), counted text has plural forms (`.one`, `.other`, …), and no
  sentence is built from fragments. Numbers, sizes, dates and sorting follow the user's regional
  settings.
- Right-to-left languages mirror the whole window.
- `/lang:qps-ploc` shows a pseudo-translation (accented, a third longer, in brackets) for
  spotting text that is not in the table or does not fit; `/lang:qps-plocm` also mirrors the
  layout.
- `cargo test` checks that every key the code uses exists, and that translations only use the
  values the English text has.
- The engine's own text (level and opcode names, validation errors, export labels) is in
  `core/src/text.rs`; the app's table overrides it, so translators see it in the same file.
