//! U15 탭 (FR-49 ~ 52, C3-05): 창 하나에 여러 탭. 탭마다 레이아웃 · pane (위치 · 기록 · 보기 · 필터) · 활성
//! pane 을 따로 가진다.
//!
//! - 활성 탭의 상태 = `WindowState` 의 `panes` · `active` · `layout` 그대로 (기존 명령 · 효과는 바뀌지 않음)
//! - 숨은 탭 = [`TabSnapshot`] (pane 은 모두 숨김 `Parked`: 셸 보기 · 작업 · 감시 없음, 메모리 = 상태 값만)
//! - 전환 = 지금 탭의 보이는 pane 을 숨김 (U5 park) → 상태 교체 → 새 탭의 보이는 pane 을 다시 보임 (U5 revive,
//!   화면 계층이 보존 위치로 셸 보기를 다시 만든다)
//! - 탭 상한 [`TAB_LIMIT`], 마지막 탭 닫기 = 창 닫기 (호출 측이 `CloseRequested` 로 처리)

use super::{Effect, PaneId, PaneModel, Residency, WindowState, split};
use crate::layout::LayoutModel;
use crate::strings::{StrKey, text};
use crate::task::Location;

/// 탭 상한 (FR-49).
pub const TAB_LIMIT: usize = 20;

/// 숨은 탭 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabSnapshot {
    /// pane (모두 숨김).
    pub panes: Vec<PaneModel>,
    /// 활성 pane.
    pub active: PaneId,
    /// 레이아웃.
    pub layout: LayoutModel,
}

/// 탭 줄 (활성 탭 자리 = `None`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tabs {
    /// 탭 순서. 활성 탭 자리만 `None`.
    pub slots: Vec<Option<TabSnapshot>>,
    /// 활성 탭 번호.
    pub current: usize,
    pub pinned: usize,
    closed: Vec<(usize, TabSnapshot)>,
}

impl Tabs {
    /// 탭 1개 (활성).
    pub fn single() -> Self {
        Self {
            slots: vec![None],
            current: 0,
            ..Self::default()
        }
    }

    /// 탭 수.
    pub fn len(&self) -> usize {
        self.slots.len().max(1)
    }

    /// 탭이 없는지 (항상 alse: 최소 1개).
    pub fn is_empty(&self) -> bool {
        false
    }

    /// 탭이 1개뿐인지.
    pub fn is_single(&self) -> bool {
        self.len() <= 1
    }
}

fn location_title(location: &Location) -> String {
    match location {
        Location::ThisPc => text(StrKey::ThisPc).to_owned(),
        Location::Item { name, .. } => name.clone(),
    }
}

fn active_title(panes: &[PaneModel], active: PaneId) -> String {
    panes
        .iter()
        .find(|p| p.id == active)
        .or_else(|| panes.first())
        .map(|p| location_title(&p.location))
        .unwrap_or_default()
}

impl WindowState {
    /// 탭 제목 (탭 순서, 활성 pane 위치 이름).
    pub fn tab_titles(&self) -> Vec<String> {
        if self.tabs.slots.is_empty() {
            return vec![active_title(&self.panes, self.active)];
        }
        self.tabs
            .slots
            .iter()
            .map(|slot| match slot {
                None => active_title(&self.panes, self.active),
                Some(tab) => active_title(&tab.panes, tab.active),
            })
            .collect()
    }

    /// 활성 탭 번호.
    pub fn tab_index(&self) -> usize {
        self.tabs.current
    }
}

/// 지금 탭의 보이는 pane 을 모두 숨기고 상태를 꺼낸다.
fn take_current(state: &mut WindowState, fx: &mut Vec<Effect>) -> TabSnapshot {
    for index in 0..state.panes.len() {
        if state.panes[index].residency == Residency::Live {
            split::park(state, index, fx);
        }
    }
    TabSnapshot {
        panes: std::mem::take(&mut state.panes),
        active: state.active,
        layout: state.layout,
    }
}

/// 탭 상태를 넣고 보이는 pane 을 다시 보인다 (활성 pane 먼저).
fn put_current(state: &mut WindowState, tab: TabSnapshot, fx: &mut Vec<Effect>) {
    state.panes = tab.panes;
    state.active = tab.active;
    state.layout = tab.layout;
    let mut order: Vec<usize> = (0..state.panes.len())
        .filter(|&i| state.layout.kind.shows(state.panes[i].id))
        .collect();
    order.sort_by_key(|&i| state.panes[i].id != state.active);
    for index in order {
        if state.panes[index].residency == Residency::Parked {
            split::revive(state, index, fx);
        }
    }
    fx.push(Effect::Relayout);
    if let Some(p) = state.active_pane() {
        fx.push(Effect::SyncTree(p.tree_target()));
    }
    fx.push(Effect::FocusPane(state.active));
}

fn ensure_slots(state: &mut WindowState) {
    if state.tabs.slots.is_empty() {
        state.tabs = Tabs::single();
    }
}

