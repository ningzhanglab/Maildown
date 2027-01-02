//! wry 没有转发的两个系统通知：网页没连上，以及网页要求关闭自己的窗口。
//!
//! 做法是给 wry 的代理类补上对应方法。系统在设置代理时就会记下它支持哪些方法，
//! 所以必须在创建界面之后、创建任何邮箱网页之前调用 `install`。
use std::{cell::OnceCell, ffi::{c_char, c_int, c_void}};

use objc2::{
    ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use tao::{platform::macos::WindowExtMacOS, window::Window};
use wry::{WebView, WebViewExtMacOS};

#[derive(Clone)]
pub enum Notice { Failed, Closed }

thread_local! { static REPORT: OnceCell<Box<dyn Fn(usize, Notice)>> = const { OnceCell::new() }; }

/// 用来认出是哪个网页。
pub fn address(view: &WebView) -> usize { Retained::as_ptr(&view.webview()) as usize }

fn report(view: *mut AnyObject, notice: Notice) {
    REPORT.with(|r| if let Some(send) = r.get() { send(view as usize, notice) });
}

extern "C-unwind" fn did_fail(_: *mut AnyObject, _: Sel, view: *mut AnyObject, _: *mut AnyObject, error: *mut AnyObject) {
    let code: isize = if error.is_null() { 0 } else { unsafe { msg_send![error, code] } };
    // -999 已取消；102 被我们拦下或转为下载；204 交给插件处理。都不是断网。
    if ![-999, 102, 204].contains(&code) { report(view, Notice::Failed) }
}

extern "C-unwind" fn did_close(_: *mut AnyObject, _: Sel, view: *mut AnyObject) { report(view, Notice::Closed) }

pub fn install(ui: &WebView, send: impl Fn(usize, Notice) + 'static) {
    REPORT.with(|r| { let _ = r.set(Box::new(send)); });
    let view = ui.webview();
    // SAFETY: 两个方法的参数与类型编码一致，且只在主线程调用；类已由界面的网页注册。
    unsafe {
        let navigation: Option<Retained<AnyObject>> = msg_send![&*view, navigationDelegate];
        let window: Option<Retained<AnyObject>> = msg_send![&*view, UIDelegate];
        let add = |target: Option<Retained<AnyObject>>, name: Sel, imp: Imp, types: &std::ffi::CStr| {
            let Some(target) = target else { return };
            let class: *const AnyClass = target.class();
            if !ffi::class_addMethod(class.cast_mut(), name, imp, types.as_ptr()).as_bool() { eprintln!("未能添加 {name:?}") }
        };
        let fail: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject, *mut AnyObject) = did_fail;
        let close: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) = did_close;
        add(navigation, sel!(webView:didFailProvisionalNavigation:withError:), std::mem::transmute::<_, Imp>(fail), c"v@:@@@");
        add(window, sel!(webViewDidClose:), std::mem::transmute::<_, Imp>(close), c"v@:@");
    }
}

/// 不保留后退用的旧页面，登录时经过的网站就不会一直占着内存。后退仍可用，只是会重新载入。
///
/// 这个开关不在苹果的公开接口里，所以先确认系统支持，不支持就跳过。
#[cfg_attr(feature = "chromium", allow(dead_code))]
pub fn forget_pages(view: &WebView) {
    let view = view.webview();
    unsafe {
        let configuration: Retained<AnyObject> = msg_send![&*view, configuration];
        let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
        let set = sel!(_setUsesPageCache:);
        if responds(&preferences, set) { let _: () = msg_send![&*preferences, _setUsesPageCache: false]; }
    }
}

/// 立即结束网页，不等系统慢慢回收。同样不是公开接口，不支持就跳过。
pub fn close(view: &WebView) {
    let view = view.webview();
    unsafe { if responds(&view, sel!(_close)) { let _: () = msg_send![&*view, _close]; } }
}

fn responds(object: &AnyObject, selector: Sel) -> bool {
    unsafe { msg_send![object, respondsToSelector: selector] }
}

/// 窗口至少露出一部分。最小化、被完全挡住、锁屏时为否。
pub fn visible(window: &Window) -> bool {
    let window = window.ns_window().cast::<AnyObject>();
    // NSWindowOcclusionStateVisible
    let state: usize = unsafe { msg_send![window, occlusionState] };
    state & (1 << 1) != 0
}

unsafe extern "C" {
    fn sysctlbyname(name: *const c_char, old: *mut c_void, old_len: *mut usize, new: *mut c_void, new_len: usize) -> c_int;
}

/// 现在用的是不是这个软件。关掉窗口后，切到别的软件之前仍然算。
#[cfg(feature = "chromium")]
pub fn in_front() -> bool {
    unsafe {
        let app: Retained<AnyObject> = msg_send![objc2::class!(NSApplication), sharedApplication];
        msg_send![&*app, isActive]
    }
}

/// 结束 Chromium 留下的辅助进程。平常它们随软件退出；原地重新启动时进程编号不变，它们会以为软件还在。
#[cfg(feature = "chromium")]
pub fn end_helpers() {
    unsafe extern "C" {
        fn getpid() -> c_int;
        fn proc_listchildpids(parent: c_int, buffer: *mut c_void, size: c_int) -> c_int;
        fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
        fn kill(pid: c_int, signal: c_int) -> c_int;
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    }
    const KILL: c_int = 9;
    const NO_WAIT: c_int = 1;
    let Some(ours) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.parent()?.join("Frameworks"))) else { return };
    let mut children = [0 as c_int; 256];
    let mut status = 0;
    unsafe {
        let count = proc_listchildpids(getpid(), children.as_mut_ptr().cast(), size_of_val(&children) as c_int);
        for pid in children.into_iter().take(count.max(0) as usize).filter(|pid| *pid > 0) {
            // 已经结束的，收掉就好。
            if waitpid(pid, &mut status, NO_WAIT) == pid { continue }
            let mut path = [0u8; 4096];
            let length = proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32).max(0) as usize;
            // 只结束软件自己带的辅助程序，不碰你打开的浏览器。
            if std::path::Path::new(&*String::from_utf8_lossy(&path[..length])).starts_with(&ours) && kill(pid, KILL) == 0 { waitpid(pid, &mut status, 0); }
        }
    }
}

/// 让系统记住窗口的位置，退出后再打开还在原处。
#[cfg(feature = "chromium")]
pub fn keep_position(window: &Window) {
    unsafe {
        let name: Retained<AnyObject> = msg_send![objc2::class!(NSString), stringWithUTF8String: c"main".as_ptr()];
        let _: bool = msg_send![window.ns_window().cast::<AnyObject>(), setFrameAutosaveName: &*name];
    }
}

/// 系统自己判断的内存压力：1 正常，2 偏紧，4 严重。
pub fn memory_pressed() -> bool {
    let (mut level, mut size) = (0 as c_int, size_of::<c_int>());
    let read = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), (&raw mut level).cast(), &mut size, std::ptr::null_mut(), 0) };
    read == 0 && level >= 2
}
