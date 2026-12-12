//! 칼럼뷰 열 상태 기계 (LC-34 ColumnStore, U4 business-logic-model 1 · 2 · 4 ~ 6 · 9절, BR-C-01 ~ 31 · 48 ~ 54).
//!
//! 열 모델 (`PaneModel.column`) 은 이 모듈만 바꾼다. 불변 조건 (BR-C-03, 속성 P-01): 열 0 = 뿌리, 마지막이
//! 아닌 열 i 의 선택 = 열 i+1 폴더 1개, 마지막 열 선택 ≠ 폴더 1개, `active < 열 수`, pane 위치 = 활성 열 폴더.
//!
//! - 선택은 `ItemId` 로 보관한다. 아직 열거되지 않은 항목의 선택 (재구성 경로 · 주소창 파일 · 기본 보기 선택)
//!   은 첫 열거가 끝날 때 열에 없으면 뺀다. 단 다음 열 폴더를 가리키는 선택 (재구성 경로) 은 첫 열거에서 빠져도
//!   유지한다 (숨긴 폴더로 바로 이동한 경우)
//! - 감시 다시 열거는 열을 `Ready` 로 둔 채 새 세대 묶음을 모아 마지막 묶음에서 한꺼번에 바꾸고, 사라진 선택을
//!   빼고 오른쪽 열을 다시 맞춘다 (BR-C-48 · 49)

use std::collections::{HashMap, HashSet};

use super::{
    ColumnLoad, Effect, IconLookups, Item, ItemId, Location, NavKind, PaneId, PendingNav, Priority,
    SelectMode, TaskKey, TaskKind, TaskOutcome, WindowState, arrive as arrive_at, cancel,
    cancel_pane_task, start_navigation, submit, submit_with,
};
use crate::column::{
    COLUMN_WIDTH_RANGE, Column, ColumnId, ColumnModel, ColumnMove, ColumnNav, ColumnRef,
    ColumnSelection, GraphicsStatus, MAX_FOLDER_COLUMNS, PREVIEW_WIDTH_RANGE, TypeAhead,
    column_watch_set, plan_navigation, rename_prefix, type_ahead,
};
use crate::filter::filter_items;
use crate::sort::sort_items;
use crate::task::{Generation, ItemKind};

/// 선택 1개 (기준 · 포커스 = 그 항목).
fn single(item: ItemId) -> ColumnSelection {
    ColumnSelection {
        items: vec![item.clone()],
        anchor: Some(item.clone()),
        focus: Some(item),
    }
}

/// 항목의 열 폴더 위치 (이름 = 표시 이름).
fn item_folder(item: &Item) -> Location {
    Location::Item {
        id: item.id.clone(),
        name: item.name.clone(),
    }
}

fn model(state: &WindowState, index: usize) -> Option<&ColumnModel> {
    state.panes[index].column.as_ref()
}

fn model_mut(state: &mut WindowState, index: usize) -> Option<&mut ColumnModel> {
    state.panes[index].column.as_mut()
}

/// 칼럼뷰 pane 의 번호 (열 모델이 있을 때만).
fn column_pane(state: &WindowState, pane: PaneId) -> Option<usize> {
    state
        .pane_index(pane)
        .filter(|&index| state.panes[index].column.is_some())
}

/// 열 `k` 의 표시 순서 항목 (필터 = 활성 열에만, BR-C-53).
fn visible_ids(state: &WindowState, index: usize, k: usize) -> Vec<ItemId> {
    let p = &state.panes[index];
    let Some(column) = p.column.as_ref().and_then(|m| m.columns.get(k)) else {
        return Vec::new();
    };
    let filtered = p.column.as_ref().is_some_and(|m| m.active == k) && !p.filter.text.is_empty();
    if filtered {
        filter_items(&column.items, &p.filter.text)
            .into_iter()
            .map(|i| column.items[i].id.clone())
            .collect()
    } else {
        column.items.iter().map(|item| item.id.clone()).collect()
    }
}

/// 선택 방식 적용 (BR-C-07): 같은 열 안만. `order` = 표시 순서.
fn apply_selection(
    selection: &mut ColumnSelection,
    order: &[ItemId],
    item: &ItemId,
    mode: SelectMode,
) {
    let position: HashMap<&ItemId, usize> =
        order.iter().enumerate().map(|(i, id)| (id, i)).collect();
    match mode {
        SelectMode::Replace => *selection = single(item.clone()),
        SelectMode::Toggle => {
            if let Some(at) = selection.items.iter().position(|id| id == item) {
                selection.items.remove(at);
            } else {
                selection.items.push(item.clone());
                selection
                    .items
                    .sort_by_key(|id| position.get(id).copied().unwrap_or(usize::MAX));
            }
            selection.anchor = Some(item.clone());
            selection.focus = Some(item.clone());
        }
        SelectMode::Extend => {
            let anchor = selection
                .anchor
                .clone()
                .or_else(|| selection.focus.clone())
                .filter(|a| position.contains_key(a))
                .unwrap_or_else(|| item.clone());
            let (Some(&from), Some(&to)) = (position.get(&anchor), position.get(item)) else {
                *selection = single(item.clone());
                return;
            };
            let (low, high) = (from.min(to), from.max(to));
            selection.items = order[low..=high].to_vec();
            selection.anchor = Some(anchor);
            selection.focus = Some(item.clone());
        }
    }
}

// ---------- 보기 전환 (흐름 1, BR-C-16 ~ 18 · 52 · 55) ----------

/// 그래픽 장치 준비 (창당 1회, BR-C-55, LC-37): `PrepareGraphics` (화면 계층 알림 · 측정 지점) 뒤 실제 작업
/// `SubmitTask(Graphics)`. 결과 = `TaskFinished(Graphics)` 또는 `GraphicsReady`.
fn prepare_graphics(state: &mut WindowState, fx: &mut Vec<Effect>) {
    if state.graphics != GraphicsStatus::NotStarted {
        return;
    }
    state.graphics = GraphicsStatus::Preparing;
    fx.push(Effect::PrepareGraphics);
    submit(state, TaskKey::Graphics, TaskKind::PrepareGraphics, fx);
}