/// 새 탭 (FR-51): 활성 pane 의 위치 · 보기 모드로 1분할 탭을 지금 탭 오른쪽에 만들고 그 탭으로.
pub(super) fn new_tab(state: &mut WindowState, fx: &mut Vec<Effect>) {
    ensure_slots(state);
    if state.tabs.slots.len() >= TAB_LIMIT {
        return;
    }
    let Some(source) = state.active_pane() else {
        return;
    };
    let mut model = PaneModel::new(PaneId(0), source.location.clone());
    model.view.mode = source.view.mode;
    // 위치 표시 (구간 · 편집 문자열) 도 복사: 없으면 새 탭의 주소창 구간 · 사이드바 현재 위치 표시가 다음 이동까지 빈다.
    model.address.described = source.address.described.clone();
    let column = model.view.mode == crate::view::ViewMode::Column;
    let current = take_current(state, fx);
    let at = state.tabs.current;
    state.tabs.slots[at] = Some(current);
    let next = (at + 1).max(state.tabs.pinned);
    state.tabs.slots.insert(next, None);
    state.tabs.current = next;
    state.panes = vec![model];
    state.active = PaneId(0);
    state.layout = LayoutModel::default();
    fx.push(Effect::ShowPane(PaneId(0)));
    if column {
        super::columns::enter(state, 0, fx);
    }
    fx.push(Effect::Relayout);
    if let Some(p) = state.active_pane() {
        fx.push(Effect::SyncTree(p.tree_target()));
    }
    fx.push(Effect::FocusPane(PaneId(0)));
}

/// 탭 고르기 (FR-51). `usize::MAX` = 마지막 탭. 범위 밖 · 지금 탭 = 변화 없음.
pub(super) fn select(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    ensure_slots(state);
    let count = state.tabs.slots.len();
    let index = if index == usize::MAX {
        count - 1
    } else {
        index
    };
    if index >= count || index == state.tabs.current {
        return;
    }
    let Some(target) = state.tabs.slots[index].take() else {
        return;
    };
    let current = take_current(state, fx);
    let at = state.tabs.current;
    state.tabs.slots[at] = Some(current);
    state.tabs.current = index;
    put_current(state, target, fx);
}

/// 다음 · 이전 탭 (끝에서 처음으로).
pub(super) fn cycle(state: &mut WindowState, reverse: bool, fx: &mut Vec<Effect>) {
    let count = state.tabs.len();
    if count < 2 {
        return;
    }
    let current = state.tabs.current;
    let next = if reverse {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    };
    select(state, next, fx);
}

/// 탭 닫기 (FR-51). 반환 = 마지막 탭이라 닫지 않음 (호출 측이 창 닫기로).
pub(super) fn close(state: &mut WindowState, index: Option<usize>, fx: &mut Vec<Effect>) -> bool {
    ensure_slots(state);

    let index = index.unwrap_or(state.tabs.current);
    if index < state.tabs.pinned || index >= state.tabs.slots.len() {
        return false;
    }
    if state.tabs.is_single() {
        return true;
    }
    if state.tabs.closed.len() >= 10 {
        state.tabs.closed.remove(0);
    }
    if index != state.tabs.current {
        if let Some(tab) = state.tabs.slots.remove(index) {
            state.tabs.closed.push((index, tab));
        }
        if index < state.tabs.current {
            state.tabs.current -= 1;
        }
        return false;
    }
    // 지금 탭: 숨기고 버린 뒤 오른쪽 (없으면 왼쪽) 탭으로.
    let closed = take_current(state, fx);
    state.tabs.closed.push((index, closed));
    state.tabs.slots.remove(index);
    let next = index.min(state.tabs.slots.len() - 1);
    state.tabs.current = next;
    if let Some(target) = state.tabs.slots[next].take() {
        put_current(state, target, fx);
    }
    false
}

pub(super) fn restore(state: &mut WindowState, source: Option<usize>, fx: &mut Vec<Effect>) {
    ensure_slots(state);
    if state.tabs.len() >= TAB_LIMIT
        || source.is_some_and(|i| i >= state.tabs.len())
        || (source.is_none() && state.tabs.closed.is_empty())
    {
        return;
    }
    let current = take_current(state, fx);
    state.tabs.slots[state.tabs.current] = Some(current);
    let (at, tab) = match source {
        Some(i) => (
            i + 1,
            state.tabs.slots[i].as_ref().expect("parked tab").clone(),
        ),
        None => state.tabs.closed.pop().expect("checked history"),
    };
    let at = at.clamp(state.tabs.pinned, state.tabs.len());
    state.tabs.slots.insert(at, None);
    state.tabs.current = at;
    put_current(state, tab, fx);
}

fn relocate(t: &mut Tabs, i: usize, j: usize) {
    let tab = t.slots.remove(i);
    t.slots.insert(j, tab);
    t.current = t
        .slots
        .iter()
        .position(Option::is_none)
        .expect("active tab");
}

pub(super) fn reorder(state: &mut WindowState, i: usize, j: usize) {
    let t = &mut state.tabs;
    if i < t.slots.len() && j < t.slots.len() && (i < t.pinned) == (j < t.pinned) {
        relocate(t, i, j);
    }
}

pub(super) fn pin(state: &mut WindowState, i: usize) {
    let t = &mut state.tabs;
    if i >= t.slots.len() {
        return;
    }
    if i < t.pinned {
        t.pinned -= 1;
        relocate(t, i, t.pinned);
    } else {
        relocate(t, i, t.pinned);
        t.pinned += 1;
    }
}
