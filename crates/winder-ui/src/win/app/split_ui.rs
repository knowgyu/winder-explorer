//! U5 분할 화면 (계획 Step S8 · S9, LC-49 · 50 · 51).
//!
//! - pane 대기열 (LC-49, NFR Design Q1-A · Q2-A): `Effect::ShowPane` · `ParkPane` 을 받아 [해제 먼저, 생성은
//!   받은 순서 (활성 pane → 번호)] 로 줄 세우고 앱 메시지 1개에 1개씩 처리한다. 대기 띠 · 머리 줄 창은 처음
//!   보일 때 바로 만들고 숨길 때 남겨 둔다 (가벼움). 기본 보기 (셸 보기) · 칼럼뷰 창은 숨길 때 없애고 다시
//!   보일 때 pane 의 보존 위치 · 보기로 다시 만든다
//! - 경계 끌기 (LC-50): 주 창 클라이언트의 경계 띠 위 커서 · `SetCapture` 끌기 · 두 번 클릭 = 균등.
//!   [`SPLITTER_LIVE`] = 끄는 동안 바로 다시 배치 (거짓이면 놓을 때만, NFR Design Q4-A 대체)
//! - 활성 pane (LC-51): 마우스 누름 · 키 입력 때 그 창이 속한 pane 을 활성화 (`ActivatePane`, 포커스 없음),
//!   활성 테두리 = 주 창 `WM_PAINT` 에서 보이는 pane 2개 이상일 때 강조색 (BR-S-16)

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winder_core::layout::{LayoutKind, Splitter, drag_ratio};
use winder_core::state::{Command, Residency};
use winder_core::task::PaneId;
use winder_shell::{log_debug, log_error, log_warn};
use windows::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, GetFocus, ReleaseCapture, SetCapture,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessagePos, GetWindowRect, IDC_SIZEALL, IDC_SIZENS, IDC_SIZEWE, LoadCursorW, MSG,
    PostMessageW, SetCursor, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN,
};

use super::{
    Inner, PaneUi, column_ui, computed_layout, create_window, dispatch, focus_content,
    show_default_view,
};
use crate::geometry::{Rect, scale};
use crate::ids::{CLASS_PANE_STATUS, IDC_PANE_STATUS_FIRST};
use crate::layout::SplitterBand;
use crate::nav::BrowserSlot;
use crate::win::{WM_APP_SPLIT, fill};

/// 끄는 동안 바로 다시 배치 (거짓 = 놓을 때만, NFR Design Q4-A 대체 조건).
/// S22 측정 (경계 끌기 UI 최대 51.5 · 55.7 ms > 50 ms) 으로 대체 방식 사용: 끄는 동안 반투명 경계 선만 옮기고
/// 놓을 때 1회 배치.
pub(crate) const SPLITTER_LIVE: bool = false;

/// 대기열 일 1개.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// 셸 보기 · 칼럼뷰 창 해제.
    Release(PaneId),
    /// 연속 배치 중 미룬 비활성 pane 의 머리 줄 · 기본 보기 배치 (실행 때 최신 사각형).
    Resize(PaneId),
    /// 셸 보기 만들기 (pane 의 보존 보기, 첫 이동 없음).
    Create(PaneId),
    /// 방금 만든 셸 보기의 첫 이동 (pane 의 보존 위치, D-U5-02).
    Navigate(PaneId),
}

/// 경계 끌기 중.
#[derive(Debug, Clone, Copy)]
struct Drag {
    splitter: Splitter,
    /// 누른 경계 띠 (주 창 클라이언트 좌표).
    band: Rect,
    /// 끄는 동안 보이는 반투명 경계 선 ([`SPLITTER_LIVE`] 거짓일 때).
    ghost: Option<windows::Win32::Foundation::HWND>,
}

