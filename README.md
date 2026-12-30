<p align="center">
  <img src="docs/images/hero.png" alt="Twenty Recap: press record, get the minutes" width="100%">
</p>

<h1 align="center">Twenty Recap</h1>

<p align="center">
  <b>Press record. Hold your meeting. Press stop. Read the minutes.</b><br>
  A free, open-source meeting recorder for macOS and Windows that transcribes on your computer and has your own Claude write it up.
</p>

<p align="center">
  <a href="https://github.com/tai9/twenty-recap/releases/latest"><img src="https://img.shields.io/github/v/release/tai9/twenty-recap?label=download&color=e22b08" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/macOS%2015%2B%20%C2%B7%20Windows%2010%2F11-0b0b0c" alt="macOS 15 or later, Windows 10 or 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0b0b0c" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#what-you-get">What you get</a> ·
  <a href="#your-data">Your data</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#questions">Questions</a>
</p>

---

No bot joins your call, and the others do not have to install anything. Twenty Recap records what is on your screen and what you hear,
so it works with Zoom, Meet, Teams, or anything else that plays on your computer.

> [!NOTE]
> **Early preview.** The interface and the speech model are **Vietnamese** today; meetings that mix in English terms are
> what it was made for. The Windows version is new and has had little testing on real machines. Try a one-minute
> recording before you rely on it.

## What you get

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/record-dark.png">
  <img src="docs/images/record-light.png" alt="Recording: a timer, sound levels for you and for the others, and the transcript appearing live">
</picture>

