fn main() {
    println!("cargo:rerun-if-changed=assets/desktop-orbit.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon_with_id("assets/desktop-orbit.ico", "1");
        r.set("ProductName", "Desktop Orbit");
        r.set("FileDescription", "Desktop Orbit for Windows");
        r.compile().expect("resource compilation failed");
    }
}