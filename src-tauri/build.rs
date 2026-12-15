use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../dist/remote");
    println!("cargo:rustc-check-cfg=cfg(display_assets)");
    if std::path::Path::new("../dist/remote/index.html").exists() {
        println!("cargo:rustc-cfg=display_assets");
    } else if env::var("PROFILE").as_deref() == Ok("release") {
        panic!("Run npm run build before building the desktop release");
    }

    println!("cargo:rerun-if-changed=activity-hook/Cargo.toml");
    println!("cargo:rerun-if-changed=activity-hook/Cargo.lock");
    println!("cargo:rerun-if-changed=activity-hook/src");
    let target = env::var("TARGET").expect("Cargo target");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let target_dir = out.join("activity-hook-target");
    let status = Command::new(env::var_os("CARGO").expect("Cargo executable"))
        .args([
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            "activity-hook/Cargo.toml",
            "--target",
            &target,
        ])
        .arg("--target-dir")
        .arg(&target_dir)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .status()
        .expect("Failed to start activity hook build");
    assert!(status.success(), "Activity hook build failed");
    let name = if target.contains("windows") {
        "token-tracker-hook.exe"
    } else {
        "token-tracker-hook"
    };
    let executable = target_dir.join(&target).join("release").join(name);
    println!(
        "cargo:rustc-env=TOKEN_TRACKER_HOOK_BIN={}",
        executable.display()
    );
    tauri_build::build()
}
