//! 用 Chromium 显示邮箱网页。界面仍由系统自带的 WebKit 显示。
//!
//! `Page` 提供与 `wry::WebView` 同名的几个方法，`main.rs` 因此不必区分内核。
//! Chromium 的回调都在主线程，只负责发消息，不直接改动软件的状态。
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Mutex, OnceLock, atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering}},
    time::{Duration, Instant},
};

use cef::{args::Args, library_loader::LibraryLoader, rc::Rc as _, *};
use objc2::{
    ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Imp, Sel},
    sel,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use tao::{event_loop::EventLoopProxy, platform::macos::WindowExtMacOS, window::Window as AppWindow};
use uuid::Uuid;

use crate::{
    HANDOFF_GAP, LOGIN_GRACE, Msg, TOUCHED, free_path, open_outside,
    sites::{Place, host, looks_like_sign_in, place, popup_stays},
};

type LoginSeen = Rc<Cell<Option<Instant>>>;
type Answer = Box<dyn Fn(String)>;

fn text(s: Option<&CefString>) -> String { s.map(|s| s.to_string()).unwrap_or_default() }
fn owned(s: &CefStringUserfree) -> String { CefString::from(s).to_string() }

// ---- 登录诊断 ----

/// 平时不记。资料夹里放了名为 `sign-in.log` 的文件时，才记下登录途中出错的请求和脚本错误，只存在本机，每次启动清空。
/// 不记查询参数、邮箱地址和长串字符（可能是登录凭据），也不记邮箱网站本身的任何内容。
static NOTES: OnceLock<Mutex<fs::File>> = OnceLock::new();

fn note(line: &str) {
    use std::io::Write;
    let Some(Ok(mut file)) = NOTES.get().map(Mutex::lock) else { return };
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    let _ = writeln!(file, "{at} {line}");
}

fn safe(text: &str) -> String {
    let words = text.split_whitespace().take(60).map(|word| {
        if word.contains('@') { return "<address>".to_owned() }
        let word = word.split(['?', '#']).next().unwrap_or_default();
        word.split('/').map(|part| if part.chars().count() > 32 { "<long>" } else { part }).collect::<Vec<_>>().join("/")
    });
    words.collect::<Vec<_>>().join(" ")
}

// Chromium 在别的线程调用它，所以它不持有任何网页的数据。
wrap_resource_request_handler! {
    struct Watch;

    impl ResourceRequestHandler {
        // 绑定库的默认回答是取消。
        fn on_before_resource_load(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _request: Option<&mut Request>, _callback: Option<&mut Callback>) -> ReturnValue { ReturnValue::CONTINUE }
        fn on_resource_load_complete(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, response: Option<&mut Response>, status: UrlrequestStatus, _received_content_length: i64) {
            let (Some(request), Some(response)) = (request, response) else { return };
            let (code, error) = (response.status(), response.error().get_raw());
            if status == UrlrequestStatus::SUCCESS && code < 400 && request.resource_type() != ResourceType::MAIN_FRAME && request.resource_type() != ResourceType::XHR { return }
            note(&format!("{} {} -> {code} error {error}", owned(&request.method()), safe(&owned(&request.url()))));
        }
    }
}

// ---- 启动、消息循环和退出 ----

thread_local! {
    /// Chromium 准备好之前要开的网页。
    static WAITING: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(vec![]) };
    static READY: Cell<bool> = const { Cell::new(false) };
    /// 还没完全关掉的网页，包括弹窗。
    static BROWSERS: RefCell<HashMap<i32, Browser>> = RefCell::default();
    /// 从什么时候开始退出。
    static QUITTING: Cell<Option<Instant>> = const { Cell::new(None) };
}
/// 还没完全关掉的网页数。
static OPEN: AtomicUsize = AtomicUsize::new(0);

