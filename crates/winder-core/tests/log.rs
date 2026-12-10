//! 로그 형식 · 순환 계획 · 쓰기 실패 쉼 예시 테스트 (M7). 대상: BR-F-20 ~ 25, AC-32-1 · AC-32-2, LC-07,
//! 리뷰 M7 회귀 (순환 잔여 파일), 구현 세부 15 (줄 끝 = "\n").

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use winder_core::log::{
    LINE_END, LOG_DIR, LOG_FAIL_LIMIT, LOG_FAIL_PAUSE, LOG_ROTATE_LOCK_TIMEOUT, LogIndex, LogLevel,
    LogRecord, PlanError, RotationLimits, RotationPlan, WriteBackoff, format_line,
    format_utc_millis, log_file_name, needs_rotation, parse_log_file_name, rotation_plan,
    should_write,
};

/// 2026-12-07T00:00:00.123Z.
const TIME_MS: u64 = 1_796_601_600_123;

fn record<'a>(level: LogLevel, file: &'a str, message: &'a str) -> LogRecord<'a> {
    LogRecord {
        time_ms: TIME_MS,
        level,
        pid: 4321,
        tid: 8765,
        file,
        line: 77,
        message,
    }
}

/// BR-F-20: release = Error · Warn + 시작 요약 (강제) 1줄, debug = 전체.
#[test]
fn release_writes_errors_warnings_and_the_startup_summary_only() {
    for level in [
        LogLevel::Error,
        LogLevel::Warn,
        LogLevel::Info,
        LogLevel::Debug,
    ] {
        assert!(should_write(level, false, false), "{level:?}");
        assert!(should_write(level, true, true), "{level:?}");
        assert_eq!(
            should_write(level, true, false),
            matches!(level, LogLevel::Error | LogLevel::Warn),
            "{level:?}"
        );
    }
}

/// BR-F-21 · AC-32-1: `<UTC ISO 8601 밀리초> <LEVEL> pid=<n> tid=<n> [<file>:<line>] <message>`.
#[test]
fn a_line_has_time_level_process_thread_site_and_message() {
    let line = format_line(&record(
        LogLevel::Error,
        r"crates\winder-shell\src\guard.rs",
        "COM 호출 실패: hr=0x80004005",
    ));
    assert_eq!(
        line,
        r"2026-12-07T00:00:00.123Z ERROR pid=4321 tid=8765 [crates\winder-shell\src\guard.rs:77] COM 호출 실패: hr=0x80004005"
    );
    for (level, name) in [
        (LogLevel::Warn, "WARN"),
        (LogLevel::Info, "INFO"),
        (LogLevel::Debug, "DEBUG"),
    ] {
        let line = format_line(&record(level, "f.rs", "m"));
        assert_eq!(
            line,
            format!("2026-12-07T00:00:00.123Z {name} pid=4321 tid=8765 [f.rs:77] m")
        );
    }
    assert_eq!(LINE_END, "\n");
}

/// BR-F-21: 줄바꿈 · 탭은 `\n` · `\t` 문자열로 바꿔 항상 한 줄 (CR · 그 밖 제어 문자 · U+2028 도),
/// 역슬래시 (경로) 는 그대로.
#[test]
fn line_breaks_and_tabs_are_escaped_into_one_line() {
    let line = format_line(&record(
        LogLevel::Warn,
        "a\nb.rs",
        "첫 줄\n둘째 줄\r\n\t들여쓰기 C:\\x\u{2028}끝\u{85}\u{0}",
    ));
    assert!(
        line.ends_with(r"[a\nb.rs:77] 첫 줄\n둘째 줄\r\n\t들여쓰기 C:\x\u{2028}끝\u{0085}\u{0000}"),
        "{line}"
    );
    assert!(!line.contains(['\n', '\r', '\t', '\u{2028}', '\u{85}', '\0']));
}

