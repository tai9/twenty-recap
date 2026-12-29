# Twenty Recap

A personal macOS app: press Record, hold the online meeting, press Stop, and get a transcript (on-device, Vietnamese)
and a recap written by Claude. Requires macOS 15 or later.

## Requirements

- Rust, pnpm, Xcode (for the Swift capture code).
- [Claude Code](https://claude.com/claude-code) installed and logged in (`claude` in a terminal). Without it you still
  get the video and the transcript; the recap can be written later.
- An "Apple Development" certificate in the keychain. A stable signature is what keeps the macOS permissions across
  rebuilds.

## Run and build

```sh
pnpm install
pnpm models                        # download the speech models once
pnpm tauri dev                     # run in development
pnpm tauri build --bundles app     # src-tauri/target/release/bundle/macos/Twenty Recap.app
```

`pnpm dev` alone runs the UI in a browser on fake data.

## Chat and Claude Desktop

The chat in a meeting is a full Claude Code session: your settings, skills and connectors, files and commands, with
the meeting folder as its working directory. You choose the model and how much it may do without asking ("ask",
"edits", "auto"). Rules already allowed in your own Claude Code settings are not asked again, in any of the three.
"Always allow" lasts for that meeting while the app runs.

**Tiếp tục trong Claude Desktop** opens the same conversation in Claude Desktop. A meeting without a session that can
be moved starts a new one there instead. Edits to the recap made in Desktop show up in the app.

The transcript is other people's words, so read what Claude asks to do before allowing it. Writing the recap is locked
to the meeting folder; files it was not meant to add are moved to `quarantine/` and changes to the app's own files are
undone.

## Data

Everything is in `~/Library/Application Support/com.twentylabs.recap/`: `settings.json` and one folder per meeting in
`meetings/` (video, transcript, recap, chat, screenshots, attachments and files Claude made), plus `sessions/`. Old videos are removed after the retention period set in
the app (14 days by default). Deleted and discarded meetings go to the Trash.

The transcript is made on this Mac. For the recap and the chat, Claude Code reads the meeting files and sends them to
Anthropic.

## Permissions

- **Screen & System Audio Recording**: required. Quit and reopen the app after granting it.
- **Microphone**: needed to transcribe your own voice.

Both are under System Settings > Privacy & Security. While `pnpm tauri dev` runs, macOS may ask on behalf of the
terminal instead of the app; grant permissions to the built `.app` for real use.
