# Twenty Recap

A personal app for macOS and Windows: press Record, hold the online meeting, press Stop, and get a transcript
(on-device, Vietnamese) and a recap written by Claude. Requires macOS 15 or later, or Windows 10 2004 / Windows 11
(x64). The two machines are independent; nothing syncs.

## Using it on Windows

1. Run `Twenty Recap_<version>_x64-setup.exe`. It is not signed, so Windows may show "Windows protected your PC":
   choose **More info**, then **Run anyway**. It installs for the current user, without administrator rights, and
   downloads WebView2 if the machine does not have it.
2. On the first screen press **Cài và kết nối Claude** and sign in in the browser. No terminal is needed. A Claude
   subscription is required.
3. For **Tiếp tục trong Claude Desktop**, install [Claude Desktop](https://claude.com/download).
4. Press **Bắt đầu ghi**. If your own voice is missing, open Settings > Privacy & security > Microphone and let
   desktop apps use it.

Data is in `%APPDATA%\com.twentylabs.recap\`; uninstalling the app keeps it. If something fails, send the logs:

- `%APPDATA%\com.twentylabs.recap\logs\app.log` (and `app.log.1`): kinds of errors and their codes, not what was said.
- `%APPDATA%\com.twentylabs.recap\logs\capture-last.log`: why the last recording that did not start failed.
- `capture.log` in a meeting's folder: how that recording went.

## Claude Code

The recap and the chat run through [Claude Code](https://claude.com/claude-code). When it is missing or signed out,
the app offers one button that runs Anthropic's official installer and `claude auth login`. It never signs out.
Without Claude you still get the video and the transcript; the recap can be written later.

## Requirements to build

- Rust, pnpm, Xcode (for the Swift capture code).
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

The Windows installer can be built on the Mac with `scripts/build-windows.sh` (needs `brew install llvm makensis`,
`cargo install cargo-xwin` and `rustup target add x86_64-pc-windows-msvc`). On Windows itself, with the Visual Studio
C++ build tools, fetch the models from Git Bash (`bash scripts/fetch-models.sh`), then run `pnpm tauri build`.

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

Everything is in `~/Library/Application Support/com.twentylabs.recap/` (on Windows
`%APPDATA%\com.twentylabs.recap\`): `settings.json` and one folder per meeting in
`meetings/` (video, transcript, recap, chat, screenshots, attachments and files Claude made), plus `sessions/`. Old videos are removed after the retention period set in
the app (14 days by default). **Lưu vào…** in a meeting copies its video, transcript, recap, screenshots and files to a
folder you pick; those copies are never removed by the app. Deleted and discarded meetings go to the Trash (the Recycle Bin).

The transcript is made on this computer. For the recap and the chat, Claude Code reads the meeting files and sends them to
Anthropic.

## Permissions on macOS

- **Screen & System Audio Recording**: required. Quit and reopen the app after granting it.
- **Microphone**: needed to transcribe your own voice.

Both are under System Settings > Privacy & Security. While `pnpm tauri dev` runs, macOS may ask on behalf of the
terminal instead of the app; grant permissions to the built `.app` for real use.