fn when_ready(start: impl FnOnce() + 'static) {
    if READY.get() { start() } else { WAITING.with(|w| w.borrow_mut().push(Box::new(start))) }
}

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(when: u64, queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

static TURN: AtomicU64 = AtomicU64::new(0);
static WORKING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

/// 约定过一会儿让 Chromium 干活。新的约定会取代旧的。可在任何线程调用。
fn schedule(delay_ms: i64) {
    // 不论约了多久，都要定期照看，否则网页会一顿一顿的；没有网页时放慢，省电。
    let delay_ms = delay_ms.min(if OPEN.load(Ordering::SeqCst) > 0 { 33 } else { 1000 });
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    unsafe { dispatch_after_f(dispatch_time(0, delay_ms.max(0) * 1_000_000), &raw const _dispatch_main_q, turn as *mut c_void, work) }
}

extern "C" fn work(turn: *mut c_void) {
    let turn = turn as u64;
    if turn != TURN.load(Ordering::SeqCst) { return }
    if WORKING.swap(true, Ordering::SeqCst) { AGAIN.store(true, Ordering::SeqCst); return }
    do_message_loop_work();
    WORKING.store(false, Ordering::SeqCst);
    if AGAIN.swap(false, Ordering::SeqCst) { schedule(0) }
    else if turn == TURN.load(Ordering::SeqCst) { schedule(1000) }
}

wrap_browser_process_handler! {
    struct Process;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            READY.set(true);
            for start in WAITING.with(|w| std::mem::take(&mut *w.borrow_mut())) { start() }
        }
        fn on_schedule_message_pump_work(&self, delay_ms: i64) { schedule(delay_ms) }
    }
}

wrap_app! {
    struct Engine;

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let Some(line) = command_line.filter(|_| text(process_type).is_empty()) else { return };
            // 邮箱用不到的后台功能。不关闭任何安全功能。
            for name in ["disable-background-networking", "disable-component-update", "disable-default-apps", "disable-sync", "no-first-run", "disable-breakpad",
                // 省内存：不留着看过的页面，也不为每个邮箱开一个后台扩展的进程。
                "disable-back-forward-cache", "disable-component-extensions-with-background-pages"] {
                line.append_switch(Some(&name.into()));
            }
            // CEF 自己也列了一批要关的功能，少了它们辅助进程起不来：接在后面，不能覆盖。
            let off = CefString::from("disable-features");
            let theirs = CefString::from(&line.switch_value(Some(&off))).to_string();
            line.remove_switch(Some(&off));
            let ours = "SpareRendererForSitePerProcess,Translate,MediaRouter,OptimizationHints,GlobalMediaControls";
            let all = if theirs.is_empty() { ours.to_string() } else { format!("{theirs},{ours}") };
            line.append_switch_with_value(Some(&off), Some(&all.as_str().into()));
            // 测试里的弹窗没有真的点击，不能被当成广告拦下。
            if cfg!(debug_assertions) { line.append_switch(Some(&"disable-popup-blocking".into())) }
            // 不用系统钥匙串，免得每次更新都要输密码：软件没有开发者签名，系统每次都把它当成新软件。
            // 代价是登录数据只受账户文件权限保护，不再另外加密，与用 WebKit 的版本相同。
            line.append_switch(Some(&"use-mock-keychain".into()));
        }
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> { Some(Process::new()) }
    }
}

extern "C" fn take_off(view: *mut c_void) {
    if let Some(view) = unsafe { Retained::from_raw(view.cast::<AnyObject>()) } { let _: () = unsafe { msg_send![&*view, removeFromSuperview] }; }
}

/// 退出时先收起软件，趁事件循环还在运转把网页关好，再真正退出。等到退出阶段才关，网页关不掉，只会转圈。
fn prepare_quit(app: &AnyObject) {
    const NOW: usize = 1;
    const LATER: usize = 2;
    extern "C-unwind" fn should_quit(_: *mut AnyObject, _: Sel, app: *mut AnyObject) -> usize {
        if OPEN.load(Ordering::SeqCst) == 0 { return NOW }
        if QUITTING.get().is_none() {
            QUITTING.set(Some(Instant::now()));
            let _: () = unsafe { msg_send![app, hide: std::ptr::null::<AnyObject>()] };
            let all: Vec<Browser> = BROWSERS.with(|all| all.borrow().values().cloned().collect());
            for browser in all { if let Some(host) = browser.host() { host.close_browser(1) } }
            wait(app.cast());
        }
        LATER
    }
    extern "C" fn wait(app: *mut c_void) {
        let late = QUITTING.get().is_none_or(|t| t.elapsed() > Duration::from_millis(400));
        if OPEN.load(Ordering::SeqCst) > 0 && !late {
            unsafe { dispatch_after_f(dispatch_time(0, 20_000_000), &raw const _dispatch_main_q, app, wait) }
            return;
        }
        let _: () = unsafe { msg_send![app.cast::<AnyObject>(), replyToApplicationShouldTerminate: true] };
    }
    unsafe {
        let delegate: Option<Retained<AnyObject>> = msg_send![app, delegate];
        let Some(delegate) = delegate else { return };
        let class = std::ptr::from_ref::<AnyClass>(delegate.class()).cast_mut();
        let answer: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize = should_quit;
        ffi::class_addMethod(class, sel!(applicationShouldTerminate:), std::mem::transmute::<_, Imp>(answer), c"Q@:@".as_ptr());
    }
}

