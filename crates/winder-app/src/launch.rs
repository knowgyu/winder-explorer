//! 앱 전용 명령줄 옵션 (측정 · 검증) 을 먼저 떼어 내고, 나머지를 `winder_core::startup::parse_launch_args`
//! (BR-F-01 분기: 주 창 · `--hotkey-agent` · `--hotkey-off`) 에 넘긴다.
//!
//! | 옵션 | 빌드 | 내용 |
//! | --- | --- | --- |
//! | `--measure-startup` | 모두 | TV-04 반복용: 시작 측정 1회 (첫 프레임 · `ready` · 참고 지표 2개 · 메모리) 를 CSV 1줄로 쓰고 창을 닫음 |
//! | `--measure-folder <경로>` | 모두 | U2 폴더 측정 1회 (LC-20): `<경로>` 로 시나리오를 실행하고 CSV 1줄을 쓴 뒤 창을 닫음. `--measure-startup` 보다 우선 |
//! | `--measure-scenario <이름>` | 모두 | (`--measure-folder` 와 함께) `navigate` (기본) · `idle` · `filter` · `complete` · `zip`, U4 칼럼뷰 `column` · `column-large` · `column-deep` · `column-preview` · `column-watch` · `column-idle` (계획 C18) |
//! | `--measure-ops <시나리오>` | 모두 | U3 조작 측정 1회 (LC-33): `clipboard` · `longcopy` · `concurrent` · `drag` · `closewait` 를 실행하고 CSV 1줄을 쓴 뒤 스스로 끝남. `--measure-folder` · `--measure-startup` 보다 우선 |
//! | `--measure-src <폴더>` | 모두 | (`--measure-ops` 와 함께, 필수) 조작할 항목이 든 폴더 (zip 도 폴더) |
//! | `--measure-dst <폴더>` | 모두 | (`--measure-ops` 와 함께) 붙여넣기 · 드롭 대상 폴더 (`clipboard` 밖 시나리오는 필수) |
//! | `--measure-via <경로>` | 모두 | (`--measure-ops` 와 함께) `longcopy` · `closewait` 조작 경로: `button` (기본, 명령 모음) · `paste` (기본 보기 Ctrl+C · Ctrl+V) |
//! | `--measure-out <파일>` | 모두 | (측정 모드와 함께) 측정 CSV 경로 (기본 `%LOCALAPPDATA%\Winder\verify\startup-runs.csv` · `folder-runs.csv` · `ops-runs.csv`) |
//! | `--measure-idle <초>` | 모두 | (측정 모드와 함께) 측정 뒤 유휴 대기 후 메모리를 다시 읽음 (NFR-04: 60) |
//! | `--verify <항목>` | debug | 첫 프레임 뒤 기술 검증을 차례로 실행하고 창을 닫음. 항목 = `safe` 또는 `TV-01,TV-05` 형식 |
//!
//! 옵션 이름은 대소문자를 가리지 않는다. 경로처럼 보이는 첫 인수는 그대로 남겨 주 창 시작 경로가 된다
//! (BR-F-06).

use std::path::PathBuf;

use winder_core::layout::{LayoutKind, LayoutModel, parse_ratios};

/// 시작 측정 옵션 (`--measure-startup`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeasureArgs {
    /// CSV 경로 (`None` = 기본 경로).
    pub out: Option<PathBuf>,
    /// 측정 뒤 유휴 대기 (초).
    pub idle_secs: u64,
}

