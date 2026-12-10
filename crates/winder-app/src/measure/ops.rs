//! 조작 측정 모드 `--measure-ops <시나리오>` (U3 LC-33 OpsMetrics, 계획 Step O19, NFR-03 · NFR-04 (2) ·
//! NFR-04 · 07 숨김, AC-12-2 · AC-33-2).
//!
//! 주 창의 조작 측정 관찰자 ([`OpsObserver`]) 로 붙는다. 첫 폴더 표시 (`ready`) 뒤 1초 쉬고, 보조 스레드가
//! 원본 항목 (`--measure-src` 열거) · 대상 위치를 준비하면 시나리오를 실행한 다음 CSV 1줄을 덧붙이고 스스로
//! 끝난다. 시나리오 진행 ([`OpsRun`]) 은 [`OpsUi`] (주 창 조작 · 조회) 와 측정 지점만 보는 상태 기계라 가짜 UI
//! 로 예시 시험한다. 명령줄 · CSV 계약 = `tools/measure-ops.ps1` 머리말 (계획 O11 · O19 공통).
//!
//! | 시나리오 | 진행 (측정 구간 = `*` 부터) |
//! | --- | --- |
//! | `clipboard` | 원본 열기 → 전체 선택 → `*` 명령 모음 잘라내기 10회 · 복사 10회 (150ms 간격, 마지막이 복사라 클립보드는 복사 상태로 남음) → 변경 알림 1초 대기 |
//! | `longcopy` | 원본 열기 → 전체 선택 → 복사 (`button` = 명령 모음, `paste` = 기본 보기 Ctrl+C) → 대상 열기 → `*` 붙여넣기 (`button` = 명령 모음, `paste` = 기본 보기 Ctrl+V) → 끝 대기 |
//! | `concurrent` | `*` 원본 전체 → `<대상>\op-1` ~ `op-8` 복사 8건 연달아 제출 (Winder 조작) → 모두 끝 대기 |
//! | `drag` | `<대상>\d1\d2\d3` 열기 → `*` 원본 항목을 breadcrumb 구간 d3 → d2 → d1 → d2 → d1 위로 (Ctrl = 복사) → d1 에 놓기 → 끝 대기 |
//! | `closewait` | `longcopy` 와 같음 + 조작이 시작되고 300ms 뒤 Ctrl+W (`CloseRequested`) → 조작 0 · 셸 참조 0 (`last_op_end`) 에 기록 → 프로세스가 스스로 종료 (500ms 확인 뒤) |
//!
//! 끝 판정: Winder 조작 (명령 모음 · 동시 복사) = 제출한 `Op` 의 결과가 모두 옴, 셸 복사 엔진 (`paste` · 드롭)
//! = 셸 프로세스 참조가 생겼다가 0 (5초 안에 참조가 생기지 않으면 동기 처리로 보고 그 호출이 돌아온 시각).
//! U3 결함 D-1 · D-2 수정 뒤 `paste` (기본 보기 Ctrl+V) · 드롭은 Winder 조작을 제출하므로, 제출이 보이면 Winder
//! 조작 판정 (결과가 모두 옴 + 셸 참조 0) 으로 바꾼다. `paste` 는 붙여넣기 단추가 켜질 상태가 된 뒤 Ctrl+V 를
//! 보낸다 (실제 사용과 같은 조건, 5초 넘으면 그대로 보냄).
//! 끝난 뒤 500ms 더 지켜보고 (`ui_max` · 조작 스레드가 끝남) 기록한다 (`closewait` 제외). 단계마다 2분,
//! 시나리오 전체 한도 (스크립트 한도보다 짧음) 를 넘기거나 계기를 만들지 못하면 기록 없이 Warn 로그 후 닫는다
//! (스크립트 = 측정 줄 없음 → 측정 실패).
//!
//! CSV 열 (계약 순서, 없는 값 = 빈 칸, 시각 = Unix epoch ms UTC, 시간 = ms, 메모리 = MB) = [`CSV_HEADER`].
//! 끝 열 `profile` 은 계약의 선택 열. 기본 CSV = `%LOCALAPPDATA%\Winder\verify\ops-runs.csv`.
//!
//! 병합 전 (트랙 C1 · C2 빈 함수) 에 의존하는 동작: 전체 선택 (`ops::select_items`), 명령 모음 버튼
//! (`ops::on_command_button`), 클립보드 변경 알림 · 붙여넣기 버튼 활성 (C1 클립보드 등록), 셸 프로세스 참조
//! (C1 `ProcessRef` 등록), breadcrumb 드롭 대상 (C2 `shell_ui::drop_probe`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winder_core::task::{BatchPolicy, Item, ItemId, Location, TaskOutcome};
use winder_shell::com::ComApartment;
use winder_shell::metrics;
use winder_shell::probe::ResponsivenessProbe;
use winder_shell::shell_tasks::{self, EnumOptions};
use winder_shell::system;
use winder_shell::task::{CancelToken, TaskContext};
use winder_shell::{log_info, log_warn};
use winder_ui::ops_measure::{
    OpsButton, OpsCount, OpsDriver, OpsPoint, OpsSpan, ShortcutPath, ViewShortcut,
};
use winder_ui::{OpsObserver, UiHandle};

use super::{append_row, mb, ms, profile};
use crate::launch::{OpsArgs, OpsScenario, OpsVia};

/// CSV 머리줄 (계약 열 순서 + 선택 열 `profile`, `tools/measure-ops.ps1` 은 이름으로 읽음).
pub const CSV_HEADER: &str = "scenario,clip_set_ms,clip_notify_ms,op_submit,op_done,progress_shown_ms,op_threads_before,op_threads_max,op_threads_after,ui_max_ms,probe_max_ms,pws_start_mb,pws_max_mb,pws_end_mb,close_req,last_op_end,profile";

/// 기본 CSV 파일 이름 (`%LOCALAPPDATA%\Winder\verify` 아래).
pub const DEFAULT_CSV: &str = "ops-runs.csv";

/// 첫 폴더 표시 뒤 쉬는 시간 (첫 프레임 뒤 지연 단계: 클립보드 · 프로세스 참조 · 드롭 대상 등록).
const SETTLE_AFTER_READY: Duration = Duration::from_millis(1000);
/// 붙여넣기 전 쉬는 시간 (`paste`: 대상 폴더 보기가 자리 잡게).
const SETTLE_BEFORE_PASTE: Duration = Duration::from_millis(300);
/// `paste`: 쉬는 시간 뒤 붙여넣기 단추가 켜질 상태를 더 기다리는 한도.
const PASTE_READY_LIMIT: Duration = Duration::from_secs(5);
/// 끝난 뒤 더 지켜보는 시간 (늦은 UI 작업 · 조작 스레드 끝).
const LINGER: Duration = Duration::from_millis(500);
/// 클립보드 시나리오: 잘라내기 · 복사 각 횟수.
pub const CLIP_PRESSES: usize = 10;
/// 클립보드 누름 간격 (변경 알림이 사이에 오게).
const CLIP_GAP: Duration = Duration::from_millis(150);
/// 클립보드 시나리오: 마지막 누름 뒤 변경 알림 대기.
const CLIP_LINGER: Duration = Duration::from_millis(1000);
/// 동시 복사 수 (스크립트가 `op-1` ~ `op-8` 을 미리 만듦).
pub const CONCURRENT_OPS: usize = 8;
/// `closewait`: 조작이 시작되고 닫기 요청까지.
const CLOSE_AFTER: Duration = Duration::from_millis(300);
/// 셸 복사 엔진 경로: 이 안에 셸 참조가 생기지 않으면 동기 처리로 본다.
const REFS_GRACE: Duration = Duration::from_secs(5);
/// 드래그: 구간 위 이동 간격 · 구간마다 이동 수.
const DRAG_GAP: Duration = Duration::from_millis(40);
const DRAG_STEPS: usize = 5;
/// 드롭 대상 준비 재시도 간격.
const DRAG_RETRY: Duration = Duration::from_millis(200);
/// 조작 전 단계 (준비 · 이동 · 선택 · 버튼 활성 · 드롭 대상 · 조작 제출) 하나의 한도.
const STAGE_LIMIT: Duration = Duration::from_secs(120);
/// 메모리 읽기 간격 (측정 구간 최대값).
const MEMORY_POLL: Duration = Duration::from_millis(100);

