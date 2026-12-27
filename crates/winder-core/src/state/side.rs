//! 미리보기 · 세부 정보 · 오른쪽 패널 상태 기계 (C-25 · C-26 · LC-40 · LC-44, U4 business-logic-model 3 · 10절,
//! BR-C-33 ~ 41).
//!
//! 처리기 자리 (`preview_slot`) 는 창당 1개. 대상 = 활성 pane: 칼럼뷰 = `preview_target` (파일 1개), 기본 보기
//! = 미리보기 창이 켜졌을 때 기본 보기 선택 1개 (`DefaultViewSelection`, 종류를 모르므로 폴더도 대상 → 처리기
//! 없음 = 아이콘 · 정보). 자리 · 대상이 바뀌면 이전 처리기 해제 → 정보 작업 대체 → 150 ms 머묾 → 로딩 →
//! 결과 · 시간 감시 (5 s 취소 · 1 s 버림 · 버린 수 > 2 끔). 늦은 결과 = 지금 자리 · 대상이 아니면 버림.

use std::time::Instant;

use super::{Effect, ItemId, PaneId, TaskKey, TaskKind, TaskOutcome, WindowState, cancel, submit};
use crate::column::{PreviewTarget, preview_target};
use crate::preview::{
    DEFAULT_SIDE_WIDTH, DetailsTarget, PreviewOutcome, PreviewPhase, PreviewSlot, PreviewWatch,
    SidePanel, THUMBNAIL_MAX_PX, WatchStep, preview_slot, preview_watch,
};
use crate::state::DEFAULT_DPI;

/// 시간 감시로 버린 처리기 호출의 요약 (진단 문맥, 화면 표시는 "미리 볼 수 없습니다").
const TIMEOUT_SUMMARY: &str = "preview handler timed out";

/// 미리보기 대상 (활성 pane, 파일 1개).
fn preview_goal(state: &WindowState) -> Option<(PaneId, ItemId)> {
    let p = state.active_pane()?;
    if let Some(model) = &p.column {
        // 여러 항목 선택은 대상이 아님: 합계 계산 없이 바로 거름 (모든 명령 뒤 부르므로).
        if model
            .columns
            .last()
            .is_none_or(|c| c.selection.items.len() != 1)
        {
            return None;
        }
        return match preview_target(model) {
            PreviewTarget::File(item) => Some((p.id, item)),
            _ => None,
        };
    }
    if state.side_panel != SidePanel::Preview {
        return None;
    }
    match state.aux.view_selection.get(&p.id).map(Vec::as_slice) {
        Some([only]) => Some((p.id, only.clone())),
        _ => None,
    }
}

/// 세부 정보 대상 (세부 정보 창이 켜졌을 때만, BR-C-41): 활성 pane 선택 (칼럼뷰 = 활성 열 선택), 없으면 현재 폴더.
fn details_goal(state: &WindowState) -> Option<DetailsTarget> {
    if state.side_panel != SidePanel::Details {
        return None;
    }
    let p = state.active_pane()?;
    let selection = match &p.column {
        Some(model) => model
            .active_column()
            .map(|c| c.selection.items.clone())
            .unwrap_or_default(),
        None => state
            .aux
            .view_selection
            .get(&p.id)
            .cloned()
            .unwrap_or_default(),
    };
    Some(if selection.is_empty() {
        DetailsTarget::Folder(p.location.clone())
    } else {
        DetailsTarget::Items(selection)
    })
}

/// 썸네일 장변 픽셀 (자리 폭 DIP x 배율, 최대 [`THUMBNAIL_MAX_PX`]).
fn thumbnail_px(state: &WindowState, slot: PreviewSlot, pane: PaneId) -> u32 {
    let width = match slot {
        PreviewSlot::SidePanel => state.side_width,
        _ => state
            .pane(pane)
            .and_then(|p| p.column.as_ref())
            .map_or(DEFAULT_SIDE_WIDTH, |m| m.preview_width),
    };
    let px = u64::from(width) * u64::from(state.dpi.max(1)) / u64::from(DEFAULT_DPI);
    u32::try_from(px.min(u64::from(THUMBNAIL_MAX_PX))).unwrap_or(THUMBNAIL_MAX_PX)
}

