//! 폴더 측정 모드 `--measure-folder <경로> --measure-scenario <이름>` (LC-20 FolderMetrics, 계획 N23 · N26,
//! NFR-02 · 03 · 04 · 06).
//!
//! 주 창의 폴더 측정 관찰자 ([`FolderObserver`]) 로 붙는다. 첫 폴더 표시 (`ready`) 뒤 1초 쉬고 시나리오를
//! 실행한 다음 CSV 1줄을 쓰고 창을 닫는다 (종료 코드 0). 시나리오 진행 ([`FolderRun`]) 은 관찰 값 ([`Probe`])
//! 과 측정 지점만 보는 순수 상태 기계이고, 화면 조작은 [`Action`] 으로 돌려준다 (예시 시험 가능).
//!
//! | 시나리오 | 진행 | 판정 열 (`tools/measure-folder.ps1`) |
//! | --- | --- | --- |
//! | `navigate` | 주소 제출 → 이동 호출 · 이동 완료 · 항목 처음 보임 · 항목 그리기 끝 · `EnumDone` | `items_painted_ms` · `enum_done_ms` (이동 호출 기준) |
//! | `filter` | 이동 → (A) 필터 10자를 30ms 간격 입력 → 결과 반영 → 필터 지움 → (B) 같은 10자를 200ms 간격 입력 (매 글자 적용) → 결과 반영 | `filter_painted_ms` (A 마지막 입력 기준), N26 판정 호출 스레드 · 변경 1회당 시간 |
//! | `complete` | 주소창 편집 시작 (`<경로>\`) → 글자 5개를 30ms 간격 입력 → 완성 목록 표시 | `completion_shown_ms` (마지막 입력 기준) |
//! | `zip` | `navigate` 와 같음 + 끝까지 스크롤 → 그리기 끝 | 시간 · 메모리 기록, `ui_max_ms` |
//! | `idle` | `navigate` 와 같음 → 메모리 → `--measure-idle` 초 유휴 → 메모리 | `idle_pws_mb` |
//!
//! 모든 시나리오: `ui_max_ms` = 측정 구간 (첫 입력 ~ 끝) 의 UI 단일 작업 최대 (LC-06), 끝에 500ms 더 지켜봄.
//! 결과 반영 (필터) = 필터 적용 뒤 `EnumDone` 이 오고 그릴 창이 남지 않은 첫 시점. 60초 안에 끝나지 않으면
//! 잰 값만 쓰고 (빈 칸 = 못 잼) 닫는다. 기본 CSV = `%LOCALAPPDATA%\Winder\verify\folder-runs.csv`.
//!
//! U4 칼럼뷰 시나리오 (`column*`, 계획 C18) 는 [`super::column`] 이 진행하고 같은 CSV 에 쓴다. 머리줄 = U2 열
//! 뒤에 칼럼뷰 열 18개 (`switch_painted_ms` ~ `probe_max_ms`, C11 · C18 공통 계약 순서). U2 시나리오 행의 칼럼뷰 열은 빈 칸.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use winder_core::log::format_utc_millis;
use winder_shell::metrics::{self, MemoryUsage};
use winder_shell::system;
use winder_shell::{log_info, log_warn};
use winder_ui::{FilterStats, FolderDriver, FolderObserver, FolderPoint, take_filter_stats};

use super::column::ColumnMetrics;
use super::{append_row, mb, ms, profile, spawn};
use crate::launch::{FolderArgs, FolderScenario};

/// CSV 머리줄 (열 순서 고정, `tools/measure-folder.ps1` 은 이름으로 읽음, 없는 값 = 빈 칸).
pub const CSV_HEADER: &str = "utc,profile,pid,scenario,folder,items,ui_max_ms,items_first_ms,items_painted_ms,nav_complete_ms,enum_done_ms,filter_applied_ms,filter_painted_ms,filter_step_painted_ms,filter_thread,filter_ui_calls,filter_other_calls,filter_ui_ms_max,filter_other_ms_max,completion_shown_ms,scroll_painted_ms,timed_out,pws_mb,private_mb,idle_s,idle_pws_mb,idle_private_mb,switch_painted_ms,switch2_painted_ms,graphics_ready_ms,graphics_ui_ms,graphics_path,next_col_painted_ms,next_col_painted_max_ms,col_first_painted_ms,col_enum_done_ms,scroll_end_painted_ms,deep_target_painted_ms,deep_all_ready_ms,preview_shown_ms,preview_unload_ms,rescan_count,rescan_busy_ms,rescan_last_applied_utc,probe_max_ms,layout_painted_ms,layout_painted_max_ms,pane_first_item_ms,pane_first_item_max_ms,split_panes,fault_pane";

/// 기본 CSV 파일 이름 (`%LOCALAPPDATA%\Winder\verify` 아래).
pub const DEFAULT_CSV: &str = "folder-runs.csv";

