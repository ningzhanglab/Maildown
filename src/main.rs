//! Maildown：用系统自带的网页内核，把多个邮箱的官方网页放进一个窗口。
//! 邮箱网页没有任何通往本程序的接口；只有自带界面（shelf://）可以发指令。
// Windows 上不另开黑色的命令行窗口。测试构建要用它输出结果。
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(feature = "chromium")]
mod chromium;
#[cfg(target_os = "macos")]
mod mac;
mod popup;
mod sites;
mod storage;
mod updates;
#[cfg(windows)]
mod win;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    process::Command,
    rc::Rc,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use popup::{PopupEvent, Popups};
use sites::{Place, host, looks_like_sign_in, place};
use storage::Storage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Theme, Window, WindowBuilder, WindowId},
};
use uuid::Uuid;
#[cfg(not(windows))]
use tao::dpi::LogicalPosition;
#[cfg(not(any(feature = "chromium", windows)))]
use wry::{PageLoadEvent, PermissionResponse};
use wry::{NewWindowResponse, Rect, WebView, WebViewBuilder, http::Response};

/// 侧边栏的默认宽度，以及拖动时的最窄和最宽。最窄时，顶部的按钮仍不会碰到窗口的三个圆点。
const SIDEBAR: f64 = 200.0;
const NARROWEST: f64 = 168.0;
const WIDEST: f64 = 320.0;
/// 收起后的宽度，刚好容下窗口左上角的三个按钮。
const RAIL: f64 = 76.0;
/// 界面自己画的标题栏的高度，与 style.css 一致。别的系统不用。
const TITLE: f64 = if cfg!(windows) { 32.0 } else { 0.0 };
/// 标题栏的颜色，以及窗口有没有铺满屏幕。
#[cfg(windows)]
type Bar = (Option<[u8; 3]>, bool);
/// 界面只能用自带的脚本、样式和图片。
const POLICY: &str = "default-src 'none'; script-src 'self'; img-src 'self'; style-src 'self' 'unsafe-inline'";
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// 顶部域名栏和底部提示栏的高度，与 style.css 一致。
const BAR: f64 = 32.0;
/// 刚经过登录网站的这段时间内，跳到别处按登录处理。
const LOGIN_GRACE: Duration = Duration::from_secs(10);
/// 转交给浏览器并退回邮箱后，网页在这么短的时间内又跳去同一个网站，是它自己在跳，不是你点的。
const BOUNCE: Duration = Duration::from_millis(1500);
/// 退回邮箱一直没载入完时，最多把后来的跳转算作自动跳转这么久。
const HANDOFF_GAP: Duration = Duration::from_secs(30);
// 休眠规则。平时只有正在看的邮箱醒着，别的一切走就休眠。
/// 窗口关闭后的全部邮箱；登录被拒绝和没打开的页面。
const SOON: Duration = Duration::from_secs(60);
/// 关掉窗口、改用别的软件多久后，进入待机：关掉 Chromium，只留程序坞图标。
#[cfg(feature = "chromium")]
const STANDBY: Duration = Duration::from_secs(3 * 60);
/// 关掉窗口后一直没碰别的软件，多半是人离开了，等久一点再待机。
#[cfg(feature = "chromium")]
const STANDBY_ANYWAY: Duration = Duration::from_secs(10 * 60);
/// 重新启动自己时用它说明是要待机。
#[cfg(feature = "chromium")]
const STANDBY_FLAG: &str = "MAILDOWN_STANDBY";
/// 待机或退出后，多久内再打开可以回到原来的页面（秒）。隔了一夜就从收件箱开始。
#[cfg(feature = "chromium")]
const KEEP_PLACE: u64 = 12 * 60 * 60;
/// 刚切走的那一个稍等一下，点错了马上切回来时不必重新载入。
/// Chromium 每个网页占得少些，可以多等一会儿。Windows 自带的 WebView2 也是 Chromium。
const RECENT: Duration = Duration::from_secs(if cfg!(any(feature = "chromium", windows)) { 60 } else { 10 });
/// 正在看的邮箱，窗口却一直被完全挡住、最小化或锁屏。Windows 上早一些，省下的内存更多。
const AWAY: Duration = Duration::from_secs(if cfg!(windows) { 3 * 60 } else { 10 * 60 });
/// 登录途中的页面。留得久一些：你可能正去别的邮箱找验证码。
const SIGNING_IN: Duration = Duration::from_secs(15 * 60);
/// 网页开得越久，占的内存往往越多。正在看的邮箱开了 `LONG` 以后，如果有 `UNUSED` 这么久没用这个软件，就重新打开一次。
const LONG: Duration = Duration::from_secs(60 * 60);
const UNUSED: Duration = Duration::from_secs(30 * 60);
/// 多久检查一次。
const EVERY: Duration = Duration::from_secs(10);
/// 问过一次还不能休眠的网页，过这么久才再问。每次询问都会让网页短暂活动，费电。
const ASK_AGAIN: Duration = Duration::from_secs(60);
/// 刷新时，关掉旧网页后等这么久再打开，让旧的进程真正退出。马上打开会接着用旧进程，内存降不下来。
const SETTLE: Duration = Duration::from_secs(2);
const TOUCHED: &str = include_str!("page/touched.js");
#[cfg(windows)]
const TOP: &str = include_str!("page/top.js");
const UNFINISHED: &str = include_str!("page/unfinished.js");
const CRASH_GAP: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize, Deserialize)]
struct Mailbox {
    id: Uuid,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
    group: String,
    color: String,
    mode: String,
    /// 收起侧边栏时图标右下角的字；空表示自动。
    #[serde(default)]
    badge: String,
    /// 不常用：排在侧边栏底部，切走后马上休眠。
    #[serde(default)]
    rare: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Config {
    items: Vec<Mailbox>,
    selected: Option<Uuid>,
    pending_delete: Vec<Uuid>,
    size: Option<(f64, f64)>,
    collapsed: bool,
    /// 拖动过的侧边栏宽度；空表示默认。
    sidebar: Option<f64>,
    /// 侧边栏底部的“不常用”已展开。
    rare_open: bool,
    /// "zh" 或 "en"；空表示跟随系统。
    lang: Option<String>,
    /// 不自动检查新版本。
    no_updates: bool,
    /// 上次查到结果的时间（1970 年以来的秒数），以及当时的最新版本。
    checked: u64,
    latest: String,
    /// 待机前正在看的邮箱、页面和时间，下次打开时用。只有 Chromium 版用到。
    #[serde(skip_serializing_if = "Option::is_none")]
    last: Option<(Uuid, String, u64)>,
}

#[derive(Default)]
struct Status {
    loading: bool,
    failed: bool,
    rejected: bool,
    /// 每次发起载入加一，用来忽略过期的超时。
    attempt: u64,
    /// 当前页面属于哪一类；还没打开过页面时为空。
    place: Option<Place>,
    /// 不在邮箱或已知登录网站时，显示在顶部的域名。
    site: Option<String>,
    /// 最近一次请求登录网站的时间。
    login_seen: Rc<Cell<Option<Instant>>>,
    /// 最近一次转交给浏览器的时间和网站。
    handed_off: Option<(Instant, String)>,
    /// 正在后退回邮箱。只有 Windows 版用到。
    #[cfg_attr(not(windows), allow(dead_code))]
    returning: bool,
    /// 转交后，邮箱页面重新载入完的时间。
    returned: Option<Instant>,
    crashed: Option<Instant>,
    /// 网页被系统关掉了，下次显示时重新载入。
    stale: bool,
    /// 离开后已经让它交出过内存。Windows 版表示正处在低内存模式。Mac 的普通版不用。
    #[cfg_attr(not(any(feature = "chromium", windows)), allow(dead_code))]
    trimmed: bool,
    /// 从什么时候起没再显示。
    left: Option<Instant>,
    /// 网页打开的时间。
    opened: Option<Instant>,
    /// 上次问它有没有没写完的内容的时间。
    asked: Cell<Option<Instant>>,
    /// 网页最上面的颜色，标题栏跟着用。
    #[cfg(windows)]
    top: Option<[u8; 3]>,
    downloads: u32,
    /// 休眠前所在的页面。
    resume: Option<String>,
}

impl Status {
    /// 登录被拒绝或没打开，没有可保留的内容。
    fn dead(&self) -> bool { self.failed || self.rejected }
    /// 停在登录途中或别的网站。
    fn elsewhere(&self) -> bool { !self.dead() && self.place.is_some_and(|p| p != Place::Mail) }
    /// 还什么都没显示出来。
    fn blank(&self) -> bool { self.loading && self.place.is_none() }
    /// 现在可不可以问。可以的话，同时记下这一次。
    fn may_ask(&self) -> bool {
        let may = self.asked.get().is_none_or(|t| t.elapsed() >= App::scaled(ASK_AGAIN));
        if may { self.asked.set(Some(Instant::now())) }
        may
    }
    /// 关掉网页前要问它的话；没有可丢的内容时不必问。
    fn question(&self) -> Option<String> { if self.dead() || self.blank() { None } else { question(self.place) } }
}

fn question(place: Option<Place>) -> Option<String> {
    match place {
        Some(Place::Mail) | None => Some(UNFINISHED.to_owned()),
        // 登录页里填的账号不算没写完的内容。
        Some(Place::Login) => None,
        Some(_) => Some(format!("document.querySelector('input[type=password]') ? 'safe' : {UNFINISHED}")),
    }
}

#[derive(Clone)]
enum Msg {
    Ui(String),
    Page(Uuid, bool, String),
    Timeout(Uuid, u64),
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Crashed(Uuid),
    Downloading(Uuid),
    Downloaded(Uuid, String, bool),
    /// 没连上，立即知道，不必等超时。
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Failed(Uuid),
    #[cfg_attr(feature = "chromium", allow(dead_code))]
    Popup(WindowId, PopupEvent),
    /// 定时检查哪些邮箱可以休眠。
    Tick,
    /// 看看窗口是否重新可见。
    Look,
    Sleep(Uuid),
    /// 重新打开正在看的邮箱，释放慢慢涨上去的内存。
    Refresh(Uuid),
    Reopen(Uuid),
    #[cfg(target_os = "macos")]
    Native(usize, mac::Notice),
    /// 网页声明的图标地址。
    IconUrl(Uuid, String),
    /// 查到的最新版本；是否由用户主动检查。
    Latest(Option<String>, bool),
    /// 图标已存好。
    Icon(Uuid),
    #[cfg(any(target_os = "macos", windows))]
    Purged(Uuid),
    #[cfg(any(target_os = "macos", windows))]
    Menu(String),
    /// 去看网页最上面的颜色，以及看到的结果。
    #[cfg(windows)]
    AskTop(Uuid),
    #[cfg(windows)]
    Top(Uuid, String),
    /// 网页关掉了自己。
    #[cfg(windows)]
    Closed(Uuid),
    /// 关窗口前问网页的结果：第几次问，以及可不可以放心关掉。
    #[cfg(windows)]
    MayClose(u64, bool),
    /// 转交给浏览器后，看看邮箱有没有真的退回来。
    #[cfg(windows)]
    CheckReturn(Uuid),
    /// 整个浏览器退出了，附上它的进程编号。
    #[cfg(windows)]
    EngineGone(u32),
}

#[cfg(feature = "chromium")]
use chromium::Page;
#[cfg(not(feature = "chromium"))]
type Page = WebView;

struct App {
    window: Window,
    proxy: EventLoopProxy<Msg>,
    ui: Option<WebView>,
    views: HashMap<Uuid, Page>,
    status: HashMap<Uuid, Status>,
    config: Config,
    storage: Storage,
    /// 本次打开过的邮箱。
    opened: HashSet<Uuid>,
    /// 已删除的邮箱还开着浏览器窗口，登录数据暂时清不掉。
    browser_open: bool,
    /// 正在清除登录数据的邮箱，以及清除时用的隐藏网页。
    #[cfg(windows)]
    erasing: HashMap<Uuid, (Instant, WebView)>,
    /// 登录数据已清空，只剩空资料夹，等下次启动时删。
    #[cfg(windows)]
    erased: HashSet<Uuid>,
    /// 浏览器主进程的编号，以及它上次意外退出的时间。
    #[cfg(windows)]
    engine: (u32, Option<Instant>),
    /// 关窗口前正在问网页：第几次问，还差几个没回答。
    #[cfg(windows)]
    asking: (u64, usize),
    /// 标题栏现在的样子。
    #[cfg(windows)]
    painted: Cell<Option<Bar>>,
    /// 界面正处在低内存模式。
    #[cfg(windows)]
    ui_low: bool,
    /// 可以退出了。
    #[cfg(windows)]
    leaving: bool,
    /// 测试时假装没在用这个软件。
    #[cfg(all(windows, debug_assertions))]
    idle: bool,
    /// 在这之前不再自动检查新版本。
    next_check: u64,
    dir: PathBuf,
    agent: String,
    system_zh: bool,
    popups: Popups,
    /// 窗口已关闭，只在后台运行。
    hidden: bool,
    /// 从什么时候起看不见窗口。
    away: Option<Instant>,
    /// 关掉窗口后，从何时起在用别的软件。
    #[cfg(feature = "chromium")]
    elsewhere: Option<Instant>,
    /// 待机时是空的，打开邮箱时才启动。
    #[cfg(feature = "chromium")]
    chromium: Option<chromium::Chromium>,
    /// 正在退出，为的是重新启动成待机。
    #[cfg(feature = "chromium")]
    resting: bool,
    /// 从什么时候起没在用这个软件（焦点在别的软件上）。
    unused: Option<Instant>,
    /// 正在看的邮箱已休眠，要尽快发现窗口重新可见。
    watch: Arc<AtomicBool>,
    /// 测试时假装窗口被挡住。
    #[cfg(debug_assertions)]
    occluded: bool,
    /// 图标版本，变化时界面会重新取图。
    icons: HashMap<Uuid, u64>,
    #[cfg(target_os = "macos")]
    menu: Option<muda::Menu>,
    /// 右侧正在显示设置表单，网页暂时让位。
    covered: bool,
    /// 收起侧边栏时，底部正在显示提示。
    notice: bool,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
}

fn open_outside(url: &str) {
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        // 测试时只记下来，不真的打开浏览器。
        if cfg!(any(debug_assertions, target_os = "linux")) { println!("OUTSIDE {url}"); return }
        #[cfg(windows)]
        win::open(url);
        #[cfg(not(windows))]
        let _ = Command::new("/usr/bin/open").arg(url).spawn();
    }
}