/// 시나리오 전체 한도 (스크립트 1회 한도 180 · 1800 · 3600 초보다 짧게).
fn run_limit(scenario: OpsScenario) -> Duration {
    Duration::from_secs(match scenario {
        OpsScenario::Clipboard | OpsScenario::Drag => 150,
        OpsScenario::LongCopy | OpsScenario::CloseWait => 1700,
        OpsScenario::Concurrent => 3500,
    })
}

/// 보조 스레드가 준비한 값.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prep {
    /// 원본 폴더 항목 (열거 순서).
    pub items: Vec<ItemId>,
    /// 동시 복사 대상 (`<대상>\op-1` ~ `op-8`, `concurrent` 만).
    pub targets: Vec<Location>,
}

/// 시나리오가 쓰는 주 창 조작 · 조회 (실제 = [`OpsDriver`] + 응답 확인 · 메모리, 시험 = 가짜).
pub trait OpsUi {
    /// 첫 폴더 표시를 지남.
    fn ready(&self) -> bool;
    /// 주소 제출.
    fn open(&mut self, path: &str);
    /// 기본 보기 이동 호출 수.
    fn nav_calls(&self) -> u64;
    /// 이동 · 해석 중이 아님.
    fn nav_settled(&self) -> bool;
    /// 기본 보기 항목 수.
    fn items(&self) -> Option<i32>;
    /// 기본 보기 선택 수.
    fn selected(&self) -> Option<i32>;
    /// 기본 보기 항목 선택.
    fn select_items(&mut self, items: Vec<ItemId>);
    /// 명령 모음 버튼.
    fn press(&mut self, button: OpsButton);
    /// 붙여넣기 버튼 활성 상태.
    fn paste_enabled(&self) -> bool;
    /// 기본 보기 Ctrl+C · Ctrl+V.
    fn view_shortcut(&mut self, key: ViewShortcut) -> ShortcutPath;
    /// 복사 제출 (대상마다 1건).
    fn copy_to(&mut self, items: &[ItemId], targets: &[Location]);
    /// 창 닫기 요청 (Ctrl+W).
    fn close_window(&mut self);
    /// 진행 중 조작 요약.
    fn ops(&self) -> OpsCount;
    /// 조작 스레드 수.
    fn op_threads(&self) -> usize;
    /// 진행률 창이 보임.
    fn progress_visible(&self) -> bool;
    /// breadcrumb 드래그 준비 → 구간 이름.
    fn drag_prepare(&mut self, items: &[ItemId]) -> Result<Vec<String>, String>;
    /// 구간 위로 (들어옴 · 이동).
    fn drag_over(&mut self, segment: usize) -> Result<bool, String>;
    /// 구간에 놓기 (복사 효과면 `true`).
    fn drag_drop(&mut self, segment: usize) -> Result<bool, String>;
    /// UI 단일 작업 최대.
    fn ui_max(&self) -> Duration;
    /// UI 단일 작업 최대 0 으로.
    fn reset_ui_max(&mut self);
    /// 개인 작업 집합 (바이트).
    fn memory(&self) -> Option<u64>;
    /// 응답 확인 시작 (측정 구간 시작).
    fn start_probe(&mut self);
    /// 응답 확인 최장 무응답 (시작 못 했으면 `None`).
    fn probe_max(&self) -> Option<Duration>;
}

/// 측정 결과 (시각 = `Instant`, CSV 에서 epoch 로).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpsMetrics {
    /// `clip_set` 최대.
    pub clip_set: Option<Duration>,
    /// `clip_notify` 최대.
    pub clip_notify: Option<Duration>,
    /// 첫 조작 제출 (Winder 조작 = 첫 `SubmitTask(Op)`, 셸 경로 = Ctrl+V · 놓기 호출).
    pub op_submit: Option<Instant>,
    /// 마지막 조작 결과 (Winder = 마지막 `TaskFinished(Op)`, 셸 경로 = 셸 참조 0).
    pub op_done: Option<Instant>,
    /// 첫 조작 제출 → 진행률 창이 처음 보임.
    pub progress_shown: Option<Duration>,
    /// 조작 스레드 수 (측정 시작 · 최대 · 끝).
    pub threads_before: Option<usize>,
    /// 조작 스레드 수 최대.
    pub threads_max: Option<usize>,
    /// 조작 스레드 수 (끝난 뒤).
    pub threads_after: Option<usize>,
    /// UI 단일 작업 최대.
    pub ui_max: Option<Duration>,
    /// 최장 무응답.
    pub probe_max: Option<Duration>,
    /// 개인 작업 집합 (바이트: 시작 · 최대 · 끝).
    pub pws_start: Option<u64>,
    /// 개인 작업 집합 최대.
    pub pws_max: Option<u64>,
    /// 개인 작업 집합 끝.
    pub pws_end: Option<u64>,
    /// 닫기 요청 (`closewait`).
    pub close_req: Option<Instant>,
    /// 닫는 중 조작 0 · 셸 참조 0 이 된 시각 (`closewait`).
    pub last_op_end: Option<Instant>,
}

/// 진행 단계.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    /// 첫 폴더 표시 · 쉬는 시간 · 준비 기다림.
    Waiting,
    /// 원본 열기 (보낸 때의 이동 호출 수).
    OpenSrc(u64),
    /// 전체 선택 기다림.
    Select,
    /// 대상 열기 (보낸 때의 이동 호출 수).
    OpenDst(u64),
    /// 붙여넣기 버튼 활성 기다림 (`button`).
    WaitPaste,
    /// 붙여넣기 전 쉼 (`paste`).
    Settle(Instant),
    /// 드롭 대상 · 구간 기다림 (마지막 시도 시각).
    WaitDrop(Option<Instant>),
    /// 클립보드 누름 (다음 번호, 마지막 누름 시각).
    Clip(usize, Instant),
    /// 드래그 (계획 구간 순서, 다음 번호, 마지막 이동 시각, 놓을 구간).
    Drag(Vec<usize>, usize, Instant, usize),
    /// 조작 진행 · 끝 기다림.
    Running,
    /// 끝난 뒤 더 지켜봄.
    Linger(Instant),
    /// 끝.
    Done,
}

impl Stage {
    fn name(&self) -> &'static str {
        match self {
            Stage::Waiting => "waiting",
            Stage::OpenSrc(_) => "open-src",
            Stage::Select => "select",
            Stage::OpenDst(_) => "open-dst",
            Stage::WaitPaste => "wait-paste",
            Stage::Settle(_) => "settle",
            Stage::WaitDrop(_) => "wait-drop",
            Stage::Clip(..) => "clipboard",
            Stage::Drag(..) => "drag",
            Stage::Running => "running",
            Stage::Linger(_) => "linger",
            Stage::Done => "done",
        }
    }

    /// 조작 전 대기 단계 (단계 한도 적용).
    fn waits(&self) -> bool {
        matches!(
            self,
            Stage::Waiting
                | Stage::OpenSrc(_)
                | Stage::Select
                | Stage::OpenDst(_)
                | Stage::WaitPaste
                | Stage::WaitDrop(_)
        )
    }
}

