# Changelog

A concise, user-facing summary of **significant** changes. Follow the spirit of [Keep a Changelog](https://keepachangelog.com/); group related changes rather than recording every commit.

Exact file diffs live in Git history. Use [records/](records/README.md) only when substantial decisions, investigations, experiments, or verification evidence need separate documentation.

**Dates:** collect new entries under `## Unreleased`. When you publish a release or snapshot, rename that section to a dated heading, `## [version] - YYYY-MM-DD` (or `## YYYY-MM-DD` if the project has no version numbers), and start a fresh `## Unreleased` above it. Use ISO dates (YYYY-MM-DD), newest first.

Only a maintainer decides when to make a release; until then, entries stay under `## Unreleased`.

**Links:** end each entry with a link to its PR. The PR number is known only after the PR is opened, so add the link then (a follow-up commit on the branch is fine); never guess a number.

**Authors:** do not name authors or agents in entries; link the PR instead, which records who made and reviewed the change. Thanking outside contributors is welcome. AI involvement belongs in the PR and, for substantial work, in the record's **AI assistance** line.

## Unreleased

### Changed
- Quitting asks first when a mailbox has an unfinished message or a download in progress ([#5](https://github.com/ningzhanglab/Maildown/pull/5)).
- The sidebar can be resized by dragging its right edge ([#5](https://github.com/ningzhanglab/Maildown/pull/5)).
- Mailboxes with the same name show their badge in the open sidebar too, and the selected one stands out more ([#5](https://github.com/ningzhanglab/Maildown/pull/5)).
- New app icon ([#7](https://github.com/ningzhanglab/Maildown/pull/7)).
- At most two mailboxes normally stay awake, and forgotten sign-in and failed pages are released too ([#3](https://github.com/ningzhanglab/Maildown/pull/3)).

### Fixed
- Only text you wrote or a message you opened holds up sleeping or quitting; text a mail site keeps by itself and saved drafts no longer do ([#7](https://github.com/ningzhanglab/Maildown/pull/7)).
- Closing the window now also ends the sidebar's own web process on a Mac ([#6](https://github.com/ningzhanglab/Maildown/pull/6)).
- Open messages without text and editors inside other sites' frames now keep a mailbox awake; words in a search box no longer do ([#3](https://github.com/ningzhanglab/Maildown/pull/3)).
- A settings file that cannot be read is never overwritten, and a backup is kept ([#3](https://github.com/ningzhanglab/Maildown/pull/3)).
- Deleting a mailbox retries until its sign-in data is gone and shows when it is not ([#3](https://github.com/ningzhanglab/Maildown/pull/3)).
- Links to different sites clicked in a row all open in the default browser; pages that stall are reported; automatic badges are always distinct; Cancel also undoes reordering ([#3](https://github.com/ningzhanglab/Maildown/pull/3)).

### Added
- A line in the sidebar when a new version is out. Maildown asks GitHub once a day; this can be turned off in the menu ([#7](https://github.com/ningzhanglab/Maildown/pull/7)).
- Mailboxes marked as rarely used move to a folded section at the bottom of the sidebar and sleep as soon as you switch away ([#2](https://github.com/ningzhanglab/Maildown/pull/2)).
- MIT license ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
- Maildown, a Mac app that keeps several mailboxes in one window with separate sign-ins, a collapsible sidebar, site icons, renaming, and English and Chinese. Jumps to other websites open in the default browser, and mailboxes left alone sleep to free memory ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
