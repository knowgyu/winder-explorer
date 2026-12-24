//! 분할 보기 측정 시나리오 `--measure-folder <경로> --measure-scenario split*` (U5 LC-52 SplitMeasure, 계획 Step
//! S15, NFR-03 · 04 · 06, AC-17-1 · AC-33-2).
//!
//! U2 폴더 측정 관찰자 ([`FolderObserver`], LC-20) 로 붙어, 첫 폴더 표시 뒤 1초 쉬고 주소 이동 `<경로>` 로 1번
//! pane 을 채운 다음 레이아웃 명령을 직접 발행한다 (`winder_ui::split_measure::SplitDriver`). 끝나면 U2 와 같은
//! CSV 에 1줄을 쓰고 창을 닫는다 (U4 열 뒤에 분할 열, `super::folder::CSV_HEADER`). 진행 ([`SplitRun`]) 은 관찰
//! 값 ([`SplitTick`]) 만 보는 순수 상태 기계이고 화면 조작은 [`SplitAction`] 으로 돌려준다.
//!
//! | 시나리오 | 진행 (모두 주소 이동 `<경로>` → 0.5 s → 측정 구간 시작) | 판정 열 (`tools/measure-folder.ps1`) |
//! | --- | --- | --- |
//! | `split` | 2 좌우 → 4 → 2 상하 → 3 → 1 → 4 (사이 0.5 s) → pane 2 · 3 · 4 · 1 활성 (0.2 s 간격) | `layout_painted_max_ms` · `pane_first_item_max_ms` · `ui_max_ms` |
//! | `split-drag` | 4분할 → 경계 끌기 60번 (16 ms 간격, 가로 · 세로 동시) | `ui_max_ms` |
//! | `split-idle` | 4분할 (pane 마다 `<경로>`) → 1 s → 끝 → `--measure-idle` 초 유휴 | `idle_pws_mb` |
//! | `split-fault` | (debug) 4분할 → pane 4 칼럼뷰 → 2 좌우 → pane 4 열거 멈춤 켬 → 4 (pane 4 열 다시 읽기 멈춤) → pane 2 · 3 · 1 활성 → 2 좌우 (숨김 = 작업 취소) → 4 → 멈춤 끔 → 1 | `ui_max_ms` (NFR-06 격리) |
//!
//! | `tabs` | 새 탭 → 상위 폴더 → 탭 1 · 2 오가기 10번 (0.5 s 간격) | `layout_painted_max_ms` · `pane_first_item_max_ms` · `ui_max_ms` |
//! | `tabs-idle` | 새 탭 7번 (탭 8개, 모두 `<경로>`) → 1 s → 끝 → `--measure-idle` 초 유휴 | `idle_pws_mb` |
//!
//! 탭 시나리오는 같은 열을 쓴다: `layout_painted` = 탭 명령 → 주 창 첫 그리기, `pane_first_item` = 탭 명령 → 그 탭
//! 폴더의 항목 수가 보이고 그릴 창이 남지 않은 첫 관찰.
//!
//! 시간 기준: `layout_painted` = 레이아웃 명령 → 주 창 첫 그리기 (pane 배치 + 배경 + 활성 테두리, NFR Design 첫 프레임 정의, D-U5-01), `pane_first_item` = 레이아웃 명령 →
//! 새로 보인 pane 기본 보기 항목 수 > 0 인 첫 관찰. 멈춤을 건 pane 은 첫 항목을 기다리지 않는다.

use std::time::{Duration, Instant};

use winder_core::layout::{LayoutKind, MAX_PANES, Ratios};
use winder_core::task::PaneId;
use winder_shell::log_warn;
use winder_ui::split_measure;
use winder_ui::{FolderDriver, FolderObserver, FolderPoint};

use super::column::ColumnMetrics;
use super::folder::{
    FolderMetrics, LINGER, RUN_TIMEOUT, SETTLE_AFTER_READY, SETTLE_BETWEEN, write_and_close,
};
use crate::launch::{FolderArgs, FolderScenario};

