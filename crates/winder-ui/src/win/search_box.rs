//! 검색창 (C-29 SearchBox, frontend-components 2 · 3절, 계획 Step N19).
//!
//! - 입력 변경 (한글 조합 중 글자 포함, 보이는 그대로) 의 마지막 변경 뒤 150ms → `FilterChanged` (이름 필터,
//!   BR-N-27 · 28, core `FILTER_DELAY`)
//! - Enter → `SearchSubmitted` (색인 검색, 빈 검색어는 core 가 무시, BR-N-31)
//! - Esc → 검색 결과 화면 · 준비 중이면 `SearchClosed` (BR-N-34), 아니면 입력을 비우고 필터 해제, 비어 있으면
//!   기본 보기로 포커스
//! - 상태 반영: 보여 줄 글자 = 검색 중이면 검색어, 아니면 필터. 상태 쪽 값이 바뀔 때만 (다른 폴더 도착으로
//!   필터 해제 등) 입력란을 고친다 (입력 중인 글자를 덮지 않음)
//!
//! Edit 는 표준 컨트롤 (IME · 글자 편집 키 = 컨트롤, BR-N-52). 바탕 · 글자 = 팔레트 색 (BR-F-63).

use std::cell::RefCell;
use std::rc::Rc;

use winder_core::error::AppResult;
use winder_core::state::{Command, FILTER_DELAY, PaneModel};
use winder_core::strings::{StrKey, text};
use winder_core::task::PaneId;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Controls::EM_SETCUEBANNER;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    EN_CHANGE, ES_AUTOHSCROLL, KillTimer, SendMessageW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_COMMAND, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WM_TIMER, WS_CHILD,
    WS_CLIPCHILDREN, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::HSTRING;

use super::address::{edit_colors, select_all, set_edit_text, window_text};
use super::app::{self, Inner};
use super::{
    GdiFont, Painter, client_rect, create_window, default_proc, fill, guarded, place,
    register_class,
};
use crate::geometry::{Rect, scale};
use crate::ids::{CLASS_SEARCH_BOX, IDC_SEARCH_BOX_FIRST, IDC_SEARCH_EDIT};
use crate::keys::vk;

/// 필터 입력 지연 타이머 (검색창 창).
const TIMER_FILTER: usize = 1;
/// 안쪽 여백 (DIP).
const PADDING_DIP: i32 = 6;
/// Edit 높이 (DIP).
const EDIT_HEIGHT_DIP: i32 = 22;
/// 검색창 최대 · 최소 폭 (DIP).
pub(crate) const MAX_WIDTH_DIP: i32 = 260;
pub(crate) const MIN_WIDTH_DIP: i32 = 120;

/// 상태에서 읽은 검색창 값.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchView {
    /// 보여 줄 글자 (검색 중 = 검색어, 아니면 적용된 필터).
    shown: String,
    /// 검색 결과 화면 · 준비 중.
    searching: bool,
    /// 이름 검색이 진행 중.
    scanning: bool,
}

impl SearchView {
    /// pane 상태 → 표시 값.
    pub(crate) fn of(pane: &PaneModel) -> Self {
        let searching = pane.search.is_showing() || pane.search.is_preparing();
        let shown = match &pane.search {
            winder_core::search::SearchState::Preparing { spec, .. }
            | winder_core::search::SearchState::Showing { spec, .. } => spec.query.clone(),
            winder_core::search::SearchState::None => pane.filter.text.clone(),
        };
        Self {
            shown,
            searching,
            scanning: pane.is_scanning(),
        }
    }
}

#[derive(Default)]
struct SearchUi {
    view: SearchView,
    suppress: bool,
    /// 필터 입력 지연 중 (상태 반영이 입력을 덮지 않게).
    pending: bool,
}

/// pane 1개의 검색창.
pub(crate) struct SearchBox {
    pub(crate) pane: PaneId,
    /// 검색창 창 (`Winder.SearchBox`).
    pub(crate) host: HWND,
    /// 입력 Edit.
    pub(crate) edit: HWND,
    st: RefCell<SearchUi>,
}

/// 창 클래스 등록.
pub(crate) fn register_classes() -> AppResult<()> {
    register_class(CLASS_SEARCH_BOX, Some(search_proc), super::RESIZE_REDRAW)
}

impl SearchBox {
    /// 검색창 · Edit 를 만든다 (빈 입력란 안내 = 문자열 표).
    pub(crate) fn create(parent: HWND, pane: PaneId) -> AppResult<Rc<Self>> {
        let host = create_window(
            CLASS_SEARCH_BOX,
            text(StrKey::SearchBoxCue),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_SEARCH_BOX_FIRST + u16::from(pane.0),
        )?;
        let edit = create_window(
            "Edit",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WINDOW_EX_STYLE::default(),
            Some(host),
            IDC_SEARCH_EDIT,
        )?;
        let cue = HSTRING::from(text(StrKey::SearchBoxCue));
        // SAFETY: 우리 Edit 창, 문자열은 호출 동안 유효 (컨트롤이 복사), 포커스가 있어도 안내 표시 = FALSE.
        unsafe {
            SendMessageW(
                edit,
                EM_SETCUEBANNER,
                Some(WPARAM(0)),
                Some(LPARAM(cue.as_ptr() as isize)),
            )
        };
        Ok(Rc::new(Self {
            pane,
            host,
            edit,
            st: RefCell::new(SearchUi::default()),
        }))
    }