/// Chromium 要求应用能说出自己是否正在处理系统事件。tao 的应用类没有，这里补上。
fn prepare_application() {
    thread_local! {
        static HANDLING: Cell<bool> = const { Cell::new(false) };
        static ORIGINAL: Cell<Option<Imp>> = const { Cell::new(None) };
    }
    extern "C-unwind" fn is_handling(_: *mut AnyObject, _: Sel) -> Bool { Bool::new(HANDLING.get()) }
    extern "C-unwind" fn set_handling(_: *mut AnyObject, _: Sel, now: Bool) { HANDLING.set(now.as_bool()) }
    extern "C-unwind" fn send_event(app: *mut AnyObject, name: Sel, event: *mut AnyObject) {
        let before = HANDLING.replace(true);
        if let Some(original) = ORIGINAL.get() {
            let original: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) = unsafe { std::mem::transmute(original) };
            original(app, name, event);
        }
        HANDLING.set(before);
    }
    let class = AnyClass::get(c"NSApplication").expect("没有 NSApplication");
    unsafe {
        let app: Retained<AnyObject> = msg_send![class, sharedApplication];
        let class = std::ptr::from_ref::<AnyClass>(app.class()).cast_mut();
        let ask: extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool = is_handling;
        let set: extern "C-unwind" fn(*mut AnyObject, Sel, Bool) = set_handling;
        let send: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) = send_event;
        ffi::class_addMethod(class, sel!(isHandlingSendEvent), std::mem::transmute::<_, Imp>(ask), c"B@:".as_ptr());
        ffi::class_addMethod(class, sel!(setHandlingSendEvent:), std::mem::transmute::<_, Imp>(set), c"v@:B".as_ptr());
        let method = ffi::class_getInstanceMethod(class, sel!(sendEvent:)).cast_mut();
        ORIGINAL.set(ffi::method_setImplementation(method, std::mem::transmute::<_, Imp>(send)));
        for name in [c"CrAppProtocol", c"CrAppControlProtocol", c"CefAppProtocol"] {
            let mut protocol = ffi::objc_getProtocol(name.as_ptr());
            if protocol.is_null() {
                let new = ffi::objc_allocateProtocol(name.as_ptr());
                if !new.is_null() { ffi::objc_registerProtocol(new); }
                protocol = new.cast_const();
            }
            ffi::class_addProtocol(class, protocol.cast::<AnyProtocol>());
        }
        prepare_quit(&app);
    }
}

/// 载入并启动 Chromium。要在建好事件循环之后、打开任何网页之前调用。
pub struct Chromium { _library: LibraryLoader }

impl Chromium {
    pub fn start(dir: &Path) -> Result<Self, &'static str> {
        let library = LibraryLoader::new(&std::env::current_exe().map_err(|_| "找不到自己")?, false);
        if !library.load() { return Err("无法载入 Chromium") }
        let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
        prepare_application();
        let root = root(dir);
        let _ = fs::create_dir_all(&root);
        let log = dir.join("sign-in.log");
        if log.exists() && let Ok(file) = fs::File::create(log) { let _ = NOTES.set(Mutex::new(file)); }
        let path = |p: PathBuf| CefString::from(p.to_string_lossy().as_ref());
        let settings = Settings {
            external_message_pump: 1,
            root_cache_path: path(root.clone()),
            cache_path: path(root.join("Default")),
            log_severity: LogSeverity::ERROR,
            persist_session_cookies: 1,
            ..Default::default()
        };
        let args = Args::new();
        if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut Engine::new()), std::ptr::null_mut()) != 1 { return Err("无法启动 Chromium") }
        Ok(Self { _library: library })
    }

    /// 等网页关完、登录状态存好，再退出。
    pub fn stop(self) {
        let begun = Instant::now();
        let end = begun + Duration::from_secs(1);
        while OPEN.load(Ordering::SeqCst) > 0 && Instant::now() < end { step() }
        for _ in 0..5 { step() }
        #[cfg(debug_assertions)]
        println!("PAGES CLOSED {} ms, {} left", begun.elapsed().as_millis(), OPEN.load(Ordering::SeqCst));
        shutdown();
        #[cfg(debug_assertions)]
        println!("STOPPED {} ms", begun.elapsed().as_millis());
    }
}

