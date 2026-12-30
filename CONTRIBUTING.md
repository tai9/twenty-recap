# Contributing

Thank you for helping. Twenty Recap is a small project, so a clear bug report or a fixed typo is worth as much as code.

## Ways to help

- **Report a bug.** Open an [issue](https://github.com/tai9/twenty-recap/issues): what you did, what you expected, what
  happened, and your system. Never attach a real meeting, transcript or screenshot of one; record a minute of a public
  video instead. On Windows, add `%APPDATA%\com.twentylabs.recap\logs\app.log`. There is no such file on a Mac.
- **Pick an issue.** Start with a [good first issue](https://github.com/tai9/twenty-recap/labels/good%20first%20issue) or
  one marked [help wanted](https://github.com/tai9/twenty-recap/labels/help%20wanted). If it is large, comment before you
  start, so we agree on the way.
- **Translate.** Correct the English or Vietnamese texts, or open an issue if you want to add a language.
- **Test.** Record a short meeting in your language, or on a computer unlike ours, and tell us how it went.

## Run it

**The interface only.** You need [pnpm](https://pnpm.io), no Rust. It runs in the browser on made-up meetings, which is
enough for most work on the interface.

```sh
pnpm install
pnpm dev        # http://localhost:1430
```

Add `?lang=vi` for Vietnamese and `?scenario=` for a special case, for example `?lang=vi&scenario=no-claude`. Useful ones
are `empty`, `no-permission`, `no-claude`, `failed` and `download-error`; all are listed at the top of
[`src/api/mock.ts`](src/api/mock.ts).

**The whole app.** You also need [Rust](https://rustup.rs), and Xcode on a Mac or the Visual Studio C++ build tools and
Git Bash on Windows.

```sh
pnpm models     # the speech models, once
pnpm tauri dev
```

`pnpm tauri dev` signs nothing, so on a Mac it needs no certificate. `pnpm tauri build` does sign, and the configuration
names a certificate you may not have: use `scripts/build-mac.sh`, or put `APPLE_SIGNING_IDENTITY=-` in front.

You need no keys. Without the maintainer's, `scripts/build-mac.sh` signs the app ad-hoc, and neither build script makes the
files the app updates itself with.

## Where things are

```
src/                    React interface
  features/             one folder per screen
  strings/              every text of the interface, in en.ts and vi.ts
  api/                  the calls to the app, and the made-up data
src-tauri/src/          the app: commands, jobs, saving
src-tauri/crates/
  capture/              screen and sound (Swift on macOS, Windows.Graphics.Capture and WASAPI on Windows)
  core/                 languages, transcription, echo removal, storage
  claude/               runs Claude Code, permissions, setup
  lang/                 English or Vietnamese for the texts that come from Rust
scripts/                builds, releases, speech models, bundled licences
```

## Before a pull request

```sh
pnpm test && pnpm typecheck
cd src-tauri && cargo test --workspace
```

There is no CI; the maintainer runs these by hand. On a Mac the speech tests also need `ffmpeg`.

- One topic per pull request, and a test for each bug you fix.
- Every text people see is in both English and Vietnamese: `en.ts` and `vi.ts`, or `tr!` and `trf!` in Rust. If you do not
  speak one of them, say so and the maintainer will fill it in.
- Add screenshots when the interface changes, with made-up data only.
- A new dependency needs a reason. After adding one, run `scripts/third-party.py` to update the bundled licences.

## What will not be merged

People trust this app with their meetings, so these are refused however well they are made:

- sending meeting data anywhere new without saying so in the app;
- analytics or telemetry;
- reading or reusing the web sessions of Claude or any other site;
- letting Claude do more without asking.

## The rest

Only the maintainer merges and publishes releases. What you contribute is under the [MIT licence](LICENSE). Found a
security problem? Please use [private reporting](https://github.com/tai9/twenty-recap/security/advisories/new), not a
public issue.