- **One button.** Screen, microphone and system sound are recorded together.
- **A live transcript** that tells *you* (your microphone) from *everyone else* (the computer's sound). It is made on
  your machine, faster than real time.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/recap-dark.png">
  <img src="docs/images/recap-light.png" alt="The minutes, with timestamps that open the video, next to a chat with Claude">
</picture>

- **Full minutes, already written.** Summary, decisions, discussion by topic, tasks with owners and dates, open points.
- **Timestamps that work.** Click one and the video plays from there. Slides and demos are captured as they change and
  placed next to the text they belong to.
- **Ask, correct, hand off.** "What do I have to do, and by when?" "Export the tasks to Excel." The chat is a full Claude
  Code session with your own skills and connectors. One click continues it in Claude Desktop.
- **Your own words.** Give it names, projects and jargon once; they are spelled right from then on.
- **Saved where you want.** Choose a folder once and every recording lands there: video, transcript, minutes,
  screenshots.

## How it works

| | Step | Where it runs |
| --- | --- | --- |
| **1** | Screen, microphone and system sound become a video, with a screenshot whenever the picture changes. | Your computer |
| **2** | Speech becomes a transcript while you talk. | Your computer |
| **3** | Claude reads the transcript and the screenshots it needs, and writes the minutes. | Claude Code, your account |
| **4** | You read, ask, correct and export. | Claude Code, your account |

Speech recognition is [tinyasr](https://github.com/dkaraush/tinyasr), a 35 MB model that runs on the CPU. The minutes and
the chat run through [Claude Code](https://claude.com/claude-code) on your machine, signed in with your account. There is
no Twenty Recap server, account or subscription.

## Install

You need a Claude plan that includes Claude Code. Without one you still get the video and the transcript.

### Windows 10 (2004 or later) and 11, x64

1. Download the installer from [Releases](https://github.com/tai9/twenty-recap/releases/latest). Get it only from there,
   and compare its SHA-256 with the one in the release notes.
2. Run it. It is not code-signed yet, so Windows may say it protected your PC: choose **More info**, then **Run anyway**.
   No administrator rights are needed.
3. Press **Cài và kết nối Claude** (install and connect Claude) and sign in in the browser. No terminal needed.
4. Press **Bắt đầu ghi** (start recording).

### macOS 15 or later, Apple silicon

There is no ready-made download yet, because it has to be notarized by Apple first. [Build it](#build-from-source); it
takes a few minutes.

macOS asks for two permissions, under System Settings > Privacy & Security: **Screen & System Audio Recording**
(required; quit and reopen the app after granting it) and **Microphone** (for your own voice).

> [!TIP]
> Wear headphones. The microphone then hears only you, and the two sides stay cleanly apart.

## Your data

**Ask before you record.** Many places require everyone's consent.

| What | Where it goes |
| --- | --- |
| Video and sound | Stay on your computer. |
| Transcript | Made on your computer. Sent to Anthropic when Claude writes the minutes or answers in the chat. |
| Screenshots | Taken of the whole recorded display, so a notification can be in one. Claude opens those it needs, which sends them to Anthropic. |
| Logs | Stay on your computer. They hold error codes, not what was said. |

- Writing the minutes starts by itself when you press stop. If Claude is not connected, nothing is sent.
- The app has no analytics and no telemetry. [Anthropic's terms](https://www.anthropic.com/legal) for your plan apply to
  what Claude receives.
- Everything lives in `~/Library/Application Support/com.twentylabs.recap/` on macOS and
  `%APPDATA%\com.twentylabs.recap\` on Windows. Claude Code also keeps its own record of each conversation in
  `~/.claude/projects/`.
- Deleting a meeting moves its folder and Claude Code's record of it to the Trash. Copies in the folder you chose stay.
- Videos are deleted after 14 days unless you change that in Settings. Copies in your folder are not.

### What Claude may do

What other people say in a meeting ends up in front of Claude, so treat it as untrusted input.

- While it **writes the minutes**, Claude can only read and edit files, has none of your connectors, and every file other
  than the minutes is put back as it was.
- In the **chat** it can do what your Claude Code can. You choose how much it may do without asking. By default it edits
  files of the meeting freely and asks before most other things; rules you already allowed in your own Claude Code
  settings are not asked again. Read what it asks before you allow it.

Found a security problem? Please use [private reporting](https://github.com/tai9/twenty-recap/security/advisories/new),
not a public issue.

## Questions

<details>
<summary><b>Will there be an English version?</b></summary><br>

It is the next big step. All interface text is in [`src/strings.ts`](src/strings.ts), and tinyasr has models for 75
languages, so it is a matter of a language setting and a translation. Help is welcome.
</details>

<details>
<summary><b>Do the others see that I am recording?</b></summary><br>

No. No bot joins and the meeting app is not told. That is why you should tell them yourself.
</details>

<details>
<summary><b>How good is the transcript?</b></summary><br>

tinyasr reports a word error rate of 6 to 7% for Vietnamese on public benchmarks. Real meetings are harder, and English
terms are often misheard; Claude corrects them from context and from your word list. The video is there to check.
</details>

<details>
<summary><b>Can I use another AI?</b></summary><br>

Not today. The transcript and the minutes are plain Markdown files, so you can take them anywhere.
</details>

<details>
<summary><b>Something failed on Windows. What should I send?</b></summary><br>

Open an issue with `%APPDATA%\com.twentylabs.recap\logs\app.log`. If recording did not start, add `capture-last.log` from
the same folder. Neither contains what was said.
</details>

## Build from source

You need [Rust](https://rustup.rs) and [pnpm](https://pnpm.io). On macOS also Xcode; on Windows the Visual Studio C++ build
tools and Git Bash.

```sh
git clone https://github.com/tai9/twenty-recap && cd twenty-recap
pnpm install
pnpm models                                                   # speech models, once
APPLE_SIGNING_IDENTITY=- pnpm tauri build --bundles app       # macOS
pnpm tauri build                                              # Windows
```

The Mac app ends up in `src-tauri/target/release/bundle/macos/`. With `-` macOS asks for the permissions again after each
rebuild; leave the variable out if you have an "Apple Development" certificate, and they stay.

| Command | What it does |
| --- | --- |
| `pnpm dev` | The interface in a browser, on made-up data. The quickest way to work on it. |
| `pnpm tauri dev` | The real app in development. |
| `pnpm test` and `cargo test --workspace` (in `src-tauri`) | All tests. |
| `scripts/build-windows.sh` | The Windows installer, built on a Mac. |
| `scripts/third-party.py` | Updates the bundled licences after a dependency change. |

```
src/                    React interface
src-tauri/src/          the app: commands, jobs, saving
src-tauri/crates/
  capture/              screen and sound (Swift on macOS, Windows.Graphics.Capture and WASAPI on Windows)
  core/                 transcription, echo removal, storage
  claude/               runs Claude Code, permissions, setup
```

Issues and pull requests are welcome. For anything large, open an issue first.

## Credits and license

[MIT](LICENSE). Built with [Tauri](https://tauri.app), [tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0),
[Silero VAD](https://github.com/snakers4/silero-vad) (MIT) and [Archivo](https://github.com/Omnibus-Type/Archivo) (OFL).
[All bundled licences](src-tauri/resources/licenses/THIRD_PARTY.txt).

Twenty Recap is an independent project. It is not made or endorsed by Anthropic; Claude is their trademark.
