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
        // 앱 아이콘 (FR-32): .ico → .res 를 직접 만들어 링커에 넘긴다 (link.exe 가 .res 를 받아 변환, rc.exe ·
        // 추가 crate 불필요).
        let icon = dir.join("res").join("winder.ico");
        println!("cargo:rerun-if-changed={}", icon.display());
        let ico = std::fs::read(&icon).expect("res/winder.ico 읽기");
        let res = icon_res(&ico).expect("res/winder.ico 형식");
        let out =
            PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("winder-icon.res");
        std::fs::write(&out, res).expect(".res 쓰기");
        println!("cargo:rustc-link-arg-bins={}", out.display());
    }
}

/// 아이콘 그룹 리소스 번호 (탐색기 · 작업 표시줄은 exe 의 첫 그룹 아이콘을 쓴다, 창 아이콘도 이 번호로 읽음).
const ICON_GROUP_ID: u16 = 1;
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// .ico 바이트 → .res 바이트 (빈 머리 + 이미지마다 `RT_ICON` + `RT_GROUP_ICON` 1개). 형식이 틀리면 `None`.
fn icon_res(ico: &[u8]) -> Option<Vec<u8>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let count = u16_at(4)?;
    let mut res = Vec::new();
    push_resource(&mut res, 0, 0, 0, &[]); // .res 파일 첫 빈 항목
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&count.to_le_bytes());
    for i in 0..count {
        let entry = 6 + 16 * usize::from(i);
        let head = ico.get(entry..entry + 8)?;
        let size = u32_at(entry + 8)? as usize;
        let offset = u32_at(entry + 12)? as usize;
        let image = ico.get(offset..offset + size)?;
        let id = i + 1;
        push_resource(&mut res, RT_ICON, id, 0x1010, image);
        group.extend_from_slice(head);
        group.extend_from_slice(&(size as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, ICON_GROUP_ID, 0x1030, &group);
    Some(res)
}

/// 번호 종류 · 번호 이름 리소스 항목 1개 (머리 32바이트 + 자료 + 4바이트 정렬).
fn push_resource(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    for value in [0xFFFF, kind, 0xFFFF, name] {
        res.extend_from_slice(&value.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes()); // 언어 중립
    res.extend_from_slice(&0u32.to_le_bytes()); // Version
    res.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    res.extend_from_slice(data);
    while !res.len().is_multiple_of(4) {
        res.push(0);
    }
}