/// 첫 폴더 표시 뒤 쉬는 시간 (첫 프레임 뒤 지연 단계 · 드라이브 종류 · 트리 루트가 끝나게).
pub(super) const SETTLE_AFTER_READY: Duration = Duration::from_millis(1000);
/// 단계 사이 쉬는 시간 (이동 끝 → 필터 입력 등).
pub(super) const SETTLE_BETWEEN: Duration = Duration::from_millis(500);
/// 측정 끝 뒤 더 지켜보는 시간 (늦게 오는 UI 작업도 `ui_max` 에 넣음).
pub(super) const LINGER: Duration = Duration::from_millis(500);
/// 빠른 입력 간격 (필터 지연 150ms · 자동 완성 지연 100ms 보다 짧음 = 마지막에 1회 동작).
const TYPE_FAST: Duration = Duration::from_millis(30);
/// 느린 입력 간격 (필터 지연보다 김 = 글자마다 필터 적용).
const TYPE_SLOW: Duration = Duration::from_millis(200);
/// 필터 입력 10자 (`files-10000` 에서 `file-00999.txt` 1개만 남음).
pub const FILTER_TEXT: &str = "file-00999";
/// 자동 완성 입력 (`dirs-1000` 의 하위 폴더 `dir-0001` ~ 에 맞음).
pub const COMPLETE_TEXT: &str = "dir-0";
/// 시나리오 전체 한도 (첫 관찰부터).
pub(super) const RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// 관찰 1회의 값 (UI 스레드에서 읽음).
#[derive(Debug, Clone, Copy)]
pub struct Probe {
    /// 관찰 시각.
    pub now: Instant,
    /// 첫 폴더 표시 완료를 지남.
    pub ready: bool,
    /// 시험 경로의 드라이브 종류를 앎 (자동 완성 조건, 드라이브 문자가 없으면 `true`).
    pub drive_known: bool,
    /// 활성 pane 기본 보기 항목 수.
    pub items: Option<i32>,
    /// 그릴 창이 남아 있음.
    pub paint_pending: bool,
    /// 측정 구간 UI 단일 작업 최대 (지금까지).
    pub ui_max: Duration,
    /// 지난 관찰 뒤 보기 필터 판정 기록 (N26).
    pub filter: FilterStats,
}

/// 시나리오가 요청하는 화면 조작.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// UI 단일 작업 최대를 0 으로 (측정 구간 시작).
    ResetUiMax,
    /// 주소 제출.
    Open(String),
    /// 검색창 입력을 이 글자로.
    TypeFilter(String),
    /// 주소창 편집 시작 (이 글자 전체 선택).
    BeginAddress(String),
    /// 편집 중인 주소창 입력을 이 글자로.
    TypeAddress(String),
    /// 끝까지 스크롤.
    ScrollToEnd,
    /// 측정 끝 (기록 쓰기 · 창 닫기).
    Finish,
}

/// 측정 결과 (시간 = 각 기준 시각부터).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderMetrics {
    /// 끝났을 때 보기 항목 수.
    pub items: Option<i32>,
    /// 측정 구간 UI 단일 작업 최대.
    pub ui_max: Option<Duration>,
    /// 이동 호출 → 항목 처음 보임 (참고).
    pub items_first: Option<Duration>,
    /// 이동 호출 → 항목 그리기 끝 (NFR-02 첫 화면).
    pub items_painted: Option<Duration>,
    /// 이동 호출 → 이동 완료 이벤트 (참고).
    pub nav_complete: Option<Duration>,
    /// 이동 호출 → `EnumDone` (NFR-02 전체 열거).
    pub enum_done: Option<Duration>,
    /// (A) 마지막 필터 입력 → 필터 적용 시작 (참고, 지연 150ms 포함).
    pub filter_applied: Option<Duration>,
    /// (A) 마지막 필터 입력 → 결과 반영 (NFR-03 입력 지연).
    pub filter_painted: Option<Duration>,
    /// (B) 마지막 필터 입력 → 결과 반영 (참고).
    pub filter_step_painted: Option<Duration>,
    /// 필터 입력 동안 판정 기록 합.
    pub filter_total: FilterStats,
    /// 필터 변경 1회당 UI 스레드 판정 시간 최대 (N26).
    pub filter_ui_max: Option<Duration>,
    /// 필터 변경 1회당 그 밖의 스레드 판정 시간 최대 (N26).
    pub filter_other_max: Option<Duration>,
    /// 마지막 주소 입력 → 완성 목록 표시 (NFR-03 입력 지연).
    pub completion_shown: Option<Duration>,
    /// 스크롤 → 그리기 끝 (zip, 참고).
    pub scroll_painted: Option<Duration>,
    /// 한도 안에 끝나지 않음.
    pub timed_out: bool,
}

impl FolderMetrics {
    /// 판정 호출 스레드 (`ui` · `other` · `both` · `none`, N26).
    pub fn filter_thread(&self) -> &'static str {
        match (
            self.filter_total.ui_calls > 0,
            self.filter_total.other_calls > 0,
        ) {
            (true, false) => "ui",
            (false, true) => "other",
            (true, true) => "both",
            (false, false) => "none",
        }
    }
}

/// 이동 1회 추적 (주소 제출 → 이동 호출 → 이동 완료 → 항목 → 그리기 끝, `EnumDone`). 칼럼뷰 시나리오의 첫
/// 기본 보기 이동도 이것으로 기다린다.
#[derive(Debug, Clone)]
pub(super) struct Arrival {
    opened: Instant,
    nav_call: Option<Instant>,
    nav_complete: Option<Instant>,
    items_first: Option<Instant>,
    items_painted: Option<Instant>,
    enum_done: Option<Instant>,
}

impl Arrival {
    pub(super) fn new(opened: Instant) -> Self {
        Self {
            opened,
            nav_call: None,
            nav_complete: None,
            items_first: None,
            items_painted: None,
            enum_done: None,
        }
    }

    pub(super) fn point(&mut self, point: FolderPoint, at: Instant) {
        match point {
            FolderPoint::NavCall if self.nav_call.is_none() && at >= self.opened => {
                self.nav_call = Some(at);
            }
            FolderPoint::NavComplete
                if self.nav_complete.is_none() && self.nav_call.is_some_and(|call| at >= call) =>
            {
                self.nav_complete = Some(at);
            }
            FolderPoint::EnumDone
                if self.enum_done.is_none() && self.nav_call.is_some_and(|call| at >= call) =>
            {
                self.enum_done = Some(at);
            }
            _ => {}
        }
    }

