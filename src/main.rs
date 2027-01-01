//! Maildown：用系统自带的网页内核，把多个邮箱的官方网页放进一个窗口。
//! 邮箱网页没有任何通往本程序的接口；只有自带界面（shelf://）可以发指令。
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    process::Command,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Theme, Window, WindowBuilder},
};
use uuid::Uuid;
use wry::{NewWindowResponse, PageLoadEvent, PermissionResponse, Rect, WebView, WebViewBuilder, http::Response};

const SIDEBAR: f64 = 200.0;
/// 收起后的宽度，刚好容下窗口左上角的三个按钮。
const RAIL: f64 = 76.0;
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// 这些网站的弹窗（写信、登录）留在软件里，其余链接交给默认浏览器。
const APP_HOSTS: &[&str] = &[
    "outlook.office.com", "outlook.office365.com", "outlook.cloud.microsoft", "outlook.live.com",
    "login.microsoftonline.com", "login.microsoft.com", "login.live.com",
    "mail.google.com", "accounts.google.com",
];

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
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Config {
    items: Vec<Mailbox>,
    selected: Option<Uuid>,
    pending_delete: Vec<Uuid>,
    size: Option<(f64, f64)>,
    collapsed: bool,
    /// "zh" 或 "en"；空表示跟随系统。
    lang: Option<String>,
}

#[derive(Default)]
struct Status {
    unread: u64,
    loading: bool,
    failed: bool,
    rejected: bool,
    /// 每次发起载入加一，用来忽略过期的超时。
    attempt: u64,
}

enum Msg {
    Ui(String),
    Title(Uuid, String),
    Page(Uuid, bool, String),
    Timeout(Uuid, u64),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Crashed(Uuid),
    Downloaded(String, bool),
    /// 网页声明的图标地址。
    IconUrl(Uuid, String),
    /// 图标已存好。
    Icon(Uuid),
    #[cfg(target_os = "macos")]
    Purged(Uuid),
    #[cfg(target_os = "macos")]
    Menu(String),
}

struct App {
    window: Window,
    proxy: EventLoopProxy<Msg>,
    ui: Option<WebView>,
    views: HashMap<Uuid, WebView>,
    status: HashMap<Uuid, Status>,
    config: Config,
    dir: PathBuf,
    agent: String,
    system_zh: bool,
    /// 图标版本，变化时界面会重新取图。
    icons: HashMap<Uuid, u64>,
    #[cfg(target_os = "macos")]
    menu: Option<muda::Menu>,
    /// 右侧正在显示设置表单，网页暂时让位。
    covered: bool,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
}

fn host(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

fn stays_inside(url: &str, home: &str) -> bool {
    let h = host(url);
    url.is_empty() || url == "about:blank" || APP_HOSTS.contains(&h.as_str()) || (!h.is_empty() && h == host(home))
}

fn open_outside(url: &str) {
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
        #[cfg(target_os = "macos")]
        let _ = Command::new("/usr/bin/open").arg(url).spawn();
        #[cfg(not(target_os = "macos"))]
        println!("OUTSIDE {url}");
    }
}

/// 网页标题里的“(3)”就是未读数。
fn unread_in(title: &str) -> u64 {
    let Some(start) = title.find(['(', '（']) else { return 0 };
    let digits: String = title[start..].chars().skip(1).take_while(|c| c.is_ascii_digit() || *c == ',').filter(|c| *c != ',').collect();
    digits.parse().unwrap_or(0)
}

/// 不覆盖“下载”里已有的同名文件。
fn free_path(path: PathBuf) -> PathBuf {
    if !path.exists() { return path }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| path.with_file_name(format!("{stem} {n}{ext}"))).find(|p| !p.exists()).unwrap()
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
    // 默认分组统一存中文，显示时再按界面语言翻译。
    let group = match text("group", 20).as_str() {
        "School" => "学校".into(),
        "Personal" => "个人".into(),
        "Other" => "其他".into(),
        other => other.to_owned(),
    };
    let color = text("color", 7);
    let color_ok = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    Ok(Mailbox {
        id, name, url,
        kind: if ["work", "outlook", "gmail"].contains(&kind.as_str()) { kind } else { "custom".into() },
        group: if group.is_empty() { "其他".into() } else { group },
        color: if color_ok { color } else { "#5b7f9c".into() },
        mode: if v["mode"] == "browser" { "browser".into() } else { "inside".into() },
    })
}