/// 폴더 측정 시나리오 (`--measure-scenario`, LC-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolderScenario {
    /// 폴더 이동: 첫 화면 · 전체 열거 (NFR-02).
    #[default]
    Navigate,
    /// 이동 뒤 유휴 메모리 (NFR-04 (1)).
    Idle,
    /// 이름 필터 입력 (NFR-03 필터 · 입력 지연, AC-10-3).
    Filter,
    /// 주소창 자동 완성 (NFR-03 입력 지연).
    Complete,
    /// zip 열기 · 스크롤 (NFR-06 zip).
    Zip,
    /// U4 칼럼뷰 전환 · 열 선택 · ↓ 이동 · 키 반복 · 두 번째 전환 (NFR-05, NFR-03 첫 그리기).
    Column,
    /// U4 1만 항목 열 열기 · 끝까지 스크롤 (NFR-02 칼럼뷰).
    ColumnLarge,
    /// U4 깊이 12 경로 주소 이동 (NFR-02 · 05 깊은 경로).
    ColumnDeep,
    /// U4 미리보기 선택 · 취소 · 기본 보기 미리보기 창 (NFR-03 미리보기).
    ColumnPreview,
    /// U4 변경 잦은 1만 항목 열 감시 다시 열거 (NFR-03 자동 갱신).
    ColumnWatch,
    /// U4 칼럼뷰 실사용 상태 유휴 메모리 (NFR-04 (2)).
    ColumnIdle,
    /// U5 레이아웃 5종 전환 · 활성 pane 바꾸기 (NFR-03, AC-17-1).
    Split,
    /// U5 4분할 경계 끌기 (NFR-03).
    SplitDrag,
    /// U5 4분할 유휴 메모리 (NFR-04 (3)).
    SplitIdle,
    /// U5 pane 열거 멈춤 주입 격리 (NFR-06, debug 빌드).
    SplitFault,
    /// 탭 오가기 (1만 항목 탭 ↔ 상위 폴더 탭): 전환 첫 그리기 · 항목 표시 · UI 단일 작업.
    Tabs,
    /// 탭 8개를 연 뒤 유휴 메모리 (NFR-04).
    TabsIdle,
}

impl FolderScenario {
    /// 명령줄 · CSV 이름.
    pub fn name(self) -> &'static str {
        match self {
            Self::Navigate => "navigate",
            Self::Idle => "idle",
            Self::Filter => "filter",
            Self::Complete => "complete",
            Self::Zip => "zip",
            Self::Column => "column",
            Self::ColumnLarge => "column-large",
            Self::ColumnDeep => "column-deep",
            Self::ColumnPreview => "column-preview",
            Self::ColumnWatch => "column-watch",
            Self::ColumnIdle => "column-idle",
            Self::Split => "split",
            Self::SplitDrag => "split-drag",
            Self::SplitIdle => "split-idle",
            Self::SplitFault => "split-fault",
            Self::Tabs => "tabs",
            Self::TabsIdle => "tabs-idle",
        }
    }

    /// U4 칼럼뷰 시나리오 (`measure/column.rs` 가 진행).
    pub fn is_column(self) -> bool {
        matches!(
            self,
            Self::Column
                | Self::ColumnLarge
                | Self::ColumnDeep
                | Self::ColumnPreview
                | Self::ColumnWatch
                | Self::ColumnIdle
        )
    }

    /// U5 분할 · 탭 시나리오 (`measure/split.rs` 가 진행).
    pub fn is_split(self) -> bool {
        matches!(
            self,
            Self::Split
                | Self::SplitDrag
                | Self::SplitIdle
                | Self::SplitFault
                | Self::Tabs
                | Self::TabsIdle
        )
    }

    /// 전체 시나리오 (`tools/measure-folder.ps1 -Scenario` 이름 순).
    pub const ALL: [Self; 17] = [
        Self::Navigate,
        Self::Idle,
        Self::Filter,
        Self::Complete,
        Self::Zip,
        Self::Column,
        Self::ColumnLarge,
        Self::ColumnDeep,
        Self::ColumnPreview,
        Self::ColumnWatch,
        Self::ColumnIdle,
        Self::Split,
        Self::SplitDrag,
        Self::SplitIdle,
        Self::SplitFault,
        Self::Tabs,
        Self::TabsIdle,
    ];

    /// 이름 해석 (대소문자 무시).
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|s| value.trim().eq_ignore_ascii_case(s.name()))
    }
}

/// 폴더 측정 옵션 (`--measure-folder`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderArgs {
    /// 시험 폴더 · zip 경로.
    pub path: String,
    /// 시나리오.
    pub scenario: FolderScenario,
    /// CSV 경로 · 유휴 대기 (`--measure-out` · `--measure-idle` 공용).
    pub common: MeasureArgs,
}

/// 조작 측정 시나리오 (`--measure-ops`, U3 LC-33, domain-entities `OpsScenario`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsScenario {
    /// 복사 10회 · 잘라내기 10회 (NFR-03 클립보드).
    Clipboard,
    /// 긴 복사 1건 (NFR-03 긴 조작, AC-12-2).
    LongCopy,
    /// 동시 복사 8건 (NFR-03 동시).
    Concurrent,
    /// breadcrumb 로컬 구간 드래그 · 드롭 (NFR-03 드래그).
    Drag,
    /// 복사 중 창 닫기 → 작업 끝에 종료 (NFR-04 · 07 숨김).
    CloseWait,
}

