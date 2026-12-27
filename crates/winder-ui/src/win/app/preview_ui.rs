//! 미리보기 · 오른쪽 패널 화면 연결 (트랙 UP, 계획 Step C16): 미리보기 효과 실행, 미리보기 결과 (세대 대조),
//! 오른쪽 패널 배치 · 그리기, 기본 보기 선택 → `DefaultViewSelection`, 명령 모음 표시 상태.
//!
//! 계획 Step C12 (C0) 가 주 창 (`win/app.rs` 끝 절 "U4 (계획 Step C12)") 의 연결 줄과 이 파일의 함수 시그니처 ·
//! 빈 몸통을 고정했다. 트랙 UP 는 `win/app.rs` 를 고치지 않고 이 파일 (과 소유 파일 `win/preview_host.rs` ·
//! `win/side_panel.rs` · `win/details.rs` · `thumbs.rs` · `win/toolbar.rs` · `win/explorer.rs` · `layout.rs`) 만
//! 채운다. 연결 줄이 더 필요하면 멈추지 않고 트랙 요약에 "연결 줄 추가 필요" 로 적는다 (계획 7절 결정 8).
//!
//! C12 연결 위치 (모두 UI 스레드, `win/app.rs` 재진입 규칙: Win32 · COM 호출 동안 `RefCell` 을 빌려 두지 않음):
//!
//! | 함수 | 연결 위치 |
//! | --- | --- |
//! | [`reserve_side`] | 배치 계산 (`computed_layout`, 창을 옮기지 않는 계산마다) |
//! | [`layout`] | 배치 (`layout`, pane 배치 뒤) |
//! | [`load`] · [`unload`] · [`cancel_call`] · [`abandon_thread`] | `Effect::LoadPreview` · `UnloadPreview` · `CancelPreviewCall` · `AbandonPreviewThread` |
//! | [`on_report`] | 우편함 `UiEvent::Preview` |
//! | [`on_default_selection`] | 우편함 `UiEvent::Ops(SelectionChanged(pane))` (U3 처리 뒤) |
//! | [`render`] | 화면 반영 (`render` 반복마다) |
//! | [`teardown`] | 창을 닫는 정리 (`u4_teardown`, 미리보기 호스트 정리 앞) |
//! | [`panel_message`] · [`divider_message`] | 오른쪽 패널 · 경계 창 프로시저 (`win/side_panel.rs`) |
//!
//! 주 창이 직접 하는 것 (core-summary 2절 약속대로, 설계 선택 없는 연결): 미리보기 타이머. `SchedulePreview` →
//! 150 ms (`TIMER_PREVIEW_SETTLE`, 창당 1개, 새 예약 = 대체) → `PreviewSettled`. `LoadPreview` 실행 ([`load`]) 직후
//! `PreviewTimer(now)` 1회 → 5 s · 이후 1 s 마다 (`TIMER_PREVIEW_WATCH`, 매번 `win::preview_host::on_timer` 뒤)
//! `PreviewTimer` → 처리기 단계가 그 항목 `Loading` 이 아니면 멈춤. `UnloadPreview(slot)` = 그 자리 두 타이머 멈춤.
//! 명령 모음 [보기] "칼럼" · [표시] "미리보기 창" · "세부 정보 창" 메뉴 항목 (`SetViewMode(Column)` ·
//! `ToggleSidePanel`), 오른쪽 패널 · 폭이 바뀌면 다시 배치.
//!
//! 이 파일이 정한 것:
//!
//! - 오른쪽 패널 (BR-C-38 ~ 41): 처음 켤 때 패널 · 경계 창을 만든다. 미리보기 창 = 위 처리기 자리
//!   (`preview_host::place(SidePanel, 패널, 자리)`) + 썸네일 · 큰 아이콘 + 아래 정보 4가지, 대상 = 활성 pane
//!   (칼럼뷰 = 마지막 열 선택 1개, 기본 보기 = 보낸 선택이 1개), 그 밖 = "미리 볼 파일을 선택하세요". 세부 정보 창 =
//!   `win::details` (세로 스크롤 · 휠). 화면 반영마다 그릴 내용을 비교해 바뀐 때만 다시 그림
//! - 썸네일 = 픽셀 → GDI DIB 1회 변환 → [`crate::thumbs::ThumbCache`] (5장 · 16 MB, 키 = 항목 · 그림 장변 · DPI)
//! - 큰 선택 (Ctrl+A): 선택 수를 먼저 보고, 복사는 메시지 1개당 [`SELECTION_SLICE`] (16 ms) 까지만
//!   ([`crate::win::explorer::SelectionReader`]), 남으면 주 창 타이머 ([`TIMER_SELECTION_READ`], 타이머 함수 =
//!   주 창 프로시저를 거치지 않음) 로 이어 읽고, 다 읽은 뒤 `DefaultViewSelection` 1번 (일부 목록은 보내지 않음:
//!   세부 정보 개수 · 합계 크기 · 칼럼뷰 열 0 선택이 정확해야 함). 읽는 중 선택이 또 바뀌면 처음부터 다시
//! - 명령 모음 [그룹] = 활성 pane 이 칼럼뷰면 비활성 (BR-C-16)
//! - 미리보기 결과 로그 (NFR-10): 확장자 · 결과 · 걸린 시간만 (파일 이름 없음)

