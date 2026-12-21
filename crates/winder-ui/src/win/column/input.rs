//! 칼럼뷰 마우스 입력 (U4 계획 Step C13, BR-C-07 · 08 · 24 · 25 · 29 · 31 · 47).
//!
//! - 클릭 = 그 열 활성 + 선택 (Ctrl = 토글, Shift = 기준부터 범위), 빈 공간 = 그 열 선택 해제 + 활성
//!   (`ColumnSelect` · `ColumnClear`). 이미 선택된 여러 항목 중 하나를 수정 키 없이 누르면 끌기 판정 뒤에 바꾼다
//!   (여러 항목 끌기)
//! - 두 번 클릭: 폴더 = 그 열 활성만 (`NavigateRequested`, core-summary 2절 약속), zip · 파일 = `ColumnOpen`. 열
//!   경계 두 번 클릭 = 이름 길이 상위 64개를 글자 배치로 잰 폭에 맞춤 (BR-C-25)
//! - 경계 끌기 = 그 열 너비, Shift+끌기 = 모든 열 + 기본 너비 (`ColumnResize`, 범위는 `reduce`), 미리보기 열 오른쪽
//!   경계 = 미리보기 열 너비. 열 손잡이 끌기 = 그 열 세로 스크롤
//! - 휠 = 커서 아래 열 세로 스크롤, Shift+휠 · 가로 휠 · 가로 스크롤 막대 = 열 띠 가로 스크롤
//! - 행을 누른 채 끌기 = 열 선택 항목 셸 드래그 (`ColumnView::begin_drag`)
//! - 빈 곳 · 이름 글자 오른쪽에서 끌기 = 사각형 선택 (FR-61, Ctrl = 기존 선택에 뒤집어 더함, 위 · 아래 밖 = 자동 스크롤)
//!
//! 키보드 (방향키 · Enter · 입력 검색) 는 주 창 번역 전 처리 → `ColumnView::on_key` · `on_char`.

use std::mem::size_of;

use winder_core::column::{ColumnRef, SelectMode};
use winder_core::state::Command;
use winder_core::task::{ItemId, ItemKind, Location};
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{DragDetect, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetScrollInfo, HTCLIENT, IDC_SIZEWE, LoadCursorW, SB_HORZ, SB_LEFT, SB_LINELEFT,
    SB_LINERIGHT, SB_PAGELEFT, SB_PAGERIGHT, SB_RIGHT, SB_THUMBPOSITION, SB_THUMBTRACK, SCROLLINFO,
    SIF_TRACKPOS, SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursor,
    SystemParametersInfoW, WM_CAPTURECHANGED, WM_HSCROLL, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_SETCURSOR,
};

use super::super::app::{self, Inner};
use super::{ColumnView, Drag, Metrics, strip_of};
use crate::column_layout::{self, StripHit};
use crate::rows;

/// 마우스 단추 상태 (`wParam` 의 `MK_SHIFT` · `MK_CONTROL`).
const MK_SHIFT: usize = 0x0004;
const MK_CONTROL: usize = 0x0008;

/// 행 판정 결과 (메뉴 · 놓기 · 클릭).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RowHit {
    /// 열 `column` 의 항목 행.
    Row {
        column: usize,
        item: ItemId,
        kind: ItemKind,
        selected: bool,
    },
    /// 열 `column` 의 항목 없는 곳.
    Blank { column: usize },
    /// 열 밖 (미리보기 열 · 오른쪽 빈 곳).
    Outside,
}

fn point_of(lparam: LPARAM) -> (i32, i32) {
    let x = i32::from((lparam.0 & 0xFFFF) as u16 as i16);
    let y = i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16);
    (x, y)
}

/// 창 좌표 → 열 띠 판정 (경계 잡기 폭 `grab`).
fn hit_strip(view: &ColumnView, inner: &Inner, x: i32, grab: i32) -> StripHit {
    let metrics = Metrics::of(view.hwnd);
    let state = inner.state.borrow();
    let Some(model) = state.pane(view.pane).and_then(|p| p.column.as_ref()) else {
        return StripHit::Empty;
    };
    let scroll = view.st.borrow().scroll_x;
    column_layout::hit_test(&strip_of(model, metrics.dpi), scroll, x, grab)
}