/// 시나리오 1회 진행.
#[derive(Debug, Clone)]
pub struct OpsRun {
    scenario: OpsScenario,
    via: OpsVia,
    src: String,
    dst: String,
    prep: Option<Prep>,
    started: Option<Instant>,
    ready_at: Option<Instant>,
    stage: Stage,
    stage_since: Option<Instant>,
    metrics: OpsMetrics,
    measuring: bool,
    last_memory: Option<Instant>,
    submitted: BTreeSet<u64>,
    finished: BTreeSet<u64>,
    /// 셸 경로 조작 호출 (Ctrl+V · 놓기) 시작 · 끝.
    shell_action: Option<(Instant, Instant)>,
    refs_seen: bool,
    close_sent: bool,
    outcome: Option<Result<(), String>>,
}

impl OpsRun {
    /// 옵션으로 만든다.
    pub fn new(args: &OpsArgs) -> Self {
        let trim = |path: &str| path.trim_end_matches(['\\', '/']).to_owned();
        Self {
            scenario: args.scenario,
            via: args.via,
            src: trim(&args.src),
            dst: args.dst.as_deref().map(trim).unwrap_or_default(),
            prep: None,
            started: None,
            ready_at: None,
            stage: Stage::Waiting,
            stage_since: None,
            metrics: OpsMetrics::default(),
            measuring: false,
            last_memory: None,
            submitted: BTreeSet::new(),
            finished: BTreeSet::new(),
            shell_action: None,
            refs_seen: false,
            close_sent: false,
            outcome: None,
        }
    }

    /// 보조 스레드 준비 결과.
    pub fn prepared(&mut self, prep: Result<Prep, String>) {
        match prep {
            Ok(prep) if prep.items.is_empty() => self.fail("source folder has no items".to_owned()),
            Ok(prep)
                if self.scenario == OpsScenario::Concurrent
                    && prep.targets.len() != CONCURRENT_OPS =>
            {
                self.fail(format!("expected {CONCURRENT_OPS} targets"));
            }
            Ok(prep) => self.prep = Some(prep),
            Err(error) => self.fail(error),
        }
    }

    /// 결과 (끝나기 전 = `None`, 실패 = 사유).
    pub fn outcome(&self) -> Option<&Result<(), String>> {
        self.outcome.as_ref()
    }

    /// 지금까지의 측정 값.
    pub fn metrics(&self) -> &OpsMetrics {
        &self.metrics
    }

    /// 닫기 요청을 보냈는지 (`closewait`).
    pub fn close_sent(&self) -> bool {
        self.close_sent
    }

    /// 측정 지점.
    pub fn point(&mut self, point: OpsPoint, at: Instant) {
        if !self.measuring {
            return;
        }
        let max = |slot: &mut Option<Duration>, value: Duration| {
            *slot = Some(slot.map_or(value, |old| old.max(value)));
        };
        match point {
            OpsPoint::OpSubmitted(n) => {
                self.submitted.insert(n);
                self.metrics.op_submit.get_or_insert(at);
            }
            OpsPoint::OpFinished(n) if self.submitted.contains(&n) => {
                self.finished.insert(n);
                self.metrics.op_done = Some(at);
            }
            OpsPoint::OpFinished(_) => {}
            OpsPoint::CloseRequested => {
                self.metrics.close_req.get_or_insert(at);
            }
            OpsPoint::Span(OpsSpan::ClipSet, took) => max(&mut self.metrics.clip_set, took),
            OpsPoint::Span(OpsSpan::ClipNotify, took) => max(&mut self.metrics.clip_notify, took),
        }
    }

    fn fail(&mut self, reason: String) {
        if self.outcome.is_none() {
            self.outcome = Some(Err(format!("{} ({})", reason, self.stage.name())));
        }
        self.stage = Stage::Done;
    }

    fn set_stage(&mut self, stage: Stage, now: Instant) {
        self.stage = stage;
        self.stage_since = Some(now);
    }

    /// 셸 복사 엔진 경로인지 (Ctrl+V · 드롭: 셸 참조로 끝 판정).
    fn shell_path(&self) -> bool {
        match self.scenario {
            OpsScenario::Drag => true,
            OpsScenario::LongCopy | OpsScenario::CloseWait => self.via == OpsVia::Paste,
            OpsScenario::Clipboard | OpsScenario::Concurrent => false,
        }
    }

    /// 관찰 1회.
    pub fn step(&mut self, now: Instant, ui: &mut dyn OpsUi) {
        if self.outcome.is_some() {
            return;
        }
        let started = *self.started.get_or_insert(now);
        let since = *self.stage_since.get_or_insert(now);
        if now.saturating_duration_since(started) > run_limit(self.scenario) {
            self.fail(format!(
                "not finished within {} s",
                run_limit(self.scenario).as_secs()
            ));
            return;
        }
        if self.stage.waits() && now.saturating_duration_since(since) > STAGE_LIMIT {
            self.fail(format!("stage not done within {} s", STAGE_LIMIT.as_secs()));
            return;
        }
        if self.measuring {
            self.sample(now, ui);
        }
        // 한 관찰에서 여러 단계를 지날 수 있다.
        for _ in 0..4 {
            let before = self.stage.name();
            self.advance(now, ui);
            if self.outcome.is_some() || self.stage.name() == before {
                break;
            }
        }
    }

    /// 측정 구간 표본: 조작 스레드 최대 · 메모리 최대 · 진행률 창.
    fn sample(&mut self, now: Instant, ui: &mut dyn OpsUi) {
        let threads = ui.op_threads();
        self.metrics.threads_max = Some(self.metrics.threads_max.unwrap_or(0).max(threads));
        if self
            .last_memory
            .is_none_or(|last| now >= last + MEMORY_POLL)
        {
            self.last_memory = Some(now);
            if let Some(bytes) = ui.memory() {
                self.metrics.pws_max = Some(self.metrics.pws_max.unwrap_or(0).max(bytes));
            }
        }
        if let Some(submit) = self.metrics.op_submit
            && self.metrics.progress_shown.is_none()
            && ui.progress_visible()
        {
            self.metrics.progress_shown = Some(now.saturating_duration_since(submit));
        }
    }

    /// 측정 구간 시작.
    fn start_measure(&mut self, now: Instant, ui: &mut dyn OpsUi) {
        ui.reset_ui_max();
        ui.start_probe();
        let threads = ui.op_threads();
        self.metrics.threads_before = Some(threads);
        self.metrics.threads_max = Some(threads);
        let memory = ui.memory();
        self.metrics.pws_start = memory;
        self.metrics.pws_max = memory;
        self.last_memory = Some(now);
        self.measuring = true;
    }