/// 칼럼뷰로 (BR-C-17): 뿌리 = pane 위치, 열 0 열거 (High), 기본 보기 숨김, 기본 보기 선택을 열 0 에서 선택
/// (열거가 끝나면 BR-C-05 적용).
pub(super) fn enter(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    let root = state.panes[index].location.clone();
    let mut model = ColumnModel::new(root.clone());
    let chosen: Vec<ItemId> = state
        .aux
        .view_selection
        .get(&pane)
        .map(|items| {
            items
                .iter()
                .filter(|id| root.is_parent_of(id))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if let Some(first) = chosen.first().cloned() {
        model.columns[0].selection = ColumnSelection {
            items: chosen,
            anchor: Some(first.clone()),
            focus: Some(first),
        };
    }
    let p = &mut state.panes[index];
    p.column = Some(model);
    p.nav.select_after = None;
    p.nav.pending = None;
    state.aux.view_location.insert(pane, root);
    fx.push(Effect::ShowDefaultView(pane, false));
    prepare_graphics(state, fx);
    enumerate(state, index, 0, Priority::High, false, fx);
}

/// 열 모델 버림 (열 작업 · 아이콘 요청 취소, 아이콘 조회 결과 · 감시 다시 열거 묶음 정리). 버린 모델을 돌려준다.
fn drop_model(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) -> Option<ColumnModel> {
    let pane = state.panes[index].id;
    let model = state.panes[index].column.take()?;
    for column in &model.columns {
        cancel(state, TaskKey::Column(pane, column.id), fx);
        state.aux.rescans.remove(&(pane, column.id));
    }
    cancel(state, TaskKey::Icons(pane), fx);
    state.panes[index].icons = IconLookups::default();
    Some(model)
}

/// 칼럼뷰에서 다른 보기로 (BR-C-18): 열 모델 버림, 기본 보기 보이기, 기본 보기가 다른 위치에 있으면 pane 위치로
/// 이동 (기록 변화 없음) 하고 도착 때 활성 열 선택을 선택, 같은 위치면 바로 선택. 보기 적용은 부르는 쪽.
pub(super) fn leave(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    let Some(model) = drop_model(state, index, fx) else {
        return;
    };
    let selection = model
        .active_column()
        .map(|c| c.selection.items.clone())
        .unwrap_or_default();
    fx.push(Effect::ShowDefaultView(pane, true));
    let here = state.panes[index].location.clone();
    let view_at = state.aux.view_location.remove(&pane);
    if view_at.is_some_and(|at| at.same_place(&here)) {
        if !selection.is_empty() {
            fx.push(Effect::SelectItems(pane, selection));
        }
    } else {
        if !selection.is_empty() {
            state.aux.view_select_after.insert(pane, selection);
        }
        start_navigation(state, index, here, NavKind::ReplaceCurrent, fx);
    }
}

/// 검색 결과 화면으로 가기 전 (BR-C-52): 열 모델을 버리고 기본 보기를 보인다 (보기 모드 값은 `Column` 유지,
/// 기본 보기는 자세히). 검색이 끝나 다른 위치에 도착하면 [`enter`].
pub(super) fn hide_for_search(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    if drop_model(state, index, fx).is_none() {
        return;
    }
    state.aux.view_location.remove(&pane);
    fx.push(Effect::ShowDefaultView(pane, true));
    fx.push(Effect::ApplyView(pane, state.panes[index].view.clone()));
}

/// 정렬 변경 (BR-C-21): 열린 열 모두 다시 정렬 (다시 열거 없음).
pub(super) fn resort(state: &mut WindowState, index: usize) {
    let sort = state.panes[index].view.sort.clone();
    if let Some(model) = model_mut(state, index) {
        for column in &mut model.columns {
            sort_items(&mut column.items, &sort);
        }
    }
}

// ---------- 열거 · 열 교체 (흐름 2, BR-C-05 · 06 · 19 · 23) ----------

/// 열 `k` 열거 제출. `rescan` = 감시 다시 열거 (`Ready` 유지, 묶음은 따로 모아 마지막에 교체), 아니면 새로
/// 불러오기 (`Loading`, 항목 비움). 같은 key 의 진행 중 작업은 세대로 대체된다.
fn enumerate(
    state: &mut WindowState,
    index: usize,
    k: usize,
    priority: Priority,
    rescan: bool,
    fx: &mut Vec<Effect>,
) {
    let pane = state.panes[index].id;
    let sort = state.panes[index].view.sort.clone();
    let Some(column) = model(state, index).and_then(|m| m.columns.get(k)) else {
        return;
    };
    let id = column.id;
    let kind = TaskKind::EnumerateColumn {
        folder: column.folder.clone(),
        sort,
    };
    let generation = submit_with(state, TaskKey::Column(pane, id), kind, priority, fx);
    if rescan {
        state.aux.rescans.insert((pane, id), Vec::new());
    } else {
        state.aux.rescans.remove(&(pane, id));
    }
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) else {
        return;
    };
    column.generation = generation;
    if rescan {
        column.rescan.pending = true;
    } else {
        column.items.clear();
        column.load = ColumnLoad::Loading { slow: false };
        column.rescan.pending = false;
    }
}

/// 열 `from` 부터 오른쪽을 닫는다 (작업 취소, BR-C-06).
fn close_from(state: &mut WindowState, index: usize, from: usize, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    let Some(model) = model_mut(state, index) else {
        return;
    };
    if from >= model.columns.len() {
        return;
    }
    let closed: Vec<ColumnId> = model.columns.drain(from..).map(|c| c.id).collect();
    for id in closed {
        cancel(state, TaskKey::Column(pane, id), fx);
        state.aux.rescans.remove(&(pane, id));
    }
}

/// 새 열을 오른쪽 끝에 붙이고 열거 (High).
fn push_column(state: &mut WindowState, index: usize, folder: Location, fx: &mut Vec<Effect>) {
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let id = model.issue_id();
    model
        .columns
        .push(Column::new(id, folder, model.default_width));
    let k = model.columns.len() - 1;
    enumerate(state, index, k, Priority::High, false, fx);
}

/// 열 `k` 의 선택에 맞춰 오른쪽 열을 맞춘다 (BR-C-05): 선택 = 다음 열 폴더 1개 = 그대로 (중지된 열이면 다시
/// 열거), 폴더 1개 = 다음 열을 그 폴더로 교체, 그 밖 (파일 · zip · 여러 · 없음 · 아직 모르는 항목) = 오른쪽 닫음.
/// 활성 열이 닫히면 남은 가장 오른쪽 열 활성 + 도착 (`ReplaceCurrent`, BR-C-49).
fn reconcile_right(state: &mut WindowState, index: usize, k: usize, fx: &mut Vec<Effect>) {
    let Some(model) = model(state, index) else {
        return;
    };
    let Some(column) = model.columns.get(k) else {
        return;
    };
    let mut open = None;
    if let [only] = column.selection.items.as_slice() {
        if let Some(next) = model.columns.get(k + 1)
            && next.folder.item_id() == Some(only)
        {
            if next.load == ColumnLoad::Stopped {
                enumerate(state, index, k + 1, Priority::High, false, fx);
            }
            return;
        }
        open = column
            .items
            .iter()
            .find(|item| item.id == *only && item.kind == ItemKind::Folder)
            .map(item_folder);
    }
    close_from(state, index, k + 1, fx);
    if let Some(folder) = open {
        push_column(state, index, folder, fx);
    }
    fix_active(state, index, fx);
}

/// 활성 열이 닫혔으면 남은 가장 오른쪽 열을 활성으로 (도착 = 현재 기록 항목 교체, BR-C-49).
fn fix_active(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let Some(model) = model_mut(state, index) else {
        return;
    };
    if model.active < model.columns.len() {
        return;
    }
    model.active = model.columns.len().saturating_sub(1);
    arrive(state, index, NavKind::ReplaceCurrent, fx);
}

/// 활성 열 변경 (BR-C-02 · 08): 바뀌면 사용자 이동 = 진행 중 `Pane` key 작업 취소 (BR-N-45) + 도착.
fn set_active(state: &mut WindowState, index: usize, k: usize, fx: &mut Vec<Effect>) {
    let Some(model) = model_mut(state, index) else {
        return;
    };
    if model.active == k || k >= model.columns.len() {
        return;
    }
    model.active = k;
    cancel_pane_task(state, index, fx);
    state.panes[index].nav.select_after = None;
    arrive(state, index, NavKind::Normal, fx);
}

/// 도착 (BR-C-14 · 15): pane 위치 = 활성 열 폴더. 위치가 같으면 기록 안 이동만 처리 (기록 목록 이동).
fn arrive(state: &mut WindowState, index: usize, kind: NavKind, fx: &mut Vec<Effect>) {
    let Some(folder) = model(state, index)
        .and_then(ColumnModel::active_column)
        .map(|c| c.folder.clone())
    else {
        return;
    };
    let p = &mut state.panes[index];
    if p.location.same_place(&folder) && !matches!(kind, NavKind::History(_)) {
        return;
    }
    p.nav.pending = Some(PendingNav {
        target: folder.clone(),
        kind,
    });
    p.nav.pending_started = false;
    arrive_at(state, index, folder, fx);
}

/// 열 묶음 결과 (흐름 2 · 9, BR-C-06 · 19 · 48 · 49). 세대가 다르면 버림 (작업 표가 이미 거름).
pub(super) fn batch(
    state: &mut WindowState,
    pane: PaneId,
    id: ColumnId,
    generation: Generation,
    outcome: TaskOutcome,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let sort = state.panes[index].view.sort.clone();
    let Some((k, column)) = model(state, index).and_then(|m| m.find(id)) else {
        return;
    };
    if column.generation != generation {
        return;
    }
    let key = (pane, id);
    let rescanning = state.aux.rescans.contains_key(&key);
    let (items, last, caps) = match outcome {
        TaskOutcome::ColumnItems { items, last, caps } => (items, last, caps),
        TaskOutcome::Items(items, last) => (items, last, None),
        TaskOutcome::Failed(error) => {
            state.aux.rescans.remove(&key);
            if let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) {
                if rescanning {
                    column.rescan.pending = false;
                } else {
                    column.items.clear();
                    column.load = if error.is_cancelled() {
                        ColumnLoad::Stopped
                    } else {
                        ColumnLoad::Failed(error.summary())
                    };
                }
            }
            return;
        }
        TaskOutcome::Cancelled => {
            state.aux.rescans.remove(&key);
            if let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) {
                if rescanning {
                    column.rescan.pending = false;
                } else {
                    column.items.clear();
                    column.load = ColumnLoad::Stopped;
                }
            }
            return;
        }
        _ => return,
    };
    // 감시 다시 열거 = 묶음을 모아 마지막에 교체 (`Ok`), 새로 불러오기 = 묶음마다 합침 (`Err`).
    let merged: Result<Vec<Item>, Vec<Item>> = if rescanning {
        state.aux.rescans.entry(key).or_default().extend(items);
        if !last {
            return;
        }
        let mut fresh = state.aux.rescans.remove(&key).unwrap_or_default();
        sort_items(&mut fresh, &sort);
        Ok(fresh)
    } else {
        Err(items)
    };
    let next_folder = model(state, index)
        .and_then(|m| m.columns.get(k + 1))
        .and_then(|c| c.folder.item_id().cloned());
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) else {
        return;
    };
    match merged {
        Ok(fresh) => {
            let old_items = std::mem::replace(&mut column.items, fresh);
            let old: Vec<ItemId> = old_items.iter().map(|item| item.id.clone()).collect();
            let selection = &column.selection;
            let referenced: HashSet<&ItemId> = selection
                .items
                .iter()
                .chain(selection.anchor.iter())
                .chain(selection.focus.iter())
                .chain(next_folder.iter())
                .collect();
            let renumbered = renumbered_items(&old_items, &column.items, &referenced);
            column.rescan.pending = false;
            column.load = ColumnLoad::Ready;
            if caps.is_some() {
                column.caps = caps;
            }
            if !renumbered.is_empty() {
                follow_renumbered(state, index, &renumbered);
            }
            let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) else {
                return;
            };
            prune_selection(column, &old, None);
        }
        Err(items) => {
            column.items.extend(items);
            sort_items(&mut column.items, &sort);
            if last {
                column.load = ColumnLoad::Ready;
                if caps.is_some() {
                    column.caps = caps;
                }
                prune_selection(column, &[], next_folder.as_ref());
            } else {
                column.load = ColumnLoad::Loading { slow: false };
            }
        }
    }
    reconcile_right(state, index, k, fx);
    resync_name(state, index, k);
}

