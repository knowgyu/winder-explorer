//! 칼럼뷰 그리기 (LC-38 ColumnRenderer, U4 계획 Step C13, BR-C-04 · 22 · 23 · 33 · 34 · 37 · 55 ~ 57).
//!
//! - 그리기 대상이 없으면 (장치 준비 전 · 다시 준비 중) 테마 배경색만 GDI 로 칠한다 (BR-C-55)
//! - 보이는 열만 (`Strip::visible_columns`), 열마다 보이는 행만 (`rows::visible_rows`), 글자 배치는 열마다 보이는
//!   행 ± 1화면만 보관 (LC-09 확장). 가로 스크롤 = 그리기 원점 이동 (배치 다시 만들지 않음)
//! - 행 = 작은 아이콘 + 이름 (넘치면 말줄임) + 폴더 화살표. 선택 강조: 활성 열 = 강조색, 그 밖 열 (경로) = 흐린
//!   회색 (팔레트 `separator`). 열 상태 문구 (`ColumnState*`, BR-C-23). 열 오른쪽 경계선 · 세로 스크롤 손잡이
//! - 미리보기 열 (BR-C-33 · 34 · 37): 큰 미리보기 칸 (처리기가 보이는 중이면 비움, 아니면 썸네일 → 큰 아이콘) +
//!   이름 · 크기 · 종류 · 수정한 날짜, 여러 항목 = 개수 + 파일 합계 크기
//! - 그린 뒤 측정 지점 (`column_measure::point`: 열마다 첫 그리기 `ColumnPainted`, 끝까지 스크롤 `ScrollEndPainted`)
//! - 장치 손실: 스왑 체인 경로 = 그리기 대상을 떼고 다시 준비 (`app/column_ui.rs` `device_lost`), 대체 경로 = 다음
//!   그리기에서 다시 만듦 (BR-F-74)
//!
//! 색 = 팔레트만 (BR-F-63), 문구 = Strings 만 (BR-C-59).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use winder_core::column::{ColumnLoad, PreviewTarget, preview_target};
use winder_core::preview::{PreviewPhase, PreviewSlot, preview_slot};
use winder_core::state::{Command, IconState};
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::{ItemId, ItemKind};
use winder_shell::{log_debug, log_warn};

use super::super::UiEvent;
use super::super::app::column_measure::{self, ColumnPoint};
use super::super::app::{Inner, column_ui};
use super::super::icons::IconBitmap;
use super::super::render::DrawOutcome;
use super::super::{Painter, client_rect, fill};
use super::{
    ColumnView, Metrics, PREVIEW_ICON_DIP, SELECTION_SET_MIN, THUMB_MIN_DIP, preview_box, row_top,
    strip_of,
};
use crate::column_layout;
use crate::geometry::{Rect, scale};
use crate::rows;

/// 그리기 1회에 새 아이콘 비트맵을 만드는 시간 예산 (넘으면 기본 아이콘으로 그리고 다시 그림, NFR-03).
const ICON_PAINT_BUDGET: Duration = Duration::from_millis(8);
/// 열 폴더 화살표 글자.
const ARROW: &str = "\u{203A}";

