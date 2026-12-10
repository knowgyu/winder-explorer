//! 시작 단계 · 시작 시간 요약 · 종료 코드 · 명령줄 분기 · OS 판정 예시 테스트 (M7).
//!
//! 대상: BR-F-01 ~ 06, BR-F-14, BR-F-46, BR-F-48, NFR-12, AC-34-2, AC-21-2 (측정 기반), 구현 세부 1 · 15.

use std::time::Duration;

use winder_core::hotkey::HotkeyCombo;
use winder_core::os::{MIN_SUPPORTED_BUILD, UNSUPPORTED_OS_MESSAGE, is_supported_build};
use winder_core::startup::{
    ExitCode, LaunchMode, PANIC_EXIT_MESSAGE, StartupStage, StartupTiming, parse_launch_args,
    ready_line, startup_failure_message,
};
use winder_core::strings::{StrKey, text, text_with};

fn micros(n: u64) -> Duration {
    Duration::from_micros(n)
}

/// BR-F-01: 단계 순서 (로그 → OS 확인 → COM → [U6 설정 · 세션] → 창 → 기본 보기 → 트리 → 첫 프레임).
#[test]
fn stages_follow_the_startup_order() {
    let names: Vec<&str> = StartupStage::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(
        names,
        [
            "log", "os", "com", "settings", "orphan", "window", "browser", "tree", "frame"
        ]
    );
    let mut sorted = StartupStage::ALL;
    sorted.reverse();
    sorted.sort();
    assert_eq!(sorted, StartupStage::ALL);
}

/// BR-F-02 · 구현 세부 15: 첫 프레임 직후 1줄 `startup total=..ms process=..ms log=..ms ...` (밀리초 소수
/// 1자리, 기록된 단계만 BR-F-01 순서로).
#[test]
fn the_summary_line_has_the_documented_format() {
    let mut timing = StartupTiming::new();
    for (stage, us) in [
        (StartupStage::FirstFrame, 20_060),
        (StartupStage::LogInit, 2_000),
        (StartupStage::TreeCreate, 8_960),
        (StartupStage::OsCheck, 140),
        (StartupStage::BrowserCreate, 40_000),
        (StartupStage::ComInit, 3_260),
        (StartupStage::WindowCreate, 12_340),
    ] {
        timing.record(stage, micros(us));
    }
    timing.total = micros(110_640);
    timing.since_process_create = Some(micros(150_000));
    assert_eq!(
        timing.summary_line(),
        "startup total=110.6ms process=150.0ms log=2.0ms os=0.1ms com=3.3ms window=12.3ms \
         browser=40.0ms tree=9.0ms frame=20.1ms"
    );
}

/// 구현 세부 15: 기록하지 않은 단계 · 프로세스 시간은 빠지고, 같은 단계를 다시 기록하면 더한다.
#[test]
fn the_summary_lists_only_recorded_stages() {
    let mut timing = StartupTiming::new();
    assert_eq!(timing.summary_line(), "startup total=0.0ms");
    timing.record(StartupStage::WindowCreate, micros(1_000));
    timing.record(StartupStage::LogInit, micros(1_500));
    timing.record(StartupStage::WindowCreate, micros(2_000));
    timing.total = micros(9_000);
    assert_eq!(
        timing.summary_line(),
        "startup total=9.0ms log=1.5ms window=3.0ms"
    );
    assert_eq!(
        timing.stage(StartupStage::WindowCreate),
        Some(micros(3_000))
    );
    assert_eq!(timing.stage(StartupStage::TreeCreate), None);
    assert_eq!(
        timing.stages(),
        vec![
            (StartupStage::LogInit, micros(1_500)),
            (StartupStage::WindowCreate, micros(3_000)),
        ]
    );
}

/// BR-F-02 (리뷰 Low): 첫 폴더 표시 완료 시각 1줄 (빈 창으로 기준 통과 방지).
#[test]
fn the_ready_line_reports_the_first_folder_display() {
    assert_eq!(ready_line(micros(127_000)), "startup ready=127.0ms");
    assert_eq!(ready_line(micros(98_760)), "startup ready=98.8ms");
}

/// BR-F-04 · NFR-12 · AC-34-2: 빌드 22621 (Windows 11 22H2) 이상만, 미만이면 안내 후 종료 코드 2.
#[test]
fn only_windows_11_22h2_and_later_is_supported() {
    assert_eq!(MIN_SUPPORTED_BUILD, 22621);
    for (build, supported) in [
        (0, false),
        (19045, false),
        (22000, false),
        (22620, false),
        (22621, true),
        (22631, true),
        (26100, true),
        (26300, true),
        (u32::MAX, true),
    ] {
        assert_eq!(is_supported_build(build), supported, "{build}");
    }
    assert_eq!(UNSUPPORTED_OS_MESSAGE, text(StrKey::UnsupportedOs));
    assert_eq!(ExitCode::UnsupportedOs.code(), 2);
}