fn step() {
    // 让系统也处理自己的事，网页的视图才会真正释放。
    // 每一步都要清一次自动释放池，否则视图一直不释放，网页就关不掉，退出时会干等。
    objc2::rc::autoreleasepool(|_| {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.005, 0); }
        if !WORKING.swap(true, Ordering::SeqCst) { do_message_loop_work(); WORKING.store(false, Ordering::SeqCst) }
    });
}

unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

fn root(dir: &Path) -> PathBuf { dir.join("Chromium") }
/// 每个邮箱各有一份登录数据。
pub fn profile(dir: &Path, id: Uuid) -> PathBuf { root(dir).join(id.to_string()) }

// ---- 网页 ----

struct Popup { browser: Browser, place: Option<Place>, site: String, title: String, fresh: bool }

struct Inner {
    id: Uuid,
    home: String,
    login_seen: LoginSeen,
    proxy: EventLoopProxy<Msg>,
    parent: *mut AnyObject,
    browser: RefCell<Option<Browser>>,
    frame: Cell<(f64, f64, f64, f64)>,
    visible: Cell<bool>,
    closing: Cell<bool>,
    failed: Cell<bool>,
    /// 下一个弹窗是登录页打开的。
    from_sign_in: Cell<bool>,
    /// 最近一次转交给浏览器的时间和网站。
    handed_off: RefCell<Option<(Instant, String)>>,
    popups: RefCell<HashMap<i32, Popup>>,
    downloads: RefCell<HashMap<u32, String>>,
    answers: RefCell<HashMap<String, Answer>>,
}

#[derive(Clone)]
struct Shared(Rc<Inner>);

pub struct Page(Shared);

fn view_of(browser: &Browser) -> Option<*mut AnyObject> {
    browser.host().map(|h| h.window_handle().cast::<AnyObject>()).filter(|v| !v.is_null())
}

impl Shared {
    fn send(&self, msg: Msg) { let _ = self.0.proxy.send_event(msg); }
    fn signing_in(&self) -> bool { self.0.login_seen.get().is_some_and(|t| t.elapsed() < LOGIN_GRACE) }
    /// 当前显示的已不是邮箱，而是登录途中的页面。
    fn past_mail(&self, browser: &Browser) -> bool {
        let url = browser.main_frame().map(|f| owned(&f.url())).unwrap_or_default();
        !host(&url).is_empty() && place(&url, &self.0.home) != Place::Mail
    }
    fn is_popup(&self, browser: &Browser) -> bool { self.0.popups.borrow().contains_key(&browser.identifier()) }

    /// 把网页摆到该在的位置。
    fn settle(&self) {
        let Some(view) = self.0.browser.borrow().as_ref().and_then(view_of) else { return };
        let (x, y, w, h) = self.0.frame.get();
        unsafe {
            let flipped: bool = msg_send![self.0.parent, isFlipped];
            let bounds: CGRect = msg_send![self.0.parent, bounds];
            let y = if flipped { y } else { bounds.size.height - y - h };
            let _: () = msg_send![view, setFrame: CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))];
            let _: () = msg_send![view, setHidden: !self.0.visible.get()];
        }
    }

    fn show_title(&self, id: i32) {
        let popups = self.0.popups.borrow();
        let Some(p) = popups.get(&id) else { return };
        let title = match (p.site.as_str(), p.title.as_str()) {
            ("", _) => "Maildown".to_owned(),
            (site, "") => site.to_owned(),
            (site, title) => format!("{site} — {title}"),
        };
        if let Some(view) = view_of(&p.browser) {
            let title = std::ffi::CString::new(title.replace('\0', "")).unwrap_or_default();
            unsafe {
                let window: Option<Retained<AnyObject>> = msg_send![view, window];
                let class = AnyClass::get(c"NSString").expect("没有 NSString");
                let text: Option<Retained<AnyObject>> = msg_send![class, stringWithUTF8String: title.as_ptr()];
                if let (Some(window), Some(text)) = (window, text) { let _: () = msg_send![&*window, setTitle: &*text]; }
            }
        }
        #[cfg(debug_assertions)]
        println!("POPUP {title}");
    }
}

