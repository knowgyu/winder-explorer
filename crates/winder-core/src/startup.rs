//! 시작 단계 · 시간 · 종료 코드 · 명령줄 분기 (C-33, BR-F-01 ~ BR-F-07, BR-F-14, BR-F-46, BR-F-48).

use std::time::Duration;

use crate::hotkey::{AGENT_ARG, HOTKEY_OFF_ARG, HotkeyCombo};
use crate::strings::{StrKey, text, text_with};

/// 시작 단계 (BR-F-01 순서).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StartupStage {
    /// 로그 초기화.
    LogInit,
    /// OS 빌드 확인.
    OsCheck,
    /// UI 스레드 COM 초기화 (STA).
    ComInit,
    /// 설정 로드 (U6).
    SettingsLoad,
    /// 비정상 종료 세션 확인 (U6).
    OrphanCheck,
    /// 주 창 생성.
    WindowCreate,
    /// 기본 보기 (`IExplorerBrowser`) 생성.
    BrowserCreate,
    /// 폴더 트리 생성.
    TreeCreate,
    /// 첫 프레임 표시.
    FirstFrame,
}

impl StartupStage {
    /// BR-F-01 순서의 전체 단계.
    pub const ALL: [StartupStage; 9] = [
        StartupStage::LogInit,
        StartupStage::OsCheck,
        StartupStage::ComInit,
        StartupStage::SettingsLoad,
        StartupStage::OrphanCheck,
        StartupStage::WindowCreate,
        StartupStage::BrowserCreate,
        StartupStage::TreeCreate,
        StartupStage::FirstFrame,
    ];

    /// 시작 요약 로그용 짧은 이름 (BR-F-02).
    pub fn name(self) -> &'static str {
        match self {
            StartupStage::LogInit => "log",
            StartupStage::OsCheck => "os",
            StartupStage::ComInit => "com",
            StartupStage::SettingsLoad => "settings",
            StartupStage::OrphanCheck => "orphan",
            StartupStage::WindowCreate => "window",
            StartupStage::BrowserCreate => "browser",
            StartupStage::TreeCreate => "tree",
            StartupStage::FirstFrame => "frame",
        }
    }

    /// 안내창용 이름 (BR-F-05, 문자열 표).
    pub fn display_name(self) -> &'static str {
        text(match self {
            StartupStage::LogInit => StrKey::StageLogInit,
            StartupStage::OsCheck => StrKey::StageOsCheck,
            StartupStage::ComInit => StrKey::StageComInit,
            StartupStage::SettingsLoad => StrKey::StageSettingsLoad,
            StartupStage::OrphanCheck => StrKey::StageOrphanCheck,
            StartupStage::WindowCreate => StrKey::StageWindowCreate,
            StartupStage::BrowserCreate => StrKey::StageBrowserCreate,
            StartupStage::TreeCreate => StrKey::StageTreeCreate,
            StartupStage::FirstFrame => StrKey::StageFirstFrame,
        })
    }

    /// 실패하면 시작을 멈추는 필수 단계인지 (BR-F-05: COM · 창 · 기본 보기 · 폴더 트리).
    /// 로그 초기화 실패는 시작 실패 사유가 아님 (BR-F-03).
    pub fn is_required(self) -> bool {
        matches!(
            self,
            StartupStage::ComInit
                | StartupStage::WindowCreate
                | StartupStage::BrowserCreate
                | StartupStage::TreeCreate
        )
    }
}

/// 단계별 소요 시간 (BR-F-02, TV-04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupTiming {
    stages: Vec<(StartupStage, Duration)>,
    /// `main` 진입부터 첫 프레임까지.
    pub total: Duration,
    /// 프로세스 생성 시각 (`GetProcessTimes`) 부터 첫 프레임까지 (NFR-01 측정값, 설계 Q8-A).
    pub since_process_create: Option<Duration>,
}

impl StartupTiming {
    /// 빈 기록.
    pub fn new() -> Self {
        Self::default()
    }