impl OpsScenario {
    /// 전체 (명령줄 이름 순서).
    pub const ALL: [OpsScenario; 5] = [
        Self::Clipboard,
        Self::LongCopy,
        Self::Concurrent,
        Self::Drag,
        Self::CloseWait,
    ];

    /// 명령줄 · CSV 이름.
    pub fn name(self) -> &'static str {
        match self {
            Self::Clipboard => "clipboard",
            Self::LongCopy => "longcopy",
            Self::Concurrent => "concurrent",
            Self::Drag => "drag",
            Self::CloseWait => "closewait",
        }
    }

    /// 이름 해석 (대소문자 무시).
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|s| value.trim().eq_ignore_ascii_case(s.name()))
    }

    /// 붙여넣기 · 드롭 대상 폴더가 필요한지.
    pub fn needs_dst(self) -> bool {
        self != Self::Clipboard
    }
}

/// 조작 경로 (`--measure-via`, `longcopy` · `closewait`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpsVia {
    /// Winder 명령 모음 복사 · 붙여넣기 (Winder 조작 = 조작 스레드).
    #[default]
    Button,
    /// 기본 보기 Ctrl+C · Ctrl+V (셸 복사 엔진, 셸 프로세스 참조).
    Paste,
}

impl OpsVia {
    /// 명령줄 이름.
    pub fn name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Paste => "paste",
        }
    }

    /// 이름 해석 (대소문자 무시).
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Button, Self::Paste]
            .into_iter()
            .find(|v| value.trim().eq_ignore_ascii_case(v.name()))
    }
}

/// 조작 측정 옵션 (`--measure-ops`, 계약 = `tools/measure-ops.ps1` 머리말).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpsArgs {
    /// 시나리오.
    pub scenario: OpsScenario,
    /// 조작할 항목이 든 폴더 (zip 도 폴더).
    pub src: String,
    /// 붙여넣기 · 드롭 대상 폴더 (`clipboard` = 없음).
    pub dst: Option<String>,
    /// 조작 경로 (`longcopy` · `closewait`, 그 밖에는 쓰지 않음).
    pub via: OpsVia,
    /// CSV 경로 (`None` = 기본 경로).
    pub out: Option<PathBuf>,
}

/// 앱 명령줄.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppArgs {
    /// 시작 측정 모드.
    pub measure: Option<MeasureArgs>,
    /// 폴더 측정 모드 (있으면 시작 측정 모드는 쓰지 않음).
    pub folder: Option<FolderArgs>,
    /// 조작 측정 모드 (있으면 폴더 · 시작 측정 모드는 쓰지 않음).
    pub ops: Option<OpsArgs>,
    /// 자동 검증 항목 문자열 (`--verify`, debug 빌드에서만 사용).
    pub verify: Option<String>,
    /// U5 새 창 레이아웃 (숨은 옵션 `--layout <1|2|2v|3|4>` · `--ratios <x>,<y>`, Ctrl+N 이 넘김, BR-S-24).
    /// 잘못된 값 = 무시하고 1분할.
    pub layout: Option<LayoutModel>,
    /// U6 설정 · 세션 폴더 바꾸기 (숨은 옵션 `--config-dir <폴더>`, 측정 · 검증 · 시험용, 사용자 설정 보호).
    pub config_dir: Option<PathBuf>,
    /// U6 세션 복원 (숨은 옵션 `--restore <세션 파일 이름>`, 복원 배너가 나머지 창을 열 때 넘김, BR-G-34).
    pub restore: Option<String>,
    /// 앱 옵션을 뺀 나머지 (`parse_launch_args` 입력).
    pub launch: Vec<String>,
    /// 읽지 못한 옵션 값 (로그 경고용).
    pub problems: Vec<String>,
}

