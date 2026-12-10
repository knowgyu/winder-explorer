//! 칼럼뷰 측정 시나리오 `--measure-folder <경로> --measure-scenario column*` (U4 LC-45 ColumnMetrics, 계획 Step
//! C18, NFR-02 · 03 · 04 · 05, AC-13-6 · AC-15-3 · AC-28-2 · AC-33-2).
//!
//! U2 폴더 측정 관찰자 ([`FolderObserver`], LC-20) 로 붙어, 첫 폴더 표시 뒤 1초 쉬고 기본 보기로 `<경로>` 에
//! 주소 이동한 다음 칼럼뷰 명령을 직접 발행해 시나리오를 진행한다 (입력 흉내 = 칼럼뷰 명령,
//! `winder_ui::column_measure::ColumnDriver`). 끝나면 U2 와 같은 CSV 파일에 1줄을 쓰고 창을 닫는다 (U2 열 뒤에
//! 칼럼뷰 열, `super::folder::CSV_HEADER`). 진행 ([`ColumnRun`]) 은 관찰 값 ([`ColumnTick`]) 과 사건
//! ([`ColumnEvent`]) 만 보는 순수 상태 기계이고, 화면 조작은 [`ColumnAction`] 으로 돌려준다.
//!
//! | 시나리오 | 진행 (모두 기본 보기 주소 이동 `<경로>` → 0.5 s → 측정 구간 시작) | 판정 열 (`tools/measure-folder.ps1`) |
//! | --- | --- | --- |
//! | `column` | 칼럼뷰 전환 (첫 전환) → 열 0 의 `dir-01` 선택 + ↓ 20회 (150 ms 간격, 앞 선택의 다음 열이 그려진 뒤) → ↓ 키 반복 50회 (30 ms) → 자세히 → 칼럼뷰 두 번째 전환 | `next_col_painted_ms` · `switch_painted_ms` · `switch2_painted_ms` |
//! | `column-large` | 칼럼뷰 전환 → 열 0 의 `files-10000` 선택 (첫 항목 그려짐 · 마지막 묶음) → → (그 열 활성, 첫 항목) → End (끝까지 스크롤 그려짐) | `col_first_painted_ms` · `col_enum_done_ms` |
//! | `column-deep` | 칼럼뷰 전환 (뿌리 = `<경로>`) → 주소 이동 `<경로>\d01\...\d12` (이름으로 만듦, 열거 없음) → 대상 열 첫 항목 · 모든 열 `Ready` | `deep_target_painted_ms` |
//! | `column-preview` | 미리보기 창 켬 → 칼럼뷰 → `preview-1.txt` 선택 (표시까지) → `preview-2.pdf` 선택, 로딩 중 `preview-3.png` 선택 (취소) → 자세히 → 기본 보기 선택 `preview-1.txt` | 기록만 (`preview_shown_ms` · `preview_unload_ms`) |
//! | `column-watch` | 칼럼뷰 → `files-10000` 선택 → 다시 열거가 1회 이상 반영된 뒤 다시 열거 요청 · 반영이 5 s 없으면 끝 | `rescan_last_applied_utc` (스크립트 `watch_settled_ms`) |
//! | `column-idle` | 칼럼뷰 → 주소 이동 `<경로>\d01\...\d12\files-10000` → `image.png` 선택 (썸네일 · 미리보기) → 끝 → `--measure-idle` 초 유휴 | `idle_pws_mb` |
//!
//! 모든 칼럼뷰 시나리오: `ui_max_ms` = 측정 구간의 UI 단일 작업 최대 (LC-06 + 흉내 낸 명령 처리 시간),
//! `probe_max_ms` = 측정 구간의 응답 확인 최장 무응답 (`ResponsivenessProbe`), 끝에 500 ms 더 지켜봄. 60초 안에
//! 끝나지 않으면 잰 값만 쓰고 `timed_out = 1`. 시간 기준: 명령 시각 = 관찰자가 명령을 보낸 관찰 시각, 열 지점 =
//! 그 명령 뒤 그 열 (`ColumnId`) 의 첫 지점.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use winder_core::column::{ColumnId, ColumnMove};
use winder_core::log::format_utc_millis;
use winder_core::task::ItemId;
use winder_shell::log_warn;
use winder_shell::probe::ResponsivenessProbe;
use winder_shell::system;
use winder_ui::column_measure::{
    self, ColumnEvent, ColumnPoint, ColumnSnapshot, GraphicsPath, PreviewStage,
};
use winder_ui::{FolderDriver, FolderObserver, FolderPoint};

use super::folder::{
    Arrival, FolderMetrics, LINGER, RUN_TIMEOUT, SETTLE_AFTER_READY, SETTLE_BETWEEN,
    write_and_close,
};
use crate::launch::{FolderArgs, FolderScenario};

/// 깊은 경로 단계 수 (`tools/measure-folder.ps1` `DeepDepth`).
pub const DEEP_DEPTH: usize = 12;
/// `column`: 첫 선택 뒤 ↓ 횟수 (선택 21회 = 1 + 20).
pub const SELECT_DOWNS: usize = 20;
/// `column`: 선택 간격.
pub const SELECT_GAP: Duration = Duration::from_millis(150);
/// `column`: ↓ 키 반복 횟수 · 간격.
pub const REPEAT_KEYS: usize = 50;
/// `column`: ↓ 키 반복 간격.
pub const REPEAT_GAP: Duration = Duration::from_millis(30);
/// `column-large`: → 뒤 End 까지 쉬는 시간 (미리보기 열 배치가 끝나게).
const SCROLL_PAUSE: Duration = Duration::from_millis(300);
/// 미리보기 결과 (처리기 단계 끝 · 정보) 를 기다리는 한도 (처리기 시간 초과 5 s + 버림 1 s 보다 김).
const PREVIEW_WAIT: Duration = Duration::from_secs(10);
/// `column-watch`: 다시 열거 요청 · 반영이 이만큼 없으면 끝.
pub const WATCH_QUIET: Duration = Duration::from_secs(5);
/// 오른쪽 패널 켜짐을 기다리는 한도.
const PANE_WAIT: Duration = Duration::from_secs(2);
/// `column-preview` 파일 (이름 순).
pub const PREVIEW_FILES: [&str; 3] = ["preview-1.txt", "preview-2.pdf", "preview-3.png"];

/// `d01\d02\...\d<depth>` (경로는 이름으로 만듦, 열거 없음).
pub fn deep_relative(depth: usize) -> String {
    (1..=depth)
        .map(|n| format!("d{n:02}"))
        .collect::<Vec<_>>()
        .join("\\")
}

/// 관찰 1회의 값 (UI 스레드에서 읽음).
#[derive(Debug, Clone)]
pub struct ColumnTick {
    /// 관찰 시각.
    pub now: Instant,
    /// 첫 폴더 표시 완료를 지남.
    pub ready: bool,
    /// 활성 pane 기본 보기 항목 수.
    pub items: Option<i32>,
    /// 그릴 창이 남아 있음.
    pub paint_pending: bool,
    /// 기본 보기 이동 진행 중.
    pub navigating: bool,
    /// 측정 구간 UI 단일 작업 최대 (지금까지).
    pub ui_max: Duration,
    /// 칼럼뷰 · 미리보기 요약.
    pub view: ColumnSnapshot,
}

