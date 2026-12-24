//! 아이콘 단추 (C2-05, FR-34, US-44): 자체 그리기 (`BS_OWNERDRAW`) 단추를 Windows 11 명령 모음처럼 그린다.
//!
//! - 모양: 평소 = 바탕만, 마우스 올림 = `hover` 둥근 사각형, 누름 = `pressed`, 키보드 포커스 = 강조색 테두리
//!   (반지름 `RADIUS_CONTROL`, 두께 `FOCUS_STROKE`). 비활성 = 보조 글자색
//! - 내용: 아이콘 글꼴 글자 (Segoe Fluent Icons → Segoe MDL2 Assets) + 글자 (선택) + 아래 화살표 (메뉴 단추).
//!   자리가 모자라면 글자를 빼고 아이콘 (+ 화살표) 만, 아이콘 글꼴이 없으면 글자만 (FR-34 대체)
//! - 마우스 올림 추적: 단추를 하위 클래스로 감싸 (`SetWindowSubclass`) `WM_MOUSEMOVE` · `WM_MOUSELEAVE` 로
//!   UI 스레드 목록에 넣고 빼며 다시 그린다 (120 ms 번짐, `motion`). 자체 그리기 단추는 시스템이 올림 상태를 알려 주지 않기 때문

use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::rc::Rc;
use std::time::Instant;

use winder_core::theme::{Palette, Rgb, tokens};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CreateFontIndirectW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET,
    DT_CENTER, DT_LEFT, DeleteObject, GetStockObject, GetTextExtentPoint32W, HDC, HGDIOBJ,
    InvalidateRect, LOGFONTW, NULL_BRUSH, NULL_PEN, PS_SOLID, RoundRect, SelectObject,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, WM_MOUSEMOVE, WM_NCDESTROY, WM_TIMER};

/// `WM_MOUSELEAVE` (windows crate 는 Controls 쪽에만 둠).
const WM_MOUSELEAVE: u32 = 0x02A3;

use super::motion::{self, Fades};
use super::{GdiFont, fill, text_with};
use crate::geometry::{Rect, scale};

/// 아이콘 글꼴 후보 (Windows 11 기본 → Windows 10 기본).
const ICON_FONTS: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
/// 아래 화살표 (ChevronDown).
const CHEVRON: char = '\u{E70D}';
/// 하위 클래스 번호.
const SUBCLASS_ID: usize = 0x5744_4942; // "WDIB"
/// 번짐 타이머 번호 (단추 창 소유).
const TIMER_FADE: usize = 0x5744;

/// (DPI, 글자 크기 DIP) 별 아이콘 글꼴 (없으면 `None`).
type FontCache = Vec<((u32, i32), Option<Rc<GdiFont>>)>;

thread_local! {
    /// 단추별 마우스 올림 (UI 스레드 전용).
    static HOT: RefCell<Vec<(isize, Fades<()>)>> = const { RefCell::new(Vec::new()) };
    /// 마우스가 올라가 있는 단추 (없으면 0).
    static TRACKED: Cell<isize> = const { Cell::new(0) };
    /// 아이콘 글꼴 (DPI, 크기 DIP) 별 1개.
    static FONTS: RefCell<FontCache> = const { RefCell::new(Vec::new()) };
}

/// 단추 내용.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Face<'a> {
    /// 아이콘 글자.
    pub glyph: Option<char>,
    /// 글자 (접근성 이름과 같은 문구).
    pub label: Option<&'a str>,
    /// 메뉴 단추 아래 화살표.
    pub chevron: bool,
}

/// 단추에 마우스 올림 추적을 붙인다 (실패 = 올림 표시만 없음).
pub(crate) fn track_hover(button: HWND) {
    if button.is_invalid() {
        return;
    }
    // SAFETY: 우리 단추 창, 정적 콜백, 해제는 `WM_NCDESTROY` 에서.
    let _ = unsafe { SetWindowSubclass(button, Some(hover_proc), SUBCLASS_ID, 0) };
}

/// 마우스 올림 정도 (0 ~ 1).
fn heat(button: HWND) -> f32 {
    let key = button.0 as isize;
    HOT.with(|hot| {
        let hot = hot.borrow();
        let fades = hot.iter().find(|(k, _)| *k == key);
        fades.map_or(0.0, |(_, f)| f.value((), Instant::now()))
    })
}

/// 올라감 · 떠남을 적고 다시 그리기를 시작한다. 반환 = 새로 올라감.
fn turn(button: HWND, on: bool) -> bool {
    let key = button.0 as isize;
    let animate = motion::enabled();
    HOT.with(|hot| {
        let mut hot = hot.borrow_mut();
        if !hot.iter().any(|(k, _)| *k == key) {
            hot.push((key, Fades::default()));
        }
        if let Some((_, fades)) = hot.iter_mut().find(|(k, _)| *k == key) {
            fades.set(if on { &[()] } else { &[] }, Instant::now(), animate);
        }
    });
    if animate {
        motion::start_timer(button, TIMER_FADE);
    }
    // SAFETY: 우리 단추 창.
    let _ = unsafe { InvalidateRect(Some(button), None, false) };
    on
}

