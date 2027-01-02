<img src="mac/icon-small.png" width="96" alt="">

# Maildown

[简体中文](README.zh-CN.md)

**Keep your school, work and personal mailboxes in one Mac window.**

Use Outlook at two universities? Give each account a name and click the school’s name in the sidebar to switch between them. You stay signed in to both and keep the familiar web interface of Outlook, Gmail or your school’s mail service.

<img src="docs/images/sidebar.png" alt="Maildown with a school mailbox and two Gmail accounts in the sidebar. The school’s Outlook is open.">

<sub>Names, messages and pictures are covered in these screenshots.</sub>

## Download and install

You’ll need **a Mac with Apple silicon running macOS 14 or later**. To check, open the Apple menu in the top-left corner and choose **About This Mac**.

1. Open [GitHub Releases](https://github.com/ningzhanglab/Maildown/releases). If a release is available, expand **Assets** under the latest version and download the Maildown app for Mac. There are two; see [Which version?](#which-version)
2. Open **Downloads** in Finder. Double-click the ZIP to extract it or the DMG to open it. Look for **Maildown.app**. Finder may show it as **Maildown**.
3. Drag **Maildown** into **Applications**, then double-click it there. When you see **Add mailbox**, you’re ready to sign in.

> **Can’t find the download?** If GitHub says “There aren’t any releases here”, no app package has been published yet. **Code → Download ZIP** and **Source code** contain only the source files. Unzipping them won’t give you a runnable app.

## Which version?

Both look and work the same. They differ in the engine that shows your mail pages. If you’re not sure, choose the regular one.

| | Regular | Chromium (trial) |
|---|---|---|
| **File name** | `Maildown-<version>.zip` | `Maildown-Chromium-<version>.zip` |
| **Engine** | Built into macOS | Chromium, as used by Chrome |
| **Size** | Small | About 300 MB |
| **Engine updates** | Come with macOS | Come only with a new Maildown version |
| **When you close the window** | Stays in the background | Stays in the Dock. After you’ve used other apps for about 3 minutes, Chromium stops and only a small part of the app keeps running, unless a draft or download is open. Opening it again returns to the same page |
| **New versions** | Tells you in the sidebar | Check this page yourself |

Both install as **Maildown**, so putting one in Applications replaces the other. Each keeps its own mailboxes and sign-ins, so you add them again when you switch. **About Maildown** shows “(Chromium)” if you have the trial.

## What if macOS can’t verify the developer?

Maildown hasn’t been notarized by Apple. Try opening it once. If macOS blocks it, continue only if you’re sure the app came from this project and hasn’t been altered.

1. Open the Apple menu → **System Settings → Privacy & Security**.
2. Scroll down to the message about **Maildown** and click **Open Anyway**.
3. When the alert appears again, click **Open**. Next time, just double-click the app.

This adds an exception for Maildown only. Leave your Mac’s security protections on. If macOS reports that the app is damaged or contains malware, stop the installation. See [Apple’s guide](https://support.apple.com/en-us/102445).

## Windows version (trial)

For **64-bit Windows 10 and Windows 11**. Mail pages are shown by the WebView2 that comes with Windows, so the download is small and the engine is updated with Windows. Get it from the [Releases](https://github.com/ningzhanglab/Maildown/releases) page.

1. Download `Maildown-Windows-<version>.zip`, right-click it and choose **Extract All**.
2. Put the extracted **Maildown** folder where you like and double-click **Maildown.exe** inside.

**What if you see “Windows protected your PC”?** Maildown isn’t code-signed yet, so SmartScreen warns you. If you’re sure the file came from this project, choose **More info → Run anyway**. After that it opens directly. If Windows reports a virus, stop. On a PC managed by a school or company the option may be missing; ask your administrator.

Differences from the Mac version:

- The menu is behind the button at the bottom of the sidebar.
- Shortcuts use `Ctrl` instead of `⌘`, such as `Ctrl+1` through `Ctrl+9` to switch mailboxes.
- Closing the window quits the app. If you have an unfinished message or a download in progress, it asks first.
- Mailboxes and sign-in data are stored in `%LOCALAPPDATA%\Maildown`.

## Add a mailbox

Click **Add mailbox**, choose the account type, give it a name you’ll recognize and click **Add**. Check the domain on the sign-in page, then sign in as usual.

- For a school or work Microsoft 365 account, choose **Work Outlook**. For a personal Outlook.com account, choose **Personal Outlook**.
- For Google mail, choose **Gmail**. For another service, choose **Other** and enter the full `https://` address you normally use for webmail.

Click **Add mailbox** again for your second account. If your school or Google blocks sign-in or requires a passkey, go to **Mailbox settings** and check **Use a separate browser window**. Click **Save**, then **Open window**. You’ll need Chrome, Edge or Brave installed.

## Using Maildown

<table>
<tr>
<td width="50%"><img src="docs/images/gmail.png" alt="A second Gmail account, with the Rarely used section open."></td>
<td width="50%"><img src="docs/images/compact.png" alt="The sidebar reduced to icons."></td>
</tr>
<tr>
<td>Switch accounts with one click. Badges tell two Gmail accounts apart.</td>
<td>Shrink the sidebar to icons for more room.</td>
</tr>
</table>

- **Tell accounts apart.** Add badges to similar mailboxes and switch with `⌘1` through `⌘9`. Tuck rarely used accounts into a collapsible section at the bottom of the sidebar.
- **Free up memory.** Idle pages go to sleep. Maildown keeps a page open when it detects a draft or an attachment download in progress.
- **Keep sign-ins on your Mac.** Maildown doesn’t read or store passwords or collect usage statistics. Once a day it asks GitHub whether a new version is out and shows a line in the sidebar if so; turn this off in the **Maildown** menu. Lock your screen if you share your Mac.

Each inbox stays separate. Maildown doesn’t combine inboxes, search across accounts, offer offline reading or send new-mail alerts.

[MIT License](LICENSE)
