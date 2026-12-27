//! Shiraz 3.7: the build ID the release script checks (`scripts/build-release.ps1` `Assert-BuildId`), and Shiraz's icon.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = std::env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty());
    println!("cargo:rustc-env=VODKA_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rerun-if-changed=shiraz-icon.res");
        let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shiraz-icon.res");
        if icon.is_file() {
            println!("cargo:rustc-link-arg-bins={}", icon.display());
        }
    }
}
