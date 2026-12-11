//! 빠른 이동 창 (U12 C3-03 QuickJumpWindow, FR-46 ~ 48, US-54).
//!
//! - Ctrl+P = 주 창 위쪽 가운데 팝업: 입력 상자 + 자체 그리기 결과 목록 (최대 10줄, 이름 · 상위 경로)
//! - ↑ ↓ 선택 · Enter 이동 · Ctrl+Enter 새 탭 · Esc · 바깥 클릭 (비활성) 닫기, 마우스 클릭 = 이동
//! - 후보 · 순위 = core `jump` (순수 함수), 기록 · 알려진 폴더 · 드라이브 = `app::jump_ui`
//! - 고른 경로의 존재 확인은 `jump_ui::choose` 가 보조 스레드에서 한다 (UI 스레드 파일 I/O 없음, AC-33-4)

use std::cell::RefCell;

use winder_core::jump::{Candidate, JUMP_RESULTS, rank};
use winder_core::strings::{StrKey, text};
use winder_core::theme::Palette;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, GetWindowRect, HMENU, MSG, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, ShowWindow, WA_INACTIVE,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETFONT, WS_BORDER, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

use super::app::{self, jump_ui};
use super::{
    GdiFont, Painter, SolidBrush, default_proc, fill, get_text, instance, register_class,
    text as draw_text,
};
use crate::geometry::{Rect, scale};

const CLASS: &str = "Winder.QuickJump";
const ID_EDIT: u16 = 1;
const WIDTH_DIP: i32 = 600;
const EDIT_DIP: i32 = 36;
const ROW_DIP: i32 = 44;
const PAD_DIP: i32 = 8;
/// 주 창 위쪽에서 띄우는 거리 (DIP).
const TOP_DIP: i32 = 72;
/// `EM_SETCUEBANNER`.
const EM_SETCUEBANNER: u32 = 0x1501;

struct Popup {
    hwnd: HWND,
    edit: HWND,
    dpi: u32,
    palette: Palette,
    list: Vec<Candidate>,
    results: Vec<usize>,
    selected: usize,
    hover: Option<usize>,
    font: Option<GdiFont>,
    name_font: Option<GdiFont>,
    edit_brush: SolidBrush,
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

/// 빠른 이동 창 열기 (이미 열려 있으면 입력 상자로 포커스).
pub(crate) fn open(owner: HWND, dpi: u32, palette: Palette, list: Vec<Candidate>) {
    if let Some(edit) = POPUP.with(|p| p.borrow().as_ref().map(|p| p.edit)) {
        // SAFETY: 우리 입력 상자.
        let _ = unsafe { SetFocus(Some(edit)) };
        return;
    }
    if let Err(error) = create(owner, dpi, palette, list) {
        winder_shell::log_warn!("빠른 이동 창을 열지 못했습니다: {error}");
    }
}

fn create(
    owner: HWND,
    dpi: u32,
    palette: Palette,
    list: Vec<Candidate>,
) -> winder_core::error::AppResult<()> {
    use winder_shell::boundary::ShellResultExt as _;
    register_class(CLASS, Some(popup_proc), Default::default())?;
    let mut owner_rect = RECT::default();
    // SAFETY: 우리 주 창, 지역 사각형.
    let _ = unsafe { GetWindowRect(owner, &mut owner_rect) };
    let width = scale(WIDTH_DIP, dpi).min((owner_rect.right - owner_rect.left - 32).max(200));
    let x = owner_rect.left + ((owner_rect.right - owner_rect.left - width) / 2).max(0);
    let y = owner_rect.top + scale(TOP_DIP, dpi);
    let class = HSTRING::from(CLASS);
    // SAFETY: 등록한 클래스, 소유 창 = 우리 주 창, 크기는 결과 수에 맞춰 아래에서 다시 정한다.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            &class,
            &HSTRING::new(),
            WS_POPUP | WS_BORDER | WS_CLIPCHILDREN,
            x,
            y,
            width,
            scale(EDIT_DIP + 2 * PAD_DIP, dpi),
            Some(owner),
            None::<HMENU>,
            Some(instance()?),
            None,
        )
    }
    .or_shell("빠른 이동 창 만들기")?;
    let pad = scale(PAD_DIP, dpi);
    // SAFETY: 우리 팝업의 자식 입력 상자, 메뉴 자리 = 컨트롤 ID.
    let edit = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            &HSTRING::new(),
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            pad,
            pad,
            width - 2 * pad - 2,
            scale(EDIT_DIP, dpi),
            Some(hwnd),
            Some(HMENU(usize::from(ID_EDIT) as *mut core::ffi::c_void)),
            Some(instance()?),
            None,
        )
    }
    .or_shell("빠른 이동 입력 상자 만들기")?;
    let font = GdiFont::message_sized(dpi, 120, 400);
    let name_font = GdiFont::message_sized(dpi, 110, 600);
    if let Some(font) = font.as_ref() {
        // SAFETY: 우리 입력 상자, 팝업이 끝까지 보관하는 글꼴.
        unsafe { SendMessageW(edit, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
    }
    let cue = HSTRING::from(text(StrKey::QuickJumpHint));
    // SAFETY: 우리 입력 상자, 지역 문자열 (컨트롤이 복사).
    unsafe {
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            Some(WPARAM(1)),
            Some(LPARAM(cue.as_ptr() as isize)),
        )
    };
    let results = rank("", &list, JUMP_RESULTS);
    POPUP.with(|p| {
        *p.borrow_mut() = Some(Popup {
            hwnd,
            edit,
            dpi,
            palette,
            list,
            results,
            selected: 0,
            hover: None,
            font,
            name_font,
            edit_brush: SolidBrush::new(palette.background),
        });
    });
    resize(hwnd);
    // SAFETY: 우리 팝업 (보이고 활성화 → 입력 상자 포커스).
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(edit));
    }
    Ok(())
}

