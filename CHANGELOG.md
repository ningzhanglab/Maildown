# Changelog

A concise, user-facing summary of **significant** changes. Follow the spirit of [Keep a Changelog](https://keepachangelog.com/); group related changes rather than recording every commit.

Exact file diffs live in Git history. Use [records/](records/README.md) only when substantial decisions, investigations, experiments, or verification evidence need separate documentation.

**Dates:** collect new entries under `## Unreleased

## [2.11.1] - 2027-01-01

### Changed
- The app icon has a darker background, so it is easier to see at small sizes ([#8](https://github.com/ningzhanglab/Maildown/pull/8)).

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