/// 감시 다시 열거에서 식별자만 바뀐 항목 (D-U4-01): 파일 시스템 PIDL 에는 크기 · 수정 시각이 들어 있어 폴더 안
/// 파일이 바뀌면 그 폴더 항목의 `ItemId` 바이트가 달라진다. 이전 목록에 있던 식별자가 새 목록에 없고, 같은
/// 이름 (`match_name`) · 같은 종류인 새 항목이 정확히 1개이며 그 식별자가 이전 목록에 없으면 같은 항목으로 본다.
/// 대상 = 선택 · 기준 · 포커스 · 다음 열 폴더로 쓰는 항목 (`referenced`) 만: 나머지는 목록 교체로 충분하고, 열
/// 전체를 짝지으면 (부모 식별자가 바뀌어 모든 항목이 바뀐 경우) 짝마다 모델 전체를 바꿔 항목 수의 제곱이 된다.
/// 결과 = (이전 식별자, 새 식별자).
fn renumbered_items(
    old: &[Item],
    fresh: &[Item],
    referenced: &HashSet<&ItemId>,
) -> Vec<(ItemId, ItemId)> {
    if referenced.is_empty() {
        return Vec::new();
    }
    let old_ids: HashSet<&ItemId> = old.iter().map(|item| &item.id).collect();
    let fresh_ids: HashSet<&ItemId> = fresh.iter().map(|item| &item.id).collect();
    let mut by_name: HashMap<(&str, ItemKind), Vec<&ItemId>> = HashMap::new();
    for item in fresh.iter().filter(|item| !old_ids.contains(&item.id)) {
        by_name
            .entry((item.match_name(), item.kind))
            .or_default()
            .push(&item.id);
    }
    old.iter()
        .filter(|item| referenced.contains(&item.id) && !fresh_ids.contains(&item.id))
        .filter_map(|item| match by_name.get(&(item.match_name(), item.kind)) {
            Some(ids) if ids.len() == 1 => Some((item.id.clone(), ids[0].clone())),
            _ => None,
        })
        .collect()
}

