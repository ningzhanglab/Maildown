//! Windows 特有的部分：WebView2 的几个事件、快捷键、窗口状态，以及怎样打开链接和浏览器。
//!
//! WebView2 的回调都在主线程，只负责发消息，不直接改动软件的状态。
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    time::Instant,
};

use tao::{event_loop::EventLoopProxy, platform::windows::{IconExtWindows, WindowExtWindows}, window::{Icon, Theme, Window}};
use uuid::Uuid;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Globalization::GetUserDefaultUILanguage,
        Graphics::{
            Dwm::{DWMWA_CAPTION_COLOR, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute, DwmSetWindowAttribute},
            Gdi::{CombineRgn, CreateRectRgn, CreateRectRgnIndirect, DeleteObject, EnumDisplayMonitors, GetWindowRgnBox, HDC, HMONITOR, HRGN, NULLREGION, RGN_AND, RGN_DIFF, RGN_ERROR, RGN_OR},
        },
        System::{
            StationsAndDesktops::{CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::CreateMutexW,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi},
            Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, HSTRING, Interface, PWSTR, w},
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use crate::{LOGIN_GRACE, Msg, sites::{host, may_reach_device}};

/// 界面的网址。WebView2 不认自定义协议，wry 用这个只存在于本软件里的域名代替。
pub const UI: &str = "https://shelf.localhost/";
/// wry 默认会关掉 SmartScreen，这里只关掉浏览器自己的悬浮菜单和备用进程。同一个资料夹的网页，参数必须相同。
const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,SpareRendererForSitePerProcess";
/// 连接本机（127.0.0.1）上的程序。绑定库还没有收录这个值，见 WebView2 的 CoreWebView2PermissionKind.LoopbackNetwork。
const LOOPBACK_NETWORK: COREWEBVIEW2_PERMISSION_KIND = COREWEBVIEW2_PERMISSION_KIND(15);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MUTEX: &str = "Local\\Maildown-2c1f8a";

/// 网页申请以后由它打开邮件链接时，浏览器会弹出提示，而且不经过下面的权限通知。让申请直接无效，就不会弹。
/// 邮件链接本来就交给系统的默认邮件软件。
pub const NO_HANDLERS: &str = "if (window.Navigator?.prototype.registerProtocolHandler) Navigator.prototype.registerProtocolHandler = function () {}";

/// 在这个位置往上弹出菜单，等你选完。muda 自己只会往下弹。
pub fn pop_up(window: &Window, menu: &muda::Menu, at: tao::dpi::LogicalPosition<f64>) {
    use muda::ContextMenu;
    let at = at.to_physical::<i32>(window.scale_factor());
    let hwnd = HWND(window.hwnd() as _);
    let mut point = windows::Win32::Foundation::POINT { x: at.x, y: at.y };
    // SAFETY: 窗口在软件退出前一直有效；菜单活到这个函数结束，接收选择的挂钩在那之前就取下。
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut point);
        let _ = SetForegroundWindow(hwnd);
        menu.attach_menu_subclass_for_hwnd(window.hwnd());
        let chosen = TrackPopupMenu(HMENU(menu.hpopupmenu() as _), TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD, point.x, point.y, None, hwnd, None).0;
        if chosen > 0 { SendMessageW(hwnd, WM_COMMAND, Some(WPARAM(chosen as usize)), Some(LPARAM(0))); }
        menu.detach_menu_subclass_from_hwnd(window.hwnd());
    }
}

type LoginSeen = Rc<Cell<Option<Instant>>>;

pub trait Common: Sized {
    /// 每个网页都要用的参数。
    fn common(self) -> Self;
}
impl Common for WebViewBuilder<'_> {
    fn common(self) -> Self {
        // 测试深色外观用，正式版没有。
        #[cfg(debug_assertions)]
        let this = if std::env::var_os("MAILDOWN_DARK").is_some() { self.with_theme(wry::Theme::Dark) } else { self };
        #[cfg(not(debug_assertions))]
        let this = self;
        this.with_additional_browser_args(ARGS).with_https_scheme(true)
    }
}