/// U5 분할 화면 상태 (UI 스레드 전용).
#[derive(Debug, Default)]
pub(crate) struct SplitUi {
    jobs: VecDeque<Job>,
    posted: bool,
    drag: Option<Drag>,
    /// 마지막 경계 누름 (두 번 클릭 판정).
    last_press: Option<(Splitter, Instant)>,
}

// ---------- pane 대기열 (LC-49) ----------

/// `Effect::ShowPane`: 대기 띠 · 머리 줄을 (처음이면) 만들고 셸 보기 생성을 줄 세운다.
pub(crate) fn show_pane(inner: &Inner, pane: PaneId) {
    if let Err(error) = ensure_frame(inner, pane) {
        log_error!("pane {} 부품을 만들지 못했습니다: {error}", pane.0);
        return;
    }
    {
        let mut ui = inner.split_ui.borrow_mut();
        // U15: 해제 전에 다시 보이면 (탭 전환 = 같은 pane 번호를 다른 탭 상태로 재사용) 셸 보기는 남아 있으므로
        // 보존 위치로 다시 이동해야 한다.
        let swapped = ui.jobs.contains(&Job::Release(pane));
        ui.jobs.retain(|j| {
            *j != Job::Release(pane) && *j != Job::Create(pane) && *j != Job::Navigate(pane)
        });
        ui.jobs.push_back(Job::Create(pane));
        if swapped {
            ui.jobs.push_back(Job::Navigate(pane));
        }
    }
    post(inner);
}

/// `Effect::ParkPane`: 해제를 생성보다 앞에 줄 세운다 (해제 먼저, NFR Design Q2-A).
pub(crate) fn park_pane(inner: &Inner, pane: PaneId) {
    {
        let mut ui = inner.split_ui.borrow_mut();
        ui.jobs.retain(|j| {
            *j != Job::Release(pane) && *j != Job::Create(pane) && *j != Job::Navigate(pane)
        });
        let at = ui
            .jobs
            .iter()
            .position(|j| matches!(j, Job::Create(_)))
            .unwrap_or(ui.jobs.len());
        ui.jobs.insert(at, Job::Release(pane));
    }
    post(inner);
}

// 좌표를 복사하지 않고 실행 시 최신 배치를 읽는다. 연속 입력 중 대기열은 pane당 한 건이다.
impl SplitUi {
    fn queue_resize(&mut self, pane: PaneId) {
        if !self.jobs.contains(&Job::Resize(pane)) {
            // 기존 보기 위치부터 맞춰 새 보기 초기화 동안 가려지지 않게 한다.
            let at = self
                .jobs
                .iter()
                .position(|job| matches!(job, Job::Create(_) | Job::Navigate(_)))
                .unwrap_or(self.jobs.len());
            self.jobs.insert(at, Job::Resize(pane));
        }
    }
    fn cancel_resizes(&mut self) {
        self.jobs.retain(|job| !matches!(job, Job::Resize(_)));
    }
}

pub(super) fn cancel_resizes(inner: &Inner) {
    inner.split_ui.borrow_mut().cancel_resizes();
}

pub(super) fn schedule_resize(inner: &Inner, pane: PaneId) {
    inner.split_ui.borrow_mut().queue_resize(pane);
    post(inner);
}

/// 미뤄 둔 pane 배치: 머리 줄 + 기본 보기 (마지막 [`super::layout_panes`] 가 남긴 사각형).
fn resize(inner: &Inner, pane: PaneId) {
    if inner.destroyed.get() {
        return;
    }
    let target = inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .and_then(|p| {
            let rects = p.rects?;
            let browser = p.browsers.current().filter(|_| !p.default_hidden).cloned();
            Some((rects, browser))
        });
    let Some((rects, browser)) = target else {
        return;
    };
    super::layout_pane_header(inner, pane, rects.header);
    if let Some(browser) = browser
        && !rects.content.is_empty()
    {
        browser.set_rect(rects.content);
    }
}

