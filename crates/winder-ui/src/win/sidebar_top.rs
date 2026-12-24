//! 사이드바 고정 영역 (U14 C3-07 SidebarTop, FR-55, US-57): 탐색기처럼 트리 위에 알려진 폴더 6개와 고정 폴더를
//! 한 줄씩 보여 준다.
//!
//! - 줄 = 아이콘 글자 (Segoe Fluent Icons) + 이름, 고정 폴더는 오른쪽에 핀 표시
//! - 마우스 올림 = 둥근 바탕, 현재 활성 pane 위치 = 선택 바탕 + 왼쪽 강조 막대
//! - 클릭 = 활성 pane 을 그 폴더로, 고정 폴더의 핀 클릭 = 바로 고정 해제 (마우스를 올리면 해제 모양),
//!   고정 폴더 우클릭 = [고정 해제] 메뉴
//! - 경로 · 이름은 화면 계층이 넘긴다 (알려진 폴더 = 작업 스레드가 읽은 목록, `jump_ui`)

use std::cell::RefCell;
use std::time::Instant;

use winder_core::jump::same_path;
use winder_core::strings::{StrKey, text};
use winder_core::theme::Palette;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, FillRgn, HGDIOBJ, InvalidateRect,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, KillTimer, MF_STRING, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER,
};
use windows::core::HSTRING;

use super::motion::{self, Fades};
use super::{GdiFont, Painter, SolidBrush, default_proc, fill, text as draw_text};
use crate::geometry::{Rect, scale};

/// 클래스 이름.
pub(crate) const CLASS: &str = "Winder.SidebarTop";
/// 줄 높이 (DIP).
const ROW_DIP: i32 = 32;
/// 위 · 아래 여백 (DIP).
const PAD_DIP: i32 = 6;
/// `WM_MOUSELEAVE` (windows crate 는 Controls 쪽에만 둠).
const WM_MOUSELEAVE: u32 = 0x02A3;
/// 핀 아이콘 글자.
const PIN: char = '\u{E718}';
/// 핀 위에 마우스를 올렸을 때 (고정 해제) 아이콘 글자.
const UNPIN: char = '\u{E77A}';
/// 핀 칸 너비 (DIP).
const PIN_DIP: i32 = 28;

/// 번짐 타이머 번호.
const TIMER_FADE: usize = 1;

/// 줄 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// 경로.
    pub path: String,
    /// 표시 이름.
    pub name: String,
    /// 아이콘 글자.
    pub glyph: char,
    /// 고정 폴더 (우클릭 = 고정 해제).
    pub pinned: bool,
}

/// 줄 클릭 결과 (화면 계층이 처리).
pub(crate) enum Action {
    /// 폴더로 이동.
    Open(String),
    /// 고정 해제.
    Unpin(String),
}

#[derive(Default)]
struct State {
    rows: Vec<Row>,
    current: Option<String>,
    hover: Option<usize>,
    /// 줄별 마우스 올림 번짐.
    fades: Fades<usize>,
    /// 마우스가 고정 줄의 핀 칸 위.
    hover_pin: bool,
    tracking: bool,
    palette: Option<Palette>,
    dpi: u32,
    font: Option<GdiFont>,
    icons: Option<GdiFont>,
    handler: Option<Box<dyn Fn(Action)>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// 알려진 폴더 경로 → 아이콘 글자 (Windows 기본 폴더 이름 기준, 이름을 모르면 폴더).
pub(crate) fn glyph_for(path: &str) -> char {
    let leaf = winder_core::jump::leaf_name(path).to_lowercase();
    match leaf.as_str() {
        "desktop" => '\u{E7F4}',
        "downloads" => '\u{E896}',
        "documents" => '\u{E8A5}',
        "pictures" => '\u{EB9F}',
        "music" => '\u{EC4F}',
        "videos" => '\u{E714}',
        _ => '\u{E8B7}',
    }
}

/// 영역 높이 (px): 줄 수 × 줄 높이 + 여백 + 구분선.
pub(crate) fn height(rows: usize, dpi: u32) -> i32 {
    if rows == 0 {
        return 0;
    }
    scale(ROW_DIP * rows as i32 + 2 * PAD_DIP + 1, dpi)
}

/// 클릭 처리기 등록 (주 창 시작 때 1번).
pub(crate) fn set_handler(handler: impl Fn(Action) + 'static) {
    STATE.with(|s| s.borrow_mut().handler = Some(Box::new(handler)));
}

/// 내용 · 색 · DPI 갱신 (바뀐 것이 있으면 다시 그림). 반환 = 줄 수가 바뀜 (배치 다시).
pub(crate) fn update(
    hwnd: HWND,
    rows: Vec<Row>,
    current: Option<String>,
    palette: Palette,
    dpi: u32,
) -> bool {
    let (changed, resized) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let resized = s.rows.len() != rows.len();
        let changed =
            s.rows != rows || s.current != current || s.palette != Some(palette) || s.dpi != dpi;
        if s.dpi != dpi || s.font.is_none() {
            s.font = GdiFont::message(dpi);
            s.icons = super::icon_button::icon_font(dpi, 16);
        }
        s.rows = rows;
        s.current = current;
        s.palette = Some(palette);
        s.dpi = dpi;
        if resized {
            s.hover = None;
            s.fades.clear();
        }
        (changed, resized)
    });
    if changed {
        // SAFETY: 우리 창 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
    resized
}