/// 식별자만 바뀐 항목을 열 모델 전체에 반영 (D-U4-01): 열 폴더 · 선택 · 기준 · 포커스와 그 아래 열의 식별자 앞부분을
/// `rename_prefix` 로 바꾸고, pane 위치가 그 아래면 같이 바꾼다 (오른쪽 열 · 감시 유지).
fn follow_renumbered(state: &mut WindowState, index: usize, pairs: &[(ItemId, ItemId)]) {
    let Some(model) = model_mut(state, index) else {
        return;
    };
    for (from, to) in pairs {
        rename_prefix(model, from, to);
    }
    let p = &mut state.panes[index];
    if let Location::Item { id, .. } = &mut p.location {
        for (from, to) in pairs {
            if let Some(renamed) = crate::watch::renamed_location(id, from, to) {
                *id = renamed;
            }
        }
    }
    let memory = &mut state.aux.renumbered;
    memory.extend(pairs.iter().cloned());
    let excess = memory.len().saturating_sub(super::RENUMBER_MEMORY);
    memory.drain(..excess);
}

/// 알림 폴더를 최근 식별자 변경을 따라 지금 식별자로 (D-U4-01). 바뀐 적 없으면 그대로.
fn current_folder(state: &WindowState, folder: &Location) -> Location {
    let Location::Item { id, name } = folder else {
        return folder.clone();
    };
    let mut id = id.clone();
    for (from, to) in &state.aux.renumbered {
        if let Some(renamed) = crate::watch::renamed_location(&id, from, to) {
            id = renamed;
        }
    }
    Location::Item {
        id,
        name: name.clone(),
    }
}

/// 다음 열 폴더 이름이 비어 있으면 (재구성 경로) 이 열 항목의 표시 이름으로 채운다.
fn resync_name(state: &mut WindowState, index: usize, k: usize) {
    let active = model(state, index).map_or(0, |m| m.active);
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let Some((left, right)) = model.columns.split_at_mut_checked(k + 1) else {
        return;
    };
    let (Some(column), Some(next)) = (left.last(), right.first_mut()) else {
        return;
    };
    if let Location::Item { id, name } = &mut next.folder
        && name.is_empty()
        && let Some(item) = column.items.iter().find(|item| item.id == *id)
    {
        name.clone_from(&item.name);
        if k + 1 == active {
            let folder = next.folder.clone();
            let p = &mut state.panes[index];
            if p.location.same_place(&folder) {
                p.location = folder;
            }
        }
    }
}

