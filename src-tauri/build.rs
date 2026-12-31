fn main() {
    println!("cargo:rustc-check-cfg=cfg(termnest_local)");
    println!("cargo:rerun-if-env-changed=TERMNEST_HELPER_SHA256");
    if let Ok(hash) = std::env::var("TERMNEST_HELPER_SHA256") {
        assert!(
            std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos"
                && hash.len() == 64
                && hash.bytes().all(|v| v.is_ascii_hexdigit())
        );
        println!("cargo:rustc-cfg=termnest_local");
    }
    tauri_build::build()
}
