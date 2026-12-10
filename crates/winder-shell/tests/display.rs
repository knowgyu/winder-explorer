//! 표시 옵션 시험 (N14, BR-N-25 · 26, AC-03-4 읽기, LC-23).
//!
//! 자동 시험은 읽기만 한다 (Windows 전역 설정 = 탐색기 · 파일 대화상자와 공유). 쓰기 왕복은 `#[ignore]` +
//! 복원 guard 로 두고, 검증 단계 (계획 N30) 에서 사용자에게 알린 뒤 1회만 실행한다:
//! `cargo test -p winder-shell --test display -- --ignored`.

use winder_shell::display::{
    DisplayRestore, DisplayToggle, read_display_options, write_display_option,
};
use winder_shell::registry::read_dword;

/// 탐색기 고급 설정 키 (읽기만). 값이 없으면 Windows 기본값이라 비교하지 않는다.
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

#[test]
fn display_options_are_read_without_changing_them() {
    let first = read_display_options();
    let second = read_display_options();
    assert_eq!(first, second, "읽기만 하면 값이 그대로");
    // 셸 설정 API 와 탐색기 저장 값이 같은 설정을 가리키는지 (Hidden: 1 = 표시, 2 = 숨김).
    if let Some(hidden) = read_dword(ADVANCED, "Hidden") {
        assert_eq!(first.show_hidden, hidden == 1, "Hidden = {hidden}");
    }
    if let Some(hide_ext) = read_dword(ADVANCED, "HideFileExt") {
        assert_eq!(
            first.show_extensions,
            hide_ext == 0,
            "HideFileExt = {hide_ext}"
        );
    }
    if let Some(super_hidden) = read_dword(ADVANCED, "ShowSuperHidden") {
        assert_eq!(
            first.show_protected_os,
            super_hidden == 1,
            "ShowSuperHidden = {super_hidden}"
        );
    }
}

#[test]
#[ignore = "Windows 전역 설정을 바꿈: 검증 단계 (N30) 에서 사용자에게 알린 뒤 1회 실행"]
fn a_write_round_trip_restores_the_original_values() {
    let guard = DisplayRestore::capture();
    let original = guard.original();
    for toggle in DisplayToggle::ALL {
        write_display_option(toggle, !original.get(toggle));
        assert_eq!(
            read_display_options().get(toggle),
            !original.get(toggle),
            "{toggle:?} 쓰기"
        );
    }
    drop(guard);
    assert_eq!(read_display_options(), original, "복원");
}