/// 不覆盖“下载”里已有的同名文件。
fn free_path(path: PathBuf) -> PathBuf {
    if !path.exists() { return path }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| path.with_file_name(format!("{stem} {n}{ext}"))).find(|p| !p.exists()).unwrap()
}

/// 内置分类统一存中文，显示时再按界面语言翻译。
fn group_key(name: &str) -> String {
    match name {
        "Work" => "工作",
        "Personal" => "个人",
        "School" => "学校",
        "Other" => "其他",
        other => other,
    }.to_owned()
}

fn clean(id: Uuid, v: &Value) -> Result<Mailbox, String> {
    let text = |key: &str, max: usize| v[key].as_str().unwrap_or("").trim().chars().take(max).collect::<String>();
    let name = text("name", 40);
    if name.is_empty() { return Err("needName".into()) }
    let kind = text("type", 10);
    let url = match kind.as_str() {
        "work" => "https://outlook.office.com/mail/".to_owned(),
        "outlook" => "https://outlook.live.com/mail/".to_owned(),
        "gmail" => "https://mail.google.com/mail/".to_owned(),
        _ => {
            let url = url::Url::parse(&text("url", 2000)).map_err(|_| "needUrl")?;
            if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
                return Err("badUrl".into());
            }
            url.into()
        }
    };
    let group = group_key(&text("group", 20));
    let color = text("color", 7);
    let color_ok = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    Ok(Mailbox {
        id, name, url,
        kind: if ["work", "outlook", "gmail"].contains(&kind.as_str()) { kind } else { "custom".into() },
        group: if group.is_empty() { "个人".into() } else { group },
        color: if color_ok { color } else { "#5b7f9c".into() },
        mode: if v["mode"] == "browser" { "browser".into() } else { "inside".into() },
        badge: text("badge", 16),
        rare: v["rare"] == true,
    })
}

/// 系统自带的 curl。
fn curl() -> Command {
    #[cfg(windows)]
    return win::curl();
    #[cfg(not(windows))]
    return Command::new("/usr/bin/curl");
}

/// 系统 Safari 的版本号；内核就是它的，网站靠这个判断兼容性。
#[cfg(not(windows))]
fn safari_version() -> String {
    let read = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().ok().filter(|o| o.status.success())?;
        let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
        let valid = text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_digit() || c == '.');
        valid.then_some(text)
    };
    read("/usr/bin/defaults", &["read", "/Applications/Safari.app/Contents/Info", "CFBundleShortVersionString"])
        .or_else(|| {
            // 读不到 Safari 时按系统版本推算：macOS 14 对应 17，15 对应 18，26 起两者相同。
            let major: u32 = read("/usr/bin/sw_vers", &["-productVersion"])?.split('.').next()?.parse().ok()?;
            Some(format!("{}.0", if major < 26 { major + 3 } else { major }))
        })
        .unwrap_or_else(|| "17.0".into())
}

/// 只在下载网站图标时用。网页用 WebView2 自己的名称，与它实际的版本一致。
#[cfg(windows)]
fn user_agent() -> String { format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Maildown/{}", env!("CARGO_PKG_VERSION")) }

#[cfg(not(windows))]
fn user_agent() -> String {
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/{} Safari/605.1.15 Maildown/{}",
        safari_version(), env!("CARGO_PKG_VERSION"),
    )
}

/// 网站图标只接受常见位图格式。
fn image_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0, 0, 1, 0, ..] => Some("image/x-icon"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(windows)]
use win::is_chinese as system_is_chinese;

#[cfg(not(windows))]
fn system_is_chinese() -> bool {
    #[cfg(target_os = "macos")]
    let languages = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    #[cfg(not(target_os = "macos"))]
    let languages = std::env::var("LANG").unwrap_or_default();
    // 第一项是首选语言。
    languages.split(',').next().unwrap_or("").trim_start_matches(|c: char| !c.is_ascii_alphabetic()).starts_with("zh")
}

impl App {
    fn zh(&self) -> bool { self.config.lang.as_deref().map_or(self.system_zh, |l| l == "zh") }
    /// 侧边栏展开时的宽度。
    fn width(&self) -> f64 { self.config.sidebar.unwrap_or(SIDEBAR).clamp(NARROWEST, WIDEST) }
    fn sidebar(&self) -> f64 { if self.config.collapsed { RAIL } else { self.width() } }
    fn icon_file(&self, id: Uuid) -> PathBuf { self.dir.join("icons").join(id.to_string()) }