wrap_client! {
    struct Handlers { page: Shared }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(Life::new(self.page.clone())) }
        fn load_handler(&self) -> Option<LoadHandler> { Some(Load::new(self.page.clone())) }
        fn display_handler(&self) -> Option<DisplayHandler> { Some(Display::new(self.page.clone())) }
        fn request_handler(&self) -> Option<RequestHandler> { Some(Requests::new(self.page.clone())) }
        fn download_handler(&self) -> Option<DownloadHandler> { Some(Downloads::new(self.page.clone())) }
        fn permission_handler(&self) -> Option<PermissionHandler> { Some(Permissions::new()) }
    }
}

wrap_life_span_handler! {
    struct Life { page: Shared }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>, _target_disposition: WindowOpenDisposition, _user_gesture: i32,
            popup_features: Option<&PopupFeatures>, window_info: Option<&mut WindowInfo>, _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>,
        ) -> i32 {
            let url = text(target_url);
            // 学校和公司的登录页自己弹出的窗口，例如二次验证，也要留下，否则登录无法完成。
            let from_sign_in = browser.is_some_and(|b| self.page.past_mail(b)) && (url.is_empty() || url == "about:blank" || url.starts_with("https:"));
            self.page.0.from_sign_in.set(from_sign_in);
            if !from_sign_in && !popup_stays(&url, &self.page.0.home) { open_outside(&url); return 1 }
            if let Some(info) = window_info {
                info.runtime_style = RuntimeStyle::ALLOY;
                let size = |set: Option<(i32, i32)>, least: i32, usual: i32| set.filter(|s| s.0 != 0).map_or(usual, |s| s.1.max(least));
                info.bounds = Rect {
                    x: 160, y: 120,
                    width: size(popup_features.map(|f| (f.width_set, f.width)), 420, 900),
                    height: size(popup_features.map(|f| (f.height_set, f.height)), 320, 700),
                };
            }
            0
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            OPEN.fetch_add(1, Ordering::SeqCst);
            BROWSERS.with(|all| all.borrow_mut().insert(browser.identifier(), browser.clone()));
            let page = &self.page.0;
            if browser.is_popup() != 0 {
                page.popups.borrow_mut().insert(browser.identifier(), Popup { browser: browser.clone(), place: None, site: String::new(), title: String::new(), fresh: !page.from_sign_in.take() });
            } else {
                *page.browser.borrow_mut() = Some(browser.clone());
                self.page.settle();
            }
            if (page.closing.get() || QUITTING.get().is_some()) && let Some(host) = browser.host() { host.close_browser(1) }
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> i32 {
            let Some(browser) = browser else { return 0 };
            // 弹窗有自己的窗口，按默认方式关。邮箱网页和界面同在一个窗口里，只能取下它的视图，不能关窗口。
            if self.page.is_popup(browser) { return 0 }
            if let Some(view) = view_of(browser) {
                unsafe {
                    let _: () = msg_send![view, setHidden: true];
                    // 现在还在 Chromium 的回调里，稍后再取下。
                    if let Some(view) = Retained::retain(view) { dispatch_after_f(dispatch_time(0, 0), &raw const _dispatch_main_q, Retained::into_raw(view).cast(), take_off) }
                }
            }
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            OPEN.fetch_sub(1, Ordering::SeqCst);
            BROWSERS.with(|all| all.borrow_mut().remove(&browser.identifier()));
            let popup = self.page.0.popups.borrow_mut().remove(&browser.identifier());
            if popup.is_some() { self.page.send(Msg::Look) } else { self.page.0.browser.borrow_mut().take(); }
        }
    }
}

wrap_load_handler! {
    struct Load { page: Shared }

    impl LoadHandler {
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            frame.execute_java_script(Some(&TOUCHED.into()), None, 0);
            if frame.is_main() == 0 || self.page.0.failed.get() { return }
            let url = owned(&frame.url());
            let id = browser.identifier();
            if let Some(popup) = self.page.0.popups.borrow_mut().get_mut(&id) {
                if host(&url).is_empty() { return }
                (popup.place, popup.site) = (Some(place(&url, &self.page.0.home)), host(&url));
            } else {
                self.page.send(Msg::Page(self.page.0.id, false, url));
                return;
            }
            self.page.show_title(id);
        }

        fn on_load_end(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _http_status_code: i32) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            if frame.is_main() == 0 || self.page.0.failed.get() || self.page.is_popup(browser) { return }
            self.page.send(Msg::Page(self.page.0.id, true, owned(&frame.url())));
        }

        fn on_load_error(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, _error_text: Option<&CefString>, _failed_url: Option<&CefString>) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            // 取消，例如转为下载或被我们拦下，不算失败。
            if frame.is_main() == 0 || self.page.is_popup(browser) || error_code == Errorcode::ABORTED { return }
            self.page.0.failed.set(true);
            self.page.send(Msg::Failed(self.page.0.id));
        }
    }
}