    fn advance(&mut self, now: Instant, ui: &mut dyn OpsUi) {
        match self.stage.clone() {
            Stage::Waiting => {
                if ui.ready() {
                    self.ready_at.get_or_insert(now);
                }
                let settled = self
                    .ready_at
                    .is_some_and(|at| now >= at + SETTLE_AFTER_READY);
                if !settled || self.prep.is_none() {
                    return;
                }
                match self.scenario {
                    OpsScenario::Concurrent => {
                        self.start_measure(now, ui);
                        let prep = self.prep.clone().unwrap_or_default();
                        ui.copy_to(&prep.items, &prep.targets);
                        self.set_stage(Stage::Running, now);
                    }
                    OpsScenario::Drag => {
                        let calls = ui.nav_calls();
                        ui.open(&format!("{}\\d1\\d2\\d3", self.dst));
                        self.set_stage(Stage::OpenDst(calls), now);
                    }
                    OpsScenario::Clipboard | OpsScenario::LongCopy | OpsScenario::CloseWait => {
                        let calls = ui.nav_calls();
                        ui.open(&self.src);
                        self.set_stage(Stage::OpenSrc(calls), now);
                    }
                }
            }
            Stage::OpenSrc(calls) => {
                let expected = self.expected();
                if ui.nav_calls() > calls
                    && ui.nav_settled()
                    && ui.items().is_some_and(|n| n >= expected)
                {
                    let items = self
                        .prep
                        .as_ref()
                        .map(|p| p.items.clone())
                        .unwrap_or_default();
                    ui.select_items(items);
                    self.set_stage(Stage::Select, now);
                }
            }
            Stage::Select => {
                if ui.selected().is_none_or(|n| n < self.expected()) {
                    return;
                }
                match self.scenario {
                    OpsScenario::Clipboard => {
                        self.start_measure(now, ui);
                        self.set_stage(Stage::Clip(0, now), now);
                    }
                    _ => {
                        match self.via {
                            OpsVia::Button => ui.press(OpsButton::Copy),
                            OpsVia::Paste => {
                                if ui.view_shortcut(ViewShortcut::Copy) == ShortcutPath::NoView {
                                    self.fail("no default view for Ctrl+C".to_owned());
                                    return;
                                }
                            }
                        }
                        let calls = ui.nav_calls();
                        let dst = self.dst.clone();
                        ui.open(&dst);
                        self.set_stage(Stage::OpenDst(calls), now);
                    }
                }
            }
            Stage::OpenDst(calls) => {
                if ui.nav_calls() <= calls || !ui.nav_settled() {
                    return;
                }
                let next = match (self.scenario, self.via) {
                    (OpsScenario::Drag, _) => Stage::WaitDrop(None),
                    (_, OpsVia::Button) => Stage::WaitPaste,
                    (_, OpsVia::Paste) => Stage::Settle(now + SETTLE_BEFORE_PASTE),
                };
                self.set_stage(next, now);
            }
            Stage::WaitPaste => {
                if ui.paste_enabled() {
                    self.start_measure(now, ui);
                    ui.press(OpsButton::Paste);
                    self.set_stage(Stage::Running, now);
                }
            }
            Stage::Settle(until) => {
                // 붙여넣기 단추가 켜질 상태 (클립보드 알림 · 대상 폴더 능력 도착) 를 기다린다: 아니면 Ctrl+V 는
                // Winder 붙여넣기가 아니라 기본 보기 가속키로 간다 (D-1 판정). 늦어지면 그대로 보냄.
                if now < until || (!ui.paste_enabled() && now < until + PASTE_READY_LIMIT) {
                    return;
                }
                self.start_measure(now, ui);
                let begun = Instant::now();
                let path = ui.view_shortcut(ViewShortcut::Paste);
                if path == ShortcutPath::NoView {
                    self.fail("no default view for Ctrl+V".to_owned());
                    return;
                }
                self.shell_action = Some((begun, Instant::now()));
                self.metrics.op_submit = Some(begun);
                self.set_stage(Stage::Running, now);
            }
            Stage::WaitDrop(tried) => {
                if tried.is_some_and(|at| now < at + DRAG_RETRY) {
                    return;
                }
                let items = self
                    .prep
                    .as_ref()
                    .map(|p| p.items.clone())
                    .unwrap_or_default();
                let Ok(names) = ui.drag_prepare(&items) else {
                    self.stage = Stage::WaitDrop(Some(now));
                    return;
                };
                let Some(plan) = drag_plan(&names) else {
                    self.stage = Stage::WaitDrop(Some(now));
                    return;
                };
                self.start_measure(now, ui);
                let drop_on = plan.drop_on;
                self.set_stage(Stage::Drag(plan.hover, 0, now, drop_on), now);
                // 첫 구간 위로 (들어옴) 는 바로.
                self.advance_drag(now, ui, true);
            }
            Stage::Clip(next, last) => {
                if next > 0 && now < last + CLIP_GAP {
                    return;
                }
                if next >= 2 * CLIP_PRESSES {
                    self.set_stage(Stage::Linger(now + CLIP_LINGER), now);
                    return;
                }
                // 잘라내기 먼저, 복사 나중 (끝난 뒤 클립보드 = 복사 상태: 실수로 붙여넣어도 원본이 옮겨지지 않음).
                let button = if next < CLIP_PRESSES {
                    OpsButton::Cut
                } else {
                    OpsButton::Copy
                };
                ui.press(button);
                self.stage = Stage::Clip(next + 1, now);
            }
            Stage::Drag(..) => self.advance_drag(now, ui, false),
            Stage::Running => self.running(now, ui),
            Stage::Linger(until) => {
                if now >= until {
                    self.finish(ui);
                }
            }
            Stage::Done => {}
        }
    }

    fn advance_drag(&mut self, now: Instant, ui: &mut dyn OpsUi, first: bool) {
        let Stage::Drag(hover, next, last, drop_on) = self.stage.clone() else {
            return;
        };
        if !first && now < last + DRAG_GAP {
            return;
        }
        if let Some(&segment) = hover.get(next) {
            match ui.drag_over(segment) {
                Ok(_) => self.stage = Stage::Drag(hover, next + 1, now, drop_on),
                Err(error) => self.fail(format!("drag over failed: {error}")),
            }
            return;
        }
        let begun = Instant::now();
        match ui.drag_drop(drop_on) {
            Ok(true) => {
                self.shell_action = Some((begun, Instant::now()));
                self.metrics.op_submit = Some(begun);
                self.set_stage(Stage::Running, now);
            }
            Ok(false) => self.fail("drop did not copy".to_owned()),
            Err(error) => self.fail(format!("drop failed: {error}")),
        }
    }

    /// 조작 진행 중: `closewait` 닫기 요청, 끝 판정.
    fn running(&mut self, now: Instant, ui: &mut dyn OpsUi) {
        let ops = ui.ops();
        if ops.shell_refs > 0 {
            self.refs_seen = true;
        }
        let op_start = self.metrics.op_submit;
        let since = self.stage_since.unwrap_or(now);
        if self.scenario == OpsScenario::CloseWait && !self.close_sent {
            let active = !ops.idle();
            if active && op_start.is_some_and(|at| now >= at + CLOSE_AFTER) {
                ui.close_window();
                self.close_sent = true;
                return;
            }
        }
        if !self.shell_path() && self.submitted.is_empty() {
            if now.saturating_duration_since(since) > STAGE_LIMIT {
                self.fail("operation was not submitted".to_owned());
            }
            return;
        }
        // Ctrl+V · 드롭이 Winder 조작을 제출했으면 (D-1 · D-2 수정 뒤) Winder 조작 끝 판정, 아니면 셸 복사 엔진.
        let shell_engine = self.shell_path() && self.submitted.is_empty();
        let done = if shell_engine {
            let (begun, returned) = self.shell_action.unwrap_or((since, since));
            if self.refs_seen {
                ops.idle()
            } else if ops.idle() && now >= begun + REFS_GRACE {
                // 셸 참조가 생기지 않음 = 놓기 · 붙여넣기 호출 안에서 끝난 것으로 본다.
                self.metrics.op_done = Some(returned);
                true
            } else {
                false
            }
        } else {
            let expected = match self.scenario {
                OpsScenario::Concurrent => CONCURRENT_OPS,
                _ => 1,
            };
            // 셸 경로 (Ctrl+V · 드롭) 의 Winder 조작은 셸 참조도 0 이 될 때까지 (셸 드롭 처리 뒤처리).
            self.submitted.len() >= expected
                && self.finished.len() == self.submitted.len()
                && ops.winder == 0
                && (!self.shell_path() || ops.shell_refs == 0)
        };
        if self.scenario == OpsScenario::CloseWait {
            if done && !self.close_sent {
                self.fail("operation ended before Ctrl+W".to_owned());
                return;
            }
            // 닫는 중 조작 0 · 셸 참조 0 = 마지막 작업 끝 (BR-O-37), 이 시각을 남기고 바로 기록.
            if ops.closing && ops.idle() && (done || self.refs_seen) {
                if shell_engine && self.refs_seen {
                    self.metrics.op_done = Some(now);
                }
                self.metrics.last_op_end = Some(now);
                self.finish(ui);
            }
            return;
        }
        if done {
            if shell_engine && self.refs_seen {
                self.metrics.op_done = Some(now);
            }
            self.set_stage(Stage::Linger(now + LINGER), now);
        }
    }

