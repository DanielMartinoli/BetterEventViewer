# Translating


All text is in `ui/Strings/en-US/Resources.resw` (a standard .resw file; the comment at its top explains the
conventions). To add a language, copy it to `ui/Strings/<language>/Resources.resw` and translate the values: the
build embeds every language it finds there, and a `Strings\<language>\Resources.resw` beside the executable is
picked up without rebuilding. The app follows the Windows display language; `/lang:<tag>` on the command line or
the `Language` setting overrides it. Only English ships so far.

- Values are named (`{count}`), counted text has plural forms (`.one`, `.other`, …), and no sentence is built from
  fragments. Numbers, sizes, dates and sorting follow the user's regional settings.
- Right-to-left languages mirror the whole window.
- `/lang:qps-ploc` shows a pseudo-translation (accented, a third longer, in brackets) for spotting text that is
  not in the table or does not fit; `/lang:qps-plocm` also mirrors the layout.
- `cargo test` checks that every key the code uses exists, and that translations only use the values the
  English text has.
- The engine's own text (level and opcode names, validation errors, export labels) is in `core/src/text.rs`; the
  app's table overrides it, so translators see it in the same file.