use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use winder_core::column::{PreviewTarget, preview_target};
use winder_core::preview::{PreviewOutcome, PreviewPhase, PreviewSlot, SidePanel};
use winder_core::state::{Command, WindowState};
use winder_core::task::{ItemId, PaneId};
use winder_core::view::ViewMode;
use winder_shell::boundary;
use winder_shell::preview::PreviewReport;
use winder_shell::{log_debug, log_info, log_warn};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, IDC_SIZEWE, KillTimer, LoadCursorW, SB_BOTTOM, SB_LINEDOWN, SB_LINEUP,
    SB_PAGEDOWN, SB_PAGEUP, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS,
    SIF_RANGE, SetCursor, SetTimer, WHEEL_DELTA, WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR, WM_SIZE,
    WM_VSCROLL, WS_CHILD, WS_CLIPCHILDREN, WS_VSCROLL,
};

use super::column_measure::{self, ColumnPoint};
use super::{Inner, dispatch};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_SIDE_DIVIDER, CLASS_SIDE_PANEL, IDC_SIDE_DIVIDER, IDC_SIDE_PANEL, TIMER_SELECTION_READ,
};
use crate::layout::{MainLayout, SIDE_DIVIDER_DIP, SideRects, px_to_dip, side_width_px};
use crate::read_queue::ReadQueue;
use crate::thumbs::{ThumbCache, ThumbKey};
use crate::win::details::{self, DETAILS_ROW_DIP, DetailsView};
use crate::win::explorer::{ExplorerHost, SelectionReader};
use crate::win::side_panel::{
    BigIcons, Dib, HandlerView, InfoView, PreviewView, paint_preview, preview_regions,
};
use crate::win::{
    Painter, client_rect, create_window, fill, panicked, place, preview_host, record_panic,
    set_visible,
};

/// 메시지 1개당 선택 복사 시간 상한 (NFR-03 50 ms 안, 나머지는 `reduce` · 그리기 몫).
pub(crate) const SELECTION_SLICE: Duration = Duration::from_millis(16);
/// 휠 1칸 = 세부 정보 줄 수.
const WHEEL_ROWS: i32 = 3;

/// 경계 끌기 상태.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// 누른 곳 (화면 x).
    start_x: i32,
    /// 누를 때 패널 폭 (픽셀).
    start_width: i32,
    /// 지금 폭 (픽셀).
    width: i32,
}

/// 오른쪽 패널에 그릴 내용 (바뀐 때만 다시 그림).
#[derive(Debug, Clone, PartialEq, Eq)]
enum SideView {
    Off,
    Preview(PreviewView),
    Details(DetailsView),
}

/// 창당 미리보기 · 오른쪽 패널 화면 상태 (`Inner::preview_ui`, UI 스레드 전용).
#[derive(Debug, Default)]
pub(crate) struct PreviewUi {
    /// 오른쪽 패널 창 (처음 켤 때 만듦).
    panel: HWND,
    /// 경계 창.
    divider: HWND,
    /// 마지막 배치 계산의 패널 자리 ([`reserve_side`]).
    side: Option<SideRects>,
    /// 썸네일 그림.
    thumbs: ThumbCache<Dib>,
    /// 큰 아이콘.
    icons: BigIcons,
    /// 마지막으로 그리게 한 내용.
    painted: Option<SideView>,
    /// [그룹] 단추 활성 (마지막 반영 값).
    group_enabled: Option<bool>,
    /// 세부 정보 세로 스크롤 (픽셀).
    scroll: i32,
    /// 이어 읽는 큰 선택 (pane 마다 1개: 고른 보기, 읽개).
    reading: ReadQueue<(Weak<ExplorerHost>, SelectionReader)>,
    /// 기본 보기 pane 별 마지막으로 보낸 선택이 1개면 그 항목 (미리보기 창 대상).
    singles: HashMap<PaneId, ItemId>,
    /// 처리기 미리보기 끔을 기록했는지.
    disabled_logged: bool,
    /// 경계 끌기.
    drag: Option<Drag>,
}

