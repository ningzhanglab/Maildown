//! wry 没有转发的两个系统通知：网页没连上，以及网页要求关闭自己的窗口。
//!
//! 做法是给 wry 的代理类补上对应方法。系统在设置代理时就会记下它支持哪些方法，
//! 所以必须在创建界面之后、创建任何邮箱网页之前调用 `install`。
use std::cell::OnceCell;

use objc2::{
    ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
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