/// 창 좌표 → 행 판정 (경계 무시).
pub(super) fn hit_row(view: &ColumnView, inner: &Inner, x: i32, y: i32) -> RowHit {
    let metrics = Metrics::of(view.hwnd);
    let state = inner.state.borrow();
    let Some(model) = state.pane(view.pane).and_then(|p| p.column.as_ref()) else {
        return RowHit::Outside;
    };
    let st = view.st.borrow();
    let strip = strip_of(model, metrics.dpi);
    let StripHit::Column(index) = column_layout::hit_test(&strip, st.scroll_x, x, 0) else {
        return RowHit::Outside;
    };
    let Some(column) = model.columns.get(index) else {
        return RowHit::Outside;
    };
    let scroll = st.col_ui(column.id).map_or(0, |c| c.scroll);
    let item = rows::row_at(y, scroll, metrics.row, st.row_count(column))
        .and_then(|row| st.row_item(column, row))
        .and_then(|i| column.items.get(i));
    match item {
        Some(item) => RowHit::Row {
            column: index,
            item: item.id.clone(),
            kind: item.kind,
            selected: column.selection.items.contains(&item.id),
        },
        None => RowHit::Blank { column: index },
    }
}

/// 열 손잡이 위인지 (그 열 번호 · 손잡이 위쪽).
fn hit_thumb(view: &ColumnView, inner: &Inner, x: i32, y: i32) -> Option<(usize, i32)> {
    let metrics = Metrics::of(view.hwnd);
    let state = inner.state.borrow();
    let model = state.pane(view.pane)?.column.as_ref()?;
    let st = view.st.borrow();
    let strip = strip_of(model, metrics.dpi);
    let StripHit::Column(index) = column_layout::hit_test(&strip, st.scroll_x, x, 0) else {
        return None;
    };
    let span = strip.columns.get(index)?;
    let right = span.right - st.scroll_x;
    if x < right - metrics.thumb - 1 {
        return None;
    }
    let column = model.columns.get(index)?;
    let scroll = st.col_ui(column.id).map_or(0, |c| c.scroll);
    let content = rows::content_height(st.row_count(column), metrics.row);
    let min = crate::geometry::scale(super::THUMB_MIN_DIP, metrics.dpi);
    let (length, top) = column_layout::thumb(scroll, metrics.height, content, min)?;
    (y >= top && y < top + length).then_some((index, y - top))
}