// ---------- 배치 ----------

/// 배치 계산 (창 호출 없음, 순수 계산만, 자주 불림): 오른쪽 패널이 켜져 있으면 (`WindowState.side_panel`)
/// `layout.panes` 의 오른쪽에서 패널 폭 (`side_width` DIP → 픽셀, 200 DIP ~ 창 폭 절반, BR-C-38) 을 떼어 낸다
/// (pane 의 `area` · `header` · `strip` · `content` 모두, [`crate::layout::reserve_side`]). 꺼져 있으면 그대로.
pub(crate) fn reserve_side(inner: &Inner, layout: &mut MainLayout) {
    let (panel, width) = {
        let state = inner.state.borrow();
        (state.side_panel, state.side_width)
    };
    let side = if panel == SidePanel::None {
        None
    } else {
        crate::layout::reserve_side(layout, width, inner.dpi())
    };
    if let Ok(mut ui) = inner.preview_ui.try_borrow_mut() {
        ui.side = side;
    }
}

/// 배치 (주 창 `layout`, pane 배치 뒤): `layout` = [`reserve_side`] 를 거친 결과. 오른쪽 패널 · 경계 창을 (처음
/// 필요하면 만들어) 떼어 낸 자리로 옮기거나 숨기고, 미리보기 창 자리면 `win::preview_host::place(SidePanel, ..)`.
pub(crate) fn layout(inner: &Inner, layout: &MainLayout) {
    let _ = layout;
    let kind = inner.state.borrow().side_panel;
    let side = inner.preview_ui.borrow().side;
    let Some(rects) = side.filter(|_| kind != SidePanel::None) else {
        let (panel, divider) = {
            let ui = inner.preview_ui.borrow();
            (ui.panel, ui.divider)
        };
        set_visible(panel, false);
        set_visible(divider, false);
        if !panel.is_invalid() {
            preview_host::place(inner, PreviewSlot::SidePanel, panel, Rect::default());
        }
        return;
    };
    let Some((panel, divider)) = ensure_windows(inner) else {
        return;
    };
    place(panel, rects.panel);
    set_visible(panel, true);
    place(divider, rects.divider);
    set_visible(divider, true);
    update_scroll(inner);
    place_slot(inner);
}

/// 패널 · 경계 창 (없으면 만듦, 실패 = Error 로그 후 `None`).
fn ensure_windows(inner: &Inner) -> Option<(HWND, HWND)> {
    let (panel, divider) = {
        let ui = inner.preview_ui.borrow();
        (ui.panel, ui.divider)
    };
    if !panel.is_invalid() && !divider.is_invalid() {
        return Some((panel, divider));
    }
    let parent = inner.hwnd.get();
    let created = create_window(
        CLASS_SIDE_PANEL,
        "",
        WS_CHILD | WS_CLIPCHILDREN | WS_VSCROLL,
        WINDOW_EX_STYLE::default(),
        Some(parent),
        IDC_SIDE_PANEL,
    )
    .and_then(|panel| {
        create_window(
            CLASS_SIDE_DIVIDER,
            "",
            WS_CHILD,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_SIDE_DIVIDER,
        )
        .map(|divider| (panel, divider))
    });
    match created {
        Ok((panel, divider)) => {
            {
                let mut ui = inner.preview_ui.borrow_mut();
                ui.panel = panel;
                ui.divider = divider;
                ui.painted = None;
            }
            Some((panel, divider))
        }
        Err(error) => {
            winder_shell::log_error!("오른쪽 패널을 만들지 못함: {error}");
            None
        }
    }
}

/// 미리보기 창 처리기 자리 알림 (미리보기 창이 아니면 빈 사각형 = 자리 창 크기 0).
fn place_slot(inner: &Inner) {
    let panel = inner.preview_ui.borrow().panel;
    if panel.is_invalid() {
        return;
    }
    let rect = if inner.state.borrow().side_panel == SidePanel::Preview {
        preview_regions(client_rect(panel), inner.dpi()).0
    } else {
        Rect::default()
    };
    preview_host::place(inner, PreviewSlot::SidePanel, panel, rect);
}

// ---------- 미리보기 효과 · 결과 ----------