    fn expected(&self) -> i32 {
        self.prep
            .as_ref()
            .map_or(0, |p| i32::try_from(p.items.len()).unwrap_or(i32::MAX))
    }

    fn finish(&mut self, ui: &mut dyn OpsUi) {
        self.metrics.ui_max = Some(ui.ui_max());
        self.metrics.probe_max = ui.probe_max();
        self.metrics.pws_end = ui.memory();
        if let Some(end) = self.metrics.pws_end {
            self.metrics.pws_max = Some(self.metrics.pws_max.unwrap_or(0).max(end));
        }
        self.metrics.threads_after = Some(ui.op_threads());
        self.stage = Stage::Done;
        self.outcome = Some(Ok(()));
    }
}

/// 드래그 계획: 이동할 구간 순서 · 놓을 구간.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragPlan {
    /// 구간 위 이동 순서 (구간 번호, 같은 구간 반복 = 머무름).
    pub hover: Vec<usize>,
    /// 놓을 구간 (d1).
    pub drop_on: usize,
}

/// 보이는 구간 이름에서 끝쪽 `d1` · `d2` · `d3` (이 순서) 을 찾아 d3 → d2 → d1 → d2 → d1 계획. 없으면 `None`.
pub fn drag_plan(names: &[String]) -> Option<DragPlan> {
    let find = |name: &str| names.iter().rposition(|n| n.eq_ignore_ascii_case(name));
    let (d1, d2, d3) = (find("d1")?, find("d2")?, find("d3")?);
    if !(d1 < d2 && d2 < d3) {
        return None;
    }
    let hover = [d3, d2, d1, d2, d1]
        .into_iter()
        .flat_map(|segment| std::iter::repeat_n(segment, DRAG_STEPS))
        .collect();
    Some(DragPlan { hover, drop_on: d1 })
}

/// `Instant` → Unix epoch ms (기준 짝 `base` = 같은 순간의 `Instant` · epoch ms).
pub fn epoch_ms(base: (Instant, u64), at: Instant) -> u64 {
    let (base_at, base_ms) = base;
    if at >= base_at {
        base_ms.saturating_add(u64::try_from((at - base_at).as_millis()).unwrap_or(u64::MAX))
    } else {
        base_ms.saturating_sub(u64::try_from((base_at - at).as_millis()).unwrap_or(u64::MAX))
    }
}

/// 측정 1회 → CSV 1줄 ([`CSV_HEADER`] 순서, 없는 값 = 빈 칸).
pub fn csv_row(scenario: OpsScenario, metrics: &OpsMetrics, base: (Instant, u64)) -> String {
    let epoch =
        |at: Option<Instant>| at.map_or_else(String::new, |at| epoch_ms(base, at).to_string());
    let count = |n: Option<usize>| n.map_or_else(String::new, |n| n.to_string());
    [
        scenario.name().to_owned(),
        ms(metrics.clip_set),
        ms(metrics.clip_notify),
        epoch(metrics.op_submit),
        epoch(metrics.op_done),
        ms(metrics.progress_shown),
        count(metrics.threads_before),
        count(metrics.threads_max),
        count(metrics.threads_after),
        ms(metrics.ui_max),
        ms(metrics.probe_max),
        mb(metrics.pws_start),
        mb(metrics.pws_max),
        mb(metrics.pws_end),
        epoch(metrics.close_req),
        epoch(metrics.last_op_end),
        profile().to_owned(),
    ]
    .join(",")
}

// ---------- 관찰자 ----------

type PrepSlot = Arc<Mutex<Option<Result<Prep, String>>>>;

/// 조작 측정 관찰자 (UI 스레드).
pub struct OpsMeasureObserver {
    args: OpsArgs,
    run: OpsRun,
    base: (Instant, u64),
    prep: PrepSlot,
    prep_started: bool,
    probe: Option<ResponsivenessProbe>,
    finished: bool,
    writer: Option<JoinHandle<()>>,
}

impl OpsMeasureObserver {
    /// 옵션으로 만든다.
    pub fn new(args: OpsArgs) -> Self {
        Self {
            run: OpsRun::new(&args),
            args,
            base: (Instant::now(), system::now_ms()),
            prep: Arc::new(Mutex::new(None)),
            prep_started: false,
            probe: None,
            finished: false,
            writer: None,
        }
    }

    fn start_prep(&mut self) {
        self.prep_started = true;
        let slot = Arc::clone(&self.prep);
        let args = self.args.clone();
        let spawned = std::thread::Builder::new()
            .name("winder-measure-ops-prep".to_owned())
            .spawn(move || {
                let result = prepare(&args);
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(result);
                }
            });
        if let Err(error) = spawned
            && let Ok(mut slot) = self.prep.lock()
        {
            *slot = Some(Err(format!("prep thread: {error}")));
        }
    }

    fn conclude(&mut self, ui: &OpsDriver<'_>) {
        self.finished = true;
        ui.stop();
        let probe = self.probe.take();
        let handle = ui.handle();
        let scenario = self.args.scenario;
        match self.run.outcome().cloned() {
            Some(Ok(())) => {
                let row = csv_row(scenario, self.run.metrics(), self.base);
                // `closewait` 는 이미 닫는 중 (작업이 끝나 곧 스스로 종료), 그 밖은 기록 뒤 닫는다.
                let close = !self.run.close_sent();
                let out = self.args.out.clone();
                self.writer = spawn_writer(scenario, out, row, probe, close.then_some(handle));
            }
            Some(Err(reason)) => {
                log_warn!(
                    "조작 측정 ({}) 을 끝내지 못해 기록 없이 닫습니다: {reason}",
                    scenario.name()
                );
                drop_off_thread(probe);
                if !self.run.close_sent() {
                    handle.close();
                }
            }
            None => {}
        }
    }
}

impl OpsObserver for OpsMeasureObserver {
    fn point(&mut self, point: OpsPoint, at: Instant) {
        self.run.point(point, at);
    }

    fn tick(&mut self, ui: &OpsDriver<'_>) {
        if self.finished {
            return;
        }
        if !self.prep_started {
            log_info!(
                "조작 측정 시작: {} (via {}, src {}, dst {})",
                self.args.scenario.name(),
                self.args.via.name(),
                self.args.src,
                self.args.dst.as_deref().unwrap_or("-")
            );
            self.start_prep();
        }
        if let Ok(mut slot) = self.prep.try_lock()
            && let Some(result) = slot.take()
        {
            self.run.prepared(result);
        }
        let mut adapter = DriverUi {
            ui,
            probe: &mut self.probe,
        };
        self.run.step(Instant::now(), &mut adapter);
        if self.run.outcome().is_some() {
            self.conclude(ui);
        }
    }

    fn teardown(&mut self) {
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        } else if !self.finished {
            log_warn!(
                "조작 측정 ({}) 이 끝나기 전에 창이 닫혀 기록하지 않습니다",
                self.args.scenario.name()
            );
            drop_off_thread(self.probe.take());
        }
    }
}

/// 응답 확인 스레드는 UI 스레드 밖에서 멈춘다 (멈추는 동안 UI 스레드에 보낸 확인이 기다리지 않게).
fn drop_off_thread(probe: Option<ResponsivenessProbe>) {
    if let Some(probe) = probe {
        let _ = std::thread::Builder::new()
            .name("winder-measure-ops-probe".to_owned())
            .spawn(move || drop(probe));
    }
}

