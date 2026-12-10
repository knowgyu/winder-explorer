//! 칼럼뷰 측정 연결점 (U4 LC-45 ColumnMetrics 의 화면 쪽, 트랙 D, 계획 Step C18 · C19).
//!
//! 계획 Step C12 (C0) 가 주 창 (`win/app.rs` 끝 절 "U4 (계획 Step C12)") 의 연결 줄과 이 파일의 함수 시그니처를
//! 고정했다. 트랙 D 는 `win/app.rs` 를 고치지 않고 이 파일 (과 소유 파일 `win/probe.rs` · `crates/winder-app/**`) 만
//! 채운다. `lib.rs` 는 이 모듈 전체 (`winder_ui::column_measure`) 와 [`ColumnPoint`] · [`GraphicsPath`] 를 다시
//! 내보내므로 새 공개 항목은 `lib.rs` 수정 없이 winder-app 에서 보인다.
//!
//! 칼럼뷰 시나리오 (`--measure-folder <폴더> --measure-scenario column*`) 는 U2 폴더 측정 관찰자
//! (`folder_measure::FolderObserver`, LC-20) 를 그대로 쓴다 (새 주 창 설정 · 관찰자 없음). 관찰자의 `tick` 은
//! [`driver`] 로 이 창의 칼럼뷰 조작 · 조회 손잡이 ([`ColumnDriver`]) 를 얻고, [`start`] 뒤에 쌓인 사건을
//! [`take_events`] 로 꺼낸다. [`start`] 전 (= 정상 실행 · U2 시나리오) 에는 모든 연결점이 스레드 지역 값 1개만 보고
//! 돌아간다 (기록 · 할당 · 타이머 없음).
//!
//! C12 연결 위치:
//!
//! | 함수 | 연결 위치 | 쌓는 사건 ([`ColumnEvent`], logical-components LC-45 표) |
//! | --- | --- | --- |
//! | [`command`] | `dispatch` 에서 `reduce` 직전 | `graphics_ready` (`TaskFinished(Graphics)` · `GraphicsReady`), `col_enum_done` · `deep_all_ready` (`TaskFinished(Column)` 마지막 묶음), `preview_settled`, 다시 열거 요청 (`ColumnChanged`) |
//! | [`effect`] | `execute` 에서 효과 실행 직전 | `graphics_start` (`PrepareGraphics`), 미리보기 로딩 · 해제 요청 |
//! | [`point`] | 트랙 UC · UP 코드 (`win/column/paint.rs` · `graphics.rs`, `app/column_ui.rs`, `app/preview_ui.rs`) | [`ColumnPoint`] 변형 문서 |
//! | [`fill_snapshot`] | `publish_snapshot` 끝 (검증 · 측정 상태 요약) | - (`UiSnapshot::column_view`) |
//! | [`teardown`] | 창을 닫는 정리 (`u4_teardown`) | - |
//!
//! 명령 시각 (`switch_cmd` · `select_cmd[n]` · 주소 이동 · 스크롤 · 미리보기 선택) 은 관찰자가 [`ColumnDriver`] 로
//! 명령을 보내는 순간이라 여기서 따로 쌓지 않는다. `ui_max` · `pws` 는 U2 `folder_measure` 의 값, 흉내 낸 칼럼뷰
//! 명령의 처리 시간은 [`input_max`] (관찰자가 U2 값과 합침), `probe_max` 는 winder-app 이 응답 확인 스레드로 잰다.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use winder_core::column::{ColumnId, ColumnLoad, ColumnMove, GraphicsStatus, SelectMode};
use winder_core::preview::{PreviewPhase, SidePanel};
use winder_core::state::{Command, Effect};
use winder_core::task::{ItemId, PaneId, TaskKey, TaskOutcome};
use winder_core::view::ViewMode;

use super::super::probe::UiSnapshot;
use super::{Inner, column_ui, current, dispatch};

/// 그래픽 장치 경로 (CSV `graphics_path`, LC-37 · 45).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsPath {
    /// 작업 스레드 장치 준비 + UI 스레드 장치 컨텍스트 · 스왑 체인 (CSV `worker`).
    Worker,
    /// UI 스레드 대체 그리기 대상 (CSV `fallback`).
    Fallback,
    /// 장치 없음, GDI 배경만 (CSV `none`).
    Gdi,
}

