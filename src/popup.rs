//! 网页弹出的窗口：写信、登录。标题始终以当前域名开头；外部链接交给默认浏览器。
#![cfg_attr(feature = "chromium", allow(dead_code))]
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Instant,
};

use tao::{
    dpi::LogicalSize,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder, WindowId},
};
use uuid::Uuid;
use wry::{NewWindowFeatures, NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};
#[cfg(not(windows))]
use wry::PermissionResponse;

use crate::{
    LOGIN_GRACE, Msg, open_outside,
    sites::{Place, host, place, popup_stays},
};

type LoginSeen = Rc<Cell<Option<Instant>>>;
type Handler = Box<dyn Fn(String, NewWindowFeatures) -> NewWindowResponse>;

#[derive(Clone)]
pub enum PopupEvent { Title(String), Arrived(String), Close }

struct Popup {
    mailbox: Uuid,
    home: String,
    login_seen: LoginSeen,
    place: Option<Place>,
    site: String,
    title: String,
    // 网页先于窗口释放。
    view: WebView,
    window: Window,
}

#[derive(Clone)]
pub struct Popups {
    open: Rc<RefCell<HashMap<WindowId, Popup>>>,
    target: EventLoopWindowTarget<Msg>,
    proxy: EventLoopProxy<Msg>,
    #[cfg_attr(windows, allow(dead_code))]
    agent: String,
}

fn signing_in(seen: &LoginSeen) -> bool { seen.get().is_some_and(|t| t.elapsed() < LOGIN_GRACE) }

impl Popups {
    pub fn new(target: EventLoopWindowTarget<Msg>, proxy: EventLoopProxy<Msg>, agent: String) -> Self {
        Self { open: Rc::default(), target, proxy, agent }
    }

    /// 某个邮箱的网页要求开新窗口时怎么办。
    pub fn handler(&self, mailbox: Uuid, home: String, login_seen: LoginSeen) -> Handler {
        let popups = self.clone();
        Box::new(move |url, features| {
            // 学校和公司的登录页自己弹出的窗口，例如二次验证，也要留下，否则登录无法完成。
            #[cfg(windows)]
            let from_sign_in = {
                let opener = crate::win::address(&features.opener.webview);
                !host(&opener).is_empty() && place(&opener, &home) != Place::Mail && (url.is_empty() || url == "about:blank" || url.starts_with("https:")
                    // 测试用的登录页在本机，没有 https。
                    || cfg!(debug_assertions) && url.starts_with("http://localhost:"))
            };
            #[cfg(not(windows))]
            let from_sign_in = false;
            if !from_sign_in && !popup_stays(&url, &home) { open_outside(&url); return NewWindowResponse::Deny }
            popups.create(mailbox, &home, &login_seen, features, from_sign_in).unwrap_or_else(|e| { eprintln!("弹窗：{e}"); NewWindowResponse::Deny })
        })
    }

