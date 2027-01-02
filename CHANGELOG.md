# Changelog

A concise, user-facing summary of **significant** changes. Follow the spirit of [Keep a Changelog](https://keepachangelog.com/); group related changes rather than recording every commit.

Exact file diffs live in Git history. Use [records/](records/README.md) only when substantial decisions, investigations, experiments, or verification evidence need separate documentation.

**Dates:** collect new entries under `## Unreleased`. When you publish a release or snapshot, rename that section to a dated heading, `## [version] - YYYY-MM-DD` (or `## YYYY-MM-DD` if the project has no version numbers), and start a fresh `## Unreleased` above it. Use ISO dates (YYYY-MM-DD), newest first.

Only a maintainer decides when to make a release; until then, entries stay under `## Unreleased`.

**Links:** end each entry with a link to its PR. The PR number is known only after the PR is opened, so add the link then (a follow-up commit on the branch is fine); never guess a number.

**Authors:** do not name authors or agents in entries; link the PR instead, which records who made and reviewed the change. Thanking outside contributors is welcome. AI involvement belongs in the PR and, for substantial work, in the record's **AI assistance** line.

## Unreleased

## [2.13.2] - 2027-01-02

### Changed
- The Chromium trial for Mac now stays in the Dock after you close its window, instead of quitting. Once you have used other apps for 3 minutes, or sooner when memory is short, it stops Chromium and keeps only about 10 MB in memory. Opening it again within 12 hours returns to the same page ([#13](https://github.com/ningzhanglab/Maildown/pull/13)).

## [2.13.1] - 2027-01-02

### Changed
- The Chromium trial for Mac stays in the Dock longer after you close its window: it quits once you have used other apps for 10 minutes, or sooner when memory is short. When you open it again within 12 hours, it returns to the same page and window position ([#12](https://github.com/ningzhanglab/Maildown/pull/12)).
- The app has a new icon ([#12](https://github.com/ningzhanglab/Maildown/pull/12)).

## [2.13.0] - 2027-01-02

### Added
- A trial version for 64-bit Windows 10 and 11, shown with the WebView2 that comes with Windows ([#11](https://github.com/ningzhanglab/Maildown/pull/11)).

## [2.12.0] - 2027-01-01

### Added
- A trial version that shows mail pages with Chromium instead of the engine of macOS, as a second download. It has its own sign-ins and takes the place of the regular app. Closing its window quits it after about a minute, unless a draft or download is open ([#9](https://github.com/ningzhanglab/Maildown/pull/9)).
- School and company sign-in sites have a button that opens the mailbox in a separate browser window when you can't sign in ([#9](https://github.com/ningzhanglab/Maildown/pull/9)).

### Changed
- More school and company sign-in pages, such as Okta, Duo and ADFS, stay in the app when your mailbox sends you there ([#9](https://github.com/ningzhanglab/Maildown/pull/9)).
- The app has a new icon with a dark background, easier to see at small sizes ([#9](https://github.com/ningzhanglab/Maildown/pull/9)).

### Fixed
- Closing the window with the settings form open now frees the mailbox's memory too, and the mailbox on screen sleeps sooner when the Mac is short of memory and the window is out of sight ([#8](https://github.com/ningzhanglab/Maildown/pull/8)).

## [2.11.0] - 2027-01-01

The first public release.

### Added
- Keep several Outlook, Gmail and other webmail accounts in one Mac window, each with its own sign-in ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
- Name, group and order mailboxes, give them badges, resize or collapse the sidebar, and tuck rarely used ones into a folded section ([#1](https://github.com/ningzhanglab/Maildown/pull/1), [#2](https://github.com/ningzhanglab/Maildown/pull/2), [#3](https://github.com/ningzhanglab/Maildown/pull/3), [#5](https://github.com/ningzhanglab/Maildown/pull/5)).
- Save memory: only the mailbox on screen normally stays awake. One where you are writing, downloading or using a pop-up stays awake too ([#3](https://github.com/ningzhanglab/Maildown/pull/3), [#7](https://github.com/ningzhanglab/Maildown/pull/7)).
- Links to other websites open in your default browser, and pop-up windows show their domain ([#1](https://github.com/ningzhanglab/Maildown/pull/1), [#3](https://github.com/ningzhanglab/Maildown/pull/3)).
- A mailbox can use its own Chrome, Edge or Brave window when a site refuses sign-in ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
- A line in the sidebar when a new version is out. Maildown asks GitHub once a day; this can be turned off in the Maildown menu ([#7](https://github.com/ningzhanglab/Maildown/pull/7)).
- English and Chinese, and light and dark appearance ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
- MIT license ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).

### Known limits
- Passkeys do not work inside the app; use a separate browser window for that mailbox.
- Quitting does not ask about unfinished messages; they are in the website's own Drafts, if it saved them.
