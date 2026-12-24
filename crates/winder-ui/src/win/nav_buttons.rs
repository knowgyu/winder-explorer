//! 이동 버튼 (C-22 PaneView 머리 줄의 NavButtons · HistoryMenu, frontend-components 2절, 계획 Step N19).
//!
//! - 뒤로 · 앞으로 · 위로 · 새로 고침 ↔ 중지 단추 4개 (pane 마다). Windows 표준 단추 (Tab · Space · Enter 로
//!   누름, 접근성 이름 = 단추 글자 (문자열 표)) 를 자체 그리기 (`BS_OWNERDRAW`) 로 아이콘 글꼴 글자만 그린다
//!   (바탕 · 글자 = 팔레트 색, BR-F-63)
//! - 활성: 뒤로 = 뒤 기록 있음, 앞으로 = 앞 기록 있음, 위로 = `up_target` 있음, 대기 중이면 새로 고침 = 중지
//!   (BR-N-17 · 46 · 50)
//! - 뒤로 · 앞으로 우클릭 (또는 메뉴 키) = 그 방향 최근 20개 기록 메뉴 → `HistoryJump(±k)` (BR-N-14)

use std::cell::Cell;

use winder_core::error::AppResult;
use winder_core::history::HISTORY_MENU_ITEMS;
use winder_core::state::Command;
use winder_core::strings::{StrKey, text};
use winder_core::task::PaneId;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODT_BUTTON};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BN_CLICKED, BS_OWNERDRAW, CreatePopupMenu, DestroyMenu, GetWindowRect, MF_STRING,
    TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenuEx, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND,
    WM_CONTEXTMENU, WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT, WS_CHILD, WS_CLIPCHILDREN, WS_TABSTOP,
    WS_VISIBLE,
};
use windows::core::HSTRING;

use super::app::{self, Inner};
use super::{Painter, client_rect, create_window, default_proc, fill, guarded, place, set_text};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_NAV_BUTTONS, IDC_HISTORY_MENU_FIRST, IDC_NAV_BACK, IDC_NAV_BUTTONS_FIRST,
    IDC_NAV_FORWARD, IDC_NAV_PIN, IDC_NAV_REFRESH, IDC_NAV_UP,
};

/// 단추 한 변 (DIP).
const BUTTON_DIP: i32 = 32;
/// 단추 사이 · 바깥 여백 (DIP).
const GAP_DIP: i32 = 2;

/// 아이콘 글꼴 글자 (Segoe Fluent Icons 코드 포인트).
const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_FORWARD: char = '\u{E72A}';
const GLYPH_UP: char = '\u{E74A}';
const GLYPH_REFRESH: char = '\u{E72C}';
const GLYPH_STOP: char = '\u{E711}';
/// 고정 (Pin) · 고정됨 (PinnedFill).
const GLYPH_PIN: char = '\u{E718}';
const GLYPH_PINNED: char = '\u{E842}';

/// 단추 상태 (BR-N-17 · 46).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct NavView {
    /// 뒤로 갈 곳이 있음.
    pub(crate) back: bool,
    /// 앞으로 갈 곳이 있음.
    pub(crate) forward: bool,
    /// 위로 갈 곳이 있음.
    pub(crate) up: bool,
    /// 대기 중 (새로 고침 = 중지).
    pub(crate) loading: bool,
    /// 지금 폴더가 로컬 경로라 고정할 수 있음 (U9).
    pub(crate) pinnable: bool,
    /// 지금 폴더가 사이드바에 고정됨 (U9).
    pub(crate) pinned: bool,
}

/// pane 1개의 이동 버튼 묶음.
pub(crate) struct NavButtons {
    pub(crate) pane: PaneId,
    /// 묶음 창 (`Winder.NavButtons`).
    pub(crate) host: HWND,
    back: HWND,
    forward: HWND,
    up: HWND,
    refresh: HWND,
    /// 사이드바 고정 · 해제 (U9 FR-39).
    pin: HWND,
    view: Cell<Option<NavView>>,
}

/// 창 클래스 등록.
pub(crate) fn register_classes() -> AppResult<()> {
    super::register_class(
        CLASS_NAV_BUTTONS,
        Some(nav_proc),
        windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
    )
}