wrap_display_handler! {
    struct Display { page: Shared }

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(id) = browser.map(|b| b.identifier()) else { return };
            if let Some(popup) = self.page.0.popups.borrow_mut().get_mut(&id) { popup.title = text(title) } else { return }
            self.page.show_title(id);
        }

        /// 脚本的结果由网页写到控制台，凭一次性的暗号认出来。
        fn on_console_message(&self, _browser: Option<&mut Browser>, level: LogSeverity, message: Option<&CefString>, source: Option<&CefString>, _line: i32) -> i32 {
            let message = text(message);
            let source = text(source);
            if level.get_raw() >= LogSeverity::ERROR.get_raw() && !host(&source).is_empty() && place(&source, "") != Place::Mail { note(&format!("script {}: {}", safe(&source), safe(&message))) }
            let Some((key, answer)) = message.split_once(' ') else { return 0 };
            let found = self.page.0.answers.borrow_mut().remove(key);
            let Some(reply) = found else { return 0 };
            reply(answer.to_owned());
            1
        }
    }
}

wrap_request_handler! {
    struct Requests { page: Shared }

    impl RequestHandler {
        fn on_before_browse(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: i32, is_redirect: i32) -> i32 {
            let (Some(browser), Some(frame), Some(request)) = (browser, frame, request) else { return 0 };
            let url = owned(&request.url());
            let inside = ["http:", "https:", "about:", "blob:", "data:"].iter().any(|p| url.starts_with(p));
            if !inside { open_outside(&url); return 1 }
            if place(&url, "") == Place::Login { self.page.0.login_seen.set(Some(Instant::now())) }
            if frame.is_main() == 0 { return 0 }
            // 学校和公司的登录页要能联系本机的验证软件，例如 Okta Verify。只放行登录途中经过的网站，只放行这一项。
            if url.starts_with("https:") && place(&url, &self.page.0.home) != Place::Mail
                && (self.page.signing_in() || looks_like_sign_in(&url) || (!self.page.is_popup(browser) && (is_redirect != 0 || self.page.past_mail(browser))))
                && let Some(context) = browser.host().and_then(|h| h.request_context()) {
                let site = CefString::from(format!("https://{}/", host(&url)).as_str());
                context.set_content_setting(Some(&site), Some(&site), ContentSettingTypes::LOOPBACK_NETWORK, ContentSettingValues::ALLOW);
            }
            let id = browser.identifier();
            if let Some(popup) = self.page.0.popups.borrow_mut().get_mut(&id) {
                // 弹窗里从邮箱跳去别的网站，交给默认浏览器；先开空白窗口再跳走的，也一样。
                let fresh = popup.fresh && !host(&url).is_empty();
                if fresh { popup.fresh = false }
                if place(&url, &self.page.0.home) == Place::Elsewhere && (fresh || popup.place == Some(Place::Mail)) && !self.page.signing_in() {
                    open_outside(&url);
                    if fresh && let Some(host) = browser.host() { host.close_browser(1) }
                    return 1;
                }
                return 0;
            }
            // 你点了去别的网站的链接：交给默认浏览器，邮箱留在原处。网页自己跳走的，多半是去登录，要放行。
            // 半分钟内又点了同一个网站，说明它是登录要用的，也放行。
            let leaves = user_gesture != 0 && place(&url, &self.page.0.home) == Place::Elsewhere && !looks_like_sign_in(&url)
                && !self.page.signing_in() && browser.main_frame().is_some_and(|f| place(&owned(&f.url()), &self.page.0.home) == Place::Mail);
            if leaves {
                let site = host(&url);
                let again = self.page.0.handed_off.borrow().as_ref().is_some_and(|(t, to)| *to == site && t.elapsed() < HANDOFF_GAP);
                if !again {
                    *self.page.0.handed_off.borrow_mut() = Some((Instant::now(), site));
                    open_outside(&url);
                    return 1;
                }
            }
            self.page.0.failed.set(false);
            0
        }

        fn resource_request_handler(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _is_navigation: i32, _is_download: i32, request_initiator: Option<&CefString>, _disable_default_handling: Option<&mut i32>) -> Option<ResourceRequestHandler> {
            let mail = |url: &str| place(url, "") == Place::Mail;
            (NOTES.get().is_some() && !mail(&owned(&request?.url())) && !mail(&text(request_initiator))).then(Watch::new)
        }

        fn on_render_process_terminated(&self, browser: Option<&mut Browser>, _status: TerminationStatus, _error_code: i32, _error_string: Option<&CefString>) {
            if browser.is_some_and(|b| !self.page.is_popup(b)) { self.page.send(Msg::Crashed(self.page.0.id)) }
        }
    }
}