pub fn data_dir() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    local.or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("AppData\\Local"))).expect("缺少 LOCALAPPDATA").join("Maildown")
}

/// 一个邮箱的登录数据。所有邮箱共用一套浏览器进程，但各有一份独立的资料。
/// 量过内存：打开两个测试网页时约 210 MB；每个邮箱各开一套浏览器则约 430 MB。
pub fn profile_name(id: Uuid) -> String { id.simple().to_string() }
pub fn engine_dir(dir: &Path) -> PathBuf { dir.join("WebView2") }
pub fn profile_dir(dir: &Path, id: Uuid) -> PathBuf { engine_dir(dir).join("EBWebView").join(profile_name(id)) }

/// 取出 WebView2 返回的文字。
fn text(read: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut raw = PWSTR::null();
    if read(&mut raw).is_err() { return String::new() }
    take_pwstr(raw)
}
fn yes(read: impl FnOnce(*mut BOOL) -> windows::core::Result<()>) -> bool {
    let mut value = BOOL::default();
    read(&mut value).is_ok() && value.as_bool()
}
pub fn address(view: &ICoreWebView2) -> String { text(|p| unsafe { view.Source(p) }) }

/// 浏览器主进程的编号。
pub fn engine(view: &WebView) -> u32 {
    let mut pid = 0;
    let _ = unsafe { view.webview().BrowserProcessId(&mut pid) };
    pid
}

// ---- 邮箱网页 ----

/// 邮箱网页和弹窗都不需要的能力，一律关掉。要在打开网址之前调用，否则第一个网页不受影响。
fn lock_down(view: &ICoreWebView2) -> windows::core::Result<()> {
    unsafe {
        let settings = view.Settings()?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)
    }
}

/// 权限：只有登录途中经过的网站可以连接本机，例如 Okta Verify；别的都拒绝。
/// 登录途中经过了哪些网站，由 `home` 判断并记在这里。
fn guard(view: &ICoreWebView2, home: String, login_seen: LoginSeen, popup: bool) -> windows::core::Result<()> {
    let passed = Rc::new(RefCell::new(HashSet::new()));
    let mut token = 0;
    let sites = passed.clone();
    unsafe {
        view.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |view, args| {
            let (Some(view), Some(args)) = (view, args) else { return Ok(()) };
            let url = text(|p| args.Uri(p));
            let signing_in = login_seen.get().is_some_and(|t| t.elapsed() < LOGIN_GRACE);
            let redirected = !popup && yes(|p| args.IsRedirected(p));
            let from = if popup { String::new() } else { address(&view) };
            if may_reach_device(&url, &home, &from, signing_in || redirected) { sites.borrow_mut().insert(host(&url)); }
            Ok(())
        })), &mut token)?;
        view.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut kind)?;
            let site = text(|p| args.Uri(p));
            let allow = kind == LOOPBACK_NETWORK && site.starts_with("https:") && passed.borrow().contains(&host(&site));
            #[cfg(debug_assertions)]
            println!("PERMISSION {} {} {allow}", kind.0, host(&site));
            // 不记住这次的决定，下次再按当时的情况判断。
            if let Ok(args) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() { args.SetSavesInProfile(false)? }
            args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
        })), &mut token)
    }
}

pub fn prepare_popup(view: &WebView, home: &str, login_seen: &LoginSeen, closed: impl Fn() + 'static) -> windows::core::Result<()> {
    let view = view.webview();
    lock_down(&view)?;
    guard(&view, home.to_owned(), login_seen.clone(), true)?;
    unsafe { view.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { closed(); Ok(()) })), &mut 0) }
}