    /// 단계 시간 기록. 같은 단계를 다시 기록하면 더한다.
    pub fn record(&mut self, stage: StartupStage, elapsed: Duration) {
        if let Some(entry) = self.stages.iter_mut().find(|(s, _)| *s == stage) {
            entry.1 += elapsed;
        } else {
            self.stages.push((stage, elapsed));
        }
    }

    /// 한 단계의 기록 시간.
    pub fn stage(&self, stage: StartupStage) -> Option<Duration> {
        self.stages
            .iter()
            .find(|(s, _)| *s == stage)
            .map(|(_, d)| *d)
    }

    /// 기록된 단계를 BR-F-01 순서로.
    pub fn stages(&self) -> Vec<(StartupStage, Duration)> {
        StartupStage::ALL
            .iter()
            .filter_map(|&s| self.stage(s).map(|d| (s, d)))
            .collect()
    }

    /// 시작 요약 1줄 (BR-F-02, release 에서도 Info 로 기록).
    ///
    /// 형식: `startup total=..ms process=..ms log=..ms os=..ms com=..ms window=..ms browser=..ms
    /// tree=..ms frame=..ms` (밀리초 소수 1자리, 기록된 단계만 BR-F-01 순서로).
    pub fn summary_line(&self) -> String {
        let mut line = format!("startup total={}ms", millis(self.total));
        if let Some(process) = self.since_process_create {
            line.push_str(&format!(" process={}ms", millis(process)));
        }
        for (stage, elapsed) in self.stages() {
            line.push_str(&format!(" {}={}ms", stage.name(), millis(elapsed)));
        }
        line
    }
}

/// 첫 폴더 표시 완료 (기본 보기 이동 완료 이벤트) 1줄 (BR-F-02, 리뷰 Low).
/// `since_process_create` = 프로세스 생성 시각부터 첫 이동 완료까지.
pub fn ready_line(since_process_create: Duration) -> String {
    format!("startup ready={}ms", millis(since_process_create))
}

/// 밀리초 소수 1자리 (`110.6`).
fn millis(d: Duration) -> String {
    format!("{:.1}", d.as_secs_f64() * 1000.0)
}

/// 프로세스 종료 코드 (BR-F-04 · 05 · 14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitCode {
    /// 0 = 정상 종료.
    Normal,
    /// 2 = 지원하지 않는 OS (BR-F-04, AC-34-2).
    UnsupportedOs,
    /// 3 = 필수 기능 시작 실패 (BR-F-05).
    StartupFailed,
    /// 4 = 경계 밖 패닉 (BR-F-14 · 15).
    Panic,
}

impl ExitCode {
    /// 숫자 코드.
    pub fn code(self) -> u8 {
        match self {
            ExitCode::Normal => 0,
            ExitCode::UnsupportedOs => 2,
            ExitCode::StartupFailed => 3,
            ExitCode::Panic => 4,
        }
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        std::process::ExitCode::from(code.code())
    }
}

/// 시작 실패 안내 문구 (BR-F-05). 로그 파일이 없으면 (BR-F-03) 경로 줄을 뺀다.
pub fn startup_failure_message(
    stage: StartupStage,
    error_summary: &str,
    log_path: Option<&str>,
) -> String {
    let mut message = text_with(
        StrKey::StartupFailed,
        &[stage.display_name(), error_summary],
    );
    if let Some(path) = log_path {
        message.push_str("\n\n");
        message.push_str(&text_with(StrKey::StartupLogPath, &[path]));
    }
    message
}

/// UI 스레드 패닉으로 창을 닫을 때 안내 문구 (BR-F-14, 종료 코드 4). 문구 = [`StrKey::PanicExit`].
pub const PANIC_EXIT_MESSAGE: &str = text(StrKey::PanicExit);