/// 활성 pane 바꾸기 사이 간격.
pub const ACTIVATE_GAP: Duration = Duration::from_millis(200);
/// 경계 끌기 횟수.
pub const DRAG_MOVES: usize = 60;
/// 경계 끌기 간격 (마우스 이동 메시지 주기 근사).
pub const DRAG_GAP: Duration = Duration::from_millis(16);
/// `split-fault` 에서 열거를 멈추는 pane (4번 pane).
pub const FAULT_PANE: PaneId = PaneId(3);

/// `tabs` 에서 탭 1 · 2 를 오가는 횟수.
pub const TAB_ROUNDS: usize = 5;
/// `tabs-idle` 의 탭 수.
pub const IDLE_TABS: usize = 8;

/// 분할 측정 결과 (CSV U5 열).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SplitMetrics {
    /// 레이아웃 명령 → 그리기 끝 (명령마다 1개).
    pub layout_painted: Vec<Duration>,
    /// 레이아웃 명령 → 새로 보인 pane 첫 항목 (pane 마다 1개).
    pub pane_first_item: Vec<Duration>,
    /// 끝에 보이는 pane 수.
    pub panes: Option<usize>,
    /// 열거를 멈춘 pane 번호 (1 부터, 없으면 `None`).
    pub fault_pane: Option<u8>,
}

fn median(values: &[Duration]) -> Option<Duration> {
    let mut sorted = values.to_vec();
    sorted.sort();
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / 2),
    }
}

impl SplitMetrics {
    /// 레이아웃 그리기 중앙값.
    pub fn layout_median(&self) -> Option<Duration> {
        median(&self.layout_painted)
    }

    /// 레이아웃 그리기 최대.
    pub fn layout_max(&self) -> Option<Duration> {
        self.layout_painted.iter().max().copied()
    }

    /// 새 pane 첫 항목 중앙값.
    pub fn first_item_median(&self) -> Option<Duration> {
        median(&self.pane_first_item)
    }

    /// 새 pane 첫 항목 최대.
    pub fn first_item_max(&self) -> Option<Duration> {
        self.pane_first_item.iter().max().copied()
    }
}

/// 관찰 1회의 값 (UI 스레드에서 읽음).
#[derive(Debug, Clone)]
pub struct SplitTick {
    /// 관찰 시각.
    pub now: Instant,
    /// 첫 폴더 표시 완료를 지남.
    pub ready: bool,
    /// 그릴 창이 남아 있음.
    pub paint_pending: bool,
    /// 마지막 레이아웃 명령 뒤 첫 주 창 그리기 (배치 + 배경) 시각.
    pub frame_painted: Option<Instant>,
    /// 측정 구간 UI 단일 작업 최대 (지금까지).
    pub ui_max: Duration,
    /// 지금 레이아웃.
    pub layout: LayoutKind,
    /// 활성 pane.
    pub active: PaneId,
    /// pane 번호별 기본 보기 항목 수.
    pub items: [Option<i32>; MAX_PANES],
}

/// 시나리오가 요청하는 화면 조작.
#[derive(Debug, Clone, PartialEq)]
pub enum SplitAction {
    /// UI 단일 작업 최대를 0 으로 (측정 구간 시작).
    ResetUiMax,
    /// 활성 pane 주소 제출.
    Open(String),
    /// 레이아웃 바꾸기.
    Layout(LayoutKind),
    /// 새 탭.
    NewTab,
    /// 탭 고르기.
    SelectTab(usize),
    /// 경계 끌기 1번.
    Drag(Ratios),
    /// pane 활성화.
    Activate(PaneId),
    /// 열거 멈춤 켜기 (`Some`) · 끄기 (`None`).
    Fault(Option<PaneId>),
    /// pane 을 칼럼뷰로.
    ColumnView(PaneId),
    /// 측정 끝 (기록 쓰기 · 창 닫기).
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Ready,
    Open,
    Pause(Duration),
    Begin,
    Layout(LayoutKind),
    Activate(u8),
    Drag,
    Fault(bool),
    ColumnView(u8),
    /// 새 탭 (지금 탭과 같은 폴더).
    NewTab,
    /// 새 탭에서 `<경로>` 의 상위 폴더 열기.
    OpenParent,
    /// 탭 고르기 (0 = `<경로>`, 1 = 상위 폴더).
    Tab(usize),
    Linger,
}