/// `Effect::LoadPreview(slot, item)` (머묾 끝 → 처리기 로딩): `win::preview_host::load`. 처리기 미리보기를 끈 창
/// (`preview_disabled`) 에는 `reduce` 가 이 효과를 내지 않는다. 주 창이 이 함수 뒤에 시간 감시를 시작한다.
pub(crate) fn load(inner: &Inner, slot: PreviewSlot, item: &ItemId) {
    preview_host::load(inner, slot, item);
}

/// `Effect::UnloadPreview(slot)`: `win::preview_host::unload`. 썸네일 · 정보 표시는 `WindowState.preview` 를
/// 따라 [`render`] 가 바꾼다. 주 창이 그 자리 타이머를 먼저 멈춘다.
pub(crate) fn unload(inner: &Inner, slot: PreviewSlot) {
    preview_host::unload(inner, slot);
}

/// `Effect::CancelPreviewCall` (LC-40, 5 s): `win::preview_host::cancel_call`.
pub(crate) fn cancel_call(inner: &Inner) {
    preview_host::cancel_call(inner);
}

/// `Effect::AbandonPreviewThread` (LC-40, +1 s): `win::preview_host::abandon` (버린 수 판정 · 끔은 `reduce`).
pub(crate) fn abandon_thread(inner: &Inner) {
    preview_host::abandon(inner);
}

/// 미리보기 스레드 결과 (우편함 `UiEvent::Preview`): 지금 세대 (`win::preview_host` 가 발급) 가 아니면 버리고,
/// 맞으면 `Command::PreviewReported(slot, item, outcome)` 를 `dispatch` 한다. 측정 지점
/// (`column_measure::point`: `PreviewShown` · `PreviewUnloaded`). `Unloaded` 는 해제한 대상의 것이라 (지금
/// 대상이 이미 없음) 측정 지점만 (core 는 `Unloaded` 로 상태를 바꾸지 않음).
pub(crate) fn on_report(inner: &Inner, report: PreviewReport) {
    if report.outcome == PreviewOutcome::Unloaded {
        column_measure::point(ColumnPoint::PreviewUnloaded);
        return;
    }
    let Some(elapsed) = preview_host::accept(inner, &report) else {
        log_debug!("늦은 미리보기 결과 버림 (세대 {})", report.generation);
        return;
    };
    let extension = preview_host::target_extension(inner);
    let ms = elapsed.as_millis();
    match &report.outcome {
        PreviewOutcome::Shown => {
            column_measure::point(ColumnPoint::PreviewShown);
            log_debug!("미리보기 표시 (확장자 {extension}, {ms} ms)");
        }
        PreviewOutcome::NoHandler => log_info!("미리보기 처리기 없음 (확장자 {extension})"),
        PreviewOutcome::Failed(summary) => {
            log_warn!("미리보기 실패 (확장자 {extension}, {summary}, {ms} ms)");
        }
        PreviewOutcome::Unloaded => {}
    }
    dispatch(
        inner,
        Command::PreviewReported(report.slot, report.item, report.outcome),
    );
}

// ---------- 기본 보기 선택 ----------

/// 기본 보기 선택 변경 (`DShellFolderViewEvents` `SelectionChanged`, 모든 pane): 그 pane 기본 보기의 선택 항목
/// (화면 순서) 을 `Command::DefaultViewSelection(pane, items)` 로 보낸다 (미리보기 창 대상 · 세부 정보 대상 ·
/// 칼럼뷰 전환 때 열 0 선택, BR-C-17 · 39). 큰 선택 (Ctrl+A) 은 메시지 1개당 [`SELECTION_SLICE`] 까지만 복사하고
/// 나머지는 [`TIMER_SELECTION_READ`] 로 이어 읽은 뒤 1번 보낸다 (NFR-03).
pub(crate) fn on_default_selection(inner: &Inner, pane: PaneId) {
    let Some(browser) = inner.browser(pane) else {
        return;
    };
    let Some(mut reader) = browser.read_selection() else {
        return;
    };
    // 다른 pane 의 읽기는 그대로 이어진다 (남은 것이 없어지면 타이머가 스스로 멈춤).
    inner.preview_ui.borrow_mut().reading.cancel(pane);
    if reader.step(Some(Instant::now() + SELECTION_SLICE)) {
        finish_selection(inner, pane, reader);
        return;
    }
    log_debug!("기본 보기 큰 선택 이어 읽기 ({}개)", reader.len());
    inner
        .preview_ui
        .borrow_mut()
        .reading
        .put_back(pane, (Rc::downgrade(&browser), reader));
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 반복 타이머 (같은 번호 = 다시 시작), 타이머 함수는 이 모듈의 `extern "system"` 함수.
    unsafe { SetTimer(Some(hwnd), TIMER_SELECTION_READ, 1, Some(selection_timer)) };
}