impl GraphicsPath {
    /// CSV 값 (`worker` · `fallback` · `none`).
    pub fn csv(self) -> &'static str {
        match self {
            Self::Worker => "worker",
            Self::Fallback => "fallback",
            Self::Gdi => "none",
        }
    }
}

/// 명령 · 효과로 알 수 없어 트랙 UC · UP 코드가 직접 알리는 측정 지점 (LC-45). 지점 시각 = [`point`] 를 부른
/// 순간 (`Instant::now()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnPoint {
    /// 열 하나에 항목이 든 첫 그리기가 화면에 나감 (열마다 1회, UC `paint`). `first_col_painted` ·
    /// `next_col_painted[n]` · `col_first_painted` · `deep_target_painted` 의 끝 시각. 열 모델을 새로 만들면
    /// (칼럼뷰를 나갔다 다시 들어옴) `ColumnId(0)` 부터 다시 쓰므로 새 모델의 열도 다시 1회 알린다.
    ColumnPainted {
        /// pane.
        pane: PaneId,
        /// 그린 열.
        column: ColumnId,
    },
    /// 열의 마지막 행이 보이는 화면이 그려짐 (끝까지 스크롤, UC `paint`). `scroll_end_painted`.
    ScrollEndPainted {
        /// pane.
        pane: PaneId,
        /// 그린 열.
        column: ColumnId,
    },
    /// 그래픽 장치 UI 스레드 단계 끝 (UC `graphics`). `graphics_ui_ms` · `graphics_path`.
    GraphicsUi {
        /// 쓰게 된 경로.
        path: GraphicsPath,
        /// UI 스레드 단계 시간 (장치 컨텍스트 · 스왑 체인, 대체면 그리기 대상 생성).
        elapsed: Duration,
    },
    /// 감시 다시 열거 1회가 열에 반영됨 (UC `column_ui`, LC-36). `rescan_busy_ms` (누적) ·
    /// `rescan_last_applied_utc`.
    RescanApplied {
        /// pane.
        pane: PaneId,
        /// 반영한 열.
        column: ColumnId,
        /// `ColumnChanged` 를 보낸 때부터 마지막 묶음 반영까지.
        busy: Duration,
    },
    /// 처리기 미리보기가 지금 세대로 보임 (UP `on_report`, `Shown`). `preview_shown`.
    PreviewShown,
    /// 처리기 해제가 끝남 (UP `on_report`, `Unloaded`). `preview_unload`.
    PreviewUnloaded,
}

/// 측정 중 쌓이는 사건 (지점 · 명령 · 효과). 시각은 [`take_events`] 가 함께 돌려준다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnEvent {
    /// UC · UP 가 알린 지점.
    Point(ColumnPoint),
    /// `Effect::PrepareGraphics` (`graphics_start`).
    GraphicsStart,
    /// 장치 준비 결과 (`TaskFinished(Graphics)` · `GraphicsReady`, `graphics_ready`).
    GraphicsDone {
        /// 성공.
        ok: bool,
    },
    /// 열 열거 마지막 묶음 도착 (`TaskFinished(Column)` 마지막 묶음, `reduce` 직전).
    ColumnLoaded {
        /// pane.
        pane: PaneId,
        /// 열.
        column: ColumnId,
    },
    /// 감시 다시 열거 요청 (`ColumnChanged`, UC 가 묶음 · 간격을 지나 보냄).
    RescanRequested {
        /// pane.
        pane: PaneId,
    },
    /// 선택이 150 ms 머묾 (`PreviewSettled`, `preview_settled`).
    PreviewSettled,
    /// 처리기 로딩 요청 (`Effect::LoadPreview`).
    PreviewLoad,
    /// 처리기 해제 요청 (`Effect::UnloadPreview`, `preview_unload` 의 시작).
    PreviewUnload,
}

/// 미리보기 처리기 자리 단계 (`PreviewPhase` 에서 항목을 뗀 것, 검증 · 측정 요약용).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewStage {
    /// 대상 없음.
    #[default]
    Idle,
    /// 150 ms 머묾 대기.
    Settling,
    /// 처리기 로딩 중.
    Loading,
    /// 표시됨.
    Shown,
    /// 처리기 없음.
    NoHandler,
    /// 실패 (시간 초과 포함).
    Failed,
}

