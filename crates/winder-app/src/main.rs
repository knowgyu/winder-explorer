//! Winder 진입점 (C-33 AppHost, LC-08 StartupSequencer, 계획 Step M20 · M21).
//!
//! 시작 순서 (BR-F-01): 로그 초기화 → 패닉 훅 설치 → OS 확인 → [상주 실행 모드 · `--hotkey-off` 분기: 주 창
//! 없음] → COM 초기화 (UI 스레드 OLE STA) → 주 창 · 기본 보기 · 폴더 트리 (`MainWindow::create`) → 첫 프레임 ·
//! 시작 요약 1줄 · 메시지 루프 (`MainWindow::run`). 로그 · OS · COM 단계 시간은 여기서, 나머지는 주 창이
//! [`StartupClock`] 에 기록한다 (BR-F-02).
//!
//! 종료 코드 (`winder_core::startup::ExitCode`):
//!
//! | 코드 | 경우 |
//! | --- | --- |
//! | 0 | 정상 종료, 상주 실행 모드 종료 · 이미 실행 중, `--hotkey-off` 성공 |
//! | 2 | OS 빌드 22621 미만 (BR-F-04, AC-34-2) |
//! | 3 | 필수 단계 (COM · 창 · 기본 보기 · 폴더 트리) 실패 (BR-F-05), 상주 실행 모드 시작 실패, `--hotkey-off` 실패 |
//! | 4 | UI 스레드 패닉 (BR-F-14), 경계 밖 패닉 (BR-F-15) |
//!
//! 실행할 때마다 새 프로세스 · 새 창 (BR-F-07, AC-21-1): 단일 인스턴스 검사는 상주 프로세스에만 있다.
//! 명령줄 경로는 주 창이 작업 스레드에서 해석한다 (BR-F-06 · 82). 이 crate 는 `unsafe` 를 쓰지 않는다
//! (Win32 호출은 `winder-shell` · `winder-ui` 의 공개 API 로만).
#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launch;
mod measure;
#[cfg(debug_assertions)]
mod verify;

use std::sync::Arc;
use std::time::Instant;

use winder_core::error::{AppError, ErrorKind};
use winder_core::hotkey::HotkeyCombo;
use winder_core::os::{UNSUPPORTED_OS_MESSAGE, is_supported_build};
use winder_core::startup::{
    ExitCode, LaunchMode, StartupStage, parse_launch_args, startup_failure_message,
};
use winder_core::strings::{StrKey, text_with};
use winder_shell::agent::{self, AgentArgs, AgentExit};
use winder_shell::boundary;
use winder_shell::com::ComApartment;
use winder_shell::hotkey::LaunchHotkey;
use winder_shell::log::{self, LogConfig, LogLevel};
use winder_shell::shell_tasks::ShellTaskHandler;
use winder_shell::system;
use winder_shell::updater;
use winder_shell::{log_error, log_warn};
use winder_ui::{
    FolderObserver, MainWindow, MainWindowConfig, OpsObserver, StartupClock, StartupObserver,
    show_alert,
};

use crate::launch::AppArgs;

fn main() -> std::process::ExitCode {
    let main_start = Instant::now();
    let args = AppArgs::from_env();
    // BR-F-15: 경계를 벗어난 패닉도 종료 코드 4 로 정리한다 (기본 동작 101 대신). 기록은 패닉 훅이 한다.
    let code = boundary::catch_panic("진입점", || run(main_start, args)).unwrap_or(ExitCode::Panic);
    code.into()
}