/// 모든 명령 뒤 (BR-C-34 · 35 · 39 · 40): 자리 · 대상이 바뀌면 이전 처리기 해제, 대상이 바뀌면 정보 작업 대체
/// (`PreviewInfo(pane)`, Low), 새 대상이 있고 자리가 있으면 머묾 시작. 세부 정보 대상이 바뀌면 `Details` 대체.
pub(super) fn update(state: &mut WindowState, fx: &mut Vec<Effect>) {
    let slot = preview_slot(state);
    let target = preview_goal(state);
    let old_slot = state.aux.preview.slot;
    let old_target = state.aux.preview.target.clone();
    if slot != old_slot || target != old_target {
        if state.preview.phase != PreviewPhase::Idle && old_slot != PreviewSlot::Nowhere {
            fx.push(Effect::UnloadPreview(old_slot));
        }
        state.preview.phase = PreviewPhase::Idle;
        state.preview.watch = None;
        if target != old_target {
            state.preview.info = None;
            if let Some((old_pane, _)) = &old_target
                && target.as_ref().is_none_or(|(pane, _)| pane != old_pane)
            {
                cancel(state, TaskKey::PreviewInfo(*old_pane), fx);
            }
            if let Some((pane, item)) = &target {
                let kind = TaskKind::LoadPreviewInfo {
                    item: item.clone(),
                    thumbnail_px: thumbnail_px(state, slot, *pane),
                };
                submit(state, TaskKey::PreviewInfo(*pane), kind, fx);
            }
        }
        if let Some((_, item)) = &target
            && slot != PreviewSlot::Nowhere
            && !state.preview_disabled
        {
            state.preview.phase = PreviewPhase::Settling(item.clone());
            fx.push(Effect::SchedulePreview(slot, item.clone()));
        }
        state.aux.preview.slot = slot;
        state.aux.preview.target = target;
    }
    let details = details_goal(state);
    if details != state.aux.preview.details {
        state.preview.details = None;
        match &details {
            Some(target) => submit(
                state,
                TaskKey::Details,
                TaskKind::LoadDetails(target.clone()),
                fx,
            ),
            None => cancel(state, TaskKey::Details, fx),
        }
        state.aux.preview.details = details;
    }
}

/// 지금 자리 · 대상의 처리기 단계 항목인지 (늦은 결과 판정, BR-C-35).
fn is_current(state: &WindowState, slot: PreviewSlot, item: &ItemId) -> bool {
    state.aux.preview.slot == slot
        && state
            .aux
            .preview
            .target
            .as_ref()
            .is_some_and(|(_, target)| target == item)
}

/// 150 ms 머묾 (BR-C-34): 아직 같은 대상이면 처리기 로딩.
pub(super) fn settled(
    state: &mut WindowState,
    slot: PreviewSlot,
    item: &ItemId,
    fx: &mut Vec<Effect>,
) {
    if !is_current(state, slot, item)
        || state.preview_disabled
        || state.preview.phase != PreviewPhase::Settling(item.clone())
    {
        return;
    }
    state.preview.phase = PreviewPhase::Loading(item.clone());
    state.preview.watch = None;
    fx.push(Effect::LoadPreview(slot, item.clone()));
}

/// 미리보기 스레드 결과 (BR-C-34 ~ 36): 지금 자리 · 대상의 로딩 · 표시 중일 때만 반영.
pub(super) fn reported(
    state: &mut WindowState,
    slot: PreviewSlot,
    item: &ItemId,
    outcome: PreviewOutcome,
) {
    let active = matches!(
        &state.preview.phase,
        PreviewPhase::Loading(x) | PreviewPhase::Shown(x) if x == item
    );
    // 시간 초과 실패를 이미 표시하고 취소를 보낸 호출이 돌아옴 = 스레드는 살아 있으니 버리지 않는다 (D-U4-03).
    // 늦게라도 표시됐으면 표시로, 그 밖 결과는 시간 초과 실패 그대로.
    if is_current(state, slot, item) && cancelled_for(state, item) {
        state.preview.watch = None;
        if outcome == PreviewOutcome::Shown {
            state.preview.phase = PreviewPhase::Shown(item.clone());
        }
        return;
    }
    if !is_current(state, slot, item) || !active {
        return;
    }
    state.preview.phase = match outcome {
        PreviewOutcome::Shown => PreviewPhase::Shown(item.clone()),
        PreviewOutcome::NoHandler => PreviewPhase::NoHandler(item.clone()),
        PreviewOutcome::Failed(summary) => PreviewPhase::Failed(item.clone(), summary),
        PreviewOutcome::Unloaded => return,
    };
    state.preview.watch = None;
}

