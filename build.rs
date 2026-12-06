fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/autohz.ico")
            .set_manifest_file("assets/autohz.manifest")
            .set("ProductName", "AutoHz")
            .set("FileDescription", "AutoHz - automatic refresh rate switcher")
            .set("LegalCopyright", "MIT License");
        res.compile().expect("failed to compile Windows resources");
    }
    println!("cargo:rerun-if-changed=assets/autohz.ico");
    println!("cargo:rerun-if-changed=assets/autohz.manifest");
}