/// 시작 순서 (BR-F-01).
fn run(main_start: Instant, args: AppArgs) -> ExitCode {
    let mut clock = StartupClock::new(main_start);

    // 1. 로그 (폴더를 만들 수 없으면 디버거 출력만, 시작 실패 사유 아님: BR-F-03).
    let started = Instant::now();
    log::init(LogConfig::for_app());
    clock
        .timing
        .record(StartupStage::LogInit, started.elapsed());

    // 2. 패닉 훅 (로그만, 대화상자 없음: BR-F-14 · 15).
    boundary::install_panic_hook();
    for problem in &args.problems {
        log_warn!("명령줄 옵션 무시: {problem}");
    }

    // 3. OS 확인 (BR-F-04, NFR-12).
    let started = Instant::now();
    let supported = match system::os_build() {
        Ok(build) => {
            let supported = is_supported_build(build);
            if !supported {
                log_error!("지원하지 않는 OS 빌드 {build} (22621 이상 필요)");
            }
            supported
        }
        Err(error) => {
            // 읽지 못하면 막지 않는다 (RtlGetVersion 은 크기만 맞으면 실패하지 않음).
            log_warn!("OS 빌드를 읽지 못했습니다: {error}");
            true
        }
    };
    clock
        .timing
        .record(StartupStage::OsCheck, started.elapsed());

    // 4. 분기: 상주 실행 모드 · 복구 명령은 주 창을 만들지 않는다 (BR-F-01 · 46 · 48).
    let mode = parse_launch_args(&args.launch);
    // 3-1. U20 (FR-66): 받아 둔 새 버전이 있으면 이 exe 를 바꾸고 같은 인수로 다시 실행 (주 창 · 상주 실행 모드).
    if supported
        && !matches!(mode, LaunchMode::HotkeyOff)
        && let Some(exe) = updater::apply_pending(env!("CARGO_PKG_VERSION"))
    {
        match std::process::Command::new(&exe)
            .args(std::env::args_os().skip(1))
            .spawn()
        {
            Ok(_) => return ExitCode::Normal,
            Err(error) => log_warn!("업데이트한 Winder 를 다시 실행하지 못했습니다: {error}"),
        }
    }
    match mode {
        LaunchMode::HotkeyAgent { combo } => {
            if !supported {
                return ExitCode::UnsupportedOs;
            }
            run_agent_mode(&args.launch, combo)
        }
        LaunchMode::HotkeyOff => {
            if !supported {
                return ExitCode::UnsupportedOs;
            }
            hotkey_off()
        }
        LaunchMode::Window { path } => {
            if !supported {
                show_alert(UNSUPPORTED_OS_MESSAGE);
                return ExitCode::UnsupportedOs;
            }
            run_window(clock, path, &args)
        }
    }
}

/// 실행 단축키 상주 실행 모드 (BR-F-48): 메시지 전용 창, 조합 1개 등록, 종료 요청까지 돌아오지 않음.
fn run_agent_mode(launch: &[String], combo: Option<HotkeyCombo>) -> ExitCode {
    // `--agent-instance` 는 시험 인스턴스용 (winder-shell 시험), 앱 실행은 기본 인스턴스.
    let agent_args = AgentArgs::parse(launch).unwrap_or_else(|| AgentArgs::production(combo));
    let exit = agent::run_agent(&agent_args);
    if let AgentExit::Failed(error) = &exit {
        log_error!("실행 단축키 상주 프로세스를 시작하지 못했습니다: {error}");
    }
    exit.exit_code()
}

/// 복구 명령 `--hotkey-off` (BR-F-46): 창 없이 끄기 (BR-F-42) 만 실행하고 끝낸다.
fn hotkey_off() -> ExitCode {
    let result = LaunchHotkey::for_current_exe().and_then(|mut hotkey| hotkey.disable());
    match result {
        Ok(status) => {
            let text = text_with(StrKey::HotkeyOffDone, &[status.label().as_str()]);
            log::write_forced(LogLevel::Info, &text);
            println!("{text}");
            ExitCode::Normal
        }
        Err(error) => {
            log_error!("--hotkey-off 실패: {error}");
            eprintln!(
                "{}",
                text_with(StrKey::HotkeyOffFailed, &[error.summary().as_str()])
            );
            ExitCode::StartupFailed
        }
    }
}

