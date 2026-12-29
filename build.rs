//! Gives the Windows program its icon and its description, both in
//! `packaging/windows.res` (made by `tools/make_brand.py`).

fn main() {
    const RESOURCES: &str = "packaging/windows.res";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={RESOURCES}");
    let target = |name: &str| std::env::var(name).unwrap_or_default();
    // Microsoft's linker takes the file as it is.
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins={}/{RESOURCES}", target("CARGO_MANIFEST_DIR"));
    }
}