/// 결과 줄 수에 맞춰 높이 조정.
fn resize(hwnd: HWND) {
    let Some((dpi, rows)) = POPUP.with(|p| p.borrow().as_ref().map(|p| (p.dpi, p.results.len())))
    else {
        return;
    };
    let mut rect = RECT::default();
    // SAFETY: 우리 팝업, 지역 사각형.
    let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
    let rows = rows.max(1) as i32;
    let height = scale(EDIT_DIP + 3 * PAD_DIP + ROW_DIP * rows, dpi) + 2;
    // SAFETY: 우리 팝업, 크기만 바꿈.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            rect.right - rect.left,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
        );
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// 닫기.
pub(crate) fn close() {
    let hwnd = POPUP.with(|p| p.borrow().as_ref().map(|p| p.hwnd));
    if let Some(hwnd) = hwnd {
        // SAFETY: 우리 팝업 (WM_DESTROY 에서 상태 정리).
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}

/// 주 메시지 루프: 입력 상자의 ↑ ↓ Enter Esc. 처리했으면 `true`.
pub(crate) fn pre_translate(msg: &MSG) -> bool {
    let Some(edit) = POPUP.with(|p| p.borrow().as_ref().map(|p| p.edit)) else {
        return false;
    };
    if msg.hwnd != edit || msg.message != WM_KEYDOWN {
        return false;
    }
    let key = msg.wParam.0 as u16;
    match key {
        0x26 => move_selection(-1),
        0x28 => move_selection(1),
        0x21 => move_selection(-(JUMP_RESULTS as i32)),
        0x22 => move_selection(JUMP_RESULTS as i32),
        0x0D => {
            // SAFETY: 현재 키보드 상태 읽기.
            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            choose(None, ctrl);
        }
        0x1B => close(),
        _ => return false,
    }
    true
}

fn move_selection(delta: i32) {
    let hwnd = POPUP.with(|p| {
        let mut p = p.borrow_mut();
        let p = p.as_mut()?;
        if p.results.is_empty() {
            return None;
        }
        let last = p.results.len() as i32 - 1;
        p.selected = (p.selected as i32 + delta).clamp(0, last) as usize;
        Some(p.hwnd)
    });
    if let Some(hwnd) = hwnd {
        // SAFETY: 우리 팝업 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// 고르기 (`row` = 클릭한 줄, 없으면 선택 줄).
fn choose(row: Option<usize>, new_tab: bool) {
    let path = POPUP.with(|p| {
        let p = p.borrow();
        let p = p.as_ref()?;
        let at = *p.results.get(row.unwrap_or(p.selected))?;
        Some(p.list[at].path.clone())
    });
    let Some(path) = path else {
        return;
    };
    close();
    if let Some(inner) = app::current() {
        jump_ui::choose(&inner, path, new_tab);
    }
}

fn refilter(hwnd: HWND) {
    let query = POPUP.with(|p| p.borrow().as_ref().map(|p| get_text(p.edit)));
    let Some(query) = query else {
        return;
    };
    POPUP.with(|p| {
        if let Some(p) = p.borrow_mut().as_mut() {
            p.results = rank(&query, &p.list, JUMP_RESULTS);
            p.selected = 0;
            p.hover = None;
        }
    });
    resize(hwnd);
}

fn row_at(y: i32) -> Option<usize> {
    POPUP.with(|p| {
        let p = p.borrow();
        let p = p.as_ref()?;
        let top = scale(EDIT_DIP + 2 * PAD_DIP, p.dpi);
        let row = scale(ROW_DIP, p.dpi);
        if y < top {
            return None;
        }
        let n = ((y - top) / row.max(1)) as usize;
        (n < p.results.len()).then_some(n)
    })
}

fn paint(hwnd: HWND) {
    let painter = Painter::begin(hwnd);
    let hdc = painter.hdc();
    POPUP.with(|p| {
        let p = p.borrow();
        let Some(p) = p.as_ref() else {
            return;
        };
        let client = super::client_rect(hwnd);
        fill(hdc, client, p.palette.background);
        let pad = scale(PAD_DIP, p.dpi);
        let top = scale(EDIT_DIP + 2 * PAD_DIP, p.dpi);
        let row = scale(ROW_DIP, p.dpi);
        fill(
            hdc,
            Rect::new(pad, top - pad / 2 - 1, client.right - pad, top - pad / 2),
            p.palette.separator,
        );
        if p.results.is_empty() {
            draw_text(
                hdc,
                text(StrKey::QuickJumpEmpty),
                Rect::new(pad * 2, top, client.right - pad, top + row),
                p.palette.secondary_text,
                p.font.as_ref(),
            );
            return;
        }
        for (n, &at) in p.results.iter().enumerate() {
            let y = top + n as i32 * row;
            let line = Rect::new(pad / 2, y, client.right - pad / 2, y + row);
            let selected = n == p.selected;
            if selected {
                fill(hdc, line, p.palette.hover);
                fill(
                    hdc,
                    Rect::new(
                        line.left,
                        y + row / 4,
                        line.left + scale(3, p.dpi),
                        y + row * 3 / 4,
                    ),
                    p.palette.accent,
                );
            } else if p.hover == Some(n) {
                fill(hdc, line, p.palette.surface);
            }
            let candidate = &p.list[at];
            let half = row / 2;
            draw_text(
                hdc,
                &candidate.name,
                Rect::new(pad * 2, y + 2, client.right - pad, y + half + 2),
                p.palette.text,
                p.name_font.as_ref(),
            );
            draw_text(
                hdc,
                &candidate.path,
                Rect::new(pad * 2, y + half - 2, client.right - pad, y + row - 2),
                p.palette.secondary_text,
                p.font.as_ref(),
            );
        }
    });
}

unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_COMMAND => {
            let code = (wparam.0 >> 16) as u32;
            if (wparam.0 & 0xFFFF) as u16 == ID_EDIT && code == EN_CHANGE {
                refilter(hwnd);
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let colors = POPUP.with(|p| {
                p.borrow()
                    .as_ref()
                    .map(|p| (p.palette.text, p.palette.background, p.edit_brush.handle()))
            });
            match colors {
                Some((fore, back, brush)) => {
                    let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
                    // SAFETY: 입력 상자가 넘긴 DC, 팔레트 색.
                    unsafe {
                        windows::Win32::Graphics::Gdi::SetTextColor(
                            hdc,
                            windows::Win32::Foundation::COLORREF(fore.to_colorref()),
                        );
                        windows::Win32::Graphics::Gdi::SetBkColor(
                            hdc,
                            windows::Win32::Foundation::COLORREF(back.to_colorref()),
                        );
                    }
                    LRESULT(brush.0 as isize)
                }
                None => default_proc(hwnd, msg, wparam, lparam),
            }
        }
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let row = row_at(y);
            let changed = POPUP.with(|p| {
                let mut p = p.borrow_mut();
                let p = p.as_mut()?;
                (p.hover != row).then(|| p.hover = row)
            });
            if changed.is_some() {
                // SAFETY: 우리 팝업 다시 그림.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(row) = row_at(y) {
                // SAFETY: 현재 키보드 상태 읽기.
                let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
                choose(Some(row), ctrl);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                close();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            POPUP.with(|p| p.borrow_mut().take());
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}
