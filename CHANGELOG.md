# Changelog

A concise, user-facing summary of **significant** changes. Follow the spirit of [Keep a Changelog](https://keepachangelog.com/); group related changes rather than recording every commit.

Exact file diffs live in Git history. Use [records/](records/README.md) only when substantial decisions, investigations, experiments, or verification evidence need separate documentation.

**Dates:** collect new entries under `## Unreleased`. When you publish a release or snapshot, rename that section to a dated heading, `## [version] - YYYY-MM-DD` (or `## YYYY-MM-DD` if the project has no version numbers), and start a fresh `## Unreleased` above it. Use ISO dates (YYYY-MM-DD), newest first.

Only a maintainer decides when to make a release; until then, entries stay under `## Unreleased`.

**Links:** end each entry with a link to its PR. The PR number is known only after the PR is opened, so add the link then (a follow-up commit on the branch is fine); never guess a number.

**Authors:** do not name authors or agents in entries; link the PR instead, which records who made and reviewed the change. Thanking outside contributors is welcome. AI involvement belongs in the PR and, for substantial work, in the record's **AI assistance** line.

## Unreleased

### Added
- Mailboxes marked as rarely used move to a folded section at the bottom of the sidebar and sleep as soon as you switch away ([#2](https://github.com/ningzhanglab/Maildown/pull/2)).
- MIT license ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
- Maildown, a Mac app that keeps several mailboxes in one window with separate sign-ins, a collapsible sidebar, site icons, renaming, and English and Chinese. Jumps to other websites open in the default browser, and mailboxes left alone sleep to free memory ([#1](https://github.com/ningzhanglab/Maildown/pull/1)).
