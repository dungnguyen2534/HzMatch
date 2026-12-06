fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/hzmatch.ico")
            .set_manifest_file("assets/hzmatch.manifest")
            .set("ProductName", "HzMatch")
            .set("FileDescription", "HzMatch - automatic refresh rate switcher")
            .set("LegalCopyright", "MIT License");
        res.compile().expect("failed to compile Windows resources");
    }
    println!("cargo:rerun-if-changed=assets/hzmatch.ico");
    println!("cargo:rerun-if-changed=assets/hzmatch.manifest");
}