impl NavButtons {
    /// 주 창 `parent` 의 자식으로 만든다 (단추는 처음에 비활성, 상태 반영 때 켬).
    pub(crate) fn create(parent: HWND, pane: PaneId) -> AppResult<Self> {
        let host = create_window(
            CLASS_NAV_BUTTONS,
            "",
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_NAV_BUTTONS_FIRST + u16::from(pane.0),
        )?;
        let button = |label: StrKey, id: u16| {
            create_window(
                "Button",
                text(label),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                WINDOW_EX_STYLE::default(),
                Some(host),
                id,
            )
            .inspect(|b| super::icon_button::track_hover(*b))
        };
        Ok(Self {
            pane,
            host,
            back: button(StrKey::NavBack, IDC_NAV_BACK)?,
            forward: button(StrKey::NavForward, IDC_NAV_FORWARD)?,
            up: button(StrKey::NavUp, IDC_NAV_UP)?,
            refresh: button(StrKey::NavRefresh, IDC_NAV_REFRESH)?,
            pin: button(StrKey::SidebarPin, IDC_NAV_PIN)?,
            view: Cell::new(None),
        })
    }

    /// 단추들 (Tab 순서).
    pub(crate) fn buttons(&self) -> [HWND; 5] {
        [self.back, self.forward, self.up, self.refresh, self.pin]
    }

    /// 묶음 전체 폭 (DIP 기준 크기를 픽셀로).
    pub(crate) fn width(dpi: u32) -> i32 {
        scale(BUTTON_DIP * 5 + GAP_DIP * 6, dpi)
    }

    /// 배치 (주 창 좌표).
    pub(crate) fn layout(&self, rect: Rect, dpi: u32) {
        place(self.host, rect);
        // 가려진 자식은 기존 크기를 유지하고 다시 보일 때 배치한다.
        if rect.is_empty() {
            return;
        }
        let gap = scale(GAP_DIP, dpi);
        let side = scale(BUTTON_DIP, dpi).min(rect.height());
        let top = ((rect.height() - side) / 2).max(0);
        let mut left = gap;
        for button in self.buttons() {
            place(button, Rect::new(left, top, left + side, top + side));
            left += side + gap;
        }
    }

    /// 상태 반영 (바뀐 단추만).
    pub(crate) fn sync(&self, view: NavView) {
        let previous = self.view.replace(Some(view));
        if previous == Some(view) {
            return;
        }
        for (button, enabled) in [
            (self.back, view.back),
            (self.forward, view.forward),
            (self.up, view.up),
            (self.refresh, true),
            (self.pin, view.pinnable),
        ] {
            // SAFETY: 우리 단추 창 (활성 상태만 바꿈).
            let _ = unsafe { EnableWindow(button, enabled) };
        }
        if previous.is_none_or(|p| p.loading != view.loading) {
            let label = if view.loading {
                StrKey::NavStop
            } else {
                StrKey::NavRefresh
            };
            set_text(self.refresh, text(label));
            // SAFETY: 우리 단추 창을 다시 그리게 한다.
            let _ = unsafe { InvalidateRect(Some(self.refresh), None, true) };
        }
        if previous.is_none_or(|p| p.pinned != view.pinned) {
            let label = if view.pinned {
                StrKey::SidebarUnpin
            } else {
                StrKey::SidebarPin
            };
            set_text(self.pin, text(label));
            // SAFETY: 우리 단추 창을 다시 그리게 한다.
            let _ = unsafe { InvalidateRect(Some(self.pin), None, true) };
        }
    }

    fn glyph(&self, button: HWND) -> Option<char> {
        let loading = self.view.get().is_some_and(|v| v.loading);
        Some(match button {
            b if b == self.back => GLYPH_BACK,
            b if b == self.forward => GLYPH_FORWARD,
            b if b == self.up => GLYPH_UP,
            b if b == self.refresh && loading => GLYPH_STOP,
            b if b == self.refresh => GLYPH_REFRESH,
            b if b == self.pin && self.view.get().is_some_and(|v| v.pinned) => GLYPH_PINNED,
            b if b == self.pin => GLYPH_PIN,
            _ => return None,
        })
    }
}

