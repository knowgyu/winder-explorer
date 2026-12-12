//! 탭 줄 (U15 C3-05 TabStrip, FR-49 ~ 52, US-58).
//!
//! - 주 창 맨 위 띠 ([`HEIGHT_DIP`]): 탭 (제목 = 활성 pane 위치 이름) + 닫기 단추 + [+] 단추
//! - 활성 탭 = 내용 영역 바탕색 + 위쪽 둥근 모서리, 나머지 = 띠 바탕 (마우스 올림 = 한 단계 밝게)
//! - 클릭 = 탭 고르기, 닫기 단추 · 가운데 클릭 = 탭 닫기 (마지막 탭 = 창 닫기), [+] = 새 탭
//! - U18: 기본 제목 표시줄 자리 (탐색기처럼). 오른쪽 끝 = 최소화 · 최대화 (복원) · 닫기 단추, 탭과 단추 사이 빈 곳 =
//!   창 끌어 옮기기 (`caption`, 이 띠는 빈 곳에서 `HTTRANSPARENT` 로 주 창에 넘김)
//! - 탭 상태 = core `WindowState.tabs` (전환 · 숨김 · 다시 보임은 core 명령), 여기서는 그리기 · 입력만

use std::cell::RefCell;

use winder_core::state::Command;
use winder_core::theme::{Palette, Rgb};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, FillRgn, GetTextExtentPoint32W, HDC, HGDIOBJ, InvalidateRect,
    SelectObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    WINDOW_EX_STYLE, WM_ERASEBKGND, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WS_CHILD,
    WS_VISIBLE,
};

use super::{Inner, dispatch};
use crate::geometry::{Rect, scale};
use crate::win::{GdiFont, Painter, SolidBrush, default_proc, fill, text as draw_text};
use windows::Win32::UI::WindowsAndMessaging as u;

/// 클래스 이름.
pub(crate) const CLASS: &str = "Winder.TabStrip";
/// 띠 높이 (DIP).
pub(crate) const HEIGHT_DIP: i32 = 40;
/// 캡션 단추 (최소화 · 최대화 · 닫기) 너비 (DIP, Windows 11 과 같음).
const CAPTION_DIP: i32 = 46;
/// 탭 뒤에 늘 남기는 끌기 자리 (DIP).
const DRAG_DIP: i32 = 48;
const GLYPH_MINIMIZE: char = '\u{E921}';
const GLYPH_MAXIMIZE: char = '\u{E922}';
const GLYPH_RESTORE: char = '\u{E923}';
const GLYPH_EXIT: char = '\u{E8BB}';
const TAB_MAX_DIP: i32 = 220;
const TAB_MIN_DIP: i32 = 48;
const PLUS_DIP: i32 = 36;
const CLOSE_DIP: i32 = 24;
/// `WM_MOUSELEAVE`.
const WM_MOUSELEAVE: u32 = 0x02A3;
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_PLUS: char = '\u{E710}';

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Tab(usize),
    Close(usize),
    Plus,
    /// 캡션 단추.
    Minimize,
    Maximize,
    Exit,
}

#[derive(Default)]
struct Strip {
    hwnd: Option<HWND>,
    titles: Vec<String>,
    current: usize,
    hover: Option<Hit>,
    tracking: bool,
    palette: Option<Palette>,
    dpi: u32,
    font: Option<GdiFont>,
    icons: Option<GdiFont>,
}

thread_local! {
    static STRIP: RefCell<Strip> = RefCell::new(Strip::default());
}

/// 띠 만들기 (주 창 시작).
pub(crate) fn create(inner: &Inner) {
    match crate::win::create_window(
        CLASS,
        "",
        WS_CHILD | WS_VISIBLE,
        WINDOW_EX_STYLE::default(),
        Some(inner.hwnd.get()),
        0,
    ) {
        Ok(hwnd) => STRIP.with(|s| s.borrow_mut().hwnd = Some(hwnd)),
        Err(error) => winder_shell::log_warn!("탭 줄을 만들지 못했습니다: {error}"),
    }
    sync(inner);
}

/// 캡션 단추 사각형 (최소화, 최대화, 닫기).
fn caption_rects(client: Rect, dpi: u32) -> [Rect; 3] {
    let w = scale(CAPTION_DIP, dpi);
    let r = client.right;
    [
        Rect::new(r - 3 * w, client.top, r - 2 * w, client.bottom),
        Rect::new(r - 2 * w, client.top, r - w, client.bottom),
        Rect::new(r - w, client.top, r, client.bottom),
    ]
}

