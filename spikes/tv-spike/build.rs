//! Embeds tv-spike.manifest and sets the DLL search flag for the exe's static imports.
//! Verified in the API scout: rustc passes no /MANIFEST option by default, so these args are required.

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let manifest = dir.join("tv-spike.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        // One argv entry each: no manual quoting even with spaces / Korean in the path.
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
        // The manifest carries its own trustInfo (asInvoker); keep it the single source.
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
        // LOAD_LIBRARY_SEARCH_SYSTEM32 for the exe's statically imported DLLs.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
