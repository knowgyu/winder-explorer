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
        let mut res = icon_res(&ico).expect("res/winder.ico 형식");
        // 파일 속성의 파일 · 제품 버전 (K-C3-06): 패키지 버전에서 만든다.
        let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
        push_resource(&mut res, RT_VERSION, 1, 0x0030, &version_info(&version));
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
const RT_VERSION: u16 = 16;

/// `VS_VERSIONINFO` 바이트 ("0.3.2" → 파일 · 제품 버전 0.3.2.0, 영어 · 유니코드 문자열 표).
fn version_info(version: &str) -> Vec<u8> {
    let mut parts = version
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u16>().unwrap_or(0));
    let [major, minor, patch] = [(); 3].map(|_| parts.next().unwrap_or(0));
    let ms = (u32::from(major) << 16) | u32::from(minor);
    let ls = u32::from(patch) << 16;
    let mut fixed = Vec::new();
    for value in [
        0xFEEF_04BD, // 서명
        0x0001_0000, // 구조 버전
        ms,
        ls,
        ms,
        ls,
        0x3F,        // 플래그 마스크
        0,           // 플래그
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ] {
        fixed.extend_from_slice(&u32::to_le_bytes(value));
    }
    let text = |key: &str, value: &str| {
        let wide = utf16z(value);
        version_node(key, &wide, (wide.len() / 2) as u16, true, &[])
    };
    let strings = [
        text("CompanyName", "Winder"),
        text("FileDescription", "Winder"),
        text("FileVersion", version),
        text("InternalName", "winder"),
        text("LegalCopyright", "MIT License"),
        text("OriginalFilename", "winder.exe"),
        text("ProductName", "Winder"),
        text("ProductVersion", version),
    ];
    let table = version_node("040904b0", &[], 0, true, &strings);
    let string_info = version_node("StringFileInfo", &[], 0, true, &[table]);
    let translation = [0x09u8, 0x04, 0xB0, 0x04]; // 0x0409 · 1200 (유니코드)
    let var = version_node("Translation", &translation, 4, false, &[]);
    let var_info = version_node("VarFileInfo", &[], 0, true, &[var]);
    version_node(
        "VS_VERSION_INFO",
        &fixed,
        52,
        false,
        &[string_info, var_info],
    )
}

/// 버전 리소스 블록 1개 (길이 · 값 길이 · 종류 + 이름 + 4바이트 정렬 + 값 + 하위 블록).
fn version_node(
    key: &str,
    value: &[u8],
    value_len: u16,
    text: bool,
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut node = vec![0u8; 6];
    node.extend_from_slice(&utf16z(key));
    pad4(&mut node);
    node.extend_from_slice(value);
    for child in children {
        pad4(&mut node);
        node.extend_from_slice(child);
    }
    let len = node.len() as u16;
    node[0..2].copy_from_slice(&len.to_le_bytes());
    node[2..4].copy_from_slice(&value_len.to_le_bytes());
    node[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    node
}

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn pad4(bytes: &mut Vec<u8>) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
}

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
