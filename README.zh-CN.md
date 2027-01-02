<img src="mac/icon-small.png" width="96" alt="">

# Maildown

[English](README.md)

**一个 Mac 窗口，放下学校、工作和个人邮箱。**

两所学校都用 Outlook？在 Maildown 里给它们分别取名，点一下左侧的校名就能切换，不用退出一个账号再登录另一个。打开的还是你熟悉的 Outlook、Gmail 或学校邮箱网页。

<img src="docs/images/sidebar.png" alt="Maildown 的侧边栏里有一个学校邮箱和两个 Gmail，当前打开的是学校的 Outlook。">

<sub>截图里的姓名、邮件内容和头像都已遮盖。</sub>

## 下载和安装

适用于 **Apple 芯片的 Mac，macOS 14 或更高版本**。点屏幕左上角的苹果菜单 →「关于本机」就能查看。

1. 打开 [GitHub 发布页](https://github.com/ningzhanglab/Maildown/releases)。如果已有发布版本，展开最新版下方的 **Assets**，下载 Maildown 的 Mac 应用包。一共有两个，见[选哪个版本？](#选哪个版本)
2. 在访达里打开「下载」，双击 ZIP 解压或双击 DMG 打开磁盘映像，找到 **Maildown.app**（有时只显示为 **Maildown**）。
3. 把 **Maildown** 拖进「应用程序」，再从「应用程序」双击打开。看到「添加邮箱」就装好了。

> **找不到下载按钮？** 如果页面显示 “There aren’t any releases here”，说明还没有发布安装包。**Code → Download ZIP** 和 **Source code** 都是源码，解压后不能直接打开 Maildown。

## 选哪个版本？

两个版本的界面和用法一样，区别在显示邮箱网页的内核。不确定就选正式版。

| | 正式版 | Chromium 版（试验） |
|---|---|---|
| **文件名** | `Maildown-版本号.zip` | `Maildown-Chromium-版本号.zip` |
| **内核** | macOS 自带 | Chromium，与 Chrome 同源 |
| **大小** | 很小 | 约 300 MB |
| **内核更新** | 随 macOS 更新 | 只能随 Maildown 新版本更新 |
| **关闭窗口后** | 留在后台 | 图标留在程序坞。改用别的软件约 3 分钟后关掉 Chromium，只占很少内存；有草稿或下载时除外。再打开会回到原来的页面 |
| **新版本** | 在侧边栏提醒 | 需要自己来这里查看 |

两个装好后都叫 **Maildown**，放进「应用程序」时后装的会替换先装的。它们各自保存邮箱和登录状态，换版本后要重新添加。「关于 Maildown」里的版本号带 “(Chromium)” 的就是试验版。

## 首次打开时，Mac 提示无法验证开发者怎么办？

Maildown 尚未经过 Apple 公证。请先双击打开一次。如果被拦截，确认应用来自本项目且未被篡改后，再按以下步骤操作。

1. 打开苹果菜单 → **系统设置 → 隐私与安全性**。
2. 向下滚动，找到关于 **Maildown** 的提示，点 **仍要打开**。
3. 弹窗再次出现时，点 **打开**。以后就能直接双击启动。

这只为 Maildown 添加例外，无需关闭系统安全保护。如果提示文件已损坏或含有恶意软件，请停止安装。详见 [Apple 官方说明](https://support.apple.com/zh-cn/102445)。

## Windows 版（试用）

适用于 **64 位的 Windows 10 和 Windows 11**。网页由系统自带的 WebView2 显示，所以安装包很小，内核随 Windows 更新。在[发布页](https://github.com/ningzhanglab/Maildown/releases)下载。

1. 下载 `Maildown-Windows-<版本号>.zip`，右键点它，选 **全部解压缩**。
2. 把解压出来的 **Maildown** 文件夹放到你想放的地方，双击里面的 **Maildown.exe**。

**出现蓝色的“Windows 已保护你的电脑”怎么办？** Maildown 还没有代码签名，所以 SmartScreen 会提醒。确认文件来自本项目后，点 **更多信息 → 仍要运行**。以后就能直接打开。如果提示含有病毒，请停止使用。学校或公司管理的电脑可能不提供这个选项，需要联系管理员。

和 Mac 版的不同：

- 菜单在侧边栏最底部的按钮里。
- 快捷键用 `Ctrl` 代替 `⌘`，例如 `Ctrl+1` 到 `Ctrl+9` 切换邮箱。
- 关闭窗口就会退出。有没写完的内容或正在下载时，会先问一句。
- 邮箱和登录数据存在 `%LOCALAPPDATA%\Maildown`。

## 添加邮箱

点 **添加邮箱**，选择邮箱类型，取个容易辨认的名字，点 **添加**。核对登录页域名后，按平时的方式登录。

- 学校或公司用 Microsoft 365，选 **工作 Outlook**。个人 Outlook.com 账号选 **个人 Outlook**。
- Google 邮箱选 **Gmail**。其他邮箱选 **其他**，填入平时打开邮箱的完整 `https://` 网址。

再点一次 **添加邮箱** 就能登录第二个账号。若学校或 Google 拒绝登录，或要求使用通行密钥，在 **邮箱设置** 里勾选 **改用单独的浏览器窗口**，保存后点 **打开窗口**。需要已安装 Chrome、Edge 或 Brave。

## 用起来有什么不同？

<table>
<tr>
<td width="50%"><img src="docs/images/gmail.png" alt="第二个 Gmail，侧边栏底部展开了“不常用”。"></td>
<td width="50%"><img src="docs/images/compact.png" alt="侧边栏收起后只显示图标。"></td>
</tr>
<tr>
<td>点一下就能切换账号，角标用来区分两个 Gmail。</td>
<td>侧边栏可以收成图标，给邮件多留些地方。</td>
</tr>
</table>

- **一眼分清账号。** 给相似的邮箱加上角标，按 `⌘1` 到 `⌘9` 快速切换。不常用的邮箱可以折叠在侧边栏底部。
- **闲置时少占内存。** 用不到的网页会自动休眠。检测到正在写信或下载附件时，Maildown 会保留页面。
- **登录状态留在本机。** Maildown 不读取或保存密码，也不做使用统计。每天会向 GitHub 查一次有没有新版本，有就在侧边栏提示，可在 **Maildown** 菜单里关闭。共用 Mac 时，记得锁屏。

各邮箱的收件箱彼此独立。Maildown 不合并邮件，不支持跨邮箱搜索、离线阅读或新邮件提醒。

[MIT 许可](LICENSE)
