//! 빠른 액세스 고정 폴더 (U17, FR-57 · 58).

use winder_shell::quick_access::{pinned_folders, set_pinned};

/// 읽기는 패닉 없이 끝나고, 읽은 항목은 경로 · 이름이 비어 있지 않다 (빠른 액세스가 없는 환경 = 오류 허용).
#[test]
fn pinned_folders_have_paths_and_names() {
    if let Ok(list) = pinned_folders() {
        assert!(
            list.iter()
                .all(|p| !p.path.is_empty() && !p.name.is_empty())
        );
    }
}

/// 고정 → 목록에 보임 → 해제 → 목록에서 사라짐. 사용자 빠른 액세스를 잠시 바꾸므로 수동 실행
/// (`cargo test -p winder-shell --test quick_access_pins -- --ignored`).
#[test]
#[ignore = "사용자 빠른 액세스를 잠시 바꿈"]
fn pin_and_unpin_round_trip() {
    let dir = std::env::temp_dir().join(format!("winder-qa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.to_string_lossy().into_owned();
    let listed = || {
        pinned_folders()
            .unwrap()
            .iter()
            .any(|p| p.path.eq_ignore_ascii_case(&path))
    };
    set_pinned(&path, true).unwrap();
    let after_pin = listed();
    set_pinned(&path, false).unwrap();
    let after_unpin = listed();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(after_pin, "고정 뒤 목록에 없음");
    assert!(!after_unpin, "해제 뒤에도 목록에 있음");
}
