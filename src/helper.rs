//! Chromium 的辅助进程：网页、图形和网络各用一份，都放在沙箱里。
use cef::{args::Args, library_loader::LibraryLoader, *};

fn main() {
    let args = Args::new();
    let mut sandbox = cef::sandbox::Sandbox::new();
    sandbox.initialize(args.as_main_args());
    let loader = LibraryLoader::new(&std::env::current_exe().expect("找不到自己"), true);
    assert!(loader.load(), "无法载入 Chromium");
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let code = execute_process(Some(args.as_main_args()), None::<&mut App>, std::ptr::null_mut());
    std::process::exit(code);
}