/// 시나리오가 요청하는 화면 조작.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnAction {
    /// UI 단일 작업 최대 · 응답 확인을 0 으로 (측정 구간 시작).
    ResetUiMax,
    /// 주소 제출 (기본 보기 · 칼럼뷰 공통 `AddressSubmitted`).
    Open(String),
    /// 보기 전환 (`true` = 칼럼뷰, `false` = 자세히).
    View(bool),
    /// 오른쪽 패널을 미리보기 창으로.
    PreviewPane,
    /// 열 `column` 에서 이름이 `name` 인 항목 선택.
    Select {
        /// 열 번호.
        column: usize,
        /// 항목 이름.
        name: String,
    },
    /// 활성 열 이동 키.
    Key(ColumnMove),
    /// 기본 보기 선택 (칼럼뷰에서 선택했던 이름의 항목).
    SelectDefault(String),
    /// 측정 끝 (기록 쓰기 · 창 닫기).
    Finish,
}

/// 칼럼뷰 측정 결과 (CSV U4 열, 시간 = 각 기준 시각부터).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnMetrics {
    /// 첫 전환 명령 → 첫 열 첫 항목 그려짐.
    pub switch_painted: Option<Duration>,
    /// 같은 실행 두 번째 전환 명령 → 첫 열 첫 항목 그려짐.
    pub switch2_painted: Option<Duration>,
    /// 장치 준비 시작 (`PrepareGraphics`) → 완료.
    pub graphics_ready: Option<Duration>,
    /// UI 스레드 장치 단계 시간.
    pub graphics_ui: Option<Duration>,
    /// 장치 경로.
    pub graphics_path: Option<GraphicsPath>,
    /// 선택 명령 → 다음 열 첫 항목 그려짐 (선택마다 1개).
    pub next_col: Vec<Duration>,
    /// 1만 항목 열 선택 → 그 열 첫 항목 그려짐.
    pub col_first_painted: Option<Duration>,
    /// 1만 항목 열 선택 → 마지막 묶음 반영.
    pub col_enum_done: Option<Duration>,
    /// End 명령 → 끝까지 스크롤 그려짐.
    pub scroll_end_painted: Option<Duration>,
    /// 깊은 경로 주소 제출 → 대상 열 첫 항목 그려짐.
    pub deep_target_painted: Option<Duration>,
    /// 깊은 경로 주소 제출 → 모든 열 `Ready`.
    pub deep_all_ready: Option<Duration>,
    /// 머묾 끝 → 처리기 표시 (마지막 표시).
    pub preview_shown: Option<Duration>,
    /// 취소 선택의 처리기 해제 요청 → 해제 끝.
    pub preview_unload: Option<Duration>,
    /// 감시 다시 열거 반영 횟수.
    pub rescan_count: u32,
    /// 감시 다시 열거 점유 시간 합.
    pub rescan_busy: Duration,
    /// 마지막 감시 다시 열거 반영 시각.
    pub rescan_last_applied: Option<Instant>,
    /// [`Self::rescan_last_applied`] 의 UTC (`yyyy-MM-ddTHH:mm:ss.fffZ`, 관찰자가 끝에 채움).
    pub rescan_last_applied_utc: Option<String>,
    /// 측정 구간 응답 확인 최장 무응답 (관찰자가 끝에 채움).
    pub probe_max: Option<Duration>,
    /// U5 분할 열 (`measure/split.rs`, 칼럼뷰 시나리오는 비움).
    pub split: super::split::SplitMetrics,
}

impl ColumnMetrics {
    /// 다음 열 그려짐 중앙값 (짝수 개 = 가운데 둘의 평균).
    pub fn next_col_median(&self) -> Option<Duration> {
        let mut sorted = self.next_col.clone();
        sorted.sort();
        let n = sorted.len();
        match n {
            0 => None,
            _ if n % 2 == 1 => Some(sorted[n / 2]),
            _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / 2),
        }
    }

    /// 다음 열 그려짐 최대값.
    pub fn next_col_max(&self) -> Option<Duration> {
        self.next_col.iter().max().copied()
    }
}