/// 系统 Safari 的版本号；内核就是它的，网站靠这个判断兼容性。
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
    fn sidebar(&self) -> f64 { if self.config.collapsed { RAIL } else { SIDEBAR } }
    fn icon_file(&self, id: Uuid) -> PathBuf { self.dir.join("icons").join(id.to_string()) }

    /// 后台下载网站自己的图标，不带任何登录信息。
    fn fetch_icon(&self, id: Uuid, url: String) {
        if !(url.starts_with("https://") || cfg!(debug_assertions) && url.starts_with("http://127.0.0.1")) { return }
        let (file, agent, proxy) = (self.icon_file(id), self.agent.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let protocols = if cfg!(debug_assertions) { "=http,https" } else { "=https" };
            let Ok(out) = Command::new("/usr/bin/curl")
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

    fn save(&self) {
        let file = self.dir.join("mailboxes.json");
        let tmp = self.dir.join("mailboxes.json.tmp");
        let done = serde_json::to_vec_pretty(&self.config).map_err(std::io::Error::from)
            .and_then(|data| fs::write(&tmp, data)).and_then(|()| fs::rename(&tmp, &file));
        if let Err(e) = done { eprintln!("保存失败：{e}") }
    }

    fn attach(&self, builder: WebViewBuilder<'_>) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        { use wry::WebViewBuilderExtUnix; builder.build_gtk(&self.fixed) }
        #[cfg(not(target_os = "linux"))]
        builder.build_as_child(&self.window)
    }

    fn bounds(&self, left: f64) -> Rect {
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        Rect {
            position: wry::dpi::LogicalPosition::new(left, 0.0).into(),
            size: wry::dpi::LogicalSize::new((size.width - left).max(1.0), size.height.max(1.0)).into(),
        }
    }

    fn layout(&self) {
        if let Some(ui) = &self.ui { let _ = ui.set_bounds(self.bounds(0.0)); }
        for (id, view) in &self.views {
            let show = Some(*id) == self.config.selected && !self.covered && !self.status.get(id).is_some_and(|s| s.failed);
            if show { let _ = view.set_bounds(self.bounds(self.sidebar())); }
            let _ = view.set_visible(show);
        }
    }

    fn start_loading(&mut self, id: Uuid) {
        let s = self.status.entry(id).or_default();
        s.loading = true;
        s.failed = false;
        s.rejected = false;
        s.attempt += 1;
        let (attempt, proxy) = (s.attempt, self.proxy.clone());
        std::thread::spawn(move || {
            std::thread::sleep(LOAD_TIMEOUT);
            let _ = proxy.send_event(Msg::Timeout(id, attempt));
        });
    }

    fn open_view(&mut self, item: &Mailbox) -> wry::Result<()> {
        let id = item.id;
        let (title, page, done) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let home = item.url.clone();
        #[cfg(target_os = "linux")]
        let mut context = wry::WebContext::new(Some(self.dir.join("stores").join(id.to_string())));
        #[cfg(target_os = "linux")]
        let builder = WebViewBuilder::new_with_web_context(&mut context);
        #[cfg(not(target_os = "linux"))]
        let builder = WebViewBuilder::new();
        let last = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let started = last.clone();
        let builder = builder
            .with_url(&item.url)
            .with_user_agent(&self.agent)
            .with_bounds(self.bounds(self.sidebar()))
            .with_back_forward_navigation_gestures(true)
            .with_hotkeys_zoom(true)
            .with_devtools(false)
            // 邮箱不需要摄像头、麦克风和位置。
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_navigation_handler(|url| {
                let inside = ["http:", "https:", "about:", "blob:", "data:"].iter().any(|p| url.starts_with(p));
                if !inside { open_outside(&url) }
                inside
            })
            .with_new_window_req_handler(move |url, _| {
                if stays_inside(&url, &home) { NewWindowResponse::Allow } else { open_outside(&url); NewWindowResponse::Deny }
            })
            .with_document_title_changed_handler(move |t| { let _ = title.send_event(Msg::Title(id, t)); })
            .with_on_page_load_handler(move |event, url| {
                let _ = page.send_event(Msg::Page(id, matches!(event, PageLoadEvent::Finished), url));
            })
            .with_download_started_handler(move |_, path| {
                *path = free_path(path.clone());
                *started.borrow_mut() = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                true
            })
            .with_download_completed_handler(move |_, _, ok| { let _ = done.send_event(Msg::Downloaded(last.borrow().clone(), ok)); });
        #[cfg(target_os = "macos")]
        let builder = {
            use wry::WebViewBuilderExtDarwin;
            let crashed = self.proxy.clone();
            builder
                .with_data_store_identifier(id.into_bytes())
                .with_on_web_content_process_terminate_handler(move || { let _ = crashed.send_event(Msg::Crashed(id)); })
        };
        let view = self.attach(builder)?;
        self.views.insert(id, view);
        self.start_loading(id);
        Ok(())
    }

    fn close_view(&mut self, id: Uuid) { self.views.remove(&id); self.status.remove(&id); }

    fn select(&mut self, id: Option<Uuid>) -> Result<(), String> {
        let item = id.and_then(|id| self.item(id)).cloned();
        self.config.selected = item.as_ref().map(|m| m.id);
        self.covered = false;
        self.save();
        if let Some(item) = item.filter(|m| m.mode == "inside") {
            if !self.views.contains_key(&item.id) { self.open_view(&item).map_err(|e| { eprintln!("{e}"); "viewFailed" })?; }
            self.layout();
            if let Some(view) = self.views.get(&item.id) { let _ = view.focus(); }
        } else { self.layout() }
        Ok(())
    }

    fn profile_dir(&self, id: Uuid) -> PathBuf { self.dir.join("BrowserProfiles").join(id.to_string()) }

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

    /// 清掉已删除邮箱的登录数据；这次没清成的，下次启动再试。
    fn purge(&mut self) {
        for id in self.config.pending_delete.clone() {
            if self.item(id).is_some() { continue }
            let gone = |p: PathBuf| !p.exists() || fs::remove_dir_all(p).is_ok();
            let clean = gone(self.profile_dir(id));
            #[cfg(target_os = "macos")]
            if clean {
                use wry::WebViewExtDarwin;
                let proxy = self.proxy.clone();
                WebView::remove_data_store(id.as_bytes(), move |r| if r.is_ok() { let _ = proxy.send_event(Msg::Purged(id)); });
            }
            #[cfg(not(target_os = "macos"))]
            if clean && gone(self.dir.join("stores").join(id.to_string())) { self.config.pending_delete.retain(|x| *x != id); }
        }
        self.save();
    }

    fn move_by(&mut self, id: Uuid, step: i64) {
        let items = &mut self.config.items;
        let Some(from) = items.iter().position(|m| m.id == id) else { return };
        let group = items[from].group.clone();
        let to = if step < 0 { items[..from].iter().rposition(|m| m.group == group) }
            else { items[from + 1..].iter().position(|m| m.group == group).map(|i| from + 1 + i) };
        if let Some(to) = to { items.swap(from, to); self.save(); }
    }

    /// 与左侧显示顺序一致的第 n 个邮箱。
    #[cfg(target_os = "macos")]
    fn nth(&self, n: usize) -> Option<Uuid> {
        let mut groups: Vec<&str> = vec![];
        for m in &self.config.items { if !groups.contains(&m.group.as_str()) { groups.push(&m.group) } }
        groups.iter().flat_map(|g| self.config.items.iter().filter(move |m| m.group == *g)).nth(n).map(|m| m.id)
    }

    fn act(&mut self, name: &str, arg: &Value) -> Result<(), String> {
        let id = |v: &Value| v.as_str().and_then(|s| Uuid::parse_str(s).ok());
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
                let Some(old) = self.config.items.iter_mut().find(|m| m.id == target) else { return Ok(()) };
                let changed = old.url != next.url || old.mode != next.mode;
                *old = next;
                if changed { self.close_view(target); self.drop_icon(target); self.fetch_missing_icons() }
                self.select(self.config.selected)?;
            }
            "remove" => {
                let Some(target) = id(arg) else { return Ok(()) };
                let Some(at) = self.config.items.iter().position(|m| m.id == target) else { return Ok(()) };
                // 正在使用的存储先清空内容，下次启动再整个移除；没打开过的可以直接移除。
                let in_use = self.views.get(&target).map(|view| view.clear_all_browsing_data()).is_some();
                self.close_view(target);
                self.config.items.remove(at);
                self.drop_icon(target);
                self.config.pending_delete.push(target);
                let next = self.config.items.get(at).or(self.config.items.last()).map(|m| m.id);
                if !in_use { self.purge() }
                self.select(next)?;
            }
            "move" => if let Some(target) = id(&arg["id"]) { self.move_by(target, arg["by"].as_i64().unwrap_or(1)) },
            "select" => self.select(id(arg))?,
            "cover" => { self.covered = arg == true; self.layout(); if self.covered && let Some(ui) = &self.ui { let _ = ui.focus(); } }
            "collapse" => { self.config.collapsed = !self.config.collapsed; self.save(); self.layout() }
            "lang" => {
                self.config.lang = arg.as_str().filter(|l| ["zh", "en"].contains(l)).map(str::to_owned);
                self.save();
                #[cfg(target_os = "macos")]
                self.install_menu();
            }
            "drag" => { let _ = self.window.drag_window(); }
            "zoom" => self.window.set_maximized(!self.window.is_maximized()),
            "browser" => self.open_in_browser()?,
            "back" | "reload" | "home" => {
                let Some(item) = self.current().cloned() else { return Ok(()) };
                let failed = self.status.get(&item.id).is_some_and(|s| s.failed);
                let Some(view) = self.views.get(&item.id) else { return Ok(()) };
                if name == "back" { let _ = view.go_back(); return Ok(()) }
                let _ = if name == "reload" && !failed { view.reload() } else { view.load_url(&item.url) };
                self.start_loading(item.id);
                self.layout();
            }
            _ => {}
        }
        Ok(())
    }

    /// 把最新状态交给界面。
    fn push(&self, error: Option<String>, note: Option<Value>) {
        let items: Vec<Value> = self.config.items.iter().map(|m| {
            let s = self.status.get(&m.id);
            let mut v = serde_json::to_value(m).unwrap_or_default();
            v["icon"] = json!(self.icons.get(&m.id));
            v["unread"] = json!(s.map_or(0, |s| s.unread));
            v["loading"] = json!(s.is_some_and(|s| s.loading));
            v["failed"] = json!(s.is_some_and(|s| s.failed));
            v["rejected"] = json!(s.is_some_and(|s| s.rejected));
            v
        }).collect();
        let state = json!({ "items": items, "selected": self.config.selected, "covered": self.covered, "collapsed": self.config.collapsed, "lang": if self.zh() { "zh" } else { "en" }, "error": error, "note": note });
        if let Some(ui) = &self.ui { let _ = ui.evaluate_script(&format!("window.update&&update({state})")); }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowExtMacOS;
            let total: u64 = self.status.values().map(|s| s.unread).sum();
            self.window.set_badge_label((total > 0).then(|| total.to_string()));
        }
    }

    /// 自定义网址载入后，问网页自己声明的图标是哪个；登录页的不算。
    fn ask_icon(&self, id: Uuid, url: &str) {
        let (Some(item), Some(view)) = (self.item(id), self.views.get(&id)) else { return };
        let h = host(url);
        if item.kind != "custom" { return }
        if h.starts_with("login.") || h.starts_with("accounts.") || !stays_inside(url, &item.url) { return }
        let proxy = self.proxy.clone();
        let script = "(()=>{const l=document.querySelector('link[rel~=\"icon\"]');return l?l.href:''})()";
        let _ = view.evaluate_script_with_callback(script, move |answer| {
            if let Ok(url) = serde_json::from_str::<String>(&answer) && !url.is_empty() { let _ = proxy.send_event(Msg::IconUrl(id, url)); }
        });
    }

    #[cfg(target_os = "macos")]
    fn install_menu(&mut self) {
        match build_menu(self.zh(), self.config.lang.as_deref()) {
            Ok(menu) => { menu.init_for_nsapp(); self.menu = Some(menu) }
            Err(e) => eprintln!("菜单：{e}"),
        }
    }

    fn remember_size(&mut self) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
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
                if name == "drag" || name == "zoom" { return }
            }
            Msg::Title(id, title) => if let Some(s) = self.status.get_mut(&id) { s.unread = unread_in(&title) },
            Msg::Page(id, finished, url) => {
                let Some(s) = self.status.get_mut(&id) else { return };
                let was_failed = s.failed;
                s.failed = false;
                if finished { s.loading = false }
                s.attempt += 1;
                s.rejected = host(&url) == "accounts.google.com" && url.contains("/rejected");
                if was_failed { self.layout() }
                if finished { self.ask_icon(id, &url) }
            }
            Msg::Timeout(id, attempt) => {
                let Some(s) = self.status.get_mut(&id).filter(|s| s.attempt == attempt && s.loading) else { return };
                s.loading = false;
                s.failed = true;
                self.layout();
            }
            Msg::Crashed(id) => if let Some(s) = self.status.get_mut(&id) { s.loading = false; s.failed = true; self.layout() },
            Msg::Downloaded(name, ok) => note = Some(json!([if ok { "downloaded" } else { "downloadFailed" }, name])),
            Msg::IconUrl(id, url) => { self.fetch_icon(id, url); return }
            Msg::Icon(id) => if self.item(id).is_some() { *self.icons.entry(id).or_default() += 1 } else { self.drop_icon(id) },
            #[cfg(target_os = "macos")]
            Msg::Purged(id) => { self.config.pending_delete.retain(|x| *x != id); self.save(); return }
            #[cfg(target_os = "macos")]
            Msg::Menu(name) => match name.parse::<usize>() {
                Ok(n) => if let Some(id) = self.nth(n - 1) { error = self.select(Some(id)).err() },
                Err(_) if name == "new" => { self.window.set_visible(true); if let Some(ui) = &self.ui { let _ = ui.evaluate_script("openForm()"); } return }
                Err(_) => error = match name.strip_prefix("lang-") {
                    Some(lang) => self.act("lang", &json!(lang)),
                    None => self.act(&name, &Value::Null),
                }.err(),
            },
        }
        self.push(error, note);
    }
}