fn post(inner: &Inner) {
    let mut ui = inner.split_ui.borrow_mut();
    if ui.posted || ui.jobs.is_empty() {
        return;
    }
    // SAFETY: 우리 주 창에 앱 메시지. 게시 실패 시 다음 요청에서 재시도한다.
    ui.posted =
        unsafe { PostMessageW(Some(inner.hwnd.get()), WM_APP_SPLIT, WPARAM(0), LPARAM(0)) }.is_ok();
}

/// `WM_APP_SPLIT`: 대기열 일 1개 처리 → 남았으면 다음 메시지.
pub(crate) fn on_job(inner: &Inner) {
    let job = {
        let mut ui = inner.split_ui.borrow_mut();
        ui.posted = false;
        ui.jobs.pop_front()
    };
    match job {
        Some(Job::Resize(pane)) => resize(inner, pane),
        Some(Job::Release(pane)) => release(inner, pane),
        Some(Job::Create(pane)) => create(inner, pane),
        Some(Job::Navigate(pane)) => first_navigate(inner, pane),
        None => {}
    }
    post(inner);
}

fn residency(inner: &Inner, pane: PaneId) -> Option<Residency> {
    inner.state.borrow().pane(pane).map(|p| p.residency)
}

/// 대기 띠 · 머리 줄 (처음 보일 때만 만듦, 숨겨도 남김).
fn ensure_frame(inner: &Inner, pane: PaneId) -> winder_core::error::AppResult<()> {
    if inner.panes.borrow().iter().any(|p| p.id == pane) {
        return Ok(());
    }
    let hwnd = inner.hwnd.get();
    let strip = create_window(
        CLASS_PANE_STATUS,
        "",
        windows::Win32::UI::WindowsAndMessaging::WS_CHILD,
        windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE::default(),
        Some(hwnd),
        IDC_PANE_STATUS_FIRST + u16::from(pane.0),
    )?;
    {
        let mut panes = inner.panes.borrow_mut();
        let at = panes.partition_point(|p| p.id < pane);
        panes.insert(
            at,
            PaneUi {
                id: pane,
                browsers: BrowserSlot::default(),
                strip,
                strip_text: String::new(),
                nav_since: None,
                nav_slow: false,
                strip_visible: false,
                rects: None,
                default_hidden: false,
            },
        );
    }
    super::add_input_widgets(inner, hwnd, pane)?;
    super::shell_ui::pane_added(inner);
    // ShowPane 묶음 뒤의 Relayout에서 모든 머리 줄을 한 번에 배치한다.
    Ok(())
}

