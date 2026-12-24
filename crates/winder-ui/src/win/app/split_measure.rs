//! 분할 보기 측정 연결점 (U5 LC-52 SplitMeasure 의 화면 쪽, 계획 Step S15).
//!
//! 분할 시나리오 (`--measure-folder <폴더> --measure-scenario split*`) 는 U2 폴더 측정 관찰자
//! (`folder_measure::FolderObserver`, LC-20) 를 그대로 쓴다. 관찰자의 `tick` 은 [`driver`] 로 레이아웃 조작 ·
//! 조회 손잡이 ([`SplitDriver`]) 를 얻는다. 조작 = 키 · 메뉴 · 경계 끌기와 같은 core 명령을 직접 발행하고, 그
//! 처리 시간은 [`input_max`] 에 넣는다 (메시지 처리 밖이라 LC-06 감시기가 재지 않는 몫). [`start`] 전에는
//! [`pane_shown`] 이 스레드 지역 값 1개만 보고 돌아간다.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use winder_core::layout::{LayoutKind, Ratios};
use winder_core::state::Command;
use winder_core::task::PaneId;

use super::super::probe::UiSnapshot;
use super::{Inner, current, dispatch};

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SHOWN: RefCell<Vec<(PaneId, Instant)>> = const { RefCell::new(Vec::new()) };
    static INPUT_MAX: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// 마지막 레이아웃 명령 뒤 첫 주 창 그리기 (배치 + 배경 + 활성 테두리) 시각.
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn active() -> bool {
    ACTIVE.try_with(Cell::get).unwrap_or(false)
}

/// pane 셸 보기를 다 만듦 (`split_ui` 생성 일 끝, UI 스레드).
pub(crate) fn pane_shown(pane: PaneId) {
    if active() {
        let _ = SHOWN.try_with(|shown| shown.borrow_mut().push((pane, Instant::now())));
    }
}

/// 주 창 `WM_PAINT` (분할 테두리 그리기 시점, UI 스레드): 레이아웃 명령 뒤 첫 그리기만 기록.
pub(crate) fn frame_painted() {
    if active() {
        let _ = FRAME.try_with(|frame| {
            if frame.get().is_none() {
                frame.set(Some(Instant::now()));
            }
        });
    }
}

/// 마지막 [`SplitDriver::set_layout`] 뒤 첫 주 창 그리기 시각 (아직이면 `None`).
pub fn frame_painted_at() -> Option<Instant> {
    FRAME.try_with(Cell::get).ok().flatten()
}

/// 검증 · 측정용 상태 요약에 분할 값을 채운다 (`publish_snapshot` 끝, TV-08).
pub(crate) fn fill_snapshot(inner: &Inner, snapshot: &mut UiSnapshot) {
    let Ok(layout) = inner.state.try_borrow().map(|s| s.layout.kind) else {
        return;
    };
    snapshot.split = layout;
    snapshot.pane_items = (0..layout.visible_count())
        .map(|i| {
            let pane = PaneId(i as u8);
            (pane, inner.browser(pane).and_then(|b| b.item_count()))
        })
        .collect();
}

/// 측정 시작 (UI 스레드): 기록을 켜고 이전 값을 비운다.
pub fn start() {
    let _ = SHOWN.try_with(|shown| shown.borrow_mut().clear());
    reset_input_max();
    let _ = ACTIVE.try_with(|active| active.set(true));
}

/// 측정 끝 (UI 스레드).
pub fn stop() {
    let _ = ACTIVE.try_with(|active| active.set(false));
    let _ = SHOWN.try_with(|shown| shown.borrow_mut().clear());
}

/// [`start`] 뒤 셸 보기를 다 만든 pane (시각 순) 을 꺼낸다.
pub fn take_shown() -> Vec<(PaneId, Instant)> {
    SHOWN
        .try_with(|shown| std::mem::take(&mut *shown.borrow_mut()))
        .unwrap_or_default()
}

/// 흉내 낸 명령 1건의 처리 시간 최대.
pub fn input_max() -> Duration {
    INPUT_MAX.try_with(Cell::get).unwrap_or_default()
}

/// [`input_max`] 를 0 으로 (측정 구간 시작).
pub fn reset_input_max() {
    let _ = INPUT_MAX.try_with(|max| max.set(Duration::ZERO));
}

/// 이 (UI) 스레드 주 창의 분할 조작 · 조회 손잡이 (주 창이 없으면 `None`). 관찰자 `tick` 안에서만 쓴다.
pub fn driver() -> Option<SplitDriver> {
    current().map(|inner| SplitDriver { inner })
}

/// 관찰자가 쓰는 분할 조작 · 조회 (UI 스레드).
pub struct SplitDriver {
    inner: Rc<Inner>,
}

impl SplitDriver {
    /// 지금 레이아웃.
    pub fn layout(&self) -> LayoutKind {
        self.inner
            .state
            .try_borrow()
            .map_or(LayoutKind::One, |s| s.layout.kind)
    }

    /// 활성 pane.
    pub fn active(&self) -> PaneId {
        self.inner.active()
    }

    /// pane 기본 보기 항목 수 (셸 보기가 아직 없으면 `None`).
    pub fn items(&self, pane: PaneId) -> Option<i32> {
        self.inner.browser(pane).and_then(|b| b.item_count())
    }

    /// 레이아웃 바꾸기 (Ctrl+Alt+숫자 · [레이아웃] 메뉴와 같은 명령).
    pub fn set_layout(&self, kind: LayoutKind) {
        let _ = FRAME.try_with(|frame| frame.set(None));
        self.send(Command::SetLayout(kind));
    }

    /// 새 탭 (Ctrl+T 와 같은 명령).
    pub fn new_tab(&self) {
        let _ = FRAME.try_with(|frame| frame.set(None));
        self.send(Command::NewTab);
    }

    /// 탭 고르기 (Ctrl+숫자와 같은 명령).
    pub fn select_tab(&self, index: usize) {
        let _ = FRAME.try_with(|frame| frame.set(None));
        self.send(Command::SelectTab(index));
    }

    /// 경계 끌기 1번 (마우스 이동 1건과 같은 명령).
    pub fn drag(&self, ratios: Ratios) {
        self.send(Command::DragSplitter(ratios));
    }

    /// pane 활성화 (Alt+숫자와 같은 명령, 포커스 이동 포함).
    pub fn activate(&self, pane: PaneId) {
        self.send(Command::ActivatePane { pane, focus: true });
    }

    /// pane 을 칼럼뷰로 (Ctrl+Shift+9 와 같은 명령).
    pub fn column_view(&self, pane: PaneId) {
        self.send(Command::SetViewMode(
            pane,
            winder_core::view::ViewMode::Column,
        ));
    }

    fn send(&self, command: Command) {
        let started = Instant::now();
        dispatch(&self.inner, command);
        let busy = started.elapsed();
        let _ = INPUT_MAX.try_with(|max| max.set(max.get().max(busy)));
    }
}