/// 열거가 끝난 뒤 열에 없는 선택을 뺀다. 포커스가 사라지면 이전 목록 (`old`) 에서 그 뒤 (없으면 앞) 의 남은
/// 항목으로 (선택 없음, BR-C-43). `keep` = 첫 열거에서 빠져도 유지할 선택 (다음 열 폴더).
fn prune_selection(column: &mut Column, old: &[ItemId], keep: Option<&ItemId>) {
    let present: HashSet<&ItemId> = column.items.iter().map(|item| &item.id).collect();
    let stays = |id: &ItemId| present.contains(id) || keep == Some(id);
    let selection = &mut column.selection;
    selection.items.retain(|id| stays(id));
    if selection.anchor.as_ref().is_some_and(|a| !stays(a)) {
        selection.anchor = None;
    }
    if let Some(focus) = selection.focus.clone()
        && !stays(&focus)
    {
        selection.focus = old.iter().position(|id| *id == focus).and_then(|at| {
            old[at + 1..]
                .iter()
                .chain(old[..at].iter().rev())
                .find(|id| present.contains(id))
                .cloned()
        });
    }
}

// ---------- 선택 · 키 (흐름 2 · 4, BR-C-05 ~ 08 · 28 ~ 31) ----------

/// 행 클릭 · 선택 (BR-C-05 · 07 · 08): 그 열 활성 + 선택 + 오른쪽 열 맞춤. 열에 없는 항목 = 무시.
pub(super) fn select(
    state: &mut WindowState,
    pane: PaneId,
    k: usize,
    item: &ItemId,
    mode: SelectMode,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let known = model(state, index)
        .and_then(|m| m.columns.get(k))
        .is_some_and(|c| c.items.iter().any(|i| i.id == *item));
    if !known {
        return;
    }
    let order = visible_ids(state, index, k);
    if let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) {
        apply_selection(&mut column.selection, &order, item, mode);
    }
    set_active(state, index, k, fx);
    reconcile_right(state, index, k, fx);
}

/// 열 빈 공간 클릭 (BR-C-31): 그 열 선택 해제 + 활성 + 오른쪽 닫음.
pub(super) fn clear(state: &mut WindowState, pane: PaneId, k: usize, fx: &mut Vec<Effect>) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) else {
        return;
    };
    column.selection = ColumnSelection::default();
    set_active(state, index, k, fx);
    reconcile_right(state, index, k, fx);
}

/// 사각형 끌기 선택 (FR-61): 그 열 선택 = `items` (표시 순서, 열에 없는 항목 무시) + 활성 + 오른쪽 열 맞춤.
/// 기준 = 첫 항목, 초점 = 마지막 항목. 빈 목록 = 선택 해제.
pub(super) fn select_marquee(
    state: &mut WindowState,
    pane: PaneId,
    k: usize,
    items: &[ItemId],
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let order = visible_ids(state, index, k);
    let wanted: std::collections::HashSet<&ItemId> = items.iter().collect();
    let picked: Vec<ItemId> = order.into_iter().filter(|id| wanted.contains(id)).collect();
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k)) else {
        return;
    };
    column.selection = ColumnSelection {
        anchor: picked.first().cloned(),
        focus: picked.last().cloned(),
        items: picked,
    };
    set_active(state, index, k, fx);
    reconcile_right(state, index, k, fx);
}

/// 활성 열 전체 선택 (Ctrl+A, 표시 순서).
pub(super) fn select_all(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let active = model(state, index).map_or(0, |m| m.active);
    let order = visible_ids(state, index, active);
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(active)) else {
        return;
    };
    let focus = column
        .selection
        .focus
        .clone()
        .filter(|f| order.contains(f))
        .or_else(|| order.first().cloned());
    column.selection = ColumnSelection {
        anchor: order.first().cloned(),
        focus,
        items: order,
    };
    reconcile_right(state, index, active, fx);
}

/// 활성 열 이동 키 (BR-C-28): ↑ ↓ Home End PgUp PgDn = 활성 열 안 선택 이동 (`extend` = 범위), → = 선택한
/// 폴더 · zip 열로 들어감, ← = 상위 열 (열 0 이면 뿌리의 상위, BR-C-13).
pub(super) fn move_key(
    state: &mut WindowState,
    pane: PaneId,
    mv: ColumnMove,
    extend: bool,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let active = model(state, index).map_or(0, |m| m.active);
    match mv {
        ColumnMove::Left => {
            if active > 0 {
                set_active(state, index, active - 1, fx);
            } else {
                cancel_pane_task(state, index, fx);
                state.panes[index].nav.select_after = None;
                go_up_root(state, index, fx);
            }
        }
        ColumnMove::Right => enter_right(state, index, fx),
        _ => {
            let order = visible_ids(state, index, active);
            let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(active))
            else {
                return;
            };
            let Some(last) = order.len().checked_sub(1) else {
                return;
            };
            let current = column
                .selection
                .focus
                .as_ref()
                .or(column.selection.items.last())
                .and_then(|f| order.iter().position(|id| id == f));
            let next = match (mv, current) {
                (ColumnMove::End, _) => last,
                (ColumnMove::Up, Some(i)) => i.saturating_sub(1),
                (ColumnMove::Down, Some(i)) => (i + 1).min(last),
                (ColumnMove::PageUp(rows), Some(i)) => i.saturating_sub(rows.max(1)),
                (ColumnMove::PageDown(rows), Some(i)) => (i + rows.max(1)).min(last),
                _ => 0,
            };
            let mode = if extend {
                SelectMode::Extend
            } else {
                SelectMode::Replace
            };
            apply_selection(&mut column.selection, &order, &order[next], mode);
            reconcile_right(state, index, active, fx);
        }
    }
}

/// → (BR-C-28): 활성 열 선택이 폴더 · zip 1개면 그 열 (zip 이면 이때 만듦) 로 들어가 활성 + 도착. 들어간 열에
/// 선택이 없고 항목이 있으면 첫 항목 선택 (빈 열 · 불러오는 중 = 열만 활성). 그 밖 = 변화 없음.
fn enter_right(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let Some(model_ref) = model(state, index) else {
        return;
    };
    let active = model_ref.active;
    let Some(column) = model_ref.columns.get(active) else {
        return;
    };
    let [only] = column.selection.items.as_slice() else {
        return;
    };
    let Some(item) = column
        .items
        .iter()
        .find(|item| item.id == *only && item.kind != ItemKind::File)
    else {
        return;
    };
    let folder = item_folder(item);
    let opened = model_ref
        .columns
        .get(active + 1)
        .is_some_and(|next| next.folder.same_place(&folder));
    if !opened {
        close_from(state, index, active + 1, fx);
        push_column(state, index, folder, fx);
    }
    set_active(state, index, active + 1, fx);
    let Some(next) = model_mut(state, index).and_then(|m| m.columns.get_mut(active + 1)) else {
        return;
    };
    if next.selection.items.is_empty()
        && let Some(first) = next.items.first()
    {
        next.selection = single(first.id.clone());
        reconcile_right(state, index, active + 1, fx);
    }
}