/// 큰 선택 이어 읽기 타이머 함수 (메시지 루프의 `DispatchMessageW` 가 부름, 주 창 프로시저를 거치지 않음).
extern "system" fn selection_timer(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    if panicked() {
        return;
    }
    let result = boundary::catch_panic("기본 보기 선택 이어 읽기", || {
        if let Some(inner) = super::current() {
            continue_selection(&inner);
        }
    });
    if let Err(error) = result {
        record_panic(error);
    }
}

fn continue_selection(inner: &Inner) {
    let job = inner.preview_ui.borrow_mut().reading.take_next();
    let Some((pane, (host, mut reader))) = job else {
        stop_selection_timer(inner);
        return;
    };
    // 탭 전환 · 분할 제거로 이 번호의 보기가 바뀌었으면 버린다 (돌아온 탭은 선택을 다시 읽음).
    let same_view = |inner: &Inner| {
        inner
            .browser(pane)
            .is_some_and(|now| host.ptr_eq(&Rc::downgrade(&now)))
    };
    if !same_view(inner) {
        return;
    }
    let done = reader.step(Some(Instant::now() + SELECTION_SLICE));
    if !done {
        let mut ui = inner.preview_ui.borrow_mut();
        ui.reading.put_back(pane, (host, reader));
    } else if same_view(inner) && !inner.preview_ui.borrow().reading.has(pane) {
        finish_selection(inner, pane, reader);
    }
}

fn stop_selection_timer(inner: &Inner) {
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    let _ = unsafe { KillTimer(Some(inner.hwnd.get()), TIMER_SELECTION_READ) };
}

fn finish_selection(inner: &Inner, pane: PaneId, reader: SelectionReader) {
    let items = reader.into_items();
    {
        let mut ui = inner.preview_ui.borrow_mut();
        match items.as_slice() {
            [only] => {
                ui.singles.insert(pane, only.clone());
            }
            _ => {
                ui.singles.remove(&pane);
            }
        }
    }
    dispatch(inner, Command::DefaultViewSelection(pane, items));
}

// ---------- 화면 반영 · 그리기 ----------

/// 화면 반영 (주 창 `render` 반복마다): 명령 모음 [그룹] 활성 (칼럼뷰 중 비활성), 처리기 미리보기 끔 기록,
/// 오른쪽 패널 내용이 바뀌면 썸네일 변환 · 스크롤 범위 · 다시 그리기. 상태가 그대로면 비교만 하고 돌아간다.
pub(crate) fn render(inner: &Inner) {
    let (column, disabled) = {
        let state = inner.state.borrow();
        (
            state
                .active_pane()
                .is_some_and(|p| p.view.mode == ViewMode::Column),
            state.preview_disabled,
        )
    };
    let group_changed = {
        let mut ui = inner.preview_ui.borrow_mut();
        if disabled && !ui.disabled_logged {
            ui.disabled_logged = true;
            log_warn!(
                "이 창의 처리기 미리보기를 끔 (버린 미리보기 스레드 수 초과, 썸네일 · 정보만)"
            );
        }
        let changed = ui.group_enabled != Some(!column);
        ui.group_enabled = Some(!column);
        changed
    };
    if group_changed && let Some(toolbar) = inner.toolbar.get() {
        toolbar.set_group_enabled(!column);
    }

    let view = side_view(inner);
    let (panel, changed) = {
        let mut ui = inner.preview_ui.borrow_mut();
        let changed = ui.painted.as_ref() != Some(&view);
        if changed {
            if !matches!(
                (&ui.painted, &view),
                (Some(SideView::Details(_)), SideView::Details(_))
            ) {
                ui.scroll = 0;
            }
            ui.painted = Some(view.clone());
        }
        (ui.panel, changed)
    };
    if !changed || panel.is_invalid() {
        return;
    }
    if let SideView::Preview(preview) = &view {
        ensure_thumbnail(inner, preview);
    }
    update_scroll(inner);
    place_slot(inner);
    // SAFETY: 우리 패널 창 전체를 다시 그리게 한다 (자식 처리기 자리 창은 `WS_CLIPCHILDREN` 으로 제외).
    let _ = unsafe { InvalidateRect(Some(panel), None, true) };
}

