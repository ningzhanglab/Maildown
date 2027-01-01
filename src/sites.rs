//! 网址归类：纯函数，便于单独测试。

const MAIL_HOSTS: &[&str] = &[
    "outlook.office.com", "outlook.office365.com", "outlook.cloud.microsoft", "outlook.live.com", "mail.google.com",
];
const LOGIN_HOSTS: &[&str] = &[
    "login.microsoftonline.com", "login.microsoft.com", "login.live.com", "login.windows.net", "accounts.google.com",
];
/// 退出登录或验证身份时会经过的官方页面。
const NEAR_HOSTS: &[&str] = &[
    "www.microsoft.com", "account.microsoft.com", "account.live.com", "mysignins.microsoft.com", "www.office.com",
    "www.google.com", "workspace.google.com", "myaccount.google.com",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { Mail, Login, Near, Elsewhere }

pub fn host(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

/// 网址相对于某个邮箱（起始网址为 `home`）属于哪一类。
pub fn place(url: &str, home: &str) -> Place {
    let (h, home) = (host(url), host(home));
    if MAIL_HOSTS.contains(&h.as_str()) || (!h.is_empty() && h == home) { return Place::Mail }
    if LOGIN_HOSTS.contains(&h.as_str()) { return Place::Login }
    // 自定义邮箱同一机构的其他网站，例如 mail.example.edu 与 sso.example.edu。
    let sibling = !MAIL_HOSTS.contains(&home.as_str())
        && home.split_once('.').is_some_and(|(_, parent)| parent.contains('.') && (h == parent || h.ends_with(&format!(".{parent}"))));
    if sibling || NEAR_HOSTS.contains(&h.as_str()) { Place::Near } else { Place::Elsewhere }
}

/// 学校和公司常用的登录服务。
const SIGN_IN_SERVICES: &[&str] = &[
    "okta.com", "oktapreview.com", "okta-emea.com", "onelogin.com", "duosecurity.com", "pingone.com", "pingidentity.com",
    "auth0.com", "jumpcloud.com", "rippling.com", "b2clogin.com", "ciamlogin.com",
];

/// 看起来是学校或公司的登录页，例如 `sso.example.edu`、`example.okta.com` 或 `example.edu/adfs/ls`。
/// 只用来决定从邮箱跳过去时要不要留在原处，不代表它可信：顶部会一直显示它的域名。
pub fn looks_like_sign_in(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else { return false };
    let Some(host) = url.host_str().filter(|_| url.scheme() == "https") else { return false };
    let label = host.split('.').next().unwrap_or_default();
    SIGN_IN_SERVICES.iter().any(|s| host.strip_suffix(s).is_some_and(|rest| rest.ends_with('.')))
        || ["sso", "login", "signin", "signon", "logon", "weblogin", "idp", "adfs", "sts", "auth", "shibboleth", "shib", "cas"].contains(&label)
        || ["/adfs/", "/idp/", "/cas/", "/saml", "/simplesaml/", "/shibboleth"].iter().any(|p| url.path().to_ascii_lowercase().starts_with(p))
}

/// 从 `from` 去 `url` 时，这个网站能不能连接本机的验证软件，例如 Okta Verify。只放行登录途中经过的网站。
/// `signing_in` 表示刚经过登录网站，或是被别的网站转过来的。
#[cfg(any(windows, test))]
pub fn may_reach_device(url: &str, home: &str, from: &str, signing_in: bool) -> bool {
    let past_mail = !host(from).is_empty() && place(from, home) != Place::Mail;
    url.starts_with("https:") && place(url, home) != Place::Mail && (signing_in || past_mail || looks_like_sign_in(url))
}

/// 弹窗是否留在软件里。
pub fn popup_stays(url: &str, home: &str) -> bool {
    url.is_empty() || url == "about:blank" || matches!(place(url, home), Place::Mail | Place::Login)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_are_sorted_by_purpose() {
        let outlook = "https://outlook.office.com/mail/";
        assert_eq!(place("https://outlook.office365.com/x", outlook), Place::Mail);
        assert_eq!(place("https://login.microsoftonline.com/x", outlook), Place::Login);
        assert_eq!(place("https://www.microsoft.com/", outlook), Place::Near);
        assert_eq!(place("https://login.microsoftonline.com.evil.example/", outlook), Place::Elsewhere);
        assert_eq!(place("https://forms.office.com/", outlook), Place::Elsewhere);
        let school = "https://mail.example.edu/";
        assert_eq!(place("https://sso.example.edu/", school), Place::Near);
        assert_eq!(place("https://badexample.edu/", school), Place::Elsewhere);
        for url in ["https://sso.example.edu/x", "https://example.okta.com/app", "https://example.edu/adfs/ls/?a=1", "https://example.edu/idp/profile"] { assert!(looks_like_sign_in(url), "{url}") }
        for url in ["http://sso.example.edu/", "https://okta.com.evil.example/", "https://notokta.com/", "https://www.example.edu/news/sso", "https://forms.office.com/"] { assert!(!looks_like_sign_in(url), "{url}") }
        let okta = "https://example.okta.com/app";
        assert!(may_reach_device(okta, outlook, "", false) && may_reach_device("https://www.example.edu/", outlook, okta, false));
        assert!(may_reach_device("https://www.example.edu/", outlook, "", true));
        assert!(!may_reach_device("https://www.example.com/", outlook, outlook, false) && !may_reach_device("http://sso.example.edu/", outlook, okta, true));
        assert!(!may_reach_device(outlook, outlook, okta, true));
        assert!(popup_stays("about:blank", outlook) && !popup_stays("https://docs.google.com/", outlook));
    }
}
