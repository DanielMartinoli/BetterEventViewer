# BetterEventViewer privacy policy

BetterEventViewer is an event log viewer that runs on your computer. It doesn't collect,
store or send anything about you to its developer or to anyone else. It has no telemetry,
analytics, advertising or accounts, and it doesn't connect to the internet on its own.

## What the app reads

The app reads the Windows event logs you open: the logs on this computer, saved log files
you open, and the logs of another computer you choose to connect to. Event logs can contain
personal information, such as user names, computer names, file paths and network addresses.
The app shows these to you and nothing else: nothing it reads leaves your computer unless you
choose one of the actions below.

## What stays on your computer

- **Settings** (window layout, columns, recent searches, the logs you last opened) are kept in a
  file in the app's own data folder. Uninstalling the app removes it.
- **Custom views** are saved where Event Viewer keeps its own (so both apps share them) or,
  without administrator rights, in the app's own folder.
- **Error reports**: if the app fails, it writes what went wrong to `BetterEventViewer.log` in
  your temporary folder. It isn't sent anywhere.
- **Files you save** (events exported to a file) go where you choose.
- **AI insights** (Summarise and Explain), where Windows has its on-device language model, give
  the page or event you ask about to that model, which runs on this computer. Nothing is sent to
  Microsoft or anyone else, and the app keeps neither the question nor the answer. If Windows has
  yet to download the model, the app asks you first; Windows then downloads it through Windows
  Update. You can turn AI insights off in Settings.

## When information leaves your computer

Only when you ask for it:

- **Search the web for this event** opens your web browser on a Bing search for the event's ID
  and source.
- **Ask Copilot** opens Microsoft Copilot with a question about the selected event, including
  its log, source, ID, level, time and message (the message can contain personal information).
  The question is also copied to your clipboard.
- **Connecting to another computer** uses the user name and password you type in the standard
  Windows sign-in prompt to open that computer's logs. The app doesn't save them.
- **Subscriptions**: a password you give for a subscription is handed to the Windows Event
  Collector service, which keeps it; the app doesn't.
- **Copy** puts the events you copy on the clipboard.

What happens next is up to Bing, Copilot, or the computer you connect to, under their own terms
and privacy statements, such as the
[Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement).

## Changes and contact

If a future version changes any of this, this policy will be updated with it. Questions about
privacy: contact the developer, Daniel Martinoli, through the app's Microsoft Store page.