/// 지금 상태의 오른쪽 패널 내용.
fn side_view(inner: &Inner) -> SideView {
    let state = inner.state.borrow();
    match state.side_panel {
        SidePanel::None => SideView::Off,
        SidePanel::Details => SideView::Details(DetailsView::of(state.preview.details.as_ref())),
        SidePanel::Preview => {
            let ui = inner.preview_ui.borrow();
            SideView::Preview(preview_view(&state, &ui.singles))
        }
    }
}

/// 미리보기 창 내용 (BR-C-39): 대상 = 활성 pane (칼럼뷰 = 마지막 열 선택 1개의 파일 · zip, 기본 보기 = 보낸 선택
/// 1개), 정보 = 그 대상 것만, 처리기 단계 = 그 대상 것만.
fn preview_view(state: &WindowState, singles: &HashMap<PaneId, ItemId>) -> PreviewView {
    let pane = state.active_pane();
    let mut icon = None;
    let target = pane.and_then(|p| match &p.column {
        Some(model) => {
            let last = model.columns.last()?;
            if last.selection.items.len() != 1 {
                return None;
            }
            match preview_target(model) {
                PreviewTarget::File(item) => {
                    icon = last
                        .items
                        .iter()
                        .find(|i| i.id == item)
                        .and_then(|i| i.icon);
                    Some(item)
                }
                _ => None,
            }
        }
        None => singles.get(&p.id).cloned(),
    });
    let info = state
        .preview
        .info
        .as_ref()
        .filter(|info| target.as_ref() == Some(&info.item))
        .map(|info| InfoView {
            name: info.name.clone(),
            type_text: info.type_text.clone(),
            size_text: info.size_text.clone(),
            modified_text: info.modified_text.clone(),
            folder: info.size.is_none(),
            thumb: info.thumbnail.as_ref().map(|t| (t.width, t.height)),
            serial: state.preview.info_serial,
        });
    let handler = match (&state.preview.phase, &target) {
        (PreviewPhase::Shown(item), Some(target)) if item == target => HandlerView::Shown,
        (PreviewPhase::Failed(item, _), Some(target)) if item == target => HandlerView::Failed,
        _ => HandlerView::Waiting,
    };
    PreviewView {
        target,
        info,
        handler,
        icon,
    }
}

/// 썸네일 캐시 키 (그림 장변 · 창 DPI).
fn thumb_key(item: &ItemId, size: (u32, u32), dpi: u32) -> ThumbKey {
    ThumbKey {
        item: item.clone(),
        size_px: size.0.max(size.1),
        dpi,
    }
}

/// 지금 정보의 썸네일을 캐시에 (정보 1번마다 픽셀 → DIB 1회 변환, LC-42). 파일 내용만 바뀌면 키가 같으므로, 새
/// 정보가 오면 캐시에 있어도 바꾼다.
fn ensure_thumbnail(inner: &Inner, view: &PreviewView) {
    let (Some(target), Some(info)) = (&view.target, &view.info) else {
        return;
    };
    let Some(size) = info.thumb else {
        return;
    };
    let key = thumb_key(target, size, inner.dpi());
    let state = inner.state.borrow();
    let picture = state
        .preview
        .info
        .as_ref()
        .filter(|info| info.item == *target)
        .and_then(|info| info.thumbnail.as_ref());
    // 빠진 그림은 여기서 Drop (DeleteObject).
    inner
        .preview_ui
        .borrow_mut()
        .thumbs
        .renew(key, info.serial, || {
            let dib = picture.and_then(|t| Dib::from_bgra(t.width, t.height, &t.bgra));
            if dib.is_none() {
                log_debug!("썸네일 그림을 만들지 못함 ({}x{})", size.0, size.1);
            }
            dib.map(|dib| (dib.width, dib.height, dib))
        });
}

/// 세부 정보 스크롤 범위 · 위치 (미리보기 창 · 꺼짐 = 범위 0 = 스크롤 막대 숨김). 빌림 없이 부른다
/// (`SetScrollInfo` 가 `WM_SIZE` 를 보낼 수 있음).
fn update_scroll(inner: &Inner) {
    let panel = inner.preview_ui.borrow().panel;
    if panel.is_invalid() {
        return;
    }
    let dpi = inner.dpi();
    let content = match side_view(inner) {
        SideView::Details(view) => details::content_height(&view, dpi),
        _ => 0,
    };
    let visible = client_rect(panel).height();
    let scroll = {
        let mut ui = inner.preview_ui.borrow_mut();
        ui.scroll = details::clamp_scroll(ui.scroll, content, visible);
        ui.scroll
    };
    let info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: (content - 1).max(0),
        nPage: u32::try_from(visible.max(0)).unwrap_or(0),
        nPos: scroll,
        nTrackPos: 0,
    };
    // SAFETY: 우리 패널 창의 세로 스크롤 막대, 크기를 채운 지역 구조체.
    unsafe { SetScrollInfo(panel, SB_VERT, &info, true) };
}

