//! `winder.manifest` 를 exe 에 넣고 (asInvoker · PerMonitorV2 · Common Controls v6 · supportedOS, AC-34-1 ·
//! BR-F-08 · NFR-12 · NFR-13), exe 가 정적으로 가져오는 DLL 을 System32 에서만 찾게 한다
//! (`/DEPENDENTLOADFLAG:0x800` = `LOAD_LIBRARY_SEARCH_SYSTEM32`, 셸 확장 DLL 하이재킹 방지).
//!
//! rustc 는 기본으로 `/MANIFEST` 옵션을 주지 않으므로 링커 인수가 필요하다 (스파이크 S1 실측). 링커 인수는
//! 인수 1개씩 넘겨 경로에 공백 · 한글이 있어도 따옴표 처리가 필요 없다.

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let manifest = dir.join("winder.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
        // 실행 권한은 매니페스트의 trustInfo (asInvoker) 한 곳에서만 정한다.
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