fn row_at(y: i32) -> Option<usize> {
    STATE.with(|s| {
        let s = s.borrow();
        let top = scale(PAD_DIP, s.dpi);
        let row = scale(ROW_DIP, s.dpi).max(1);
        if y < top {
            return None;
        }
        let n = ((y - top) / row) as usize;
        (n < s.rows.len()).then_some(n)
    })
}

/// 핀 칸 왼쪽 (px, 줄 안 오른쪽 끝).
fn pin_left(client: Rect, dpi: u32) -> i32 {
    client.right - scale(4, dpi) - scale(PIN_DIP, dpi)
}

/// (x, 줄) 이 고정 줄의 핀 칸 위인지.
fn on_pin(hwnd: HWND, x: i32, row: Option<usize>) -> bool {
    let client = super::client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        row.and_then(|n| s.rows.get(n)).is_some_and(|r| r.pinned) && x >= pin_left(client, s.dpi)
    })
}

fn round_fill(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    rect: Rect,
    radius: i32,
    color: winder_core::theme::Rgb,
) {
    let brush = SolidBrush::new(color);
    // SAFETY: 지역 영역 (그린 뒤 지움), 살아 있는 붓 · 그리는 중인 DC.
    unsafe {
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right + 1,
            rect.bottom + 1,
            radius,
            radius,
        );
        let _ = FillRgn(hdc, region, brush.handle());
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
}

/// 올림이 바뀐 뒤: 번짐을 시작하고 다시 그린다.
fn hover_changed(hwnd: HWND) {
    let animate = motion::enabled();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let on = s.hover;
        s.fades.set(on.as_slice(), Instant::now(), animate);
    });
    if animate {
        motion::start_timer(hwnd, TIMER_FADE);
    }
    // SAFETY: 우리 창 다시 그림.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