    /// 后台下载网站自己的图标，不带任何登录信息。
    fn fetch_icon(&self, id: Uuid, url: String) {
        if !(url.starts_with("https://") || cfg!(debug_assertions) && url.starts_with("http://127.0.0.1")) { return }
        let (file, agent, proxy) = (self.icon_file(id), self.agent.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let protocols = if cfg!(debug_assertions) { "=http,https" } else { "=https" };
            let Ok(out) = curl()
                .args(["-sfL", "--max-time", "15", "--max-filesize", "500000", "--proto", protocols, "--proto-redir", protocols, "-A", &agent, &url])
                .output() else { return };
            if !out.status.success() || image_type(&out.stdout).is_none() { return }
            let saved = file.parent().map(fs::create_dir_all).transpose().and_then(|_| fs::write(&file, &out.stdout));
            if saved.is_ok() { let _ = proxy.send_event(Msg::Icon(id)); }
        });
    }

    /// 还没有图标的邮箱，先试网站根目录的图标。
    fn fetch_missing_icons(&self) {
        for m in self.config.items.iter().filter(|m| !self.icons.contains_key(&m.id)) {
            let path = match m.kind.as_str() { "work" | "outlook" => "/mail/favicon.ico", _ => "/favicon.ico" };
            if let Ok(url) = url::Url::parse(&m.url).and_then(|u| u.join(path)) { self.fetch_icon(m.id, url.into()) }
        }
    }

    fn drop_icon(&mut self, id: Uuid) { self.icons.remove(&id); let _ = fs::remove_file(self.icon_file(id)); }

    fn item(&self, id: Uuid) -> Option<&Mailbox> { self.config.items.iter().find(|m| m.id == id) }
    fn current(&self) -> Option<&Mailbox> { self.config.selected.and_then(|id| self.item(id)) }

    fn save(&self) { self.storage.save(&self.config) }

    fn attach(&self, builder: WebViewBuilder<'_>) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        { use wry::WebViewBuilderExtUnix; builder.build_gtk(&self.fixed) }
        #[cfg(not(target_os = "linux"))]
        builder.build_as_child(&self.window)
    }

    fn bounds(&self, left: f64, top: f64, bottom: f64) -> Rect {
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        Rect {
            position: wry::dpi::LogicalPosition::new(left, top).into(),
            size: wry::dpi::LogicalSize::new((size.width - left).max(1.0), (size.height - top - bottom).max(1.0)).into(),
        }
    }

    /// 网页的位置：让出侧边栏，以及需要时的域名栏和提示栏。
    fn page_bounds(&self, id: Uuid) -> Rect {
        let top = if self.status.get(&id).is_some_and(|s| s.site.is_some()) { BAR } else { 0.0 };
        let bottom = if self.notice && self.config.collapsed { BAR } else { 0.0 };
        self.bounds(self.sidebar(), TITLE + top, bottom)
    }

    fn layout(&self) {
        // 最小化时窗口大小是 0，不能让网页跟着缩小。恢复时会再排一次。
        #[cfg(windows)]
        {
            self.paint();
            if self.window.is_minimized() { return }
        }
        if let Some(ui) = &self.ui { let _ = ui.set_bounds(self.bounds(0.0, 0.0, 0.0)); }
        for (id, view) in &self.views {
            let show = Some(*id) == self.config.selected && !self.covered && !self.status.get(id).is_some_and(|s| s.failed);
            if show { let _ = view.set_bounds(self.page_bounds(*id)); }
            let _ = view.set_visible(show);
        }
    }

    /// 网页上方那段标题栏的样子：颜色与它下面的网页一致，不知道时由界面自己定。
    #[cfg(windows)]
    fn bar(&self) -> Bar {
        let below = self.config.selected.filter(|id| !self.covered && self.item(*id).is_some_and(|m| m.mode == "inside")).and_then(|id| self.status.get(&id));
        (below.filter(|s| !s.failed && s.site.is_none()).and_then(|s| s.top), self.window.is_maximized())
    }
    #[cfg(windows)]
    fn bar_state((color, maximized): Bar) -> Value { json!({ "color": color, "dark": color.map(win::is_dark), "maximized": maximized }) }

    #[cfg(windows)]
    fn paint(&self) {
        let bar = self.bar();
        if self.painted.replace(Some(bar)) == Some(bar) { return }
        if let Some(ui) = &self.ui { let _ = ui.evaluate_script(&format!("window.paint&&paint({})", Self::bar_state(bar))); }
    }

    /// 看看网页最上面是什么颜色。只由软件去问，网页不能主动来改。
    #[cfg(windows)]
    fn ask_top(&self, id: Uuid) {
        if self.config.selected != Some(id) || self.covered { return }
        let (Some(view), proxy) = (self.views.get(&id), self.proxy.clone()) else { return };
        let _ = view.evaluate_script_with_callback(TOP, move |answer| { let _ = proxy.send_event(Msg::Top(id, answer)); });
    }

    fn start_loading(&mut self, id: Uuid) {
        let s = self.status.entry(id).or_default();
        (s.loading, s.failed, s.rejected) = (true, false, false);
        self.expect_page(id);
    }

    /// 开始计时。页面每有进展就重新计时，中途卡住也能发现。
    fn expect_page(&mut self, id: Uuid) {
        let s = self.status.entry(id).or_default();
        s.attempt += 1;
        let (attempt, proxy) = (s.attempt, self.proxy.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Self::load_timeout());
            let _ = proxy.send_event(Msg::Timeout(id, attempt));
        });
    }

    fn load_timeout() -> Duration {
        #[cfg(debug_assertions)]
        if let Some(n) = std::env::var("MAILDOWN_TIMEOUT").ok().and_then(|n| n.parse().ok()) { return Duration::from_secs(n) }
        LOAD_TIMEOUT
    }

    fn open_ui(&mut self) -> wry::Result<()> {
        let proxy = self.proxy.clone();
        let dark = self.window.theme() == Theme::Dark;
        let icon_dir = self.dir.join("icons");
        #[cfg(windows)]
        let mut context = wry::WebContext::new(Some(win::engine_dir(&self.dir)));
        #[cfg(windows)]
        let builder = {
            use {win::Common, wry::WebViewBuilderExtWindows};
            // 界面不是网页，不要浏览器的刷新、查找等快捷键和右键菜单。
            WebViewBuilder::new_with_web_context(&mut context).common().with_browser_accelerator_keys(false).with_default_context_menus(false)
        };
        #[cfg(not(windows))]
        let builder = WebViewBuilder::new();
        let ui = builder
            .with_custom_protocol("shelf".into(), move |_, request| {
                if let Some(id) = request.uri().path().strip_prefix("/icon/").and_then(|id| Uuid::parse_str(id).ok()) {
                    let data = fs::read(icon_dir.join(id.to_string())).unwrap_or_default();
                    return match image_type(&data) {
                        Some(kind) => Response::builder().header("Content-Type", kind).body(data.into()).unwrap(),
                        None => Response::builder().status(404).body(Vec::new().into()).unwrap(),
                    };
                }
                let (kind, body): (_, &[u8]) = match request.uri().path() {
                    // 界面靠这个标记改用 Windows 的样式和说法。
                    #[cfg(windows)]
                    "/" => return Response::builder().header("Content-Type", "text/html; charset=utf-8").header("Content-Security-Policy", POLICY)
                        .body(include_str!("../ui/index.html").replace("<body>", "<body class=\"windows\">").into_bytes().into()).unwrap(),
                    #[cfg(not(windows))]
                    "/" => ("text/html", include_bytes!("../ui/index.html")),
                    "/app.js" => ("text/javascript", include_bytes!("../ui/app.js")),
                    "/style.css" => ("text/css", include_bytes!("../ui/style.css")),
                    "/app-icon.png" => ("image/png", include_bytes!("../mac/icon-small.png")),
                    _ => return Response::builder().status(404).body(Vec::new().into()).unwrap(),
                };
                Response::builder().header("Content-Type", if kind.starts_with("text/") { format!("{kind}; charset=utf-8") } else { kind.to_owned() })
                    .header("Content-Security-Policy", POLICY)
                    .body(body.to_vec().into()).unwrap()
            })
            .with_url("shelf://localhost/")
            .with_navigation_handler(|url| {
                #[cfg(windows)]
                return url.starts_with(win::UI);
                #[cfg(not(windows))]
                return url.starts_with("shelf://localhost/");
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request| { let _ = proxy.send_event(Msg::Ui(request.into_body())); })
            .with_background_color(if dark { (31, 32, 34, 255) } else { (252, 252, 252, 255) })
            .with_accept_first_mouse(true)
            .with_devtools(false)
            .with_bounds(self.bounds(0.0, 0.0, 0.0));
        let ui = self.attach(ui)?;
        #[cfg(windows)]
        {
            self.engine.0 = win::engine(&ui);
            if let Err(e) = win::shortcuts(&ui, &self.proxy).and_then(|_| win::watch_processes(&ui, None, &self.proxy)) { eprintln!("界面：{e}") }
        }
        self.ui = Some(ui);
        #[cfg(windows)]
        { self.ui_low = false }
        self.notice = false;
        Ok(())
    }

    #[cfg(feature = "chromium")]
    fn open_view(&mut self, item: &Mailbox) -> wry::Result<()> {
        let id = item.id;
        if self.chromium.is_none() {
            match chromium::Chromium::start(&self.dir) {
                Ok(engine) => self.chromium = Some(engine),
                Err(e) => return Err(wry::Error::Io(std::io::Error::other(e))),
            }
        }
        let bounds = self.page_bounds(id);
        let status = self.status.entry(id).or_default();
        status.opened = Some(Instant::now());
        let (login_seen, url) = (status.login_seen.clone(), status.resume.take().unwrap_or_else(|| item.url.clone()));
        let page = Page::open(&self.window, &self.dir, id, item.url.clone(), url, login_seen, self.proxy.clone(), bounds);
        self.views.insert(id, page);
        self.opened.insert(id);
        self.start_loading(id);
        Ok(())
    }

    #[cfg(not(feature = "chromium"))]
    fn open_view(&mut self, item: &Mailbox) -> wry::Result<()> {
        let id = item.id;
        let (begin, done) = (self.proxy.clone(), self.proxy.clone());
        let home = item.url.clone();
        #[cfg(target_os = "linux")]
        let mut context = wry::WebContext::new(Some(self.dir.join("stores").join(id.to_string())));
        #[cfg(target_os = "linux")]
        let builder = WebViewBuilder::new_with_web_context(&mut context);
        #[cfg(windows)]
        let environment = self.ui.as_ref().map(wry::WebViewExtWindows::environment);
        #[cfg(windows)]
        let builder = {
            use {win::Common, wry::WebViewBuilderExtWindows};
            let builder = WebViewBuilder::new().common().with_profile_name(win::profile_name(id));
            match environment { Some(environment) => builder.with_environment(environment), None => return Err(wry::Error::InitScriptError) }
        };
        #[cfg(target_os = "macos")]
        let builder = WebViewBuilder::new();
        let status = self.status.entry(id).or_default();
        let login_seen = status.login_seen.clone();
        let url = status.resume.take().unwrap_or_else(|| item.url.clone());
        #[cfg(windows)]
        let (address, seen) = (home.clone(), login_seen.clone());
        let popups = self.popups.handler(id, home, login_seen.clone());
        let last = Rc::new(std::cell::RefCell::new(String::new()));
        let started = last.clone();
        // WebView2 要先接好各种通知，再打开网址。
        #[cfg(not(windows))]
        let builder = {
            let page = self.proxy.clone();
            builder.with_url(&url).with_user_agent(&self.agent)
                // 邮箱不需要摄像头、麦克风和位置。
                .with_permission_handler(|_| PermissionResponse::Deny)
                .with_on_page_load_handler(move |event, url| {
                    let _ = page.send_event(Msg::Page(id, matches!(event, PageLoadEvent::Finished), url));
                })
        };
        let builder = builder
            .with_initialization_script_for_main_only(TOUCHED, false);
        #[cfg(windows)]
        let builder = builder.with_initialization_script_for_main_only(win::NO_HANDLERS, false);
        let builder = builder
            .with_bounds(self.page_bounds(id))
            .with_back_forward_navigation_gestures(true)
            .with_hotkeys_zoom(true)
            .with_devtools(false)
            .with_navigation_handler(move |url| {
                if place(&url, "") == Place::Login { login_seen.set(Some(Instant::now())) }
                let inside = ["http:", "https:", "about:", "blob:", "data:"].iter().any(|p| url.starts_with(p));
                if !inside { open_outside(&url) }
                inside
            })
            .with_new_window_req_handler(popups)
            .with_download_started_handler(move |_, path| {
                *path = free_path(path.clone());
                let _ = begin.send_event(Msg::Downloading(id));
                *started.borrow_mut() = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                true
            })
            .with_download_completed_handler(move |_, _, ok| { let _ = done.send_event(Msg::Downloaded(id, last.borrow().clone(), ok)); });
        #[cfg(target_os = "macos")]
        let builder = {
            use wry::WebViewBuilderExtDarwin;
            let crashed = self.proxy.clone();
            builder
                .with_data_store_identifier(id.into_bytes())
                .with_on_web_content_process_terminate_handler(move || { let _ = crashed.send_event(Msg::Crashed(id)); })
        };
        let view = self.attach(builder)?;
        #[cfg(target_os = "linux")]
        {
            use webkit2gtk::WebViewExt;
            use wry::WebViewExtUnix;
            if let Some(settings) = WebViewExt::settings(&view.webview()) { webkit2gtk::SettingsExt::set_enable_page_cache(&settings, false) }
            let failed = self.proxy.clone();
            // 302：取消或转为下载，不算失败。
            view.webview().connect_load_failed(move |_, _, _, error| {
                if !error.matches(webkit2gtk::NetworkError::Cancelled) { let _ = failed.send_event(Msg::Failed(id)); }
                true
            });
        }
        #[cfg(target_os = "macos")]
        mac::forget_pages(&view);
        #[cfg(windows)]
        {
            win::prepare_mail(&view, id, &address, &seen, &self.proxy).map_err(|e| wry::Error::WebView2Error(e.into()))?;
            view.load_url(&url)?;
        }
        self.views.insert(id, view);
        self.opened.insert(id);
        let s = self.status.entry(id).or_default();
        (s.opened, s.trimmed) = (Some(Instant::now()), false);
        self.start_loading(id);
        Ok(())
    }

    fn close_view(&mut self, id: Uuid) {
        self.popups.close_all(id);
        if let Some(view) = self.views.remove(&id) { Self::end(view) }
        self.status.remove(&id);
    }

    /// 关掉网页，立即释放内存。
    fn end(view: Page) {
        #[cfg(feature = "chromium")]
        view.close();
        #[cfg(all(target_os = "macos", not(feature = "chromium")))]
        mac::close(&view);
        drop(view);
    }

    /// 测试时把一分钟缩成几秒。
    fn scaled(limit: Duration) -> Duration {
        #[cfg(debug_assertions)]
        if let Some(n) = std::env::var("MAILDOWN_MINUTE").ok().and_then(|n| n.parse::<f64>().ok()) { return limit.mul_f64(n / 60.0) }
        limit
    }

    fn visible(&self) -> bool {
        #[cfg(debug_assertions)]
        if self.occluded { return false }
        #[cfg(target_os = "macos")]
        return !self.hidden && mac::visible(&self.window);
        #[cfg(windows)]
        return !self.hidden && win::visible(&self.window);
        #[cfg(target_os = "linux")]
        return !self.hidden;
    }

    /// 系统内存是否紧张。
    fn pressed() -> bool {
        #[cfg(target_os = "macos")]
        return mac::memory_pressed();
        #[cfg(windows)]
        return win::memory_pressed();
        #[cfg(target_os = "linux")]
        return std::env::var_os("MAILDOWN_PRESSED").is_some();
    }

    fn has_popup(&self, id: Uuid) -> bool {
        #[cfg(feature = "chromium")]
        if self.views.get(&id).is_some_and(Page::has_popups) { return true }
        self.popups.any(id)
    }

    fn can_sleep(&self, id: Uuid) -> bool {
        let Some(s) = self.status.get(&id) else { return false };
        if s.downloads > 0 || self.has_popup(id) { return false }
        // 载入到一半的先不动；什么都还没显示的，关掉没有损失。
        if if s.loading { !s.blank() } else { s.place.is_none() && !s.dead() } { return false }
        let (since, mut limit) = if self.config.selected == Some(id) {
            // 看得见窗口时 away 是空的，不会休眠。开着设置页时关掉窗口，也照样休眠。
            (self.away, if self.hidden || Self::pressed() { SOON } else { AWAY })
        } else {
            let rare = |id: Uuid| self.item(id).is_some_and(|m| m.rare);
            // 看一眼不常用的邮箱，或停在登录页的邮箱，不影响最近常用的那个。
            let newer = |other: &Uuid| *other != id && !rare(*other) && self.config.selected != Some(*other)
                && self.status.get(other).is_some_and(|o| o.left > s.left && !o.dead() && !o.elsewhere());
            let limit = if rare(id) || Self::pressed() || self.views.keys().any(newer) { Duration::ZERO } else { RECENT };
            (s.left, limit)
        };
        if s.dead() { limit = limit.min(SOON) }
        if s.elsewhere() { limit = limit.max(SIGNING_IN) }
        since.is_some_and(|t| t.elapsed() >= Self::scaled(limit))
    }

    /// 让可以休眠的邮箱休眠。先问网页有没有没写完的内容；有、看不清或问不到，都不动它。
    fn doze(&self) {
        for (&id, view) in self.views.iter().filter(|(id, _)| self.can_sleep(**id)) {
            let proxy = self.proxy.clone();
            let s = &self.status[&id];
            let Some(script) = s.question() else { let _ = proxy.send_event(Msg::Sleep(id)); continue };
            if !s.may_ask() { continue }
            let _ = view.evaluate_script_with_callback(&script, move |answer| {
                #[cfg(debug_assertions)]
                println!("ASKED {id} {answer}");
                if answer == "\"safe\"" { let _ = proxy.send_event(Msg::Sleep(id)); }
            });
        }
    }

    /// 查有没有新版本。自动检查每天最多一次。
    fn check_updates(&mut self, asked: bool) {
        let now = updates::now();
        // 时钟往回调过时，也重新检查。
        let recent = now.checked_sub(self.config.checked).is_some_and(|t| t < updates::EVERY);
        if !asked && (self.config.no_updates || recent || now < self.next_check) { return }
        let Some(url) = updates::source() else { return };
        self.next_check = now + updates::RETRY;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || { let _ = proxy.send_event(Msg::Latest(updates::latest(&url), asked)); });
    }

    /// 定时检查。平时切换邮箱、关闭弹窗、下载完成时会马上检查，这里负责到时间的。
    fn tick(&mut self) {
        self.look();
        #[cfg(windows)]
        {
            let here = win::in_front();
            #[cfg(debug_assertions)]
            let here = here && !self.idle;
            if here && let Some(id) = self.config.selected.filter(|_| self.away.is_none()) { self.ask_top(id) }
            if here { self.unused = None } else { self.unused.get_or_insert_with(Instant::now); }
        }
        self.doze();
        self.freshen();
        #[cfg(windows)]
        self.economize();
        #[cfg(feature = "chromium")]
        {
            self.trim();
            if !self.hidden || mac::in_front() { self.elsewhere = None } else { self.elsewhere.get_or_insert_with(Instant::now); }
        }
        if !self.config.pending_delete.is_empty() { self.purge() }
        if !self.hidden { self.check_updates(false) }
        // 窗口关着、邮箱都休眠了，界面也不必留着。界面要在网页下层，所以还有网页时不能重建。
        if self.hidden && !self.covered && self.views.is_empty() && self.ui.is_some() && self.away.is_some_and(|t| t.elapsed() >= Self::scaled(SOON)) {
            if let Some(ui) = self.ui.take() {
                #[cfg(target_os = "macos")]
                mac::close(&ui);
                drop(ui);
            }
            #[cfg(debug_assertions)]
            println!("UI CLOSED");
        }
    }

    /// 记下窗口从何时起看不见；重新可见时，唤醒正在看的邮箱。
    fn look(&mut self) {
        if !self.visible() { self.away.get_or_insert_with(Instant::now); return }
        self.away = None;
        #[cfg(windows)]
        self.economize();
        if !self.covered && self.watch.swap(false, Ordering::Relaxed) {
            let error = self.show(self.config.selected).err();
            self.push(error, None);
        }
    }

    fn can_refresh(&self, id: Uuid) -> bool {
        let long = |since: Option<Instant>, limit| since.is_some_and(|t| t.elapsed() >= Self::scaled(limit));
        self.config.selected == Some(id) && !self.covered && !self.hidden && !self.has_popup(id) && long(self.unused, UNUSED)
            && self.status.get(&id).is_some_and(|s| s.place == Some(Place::Mail) && !s.loading && !s.dead() && s.downloads == 0 && long(s.opened, LONG))
    }

    /// 开了很久、又有一阵没用时，重新打开正在看的邮箱。有没写完的内容，或刚滚动、移动过鼠标，就不动。
    fn freshen(&self) {
        let Some(id) = self.config.selected.filter(|id| self.can_refresh(*id)) else { return };
        let (Some(view), Some(script)) = (self.views.get(&id), self.status[&id].question()) else { return };
        if !self.status[&id].may_ask() { return }
        let script = format!("(window.__maildownIdle?.() ?? 0) < {} ? 'active' : {script}", Self::scaled(UNUSED).as_millis());
        let proxy = self.proxy.clone();
        let _ = view.evaluate_script_with_callback(&script, move |answer| if answer == "\"safe\"" { let _ = proxy.send_event(Msg::Refresh(id)); });
    }

    fn sleep(&mut self, id: Uuid) {
        if !self.can_sleep(id) { return }
        self.release(id);
        if self.config.selected == Some(id) && !self.hidden { self.watch.store(true, Ordering::Relaxed) }
        #[cfg(debug_assertions)]
        println!("SLEEP {id}");
    }

    /// 关掉网页，记下所在的页面，以便再次打开。
    fn release(&mut self, id: Uuid) {
        let Some(view) = self.views.remove(&id) else { return };
        let Some(s) = self.status.get_mut(&id) else { return };
        // 登录走到一半的网址不能接着用，从邮箱首页重新开始。
        s.resume = view.url().ok().filter(|_| s.place == Some(Place::Mail) && !s.dead());
        (s.place, s.site, s.stale, s.loading, s.failed, s.rejected) = (None, None, false, false, false, false);
        s.attempt += 1;
        Self::end(view);
    }

    /// 让刚离开的邮箱先交出用不到的内存，再等它休眠。
    #[cfg(feature = "chromium")]
    fn trim(&mut self) {
        let waited = |s: &Status| s.left.is_some_and(|t| t.elapsed() >= Self::scaled(EVERY));
        for (id, view) in self.views.iter().filter(|(id, _)| self.config.selected != Some(**id)) {
            let Some(s) = self.status.get_mut(id) else { continue };
            if !s.trimmed && !s.loading && waited(s) { view.trim(); s.trimmed = true }
        }
    }

    /// 看不见的网页进入低内存模式：照常运行，只交出缓存和垃圾。包括有草稿、不能休眠的。重新看到时马上恢复。
    /// 窗口露着时不用：量过，浏览器自己也会降到差不多，硬要它交出来，回来时反而会卡一下。
    #[cfg(windows)]
    fn economize(&mut self) {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let past = |since: Option<Instant>, limit| since.is_some_and(|t| t.elapsed() >= Self::scaled(limit));
        let idle = past(self.away, EVERY);
        let level = |low| if low { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal };
        for (id, view) in &self.views {
            let Some(s) = self.status.get_mut(id) else { continue };
            let low = if self.config.selected == Some(*id) { idle } else { past(s.left, EVERY) };
            // 载入途中不去打扰。
            if low == s.trimmed || low && s.loading { continue }
            if view.set_memory_usage_level(level(low)).is_ok() { s.trimmed = low }
            #[cfg(debug_assertions)]
            println!("{} {id}", if low { "LOW" } else { "NORMAL" });
        }
        if idle != self.ui_low && let Some(ui) = &self.ui && ui.set_memory_usage_level(level(idle)).is_ok() { self.ui_low = idle }
    }

    /// 窗口关了一阵，邮箱也都休眠了，可以待机。Chromium 本身还占着不少内存，又不能单独关掉，
    /// 所以软件把自己重新启动一次，这次不开 Chromium，只留程序坞图标。内存紧张时不等。
    /// 有草稿、下载或弹窗的邮箱不会休眠，也就不会待机；设置页开着时也不待机，免得填到一半的内容没了。
    #[cfg(feature = "chromium")]
    fn finished(&self) -> bool {
        let past = |since: Option<Instant>, limit| since.is_some_and(|t| t.elapsed() >= Self::scaled(limit));
        self.chromium.is_some() && self.hidden && !self.covered && self.views.is_empty()
            && (past(self.elsewhere, STANDBY) || past(self.away, STANDBY_ANYWAY) || (past(self.away, SOON) && Self::pressed()))
    }

    /// 待机前，记下正在看的页面。
    #[cfg(feature = "chromium")]
    fn keep_place(&mut self) {
        let page = self.config.selected.and_then(|id| Some((id, self.status.get(&id)?.resume.clone()?, updates::now())));
        self.config.last = page;
        self.save();
    }

    /// 回到待机前的页面。只用一次，页面有问题时下次不会再卡住。
    #[cfg(feature = "chromium")]
    fn take_place(&mut self) {
        let Some((id, url, at)) = self.config.last.take() else { return };
        if self.config.selected == Some(id) && updates::now().saturating_sub(at) < KEEP_PLACE { self.status.entry(id).or_default().resume = Some(url) }
        self.save();
    }

    /// 窗口关闭后留在后台，正在看的邮箱也可以休眠。
    #[cfg_attr(windows, allow(dead_code))]
    fn hide(&mut self) {
        self.hidden = true;
        self.window.set_visible(false);
        self.away = Some(Instant::now());
    }

    /// 重新显示窗口；正在看的邮箱如果休眠了或被系统关掉了，重新打开。
    fn reveal(&mut self) -> Option<String> {
        (self.hidden, self.away) = (false, None);
        self.watch.store(false, Ordering::Relaxed);
        #[cfg(feature = "chromium")]
        self.take_place();
        if self.ui.is_none() && let Err(e) = self.open_ui() { eprintln!("界面：{e}"); return Some("viewFailed".into()) }
        self.window.set_visible(true);
        self.window.set_focus();
        let id = self.config.selected?;
        if self.item(id).is_some_and(|m| m.mode == "inside") && !self.views.contains_key(&id) {
            // 设置页还开着，等关掉它再打开网页，免得填到一半的内容没了。
            if self.covered { self.watch.store(true, Ordering::Relaxed); return None }
            return self.show(Some(id)).err();
        }
        if !self.covered && self.status.get(&id).is_some_and(|s| s.stale) { self.revive(id) }
        None
    }

    /// 没连上。已经有页面时保留原来的页面，只给提示。
    fn fail(&mut self, id: Uuid, why: &str) -> Option<Value> {
        #[cfg(debug_assertions)]
        println!("FAIL {id} {why}");
        let s = self.status.get_mut(&id)?;
        s.loading = false;
        s.attempt += 1;
        if s.place.is_some() { return (self.config.selected == Some(id)).then(|| json!([why, ""])) }
        s.failed = true;
        self.layout();
        None
    }

    fn select(&mut self, id: Option<Uuid>) -> Result<(), String> {
        self.show(id)?;
        self.enter_page();
        Ok(())
    }

    /// 让键盘输入进入当前网页。
    fn enter_page(&self) {
        if self.covered { return }
        if let Some(view) = self.config.selected.and_then(|id| self.views.get(&id)) { let _ = view.focus(); }
    }

    fn show(&mut self, id: Option<Uuid>) -> Result<(), String> {
        let item = id.and_then(|id| self.item(id)).cloned();
        let next = item.as_ref().map(|m| m.id);
        if let Some(s) = self.config.selected.filter(|old| Some(*old) != next).and_then(|old| self.status.get_mut(&old)) { s.left = Some(Instant::now()); s.asked.set(None); if cfg!(not(windows)) { s.trimmed = false } }
        self.config.selected = next;
        self.covered = false;
        self.save();
        if let Some(item) = item.filter(|m| m.mode == "inside") {
            if !self.views.contains_key(&item.id) { self.open_view(&item).map_err(|e| { eprintln!("{e}"); "viewFailed" })?; }
            if self.status.get(&item.id).is_some_and(|s| s.stale) { self.revive(item.id) }
            self.layout();
        } else { self.layout() }
        #[cfg(windows)]
        self.economize();
        self.doze();
        Ok(())
    }

    /// 重新载入被系统关掉的网页。
    fn revive(&mut self, id: Uuid) {
        let Some(view) = self.views.get(&id) else { return };
        let _ = view.reload();
        self.start_loading(id);
        let s = self.status.entry(id).or_default();
        s.stale = false;
        s.place = None;
    }

    /// 页面切换后决定它该留在哪里。返回 `false` 表示已转交给默认浏览器。
    fn arrive(&mut self, id: Uuid, url: &str) -> bool {
        let Some(home) = self.item(id).map(|m| m.url.clone()) else { return true };
        let Some(s) = self.status.get_mut(&id) else { return true };
        if host(url).is_empty() { return true }
        let now = place(url, &home);
        let site = host(url);
        let signing_in = s.login_seen.get().is_some_and(|t| t.elapsed() < LOGIN_GRACE);
        // 登录过期时，邮箱会自己反复跳去学校的登录页。这种要留下，也免得开出一堆标签页。
        // 后退时可能越过邮箱，退到更早的登录页。这时直接打开邮箱。
        #[cfg(windows)]
        if std::mem::take(&mut s.returning) && now != Place::Mail && s.handed_off.as_ref().is_some_and(|(_, to)| *to != site) {
            if let Some(view) = self.views.get(&id) { let _ = view.load_url(&home); }
            return false;
        }
        let bounced = s.handed_off.as_ref().is_some_and(|(t, to)| *to == site && t.elapsed() < HANDOFF_GAP)
            && s.returned.is_none_or(|t| t.elapsed() < BOUNCE);
        // Chromium 能在跳转之前就拦下，见 chromium.rs，这里不用管。
        // 从邮箱里跳去别的网站才转交。登录途中经过的学校登录页必须留下，否则登录无法完成。
        if !cfg!(feature = "chromium") && now == Place::Elsewhere && s.place == Some(Place::Mail) && !signing_in && !bounced && !looks_like_sign_in(url) {
            (s.handed_off, s.returned) = (Some((Instant::now(), site)), None);
            #[cfg(windows)]
            { s.returning = true }
            open_outside(url);
            if let Some(view) = self.views.get(&id) {
                let _ = if view.can_go_back().unwrap_or(false) { view.go_back() } else { view.load_url(&home) };
            }
            #[cfg(windows)]
            {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || { std::thread::sleep(BOUNCE); let _ = proxy.send_event(Msg::CheckReturn(id)); });
            }
            return false;
        }
        s.place = Some(now);
        let site = (!matches!(now, Place::Mail | Place::Login)).then(|| host(url));
        if s.site != site { s.site = site; self.layout() }
        true
    }

    fn profile_dir(&self, id: Uuid) -> PathBuf { self.dir.join("BrowserProfiles").join(id.to_string()) }

    #[cfg(windows)]
    fn open_in_browser(&self) -> Result<(), String> {
        let Some(item) = self.current() else { return Ok(()) };
        let browser = win::browser().ok_or("noBrowser")?;
        let profile = self.profile_dir(item.id);
        fs::create_dir_all(&profile).map_err(|_| "browserFailed")?;
        Command::new(browser).arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check"]).arg(format!("--app={}", item.url))
            .spawn().map(|_| ()).map_err(|_| "browserFailed".into())
    }

    #[cfg(not(windows))]
    fn open_in_browser(&self) -> Result<(), String> {
        let Some(item) = self.current() else { return Ok(()) };
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let browser = ["Google Chrome", "Microsoft Edge", "Brave Browser"].iter()
            .flat_map(|n| [PathBuf::from("/Applications"), home.join("Applications")].map(|d| d.join(format!("{n}.app"))))
            .find(|p| p.exists())
            .ok_or("noBrowser")?;
        let profile = self.profile_dir(item.id);
        fs::create_dir_all(&profile).map_err(|_| "browserFailed")?;
        Command::new("/usr/bin/open").arg("-na").arg(browser).arg("--args")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--no-first-run", "--no-default-browser-check"])
            .arg(format!("--app={}", item.url))
            .spawn().map(|_| ()).map_err(|_| "browserFailed".into())
    }

    /// 清掉已删除邮箱的登录数据。没清成的会定时再试，直到系统确认清完。
    fn purge(&mut self) {
        if self.storage.locked() { return }
        let (before, was_open) = (self.config.pending_delete.len(), self.browser_open);
        self.browser_open = false;
        for id in self.config.pending_delete.clone() {
            if self.item(id).is_some() { continue }
            if browser_running(&self.profile_dir(id)) { self.browser_open = true; continue }
            // 测试环境里，打开过的存储要到退出后才会放手。
            #[cfg(target_os = "linux")]
            if self.opened.contains(&id) { continue }
            let gone = |p: PathBuf| !p.exists() || fs::remove_dir_all(p).is_ok();
            let clean = gone(self.profile_dir(id));
            #[cfg(target_os = "macos")]
            if cfg!(feature = "chromium") {
                // 打开过的要到退出后才会放手，下次启动时再删。
                #[cfg(feature = "chromium")]
                if clean && !self.opened.contains(&id) && gone(chromium::profile(&self.dir, id)) { self.config.pending_delete.retain(|x| *x != id); }
            } else if clean {
                use wry::WebViewExtDarwin;
                let proxy = self.proxy.clone();
                WebView::remove_data_store(id.as_bytes(), move |r| if r.is_ok() { let _ = proxy.send_event(Msg::Purged(id)); });
            }
            #[cfg(windows)]
            if clean && !self.erased.contains(&id) {
                // 本次打开过的，文件还被浏览器占着：先清空内容，下次启动时再删资料夹。
                if !self.opened.contains(&id) && gone(win::profile_dir(&self.dir, id)) { self.config.pending_delete.retain(|x| *x != id) }
                else if self.erasing.get(&id).is_none_or(|(since, _)| since.elapsed() > SOON) { self.erase(id) }
            }
            #[cfg(target_os = "linux")]
            if clean && gone(self.dir.join("stores").join(id.to_string())) { self.config.pending_delete.retain(|x| *x != id); }
        }
        if self.config.pending_delete.len() != before { self.save() }
        if self.browser_open != was_open { self.push(None, None) }
    }

    /// 用一个看不见的网页清掉这个邮箱的登录数据。
    #[cfg(windows)]
    fn erase(&mut self, id: Uuid) {
        use {win::Common, wry::WebViewBuilderExtWindows};
        let Some(environment) = self.ui.as_ref().map(wry::WebViewExtWindows::environment) else { return };
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new().common().with_environment(environment).with_profile_name(win::profile_name(id)).with_visible(false).with_focused(false);
        match self.attach(builder) {
            Ok(view) => {
                if let Err(e) = win::erase(&view, move || { let _ = proxy.send_event(Msg::Purged(id)); }) { eprintln!("清除登录数据：{e}") }
                self.erasing.insert(id, (Instant::now(), view));
            }
            Err(e) => eprintln!("清除登录数据：{e}"),
        }
    }

    /// 关窗口：有草稿或正在下载时先问你，没有就直接退出。
    #[cfg(windows)]
    fn ask_to_leave(&mut self) {
        // 上一次还没问完。
        if self.asking.1 > 0 { return }
        self.asking.0 += 1;
        let round = self.asking.0;
        if self.status.values().any(|s| s.downloads > 0) { return self.confirm_leaving() }
        let proxy = self.proxy.clone();
        let reply = move |answer: String| { let _ = proxy.send_event(Msg::MayClose(round, answer == "\"safe\"")); };
        let mut waiting = self.popups.ask(reply.clone());
        for (id, view) in &self.views {
            let Some(script) = self.status.get(id).and_then(Status::question) else { continue };
            waiting += 1;
            if view.evaluate_script_with_callback(&script, reply.clone()).is_err() { reply(String::new()) }
        }
        if waiting == 0 { self.leaving = true; return }
        self.asking.1 = waiting;
        // 网页一直不回答，就当作有没写完的内容。
        std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); reply(String::new()) });
    }

    #[cfg(windows)]
    fn confirm_leaving(&mut self) {
        self.asking.1 = 0;
        self.leaving = win::confirm_leaving(&self.window, self.zh());
    }

    /// 整个浏览器意外退出后重新打开界面和正在看的邮箱。短时间内又退出的，邮箱先不打开。
    #[cfg(windows)]
    fn restart_engine(&mut self) -> Option<String> {
        let again = self.engine.1.replace(Instant::now()).is_some_and(|t| t.elapsed() < CRASH_GAP);
        for id in self.views.keys().copied().collect::<Vec<_>>() {
            self.popups.close_all(id);
            self.release(id);
            if let Some(s) = self.status.get_mut(&id) { s.downloads = 0 }
        }
        self.erasing.clear();
        self.covered = false;
        self.ui = None;
        if let Err(e) = self.open_ui() { eprintln!("界面：{e}"); return Some("viewFailed".into()) }
        if let Some(id) = self.config.selected.filter(|_| again) { self.status.entry(id).or_default().failed = true; return None }
        self.show(self.config.selected).err()
    }

    fn move_by(&mut self, id: Uuid, step: i64) {
        let items = &mut self.config.items;
        let Some(from) = items.iter().position(|m| m.id == id) else { return };
        // “不常用”里不分组。
        let (group, rare) = (items[from].group.clone(), items[from].rare);
        let near = |m: &Mailbox| m.rare == rare && (rare || m.group == group);
        let to = if step < 0 { items[..from].iter().rposition(near) }
            else { items[from + 1..].iter().position(near).map(|i| from + 1 + i) };
        if let Some(to) = to { items.swap(from, to); self.save(); }
    }

    /// 与左侧显示顺序一致的第 n 个邮箱。
    #[cfg(any(target_os = "macos", windows))]
    fn nth(&self, n: usize) -> Option<Uuid> {
        let mut groups: Vec<&str> = vec![];
        let (rare, usual): (Vec<&Mailbox>, Vec<&Mailbox>) = self.config.items.iter().partition(|m| m.rare);
        for m in &usual { if !groups.contains(&m.group.as_str()) { groups.push(&m.group) } }
        groups.iter().flat_map(|g| usual.iter().filter(move |m| m.group == *g)).chain(&rare).nth(n).map(|m| m.id)
    }

    fn act(&mut self, name: &str, arg: &Value) -> Result<(), String> {
        let id = |v: &Value| v.as_str().and_then(|s| Uuid::parse_str(s).ok());
        // 设置读不出来时，改了也存不下，不如直接说明。
        if self.storage.locked() && ["add", "update", "remove", "move", "rename", "renameGroup"].contains(&name) { return Err("settingsLocked".into()) }
        match name {
            "add" => {
                let item = clean(Uuid::new_v4(), arg)?;
                let new = item.id;
                self.config.items.push(item);
                self.fetch_missing_icons();
                self.select(Some(new))?;
            }
            "update" => {
                let Some(target) = id(&arg["id"]) else { return Ok(()) };
                let next = clean(target, arg)?;
                let steps = arg["by"].as_i64().unwrap_or(0).clamp(-99, 99);
                for _ in 0..steps.abs() { self.move_by(target, steps.signum()) }
                let Some(old) = self.config.items.iter_mut().find(|m| m.id == target) else { return Ok(()) };
                let changed = old.url != next.url || old.mode != next.mode;
                *old = next;
                if changed { self.close_view(target); self.drop_icon(target); self.fetch_missing_icons() }
                self.select(self.config.selected)?;
            }
            "remove" => {
                let Some(target) = id(arg) else { return Ok(()) };
                let Some(at) = self.config.items.iter().position(|m| m.id == target) else { return Ok(()) };
                // 先清空内容，再把存储整个移除。移除要等网页完全退出，没成会再试。
                if let Some(Err(e)) = self.views.get(&target).map(|view| view.clear_all_browsing_data()) { eprintln!("清除登录数据：{e}") }
                self.close_view(target);
                self.config.items.remove(at);
                self.drop_icon(target);
                self.config.pending_delete.push(target);
                let next = self.config.items.get(at).or(self.config.items.last()).map(|m| m.id);
                self.save();
                self.storage.back_up();
                self.purge();
                self.select(next)?;
            }
            "move" => if let Some(target) = id(&arg["id"]) { self.move_by(target, arg["by"].as_i64().unwrap_or(1)) },
            "rename" => {
                let name: String = arg["name"].as_str().unwrap_or("").trim().chars().take(40).collect();
                let Some(target) = id(&arg["id"]) else { return Ok(()) };
                if name.is_empty() { return Err("needName".into()) }
                if let Some(m) = self.config.items.iter_mut().find(|m| m.id == target) { m.name = name; self.save() }
            }
            "renameGroup" => {
                let to: String = arg["to"].as_str().unwrap_or("").trim().chars().take(20).collect();
                if to.is_empty() { return Err("needName".into()) }
                let to = group_key(&to);
                for m in self.config.items.iter_mut().filter(|m| arg["from"] == m.group.as_str()) { m.group = to.clone() }
                self.save();
            }
            "focus" => if let Some(ui) = &self.ui { let _ = ui.focus(); },
            "notice" => { self.notice = arg == true; self.layout() }
            #[cfg(debug_assertions)]
            "hide" => self.hide(),
            // 在界面里或正在看的网页里运行一段脚本，并记下结果。
            #[cfg(debug_assertions)]
            "ui" | "page" => {
                let script = arg.as_str().unwrap_or("");
                let print = |answer| println!("JS {answer}");
                if name == "ui" { if let Some(ui) = &self.ui { let _ = ui.evaluate_script_with_callback(script, print); } }
                else if let Some(page) = self.config.selected.and_then(|id| self.views.get(&id)) { let _ = page.evaluate_script_with_callback(script, print); }
            }
            // 像亲手点击那样，在正在看的网页里运行一段脚本。
            #[cfg(all(debug_assertions, feature = "chromium"))]
            "click" => if let Some(page) = self.config.selected.and_then(|id| self.views.get(&id)) { page.act_as_user(arg.as_str().unwrap_or("")) },
            #[cfg(debug_assertions)]
            "windows" => {
                let popups = self.popups.count();
                #[cfg(feature = "chromium")]
                let popups = popups + self.views.values().map(Page::popup_count).sum::<usize>();
                println!("JS {}", popups + 1);
            }
            #[cfg(debug_assertions)]
            "unused" => {
                self.unused = Some(Instant::now());
                #[cfg(windows)]
                { self.idle = true }
            }
            #[cfg(debug_assertions)]
            "occlude" => self.occluded = arg == true,
            #[cfg(debug_assertions)]
            "reveal" => { self.reveal(); }
            #[cfg(debug_assertions)]
            "crash" => if let Some(target) = id(arg) { let _ = self.proxy.send_event(Msg::Crashed(target)); },
            // 侧边栏点击先不移走键盘焦点，等界面确认不是双击改名，再发 enter。
            "select" => self.show(id(arg))?,
            "enter" => self.enter_page(),
            "cover" => { self.covered = arg == true; self.layout(); self.look(); if self.covered && let Some(ui) = &self.ui { let _ = ui.focus(); } }
            "collapse" => { self.config.collapsed = !self.config.collapsed; self.save(); self.layout() }
            // 拖动途中只移动网页，松手才保存。
            "width" => { self.config.sidebar = arg.as_f64().map(f64::round); self.layout() }
            "widthDone" => self.save(),
            "rareOpen" => { self.config.rare_open = arg == true; self.save() }
            "lang" => {
                self.config.lang = arg.as_str().filter(|l| ["zh", "en"].contains(l)).map(str::to_owned);
                self.save();
                #[cfg(target_os = "macos")]
                self.install_menu();
            }
            "checkUpdates" => { self.reveal(); self.check_updates(true) }
            "autoUpdates" => {
                self.config.no_updates = !self.config.no_updates;
                self.save();
                #[cfg(target_os = "macos")]
                self.install_menu();
            }
            "download" => open_outside(updates::PAGE),
            #[cfg(windows)]
            "menu" => self.show_menu(arg),
            #[cfg(windows)]
            "about" => win::about(&self.window, self.zh()),
            #[cfg(windows)]
            "quit" => win::close(&self.window),
            // 点过标题栏，键盘输入仍留在网页里。
            #[cfg(windows)]
            "drag" => { self.enter_page(); let _ = self.window.drag_window(); }
            #[cfg(windows)]
            "stretch" => { self.enter_page(); let _ = self.window.drag_resize_window(tao::window::ResizeDirection::North); }
            #[cfg(windows)]
            "minimize" => self.window.set_minimized(true),
            #[cfg(windows)]
            "zoom" => { self.window.set_maximized(!self.window.is_maximized()); self.enter_page() }
            #[cfg(not(windows))]
            "drag" => { let _ = self.window.drag_window(); }
            #[cfg(not(windows))]
            "zoom" => self.window.set_maximized(!self.window.is_maximized()),
            "browser" => self.open_in_browser()?,
            // 软件里登录不了时，把这个邮箱改成用单独的浏览器窗口打开。
            "useBrowser" => {
                let Some(item) = self.current().cloned() else { return Ok(()) };
                self.open_in_browser()?;
                if let Some(m) = self.config.items.iter_mut().find(|m| m.id == item.id) { m.mode = "browser".into() }
                self.close_view(item.id);
                self.select(Some(item.id))?;
            }
            "back" | "reload" | "home" => {
                let Some(item) = self.current().cloned() else { return Ok(()) };
                let failed = self.status.get(&item.id).is_some_and(|s| s.failed);
                let Some(view) = self.views.get(&item.id) else { return if name == "back" { Ok(()) } else { self.show(Some(item.id)) } };
                if name == "back" { let _ = view.go_back(); return Ok(()) }
                let _ = if name == "reload" && !failed { view.reload() } else { view.load_url(&item.url) };
                self.start_loading(item.id);
                self.layout();
            }
            _ => {}
        }
        Ok(())
    }

    /// 还有已删除邮箱的登录数据没清掉。
    fn cleaning(&self) -> bool {
        #[cfg(windows)]
        return self.config.pending_delete.iter().any(|id| !self.erased.contains(id));
        #[cfg(not(windows))]
        return !self.config.pending_delete.is_empty();
    }

    /// 把最新状态交给界面。
    fn push(&self, error: Option<String>, note: Option<Value>) {
        let error = error.or_else(|| self.storage.take_failure().then(|| "saveFailed".into()));
        let problem = self.storage.problem.map(|p| p.key())
            .or(self.cleaning().then_some(if self.browser_open { "cleaningBrowser" } else { "cleaning" }));
        let items: Vec<Value> = self.config.items.iter().map(|m| {
            let s = self.status.get(&m.id);
            let mut v = serde_json::to_value(m).unwrap_or_default();
            v["icon"] = json!(self.icons.get(&m.id));
            v["loading"] = json!(s.is_some_and(|s| s.loading));
            v["failed"] = json!(s.is_some_and(|s| s.failed));
            v["site"] = json!(s.and_then(|s| s.site.as_deref()));
            v["rejected"] = json!(s.is_some_and(|s| s.rejected));
            v
        }).collect();
        let state = json!({ "items": items, "selected": self.config.selected, "covered": self.covered, "collapsed": self.config.collapsed, "width": self.width(), "rareOpen": self.config.rare_open, "lang": if self.zh() { "zh" } else { "en" }, "error": error, "note": note, "problem": problem, "update": updates::newer(&self.config.latest).then_some(&self.config.latest) });
        #[cfg(windows)]
        let state = { let mut state = state; state["bar"] = Self::bar_state(self.bar()); state };
        if let Some(ui) = &self.ui { let _ = ui.evaluate_script(&format!("window.update&&update({state})")); }
    }

    /// 自定义网址载入后，问网页自己声明的图标是哪个；登录页的不算。
    fn ask_icon(&self, id: Uuid, url: &str) {
        let (Some(item), Some(view)) = (self.item(id), self.views.get(&id)) else { return };
        let h = host(url);
        if item.kind != "custom" { return }
        if h.starts_with("login.") || h.starts_with("accounts.") || place(url, &item.url) != Place::Mail { return }
        let proxy = self.proxy.clone();
        let script = "(()=>{const l=document.querySelector('link[rel~=\"icon\"]');return l?l.href:''})()";
        let _ = view.evaluate_script_with_callback(script, move |answer| {
            if let Ok(url) = serde_json::from_str::<String>(&answer) && !url.is_empty() { let _ = proxy.send_event(Msg::IconUrl(id, url)); }
        });
    }

    #[cfg(target_os = "macos")]
    fn install_menu(&mut self) {
        match build_menu(self.zh(), self.config.lang.as_deref(), !self.config.no_updates) {
            Ok(menu) => { menu.init_for_nsapp(); self.menu = Some(menu) }
            Err(e) => eprintln!("菜单：{e}"),
        }
    }

    /// Windows 没有屏幕顶部的菜单栏，菜单从侧边栏底部的按钮往上弹出。选中后经 `Msg::Menu` 送回。
    #[cfg(windows)]
    fn show_menu(&self, at: &Value) {
        let at = tao::dpi::LogicalPosition::new(at[0].as_f64().unwrap_or(0.0), at[1].as_f64().unwrap_or(0.0));
        match build_menu(self.zh(), self.config.lang.as_deref(), !self.config.no_updates) {
            Ok(menu) => win::pop_up(&self.window, &menu, at),
            Err(e) => eprintln!("菜单：{e}"),
        }
    }

    fn remember_size(&mut self) {
        // 最小化时大小是 0，铺满屏幕时也不是平时的大小，都不记。
        #[cfg(windows)]
        if self.window.is_minimized() || self.window.is_maximized() { return self.save() }
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        #[cfg(windows)]
        let s = LogicalSize::new(s.width, s.height - win::title_height(&self.window) / self.window.scale_factor());
        self.config.size = Some((s.width, s.height));
        self.save();
    }

    fn handle(&mut self, msg: Msg) {
        let (mut error, mut note) = (None, None::<Value>);
        match msg {
            Msg::Ui(text) => {
                let v: Value = serde_json::from_str(&text).unwrap_or_default();
                let name = v["do"].as_str().unwrap_or("");
                error = self.act(name, &v["arg"]).err();
                if ["drag", "zoom", "width"].contains(&name) { return }
            }
            Msg::Page(id, finished, url) => {
                if !finished && !self.arrive(id, &url) { return }
                let Some(s) = self.status.get_mut(&id) else { return };
                let was_failed = s.failed;
                s.failed = false;
                s.rejected = host(&url) == "accounts.google.com" && url.contains("/rejected");
                if finished {
                    s.loading = false;
                    s.attempt += 1;
                    if s.place == Some(Place::Mail) {
                        s.login_seen.set(None);
                        s.returned.get_or_insert_with(Instant::now);
                    }
                }
                let waiting = s.loading;
                if was_failed { self.layout() }
                if waiting { self.expect_page(id) }
                if finished { self.ask_icon(id, &url); self.doze() }
                // 网页载入后往往还要过一会儿才画好。
                #[cfg(windows)]
                if finished {
                    self.ask_top(id);
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || for wait in [1, 2, 3] { std::thread::sleep(Duration::from_secs(wait)); let _ = proxy.send_event(Msg::AskTop(id)); });
                }
            }
            Msg::Timeout(id, attempt) => {
                if !self.status.get(&id).is_some_and(|s| s.attempt == attempt && s.loading) { return }
                note = self.fail(id, "slow");
            }
            Msg::Failed(id) => note = self.fail(id, "offline"),
            Msg::Popup(window, event) => { self.popups.handle(window, event); self.doze(); return }
            Msg::Tick => { self.tick(); return }
            Msg::Look => { self.look(); return }
            Msg::Sleep(id) => { self.sleep(id); return }
            Msg::Refresh(id) => {
                if !self.can_refresh(id) { return }
                self.release(id);
                #[cfg(debug_assertions)]
                println!("REFRESH {id}");
                let proxy = self.proxy.clone();
                std::thread::spawn(move || { std::thread::sleep(SETTLE); let _ = proxy.send_event(Msg::Reopen(id)); });
                return
            }
            Msg::Reopen(id) => {
                // 这期间切走了、关了窗口或打开了设置，就等下次显示时再打开。
                if self.config.selected != Some(id) || self.hidden || self.views.contains_key(&id) { return }
                if self.covered { self.watch.store(true, Ordering::Relaxed); return }
                error = self.show(Some(id)).err();
            }
            #[cfg(target_os = "macos")]
            Msg::Native(view, notice) => match notice {
                mac::Notice::Closed => { self.popups.close_view(view); self.doze(); return }
                #[cfg(feature = "chromium")]
                mac::Notice::Failed => return,
                #[cfg(not(feature = "chromium"))]
                mac::Notice::Failed => match self.views.iter().find(|(_, v)| mac::address(v) == view).map(|(id, _)| *id) {
                    Some(id) => note = self.fail(id, "offline"),
                    None => return,
                },
            },
            Msg::Downloading(id) => { if let Some(s) = self.status.get_mut(&id) { s.downloads += 1 } return }
            Msg::Crashed(id) => {
                let visible = self.config.selected == Some(id) && !self.covered && self.window.is_visible();
                let Some(s) = self.status.get_mut(&id) else { return };
                let again = s.crashed.is_some_and(|t| t.elapsed() < CRASH_GAP);
                s.crashed = Some(Instant::now());
                s.loading = false;
                // 反复崩溃就停下来让用户决定，否则自动恢复。
                if again { s.failed = true; self.layout() } else if visible { self.revive(id) } else { s.stale = true }
            }
            Msg::Downloaded(id, name, ok) => {
                if let Some(s) = self.status.get_mut(&id) { s.downloads = s.downloads.saturating_sub(1) }
                self.doze();
                note = Some(json!([if ok { "downloaded" } else { "downloadFailed" }, name]));
            }
            Msg::Latest(found, asked) => {
                if let Some(version) = &found {
                    (self.config.checked, self.config.latest) = (updates::now(), version.clone());
                    self.save();
                }
                if asked { note = Some(json!([match &found { None => "updateFailed", Some(v) if updates::newer(v) => "updateFound", _ => "upToDate" }, ""])) }
            }
            Msg::IconUrl(id, url) => { self.fetch_icon(id, url); return }
            Msg::Icon(id) => if self.item(id).is_some() { *self.icons.entry(id).or_default() += 1 } else { self.drop_icon(id) },
            #[cfg(windows)]
            Msg::Purged(id) => {
                self.erasing.remove(&id);
                self.erased.insert(id);
                if !self.cleaning() { note = Some(json!(["cleaned", ""])) }
            }
            #[cfg(windows)]
            Msg::MayClose(round, safe) => {
                if round != self.asking.0 || self.asking.1 == 0 { return }
                if !safe { self.confirm_leaving() } else {
                    self.asking.1 -= 1;
                    self.leaving = self.asking.1 == 0;
                }
                return
            }
            #[cfg(windows)]
            Msg::CheckReturn(id) => {
                let Some(home) = self.item(id).map(|m| m.url.clone()) else { return };
                let (Some(view), Some(s)) = (self.views.get(&id), self.status.get(&id)) else { return };
                // Chromium 偶尔会停在别的网站，没有退回来。
                if s.place == Some(Place::Mail) && view.url().is_ok_and(|url| place(&url, &home) != Place::Mail) { let _ = view.load_url(&home); }
                return
            }
            #[cfg(windows)]
            Msg::AskTop(id) => { self.ask_top(id); return }
            #[cfg(windows)]
            Msg::Top(id, answer) => {
                if let Some(s) = self.status.get_mut(&id) { s.top = win::color(&answer) }
                self.paint();
                return
            }
            #[cfg(windows)]
            Msg::Closed(id) => {
                self.popups.close_all(id);
                self.release(id);
                if let Some(s) = self.status.get_mut(&id) { (s.failed, s.downloads) = (true, 0) }
            }
            #[cfg(windows)]
            Msg::EngineGone(pid) => {
                // 每个网页都会报一次，只处理第一次。
                if pid != self.engine.0 { return }
                error = self.restart_engine();
            }
            #[cfg(target_os = "macos")]
            Msg::Purged(id) => {
                if !self.config.pending_delete.contains(&id) { return }
                self.config.pending_delete.retain(|x| *x != id);
                self.save();
                if self.config.pending_delete.is_empty() { note = Some(json!(["cleaned", ""])) }
            }
            #[cfg(any(target_os = "macos", windows))]
            Msg::Menu(name) => match name.parse::<usize>() {
                Ok(n) => if let Some(id) = self.nth(n - 1) { error = self.select(Some(id)).err() },
                Err(_) if name == "new" => { self.reveal(); if let Some(ui) = &self.ui { let _ = ui.evaluate_script("openForm()"); } return }
                Err(_) => error = match name.strip_prefix("lang-") {
                    Some(lang) => self.act("lang", &json!(lang)),
                    None => self.act(&name, &Value::Null),
                }.err(),
            },
        }
        self.push(error, note);
    }
}

