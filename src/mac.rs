//! wry 和 tao 没有转发的系统通知：网页没连上，网页要求关闭自己的窗口，以及从程序坞等处退出。
//!
//! 做法是给 wry 的代理类补上对应方法。系统在设置代理时就会记下它支持哪些方法，
//! 所以必须在创建界面之后、创建任何邮箱网页之前调用 `install`。
use std::{cell::{Cell, OnceCell}, ffi::{c_char, c_int, c_void}};

use objc2::{
    ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use tao::{platform::macos::WindowExtMacOS, window::Window};
use wry::{WebView, WebViewExtMacOS};

#[derive(Clone)]
pub enum Notice { Failed, Closed, Quit }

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

thread_local! { static MAY_QUIT: Cell<bool> = const { Cell::new(false) }; }
pub fn allow_quit() { MAY_QUIT.set(true) }

/// 系统要求退出。先拦下来检查，没问题再自己退出。
extern "C-unwind" fn should_quit(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    const CANCEL: usize = 0;
    const NOW: usize = 1;
    if MAY_QUIT.get() || shutting_down() { return NOW }
    report(std::ptr::null_mut(), Notice::Quit);
    CANCEL
}

/// 是否因为注销、重启或关机而退出。这时拦下来会打断关机，所以不拦。
fn shutting_down() -> bool {
    let Some(class) = AnyClass::get(c"NSAppleEventManager") else { return false };
    unsafe {
        let manager: Option<Retained<AnyObject>> = msg_send![class, sharedAppleEventManager];
        let event: Option<Retained<AnyObject>> = manager.and_then(|m| msg_send![&*m, currentAppleEvent]);
        // kAEQuitReason，只有注销、重启和关机时才有。
        let reason: Option<Retained<AnyObject>> = event.and_then(|e| msg_send![&*e, attributeDescriptorForKeyword: u32::from_be_bytes(*b"why?")]);
        reason.is_some()
    }
}

pub fn install(ui: &WebView, send: impl Fn(usize, Notice) + 'static) {
    REPORT.with(|r| { let _ = r.set(Box::new(send)); });
    let view = ui.webview();
    // SAFETY: 这些方法的参数与类型编码一致，且只在主线程调用；类已由界面的网页注册。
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
        let quit: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize = should_quit;
        let app: Option<Retained<AnyObject>> = AnyClass::get(c"NSApplication").and_then(|class| msg_send![class, sharedApplication]);
        let delegate: Option<Retained<AnyObject>> = app.and_then(|app| msg_send![&*app, delegate]);
        add(delegate, sel!(applicationShouldTerminate:), std::mem::transmute::<_, Imp>(quit), c"Q@:@");
    }
}

/// 不保留后退用的旧页面，登录时经过的网站就不会一直占着内存。后退仍可用，只是会重新载入。
///
/// 这个开关不在苹果的公开接口里，所以先确认系统支持，不支持就跳过。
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

/// 系统自己判断的内存压力：1 正常，2 偏紧，4 严重。
pub fn memory_pressed() -> bool {
    let (mut level, mut size) = (0 as c_int, size_of::<c_int>());
    let read = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), (&raw mut level).cast(), &mut size, std::ptr::null_mut(), 0) };
    read == 0 && level >= 2
}
