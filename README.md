<p align="right"><b>English</b> · <a href="README.vi.md">Tiếng Việt</a></p>

<p align="center">
  <img src="docs/images/en/hero.png" alt="Twenty Recap: press record, get the recap. A finished recap is open in the app." width="100%">
</p>

<h1 align="center">Twenty Recap</h1>

<p align="center">
  <b>Press Record. Hold your meeting. Press Stop. Read the recap.</b><br>
  A free, open-source meeting recorder for Mac and Windows. It understands meetings in more than 70 languages.
</p>

<p align="center">
  <a href="https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap.dmg"><img src="docs/images/en/download-mac.png" alt="Download for Mac: macOS 15 or later, Apple silicon" width="324"></a>
  <a href="https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap-Setup.exe"><img src="docs/images/en/download-windows.png" alt="Download for Windows: Windows 10 or 11, 64-bit" width="324"></a>
</p>

<p align="center">
  After the download: <a href="#on-a-mac">2 steps on a Mac</a> · <a href="#on-windows">2 steps on Windows</a>
</p>

<p align="center">
  <a href="#what-you-get">What you get</a> ·
  <a href="#install">Install</a> ·
  <a href="#your-data">Your data</a> ·
  <a href="#questions">Questions</a> ·
  <a href="#build-from-source">Build</a>
</p>

---

No bot joins your call, and the others do not have to install anything. Twenty Recap records what is on your screen and
what you hear, so it works with Zoom, Meet, Teams, or anything else that plays on your computer. It turns the talk into
text on your own machine, and then your own Claude writes the recap.

> [!NOTE]
> **Early preview.** We have tried English and Vietnamese only, with little real use so far; English has only been tested
> with computer-made voices. The Windows app has been tried on a real computer, also with little use so far. Try a
> one-minute recording before you rely on it.

## What you get

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/language-dark.png">
  <img src="docs/images/en/language-light.png" alt="After you press Record, the app asks what language the meeting is in: English, Vietnamese, or one from a long list you can search">
</picture></p>

- **One button.** Screen, microphone and computer sound are recorded together.
- **Your meeting's language.** When you press **Record**, the app asks what language the meeting is in. The transcript and
  the recap are written in it. Tick **Don't ask again** if it is always the same. You can change it on the home screen or
  in Settings.
- **More than 70 to choose from.** English and Vietnamese are built in. Spanish, Italian and Portuguese need no download
  either. Any other language is downloaded once, about 30 to 40 MB, the first time you choose it, and then works offline.
  The app's own buttons and menus are in English or Vietnamese.

<details>
<summary><b>All languages, and how accurate they are</b></summary><br>

Afrikaans, Albanian, Amharic, Arabic, Armenian, Assamese, Azerbaijani, Bashkir, Belarusian, Bengali, Bosnian, Bulgarian,
Burmese, Cantonese, Chinese (Simplified and Traditional), Croatian, Czech, Danish, Dutch, English, Estonian, Finnish,
French, Georgian, German, Greek, Gujarati, Hebrew, Hindi, Hungarian, Icelandic, Indonesian, Italian, Japanese, Kannada,
Kazakh, Khmer, Korean, Kurdish (Kurmanji and Sorani), Kyrgyz, Lao, Latvian, Lithuanian, Macedonian, Malay, Malayalam,
Marathi, Mongolian, Norwegian (Bokmål and Nynorsk), Odia, Persian, Polish, Portuguese, Punjabi, Romanian, Russian,
Serbian (Cyrillic and Latin), Sinhala, Slovak, Slovenian, Spanish, Swedish, Tajik, Tamil, Tatar, Telugu, Thai, Turkish,
Turkmen, Ukrainian, Urdu, Uzbek (Cyrillic and Latin), Vietnamese.