impl PreviewStage {
    fn of(phase: &PreviewPhase) -> Self {
        match phase {
            PreviewPhase::Idle => Self::Idle,
            PreviewPhase::Settling(_) => Self::Settling,
            PreviewPhase::Loading(_) => Self::Loading,
            PreviewPhase::Shown(_) => Self::Shown,
            PreviewPhase::NoHandler(_) => Self::NoHandler,
            PreviewPhase::Failed(..) => Self::Failed,
        }
    }

    /// 처리기 단계가 끝남 (표시 · 처리기 없음 · 실패).
    pub fn settled(self) -> bool {
        matches!(self, Self::Shown | Self::NoHandler | Self::Failed)
    }
}

/// 열 1개 요약.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnState {
    /// 열 고유 번호.
    pub id: ColumnId,
    /// 불러오기 상태.
    pub load: ColumnLoad,
    /// 항목 수.
    pub items: usize,
    /// 감시 다시 열거 진행 중 (`rescan.pending`).
    pub rescan_pending: bool,
}

impl ColumnState {
    /// 열거 완료.
    pub fn ready(&self) -> bool {
        self.load == ColumnLoad::Ready
    }
}

/// 활성 pane 칼럼뷰 · 창 미리보기 요약 (검증 상태 요약 `UiSnapshot::column_view` 과 측정 관찰 공용).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnSnapshot {
    /// 활성 pane 보기 모드.
    pub view_mode: Option<ViewMode>,
    /// 활성 pane 에 열 모델이 있음 (칼럼뷰 모드 · 검색 결과 화면 아님).
    pub column_view: bool,
    /// 칼럼뷰 창 핸들 값 (보이는 중일 때만, 0 = 없음 · 숨김).
    pub view_hwnd: isize,
    /// 활성 열 번호.
    pub active: usize,
    /// 열 (왼쪽부터).
    pub columns: Vec<ColumnState>,
    /// 처리기 자리 단계.
    pub preview: PreviewStage,
    /// 지금 대상의 미리보기 정보 · 썸네일 결과가 있음.
    pub preview_info: bool,
    /// 이 창의 처리기 미리보기가 꺼짐 (버린 스레드 > 2, LC-40).
    pub preview_disabled: bool,
    /// 창 오른쪽 패널.
    pub side_panel: SidePanel,
    /// 그래픽 장치 준비 상태.
    pub graphics: GraphicsStatus,
}

impl ColumnSnapshot {
    /// 활성 열.
    pub fn active_column(&self) -> Option<&ColumnState> {
        self.columns.get(self.active)
    }