/// 주 창 실행 (BR-F-01 의 COM 초기화부터).
fn run_window(mut clock: StartupClock, path: Option<String>, args: &AppArgs) -> ExitCode {
    // 5. COM (UI 스레드 OLE STA: 셸 컨트롤 · 끌어 놓기). 실패 = 필수 단계 실패 (BR-F-05).
    let started = Instant::now();
    let com = match ComApartment::ole() {
        Ok(com) => com,
        Err(error) => return startup_failed(StartupStage::ComInit, &error),
    };
    clock
        .timing
        .record(StartupStage::ComInit, started.elapsed());

    #[cfg(debug_assertions)]
    let verification = verify::Verification::new(args.verify.as_deref());
    #[cfg(not(debug_assertions))]
    if args.verify.is_some() {
        log_warn!("--verify 는 debug 빌드 전용이라 무시합니다");
    }

    let handler = ShellTaskHandler::new();
    #[cfg(debug_assertions)]
    let handler = verification.install(handler);
    let handler = Arc::new(handler);

    let mut config = MainWindowConfig::new(handler.clone(), clock);
    // U4 (계획 Step C12): 주 창이 그래픽 장치 준비 함수를 넣고 뺄 같은 실행기 (LC-37).
    config.shell_tasks = Some(handler.clone());
    config.open_path = path;
    // U5 (S14): Ctrl+N 이 넘긴 레이아웃 (BR-S-24).
    config.layout = args.layout.unwrap_or_default();
    // U6 (BR-G-02 · 13 · 34): 설정 읽기 · 시작 위치 · 마지막 레이아웃 · 복원 · 세션.
    apply_settings(&mut config, args);
    config.hotkey = match LaunchHotkey::for_current_exe() {
        Ok(hotkey) => Some(hotkey),
        Err(error) => {
            log_warn!("실행 단축키 구성을 만들지 못했습니다: {error}");
            None
        }
    };
    // 조작 측정 관찰자 (`--measure-ops`, U3 LC-33): 있으면 폴더 · 시작 측정 · 자동 검증은 쓰지 않는다
    // (`AppArgs::parse` 가 폴더 · 시작 측정을 비움).
    config.ops_observer = args
        .ops
        .clone()
        .map(|ops| Box::new(measure::ops::OpsMeasureObserver::new(ops)) as Box<dyn OpsObserver>);
    // 폴더 측정 관찰자 (`--measure-folder`, LC-20): 있으면 시작 측정 · 자동 검증은 쓰지 않는다.
    // U4 칼럼뷰 시나리오 (`column*`, LC-45) 는 같은 관찰자 자리에 칼럼뷰 진행기를 넣는다.
    config.folder_observer = args.folder.clone().map(|folder| {
        if folder.scenario.is_split() {
            return Box::new(measure::split::SplitMeasureObserver::new(folder))
                as Box<dyn FolderObserver>;
        }
        if folder.scenario.is_column() {
            return Box::new(measure::column::ColumnMeasureObserver::new(folder))
                as Box<dyn FolderObserver>;
        }
        Box::new(measure::folder::FolderMeasureObserver::new(folder)) as Box<dyn FolderObserver>
    });
    // 시작 관찰자: 측정 모드 (`--measure-startup`) 가 자동 검증 (`--verify`, debug) 보다 먼저.
    config.observer =
        match &args.measure {
            Some(measure) => Some(Box::new(measure::MeasureObserver::new(measure.clone()))
                as Box<dyn StartupObserver>),
            #[cfg(debug_assertions)]
            None if args.folder.is_none() && args.ops.is_none() => verification.observer(),
            #[cfg(debug_assertions)]
            None => None,
            #[cfg(not(debug_assertions))]
            None => None,
        };

    // 6. 주 창 · 기본 보기 · 폴더 트리 (필수 단계, BR-F-05). 만드는 중 패닉은 안내창까지 보인 뒤 돌아온다.
    let window = match MainWindow::create(config) {
        Ok(window) => window,
        Err(error) => {
            return match error.kind {
                ErrorKind::Panic => ExitCode::Panic,
                ErrorKind::Startup(stage) => startup_failed(stage, &error),
                _ => startup_failed(StartupStage::WindowCreate, &error),
            };
        }
    };
    handler.set_owner(Some(window.hwnd()));
    #[cfg(debug_assertions)]
    verification.attach(window.handle());

    // 7. 첫 프레임 · 시작 요약 · 메시지 루프 (주 창).
    let outcome = window.run();
    drop(com);
    outcome.exit_code
}