/// Enter · 두 번 클릭 (BR-C-29): 파일 = 기본 동사 실행 (선택에 든 항목이면 선택 전체, 고유 `Open(n)` 작업),
/// 폴더 · zip = 그 항목만 선택된 열에서 → 와 같음.
pub(super) fn open(
    state: &mut WindowState,
    pane: PaneId,
    k: usize,
    item: &ItemId,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let Some(column) = model(state, index).and_then(|m| m.columns.get(k)) else {
        return;
    };
    let Some(kind) = column.items.iter().find(|i| i.id == *item).map(|i| i.kind) else {
        return;
    };
    if kind == ItemKind::File {
        let items = if column.selection.items.contains(item) {
            column.selection.items.clone()
        } else {
            vec![item.clone()]
        };
        let key = state.tasks.new_open_key();
        submit(state, key, TaskKind::OpenItems(items), fx);
        return;
    }
    if let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(k))
        && column.selection.items != [item.clone()]
    {
        column.selection = single(item.clone());
    }
    set_active(state, index, k, fx);
    reconcile_right(state, index, k, fx);
    enter_right(state, index, fx);
}

/// 입력 검색 글자 (BR-C-30): 활성 열 (필터 적용 목록) 에서 `type_ahead` → 찾으면 그 항목만 선택 + 오른쪽 맞춤.
pub(super) fn type_ahead_key(
    state: &mut WindowState,
    pane: PaneId,
    ch: char,
    now: std::time::Instant,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let p = &state.panes[index];
    let Some(model) = p.column.as_ref() else {
        return;
    };
    let active = model.active;
    let Some(column) = model.columns.get(active) else {
        return;
    };
    let (found, next): (Option<ItemId>, TypeAhead) = if p.filter.text.is_empty() {
        type_ahead(column, &model.type_ahead, ch, now)
    } else {
        let mut view = Column::new(column.id, column.folder.clone(), column.width);
        view.items = filter_items(&column.items, &p.filter.text)
            .into_iter()
            .map(|i| column.items[i].clone())
            .collect();
        type_ahead(&view, &model.type_ahead, ch, now)
    };
    let Some(model) = model_mut(state, index) else {
        return;
    };
    model.type_ahead = next;
    if let Some(item) = found {
        model.columns[active].selection = single(item);
        reconcile_right(state, index, active, fx);
    }
}

/// 열 너비 (BR-C-24, 속성 P-09): 범위 맞춤. 열 + `all` = 모든 열 + 새 열 기본 너비, 미리보기 열 = 그 너비만.
pub(super) fn resize(
    state: &mut WindowState,
    pane: PaneId,
    target: ColumnRef,
    width: u32,
    all: bool,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let Some(model) = model_mut(state, index) else {
        return;
    };
    match target {
        ColumnRef::Preview => {
            model.preview_width = width.clamp(PREVIEW_WIDTH_RANGE.0, PREVIEW_WIDTH_RANGE.1);
        }
        ColumnRef::Index(k) => {
            let width = width.clamp(COLUMN_WIDTH_RANGE.0, COLUMN_WIDTH_RANGE.1);
            if all {
                model.default_width = width;
                model.columns.iter_mut().for_each(|c| c.width = width);
            } else if let Some(column) = model.columns.get_mut(k) {
                column.width = width;
            }
        }
    }
}

/// 이름 필터 변경 뒤 (BR-C-53): 활성 열에서 숨은 선택 항목을 빼고 오른쪽 열을 맞춘다.
pub(super) fn filter_applied(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let Some(active) = model(state, index).map(|m| m.active) else {
        return;
    };
    let visible: HashSet<ItemId> = visible_ids(state, index, active).into_iter().collect();
    let Some(column) = model_mut(state, index).and_then(|m| m.columns.get_mut(active)) else {
        return;
    };
    let before = column.selection.items.len();
    column.selection.items.retain(|id| visible.contains(id));
    if column.selection.items.len() != before {
        reconcile_right(state, index, active, fx);
    }
}

/// 조작 뒤 결과 항목 선택 (BR-C-42, U3 `SelectItems`): 활성 열 폴더가 항목의 상위일 때 그 열 선택으로.
pub(super) fn select_items(
    state: &mut WindowState,
    index: usize,
    items: &[ItemId],
    fx: &mut Vec<Effect>,
) {
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let active = model.active;
    let Some(column) = model.columns.get_mut(active) else {
        return;
    };
    let chosen: Vec<ItemId> = items
        .iter()
        .filter(|id| column.folder.is_parent_of(id))
        .cloned()
        .collect();
    let Some(first) = chosen.first().cloned() else {
        return;
    };
    column.selection = ColumnSelection {
        items: chosen,
        anchor: Some(first.clone()),
        focus: Some(first),
    };
    reconcile_right(state, index, active, fx);
}

// ---------- 바깥 이동 · 위로 (흐름 5, BR-C-09 ~ 15) ----------