Accuracy differs a lot by language. The author of tinyasr, the speech recognition inside the app, publishes the
[error rates for each one](https://dkaraush.github.io/tinyasr/benchmark.html).
</details>

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/record-dark.png">
  <img src="docs/images/en/record-light.png" alt="Recording: a timer, sound levels for you and for the others, and the transcript appearing live">
</picture></p>

- **A live transcript** that tells *you* (your microphone) from *everyone else* (the computer's sound). It is made on
  your computer while people talk.
- **Recordings you already have.** Click **Import a file** on the home screen, or drop an audio or video file there. You
  get the same transcript, recap and chat, but the transcript does not say who is speaking. MP4, MOV, M4A, MP3, WAV and
  more work; WebM and MKV do not on a Mac. An hour of audio takes about 25 seconds to transcribe on an M4 Pro.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/recap-dark.png">
  <img src="docs/images/en/recap-light.png" alt="The recap, with timestamps that open the video, next to a chat with Claude">
</picture></p>

- **A full recap, already written.** Summary, discussion by topic, action items with owners and dates, decisions, open
  questions.
- **Timestamps that work.** Click one and the video plays from there. Slides and demos are captured as they change and
  placed next to the text they belong to.
- **Ask, correct, hand off.** "What do I need to do, and by when?" "Export the action items to Excel." The chat is a full
  Claude Code session with your own skills and connectors. One click continues it in Claude Desktop.
- **Your own words.** Add people, projects and jargon once, under **Names and terms** in Settings, to help get them
  spelled right.
- **The model you want.** In Settings, choose which Claude model writes the recap and how much effort it puts in, or leave
  both on **Automatic**. **Write again** on a meeting makes a new recap, with another model if you like.
- **What it took.** A line above the recap shows how long it took to write, and which model wrote it. Click it for the
  tokens, the time the transcript took, the disk space used and, for a recording, how much you and the others spoke. These
  numbers are kept on your computer.
- **Saved where you want.** Choose a folder once and every recording lands there: video, transcript, recap, screenshots.
- **Updates in one click.** The app tells you when there is a new version, and installs it only when you say so.

## Install

Download it only from this page. To check your copy, compare its SHA-256 with the one in the
[release notes](https://github.com/tai9/twenty-recap/releases/latest). The pictures below are simplified drawings.

### On a Mac

You need macOS 15 or later and Apple silicon (M1 or newer).
**[Download TwentyRecap.dmg](https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap.dmg)** (about 75 MB).

**1. Open the file and drag Twenty Recap to Applications.**

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/install-mac-1-drag-dark.png">
  <img src="docs/images/en/install-mac-1-drag-light.png" alt="Drawing: the Twenty Recap icon with an arrow to the Applications folder" width="560">
</picture></p>

**2. Open it from Applications.** The first time, macOS asks if you want to open an app downloaded from the Internet: click
**Open**.

### On Windows

You need Windows 10 (version 2004 or later) or Windows 11, 64-bit (x64).
**[Download TwentyRecap-Setup.exe](https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap-Setup.exe)**.

Your browser and Windows may both warn you, because the installer is not signed with a paid certificate yet and few people
have downloaded it so far.

**1. If Microsoft Edge holds the file back, click … next to it, then Keep.** In the box that follows, click the arrow beside
**Delete**, then **Keep anyway**. Other browsers have a similar choice. Then open the file. You do not need administrator
rights.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/install-windows-keep-anyway-dark.png">
  <img src="docs/images/en/install-windows-keep-anyway-light.png" alt="Drawing of two messages in Microsoft Edge. In the first, the … button and then Keep are circled. In the second, the arrow beside Delete and then Keep anyway are circled" width="560">
</picture></p>

**2. If Windows says it protected your PC, click More info, then Run anyway.** Then follow the installer.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/install-windows-run-anyway-dark.png">
  <img src="docs/images/en/install-windows-run-anyway-light.png" alt="Drawing of the message Windows protected your PC: first More info is circled, then Run anyway" width="560">
</picture></p>

### The first time you use it

- **On a Mac, allow recording.** The app shows you where. **Screen & System Audio Recording** is required: turn it on,
  then quit the app and open it again. **Microphone** is for your own voice.
- **Connect Claude.** Press **Install and connect Claude**, then sign in when your browser opens. You need a Claude account
  with a plan that includes Claude Code. Without it you still get the video and the transcript.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/connect-claude-dark.png">
  <img src="docs/images/en/connect-claude-light.png" alt="The card in the app with the button Install and connect Claude" width="560">
</picture></p>

- **Press Record.** Wear headphones if you can: the microphone then hears only you, and the two sides stay cleanly apart.

## How it works

| | Step | Where it runs |
| --- | --- | --- |
| **1** | Screen, microphone and computer sound become a video, with a screenshot whenever the picture changes. | Your computer |
| **2** | Speech becomes a transcript while you talk. | Your computer |
| **3** | Claude reads the transcript and the screenshots it needs, and writes the recap. | Claude Code, your account |
| **4** | You read, ask, correct and export. | Claude Code, your account |

Speech recognition is [tinyasr](https://github.com/dkaraush/tinyasr), small models that run on the CPU without a graphics
card. The recap and the chat run through [Claude Code](https://claude.com/claude-code) on your computer, signed in with
your account. There is no Twenty Recap server, account or subscription.

## Your data

**Ask before you record.** Many places require everyone's consent.

| What | Where it goes |
| --- | --- |
| Video and sound | Stay on your computer. A file you import is only read; the app keeps its own copy with the meeting. |
| Transcript | Made on your computer. Sent to Anthropic when Claude writes the recap or answers in the chat. |
| Screenshots | Taken of the whole recorded screen, so a notification can be in one. Claude opens those it needs, which sends them to Anthropic. |
| Language files | Downloaded from GitHub the first time you choose a language that does not come with the app. Nothing about the meeting is sent. |
| Update check | Shortly after it starts and then about once a day, the app asks GitHub for the newest version. Nothing about your meetings is sent. To switch it off, turn off **Check automatically** in Settings. |
| Logs | Stay on your computer. They hold error codes, not what was said. |

- Writing the recap starts by itself when you press stop, or when an import is done. If Claude is not connected, nothing
  from the meeting is sent.
- The app has no analytics and no telemetry. [Anthropic's terms](https://www.anthropic.com/legal) for your plan apply to
  what Claude receives.
- Everything lives in `~/Library/Application Support/com.twentylabs.recap/` on a Mac and
  `%APPDATA%\com.twentylabs.recap\` on Windows. Claude Code also keeps its own record of each conversation in
  `~/.claude/projects/`.
- Deleting a meeting moves its folder and Claude Code's record of it to the Trash. Copies in the folder you chose stay.
- Videos are deleted after 14 days unless you change that in Settings. Imported audio, copies in your folder and your
  original files stay.

### What Claude may do

What other people say in a meeting ends up in front of Claude, so treat it as untrusted input.

- While it **writes the recap**, Claude can only read and edit files, has none of your connectors, and every file other
  than the recap is put back as it was.
- In the **chat** it can do what your Claude Code can. You choose how much it may do without asking. By default it edits
  files of the meeting freely and asks before most other things; rules you already allowed in your own Claude Code
  settings are not asked again. Read what it asks before you allow it.

Found a security problem? Please use [private reporting](https://github.com/tai9/twenty-recap/security/advisories/new),
not a public issue.

## Questions

<details>
<summary><b>Do the others see that I am recording?</b></summary><br>

No. No bot joins and the meeting app is not told. That is why you should tell them yourself.
</details>

<details>
<summary><b>How good is the transcript?</b></summary><br>

The author of tinyasr reports a word error rate of 7.8% for English and 6 to 7% for Vietnamese on public benchmarks;
[other languages](https://dkaraush.github.io/tinyasr/benchmark.html) range from better to much worse. Real meetings are
harder, and names are often misheard. Claude corrects them from context and from your **Names and terms** list. The video
is there to check.
</details>

<details>
<summary><b>What if a meeting mixes two languages?</b></summary><br>

Pick the language people speak most. The transcript follows one language at a time, so words from the other one are often
misheard.
</details>

<details>
<summary><b>How do I update?</b></summary><br>

When there is a new version, a notice appears at the foot of your list of meetings. **What's new** shows the changes, and
**Update and restart** installs it. Nothing is installed before you click, and never during a recording. You can also
press **Check for updates** in Settings. Your meetings stay.

Versions 0.2.1 and older cannot update themselves: download 0.3.0 and install it over the old one, once. On a Mac you then
have to allow recording again.
</details>

<details>
<summary><b>Can I use another AI?</b></summary><br>

Not today. The transcript and the recap are plain Markdown files, so you can take them anywhere.
</details>

<details>
<summary><b>Something failed on Windows. What should I send?</b></summary><br>

Open an [issue](https://github.com/tai9/twenty-recap/issues) with `%APPDATA%\com.twentylabs.recap\logs\app.log`. If
recording did not start, add `capture-last.log` from the same folder. Neither contains what was said.
</details>

## Build from source

This part is for developers. You need [Rust](https://rustup.rs) and [pnpm](https://pnpm.io). On a Mac also Xcode and
[uv](https://docs.astral.sh/uv/); on Windows the Visual Studio C++ build tools and Git Bash.

```sh
git clone https://github.com/tai9/twenty-recap && cd twenty-recap
pnpm install
scripts/build-mac.sh                  # on a Mac: TwentyRecap.dmg
pnpm models && pnpm tauri build       # on Windows: the installer
```

The Mac disk image ends up in `src-tauri/target/release/bundle/dmg/`. You need no keys: without the
maintainer's, it is signed ad-hoc, so macOS asks for the permissions again after each rebuild. The top of the script says
how to sign and notarize it with your own.

To work on the app, or only on its interface with made-up data, see [CONTRIBUTING.md](CONTRIBUTING.md). It has the other
commands, a map of the folders, and what to do before a pull request. Issues and pull requests are welcome.

## Credits and license

[MIT](LICENSE). Built with [Tauri](https://tauri.app), [tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0),
[Silero VAD](https://github.com/snakers4/silero-vad) (MIT) and [Archivo](https://github.com/Omnibus-Type/Archivo) (OFL).
[All bundled licences](src-tauri/resources/licenses/THIRD_PARTY.txt).

Twenty Recap is an independent project. It is not made or endorsed by Anthropic; Claude is their trademark.