/// 셸 보기 만들기 (pane 이 그 사이 다시 숨겨졌으면 건너뜀). 실패 = 그 pane 만 오류 (배너 + Warn).
fn create(inner: &Inner, pane: PaneId) {
    if residency(inner, pane) != Some(Residency::Live) {
        return;
    }
    let has_browser = inner
        .panes
        .borrow()
        .iter()
        .any(|p| p.id == pane && p.browsers.current().is_some());
    if !has_browser {
        let started = Instant::now();
        let Some(column) = inner.state.borrow().pane(pane).map(|p| p.column.is_some()) else {
            return;
        };
        let rect = if column {
            Rect::default()
        } else {
            super::pane_content_rect(inner, pane)
        };
        let serial = super::reserve_browser(inner, pane);
        let view = super::pane_view(inner, pane);
        let created = super::ExplorerHost::create_blank(
            inner.hwnd.get(),
            rect,
            pane,
            serial,
            &view,
            inner.sender.clone(),
        );
        match created {
            Ok(host) => {
                if let Some(p) = inner.panes.borrow_mut().iter_mut().find(|p| p.id == pane) {
                    p.browsers.install(serial, Rc::new(host));
                }
                log_debug!(
                    "pane {} 기본 보기 만듦 ({:.1} ms)",
                    pane.0,
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
            Err(error) => {
                log_warn!("pane {} 기본 보기를 만들지 못했습니다: {error}", pane.0);
                dispatch(inner, Command::NavigationFailed(pane, error));
                return;
            }
        }
        if column {
            show_default_view(inner, pane, false);
        }
        // create_blank가 현재 내용 영역으로 초기화한다. 칼럼뷰는 show_default_view가 배치한다.
        // 첫 이동은 다음 메시지 (대기열 맨 앞, 다른 pane 생성보다 먼저).
        inner
            .split_ui
            .borrow_mut()
            .jobs
            .push_front(Job::Navigate(pane));
        return;
    }
    super::split_measure_shown(inner, pane);
}

/// 방금 만든 셸 보기를 pane 의 보존 위치로 첫 이동 (그 사이 숨겨졌으면 건너뜀). 실패 = 그 pane 만 오류.
fn first_navigate(inner: &Inner, pane: PaneId) {
    if residency(inner, pane) != Some(Residency::Live) {
        return;
    }
    let Some(location) = inner.state.borrow().pane(pane).map(|p| p.location.clone()) else {
        return;
    };
    let Some(host) = inner.browser(pane) else {
        return;
    };
    let started = Instant::now();
    if let Err(error) = host.navigate(&location) {
        log_warn!("pane {} 첫 이동 실패: {error}", pane.0);
        dispatch(inner, Command::NavigationFailed(pane, error));
        return;
    }
    log_debug!(
        "pane {} 첫 이동 ({:.1} ms)",
        pane.0,
        started.elapsed().as_secs_f64() * 1000.0
    );
    super::split_measure_shown(inner, pane);
}

/// 셸 보기 · 칼럼뷰 창 해제 (pane 이 그 사이 다시 보이면 건너뜀). 포커스가 그 pane 에 있었으면 활성 pane 으로.
fn release(inner: &Inner, pane: PaneId) {
    if residency(inner, pane) != Some(Residency::Parked) {
        return;
    }
    // SAFETY: 이 스레드의 포커스 창 조회.
    let focused = unsafe { GetFocus() };
    let browsers = inner
        .panes
        .borrow_mut()
        .iter_mut()
        .find(|p| p.id == pane)
        .map(|p| {
            p.default_hidden = false;
            p.strip_visible = false;
            p.browsers.take_all()
        })
        .unwrap_or_default();
    let had_focus = browsers.iter().any(|b| b.contains(focused))
        || column_ui::view_hwnd(inner, pane).is_some_and(|h| h == focused);
    for browser in browsers {
        browser.destroy();
    }
    column_ui::release_view(inner, pane);
    if had_focus {
        let active = inner.active();
        focus_content(inner, active);
    }
}

/// `Effect::FocusPane`: 그 pane 내용 (기본 보기 · 칼럼뷰 창) 에 포커스.
pub(crate) fn focus_pane(inner: &Inner, pane: PaneId) {
    focus_content(inner, pane);
}

/// `Effect::Relayout`: 다시 배치 + 활성 테두리 다시 그림.
pub(crate) fn relayout(inner: &Inner, resizing: bool) {
    super::layout_panes(inner, resizing);
    // 새 셸 뷰 초기화 전에 이미 배치된 영역을 보여 준다. 비율 변경은 통상 페인트 큐에 맡긴다.
    let creating = inner
        .split_ui
        .borrow()
        .jobs
        .iter()
        .any(|job| matches!(job, Job::Create(_)));
    if creating && !inner.destroyed.get() {
        // SAFETY: 주 창의 무효 영역만 갱신하며 RefCell 빌림을 유지하지 않는다.
        let _ = unsafe { windows::Win32::Graphics::Gdi::UpdateWindow(inner.hwnd.get()) };
    }
}

// ---------- 활성 테두리 (BR-S-16) ----------

/// 주 창 `WM_PAINT` (배경 뒤): 보이는 pane 2개 이상이면 활성 pane 둘레에 강조색 테두리.
pub(crate) fn paint(inner: &Inner, hdc: HDC) {
    super::split_measure::frame_painted();
    let (kind, active) = {
        let state = inner.state.borrow();
        (state.layout.kind, state.active)
    };
    if kind.visible_count() < 2 {
        return;
    }
    let computed = computed_layout(inner);
    let Some(rects) = computed.panes.get(usize::from(active.0)) else {
        return;
    };
    let width = scale(2, inner.dpi()).max(1);
    let area = rects.area;
    let color = inner.palette().selection;
    let outer = Rect::new(
        area.left - width,
        area.top - width,
        area.right + width,
        area.bottom + width,
    );
    fill(
        hdc,
        Rect::new(outer.left, outer.top, outer.right, area.top),
        color,
    );
    fill(
        hdc,
        Rect::new(outer.left, area.bottom, outer.right, outer.bottom),
        color,
    );
    fill(
        hdc,
        Rect::new(outer.left, area.top, area.left, area.bottom),
        color,
    );
    fill(
        hdc,
        Rect::new(area.right, area.top, outer.right, area.bottom),
        color,
    );
}

// ---------- 활성 pane 계기 (BR-S-12) ----------

/// 번역 전 (모든 메시지): 마우스 누름 = 누른 곳의 pane, 키 누름 = 포커스 창의 pane 을 활성화 (포커스 이동 없음).
pub(crate) fn pre_translate(inner: &Inner, msg: &MSG) {
    let point = match msg.message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            // SAFETY: 이 메시지의 화면 좌표 (마지막으로 꺼낸 메시지).
            let pos = unsafe { GetMessagePos() };
            POINT {
                x: i32::from((pos & 0xFFFF) as u16 as i16),
                y: i32::from(((pos >> 16) & 0xFFFF) as u16 as i16),
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // SAFETY: 이 스레드의 포커스 창 조회.
            let focused = unsafe { GetFocus() };
            if focused.is_invalid() {
                return;
            }
            let mut rect = RECT::default();
            // SAFETY: 이 스레드 포커스 창의 화면 사각형 조회 (출력 구조체는 지역 변수).
            if unsafe { GetWindowRect(focused, &mut rect) }.is_err() {
                return;
            }
            POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.top + (rect.bottom - rect.top) / 2,
            }
        }
        _ => return,
    };
    if inner.state.borrow().layout.kind == LayoutKind::One {
        return;
    }
    let mut client = point;
    // SAFETY: 화면 → 우리 주 창 클라이언트 좌표.
    if !unsafe { ScreenToClient(inner.hwnd.get(), &mut client) }.as_bool() {
        return;
    }
    let computed = computed_layout(inner);
    let hit = computed
        .panes
        .iter()
        .position(|r| r.area.contains(client.x, client.y));
    if let Some(index) = hit {
        let pane = PaneId(u8::try_from(index).unwrap_or(0));
        if inner.state.borrow().active != pane {
            dispatch(inner, Command::ActivatePane { pane, focus: false });
        }
    }
}