wrap_download_handler! {
    struct Downloads { page: Shared }

    impl DownloadHandler {
        // 绑定库的默认回答是不许下载。
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> i32 { 1 }
        fn on_before_download(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, suggested_name: Option<&CefString>, callback: Option<&mut BeforeDownloadCallback>) -> i32 {
            let (Some(item), Some(callback)) = (item, callback) else { return 0 };
            // 名称来自网页，只取最后一段。
            let name = Path::new(&text(suggested_name)).file_name().map_or("download".to_owned(), |n| n.to_string_lossy().into_owned());
            let Some(home) = std::env::var_os("HOME") else { return 0 };
            let path = free_path(PathBuf::from(home).join("Downloads").join(name));
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            self.page.0.downloads.borrow_mut().insert(item.id(), name);
            self.page.send(Msg::Downloading(self.page.0.id));
            callback.cont(Some(&path.to_string_lossy().as_ref().into()), 0);
            1
        }

        fn on_download_updated(&self, _browser: Option<&mut Browser>, item: Option<&mut DownloadItem>, _callback: Option<&mut DownloadItemCallback>) {
            let Some(item) = item else { return };
            let done = item.is_complete() != 0;
            if !done && item.is_canceled() == 0 && item.is_interrupted() == 0 { return }
            let name = self.page.0.downloads.borrow_mut().remove(&item.id());
            if let Some(name) = name { self.page.send(Msg::Downloaded(self.page.0.id, name, done)) }
        }
    }
}

// 邮箱不需要摄像头、麦克风、位置和通知，一律拒绝。
wrap_permission_handler! {
    struct Permissions;

    impl PermissionHandler {
        fn on_request_media_access_permission(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _requesting_origin: Option<&CefString>, _requested_permissions: u32, callback: Option<&mut MediaAccessCallback>) -> i32 {
            if let Some(callback) = callback { callback.cancel() }
            1
        }
        fn on_show_permission_prompt(&self, _browser: Option<&mut Browser>, _prompt_id: u64, requesting_origin: Option<&CefString>, requested_permissions: u32, callback: Option<&mut PermissionPromptCallback>) -> i32 {
            note(&format!("refused {requested_permissions:#x} for {}", safe(&text(requesting_origin))));
            if let Some(callback) = callback { callback.cont(PermissionRequestResult::DENY) }
            1
        }
    }
}