/// 接上邮箱网页的各种通知。网址要在这之后再打开。
pub fn prepare_mail(view: &WebView, id: Uuid, home: &str, login_seen: &LoginSeen, proxy: &EventLoopProxy<Msg>) -> windows::core::Result<()> {
    shortcuts(view, proxy)?;
    watch_processes(view, Some(id), proxy)?;
    let view = view.webview();
    lock_down(&view)?;
    guard(&view, home.to_owned(), login_seen.clone(), false)?;
    // 没连上时，浏览器会显示自己的错误页。那不是邮箱，不能当成已打开。
    let broken = Rc::new(Cell::new(false));
    let (begun, ended, closed, error) = (proxy.clone(), proxy.clone(), proxy.clone(), broken.clone());
    let mut token = 0;
    unsafe {
        view.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(move |view, args| {
            let (Some(view), Some(args)) = (view, args) else { return Ok(()) };
            error.set(yes(|p| args.IsErrorPage(p)));
            if !error.get() { let _ = begun.send_event(Msg::Page(id, false, address(&view))); }
            Ok(())
        })), &mut token)?;
        view.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |view, _| {
            let Some(view) = view else { return Ok(()) };
            let _ = ended.send_event(if broken.get() { Msg::Failed(id) } else { Msg::Page(id, true, address(&view)) });
            Ok(())
        })), &mut token)?;
        // 邮箱网页要求关掉自己：wry 会把它的窗口拆掉，这里当作没打开，让你决定要不要重新载入。
        view.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { let _ = closed.send_event(Msg::Closed(id)); Ok(()) })), &mut token)
    }
}

/// 网页进程或整个浏览器意外退出。
pub fn watch_processes(view: &WebView, id: Option<Uuid>, proxy: &EventLoopProxy<Msg>) -> windows::core::Result<()> {
    let (proxy, pid) = (proxy.clone(), engine(view));
    unsafe {
        view.webview().add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let msg = match (kind, id) {
                (COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, _) => Msg::EngineGone(pid),
                (COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, Some(id)) => Msg::Crashed(id),
                // 界面自己的网页没了，连同邮箱一起重来。
                (COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, None) => Msg::EngineGone(pid),
                _ => return Ok(()),
            };
            let _ = proxy.send_event(msg);
            Ok(())
        })), &mut 0)
    }
}

/// 清掉一个邮箱的登录数据，再请浏览器删掉整份资料。文件要等浏览器退出后才会消失。
pub fn erase(view: &WebView, done: impl Fn() + 'static) -> windows::core::Result<()> {
    unsafe {
        let profile = view.webview().cast::<ICoreWebView2_13>()?.Profile()?;
        let after = profile.clone();
        profile.cast::<ICoreWebView2Profile2>()?.ClearBrowsingDataAll(&ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
            if result.is_ok() {
                if let Ok(profile) = after.cast::<ICoreWebView2Profile8>() { let _ = profile.Delete(); }
                done();
            }
            Ok(())
        })))
    }
}

// ---- 快捷键 ----

/// 焦点在网页里时，按键不会经过窗口，只能在这里接。名称与菜单项相同。
pub fn shortcuts(view: &WebView, proxy: &EventLoopProxy<Msg>) -> windows::core::Result<()> {
    let proxy = proxy.clone();
    unsafe {
        view.controller().add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut kind, mut key, mut status) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0, COREWEBVIEW2_PHYSICAL_KEY_STATUS::default());
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
            args.PhysicalKeyStatus(&mut status)?;
            if ![COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN].contains(&kind) { return Ok(()) }
            let held = |key: u16| GetKeyState(key.into()) < 0;
            let Some(name) = shortcut(key, held(VK_CONTROL.0), held(VK_SHIFT.0), held(VK_MENU.0)) else { return Ok(()) };
            args.SetHandled(true)?;
            // 按住不放只算一次。
            if !status.WasKeyDown.as_bool() { let _ = proxy.send_event(Msg::Menu(name)); }
            Ok(())
        })), &mut 0)
    }
}