/// 그리기 (`WM_PAINT`).
pub(super) fn paint(view: &ColumnView, inner: &Inner) {
    let painter = Painter::direct(view.hwnd);
    let palette = inner.palette();
    let metrics = Metrics::of(view.hwnd);
    if view.st.borrow().render.is_none() {
        fill(painter.hdc(), client_rect(view.hwnd), palette.background);
        return;
    }
    let state = inner.state.borrow();
    let Some(model) = state.pane(view.pane).and_then(|p| p.column.as_ref()) else {
        fill(painter.hdc(), client_rect(view.hwnd), palette.background);
        return;
    };
    let handler_here = preview_slot(&state) == PreviewSlot::ColumnPreview(view.pane);
    let lookups = state.pane(view.pane).map(|p| &p.icons);
    // 열거가 인덱스를 못 준 보이는 항목 (그리는 동안 기본 아이콘, 끝나면 `IconsNeeded` 1회, BR-F-72).
    let mut unknown_icons: Vec<ItemId> = Vec::new();
    let strip = strip_of(model, metrics.dpi);
    let mut first_painted = Vec::new();
    let mut end_painted = Vec::new();
    let mut deferred_icons = false;
    let icon_deadline = Instant::now() + ICON_PAINT_BUDGET;
    let (outcome, swap) = {
        let mut guard = view.st.borrow_mut();
        let st = &mut *guard;
        let swap = st.render.as_ref().is_some_and(|r| r.is_swap_chain());
        let begun = st.render.as_mut().map(|r| r.begin_draw());
        match begun {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                log_debug!("칼럼뷰 그리기 대상 없음: {error}");
                drop(guard);
                drop(state);
                if swap {
                    column_ui::device_lost(inner);
                }
                return;
            }
            None => return,
        }
        let scroll_x = st.scroll_x;
        let focused = st.focused;
        let highlight = st.drop.highlight.clone();
        let marquee = st.drag.clone();
        // 열마다: 보이는 행 범위 · 행 → 항목 번호 (필터 반영) 를 먼저 구한다 (그리는 동안은 필드별로 빌림).
        let visible = strip.visible_columns(scroll_x, metrics.width);
        let plans: Vec<ColumnPlan> = visible
            .clone()
            .filter_map(|index| {
                let column = model.columns.get(index)?;
                let span = strip.columns.get(index)?;
                let count = st.row_count(column);
                let scroll = st.col_ui(column.id).map_or(0, |c| c.scroll);
                let range = rows::visible_rows(scroll, metrics.height, metrics.row, count);
                let keep = rows::retained_rows(&range, count);
                let rows_to_items: Vec<(usize, usize)> = range
                    .clone()
                    .filter_map(|row| st.row_item(column, row).map(|i| (row, i)))
                    .collect();
                let kept: HashSet<ItemId> = keep
                    .filter_map(|row| st.row_item(column, row))
                    .filter_map(|i| column.items.get(i).map(|item| item.id.clone()))
                    .collect();
                Some(ColumnPlan {
                    index,
                    left: span.left - scroll_x,
                    right: span.right - scroll_x,
                    count,
                    scroll,
                    rows: rows_to_items,
                    kept,
                })
            })
            .collect();
        let super::ViewSt {
            render,
            icons,
            cols,
            thumb,
            painted,
            ended,
            rename,
            ..
        } = st;
        let Some(render) = render.as_mut() else {
            return;
        };
        render.clear(palette.background);
        let format = render.text_format(metrics.dpi).ok();
        let folder_default = icons.default_index(true);
        let file_default = icons.default_index(false);
        let icon_size = metrics.icon as u32;
        for plan in &plans {
            let Some(column) = model.columns.get(plan.index) else {
                continue;
            };
            let active = plan.index == model.active;
            let selection = &column.selection.items;
            let set: Option<HashSet<&ItemId>> =
                (selection.len() > SELECTION_SET_MIN).then(|| selection.iter().collect());
            let is_selected = |id: &ItemId| match &set {
                Some(set) => set.contains(id),
                None => selection.contains(id),
            };
            let text_width = metrics.text_rect(plan.left, plan.right, 0).width();
            let ui = cols.iter_mut().find(|c| c.id == column.id);
            let mut ui = ui;
            if let Some(ui) = ui.as_deref_mut() {
                if ui.layout_key != (metrics.dpi, text_width) {
                    ui.layouts.clear();
                    ui.layout_key = (metrics.dpi, text_width);
                }
                ui.layouts.retain(|id, _| plan.kept.contains(id));
            }
            for &(row, item_index) in &plan.rows {
                let Some(item) = column.items.get(item_index) else {
                    continue;
                };
                let top = row_top(row, plan.scroll, metrics.row);
                let row_rect = Rect::new(plan.left, top, plan.right - 1, top + metrics.row);
                let (text_color, arrow_color) = if is_selected(&item.id) {
                    if active {
                        render.fill(row_rect, palette.selection);
                        (palette.selection_text, palette.selection_text)
                    } else {
                        render.fill(row_rect, palette.active_row());
                        (palette.text, palette.secondary_text)
                    }
                } else {
                    (palette.text, palette.secondary_text)
                };
                let fallback = if item.kind == ItemKind::Folder {
                    folder_default
                } else {
                    file_default
                };
                let index = match lookups.map(|l| l.icon(item)) {
                    Some(IconState::Known(index)) => Some(index),
                    Some(IconState::Unknown) => {
                        unknown_icons.push(item.id.clone());
                        fallback
                    }
                    _ => item.icon.or(fallback),
                };
                let may_create = Instant::now() < icon_deadline;
                let bitmap = match index
                    .map(|i| icons.bitmap(render, i, icon_size, metrics.dpi, may_create))
                {
                    Some(IconBitmap::Ready(bitmap)) => Some(bitmap),
                    Some(IconBitmap::Deferred) => {
                        deferred_icons = true;
                        match fallback
                            .map(|i| icons.bitmap(render, i, icon_size, metrics.dpi, false))
                        {
                            Some(IconBitmap::Ready(bitmap)) => Some(bitmap),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(bitmap) = bitmap {
                    let y = top + (metrics.row - metrics.icon) / 2;
                    let x = plan.left + metrics.pad;
                    render
                        .draw_bitmap(&bitmap, Rect::new(x, y, x + metrics.icon, y + metrics.icon));
                }
                let Some(format) = &format else {
                    continue;
                };
                let text_rect = metrics.text_rect(plan.left, plan.right, top);
                if let Some(ui) = ui.as_deref_mut() {
                    if !ui.layouts.contains_key(&item.id) {
                        match render.text_layout(
                            &item.name,
                            format,
                            text_rect.width() as f32,
                            metrics.row as f32,
                        ) {
                            Ok(layout) => {
                                ui.layouts.insert(item.id.clone(), layout);
                            }
                            Err(error) => log_debug!("텍스트 배치 실패: {error}"),
                        }
                    }
                    if let Some(layout) = ui.layouts.get(&item.id) {
                        render.draw_layout(
                            text_rect.left as f32,
                            text_rect.top as f32,
                            layout,
                            text_color,
                        );
                    }
                }
                if item.kind == ItemKind::Folder {
                    let right = plan.right - metrics.pad;
                    let arrow = Rect::new(right - metrics.arrow, top, right, top + metrics.row);
                    render.draw_text(ARROW, arrow, format, arrow_color);
                }
            }
            // 열 상태 문구 (BR-C-23, 열 안).
            if plan.count == 0
                && let Some(format) = &format
            {
                let message = match &column.load {
                    ColumnLoad::Loading { slow: true } => Some(text(StrKey::ColumnStateLoading)),
                    ColumnLoad::Ready => Some(text(StrKey::ColumnStateEmpty)),
                    ColumnLoad::Failed(_) => Some(text(StrKey::ColumnStateFailed)),
                    ColumnLoad::Loading { slow: false } | ColumnLoad::Stopped => None,
                };
                if let Some(message) = message {
                    let area = Rect::new(
                        plan.left + metrics.pad,
                        0,
                        plan.right - metrics.pad,
                        metrics.row,
                    );
                    render.draw_text(message, area, format, palette.secondary_text);
                }
            }
            // 세로 스크롤 손잡이.
            let content = rows::content_height(plan.count, metrics.row);
            let min = scale(THUMB_MIN_DIP, metrics.dpi);
            if let Some((length, top)) =
                column_layout::thumb(plan.scroll, metrics.height, content, min)
            {
                let right = plan.right - 2;
                render.fill(
                    Rect::new(right - metrics.thumb, top, right, top + length),
                    palette.separator,
                );
            }
            // 열 오른쪽 경계선.
            render.fill(
                Rect::new(plan.right - 1, 0, plan.right, metrics.height),
                palette.separator,
            );
            if active {
                render.fill(
                    Rect::new(plan.left, 0, plan.right - 1, scale(2, metrics.dpi)),
                    palette.accent,
                );
            }
            // 포커스 행 (BR-C-32), 놓기 강조 (BR-C-47).
            if focused && active && rename.is_none() {
                let row = column
                    .selection
                    .focus
                    .as_ref()
                    .and_then(|f| column.items.iter().position(|i| i.id == *f))
                    .and_then(|i| plan.rows.iter().find(|(_, idx)| *idx == i).map(|(r, _)| *r));
                let focus = match row {
                    Some(row) => {
                        let top = row_top(row, plan.scroll, metrics.row);
                        Rect::new(plan.left, top, plan.right - 1, top + metrics.row)
                    }
                    None => Rect::new(plan.left, 0, plan.right - 1, metrics.height),
                };
                render.outline(focus, palette.text);
            }
            if let Some((target, item)) = &highlight
                && *target == plan.index
            {
                let area = match item.as_ref().and_then(|id| {
                    plan.rows
                        .iter()
                        .find(|(_, i)| column.items.get(*i).is_some_and(|it| it.id == *id))
                }) {
                    Some((row, _)) => {
                        let top = row_top(*row, plan.scroll, metrics.row);
                        Rect::new(plan.left, top, plan.right - 1, top + metrics.row)
                    }
                    None => Rect::new(plan.left, 0, plan.right - 1, metrics.height),
                };
                render.outline(area, palette.selection);
            }
            if plan.count > 0 && !painted.contains(&column.id) {
                painted.insert(column.id);
                first_painted.push(column.id);
            }
            if plan.count > 0
                && plan.scroll > 0
                && column.load == ColumnLoad::Ready
                && plan
                    .rows
                    .last()
                    .is_some_and(|(row, _)| row + 1 == plan.count)
                && !ended.contains(&column.id)
            {
                ended.insert(column.id);
                end_painted.push(column.id);
            }
        }
        // 사각형 끌기 선택 (FR-61): 시작한 열 안으로 자른 반투명 강조색 사각형.
        if let Some(super::Drag::Marquee {
            column,
            start_x,
            start_y,
            x,
            y,
            ..
        }) = &marquee
            && let Some(plan) = plans.iter().find(|p| p.index == *column)
        {
            let area = Rect::new(
                (*start_x).min(*x).max(plan.left),
                (*start_y).min(*y) - plan.scroll,
                (*start_x).max(*x).min(plan.right - 1),
                (*start_y).max(*y) - plan.scroll,
            );
            render.fill_translucent(area, palette.accent, 0.2);
            render.outline(area, palette.accent);
        }
        // 미리보기 열 (BR-C-33 · 34 · 37).
        if let (Some(span), Some(format)) = (strip.preview, &format) {
            let target = preview_target(model);
            let area = preview_box(span, scroll_x, metrics);
            let left = span.left - scroll_x + metrics.pad;
            let right = span.right - scroll_x - metrics.pad;
            let mut lines: Vec<(String, bool)> = Vec::new();
            let big = scale(PREVIEW_ICON_DIP, metrics.dpi);
            let big_icon = |icons: &mut super::super::icons::IconCache,
                            render: &mut super::super::render::RenderContext,
                            index: Option<i32>| {
                if let Some(IconBitmap::Ready(bitmap)) =
                    index.map(|i| icons.bitmap(render, i, big as u32, metrics.dpi, true))
                {
                    let x = area.left + (area.width() - big) / 2;
                    let y = area.top + (area.height() - big) / 2;
                    render.draw_bitmap(&bitmap, Rect::new(x, y, x + big, y + big));
                }
            };
            match &target {
                PreviewTarget::File(item) => {
                    let entry = model
                        .columns
                        .last()
                        .and_then(|c| c.items.iter().find(|i| i.id == *item));
                    let info = state.preview.info.as_ref().filter(|i| i.item == *item);
                    let shown = handler_here
                        && matches!(&state.preview.phase, PreviewPhase::Shown(i) if i == item);
                    if !shown {
                        let thumbnail = info.and_then(|i| i.thumbnail.as_ref());
                        let generation = render.device_generation();
                        let serial = state.preview.info_serial;
                        let fresh = thumb
                            .as_ref()
                            .is_some_and(|(s, g, _)| *s == serial && *g == generation);
                        if !fresh {
                            *thumb = thumbnail.and_then(|t| {
                                match render.bitmap_from_bgra(t.width, t.height, &t.bgra) {
                                    Ok(bitmap) => Some((serial, generation, bitmap)),
                                    Err(error) => {
                                        log_debug!("썸네일 비트맵 실패: {error}");
                                        None
                                    }
                                }
                            });
                        }
                        match (thumb.as_ref(), thumbnail) {
                            (Some((_, _, bitmap)), Some(t)) => {
                                render.draw_bitmap(bitmap, fit_into(area, t.width, t.height));
                            }
                            _ => {
                                let fallback = entry.map(|e| e.kind == ItemKind::Folder);
                                let index = entry.and_then(|e| e.icon).or(match fallback {
                                    Some(true) => folder_default,
                                    _ => file_default,
                                });
                                big_icon(icons, render, index);
                            }
                        }
                    }
                    let name = info
                        .map(|i| i.name.clone())
                        .or_else(|| entry.map(|e| e.name.clone()))
                        .unwrap_or_default();
                    lines.push((name, true));
                    if let Some(info) = info {
                        for value in [&info.size_text, &info.type_text, &info.modified_text]
                            .into_iter()
                            .flatten()
                        {
                            lines.push((value.clone(), false));
                        }
                    }
                    if handler_here
                        && matches!(&state.preview.phase, PreviewPhase::Failed(i, _) if i == item)
                    {
                        lines.push((text(StrKey::PreviewUnavailable).to_owned(), false));
                    }
                }
                PreviewTarget::Many { count, file_bytes } => {
                    big_icon(icons, render, file_default);
                    lines.push((
                        text_with(StrKey::PreviewManyItems, &[&count.to_string()]),
                        true,
                    ));
                    if let Some(size) = file_bytes.and_then(winder_shell::preview_info::format_size)
                    {
                        lines.push((size, false));
                    }
                }
                PreviewTarget::None => {}
            }
            let mut top = area.bottom + metrics.pad;
            for (line, primary) in lines {
                let color = if primary {
                    palette.text
                } else {
                    palette.secondary_text
                };
                render.draw_text(
                    &line,
                    Rect::new(left, top, right, top + metrics.row),
                    format,
                    color,
                );
                top += metrics.row;
            }
            render.fill(
                Rect::new(
                    span.right - scroll_x - 1,
                    0,
                    span.right - scroll_x,
                    metrics.height,
                ),
                palette.separator,
            );
        }
        let outcome = render.end_draw();
        if outcome == DrawOutcome::DeviceLost {
            icons.clear();
            *thumb = None;
        }
        (outcome, swap)
    };
    drop(state);
    drop(painter);
    if !unknown_icons.is_empty() {
        inner.sender.send(UiEvent::Command(Command::IconsNeeded(
            view.pane,
            unknown_icons,
        )));
    }
    for column in first_painted {
        column_measure::point(ColumnPoint::ColumnPainted {
            pane: view.pane,
            column,
        });
    }
    for column in end_painted {
        column_measure::point(ColumnPoint::ScrollEndPainted {
            pane: view.pane,
            column,
        });
    }
    if outcome == DrawOutcome::DeviceLost {
        if swap {
            log_warn!("그래픽 장치 손실: 장치를 다시 준비합니다 (LC-37, BR-F-74)");
            column_ui::device_lost(inner);
        } else {
            log_warn!("그래픽 장치 손실: 렌더링 자원을 다시 만들어 그립니다 (BR-F-74)");
            view.invalidate();
        }
    } else if deferred_icons {
        view.invalidate();
    }
}

/// 열 1개 그리기 계획 (보이는 행 → 항목 번호, 보관할 글자 배치 항목).
struct ColumnPlan {
    index: usize,
    left: i32,
    right: i32,
    count: usize,
    scroll: i32,
    rows: Vec<(usize, usize)>,
    kept: HashSet<ItemId>,
}

/// `width` x `height` 그림을 `area` 안에 비율 유지로 맞춘 사각형 (가운데, 확대 없음).
fn fit_into(area: Rect, width: u32, height: u32) -> Rect {
    let (w, h) = (width.max(1) as f64, height.max(1) as f64);
    let scale = (f64::from(area.width()) / w)
        .min(f64::from(area.height()) / h)
        .min(1.0);
    let fw = (w * scale) as i32;
    let fh = (h * scale) as i32;
    let x = area.left + (area.width() - fw) / 2;
    let y = area.top + (area.height() - fh) / 2;
    Rect::new(x, y, x + fw, y + fh)
}