/// 시나리오 단계.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// 첫 폴더 표시 + 1 s.
    Ready,
    /// 기본 보기 주소 이동 `<경로>` (U2 도착 판정).
    Open,
    /// 쉼.
    Pause(Duration),
    /// 측정 구간 시작.
    Begin,
    /// 미리보기 창 켬.
    PreviewPane,
    /// 칼럼뷰 전환 (첫 열 그려짐 · `Ready`).
    Switch,
    /// 열 0 선택 1회 (다음 열 표본).
    Select(&'static str),
    /// ↓ 표본 [`SELECT_DOWNS`] 회.
    Downs,
    /// ↓ 키 반복 [`REPEAT_KEYS`] 회.
    Repeat,
    /// 자세히로 전환 (기본 보기 보임).
    Details,
    /// 1만 항목 열 선택 (첫 항목 · 마지막 묶음).
    Large(&'static str),
    /// → 뒤 End (끝까지 스크롤).
    ScrollEnd,
    /// 깊은 경로 주소 이동 (`true` = `files-10000` 까지, column-idle).
    Deep(bool),
    /// 활성 열에서 미리보기 선택 1회.
    Preview(&'static str),
    /// 활성 열에서 첫 파일 선택 → 로딩 중 두 번째 선택 (취소).
    PreviewCancel(&'static str, &'static str),
    /// 기본 보기 선택 1회 (미리보기 창).
    DefaultPreview(&'static str),
    /// 감시 다시 열거가 잦아들 때까지.
    Watch,
    /// 끝 뒤 더 지켜봄.
    Linger,
}

fn plan(scenario: FolderScenario) -> Vec<Step> {
    use Step::*;
    let pause = Pause(SETTLE_BETWEEN);
    let head = [Ready, Open, pause, Begin];
    let tail: &[Step] = match scenario {
        FolderScenario::Column => &[
            Switch,
            pause,
            Select("dir-01"),
            Downs,
            Repeat,
            pause,
            Details,
            pause,
            Switch,
        ],
        FolderScenario::ColumnLarge => &[Switch, pause, Large("files-10000"), pause, ScrollEnd],
        FolderScenario::ColumnDeep => &[Switch, pause, Deep(false)],
        FolderScenario::ColumnPreview => &[
            PreviewPane,
            Switch,
            pause,
            Preview(PREVIEW_FILES[0]),
            PreviewCancel(PREVIEW_FILES[1], PREVIEW_FILES[2]),
            pause,
            Details,
            pause,
            DefaultPreview(PREVIEW_FILES[0]),
        ],
        FolderScenario::ColumnWatch => &[Switch, pause, Large("files-10000"), Watch],
        FolderScenario::ColumnIdle => &[Switch, pause, Deep(true), pause, Preview("image.png")],
        // U2 시나리오는 `FolderRun` 이 진행한다.
        _ => &[],
    };
    head.into_iter()
        .chain(tail.iter().copied())
        .chain([Linger])
        .collect()
}

/// 명령 → 다음 열 (명령 뒤 첫 관찰의 `active + 1` 열) 첫 그려짐 기다림.
#[derive(Debug, Clone, Copy)]
struct NextWait {
    at: Instant,
    /// `None` = 아직 모름 (명령 뒤 첫 관찰 전), `Some(None)` = 다음 열 없음 (파일 선택).
    id: Option<Option<ColumnId>>,
}

impl NextWait {
    fn new(at: Instant) -> Self {
        Self { at, id: None }
    }
}

/// 단계 진행 상태.
#[derive(Debug, Clone)]
enum Wait {
    None,
    Until(Instant),
    Since(Instant),
    Arrival(Box<Arrival>),
    Switch(Instant),
    Next(NextWait),
    Downs {
        done: usize,
        last: Option<Instant>,
        pending: Option<NextWait>,
    },
    Repeat {
        done: usize,
        last: Option<Instant>,
    },
    Scroll {
        right: Instant,
        end: Option<NextWait>,
    },
    Cancel {
        first: Instant,
        cancel: Option<Instant>,
    },
}

/// 시나리오 1회 진행 (순수 상태 기계).
#[derive(Debug, Clone)]
pub struct ColumnRun {
    path: String,
    steps: Vec<Step>,
    index: usize,
    wait: Wait,
    started: Option<Instant>,
    ready_at: Option<Instant>,
    switches: usize,
    aborted: bool,
    finished: bool,
    folder: FolderMetrics,
    metrics: ColumnMetrics,
    painted: Vec<(ColumnId, Instant)>,
    loaded: Vec<(ColumnId, Instant)>,
    scroll_end: Vec<(ColumnId, Instant)>,
    graphics_start: Option<Instant>,
    settled: Option<Instant>,
    cancel_at: Option<Instant>,
    unload_at: Option<Instant>,
    rescan_request: Option<Instant>,
}

/// `since` 이후 `id` 열 (없으면 아무 열) 의 첫 사건 시각.
fn first_at(list: &[(ColumnId, Instant)], id: Option<ColumnId>, since: Instant) -> Option<Instant> {
    list.iter()
        .filter(|(c, at)| *at >= since && id.is_none_or(|id| id == *c))
        .map(|(_, at)| *at)
        .min()
}

impl ColumnRun {
    /// 칼럼뷰 시나리오 · 시험 경로로 만든다.
    pub fn new(scenario: FolderScenario, path: &str) -> Self {
        Self {
            path: path.trim_end_matches(['\\', '/']).to_owned(),
            steps: plan(scenario),
            index: 0,
            wait: Wait::None,
            started: None,
            ready_at: None,
            switches: 0,
            aborted: false,
            finished: false,
            folder: FolderMetrics::default(),
            metrics: ColumnMetrics::default(),
            painted: Vec::new(),
            loaded: Vec::new(),
            scroll_end: Vec::new(),
            graphics_start: None,
            settled: None,
            cancel_at: None,
            unload_at: None,
            rescan_request: None,
        }
    }

    /// U2 공통 열 결과 (`ui_max` · `items` · `timed_out` · 첫 이동 시간).
    pub fn folder_metrics(&self) -> &FolderMetrics {
        &self.folder
    }

    /// 칼럼뷰 열 결과.
    pub fn column_metrics(&self) -> &ColumnMetrics {
        &self.metrics
    }

    /// 조작을 할 수 없음 (선택할 항목이 열에 없음 등): 다음 관찰에서 잰 값만으로 끝낸다 (`timed_out = 1`).
    pub fn abort(&mut self) {
        self.aborted = true;
    }

    /// U2 측정 지점 (첫 기본 보기 이동의 도착 판정).
    pub fn folder_point(&mut self, point: FolderPoint, at: Instant) {
        if let Wait::Arrival(arrival) = &mut self.wait {
            arrival.point(point, at);
        }
    }

    /// 칼럼뷰 사건.
    pub fn event(&mut self, event: ColumnEvent, at: Instant) {
        let m = &mut self.metrics;
        match event {
            ColumnEvent::Point(ColumnPoint::ColumnPainted { column, .. }) => {
                self.painted.push((column, at));
            }
            ColumnEvent::Point(ColumnPoint::ScrollEndPainted { column, .. }) => {
                self.scroll_end.push((column, at));
            }
            ColumnEvent::Point(ColumnPoint::GraphicsUi { path, elapsed }) => {
                if m.graphics_path.is_none() {
                    m.graphics_path = Some(path);
                    m.graphics_ui = Some(elapsed);
                }
            }
            ColumnEvent::Point(ColumnPoint::RescanApplied { busy, .. }) => {
                m.rescan_count += 1;
                m.rescan_busy += busy;
                m.rescan_last_applied = Some(at);
            }
            ColumnEvent::Point(ColumnPoint::PreviewShown) => {
                if let Some(settled) = self.settled.filter(|s| at >= *s) {
                    m.preview_shown = Some(at - settled);
                }
            }
            ColumnEvent::Point(ColumnPoint::PreviewUnloaded) => {
                if let Some(unload) = self.unload_at.filter(|u| at >= *u)
                    && m.preview_unload.is_none()
                {
                    m.preview_unload = Some(at - unload);
                }
            }
            ColumnEvent::GraphicsStart => {
                self.graphics_start.get_or_insert(at);
            }
            ColumnEvent::GraphicsDone { .. } => {
                if let Some(start) = self.graphics_start
                    && m.graphics_ready.is_none()
                {
                    m.graphics_ready = Some(at.saturating_duration_since(start));
                }
            }
            ColumnEvent::ColumnLoaded { column, .. } => self.loaded.push((column, at)),
            ColumnEvent::RescanRequested { .. } => self.rescan_request = Some(at),
            ColumnEvent::PreviewSettled => self.settled = Some(at),
            ColumnEvent::PreviewLoad => {}
            ColumnEvent::PreviewUnload => {
                if self.cancel_at.is_some_and(|c| at >= c) && self.unload_at.is_none() {
                    self.unload_at = Some(at);
                }
            }
        }
    }

    /// 관찰 1회 → 화면 조작. 단계 1개는 관찰 1회 이상 걸린다 (명령 뒤 상태는 다음 관찰에서 읽음).
    pub fn step(&mut self, tick: &ColumnTick) -> Vec<ColumnAction> {
        let mut actions = Vec::new();
        if self.finished {
            return actions;
        }
        let started = *self.started.get_or_insert(tick.now);
        if self.aborted || tick.now.saturating_duration_since(started) > RUN_TIMEOUT {
            self.folder.timed_out = true;
            self.finish(tick, &mut actions);
            return actions;
        }
        let Some(&step) = self.steps.get(self.index) else {
            self.finish(tick, &mut actions);
            return actions;
        };
        if self.poll(step, tick, &mut actions) {
            self.index += 1;
            match self.steps.get(self.index) {
                Some(&next) => self.wait = self.enter(next, tick, &mut actions),
                None => self.finish(tick, &mut actions),
            }
        }
        actions
    }

    /// 단계 시작 (명령 발행).
    fn enter(&mut self, step: Step, tick: &ColumnTick, actions: &mut Vec<ColumnAction>) -> Wait {
        let now = tick.now;
        match step {
            Step::Ready | Step::Watch => Wait::None,
            Step::Open => {
                actions.push(ColumnAction::Open(self.path.clone()));
                Wait::Arrival(Box::new(Arrival::new(now)))
            }
            Step::Pause(d) => Wait::Until(now + d),
            Step::Linger => Wait::Until(now + LINGER),
            Step::Begin => {
                actions.push(ColumnAction::ResetUiMax);
                Wait::None
            }
            Step::PreviewPane => {
                actions.push(ColumnAction::PreviewPane);
                Wait::Since(now)
            }
            Step::Switch => {
                self.switches += 1;
                actions.push(ColumnAction::View(true));
                Wait::Switch(now)
            }
            Step::Select(name) | Step::Large(name) => {
                actions.push(ColumnAction::Select {
                    column: 0,
                    name: name.to_owned(),
                });
                Wait::Next(NextWait::new(now))
            }
            Step::Downs => Wait::Downs {
                done: 0,
                last: None,
                pending: None,
            },
            Step::Repeat => Wait::Repeat {
                done: 0,
                last: None,
            },
            Step::Details => {
                actions.push(ColumnAction::View(false));
                Wait::Since(now)
            }
            Step::ScrollEnd => {
                actions.push(ColumnAction::Key(ColumnMove::Right));
                Wait::Scroll {
                    right: now,
                    end: None,
                }
            }
            Step::Deep(idle) => {
                let mut target = format!("{}\\{}", self.path, deep_relative(DEEP_DEPTH));
                if idle {
                    target.push_str("\\files-10000");
                }
                actions.push(ColumnAction::Open(target));
                Wait::Since(now)
            }
            Step::Preview(name) | Step::PreviewCancel(name, _) => {
                actions.push(ColumnAction::Select {
                    column: tick.view.active,
                    name: name.to_owned(),
                });
                if matches!(step, Step::Preview(_)) {
                    Wait::Since(now)
                } else {
                    Wait::Cancel {
                        first: now,
                        cancel: None,
                    }
                }
            }
            Step::DefaultPreview(name) => {
                actions.push(ColumnAction::SelectDefault(name.to_owned()));
                Wait::Since(now)
            }
        }
    }

    /// 미리보기 선택 (`at`) 결과가 나옴: 머묾 뒤 처리기 단계가 끝나고 정보가 왔거나 한도.
    fn preview_done(&self, at: Instant, tick: &ColumnTick) -> bool {
        let settled = self.settled.is_some_and(|s| s >= at) && tick.view.preview.settled();
        (settled && tick.view.preview_info) || tick.now.saturating_duration_since(at) > PREVIEW_WAIT
    }

    /// 다음 열 기다림 1회: `Some(sample)` = 끝 (`sample = None` 이면 다음 열 없음).
    fn next_painted(&self, wait: &mut NextWait, view: &ColumnSnapshot) -> Option<Option<Duration>> {
        let id = *wait.id.get_or_insert_with(|| {
            view.columns
                .get(view.active + 1)
                .filter(|_| view.column_view)
                .map(|c| c.id)
        });
        let Some(id) = id else {
            return Some(None);
        };
        first_at(&self.painted, Some(id), wait.at).map(|p| Some(p - wait.at))
    }

    /// 단계 끝 판정 (끝이면 `true`).
    fn poll(&mut self, step: Step, tick: &ColumnTick, actions: &mut Vec<ColumnAction>) -> bool {
        let now = tick.now;
        let view = &tick.view;
        let mut wait = std::mem::replace(&mut self.wait, Wait::None);
        let done = match (step, &mut wait) {
            (Step::Ready, _) => {
                if tick.ready {
                    self.ready_at.get_or_insert(now);
                }
                self.ready_at
                    .is_some_and(|at| now >= at + SETTLE_AFTER_READY)
            }
            (Step::Begin, _) => true,
            (Step::Open, Wait::Arrival(arrival)) => {
                arrival.tick(now, tick.items, tick.paint_pending);
                let done = arrival.done();
                if done {
                    arrival.record(&mut self.folder);
                }
                done
            }
            (Step::Pause(_) | Step::Linger, Wait::Until(until)) => now >= *until,
            (Step::PreviewPane, Wait::Since(at)) => {
                view.side_panel == winder_core::preview::SidePanel::Preview
                    || now.saturating_duration_since(*at) > PANE_WAIT
            }
            (Step::Switch, Wait::Switch(at)) => {
                let painted = first_at(&self.painted, None, *at);
                let ready = view.column_view && view.columns.first().is_some_and(|c| c.ready());
                match painted.filter(|_| ready) {
                    Some(painted) => {
                        let slot = if self.switches > 1 {
                            &mut self.metrics.switch2_painted
                        } else {
                            &mut self.metrics.switch_painted
                        };
                        *slot = Some(painted - *at);
                        true
                    }
                    None => false,
                }
            }
            (Step::Select(_), Wait::Next(next)) => match self.next_painted(next, view) {
                Some(sample) => {
                    self.metrics.next_col.extend(sample);
                    true
                }
                None => false,
            },
            (
                Step::Downs,
                Wait::Downs {
                    done,
                    last,
                    pending,
                },
            ) => {
                if let Some(mut next) = pending.take() {
                    match self.next_painted(&mut next, view) {
                        Some(sample) => {
                            self.metrics.next_col.extend(sample);
                            *done += 1;
                        }
                        None => *pending = Some(next),
                    }
                }
                if pending.is_some() {
                    false
                } else if *done >= SELECT_DOWNS {
                    true
                } else {
                    if last.is_none_or(|l| now >= l + SELECT_GAP) {
                        actions.push(ColumnAction::Key(ColumnMove::Down));
                        *pending = Some(NextWait::new(now));
                        *last = Some(now);
                    }
                    false
                }
            }
            (Step::Repeat, Wait::Repeat { done, last }) => {
                if *done >= REPEAT_KEYS {
                    true
                } else {
                    if last.is_none_or(|l| now >= l + REPEAT_GAP) {
                        actions.push(ColumnAction::Key(ColumnMove::Down));
                        *done += 1;
                        *last = Some(now);
                    }
                    false
                }
            }
            (Step::Details, Wait::Since(_)) => {
                !view.column_view && !tick.navigating && !tick.paint_pending
            }
            (Step::Large(_), Wait::Next(next)) => {
                let painted = self.next_painted(next, view);
                match (painted, next.id.flatten()) {
                    (Some(_), None) => true,
                    (Some(Some(first)), Some(id)) => {
                        self.metrics.col_first_painted = Some(first);
                        match first_at(&self.loaded, Some(id), next.at) {
                            Some(loaded) => {
                                self.metrics.col_enum_done = Some(loaded - next.at);
                                true
                            }
                            None => false,
                        }
                    }
                    _ => false,
                }
            }
            (Step::ScrollEnd, Wait::Scroll { right, end }) => match end {
                None => {
                    if now >= *right + SCROLL_PAUSE {
                        actions.push(ColumnAction::Key(ColumnMove::End));
                        *end = Some(NextWait::new(now));
                    }
                    false
                }
                Some(end) => {
                    let id = *end
                        .id
                        .get_or_insert_with(|| view.active_column().map(|c| c.id));
                    match id.and_then(|id| first_at(&self.scroll_end, Some(id), end.at)) {
                        Some(at) => {
                            self.metrics.scroll_end_painted = Some(at - end.at);
                            true
                        }
                        None => id.is_none(),
                    }
                }
            },
            (Step::Deep(idle), Wait::Since(at)) => {
                let depth = DEEP_DEPTH + usize::from(idle);
                let target = view
                    .columns
                    .get(depth)
                    .filter(|_| view.column_view && view.active == depth);
                let painted = target.and_then(|c| first_at(&self.painted, Some(c.id), *at));
                if !idle && let Some(painted) = painted {
                    self.metrics.deep_target_painted = Some(painted - *at);
                }
                let done = painted.is_some() && view.all_ready();
                if done && !idle {
                    let last = view
                        .columns
                        .iter()
                        .filter_map(|c| first_at(&self.loaded, Some(c.id), *at))
                        .max()
                        .unwrap_or(now);
                    self.metrics.deep_all_ready = Some(last - *at);
                }
                done
            }
            (Step::Preview(_) | Step::DefaultPreview(_), Wait::Since(at)) => {
                self.preview_done(*at, tick)
            }
            (Step::PreviewCancel(_, second), Wait::Cancel { first, cancel }) => match cancel {
                None => {
                    let loading = self.settled.is_some_and(|s| s >= *first)
                        && (view.preview == PreviewStage::Loading || view.preview.settled());
                    if loading || now.saturating_duration_since(*first) > PREVIEW_WAIT {
                        actions.push(ColumnAction::Select {
                            column: view.active,
                            name: second.to_owned(),
                        });
                        *cancel = Some(now);
                        self.cancel_at = Some(now);
                    }
                    false
                }
                Some(c) => {
                    let unloaded = self.metrics.preview_unload.is_some()
                        || now.saturating_duration_since(*c) > PREVIEW_WAIT;
                    self.preview_done(*c, tick) && unloaded
                }
            },
            (Step::Watch, _) => {
                let m = &self.metrics;
                let quiet_since = m.rescan_last_applied.max(self.rescan_request);
                m.rescan_count > 0
                    && m.rescan_last_applied >= self.rescan_request
                    && !view.columns.iter().any(|c| c.rescan_pending)
                    && quiet_since.is_some_and(|at| now >= at + WATCH_QUIET)
            }
            // 단계와 기다림이 어긋남 (있을 수 없음): 넘어간다.
            _ => true,
        };
        self.wait = wait;
        done
    }

    fn finish(&mut self, tick: &ColumnTick, actions: &mut Vec<ColumnAction>) {
        if let Wait::Arrival(arrival) = &self.wait {
            arrival.record(&mut self.folder);
        }
        self.folder.ui_max = Some(tick.ui_max);
        self.folder.items = match tick.view.active_column() {
            Some(column) if tick.view.column_view => i32::try_from(column.items).ok(),
            _ => tick.items,
        };
        self.finished = true;
        actions.push(ColumnAction::Finish);
    }
}

/// 칼럼뷰 측정 관찰자 (UI 스레드).
pub struct ColumnMeasureObserver {
    args: FolderArgs,
    run: ColumnRun,
    /// 칼럼뷰에서 선택한 이름 → 항목 (기본 보기 선택에 다시 씀).
    ids: HashMap<String, ItemId>,
    probe: Option<ResponsivenessProbe>,
    started: bool,
    finished: bool,
}

impl ColumnMeasureObserver {
    /// 옵션으로 만든다 (`args.scenario` = 칼럼뷰 시나리오).
    pub fn new(args: FolderArgs) -> Self {
        Self {
            run: ColumnRun::new(args.scenario, &args.path),
            args,
            ids: HashMap::new(),
            probe: None,
            started: false,
            finished: false,
        }
    }

    fn start_probe(&mut self, hwnd: isize) {
        if let Some(probe) = self.probe.as_ref() {
            probe.reset();
            return;
        }
        match ResponsivenessProbe::start(hwnd) {
            Ok(probe) => self.probe = Some(probe),
            Err(error) => log_warn!("칼럼뷰 측정 응답 확인을 시작하지 못했습니다: {error}"),
        }
    }
}

impl FolderObserver for ColumnMeasureObserver {
    fn point(&mut self, point: FolderPoint, at: Instant) {
        self.run.folder_point(point, at);
    }

    fn tick(&mut self, ui: &FolderDriver<'_>) {
        if self.finished {
            return;
        }
        let Some(driver) = column_measure::driver() else {
            return;
        };
        if !self.started {
            self.started = true;
            column_measure::start();
        }
        for (event, at) in column_measure::take_events() {
            self.run.event(event, at);
        }
        let tick = ColumnTick {
            now: Instant::now(),
            ready: ui.ready(),
            items: ui.items(),
            paint_pending: ui.paint_pending(),
            navigating: driver.navigating(),
            ui_max: ui.ui_max().max(column_measure::input_max()),
            view: driver.snapshot(),
        };
        for action in self.run.step(&tick) {
            match action {
                ColumnAction::ResetUiMax => {
                    ui.reset_ui_max();
                    column_measure::reset_input_max();
                    self.start_probe(driver.hwnd());
                }
                ColumnAction::Open(path) => ui.open(&path),
                ColumnAction::View(column) => driver.set_view(column),
                ColumnAction::PreviewPane => driver.show_preview_pane(),
                ColumnAction::Select { column, name } => match driver.find(column, &name) {
                    Some(item) => {
                        self.ids.insert(name, item.clone());
                        driver.select(column, item);
                    }
                    None => {
                        log_warn!(
                            "칼럼뷰 측정 ({}): 열 {column} 에 {name} 이 없어 잰 값만 씁니다",
                            self.args.scenario.name()
                        );
                        self.run.abort();
                    }
                },
                ColumnAction::Key(mv) => driver.key(mv),
                ColumnAction::SelectDefault(name) => match self.ids.get(&name) {
                    Some(item) => driver.select_default(vec![item.clone()]),
                    None => self.run.abort(),
                },
                ColumnAction::Finish => {
                    self.finished = true;
                    ui.stop();
                    column_measure::stop();
                    let mut metrics = self.run.column_metrics().clone();
                    metrics.probe_max = self.probe.as_ref().map(|p| p.read().longest_stall);
                    metrics.rescan_last_applied_utc = metrics.rescan_last_applied.map(utc_of);
                    drop_off_thread(self.probe.take());
                    write_and_close(
                        self.args.clone(),
                        self.run.folder_metrics().clone(),
                        metrics,
                        ui.handle(),
                    );
                }
            }
        }
    }
}

/// `at` (이 프로세스 단조 시계) 의 UTC 문자열 (`utc` 열과 같은 형식, 밀리초 단위 근사).
fn utc_of(at: Instant) -> String {
    let back = Instant::now().saturating_duration_since(at).as_millis();
    let back = u64::try_from(back).unwrap_or(u64::MAX);
    format_utc_millis(system::now_ms().saturating_sub(back))
}

/// 응답 확인 스레드는 UI 스레드 밖에서 멈춘다 (멈추는 동안 UI 스레드에 보낸 확인이 기다리지 않게).
fn drop_off_thread(probe: Option<ResponsivenessProbe>) {
    if let Some(probe) = probe {
        let _ = std::thread::Builder::new()
            .name("winder-measure-column-probe".to_owned())
            .spawn(move || drop(probe));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winder_core::column::ColumnLoad;
    use winder_core::preview::SidePanel;
    use winder_core::task::PaneId;
    use winder_ui::column_measure::ColumnState;

    const P: PaneId = PaneId(0);

    /// 시험 진행기: 시계 · 칼럼뷰 상태를 들고 관찰을 넣는다.
    struct Rig {
        base: Instant,
        t: u64,
        run: ColumnRun,
        view: ColumnSnapshot,
        ready: bool,
    }

    fn col(id: u64, ready: bool) -> ColumnState {
        ColumnState {
            id: ColumnId(id),
            load: if ready {
                ColumnLoad::Ready
            } else {
                ColumnLoad::Loading { slow: false }
            },
            items: 10,
            rescan_pending: false,
        }
    }

    impl Rig {
        fn new(scenario: FolderScenario) -> Self {
            Self {
                base: Instant::now(),
                t: 0,
                run: ColumnRun::new(scenario, r"C:\m\x\"),
                view: ColumnSnapshot::default(),
                ready: true,
            }
        }

        fn at(&self, ms: u64) -> Instant {
            self.base + Duration::from_millis(ms)
        }

        /// `ms` 뒤 관찰 1회.
        fn tick(&mut self, ms: u64) -> Vec<ColumnAction> {
            self.t += ms;
            let tick = ColumnTick {
                now: self.at(self.t),
                ready: self.ready,
                items: Some(3),
                paint_pending: false,
                navigating: false,
                ui_max: Duration::from_millis(9),
                view: self.view.clone(),
            };
            self.run.step(&tick)
        }

        /// 지금부터 `ms` 뒤 사건.
        fn event(&mut self, ms: u64, event: ColumnEvent) {
            let at = self.at(self.t + ms);
            self.run.event(event, at);
        }

        fn painted(&mut self, ms: u64, id: u64) {
            self.event(
                ms,
                ColumnEvent::Point(ColumnPoint::ColumnPainted {
                    pane: P,
                    column: ColumnId(id),
                }),
            );
        }

        /// 첫 폴더 표시 · 기본 보기 이동 · 쉼 · 측정 시작을 지나 칼럼뷰 전환 명령까지.
        fn open_and_switch(&mut self) {
            assert!(self.tick(0).is_empty());
            let actions = self.tick(1000);
            assert_eq!(actions, vec![ColumnAction::Open(r"C:\m\x".to_owned())]);
            self.run
                .folder_point(FolderPoint::NavCall, self.at(self.t + 5));
            self.run
                .folder_point(FolderPoint::NavComplete, self.at(self.t + 20));
            self.run
                .folder_point(FolderPoint::EnumDone, self.at(self.t + 30));
            assert!(self.tick(40).is_empty(), "항목 처음 보임");
            assert!(self.tick(5).is_empty(), "그리기 끝 → 쉼");
            assert_eq!(
                self.tick(500),
                vec![ColumnAction::ResetUiMax],
                "쉼 끝 → 측정 시작"
            );
        }

        /// 칼럼뷰 전환 → 열 0 그려짐 (`ms`) · `Ready`.
        fn switched(&mut self, id0: u64, painted_ms: u64) {
            assert_eq!(self.tick(5), vec![ColumnAction::View(true)]);
            self.view.column_view = true;
            self.view.columns = vec![col(id0, true)];
            self.view.active = 0;
            self.painted(painted_ms, id0);
            self.t += painted_ms;
        }
    }

    #[test]
    fn column_takes_21_next_column_samples_then_repeats_and_switches_twice() {
        let mut rig = Rig::new(FolderScenario::Column);
        rig.open_and_switch();
        rig.event(1, ColumnEvent::GraphicsStart);
        rig.event(40, ColumnEvent::GraphicsDone { ok: true });
        rig.event(
            41,
            ColumnEvent::Point(ColumnPoint::GraphicsUi {
                path: GraphicsPath::Worker,
                elapsed: Duration::from_millis(12),
            }),
        );
        rig.switched(0, 120);
        assert!(rig.tick(1).is_empty(), "전환 끝 → 쉼");
        let actions = rig.tick(500);
        assert_eq!(
            actions,
            vec![ColumnAction::Select {
                column: 0,
                name: "dir-01".to_owned()
            }]
        );
        // 선택 → 다음 열 (id 1) 이 60 ms 뒤 그려짐.
        let mut next = 1;
        rig.view.columns.push(col(next, false));
        rig.painted(60, next);
        assert!(rig.tick(70).is_empty(), "표본 1 → ↓ 단계");
        // ↓ 20회: 매번 새 열, 앞 열이 그려진 뒤 150 ms 간격.
        let mut downs: usize = 0;
        for _ in 0..200 {
            let actions = rig.tick(150);
            if actions == vec![ColumnAction::Key(ColumnMove::Down)] {
                downs += 1;
                next += 1;
                rig.view.columns[1] = col(next, false);
                rig.painted(10 + downs as u64, next);
            } else {
                break;
            }
        }
        assert_eq!(downs, SELECT_DOWNS);
        let m = rig.run.column_metrics().clone();
        assert_eq!(m.next_col.len(), 21);
        assert_eq!(m.next_col[0], Duration::from_millis(60));
        assert_eq!(m.next_col_max(), Some(Duration::from_millis(60)));
        assert_eq!(m.switch_painted, Some(Duration::from_millis(120)));
        assert_eq!(m.graphics_ready, Some(Duration::from_millis(39)));
        assert_eq!(m.graphics_path, Some(GraphicsPath::Worker));
        // 키 반복 50회 (30 ms, 기다림 없음).
        let mut repeats = 0;
        for _ in 0..200 {
            match rig.tick(30).as_slice() {
                [ColumnAction::Key(ColumnMove::Down)] => repeats += 1,
                [] if repeats >= REPEAT_KEYS => break,
                [] => {}
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(repeats, REPEAT_KEYS);
        // 쉼 → 자세히 → 기본 보기 보임 → 쉼 → 두 번째 전환 (새 모델, ColumnId(0) 다시).
        assert_eq!(rig.tick(500), vec![ColumnAction::View(false)]);
        rig.view = ColumnSnapshot::default();
        assert!(rig.tick(20).is_empty(), "기본 보기 보임 → 쉼");
        rig.t += 495;
        rig.switched(0, 80);
        assert!(rig.tick(1).is_empty(), "두 번째 전환 끝 → 지켜봄");
        assert_eq!(rig.tick(600), vec![ColumnAction::Finish]);
        let m = rig.run.column_metrics();
        assert_eq!(m.switch2_painted, Some(Duration::from_millis(80)));
        assert_eq!(m.switch_painted, Some(Duration::from_millis(120)));
        let f = rig.run.folder_metrics();
        assert!(!f.timed_out);
        assert_eq!(f.ui_max, Some(Duration::from_millis(9)));
        assert_eq!(f.nav_complete, Some(Duration::from_millis(15)));
        assert!(rig.run.finished);
    }

    #[test]
    fn a_down_onto_a_file_gives_no_sample_and_the_median_ignores_it() {
        let mut m = ColumnMetrics::default();
        assert_eq!(m.next_col_median(), None);
        m.next_col = [30, 10, 20, 40].map(Duration::from_millis).to_vec();
        assert_eq!(m.next_col_median(), Some(Duration::from_millis(25)));
        m.next_col.push(Duration::from_millis(5));
        assert_eq!(m.next_col_median(), Some(Duration::from_millis(20)));
        assert_eq!(m.next_col_max(), Some(Duration::from_millis(40)));
    }

    #[test]
    fn large_times_first_paint_and_last_batch_then_scrolls_with_right_and_end() {
        let mut rig = Rig::new(FolderScenario::ColumnLarge);
        rig.open_and_switch();
        rig.switched(0, 50);
        rig.tick(1);
        assert_eq!(
            rig.tick(500),
            vec![ColumnAction::Select {
                column: 0,
                name: "files-10000".to_owned()
            }]
        );
        rig.view.columns.push(col(7, false));
        // 이전 열 0 의 늦은 묶음 · 그 전 지점은 세지 않는다.
        rig.event(
            0,
            ColumnEvent::ColumnLoaded {
                pane: P,
                column: ColumnId(0),
            },
        );
        rig.painted(90, 7);
        assert!(rig.tick(100).is_empty());
        rig.event(
            700,
            ColumnEvent::ColumnLoaded {
                pane: P,
                column: ColumnId(7),
            },
        );
        rig.view.columns[1] = col(7, true);
        assert!(rig.tick(800).is_empty(), "첫 그려짐 · 마지막 묶음 → 쉼");
        let m = rig.run.column_metrics();
        assert_eq!(m.col_first_painted, Some(Duration::from_millis(90)));
        assert_eq!(m.col_enum_done, Some(Duration::from_millis(800)));
        assert_eq!(rig.tick(500), vec![ColumnAction::Key(ColumnMove::Right)]);
        rig.view.active = 1;
        assert!(rig.tick(100).is_empty(), "→ 뒤 쉼");
        assert_eq!(rig.tick(250), vec![ColumnAction::Key(ColumnMove::End)]);
        rig.event(
            35,
            ColumnEvent::Point(ColumnPoint::ScrollEndPainted {
                pane: P,
                column: ColumnId(7),
            }),
        );
        assert!(rig.tick(40).is_empty());
        assert_eq!(
            rig.run.column_metrics().scroll_end_painted,
            Some(Duration::from_millis(35))
        );
        assert_eq!(rig.tick(501), vec![ColumnAction::Finish]);
        assert_eq!(rig.run.folder_metrics().items, Some(10));
    }

    #[test]
    fn deep_builds_the_path_by_name_and_waits_for_the_target_and_all_columns() {
        assert_eq!(deep_relative(3), r"d01\d02\d03");
        let mut rig = Rig::new(FolderScenario::ColumnDeep);
        rig.open_and_switch();
        rig.switched(0, 50);
        rig.tick(1);
        let actions = rig.tick(500);
        assert_eq!(
            actions,
            vec![ColumnAction::Open(format!(
                r"C:\m\x\{}",
                deep_relative(DEEP_DEPTH)
            ))]
        );
        // 재구성: 열 0 유지 + 새 열 1 ~ 12, 대상 열 (12) 먼저 그려짐.
        rig.view.columns = (0..=12).map(|id| col(id, id == 0)).collect();
        rig.view.active = 12;
        rig.painted(150, 12);
        assert!(
            rig.tick(160).is_empty(),
            "대상 열만 그려짐, 다른 열 불러오는 중"
        );
        assert_eq!(
            rig.run.column_metrics().deep_target_painted,
            Some(Duration::from_millis(150))
        );
        for id in 1..=12 {
            rig.event(
                10 * id,
                ColumnEvent::ColumnLoaded {
                    pane: P,
                    column: ColumnId(id),
                },
            );
        }
        rig.view.columns = (0..=12).map(|id| col(id, true)).collect();
        assert!(rig.tick(200).is_empty());
        assert_eq!(
            rig.run.column_metrics().deep_all_ready,
            Some(Duration::from_millis(160 + 120))
        );
        assert_eq!(rig.tick(501), vec![ColumnAction::Finish]);
    }

    #[test]
    fn preview_shows_then_cancels_during_loading_and_ends_in_the_default_view() {
        let mut rig = Rig::new(FolderScenario::ColumnPreview);
        rig.open_and_switch();
        assert_eq!(rig.tick(5), vec![ColumnAction::PreviewPane]);
        rig.view.side_panel = SidePanel::Preview;
        // 다음 관찰에서 켜짐 확인 → 전환.
        rig.switched(0, 50);
        rig.tick(1);
        let select = |name: &str| ColumnAction::Select {
            column: 0,
            name: name.to_owned(),
        };
        assert_eq!(rig.tick(500), vec![select(PREVIEW_FILES[0])]);
        rig.event(150, ColumnEvent::PreviewSettled);
        rig.event(400, ColumnEvent::Point(ColumnPoint::PreviewShown));
        rig.view.preview = PreviewStage::Shown;
        rig.view.preview_info = true;
        assert_eq!(rig.tick(500), vec![select(PREVIEW_FILES[1])]);
        assert_eq!(
            rig.run.column_metrics().preview_shown,
            Some(Duration::from_millis(250))
        );
        // 두 번째 파일: 머묾 → 로딩 중 → 세 번째 선택 (취소).
        rig.view.preview = PreviewStage::Settling;
        rig.view.preview_info = false;
        assert!(rig.tick(100).is_empty());
        rig.event(60, ColumnEvent::PreviewSettled);
        rig.view.preview = PreviewStage::Loading;
        assert_eq!(rig.tick(100), vec![select(PREVIEW_FILES[2])]);
        rig.event(1, ColumnEvent::PreviewUnload);
        rig.event(90, ColumnEvent::Point(ColumnPoint::PreviewUnloaded));
        rig.event(150, ColumnEvent::PreviewSettled);
        rig.event(330, ColumnEvent::Point(ColumnPoint::PreviewShown));
        rig.view.preview = PreviewStage::Shown;
        rig.view.preview_info = true;
        assert!(rig.tick(400).is_empty(), "취소 뒤 표시 · 해제 끝 → 쉼");
        let m = rig.run.column_metrics();
        assert_eq!(m.preview_unload, Some(Duration::from_millis(89)));
        assert_eq!(m.preview_shown, Some(Duration::from_millis(180)));
        assert_eq!(rig.tick(500), vec![ColumnAction::View(false)]);
        rig.view.column_view = false;
        rig.view.columns.clear();
        assert!(rig.tick(10).is_empty());
        assert_eq!(
            rig.tick(500),
            vec![ColumnAction::SelectDefault(PREVIEW_FILES[0].to_owned())]
        );
        rig.event(150, ColumnEvent::PreviewSettled);
        rig.event(260, ColumnEvent::Point(ColumnPoint::PreviewShown));
        assert!(rig.tick(300).is_empty());
        assert_eq!(
            rig.run.column_metrics().preview_shown,
            Some(Duration::from_millis(110))
        );
        assert_eq!(rig.tick(501), vec![ColumnAction::Finish]);
    }

    #[test]
    fn watch_waits_for_a_rescan_and_then_five_quiet_seconds() {
        let mut rig = Rig::new(FolderScenario::ColumnWatch);
        rig.open_and_switch();
        rig.switched(0, 50);
        rig.tick(1);
        rig.tick(500);
        rig.view.columns.push(col(1, true));
        rig.painted(40, 1);
        rig.event(
            300,
            ColumnEvent::ColumnLoaded {
                pane: P,
                column: ColumnId(1),
            },
        );
        assert!(rig.tick(400).is_empty(), "열 열림 → 감시 단계");
        // 변경이 오기 전에는 끝내지 않는다.
        assert!(rig.tick(6000).is_empty());
        for n in 0..4 {
            rig.event(0, ColumnEvent::RescanRequested { pane: P });
            rig.event(
                20,
                ColumnEvent::Point(ColumnPoint::RescanApplied {
                    pane: P,
                    column: ColumnId(1),
                    busy: Duration::from_millis(15),
                }),
            );
            assert!(rig.tick(1000).is_empty(), "{n}");
        }
        // 요청은 왔지만 아직 반영 전 = 기다림.
        rig.event(0, ColumnEvent::RescanRequested { pane: P });
        rig.view.columns[1].rescan_pending = true;
        assert!(rig.tick(6000).is_empty());
        rig.view.columns[1].rescan_pending = false;
        rig.event(
            0,
            ColumnEvent::Point(ColumnPoint::RescanApplied {
                pane: P,
                column: ColumnId(1),
                busy: Duration::from_millis(25),
            }),
        );
        assert!(rig.tick(4900).is_empty());
        assert!(rig.tick(200).is_empty(), "5 s 조용 → 지켜봄");
        let m = rig.run.column_metrics();
        assert_eq!(m.rescan_count, 5);
        assert_eq!(m.rescan_busy, Duration::from_millis(85));
        assert!(m.rescan_last_applied.is_some());
        assert_eq!(rig.tick(501), vec![ColumnAction::Finish]);
    }

    #[test]
    fn idle_opens_the_ten_thousand_column_under_the_deep_path_and_previews_the_image() {
        let mut rig = Rig::new(FolderScenario::ColumnIdle);
        rig.open_and_switch();
        rig.switched(0, 50);
        rig.tick(1);
        let target = format!(r"C:\m\x\{}\files-10000", deep_relative(DEEP_DEPTH));
        assert_eq!(rig.tick(500), vec![ColumnAction::Open(target)]);
        rig.view.columns = (0..=13).map(|id| col(id, true)).collect();
        rig.view.active = 13;
        rig.painted(100, 13);
        assert!(rig.tick(150).is_empty());
        assert_eq!(rig.run.column_metrics().deep_target_painted, None);
        assert_eq!(
            rig.tick(500),
            vec![ColumnAction::Select {
                column: 13,
                name: "image.png".to_owned()
            }]
        );
        // 처리기 없음이어도 정보 (썸네일) 가 오면 끝.
        rig.event(150, ColumnEvent::PreviewSettled);
        rig.view.preview = PreviewStage::NoHandler;
        assert!(rig.tick(200).is_empty(), "정보 기다림");
        rig.view.preview_info = true;
        assert!(rig.tick(10).is_empty());
        assert_eq!(rig.tick(501), vec![ColumnAction::Finish]);
        assert!(!rig.run.folder_metrics().timed_out);
    }

    #[test]
    fn the_csv_row_appends_the_column_contract_after_the_u2_columns() {
        use super::super::folder::{CSV_HEADER, csv_row};
        // C11 계약 (tools/measure-folder.ps1 머리말) 의 열 순서.
        let contract = "switch_painted_ms, switch2_painted_ms, graphics_ready_ms, graphics_ui_ms, graphics_path, next_col_painted_ms, next_col_painted_max_ms, col_first_painted_ms, col_enum_done_ms, scroll_end_painted_ms, deep_target_painted_ms, deep_all_ready_ms, preview_shown_ms, preview_unload_ms, rescan_count, rescan_busy_ms, rescan_last_applied_utc, probe_max_ms";
        // U5 분할 열 (S15) 은 이 계약 뒤에 붙는다.
        assert!(CSV_HEADER.contains(&format!(
            ",{},layout_painted_ms,",
            contract.replace(", ", ",")
        )));
        assert!(CSV_HEADER.starts_with("utc,profile,pid,scenario,folder,items,ui_max_ms,"));
        let args = FolderArgs {
            path: r"C:\m\col-watch".to_owned(),
            scenario: FolderScenario::ColumnWatch,
            common: crate::launch::MeasureArgs::default(),
        };
        let ms = Duration::from_millis;
        let metrics = ColumnMetrics {
            switch_painted: Some(ms(120)),
            graphics_path: Some(GraphicsPath::Fallback),
            next_col: vec![ms(30), ms(10), ms(20)],
            rescan_count: 3,
            rescan_busy: ms(45),
            rescan_last_applied_utc: Some("2026-12-09T01:02:03.456Z".to_owned()),
            probe_max: Some(Duration::ZERO),
            ..ColumnMetrics::default()
        };
        let folder = FolderMetrics {
            ui_max: Some(ms(12)),
            ..FolderMetrics::default()
        };
        let row = csv_row("t", 4242, &args, &folder, &metrics, None, None);
        let cells: Vec<&str> = row.split(',').collect();
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(cells.len(), header.len());
        let cell = |name: &str| cells[header.iter().position(|h| *h == name).unwrap()];
        assert_eq!(cell("pid"), "4242");
        assert_eq!(cell("scenario"), "column-watch");
        assert_eq!(cell("ui_max_ms"), "12.0");
        assert_eq!(cell("switch_painted_ms"), "120.0");
        assert_eq!(cell("switch2_painted_ms"), "");
        assert_eq!(cell("graphics_path"), "fallback");
        assert_eq!(cell("next_col_painted_ms"), "20.0");
        assert_eq!(cell("next_col_painted_max_ms"), "30.0");
        assert_eq!(cell("rescan_count"), "3");
        assert_eq!(cell("rescan_busy_ms"), "45.0");
        assert_eq!(cell("rescan_last_applied_utc"), "2026-12-09T01:02:03.456Z");
        assert_eq!(cell("probe_max_ms"), "0.0");
        assert_eq!(GraphicsPath::Gdi.csv(), "none");
        assert_eq!(GraphicsPath::Worker.csv(), "worker");
    }

    #[test]
    fn a_missing_item_or_a_stuck_run_finishes_with_what_it_has() {
        let mut rig = Rig::new(FolderScenario::ColumnLarge);
        rig.open_and_switch();
        rig.run.abort();
        assert_eq!(rig.tick(5), vec![ColumnAction::Finish]);
        assert!(rig.run.folder_metrics().timed_out);

        let mut rig = Rig::new(FolderScenario::ColumnDeep);
        rig.ready = false;
        assert!(rig.tick(0).is_empty());
        assert_eq!(rig.tick(61_000), vec![ColumnAction::Finish]);
        assert!(rig.run.folder_metrics().timed_out);
        assert!(rig.tick(10).is_empty());
    }
}