/// 右边的 Alt 在一些键盘上等于 Ctrl + Alt，用来打特殊字符，所以按着 Alt 时不算 Ctrl 快捷键。
fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    const F5: u32 = 0x74;
    const LEFT: u32 = 0x25;
    const BACKSLASH: u32 = 0xdc;
    let name = match (char::from_u32(key)?, ctrl, shift, alt) {
        (c @ '1'..='9', true, false, false) => return Some(c.to_string()),
        ('N', true, true, false) => "new",
        ('H', true, true, false) => "home",
        ('R', true, false, false) => "reload",
        _ => match (key, ctrl, shift, alt) {
            (F5, false, false, false) => "reload",
            (LEFT, false, false, true) => "back",
            (BACKSLASH, true, false, false) => "collapse",
            _ => return None,
        },
    };
    Some(name.to_owned())
}

// ---- 窗口 ----

fn handle(window: &Window) -> HWND { HWND(window.hwnd() as _) }

/// 网页脚本给出的颜色，只认三个 0 到 255 的数字。
pub fn color(answer: &str) -> Option<[u8; 3]> {
    let text: String = serde_json::from_str(answer).ok()?;
    let parts: Vec<u8> = text.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// 弹窗用系统的标题栏，颜色与侧边栏相同，即 style.css 的 --side。
/// Windows 10 不支持，仍用系统的颜色；高对比度模式也不改。
pub fn tint(window: &Window) {
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let size = contrast.cbSize;
    let _ = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, Some((&raw mut contrast).cast()), Default::default()) };
    if contrast.dwFlags.contains(HCF_HIGHCONTRASTON) { return }
    let side = COLORREF(u32::from_le_bytes(if window.theme() == Theme::Dark { [0x26, 0x28, 0x2b, 0] } else { [0xeb, 0xec, 0xee, 0] }));
    let _ = unsafe { DwmSetWindowAttribute(handle(window), DWMWA_CAPTION_COLOR, (&raw const side).cast(), size_of::<COLORREF>() as u32) };
}

/// 主窗口的标题栏由界面自己画，左右两段才能用不同的颜色。边框、阴影和贴边分屏仍是系统的。
pub fn own_title_bar(window: &Window) {
    let window = handle(window);
    unsafe {
        if SetWindowSubclass(window, Some(frame_proc), 1, 0).as_bool() {
            let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

unsafe extern "system" fn frame_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match msg {
            // 系统算好四边以后，把上面的标题栏还给内容。铺满屏幕时，窗口会超出屏幕一个边框，要让开。
            WM_NCCALCSIZE if w.0 != 0 => {
                let area = &raw mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = (*area).top;
                let result = DefSubclassProc(window, msg, w, l);
                let dpi = GetDpiForWindow(window);
                let over = if IsZoomed(window).as_bool() { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } else { 0 };
                (*area).top = top + over;
                result
            }
            // 窗口库以为还有系统标题栏，换到缩放不同的屏幕时会多算一截。用系统建议的大小。
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                let result = DefSubclassProc(window, msg, w, l);
                if !IsZoomed(window).as_bool() { let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
                result
            }
            _ => DefSubclassProc(window, msg, w, l),
        }
    }
}

/// 窗口库算大小时，以为系统标题栏占的高度。
pub fn title_height(window: &Window) -> f64 {
    let window = handle(window);
    let mut r = RECT::default();
    unsafe {
        let (style, ex) = (WINDOW_STYLE(GetWindowLongW(window, GWL_STYLE) as u32), WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32));
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, ex, GetDpiForWindow(window));
    }
    f64::from(-r.top)
}

/// 在这个底色上，白字是否比黑字清楚。
pub fn is_dark([r, g, b]: [u8; 3]) -> bool { 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) < 140_000 }

/// 在别的虚拟桌面上，或被系统藏了起来。
fn cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32) };
    cloaked != 0
}

/// 窗口看得见的边框，不含四周透明的拖动区。
fn frame(window: HWND) -> Option<RECT> {
    let mut frame = RECT::default();
    unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32) }.ok().map(|_| frame)
}

/// 一块屏幕区域，用完自动释放。
struct Area(HRGN);
impl Area {
    fn new(r: &RECT) -> Self { Self(unsafe { CreateRectRgnIndirect(r) }) }
    fn none() -> Self { Self(unsafe { CreateRectRgn(0, 0, 0, 0) }) }
}
impl Drop for Area {
    fn drop(&mut self) { let _ = unsafe { DeleteObject(self.0.into()) }; }
}

