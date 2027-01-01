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
        assert!(popup_stays("about:blank", outlook) && !popup_stays("https://docs.google.com/", outlook));
    }
}
