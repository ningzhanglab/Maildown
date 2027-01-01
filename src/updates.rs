//! 检查有没有新版本。只问 GitHub 最新的版本号，不下载也不安装。
use std::{process::Command, time::{SystemTime, UNIX_EPOCH}};

const RELEASES: &str = "https://api.github.com/repos/ningzhanglab/Maildown/releases/latest";
/// 下载页。写死在这里，不采用对方返回的网址。
pub const PAGE: &str = "https://github.com/ningzhanglab/Maildown/releases/latest";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// 每天最多查一次；没查成的，一小时后再试。
pub const EVERY: u64 = 24 * 60 * 60;
pub const RETRY: u64 = 60 * 60;

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs()) }

/// 去哪里查。测试构建只在指定了地址时才查。
pub fn source() -> Option<String> {
    // 试验版不发布在那里。
    if cfg!(feature = "chromium") { return None }
    if cfg!(debug_assertions) { std::env::var("MAILDOWN_RELEASES").ok() } else { Some(RELEASES.to_owned()) }
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut next = || parts.next().filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

pub fn newer(version: &str) -> bool { parse(version) > parse(CURRENT) }

/// 最新的版本号；还没有发布过时为空字符串，没查成时为 `None`。会等待网络，不要在主线程调用。
pub fn latest(url: &str) -> Option<String> {
    let protocols = if cfg!(debug_assertions) { "=http,https" } else { "=https" };
    let out = Command::new("/usr/bin/curl")
        .args(["-s", "--max-time", "15", "--max-filesize", "1000000", "--proto", protocols, "-w", "\n%{http_code}",
            "-H", "Accept: application/vnd.github+json", "-A", &format!("Maildown/{CURRENT}"), url])
        .output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (body, code) = text.rsplit_once('\n')?;
    answer(body, code)
}

fn answer(body: &str, code: &str) -> Option<String> {
    match code {
        "404" => Some(String::new()),
        "200" => {
            let [a, b, c] = parse(serde_json::from_str::<serde_json::Value>(body).ok()?["tag_name"].as_str()?)?;
            Some(format!("{a}.{b}.{c}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        assert!(parse("v2.10.0") > parse("2.9.1"));
        assert!(newer("v9999.0.0") && !newer(CURRENT) && !newer("0.1.0") && !newer(""));
        for bad in ["", "v2", "2.1", "2.1.0.4", "2.1.x", "2.1.0-beta", "+2.1.0"] { assert_eq!(parse(bad), None, "{bad}") }
    }

    #[test]
    fn only_a_plain_version_is_accepted() {
        assert_eq!(answer(r#"{"tag_name":"v3.0.1"}"#, "200").as_deref(), Some("3.0.1"));
        assert_eq!(answer("{}", "404").as_deref(), Some(""));
        assert_eq!(answer(r#"{"tag_name":"<b>"}"#, "200"), None);
        assert_eq!(answer("busy", "503"), None);
    }
}