/// 这个窗口会不会把后面完全挡住。透明的、形状特别的和悬浮小工具都不算：拿不准时当作没挡住。
fn opaque(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || cloaked(window) { return false }
        let style = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
        if style.contains(WS_EX_TRANSPARENT) || style.contains(WS_EX_TOOLWINDOW) { return false }
        if style.contains(WS_EX_LAYERED) {
            let (mut alpha, mut flags) = (0, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
            if GetLayeredWindowAttributes(window, None::<*mut COLORREF>, Some(&mut alpha), Some(&mut flags)).is_err() || flags != LWA_ALPHA || alpha != 255 { return false }
        }
        GetWindowRgnBox(window, &mut RECT::default()) == RGN_ERROR
    }
}

/// 窗口在屏幕内的部分，被前面的窗口完全挡住。
fn covered(window: HWND) -> bool {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, screen: *mut RECT, all: LPARAM) -> BOOL {
        unsafe {
            let all = HRGN(all.0 as _);
            CombineRgn(Some(all), Some(all), Some(Area::new(&*screen).0), RGN_OR);
        }
        true.into()
    }
    let Some(own) = frame(window) else { return false };
    let (left, screens) = (Area::new(&own), Area::none());
    unsafe {
        if !EnumDisplayMonitors(None, None, Some(add), LPARAM(screens.0.0 as _)).as_bool() { return false }
        if CombineRgn(Some(left.0), Some(left.0), Some(screens.0), RGN_AND) == NULLREGION { return true }
        // 从后往前，逐个减去前面的窗口。
        let mut above = window;
        while let Ok(next) = GetWindow(above, GW_HWNDPREV) {
            above = next;
            if !opaque(above) { continue }
            let Some(r) = frame(above) else { continue };
            if CombineRgn(Some(left.0), Some(left.0), Some(Area::new(&r).0), RGN_DIFF) == NULLREGION { return true }
        }
    }
    false
}

/// 窗口没有最小化，不在别的虚拟桌面上，没有被别的窗口完全挡住，也没有锁屏。
pub fn visible(window: &Window) -> bool {
    let window = handle(window);
    unsafe {
        if IsIconic(window).as_bool() || cloaked(window) || covered(window) { return false }
        // 锁屏时打不开当前桌面。
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => { let _ = CloseDesktop(desktop); true }
            Err(_) => false,
        }
    }
}

/// 正在用这个软件，包括它的弹窗。焦点在网页里时，窗口自己会以为失去了焦点，所以直接问系统。
pub fn in_front() -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

pub fn close(window: &Window) { let _ = unsafe { PostMessageW(Some(handle(window)), WM_CLOSE, WPARAM(0), LPARAM(0)) }; }

/// 窗口移动后要告诉网页，否则下拉菜单会出现在原来的位置。
pub fn moved(view: &WebView) { let _ = unsafe { view.controller().NotifyParentWindowPositionChanged() }; }

/// 内存占用超过九成，算作紧张。
pub fn memory_pressed() -> bool {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() && status.dwMemoryLoad >= 90
}

/// 随程序打包的图标，编号 1 由 build.rs 写入。
pub fn icon() -> Option<Icon> { Icon::from_resource(1, None).ok() }

