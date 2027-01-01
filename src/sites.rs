//! 网址归类与未读数识别：纯函数，便于单独测试。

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

/// 从网页标题读未读数。`None` 表示现在不在收件箱，应保留原来的数字。
pub fn unread(kind: &str, url: &str, title: &str) -> Option<u64> {
    let parsed = url::Url::parse(url).ok()?;
    let in_inbox = match kind {
        "gmail" => parsed.host_str() == Some("mail.google.com") && matches!(parsed.fragment(), None | Some("" | "inbox")),
        "work" | "outlook" => MAIL_HOSTS.contains(&parsed.host_str()?) && !parsed.path().contains("/id/"),
        _ => true,
    };
    if !in_inbox { return None }
    // 只看第一段：“收件箱 (3) - 地址 - Gmail”。
    let first = title.split(" - ").next().unwrap_or("").trim();
    if let Some(rest) = first.strip_prefix('(') { return Some(number(rest.split_once(')').map_or("", |(n, _)| n))) }
    let Some((label, rest)) = first.split_once(['(', '（']) else { return Some(0) };
    let inbox = ["inbox", "收件箱", "收件匣", "受信トレイ", "받은편지함", "posteingang", "boîte de réception", "recibidos", "bandeja de entrada"];
    if !inbox.contains(&label.trim().to_lowercase().as_str()) { return Some(0) }
    Some(number(rest.trim_end_matches([')', '）'])))
}

fn number(text: &str) -> u64 {
    let digits: String = text.chars().filter(|c| *c != ',').collect();
    if digits.chars().all(|c| c.is_ascii_digit()) { digits.parse().unwrap_or(0) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_subjects_are_not_unread_counts() {
        let gmail = |hash: &str, title: &str| unread("gmail", &format!("https://mail.google.com/mail/u/0/{hash}"), title);
        assert_eq!(gmail("#inbox", "Inbox (3) - me@example.com - Gmail"), Some(3));
        assert_eq!(gmail("#inbox", "收件箱 (1,234) - me@example.com - Gmail"), Some(1234));
        assert_eq!(gmail("#inbox", "Inbox - me@example.com - Gmail"), Some(0));
        assert_eq!(gmail("#inbox/FMfcgz", "Budget (2026) - me@example.com - Gmail"), None);
        // 网址比标题更新得慢时也不能误报。
        assert_eq!(gmail("#inbox", "Budget (2026) - me@example.com - Gmail"), Some(0));
        assert_eq!(unread("work", "https://outlook.office.com/mail/inbox/id/AAQk", "(5) Mail"), None);
        assert_eq!(unread("work", "https://outlook.office.com/mail/", "Mail - Name - Outlook"), Some(0));
        assert_eq!(unread("custom", "https://mail.example.com/", "(7) Webmail"), Some(7));
        assert_eq!(unread("custom", "https://mail.example.com/", "Report (2026)"), Some(0));
    }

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