/// 칼럼뷰 창 마우스 메시지. `None` = 이 모듈이 다루지 않음.
pub(super) fn handle(
    view: &ColumnView,
    inner: &Inner,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    match msg {
        WM_LBUTTONDOWN => {
            view.take_focus();
            let (x, y) = point_of(lparam);
            left_down(
                view,
                inner,
                x,
                y,
                wparam.0 & MK_SHIFT != 0,
                wparam.0 & MK_CONTROL != 0,
            );
            Some(LRESULT(0))
        }
        WM_RBUTTONDOWN => {
            view.take_focus();
            Some(LRESULT(0))
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = point_of(lparam);
            double_click(view, inner, x, y);
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            drag_move(view, inner, x, y);
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            let ended = view.st.borrow_mut().drag.take();
            if let Some(drag) = ended {
                // SAFETY: 이 스레드가 잡은 마우스를 놓는다.
                let _ = unsafe { ReleaseCapture() };
                if matches!(drag, Drag::Marquee { .. }) {
                    view.invalidate();
                }
            }
            Some(LRESULT(0))
        }
        WM_CAPTURECHANGED => {
            let ended = view.st.borrow_mut().drag.take();
            if matches!(ended, Some(Drag::Marquee { .. })) {
                view.invalidate();
            }
            Some(LRESULT(0))
        }
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            let mut point = POINT::default();
            // SAFETY: 지역 점에 커서 위치 → 우리 칼럼뷰 창 좌표.
            let ok = unsafe {
                GetCursorPos(&mut point).is_ok() && ScreenToClient(view.hwnd, &mut point).as_bool()
            };
            let grab = Metrics::of(view.hwnd).grab;
            let divider = ok
                && (view
                    .st
                    .borrow()
                    .drag
                    .as_ref()
                    .is_some_and(|d| matches!(d, Drag::Divider { .. }))
                    || matches!(hit_strip(view, inner, point.x, grab), StripHit::Divider(_)));
            if !divider {
                return None;
            }
            // SAFETY: 시스템 커서 (모듈 없음), 이 스레드 커서로.
            unsafe {
                if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
                    SetCursor(Some(cursor));
                }
            }
            Some(LRESULT(1))
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = i32::from(((wparam.0 >> 16) & 0xFFFF) as u16 as i16);
            let shift = wparam.0 & MK_SHIFT != 0;
            let (sx, sy) = point_of(lparam);
            let mut point = POINT { x: sx, y: sy };
            // SAFETY: 화면 좌표 → 우리 칼럼뷰 창 좌표, 지역 점.
            let _ = unsafe { ScreenToClient(view.hwnd, &mut point) };
            wheel(view, inner, delta, msg == WM_MOUSEHWHEEL, shift, point.x);
            Some(LRESULT(0))
        }
        WM_HSCROLL => {
            hscroll(view, inner, (wparam.0 & 0xFFFF) as i32);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

fn left_down(view: &ColumnView, inner: &Inner, x: i32, y: i32, shift: bool, ctrl: bool) {
    let metrics = Metrics::of(view.hwnd);
    match hit_strip(view, inner, x, metrics.grab) {
        StripHit::Divider(target) => {
            let start_dip = {
                let state = inner.state.borrow();
                let Some(model) = state.pane(view.pane).and_then(|p| p.column.as_ref()) else {
                    return;
                };
                match target {
                    ColumnRef::Index(k) => model.columns.get(k).map_or(0, |c| c.width),
                    ColumnRef::Preview => model.preview_width,
                }
            };
            view.st.borrow_mut().drag = Some(Drag::Divider {
                target,
                start_x: x,
                start_dip,
                all: shift && matches!(target, ColumnRef::Index(_)),
                sent: start_dip,
            });
            // SAFETY: 끌기 동안 우리 칼럼뷰 창이 마우스를 잡는다 (단추를 놓으면 해제).
            unsafe { SetCapture(view.hwnd) };
        }
        StripHit::Column(_) => {
            if let Some((index, grab)) = hit_thumb(view, inner, x, y) {
                let column = {
                    let state = inner.state.borrow();
                    state
                        .pane(view.pane)
                        .and_then(|p| p.column.as_ref())
                        .and_then(|m| m.columns.get(index))
                        .map(|c| c.id)
                };
                if let Some(column) = column {
                    view.st.borrow_mut().drag = Some(Drag::Thumb { column, grab });
                    // SAFETY: 손잡이 끌기 동안 우리 칼럼뷰 창이 마우스를 잡는다.
                    unsafe { SetCapture(view.hwnd) };
                }
                return;
            }
            click_row(view, inner, x, y, shift, ctrl);
        }
        StripHit::Preview | StripHit::Empty => {}
    }
}

fn click_row(view: &ColumnView, inner: &Inner, x: i32, y: i32, shift: bool, ctrl: bool) {
    let pane = view.pane;
    match hit_row(view, inner, x, y) {
        RowHit::Row { column, .. } if !shift && past_name(view, inner, column, x, y) => {
            begin_marquee(view, inner, column, x, y, ctrl);
        }
        RowHit::Row {
            column,
            item,
            selected,
            ..
        } => {
            let many = {
                let state = inner.state.borrow();
                state
                    .pane(pane)
                    .and_then(|p| p.column.as_ref())
                    .and_then(|m| m.columns.get(column))
                    .is_some_and(|c| c.selection.items.len() > 1)
            };
            // 이미 선택된 여러 항목 중 하나 = 끌기일 수 있어 바꾸기는 끌기 판정 뒤 (여러 항목 끌기).
            let deferred = selected && many && !shift && !ctrl;
            let mode = if ctrl {
                SelectMode::Toggle
            } else if shift {
                SelectMode::Extend
            } else {
                SelectMode::Replace
            };
            if !deferred {
                app::dispatch(
                    inner,
                    Command::ColumnSelect {
                        pane,
                        column,
                        item: item.clone(),
                        mode,
                    },
                );
            }
            if shift || ctrl {
                return;
            }
            let mut screen = POINT { x, y };
            // SAFETY: 우리 칼럼뷰 창 좌표 → 화면 좌표 (지역 점), 끌기 감지 (마우스를 잠시 잡는 모달 확인).
            let moved = unsafe {
                let _ = ClientToScreen(view.hwnd, &mut screen);
                DragDetect(view.hwnd, screen).as_bool()
            };
            if moved {
                view.begin_drag(inner, column);
            } else if deferred {
                app::dispatch(
                    inner,
                    Command::ColumnSelect {
                        pane,
                        column,
                        item,
                        mode: SelectMode::Replace,
                    },
                );
            }
        }
        RowHit::Blank { column } if shift => {
            app::dispatch(inner, Command::ColumnClear { pane, column });
        }
        RowHit::Blank { column } => begin_marquee(view, inner, column, x, y, ctrl),
        RowHit::Outside => {}
    }
}

fn double_click(view: &ColumnView, inner: &Inner, x: i32, y: i32) {
    let metrics = Metrics::of(view.hwnd);
    match hit_strip(view, inner, x, metrics.grab) {
        StripHit::Divider(ColumnRef::Index(column)) => fit_column(view, inner, column),
        StripHit::Divider(ColumnRef::Preview) => {}
        StripHit::Column(_) => {
            let hit = hit_row(view, inner, x, y);
            if matches!(hit, RowHit::Blank { .. }) {
                app::dispatch(inner, Command::GoUp(view.pane));
                return;
            }
            let RowHit::Row {
                column, item, kind, ..
            } = hit
            else {
                return;
            };
            let command = if kind == ItemKind::Folder {
                // 두 번 클릭 (폴더) = 그 열 활성만 (BR-C-29): 바깥 이동 = Activate.
                let name = {
                    let state = inner.state.borrow();
                    state
                        .pane(view.pane)
                        .and_then(|p| p.column.as_ref())
                        .and_then(|m| m.columns.get(column))
                        .and_then(|c| c.items.iter().find(|i| i.id == item))
                        .map(|i| i.name.clone())
                        .unwrap_or_default()
                };
                Command::NavigateRequested(view.pane, Location::Item { id: item, name })
            } else {
                Command::ColumnOpen {
                    pane: view.pane,
                    column,
                    item,
                }
            };
            app::dispatch(inner, command);
        }
        StripHit::Preview | StripHit::Empty => {}
    }
}

/// 경계 두 번 클릭 맞춤 (BR-C-24 · 25): 이름 길이 상위 64개만 글자 배치로 잰다 (1만 항목 열도 50 ms 안).
fn fit_column(view: &ColumnView, inner: &Inner, column: usize) {
    let metrics = Metrics::of(view.hwnd);
    let names: Vec<String> = {
        let state = inner.state.borrow();
        let Some(c) = state
            .pane(view.pane)
            .and_then(|p| p.column.as_ref())
            .and_then(|m| m.columns.get(column))
        else {
            return;
        };
        column_layout::fit_sample(c.items.iter().map(|i| i.name.as_str()))
            .into_iter()
            .filter_map(|i| c.items.get(i).map(|item| item.name.clone()))
            .collect()
    };
    let widest = {
        let mut st = view.st.borrow_mut();
        let Some(render) = st.render.as_mut() else {
            return;
        };
        let Ok(format) = render.text_format(metrics.dpi) else {
            return;
        };
        names
            .iter()
            .filter_map(|name| {
                render
                    .text_layout(name, &format, 100_000.0, metrics.row as f32)
                    .ok()
            })
            .map(|layout| super::super::render::RenderContext::layout_width(&layout))
            .fold(0.0f32, f32::max)
    };
    let width = column_layout::fit_width(widest, metrics.fit_extra(), metrics.dpi);
    app::dispatch(
        inner,
        Command::ColumnResize {
            pane: view.pane,
            column: ColumnRef::Index(column),
            width,
            all: false,
        },
    );
}

fn drag_move(view: &ColumnView, inner: &Inner, x: i32, y: i32) {
    let metrics = Metrics::of(view.hwnd);
    let drag = view.st.borrow().drag.clone();
    match drag {
        Some(Drag::Divider {
            target,
            start_x,
            start_dip,
            all,
            sent,
        }) => {
            let width = column_layout::dragged_width(target, start_dip, x - start_x, metrics.dpi);
            if width == sent {
                return;
            }
            if let Some(Drag::Divider { sent, .. }) = view.st.borrow_mut().drag.as_mut() {
                *sent = width;
            }
            app::dispatch(
                inner,
                Command::ColumnResize {
                    pane: view.pane,
                    column: target,
                    width,
                    all,
                },
            );
        }
        Some(Drag::Thumb { column, grab }) => {
            let target = {
                let state = inner.state.borrow();
                let Some((_, c)) = state
                    .pane(view.pane)
                    .and_then(|p| p.column.as_ref())
                    .and_then(|m| m.find(column))
                else {
                    return;
                };
                let st = view.st.borrow();
                let scroll = st.col_ui(column).map_or(0, |u| u.scroll);
                let content = rows::content_height(st.row_count(c), metrics.row);
                let min = crate::geometry::scale(super::THUMB_MIN_DIP, metrics.dpi);
                column_layout::thumb(scroll, metrics.height, content, min).map(|(length, _)| {
                    column_layout::scroll_from_thumb(y - grab, length, metrics.height, content)
                })
            };
            if let Some(scroll) = target {
                view.set_scroll_y(inner, column, scroll);
            }
        }
        Some(Drag::Marquee { .. }) => marquee_move(view, inner, x, y),
        None => {}
    }
}

/// 행의 이름 글자 오른쪽 (아이콘 · 이름 뒤 빈 곳) 을 눌렀는지: 사각형 선택 시작 자리 (탐색기 자세히 보기와 같음).
fn past_name(view: &ColumnView, inner: &Inner, column: usize, x: i32, y: i32) -> bool {
    let metrics = Metrics::of(view.hwnd);
    let (left, name) = {
        let state = inner.state.borrow();
        let Some(model) = state.pane(view.pane).and_then(|p| p.column.as_ref()) else {
            return false;
        };
        let st = view.st.borrow();
        let strip = strip_of(model, metrics.dpi);
        let Some(span) = strip.columns.get(column) else {
            return false;
        };
        let Some(c) = model.columns.get(column) else {
            return false;
        };
        let scroll = st.col_ui(c.id).map_or(0, |u| u.scroll);
        let name = rows::row_at(y, scroll, metrics.row, st.row_count(c))
            .and_then(|row| st.row_item(c, row))
            .and_then(|i| c.items.get(i))
            .map(|i| i.name.clone());
        (span.left - st.scroll_x, name)
    };
    let Some(name) = name else {
        return false;
    };
    let text = {
        let mut st = view.st.borrow_mut();
        let Some(render) = st.render.as_mut() else {
            return false;
        };
        let Ok(format) = render.text_format(metrics.dpi) else {
            return false;
        };
        render
            .text_layout(&name, &format, 100_000.0, metrics.row as f32)
            .map(|layout| super::super::render::RenderContext::layout_width(&layout))
            .unwrap_or(0.0)
    };
    let name_right = left + metrics.pad + metrics.icon + metrics.gap + text.ceil() as i32;
    x > name_right + metrics.pad
}

/// 사각형 선택 시작: Ctrl 이 아니면 그 열 선택 해제 + 활성, 마우스를 잡는다.
fn begin_marquee(view: &ColumnView, inner: &Inner, column: usize, x: i32, y: i32, ctrl: bool) {
    let pane = view.pane;
    let (id, scroll, base) = {
        let state = inner.state.borrow();
        let Some(c) = state
            .pane(pane)
            .and_then(|p| p.column.as_ref())
            .and_then(|m| m.columns.get(column))
        else {
            return;
        };
        let scroll = view.st.borrow().col_ui(c.id).map_or(0, |u| u.scroll);
        (c.id, scroll, ctrl.then(|| c.selection.items.clone()))
    };
    if !ctrl {
        app::dispatch(inner, Command::ColumnClear { pane, column });
    }
    let sent = base.clone().unwrap_or_default();
    view.st.borrow_mut().drag = Some(Drag::Marquee {
        column,
        id,
        start_x: x,
        start_y: y + scroll,
        x,
        y: y + scroll,
        base,
        sent,
    });
    // SAFETY: 사각형 선택 동안 우리 칼럼뷰 창이 마우스를 잡는다 (단추를 놓으면 해제).
    unsafe { SetCapture(view.hwnd) };
}

/// 사각형 선택 끌기: 위 · 아래 밖이면 한 줄씩 자동 스크롤, 겹친 행 = 선택 (Ctrl = 시작 전 선택에 뒤집어 더함).
fn marquee_move(view: &ColumnView, inner: &Inner, x: i32, y: i32) {
    let metrics = Metrics::of(view.hwnd);
    let Some(Drag::Marquee { id, .. }) = view.st.borrow().drag.clone() else {
        return;
    };
    let scroll = view.st.borrow().col_ui(id).map_or(0, |u| u.scroll);
    if y < 0 {
        view.set_scroll_y(inner, id, scroll - metrics.row);
    } else if y > metrics.height {
        view.set_scroll_y(inner, id, scroll + metrics.row);
    }
    let scroll = view.st.borrow().col_ui(id).map_or(0, |u| u.scroll);
    let (column, from, to, base, sent) = {
        let mut st = view.st.borrow_mut();
        let Some(Drag::Marquee {
            column,
            start_y,
            x: cx,
            y: cy,
            base,
            sent,
            ..
        }) = st.drag.as_mut()
        else {
            return;
        };
        *cx = x;
        *cy = y + scroll;
        let (low, high) = (*start_y.min(cy), *start_y.max(cy));
        (*column, low, high, base.clone(), sent.clone())
    };
    let picked: Vec<ItemId> = {
        let state = inner.state.borrow();
        let st = view.st.borrow();
        let Some(c) = state
            .pane(view.pane)
            .and_then(|p| p.column.as_ref())
            .and_then(|m| m.columns.get(column))
        else {
            return;
        };
        let count = st.row_count(c);
        let first = usize::try_from(from.max(0) / metrics.row).unwrap_or(0);
        let last = usize::try_from(to.max(0) / metrics.row).unwrap_or(0);
        let hits: Vec<ItemId> = (first..=last.min(count.saturating_sub(1)))
            .filter(|_| count > 0 && from < rows::content_height(count, metrics.row))
            .filter_map(|row| st.row_item(c, row))
            .filter_map(|i| c.items.get(i).map(|item| item.id.clone()))
            .collect();
        match base {
            Some(base) => {
                let mut out: Vec<ItemId> = base
                    .iter()
                    .filter(|id| !hits.contains(id))
                    .cloned()
                    .collect();
                out.extend(hits.into_iter().filter(|id| !base.contains(id)));
                out
            }
            None => hits,
        }
    };
    if picked != sent {
        if let Some(Drag::Marquee { sent, .. }) = view.st.borrow_mut().drag.as_mut() {
            sent.clone_from(&picked);
        }
        app::dispatch(
            inner,
            Command::ColumnSelectItems {
                pane: view.pane,
                column,
                items: picked,
            },
        );
    }
    view.invalidate();
}

fn wheel_lines() -> u32 {
    let mut lines = 3u32;
    // SAFETY: u32 1개를 받는 문서화된 조회 (설정 변경 없음).
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&mut lines as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    lines
}

/// 휠 (BR-C-31): 세로 = 커서 아래 열, Shift+휠 · 가로 휠 = 열 띠 가로.
fn wheel(view: &ColumnView, inner: &Inner, delta: i32, horizontal: bool, shift: bool, x: i32) {
    let metrics = Metrics::of(view.hwnd);
    let pixels = rows::wheel_scroll(delta, wheel_lines(), metrics.row);
    if horizontal || shift {
        // 가로 휠은 오른쪽 = 양수 (세로 휠과 부호 반대).
        let step = if horizontal { -pixels } else { pixels };
        let scroll = view.st.borrow().scroll_x;
        view.set_scroll_x(inner, scroll.saturating_add(step));
        return;
    }
    let target = {
        let state = inner.state.borrow();
        let st = view.st.borrow();
        state
            .pane(view.pane)
            .and_then(|p| p.column.as_ref())
            .and_then(|m| {
                let strip = strip_of(m, metrics.dpi);
                let StripHit::Column(index) = column_layout::hit_test(&strip, st.scroll_x, x, 0)
                else {
                    return m.active_column().map(|c| c.id);
                };
                m.columns.get(index).map(|c| c.id)
            })
            .map(|id| (id, st.col_ui(id).map_or(0, |c| c.scroll)))
    };
    if let Some((column, scroll)) = target {
        view.set_scroll_y(inner, column, scroll.saturating_add(pixels));
    }
}

fn hscroll(view: &ColumnView, inner: &Inner, code: i32) {
    let metrics = Metrics::of(view.hwnd);
    let scroll = view.st.borrow().scroll_x;
    let target = match code {
        c if c == SB_LINELEFT.0 => scroll - metrics.row,
        c if c == SB_LINERIGHT.0 => scroll + metrics.row,
        c if c == SB_PAGELEFT.0 => scroll - metrics.width,
        c if c == SB_PAGERIGHT.0 => scroll + metrics.width,
        c if c == SB_LEFT.0 => 0,
        c if c == SB_RIGHT.0 => i32::MAX,
        c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => {
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_TRACKPOS,
                ..Default::default()
            };
            // SAFETY: 우리 칼럼뷰 창의 가로 스크롤 막대, 크기를 채운 지역 구조체 (32비트 끌기 위치).
            if unsafe { GetScrollInfo(view.hwnd, SB_HORZ, &mut info) }.is_err() {
                return;
            }
            info.nTrackPos
        }
        _ => return,
    };
    view.set_scroll_x(inner, target);
}