    pub(super) fn tick(&mut self, now: Instant, items: Option<i32>, paint_pending: bool) {
        if self.nav_complete.is_none() {
            return;
        }
        if self.items_first.is_none() {
            if items.is_some_and(|n| n > 0) {
                self.items_first = Some(now);
            }
        } else if self.items_painted.is_none() && !paint_pending {
            self.items_painted = Some(now);
        }
    }

    pub(super) fn done(&self) -> bool {
        self.items_painted.is_some() && self.enum_done.is_some()
    }

    pub(super) fn record(&self, metrics: &mut FolderMetrics) {
        let since = |at: Option<Instant>| since(self.nav_call, at);
        metrics.nav_complete = since(self.nav_complete);
        metrics.items_first = since(self.items_first);
        metrics.items_painted = since(self.items_painted);
        metrics.enum_done = since(self.enum_done);
    }
}

fn since(base: Option<Instant>, at: Option<Instant>) -> Option<Duration> {
    base.zip(at).map(|(b, a)| a.saturating_duration_since(b))
}

/// 필터 변경 1회 추적 (마지막 입력 → 적용 → `EnumDone` → 그리기 끝). 기다리는 글자 `text` 의 적용만 센다: 앞 글자의
/// 적용 · 열거가 마지막 입력 뒤에 올 수 있다.
#[derive(Debug, Clone)]
struct FilterWait {
    text: String,
    input: Instant,
    applied: Option<Instant>,
    enum_done: Option<Instant>,
    painted: Option<Instant>,
}

impl FilterWait {
    fn new(text: &str, input: Instant) -> Self {
        Self {
            text: text.to_owned(),
            input,
            applied: None,
            enum_done: None,
            painted: None,
        }
    }

    fn point(&mut self, point: FolderPoint, at: Instant) {
        match point {
            FolderPoint::FilterApplied(text)
                if self.applied.is_none() && *text == *self.text && at >= self.input =>
            {
                self.applied = Some(at);
            }
            FolderPoint::EnumDone
                if self.enum_done.is_none()
                    && self.applied.is_some_and(|applied| at >= applied) =>
            {
                self.enum_done = Some(at);
            }
            _ => {}
        }
    }

    fn tick(&mut self, probe: &Probe) {
        if self.painted.is_none() && self.enum_done.is_some() && !probe.paint_pending {
            self.painted = Some(probe.now);
        }
    }

    fn applied_after(&self) -> Option<Duration> {
        since(Some(self.input), self.applied)
    }

    fn painted_after(&self) -> Option<Duration> {
        since(Some(self.input), self.painted)
    }
}

/// 글자를 하나씩 늘려 입력 (간격 `gap`).
#[derive(Debug, Clone)]
struct Typing {
    texts: Vec<String>,
    next: usize,
    gap: Duration,
    last: Option<Instant>,
}

impl Typing {
    /// `base` 뒤에 `text` 를 1글자 · 2글자 · ... 붙인 입력들.
    fn prefixes(base: &str, text: &str, gap: Duration) -> Self {
        let texts = text
            .char_indices()
            .map(|(i, c)| format!("{base}{}", &text[..i + c.len_utf8()]))
            .collect();
        Self {
            texts,
            next: 0,
            gap,
            last: None,
        }
    }

    /// 입력할 때가 됐으면 다음 글자.
    fn due(&mut self, now: Instant) -> Option<String> {
        let ready = self.last.is_none_or(|last| now >= last + self.gap);
        let text = self.texts.get(self.next).filter(|_| ready)?.clone();
        self.next += 1;
        self.last = Some(now);
        Some(text)
    }

    fn finished(&self) -> bool {
        self.next >= self.texts.len()
    }
}

/// 진행 단계.
#[derive(Debug, Clone)]
enum Stage {
    /// 첫 폴더 표시 · 쉬는 시간 기다림.
    Waiting,
    /// 이동 중.
    Arriving(Arrival),
    /// 다음 단계 전에 쉼.
    Pause(Instant, Box<Stage>),
    /// 필터 빠른 입력 (A) 중.
    FilterFast(Typing),
    /// (A) 결과 반영 기다림.
    FilterFastWait(FilterWait),
    /// 필터 지움 결과 반영 기다림.
    FilterClearWait(FilterWait),
    /// 필터 느린 입력 (B) 중 (글자마다 적용).
    FilterSlow(Typing),
    /// (B) 마지막 결과 반영 기다림.
    FilterSlowWait(FilterWait),
    /// 주소 입력 중.
    Address(Typing),
    /// 완성 목록 기다림.
    CompletionWait(Instant),
    /// 스크롤 그리기 끝 기다림 (스크롤 시각, 관찰 1회 지남).
    Scrolled(Instant, bool),
    /// 측정 끝 뒤 더 지켜봄.
    Linger(Instant),
    /// 끝.
    Done,
}

/// 시나리오 1회 진행 (순수 상태 기계).
#[derive(Debug, Clone)]
pub struct FolderRun {
    scenario: FolderScenario,
    path: String,
    started: Option<Instant>,
    ready_at: Option<Instant>,
    stage: Stage,
    metrics: FolderMetrics,
    window: FilterStats,
}

impl FolderRun {
    /// 시나리오 · 시험 경로로 만든다.
    pub fn new(scenario: FolderScenario, path: &str) -> Self {
        Self {
            scenario,
            path: path.trim_end_matches(['\\', '/']).to_owned(),
            started: None,
            ready_at: None,
            stage: Stage::Waiting,
            metrics: FolderMetrics::default(),
            window: FilterStats::default(),
        }
    }

    /// 지금까지의 결과.
    pub fn metrics(&self) -> &FolderMetrics {
        &self.metrics
    }

    /// 끝났는지.
    pub fn finished(&self) -> bool {
        matches!(self.stage, Stage::Done)
    }

