# Contributing

Thank you for helping. BetterEventViewer is MIT licensed; by contributing you agree that your
contribution is under the same license.

1. **Set up.** Install Rust with rustup and Visual Studio's C++ build tools (the *Desktop
   development with C++* workload). `.\build.ps1 -Release -Run` builds and
   starts the app. It needs the Windows App SDK 2 runtime when run from a build folder;
   `docs/BUILDING.md` has the details, the MSIX package and how to install your build.
2. **Find your way.** `docs/ARCHITECTURE.md` explains how the code is organised.
   `AGENTS.md` has the commands, the conventions (text, accessibility, layout, errors) and
   the known traps. They apply to every change, whoever or whatever writes it.
3. **Check your change.** `.\build.ps1 -Check` must pass: formatting, clippy with no
   warnings, and the tests. For anything visible, run the app and look; `AGENTS.md` shows how
   to do that without taking over the screen.
4. **Translations.** Copy `ui/Strings/en-US/Resources.resw` to `ui/Strings/<language>/` and
   translate the values. The comment at the top of that file explains the conventions, and
   `/lang:<language>` runs the app in it. `docs/TRANSLATING.md` has the rest.
5. **Dependencies.** New crates must be MIT-compatible and listed in `THIRD-PARTY-NOTICES.md`.

Bug reports are most useful with the Windows version, what you did, what happened, and the
contents of `%TEMP%\BetterEventViewer.log` if it exists.