// ---------- 경계 끌기 (LC-50, BR-S-06) ----------

fn splitter_at(inner: &Inner, x: i32, y: i32) -> Option<SplitterBand> {
    computed_layout(inner)
        .splitters
        .into_iter()
        .find(|s| s.rect.contains(x, y))
}

/// `WM_SETCURSOR` (주 창 클라이언트): 경계 위면 크기 조절 커서. `true` = 처리함.
pub(crate) fn set_cursor(inner: &Inner) -> bool {
    let mut point = POINT::default();
    // SAFETY: 커서 위치 → 클라이언트 좌표.
    unsafe {
        if windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point).is_err()
            || !ScreenToClient(inner.hwnd.get(), &mut point).as_bool()
        {
            return false;
        }
    }
    let splitter = match inner.split_ui.borrow().drag {
        Some(drag) => Some(drag.splitter),
        None => splitter_at(inner, point.x, point.y).map(|s| s.splitter),
    };
    let Some(splitter) = splitter else {
        return false;
    };
    let id = match splitter {
        Splitter::Vertical => IDC_SIZEWE,
        Splitter::Horizontal => IDC_SIZENS,
        Splitter::Cross => IDC_SIZEALL,
    };
    // SAFETY: 시스템 커서.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, id) {
            SetCursor(Some(cursor));
        }
    }
    true
}

