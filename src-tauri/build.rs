fn main() {
    println!("cargo:rerun-if-changed=../dist/remote");
    println!("cargo:rustc-check-cfg=cfg(display_assets)");
    if std::path::Path::new("../dist/remote/index.html").exists() {
        println!("cargo:rustc-cfg=display_assets");
    } else if std::env::var("PROFILE").as_deref() == Ok("release") {
        panic!("Run npm run build before building the desktop release");
    }
    tauri_build::build()
}