/// 바깥 이동 (`start_navigation` 이 칼럼뷰 pane 이면 부름, BR-C-10 ~ 12): `plan_navigation` 적용 → 도착 (기록
/// 방식 `kind`). `nav.select_after` (주소창 파일 · 파일 위치 열기) 는 대상 열에서 선택 (BR-C-11).
pub(super) fn navigate(
    state: &mut WindowState,
    index: usize,
    target: Location,
    kind: NavKind,
    fx: &mut Vec<Effect>,
) {
    let select = state.panes[index]
        .nav
        .select_after
        .take()
        .filter(|item| target.is_parent_of(item));
    let Some(model_ref) = model(state, index) else {
        return;
    };
    match plan_navigation(model_ref, &target) {
        ColumnNav::Activate(j) => {
            let Some(model) = model_mut(state, index) else {
                return;
            };
            model.active = j;
            if let Location::Item { name, .. } = &mut model.columns[j].folder
                && name.is_empty()
            {
                *name = target.display_name().to_owned();
            }
        }
        ColumnNav::Rebuild { keep, path } => rebuild(state, index, keep, &path, fx),
        ColumnNav::Reroot(root) => reroot(state, index, root, fx),
    }
    if let Some(item) = select
        && let Some(model) = model_mut(state, index)
    {
        let active = model.active;
        model.columns[active].selection = single(item);
        reconcile_right(state, index, active, fx);
    }
    arrive(state, index, kind, fx);
}

/// 재구성 (BR-C-12 (2)): 앞 `keep` 개 열 유지, 나머지 경로 폴더마다 열 (다음 경로 폴더 선택), 대상 열 활성.
/// 열거 = 대상 열 먼저 (High), 그 위 새 열 (Low).
fn rebuild(
    state: &mut WindowState,
    index: usize,
    keep: usize,
    path: &[Location],
    fx: &mut Vec<Effect>,
) {
    close_from(state, index, keep, fx);
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let ids: Vec<Option<ItemId>> = path.iter().map(|l| l.item_id().cloned()).collect();
    if let (Some(parent), Some(Some(first))) = (keep.checked_sub(1), ids.first()) {
        model.columns[parent].selection = single(first.clone());
    }
    for (n, folder) in path.iter().enumerate() {
        let id = model.issue_id();
        let mut column = Column::new(id, folder.clone(), model.default_width);
        if let Some(Some(next)) = ids.get(n + 1) {
            column.selection = single(next.clone());
        }
        model.columns.push(column);
    }
    let last = model.columns.len() - 1;
    model.active = last;
    enumerate(state, index, last, Priority::High, false, fx);
    for k in keep..last {
        enumerate(state, index, k, Priority::Low, false, fx);
    }
}

/// 새 뿌리 (BR-C-12 (3)): 열 1개 = `root` (새 열 번호, 너비 값 유지).
fn reroot(state: &mut WindowState, index: usize, root: Location, fx: &mut Vec<Effect>) {
    close_from(state, index, 0, fx);
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let id = model.issue_id();
    model.columns = vec![Column::new(id, root.clone(), model.default_width)];
    model.root = root;
    model.active = 0;
    model.type_ahead = TypeAhead::default();
    enumerate(state, index, 0, Priority::High, false, fx);
}

/// 위로 (Alt+↑ · 명령 모음, BR-C-13): 활성 열 > 0 = 상위 열 활성 (기록 추가), 열 0 = 뿌리의 상위.
pub(super) fn go_up(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    cancel_pane_task(state, index, fx);
    state.panes[index].nav.select_after = None;
    let Some(model) = model(state, index) else {
        return;
    };
    if model.active > 0 {
        let target = model.columns[model.active - 1].folder.clone();
        start_navigation(state, index, target, NavKind::Normal, fx);
    } else {
        go_up_root(state, index, fx);
    }
}

/// 뿌리의 상위 (BR-C-13, BR-N-15): 새 열 0 = 상위 (이전 뿌리 선택), 기존 열은 오른쪽으로 한 칸 (작업 그대로,
/// key = 열 번호), 활성 0 + 도착. 바탕 화면 = 변화 없음. 뿌리가 내 PC (`ThisPc`, 식별자 없음) = 상위로 새 뿌리.
fn go_up_root(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &state.panes[index];
    let Some(model) = p.column.as_ref() else {
        return;
    };
    let Some(parent) = p.parent_of(&model.root) else {
        return;
    };
    match model.root.item_id().cloned() {
        None => reroot(state, index, parent, fx),
        Some(root_id) => {
            let Some(model) = model_mut(state, index) else {
                return;
            };
            let id = model.issue_id();
            let mut column = Column::new(id, parent.clone(), model.default_width);
            column.selection = single(root_id);
            model.columns.insert(0, column);
            model.root = parent;
            model.active = 0;
            enumerate(state, index, 0, Priority::High, false, fx);
        }
    }
    arrive(state, index, NavKind::Normal, fx);
}

/// 현재 폴더 (또는 상위) 이름 변경 따라가기 (BR-C-50, U2 `LocationRenamed`): 같은 상위 안 이름 변경이면 열 식별자를
/// `rename_prefix` 로 바꾸고 (열 · 선택 유지) 기록 교체 도착. 칼럼뷰가 아니거나 이동 (상위가 다름) 이면 `false`
/// (부르는 쪽이 바깥 이동으로 처리).
pub(super) fn follow_rename(
    state: &mut WindowState,
    index: usize,
    location: &Location,
    fx: &mut Vec<Effect>,
) -> bool {
    let p = &state.panes[index];
    if p.column.is_none() {
        return false;
    }
    let (Some(old), Some(new)) = (p.location.item_id(), location.item_id()) else {
        return false;
    };
    let Some((from, to)) = rename_pair(old, new) else {
        return false;
    };
    if from.parent() != to.parent() {
        return false;
    }
    let Some(model) = model_mut(state, index) else {
        return false;
    };
    rename_prefix(model, &from, &to);
    let active = model.active;
    if model.columns[active].folder.same_place(location) {
        model.columns[active].folder = location.clone();
    }
    if model.root.same_place(location) {
        model.root = location.clone();
    }
    arrive(state, index, NavKind::ReplaceCurrent, fx);
    true
}