fn tracked(key: isize) -> bool {
    TRACKED.with(|t| t.get() == key)
}

unsafe extern "system" fn hover_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_MOUSEMOVE if !tracked(key) && turn(hwnd, true) => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: 지역 구조체, 우리 단추 창.
            let _ = unsafe { TrackMouseEvent(&mut track) };
            TRACKED.with(|t| t.set(key));
        }
        WM_MOUSELEAVE => {
            if tracked(key) {
                TRACKED.with(|t| t.set(0));
            }
            turn(hwnd, false);
        }
        WM_TIMER if wparam.0 == TIMER_FADE => {
            let moving = HOT.with(|hot| {
                let mut hot = hot.borrow_mut();
                let fades = hot.iter_mut().find(|(k, _)| *k == key);
                fades.is_some_and(|(_, f)| f.tick(Instant::now()))
            });
            // SAFETY: 우리 단추 창과 이 하위 클래스가 켠 타이머.
            unsafe {
                if !moving {
                    let _ = KillTimer(Some(hwnd), TIMER_FADE);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            HOT.with(|hot| hot.borrow_mut().retain(|(k, _)| *k != key));
            // SAFETY: 위에서 붙인 하위 클래스를 뗀다.
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(hover_proc), SUBCLASS_ID) };
        }
        _ => {}
    }
    // SAFETY: 받은 인수 그대로 다음 창 프로시저로.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// 아이콘 글꼴 (`size_dip`, `dpi`). 후보 글꼴이 없으면 `None`.
fn with_icon_font<R>(dpi: u32, size_dip: i32, f: impl FnOnce(Option<&GdiFont>) -> R) -> R {
    // 빌린 상태로 `f` 를 부르지 않는다 (`f` 안에서 다른 크기 글꼴을 또 찾음).
    let font = FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        let key = (dpi, size_dip);
        if !fonts.iter().any(|(k, _)| *k == key) {
            fonts.push((key, create_icon_font(dpi, size_dip).map(Rc::new)));
        }
        fonts
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, f)| f.clone())
    });
    f(font.as_deref())
}
/// 아이콘 글꼴 새로 만들기 (호출 측이 보관, U14 사이드바 고정 영역).
pub(crate) fn icon_font(dpi: u32, size_dip: i32) -> Option<GdiFont> {
    create_icon_font(dpi, size_dip)
}

fn create_icon_font(dpi: u32, size_dip: i32) -> Option<GdiFont> {
    for name in ICON_FONTS {
        let mut logfont = LOGFONTW {
            lfHeight: -scale(size_dip, dpi),
            lfCharSet: DEFAULT_CHARSET,
            lfQuality: CLEARTYPE_QUALITY,
            ..Default::default()
        };
        for (slot, unit) in logfont.lfFaceName.iter_mut().zip(name.encode_utf16()) {
            *slot = unit;
        }
        // SAFETY: 채운 LOGFONTW (이름은 32칸 중 앞부분, NUL 로 끝남).
        let font = unsafe { CreateFontIndirectW(&logfont) };
        if !font.is_invalid() && super::font_face_is(font, name) {
            return Some(GdiFont(font));
        }
        if !font.is_invalid() {
            drop(GdiFont(font));
        }
    }
    None
}

/// 글자 너비 (px).
fn text_width(hdc: HDC, value: &str, font: Option<&GdiFont>) -> i32 {
    let wide: Vec<u16> = value.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: 그리는 중인 DC 에 글꼴을 고르고 재고 돌린다.
    unsafe {
        let previous = font.map(|f| SelectObject(hdc, HGDIOBJ(f.handle().0)));
        let _ = GetTextExtentPoint32W(hdc, &wide, &mut size);
        if let Some(previous) = previous {
            SelectObject(hdc, previous);
        }
    }
    size.cx
}