/// U6 설정 · 세션 (계획 Step G11). 측정 · 검증 모드는 `--config-dir` 이 없으면 사용자 설정을 읽지도 쓰지도 않는다.
fn apply_settings(config: &mut MainWindowConfig, args: &AppArgs) {
    use winder_core::session::SessionFile;
    use winder_core::settings::StartKind;
    use winder_shell::settings::{ConfigPaths, load_settings, read_session};

    let measuring = args.measure.is_some()
        || args.folder.is_some()
        || args.ops.is_some()
        || args.verify.is_some();
    let paths = match &args.config_dir {
        Some(dir) => Some(ConfigPaths::under(dir)),
        None if measuring => None,
        None => match ConfigPaths::user() {
            Ok(paths) => Some(paths),
            Err(error) => {
                log_warn!("설정 폴더를 찾지 못했습니다: {error}");
                None
            }
        },
    };
    let Some(paths) = paths else {
        return;
    };
    let loaded = load_settings(&paths);
    let settings = loaded.report.settings.clone();
    if loaded.report.backup_needed() {
        let items = loaded.report.replaced.join(", ");
        let backup = loaded.backup.clone().unwrap_or_else(|| "-".to_owned());
        config.notices.push(text_with(
            StrKey::SettingsReplaced,
            &[items.as_str(), backup.as_str()],
        ));
    }
    config.save_settings = !loaded.backup_failed;
    config.session = !measuring;

    let restore = args.restore.as_deref().and_then(|name| {
        match read_session(&paths, name).map(|text| SessionFile::from_toml(&text)) {
            Ok(Some(file)) => Some(file),
            Ok(None) => {
                log_warn!("세션 파일을 해석하지 못했습니다: {name}");
                None
            }
            Err(error) => {
                log_warn!("세션 파일을 읽지 못했습니다: {error}");
                None
            }
        }
    });
    if restore.is_some() {
        config.restore = restore;
    } else {
        // 새 창: 명령줄 경로 · 레이아웃이 없을 때만 설정의 시작 위치 · 마지막 레이아웃 (BR-G-10 · 13).
        if config.open_path.is_none() {
            match settings.start.kind {
                StartKind::ThisPc => {}
                StartKind::Desktop => config.start = winder_core::task::Location::desktop(),
                StartKind::Profile => {
                    config.open_path = std::env::var("USERPROFILE").ok();
                }
                StartKind::Folder => {
                    let folder = settings.start.folder.trim().to_owned();
                    if std::path::Path::new(&folder).is_dir() {
                        config.open_path = Some(folder);
                    } else {
                        config
                            .notices
                            .push(text_with(StrKey::StartFolderMissing, &[folder.as_str()]));
                    }
                }
            }
        }
        // U10 FR-42: 레이아웃 기억을 끄면 1분할 + 기본 보기.
        if args.layout.is_none() && settings.general.remember_layout {
            config.layout = settings.last.layout;
            config.views = settings.last.views.clone();
        } else if args.layout.is_none() {
            config.views = vec![settings.general.default_view];
        }
    }
    config.settings = settings;
    config.config_paths = Some(paths);
}
/// 필수 단계 실패 (BR-F-05): 로그 + 안내창 (단계 이름 · 오류 요약 · 로그 파일 경로) → 종료 코드 3.
fn startup_failed(stage: StartupStage, error: &AppError) -> ExitCode {
    log_error!("시작 실패: {} ({error})", stage.display_name());
    let log_path = log::global()
        .and_then(|logger| logger.path())
        .map(|path| path.display().to_string());
    show_alert(&startup_failure_message(
        stage,
        &error.summary(),
        log_path.as_deref(),
    ));
    ExitCode::StartupFailed
}
