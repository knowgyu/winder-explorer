//! 주소창 (C-28 AddressBar · BreadcrumbStrip · CrumbMenu · CompletionList, frontend-components 2 · 3절, 계획 Step N19).
//!
//! - 표시 모드: 위치 표시 (`address.description_for`) 의 구간을 [이름][`›`] 로 그린다 (폭 맞춤 = [`crate::crumbs`],
//!   앞 구간은 `«` 메뉴로 접힘, BR-N-07). 구간 클릭 = `NavigateRequested`, `›` = 하위 폴더 메뉴
//!   (`CrumbMenuRequested` → 결과 전 "불러오는 중..." → 결과가 오면 메뉴를 다시 엶, 닫으면 `CrumbMenuClosed`,
//!   BR-N-08), 빈 곳 클릭 · Enter · Space = 편집 시작. 검색 결과 화면은 "검색 결과: q" 1개 (BR-N-35)
//! - 편집 모드 (BR-N-10): 표준 Edit 에 편집 문자열 (`address.edit_text`) 전체 선택. 입력 변경 100ms 뒤
//!   `AddressEditChanged` (자동 완성, BR-N-09 · 62: 로컬 경로만 core 가 판정), Enter = `AddressSubmitted`,
//!   Esc = 완성 목록 닫기 → (목록이 없으면) 편집 끝 (`AddressEditEnded`), 포커스 이동 = 편집 끝. 해석 실패
//!   (`failed_text`, BR-N-04) 가 오면 그 입력으로 편집을 다시 연다 (전체 선택)
//! - 자동 완성 목록: 주소창 아래 소유 팝업 (`Winder.CompletionList`, 활성화 · 포커스를 가져가지 않음). ↓ · ↑ =
//!   선택, Tab · 클릭 = 선택 (없으면 첫) 후보로 완성 + `\`, Enter = 선택 후보 경로로 제출 (Enter 때 다시 해석)
//!
//! - U3 드롭 대상 (계획 Step O17, BR-O-31 · 32, LC-28): 표시 모드의 구간이 드롭 대상이다. 등록 · 판별기는
//!   `app/shell_ui.rs` (좌표 → [`AddressBar::drop_target_at`] → 대상 폴더), 이 창은 머무는 구간 강조
//!   ([`AddressBar::set_drop_highlight`]) 와 측정용 구간 좌표 ([`AddressBar::crumb_points`]) 만 맡는다
//!
//! 경로 해석 · 열거는 하지 않는다 (작업 스레드, BR-F-82). 바탕 · 글자 = 팔레트 색 (BR-F-63).

use std::cell::RefCell;
use std::rc::Rc;

use winder_core::address::split_parent;
use winder_core::error::AppResult;
use winder_core::state::{AddressMode, Command, PaneModel};
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::{Location, PaneId};
use winder_shell::log_debug;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, DT_CENTER, DrawFocusRect, GetTextExtentPoint32W, HDC, HGDIOBJ, InvalidateRect,
    ScreenToClient, SelectObject, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, EN_CHANGE, EN_KILLFOCUS, ES_AUTOHSCROLL, EndMenu,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HWND_TOP, KillTimer, MA_NOACTIVATE,
    MF_GRAYED, MF_STRING, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW, SetMenuDefaultItem,
    SetTimer, SetWindowPos, TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenuEx, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_COMMAND, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_PAINT, WM_SETFOCUS,
    WM_SETFONT, WM_TIMER, WNDCLASS_STYLES, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::HSTRING;

use super::app::{self, Inner};
use super::{
    GdiFont, Painter, client_rect, create_window, default_proc, fill, guarded, place, rect_to_win,
    register_class, set_text, set_visible, text_with as draw_text,
};
use crate::crumbs::{CrumbHit, CrumbLayout, drop_slot, hit_test, layout_crumbs, slot_center};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_ADDRESS_BAR, CLASS_COMPLETION_LIST, CRUMB_MENU_MAX, IDC_ADDRESS_BAR_FIRST,
    IDC_ADDRESS_EDIT, IDC_CRUMB_MENU_FIRST, IDC_CRUMB_OVERFLOW_MENU_FIRST,
};
use crate::keys::vk;

/// 자동 완성 입력 지연 타이머 (주소창 창, BR-N-09 = core `COMPLETION_DELAY`).
const TIMER_EDIT: usize = 1;
/// 안쪽 여백 · 구간 이름 좌우 여백 (DIP).
const PADDING_DIP: i32 = 6;
/// 편집 Edit 높이 (DIP, 세로 가운데).
const EDIT_HEIGHT_DIP: i32 = 22;
/// 완성 목록 한 줄 높이 · 최대 줄 수.
const LIST_ROW_DIP: i32 = 24;
const LIST_ROWS: usize = 10;
/// 접힌 구간 메뉴 최대 항목 수 (`IDC_CRUMB_OVERFLOW_MENU_FIRST` 범위).
const OVERFLOW_MENU_MAX: usize = 200;
/// 구간 뒤 하위 폴더 표시 · 접힌 구간 표시 (글자).
const CHEVRON: &str = "\u{203A}";
const OVERFLOW: &str = "\u{00AB}";

