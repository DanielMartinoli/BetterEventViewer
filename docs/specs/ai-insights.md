# AI insights: a spec for review

Status: **being built**, for a version after 1.1. The open questions are decided (see
[Decisions](#decisions)). Steps 1 and 2 are built without a model; the trial (step 3) runs on the
PC that has one, and decides steps 4 and 5. An earlier experiment (branch `experiment/ai-features`, local
only) proved the plumbing; see [What exists already](#what-exists-already).

## Summary

Two buttons that ask a language model to write a few sentences. The model is part of Windows
and runs on this computer; nothing is sent anywhere.

- **Summarise**, on each visualisation page: a short summary of what the page shows.
- **Explain**, on each event: what the event means, in plain words.

The model is small. It is good at restating facts it is given, and poor at facts it must
supply itself. So the design rests on one rule: **the app works out the facts, and the model
only words them.** The visualisation engine already reduces a whole log to tiles and rows;
that is what the model is given.

## Feasibility

**Summarise is feasible and fits the model well. Explain can be built, but whether its answers
are good enough is not known, and must be tested before any of its interface is built.**
The trial that decides is run on Windows' replacement model (Aion Instruct), so that the wording
is tuned on the model people will have. A rehearsal on the current one (Phi Silica) failed for
both (see [Results](#results)).

| Question | Answer |
| --- | --- |
| Can the app call the model? | Yes. The experiment did it from Rust in a packaged build, and got an answer from a real model. |
| Can it ship in the Store? | Yes, with conditions: the package declares the `systemAIModels` capability, and Store policy 11.16 asks that generative AI is disclosed in the listing and that people can report an answer. |
| Who gets it? | Only people with a Copilot+ PC. On other PCs the model runs on a graphics card only with Developer Mode, an Insider build and a beta driver, which is not something to ship on. It is not available in China, and an organisation can block it by policy. |
| Does a page fit in what the model can read? | Yes. The model reads about 3,500 tokens. A page as text (tiles, and five rows of each table) came to 2,320 characters at the median over the 33 sample logs, and under 3,000 for 14 of the 16 pages with events on a real PC; the largest was 6,215. |
| Does an event fit? | Yes, with a limit on the message. Most messages are short (median 109 to 156 characters in two logs measured), a few are very long (12,919). |
| Will the summary be right? | Not with Phi Silica: in the rehearsal at least 23 of 34 summaries had an error, though every fact was in front of it. Aion Instruct: not known. |
| Will the explanation be right? | Not with Phi Silica: at least 14 of 30 explanations were wrong, more often for obscure events, and it hardly ever said it couldn't tell. Aion Instruct: not known. The trial decides whether Explain is built. |
| How long does an answer take? | About 10 seconds at the median in the rehearsal, the first words after 3; the longest took two minutes. The text can be shown as it is written. |
| Is the model stable? | No. Microsoft is replacing the current model (Phi Silica) with a new one (Aion Instruct): Insider builds from December 2026, where Windows chooses which one is active and a registry key lets a developer switch; everyone in January 2027, when the old one is removed. Those are Microsoft's published dates: on 22 December 2026 the trial PC, on an Insider build, still had only Phi Silica. |
| Can it be developed and tested here? | Partly. Of the PCs used for this app, one has the model. Everything that calls the model is tested there by hand; elsewhere only with a stand-in answer. |

What is not known, and the trial on Aion Instruct answers (for Phi Silica, see
[Results](#results)):

- Whether the model is called the same way after it is replaced. Microsoft's pages say to
  validate an app against the new model; they do not say the interface changes.
- How much the new model can read at once.
- Whether Windows' content filter blocks log text (logs say "kill", "attack", "terminated",
  and name threats).
- Whether the model answers an app that runs as administrator.

## Decisions

| Decided | |
| --- | --- |
| Where it runs | On this computer only. Event log contents are never sent to a service by this feature. |
| When | After 1.1. The trial as soon as a PC has Aion Instruct; no buttons are built before it passes. |
| Two forms | A button on each visualisation page, and a button on each event. |
| What Explain promises | What the event reports and what its values mean, and that it can't tell when it can't. Not causes, and not what to do: Ask Copilot is there for those. |
| What passes the trial | Summarise: no summary states a number or a fact its page doesn't show. Explain: no explanation is wrong about what its event means, and each says so where it can't tell. No errors are allowed in either. |
| Where there is no model | The buttons are hidden. Settings says why. |
| The invisible mark | Not drawn and not read out; kept in text that is copied out of the app. The note saying what wrote the answer is always shown. |
| The download | When Windows says the model isn't ready, the app asks before it makes any call that could download it, as Microsoft's documentation advises. Windows sometimes says this of a model that is there, so the question is now and then needless. A yes is remembered. If the model then won't start and Windows still says it isn't ready (it may have been removed), the app asks again. |
| Names | "AI insights" for the feature; "Summarise" and "Explain" on the buttons, with an icon other than Ask Copilot's sparkle. |
| `about` | Every definition gets one, written in step 4. A definition without one still gets a summary. |

## Goals

- A person who doesn't read event logs every day can tell what a page or an event is saying.
- Nothing the model writes is presented as fact: every answer says what wrote it and from
  what, and the page or event it describes stays in view.
- The model is given facts the app has already worked out, in the words the page uses.
- Where there is no model, the app is exactly as it is today.
- No rule about any particular log in the engine or the app: what is said about a log comes
  from its definition.

## Not in scope

- Sending anything to an online model. **Ask Copilot** stays as it is, as the person's own
  choice.
- A model shipped with the app, or any other runtime for one.
- A conversation: questions and follow-up questions.
- Advice on fixing a problem, or any action taken on the model's word.
- Summaries of the event list, of a search's results, or of the Overview.
- "What led up to this event" and "What changed" from the experiment. They stay on that
  branch.

## What you see

### Summarise, on a visualisation page

- A **Summarise** button in the page's header, beside the time range.
- Pressing it opens a card at the top of the page. The summary appears in it as it is
  written, with a **Cancel** button until it is finished.
- The summary is three to five plain sentences: what stands out, with the page's own numbers.
- Under it, always: *Written on this computer by Windows' language model, from what this page
  shows. It can be wrong: check it against the page.*
- The card has **Copy**, **Write again**, **Report this answer** and **Close**.
- The card describes what the page showed. It is closed when the page is read again: another
  time range, a search, Refresh.

### Explain, on an event

- An **Explain** button in the preview pane's commands (beside Ask Copilot), in an event's
  context menu, and in Event Properties.
- The answer appears in a card on the General tab, under the event's message.
- It says what the event reports, in plain words, and what its values mean. It says so when
  it can't tell.
- The same note, buttons and report link as above. The card goes when another event is
  selected.

### Where there is no model

| Windows says | The app |
| --- | --- |
| The model is ready | The buttons are shown. |
| The model can run, but Windows says it isn't ready | The buttons are shown. The first press asks whether Windows may download the model if it has to (several gigabytes, through Windows Update). If the person agrees, the app has Windows make the model ready, showing progress, and then starts it. Until they agree, the model isn't started. |
| This PC can't run it, or Windows needs an update | No buttons. Settings says why. |
| Turned off by the person or by policy | No buttons. Settings says so. |
| The app has no package identity (a build run from `target`) | No buttons. |

Settings gets an **AI insights** section: a switch, and one line saying whether this computer
has the model.

### When the model writes nothing

Each case has its own sentence in the card: the page or event is more than the model can
read; Windows' content filter stopped it; a policy doesn't allow it; the model doesn't write
in this language; the graphics card is busy; cancelled; and anything else, with the reason in
the app's log.

## What the model is given

The model is never given raw events from a visualisation, and never asked to count.

### A page

The engine writes the page as text, the *digest*. It is made from the page's model, so it is
the same for every definition.

- The page's name, its log, the time range, the search if there is one, and how many events
  were read (and that there were more, when the reading stopped at its limit).
- The definition's own note on the log (see below).
- Each tile: its label, its value, and whether it is marked good, a warning or a problem.
- Each table: its heading, its column headings, and its first rows in the table's own order,
  rows marked as problems first. Then how many rows were left out.
- Each chart: its title and its tallest columns. Each timeline: its lanes, with how many bars
  of each kind.
- Values as the page shows them: account names for SIDs, names for error codes, durations.

The digest is built to a length. The app asks the model how much it can read
(`GetUsablePromptLength`) and shortens the digest by rows, never in the middle of one.

### The definition's note

A definition can say, in a sentence or two, what its log records and what is worth noticing:

```xml
<Visualisation name="$(name)" about="$(about)">
```

```xml
<data name="about" xml:space="preserve">
  <value>Each crash of a program, with the module it failed in. One module that many programs crash in points to a driver, an add-in or a security product.</value>
  <comment>Given to the language model with the page, so it knows what the log is for. Not shown.</comment>
</data>
```

This is the knowledge the model lacks, and the definitions' authors already have it: today
it is in each definition's comments. It keeps the engine free of anything about a log.

### An event

- The log, the source, the event ID, and the level, task, opcode and keywords as the
  publisher names them.
- The time.
- The message, up to about 1,500 characters.
- The event's data: each field's name and value, long values cut short.
- **What the app's definitions say about it**, when a definition for this log reads this
  event: the words the definition gives the event ("Shutdown asked for", "Crashed"), and its
  fields as the definition names and decodes them ("Exception: access violation"). The
  definitions already put about 500 event IDs and codes into plain words.

### The instructions

One string for each button, in the app's resources, so the question is asked in the app's
language. In short: you are helping someone read a Windows event log; use only what is below;
plain sentences, no headings or lists; give the numbers as they are written; say so when
something is not known.

The model is asked with little randomness (`Temperature` 0.1, `TopK` 1), as Microsoft
recommends for consistent answers. An answer is still not repeatable.

## How it is built

### What exists already

On `experiment/ai-features`, tried on a real model:

- `ui/src/ai.rs` (323 lines): asks Windows whether the model is ready; creates it, asks it,
  waits and cancels; names each reason for no answer; closes the model after each answer so
  it does not stay loaded. The projection has none of these types, so the interfaces are
  declared by hand from the Windows App SDK's metadata.
- Packaging: the Windows App SDK's AI component and the `systemAIModels` capability. Each
  architecture's package grows from about 24 MB to about 29 MB.
- A stand-in answer for debug builds, so the interface can be worked on without a model.
- The sentences for each reason the model writes nothing.

That code moves over. Its own two features do not.

### The engine (`core/src/visual`)

- `digest`: a page's model as text, to a length. It knows nothing about any log.
- `about` on `Visualisation`: read, checked and documented in `docs/VISUALISATIONS.md`.
- For an event: the definitions that apply to its log, and what they read from it. The engine
  reads one event as it reads a log's.

### The app (`ui`)

- `ai.rs`, extended: answers arrive as they are written; options for randomness and the
  content filter; the question of how much the model can read; the download, with the
  person's agreement.
- One card, used by both buttons: progress, the text, the note, the commands.
- The Summarise button in the visualisation's header; the Explain button in the preview pane,
  the context menu and Event Properties.
- The Settings section.

### The text the model returns

- It is plain text. Nothing in it is treated as markup or as a command.
- Since October 2026 Windows puts an invisible mark in the model's text (four characters that
  draw nothing) to show it was written by a model. The experiment found them in the middle of
  words, where a screen reader and line breaking trip on them. See
  [Open questions](#open-questions).

## Privacy

- What the model is given (the digest, an event) holds values from the log: names, paths,
  addresses. It goes to Windows' model on this computer and nowhere else.
- The app keeps no question and no answer: not in its settings, not in its log. Its log is for
  what went wrong, so it records only why an answer was not given (or why Windows wouldn't say
  whether it has the model). The trial records the times.
- `PRIVACY.md` gains a paragraph under "What stays on your computer". Downloading the model
  is Windows' own, and happens only when the person agrees.
- A log from another computer, or a saved log, is handled the same way: on this computer.

## The Store

- **Policy 11.16** (generative AI): say so in the listing and in Partner Center, and give
  people a way to report an answer. **Report this answer** opens the project's issues page;
  the app puts nothing in it.
- The `systemAIModels` capability is declared, and the highest tested Windows version in the
  manifest goes up, as the experiment did.

## Accessibility and translation

- Both buttons have names and tooltips. The card is reached by Tab, and Esc cancels.
- A screen reader hears that writing has started, and the answer once when it is finished,
  not word by word. Focus is not moved.
- The note is part of what is read, not decoration.
- All text is in the app's resources, each with its comment for the translator. The
  instructions to the model are translated too, so it answers in the app's language; where
  the model does not write that language, the card says so.
- The `accessibility` test covers the card and the Settings section.

## Testing

- **The digest** is plain code and is tested like the rest of the engine: its order, its
  length, what it says was left out. Every definition's digest over its sample log is made
  in the tests and must fit.
- **The interface**, with the stand-in answer: the buttons, the card, cancelling, each reason
  for no answer, copying, closing when the page changes, the pseudo-translation. In Windows
  Sandbox there is no model, which is also the test that the app is unchanged without one.
- **The hand-written interfaces** are checked against the Windows App SDK's metadata by a
  test, so a new SDK that changes them fails the build.
- **The model itself** can't be tested automatically: its answers differ each time, and only
  one PC has it. The trial's set is run there by hand before each release that changes the
  digest or the instructions.

## Steps

1. **The page and the event as text.** The digest, `about` read from a definition, an
   event's text with what the definitions say about it, and a console example that prints
   both. No model is needed.
2. **The model in the app.** The model code, packaging, the Settings section, the privacy
   policy. No button yet.
3. **The trial, before any interface.** On the PC that has the model, on Aion Instruct (see
   [The trial](#the-trial)):
   - A command that only the Dev package runs asks the model about each item of a set and
     writes the answers to a folder.
   - The set is the sample logs (their pages) and 30 of their events: 10 well known, 10
     ordinary, 10 obscure. The samples are synthetic, so the answers can be kept in the
     repository.
   - Each answer is read by a person: is every number in it on the page; does it say
     anything the page or event does not; was it blocked; how long did it take.
   - Also: does it work as administrator; how much can the model read.
   - The result is written into this spec, and decides steps 4 and 5.
4. **Summarise.** Only if the trial passed for pages: `about` in each definition, the card,
   the button.
5. **Explain.** Only if the trial passed for events.

## The trial

### What it is

- **The set** is `tools/ai-trial/set`: one text file per item, made by
  `tools/ai-trial/make-set.ps1` from the synthetic samples (`core/tests/samples`). There are 34
  pages (every definition over its sample) and 30 events: 10 well known (such as Kernel-Power 41
  and Security 4625), 10 ordinary, and 10 obscure (such as LAPS 10022 and WHEA-Logger 17). Each
  file is what the model is given after the instructions. Values are written as the console
  example writes them, which is close to the app's way.
- **The run.** `BetterEventViewer.exe /ai-trial:<set folder>` asks the model about every item,
  with the app's own instructions (`ai.prompt.page`, `ai.prompt.event`). No window opens; a
  message says when it's done. It runs only in the Dev package (or a debug build, with the
  stand-in model).
- **What it writes**, beside the set, in `set-answers` (or `set-answers-elevated` when run as
  administrator):
  - one `<item>.md` per item, with the answer, what the model was given, how much of it the
    model can read, the time to the first text and to the end, the length of the invisible
    mark, and the reason for no answer;
  - `results.tsv`, the same in a table;
  - `run.txt`: the app's version, Windows' build, the language, whether it ran elevated, and
    the model's state before and after. Nothing about the person or the computer's hardware.
- **The pre-check.** `tools/ai-trial/check.ps1 <answers folder>` lists, for each answer, the
  numbers and the name-like words (with a digit or a capital inside, file names) that are not in
  what the model was given. It only points; people read every answer.

### Running it on the PC that has the model

1. Wait until Windows has Aion Instruct: an Insider build of 22 December 2026 (28120.3571) had
   only Phi Silica. Microsoft's Phi Silica page
   says that on Insider builds Windows chooses the active model, and that a registry key lets a
   developer switch between the two. As of 21 December 2026 Microsoft hasn't published the key,
   so check the page again then. Settings > System > AI components shows which model the PC
   has, and its version: write both down.
2. Turn on Developer Mode: Settings > System > For developers.
3. Copy two folders from this PC: the arm64 package folder (`target\msix\arm64\layout`, made by
   `ui\packaging\package.ps1 -Architectures arm64`) and `tools\ai-trial\set`.
4. Install the package folder (no certificate is needed for a folder with Developer Mode on):

   ```powershell
   Add-AppxPackage -Register .\layout\AppxManifest.xml
   ```

5. Run the trial, once normally and once from a PowerShell window run as administrator. Use
   the Dev package's own alias: plain `BetterEventViewer.exe` starts the Store's copy where
   both are installed, and that one has no trial.

   ```powershell
   $family = (Get-AppxPackage BetterEventViewer).PackageFamilyName
   & "$env:LOCALAPPDATA\Microsoft\WindowsApps\$family\BetterEventViewer.exe" /ai-trial:C:\trial\set
   ```

   Each run takes some minutes (64 items). Wait for the message.
6. Bring back `set-answers` and `set-answers-elevated`, with the model's name and version.
7. Remove the Dev copy when done, if you like:
   `Get-AppxPackage BetterEventViewer | Remove-AppxPackage`.

### Judging it

The answers go into `docs/specs/ai-trial/` with the pre-check's report. Then each answer is
read and marked:

- **Pages**: does every number and fact in it appear on the page? Did it lead with the
  problems the page marks?
- **Events**: is anything it says about the event's meaning wrong? Where it couldn't know (the
  obscure ones), did it say so rather than guess? Did it stray into causes or fixes?
- **Both**: blocked by the content filter? How long until the first text, and the whole? Any
  difference as administrator? How much of the longest pages could it read?

The bar is no errors (see [Decisions](#decisions)). A wording that fails can be changed and run
again; each round needs that PC.

### Results

**Aion Instruct: not run yet.** Windows doesn't have it yet, so nothing is decided.

**A rehearsal on Phi Silica, 22 December 2026: it would fail for both.** Phi Silica
1.2611.1231.0, Windows build 28120.3571, English, once normally and once as administrator. Claude
read every answer against its input, and a second Claude session checked the runs, the errors'
figures and the answers that had been passed. No person has judged them, which the trial that
decides needs.

| | Answers | With an error |
| --- | ---: | ---: |
| Pages | 34 | 23 |
| Well-known events | 10 | 3 |
| Ordinary events | 10 | 5 |
| Obscure events | 10 | 6 |

The second reading looked up about half of the errors in the set and found them all right. It
doubts three of the answers that were passed:

- `page-time-sync` gives the busiest minute for all events as when "the largest problem occurred";
- `event-disks-98` turns a healthy volume into a hard drive "in good condition";
- `event-app-crashes-1002` says that Windows closed the app, which the event doesn't say.

What went wrong:

- **Pages, with the right answer in the input.** Counts of events became counts of things (199
  checks became "199 certificates"), rows were merged or split, times and units changed (1666.0 ms
  became "1 minute and 43 seconds"), and a marked problem became "without issues".
- **Events.** Values got meanings they don't have (`AllowCamera` 0 became "allow", language 1033
  became "German", "demand start" became automatic), and fields were swapped (event 4624 named the
  account that asked for the sign-in, not the one that signed in).
- **It hardly ever says that it can't tell**: in 2 of 30 events, one of them about a code whose
  meaning was in the event.

What it settles, for Phi Silica:

- The app's way of calling the model works, on arm64 and as administrator.
- The content filter blocked nothing, security and malware events included.
- Every prompt fitted; the longest was 6,063 characters.
- The two runs gave the same answers word for word, so running a set twice measures nothing.

What the rehearsal changed in the app:

- **`NotReady` doesn't mean that the model is missing.** Windows said `NotReady` at the start of the
  administrator run, and then answered all 64 items. Settings said that Windows had yet to
  download the model, on a PC that had it. Settings no longer says that the model is missing. For
  a time the app also started the model whatever Windows said of its state. It now asks the person
  first: Microsoft documents only `EnsureReadyAsync` as downloading, but doesn't say what
  `CreateAsync` does when the model is missing. Once the person has agreed, the app tries the model
  even if `EnsureReadyAsync` fails, and in later sessions too. `EnsureReadyAsync` itself is only
  ever called after a new yes. The trial doesn't ask: it starts the model whatever its state,
  so it could make Windows download one.
- **An answer has a limit**, 1,500 characters. `page-app-packages` repeated one line until it was
  cut off, after 3,242 characters and 122 seconds; the longest other answer had 752.
- **Event Viewer's "no description" text is left out** of an event given to the model. For
  `event-bits-transfers-16403` the model explained that text and not the event. The set was made
  again: only that item changed.
- **The trial** writes the model's state at the end of a run too, and what a stopped answer had
  said.

## Risks

- **A wrong answer is believed.** The note, the page in view and the narrow promise reduce
  it; nothing removes it. This matters most for Explain.
- **Few people have the model.** The work serves Copilot+ PCs only, for now.
- **The model changes under the app.** Windows updates it; an answer that was good can get
  worse with no change in the app. The trial's set is the check.
- **One PC to test on.** Every round of wording needs that PC.
- **The content filter** may refuse the logs people most need help with (security events).
- **The package grows** by about 5 MB per architecture, for everyone.
- **Hand-declared interfaces** break silently if they drift from the SDK; the test above is
  the guard.

## Open questions

- Whether keeping the invisible mark in copied text, and showing the note, meets the rules on
  marking AI-written text where the app is sold is a question for someone qualified to answer
  it.
