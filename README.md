# Maildown

[简体中文](README.zh-CN.md)

A small Mac app that keeps several mailboxes in one window. Each mailbox opens its official website (Outlook, Gmail or any other https address) with its own separate sign-in, so two school accounts never get mixed up.

It is a focused browser, not a mail client: there is no combined inbox, search across mailboxes, offline mail or new-mail notification.

## Features

- A separate sign-in for every mailbox
- A sidebar with groups (Personal and Work by default), and each site's own icon; it collapses to icons only, with a badge you can set for each mailbox
- Rename a mailbox by double-clicking it, or a group by clicking its title
- Links and jumps to other websites open in your default browser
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

The app is written to `dist/Maildown.app`. **This script has not been run yet.** The builds used so far were made on Linux with `scripts/cross-build.sh`, whose header lists the tools it needs.

The app is not notarized by Apple. If you copy it from another computer, macOS blocks the first launch; you can allow it in System Settings → Privacy & Security.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `⌘1` to `⌘9` | Switch mailbox |
| `⌘\` | Collapse or expand the sidebar |
| `⌘R`, `⌘[` | Reload, go back |
| `⇧⌘H` | Return to the mailbox's start page |
| `⇧⌘N` | Add a mailbox |

Closing the window only hides it. `⌘Q` quits.

## Privacy

- Passwords are typed into the websites only. Maildown does not read or store them.
- Sign-ins are kept on this Mac by the system's web engine, as in Safari, so anyone who can use your Mac account can open your mailboxes.
- While you sign in, you may pass through other sites, such as your school's sign-in page. Those stay in the app, with the site's domain shown at the top; check it before typing a password.
- Mail pages have no way to send commands to the app, and camera and microphone requests are refused.
- There are no analytics. Apart from the pages you open, the app only downloads each site's icon.
- Deleting a mailbox also removes its sign-in data from the Mac.

## Limitations

- Each open mailbox is a full web page and can use several hundred MB. To free that memory, mailboxes you are not looking at go to sleep and load again when you open them: the latest one after 5 minutes, older ones after 1 minute, and all of them at once when the Mac is short of memory. The current one sleeps 1 minute after you close the window, or after 10 minutes fully out of sight. A mailbox stays awake while it has unfinished text, a pop-up window or a download.
- Passkeys do not work: Apple must approve an app before it can use them on other websites.
- Google or a school may refuse to sign in inside the app, and passkeys may not work. Use the Chrome option in that case.
- Pop-up windows, such as a separate compose window, show the domain at the start of their title. Links to other sites open in the default browser.

## Repository structure

| Path | Contents |
|---|---|
| `src/main.rs` | The app: windows, mailboxes, storage and menus |
| `src/popup.rs` | Windows opened by mail pages |
| `src/mac.rs` | Mac notices for failed loads and pages that close themselves |
| `src/sites.rs` | Rules for which sites stay in the app |
| `ui/` | The sidebar and forms (HTML, CSS, JavaScript), built into the app |
| `mac/` | App metadata and icon (edit `icon.svg`, then run `scripts/make-icon.py`) |
| `scripts/` | Build scripts; `cross/` is only for building on Linux |
| `tests/smoke.py` | End-to-end test against a fake mailbox, run on Linux |

Maildown uses the web engine built into macOS through [wry](https://github.com/tauri-apps/wry) and [tao](https://github.com/tauri-apps/tao), which keeps the app at about 1 MB.

The app was first called MailShelf. Its settings folder (`~/Library/Application Support/MailShelf`) and bundle identifier keep that name on purpose, because changing them would lose existing mailboxes and sign-ins.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), and [AGENTS.md](AGENTS.md) for AI agents. Notable changes are in [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE). Outlook, Gmail and their icons belong to their owners. The icons are downloaded from the official sites at run time and are not included here.