    /// 측정 지점.
    pub fn point(&mut self, point: FolderPoint, at: Instant) {
        match &mut self.stage {
            Stage::Arriving(arrival) => arrival.point(point, at),
            Stage::FilterFastWait(wait)
            | Stage::FilterClearWait(wait)
            | Stage::FilterSlowWait(wait) => wait.point(point, at),
            Stage::CompletionWait(input)
                if point == FolderPoint::CompletionShown
                    && at >= *input
                    && self.metrics.completion_shown.is_none() =>
            {
                self.metrics.completion_shown = Some(at.saturating_duration_since(*input));
            }
            _ => {}
        }
    }

    /// 관찰 1회 → 화면 조작.
    pub fn step(&mut self, probe: &Probe) -> Vec<Action> {
        let mut actions = Vec::new();
        if self.finished() {
            return actions;
        }
        let started = *self.started.get_or_insert(probe.now);
        self.window = self.window + probe.filter;
        if probe.now.saturating_duration_since(started) > RUN_TIMEOUT {
            self.metrics.timed_out = true;
            self.finish(probe, &mut actions);
            return actions;
        }
        // 한 관찰에서 여러 단계를 지날 수 있다 (쉬는 시간 끝 → 입력 등).
        for _ in 0..4 {
            let before = std::mem::discriminant(&self.stage);
            self.advance(probe, &mut actions);
            if self.finished() || std::mem::discriminant(&self.stage) == before {
                break;
            }
        }
        actions
    }

    fn advance(&mut self, probe: &Probe, actions: &mut Vec<Action>) {
        let now = probe.now;
        let stage = std::mem::replace(&mut self.stage, Stage::Done);
        self.stage = match stage {
            Stage::Waiting => {
                if probe.ready {
                    self.ready_at.get_or_insert(now);
                }
                let settled = self
                    .ready_at
                    .is_some_and(|at| now >= at + SETTLE_AFTER_READY);
                if !settled || !probe.drive_known {
                    Stage::Waiting
                } else if self.scenario == FolderScenario::Complete {
                    actions.push(Action::ResetUiMax);
                    let base = format!("{}\\", self.path);
                    actions.push(Action::BeginAddress(base.clone()));
                    Stage::Address(Typing::prefixes(&base, COMPLETE_TEXT, TYPE_FAST))
                } else {
                    actions.push(Action::ResetUiMax);
                    actions.push(Action::Open(self.path.clone()));
                    Stage::Arriving(Arrival::new(now))
                }
            }
            Stage::Arriving(mut arrival) => {
                arrival.tick(probe.now, probe.items, probe.paint_pending);
                if !arrival.done() {
                    Stage::Arriving(arrival)
                } else {
                    arrival.record(&mut self.metrics);
                    match self.scenario {
                        FolderScenario::Filter => Stage::Pause(
                            now + SETTLE_BETWEEN,
                            Box::new(Stage::FilterFast(Typing::prefixes(
                                "",
                                FILTER_TEXT,
                                TYPE_FAST,
                            ))),
                        ),
                        FolderScenario::Zip => Stage::Pause(
                            now + SETTLE_BETWEEN,
                            Box::new(Stage::Scrolled(now, false)),
                        ),
                        _ => Stage::Linger(now + LINGER),
                    }
                }
            }
            Stage::Pause(until, next) => {
                if now < until {
                    Stage::Pause(until, next)
                } else {
                    match *next {
                        Stage::FilterFast(typing) => {
                            // 필터 측정 구간 시작: 이동 동안의 UI 최대 · 판정 기록은 뺀다.
                            actions.push(Action::ResetUiMax);
                            self.window = FilterStats::default();
                            Stage::FilterFast(typing)
                        }
                        Stage::Scrolled(..) => {
                            actions.push(Action::ScrollToEnd);
                            Stage::Scrolled(now, false)
                        }
                        other => other,
                    }
                }
            }
            Stage::FilterFast(mut typing) => match typing.due(now) {
                Some(text) => {
                    self.close_window();
                    let wait = FilterWait::new(&text, now);
                    actions.push(Action::TypeFilter(text));
                    if typing.finished() {
                        Stage::FilterFastWait(wait)
                    } else {
                        Stage::FilterFast(typing)
                    }
                }
                None => Stage::FilterFast(typing),
            },
            Stage::FilterFastWait(mut wait) => {
                wait.tick(probe);
                if wait.painted.is_none() {
                    Stage::FilterFastWait(wait)
                } else {
                    self.close_window();
                    self.metrics.filter_applied = wait.applied_after();
                    self.metrics.filter_painted = wait.painted_after();
                    self.metrics.items = probe.items;
                    actions.push(Action::TypeFilter(String::new()));
                    Stage::FilterClearWait(FilterWait::new("", now))
                }
            }
            Stage::FilterClearWait(mut wait) => {
                wait.tick(probe);
                if wait.painted.is_none() {
                    Stage::FilterClearWait(wait)
                } else {
                    self.close_window();
                    Stage::Pause(
                        now + SETTLE_BETWEEN,
                        Box::new(Stage::FilterSlow(Typing::prefixes(
                            "",
                            FILTER_TEXT,
                            TYPE_SLOW,
                        ))),
                    )
                }
            }
            Stage::FilterSlow(mut typing) => match typing.due(now) {
                Some(text) => {
                    self.close_window();
                    let wait = FilterWait::new(&text, now);
                    actions.push(Action::TypeFilter(text));
                    if typing.finished() {
                        Stage::FilterSlowWait(wait)
                    } else {
                        Stage::FilterSlow(typing)
                    }
                }
                None => Stage::FilterSlow(typing),
            },
            Stage::FilterSlowWait(mut wait) => {
                wait.tick(probe);
                if wait.painted.is_none() {
                    Stage::FilterSlowWait(wait)
                } else {
                    self.close_window();
                    self.metrics.filter_step_painted = wait.painted_after();
                    Stage::Linger(now + LINGER)
                }
            }
            Stage::Address(mut typing) => match typing.due(now) {
                Some(text) => {
                    actions.push(Action::TypeAddress(text));
                    if typing.finished() {
                        Stage::CompletionWait(now)
                    } else {
                        Stage::Address(typing)
                    }
                }
                None => Stage::Address(typing),
            },
            Stage::CompletionWait(input) => {
                if self.metrics.completion_shown.is_some() {
                    Stage::Linger(now + LINGER)
                } else {
                    Stage::CompletionWait(input)
                }
            }
            Stage::Scrolled(at, seen) => {
                // 스크롤한 관찰 다음부터 그릴 창이 남지 않은 첫 시점.
                if seen && !probe.paint_pending {
                    self.metrics.scroll_painted = Some(now.saturating_duration_since(at));
                    Stage::Linger(now + LINGER)
                } else {
                    Stage::Scrolled(at, true)
                }
            }
            Stage::Linger(until) => {
                if now < until {
                    Stage::Linger(until)
                } else {
                    self.finish(probe, actions);
                    Stage::Done
                }
            }
            Stage::Done => Stage::Done,
        };
    }