/// CSV 쓰기 (UI 스레드 밖) → 닫기 (`close` 가 있으면).
fn spawn_writer(
    scenario: OpsScenario,
    out: Option<PathBuf>,
    row: String,
    probe: Option<ResponsivenessProbe>,
    close: Option<UiHandle>,
) -> Option<JoinHandle<()>> {
    let spawned = std::thread::Builder::new()
        .name("winder-measure-ops-write".to_owned())
        .spawn(move || {
            drop(probe);
            let written = out
                .map_or_else(default_path, Ok)
                .and_then(|path| append_row(&path, CSV_HEADER, &row).map(|()| path));
            match written {
                Ok(path) => log_info!(
                    "조작 측정 기록 ({}): {} ({row})",
                    scenario.name(),
                    path.display()
                ),
                Err(error) => log_warn!("조작 측정을 쓰지 못했습니다: {error}"),
            }
            if let Some(ui) = close {
                ui.close();
            }
        });
    match spawned {
        Ok(handle) => Some(handle),
        Err(error) => {
            log_warn!("조작 측정 기록 스레드를 만들지 못했습니다: {error}");
            None
        }
    }
}

fn default_path() -> std::io::Result<PathBuf> {
    super::csv_path(None).map(|startup| startup.with_file_name(DEFAULT_CSV))
}

