//! 给 Windows 程序写入图标和版本信息。其他系统不需要。
fn main() {
    println!("cargo:rerun-if-changed=windows/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("windows/icon.ico")
        .set("ProductName", "Maildown")
        .set("FileDescription", "Maildown")
        .compile()
        .expect("无法写入图标");
}
