//! 给 Windows 程序写入图标、版本信息和清单。其他系统不需要。
fn main() {
    println!("cargo:rerun-if-changed=windows/icon.ico");
    println!("cargo:rerun-if-changed=windows/app.manifest");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("windows/icon.ico")
        .set_manifest_file("windows/app.manifest")
        .set("ProductName", "Maildown")
        .set("FileDescription", "Maildown")
        .compile()
        .expect("无法写入图标");
}
