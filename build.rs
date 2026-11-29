//! Puts the icon in the .exe files on Windows (MSVC): the linker takes the resource file
//! `assets/icone.res` directly, made by `scripts\icone.ps1` (no tool to download).
fn main() {
    println!("cargo:rerun-if-changed=assets/icone.res");
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let res = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("icone.res");
    if windows_msvc && res.is_file() {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // the GNU toolchain's linker does not take a .res file: the programs would have no icon
        println!(
            "cargo:warning=no icon in the .exe: build with the MSVC toolchain (x86_64-pc-windows-msvc)"
        );
    }
}
