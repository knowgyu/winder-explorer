//! 오류 모델 예시 테스트 (M7). 대상: BR-F-05 (안내), BR-F-10, 12, 13, 15, 16, 37, AC-31-1 · AC-31-2 (모델),
//! 구현 세부 8 (`AppError.site` = 소유 문자열).

use std::panic;

use winder_core::error::{AppError, ErrorKind, PanicHookGuard, Site, panic_message};
use winder_core::log::LogLevel;
use winder_core::startup::StartupStage;

/// BR-F-10: 셸 · COM 실패 = `Shell(HRESULT)`, 로그 표기와 안내 표기.
#[test]
fn shell_errors_carry_the_hresult() {
    let error = AppError::new(
        ErrorKind::Shell(0x8000_4005_u32 as i32),
        "IExplorerBrowser 생성",
    );
    assert_eq!(error.kind.to_string(), "shell hr=0x80004005");
    assert_eq!(error.kind.label(), "셸 오류 0x80004005");
    assert_eq!(
        error.summary(),
        "IExplorerBrowser 생성 (셸 오류 0x80004005)"
    );
    assert_eq!(error.log_level(), Some(LogLevel::Warn));
}

/// BR-F-12 · 13: 경계에서 잡은 패닉 → `Panic` 오류 (패닉 메시지 · 패닉 위치), Error 로 기록.
#[test]
fn caught_panics_become_panic_errors() {
    let payload = panic::catch_unwind(|| panic!("열거 중 패닉")).unwrap_err();
    let site = Site {
        file: "crates/winder-shell/src/task.rs".to_owned(),
        line: 42,
    };
    let error = AppError::from_panic(payload.as_ref(), site.clone());
    assert_eq!(error.kind, ErrorKind::Panic);
    assert_eq!(error.context, "열거 중 패닉");
    assert_eq!(error.site, site);
    assert_eq!(error.log_level(), Some(LogLevel::Error));
    assert_eq!(
        error.to_string(),
        "panic: 열거 중 패닉 (crates/winder-shell/src/task.rs:42)"
    );

    let formatted = panic::catch_unwind(|| panic!("{}번 항목", 3)).unwrap_err();
    assert_eq!(panic_message(formatted.as_ref()), "3번 항목");
    let other = panic::catch_unwind(|| panic::panic_any(42_i32)).unwrap_err();
    assert_eq!(panic_message(other.as_ref()), "<문자열이 아닌 패닉 값>");
}

/// BR-F-16 · 37: 취소 = 기록 · 안내 없음, 패닉 · 시작 실패 = Error, 그 밖 = Warn.
#[test]
fn the_log_level_follows_the_error_kind() {
    let cases = [
        (ErrorKind::Cancelled, None),
        (ErrorKind::Panic, Some(LogLevel::Error)),
        (
            ErrorKind::Startup(StartupStage::TreeCreate),
            Some(LogLevel::Error),
        ),
        (ErrorKind::Io, Some(LogLevel::Warn)),
        (ErrorKind::Shell(-1), Some(LogLevel::Warn)),
        (ErrorKind::NotFound, Some(LogLevel::Warn)),
        (ErrorKind::Unsupported, Some(LogLevel::Warn)),
    ];
    for (kind, level) in cases {
        assert_eq!(AppError::new(kind, "x").log_level(), level, "{kind}");
    }
    assert!(AppError::cancelled().is_cancelled());
    assert!(!AppError::io("x").is_cancelled());
}

/// 구현 세부 8: 오류 위치 = 만든 곳 (`#[track_caller]`, 소유 문자열), 안내 요약 · 로그 표기.
#[test]
fn errors_record_where_they_were_made() {
    let line = line!() + 1;
    let error = AppError::not_found(r"C:\x");
    assert_eq!(error.site.line, line);
    assert!(
        error
            .site
            .file
            .replace('\\', "/")
            .ends_with("tests/error.rs"),
        "{}",
        error.site.file
    );
    assert_eq!(error.summary(), r"C:\x (찾을 수 없음)");
    assert_eq!(
        error.to_string(),
        format!(r"not found: C:\x ({}:{line})", error.site.file)
    );
    assert_eq!(AppError::new(ErrorKind::Io, "").summary(), "입출력 오류");
}

/// 오류 종류의 로그 · 안내 표기 (BR-F-05 안내의 오류 요약 포함).
#[test]
fn every_kind_has_a_log_name_and_a_label() {
    let cases = [
        (ErrorKind::Io, "io", "입출력 오류"),
        (ErrorKind::Panic, "panic", "내부 오류"),
        (ErrorKind::NotFound, "not found", "찾을 수 없음"),
        (ErrorKind::Cancelled, "cancelled", "취소됨"),
        (ErrorKind::Unsupported, "unsupported", "지원하지 않음"),
        (
            ErrorKind::Startup(StartupStage::TreeCreate),
            "startup tree",
            "폴더 트리 생성 실패",
        ),
        (
            ErrorKind::Startup(StartupStage::ComInit),
            "startup com",
            "COM 초기화 실패",
        ),
    ];
    for (kind, name, label) in cases {
        assert_eq!(kind.to_string(), name);
        assert_eq!(kind.label(), label);
    }
}

/// BR-F-15: 패닉 훅 재진입 방지. 같은 스레드의 두 번째 진입은 건너뛰고, 다른 스레드는 따로 들어간다.
#[test]
fn the_panic_hook_guard_blocks_reentry_per_thread() {
    let outer = PanicHookGuard::enter().expect("first entry");
    assert!(PanicHookGuard::enter().is_none());
    let other_thread = std::thread::spawn(|| PanicHookGuard::enter().is_some())
        .join()
        .unwrap();
    assert!(other_thread);
    drop(outer);
    assert!(PanicHookGuard::enter().is_some());
}