    /// 판정 기록 구간 닫기 (필터 변경 1회 = 입력 · 반영 사이 구간들 중 최대).
    fn close_window(&mut self) {
        let window = std::mem::take(&mut self.window);
        let metrics = &mut self.metrics;
        metrics.filter_total = metrics.filter_total + window;
        if window.ui_calls > 0 {
            metrics.filter_ui_max = Some(
                metrics
                    .filter_ui_max
                    .unwrap_or_default()
                    .max(window.ui_time),
            );
        }
        if window.other_calls > 0 {
            metrics.filter_other_max = Some(
                metrics
                    .filter_other_max
                    .unwrap_or_default()
                    .max(window.other_time),
            );
        }
    }

    fn finish(&mut self, probe: &Probe, actions: &mut Vec<Action>) {
        if let Stage::Arriving(arrival) = &self.stage {
            arrival.record(&mut self.metrics);
        }
        if self.scenario == FolderScenario::Filter {
            self.close_window();
        }
        if self.metrics.items.is_none() {
            self.metrics.items = probe.items;
        }
        self.metrics.ui_max = Some(probe.ui_max);
        self.stage = Stage::Done;
        actions.push(Action::Finish);
    }
}

/// 폴더 측정 관찰자 (UI 스레드).
pub struct FolderMeasureObserver {
    args: FolderArgs,
    run: FolderRun,
    drive: Option<char>,
    finished: bool,
}

impl FolderMeasureObserver {
    /// 옵션으로 만든다.
    pub fn new(args: FolderArgs) -> Self {
        let drive = winder_core::address::drive_letter(&args.path);
        Self {
            run: FolderRun::new(args.scenario, &args.path),
            args,
            drive,
            finished: false,
        }
    }
}

impl FolderObserver for FolderMeasureObserver {
    fn point(&mut self, point: FolderPoint, at: Instant) {
        self.run.point(point, at);
    }

    fn tick(&mut self, ui: &FolderDriver<'_>) {
        if self.finished {
            return;
        }
        let probe = Probe {
            now: Instant::now(),
            ready: ui.ready(),
            drive_known: self.drive.is_none_or(|letter| ui.drive_known(letter)),
            items: ui.items(),
            paint_pending: ui.paint_pending(),
            ui_max: ui.ui_max(),
            filter: take_filter_stats(),
        };
        for action in self.run.step(&probe) {
            match action {
                Action::ResetUiMax => ui.reset_ui_max(),
                Action::Open(path) => ui.open(&path),
                Action::TypeFilter(text) => {
                    ui.type_filter(&text);
                }
                Action::BeginAddress(text) => {
                    ui.begin_address_edit(&text);
                }
                Action::TypeAddress(text) => {
                    ui.type_address(&text);
                }
                Action::ScrollToEnd => {
                    ui.scroll_to_end();
                }
                Action::Finish => {
                    self.finished = true;
                    ui.stop();
                    write_and_close(
                        self.args.clone(),
                        self.run.metrics().clone(),
                        ColumnMetrics::default(),
                        ui.handle(),
                    );
                }
            }
        }
    }
}

/// 메모리 · 유휴 대기 · CSV 쓰기 · 창 닫기 (UI 스레드 밖, U2 · U4 칼럼뷰 시나리오 공용).
pub(super) fn write_and_close(
    args: FolderArgs,
    metrics: FolderMetrics,
    column: ColumnMetrics,
    ui: winder_ui::UiHandle,
) {
    spawn("winder-measure-folder", move || {
        if metrics.timed_out {
            log_warn!(
                "폴더 측정 ({}) 이 {}초 안에 끝나지 않아 잰 값만 씁니다",
                args.scenario.name(),
                RUN_TIMEOUT.as_secs()
            );
        }
        let memory = metrics::memory_usage().ok();
        let idle_secs = args.common.idle_secs;
        let idle = (idle_secs > 0).then(|| {
            std::thread::sleep(Duration::from_secs(idle_secs));
            metrics::memory_usage().ok()
        });
        let row = csv_row(
            &format_utc_millis(system::now_ms()),
            std::process::id(),
            &args,
            &metrics,
            &column,
            memory,
            idle.flatten(),
        );
        let out = args.common.out.clone().map_or_else(default_path, Ok);
        match out.and_then(|path| append_row(&path, CSV_HEADER, &row).map(|()| path)) {
            Ok(path) => log_info!("폴더 측정 기록: {} ({row})", path.display()),
            Err(error) => log_warn!("폴더 측정을 쓰지 못했습니다: {error}"),
        }
        ui.close();
    });
}