impl Page {
    #[allow(clippy::too_many_arguments)]
    pub fn open(window: &AppWindow, dir: &Path, id: Uuid, home: String, url: String, login_seen: LoginSeen, proxy: EventLoopProxy<Msg>, bounds: wry::Rect) -> Self {
        let shared = Shared(Rc::new(Inner {
            id, home, login_seen, proxy, parent: window.ns_view().cast(),
            browser: RefCell::default(), frame: Cell::new(frame(bounds)), visible: Cell::new(true), closing: Cell::new(false), failed: Cell::new(false), from_sign_in: Cell::new(false), handed_off: RefCell::default(),
            popups: RefCell::default(), downloads: RefCell::default(), answers: RefCell::default(),
        }));
        let (page, cache) = (shared.clone(), profile(dir, id));
        when_ready(move || {
            if page.0.closing.get() || QUITTING.get().is_some() { return }
            let settings = RequestContextSettings { cache_path: cache.to_string_lossy().as_ref().into(), persist_session_cookies: 1, ..Default::default() };
            let mut context = request_context_create_context(Some(&settings), None);
            let (x, y, w, h) = page.0.frame.get();
            let info = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..WindowInfo::default().set_as_child(page.0.parent.cast(), &Rect { x: x as i32, y: y as i32, width: w as i32, height: h as i32 })
            };
            let made = browser_host_create_browser(Some(&info), Some(&mut Handlers::new(page.clone())), Some(&url.as_str().into()), Some(&BrowserSettings::default()), None, context.as_mut());
            if made != 1 { page.send(Msg::Failed(page.0.id)) }
        });
        Self(shared)
    }

    fn with<T>(&self, f: impl FnOnce(&Browser) -> Option<T>) -> Option<T> {
        // 先取出来再调用，免得回调里又来借用。
        let browser = self.0.0.browser.borrow().clone();
        browser.as_ref().and_then(f)
    }

    pub fn url(&self) -> Result<String, ()> { self.with(|b| b.main_frame()).map(|f| owned(&f.url())).filter(|u| !u.is_empty()).ok_or(()) }
    pub fn load_url(&self, url: &str) -> Result<(), ()> { self.with(|b| b.main_frame()).map(|f| f.load_url(Some(&url.into()))).ok_or(()) }
    pub fn reload(&self) -> Result<(), ()> { self.with(|b| { b.reload(); Some(()) }).ok_or(()) }
    pub fn can_go_back(&self) -> Result<bool, ()> { Ok(self.with(|b| Some(b.can_go_back() != 0)).unwrap_or(false)) }
    pub fn go_back(&self) -> Result<(), ()> { self.with(|b| { b.go_back(); Some(()) }).ok_or(()) }

    pub fn set_bounds(&self, bounds: wry::Rect) -> Result<(), ()> { self.0.0.frame.set(frame(bounds)); self.0.settle(); Ok(()) }
    pub fn set_visible(&self, visible: bool) -> Result<(), ()> { self.0.0.visible.set(visible); self.0.settle(); Ok(()) }
    pub fn focus(&self) -> Result<(), ()> { self.with(|b| b.host()).map(|h| h.set_focus(1)).ok_or(()) }
    pub fn has_popups(&self) -> bool { !self.0.0.popups.borrow().is_empty() }
    pub fn popup_count(&self) -> usize { self.0.0.popups.borrow().len() }

    pub fn evaluate_script(&self, script: &str) -> Result<(), ()> {
        self.with(|b| b.main_frame()).map(|f| f.execute_java_script(Some(&script.into()), None, 0)).ok_or(())
    }

    /// 结果以 JSON 文本交给 `reply`。网页没有回应时不会调用。
    pub fn evaluate_script_with_callback(&self, script: &str, reply: impl Fn(String) + 'static) -> Result<(), ()> {
        let key = Uuid::new_v4().to_string();
        let script = format!("{{ let answer = null; try {{ answer = ({script}\n) }} catch {{}} console.log('{key} ' + JSON.stringify(answer ?? null)) }}");
        self.0.0.answers.borrow_mut().insert(key, Box::new(reply));
        self.evaluate_script(&script)
    }

    /// 仅测试：像你亲手点击那样运行脚本。
    #[cfg(debug_assertions)]
    pub fn act_as_user(&self, script: &str) {
        let (Some(host), Some(mut params)) = (self.with(|b| b.host()), dictionary_value_create()) else { return };
        params.set_string(Some(&"expression".into()), Some(&script.into()));
        params.set_bool(Some(&"userGesture".into()), 1);
        host.execute_dev_tools_method(0, Some(&"Runtime.evaluate".into()), Some(&mut params));
    }

    /// 让网页清掉已经没用的数据。
    pub fn trim(&self) {
        if let Some(host) = self.with(|b| b.host()) { host.execute_dev_tools_method(0, Some(&"HeapProfiler.collectGarbage".into()), None); }
    }

    /// 立即清掉登录状态；文件在退出后删除。
    pub fn clear_all_browsing_data(&self) -> Result<(), &'static str> {
        let manager = self.with(|b| b.host()).and_then(|h| h.request_context()).and_then(|c| c.cookie_manager(None)).ok_or("没有登录数据")?;
        manager.delete_cookies(None, None, None);
        manager.flush_store(None);
        Ok(())
    }

    /// 关掉网页和它的弹窗。
    pub fn close(&self) {
        let page = &self.0.0;
        page.closing.set(true);
        page.answers.borrow_mut().clear();
        let popups: Vec<Browser> = page.popups.borrow().values().map(|p| p.browser.clone()).collect();
        for browser in popups { if let Some(host) = browser.host() { host.close_browser(1) } }
        if let Some(host) = self.with(|b| b.host()) { host.close_browser(1) }
    }
}

fn frame(bounds: wry::Rect) -> (f64, f64, f64, f64) {
    let (p, s) = (bounds.position.to_logical::<f64>(1.0), bounds.size.to_logical::<f64>(1.0));
    (p.x, p.y, s.width, s.height)
}
