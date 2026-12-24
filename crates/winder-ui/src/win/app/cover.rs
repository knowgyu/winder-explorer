//! 새 탭을 여는 동안 떠난 보기의 모습을 덮어 두기 (깜빡임 제거).
//!
//! 같은 폴더의 새 탭은 셸 보기를 새로 만들어 첫 화면까지 0.1 초쯤 빈다 (실측 100 ~ 117 ms). 그동안 떠난 보기의 그림
//! 1장을 새 보기 위에 덮고, 새 보기가 다 그려지면 ([`TIMER_COVER`]) 걷는다. 그림일 뿐이라 입력은 아래 새 보기로
//! 간다. 계층 창이라 아래 창은 덮인 동안에도 그려진다.

use std::time::{Duration, Instant};

use winder_core::state::{Residency, TabKey};
use winder_core::task::PaneId;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DCX_CACHE, DeleteDC, DeleteObject, GetDCEx,
    ReleaseDC, SRCCOPY, ScreenToClient, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowRect, HWND_TOP, KillTimer, SW_SHOWNA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowPos, ShowWindow, ULW_OPAQUE, UpdateLayeredWindow,
    WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

use super::super::explorer::ExplorerHost;
use super::Inner;
use crate::geometry::Rect;
use crate::ids::TIMER_COVER;

/// 새 보기가 늦어도 이때는 걷는다.
const LIMIT: Duration = Duration::from_millis(400);

/// 덮은 그림 창 1개.
pub(crate) struct Cover {
    hwnd: HWND,
    pane: PaneId,
    rect: Rect,
    since: Instant,
    /// 새 보기가 항목을 다 받은 것을 본 확인 횟수.
    ready: u8,
}

impl Drop for Cover {
    fn drop(&mut self) {
        // SAFETY: 이 스레드가 만든 우리 창.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// 탭을 떠나며 보기를 감추기 직전: 들어갈 탭이 같은 자리에 같은 폴더를 새로 만들 때만 덮는다.
pub(crate) fn on_leave(inner: &Inner, from: TabKey, pane: PaneId, host: &ExplorerHost) {
    let Some(view) = host.view_window() else {
        return;
    };
    let rect = super::pane_content_rect(inner, pane);
    let same = {
        // 떠나는 중에는 상태가 이미 새 탭이다.
        let state = inner.state.borrow();
        let left = state
            .tabs
            .slots
            .iter()
            .flatten()
            .find(|t| t.key == from)
            .and_then(|t| t.panes.iter().find(|p| p.id == pane));
        state.pane(pane).zip(left).is_some_and(|(new, old)| {
            new.residency == Residency::Live
                && new.column.is_none()
                && new.view.mode == old.view.mode
                && new.location.item_id().is_some()
                && new.location.item_id() == old.location.item_id()
                && !old.nav.navigating
        }) && !inner.tab_cache.borrow().remembers(state.tabs.key, pane)
    };
    if !same || !host.listed() || rect.is_empty() || place_of(inner.hwnd.get(), view) != Some(rect)
    {
        return;
    }
    if let Some(hwnd) = snapshot(inner.hwnd.get(), view, rect) {
        let cover = Cover {
            hwnd,
            pane,
            rect,
            since: Instant::now(),
            ready: 0,
        };
        inner.split_ui.borrow_mut().cover = Some(cover);
        // SAFETY: 우리 주 창의 짧은 타이머.
        unsafe { SetTimer(Some(inner.hwnd.get()), TIMER_COVER, 15, None) };
    }
}

/// `child` 의 자리 (`parent` 클라이언트 좌표).
fn place_of(parent: HWND, child: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: 살아 있는 우리 창의 자리 조회 (출력은 지역 변수).
    unsafe {
        GetWindowRect(child, &mut rect).ok()?;
        ScreenToClient(parent, &mut origin).ok().ok()?;
    }
    let (x, y) = (origin.x, origin.y);
    Some(Rect::new(
        rect.left + x,
        rect.top + y,
        rect.right + x,
        rect.bottom + y,
    ))
}

/// 새 보기의 창을 만든 뒤: 그림이 다시 맨 위로.
pub(crate) fn raise(inner: &Inner) {
    let hwnd = inner.split_ui.borrow().cover.as_ref().map(|c| c.hwnd);
    if let Some(hwnd) = hwnd {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: 우리 창의 쌓인 순서만 바꾼다.
        let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, flags) };
    }
}

/// 덮은 그림을 걷는다 (없으면 할 일 없음).
pub(crate) fn lift(inner: &Inner) {
    let cover = inner.split_ui.borrow_mut().cover.take();
    if cover.is_some() {
        // SAFETY: 우리 주 창의 타이머를 끈다.
        let _ = unsafe { KillTimer(Some(inner.hwnd.get()), TIMER_COVER) };
    }
}

/// [`TIMER_COVER`]: 새 보기가 항목을 다 받고 밀린 그리기까지 끝났으면 걷는다. 타이머는 그리기보다 나중에 오므로
/// 두 번째 확인 때는 다 그려져 있다.
pub(crate) fn on_timer(inner: &Inner) {
    let Some((pane, rect)) = inner
        .split_ui
        .borrow()
        .cover
        .as_ref()
        .map(|c| (c.pane, c.rect))
    else {
        lift(inner);
        return;
    };
    let listed = inner.browser(pane).is_some_and(|b| b.listed());
    let moved = super::pane_content_rect(inner, pane) != rect;
    let done = {
        let mut ui = inner.split_ui.borrow_mut();
        ui.cover.as_mut().is_none_or(|c| {
            c.ready += u8::from(listed);
            moved || c.ready > 1 || c.since.elapsed() > LIMIT
        })
    };
    if done {
        lift(inner);
    }
}

/// `view` 의 지금 모습을 담은 자식 창을 `rect` 에 만든다.
fn snapshot(parent: HWND, view: HWND, rect: Rect) -> Option<HWND> {
    // SAFETY: 이 스레드가 소유한 살아 있는 창들. 얻은 DC · 비트맵은 이 블록에서 모두 돌려준다.
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            windows::core::w!("Static"),
            windows::core::w!(""),
            WS_CHILD,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            Some(parent),
            None,
            None,
            None,
        )
        .ok()?;
        // 자식 창까지 담긴 화면 내용 (`DCX_CACHE` 만 = 자식을 도려내지 않음).
        let source = GetDCEx(Some(view), None, DCX_CACHE);
        let memory = CreateCompatibleDC(Some(source));
        let bitmap = CreateCompatibleBitmap(source, rect.width(), rect.height());
        let old = SelectObject(memory, bitmap.into());
        let size = SIZE {
            cx: rect.width(),
            cy: rect.height(),
        };
        let shown = BitBlt(memory, 0, 0, size.cx, size.cy, Some(source), 0, 0, SRCCOPY)
            .and_then(|()| {
                UpdateLayeredWindow(
                    hwnd,
                    None,
                    None,
                    Some(&size),
                    Some(memory),
                    Some(&POINT::default()),
                    COLORREF(0),
                    None,
                    ULW_OPAQUE,
                )
            })
            .is_ok();
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(Some(view), source);
        if !shown {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        let _ = ShowWindow(hwnd, SW_SHOWNA);
        // 그림이 화면에 나온 뒤에 떠난 보기를 감춰야 한 프레임도 비지 않는다 (실측, 최대 1 프레임 기다림).
        let _ = DwmFlush();
        Some(hwnd)
    }
}