/// 오른쪽 패널 창 메시지 (`win/side_panel.rs` `side_panel_proc`). `None` = 기본 처리.
pub(crate) fn panel_message(
    inner: &Inner,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    let _ = lparam;
    match msg {
        WM_ERASEBKGND if crate::win::erase_deferred(hwnd) => Some(LRESULT(1)),
        WM_ERASEBKGND => {
            fill(
                HDC(wparam.0 as *mut _),
                client_rect(hwnd),
                inner.palette().background,
            );
            Some(LRESULT(1))
        }
        WM_PAINT => {
            paint_panel(inner, hwnd);
            Some(LRESULT(0))
        }
        WM_SIZE => {
            update_scroll(inner);
            place_slot(inner);
            None
        }
        WM_VSCROLL => {
            let row = scale(DETAILS_ROW_DIP, inner.dpi());
            let page = client_rect(hwnd).height();
            let code = (wparam.0 & 0xFFFF) as i32;
            let track = ((wparam.0 >> 16) & 0xFFFF) as i32;
            let current = inner.preview_ui.borrow().scroll;
            let next = match code {
                x if x == SB_LINEUP.0 => current - row,
                x if x == SB_LINEDOWN.0 => current + row,
                x if x == SB_PAGEUP.0 => current - page,
                x if x == SB_PAGEDOWN.0 => current + page,
                x if x == SB_THUMBTRACK.0 => track,
                x if x == SB_TOP.0 => 0,
                x if x == SB_BOTTOM.0 => i32::MAX,
                _ => current,
            };
            scroll_to(inner, hwnd, next);
            Some(LRESULT(0))
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from(((wparam.0 >> 16) & 0xFFFF) as u16 as i16);
            let row = scale(DETAILS_ROW_DIP, inner.dpi());
            let current = inner.preview_ui.borrow().scroll;
            let steps = delta * WHEEL_ROWS / i32::from(WHEEL_DELTA as u16);
            scroll_to(inner, hwnd, current - steps * row);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// 세부 정보 스크롤 이동 (바뀌면 범위 다시 · 다시 그리기).
fn scroll_to(inner: &Inner, hwnd: HWND, scroll: i32) {
    if inner.state.borrow().side_panel != SidePanel::Details {
        return;
    }
    let before = {
        let mut ui = inner.preview_ui.borrow_mut();
        std::mem::replace(&mut ui.scroll, scroll)
    };
    update_scroll(inner);
    if inner.preview_ui.borrow().scroll != before {
        // SAFETY: 우리 패널 창 전체를 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, true) };
    }
}

/// 오른쪽 패널 그리기 (`WM_PAINT`).
fn paint_panel(inner: &Inner, hwnd: HWND) {
    let painter = Painter::begin(hwnd);
    let hdc = painter.hdc();
    let client = client_rect(hwnd);
    let palette = inner.palette();
    let dpi = inner.dpi();
    fill(hdc, client, palette.background);
    let view = side_view(inner);
    let Ok(mut ui) = inner.preview_ui.try_borrow_mut() else {
        return;
    };
    let ui = &mut *ui;
    inner.with_font(|font| match &view {
        SideView::Off => {}
        SideView::Details(details_view) => {
            details::paint(hdc, client, details_view, ui.scroll, &palette, font, dpi);
        }
        SideView::Preview(preview) => {
            let thumb = match (&preview.target, preview.info.as_ref().and_then(|i| i.thumb)) {
                (Some(target), Some(size)) => ui.thumbs.peek(&thumb_key(target, size, dpi)),
                _ => None,
            };
            paint_preview(
                hdc,
                client,
                preview,
                thumb,
                &mut ui.icons,
                &palette,
                font,
                dpi,
            );
        }
    });
}

// ---------- 경계 끌기 ----------

/// 오른쪽 패널 경계 창 메시지 (`win/side_panel.rs` `divider_proc`): 누르면 붙잡기, 움직이면 경계 창만 옮기고,
/// 놓으면 `Command::SideWidth(DIP)` 1회 (200 DIP ~ 창 폭 절반). 붙잡기를 잃으면 원래 배치로.
pub(crate) fn divider_message(
    inner: &Inner,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    let _ = (wparam, lparam);
    match msg {
        WM_ERASEBKGND if crate::win::erase_deferred(hwnd) => Some(LRESULT(1)),
        WM_ERASEBKGND => {
            fill(
                HDC(wparam.0 as *mut _),
                client_rect(hwnd),
                inner.palette().separator,
            );
            Some(LRESULT(1))
        }
        WM_PAINT => {
            let painter = Painter::begin(hwnd);
            fill(painter.hdc(), client_rect(hwnd), inner.palette().separator);
            Some(LRESULT(0))
        }
        WM_SETCURSOR => {
            // SAFETY: 시스템 커서 (모듈 없음), 지금 커서로 지정.
            unsafe {
                if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
                    SetCursor(Some(cursor));
                }
            }
            Some(LRESULT(1))
        }
        WM_LBUTTONDOWN => {
            let width = inner.preview_ui.borrow().side.map(|s| s.panel.width());
            if let (Some(width), Some(x)) = (width, cursor_x()) {
                inner.preview_ui.borrow_mut().drag = Some(Drag {
                    start_x: x,
                    start_width: width,
                    width,
                });
                // SAFETY: 우리 경계 창이 마우스를 붙잡는다 (놓을 때 푼다).
                unsafe { SetCapture(hwnd) };
            }
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            drag_move(inner, hwnd);
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            drag_move(inner, hwnd);
            let drag = inner.preview_ui.borrow_mut().drag.take();
            // SAFETY: 이 스레드의 붙잡기를 푼다 (`WM_CAPTURECHANGED` 가 동기로 옴, 끌기는 이미 꺼냄).
            let _ = unsafe { ReleaseCapture() };
            if let Some(drag) = drag {
                let dip = px_to_dip(drag.width, inner.dpi());
                dispatch(inner, Command::SideWidth(dip));
                // 폭 값이 그대로면 (반올림 · 범위 끝) 다시 배치가 없으므로 경계 창 자리를 되돌린다.
                super::layout(inner);
            }
            Some(LRESULT(0))
        }
        WM_CAPTURECHANGED => {
            if inner.preview_ui.borrow_mut().drag.take().is_some() {
                super::layout(inner);
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// 끌기 중 폭 (범위 안) → 경계 창만 옮김.
fn drag_move(inner: &Inner, divider: HWND) {
    let Some(x) = cursor_x() else {
        return;
    };
    let dpi = inner.dpi();
    let window_width = client_rect(inner.hwnd.get()).width();
    let moved = {
        let mut ui = inner.preview_ui.borrow_mut();
        let side = ui.side;
        let (Some(drag), Some(side)) = (ui.drag.as_mut(), side) else {
            return;
        };
        let wanted = drag.start_width + (drag.start_x - x);
        let width = side_width_px(px_to_dip(wanted, dpi), dpi, window_width);
        if width == drag.width {
            None
        } else {
            drag.width = width;
            let right = side.panel.right;
            let divider_width = scale(SIDE_DIVIDER_DIP, dpi);
            let left = right - width - divider_width;
            Some(Rect::new(
                left,
                side.divider.top,
                left + divider_width,
                side.divider.bottom,
            ))
        }
    };
    if let Some(rect) = moved {
        place(divider, rect);
    }
}

/// 마우스 화면 x.
fn cursor_x() -> Option<i32> {
    let mut point = POINT::default();
    // SAFETY: out 변수는 지역.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some(point.x)
}

// ---------- 정리 ----------

/// 창을 닫는 정리 (주 창 자식 창이 아직 있을 때, `win::preview_host::teardown` 앞): 이어 읽기 타이머, 썸네일 ·
/// 아이콘 해제. 패널 · 경계 창은 주 창과 함께 없어진다 (패널 안 처리기 자리 창 = 미리보기 스레드 소유라, 여기서
/// 패널을 먼저 파괴하면 UI 스레드가 그 스레드를 기다릴 수 있음, `preview_host` 머리말).
pub(crate) fn teardown(inner: &Inner) {
    stop_selection_timer(inner);
    let mut ui = inner.preview_ui.borrow_mut();
    ui.reading.clear();
    ui.thumbs.clear();
    ui.icons.clear();
    ui.singles.clear();
    ui.painted = None;
    ui.drag = None;
}