/// 명령줄로 정한 실행 방식 (BR-F-01 분기).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchMode {
    /// 주 창. `path` = 명령줄 경로 (작업 스레드에서 해석, 실패하면 시작 위치, BR-F-06 · 82).
    Window {
        /// 열 경로 (해석 전 문자열).
        path: Option<String>,
    },
    /// 실행 단축키 상주 실행 모드 (BR-F-48). `combo` = 명령줄에 준 조합 (없거나 잘못되면 `None`,
    /// 이때 상주 프로세스는 기본 조합 또는 설정값을 쓴다).
    HotkeyAgent {
        /// 등록할 조합.
        combo: Option<HotkeyCombo>,
    },
    /// 복구 명령: 창 없이 실행 단축키 끄기만 실행 (BR-F-46).
    HotkeyOff,
}

/// 명령줄 인수 (`argv[0]` 제외) → 실행 방식.
///
/// - 첫 인수가 [`HOTKEY_OFF_ARG`] → [`LaunchMode::HotkeyOff`]
/// - 첫 인수가 [`AGENT_ARG`] → [`LaunchMode::HotkeyAgent`] (다음 인수 = 조합)
/// - 그 밖 = 주 창, 첫 인수를 경로로 사용 (나머지 무시, BR-F-06)
pub fn parse_launch_args<I, S>(args: I) -> LaunchMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = args.into_iter();
    let Some(first) = args.next() else {
        return LaunchMode::Window { path: None };
    };
    let first = first.as_ref();
    if first.eq_ignore_ascii_case(HOTKEY_OFF_ARG) {
        LaunchMode::HotkeyOff
    } else if first.eq_ignore_ascii_case(AGENT_ARG) {
        let combo = args.next().and_then(|text| text.as_ref().parse().ok());
        LaunchMode::HotkeyAgent { combo }
    } else if first.trim().is_empty() {
        LaunchMode::Window { path: None }
    } else {
        LaunchMode::Window {
            path: Some(first.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_micros(n * 1000)
    }

    #[test]
    fn summary_line_lists_recorded_stages_in_startup_order() {
        let mut timing = StartupTiming::new();
        timing.record(StartupStage::WindowCreate, ms(10));
        timing.record(StartupStage::LogInit, ms(2));
        timing.record(StartupStage::LogInit, Duration::from_micros(500));
        timing.total = Duration::from_micros(110_640);
        timing.since_process_create = Some(ms(150));
        assert_eq!(
            timing.summary_line(),
            "startup total=110.6ms process=150.0ms log=2.5ms window=10.0ms"
        );
        assert_eq!(ready_line(ms(127)), "startup ready=127.0ms");
    }

    #[test]
    fn exit_codes_match_the_rules() {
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

    #[test]
    fn launch_args_select_the_mode() {
        let none: [&str; 0] = [];
        assert_eq!(parse_launch_args(none), LaunchMode::Window { path: None });
        assert_eq!(parse_launch_args(["--HOTKEY-OFF"]), LaunchMode::HotkeyOff);
        assert_eq!(
            parse_launch_args(["--hotkey-agent", "ctrl+shift+f5"]),
            LaunchMode::HotkeyAgent {
                combo: Some("Ctrl+Shift+F5".parse().unwrap())
            }
        );
        assert_eq!(
            parse_launch_args(["--hotkey-agent", "ctrl+e"]),
            LaunchMode::HotkeyAgent { combo: None }
        );
        assert_eq!(
            parse_launch_args([r"C:\Users", "extra"]),
            LaunchMode::Window {
                path: Some(r"C:\Users".to_owned())
            }
        );
    }

    #[test]
    fn failure_message_names_the_stage() {
        let text = startup_failure_message(StartupStage::TreeCreate, "x", Some(r"C:\l.log"));
        assert_eq!(
            text,
            "Winder 를 시작하지 못했습니다: 폴더 트리 생성 (x)\n\n로그: C:\\l.log"
        );
        assert!(!startup_failure_message(StartupStage::ComInit, "x", None).contains("로그"));
    }
}