/// 상태에서 읽은 주소창 표시 값 (바뀐 것만 반영).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AddressView {
    /// 구간 (이름, 위치). 위치 표시가 없으면 표시 이름 1개.
    crumbs: Vec<(String, Location)>,
    /// 위치 표시 (작업 결과) 가 있는지 (없으면 `›` 메뉴 없음).
    described: bool,
    /// 검색 결과 화면 제목 (있으면 구간 대신).
    title: Option<String>,
    /// 해석 실패 입력 (편집을 다시 엶, BR-N-04).
    failed: Option<String>,
    /// 자동 완성 후보 이름 (편집 모드일 때만).
    candidates: Vec<String>,
    /// 구간 메뉴: `Some(true)` = 결과 (또는 실패) 있음, `Some(false)` = 불러오는 중.
    menu_loaded: Option<bool>,
    /// 위치 표시의 편집 문자열 (드라이브 · UNC 경로 모양 파싱 이름, U3 드롭 대상 판정 `drop_allowed` 의 첫
    /// 단계). 위치 표시 전 = `None`.
    drop_path: Option<String>,
}

impl AddressView {
    /// pane 상태 → 표시 값.
    pub(crate) fn of(pane: &PaneModel) -> Self {
        let title = pane
            .search
            .shown()
            .map(|shown| text_with(StrKey::SearchResultsTitle, &[&shown.spec.query]));
        let described = pane.address.description_for(&pane.location);
        let crumbs = match described {
            Some(description) => description
                .crumbs
                .iter()
                .map(|c| (c.name.clone(), c.location()))
                .collect(),
            None => vec![(
                pane.location.display_name().to_owned(),
                pane.location.clone(),
            )],
        };
        let candidates = if pane.address.mode == AddressMode::Edit {
            pane.address
                .completion
                .candidates()
                .iter()
                .map(|item| item.match_name().to_owned())
                .collect()
        } else {
            Vec::new()
        };
        Self {
            crumbs,
            drop_path: described.map(|d| d.edit_text.clone()),
            described: described.is_some(),
            title,
            failed: pane.address.failed_text.clone(),
            candidates,
            menu_loaded: pane
                .address
                .crumb_menu
                .as_ref()
                .map(|m| m.entries.is_some() || m.failed),
        }
    }
}

#[derive(Default)]
struct AddressUi {
    view: AddressView,
    /// 마지막으로 그린 구간 배치와 그 시작 x (주소창 좌표, 클릭 판정용).
    layout: CrumbLayout,
    origin: i32,
    editing: bool,
    suppress: bool,
    focused: bool,
    /// Esc 로 닫은 완성 목록 (다음 입력 변경까지).
    list_closed: bool,
    list_visible: bool,
    list_selected: Option<usize>,
    list_top: usize,
    /// 구간 메뉴가 열려 있고 결과를 기다림 → 결과가 오면 다시 엶.
    menu_waiting: bool,
    menu_refresh: bool,
    failed_seen: Option<String>,
    /// 드래그가 머무는 구간 (강조, U3 BR-O-32).
    drop_hover: Option<usize>,
}

/// pane 1개의 주소창.
pub(crate) struct AddressBar {
    pub(crate) pane: PaneId,
    /// 주소창 창 (`Winder.AddressBar`, 표시 모드 포커스 자리).
    pub(crate) host: HWND,
    /// 편집 Edit (편집 모드에만 보임).
    pub(crate) edit: HWND,
    /// 자동 완성 목록 (소유 팝업).
    pub(crate) list: HWND,
    st: RefCell<AddressUi>,
}

/// 창 클래스 등록 (주소창 · 완성 목록).
pub(crate) fn register_classes() -> AppResult<()> {
    register_class(CLASS_ADDRESS_BAR, Some(address_proc), super::RESIZE_REDRAW)?;
    register_class(CLASS_COMPLETION_LIST, Some(list_proc), WNDCLASS_STYLES(0))
}

/// 창 글자 전체.
pub(crate) fn window_text(hwnd: HWND) -> String {
    // SAFETY: 우리 창 핸들, 버퍼 길이는 슬라이스가 알려 준다.
    unsafe {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(len)])
    }
}

/// Edit 글자를 바꾸고 전체 선택 (`select_all`) 또는 끝에 캐럿.
pub(crate) fn set_edit_text(edit: HWND, value: &str, select_all: bool) {
    set_text(edit, value);
    let end = value.encode_utf16().count();
    let (start, stop) = if select_all {
        (0, -1)
    } else {
        (end as isize, end as isize)
    };
    // SAFETY: 우리 Edit 창에 선택 범위 메시지.
    unsafe {
        SendMessageW(
            edit,
            EM_SETSEL,
            Some(WPARAM(start as usize)),
            Some(LPARAM(stop)),
        )
    };
}