    /// 모든 열 열거 완료.
    pub fn all_ready(&self) -> bool {
        !self.columns.is_empty() && self.columns.iter().all(ColumnState::ready)
    }
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static EVENTS: RefCell<Vec<(ColumnEvent, Instant)>> = const { RefCell::new(Vec::new()) };
    static INPUT_MAX: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

fn active() -> bool {
    ACTIVE.try_with(Cell::get).unwrap_or(false)
}

fn push(event: ColumnEvent, at: Instant) {
    let _ = EVENTS.try_with(|events| events.borrow_mut().push((event, at)));
}

/// 측정 지점 기록 (UI 스레드, 트랙 UC · UP 가 부름). [`start`] 전에는 스레드 지역 값 1개만 보고 돌아간다 (그리기
/// 경로에서 불리므로 할당 · 잠금 · 창 호출 없음). 관찰자 안에서 화면을 건드리지 않게 시각만 쌓고 다음 관찰 때
/// 넘긴다 (`folder_measure` 와 같은 방식).
pub fn point(point: ColumnPoint) {
    if active() {
        push(ColumnEvent::Point(point), Instant::now());
    }
}

/// 명령 관찰 (`dispatch` 에서 `reduce` 직전, 보기만 함). 위 표의 명령 사건.
pub(crate) fn command(inner: &Inner, command: &Command) {
    let _ = inner;
    if !active() {
        return;
    }
    let event = match command {
        Command::TaskFinished(TaskKey::Graphics, _, outcome) => ColumnEvent::GraphicsDone {
            ok: !matches!(outcome, TaskOutcome::Failed(_)),
        },
        Command::GraphicsReady(result) => ColumnEvent::GraphicsDone { ok: result.is_ok() },
        Command::TaskFinished(
            TaskKey::Column(pane, column),
            _,
            TaskOutcome::ColumnItems { last: true, .. },
        ) => ColumnEvent::ColumnLoaded {
            pane: *pane,
            column: *column,
        },
        Command::ColumnChanged { pane, .. } => ColumnEvent::RescanRequested { pane: *pane },
        Command::PreviewSettled(..) => ColumnEvent::PreviewSettled,
        _ => return,
    };
    push(event, Instant::now());
}

/// 효과 관찰 (`execute` 에서 효과 실행 직전, 보기만 함). 위 표의 효과 사건.
pub(crate) fn effect(inner: &Inner, effect: &Effect) {
    let _ = inner;
    if !active() {
        return;
    }
    let event = match effect {
        Effect::PrepareGraphics => ColumnEvent::GraphicsStart,
        Effect::LoadPreview(..) => ColumnEvent::PreviewLoad,
        Effect::UnloadPreview(_) => ColumnEvent::PreviewUnload,
        _ => return,
    };
    push(event, Instant::now());
}

/// 검증 · 측정용 상태 요약에 칼럼뷰 값을 채운다 (`publish_snapshot` 끝, `UiSnapshot::column_view`).
pub(crate) fn fill_snapshot(inner: &Inner, snapshot: &mut UiSnapshot) {
    snapshot.column_view = column_snapshot(inner);
}

/// 창을 닫는 정리 (기록 끄기 · 비우기).
pub(crate) fn teardown(inner: &Inner) {
    let _ = inner;
    stop();
}

/// 활성 pane 칼럼뷰 요약 (UI 스레드).
fn column_snapshot(inner: &Inner) -> ColumnSnapshot {
    let mut snapshot = {
        let Ok(state) = inner.state.try_borrow() else {
            return ColumnSnapshot::default();
        };
        let pane = state.active_pane();
        let model = pane.and_then(|p| p.column.as_ref());
        ColumnSnapshot {
            view_mode: pane.map(|p| p.view.mode),
            column_view: model.is_some(),
            view_hwnd: 0,
            active: model.map_or(0, |m| m.active),
            columns: model
                .map(|m| {
                    m.columns
                        .iter()
                        .map(|c| ColumnState {
                            id: c.id,
                            load: c.load.clone(),
                            items: c.items.len(),
                            rescan_pending: c.rescan.pending,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            preview: PreviewStage::of(&state.preview.phase),
            preview_info: state.preview.info.is_some(),
            preview_disabled: state.preview_disabled,
            side_panel: state.side_panel,
            graphics: state.graphics,
        }
    };
    // 상태를 빌린 채 창 계층 함수를 부르지 않는다.
    if snapshot.column_view {
        snapshot.view_hwnd =
            column_ui::view_hwnd(inner, inner.active()).map_or(0, |hwnd| hwnd.0 as isize);
    }
    snapshot
}

// ---------- 측정 관찰자용 공개 도구 (winder-app `measure/column.rs`) ----------

/// 칼럼뷰 측정 시작 (UI 스레드): 사건 쌓기를 켜고 이전 사건 · 입력 최대값을 비운다.
pub fn start() {
    let _ = EVENTS.try_with(|events| events.borrow_mut().clear());
    let _ = INPUT_MAX.try_with(|max| max.set(Duration::ZERO));
    let _ = ACTIVE.try_with(|active| active.set(true));
}

/// 칼럼뷰 측정 끝 (UI 스레드): 사건 쌓기를 끄고 남은 사건을 버린다.
pub fn stop() {
    let _ = ACTIVE.try_with(|active| active.set(false));
    let _ = EVENTS.try_with(|events| events.borrow_mut().clear());
}

/// [`start`] 뒤 쌓인 사건 (시각 순) 을 꺼낸다.
pub fn take_events() -> Vec<(ColumnEvent, Instant)> {
    EVENTS
        .try_with(|events| std::mem::take(&mut *events.borrow_mut()))
        .unwrap_or_default()
}

/// [`ColumnDriver`] 로 흉내 낸 명령 1건의 처리 시간 최대 (메시지 처리 밖이라 LC-06 감시기가 재지 않는 몫).
pub fn input_max() -> Duration {
    INPUT_MAX.try_with(Cell::get).unwrap_or_default()
}

/// [`input_max`] 를 0 으로 (측정 구간 시작).
pub fn reset_input_max() {
    let _ = INPUT_MAX.try_with(|max| max.set(Duration::ZERO));
}

/// 이 (UI) 스레드 주 창의 칼럼뷰 조작 · 조회 손잡이 (주 창이 없으면 `None`). 관찰자 `tick` 안에서만 쓴다.
pub fn driver() -> Option<ColumnDriver> {
    current().map(|inner| ColumnDriver { inner })
}

/// 관찰자가 쓰는 칼럼뷰 조작 · 조회 (활성 pane 기준, UI 스레드). 조작 = 칼럼뷰 명령을 직접 발행 (키 · 마우스
/// 입력 흉내, LC-45 "입력 흉내 = 칼럼뷰 명령 직접 발행"), 처리 시간은 [`input_max`] 에 넣는다.
pub struct ColumnDriver {
    inner: Rc<Inner>,
}

impl ColumnDriver {
    /// 주 창 핸들 값 (응답 확인 `ResponsivenessProbe` 대상).
    pub fn hwnd(&self) -> isize {
        self.inner.hwnd.get().0 as isize
    }

    /// 활성 pane.
    pub fn pane(&self) -> PaneId {
        self.inner.active()
    }

    /// 활성 pane 칼럼뷰 · 미리보기 요약.
    pub fn snapshot(&self) -> ColumnSnapshot {
        column_snapshot(&self.inner)
    }

    /// 활성 pane 기본 보기 이동 진행 중 (숨긴 기본 보기 포함).
    pub fn navigating(&self) -> bool {
        self.inner
            .state
            .try_borrow()
            .is_ok_and(|s| s.active_pane().is_some_and(|p| p.nav.navigating))
    }

    /// 열 `column` 에서 이름 (`file_name` 또는 표시 이름, 대소문자 무시) 이 `name` 인 항목.
    pub fn find(&self, column: usize, name: &str) -> Option<ItemId> {
        let state = self.inner.state.try_borrow().ok()?;
        let model = state.active_pane()?.column.as_ref()?;
        model
            .columns
            .get(column)?
            .items
            .iter()
            .find(|item| {
                item.file_name
                    .as_deref()
                    .is_some_and(|f| f.eq_ignore_ascii_case(name))
                    || item.name.eq_ignore_ascii_case(name)
            })
            .map(|item| item.id.clone())
    }

    /// 보기 전환 (`column` = 칼럼뷰, 아니면 자세히, `SetViewMode` = Ctrl+Shift+9 · 6 과 같은 명령).
    pub fn set_view(&self, column: bool) {
        let mode = if column {
            ViewMode::Column
        } else {
            ViewMode::Details
        };
        self.send(Command::SetViewMode(self.pane(), mode));
    }

    /// 창 오른쪽 패널을 미리보기 창으로 (이미 그렇다면 그대로, Alt+P 와 같은 명령).
    pub fn show_preview_pane(&self) {
        let on = self
            .inner
            .state
            .try_borrow()
            .is_ok_and(|s| s.side_panel == SidePanel::Preview);
        if !on {
            self.send(Command::ToggleSidePanel(SidePanel::Preview));
        }
    }

    /// 열 `column` 의 `item` 만 선택 (행 클릭과 같은 `ColumnSelect`).
    pub fn select(&self, column: usize, item: ItemId) {
        self.send(Command::ColumnSelect {
            pane: self.pane(),
            column,
            item,
            mode: SelectMode::Replace,
        });
    }

    /// 활성 열 이동 키 (Shift 없음, `ColumnMove`).
    pub fn key(&self, mv: ColumnMove) {
        self.send(Command::ColumnMove {
            pane: self.pane(),
            mv,
            extend: false,
        });
    }

    /// 기본 보기 선택을 `items` 로 (기본 보기 선택 변경 이벤트가 보내는 `DefaultViewSelection` 과 같은 명령).
    pub fn select_default(&self, items: Vec<ItemId>) {
        self.send(Command::DefaultViewSelection(self.pane(), items));
    }

    fn send(&self, command: Command) {
        let started = Instant::now();
        dispatch(&self.inner, command);
        let busy = started.elapsed();
        let _ = INPUT_MAX.try_with(|max| max.set(max.get().max(busy)));
    }
}