fn default_path() -> std::io::Result<PathBuf> {
    super::csv_path(None).map(|startup| startup.with_file_name(DEFAULT_CSV))
}

/// CSV 칸 (쉼표 · 따옴표가 있으면 따옴표로 감쌈).
fn field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// 측정 1회 → CSV 1줄 ([`CSV_HEADER`] 순서, 없는 값 = 빈 칸).
pub fn csv_row(
    utc: &str,
    pid: u32,
    args: &FolderArgs,
    metrics: &FolderMetrics,
    column: &ColumnMetrics,
    memory: Option<MemoryUsage>,
    idle: Option<MemoryUsage>,
) -> String {
    let filter = args.scenario == FolderScenario::Filter;
    let columns = args.scenario.is_column();
    let when = |value: bool, text: String| if value { text } else { String::new() };
    let idle_text = when(args.common.idle_secs > 0, args.common.idle_secs.to_string());
    [
        utc.to_owned(),
        profile().to_owned(),
        pid.to_string(),
        args.scenario.name().to_owned(),
        field(&args.path),
        metrics.items.map_or_else(String::new, |n| n.to_string()),
        ms(metrics.ui_max),
        ms(metrics.items_first),
        ms(metrics.items_painted),
        ms(metrics.nav_complete),
        ms(metrics.enum_done),
        ms(metrics.filter_applied),
        ms(metrics.filter_painted),
        ms(metrics.filter_step_painted),
        when(filter, metrics.filter_thread().to_owned()),
        when(filter, metrics.filter_total.ui_calls.to_string()),
        when(filter, metrics.filter_total.other_calls.to_string()),
        ms(metrics.filter_ui_max),
        ms(metrics.filter_other_max),
        ms(metrics.completion_shown),
        ms(metrics.scroll_painted),
        u8::from(metrics.timed_out).to_string(),
        mb(memory.map(|m| m.private_working_set)),
        mb(memory.map(|m| m.private_usage)),
        idle_text,
        mb(idle.map(|m| m.private_working_set)),
        mb(idle.map(|m| m.private_usage)),
        // U4 칼럼뷰 열 (C11 계약 순서).
        ms(column.switch_painted),
        ms(column.switch2_painted),
        ms(column.graphics_ready),
        ms(column.graphics_ui),
        column
            .graphics_path
            .map_or_else(String::new, |p| p.csv().to_owned()),
        ms(column.next_col_median()),
        ms(column.next_col_max()),
        ms(column.col_first_painted),
        ms(column.col_enum_done),
        ms(column.scroll_end_painted),
        ms(column.deep_target_painted),
        ms(column.deep_all_ready),
        ms(column.preview_shown),
        ms(column.preview_unload),
        when(columns, column.rescan_count.to_string()),
        ms(Some(column.rescan_busy).filter(|_| columns)),
        column.rescan_last_applied_utc.clone().unwrap_or_default(),
        ms(column.probe_max),
        // U5 분할 열 (S15).
        ms(column.split.layout_median()),
        ms(column.split.layout_max()),
        ms(column.split.first_item_median()),
        ms(column.split.first_item_max()),
        column
            .split
            .panes
            .map_or_else(String::new, |n| n.to_string()),
        column
            .split
            .fault_pane
            .map_or_else(String::new, |n| n.to_string()),
    ]
    .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::MeasureArgs;

    /// 시험용 시계 (기준 + ms).
    struct Clock(Instant);

    impl Clock {
        fn at(&self, ms: u64) -> Instant {
            self.0 + Duration::from_millis(ms)
        }

        fn probe(&self, ms: u64) -> Probe {
            Probe {
                now: self.at(ms),
                ready: true,
                drive_known: true,
                items: Some(0),
                paint_pending: false,
                ui_max: Duration::from_millis(7),
                filter: FilterStats::default(),
            }
        }
    }

    fn applied(text: &str) -> FolderPoint {
        FolderPoint::FilterApplied(text.into())
    }

    fn opened(run: &mut FolderRun, clock: &Clock) -> u64 {
        assert!(run.step(&clock.probe(0)).is_empty(), "ready 뒤 쉬는 시간");
        let actions = run.step(&clock.probe(1000));
        assert_eq!(actions[0], Action::ResetUiMax);
        assert!(matches!(&actions[1], Action::Open(path) if path == r"C:\t\files"));
        1000
    }

    /// 이동 호출 1010 → 완료 1050 → 항목 1080 → 그리기 끝 1100, `EnumDone` 1300.
    fn arrive(run: &mut FolderRun, clock: &Clock) {
        run.point(FolderPoint::NavCall, clock.at(1010));
        run.point(FolderPoint::NavComplete, clock.at(1050));
        let mut probe = clock.probe(1080);
        probe.items = Some(10);
        probe.paint_pending = true;
        assert!(run.step(&probe).is_empty());
        probe.now = clock.at(1100);
        probe.paint_pending = false;
        assert!(run.step(&probe).is_empty());
        run.point(FolderPoint::EnumDone, clock.at(1300));
        probe.now = clock.at(1301);
        assert!(run.step(&probe).is_empty());
    }

    #[test]
    fn navigate_measures_from_the_navigate_call_and_lingers_before_finishing() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Navigate, r"C:\t\files\");
        opened(&mut run, &clock);
        // 시작 화면 (이동 호출 전) 의 열거 끝은 무시.
        run.point(FolderPoint::EnumDone, clock.at(1005));
        arrive(&mut run, &clock);
        let mut probe = clock.probe(1700);
        probe.items = Some(10);
        assert!(run.step(&probe).is_empty());
        probe.now = clock.at(1802);
        assert_eq!(run.step(&probe), vec![Action::Finish]);
        let m = run.metrics();
        let ms = |n| Some(Duration::from_millis(n));
        assert_eq!(m.nav_complete, ms(40));
        assert_eq!(m.items_first, ms(70));
        assert_eq!(m.items_painted, ms(90));
        assert_eq!(m.enum_done, ms(290));
        assert_eq!(m.ui_max, ms(7));
        assert_eq!(m.items, Some(10));
        assert!(!m.timed_out);
        assert!(run.finished());
    }

    #[test]
    fn items_are_painted_only_after_a_later_probe_without_pending_paint() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Navigate, r"C:\t\files");
        opened(&mut run, &clock);
        run.point(FolderPoint::NavCall, clock.at(1010));
        // 이동 완료 전에는 (이전 화면 항목이므로) 항목을 보지 않는다.
        let mut probe = clock.probe(1020);
        probe.items = Some(5);
        run.step(&probe);
        run.point(FolderPoint::NavComplete, clock.at(1030));
        probe.now = clock.at(1040);
        run.step(&probe);
        probe.now = clock.at(1060);
        run.step(&probe);
        run.point(FolderPoint::EnumDone, clock.at(1070));
        probe.now = clock.at(1080);
        run.step(&probe);
        let m = run.metrics();
        assert_eq!(m.items_first, Some(Duration::from_millis(30)));
        assert_eq!(m.items_painted, Some(Duration::from_millis(50)));
    }

    #[test]
    fn filter_types_ten_letters_fast_then_slow_and_tracks_each_change() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Filter, r"C:\t\files");
        opened(&mut run, &clock);
        arrive(&mut run, &clock);
        // 쉬는 시간 뒤 (A): 30ms 간격 10자.
        let mut t = 1301 + 500;
        let mut probe = clock.probe(t);
        probe.items = Some(10);
        probe.filter = FilterStats {
            other_calls: 10_000,
            ..FilterStats::default()
        };
        let actions = run.step(&probe);
        assert_eq!(actions[0], Action::ResetUiMax);
        assert_eq!(actions[1], Action::TypeFilter("f".to_owned()));
        probe.filter = FilterStats::default();
        for expected in FILTER_TEXT.char_indices().skip(1) {
            t += 30;
            probe.now = clock.at(t);
            let actions = run.step(&probe);
            assert_eq!(
                actions,
                vec![Action::TypeFilter(FILTER_TEXT[..expected.0 + 1].to_owned())]
            );
        }
        let last = t;
        // 앞 글자의 적용 · 열거가 마지막 입력 뒤에 옴 (이슈 #6): 끝난 것으로 보지 않는다.
        run.point(applied("file-0099"), clock.at(last + 20));
        run.point(FolderPoint::EnumDone, clock.at(last + 60));
        probe.now = clock.at(last + 70);
        assert!(run.step(&probe).is_empty());
        run.point(applied(FILTER_TEXT), clock.at(last + 160));
        probe.now = clock.at(last + 170);
        probe.filter = FilterStats {
            other_calls: 10_000,
            other_time: Duration::from_millis(40),
            ..FilterStats::default()
        };
        assert!(run.step(&probe).is_empty());
        probe.filter = FilterStats::default();
        run.point(FolderPoint::EnumDone, clock.at(last + 220));
        probe.now = clock.at(last + 230);
        probe.items = Some(1);
        // 결과 반영 → 필터 지움.
        assert_eq!(run.step(&probe), vec![Action::TypeFilter(String::new())]);
        let m = run.metrics().clone();
        assert_eq!(m.filter_applied, Some(Duration::from_millis(160)));
        assert_eq!(m.filter_painted, Some(Duration::from_millis(230)));
        assert_eq!(m.items, Some(1));
        // 이동 동안의 판정 (10,000) 은 빼고 (A) 의 것만.
        assert_eq!(m.filter_total.other_calls, 10_000);
        assert_eq!(m.filter_other_max, Some(Duration::from_millis(40)));
        assert_eq!(m.filter_thread(), "other");

        // 지움 반영 → 쉼 → (B): 200ms 간격, 글자마다 UI 판정 기록.
        let clear = last + 230;
        run.point(applied(FILTER_TEXT), clock.at(clear + 10));
        run.point(FolderPoint::EnumDone, clock.at(clear + 20));
        probe.now = clock.at(clear + 30);
        assert!(run.step(&probe).is_empty());
        run.point(applied(""), clock.at(clear + 150));
        run.point(FolderPoint::EnumDone, clock.at(clear + 300));
        probe.now = clock.at(clear + 310);
        assert!(run.step(&probe).is_empty());
        let mut t = clear + 310 + 500;
        for (n, (i, c)) in FILTER_TEXT.char_indices().enumerate() {
            probe.now = clock.at(t);
            probe.filter = FilterStats {
                ui_calls: 100,
                ui_time: Duration::from_millis(n as u64 + 1),
                ..FilterStats::default()
            };
            let actions = run.step(&probe);
            assert_eq!(
                actions,
                vec![Action::TypeFilter(
                    FILTER_TEXT[..i + c.len_utf8()].to_owned()
                )],
                "{n}"
            );
            if n + 1 < FILTER_TEXT.len() {
                t += 200;
            }
        }
        probe.filter = FilterStats::default();
        run.point(applied("file-0099"), clock.at(t + 5));
        run.point(FolderPoint::EnumDone, clock.at(t + 40));
        probe.now = clock.at(t + 50);
        assert!(run.step(&probe).is_empty());
        run.point(applied(FILTER_TEXT), clock.at(t + 155));
        run.point(FolderPoint::EnumDone, clock.at(t + 240));
        probe.now = clock.at(t + 250);
        assert!(run.step(&probe).is_empty());
        probe.now = clock.at(t + 250 + 501);
        assert_eq!(run.step(&probe), vec![Action::Finish]);
        let m = run.metrics();
        assert_eq!(m.filter_step_painted, Some(Duration::from_millis(250)));
        assert_eq!(m.filter_total.ui_calls, 1_000);
        assert_eq!(m.filter_ui_max, Some(Duration::from_millis(10)));
        assert_eq!(m.filter_thread(), "both");
        // (A) 마지막 입력 기준 값은 (B) 가 덮지 않는다.
        assert_eq!(m.filter_painted, Some(Duration::from_millis(230)));
    }

    #[test]
    fn complete_waits_for_the_drive_table_and_times_the_list_from_the_last_letter() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Complete, r"C:\t\dirs");
        let mut probe = clock.probe(0);
        probe.drive_known = false;
        assert!(run.step(&probe).is_empty());
        probe.now = clock.at(1500);
        assert!(run.step(&probe).is_empty(), "드라이브 종류 표 대기");
        probe.drive_known = true;
        probe.now = clock.at(1600);
        let actions = run.step(&probe);
        assert_eq!(
            actions,
            vec![
                Action::ResetUiMax,
                Action::BeginAddress(r"C:\t\dirs\".to_owned()),
                Action::TypeAddress(r"C:\t\dirs\d".to_owned()),
            ]
        );
        let mut t = 1600;
        for _ in 1..COMPLETE_TEXT.len() {
            t += 31;
            probe.now = clock.at(t);
            assert_eq!(run.step(&probe).len(), 1);
        }
        // 마지막 입력 전의 표시는 세지 않음.
        run.point(FolderPoint::CompletionShown, clock.at(t - 1));
        run.point(FolderPoint::CompletionShown, clock.at(t + 180));
        run.point(FolderPoint::CompletionShown, clock.at(t + 400));
        probe.now = clock.at(t + 190);
        run.step(&probe);
        probe.now = clock.at(t + 191 + 500);
        assert_eq!(run.step(&probe), vec![Action::Finish]);
        assert_eq!(
            run.metrics().completion_shown,
            Some(Duration::from_millis(180))
        );
    }

    #[test]
    fn zip_scrolls_after_arriving_and_times_the_repaint() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Zip, r"C:\t\files");
        opened(&mut run, &clock);
        arrive(&mut run, &clock);
        let mut probe = clock.probe(1801);
        assert_eq!(run.step(&probe), vec![Action::ScrollToEnd]);
        probe.paint_pending = true;
        probe.now = clock.at(1810);
        assert!(run.step(&probe).is_empty());
        probe.paint_pending = false;
        probe.now = clock.at(1830);
        assert!(run.step(&probe).is_empty());
        assert_eq!(
            run.metrics().scroll_painted,
            Some(Duration::from_millis(29))
        );
    }

    #[test]
    fn a_stuck_run_finishes_with_what_it_has() {
        let clock = Clock(Instant::now());
        let mut run = FolderRun::new(FolderScenario::Navigate, r"C:\t\files");
        opened(&mut run, &clock);
        run.point(FolderPoint::NavCall, clock.at(1010));
        let actions = run.step(&clock.probe(61_000));
        assert_eq!(actions, vec![Action::Finish]);
        let m = run.metrics();
        assert!(m.timed_out);
        assert_eq!(m.items_painted, None);
        assert_eq!(m.ui_max, Some(Duration::from_millis(7)));
    }

    #[test]
    fn a_row_has_one_value_per_header_column() {
        let args = FolderArgs {
            path: r"C:\t\a,b".to_owned(),
            scenario: FolderScenario::Filter,
            common: MeasureArgs {
                out: None,
                idle_secs: 60,
            },
        };
        let metrics = FolderMetrics {
            items_painted: Some(Duration::from_micros(123_456)),
            filter_total: FilterStats {
                ui_calls: 3,
                ..FilterStats::default()
            },
            ..FolderMetrics::default()
        };
        let memory = MemoryUsage {
            private_working_set: 30 * 1024 * 1024,
            private_usage: 40 * 1024 * 1024,
        };
        let row = csv_row(
            "t",
            9,
            &args,
            &metrics,
            &ColumnMetrics::default(),
            Some(memory),
            None,
        );
        // 경로의 쉼표는 따옴표 안.
        let cells: Vec<String> = row
            .replace(r#""C:\t\a,b""#, "PATH")
            .split(',')
            .map(str::to_owned)
            .collect();
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(cells.len(), header.len());
        let cell = |name: &str| cells[header.iter().position(|h| *h == name).unwrap()].clone();
        assert_eq!(cell("scenario"), "filter");
        assert_eq!(cell("folder"), "PATH");
        assert_eq!(cell("items_painted_ms"), "123.5");
        assert_eq!(cell("enum_done_ms"), "");
        assert_eq!(cell("filter_thread"), "ui");
        assert_eq!(cell("filter_ui_calls"), "3");
        assert_eq!(cell("timed_out"), "0");
        assert_eq!(cell("pws_mb"), "30.0");
        assert_eq!(cell("idle_s"), "60");
        assert_eq!(cell("idle_pws_mb"), "");
        // U2 시나리오 행의 칼럼뷰 열은 빈 칸.
        assert_eq!(cell("rescan_count"), "");
        assert_eq!(cell("probe_max_ms"), "");
        // 시나리오 계약 열 (measure-folder.ps1) 이 모두 있음.
        for column in [
            "profile",
            "ui_max_ms",
            "private_mb",
            "items_first_ms",
            "nav_complete_ms",
            "filter_applied_ms",
            "filter_painted_ms",
            "completion_shown_ms",
            "idle_private_mb",
        ] {
            assert!(header.contains(&column), "{column}");
        }
    }
}