    /// Edit 글꼴.
    pub(crate) fn set_font(&self, font: &GdiFont) {
        // SAFETY: 우리 Edit 창, 살아 있는 글꼴 핸들, 다시 그림.
        unsafe { SendMessageW(self.edit, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
    }

    /// 배치 (주 창 좌표).
    pub(crate) fn layout(&self, rect: Rect, dpi: u32) {
        place(self.host, rect);
        // 가려진 자식은 기존 크기를 유지하고 다시 보일 때 배치한다.
        if rect.is_empty() {
            return;
        }
        let pad = scale(PADDING_DIP, dpi);
        let height = scale(EDIT_HEIGHT_DIP, dpi).min(rect.height());
        let top = ((rect.height() - height) / 2).max(0);
        place(
            self.edit,
            Rect::new(pad, top, (rect.width() - pad).max(pad), top + height),
        );
    }

    /// 포커스 + 전체 선택 (Ctrl+F · Ctrl+E · F3, F6 순환).
    pub(crate) fn focus(&self) -> bool {
        // SAFETY: 우리 Edit 창에 포커스.
        let focused = unsafe { SetFocus(Some(self.edit)) }.is_ok();
        select_all(self.edit);
        focused
    }

    /// 상태 반영: 상태 쪽 값이 바뀌었고 입력 지연 중이 아니면 입력란을 맞춘다.
    pub(crate) fn sync(&self, view: SearchView) {
        let replace = {
            let mut st = self.st.borrow_mut();
            if st.view == view {
                return;
            }
            let changed = st.view.shown != view.shown;
            st.view = view;
            changed && !st.pending
        };
        if replace {
            let shown = self.st.borrow().view.shown.clone();
            if window_text(self.edit).trim() != shown {
                self.st.borrow_mut().suppress = true;
                set_edit_text(self.edit, &shown, false);
                self.st.borrow_mut().suppress = false;
            }
        }
    }

    /// Edit 의 키 (메시지 루프, 단축키 표 다음). `true` = 처리함.
    pub(crate) fn edit_key(&self, inner: &Inner, key: u16) -> bool {
        match key {
            vk::RETURN => {
                self.stop_timer();
                let query = window_text(self.edit);
                app::dispatch(inner, Command::SearchSubmitted(self.pane, query));
                true
            }
            vk::ESCAPE => {
                let (searching, scanning) = {
                    let st = self.st.borrow();
                    (st.view.searching, st.view.scanning)
                };
                if scanning {
                    app::dispatch(inner, Command::StopLoading(self.pane));
                } else if searching {
                    self.stop_timer();
                    app::dispatch(inner, Command::SearchClosed(self.pane));
                } else if !window_text(self.edit).is_empty() {
                    self.stop_timer();
                    self.st.borrow_mut().suppress = true;
                    set_edit_text(self.edit, "", false);
                    self.st.borrow_mut().suppress = false;
                    app::dispatch(inner, Command::FilterChanged(self.pane, String::new()));
                } else {
                    app::focus_active_content(inner);
                }
                true
            }
            _ => false,
        }
    }

    fn stop_timer(&self) {
        self.st.borrow_mut().pending = false;
        // SAFETY: 우리 검색창 창의 입력 지연 타이머를 끈다 (없으면 실패를 무시).
        let _ = unsafe { KillTimer(Some(self.host), TIMER_FILTER) };
    }

    /// 입력 변경: 150ms 뒤 `FilterChanged` (BR-N-28).
    fn on_change(&self) {
        {
            let mut st = self.st.borrow_mut();
            if st.suppress {
                return;
            }
            st.pending = true;
        }
        let delay = FILTER_DELAY.as_millis() as u32;
        // SAFETY: 우리 검색창 창의 입력 지연 타이머 (같은 번호 = 다시 시작).
        unsafe { SetTimer(Some(self.host), TIMER_FILTER, delay, None) };
    }

    fn on_timer(&self, inner: &Inner) {
        self.stop_timer();
        let value = window_text(self.edit);
        app::dispatch(inner, Command::FilterChanged(self.pane, value));
    }
}

/// 검색창 창 프로시저.
extern "system" fn search_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("검색창", hwnd, msg, wparam, lparam, || {
        let Some((inner, search)) = app::search_box_for(hwnd) else {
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
                let palette = inner.palette();
                let client = client_rect(hwnd);
                fill(painter.hdc(), client, palette.background);
                let line = scale(1, inner.dpi()).max(1);
                for edge in [
                    Rect::new(client.left, client.top, client.right, client.top + line),
                    Rect::new(
                        client.left,
                        client.bottom - line,
                        client.right,
                        client.bottom,
                    ),
                    Rect::new(client.left, client.top, client.left + line, client.bottom),
                    Rect::new(client.right - line, client.top, client.right, client.bottom),
                ] {
                    fill(painter.hdc(), edge, palette.separator);
                }
                // SAFETY: 이 UI 스레드의 현재 포커스 창만 조회.
                if unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == search.edit
                {
                    fill(
                        painter.hdc(),
                        Rect::new(
                            client.left,
                            client.bottom - scale(2, inner.dpi()),
                            client.right,
                            client.bottom,
                        ),
                        palette.accent,
                    );
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_FILTER => {
                search.on_timer(&inner);
                LRESULT(0)
            }
            WM_CTLCOLOREDIT => edit_colors(&inner, wparam),
            WM_COMMAND => {
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                use windows::Win32::UI::WindowsAndMessaging::{EN_KILLFOCUS, EN_SETFOCUS};
                if matches!(code, EN_SETFOCUS | EN_KILLFOCUS) {
                    // SAFETY: 검색창 자체의 포커스 표시를 갱신한다.
                    let _ = unsafe {
                        windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false)
                    };
                }
                if code == EN_CHANGE && HWND(lparam.0 as *mut _) == search.edit {
                    search.on_change();
                }
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}