/// `WM_LBUTTONDOWN` (주 창): 경계 위면 끌기 시작 (두 번째 누름이 두 번 클릭 시간 안이면 균등). `true` = 처리함.
pub(crate) fn button_down(inner: &Inner, x: i32, y: i32) -> bool {
    let Some(band) = splitter_at(inner, x, y) else {
        return false;
    };
    // SAFETY: 두 번 클릭 간격 조회.
    let double = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
    let repeated = {
        let mut ui = inner.split_ui.borrow_mut();
        let repeated = ui
            .last_press
            .is_some_and(|(s, at)| s == band.splitter && at.elapsed() <= double);
        ui.last_press = if repeated {
            None
        } else {
            Some((band.splitter, Instant::now()))
        };
        repeated
    };
    if repeated {
        dispatch(inner, Command::ResetSplitter(band.splitter));
        return true;
    }
    let ghost = if SPLITTER_LIVE {
        None
    } else {
        create_ghost(inner, band.rect)
    };
    inner.split_ui.borrow_mut().drag = Some(Drag {
        splitter: band.splitter,
        band: band.rect,
        ghost,
    });
    // SAFETY: 우리 주 창이 마우스를 잡음 (놓을 때 풂).
    unsafe { SetCapture(inner.hwnd.get()) };
    true
}

/// `WM_MOUSEMOVE` (주 창): 끄는 중이면 새 비율 (쌓인 이동은 Windows 가 합쳐 마지막 위치만 옴). `true` = 처리함.
pub(crate) fn mouse_move(inner: &Inner, x: i32, y: i32) -> bool {
    let Some(drag) = inner.split_ui.borrow().drag else {
        return false;
    };
    if SPLITTER_LIVE {
        apply_drag(inner, drag.splitter, x, y);
    } else if let Some(ghost) = drag.ghost {
        move_ghost(inner, ghost, &drag, x, y);
    }
    true
}

/// `WM_LBUTTONUP` (주 창): 끌기 끝. `true` = 처리함.
pub(crate) fn button_up(inner: &Inner, x: i32, y: i32) -> bool {
    let Some(drag) = inner.split_ui.borrow_mut().drag.take() else {
        return false;
    };
    destroy_ghost(drag.ghost);
    apply_drag(inner, drag.splitter, x, y);
    // SAFETY: 우리가 잡은 마우스만 풂.
    unsafe {
        if GetCapture() == inner.hwnd.get() {
            let _ = ReleaseCapture();
        }
    }
    true
}

/// `WM_CAPTURECHANGED`: 다른 창이 마우스를 가져가면 끌기 취소 (마지막 비율 유지).
pub(crate) fn capture_lost(inner: &Inner) {
    let drag = inner.split_ui.borrow_mut().drag.take();
    if let Some(drag) = drag {
        destroy_ghost(drag.ghost);
    }
}

/// 반투명 경계 선 창 (주 창 소유 팝업, 입력 통과 · 활성화 안 함).
pub(crate) fn create_ghost(inner: &Inner, band: Rect) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, LWA_ALPHA, SetLayeredWindowAttributes, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
    };
    let owner = inner.hwnd.get();
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    let style = WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0008); // SS_GRAYRECT
    // SAFETY: 시스템 Static 클래스 팝업, 소유 창 = 우리 주 창, 만들기 인수 없음.
    let ghost = unsafe {
        CreateWindowExW(
            ex,
            windows::core::w!("Static"),
            windows::core::w!(""),
            style,
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            None,
            None,
        )
    }
    .ok()?;
    // SAFETY: 방금 만든 계층 창, 반투명.
    let _ = unsafe {
        SetLayeredWindowAttributes(
            ghost,
            windows::Win32::Foundation::COLORREF(0),
            120,
            LWA_ALPHA,
        )
    };
    place_ghost(owner, ghost, band);
    Some(ghost)
}