/// 준비 (보조 스레드, STA): 원본 항목 열거, `concurrent` 대상 해석.
fn prepare(args: &OpsArgs) -> Result<Prep, String> {
    let _com = ComApartment::sta().map_err(|e| format!("COM: {}", e.summary()))?;
    let cancel = CancelToken::new();
    let resolve = |path: &str| -> Result<Location, String> {
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        shell_tasks::resolve_path(path, None, &ctx)
            .and_then(shell_tasks::ResolvedPath::into_folder)
            .map_err(|e| format!("resolve {path}: {}", e.summary()))
    };
    let source = resolve(&args.src)?;
    let collected = std::cell::RefCell::new(Vec::<Item>::new());
    let emit = |outcome: TaskOutcome| {
        if let TaskOutcome::Items(items, _) = outcome {
            collected.borrow_mut().extend(items);
        }
    };
    let ctx = TaskContext::new(&cancel, &emit);
    let last = shell_tasks::enumerate(
        &source,
        EnumOptions::default(),
        BatchPolicy::default(),
        &ctx,
    )
    .map_err(|e| format!("enumerate {}: {}", args.src, e.summary()))?;
    let mut items = collected.into_inner();
    if let TaskOutcome::Items(rest, _) = last {
        items.extend(rest);
    }
    let targets = if args.scenario == OpsScenario::Concurrent {
        let dst = args.dst.as_deref().unwrap_or_default();
        let dst = dst.trim_end_matches(['\\', '/']);
        (1..=CONCURRENT_OPS)
            .map(|i| resolve(&format!("{dst}\\op-{i}")))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    Ok(Prep {
        items: items.into_iter().map(|item| item.id).collect(),
        targets,
    })
}

/// 실제 주 창 ([`OpsDriver`]) + 응답 확인 · 메모리.
struct DriverUi<'a, 'b> {
    ui: &'a OpsDriver<'b>,
    probe: &'a mut Option<ResponsivenessProbe>,
}

impl OpsUi for DriverUi<'_, '_> {
    fn ready(&self) -> bool {
        self.ui.ready()
    }

    fn open(&mut self, path: &str) {
        self.ui.open(path);
    }

    fn nav_calls(&self) -> u64 {
        self.ui.nav_calls()
    }

    fn nav_settled(&self) -> bool {
        self.ui.nav_settled()
    }

    fn items(&self) -> Option<i32> {
        self.ui.items()
    }

    fn selected(&self) -> Option<i32> {
        self.ui.selected()
    }

    fn select_items(&mut self, items: Vec<ItemId>) {
        self.ui.select_items(items);
    }

    fn press(&mut self, button: OpsButton) {
        self.ui.press(button);
    }

    fn paste_enabled(&self) -> bool {
        self.ui.paste_enabled()
    }

    fn view_shortcut(&mut self, key: ViewShortcut) -> ShortcutPath {
        let path = self.ui.view_shortcut(key);
        if path == ShortcutPath::ViewCommand {
            log_info!("조작 측정: 기본 보기가 가속키를 받지 않아 보기 명령으로 보냄 ({key:?})");
        }
        path
    }

    fn copy_to(&mut self, items: &[ItemId], targets: &[Location]) {
        self.ui.copy_to(items, targets);
    }

    fn close_window(&mut self) {
        self.ui.close_window();
    }

    fn ops(&self) -> OpsCount {
        self.ui.ops()
    }

    fn op_threads(&self) -> usize {
        self.ui.op_threads()
    }

    fn progress_visible(&self) -> bool {
        self.ui.progress_visible()
    }

    fn drag_prepare(&mut self, items: &[ItemId]) -> Result<Vec<String>, String> {
        self.ui.drag_prepare(items)
    }

    fn drag_over(&mut self, segment: usize) -> Result<bool, String> {
        self.ui.drag_over(segment)
    }

    fn drag_drop(&mut self, segment: usize) -> Result<bool, String> {
        self.ui.drag_drop(segment)
    }

    fn ui_max(&self) -> Duration {
        self.ui.ui_max()
    }

    fn reset_ui_max(&mut self) {
        self.ui.reset_ui_max();
    }

    fn memory(&self) -> Option<u64> {
        metrics::memory_usage().ok().map(|m| m.private_working_set)
    }

    fn start_probe(&mut self) {
        if let Some(probe) = self.probe.as_ref() {
            probe.reset();
            return;
        }
        match ResponsivenessProbe::start(self.ui.hwnd()) {
            Ok(probe) => *self.probe = Some(probe),
            Err(error) => log_warn!("조작 측정 응답 확인을 시작하지 못했습니다: {error}"),
        }
    }

    fn probe_max(&self) -> Option<Duration> {
        self.probe.as_ref().map(|p| p.read().longest_stall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 가짜 주 창: 조작 결과는 시험이 지점으로 넣는다.
    #[derive(Default)]
    struct Fake {
        ready: bool,
        nav_calls: u64,
        settled: bool,
        items: Option<i32>,
        selected: Option<i32>,
        paste_enabled: bool,
        ops: OpsCount,
        threads: usize,
        progress: bool,
        segments: Vec<String>,
        log: Vec<String>,
        ui_max: Duration,
    }

    impl OpsUi for Fake {
        fn ready(&self) -> bool {
            self.ready
        }
        fn open(&mut self, path: &str) {
            self.nav_calls += 1;
            self.log.push(format!("open {path}"));
        }
        fn nav_calls(&self) -> u64 {
            self.nav_calls
        }
        fn nav_settled(&self) -> bool {
            self.settled
        }
        fn items(&self) -> Option<i32> {
            self.items
        }
        fn selected(&self) -> Option<i32> {
            self.selected
        }
        fn select_items(&mut self, items: Vec<ItemId>) {
            self.log.push(format!("select {}", items.len()));
        }
        fn press(&mut self, button: OpsButton) {
            self.log.push(format!("press {button:?}"));
        }
        fn paste_enabled(&self) -> bool {
            self.paste_enabled
        }
        fn view_shortcut(&mut self, key: ViewShortcut) -> ShortcutPath {
            self.log.push(format!("key {key:?}"));
            ShortcutPath::Accelerator
        }
        fn copy_to(&mut self, items: &[ItemId], targets: &[Location]) {
            self.log
                .push(format!("copy {} -> {}", items.len(), targets.len()));
        }
        fn close_window(&mut self) {
            self.log.push("close".to_owned());
        }
        fn ops(&self) -> OpsCount {
            self.ops
        }
        fn op_threads(&self) -> usize {
            self.threads
        }
        fn progress_visible(&self) -> bool {
            self.progress
        }
        fn drag_prepare(&mut self, _items: &[ItemId]) -> Result<Vec<String>, String> {
            if self.segments.is_empty() {
                Err("none".to_owned())
            } else {
                Ok(self.segments.clone())
            }
        }
        fn drag_over(&mut self, segment: usize) -> Result<bool, String> {
            self.log.push(format!("over {segment}"));
            Ok(true)
        }
        fn drag_drop(&mut self, segment: usize) -> Result<bool, String> {
            self.log.push(format!("drop {segment}"));
            Ok(true)
        }
        fn ui_max(&self) -> Duration {
            self.ui_max
        }
        fn reset_ui_max(&mut self) {
            self.ui_max = Duration::ZERO;
        }
        fn memory(&self) -> Option<u64> {
            Some(64 * 1024 * 1024)
        }
        fn start_probe(&mut self) {}
        fn probe_max(&self) -> Option<Duration> {
            Some(Duration::ZERO)
        }
    }

    fn args(scenario: OpsScenario, via: OpsVia) -> OpsArgs {
        OpsArgs {
            scenario,
            src: r"C:\m\src\".to_owned(),
            dst: Some(r"C:\m\out".to_owned()),
            via,
            out: None,
        }
    }

    fn prep(items: usize, targets: usize) -> Prep {
        Prep {
            items: (0..items).map(|i| ItemId::new(vec![i as u8])).collect(),
            targets: (0..targets).map(|_| Location::ThisPc).collect(),
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// `t0` 부터 `step` 간격으로 `n` 번 관찰.
    fn run_for(run: &mut OpsRun, fake: &mut Fake, now: &mut Instant, n: usize, step: Duration) {
        for _ in 0..n {
            *now += step;
            run.step(*now, fake);
        }
    }

    #[test]
    fn concurrent_submits_eight_copies_and_waits_for_every_result() {
        let mut run = OpsRun::new(&args(OpsScenario::Concurrent, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            ..Fake::default()
        };
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 3, ms(500));
        assert!(fake.log.is_empty(), "준비 전에는 조작 없음");
        run.prepared(Ok(prep(3, CONCURRENT_OPS)));
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        assert_eq!(fake.log, vec!["copy 3 -> 8"]);
        let submit = now;
        for n in 1..=8 {
            run.point(OpsPoint::OpSubmitted(n), submit);
        }
        fake.ops.winder = 8;
        fake.threads = 8;
        run_for(&mut run, &mut fake, &mut now, 2, ms(10));
        for n in 1..=7 {
            run.point(OpsPoint::OpFinished(n), now);
        }
        fake.ops.winder = 1;
        run_for(&mut run, &mut fake, &mut now, 2, ms(10));
        assert!(run.outcome().is_none(), "8건 중 7건만 끝남");
        let last = now;
        run.point(OpsPoint::OpFinished(8), last);
        fake.ops.winder = 0;
        fake.threads = 0;
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        assert!(run.outcome().is_none(), "끝난 뒤 500ms 더 지켜봄");
        run_for(&mut run, &mut fake, &mut now, 6, ms(100));
        assert_eq!(run.outcome(), Some(&Ok(())));
        let m = run.metrics();
        assert_eq!(m.op_submit, Some(submit));
        assert_eq!(m.op_done, Some(last));
        assert_eq!(
            (m.threads_before, m.threads_max, m.threads_after),
            (Some(0), Some(8), Some(0))
        );
    }

    #[test]
    fn clipboard_cuts_then_copies_through_the_command_bar() {
        let mut run = OpsRun::new(&args(OpsScenario::Clipboard, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            settled: true,
            items: Some(5),
            selected: Some(5),
            ..Fake::default()
        };
        run.prepared(Ok(prep(5, 0)));
        let mut now = Instant::now();
        // 측정 구간 (선택 뒤) 전의 지점은 버린다.
        run.point(OpsPoint::Span(OpsSpan::ClipSet, ms(40)), now);
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 2, ms(600));
        assert_eq!(fake.log[..2], [r"open C:\m\src", "select 5"]);
        run.point(OpsPoint::Span(OpsSpan::ClipSet, ms(12)), now);
        run_for(&mut run, &mut fake, &mut now, 200, ms(20));
        run.point(OpsPoint::Span(OpsSpan::ClipSet, ms(30)), now);
        run.point(OpsPoint::Span(OpsSpan::ClipNotify, ms(2)), now);
        run_for(&mut run, &mut fake, &mut now, 100, ms(20));
        assert_eq!(run.outcome(), Some(&Ok(())));
        let presses: Vec<&String> = fake.log.iter().filter(|l| l.starts_with("press")).collect();
        assert_eq!(presses.len(), 2 * CLIP_PRESSES);
        assert!(presses[..CLIP_PRESSES].iter().all(|p| *p == "press Cut"));
        assert!(presses[CLIP_PRESSES..].iter().all(|p| *p == "press Copy"));
        assert_eq!(run.metrics().clip_set, Some(ms(30)));
        assert_eq!(run.metrics().clip_notify, Some(ms(2)));
        assert_eq!(run.metrics().op_submit, None);
    }

    #[test]
    fn closewait_paste_closes_during_the_copy_and_records_the_last_end() {
        let mut run = OpsRun::new(&args(OpsScenario::CloseWait, OpsVia::Paste));
        let mut fake = Fake {
            ready: true,
            settled: true,
            items: Some(1),
            selected: Some(1),
            paste_enabled: true,
            ..Fake::default()
        };
        run.prepared(Ok(prep(1, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 10, ms(200));
        assert_eq!(
            fake.log,
            vec![
                r"open C:\m\src",
                "select 1",
                "key Copy",
                r"open C:\m\out",
                "key Paste"
            ]
        );
        // 셸 복사 엔진이 참조를 잡음 → 300ms 뒤 닫기 요청.
        fake.ops.shell_refs = 1;
        run_for(&mut run, &mut fake, &mut now, 3, ms(200));
        assert_eq!(fake.log.last().map(String::as_str), Some("close"));
        assert!(run.close_sent());
        run.point(OpsPoint::CloseRequested, now);
        fake.ops.closing = true;
        run_for(&mut run, &mut fake, &mut now, 3, ms(200));
        assert!(run.outcome().is_none());
        fake.ops.shell_refs = 0;
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        assert_eq!(run.outcome(), Some(&Ok(())));
        let m = run.metrics();
        assert_eq!(m.last_op_end, Some(now));
        assert_eq!(m.op_done, Some(now));
        assert!(m.close_req.is_some_and(|c| c < now));
        assert!(m.op_submit.is_some());
    }

    #[test]
    fn closewait_fails_when_the_copy_ends_before_ctrl_w() {
        let mut run = OpsRun::new(&args(OpsScenario::CloseWait, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            settled: true,
            items: Some(1),
            selected: Some(1),
            paste_enabled: true,
            ..Fake::default()
        };
        run.prepared(Ok(prep(1, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 10, ms(200));
        assert!(fake.log.iter().any(|l| l == "press Paste"));
        run.point(OpsPoint::OpSubmitted(1), now);
        run.point(OpsPoint::OpFinished(1), now);
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        assert!(matches!(run.outcome(), Some(Err(_))));
    }

    #[test]
    fn drag_hovers_the_local_segments_then_drops_on_d1() {
        let mut run = OpsRun::new(&args(OpsScenario::Drag, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            settled: true,
            ..Fake::default()
        };
        run.prepared(Ok(prep(10, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 3, ms(500));
        assert_eq!(fake.log, vec![r"open C:\m\out\d1\d2\d3"]);
        // 드롭 대상이 아직 없음 → 다시 시도.
        run_for(&mut run, &mut fake, &mut now, 3, ms(300));
        fake.segments = ["C:", "m", "out", "d1", "d2", "d3"]
            .map(str::to_owned)
            .to_vec();
        run_for(&mut run, &mut fake, &mut now, 40, ms(50));
        let overs = fake.log.iter().filter(|l| l.starts_with("over")).count();
        assert_eq!(overs, 5 * DRAG_STEPS);
        assert_eq!(fake.log.last().map(String::as_str), Some("drop 3"));
        // 셸 참조가 생겼다가 0 → 끝, 500ms 지켜본 뒤 기록.
        fake.ops.shell_refs = 1;
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        fake.ops.shell_refs = 0;
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        let done = now;
        run_for(&mut run, &mut fake, &mut now, 6, ms(100));
        assert_eq!(run.outcome(), Some(&Ok(())));
        assert_eq!(run.metrics().op_done, Some(done));
    }

    /// D-1 수정 뒤: Ctrl+V 는 붙여넣기 단추가 켜질 상태를 기다렸다 보내고, Winder 조작이 제출되면 셸 참조 유예
    /// (5초) 로 끝내지 않고 그 조작 결과를 기다린다 (`op_done` = 결과 시각).
    #[test]
    fn a_paste_taken_by_winder_waits_for_the_operation_result() {
        let mut run = OpsRun::new(&args(OpsScenario::LongCopy, OpsVia::Paste));
        let mut fake = Fake {
            ready: true,
            settled: true,
            items: Some(1),
            selected: Some(1),
            ..Fake::default()
        };
        run.prepared(Ok(prep(1, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 10, ms(200));
        assert!(
            !fake.log.iter().any(|l| l == "key Paste"),
            "붙여넣기 단추가 꺼진 동안은 보내지 않음"
        );
        fake.paste_enabled = true;
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        assert_eq!(fake.log.last().map(String::as_str), Some("key Paste"));
        run.point(OpsPoint::OpSubmitted(1), now);
        fake.ops.winder = 1;
        fake.threads = 1;
        run_for(&mut run, &mut fake, &mut now, 8, ms(1000));
        assert!(
            run.outcome().is_none(),
            "셸 참조 유예가 지나도 조작 결과를 기다림"
        );
        let end = now;
        run.point(OpsPoint::OpFinished(1), end);
        fake.ops.winder = 0;
        fake.threads = 0;
        run_for(&mut run, &mut fake, &mut now, 7, ms(100));
        assert_eq!(run.outcome(), Some(&Ok(())));
        let m = run.metrics();
        assert_eq!(m.op_done, Some(end));
        assert_eq!(m.threads_max, Some(1));
    }

    /// D-2 수정 뒤: 드롭이 Winder 복사를 제출하면 그 결과가 끝 (셸 참조 판정 아님).
    #[test]
    fn a_drop_submitted_as_a_winder_copy_waits_for_its_result() {
        let mut run = OpsRun::new(&args(OpsScenario::Drag, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            settled: true,
            segments: ["C:", "m", "out", "d1", "d2", "d3"]
                .map(str::to_owned)
                .to_vec(),
            ..Fake::default()
        };
        run.prepared(Ok(prep(10, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 3, ms(500));
        run_for(&mut run, &mut fake, &mut now, 40, ms(50));
        assert_eq!(fake.log.last().map(String::as_str), Some("drop 3"));
        // 우편함을 거쳐 제출 (놓기 호출 뒤 다음 메시지).
        run_for(&mut run, &mut fake, &mut now, 1, ms(10));
        run.point(OpsPoint::OpSubmitted(1), now);
        fake.ops.winder = 1;
        run_for(&mut run, &mut fake, &mut now, 7, ms(1000));
        assert!(run.outcome().is_none());
        let end = now;
        run.point(OpsPoint::OpFinished(1), end);
        fake.ops.winder = 0;
        run_for(&mut run, &mut fake, &mut now, 7, ms(100));
        assert_eq!(run.outcome(), Some(&Ok(())));
        assert_eq!(run.metrics().op_done, Some(end));
    }

    #[test]
    fn a_stalled_stage_fails_without_a_row() {
        let mut run = OpsRun::new(&args(OpsScenario::LongCopy, OpsVia::Button));
        let mut fake = Fake {
            ready: true,
            ..Fake::default()
        };
        run.prepared(Ok(prep(1, 0)));
        let mut now = Instant::now();
        run.step(now, &mut fake);
        run_for(&mut run, &mut fake, &mut now, 130, ms(1000));
        match run.outcome() {
            Some(Err(reason)) => assert!(reason.contains("open-src"), "{reason}"),
            other => panic!("기대 = 실패, 실제 = {other:?}"),
        }
        let mut empty = OpsRun::new(&args(OpsScenario::Drag, OpsVia::Button));
        empty.prepared(Ok(prep(0, 0)));
        assert!(matches!(empty.outcome(), Some(Err(_))));
    }

    #[test]
    fn drag_plans_need_d1_d2_d3_in_order() {
        let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let plan = drag_plan(&names(&["C:", "out", "D1", "d2", "d3"])).expect("plan");
        assert_eq!(plan.drop_on, 2);
        assert_eq!(plan.hover.len(), 5 * DRAG_STEPS);
        assert_eq!(plan.hover[0], 4);
        assert_eq!(plan.hover.last(), Some(&2));
        assert_eq!(drag_plan(&names(&["d3", "d2", "d1"])), None);
        assert_eq!(drag_plan(&names(&["out", "d1", "d2"])), None);
    }

    #[test]
    fn a_row_has_one_value_per_header_column() {
        let t0 = Instant::now();
        let base = (t0, 1_765_000_000_000);
        let metrics = OpsMetrics {
            clip_set: Some(ms(3)),
            op_submit: Some(t0 + ms(250)),
            op_done: Some(t0 + ms(1250)),
            threads_before: Some(0),
            threads_max: Some(8),
            threads_after: Some(0),
            ui_max: Some(ms(12)),
            pws_start: Some(40 * 1024 * 1024),
            close_req: Some(t0 + ms(500)),
            ..OpsMetrics::default()
        };
        let row = csv_row(OpsScenario::Concurrent, &metrics, base);
        let cells: Vec<&str> = row.split(',').collect();
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(cells.len(), header.len());
        let cell = |name: &str| cells[header.iter().position(|h| *h == name).unwrap()];
        assert_eq!(cell("scenario"), "concurrent");
        assert_eq!(cell("clip_set_ms"), "3.0");
        assert_eq!(cell("clip_notify_ms"), "");
        assert_eq!(cell("op_submit"), "1765000000250");
        assert_eq!(cell("op_done"), "1765000001250");
        assert_eq!(cell("op_threads_max"), "8");
        assert_eq!(cell("op_threads_after"), "0");
        assert_eq!(cell("ui_max_ms"), "12.0");
        assert_eq!(cell("probe_max_ms"), "");
        assert_eq!(cell("pws_start_mb"), "40.0");
        assert_eq!(cell("close_req"), "1765000000500");
        assert_eq!(cell("last_op_end"), "");
        assert_eq!(cell("profile"), profile());
    }

    #[test]
    fn the_header_keeps_the_script_contract_order() {
        let contract = "scenario, clip_set_ms, clip_notify_ms, op_submit, op_done, progress_shown_ms, op_threads_before, op_threads_max, op_threads_after, ui_max_ms, probe_max_ms, pws_start_mb, pws_max_mb, pws_end_mb, close_req, last_op_end";
        let expected: Vec<&str> = contract.split(", ").collect();
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(header[..expected.len()], expected[..]);
        assert_eq!(header[expected.len()..], ["profile"]);
        let t = Instant::now();
        assert_eq!(epoch_ms((t + ms(100), 1000), t), 900);
        assert_eq!(epoch_ms((t, 1000), t + ms(100)), 1100);
    }
}