    fn create(&self, mailbox: Uuid, home: &str, login_seen: &LoginSeen, features: NewWindowFeatures, from_sign_in: bool) -> Result<NewWindowResponse, Box<dyn std::error::Error>> {
        let size = features.size.map_or(LogicalSize::new(900.0, 700.0), |s| LogicalSize::new(s.width.max(420.0), s.height.max(320.0)));
        let window = WindowBuilder::new().with_title("Maildown").with_inner_size(size);
        #[cfg(windows)]
        let window = window.with_window_icon(crate::win::icon());
        let window = window.build(&self.target)?;
        #[cfg(windows)]
        crate::win::tint(&window);
        let id = window.id();
        let send = |event: fn(String) -> PopupEvent| { let proxy = self.proxy.clone(); move |text: String| { let _ = proxy.send_event(Msg::Popup(id, event(text))); } };
        let (titled, arrived) = (send(PopupEvent::Title), send(PopupEvent::Arrived));
        let (proxy, seen, base, blank) = (self.proxy.clone(), login_seen.clone(), home.to_owned(), Cell::new(!from_sign_in));
        #[cfg(windows)]
        let builder = {
            use {crate::win::Common, wry::WebViewBuilderExtWindows};
            // 与打开它的网页用同一份登录数据。
            WebViewBuilder::new().common().with_environment(features.opener.environment.clone()).with_profile_name(crate::win::profile_name(mailbox))
                .with_initialization_script_for_main_only(crate::win::NO_HANDLERS, false)
        };
        #[cfg(not(windows))]
        let builder = WebViewBuilder::new().with_user_agent(&self.agent).with_permission_handler(|_| PermissionResponse::Deny);
        let builder = builder
            .with_hotkeys_zoom(true)
            .with_devtools(false)
            .with_navigation_handler(move |url| {
                let web = url.starts_with("http:") || url.starts_with("https:");
                if !web {
                    let inside = ["about:", "blob:", "data:"].iter().any(|p| url.starts_with(p));
                    if !inside { open_outside(&url) }
                    return inside;
                }
                let here = place(&url, &base);
                if here == Place::Login { seen.set(Some(Instant::now())) }
                // 先开空白窗口、再跳去别的网站，是网页打开外部链接的常见做法。
                if blank.replace(false) && here == Place::Elsewhere && !signing_in(&seen) {
                    open_outside(&url);
                    let _ = proxy.send_event(Msg::Popup(id, PopupEvent::Close));
                    return false;
                }
                true
            })
            .with_new_window_req_handler(self.handler(mailbox, home.to_owned(), login_seen.clone()))
            .with_document_title_changed_handler(titled)
            .with_on_page_load_handler(move |event, url| if matches!(event, PageLoadEvent::Started) { arrived(url) });
        #[cfg(target_os = "macos")]
        let (view, response) = {
            use wry::{WebViewBuilderExtMacos, WebViewExtMacOS};
            let view = builder.with_webview_configuration(features.opener.target_configuration).build(&window)?;
            let native = view.webview();
            // WryWebView 是 WKWebView 的子类。
            (view, NewWindowResponse::Create { webview: native.into_super() })
        };
        #[cfg(target_os = "linux")]
        let (view, response) = {
            use tao::platform::unix::WindowExtUnix;
            use gtk::prelude::WidgetExt;
            use wry::{WebViewBuilderExtUnix, WebViewExtUnix};
            let view = builder.with_related_view(features.opener.webview).build_gtk(window.default_vbox().ok_or("没有容器")?)?;
            let (native, proxy) = (view.webview(), self.proxy.clone());
            // wry 在网页要求关闭时会先销毁它，所以监听销毁。
            native.connect_destroy(move |_| { let _ = proxy.send_event(Msg::Popup(id, PopupEvent::Close)); });
            (view, NewWindowResponse::Create { webview: native })
        };
        #[cfg(windows)]
        let (view, response) = {
            use wry::WebViewExtWindows;
            let view = builder.build(&window)?;
            let proxy = self.proxy.clone();
            crate::win::prepare_popup(&view, home, login_seen, move || { let _ = proxy.send_event(Msg::Popup(id, PopupEvent::Close)); })?;
            let native = view.webview();
            (view, NewWindowResponse::Create { webview: native })
        };
        self.open.borrow_mut().insert(id, Popup {
            mailbox, home: home.to_owned(), login_seen: login_seen.clone(), place: None, site: String::new(), title: String::new(), view, window,
        });
        Ok(response)
    }

    pub fn handle(&self, id: WindowId, event: PopupEvent) {
        let mut open = self.open.borrow_mut();
        let Some(popup) = open.get_mut(&id) else { return };
        match event {
            PopupEvent::Close => { let closed = open.remove(&id); drop(open); drop(closed); return }
            PopupEvent::Title(title) => popup.title = title,
            PopupEvent::Arrived(url) => {
                if host(&url).is_empty() { return }
                let now = place(&url, &popup.home);
                if now == Place::Elsewhere && popup.place == Some(Place::Mail) && !signing_in(&popup.login_seen) {
                    open_outside(&url);
                    if popup.view.can_go_back().unwrap_or(false) { let _ = popup.view.go_back(); return }
                    let closed = open.remove(&id);
                    drop(open);
                    drop(closed);
                    return;
                }
                popup.place = Some(now);
                popup.site = host(&url);
            }
        }
        let title = match (popup.site.as_str(), popup.title.as_str()) {
            ("", _) => "Maildown".to_owned(),
            (site, "") => site.to_owned(),
            (site, title) => format!("{site} — {title}"),
        };
        popup.window.set_title(&title);
        #[cfg(debug_assertions)]
        println!("POPUP {title}");
    }

    /// 系统切换了深浅色。
    #[cfg(windows)]
    pub fn tint(&self) { for p in self.open.borrow().values() { crate::win::tint(&p.window) } }
    pub fn close(&self, id: WindowId) { self.handle(id, PopupEvent::Close) }
    #[cfg(debug_assertions)]
    pub fn count(&self) -> usize { self.open.borrow().len() }
    pub fn any(&self, mailbox: Uuid) -> bool { self.open.borrow().values().any(|p| p.mailbox == mailbox) }
    pub fn close_all(&self, mailbox: Uuid) { self.close_where(|p| p.mailbox == mailbox) }

    /// 问每个弹窗有没有没写完的内容，返回问了几个。
    #[cfg(windows)]
    pub fn ask(&self, reply: impl Fn(String) + Clone + Send + 'static) -> usize {
        let open = self.open.borrow();
        let asked = open.values().filter_map(|p| Some((p, crate::question(p.place)?)));
        asked.map(|(p, script)| if p.view.evaluate_script_with_callback(&script, reply.clone()).is_err() { reply(String::new()) }).count()
    }

    /// 网页自己调用了 window.close()。
    #[cfg(target_os = "macos")]
    pub fn close_view(&self, view: usize) { self.close_where(|p| crate::mac::address(&p.view) == view) }

    fn close_where(&self, matches: impl Fn(&Popup) -> bool) {
        let ids: Vec<WindowId> = self.open.borrow().iter().filter(|(_, p)| matches(p)).map(|(id, _)| *id).collect();
        for id in ids { self.close(id) }
    }
}