fn move_ghost(inner: &Inner, ghost: windows::Win32::Foundation::HWND, drag: &Drag, x: i32, y: i32) {
    let area = computed_layout(inner).pane_area;
    let band = drag.band;
    let (w, h) = (band.width(), band.height());
    let cx = x.clamp(area.left, area.right - w.max(1));
    let cy = y.clamp(area.top, area.bottom - h.max(1));
    let rect = match drag.splitter {
        Splitter::Vertical => Rect::new(cx - w / 2, band.top, cx - w / 2 + w, band.bottom),
        Splitter::Horizontal => Rect::new(band.left, cy - h / 2, band.right, cy - h / 2 + h),
        Splitter::Cross => Rect::new(cx - w / 2, cy - h / 2, cx - w / 2 + w, cy - h / 2 + h),
    };
    place_ghost(inner.hwnd.get(), ghost, rect);
}

pub(crate) fn place_ghost(
    owner: windows::Win32::Foundation::HWND,
    ghost: windows::Win32::Foundation::HWND,
    rect: Rect,
) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
    };
    let mut origin = POINT::default();
    // SAFETY: 우리 주 창 클라이언트 원점 → 화면 좌표, 우리 경계 선 창 이동.
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(owner, &mut origin);
        let _ = SetWindowPos(
            ghost,
            Some(HWND_TOPMOST),
            origin.x + rect.left,
            origin.y + rect.top,
            rect.width(),
            rect.height(),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

pub(crate) fn destroy_ghost(ghost: Option<windows::Win32::Foundation::HWND>) {
    if let Some(ghost) = ghost {
        // SAFETY: 우리 경계 선 창.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(ghost) };
    }
}

fn apply_drag(inner: &Inner, splitter: Splitter, x: i32, y: i32) {
    let computed = computed_layout(inner);
    let area = computed.pane_area;
    let dpi = inner.dpi();
    let to_dip = |v: i32| v as f32 * 96.0 / if dpi == 0 { 96.0 } else { dpi as f32 };
    let dip_area =
        winder_core::layout::RectF::new(0.0, 0.0, to_dip(area.width()), to_dip(area.height()));
    let model = inner.state.borrow().layout;
    let ratios = drag_ratio(
        splitter,
        to_dip(x - area.left),
        to_dip(y - area.top),
        dip_area,
        &model,
        winder_core::layout::SPLITTER_DIP,
    );
    if ratios != model.ratios {
        dispatch(inner, Command::DragSplitter(ratios));
    }
}

// ---------- 창 닫기 ----------

/// 창을 닫는 정리: 대기열 · 끌기 비움.
pub(crate) fn teardown(inner: &Inner) {
    let mut ui = inner.split_ui.borrow_mut();
    ui.jobs.clear();
    if let Some(drag) = ui.drag.take() {
        destroy_ghost(drag.ghost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_burst_coalesces_without_reordering_shell_jobs() {
        let mut ui = SplitUi::default();
        ui.jobs.push_back(Job::Create(PaneId(0)));
        for _ in 0..60 {
            for n in 1..4 {
                ui.queue_resize(PaneId(n));
            }
        }
        assert_eq!(ui.jobs.len(), 4);
        assert_eq!(ui.jobs[0], Job::Resize(PaneId(1)));
        ui.jobs.push_back(Job::Navigate(PaneId(0)));
        ui.cancel_resizes();
        assert_eq!(ui.jobs, [Job::Create(PaneId(0)), Job::Navigate(PaneId(0))]);
    }
}
