//! U5 분할 (BR-S-01 ~ 16, business-logic-model 1 · 2 · 4 · 6절, LC-47): 레이아웃 전환 · 숨김 · 다시 보이기 ·
//! 처음 pane 만들기, 경계 비율, 활성 pane 바꾸기 · 순환.

use super::{Effect, PaneId, PaneModel, Residency, WindowState, cancel_pane_task, columns};
use crate::layout::{LayoutKind, Ratios, Splitter, reset_ratio};
use crate::view::ViewMode;

/// 레이아웃 전환 (BR-S-02 ~ 04). 같은 종류 = 변화 없음.
pub(super) fn set_layout(state: &mut WindowState, kind: LayoutKind, fx: &mut Vec<Effect>) {
    if state.layout.kind == kind {
        return;
    }
    state.layout.kind = kind;
    // 숨김 먼저 (해제 → 생성 순서, NFR Design Q2-A).
    for index in 0..state.panes.len() {
        let pane = state.panes[index].id;
        if !kind.shows(pane) && state.panes[index].residency == Residency::Live {
            park(state, index, fx);
        }
    }
    let active_hidden = !kind.shows(state.active);
    if active_hidden {
        state.active = PaneId(0);
    }
    // 보이기: 활성 pane → 번호 순서 (BR-S-02, NFR Design Q1-A).
    let mut order: Vec<PaneId> = (0..kind.visible_count())
        .map(|n| PaneId(u8::try_from(n).unwrap_or(0)))
        .collect();
    order.sort_by_key(|p| *p != state.active);
    for pane in order {
        match state.pane_index(pane) {
            Some(index) if state.panes[index].residency == Residency::Parked => {
                revive(state, index, fx);
            }
            Some(_) => {}
            None => create(state, pane, fx),
        }
    }
    fx.push(Effect::Relayout);
    if active_hidden {
        activated(state, fx);
        fx.push(Effect::FocusPane(state.active));
    }
}

/// 숨김 (BR-S-09): 작업 취소 · 이동 대기 정리 · 칼럼뷰 열거 중지, 상태 (위치 · 기록 · 보기 · 필터 · 열 경로) 는 남김.
pub(super) fn park(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    hide(state, index, fx);
    let p = &mut state.panes[index];
    p.nav.pending = None;
    p.nav.pending_started = false;
    p.nav.navigating = false;
    fx.push(Effect::ParkPane(p.id));
}

/// 숨김 상태로만 바꾼다. 진행 중인 기본 보기 이동 표시는 그대로 둔다 (탭 전환: 보관한 보기에서 이동이 이어지고,
/// 돌아왔을 때 도착을 같은 기록 방식으로 처리).
pub(super) fn hide(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    cancel_pane_task(state, index, fx);
    // 결과가 같은 번호의 다른 탭 pane 에 닿지 않게.
    super::cancel(
        state,
        crate::task::TaskKey::Filter(state.panes[index].id),
        fx,
    );
    super::interrupt_scan(state, index, fx);
    columns::stop(state, index, fx);
    state.panes[index].residency = Residency::Parked;
}

/// 다시 보임 (BR-S-10): 화면 계층이 보존 위치 · 보기로 다시 만들고, 칼럼뷰는 열을 모두 다시 열거.
pub(super) fn revive(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    state.panes[index].residency = Residency::Live;
    fx.push(Effect::ShowPane(state.panes[index].id));
    if state.panes[index].column.is_some() {
        columns::refresh(state, index, fx);
    }
}

/// 처음 보이는 pane (BR-S-11): 활성 pane 의 위치 · 보기 상태 복사, 기록 · 필터 · 검색 = 비움.
fn create(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let (location, view) = match state.active_pane() {
        Some(p) => (p.location_to_copy(), p.view.clone()),
        None => match state.panes.first() {
            Some(p) => (p.location_to_copy(), p.view.clone()),
            None => return,
        },
    };
    let mut model = PaneModel::new(pane, location);
    model.view = view;
    let column = model.view.mode == ViewMode::Column;
    let at = state.panes.partition_point(|p| p.id < pane);
    state.panes.insert(at, model);
    fx.push(Effect::ShowPane(pane));
    if column {
        columns::enter(state, at, fx);
    }
}