/// 이름이 바뀐 앞부분: 옛 · 새 식별자의 같은 끝 구간을 뗀 나머지 (`from`, `to`). 못 정하면 `None`.
fn rename_pair(old: &ItemId, new: &ItemId) -> Option<(ItemId, ItemId)> {
    let a = old.segments()?;
    let b = new.segments()?;
    let common = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (keep_a, keep_b) = (a.len().checked_sub(common)?, b.len().checked_sub(common)?);
    if keep_a == 0 || keep_b == 0 {
        return None;
    }
    let from = ItemId::from_segments(a[..keep_a].iter().copied())?;
    let to = ItemId::from_segments(b[..keep_b].iter().copied())?;
    Some((from, to))
}

// ---------- 감시 · 다시 열거 · 중지 (흐름 9, BR-C-48 ~ 54) ----------

/// 열 다시 열거 (BR-C-48): `Ready` = 감시 다시 열거 (`priority`), 불러오는 중 = 처음부터 다시 (High), 실패 =
/// 다시 불러오기 (`priority`), 중지 = 그대로 (다시 선택하면 열거).
fn rescan(
    state: &mut WindowState,
    index: usize,
    k: usize,
    priority: Priority,
    fx: &mut Vec<Effect>,
) {
    let Some(load) = model(state, index)
        .and_then(|m| m.columns.get(k))
        .map(|c| c.load.clone())
    else {
        return;
    };
    match load {
        ColumnLoad::Ready => enumerate(state, index, k, priority, true, fx),
        ColumnLoad::Loading { .. } => enumerate(state, index, k, Priority::High, false, fx),
        ColumnLoad::Failed(_) => enumerate(state, index, k, priority, false, fx),
        ColumnLoad::Stopped => {}
    }
}

/// 모든 열 다시 열거 (표시 옵션 변경 BR-C-20 · 새로 고침).
pub(super) fn rescan_all(
    state: &mut WindowState,
    index: usize,
    priority: Priority,
    fx: &mut Vec<Effect>,
) {
    let count = model(state, index).map_or(0, |m| m.columns.len());
    for k in 0..count {
        rescan(state, index, k, priority, fx);
    }
}

/// 새로 고침 (F5, 칼럼뷰): 모든 열 다시 열거 (High), 중지된 열도 다시.
pub(super) fn refresh(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let count = model(state, index).map_or(0, |m| m.columns.len());
    for k in 0..count {
        let stopped = model(state, index)
            .and_then(|m| m.columns.get(k))
            .is_some_and(|c| c.load == ColumnLoad::Stopped);
        if stopped {
            enumerate(state, index, k, Priority::High, false, fx);
        } else {
            rescan(state, index, k, Priority::High, fx);
        }
    }
}

/// 열 폴더 변경 알림 (BR-C-48, 폴더별 500 ms 묶음 · 간격은 화면 계층): 그 폴더 열만 다시 열거 (Low).
pub(super) fn changed(
    state: &mut WindowState,
    pane: PaneId,
    folder: &Location,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = column_pane(state, pane) else {
        return;
    };
    let folder = &current_folder(state, folder);
    let matching: Vec<usize> = model(state, index)
        .map(|m| {
            m.columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.folder.same_place(folder))
                .map(|(k, _)| k)
                .collect()
        })
        .unwrap_or_default();
    for k in matching {
        rescan(state, index, k, Priority::Low, fx);
    }
}

/// 중지 (BR-C-54): 불러오는 중인 모든 열의 열거 취소 → `Stopped` (빈 열), 감시 다시 열거도 취소 (`Ready` 유지).
pub(super) fn stop(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    let Some(model) = model_mut(state, index) else {
        return;
    };
    let mut stopped = Vec::new();
    for column in &mut model.columns {
        if matches!(column.load, ColumnLoad::Loading { .. }) {
            column.load = ColumnLoad::Stopped;
            column.items.clear();
            stopped.push(column.id);
        } else if column.rescan.pending {
            column.rescan.pending = false;
            stopped.push(column.id);
        }
    }
    for id in stopped {
        state.aux.rescans.remove(&(pane, id));
        cancel(state, TaskKey::Column(pane, id), fx);
    }
}

/// 감시 집합이 바뀌었으면 `WatchFolders` (BR-C-48, LC-36). 이름만 바뀐 것은 변화 아님.
pub(super) fn sync_watch(state: &mut WindowState, fx: &mut Vec<Effect>) {
    let set = column_watch_set(state);
    let same = set.len() == state.aux.watch_set.len()
        && set
            .iter()
            .zip(&state.aux.watch_set)
            .all(|(a, b)| a.same_place(b));
    if !same {
        state.aux.watch_set.clone_from(&set);
        fx.push(Effect::WatchFolders(set));
    }
}

/// 폴더 열 상한 (FR-45, U11): 열이 [`MAX_FOLDER_COLUMNS`] 를 넘으면 맨 왼쪽 열부터 버리고 뿌리를 그 다음 열로
/// 내린다. 활성 열과 그 오른쪽은 버리지 않는다 (위로 이동으로 왼쪽에 열이 붙은 경우 = 그대로 둠). pane 위치 ·
/// 기록 · 선택은 바뀌지 않는다 (위치 = 활성 열 폴더). `reduce` 끝에서 한 번 부른다 (열 번호가 도중에 밀리지 않게).
pub(super) fn trim_all(state: &mut WindowState, fx: &mut Vec<Effect>) {
    for index in 0..state.panes.len() {
        let pane = state.panes[index].id;
        let Some(model) = state.panes[index].column.as_mut() else {
            continue;
        };
        let excess = model
            .columns
            .len()
            .saturating_sub(MAX_FOLDER_COLUMNS)
            .min(model.active);
        if excess == 0 {
            continue;
        }
        let dropped: Vec<ColumnId> = model.columns.drain(..excess).map(|c| c.id).collect();
        model.active -= excess;
        model.root = model.columns[0].folder.clone();
        for id in dropped {
            cancel(state, TaskKey::Column(pane, id), fx);
            state.aux.rescans.remove(&(pane, id));
        }
    }
}
