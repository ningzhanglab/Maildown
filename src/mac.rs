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

/// 网页创建后的两项设置。
///
/// 一、从窗口取下来时不暂停，否则网站没法自动保存草稿。
///
/// 二、不保留后退用的旧页面，登录时经过的网站就不会一直占着内存。后退仍可用，只是会重新载入。
///
/// 第二个开关不在苹果的公开接口里，所以先确认系统支持，不支持就跳过。
pub fn prepare(view: &WebView) {
    let view = view.webview();
    unsafe {
        let configuration: Retained<AnyObject> = msg_send![&*view, configuration];
        let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
        // WKInactiveSchedulingPolicyNone
        if responds(&preferences, sel!(setInactiveSchedulingPolicy:)) { let _: () = msg_send![&*preferences, setInactiveSchedulingPolicy: 2_isize]; }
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

fn parent(view: &WebView) -> Option<Retained<AnyObject>> { unsafe { msg_send![&*view.webview(), superview] } }

/// 把网页从窗口里取下来，它会继续运行。已经取下的返回 `false`。
pub fn take_out(view: &WebView) -> bool {
    if parent(view).is_none() { return false }
    unsafe { let _: () = msg_send![&*view.webview(), removeFromSuperview]; }
    true
}

/// 放回窗口，在界面的上层。
pub fn put_back(view: &WebView, ui: &WebView) {
    if parent(view).is_some() { return }
    if let Some(window) = parent(ui) { unsafe { let _: () = msg_send![&*window, addSubview: &*view.webview()]; } }
}