const MEASURE_STARTUP: &str = "--measure-startup";
const MEASURE_OUT: &str = "--measure-out";
const MEASURE_IDLE: &str = "--measure-idle";
const MEASURE_FOLDER: &str = "--measure-folder";
const MEASURE_SCENARIO: &str = "--measure-scenario";
const MEASURE_OPS: &str = "--measure-ops";
const MEASURE_SRC: &str = "--measure-src";
const MEASURE_DST: &str = "--measure-dst";
const MEASURE_VIA: &str = "--measure-via";
const VERIFY: &str = "--verify";
const LAYOUT: &str = "--layout";
const RATIOS: &str = "--ratios";
/// U6 숨은 옵션: 설정 · 세션 폴더.
pub const CONFIG_DIR: &str = "--config-dir";
/// U6 숨은 옵션: 복원할 세션 파일 이름.
pub const RESTORE: &str = "--restore";
/// 유휴 대기 상한 (초).
const MAX_IDLE_SECS: u64 = 3600;

impl AppArgs {
    /// 이 프로세스의 명령줄 (`argv[0]` 제외). UTF-16 으로 표현할 수 없는 인수는 대체 문자로 바꾼다.
    pub fn from_env() -> Self {
        let args: Vec<String> = std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        Self::parse(&args)
    }

    /// `argv[0]` 을 뺀 인수 해석.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Self {
        let mut parsed = Self::default();
        let mut measure = false;
        let mut options = MeasureArgs::default();
        let mut folder: Option<String> = None;
        let mut scenario = Some(FolderScenario::default());
        let mut ops = OpsOptions::default();
        let mut layout = LayoutModel::default();
        let mut iter = args.iter().map(AsRef::as_ref);
        while let Some(arg) = iter.next() {
            if ops.take(arg, &mut iter, &mut parsed.problems) {
                continue;
            }
            if arg.eq_ignore_ascii_case(MEASURE_STARTUP) {
                measure = true;
            } else if arg.eq_ignore_ascii_case(MEASURE_OUT) {
                match iter.next() {
                    Some(path) if !path.trim().is_empty() => {
                        options.out = Some(PathBuf::from(path.trim()));
                    }
                    // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    _ => parsed.problems.push(format!("{MEASURE_OUT} 값 없음")),
                }
            } else if arg.eq_ignore_ascii_case(MEASURE_IDLE) {
                match iter.next().map(|v| v.trim().parse::<u64>()) {
                    Some(Ok(secs)) => options.idle_secs = secs.min(MAX_IDLE_SECS),
                    _ => parsed
                        .problems
                        // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                        .push(format!("{MEASURE_IDLE} 값이 숫자가 아님")),
                }
            } else if arg.eq_ignore_ascii_case(MEASURE_FOLDER) {
                match iter.next() {
                    Some(path) if !path.trim().is_empty() => folder = Some(path.trim().to_owned()),
                    // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    _ => parsed.problems.push(format!("{MEASURE_FOLDER} 값 없음")),
                }
            } else if arg.eq_ignore_ascii_case(MEASURE_SCENARIO) {
                scenario = iter.next().and_then(FolderScenario::parse);
                if scenario.is_none() {
                    parsed
                        .problems
                        // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                        .push(format!("{MEASURE_SCENARIO} 값이 시나리오 이름이 아님"));
                }
            } else if arg.eq_ignore_ascii_case(CONFIG_DIR) {
                match iter.next() {
                    Some(dir) if !dir.trim().is_empty() => {
                        parsed.config_dir = Some(PathBuf::from(dir.trim()));
                    }
                    // check:diagnostic-context: 숨은 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    _ => parsed.problems.push(format!("{CONFIG_DIR} 값 없음")),
                }
            } else if arg.eq_ignore_ascii_case(RESTORE) {
                match iter.next() {
                    Some(name) if winder_core::session::parse_session_file_name(name).is_some() => {
                        parsed.restore = Some(name.to_owned());
                    }
                    _ => parsed
                        .problems
                        // check:diagnostic-context: 숨은 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                        .push(format!("{RESTORE} 값이 세션 파일 이름이 아님")),
                }
            } else if arg.eq_ignore_ascii_case(LAYOUT) {
                match iter.next().and_then(LayoutKind::from_name) {
                    Some(kind) => layout.kind = kind,
                    None => parsed
                        .problems
                        // check:diagnostic-context: 숨은 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                        .push(format!("{LAYOUT} 값이 레이아웃 이름이 아님")),
                }
            } else if arg.eq_ignore_ascii_case(RATIOS) {
                match iter.next().and_then(parse_ratios) {
                    Some(ratios) => layout.ratios = ratios,
                    None => parsed
                        .problems
                        // check:diagnostic-context: 숨은 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                        .push(format!("{RATIOS} 값이 0 ~ 1 비율 2개가 아님")),
                }
            } else if arg.eq_ignore_ascii_case(VERIFY) {
                match iter.next() {
                    Some(list) => parsed.verify = Some(list.to_owned()),
                    // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    None => parsed.problems.push(format!("{VERIFY} 값 없음")),
                }
            } else {
                parsed.launch.push(arg.to_owned());
            }
        }
        // 조작 측정 = 시나리오 · 필요한 폴더가 모두 맞을 때만 (아니면 보통 창으로 실행하고 경고만).
        parsed.ops = ops.finish(options.out.clone(), &mut parsed.problems);
        // 폴더 측정 = 경로 · 시나리오가 모두 맞을 때만 (잘못된 시나리오는 보통 창으로 실행하고 경고만).
        parsed.folder =
            folder
                .zip(scenario)
                .filter(|_| parsed.ops.is_none())
                .map(|(path, scenario)| FolderArgs {
                    path,
                    scenario,
                    common: options.clone(),
                });
        parsed.layout = (layout != LayoutModel::default()).then_some(layout);
        parsed.measure =
            (measure && parsed.folder.is_none() && parsed.ops.is_none()).then_some(options);
        parsed
    }
}

