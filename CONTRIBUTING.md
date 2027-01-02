# Contributing

Thanks for helping improve this project.

## Suggest a change

For substantial new features or unclear behavior, open an Issue with the problem, expected result, and relevant example. Small typo fixes need not start with an Issue.

## Submit a change

1. Read the project's `README.md` and any relevant instructions.
2. Make a small, focused change on a topic branch.
3. Run the relevant tests or previews, and disclose any checks you could not run.
4. Open a pull request explaining **what**, **why**, and **how it was checked**.
5. Review the full diff, avoid accidental unrelated edits, and wait for the maintainer to approve merging.

If you used AI, review generated content and code yourself; do not claim verification you did not perform. AI agents should follow [AGENTS.md](AGENTS.md).

## Records and documentation

Use Git history for routine edits. Update [CHANGELOG.md](CHANGELOG.md) when a change materially affects users. Only create a detailed record under [records/](records/README.md) when a decision or evaluation merits preserving its reasoning or evidence.

Do not submit passwords, tokens, personal or confidential data, or material you do not have rights to publish.

## Building

On a Mac with [Rust](https://rustup.rs) and the Xcode Command Line Tools:

```sh
rustup target add aarch64-apple-darwin
scripts/build-mac.sh
```

The app is written to `dist/Maildown.app`. `scripts/cross-build.sh` builds the same app on Linux; its header lists the tools it needs.

The app was first called MailShelf. Its settings folder (`~/Library/Application Support/MailShelf`) and bundle identifier keep that name on purpose, because changing them would lose existing mailboxes and sign-ins.

On Windows, `cargo build --release --locked` writes `target/release/maildown.exe`, which needs no other files. Code that only Windows uses is in `src/win.rs`.

## Releasing

Only a maintainer decides when to release.

1. In a pull request, set the version in `Cargo.toml`, `Cargo.lock` and `mac/Info.plist`, and rename `## Unreleased` in `CHANGELOG.md` to `## [version] - YYYY-MM-DD` with a new, empty `## Unreleased` above it. `python3 scripts/release-notes.py` tells you if something is missing.
2. Merge it, then open **Actions → Release → Run workflow** on `main`, or push a tag such as `v2.10.0`.

GitHub then runs the tests, unless the merged pull request already passed with the same files. It builds the app and its Chromium trial version on a Mac, builds the Windows version, and publishes all three. Nothing is published if a test fails or the version already exists.

## Project-specific checks

The end-to-end test runs on Linux, because the same code also builds against WebKitGTK. On Ubuntu 24.04:

```sh
sudo apt-get install libwebkit2gtk-4.1-dev libxdo-dev xvfb xdotool
cargo test --locked
cargo build --locked
node tests/ui.mjs
xvfb-run -a -s "-screen 0 1240x800x24" python3 tests/smoke.py
```

On a Mac:

```sh
cargo build --locked
scripts/bundle.sh target/debug/maildown
codesign --force --sign - dist/Maildown.app
python3 tests/mac.py
```

On Windows, with Rust and the Visual Studio C++ build tools:

```sh
cargo test --locked
cargo build --locked
python -m pip install pillow
python tests/windows.py
```

The Windows test opens several windows at once and presses keys, so leave the PC alone for a minute or two. Add a group's name, such as `links`, to run only that one.

GitHub runs all three for every pull request that changes more than text. They use a fake mailbox, so they do not cover real Outlook or Gmail sign-in, nor menus, window controls and downloads. Check those by hand on a Mac and say so in the pull request.

When you add interface text, add it to both `zh` and `en` in `ui/app.js`. Menu text is in `build_menu` in `src/main.rs`.