/// `WM_CTLCOLOREDIT`: 팔레트 색 (BR-F-63).
pub(crate) fn edit_colors(inner: &Inner, wparam: WPARAM) -> LRESULT {
    let palette = inner.palette();
    let hdc = HDC(wparam.0 as *mut _);
    // SAFETY: 그리기 직전 Edit 의 DC 에 글자 · 바탕 색을 지정한다.
    unsafe {
        SetTextColor(
            hdc,
            windows::Win32::Foundation::COLORREF(palette.text.to_colorref()),
        );
        SetBkColor(
            hdc,
            windows::Win32::Foundation::COLORREF(palette.background.to_colorref()),
        );
    }
    LRESULT(inner.background_brush().0 as isize)
}

/// 완성 결과 (BR-N-09): 상위 부분 (구분자 포함) + 후보 이름 (+ `\`).
fn completed(input: &str, name: &str, trailing: bool) -> String {
    let mut out = match split_parent(input) {
        Some((parent, _)) => format!("{parent}{name}"),
        None => name.to_owned(),
    };
    if trailing {
        out.push('\\');
    }
    out
}

impl AddressBar {
    /// 주소창 · 편집 Edit · 완성 목록을 만든다.
    pub(crate) fn create(parent: HWND, pane: PaneId) -> AppResult<Rc<Self>> {
        let host = create_window(
            CLASS_ADDRESS_BAR,
            text(StrKey::AddressBarName),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_ADDRESS_BAR_FIRST + u16::from(pane.0),
        )?;
        let edit = create_window(
            "Edit",
            "",
            WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WINDOW_EX_STYLE::default(),
            Some(host),
            IDC_ADDRESS_EDIT,
        )?;
        // 소유 팝업 (메뉴 핸들 자리 = 0): 활성화 · 포커스를 가져가지 않는다.
        let list = create_window(
            CLASS_COMPLETION_LIST,
            "",
            WS_POPUP | WS_BORDER,
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            Some(parent),
            0,
        )?;
        Ok(Rc::new(Self {
            pane,
            host,
            edit,
            list,
            st: RefCell::new(AddressUi::default()),
        }))
    }

    /// 편집 모드인지 (단축키 맥락 `AddressEdit`).
    pub(crate) fn is_editing(&self) -> bool {
        self.st.borrow().editing
    }