/// 띠 높이 (px, 띠가 없으면 0).
pub(crate) fn height(dpi: u32) -> i32 {
    if STRIP.with(|s| s.borrow().hwnd.is_some()) {
        scale(HEIGHT_DIP, dpi)
    } else {
        0
    }
}

/// 배치.
pub(crate) fn place(rect: Rect) {
    if let Some(hwnd) = STRIP.with(|s| s.borrow().hwnd) {
        crate::win::place(hwnd, rect);
        // 최대화 · 복원 단추 모양이 바뀔 수 있음.
        // SAFETY: 우리 띠 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// 명령 처리 뒤: 제목 · 활성 탭 · 색이 바뀌었으면 다시 그림.
pub(crate) fn sync(inner: &Inner) {
    let (titles, current) = {
        let state = inner.state.borrow();
        (state.tab_titles(), state.tab_index())
    };
    let palette = inner.palette();
    let dpi = inner.dpi();
    let redraw = STRIP.with(|s| {
        let mut s = s.borrow_mut();
        let changed = s.titles != titles
            || s.current != current
            || s.palette != Some(palette)
            || s.dpi != dpi;
        if s.dpi != dpi || s.font.is_none() {
            s.font = GdiFont::message(dpi);
            s.icons = crate::win::icon_button::icon_font(dpi, 10);
        }
        s.titles = titles;
        s.current = current;
        s.palette = Some(palette);
        s.dpi = dpi;
        changed.then_some(s.hwnd).flatten()
    });
    if let Some(hwnd) = redraw {
        // SAFETY: 우리 띠 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// 경로를 새 탭으로 (U12 빠른 이동 Ctrl+Enter).
pub(crate) fn open_path_in_new_tab(inner: &Inner, path: String) {
    dispatch(inner, Command::NewTab);
    let pane = inner.active();
    dispatch(inner, Command::AddressSubmitted(pane, path));
}

/// 탭마다 사각형 (탭 너비 = 제목 너비에 맞추되 상한 · 하한, 넘치면 고르게 줄임) + [+] 사각형.
fn tab_rects(s: &Strip, hdc: Option<HDC>, client: Rect) -> (Vec<Rect>, Rect) {
    let dpi = s.dpi;
    let pad = scale(8, dpi);
    let plus_w = scale(PLUS_DIP, dpi);
    let max_w = scale(TAB_MAX_DIP, dpi);
    let min_w = scale(TAB_MIN_DIP, dpi);
    let extra = scale(16 + CLOSE_DIP + 8, dpi);
    let wanted: Vec<i32> = s
        .titles
        .iter()
        .map(|t| {
            let w = hdc.map_or(scale(120, dpi), |hdc| text_width(hdc, t, s.font.as_ref()));
            (w + extra).clamp(min_w, max_w)
        })
        .collect();
    let reserved = 3 * scale(CAPTION_DIP, dpi) + scale(DRAG_DIP, dpi);
    let room = (client.right - client.left - pad - plus_w - pad - reserved).max(0);
    let total: i32 = wanted.iter().sum();
    let widths: Vec<i32> = if total > room && !wanted.is_empty() {
        let each = (room / wanted.len() as i32).max(min_w);
        wanted.iter().map(|w| (*w).min(each)).collect()
    } else {
        wanted
    };
    let top = client.top + scale(8, dpi);
    let mut x = client.left + pad;
    let rects = widths
        .iter()
        .map(|w| {
            let r = Rect::new(x, top, x + w, client.bottom);
            x += w;
            r
        })
        .collect();
    let plus = Rect::new(
        x + scale(4, dpi),
        top,
        x + scale(4, dpi) + plus_w,
        client.bottom - scale(2, dpi),
    );
    (rects, plus)
}

fn close_rect(tab: Rect, dpi: u32) -> Rect {
    let size = scale(CLOSE_DIP, dpi);
    let right = tab.right - scale(6, dpi);
    let mid = (tab.top + tab.bottom) / 2;
    Rect::new(right - size, mid - size / 2, right, mid + size / 2)
}

fn text_width(hdc: HDC, value: &str, font: Option<&GdiFont>) -> i32 {
    let wide: Vec<u16> = value.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: 그리는 중인 (또는 화면) DC 에 글꼴을 고르고 재고 돌린다.
    unsafe {
        let previous = font.map(|f| SelectObject(hdc, HGDIOBJ(f.handle().0)));
        let _ = GetTextExtentPoint32W(hdc, &wide, &mut size);
        if let Some(previous) = previous {
            SelectObject(hdc, previous);
        }
    }
    size.cx
}

fn round_top(hdc: HDC, rect: Rect, radius: i32, color: Rgb) {
    let brush = SolidBrush::new(color);
    // SAFETY: 지역 영역 (그린 뒤 지움), 살아 있는 붓 · 그리는 중인 DC. 아래 모서리는 띠 밖으로 내려 감춘다.
    unsafe {
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right + 1,
            rect.bottom + radius + 1,
            radius,
            radius,
        );
        let _ = FillRgn(hdc, region, brush.handle());
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
}

fn hit_test(hwnd: HWND, x: i32, y: i32) -> Option<Hit> {
    STRIP.with(|s| {
        let s = s.borrow();
        let client = crate::win::client_rect(hwnd);
        // SAFETY: 우리 띠의 화면 DC (재기만, 끝나면 돌려줌).
        let hdc = unsafe { windows::Win32::Graphics::Gdi::GetDC(Some(hwnd)) };
        let (tabs, plus) = tab_rects(&s, Some(hdc), client);
        // SAFETY: 위에서 받은 DC 반환.
        unsafe { windows::Win32::Graphics::Gdi::ReleaseDC(Some(hwnd), hdc) };
        let [min, max, exit] = caption_rects(client, s.dpi);
        for (rect, hit) in [
            (min, Hit::Minimize),
            (max, Hit::Maximize),
            (exit, Hit::Exit),
        ] {
            if rect.contains(x, y) {
                return Some(hit);
            }
        }
        if plus.contains(x, y) {
            return Some(Hit::Plus);
        }
        tabs.iter().position(|r| r.contains(x, y)).map(|i| {
            if close_rect(tabs[i], s.dpi).contains(x, y) {
                Hit::Close(i)
            } else {
                Hit::Tab(i)
            }
        })
    })
}

fn paint(hwnd: HWND) {
    let painter = Painter::begin(hwnd);
    let hdc = painter.hdc();
    STRIP.with(|s| {
        let s = s.borrow();
        let Some(palette) = s.palette else {
            return;
        };
        let client = crate::win::client_rect(hwnd);
        fill(hdc, client, palette.surface);
        let (tabs, plus) = tab_rects(&s, Some(hdc), client);
        let radius = scale(8, s.dpi);
        for (i, rect) in tabs.iter().enumerate() {
            let active = i == s.current;
            let hovered = matches!(s.hover, Some(Hit::Tab(n) | Hit::Close(n)) if n == i);
            if active {
                round_top(hdc, *rect, radius, palette.background);
            } else if hovered {
                round_top(hdc, *rect, radius, palette.hover);
            } else if i + 1 != s.current && i + 1 < tabs.len() {
                // 탭 사이 구분선 (활성 탭 옆은 생략).
                let x = rect.right - 1;
                fill(
                    hdc,
                    Rect::new(
                        x,
                        rect.top + scale(8, s.dpi),
                        x + 1,
                        rect.bottom - scale(8, s.dpi),
                    ),
                    palette.separator,
                );
            }
            let close = close_rect(*rect, s.dpi);
            let title = s.titles.get(i).map_or("", String::as_str);
            draw_text(
                hdc,
                title,
                Rect::new(
                    rect.left + scale(12, s.dpi),
                    rect.top,
                    close.left - scale(4, s.dpi),
                    rect.bottom,
                ),
                if active {
                    palette.text
                } else {
                    palette.secondary_text
                },
                s.font.as_ref(),
            );
            if active || hovered {
                if s.hover == Some(Hit::Close(i)) {
                    round_top(
                        hdc,
                        Rect::new(close.left, close.top, close.right, close.bottom - radius),
                        scale(4, s.dpi),
                        palette.pressed,
                    );
                }
                crate::win::text_with(
                    hdc,
                    &GLYPH_CLOSE.to_string(),
                    close,
                    palette.text,
                    s.icons.as_ref(),
                    windows::Win32::Graphics::Gdi::DT_CENTER,
                );
            }
        }
        if s.hover == Some(Hit::Plus) {
            round_top(
                hdc,
                Rect::new(plus.left, plus.top, plus.right, plus.bottom - radius),
                scale(4, s.dpi),
                palette.hover,
            );
        }
        crate::win::text_with(
            hdc,
            &GLYPH_PLUS.to_string(),
            plus,
            palette.text,
            s.icons.as_ref(),
            windows::Win32::Graphics::Gdi::DT_CENTER,
        );
        let zoomed = super::current().is_some_and(|i| super::caption::is_zoomed(i.hwnd.get()));
        let [min, max, exit] = caption_rects(client, s.dpi);
        let buttons = [
            (min, Hit::Minimize, GLYPH_MINIMIZE),
            (
                max,
                Hit::Maximize,
                if zoomed {
                    GLYPH_RESTORE
                } else {
                    GLYPH_MAXIMIZE
                },
            ),
            (exit, Hit::Exit, GLYPH_EXIT),
        ];
        for (rect, hit, glyph) in buttons {
            let over = s.hover == Some(hit);
            let mut color = palette.text;
            if over && hit == Hit::Exit {
                fill(hdc, rect, winder_core::theme::CAPTION_CLOSE_HOVER);
                color = winder_core::theme::CAPTION_CLOSE_TEXT;
            } else if over {
                fill(hdc, rect, palette.hover);
            }
            crate::win::text_with(
                hdc,
                &glyph.to_string(),
                rect,
                color,
                s.icons.as_ref(),
                windows::Win32::Graphics::Gdi::DT_CENTER,
            );
        }
    });
}

/// 탭 줄 위 판정: 탭 · 단추 위 = 띠가 받음, 빈 곳 · 위 가장자리 = 주 창으로 넘김 (끌기 · 크기 조절).
fn nc_hit_test(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let mut point = windows::Win32::Foundation::POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    // SAFETY: 우리 띠 기준 좌표로 바꾼다.
    let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) };
    let parent = super::current().map(|i| i.hwnd.get());
    let on_edge = parent
        .is_some_and(|p| !super::caption::is_zoomed(p) && point.y < super::caption::frame_y(p));
    if !on_edge && hit_test(hwnd, point.x, point.y).is_some() {
        LRESULT(windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize)
    } else {
        // HTTRANSPARENT (-1): 같은 스레드의 아래 창 (주 창) 이 판정.
        LRESULT(-1)
    }
}

fn act(hit: Hit, middle: bool) {
    let Some(inner) = super::current() else {
        return;
    };
    let system = match hit {
        Hit::Minimize => Some(u::SC_MINIMIZE),
        Hit::Maximize if super::caption::is_zoomed(inner.hwnd.get()) => Some(u::SC_RESTORE),
        Hit::Maximize => Some(u::SC_MAXIMIZE),
        Hit::Exit => Some(u::SC_CLOSE),
        _ => None,
    };
    if let Some(command) = system {
        if !middle {
            // SAFETY: 우리 주 창에 창 명령 (최소화 · 최대화 · 복원 · 닫기) 을 보낸다.
            let _ = unsafe {
                u::PostMessageW(
                    Some(inner.hwnd.get()),
                    u::WM_SYSCOMMAND,
                    WPARAM(command as usize),
                    LPARAM(0),
                )
            };
        }
        return;
    }
    let command = match (hit, middle) {
        (Hit::Plus, false) => Command::NewTab,
        (Hit::Tab(i) | Hit::Close(i), true) | (Hit::Close(i), false) => Command::CloseTab(Some(i)),
        (Hit::Tab(i), false) => Command::SelectTab(i),
        (Hit::Plus, true) => return,
        (Hit::Minimize | Hit::Maximize | Hit::Exit, _) => return,
    };
    dispatch(&inner, command);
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
        u::WM_NCHITTEST => nc_hit_test(hwnd, lparam),
        WM_MOUSEMOVE => {
            let hit = hit_test(hwnd, x, y);
            let (changed, track) = STRIP.with(|s| {
                let mut s = s.borrow_mut();
                let changed = s.hover != hit;
                s.hover = hit;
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
                // SAFETY: 우리 띠 다시 그림.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STRIP.with(|s| {
                let mut s = s.borrow_mut();
                s.hover = None;
                s.tracking = false;
            });
            // SAFETY: 우리 띠 다시 그림.
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            if let Some(hit) = hit_test(hwnd, x, y) {
                act(hit, msg == WM_MBUTTONUP);
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}
