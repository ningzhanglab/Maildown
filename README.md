<img src="mac/icon-small.png" width="96" alt="">

# Maildown

[简体中文](README.zh-CN.md)

A small Mac app that keeps several mailboxes in one window. Each mailbox opens its official website (Outlook, Gmail or any other https address) with its own separate sign-in, so two school accounts never get mixed up.

It is a focused browser, not a mail client: there is no combined inbox, search across mailboxes, offline mail or new-mail notification.

## Features

- A separate sign-in for every mailbox
- A sidebar with groups (Personal and Work by default) and each site's own icon
- A collapsed sidebar with icons only, where you can give each mailbox its own badge; mailboxes with the same name show it in the open sidebar too
- Rename a mailbox by double-clicking it, or a group by clicking its title
- Links and jumps to other websites open in your default browser
- Mailboxes marked as rarely used wait in a folded section at the bottom of the sidebar
- Mailboxes you are not using go to sleep to free memory
- English and Chinese, following the system language or set from the menu
- Light and dark appearance
- Opens a mailbox in its own Chrome, Edge or Brave window when a site refuses to sign in inside the app

## Requirements

A Mac with Apple silicon and macOS 14 or later.

## Build

On a Mac with [Rust](https://rustup.rs) and the Xcode Command Line Tools:

```sh
rustup target add aarch64-apple-darwin
scripts/build-mac.sh
```

The app is written to `dist/Maildown.app`. GitHub runs this script on a Mac for every pull request and keeps the result with that run for a limited time. `scripts/cross-build.sh` builds the same app on Linux; its header lists the tools it needs.

The app is not notarized by Apple. If you copy it from another computer, macOS blocks the first launch; you can allow it in System Settings → Privacy & Security.

Drag the right edge of the sidebar to change its width, or double-click the edge to reset it.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `⌘1` to `⌘9` | Switch mailbox |
| `⌘\` | Collapse or expand the sidebar |
| `⌘R`, `⌘[` | Reload, go back |
| `⇧⌘H` | Return to the mailbox's start page |
| `⇧⌘N` | Add a mailbox |

Closing the window only hides it. `⌘Q` quits.

## Memory and drafts

Each open mailbox is a full web page and can use several hundred MB. To free that memory, Maildown puts mailboxes to sleep by closing their pages:

| Mailbox | Sleeps after |
|---|---|
| The one you viewed last | 5 minutes |
| Ones you viewed earlier | At once |
| Ones marked as rarely used in mailbox settings, after you switch away | At once |
| Any you are not viewing, when the Mac is short of memory | Up to 20 seconds |
| The current one, after you close the window | 1 minute |
| The current one, while the window is minimized or fully covered | 10 minutes |
| One left on a sign-in page | 15 minutes, so you can fetch a code from another mailbox |
| One that failed to load or was refused sign-in | 1 minute |

Mailboxes you have not opened since launch are not loaded at all, and Maildown never checks for new mail in the background.

A sleeping mailbox loads again when you open it, which takes a few seconds. You stay signed in.

So at most two mailboxes normally stay awake: the current one and the one before it.

A mailbox stays awake while it has an open message, unfinished text, a pop-up window or a download. Words left in a search box do not count. If you have used part of a page that Maildown cannot look into, such as another site's editor, the mailbox also stays awake. The maintainer has confirmed on a Mac that open messages in Gmail and Outlook stay put when you switch away. Before quitting, Maildown runs the same check and asks you first if something may be unfinished. It does not hold up logging out, restarting or shutting down; there you rely on the website's own draft saving.

## Privacy

- Passwords are typed into the websites only. Maildown does not read or store them.
- Sign-ins are kept on this Mac by the system's web engine, as in Safari, so anyone who can use your Mac account can open your mailboxes.
- While you sign in, you may pass through other sites, such as your school's sign-in page. Those stay in the app, with the site's domain shown at the top; check it before typing a password.
- Mail pages have no way to send commands to the app, and camera and microphone requests are refused.
- Before a mailbox sleeps, Maildown checks whether its page has unfinished text. It learns only yes, no or unclear, not the text.
- There are no analytics. Apart from the pages you open, the app only downloads each site's icon.
- Deleting a mailbox also clears its sign-in data from the Mac. This can take a moment, and waits until you close the mailbox's own browser window if it has one. The sidebar shows a message until it is done.

## Limitations

- Passkeys do not work inside the app, because Apple must first approve an app to use them on other websites. Google or a school may also refuse to sign in there. Use the separate browser window in those cases.
- Pop-up windows, such as a separate compose window, show the domain at the start of their title. Links to other sites open in the default browser.

## Repository structure

| Path | Contents |
|---|---|
| `src/main.rs` | The app: windows, mailboxes, storage and menus |
| `src/popup.rs` | Windows opened by mail pages |
| `src/mac.rs` | Mac-only parts: failed loads, pages that close themselves, window visibility and memory |
| `src/storage.rs` | Reading, saving and backing up the settings file |
| `src/page/` | Scripts that check a page for unfinished work |
| `src/sites.rs` | Rules for which sites stay in the app |
| `ui/` | The sidebar and forms (HTML, CSS, JavaScript), built into the app |
| `mac/` | App metadata and icon (replace `icon.png`, then run `scripts/make-icon.py`) |
| `scripts/` | Build scripts; `cross/` is only for building on Linux |
| `tests/smoke.py` | End-to-end test against a fake mailbox, run on Linux |
| `tests/mac.py` | The same kind of test for the parts that only exist on a Mac |
| `.github/workflows/test.yml` | Runs all tests on a Mac and on Linux for every pull request |
| `tests/ui.mjs` | Checks of the badge and ordering rules |

Maildown uses the web engine built into macOS through [wry](https://github.com/tauri-apps/wry) and [tao](https://github.com/tauri-apps/tao), which keeps the app under 3 MB.

The app was first called MailShelf. Its settings folder (`~/Library/Application Support/MailShelf`) and bundle identifier keep that name on purpose, because changing them would lose existing mailboxes and sign-ins.

If the settings file is damaged, Maildown keeps a copy and restores the last backup (`mailboxes.backup.json`). If the file cannot be read, it is left as is and nothing is saved until you reopen the app.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), and [AGENTS.md](AGENTS.md) for AI agents. Notable changes are in [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE). Outlook, Gmail and their icons belong to their owners. The icons are downloaded from the official sites at run time and are not included here.