    /// Edit 글꼴.
    pub(crate) fn set_font(&self, font: &GdiFont) {
        // SAFETY: 우리 Edit 창, 살아 있는 글꼴 핸들 (Edit 보다 오래 보관), 다시 그림.
        unsafe { SendMessageW(self.edit, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
    }

    /// 배치 (주 창 좌표).
    pub(crate) fn layout(&self, rect: Rect, dpi: u32) {
        place(self.host, rect);
        let pad = scale(PADDING_DIP, dpi);
        let height = scale(EDIT_HEIGHT_DIP, dpi).min(rect.height());
        let top = ((rect.height() - height) / 2).max(0);
        place(
            self.edit,
            Rect::new(pad, top, (rect.width() - pad).max(pad), top + height),
        );
        if self.st.borrow().list_visible {
            self.position_list(dpi);
        }
    }

    /// 상태 반영 (화면 반영마다).
    pub(crate) fn sync(&self, inner: &Inner, view: AddressView) {
        let (repaint, failed, refresh_menu, candidates_changed) = {
            let mut st = self.st.borrow_mut();
            if st.view == view {
                return;
            }
            let old = std::mem::replace(&mut st.view, view);
            let view = &st.view;
            let repaint = old.crumbs != view.crumbs || old.title != view.title;
            let failed = view
                .failed
                .clone()
                .filter(|f| st.failed_seen.as_ref() != Some(f));
            let refresh_menu = st.menu_waiting && view.menu_loaded == Some(true);
            let candidates_changed = old.candidates != view.candidates;
            st.failed_seen = st.view.failed.clone();
            if refresh_menu {
                st.menu_waiting = false;
                st.menu_refresh = true;
            }
            if candidates_changed {
                st.list_selected = None;
                st.list_top = 0;
            }
            (repaint, failed, refresh_menu, candidates_changed)
        };
        if repaint {
            self.invalidate();
        }
        if refresh_menu {
            // 열린 "불러오는 중..." 메뉴를 닫는다 → 메뉴 루프가 결과로 다시 연다 (BR-N-08).
            // SAFETY: 이 스레드의 열린 메뉴를 끝낸다 (없으면 실패를 무시).
            let _ = unsafe { EndMenu() };
        }
        if let Some(failed) = failed {
            self.begin_edit(inner, Some(failed));
        } else if candidates_changed {
            self.update_list(inner.dpi());
        }
    }

    /// 화면 좌표의 드롭 대상 구간 (구간 번호, 위치). 편집 모드 · 검색 결과 화면 · 구간 밖 = `None`.
    pub(crate) fn drop_target_at(&self, screen: POINT) -> Option<(usize, Location)> {
        let mut point = screen;
        // SAFETY: 화면 좌표 → 우리 주소창 창 좌표 (지역 점).
        let _ = unsafe { ScreenToClient(self.host, &mut point) };
        let client = client_rect(self.host);
        if point.y < client.top || point.y >= client.bottom {
            return None;
        }
        let st = self.st.borrow();
        if st.editing || st.view.title.is_some() {
            return None;
        }
        let index = drop_slot(&st.layout, point.x - st.origin)?;
        let (_, location) = st.view.crumbs.get(index)?;
        Some((index, location.clone()))
    }

    /// 지금 위치 표시의 편집 문자열 (드롭 판정 첫 단계, 위치 표시 전 = `None`).
    pub(crate) fn drop_path(&self) -> Option<String> {
        self.st.borrow().view.drop_path.clone()
    }

    /// 드래그가 머무는 구간 강조 (`None` = 해제). 바뀔 때만 다시 그린다.
    pub(crate) fn set_drop_highlight(&self, index: Option<usize>) {
        let changed = {
            let mut st = self.st.borrow_mut();
            std::mem::replace(&mut st.drop_hover, index) != index
        };
        if changed {
            self.invalidate();
        }
    }

    /// 보이는 구간 (위치, 구간 가운데 화면 좌표), 왼쪽부터. 측정 (`--measure-ops drag`) 이 드롭 좌표로 쓴다.
    pub(crate) fn crumb_points(&self) -> Vec<(Location, POINT)> {
        let client = client_rect(self.host);
        let st = self.st.borrow();
        if st.editing || st.view.title.is_some() {
            return Vec::new();
        }
        st.layout
            .crumbs
            .iter()
            .filter_map(|slot| {
                let x = slot_center(&st.layout, slot.index)? + st.origin;
                let (_, location) = st.view.crumbs.get(slot.index)?;
                let mut point = POINT {
                    x,
                    y: client.top + client.height() / 2,
                };
                // SAFETY: 우리 주소창 창 좌표 → 화면 좌표 (지역 점).
                let _ = unsafe { ClientToScreen(self.host, &mut point) };
                Some((location.clone(), point))
            })
            .collect()
    }

    fn invalidate(&self) {
        // SAFETY: 우리 주소창 창을 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(self.host), None, true) };
    }

    /// 편집 시작 (BR-N-10): `value` (없으면 지금 위치의 편집 문자열) 전체 선택.
    pub(crate) fn begin_edit(&self, inner: &Inner, value: Option<String>) {
        let value = value.unwrap_or_else(|| {
            let state = inner.state.borrow();
            state
                .pane(self.pane)
                .map(|p| p.address.edit_text(&p.location))
                .unwrap_or_default()
        });
        {
            let mut st = self.st.borrow_mut();
            st.editing = true;
            st.list_closed = false;
            st.suppress = true;
        }
        set_edit_text(self.edit, &value, true);
        self.st.borrow_mut().suppress = false;
        set_visible(self.edit, true);
        // SAFETY: 우리 Edit 창에 포커스 (보인 뒤).
        let _ = unsafe { SetFocus(Some(self.edit)) };
        select_all(self.edit);
        self.invalidate();
    }

    /// 편집 끝. `notify` = `AddressEditEnded` 를 보냄 (제출이면 보내지 않음), `focus_view` = 기본 보기로 포커스.
    pub(crate) fn end_edit(&self, inner: &Inner, notify: bool, focus_view: bool) {
        {
            let mut st = self.st.borrow_mut();
            if !st.editing {
                return;
            }
            st.editing = false;
            st.list_visible = false;
        }
        // SAFETY: 우리 주소창 창의 입력 지연 타이머 · 완성 목록 창.
        unsafe {
            let _ = KillTimer(Some(self.host), TIMER_EDIT);
        }
        set_visible(self.list, false);
        // SAFETY: 이 스레드의 포커스 창 조회.
        let had_focus = unsafe { GetFocus() } == self.edit;
        if had_focus && focus_view {
            app::focus_active_content(inner);
        }
        set_visible(self.edit, false);
        self.invalidate();
        if notify {
            app::dispatch(inner, Command::AddressEditEnded(self.pane));
        }
    }

    /// 편집 Edit 의 키 (메시지 루프, 단축키 표 다음). `true` = 처리함.
    pub(crate) fn edit_key(&self, inner: &Inner, key: u16, ctrl_or_alt: bool) -> bool {
        if !self.is_editing() {
            return false;
        }
        let list_visible = self.st.borrow().list_visible;
        match key {
            vk::RETURN => {
                let mut value = window_text(self.edit);
                let selected = self.selected_candidate();
                if list_visible && let Some(name) = selected {
                    value = completed(&value, &name, false);
                }
                self.end_edit(inner, false, true);
                app::dispatch(inner, Command::AddressSubmitted(self.pane, value));
                true
            }
            vk::ESCAPE => {
                if list_visible {
                    {
                        let mut st = self.st.borrow_mut();
                        st.list_closed = true;
                        st.list_visible = false;
                    }
                    set_visible(self.list, false);
                } else {
                    self.end_edit(inner, true, true);
                }
                true
            }
            vk::DOWN | vk::UP if list_visible => {
                self.move_selection(key == vk::DOWN);
                true
            }
            vk::TAB if !ctrl_or_alt && list_visible => {
                let name = self
                    .selected_candidate()
                    .or_else(|| self.st.borrow().view.candidates.first().cloned());
                if let Some(name) = name {
                    self.complete_with(&name);
                }
                true
            }
            _ => false,
        }
    }

    fn selected_candidate(&self) -> Option<String> {
        let st = self.st.borrow();
        st.list_selected
            .and_then(|i| st.view.candidates.get(i))
            .cloned()
    }

    /// 후보로 완성 + `\` (입력 변경 → 100ms 뒤 새 상위 열거).
    fn complete_with(&self, name: &str) {
        let value = completed(&window_text(self.edit), name, true);
        set_edit_text(self.edit, &value, false);
    }

    fn move_selection(&self, down: bool) {
        {
            let mut st = self.st.borrow_mut();
            let count = st.view.candidates.len();
            if count == 0 {
                return;
            }
            let next = match (st.list_selected, down) {
                (None, true) => 0,
                (None, false) => count - 1,
                (Some(i), true) => (i + 1).min(count - 1),
                (Some(i), false) => i.saturating_sub(1),
            };
            st.list_selected = Some(next);
            if next < st.list_top {
                st.list_top = next;
            } else if next >= st.list_top + LIST_ROWS {
                st.list_top = next + 1 - LIST_ROWS;
            }
        }
        // SAFETY: 우리 완성 목록 창을 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(self.list), None, true) };
    }

    /// 완성 목록 보임 · 위치 갱신 (편집 중 + 후보 있음 + Esc 로 닫지 않음).
    fn update_list(&self, dpi: u32) {
        let visible = {
            let mut st = self.st.borrow_mut();
            st.list_visible = st.editing && !st.list_closed && !st.view.candidates.is_empty();
            st.list_visible
        };
        if visible {
            self.position_list(dpi);
            // SAFETY: 우리 완성 목록 창을 다시 그리게 한다.
            let _ = unsafe { InvalidateRect(Some(self.list), None, true) };
            // LC-20 측정 지점 `completion_shown` (측정 모드에서만 기록).
            app::folder_measure::point(app::folder_measure::FolderPoint::CompletionShown);
        } else {
            set_visible(self.list, false);
        }
    }

    fn position_list(&self, dpi: u32) {
        let rows = self.st.borrow().view.candidates.len().min(LIST_ROWS);
        let mut rect = windows::Win32::Foundation::RECT::default();
        // SAFETY: 우리 주소창 창의 화면 사각형 (out 변수는 지역).
        let _ = unsafe { GetWindowRect(self.host, &mut rect) };
        let height = scale(LIST_ROW_DIP, dpi) * rows as i32 + scale(2, dpi);
        // SAFETY: 우리 소유 팝업을 주소창 바로 아래에 보인다 (활성화하지 않음).
        let _ = unsafe {
            SetWindowPos(
                self.list,
                Some(HWND_TOP),
                rect.left,
                rect.bottom,
                rect.right - rect.left,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
    }

    /// 입력 변경 (`EN_CHANGE`): 100ms 뒤 `AddressEditChanged` (BR-N-09).
    fn on_change(&self) {
        {
            let mut st = self.st.borrow_mut();
            if st.suppress || !st.editing {
                return;
            }
            st.list_closed = false;
        }
        let delay = winder_core::state::COMPLETION_DELAY.as_millis() as u32;
        // SAFETY: 우리 주소창 창의 입력 지연 타이머 (같은 번호 = 다시 시작).
        unsafe { SetTimer(Some(self.host), TIMER_EDIT, delay, None) };
    }

    fn on_timer(&self, inner: &Inner) {
        // SAFETY: 우리 주소창 창의 1회용 타이머를 끈다.
        let _ = unsafe { KillTimer(Some(self.host), TIMER_EDIT) };
        if !self.is_editing() {
            return;
        }
        let value = window_text(self.edit);
        app::dispatch(inner, Command::AddressEditChanged(self.pane, value));
        let dpi = inner.dpi();
        self.update_list(dpi);
    }

    fn on_click(&self, inner: &Inner, x: i32) {
        if self.is_editing() {
            return;
        }
        let (hit, crumbs, slot) = {
            let st = self.st.borrow();
            let local = x - st.origin;
            let hit = if st.view.title.is_some() {
                CrumbHit::Empty
            } else {
                hit_test(&st.layout, local)
            };
            let slot = match hit {
                CrumbHit::Chevron(i) => st
                    .layout
                    .crumbs
                    .iter()
                    .find(|c| c.index == i)
                    .map(|c| c.chevron.left + st.origin),
                CrumbHit::Overflow => Some(st.origin),
                _ => None,
            };
            (hit, st.view.crumbs.clone(), slot)
        };
        match hit {
            CrumbHit::Crumb(i) => {
                if let Some((_, location)) = crumbs.get(i) {
                    app::dispatch(
                        inner,
                        Command::NavigateRequested(self.pane, location.clone()),
                    );
                }
            }
            CrumbHit::Chevron(i) => self.crumb_menu(inner, i, slot.unwrap_or(x)),
            CrumbHit::Overflow => self.overflow_menu(inner, slot.unwrap_or(0)),
            CrumbHit::Empty => self.begin_edit(inner, None),
        }
    }

    /// 메뉴 위치 (주소창 x → 화면 좌표, 주소창 아래).
    fn menu_point(&self, x: i32) -> POINT {
        let client = client_rect(self.host);
        let mut point = POINT {
            x,
            y: client.bottom,
        };
        // SAFETY: 우리 주소창 창 좌표 → 화면 좌표 (지역 변수).
        let _ = unsafe { ClientToScreen(self.host, &mut point) };
        point
    }

    /// 구간 하위 폴더 메뉴 (BR-N-08): 결과 전 "불러오는 중..." → 결과가 오면 다시 엶 → 고르면 이동.
    fn crumb_menu(&self, inner: &Inner, index: usize, x: i32) {
        if !self.st.borrow().view.described {
            return;
        }
        let pane = self.pane;
        app::dispatch(inner, Command::CrumbMenuRequested(pane, index));
        let point = self.menu_point(x);
        loop {
            let (entries, failed, next) = {
                let state = inner.state.borrow();
                let Some(p) = state.pane(pane) else {
                    return;
                };
                let Some(menu) = p.address.crumb_menu.as_ref() else {
                    return;
                };
                let next = p
                    .address
                    .description_for(&p.location)
                    .and_then(|d| d.crumbs.get(index + 1))
                    .map(|c| c.id.clone());
                let entries: Option<Vec<(String, Location)>> = menu.entries.as_ref().map(|items| {
                    items
                        .iter()
                        .take(usize::from(CRUMB_MENU_MAX))
                        .map(|item| {
                            (
                                item.name.clone(),
                                Location::Item {
                                    id: item.id.clone(),
                                    name: item.name.clone(),
                                },
                            )
                        })
                        .collect()
                });
                (entries, menu.failed, next)
            };
            {
                let mut st = self.st.borrow_mut();
                st.menu_waiting = entries.is_none() && !failed;
                st.menu_refresh = false;
            }
            let picked = track_crumb_menu(inner, point, entries.as_deref(), failed, next.as_ref());
            let refresh = {
                let mut st = self.st.borrow_mut();
                st.menu_waiting = false;
                std::mem::take(&mut st.menu_refresh)
            };
            let chosen = picked
                .and_then(|i| entries.as_ref().and_then(|e| e.get(i)))
                .map(|(_, location)| location.clone());
            if let Some(location) = chosen {
                app::dispatch(inner, Command::CrumbMenuClosed(pane));
                app::dispatch(inner, Command::NavigateRequested(pane, location));
                return;
            }
            if !refresh {
                app::dispatch(inner, Command::CrumbMenuClosed(pane));
                return;
            }
        }
    }

    /// 접힌 구간 메뉴 (`«`): 고르면 그 구간으로 이동.
    fn overflow_menu(&self, inner: &Inner, x: i32) {
        let (hidden, crumbs) = {
            let st = self.st.borrow();
            (st.layout.hidden, st.view.crumbs.clone())
        };
        let hidden: Vec<(String, Location)> = crumbs
            .into_iter()
            .take(hidden.min(OVERFLOW_MENU_MAX))
            .collect();
        if hidden.is_empty() {
            return;
        }
        let point = self.menu_point(x);
        let first = u32::from(IDC_CRUMB_OVERFLOW_MENU_FIRST);
        // SAFETY: 팝업 메뉴를 만들어 항목을 붙이고, 띄운 뒤 없앤다 (문자열은 호출 동안 유효).
        let picked = unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            for (slot, (name, _)) in hidden.iter().enumerate() {
                let label = HSTRING::from(name.as_str());
                let _ = AppendMenuW(menu, MF_STRING, first as usize + slot, &label);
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
        if let Some((_, location)) = picked
            .checked_sub(first)
            .and_then(|slot| hidden.get(slot as usize))
        {
            app::dispatch(
                inner,
                Command::NavigateRequested(self.pane, location.clone()),
            );
        }
    }

    fn paint(&self, inner: &Inner) {
        let painter = Painter::begin(self.host);
        let hdc = painter.hdc();
        let palette = inner.palette();
        let dpi = inner.dpi();
        let client = client_rect(self.host);
        fill(hdc, client, palette.background);
        let line = scale(1, dpi).max(1);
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
            fill(hdc, edge, palette.separator);
        }
        let (editing, focused, described, hover, title, names) = {
            let st = self.st.borrow();
            (
                st.editing,
                st.focused,
                st.view.described,
                st.drop_hover,
                st.view.title.clone(),
                st.view
                    .crumbs
                    .iter()
                    .map(|(n, _)| n.clone())
                    .collect::<Vec<_>>(),
            )
        };
        if editing || focused {
            fill(
                hdc,
                Rect::new(
                    client.left,
                    client.bottom - scale(2, dpi),
                    client.right,
                    client.bottom,
                ),
                palette.accent,
            );
        }
        if editing {
            return;
        }
        let pad = scale(PADDING_DIP, dpi);
        let area = Rect::new(
            client.left + pad,
            client.top,
            (client.right - pad).max(client.left + pad),
            client.bottom,
        );
        let layout = inner.with_font(|font| {
            if let Some(title) = &title {
                draw_text(hdc, title, area, palette.text, font, Default::default());
                return CrumbLayout::default();
            }
            let widths: Vec<i32> = names
                .iter()
                .map(|n| measure(hdc, font, n) + pad * 2)
                .collect();
            // 위치 표시 (작업 결과) 전에는 하위 폴더 메뉴가 없어 `›` 를 그리지 않는다.
            let chevron = if described {
                measure(hdc, font, CHEVRON) + pad * 2
            } else {
                0
            };
            let overflow = measure(hdc, font, OVERFLOW) + pad * 2;
            let layout = layout_crumbs(&widths, chevron, overflow, area.width());
            let span_rect = |left: i32, right: i32| {
                Rect::new(area.left + left, area.top, area.left + right, area.bottom)
            };
            if let Some(span) = layout.overflow {
                draw_text(
                    hdc,
                    OVERFLOW,
                    span_rect(span.left, span.right),
                    palette.secondary_text,
                    font,
                    DT_CENTER,
                );
            }
            for slot in &layout.crumbs {
                // 드래그가 머무는 구간 = 선택 색 (U3 BR-O-32).
                let dropping = hover == Some(slot.index);
                let (text_color, chevron_color) = if dropping {
                    fill(
                        hdc,
                        span_rect(slot.label.left, slot.chevron.right),
                        palette.selection,
                    );
                    (palette.selection_text, palette.selection_text)
                } else {
                    (palette.text, palette.secondary_text)
                };
                if let Some(name) = names.get(slot.index) {
                    let label = span_rect(slot.label.left + pad, slot.label.right - pad);
                    draw_text(hdc, name, label, text_color, font, Default::default());
                }
                draw_text(
                    hdc,
                    CHEVRON,
                    span_rect(slot.chevron.left, slot.chevron.right),
                    chevron_color,
                    font,
                    DT_CENTER,
                );
            }
            layout
        });
        {
            let mut st = self.st.borrow_mut();
            st.layout = layout;
            st.origin = area.left;
        }
        if focused {
            let inset = scale(2, dpi);
            let focus = rect_to_win(Rect::new(
                client.left + inset,
                client.top + inset,
                client.right - inset,
                client.bottom - inset,
            ));
            // SAFETY: 그리는 중인 DC 에 키보드 포커스 표시.
            let _ = unsafe { DrawFocusRect(hdc, &focus) };
        }
    }

    fn paint_list(&self, inner: &Inner) {
        let painter = Painter::begin(self.list);
        let hdc = painter.hdc();
        let palette = inner.palette();
        let dpi = inner.dpi();
        let client = client_rect(self.list);
        fill(hdc, client, palette.background);
        let (names, selected, top) = {
            let st = self.st.borrow();
            (st.view.candidates.clone(), st.list_selected, st.list_top)
        };
        let row_height = scale(LIST_ROW_DIP, dpi);
        let pad = scale(PADDING_DIP, dpi);
        inner.with_font(|font| {
            for (row, (index, name)) in names
                .iter()
                .enumerate()
                .skip(top)
                .take(LIST_ROWS)
                .enumerate()
            {
                let y = client.top + row_height * row as i32;
                let rect = Rect::new(client.left, y, client.right, y + row_height);
                let chosen = selected == Some(index);
                if chosen {
                    fill(hdc, rect, palette.selection);
                }
                let color = if chosen {
                    palette.selection_text
                } else {
                    palette.text
                };
                let label = Rect::new(rect.left + pad, rect.top, rect.right - pad, rect.bottom);
                draw_text(hdc, name, label, color, font, Default::default());
            }
        });
    }

    /// 완성 목록 클릭: 그 후보로 완성 (편집 계속).
    fn on_list_click(&self, inner: &Inner, y: i32) {
        let row_height = scale(LIST_ROW_DIP, inner.dpi()).max(1);
        let name = {
            let mut st = self.st.borrow_mut();
            let index = st.list_top + (y.max(0) / row_height) as usize;
            let name = st.view.candidates.get(index).cloned();
            if name.is_some() {
                st.list_selected = Some(index);
            }
            name
        };
        if let Some(name) = name {
            self.complete_with(&name);
        }
    }

    fn on_list_wheel(&self, delta: i16) {
        {
            let mut st = self.st.borrow_mut();
            let max_top = st.view.candidates.len().saturating_sub(LIST_ROWS);
            let steps = (i32::from(delta) / 120 * 3).unsigned_abs() as usize;
            st.list_top = if delta > 0 {
                st.list_top.saturating_sub(steps)
            } else {
                (st.list_top + steps).min(max_top)
            };
        }
        // SAFETY: 우리 완성 목록 창을 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(self.list), None, true) };
    }
}

/// Edit 전체 선택.
pub(crate) fn select_all(edit: HWND) {
    // SAFETY: 우리 Edit 창에 전체 선택 메시지.
    unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
}

/// 글자 폭 (픽셀).
fn measure(hdc: HDC, font: Option<&GdiFont>, value: &str) -> i32 {
    let wide: Vec<u16> = value.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: 그리는 중인 DC 에 글꼴을 골라 폭을 재고 이전 글꼴로 돌린다 (문자열 · out 변수는 지역).
    unsafe {
        let previous = font.map(|f| SelectObject(hdc, HGDIOBJ(f.handle().0)));
        let _ = GetTextExtentPoint32W(hdc, &wide, &mut size);
        if let Some(previous) = previous {
            SelectObject(hdc, previous);
        }
    }
    size.cx
}

/// 구간 메뉴를 띄운다. 반환 = 고른 항목 순번 (`None` = 닫음 · 다시 열기).
fn track_crumb_menu(
    inner: &Inner,
    point: POINT,
    entries: Option<&[(String, Location)]>,
    failed: bool,
    next: Option<&winder_core::task::ItemId>,
) -> Option<usize> {
    let first = u32::from(IDC_CRUMB_MENU_FIRST);
    // SAFETY: 팝업 메뉴를 만들어 항목을 붙이고, 띄운 뒤 없앤다 (문자열은 호출 동안 유효).
    let picked = unsafe {
        let menu = CreatePopupMenu().ok()?;
        let placeholder = |key: StrKey| {
            let label = HSTRING::from(text(key));
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &label);
        };
        match entries {
            _ if failed => placeholder(StrKey::CrumbMenuFailed),
            None => placeholder(StrKey::CrumbMenuLoading),
            Some([]) => placeholder(StrKey::CrumbMenuEmpty),
            Some(entries) => {
                for (slot, (name, location)) in entries.iter().enumerate() {
                    let label = HSTRING::from(name.as_str());
                    let id = first + slot as u32;
                    let _ = AppendMenuW(menu, MF_STRING, id as usize, &label);
                    // 지금 경로상의 다음 구간 = 굵게 (메뉴 기본 항목).
                    if next.is_some_and(|n| location.item_id() == Some(n)) {
                        let _ = SetMenuDefaultItem(menu, id, 0);
                    }
                }
            }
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
    picked.checked_sub(first).map(|i| i as usize)
}

/// 주소창 창 프로시저.
extern "system" fn address_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("주소창", hwnd, msg, wparam, lparam, || {
        let Some((inner, bar)) = app::address_bar_for(hwnd) else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                bar.paint(&inner);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                if !bar.is_editing() {
                    // SAFETY: 우리 주소창 창에 포커스 (표시 모드 포커스 자리).
                    let _ = unsafe { SetFocus(Some(hwnd)) };
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = i32::from((lparam.0 & 0xFFFF) as i16);
                bar.on_click(&inner, x);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let key = (wparam.0 & 0xFFFF) as u16;
                if key == vk::RETURN || key == vk::SPACE {
                    bar.begin_edit(&inner, None);
                    return LRESULT(0);
                }
                default_proc(hwnd, msg, wparam, lparam)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                bar.st.borrow_mut().focused = msg == WM_SETFOCUS;
                bar.invalidate();
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_EDIT => {
                bar.on_timer(&inner);
                LRESULT(0)
            }
            WM_CTLCOLOREDIT => edit_colors(&inner, wparam),
            WM_COMMAND => {
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                if HWND(lparam.0 as *mut _) == bar.edit {
                    match code {
                        EN_CHANGE => bar.on_change(),
                        EN_KILLFOCUS if bar.is_editing() => {
                            log_debug!("주소창 편집 끝 (포커스 이동)");
                            bar.end_edit(&inner, true, false);
                        }
                        _ => {}
                    }
                }
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}

/// 완성 목록 창 프로시저 (활성화 · 포커스를 가져가지 않음).
extern "system" fn list_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("자동 완성 목록", hwnd, msg, wparam, lparam, || {
        let Some((inner, bar)) = app::address_bar_for(hwnd) else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                bar.paint_list(&inner);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let y = i32::from(((lparam.0 >> 16) & 0xFFFF) as i16);
                bar.on_list_click(&inner, y);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                bar.on_list_wheel(((wparam.0 >> 16) & 0xFFFF) as i16);
                LRESULT(0)
            }
            _ => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::completed;

    #[test]
    fn completion_keeps_the_parent_and_adds_a_separator() {
        assert_eq!(completed(r"C:\Us", "Users", true), r"C:\Users\");
        assert_eq!(completed(r"C:\Users\ab", "abc", false), r"C:\Users\abc");
        assert_eq!(completed("do", "docs", true), r"docs\");
        assert_eq!(completed("a/b", "bin", false), "a/bin");
    }
}
