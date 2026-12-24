//! 상태 표시줄 (StatusBar) · pane 대기 표시 띠 (BR-F-83 · 82, NFR-06).
//!
//! - 상태 표시줄 3칸: 항목 수 | 선택 수 | [진행 중 파일 작업 수 (U3 BR-O-34) · ] debug 시작 · UI 최대 처리 시간
//!   (BR-F-02 · LC-06). 보조 글자색. 파일 작업 수는 진행 중일 때만 셋째 칸 앞에 붙인다 ([`with_file_ops`],
//!   칸 수는 U2 그대로)
//! - 대기 표시 띠: 기본 보기 이동이 300ms 넘게 끝나지 않거나 (`OnNavigationPending` ~ 완료 · 실패) 경로
//!   해석이 늦을 때 (`TaskSlow`) pane 위쪽에 보인다. 취소 = 다른 폴더로 이동
//!
//! 바탕 · 글자는 팔레트 색만 (BR-F-63).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{DT_CENTER, DT_RIGHT, HDC};
use windows::Win32::UI::WindowsAndMessaging::{WM_ERASEBKGND, WM_PAINT};

use super::app::{self, Inner};
use super::{Painter, client_rect, default_proc, fill, guarded, text, text_with};
use crate::geometry::{Rect, scale};

const PADDING_DIP: i32 = 8;

/// 셋째 칸 글자에 진행 중인 Winder 파일 작업 수 "파일 작업 {0}건 진행 중" (`StrKey::StatusFileOps`, BR-O-34) 을
/// 앞에 붙인다. 0건 = 그대로, 원래 글자가 비었으면 작업 수만.
pub(crate) fn with_file_ops(count: usize, part: &str) -> String {
    if count == 0 {
        return part.to_owned();
    }
    let ops = winder_core::strings::text_with(
        winder_core::strings::StrKey::StatusFileOps,
        &[&count.to_string()],
    );
    if part.is_empty() {
        ops
    } else {
        format!("{ops} · {part}")
    }
}

/// 상태 표시줄 창 프로시저.
pub(crate) extern "system" fn status_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("상태 표시줄", hwnd, msg, wparam, lparam, || {
        let Some(inner) = app::current() else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                paint_status(&inner, hwnd);
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}

fn paint_status(inner: &Inner, hwnd: HWND) {
    let painter = Painter::begin(hwnd);
    let palette = inner.palette();
    let dpi = inner.dpi();
    let client = client_rect(hwnd);
    fill(painter.hdc(), client, palette.background);
    let line = scale(1, dpi).max(1);
    fill(
        painter.hdc(),
        Rect::new(client.left, client.top, client.right, client.top + line),
        palette.separator,
    );
    let pad = scale(PADDING_DIP, dpi);
    let parts = inner.status_parts();
    let third = client.width() / 3;
    let areas = [
        Rect::new(
            client.left + pad,
            client.top,
            client.left + third,
            client.bottom,
        ),
        Rect::new(
            client.left + third,
            client.top,
            client.right - third,
            client.bottom,
        ),
        Rect::new(
            client.right - third,
            client.top,
            client.right - pad,
            client.bottom,
        ),
    ];
    let aligns = [None, Some(DT_CENTER), Some(DT_RIGHT)];
    inner.with_font(|font| {
        for ((value, area), align) in parts.iter().zip(areas).zip(aligns) {
            match align {
                None => text(painter.hdc(), value, area, palette.secondary_text, font),
                Some(align) => text_with(
                    painter.hdc(),
                    value,
                    area,
                    palette.secondary_text,
                    font,
                    align,
                ),
            }
        }
    });
}

/// pane 대기 표시 띠 창 프로시저.
pub(crate) extern "system" fn strip_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("pane 대기 표시", hwnd, msg, wparam, lparam, || {
        let Some(inner) = app::current() else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_ERASEBKGND if super::erase_deferred(hwnd) => LRESULT(1),
            WM_ERASEBKGND => {
                fill(
                    HDC(wparam.0 as *mut _),
                    client_rect(hwnd),
                    inner.palette().banner_background,
                );
                LRESULT(1)
            }
            WM_PAINT => {
                let painter = Painter::begin(hwnd);
                let palette = inner.palette();
                let client = client_rect(hwnd);
                fill(painter.hdc(), client, palette.banner_background);
                let pad = scale(PADDING_DIP, inner.dpi());
                let area = Rect::new(
                    client.left + pad,
                    client.top,
                    client.right - pad,
                    client.bottom,
                );
                let value = inner.strip_text(hwnd);
                inner.with_font(|font| {
                    text(painter.hdc(), &value, area, palette.banner_text, font);
                });
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}