fn plan(scenario: FolderScenario) -> Vec<Step> {
    use LayoutKind::*;
    use Step::*;
    let p = Pause(SETTLE_BETWEEN);
    let head = [Ready, Open, p, Begin];
    let tail: Vec<Step> = match scenario {
        FolderScenario::Split => vec![
            Layout(TwoColumns),
            p,
            Layout(Four),
            p,
            Layout(TwoRows),
            p,
            Layout(Three),
            p,
            Layout(One),
            p,
            Layout(Four),
            p,
            Activate(1),
            Activate(2),
            Activate(3),
            Activate(0),
        ],
        FolderScenario::SplitDrag => vec![Layout(Four), p, Begin, Drag, p],
        FolderScenario::SplitIdle => vec![Layout(Four), Pause(SETTLE_AFTER_READY)],
        // 기본 보기는 셸이 스스로 열거하므로 pane 4 를 칼럼뷰로 바꾸고 숨겼다가 멈춤을 건 채 다시 보인다
        // (다시 보이면 열을 다시 읽음, BR-S-10 → 그 열거가 멈춤).
        FolderScenario::SplitFault => vec![
            Layout(Four),
            p,
            ColumnView(3),
            p,
            Layout(TwoColumns),
            p,
            Fault(true),
            Layout(Four),
            p,
            Activate(1),
            Activate(2),
            Activate(0),
            Layout(TwoColumns),
            p,
            Layout(Four),
            p,
            Fault(false),
            Layout(One),
            p,
        ],
        FolderScenario::Tabs => {
            let mut steps = vec![NewTab, p, OpenParent, p];
            for _ in 0..TAB_ROUNDS {
                steps.extend([Tab(0), p, Tab(1), p]);
            }
            steps
        }
        FolderScenario::TabsIdle => {
            let mut steps = [NewTab, p].repeat(IDLE_TABS - 1);
            steps.push(Pause(SETTLE_AFTER_READY));
            steps
        }
        _ => Vec::new(),
    };
    head.into_iter().chain(tail).chain([Linger]).collect()
}

#[derive(Debug, Clone)]
enum Wait {
    None,
    Until(Instant),
    Layout {
        at: Instant,
        painted: bool,
        waiting: Vec<PaneId>,
    },
    Drag {
        done: usize,
        last: Instant,
    },
    Tab {
        at: Instant,
        painted: bool,
        /// 기다리는 항목 수 (`None` = 직전 폴더와 다른 수).
        items: Option<i32>,
    },
}

/// 시나리오 1회 진행 (순수 상태 기계).
#[derive(Debug, Clone)]
pub struct SplitRun {
    path: String,
    steps: Vec<Step>,
    index: usize,
    wait: Wait,
    started: Option<Instant>,
    ready_at: Option<Instant>,
    fault: Option<PaneId>,
    /// 탭 시나리오의 폴더별 항목 수 (`<경로>`, 상위 폴더).
    tab_items: [Option<i32>; 2],
    finished: bool,
    folder: FolderMetrics,
    metrics: SplitMetrics,
}

impl SplitRun {
    /// 분할 시나리오 · 시험 경로로 만든다.
    pub fn new(scenario: FolderScenario, path: &str) -> Self {
        Self {
            path: path.trim_end_matches(['\\', '/']).to_owned(),
            steps: plan(scenario),
            index: 0,
            wait: Wait::None,
            started: None,
            ready_at: None,
            fault: None,
            tab_items: [None; 2],
            finished: false,
            folder: FolderMetrics::default(),
            metrics: SplitMetrics::default(),
        }
    }

    /// U2 공통 열 결과.
    pub fn folder_metrics(&self) -> &FolderMetrics {
        &self.folder
    }

