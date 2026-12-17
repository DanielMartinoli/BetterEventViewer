# AI insights: a spec for review

Status: **draft**, for a version after 1.1. Nothing here is built. An earlier experiment
(branch `experiment/ai-features`, local only) proved the plumbing; see
[What exists already](#what-exists-already).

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
Neither should be started before Windows' replacement model is released (January 2027).

| Question | Answer |
| --- | --- |
| Can the app call the model? | Yes. The experiment did it from Rust in a packaged build, and got an answer from a real model. |
| Can it ship in the Store? | Yes, with conditions: the package declares the `systemAIModels` capability, and Store policy 11.16 asks that generative AI is disclosed in the listing and that people can report an answer. |
| Who gets it? | Only people with a Copilot+ PC. On other PCs the model runs on a graphics card only with Developer Mode, an Insider build and a beta driver, which is not something to ship on. It is not available in China, and an organisation can block it by policy. |
| Does a page fit in what the model can read? | Yes. The model reads about 3,500 tokens. A page as text (tiles, and five rows of each table) came to 2,320 characters at the median over the 33 sample logs, and under 3,000 for 14 of the 16 pages with events on a real PC; the largest was 6,215. |
| Does an event fit? | Yes, with a limit on the message. Most messages are short (median 109 to 156 characters in two logs measured), a few are very long (12,919). |
| Will the summary be right? | Probably: the facts are given, and summarising is what the model is made for. It can still misread a number. To be measured in step 0. |
| Will the explanation be right? | Unknown. For a well-known event, likely. For an obscure one the model must supply knowledge it may not have, and a small model tends to answer anyway. To be measured in step 0, and it decides whether Explain is built. |
| How long does an answer take? | Seconds to a minute in the experiment. The text can be shown as it is written. |
| Is the model stable? | No. Microsoft is replacing the current model (Phi Silica) with a new one (Aion Instruct): Insider builds in December 2026, everyone in January 2027, when the old one is removed. Wording tuned on the old model would have to be done again. |
| Can it be developed and tested here? | Partly. Of the PCs used for this app, one has the model. Everything that calls the model is tested there by hand; elsewhere only with a stand-in answer. |

What is not known, and step 0 answers:

- Whether the model is called the same way after it is replaced. Microsoft's pages say to
  validate an app against the new model; they do not say the interface changes.
- How much the new model can read at once.
- Whether Windows' content filter blocks log text (logs say "kill", "attack", "terminated",
  and name threats).
- Whether the model answers an app that runs as administrator.

## Decisions so far

| Decided | |
| --- | --- |
| Where it runs | On this computer only. Event log contents are never sent to a service by this feature. |
| When | After 1.1. |
| Two forms | A button on each visualisation page, and a button on each event. |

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
| The model can run but is not downloaded yet | The buttons are shown. The first press asks before Windows downloads it (several gigabytes, through Windows Update), then shows progress. |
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
- The app keeps no question and no answer: not in its settings, not in its log. Its log
  records only that an answer was written, how long it took, and why one was not.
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
  one PC has it. Step 0's set is run there by hand before each release that changes the
  digest or the instructions.

## Steps

0. **Find out, before any interface.** On the PC that has the model, after the new model is
   released:
   - A console example prints the digest for a definition and a log, and for an event.
   - A debug-only command in the packaged app asks the model for each of a set and writes
     the answers to a folder.
   - The set is the 33 sample logs (their pages) and 30 of their events: 10 well known, 10
     ordinary, 10 obscure. The samples are synthetic, so the answers can be kept in the
     repository.
   - Each answer is read by a person: is every number in it on the page; does it say
     anything the page or event does not; was it blocked; how long did it take.
   - Also: does it work as administrator; how much can the model read.
   - The result is written into this spec, and decides steps 2 and 3.
1. **The model in the app.** The model code, packaging, the Settings section, the privacy
   policy. No button yet.
2. **Summarise.** The digest, `about` in each definition, the card, the button.
3. **Explain.** Only if step 0 passed for events.

## Risks

- **A wrong answer is believed.** The note, the page in view and the narrow promise reduce
  it; nothing removes it. This matters most for Explain.
- **Few people have the model.** The work serves Copilot+ PCs only, for now.
- **The model changes under the app.** Windows updates it; an answer that was good can get
  worse with no change in the app. Step 0's set is the check.
- **One PC to test on.** Every round of wording needs that PC.
- **The content filter** may refuse the logs people most need help with (security events).
- **The package grows** by about 5 MB per architecture, for everyone.
- **Hand-declared interfaces** break silently if they drift from the SDK; the test above is
  the guard.

## Open questions

1. **How much should Explain promise?** What the event says and what its values mean; or
   also likely causes and what to do. Recommended: the first. Causes and fixes need
   knowledge a small model doesn't reliably have, and Ask Copilot is there for them.
2. **What passes step 0?** Recommended: Summarise is built if no summary of the 33 states a
   number or a fact its page doesn't show. Explain is built if none of the 30 is wrong
   about what the event means, and it says it can't tell where it can't.
3. **Where there is no model: hide the buttons, or show them greyed with the reason?**
   Recommended: hide them, and say why in Settings.
4. **The invisible mark.** Recommended: don't draw it or read it out (it breaks words for a
   screen reader), keep it in text that is copied out of the app, and always show the note.
   Whether that meets the rules on marking AI-written text where the app is sold is a
   question for someone qualified to answer it.
5. **The download.** On a PC that can run the model but has not got it, should the app
   offer to have Windows download it? Recommended: yes, asking first.
6. **Names and the icon.** "AI insights" for the feature; "Summarise" and "Explain" on the
   buttons. Ask Copilot already uses the sparkle icon, so these need another.
7. **`about` for all 33 definitions.** Recommended: yes, written in step 2; a definition
   without one still gets a summary.