fn load_config(dir: &std::path::Path) -> Config {
    let file = dir.join("mailboxes.json");
    let Ok(text) = fs::read_to_string(&file) else { return Config::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        // 读不懂就另存一份，绝不覆盖。
        let _ = fs::rename(&file, dir.join(format!("mailboxes.broken-{}.json", Uuid::new_v4())));
        Config::default()
    })
}

#[cfg(target_os = "macos")]
fn build_menu(zh: bool, lang: Option<&str>) -> muda::Result<muda::Menu> {
    use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let t = |cn: &'static str, en: &'static str| if zh { cn } else { en };
    let item = |id: &str, text: &str, key: &str| MenuItem::with_id(id, text, true, key.parse().ok());
    let pick = |id: &str, text: &str, on: bool| CheckMenuItem::with_id(id, text, true, on, None);
    let language = Submenu::with_items(t("语言", "Language"), true, &[
        &pick("lang-system", t("跟随系统", "Match system"), lang.is_none()),
        &pick("lang-zh", "中文", lang == Some("zh")), &pick("lang-en", "English", lang == Some("en")),
    ])?;
    let app = Submenu::with_items("Maildown", true, &[
        &P::about(Some(t("关于 Maildown", "About Maildown")), None), &P::separator(), &language, &P::separator(),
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

fn main() {
    let home = PathBuf::from(std::env::var_os("HOME").expect("缺少 HOME"));
    #[cfg(target_os = "macos")]
    // 沿用改名前的目录，保留已有邮箱。
    let dir = home.join("Library/Application Support/MailShelf");
    #[cfg(not(target_os = "macos"))]
    let dir = home.join("maildown-data");
    fs::create_dir_all(&dir).expect("无法创建数据目录");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)); }
    let config = load_config(&dir);

    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let (w, h) = config.size.unwrap_or((1240.0, 800.0));
    let builder = WindowBuilder::new().with_title("Maildown")
        .with_inner_size(LogicalSize::new(w.max(760.0), h.max(480.0)))
        .with_min_inner_size(LogicalSize::new(760.0, 480.0));
    #[cfg(target_os = "macos")]
    let builder = {
        use tao::platform::macos::WindowBuilderExtMacOS;
        builder.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
            .with_traffic_light_inset(LogicalPosition::new(12.0, 20.0)).with_automatic_window_tabbing(false)
    };
    let window = builder.build(&event_loop).expect("无法创建窗口");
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
    #[cfg(target_os = "macos")]
    {
        let proxy = proxy.clone();
        muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: muda::MenuEvent| { let _ = proxy.send_event(Msg::Menu(e.id.0.clone())); })));
    }

    let dark = window.theme() == Theme::Dark;
    let mut app = App {
        window, proxy: proxy.clone(), ui: None, views: HashMap::new(), status: HashMap::new(), config, dir, agent: user_agent(), covered: false,
        system_zh: system_is_chinese(), icons: HashMap::new(),
        #[cfg(target_os = "macos")]
        menu: None,
        #[cfg(target_os = "linux")]
        fixed,
    };
    for m in &app.config.items { if app.icon_file(m.id).exists() { app.icons.insert(m.id, 0); } }
    #[cfg(target_os = "macos")]
    app.install_menu();
    let icon_dir = app.dir.join("icons");
    let ui = WebViewBuilder::new()
        .with_custom_protocol("shelf".into(), move |_, request| {
            if let Some(id) = request.uri().path().strip_prefix("/icon/").and_then(|id| Uuid::parse_str(id).ok()) {
                let data = fs::read(icon_dir.join(id.to_string())).unwrap_or_default();
                return match image_type(&data) {
                    Some(kind) => Response::builder().header("Content-Type", kind).body(data.into()).unwrap(),
                    None => Response::builder().status(404).body(Vec::new().into()).unwrap(),
                };
            }
            let (kind, body) = match request.uri().path() {
                "/" => ("text/html", include_str!("../ui/index.html")),
                "/app.js" => ("text/javascript", include_str!("../ui/app.js")),
                "/style.css" => ("text/css", include_str!("../ui/style.css")),
                _ => return Response::builder().status(404).body(Vec::new().into()).unwrap(),
            };
            Response::builder().header("Content-Type", format!("{kind}; charset=utf-8"))
                .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; img-src 'self'; style-src 'self' 'unsafe-inline'")
                .body(body.as_bytes().to_vec().into()).unwrap()
        })
        .with_url("shelf://localhost/")
        .with_navigation_handler(|url| url.starts_with("shelf://localhost/"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request| { let _ = proxy.send_event(Msg::Ui(request.into_body())); })
        .with_background_color(if dark { (31, 32, 34, 255) } else { (252, 252, 252, 255) })
        .with_accept_first_mouse(true)
        .with_devtools(false)
        .with_bounds(app.bounds(0.0));
    app.ui = Some(app.attach(ui).expect("无法创建界面"));

    #[cfg(debug_assertions)]
    test_hook(app.proxy.clone());

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.purge();
                app.fetch_missing_icons();
                let first = app.config.selected.or(app.config.items.first().map(|m| m.id));
                let error = app.select(first).err();
                app.push(error, None);
            }
            Event::UserEvent(msg) => app.handle(msg),
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => { app.window.set_visible(true); app.window.set_focus(); }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => app.layout(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                app.remember_size();
                // Mac 习惯：关窗口只是隐藏，Command + Q 才退出。
                if cfg!(target_os = "macos") { app.window.set_visible(false) } else { *flow = ControlFlow::Exit }
            }
            Event::LoopDestroyed => app.remember_size(),
            _ => {}
        }
    });
}

/// 仅测试构建：从标准输入读界面指令。
#[cfg(debug_assertions)]
fn test_hook(proxy: EventLoopProxy<Msg>) {
    std::thread::spawn(move || for line in std::io::stdin().lines().map_while(Result::ok) { let _ = proxy.send_event(Msg::Ui(line)); });
}