    /// 분할 열 결과.
    pub fn split_metrics(&self) -> &SplitMetrics {
        &self.metrics
    }

    /// 관찰 1회 → 화면 조작.
    pub fn step(&mut self, tick: &SplitTick) -> Vec<SplitAction> {
        let mut actions = Vec::new();
        if self.finished {
            return actions;
        }
        let started = *self.started.get_or_insert(tick.now);
        if tick.now.saturating_duration_since(started) > RUN_TIMEOUT {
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

    fn enter(&mut self, step: Step, tick: &SplitTick, actions: &mut Vec<SplitAction>) -> Wait {
        let now = tick.now;
        match step {
            Step::Ready | Step::Open => {
                if step == Step::Open {
                    actions.push(SplitAction::Open(self.path.clone()));
                }
                Wait::None
            }
            Step::Pause(d) => Wait::Until(now + d),
            Step::Begin => {
                actions.push(SplitAction::ResetUiMax);
                Wait::None
            }
            Step::Layout(kind) => {
                let waiting = (0..MAX_PANES as u8)
                    .map(PaneId)
                    .filter(|&p| kind.shows(p) && !tick.layout.shows(p) && Some(p) != self.fault)
                    .collect();
                actions.push(SplitAction::Layout(kind));
                Wait::Layout {
                    at: now,
                    painted: false,
                    waiting,
                }
            }
            Step::Activate(n) => {
                actions.push(SplitAction::Activate(PaneId(n)));
                Wait::Until(now + ACTIVATE_GAP)
            }
            Step::Drag => Wait::Drag {
                done: 0,
                last: now - DRAG_GAP,
            },
            Step::Fault(on) => {
                self.fault = on.then_some(FAULT_PANE);
                if on {
                    self.metrics.fault_pane = Some(FAULT_PANE.0 + 1);
                }
                actions.push(SplitAction::Fault(self.fault));
                Wait::None
            }
            Step::NewTab => {
                self.tab_items[0] = tick.items[usize::from(tick.active.0)];
                actions.push(SplitAction::NewTab);
                Wait::Tab {
                    at: now,
                    painted: false,
                    items: self.tab_items[0],
                }
            }
            Step::OpenParent => {
                let parent = self.path.rfind('\\').map_or("", |at| &self.path[..at]);
                actions.push(SplitAction::Open(parent.to_owned()));
                Wait::None
            }
            Step::Tab(n) => {
                actions.push(SplitAction::SelectTab(n));
                Wait::Tab {
                    at: now,
                    painted: false,
                    items: self.tab_items[n.min(1)],
                }
            }
            Step::ColumnView(n) => {
                actions.push(SplitAction::ColumnView(PaneId(n)));
                Wait::None
            }
            Step::Linger => Wait::Until(now + LINGER),
        }
    }

    fn poll(&mut self, step: Step, tick: &SplitTick, actions: &mut Vec<SplitAction>) -> bool {
        let now = tick.now;
        let mut wait = std::mem::replace(&mut self.wait, Wait::None);
        let done = match (step, &mut wait) {
            (Step::Ready, _) => {
                if tick.ready {
                    self.ready_at.get_or_insert(now);
                }
                self.ready_at
                    .is_some_and(|at| now >= at + SETTLE_AFTER_READY)
            }
            (Step::Open, _) => {
                let items = tick.items[usize::from(tick.active.0)];
                items.is_some_and(|n| n > 0) && !tick.paint_pending
            }
            (
                Step::Layout(_),
                Wait::Layout {
                    at,
                    painted,
                    waiting,
                },
            ) => {
                if !*painted && let Some(frame) = tick.frame_painted.filter(|t| *t >= *at) {
                    *painted = true;
                    self.metrics.layout_painted.push(frame - *at);
                }
                let at = *at;
                waiting.retain(|p| {
                    let shown = tick.items[usize::from(p.0)].is_some_and(|n| n > 0);
                    if shown {
                        self.metrics.pane_first_item.push(now - at);
                    }
                    !shown
                });
                *painted && waiting.is_empty()
            }
            (Step::OpenParent, _) => {
                let items = tick.items[usize::from(tick.active.0)];
                let shown = items.is_some_and(|n| n > 0)
                    && items != self.tab_items[0]
                    && !tick.paint_pending;
                if shown {
                    self.tab_items[1] = items;
                }
                shown
            }
            (Step::NewTab | Step::Tab(_), Wait::Tab { at, painted, items }) => {
                if !*painted && let Some(frame) = tick.frame_painted.filter(|t| *t >= *at) {
                    *painted = true;
                    self.metrics.layout_painted.push(frame - *at);
                }
                let shown = tick.items[usize::from(tick.active.0)] == *items && !tick.paint_pending;
                if shown && *painted {
                    self.metrics.pane_first_item.push(now - *at);
                }
                shown && *painted
            }
            (Step::Drag, Wait::Drag { done, last }) => {
                if *done < DRAG_MOVES && now >= *last + DRAG_GAP {
                    #[allow(clippy::cast_precision_loss)]
                    let t = *done as f32 / (DRAG_MOVES - 1) as f32;
                    actions.push(SplitAction::Drag(Ratios {
                        x: 0.3 + 0.4 * t,
                        y: 0.7 - 0.4 * t,
                    }));
                    *done += 1;
                    *last = now;
                }
                *done >= DRAG_MOVES
            }
            (Step::Pause(_) | Step::Activate(_) | Step::Linger, Wait::Until(until)) => {
                now >= *until
            }
            (Step::Begin | Step::Fault(_) | Step::ColumnView(_), _) => true,
            // 단계와 기다림이 어긋남 (있을 수 없음): 넘어간다.
            _ => true,
        };
        self.wait = wait;
        done
    }

    fn finish(&mut self, tick: &SplitTick, actions: &mut Vec<SplitAction>) {
        self.folder.ui_max = Some(tick.ui_max);
        self.folder.items = tick.items[usize::from(tick.active.0)];
        self.metrics.panes = Some(tick.layout.visible_count());
        if self.fault.take().is_some() {
            actions.push(SplitAction::Fault(None));
        }
        self.finished = true;
        actions.push(SplitAction::Finish);
    }
}

/// 분할 측정 관찰자 (UI 스레드).
pub struct SplitMeasureObserver {
    args: FolderArgs,
    run: SplitRun,
    started: bool,
    finished: bool,
}

impl SplitMeasureObserver {
    /// 옵션으로 만든다 (`args.scenario` = 분할 시나리오).
    pub fn new(args: FolderArgs) -> Self {
        Self {
            run: SplitRun::new(args.scenario, &args.path),
            args,
            started: false,
            finished: false,
        }
    }
}

/// 열거 멈춤 켜기 · 끄기 (debug 빌드 전용, release = 경고만).
fn arm_fault(pane: Option<PaneId>) {
    #[cfg(debug_assertions)]
    winder_shell::probe::arm_pane_fault(pane.map(winder_shell::probe::PaneFault::HangEnumerate));
    #[cfg(not(debug_assertions))]
    if pane.is_some() {
        log_warn!("split-fault: 열거 멈춤은 debug 빌드 전용이라 멈춤 없이 진행합니다");
    }
}

impl FolderObserver for SplitMeasureObserver {
    fn point(&mut self, _point: FolderPoint, _at: Instant) {}

    fn tick(&mut self, ui: &FolderDriver<'_>) {
        if self.finished {
            return;
        }
        let Some(driver) = split_measure::driver() else {
            return;
        };
        if !self.started {
            self.started = true;
            split_measure::start();
        }
        let _ = split_measure::take_shown();
        let tick = SplitTick {
            now: Instant::now(),
            ready: ui.ready(),
            paint_pending: ui.paint_pending(),
            frame_painted: split_measure::frame_painted_at(),
            ui_max: ui.ui_max().max(split_measure::input_max()),
            layout: driver.layout(),
            active: driver.active(),
            items: std::array::from_fn(|i| driver.items(PaneId(i as u8))),
        };
        for action in self.run.step(&tick) {
            match action {
                SplitAction::ResetUiMax => {
                    ui.reset_ui_max();
                    split_measure::reset_input_max();
                }
                SplitAction::Open(path) => ui.open(&path),
                SplitAction::Layout(kind) => driver.set_layout(kind),
                SplitAction::NewTab => driver.new_tab(),
                SplitAction::SelectTab(index) => driver.select_tab(index),
                SplitAction::Drag(ratios) => driver.drag(ratios),
                SplitAction::Activate(pane) => driver.activate(pane),
                SplitAction::Fault(pane) => arm_fault(pane),
                SplitAction::ColumnView(pane) => driver.column_view(pane),
                SplitAction::Finish => {
                    self.finished = true;
                    ui.stop();
                    split_measure::stop();
                    if self.run.folder_metrics().timed_out {
                        log_warn!(
                            "분할 측정 ({}) 이 제한 시간 안에 끝나지 않았습니다",
                            self.args.scenario.name()
                        );
                    }
                    let column = ColumnMetrics {
                        split: self.run.split_metrics().clone(),
                        ..ColumnMetrics::default()
                    };
                    write_and_close(
                        self.args.clone(),
                        self.run.folder_metrics().clone(),
                        column,
                        ui.handle(),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Clock(Instant);

    impl Clock {
        fn at(&self, ms: u64) -> Instant {
            self.0 + Duration::from_millis(ms)
        }
    }

    fn tick(now: Instant, layout: LayoutKind, items: [Option<i32>; MAX_PANES]) -> SplitTick {
        SplitTick {
            now,
            ready: true,
            paint_pending: false,
            frame_painted: Some(now),
            ui_max: Duration::from_millis(7),
            layout,
            active: PaneId(0),
            items,
        }
    }

    /// 다음 조작이 나올 때까지 같은 관찰을 시각만 늘려 넣는다.
    fn run_until(
        run: &mut SplitRun,
        clock: &Clock,
        ms: &mut u64,
        layout: LayoutKind,
        items: [Option<i32>; MAX_PANES],
    ) -> Vec<SplitAction> {
        for _ in 0..2000 {
            *ms += 5;
            let actions = run.step(&tick(clock.at(*ms), layout, items));
            if !actions.is_empty() {
                return actions;
            }
        }
        panic!("조작 없음");
    }

    /// `split`: 레이아웃 6번 · 새 pane 첫 항목 · 활성 4번 → 끝 (시간은 명령 기준).
    #[test]
    fn split_runs_every_layout_and_records_new_panes() {
        let clock = Clock(Instant::now());
        let mut ms = 0;
        let mut run = SplitRun::new(FolderScenario::Split, r"C:\w\files-1000\");
        let full = [Some(10); MAX_PANES];
        let mut layout = LayoutKind::One;
        let mut seen = Vec::new();
        loop {
            let actions = run_until(&mut run, &clock, &mut ms, layout, full);
            for action in &actions {
                if let SplitAction::Layout(kind) = action {
                    layout = *kind;
                }
            }
            let end = actions.contains(&SplitAction::Finish);
            seen.extend(actions);
            if end {
                break;
            }
        }
        assert_eq!(seen[0], SplitAction::Open(r"C:\w\files-1000".to_owned()));
        let layouts = seen
            .iter()
            .filter(|a| matches!(a, SplitAction::Layout(_)))
            .count();
        assert_eq!(layouts, 6);
        let activates = seen
            .iter()
            .filter(|a| matches!(a, SplitAction::Activate(_)))
            .count();
        assert_eq!(activates, 4);
        let m = run.split_metrics();
        assert_eq!(m.layout_painted.len(), 6);
        // 2 좌우 (1) + 4 (2) + 3 (0, 숨김에서 다시) ... = 새로 보인 pane 마다 1개.
        assert_eq!(m.pane_first_item.len(), 1 + 2 + 1 + 3);
        assert_eq!(m.panes, Some(4));
        assert_eq!(run.folder_metrics().ui_max, Some(Duration::from_millis(7)));
    }

    /// `split-fault`: 멈춘 pane 은 기다리지 않고, 끝에 멈춤을 끈다.
    #[test]
    fn a_faulted_pane_is_not_awaited_and_the_fault_is_cleared() {
        let clock = Clock(Instant::now());
        let mut ms = 0;
        let mut run = SplitRun::new(FolderScenario::SplitFault, r"C:\w");
        // pane 4 는 숨기기 전 항목을 그대로 보이고 다시 읽기만 멈춘다.
        let mut items = [Some(10); MAX_PANES];
        let mut layout = LayoutKind::One;
        let mut seen = Vec::new();
        loop {
            let actions = run_until(&mut run, &clock, &mut ms, layout, items);
            for action in &actions {
                if let SplitAction::Layout(kind) = action {
                    layout = *kind;
                }
                if *action == SplitAction::Fault(None) {
                    items[3] = Some(10);
                }
            }
            let end = actions.contains(&SplitAction::Finish);
            seen.extend(actions);
            if end {
                break;
            }
        }
        assert!(seen.contains(&SplitAction::Fault(Some(FAULT_PANE))));
        assert!(seen.contains(&SplitAction::Fault(None)));
        assert!(!run.folder_metrics().timed_out);
        assert_eq!(run.split_metrics().fault_pane, Some(4));
    }

    /// `tabs`: 새 탭 · 상위 폴더 뒤 10번 전환을 모두 기록하고, 다른 폴더의 항목 수로는 끝나지 않는다.
    #[test]
    fn tabs_wait_for_the_items_of_the_selected_tab() {
        let clock = Clock(Instant::now());
        let mut ms = 0;
        let mut run = SplitRun::new(FolderScenario::Tabs, r"C:\w\files-10000");
        let mut items = [Some(10_000); MAX_PANES];
        let mut selected = 0;
        loop {
            let actions = run_until(&mut run, &clock, &mut ms, LayoutKind::One, items);
            for action in &actions {
                match action {
                    SplitAction::Open(path) if path == r"C:\w" => items = [Some(3); MAX_PANES],
                    SplitAction::SelectTab(n) => {
                        // 이전 탭 항목이 남아 있는 동안에는 끝나지 않는다.
                        let before = run.split_metrics().pane_first_item.len();
                        ms += 5;
                        run.step(&tick(clock.at(ms), LayoutKind::One, items));
                        assert_eq!(run.split_metrics().pane_first_item.len(), before);
                        items = [Some([10_000, 3][*n]); MAX_PANES];
                        selected += 1;
                    }
                    _ => {}
                }
            }
            if actions.contains(&SplitAction::Finish) {
                break;
            }
        }
        assert_eq!(selected, TAB_ROUNDS * 2);
        assert_eq!(
            run.split_metrics().pane_first_item.len(),
            1 + TAB_ROUNDS * 2
        );
        assert!(!run.folder_metrics().timed_out);
    }

    /// `split-drag`: 경계 끌기 60번, 비율은 0 ~ 1 안.
    #[test]
    fn drag_sends_sixty_moves_inside_the_range() {
        let clock = Clock(Instant::now());
        let mut ms = 0;
        let mut run = SplitRun::new(FolderScenario::SplitDrag, r"C:\w");
        let full = [Some(10); MAX_PANES];
        let mut layout = LayoutKind::One;
        let mut drags = Vec::new();
        loop {
            let actions = run_until(&mut run, &clock, &mut ms, layout, full);
            for action in &actions {
                match action {
                    SplitAction::Layout(kind) => layout = *kind,
                    SplitAction::Drag(r) => drags.push(*r),
                    _ => {}
                }
            }
            if actions.contains(&SplitAction::Finish) {
                break;
            }
        }
        assert_eq!(drags.len(), DRAG_MOVES);
        assert!(
            drags
                .iter()
                .all(|r| (0.0..=1.0).contains(&r.x) && (0.0..=1.0).contains(&r.y))
        );
    }
}