/// 둥근 사각형 채우기 (`stroke` = 테두리만, 두께 px).
pub(crate) fn round_rect(hdc: HDC, rect: Rect, radius: i32, color: Rgb, stroke: Option<i32>) {
    // SAFETY: 만든 GDI 개체를 골라 그리고, 이전 개체로 돌린 뒤 지운다.
    unsafe {
        let (pen, brush) = match stroke {
            Some(width) => (
                HGDIOBJ(CreatePen(PS_SOLID, width, COLORREF(color.to_colorref())).0),
                GetStockObject(NULL_BRUSH),
            ),
            None => (
                GetStockObject(NULL_PEN),
                HGDIOBJ(CreateSolidBrush(COLORREF(color.to_colorref())).0),
            ),
        };
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, brush);
        let inset = stroke.map_or(0, |w| w / 2);
        let _ = RoundRect(
            hdc,
            rect.left + inset,
            rect.top + inset,
            rect.right - inset + i32::from(stroke.is_none()),
            rect.bottom - inset + i32::from(stroke.is_none()),
            radius * 2,
            radius * 2,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        if stroke.is_some() {
            let _ = DeleteObject(pen);
        } else {
            let _ = DeleteObject(brush);
        }
    }
}

/// 단추 그리기 (`WM_DRAWITEM`). `base` = 단추 뒤 바탕색, `text_font` = 글자 글꼴.
pub(crate) fn paint(
    item: &DRAWITEMSTRUCT,
    face: Face<'_>,
    palette: &Palette,
    base: Rgb,
    dpi: u32,
    text_font: Option<&GdiFont>,
) {
    let rc = item.rcItem;
    // 바탕 → 올림 표시 → 글자를 메모리에 그린 뒤 한 번에 옮긴다.
    let buffer = super::PaintBuffer::new(item.hDC, rc);
    let hdc = buffer.as_ref().map_or(item.hDC, super::PaintBuffer::hdc);
    let rect = Rect::new(rc.left, rc.top, rc.right, rc.bottom);
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    let disabled = item.itemState.0 & ODS_DISABLED.0 != 0;
    let focused = item.itemState.0 & ODS_FOCUS.0 != 0;
    let heat = if disabled { 0.0 } else { heat(item.hwndItem) };
    let radius = scale(tokens::RADIUS_CONTROL, dpi);
    fill(hdc, rect, base);
    if pressed {
        round_rect(hdc, rect, radius, palette.pressed, None);
    } else if heat > 0.0 {
        let color = base.mix(palette.hover, heat);
        round_rect(hdc, rect, radius, color, None);
    }
    if focused {
        let stroke = scale(tokens::FOCUS_STROKE, dpi).max(1);
        round_rect(hdc, rect, radius, palette.accent, Some(stroke));
    }
    let color = if disabled {
        palette.secondary_text
    } else {
        palette.text
    };
    let pad = scale(tokens::SPACE * 2, dpi);
    let gap = scale(tokens::SPACE + 2, dpi);
    let glyph_px = scale(GLYPH_DIP, dpi);
    let chevron_px = if face.chevron { scale(12, dpi) } else { 0 };
    with_icon_font(dpi, GLYPH_DIP, |icon| {
        let glyph = face.glyph.filter(|_| icon.is_some());
        let label = face.label.unwrap_or_default();
        let label_px = if label.is_empty() {
            0
        } else {
            text_width(hdc, label, text_font)
        };
        let full = pad * 2
            + glyph.map_or(0, |_| glyph_px)
            + if glyph.is_some() && label_px > 0 {
                gap
            } else {
                0
            }
            + label_px
            + if face.chevron {
                gap / 2 + chevron_px
            } else {
                0
            };
        // 자리가 모자라면 글자를 뺀다 (아이콘이 있을 때만).
        let show_label = label_px > 0 && (glyph.is_none() || full <= rect.width());
        let content = glyph.map_or(0, |_| glyph_px)
            + if glyph.is_some() && show_label {
                gap
            } else {
                0
            }
            + if show_label { label_px } else { 0 }
            + if face.chevron {
                gap / 2 + chevron_px
            } else {
                0
            };
        let mut x = rect.left + ((rect.width() - content) / 2).max(0);
        if let Some(glyph) = glyph {
            let r = Rect::new(x, rect.top, x + glyph_px, rect.bottom);
            text_with(hdc, &glyph.to_string(), r, color, icon, DT_CENTER);
            x += glyph_px + if show_label { gap } else { 0 };
        }
        if show_label {
            let right = (x + label_px).min(rect.right - pad / 2);
            text_with(
                hdc,
                label,
                Rect::new(x, rect.top, right, rect.bottom),
                color,
                text_font,
                DT_LEFT,
            );
            x += label_px;
        }
        if face.chevron {
            x += gap / 2;
            with_icon_font(dpi, CHEVRON_DIP, |small| {
                let r = Rect::new(x, rect.top, x + chevron_px, rect.bottom);
                text_with(
                    hdc,
                    &CHEVRON.to_string(),
                    r,
                    palette.secondary_text,
                    small,
                    DT_CENTER,
                );
            });
        }
    });
}

/// 아이콘 글자 크기 (DIP).
const GLYPH_DIP: i32 = 16;
/// 아래 화살표 크기 (DIP).
const CHEVRON_DIP: i32 = 10;