/// `--measure-ops` 계열 옵션 모으기.
#[derive(Debug, Default)]
struct OpsOptions {
    /// `--measure-ops` 가 있었음.
    requested: bool,
    scenario: Option<OpsScenario>,
    src: Option<String>,
    dst: Option<String>,
    via: Option<OpsVia>,
}

impl OpsOptions {
    /// `arg` 가 조작 측정 옵션이면 값을 읽고 `true`.
    fn take<'a>(
        &mut self,
        arg: &str,
        iter: &mut impl Iterator<Item = &'a str>,
        problems: &mut Vec<String>,
    ) -> bool {
        let name = [MEASURE_OPS, MEASURE_SRC, MEASURE_DST, MEASURE_VIA]
            .into_iter()
            .find(|name| arg.eq_ignore_ascii_case(name));
        let Some(name) = name else {
            return false;
        };
        let value = iter
            .next()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        let Some(value) = value else {
            // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
            problems.push(format!("{name} 값 없음"));
            if name == MEASURE_OPS {
                self.requested = true;
            }
            return true;
        };
        match name {
            MEASURE_OPS => {
                self.requested = true;
                self.scenario = OpsScenario::parse(&value);
                if self.scenario.is_none() {
                    // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    problems.push(format!("{MEASURE_OPS} 값이 시나리오 이름이 아님"));
                }
            }
            MEASURE_SRC => self.src = Some(value),
            MEASURE_DST => self.dst = Some(value),
            _ => {
                self.via = OpsVia::parse(&value);
                if self.via.is_none() {
                    // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
                    problems.push(format!("{MEASURE_VIA} 값이 button · paste 가 아님"));
                }
            }
        }
        true
    }

    /// 조작 측정 옵션 (시나리오 · 필요한 폴더가 모두 있을 때만).
    fn finish(self, out: Option<PathBuf>, problems: &mut Vec<String>) -> Option<OpsArgs> {
        if !self.requested {
            return None;
        }
        let scenario = self.scenario?;
        let Some(src) = self.src else {
            // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
            problems.push(format!("{MEASURE_OPS} 에 {MEASURE_SRC} 없음"));
            return None;
        };
        if scenario.needs_dst() && self.dst.is_none() {
            // check:diagnostic-context: 개발용 옵션 문제 (로그 `명령줄 옵션 무시` 문맥).
            problems.push(format!("{MEASURE_OPS} 에 {MEASURE_DST} 없음"));
            return None;
        }
        Some(OpsArgs {
            scenario,
            src,
            dst: self.dst,
            via: self.via.unwrap_or_default(),
            out,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winder_core::startup::{LaunchMode, parse_launch_args};

    #[test]
    fn app_options_are_removed_before_the_launch_mode() {
        let args = AppArgs::parse(&[
            "--Measure-Startup",
            r"C:\Windows",
            "--measure-out",
            r"C:\tmp\runs.csv",
            "--measure-idle",
            "60",
        ]);
        assert_eq!(
            args.measure,
            Some(MeasureArgs {
                out: Some(PathBuf::from(r"C:\tmp\runs.csv")),
                idle_secs: 60,
            })
        );
        assert_eq!(
            parse_launch_args(&args.launch),
            LaunchMode::Window {
                path: Some(r"C:\Windows".to_owned())
            }
        );
        assert!(args.problems.is_empty());
    }

    #[test]
    fn launch_modes_pass_through() {
        let off = AppArgs::parse(&["--hotkey-off"]);
        assert_eq!(parse_launch_args(&off.launch), LaunchMode::HotkeyOff);
        assert_eq!(off.measure, None);
        let agent = AppArgs::parse(&["--hotkey-agent", "Ctrl+Alt+E"]);
        assert!(matches!(
            parse_launch_args(&agent.launch),
            LaunchMode::HotkeyAgent { combo: Some(_) }
        ));
        let none = AppArgs::parse::<&str>(&[]);
        assert_eq!(
            parse_launch_args(&none.launch),
            LaunchMode::Window { path: None }
        );
    }

    #[test]
    fn missing_option_values_are_reported_not_used_as_paths() {
        let args = AppArgs::parse(&["--verify"]);
        assert_eq!(args.verify, None);
        assert!(args.launch.is_empty());
        assert_eq!(args.problems.len(), 1);
        let args = AppArgs::parse(&["--measure-idle", "x", "--verify", "safe"]);
        assert_eq!(args.verify.as_deref(), Some("safe"));
        assert_eq!(args.problems.len(), 1);
        // 측정 모드는 `--measure-startup` 만 켠다.
        assert_eq!(args.measure, None);
        let args = AppArgs::parse(&["--measure-out", "a.csv"]);
        assert_eq!(args.measure, None);
    }

    #[test]
    fn column_scenarios_use_the_script_names() {
        // tools/measure-folder.ps1 -Scenario 이름 (C11 계약) 과 같아야 한다.
        let names: Vec<&str> = FolderScenario::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(
            names,
            [
                "navigate",
                "idle",
                "filter",
                "complete",
                "zip",
                "column",
                "column-large",
                "column-deep",
                "column-preview",
                "column-watch",
                "column-idle",
                "split",
                "split-drag",
                "split-idle",
                "split-fault",
                "tabs",
                "tabs-idle",
            ]
        );
        for scenario in FolderScenario::ALL {
            assert_eq!(FolderScenario::parse(scenario.name()), Some(scenario));
            assert_eq!(scenario.is_column(), scenario.name().starts_with("column"));
        }
        let args = AppArgs::parse(&[
            "--measure-folder",
            r"C:\Temp\winder-measure\deep",
            "--measure-scenario",
            "column-idle",
            "--measure-idle",
            "60",
        ]);
        let folder = args.folder.expect("폴더 측정");
        assert_eq!(folder.scenario, FolderScenario::ColumnIdle);
        assert_eq!(folder.common.idle_secs, 60);
    }

    #[test]
    fn folder_measure_options_take_the_path_and_scenario() {
        let args = AppArgs::parse(&[
            "--measure-folder",
            r"C:\Temp\winder-measure\files-10000",
            "--Measure-Scenario",
            "FILTER",
            "--measure-out",
            r"C:\tmp\folder.csv",
            "--measure-startup",
        ]);
        assert_eq!(
            args.folder,
            Some(FolderArgs {
                path: r"C:\Temp\winder-measure\files-10000".to_owned(),
                scenario: FolderScenario::Filter,
                common: MeasureArgs {
                    out: Some(PathBuf::from(r"C:\tmp\folder.csv")),
                    idle_secs: 0,
                },
            })
        );
        // 폴더 측정이 우선, 시험 경로는 주 창 시작 경로가 되지 않음.
        assert_eq!(args.measure, None);
        assert_eq!(
            parse_launch_args(&args.launch),
            LaunchMode::Window { path: None }
        );
        assert!(args.problems.is_empty());
    }

    #[test]
    fn ops_measure_takes_the_script_contract() {
        let args = AppArgs::parse(&[
            "--measure-ops",
            "CloseWait",
            "--measure-src",
            r"C:\T\ops\src\big",
            "--measure-dst",
            r"C:\T\ops\out",
            "--measure-via",
            "paste",
            "--measure-out",
            r"C:\T\winder-ops.csv",
            "--measure-folder",
            r"C:\T\x",
            "--measure-startup",
        ]);
        assert_eq!(
            args.ops,
            Some(OpsArgs {
                scenario: OpsScenario::CloseWait,
                src: r"C:\T\ops\src\big".to_owned(),
                dst: Some(r"C:\T\ops\out".to_owned()),
                via: OpsVia::Paste,
                out: Some(PathBuf::from(r"C:\T\winder-ops.csv")),
            })
        );
        // 조작 측정이 우선, 측정 경로는 주 창 시작 경로가 되지 않음.
        assert_eq!(args.folder, None);
        assert_eq!(args.measure, None);
        assert!(args.launch.is_empty());
        assert!(args.problems.is_empty());
    }

    #[test]
    fn ops_measure_defaults_and_rejections() {
        // clipboard 는 대상 폴더 없이, 경로 생략 = button.
        let args = AppArgs::parse(&["--measure-ops", "clipboard", "--measure-src", "D:\\s"]);
        let ops = args.ops.expect("ops");
        assert_eq!(ops.via, OpsVia::Button);
        assert_eq!(ops.dst, None);
        assert_eq!(ops.out, None);
        // 대상이 필요한 시나리오에 대상 없음 · 원본 없음 · 모르는 이름 · 모르는 경로 = 측정 안 함 + 문제 1건.
        for bad in [
            vec!["--measure-ops", "longcopy", "--measure-src", "D:\\s"],
            vec!["--measure-ops", "drag", "--measure-dst", "D:\\d"],
            vec!["--measure-ops", "walk", "--measure-src", "D:\\s"],
            vec!["--measure-ops"],
        ] {
            let args = AppArgs::parse(&bad);
            assert_eq!(args.ops, None, "{bad:?}");
            assert_eq!(args.problems.len(), 1, "{bad:?}");
            assert!(args.launch.is_empty(), "{bad:?}");
        }
        let args = AppArgs::parse(&[
            "--measure-ops",
            "concurrent",
            "--measure-src",
            "s",
            "--measure-dst",
            "d",
            "--measure-via",
            "mouse",
        ]);
        assert_eq!(args.ops.map(|o| o.via), Some(OpsVia::Button));
        assert_eq!(args.problems.len(), 1);
        for scenario in ["clipboard", "longcopy", "concurrent", "drag", "closewait"] {
            assert_eq!(
                OpsScenario::parse(scenario).map(OpsScenario::name),
                Some(scenario)
            );
        }
    }

    #[test]
    fn folder_measure_defaults_to_navigate_and_rejects_unknown_scenarios() {
        let args = AppArgs::parse(&["--measure-folder", "D:\\x", "--measure-idle", "60"]);
        let folder = args.folder.expect("folder");
        assert_eq!(folder.scenario, FolderScenario::Navigate);
        assert_eq!(folder.common.idle_secs, 60);
        let args = AppArgs::parse(&["--measure-folder", "D:\\x", "--measure-scenario", "walk"]);
        assert_eq!(args.folder, None);
        assert_eq!(args.problems.len(), 1);
        let args = AppArgs::parse(&["--measure-folder"]);
        assert_eq!(args.folder, None);
        assert_eq!(args.problems.len(), 1);
        for scenario in ["navigate", "idle", "filter", "complete", "zip"] {
            assert_eq!(
                FolderScenario::parse(scenario).map(FolderScenario::name),
                Some(scenario)
            );
        }
    }

    /// U5 BR-S-24: 새 창 레이아웃 옵션 = 앱 옵션 (launch 인수에서 빠짐), 잘못된 값 = 무시 + 경고, 기본값 = 없음.
    #[test]
    fn layout_options_are_read_and_bad_values_are_ignored() {
        use winder_core::layout::{LayoutKind, LayoutModel, Ratios};
        let args = AppArgs::parse(&["--layout", "3", "--ratios", "0.3,0.6", r"C:\work"]);
        assert_eq!(
            args.layout,
            Some(LayoutModel {
                kind: LayoutKind::Three,
                ratios: Ratios { x: 0.3, y: 0.6 },
            })
        );
        assert_eq!(args.launch, vec![r"C:\work".to_owned()]);
        let bad = AppArgs::parse(&["--layout", "9", "--ratios", "2,0"]);
        assert_eq!(bad.layout, None);
        assert_eq!(bad.problems.len(), 2);
        assert_eq!(AppArgs::parse(&["--layout", "1"]).layout, None);
    }
}