/// 경계 끌기 결과 (BR-S-06): 0 ~ 1 로 자르고 바뀌면 다시 배치.
pub(super) fn set_ratios(state: &mut WindowState, ratios: Ratios, fx: &mut Vec<Effect>) {
    let clamp = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let ratios = Ratios {
        x: clamp(ratios.x),
        y: clamp(ratios.y),
    };
    if state.layout.ratios != ratios {
        state.layout.ratios = ratios;
        fx.push(Effect::Relayout);
    }
}

/// 경계 두 번 클릭 = 균등 (BR-S-06).
pub(super) fn reset(state: &mut WindowState, splitter: Splitter, fx: &mut Vec<Effect>) {
    let ratios = reset_ratio(splitter, state.layout.ratios);
    set_ratios(state, ratios, fx);
}

/// 활성 pane 바꾸기 (BR-S-12 ~ 14): 보이는 pane 만, 활성화는 위치 · 기록을 바꾸지 않음.
pub(super) fn activate(state: &mut WindowState, pane: PaneId, focus: bool, fx: &mut Vec<Effect>) {
    if !state.layout.kind.shows(pane) || state.pane(pane).is_none() {
        return;
    }
    if state.active != pane {
        state.active = pane;
        activated(state, fx);
    }
    if focus {
        fx.push(Effect::FocusPane(pane));
    }
}

/// 보이는 pane 순환 (BR-S-15): 번호 순서, 끝에서 처음으로. 1분할 = 효과 없음.
pub(super) fn cycle(state: &mut WindowState, reverse: bool, fx: &mut Vec<Effect>) {
    let count = state.layout.kind.visible_count();
    if count < 2 {
        return;
    }
    let current = usize::from(state.active.0).min(count - 1);
    let next = if reverse {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    };
    activate(state, PaneId(u8::try_from(next).unwrap_or(0)), true, fx);
}

/// 활성 pane 이 바뀐 뒤 (BR-S-13): 트리 따라가기. 창 제목 · 상태 표시줄 · 명령 모음은 화면 계층이 `active` 로
/// 다시 그리고, 오른쪽 패널 대상은 `reduce` 끝의 `side::update` 가 다시 계산.
fn activated(state: &WindowState, fx: &mut Vec<Effect>) {
    if let Some(p) = state.active_pane() {
        fx.push(Effect::SyncTree(p.tree_target()));
    }
}

/// U6 세션 복원 (BR-G-34): 비율 → 숨긴 pane 으로 위치 · 보기 미리 넣기 → 레이아웃 → 활성 pane.
/// pane 0 의 위치 · 보기는 화면 계층이 이동 · 보기 명령으로 따로 보낸다.
pub(super) fn restore(
    state: &mut WindowState,
    file: &crate::session::SessionFile,
    fx: &mut Vec<Effect>,
) {
    set_ratios(state, file.layout.ratios, fx);
    for pane in &file.panes {
        if pane.id.0 == 0 || state.pane_index(pane.id).is_some() {
            continue;
        }
        let mut model = PaneModel::new(pane.id, pane.location.clone());
        model.view.mode = pane.view;
        model.view.sort = state.settings.last.sort.clone();
        model.residency = Residency::Parked;
        let at = state.panes.partition_point(|p| p.id < pane.id);
        state.panes.insert(at, model);
    }
    set_layout(state, file.layout.kind, fx);
    for index in 0..state.panes.len() {
        let p = &state.panes[index];
        if p.residency == Residency::Live && p.view.mode == ViewMode::Column && p.column.is_none() {
            columns::enter(state, index, fx);
        }
    }
    activate(state, file.active, true, fx);
}