/// 처리기 시간 감시 타이머 (LC-40). 로딩 중 첫 타이머 = 시작 시각 기록 (화면 계층은 `LoadPreview` 실행 직후
/// 1회, 이후 5 s · 6 s 에 보냄). 판정 = [`preview_watch`].
pub(super) fn timer(
    state: &mut WindowState,
    slot: PreviewSlot,
    item: &ItemId,
    now: Instant,
    fx: &mut Vec<Effect>,
) {
    let loading = state.preview.phase == PreviewPhase::Loading(item.clone());
    if !is_current(state, slot, item) || !(loading || cancelled_for(state, item)) {
        return;
    }
    let abandoned = state.aux.preview.abandoned;
    let watch = state.preview.watch.get_or_insert(PreviewWatch {
        started_at: now,
        cancel_sent: false,
        abandoned,
    });
    match preview_watch(watch, now) {
        WatchStep::Wait => {}
        WatchStep::CancelCall => {
            // 5 s = 시간 초과 실패를 바로 표시 (NFR-08 5 s ± 0.5 s, D-U4-03). 스레드 버림 판정은 1 s 뒤 그대로.
            watch.cancel_sent = true;
            state.preview.phase = PreviewPhase::Failed(item.clone(), TIMEOUT_SUMMARY.to_owned());
            fx.push(Effect::CancelPreviewCall);
        }
        step @ (WatchStep::Abandon | WatchStep::Disable) => {
            state.aux.preview.abandoned = abandoned.saturating_add(1);
            state.preview.watch = None;
            state.preview.phase = PreviewPhase::Failed(item.clone(), TIMEOUT_SUMMARY.to_owned());
            fx.push(Effect::AbandonPreviewThread);
            if step == WatchStep::Disable {
                state.preview_disabled = true;
            }
        }
    }
}

/// 그 항목의 처리기 호출이 시간 초과로 취소를 보냈고 아직 돌아오지 않음 (실패 표시 중, 버림 판정 대기).
fn cancelled_for(state: &WindowState, item: &ItemId) -> bool {
    matches!(&state.preview.phase, PreviewPhase::Failed(x, _) if x == item)
        && state.preview.watch.as_ref().is_some_and(|w| w.cancel_sent)
}

/// 처리기 미리보기 끔 (창 단위, LC-40): 진행 중 · 표시 중 처리기 해제, 이후 썸네일 · 정보만.
pub(super) fn disable(state: &mut WindowState, fx: &mut Vec<Effect>) {
    state.preview_disabled = true;
    let slot = state.aux.preview.slot;
    if state.preview.phase != PreviewPhase::Idle && slot != PreviewSlot::Nowhere {
        fx.push(Effect::UnloadPreview(slot));
    }
    state.preview.phase = PreviewPhase::Idle;
    state.preview.watch = None;
}

/// 미리보기 정보 결과 (BR-C-34): 지금 대상 것만.
pub(super) fn info_finished(state: &mut WindowState, pane: PaneId, outcome: TaskOutcome) {
    if let TaskOutcome::PreviewInfo(info) = outcome
        && state
            .aux
            .preview
            .target
            .as_ref()
            .is_some_and(|(p, item)| *p == pane && *item == info.item)
    {
        state.preview.info = Some(*info);
        state.preview.info_serial += 1;
    }
}

/// 세부 정보 결과 (BR-C-41): 지금 대상 것만.
pub(super) fn details_finished(state: &mut WindowState, outcome: TaskOutcome) {
    if let TaskOutcome::Details(result) = outcome
        && state.aux.preview.details.as_ref() == Some(&result.target)
    {
        state.preview.details = Some(result);
    }
}