/// 이동 버튼 묶음 창 프로시저.
extern "system" fn nav_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("이동 버튼", hwnd, msg, wparam, lparam, || {
        let Some((inner, buttons)) = app::nav_buttons_for(hwnd) else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_ERASEBKGND if super::erase_deferred(hwnd) => LRESULT(1),
            WM_ERASEBKGND => {
                fill(
                    HDC(wparam.0 as *mut _),
                    client_rect(hwnd),
                    inner.palette().background,
                );
                LRESULT(1)
            }
            WM_PAINT => {
                let painter = Painter::begin(hwnd);
                fill(painter.hdc(), client_rect(hwnd), inner.palette().background);
                LRESULT(0)
            }
            WM_DRAWITEM => {
                // SAFETY: WM_DRAWITEM 의 lparam 은 호출 동안 유효한 DRAWITEMSTRUCT 포인터.
                let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
                draw_button(&inner, &buttons, item);
                LRESULT(1)
            }
            WM_COMMAND => {
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                if code == BN_CLICKED {
                    on_click(&inner, &buttons, (wparam.0 & 0xFFFF) as u16);
                }
                LRESULT(0)
            }
            WM_CONTEXTMENU => {
                let source = HWND(wparam.0 as *mut _);
                let forward = if source == buttons.back {
                    false
                } else if source == buttons.forward {
                    true
                } else {
                    return LRESULT(0);
                };
                show_history_menu(&inner, &buttons, source, forward, lparam);
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}

fn draw_button(inner: &Inner, buttons: &NavButtons, item: &DRAWITEMSTRUCT) {
    if item.CtlType != ODT_BUTTON {
        return;
    }
    let Some(glyph) = buttons.glyph(item.hwndItem) else {
        return;
    };
    let palette = inner.palette();
    let face = super::icon_button::Face {
        glyph: Some(glyph),
        label: None,
        chevron: false,
    };
    super::icon_button::paint(item, face, &palette, palette.background, inner.dpi(), None);
}

fn on_click(inner: &Inner, buttons: &NavButtons, id: u16) {
    let pane = buttons.pane;
    let command = match id {
        IDC_NAV_BACK => Command::GoBack(pane),
        IDC_NAV_FORWARD => Command::GoForward(pane),
        IDC_NAV_UP => Command::GoUp(pane),
        IDC_NAV_REFRESH => {
            let loading = inner
                .state
                .borrow()
                .pane(pane)
                .is_some_and(|p| p.is_loading());
            if loading {
                Command::StopLoading(pane)
            } else {
                Command::Refresh(pane)
            }
        }
        IDC_NAV_PIN => {
            let path = pane_path(inner, pane);
            app::sidebar_ui::toggle_pin(inner, path);
            return;
        }
        _ => return,
    };
    app::dispatch(inner, command);
}

/// 기록 메뉴 (BR-N-14): 가까운 것부터 최대 20개 → `HistoryJump(±k)`. `lparam` = 화면 좌표 (키보드 = -1).
fn show_history_menu(
    inner: &Inner,
    buttons: &NavButtons,
    source: HWND,
    forward: bool,
    lparam: LPARAM,
) {
    let pane = buttons.pane;
    let entries: Vec<(i32, String)> = {
        let state = inner.state.borrow();
        let Some(p) = state.pane(pane) else {
            return;
        };
        p.history
            .menu(forward)
            .into_iter()
            .map(|(n, entry)| (n, entry.title()))
            .collect()
    };
    if entries.is_empty() {
        return;
    }
    let base = IDC_HISTORY_MENU_FIRST
        + if forward {
            HISTORY_MENU_ITEMS as u16
        } else {
            0
        };
    let point = if lparam.0 == -1 {
        // 키보드 (메뉴 키 · Shift+F10): 단추 아래.
        let mut rect = RECT::default();
        // SAFETY: 우리 단추 창의 화면 사각형 (out 변수는 지역).
        let _ = unsafe { GetWindowRect(source, &mut rect) };
        POINT {
            x: rect.left,
            y: rect.bottom,
        }
    } else {
        POINT {
            x: i32::from((lparam.0 & 0xFFFF) as i16),
            y: i32::from(((lparam.0 >> 16) & 0xFFFF) as i16),
        }
    };
    // SAFETY: 팝업 메뉴를 만들어 항목을 붙이고, 띄운 뒤 없앤다 (문자열은 호출 동안 유효).
    let picked = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        for (slot, (_, title)) in entries.iter().enumerate() {
            let label = HSTRING::from(title.as_str());
            let _ = AppendMenuW(menu, MF_STRING, usize::from(base) + slot, &label);
        }
        let picked = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_TOPALIGN).0,
            point.x,
            point.y,
            inner.hwnd.get(),
            None,
        );
        let _ = DestroyMenu(menu);
        picked.0 as u32
    };
    let Some(slot) = picked.checked_sub(u32::from(base)) else {
        return;
    };
    if let Some((n, _)) = entries.get(slot as usize) {
        app::dispatch(inner, Command::HistoryJump(pane, *n));
    }
}

/// pane 지금 폴더의 로컬 파일 시스템 경로 (드라이브 경로만, U9 고정).
pub(crate) fn pane_path(inner: &Inner, pane: PaneId) -> Option<String> {
    let location = inner.state.borrow().pane(pane)?.location.clone();
    location_path(&location)
}

/// 위치의 로컬 드라이브 경로 (없으면 `None`).
pub(crate) fn location_path(location: &winder_core::task::Location) -> Option<String> {
    let pidl = winder_shell::pidl::Pidl::from_location(location).ok()?;
    pidl.file_system_path()
        .filter(|p| p.len() >= 3 && p.as_bytes()[1] == b':')
}