fn paint(hwnd: HWND) {
    let now = Instant::now();
    let painter = Painter::begin(hwnd);
    let hdc = painter.hdc();
    STATE.with(|s| {
        let s = s.borrow();
        let Some(palette) = s.palette else {
            return;
        };
        let client = super::client_rect(hwnd);
        fill(hdc, client, palette.background);
        let pad = scale(PAD_DIP, s.dpi);
        let row = scale(ROW_DIP, s.dpi);
        let inset = scale(4, s.dpi);
        for (n, item) in s.rows.iter().enumerate() {
            let y = pad + n as i32 * row;
            let line = Rect::new(inset, y + 1, client.right - inset, y + row - 1);
            let current = s
                .current
                .as_deref()
                .is_some_and(|c| same_path(c, &item.path));
            if current {
                round_fill(hdc, line, scale(8, s.dpi), palette.active_row());
                fill(
                    hdc,
                    Rect::new(
                        line.left,
                        y + row / 4,
                        line.left + scale(3, s.dpi),
                        y + row * 3 / 4,
                    ),
                    palette.accent,
                );
            } else {
                let heat = s.fades.value(n, now);
                if heat > 0.0 {
                    let color = palette.background.mix(palette.surface, heat);
                    round_fill(hdc, line, scale(8, s.dpi), color);
                }
            }
            let icon_left = line.left + scale(12, s.dpi);
            let icon_w = scale(20, s.dpi);
            draw_text(
                hdc,
                &item.glyph.to_string(),
                Rect::new(icon_left, y, icon_left + icon_w, y + row),
                if current {
                    palette.accent
                } else {
                    palette.secondary_text
                },
                s.icons.as_ref(),
            );
            let text_left = icon_left + icon_w + scale(10, s.dpi);
            let pin_w = if item.pinned {
                scale(PIN_DIP, s.dpi)
            } else {
                0
            };
            draw_text(
                hdc,
                &item.name,
                Rect::new(text_left, y, line.right - pin_w - scale(4, s.dpi), y + row),
                palette.text,
                s.font.as_ref(),
            );
            if item.pinned {
                let cell = Rect::new(pin_left(client, s.dpi), y + 1, line.right, y + row - 1);
                let over = s.hover == Some(n) && s.hover_pin;
                if over {
                    round_fill(hdc, cell, scale(6, s.dpi), palette.hover);
                }
                draw_text(
                    hdc,
                    &if over { UNPIN } else { PIN }.to_string(),
                    cell,
                    if over {
                        palette.text
                    } else {
                        palette.secondary_text
                    },
                    s.icons.as_ref(),
                );
            }
        }
        let bottom = client.bottom - 1;
        fill(
            hdc,
            Rect::new(inset * 2, bottom, client.right - inset * 2, bottom + 1),
            palette.separator,
        );
    });
}

fn act(action: Action) {
    // 처리기를 빌린 채로 부르지 않는다 (처리기 안에서 update 가 다시 빌림).
    let handler = STATE.with(|s| s.borrow_mut().handler.take());
    if let Some(handler) = handler {
        handler(action);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.handler.is_none() {
                s.handler = Some(handler);
            }
        });
    }
}

fn unpin_menu(hwnd: HWND, path: String) {
    // SAFETY: 지역 팝업 메뉴 (끝나면 지움), 우리 창 소유, 고른 명령은 반환값으로 받는다.
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let label = HSTRING::from(text(StrKey::SidebarUnpin));
        let _ = AppendMenuW(menu, MF_STRING, 1, &label);
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        chosen.0
    };
    if chosen == 1 {
        act(Action::Unpin(path));
    }
}

/// 창 프로시저.
pub(crate) unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let row = row_at(y);
            let pin = on_pin(hwnd, x, row);
            let (changed, track) = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let changed = s.hover != row || s.hover_pin != pin;
                s.hover = row;
                s.hover_pin = pin;
                let track = !s.tracking;
                s.tracking = true;
                (changed, track)
            });
            if track {
                let mut event = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: 크기를 채운 지역 구조체, 우리 창.
                let _ = unsafe { TrackMouseEvent(&mut event) };
            }
            if changed {
                hover_changed(hwnd);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_FADE => {
            let moving = STATE.with(|s| s.borrow_mut().fades.tick(Instant::now()));
            // SAFETY: 우리 창과 우리가 켠 타이머.
            unsafe {
                if !moving {
                    let _ = KillTimer(Some(hwnd), TIMER_FADE);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.hover = None;
                s.hover_pin = false;
                s.tracking = false;
            });
            hover_changed(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let row = row_at(y);
            let path =
                row.and_then(|n| STATE.with(|s| s.borrow().rows.get(n).map(|r| r.path.clone())));
            if let Some(path) = path {
                act(if on_pin(hwnd, x, row) {
                    Action::Unpin(path)
                } else {
                    Action::Open(path)
                });
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let pinned = row_at(y).and_then(|n| {
                STATE.with(|s| {
                    s.borrow()
                        .rows
                        .get(n)
                        .filter(|r| r.pinned)
                        .map(|r| r.path.clone())
                })
            });
            if let Some(path) = pinned {
                unpin_menu(hwnd, path);
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}
