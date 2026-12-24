//! 안내 배너 (NoticeBanner, frontend-components 1 · 2절, BR-F-44).
//!
//! `WindowState::notices` 한 개 = 한 줄 (번호 `NoticeId` 로 닫기, 순번 대신 써서 닫기 경합 방지). 줄마다 표준
//! "닫기" 단추 (Tab · Space · Enter, NFR 5절) → `NoticeDismissed(NoticeId)`. 바탕 · 글자는 팔레트의 배너 색
//! (BR-F-63, 고대비면 시스템 색).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BS_PUSHBUTTON, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND,
    WM_CTLCOLORBTN, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WS_CHILD, WS_CLIPCHILDREN, WS_TABSTOP,
};

use super::app::{self, Inner};
use super::{
    GdiFont, Painter, client_rect, create_window, default_proc, fill, guarded, place, set_visible,
    text,
};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_NOTICE_BANNER, IDC_BANNER_ACTION_FIRST, IDC_BANNER_CLOSE_FIRST, IDC_BANNER_HOST,
};
use crate::layout::MAX_BANNER_ROWS;
use winder_core::error::AppResult;
use winder_core::strings::{StrKey, text as str_text};

const CLOSE_WIDTH_DIP: i32 = 64;
const CLOSE_HEIGHT_DIP: i32 = 24;
const PADDING_DIP: i32 = 12;

/// 배너 창 · 줄별 닫기 단추.
#[derive(Debug, Clone)]
pub(crate) struct Banner {
    /// 배너 창.
    pub(crate) host: HWND,
    /// 줄별 닫기 단추 ([`MAX_BANNER_ROWS`] 개, 쓰지 않는 줄은 감춤).
    pub(crate) closes: Vec<HWND>,
    /// U6 줄별 동작 단추 (복원 제안 [복원], BR-G-34). 동작이 없는 줄은 감춤.
    pub(crate) actions: Vec<HWND>,
}

impl Banner {
    pub(crate) fn create(parent: HWND) -> AppResult<Self> {
        let host = create_window(
            CLASS_NOTICE_BANNER,
            "",
            WS_CHILD | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_BANNER_HOST,
        )?;
        let mut closes = Vec::with_capacity(MAX_BANNER_ROWS);
        let mut actions = Vec::with_capacity(MAX_BANNER_ROWS);
        for row in 0..MAX_BANNER_ROWS {
            actions.push(create_window(
                "Button",
                "",
                WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                WINDOW_EX_STYLE::default(),
                Some(host),
                IDC_BANNER_ACTION_FIRST + row as u16,
            )?);
            closes.push(create_window(
                "Button",
                str_text(StrKey::BannerClose),
                WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                WINDOW_EX_STYLE::default(),
                Some(host),
                IDC_BANNER_CLOSE_FIRST + row as u16,
            )?);
        }
        Ok(Self {
            host,
            closes,
            actions,
        })
    }

    /// 줄별 단추 문구 (U6: 동작 단추 문구 · 닫기 단추 문구).
    pub(crate) fn set_labels(&self, labels: &[(Option<&'static str>, &'static str)]) {
        for (index, (action, close)) in labels.iter().enumerate() {
            if let Some(button) = self.actions.get(index) {
                super::set_text(*button, action.unwrap_or(""));
            }
            if let Some(button) = self.closes.get(index) {
                super::set_text(*button, close);
            }
        }
    }

    /// 배치. `banner` = 주 창 좌표의 배너 전체, `rows` = 주 창 좌표의 줄 사각형 (보일 줄만).
    pub(crate) fn layout(&self, banner: Rect, rows: &[Rect], with_action: &[bool], dpi: u32) {
        place(self.host, banner);
        set_visible(self.host, !banner.is_empty());
        let width = scale(CLOSE_WIDTH_DIP, dpi);
        let height = scale(CLOSE_HEIGHT_DIP, dpi);
        let pad = scale(PADDING_DIP, dpi);
        for (index, close) in self.closes.iter().enumerate() {
            match rows.get(index) {
                Some(row) => {
                    let top = row.top - banner.top + ((row.height() - height) / 2).max(0);
                    let right = (banner.width() - pad).max(width);
                    place(*close, Rect::new(right - width, top, right, top + height));
                    set_visible(*close, true);
                    let action = self.actions[index];
                    let shown = with_action.get(index).copied().unwrap_or(false);
                    let left = right - width - pad / 2 - width;
                    place(action, Rect::new(left, top, left + width, top + height));
                    set_visible(action, shown);
                }
                None => {
                    set_visible(*close, false);
                    set_visible(self.actions[index], false);
                }
            }
        }
    }

    /// 단추 글꼴.
    pub(crate) fn set_font(&self, font: &GdiFont) {
        for close in self.closes.iter().chain(&self.actions) {
            // SAFETY: 우리 단추 창, 살아 있는 글꼴 핸들, 다시 그림.
            unsafe { SendMessageW(*close, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
        }
    }
}

/// 배너 창 프로시저.
pub(crate) extern "system" fn banner_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("안내 배너", hwnd, msg, wparam, lparam, || {
        let Some(inner) = app::current() else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        handle(&inner, hwnd, msg, wparam, lparam)
    })
}

fn handle(inner: &Inner, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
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
            paint(inner, hwnd);
            LRESULT(0)
        }
        WM_CTLCOLORBTN => LRESULT(inner.banner_brush().0 as isize),
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == BN_CLICKED && id >= IDC_BANNER_ACTION_FIRST {
                app::on_banner_action(inner, usize::from(id - IDC_BANNER_ACTION_FIRST));
            } else if code == BN_CLICKED && id >= IDC_BANNER_CLOSE_FIRST {
                app::on_banner_close(inner, usize::from(id - IDC_BANNER_CLOSE_FIRST));
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}

fn paint(inner: &Inner, hwnd: HWND) {
    let painter = Painter::begin(hwnd);
    let palette = inner.palette();
    let dpi = inner.dpi();
    let client = client_rect(hwnd);
    let row_height = scale(crate::layout::BANNER_ROW_HEIGHT_DIP, dpi);
    let pad = scale(PADDING_DIP, dpi);
    let close = scale(CLOSE_WIDTH_DIP, dpi);
    let line = scale(1, dpi).max(1);
    let rows = inner.banner_texts();
    fill(painter.hdc(), client, palette.banner_background);
    inner.with_font(|font| {
        for (index, row_text) in rows.iter().enumerate() {
            let top = client.top + row_height * index as i32;
            let row = Rect::new(client.left, top, client.right, top + row_height);
            fill(painter.hdc(), row, palette.banner_background);
            let text_rect = Rect::new(
                row.left + pad,
                row.top,
                (row.right - close - pad * 2).max(row.left + pad),
                row.bottom,
            );
            text(
                painter.hdc(),
                row_text,
                text_rect,
                palette.banner_text,
                font,
            );
            fill(
                painter.hdc(),
                Rect::new(row.left, row.bottom - line, row.right, row.bottom),
                palette.separator,
            );
        }
    });
}