#[cfg(windows)]
use win::browser_running;

/// 这个浏览器资料夹是否还有浏览器在用。Chrome、Edge 和 Brave 运行时会留下写着进程号的锁。
#[cfg(not(windows))]
fn browser_running(profile: &std::path::Path) -> bool {
    let Ok(lock) = fs::read_link(profile.join("SingletonLock")) else { return false };
    let lock = lock.to_string_lossy();
    let Some(pid) = lock.rsplit('-').next().filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) else { return false };
    Command::new("/bin/kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(target_os = "macos")]
fn build_menu(zh: bool, lang: Option<&str>, auto: bool) -> muda::Result<muda::Menu> {
    use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let t = |cn: &'static str, en: &'static str| if zh { cn } else { en };
    let item = |id: &str, text: &str, key: &str| MenuItem::with_id(id, text, true, key.parse().ok());
    let pick = |id: &str, text: &str, on: bool| CheckMenuItem::with_id(id, text, true, on, None);
    let language = Submenu::with_items(t("语言", "Language"), true, &[
        &pick("lang-system", t("跟随系统", "Match system"), lang.is_none()),
        &pick("lang-zh", "中文", lang == Some("zh")), &pick("lang-en", "English", lang == Some("en")),
    ])?;
    let app = Submenu::with_items("Maildown", true, &[
        &P::about(Some(t("关于 Maildown", "About Maildown")), None),
        &item("checkUpdates", t("检查新版本", "Check for Updates"), ""), &pick("autoUpdates", t("每天自动检查新版本", "Check for Updates Daily"), auto),
        &P::separator(), &language, &P::separator(),
        &P::hide(Some(t("隐藏 Maildown", "Hide Maildown"))), &P::hide_others(Some(t("隐藏其他", "Hide Others"))), &P::separator(),
        &P::quit(Some(t("退出 Maildown", "Quit Maildown"))),
    ])?;
    let edit = Submenu::with_items(t("编辑", "Edit"), true, &[
        &P::undo(Some(t("撤销", "Undo"))), &P::redo(Some(t("重做", "Redo"))), &P::separator(),
        &P::cut(Some(t("剪切", "Cut"))), &P::copy(Some(t("拷贝", "Copy"))), &P::paste(Some(t("粘贴", "Paste"))),
        &P::select_all(Some(t("全选", "Select All"))),
    ])?;
    let mail = Submenu::with_items(t("邮箱", "Mailbox"), true, &[
        &item("new", t("添加邮箱", "Add Mailbox"), "CmdOrCtrl+Shift+N"), &P::separator(),
        &item("back", t("后退", "Back"), "CmdOrCtrl+BracketLeft"), &item("reload", t("刷新", "Reload"), "CmdOrCtrl+R"),
        &item("home", t("回到邮箱首页", "Go to Inbox Page"), "CmdOrCtrl+Shift+H"), &P::separator(),
    ])?;
    for n in 1..=9 {
        let text = if zh { format!("第 {n} 个邮箱") } else { format!("Mailbox {n}") };
        mail.append(&item(&n.to_string(), &text, &format!("CmdOrCtrl+Digit{n}")))?;
    }
    let window = Submenu::with_items(t("窗口", "Window"), true, &[
        &item("collapse", t("收起或展开侧边栏", "Toggle Sidebar"), "CmdOrCtrl+Backslash"), &P::separator(),
        &P::minimize(Some(t("最小化", "Minimize"))), &P::close_window(Some(t("关闭窗口", "Close Window"))),
        &P::fullscreen(Some(t("全屏", "Full Screen"))),
    ])?;
    Menu::with_items(&[&app, &edit, &mail, &window])
}

/// Windows 的菜单从侧边栏弹出，只放界面上没有的，以及带快捷键的常用操作。快捷键由 win.rs 处理，这里只显示。
#[cfg(windows)]
fn build_menu(zh: bool, lang: Option<&str>, auto: bool) -> muda::Result<muda::Menu> {
    use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let t = |cn: &'static str, en: &'static str| if zh { cn } else { en };
    let item = |id: &str, text: &str, key: &str| MenuItem::with_id(id, if key.is_empty() { text.to_owned() } else { format!("{text}\t{key}") }, true, None);
    let pick = |id: &str, text: &str, on: bool| CheckMenuItem::with_id(id, text, true, on, None);
    let language = Submenu::with_items(t("语言", "Language"), true, &[
        &pick("lang-system", t("跟随系统", "Match system"), lang.is_none()),
        &pick("lang-zh", "中文", lang == Some("zh")), &pick("lang-en", "English", lang == Some("en")),
    ])?;
    Menu::with_items(&[
        &item("new", t("添加邮箱", "Add Mailbox"), "Ctrl+Shift+N"), &P::separator(),
        &item("back", t("后退", "Back"), "Alt+←"), &item("reload", t("刷新", "Reload"), "Ctrl+R"),
        &item("home", t("回到邮箱首页", "Go to Inbox Page"), "Ctrl+Shift+H"),
        &item("collapse", t("收起或展开侧边栏", "Toggle Sidebar"), "Ctrl+\\"), &P::separator(),
        &language, &item("checkUpdates", t("检查新版本", "Check for Updates"), ""), &pick("autoUpdates", t("每天自动检查新版本", "Check for Updates Daily"), auto), &P::separator(),
        &item("about", t("关于 Maildown", "About Maildown"), ""), &item("quit", t("退出", "Exit"), ""),
    ])
}

fn main() {
    #[cfg(windows)]
    if win::engine_missing(system_is_chinese()) || win::already_running() { return }
    #[cfg(windows)]
    let dir = win::data_dir();
    #[cfg(not(windows))]
    let home = PathBuf::from(std::env::var_os("HOME").expect("缺少 HOME"));
    #[cfg(target_os = "macos")]
    // 沿用改名前的目录，保留已有邮箱。
    // Chromium 版沿用试验时的资料夹名，改了就要重新登录。
    let dir = home.join("Library/Application Support").join(if cfg!(feature = "chromium") { "Maildown CEF" } else { "MailShelf" });
    #[cfg(target_os = "linux")]
    let dir = home.join("maildown-data");
    fs::create_dir_all(&dir).expect("无法创建数据目录");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)); }
    // Chromium 只认真实路径，不认经过替身的。
    #[cfg(feature = "chromium")]
    let dir = dir.canonicalize().unwrap_or(dir);
    let (storage, config): (_, Config) = Storage::load(&dir);

    #[cfg(not(feature = "chromium"))]
    let standby = false;
    #[cfg(feature = "chromium")]
    let standby = std::env::var_os(STANDBY_FLAG).is_some();
    #[cfg_attr(not(feature = "chromium"), allow(unused_mut))]
    let mut event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    // 待机时不能抢走你正在用的软件。
    #[cfg(feature = "chromium")]
    if standby { use tao::platform::macos::EventLoopExtMacOS; event_loop.set_activate_ignoring_other_apps(false) }
    let proxy = event_loop.create_proxy();
    let (w, h) = config.size.unwrap_or((1240.0, 800.0));
    let builder = WindowBuilder::new().with_title("Maildown")
        .with_inner_size(LogicalSize::new(w.max(760.0), h.max(480.0)))
        .with_min_inner_size(LogicalSize::new(760.0, 480.0)).with_visible(!standby);
    #[cfg(target_os = "macos")]
    let builder = {
        use tao::platform::macos::WindowBuilderExtMacOS;
        builder.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
            .with_traffic_light_inset(LogicalPosition::new(12.0, 20.0)).with_automatic_window_tabbing(false)
    };
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_window_icon(win::icon()).with_taskbar_icon(win::icon())
    };
    let window = builder.build(&event_loop).expect("无法创建窗口");
    #[cfg(windows)]
    win::own_title_bar(&window);
    #[cfg(target_os = "linux")]
    let fixed = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = gtk::Fixed::new();
        window.default_vbox().unwrap().pack_start(&fixed, true, true, 0);
        fixed.show_all();
        let _ = LogicalPosition::new(0.0, 0.0);
        fixed
    };
    #[cfg(any(target_os = "macos", windows))]
    {
        let proxy = proxy.clone();
        muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: muda::MenuEvent| { let _ = proxy.send_event(Msg::Menu(e.id.0.clone())); })));
    }

    #[cfg(feature = "chromium")]
    mac::keep_position(&window);
    #[cfg(feature = "chromium")]
    let engine = (!standby).then(|| chromium::Chromium::start(&dir).expect("无法启动 Chromium"));
    let agent = user_agent();
    let popups = Popups::new((*event_loop).clone(), proxy.clone(), agent.clone());
    let mut app = App {
        window, proxy: proxy.clone(), ui: None, views: HashMap::new(), status: HashMap::new(), config, storage, opened: HashSet::new(), browser_open: false, next_check: 0, dir, agent, covered: false, notice: false,
        system_zh: system_is_chinese(), popups, hidden: standby, away: standby.then(Instant::now), unused: None, watch: Arc::default(),
        #[cfg(feature = "chromium")]
        elsewhere: None,
        #[cfg(feature = "chromium")]
        chromium: engine,
        #[cfg(feature = "chromium")]
        resting: false,
        #[cfg(debug_assertions)]
        occluded: false,
        #[cfg(windows)]
        erasing: HashMap::new(),
        #[cfg(windows)]
        erased: HashSet::new(),
        #[cfg(windows)]
        engine: (0, None),
        #[cfg(windows)]
        asking: (0, 0),
        #[cfg(windows)]
        painted: Cell::new(None),
        #[cfg(windows)]
        ui_low: false,
        #[cfg(windows)]
        leaving: false,
        #[cfg(all(windows, debug_assertions))]
        idle: false,
        icons: HashMap::new(),
        #[cfg(target_os = "macos")]
        menu: None,
        #[cfg(target_os = "linux")]
        fixed,
    };
    #[cfg(feature = "chromium")]
    if !standby { app.take_place() }
    for m in &app.config.items { if app.icon_file(m.id).exists() { app.icons.insert(m.id, 0); } }
    #[cfg(target_os = "macos")]
    app.install_menu();
    if !standby { app.open_ui().expect("无法创建界面") }

    #[cfg(target_os = "macos")]
    if let Some(ui) = &app.ui {
        let proxy = app.proxy.clone();
        mac::install(ui, move |view, notice| { let _ = proxy.send_event(Msg::Native(view, notice)); });
    }
    let ticker = app.proxy.clone();
    let watch = app.watch.clone();
    std::thread::spawn(move || {
        let mut waited = 0;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            waited += 1;
            let msg = if waited >= App::scaled(EVERY).as_secs() { waited = 0; Msg::Tick } else if watch.load(Ordering::Relaxed) { Msg::Look } else { continue };
            if ticker.send_event(msg).is_err() { return }
        }
    });

    #[cfg(debug_assertions)]
    test_hook(app.proxy.clone());

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.purge();
                if standby { return }
                app.fetch_missing_icons();
                let first = app.config.selected.filter(|id| app.item(*id).is_some()).or(app.config.items.first().map(|m| m.id));
                let error = app.select(first).err();
                app.push(error, None);
            }
            Event::UserEvent(msg) => {
                app.handle(msg);
                #[cfg(feature = "chromium")]
                if app.finished() { app.keep_place(); app.resting = true; *flow = ControlFlow::Exit }
                #[cfg(windows)]
                if app.leaving { *flow = ControlFlow::Exit }
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => {
                let error = app.reveal();
                app.push(error, None);
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } if window_id != app.window.id() => { app.popups.close(window_id); app.doze() }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. } if window_id == app.window.id() => {
                app.unused = None;
                app.look();
                // 切回软件时，焦点在窗口上，不在网页里，要交还给网页。
                #[cfg(windows)]
                if app.covered || !app.config.selected.is_some_and(|id| app.views.contains_key(&id)) { if let Some(ui) = &app.ui { let _ = ui.focus(); } } else { app.enter_page() }
            }
            #[cfg(windows)]
            Event::WindowEvent { window_id, event: WindowEvent::Moved(_), .. } if window_id == app.window.id() => for view in app.ui.iter().chain(app.views.values()) { win::moved(view) },
            // 焦点进了网页，窗口也会以为失去了焦点。Windows 由定时检查来判断。
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {}
            #[cfg(not(windows))]
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == app.window.id() => app.unused = Some(Instant::now()),
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::ThemeChanged(_), .. } => app.popups.tint(),
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => app.layout(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                app.remember_size();
                #[cfg(windows)]
                {
                    app.ask_to_leave();
                    if app.leaving { *flow = ControlFlow::Exit }
                }
                // Mac 习惯：关窗口只是隐藏，Command + Q 才退出。
                #[cfg(not(windows))]
                if cfg!(target_os = "macos") { app.hide() } else { *flow = ControlFlow::Exit }
            }
            Event::LoopDestroyed => {
                app.remember_size();
                #[cfg(feature = "chromium")]
                {
                    // 先收起窗口，再慢慢收尾，免得看到转圈。
                    app.window.set_visible(false);
                    for (_, page) in app.views.drain() { page.close() }
                    if let Some(engine) = app.chromium.take() { engine.stop() }
                    // 原地换成新的自己，进程编号不变，程序坞图标就能留着。没成功就照常退出。
                    if app.resting && let Ok(exe) = std::env::current_exe() {
                        use std::os::unix::process::CommandExt;
                        mac::end_helpers();
                        eprintln!("待机：{}", std::process::Command::new(exe).env(STANDBY_FLAG, "1").exec());
                    }
                }
            }
            _ => {}
        }
    });
}

/// 仅测试构建：从标准输入读界面指令。
#[cfg(debug_assertions)]
fn test_hook(proxy: EventLoopProxy<Msg>) {
    std::thread::spawn(move || for line in std::io::stdin().lines().map_while(Result::ok) { let _ = proxy.send_event(Msg::Ui(line)); });
}