/// BR-F-21: UTC 시각 (윤년 · 100년 · 400년 규칙, 밀리초 3자리).
#[test]
fn utc_time_format() {
    for (ms, text) in [
        (0, "1970-01-01T00:00:00.000Z"),
        (946_684_799_999, "1999-12-31T23:59:59.999Z"),
        (951_782_400_999, "2000-02-29T00:00:00.999Z"),
        (1_709_210_096_789, "2024-02-29T12:34:56.789Z"),
        (TIME_MS, "2026-12-07T00:00:00.123Z"),
        (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
        (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
    ] {
        assert_eq!(format_utc_millis(ms), text, "{ms}");
    }
}

/// BR-F-22: `%LOCALAPPDATA%\Winder\logs\winder.log` + `winder.1.log` ~ `winder.4.log` (1 이 가장 최근).
#[test]
fn log_file_names() {
    assert_eq!(LOG_DIR, r"Winder\logs");
    let names: Vec<String> = (0..5).map(log_file_name).collect();
    assert_eq!(
        names,
        [
            "winder.log",
            "winder.1.log",
            "winder.2.log",
            "winder.3.log",
            "winder.4.log",
        ]
    );
    for (name, index) in [
        ("winder.log", Some(0)),
        ("WINDER.LOG", Some(0)),
        ("Winder.4.Log", Some(4)),
        ("winder.12.log", Some(12)),
        ("winder.0.log", None),
        ("winder.01.log", None),
        ("winder.-1.log", None),
        ("winder. 1.log", None),
        ("winder..log", None),
        ("winder.1.txt", None),
        ("winder.1.log.bak", None),
        ("old-winder.1.log", None),
    ] {
        assert_eq!(parse_log_file_name(name), index, "{name}");
    }
}

/// NFR-10 · AC-32-2: 10MB x 5 (현재 파일 포함).
#[test]
fn default_limits_are_ten_megabytes_and_five_files() {
    let limits = RotationLimits::default();
    assert_eq!(limits.max_bytes, 10 * 1024 * 1024);
    assert_eq!(limits.max_files, 5);
}

/// BR-F-23: (현재 크기 + 줄 크기) > 10MB 일 때만 순환. 현재 파일이 비어 있으면 한 줄이 한도보다 커도
/// 순환하지 않는다 (빈 파일만 밀려나지 않게).
#[test]
fn rotation_starts_only_above_the_limit() {
    let limits = RotationLimits::default();
    let max = limits.max_bytes;
    assert!(!needs_rotation(max - 10, 10, limits));
    assert!(needs_rotation(max - 10, 11, limits));
    assert!(needs_rotation(max + 5, 1, limits));
    assert!(!needs_rotation(0, max + 1, limits));
    assert_eq!(
        rotation_plan(&[0, 1], max - 10, 10, limits),
        RotationPlan::NoRotate
    );
}

/// 리뷰 M7 회귀 (순환 잔여 파일): 번호 5 이상 남은 파일도 순환 때 함께 지움 → 순환 뒤 보관 파일 4개 +
/// 새 현재 파일 = 5개.
#[test]
fn rotation_removes_leftover_files_numbered_five_and_above() {
    let limits = RotationLimits::default();
    let existing: [LogIndex; 9] = [0, 1, 2, 3, 4, 5, 6, 9, 17];
    let plan = rotation_plan(&existing, limits.max_bytes, 1, limits);
    assert_eq!(
        plan,
        RotationPlan::Rotate {
            delete: vec![4, 5, 6, 9, 17],
            renames: vec![(3, 4), (2, 3), (1, 2), (0, 1)],
        }
    );
    let mut files: BTreeMap<LogIndex, u64> =
        existing.iter().map(|&i| (i, 100 + u64::from(i))).collect();
    assert_eq!(plan.apply_to_model(&mut files), Ok(()));
    assert_eq!(
        files,
        BTreeMap::from([(1, 100), (2, 101), (3, 102), (4, 103)])
    );
}

/// BR-F-23: 있는 파일만 한 칸씩 밀고 (번호 사이가 비어도), 목록에 없어도 크기가 있는 현재 파일은 민다.
#[test]
fn rotation_shifts_only_existing_files() {
    let limits = RotationLimits::default();
    let max = limits.max_bytes;
    assert_eq!(
        rotation_plan(&[0, 2, 7], max, 1, limits),
        RotationPlan::Rotate {
            delete: vec![7],
            renames: vec![(2, 3), (0, 1)],
        }
    );
    assert_eq!(
        rotation_plan(&[6], max, 1, limits),
        RotationPlan::Rotate {
            delete: vec![6],
            renames: vec![(0, 1)],
        }
    );
    assert_eq!(
        rotation_plan(&[], 1, max, limits),
        RotationPlan::Rotate {
            delete: vec![],
            renames: vec![(0, 1)],
        }
    );
}

/// 계획 적용 모델 (검증용): 이름 충돌 · 없는 원본을 알아챈다.
#[test]
fn applying_a_plan_detects_collisions_and_missing_files() {
    let plan = RotationPlan::Rotate {
        delete: vec![],
        renames: vec![(0, 1)],
    };
    let mut files = BTreeMap::from([(0, 1), (1, 1)]);
    assert_eq!(
        plan.apply_to_model(&mut files),
        Err(PlanError::Collision(1))
    );
    let mut files = BTreeMap::from([(2, 1)]);
    assert_eq!(
        plan.apply_to_model(&mut files),
        Err(PlanError::MissingSource(0))
    );
    let mut files = BTreeMap::from([(0, 1)]);
    assert_eq!(RotationPlan::NoRotate.apply_to_model(&mut files), Ok(()));
    assert_eq!(files, BTreeMap::from([(0, 1)]));
}

/// BR-F-25 · LC-07: 쓰기 실패는 무시하고 3회 연속 실패하면 30초 동안 파일 쓰기를 쉰 뒤 다시 시도. 성공하면
/// 연속 횟수는 처음부터. 순환 잠금 대기 한도 = 1초.
#[test]
fn three_failures_in_a_row_pause_file_writes_for_thirty_seconds() {
    assert_eq!(LOG_FAIL_LIMIT, 3);
    assert_eq!(LOG_FAIL_PAUSE, Duration::from_secs(30));
    assert_eq!(LOG_ROTATE_LOCK_TIMEOUT, Duration::from_secs(1));
    let t0 = Instant::now();
    let mut backoff = WriteBackoff::new();
    backoff.on_failure(t0);
    backoff.on_failure(t0);
    backoff.on_success();
    backoff.on_failure(t0);
    backoff.on_failure(t0);
    assert!(backoff.should_try(t0));
    assert!(!backoff.is_paused(t0));
    backoff.on_failure(t0);
    assert!(backoff.is_paused(t0));
    assert!(!backoff.should_try(t0 + Duration::from_secs(29)));
    let resume = t0 + LOG_FAIL_PAUSE;
    assert!(backoff.should_try(resume));
    assert!(!backoff.is_paused(resume));
    backoff.on_failure(resume);
    backoff.on_failure(resume);
    assert!(backoff.should_try(resume));
}
