<img src="mac/icon-small.png" width="96" alt="">

# Maildown

[English](README.md)

**一个 Mac 窗口，放下学校、工作和个人邮箱。**

两所学校都用 Outlook？在 Maildown 里给它们分别取名，点一下左侧的校名就能切换，不用退出一个账号再登录另一个。打开的还是你熟悉的 Outlook、Gmail 或学校邮箱网页。

## 下载和安装

适用于 **Apple 芯片的 Mac，macOS 14 或更高版本**。点屏幕左上角的苹果菜单 →「关于本机」就能查看。

1. 打开 [GitHub 发布页](https://github.com/ningzhanglab/Maildown/releases)。如果已有发布版本，展开最新版下方的 **Assets**，下载 Maildown 的 Mac 应用包。**Maildown Chromium** 是改用 Chromium 内核的试验版，独立安装；不确定就选另一个。
2. 在访达里打开「下载」，双击 ZIP 解压或双击 DMG 打开磁盘映像，找到 **Maildown.app**（有时只显示为 **Maildown**）。
3. 把 **Maildown** 拖进「应用程序」，再从「应用程序」双击打开。看到「添加邮箱」就装好了。

> **找不到下载按钮？** 如果页面显示 “There aren’t any releases here”，说明还没有发布安装包。**Code → Download ZIP** 和 **Source code** 都是源码，解压后不能直接打开 Maildown。

## 首次打开时，Mac 提示无法验证开发者怎么办？

Maildown 尚未经过 Apple 公证。请先双击打开一次。如果被拦截，确认应用来自本项目且未被篡改后，再按以下步骤操作。

1. 打开苹果菜单 → **系统设置 → 隐私与安全性**。
2. 向下滚动，找到关于 **Maildown** 的提示，点 **仍要打开**。
3. 弹窗再次出现时，点 **打开**。以后就能直接双击启动。

这只为 Maildown 添加例外，无需关闭系统安全保护。如果提示文件已损坏或含有恶意软件，请停止安装。详见 [Apple 官方说明](https://support.apple.com/zh-cn/102445)。

## 添加邮箱

点 **添加邮箱**，选择邮箱类型，取个容易辨认的名字，点 **添加**。核对登录页域名后，按平时的方式登录。

- 学校或公司用 Microsoft 365，选 **工作 Outlook**。个人 Outlook.com 账号选 **个人 Outlook**。
- Google 邮箱选 **Gmail**。其他邮箱选 **其他**，填入平时打开邮箱的完整 `https://` 网址。

再点一次 **添加邮箱** 就能登录第二个账号。若学校或 Google 拒绝登录，或要求使用通行密钥，在 **邮箱设置** 里勾选 **改用单独的浏览器窗口**，保存后点 **打开窗口**。需要已安装 Chrome、Edge 或 Brave。

## 用起来有什么不同？

- **一眼分清账号。** 给相似的邮箱加上角标，按 `⌘1` 到 `⌘9` 快速切换。不常用的邮箱可以折叠在侧边栏底部。
- **闲置时少占内存。** 用不到的网页会自动休眠。检测到正在写信或下载附件时，Maildown 会保留页面。
- **登录状态留在本机。** Maildown 不读取或保存密码，也不做使用统计。每天会向 GitHub 查一次有没有新版本，有就在侧边栏提示，可在 **Maildown** 菜单里关闭。共用 Mac 时，记得锁屏。

各邮箱的收件箱彼此独立。Maildown 不合并邮件，不支持跨邮箱搜索、离线阅读或新邮件提醒。

[MIT 许可](LICENSE)