pub fn message(title: &str, body: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(body), &HSTRING::from(title), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

pub fn about(window: &Window, zh: bool) {
    let body = format!("Maildown {}\n{}", env!("CARGO_PKG_VERSION"), if zh { "MIT 许可" } else { "MIT License" });
    unsafe { MessageBoxW(Some(handle(window)), &HSTRING::from(body), &HSTRING::from(if zh { "关于 Maildown" } else { "About Maildown" }), MB_OK) };
}

/// 有没写完的内容或正在下载时，问一句要不要退出。默认是不退出。
pub fn confirm_leaving(window: &Window, zh: bool) -> bool {
    let body = if zh { "有没写完的内容，或有文件正在下载。现在退出可能会丢失。\n\n仍要退出吗？" }
        else { "You have an unfinished message or a download in progress. It may be lost if you exit now.\n\nExit anyway?" };
    unsafe { MessageBoxW(Some(handle(window)), &HSTRING::from(body), w!("Maildown"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
}

/// 已经开着一个时，把它的窗口叫到前面。两个一起开会互相覆盖设置。
pub fn already_running() -> bool {
    unsafe {
        let name = MUTEX.to_owned();
        // 测试时按资料夹区分，几组测试才能同时跑。
        #[cfg(debug_assertions)]
        let name = name + &data_dir().display().to_string().replace('\\', "/");
        // 不关闭它：到软件退出时才放手。
        if CreateMutexW(None, false, &HSTRING::from(name)).is_err() || GetLastError() != ERROR_ALREADY_EXISTS { return false }
        if let Ok(window) = FindWindowW(None, w!("Maildown")) {
            if IsIconic(window).as_bool() { let _ = ShowWindow(window, SW_RESTORE); }
            let _ = SetForegroundWindow(window);
        }
        true
    }
}

/// Windows 10 有可能没装 WebView2。这时说明原因，并打开微软的下载页。
pub fn engine_missing(zh: bool) -> bool {
    if wry::webview_version().is_ok() { return false }
    message("Maildown", if zh { "这台电脑缺少微软的 WebView2。点“确定”打开下载页，装好后再打开 Maildown。" }
        else { "This PC doesn’t have Microsoft WebView2. Choose OK to open its download page, install it, then open Maildown again." });
    open("https://developer.microsoft.com/microsoft-edge/webview2/");
    true
}

// ---- 系统 ----

pub fn is_chinese() -> bool {
    // 低 10 位是语言，4 是中文。
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 4 }
}

/// 交给默认浏览器或邮件软件。网址直接交给系统，不经过命令行。
pub fn open(url: &str) { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) }; }

/// Windows 自带的 curl，不弹出黑色窗口。
pub fn curl() -> Command {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    let mut command = Command::new(windows.join("System32\\curl.exe"));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub fn browser() -> Option<PathBuf> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    ["Google\\Chrome\\Application\\chrome.exe", "Microsoft\\Edge\\Application\\msedge.exe", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"].iter()
        .flat_map(|app| roots.iter().map(move |root| root.join(app))).find(|p| p.is_file())
}

/// 浏览器运行时独占着这个文件，退出时删掉。
pub fn browser_running(profile: &Path) -> bool {
    let lock = profile.join("lockfile");
    lock.exists() && std::fs::remove_file(lock).is_err()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_colors_are_accepted() {
        assert_eq!(color("\"15,108,189\""), Some([15, 108, 189]));
        for answer in ["", "null", "\"\"", "\"1,2\"", "\"1,2,3,4\"", "\"1,2,256\"", "\"red\"", "[1,2,3]"] { assert_eq!(color(answer), None, "{answer}") }
        assert!(is_dark([15, 108, 189]) && is_dark([0x26, 0x28, 0x2b]) && !is_dark([0xeb, 0xec, 0xee]));
    }

    #[test]
    fn shortcuts_follow_windows_habits() {
        let name = |key, ctrl, shift, alt| shortcut(key, ctrl, shift, alt).unwrap_or_default();
        assert_eq!(name('3' as u32, true, false, false), "3");
        assert_eq!(name('N' as u32, true, true, false), "new");
        assert_eq!(name(0x74, false, false, false), "reload");
        assert_eq!(name(0x25, false, false, true), "back");
        assert_eq!(name(0xdc, true, false, false), "collapse");
        // AltGr、单个字母和网页自己的快捷键都不抢。
        for (key, ctrl, shift, alt) in [('3' as u32, true, false, true), ('N' as u32, true, false, false), ('3' as u32, false, false, false), ('C' as u32, true, false, false)] {
            assert_eq!(name(key, ctrl, shift, alt), "");
        }
    }
}