/// BR-F-04 · 05 · 14: 종료 코드 0 정상, 2 지원하지 않는 OS, 3 필수 기능 시작 실패, 4 경계 밖 패닉.
#[test]
fn exit_codes_are_zero_two_three_and_four() {
    let codes: Vec<u8> = [
        ExitCode::Normal,
        ExitCode::UnsupportedOs,
        ExitCode::StartupFailed,
        ExitCode::Panic,
    ]
    .iter()
    .map(|c| c.code())
    .collect();
    assert_eq!(codes, [0, 2, 3, 4]);
}

/// BR-F-05: 필수 단계 = COM 초기화 · 창 생성 · 기본 보기 생성 · 폴더 트리 생성. BR-F-03: 로그 초기화 실패는
/// 시작 실패 사유가 아님.
#[test]
fn the_required_stages_are_the_four_of_br_f_05() {
    let required: Vec<StartupStage> = StartupStage::ALL
        .into_iter()
        .filter(|s| s.is_required())
        .collect();
    assert_eq!(
        required,
        [
            StartupStage::ComInit,
            StartupStage::WindowCreate,
            StartupStage::BrowserCreate,
            StartupStage::TreeCreate,
        ]
    );
    assert!(!StartupStage::LogInit.is_required());
}

/// BR-F-05: 안내 "Winder 를 시작하지 못했습니다: [단계 이름] ([오류 요약])" + 로그 파일 경로 (로그가 없으면
/// 경로 줄 없음, BR-F-03).
#[test]
fn the_startup_failure_message_names_the_stage_and_the_log() {
    assert_eq!(
        startup_failure_message(
            StartupStage::ComInit,
            "셸 오류 0x80004005",
            Some(r"C:\Users\u\AppData\Local\Winder\logs\winder.log"),
        ),
        format!(
            "{}\n\n{}",
            text_with(
                StrKey::StartupFailed,
                &[text(StrKey::StageComInit), "셸 오류 0x80004005"]
            ),
            text_with(
                StrKey::StartupLogPath,
                &[r"C:\Users\u\AppData\Local\Winder\logs\winder.log"]
            )
        )
    );
    for (stage, name) in [
        (StartupStage::WindowCreate, StrKey::StageWindowCreate),
        (StartupStage::BrowserCreate, StrKey::StageBrowserCreate),
        (StartupStage::TreeCreate, StrKey::StageTreeCreate),
    ] {
        assert_eq!(stage.display_name(), text(name));
        assert_eq!(
            startup_failure_message(stage, "x", None),
            text_with(StrKey::StartupFailed, &[text(name), "x"])
        );
    }
}

/// BR-F-14: UI 스레드 패닉으로 창을 닫을 때 안내 (종료 코드 4).
#[test]
fn the_panic_exit_message_offers_a_restart() {
    assert_eq!(PANIC_EXIT_MESSAGE, text(StrKey::PanicExit));
    assert_eq!(ExitCode::Panic.code(), 4);
}

/// BR-F-06 · 46 · 48 · 구현 세부 1: 인수 없음 = 시작 위치, 첫 인수 = 경로 (나머지 무시, 해석은 작업 스레드),
/// `--hotkey-off` = 창 없이 끄기, `--hotkey-agent [조합]` = 상주 실행 모드 (잘못된 조합 = 없음).
#[test]
fn the_command_line_selects_window_agent_or_recovery() {
    let none: [&str; 0] = [];
    assert_eq!(parse_launch_args(none), LaunchMode::Window { path: None });
    assert_eq!(
        parse_launch_args(["   "]),
        LaunchMode::Window { path: None }
    );
    assert_eq!(
        parse_launch_args([r"D:\문서"]),
        LaunchMode::Window {
            path: Some(r"D:\문서".to_owned())
        }
    );
    assert_eq!(
        parse_launch_args([r"\\nas\share", "--hotkey-off"]),
        LaunchMode::Window {
            path: Some(r"\\nas\share".to_owned())
        }
    );
    assert_eq!(
        parse_launch_args([r"C:\--hotkey-off"]),
        LaunchMode::Window {
            path: Some(r"C:\--hotkey-off".to_owned())
        }
    );
    assert_eq!(parse_launch_args(["--hotkey-off"]), LaunchMode::HotkeyOff);
    assert_eq!(
        parse_launch_args(["--HotKey-Off", "x"]),
        LaunchMode::HotkeyOff
    );
    assert_eq!(
        parse_launch_args(["--hotkey-agent"]),
        LaunchMode::HotkeyAgent { combo: None }
    );
    assert_eq!(
        parse_launch_args(["--hotkey-agent", "Ctrl+Alt+E"]),
        LaunchMode::HotkeyAgent {
            combo: Some(HotkeyCombo::DEFAULT)
        }
    );
    for rejected in ["Ctrl+E", "Win+Ctrl+Alt+E", "Ctrl+Alt+Space", ""] {
        assert_eq!(
            parse_launch_args(["--hotkey-agent", rejected]),
            LaunchMode::HotkeyAgent { combo: None },
            "{rejected}"
        );
    }
}
