//! 기본 제목 표시줄 없는 주 창 (U18, FR-60): 탐색기처럼 탭 줄이 제목 표시줄 자리를 쓴다.
//!
//! - `WM_NCCALCSIZE`: 왼쪽 · 오른쪽 · 아래 창 테두리는 Windows 그대로, 위쪽 제목 표시줄만 내용 영역으로
//!   (최대화 때는 화면 밖으로 나가는 테두리 두께만큼 내린다)
//! - `WM_NCHITTEST`: 위 가장자리 = 크기 조절, 탭 줄의 빈 곳 = 제목 표시줄 (끌어 옮기기 · 두 번 클릭 최대화 ·
//!   우클릭 창 메뉴는 Windows 기본 처리). 탭 · 단추 위는 탭 줄이 직접 받는다 (`tabs_ui`)
//! - 최소화 · 최대화 · 닫기 단추는 탭 줄이 그리고 `WM_SYSCOMMAND` 로 보낸다

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, HTCAPTION, HTCLIENT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed, NCCALCSIZE_PARAMS,
    SM_CXPADDEDBORDER, SM_CYFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos, WM_NCCALCSIZE, WM_NCHITTEST,
};

/// 위 가장자리 크기 조절 띠 두께 (px) = 창 테두리 두께.
pub(crate) fn frame_y(hwnd: HWND) -> i32 {
    // SAFETY: 살아 있는 창의 DPI · 시스템 값 조회.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// 최대화 상태.
pub(crate) fn is_zoomed(hwnd: HWND) -> bool {
    // SAFETY: 창 상태 조회.
    unsafe { IsZoomed(hwnd) }.as_bool()
}

/// 창을 만든 뒤 한 번: 새 틀 계산을 적용한다.
pub(crate) fn apply(hwnd: HWND) {
    // SAFETY: 우리 주 창, 위치 · 크기 · 순서는 그대로 틀만 다시 계산.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// `WM_NCCALCSIZE`.
pub(crate) fn calc_size(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if wparam.0 == 0 {
        // SAFETY: 기본 처리에 그대로 넘긴다.
        return unsafe { DefWindowProcW(hwnd, WM_NCCALCSIZE, wparam, lparam) };
    }
    // SAFETY: wparam 이 참이면 lparam = 이 메시지 동안 유효한 NCCALCSIZE_PARAMS (Windows 계약). 기본 처리 전
    // 첫 사각형 = 새 창 사각형. 기본 처리가 내린 위쪽 (제목 표시줄 + 테두리) 을 창 위쪽으로 되돌린다.
    unsafe {
        let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
        let window_top = (*params).rgrc[0].top;
        let result = DefWindowProcW(hwnd, WM_NCCALCSIZE, wparam, lparam);
        (*params).rgrc[0].top = window_top + if is_zoomed(hwnd) { frame_y(hwnd) } else { 0 };
        result
    }
}

/// `WM_NCHITTEST` (`strip` = 탭 줄 높이 px).
pub(crate) fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM, strip: i32) -> LRESULT {
    // SAFETY: 기본 판정 (왼쪽 · 오른쪽 · 아래 테두리).
    let hit = unsafe { DefWindowProcW(hwnd, WM_NCHITTEST, wparam, lparam) };
    if hit.0 as u32 != HTCLIENT {
        return hit;
    }
    let mut point = POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    // SAFETY: 우리 창 기준 좌표로 바꾼다.
    let _ = unsafe { ScreenToClient(hwnd, &mut point) };
    let band = frame_y(hwnd);
    if !is_zoomed(hwnd) && point.y < band {
        let width = crate::win::client_rect(hwnd).right;
        let code = if point.x < band * 2 {
            HTTOPLEFT
        } else if point.x >= width - band * 2 {
            HTTOPRIGHT
        } else {
            HTTOP
        };
        return LRESULT(code as isize);
    }
    if point.y < strip {
        return LRESULT(HTCAPTION as isize);
    }
    hit
}
