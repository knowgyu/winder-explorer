//! 칼럼뷰 창 (C-24 ColumnView, `Winder.ColumnView`, pane 마다 1개, U4 계획 Step C13 · C14).
//!
//! - 창 1개 · 그리기 대상 1개에 모든 열을 가로 위치만큼 옮겨 그린다 (BR-C-56, LC-38). 보이는 열만, 열마다 보이는
//!   행만, 글자 배치 = 열마다 보이는 행 ± 1화면 보관 ([`paint`])
//! - 그리기 대상 = 작업 스레드가 준비한 장치의 스왑 체인 경로 또는 대체 `ID2D1HwndRenderTarget` ([`graphics`],
//!   `win::render`). 준비 전 = GDI 배경만 (BR-C-55)
//! - 입력 ([`input`]): 클릭 · Ctrl · Shift 클릭 · 두 번 클릭 · 빈 공간 · 휠 · Shift+휠 · 경계 끌기 · Shift+끌기 · 두 번
//!   클릭 맞춤 · 손잡이 끌기 → `Command::Column*`. 키 (방향키 · Home · End · Page · → · ← · Enter · Ctrl+A · 입력
//!   검색) 는 주 창 번역 전 처리 (`app/column_ui.rs` `pre_translate`) 가 이 창의 [`ColumnView::on_key`] ·
//!   [`ColumnView::on_char`] 로 넘긴다 (BR-C-28 ~ 30, 키 표보다 먼저)
//! - Winder 화면 (U3 재사용, BR-C-42 ~ 47): 선택 스냅숏 ([`ColumnView::selection`], `SelectionSource`), 이름 편집
//!   상자 (`IDC_NAME_EDIT` 401, 행 위치 덧씌움, 금지 문자 입력 차단 · 풍선), 우클릭 · 메뉴 키 = 클래식 전체 메뉴 (오류
//!   경계 · 대기 커서 · 측정 주입 지점 `OpsFault::SurfaceMenu`), 끌기 = 셸 드래그, 놓기 = 폴더 행 (`ColumnFolder`) ·
//!   열 빈 공간 (그 열 폴더), `drop_allowed`, 폴더 행 위 1초 머묾 = 그 폴더 열기, 놓기 = U3 D-2 Winder 조작 경로
//! - U1 칼럼뷰 시험 패널은 이 창이 대체했다 (BR-C-58, 계획 Step C20 에서 삭제)
//!
//! 재진입 규칙 (`win/app.rs` 머리말): 명령을 보내거나 (`app::dispatch`) Win32 호출 (창 메시지를 보낼 수 있음)
//! 동안 [`ColumnView`] 상태 (`RefCell`) 를 빌려 두지 않는다.

pub(crate) mod graphics;
pub(crate) mod input;
pub(crate) mod paint;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winder_core::column::{
    Column, ColumnId, ColumnLoad, ColumnModel, ColumnRef, PreviewTarget, SelectMode, preview_target,
};
use winder_core::error::AppResult;
use winder_core::fileop::{
    DropEffect, DropSite, OpOrigin, SelectionSnapshot, Surface, drop_allowed, drop_request,
};
use winder_core::preview::{PreviewSlot, PreviewState};
use winder_core::state::{Command, NoticeKind};
use winder_core::task::{Generation, ItemId, ItemKind, Location, PaneId};
use winder_core::theme::Palette;
use winder_shell::boundary::catch_panic;
use winder_shell::dragdrop::{self, DropDecision, DropRegistration, DropResolver};
use winder_shell::menu::{self, MenuOutcome};
use winder_shell::pidl::Pidl;
use winder_shell::{log_debug, log_info, log_warn};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect, ScreenToClient};
use windows::Win32::UI::Controls::{
    EDITBALLOONTIP, EM_GETSEL, EM_SETSEL, EM_SHOWBALLOONTIP, SetScrollInfo, TTI_ERROR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::FOLDERID_ComputerFolder;
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DLGC_WANTCHARS, DestroyWindow, EN_CHANGE, EN_KILLFOCUS, ES_AUTOHSCROLL,
    GetWindowTextLengthW, GetWindowTextW, KillTimer, PostMessageW, SB_HORZ, SCROLLINFO, SIF_PAGE,
    SIF_POS, SIF_RANGE, SendMessageW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_COMMAND,
    WM_CONTEXTMENU, WM_ERASEBKGND, WM_GETDLGCODE, WM_KILLFOCUS, WM_PAINT, WM_SETFOCUS, WM_SETFONT,
    WM_SIZE, WM_TIMER, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::PCWSTR;

use super::app::ops_measure::{self, OpsFault};
use super::app::{self, Inner, column_ui, column_ui::ColumnMark, column_ui::ColumnMarks};
use super::icons::IconCache;
use super::render::RenderContext;
use super::{
    UiEvent, WM_APP_RENAME_END, client_rect, create_window, default_proc, guarded, place,
    window_dpi,
};
use crate::column_layout::{self, Span, Strip};
use crate::geometry::{Rect, scale};
use crate::ids::{CLASS_COLUMN_VIEW, IDC_COLUMN_VIEW_FIRST, IDC_NAME_EDIT};
use crate::keys::{self, ColumnKey, Modifiers, name_edit};
use crate::rows::{self, ICON_SIZE_DIP, ROW_HEIGHT_DIP};

/// 장치 다시 준비 끝 알림 (칼럼뷰 창, wParam = 성공 1 · 실패 0, `graphics::reprepare` 가 보냄). 다른 앱 메시지
/// (`WM_APP + 1 ~ 24` · `+ 0x40` · `+ 0x41`) 와 겹치지 않는 값.
pub(crate) const WM_APP_GRAPHICS_RETRY: u32 = WM_APP + 0x48;

pub(super) const PADDING_DIP: i32 = 8;
pub(super) const GAP_DIP: i32 = 6;
pub(super) const ARROW_WIDTH_DIP: i32 = 14;
/// 열 세로 스크롤 손잡이 폭 (DIP, 열 오른쪽 안쪽).
pub(super) const THUMB_DIP: i32 = 6;
/// 손잡이 최소 길이 (DIP).
pub(super) const THUMB_MIN_DIP: i32 = 24;
/// 미리보기 열 큰 아이콘 (DIP).
pub(super) const PREVIEW_ICON_DIP: i32 = 48;
/// 목록에 아직 없는 항목의 선택 · 이름 편집 요청을 기다리는 한도 (U3 BR-O-17 · 36).
const PENDING_LIMIT: Duration = Duration::from_secs(5);
/// 기다리던 요청 다시 보기 타이머 (칼럼뷰 창).
const TIMER_PENDING: usize = 1;
/// 끌기 중 폴더 행 위 머묾 → 그 폴더 열기 (BR-C-47).
const DROP_HOVER_OPEN: Duration = Duration::from_secs(1);
/// 선택 항목 수가 이보다 많으면 행 강조 판정에 집합을 쓴다 (Ctrl+A 1만 항목, NFR-03).
pub(super) const SELECTION_SET_MIN: usize = 16;

/// 창 크기 계산 값 (물리 픽셀).
#[derive(Debug, Clone, Copy)]
pub(super) struct Metrics {
    pub(super) dpi: u32,
    pub(super) row: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) pad: i32,
    pub(super) icon: i32,
    pub(super) gap: i32,
    pub(super) arrow: i32,
    pub(super) thumb: i32,
    pub(super) grab: i32,
}

impl Metrics {
    pub(super) fn of(hwnd: HWND) -> Self {
        let dpi = window_dpi(hwnd);
        let client = client_rect(hwnd);
        Self {
            dpi,
            row: scale(ROW_HEIGHT_DIP, dpi).max(1),
            width: client.width(),
            height: client.height(),
            pad: scale(PADDING_DIP, dpi),
            icon: scale(ICON_SIZE_DIP, dpi),
            gap: scale(GAP_DIP, dpi),
            arrow: scale(ARROW_WIDTH_DIP, dpi),
            thumb: scale(THUMB_DIP, dpi).max(2),
            grab: scale(column_layout::DIVIDER_GRAB_DIP, dpi).max(2),
        }
    }

    /// 열 안 행의 글자 칸 (창 좌표, `left` · `right` = 열 창 x 범위).
    pub(super) fn text_rect(&self, left: i32, right: i32, top: i32) -> Rect {
        let l = left + self.pad + self.icon + self.gap;
        let r = (right - self.pad - self.arrow).max(l);
        Rect::new(l, top, r, top + self.row)
    }

    /// 맞춤 폭 = 글자 폭 + 이것 (아이콘 · 여백 · 화살표 · 손잡이).
    pub(super) fn fit_extra(&self) -> i32 {
        self.pad * 2 + self.icon + self.gap + self.arrow + self.thumb
    }
}

/// `index` 행의 위쪽 (창 좌표).
pub(super) fn row_top(index: usize, scroll: i32, row: i32) -> i32 {
    let top = (index as i64) * i64::from(row) - i64::from(scroll);
    i32::try_from(top).unwrap_or(if top < 0 { i32::MIN } else { i32::MAX })
}

/// 열 1개의 화면 상태 (`ColumnId` 로 모델 열과 짝).
pub(super) struct ColUi {
    pub(super) id: ColumnId,
    /// 세로 스크롤 (픽셀).
    pub(super) scroll: i32,
    /// 글자 배치 보관 (항목 → 배치). 키 = (DPI, 글자 칸 폭) 이 바뀌면 비움.
    pub(super) layouts: HashMap<ItemId, IDWriteTextLayout>,
    pub(super) layout_key: (u32, i32),
    /// 마지막으로 본 포커스 항목 · 그 행 (다시 열거 뒤 같은 화면 위치 유지, BR-C-48).
    focus: Option<(ItemId, usize)>,
}

impl ColUi {
    fn new(id: ColumnId) -> Self {
        Self {
            id,
            scroll: 0,
            layouts: HashMap::new(),
            layout_key: (0, 0),
            focus: None,
        }
    }
}

/// 상태 변화 판정용 요약 (자주 불리는 화면 반영에서 같으면 바로 돌아감).
#[derive(Debug, Clone, PartialEq)]
struct ViewKey {
    columns: Vec<ColKey>,
    active: usize,
    preview: Option<u32>,
    filter: String,
    palette: Palette,
    preview_phase: std::mem::Discriminant<winder_core::preview::PreviewPhase>,
    preview_info: Option<ItemId>,
    /// 표시 옵션 · 정렬 (바뀌면 다시 그림: 확장명 · 다시 정렬은 세대가 그대로일 수 있음).
    look: String,
}

#[derive(Debug, Clone, PartialEq)]
struct ColKey {
    id: ColumnId,
    generation: Generation,
    len: usize,
    load: ColumnLoad,
    selected: usize,
    first: Option<ItemId>,
    focus: Option<ItemId>,
    width: u32,
    /// 처음 · 마지막 항목 (다시 정렬 판정).
    ends: (Option<ItemId>, Option<ItemId>),
}

/// 끌기 중인 것 (마우스 잡음).
#[derive(Debug, Clone)]
pub(super) enum Drag {
    /// 열 · 미리보기 열 경계 (BR-C-24).
    Divider {
        target: ColumnRef,
        start_x: i32,
        start_dip: u32,
        all: bool,
        sent: u32,
    },
    /// 열 세로 스크롤 손잡이 (`grab` = 손잡이 위쪽에서 누른 곳까지).
    Thumb { column: ColumnId, grab: i32 },
    /// 사각형 끌기 선택 (FR-61). 세로 위치는 열 내용 좌표 (스크롤 포함), 가로는 창 좌표.
    Marquee {
        /// 시작한 열 번호 · 열.
        column: usize,
        id: ColumnId,
        start_x: i32,
        start_y: i32,
        x: i32,
        y: i32,
        /// Ctrl = 시작 전 선택에 뒤집어 더함.
        base: Option<Vec<ItemId>>,
        /// 마지막으로 보낸 선택.
        sent: Vec<ItemId>,
    },
}

/// 끌기 · 놓기 화면 상태 (UI 스레드).
#[derive(Default)]
pub(super) struct DropUi {
    /// 강조 (열 번호, 폴더 행 항목).
    pub(super) highlight: Option<(usize, Option<ItemId>)>,
    /// 머무는 폴더 행 (항목, 시작 시각, 이미 열었음).
    hover: Option<(ItemId, Instant, bool)>,
    /// 우리 창에서 시작한 끌기의 원본 (원본 열 폴더, 원본 항목).
    source: Option<(ItemId, Vec<ItemId>)>,
    /// 놓기 허용 판정 캐시 (폴더 → 허용).
    allowed: HashMap<ItemId, bool>,
}

/// 열린 이름 편집 상자 (BR-O-15, BR-C-44).
struct RenameBox {
    item: ItemId,
    original: String,
    keep: bool,
    column: ColumnId,
}

/// 칼럼뷰 화면 상태 (UI 스레드 전용).
pub(super) struct ViewSt {
    pub(super) render: Option<RenderContext>,
    pub(super) icons: IconCache,
    pub(super) cols: Vec<ColUi>,
    pub(super) scroll_x: i32,
    pub(super) focused: bool,
    pub(super) drag: Option<Drag>,
    pub(super) drop: DropUi,
    /// 미리보기 열 썸네일 비트맵 1개 (정보 번호 `PreviewState::info_serial`, 장치 세대, 비트맵, BR-C-56).
    pub(super) thumb: Option<(u64, u64, ID2D1Bitmap)>,
    /// 활성 열에 필터가 있을 때 보이는 항목 번호 (열, 세대, 항목 수, 필터 → 번호).
    filtered: Option<(ColumnId, Generation, usize, String, Vec<usize>)>,
    /// 측정 지점 (열마다 1회).
    pub(super) painted: HashSet<ColumnId>,
    pub(super) ended: HashSet<ColumnId>,
    rename: Option<RenameBox>,
    seen: Option<ViewKey>,
    pending_select: Option<(Vec<ItemId>, Instant)>,
    pending_rename: Option<(ItemId, Instant)>,
    /// 마지막으로 알린 처리기 자리 사각형.
    slot_rect: Option<Rect>,
}

impl ViewSt {
    /// 열의 보이는 행 수 (활성 열 필터 반영).
    pub(super) fn row_count(&self, column: &Column) -> usize {
        match self.filter_for(column) {
            Some(rows) => rows.len(),
            None => column.items.len(),
        }
    }

    /// 열의 `row` 행 항목 번호.
    pub(super) fn row_item(&self, column: &Column, row: usize) -> Option<usize> {
        match self.filter_for(column) {
            Some(rows) => rows.get(row).copied(),
            None => (row < column.items.len()).then_some(row),
        }
    }

    /// 항목 번호의 행 (필터로 숨으면 `None`).
    fn row_of_index(&self, column: &Column, index: usize) -> Option<usize> {
        match self.filter_for(column) {
            Some(rows) => rows.binary_search(&index).ok(),
            None => (index < column.items.len()).then_some(index),
        }
    }

    pub(super) fn row_of_item(&self, column: &Column, id: &ItemId) -> Option<usize> {
        let index = column.items.iter().position(|item| item.id == *id)?;
        self.row_of_index(column, index)
    }

    fn filter_for(&self, column: &Column) -> Option<&[usize]> {
        self.filtered
            .as_ref()
            .filter(|(id, generation, len, _, _)| {
                *id == column.id && *generation == column.generation && *len == column.items.len()
            })
            .map(|(.., rows)| rows.as_slice())
    }

    pub(super) fn col_ui(&self, id: ColumnId) -> Option<&ColUi> {
        self.cols.iter().find(|c| c.id == id)
    }

    pub(super) fn col_ui_mut(&mut self, id: ColumnId) -> Option<&mut ColUi> {
        self.cols.iter_mut().find(|c| c.id == id)
    }
}

/// 모델 → 열 띠 배치 (픽셀).
pub(super) fn strip_of(model: &ColumnModel, dpi: u32) -> Strip {
    let widths: Vec<i32> = model
        .columns
        .iter()
        .map(|c| column_layout::to_px(c.width, dpi))
        .collect();
    let preview = (preview_target(model) != PreviewTarget::None)
        .then(|| column_layout::to_px(model.preview_width, dpi));
    column_layout::strip(&widths, preview)
}

/// 칼럼뷰 창 1개 (pane 마다, 처음 칼럼뷰로 바꿀 때 만든다).
pub(crate) struct ColumnView {
    pane: PaneId,
    hwnd: HWND,
    edit: Cell<HWND>,
    shown: Cell<bool>,
    pub(super) st: RefCell<ViewSt>,
    drop_target: RefCell<Option<DropRegistration>>,
}

impl ColumnView {
    /// 칼럼뷰 창을 만든다 (숨김 상태, 그리기 대상은 장치 준비 뒤 `app/column_ui.rs` 가 붙임).
    pub(crate) fn create(parent: HWND, pane: PaneId) -> AppResult<Rc<Self>> {
        let hwnd = create_window(
            CLASS_COLUMN_VIEW,
            "",
            WS_CHILD | WS_TABSTOP | WS_CLIPCHILDREN | WS_HSCROLL,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_COLUMN_VIEW_FIRST + u16::from(pane.0),
        )?;
        let view = Rc::new(Self {
            pane,
            hwnd,
            edit: Cell::new(HWND::default()),
            shown: Cell::new(false),
            st: RefCell::new(ViewSt {
                render: None,
                icons: IconCache::new(),
                cols: Vec::new(),
                scroll_x: 0,
                focused: false,
                drag: None,
                drop: DropUi::default(),
                thumb: None,
                filtered: None,
                painted: HashSet::new(),
                ended: HashSet::new(),
                rename: None,
                seen: None,
                pending_select: None,
                pending_rename: None,
                slot_rect: None,
            }),
            drop_target: RefCell::new(None),
        });
        let resolver: Arc<dyn DropResolver> = Arc::new(ColumnDrop { pane });
        match dragdrop::register_drop_target(hwnd, resolver) {
            Ok(registration) => *view.drop_target.borrow_mut() = Some(registration),
            Err(error) => log_warn!("칼럼뷰 드롭 대상을 등록하지 못했습니다: {error}"),
        }
        Ok(view)
    }

    pub(crate) fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub(crate) fn pane(&self) -> PaneId {
        self.pane
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.shown.get()
    }

    /// 보임 · 숨김 (숨기면 이름 편집 취소 · 처리기 자리 비움, BR-C-44).
    pub(crate) fn set_shown(&self, inner: &Inner, shown: bool) {
        self.shown.set(shown);
        if !shown {
            self.end_rename(false);
        }
        {
            let mut st = self.st.borrow_mut();
            st.seen = None;
            // 다시 보일 때 열 모델이 새로 만들어지면 `ColumnId` 가 0 부터 다시 쓰여, 열별 1회 측정 지점
            // (`ColumnPainted` · `ColumnEnded`) 이 빠지지 않게 비운다 (D-U4-02).
            if !shown {
                st.painted.clear();
                st.ended.clear();
            }
        }
        super::set_visible(self.hwnd, shown);
        self.place_preview(inner);
    }

    /// 스크롤 위치를 꺼내고 열 화면 상태를 비운다 (열 번호는 탭마다 0 부터라 섞이면 안 됨).
    pub(crate) fn take_marks(&self) -> ColumnMarks {
        self.end_rename(false);
        let mut st = self.st.borrow_mut();
        let columns = std::mem::take(&mut st.cols)
            .into_iter()
            .map(|c| ColumnMark {
                id: c.id,
                scroll: c.scroll,
                focus: c.focus,
            })
            .collect();
        st.filtered = None;
        st.pending_select = None;
        st.pending_rename = None;
        ColumnMarks {
            x: std::mem::take(&mut st.scroll_x),
            columns,
        }
    }

    /// 스크롤 위치를 넣는다 ([`Self::take_marks`] 의 짝).
    pub(crate) fn put_marks(&self, marks: ColumnMarks) {
        let mut st = self.st.borrow_mut();
        st.scroll_x = marks.x;
        st.cols = marks
            .columns
            .into_iter()
            .map(|c| ColUi {
                scroll: c.scroll,
                focus: c.focus,
                ..ColUi::new(c.id)
            })
            .collect();
        st.filtered = None;
        st.seen = None;
    }

    /// 그리기 대상이 있는지.
    pub(crate) fn has_render(&self) -> bool {
        self.st.borrow().render.is_some()
    }

    /// 그리기 대상 붙이기 · 떼기 (장치 준비 · 대체 경로 · 장치 손실, `app/column_ui.rs`). 이전 장치 자원 (아이콘 ·
    /// 썸네일) 은 버림.
    pub(crate) fn set_render(&self, render: Option<RenderContext>) {
        {
            let mut st = self.st.borrow_mut();
            st.render = render;
            st.icons.clear();
            st.thumb = None;
        }
        self.invalidate();
    }

    /// 이름 편집 상자인지.
    pub(crate) fn is_rename_edit(&self, hwnd: HWND) -> bool {
        let edit = self.edit.get();
        !edit.is_invalid() && edit == hwnd
    }

    pub(crate) fn invalidate(&self) {
        // SAFETY: 우리 칼럼뷰 창 (없어진 창이면 실패를 무시), 전체 영역.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    // ---------- 상태 반영 ----------

    /// 화면 반영 (`app/column_ui.rs` `render`): 상태 요약이 그대로면 바로 돌아간다. 바뀌었으면 열 화면 상태 짝
    /// 맞춤 · 세로 위치 (포커스 행 보이게 · 다시 열거 뒤 위치 유지) · 가로 자동 스크롤 (BR-C-26) · 이름 편집 취소
    /// (편집 열이 닫힘) · 처리기 자리 · 다시 그리기.
    pub(crate) fn sync(&self, inner: &Inner) {
        if !self.shown.get() {
            return;
        }
        let metrics = Metrics::of(self.hwnd);
        let cancel_rename = {
            let state = inner.state.borrow();
            let Some(pane) = state.pane(self.pane) else {
                return;
            };
            let Some(model) = pane.column.as_ref() else {
                return;
            };
            // 아이콘 조회 결과 수 포함: `Icons` 작업이 끝나면 다시 그림 (BR-F-72).
            let look = format!(
                "{:?} {:?} {}",
                state.display,
                pane.view.sort,
                pane.icons.lookup_count()
            );
            let key = view_key(
                model,
                &pane.filter.text,
                inner.palette(),
                &state.preview,
                look,
            );
            let mut st = self.st.borrow_mut();
            if st.seen.as_ref() == Some(&key) {
                return;
            }
            let previous = st.seen.replace(key);
            apply_model(
                &mut st,
                model,
                &pane.filter.text,
                previous.as_ref(),
                metrics,
            );
            st.rename
                .as_ref()
                .is_some_and(|r| model.find(r.column).is_none())
        };
        if cancel_rename {
            self.end_rename(false);
        }
        self.update_hscroll(inner);
        self.place_preview(inner);
        self.invalidate();
        let pending = {
            let st = self.st.borrow();
            st.pending_select.is_some() || st.pending_rename.is_some()
        };
        if pending {
            // SAFETY: 우리 칼럼뷰 창의 1회용 타이머 (화면 반영 밖에서 다시 봄).
            unsafe { SetTimer(Some(self.hwnd), TIMER_PENDING, 0, None) };
        }
    }

    /// 열 띠 전체 폭 (픽셀).
    fn strip_total(&self, inner: &Inner, dpi: u32) -> i32 {
        let state = inner.state.borrow();
        state
            .pane(self.pane)
            .and_then(|p| p.column.as_ref())
            .map_or(0, |m| strip_of(m, dpi).total())
    }

    /// 가로 스크롤 막대 (넘칠 때만 보임).
    pub(super) fn update_hscroll(&self, inner: &Inner) {
        let metrics = Metrics::of(self.hwnd);
        let total = self.strip_total(inner, metrics.dpi);
        let scroll = self.st.borrow().scroll_x;
        let info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMin: 0,
            nMax: (total - 1).max(0),
            nPage: metrics.width.max(0) as u32,
            nPos: scroll,
            nTrackPos: 0,
        };
        // SAFETY: 우리 칼럼뷰 창의 가로 스크롤 막대, 크기를 채운 지역 구조체.
        unsafe { SetScrollInfo(self.hwnd, SB_HORZ, &info, true) };
    }

    /// 가로 위치 바꾸기 (이름 편집 취소, BR-C-44).
    pub(super) fn set_scroll_x(&self, inner: &Inner, value: i32) {
        let metrics = Metrics::of(self.hwnd);
        let total = self.strip_total(inner, metrics.dpi);
        let changed = {
            let mut st = self.st.borrow_mut();
            let value = column_layout::clamp_scroll(value, total, metrics.width);
            let changed = value != st.scroll_x;
            st.scroll_x = value;
            changed
        };
        if changed {
            self.end_rename(false);
            self.update_hscroll(inner);
            self.place_preview(inner);
            self.invalidate();
        }
    }

    /// 열 세로 위치 바꾸기 (그 열 이름 편집 취소).
    pub(super) fn set_scroll_y(&self, inner: &Inner, column: ColumnId, value: i32) {
        let metrics = Metrics::of(self.hwnd);
        let changed = {
            let state = inner.state.borrow();
            let Some((_, model_column)) = state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|m| m.find(column))
            else {
                return;
            };
            let mut st = self.st.borrow_mut();
            let count = st.row_count(model_column);
            let Some(ui) = st.col_ui_mut(column) else {
                return;
            };
            let value = rows::clamp_scroll(value, count, metrics.row, metrics.height);
            let changed = value != ui.scroll;
            ui.scroll = value;
            changed
        };
        if changed {
            let editing = self
                .st
                .borrow()
                .rename
                .as_ref()
                .is_some_and(|r| r.column == column);
            if editing {
                self.end_rename(false);
            }
            self.invalidate();
        }
    }

    /// 처리기 자리 알림 (UC → UP 유일한 호출, `preview_host::place`): 미리보기 열 큰 미리보기 칸 (창 좌표). 숨김 ·
    /// 미리보기 열 없음 · 화면 밖 = 빈 사각형. 같은 값이면 알리지 않는다.
    pub(crate) fn place_preview(&self, inner: &Inner) {
        let metrics = Metrics::of(self.hwnd);
        let rect = if self.shown.get() {
            let state = inner.state.borrow();
            let st = self.st.borrow();
            state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|m| strip_of(m, metrics.dpi).preview)
                .map(|span| preview_box(span, st.scroll_x, metrics))
                .filter(|r| r.right > 0 && r.left < metrics.width && !r.is_empty())
                .unwrap_or_default()
        } else {
            Rect::default()
        };
        let changed = {
            let mut st = self.st.borrow_mut();
            let changed = st.slot_rect != Some(rect);
            st.slot_rect = Some(rect);
            changed
        };
        if changed {
            super::preview_host::place(
                inner,
                PreviewSlot::ColumnPreview(self.pane),
                self.hwnd,
                rect,
            );
        }
    }

    /// 지금 화면에 보이는 열 폴더 (감시 상한 판정, LC-36).
    pub(crate) fn visible_folders(&self, inner: &Inner) -> Vec<Location> {
        let metrics = Metrics::of(self.hwnd);
        let state = inner.state.borrow();
        let Some(model) = state.pane(self.pane).and_then(|p| p.column.as_ref()) else {
            return Vec::new();
        };
        let scroll = self.st.borrow().scroll_x;
        strip_of(model, metrics.dpi)
            .visible_columns(scroll, metrics.width)
            .filter_map(|i| model.columns.get(i).map(|c| c.folder.clone()))
            .collect()
    }

    // ---------- 창 메시지 ----------

    fn handle(&self, inner: &Inner, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if let Some(result) = input::handle(self, inner, msg, wparam, lparam) {
            return result;
        }
        match msg {
            WM_PAINT => {
                paint::paint(self, inner);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_SIZE => {
                let width = (lparam.0 & 0xFFFF) as i32;
                let height = ((lparam.0 >> 16) & 0xFFFF) as i32;
                {
                    let mut st = self.st.borrow_mut();
                    if let Some(render) = st.render.as_mut() {
                        render.resize(width, height);
                    }
                    st.seen = None;
                }
                self.sync(inner);
                self.update_hscroll(inner);
                self.place_preview(inner);
                self.invalidate();
                LRESULT(0)
            }
            WM_CONTEXTMENU => {
                self.context_menu(inner, lparam);
                LRESULT(0)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                self.st.borrow_mut().focused = msg == WM_SETFOCUS;
                self.invalidate();
                LRESULT(0)
            }
            WM_GETDLGCODE => LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize),
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                if id == IDC_NAME_EDIT {
                    if code == EN_CHANGE {
                        self.rename_changed();
                    } else if code == EN_KILLFOCUS {
                        // 알림 처리 중에 Edit 를 없애지 않고 뒤로 미룬다.
                        // SAFETY: 우리 칼럼뷰 창에 인수 없는 앱 메시지.
                        let _ = unsafe {
                            PostMessageW(Some(self.hwnd), WM_APP_RENAME_END, WPARAM(0), LPARAM(0))
                        };
                    }
                }
                LRESULT(0)
            }
            WM_APP_RENAME_END => {
                self.end_rename(true);
                LRESULT(0)
            }
            WM_APP_GRAPHICS_RETRY => {
                column_ui::graphics_retry(inner, wparam.0 != 0);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TIMER_PENDING => {
                // SAFETY: 우리 칼럼뷰 창의 1회용 타이머를 끈다.
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_PENDING) };
                self.apply_pending(inner);
                LRESULT(0)
            }
            _ => default_proc(self.hwnd, msg, wparam, lparam),
        }
    }

    pub(super) fn take_focus(&self) {
        // SAFETY: 이 스레드의 포커스를 우리 칼럼뷰 창으로 (이미 있거나 편집 상자면 그대로).
        unsafe {
            let focused = GetFocus();
            if focused != self.hwnd && !self.is_rename_edit(focused) {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }

    // ---------- 키 (주 창 번역 전 처리에서) ----------

    /// 칼럼뷰 컨트롤 키 (`WM_KEYDOWN`, BR-C-28 · 29): 처리하면 `true`.
    pub(crate) fn on_key(&self, inner: &Inner, virtual_key: u16, modifiers: Modifiers) -> bool {
        let metrics = Metrics::of(self.hwnd);
        let page = rows::page_rows(metrics.height, metrics.row);
        let Some(key) = keys::column_key(virtual_key, modifiers, page) else {
            return false;
        };
        let pane = self.pane;
        let command = match key {
            ColumnKey::Move { mv, extend } => Command::ColumnMove { pane, mv, extend },
            ColumnKey::SelectAll => Command::ColumnSelectAll(pane),
            ColumnKey::Open => {
                let target = {
                    let state = inner.state.borrow();
                    state
                        .pane(pane)
                        .and_then(|p| p.column.as_ref())
                        .and_then(|m| {
                            let column = m.active_column()?;
                            let item = column
                                .selection
                                .focus
                                .clone()
                                .filter(|f| column.selection.items.contains(f))
                                .or_else(|| column.selection.items.first().cloned())?;
                            Some((m.active, item))
                        })
                };
                match target {
                    Some((column, item)) => Command::ColumnOpen { pane, column, item },
                    None => return true,
                }
            }
        };
        app::dispatch(inner, command);
        true
    }

    /// 입력 검색 글자 (`WM_CHAR`, BR-C-30): 처리하면 `true`.
    pub(crate) fn on_char(&self, inner: &Inner, ch: char, modifiers: Modifiers) -> bool {
        let Some(ch) = keys::type_ahead_char(ch, modifiers) else {
            return false;
        };
        app::dispatch(
            inner,
            Command::ColumnTypeAhead {
                pane: self.pane,
                ch,
                now: Instant::now(),
            },
        );
        true
    }

    // ---------- 선택 · Winder 화면 (BR-C-42) ----------

    /// 선택 스냅숏 (`SelectionSource`, BR-C-42): 활성 열 폴더 + 활성 열 선택 (표시 순서).
    pub(crate) fn selection(&self, inner: &Inner) -> Option<SelectionSnapshot> {
        let state = inner.state.borrow();
        let model = state.pane(self.pane)?.column.as_ref()?;
        let column = model.active_column()?;
        Some(SelectionSnapshot {
            pane: self.pane,
            surface: Surface::Column,
            folder: column.folder.clone(),
            items: column.selection.items.clone(),
        })
    }

    /// 활성 열 상태 표시줄 값 (보이는 항목 수, 전체 수, 선택 수, 불러오는 중).
    pub(crate) fn status(&self, inner: &Inner) -> Option<(usize, usize, usize, bool)> {
        let state = inner.state.borrow();
        let model = state.pane(self.pane)?.column.as_ref()?;
        let column = model.active_column()?;
        let st = self.st.borrow();
        let loading = matches!(column.load, ColumnLoad::Loading { .. });
        Some((
            st.row_count(column),
            column.items.len(),
            column.selection.items.len(),
            loading,
        ))
    }

    /// `Effect::SelectItems` (BR-O-36 · BR-C-42): 활성 열에 있으면 그 행을 보이게 (선택은 `reduce` 가 이미 함).
    /// 아직 열에 없으면 목록이 바뀔 때 다시 본다 ([`PENDING_LIMIT`] 까지).
    pub(crate) fn select_items(&self, inner: &Inner, items: Vec<ItemId>) {
        let found = self.show_item(inner, &items);
        let mut st = self.st.borrow_mut();
        st.pending_select = if found || items.is_empty() {
            None
        } else {
            Some((items, Instant::now()))
        };
    }

    /// 활성 열에서 `items` 중 첫 항목 행을 보이게 한다. 찾으면 `true`.
    fn show_item(&self, inner: &Inner, items: &[ItemId]) -> bool {
        let metrics = Metrics::of(self.hwnd);
        let found = {
            let state = inner.state.borrow();
            let Some(column) = state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|m| m.active_column())
            else {
                return false;
            };
            let mut st = self.st.borrow_mut();
            match items.iter().find_map(|id| st.row_of_item(column, id)) {
                Some(row) => {
                    let count = st.row_count(column);
                    if let Some(ui) = st.col_ui_mut(column.id) {
                        ui.scroll = rows::clamp_scroll(
                            rows::scroll_to_show(ui.scroll, row, metrics.row, metrics.height),
                            count,
                            metrics.row,
                            metrics.height,
                        );
                    }
                    true
                }
                None => false,
            }
        };
        if found {
            self.invalidate();
        }
        found
    }

    fn apply_pending(&self, inner: &Inner) {
        let (select, rename) = {
            let mut st = self.st.borrow_mut();
            let fresh = |at: &Instant| at.elapsed() < PENDING_LIMIT;
            (
                st.pending_select.take().filter(|(_, at)| fresh(at)),
                st.pending_rename.take().filter(|(_, at)| fresh(at)),
            )
        };
        if let Some((items, at)) = select {
            self.select_items(inner, items);
            if let Some((_, stamp)) = self.st.borrow_mut().pending_select.as_mut() {
                *stamp = at;
            }
        }
        if let Some((item, at)) = rename {
            self.begin_rename_item(inner, item);
            if let Some((_, stamp)) = self.st.borrow_mut().pending_rename.as_mut() {
                *stamp = at;
            }
        }
    }

    // ---------- 이름 편집 상자 (BR-C-44, U3 BR-O-15 · 16) ----------

    /// `Effect::BeginRename(.., Surface::Column, 항목)`: 같은 항목 상자가 열려 있으면 입력 그대로 열어 두고 금지
    /// 문자 풍선, 아니면 그 행을 보이게 한 뒤 새 상자. 활성 열에 아직 없으면 (새 폴더 직후) 목록이 바뀔 때 다시
    /// 본다.
    pub(crate) fn begin_rename_item(&self, inner: &Inner, item: ItemId) {
        let same = {
            let mut st = self.st.borrow_mut();
            match st.rename.as_mut() {
                Some(open) if open.item == item && !self.edit.get().is_invalid() => {
                    open.keep = true;
                    true
                }
                _ => false,
            }
        };
        if same {
            let edit = self.edit.get();
            // SAFETY: 우리 편집 상자로 포커스를 돌린다 (입력은 그대로).
            let _ = unsafe { SetFocus(Some(edit)) };
            self.show_forbidden_notice(inner, edit);
            return;
        }
        if self.show_item(inner, std::slice::from_ref(&item)) {
            self.st.borrow_mut().pending_rename = None;
            self.open_rename(inner, item);
        } else {
            self.st.borrow_mut().pending_rename = Some((item, Instant::now()));
        }
    }

    fn open_rename(&self, inner: &Inner, item: ItemId) {
        self.end_rename(false);
        let metrics = Metrics::of(self.hwnd);
        let found = {
            let state = inner.state.borrow();
            let shown = state.display.show_extensions;
            let st = self.st.borrow();
            state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|model| {
                    let column = model.active_column()?;
                    let entry = column.items.iter().find(|i| i.id == item)?;
                    let row = st.row_of_item(column, &item)?;
                    let span = *strip_of(model, metrics.dpi).columns.get(model.active)?;
                    let scroll = st.col_ui(column.id).map_or(0, |c| c.scroll);
                    let name = match (&entry.file_name, shown) {
                        (Some(file_name), true) => file_name.clone(),
                        _ => entry.name.clone(),
                    };
                    let extension_shown = shown && entry.file_name.is_some();
                    let selection = name_edit::initial_selection(
                        &name,
                        entry.kind == ItemKind::Folder,
                        extension_shown,
                    );
                    let area = metrics.text_rect(
                        span.left - st.scroll_x,
                        span.right - st.scroll_x,
                        row_top(row, scroll, metrics.row),
                    );
                    Some((column.id, name, selection, area))
                })
        };
        let Some((column, name, selection, area)) = found else {
            return;
        };
        let edit = match create_window(
            "Edit",
            &name,
            WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            WINDOW_EX_STYLE::default(),
            Some(self.hwnd),
            IDC_NAME_EDIT,
        ) {
            Ok(edit) => edit,
            Err(error) => {
                log_warn!("이름 입력란을 만들지 못했습니다: {error}");
                return;
            }
        };
        place(edit, area);
        inner.with_font(|font| {
            if let Some(font) = font {
                // SAFETY: 방금 만든 Edit, 살아 있는 글꼴 (Edit 보다 오래 보관).
                unsafe { SendMessageW(edit, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
            }
        });
        // SAFETY: 방금 만든 Edit, 시작 선택 범위 (UTF-16 위치).
        unsafe {
            SendMessageW(
                edit,
                EM_SETSEL,
                Some(WPARAM(selection.0)),
                Some(LPARAM(selection.1 as isize)),
            )
        };
        self.st.borrow_mut().rename = Some(RenameBox {
            item,
            original: name,
            keep: false,
            column,
        });
        self.edit.set(edit);
        // SAFETY: 방금 만든 Edit 로 포커스 (한글 IME 는 Edit 가 그대로 처리).
        let _ = unsafe { SetFocus(Some(edit)) };
        self.invalidate();
    }

    /// 이름 편집 끝 (Enter · 포커스 잃음 = 확정, Esc · 스크롤 · 열 닫힘 · 보기 전환 = 취소). 확정 = 입력 그대로
    /// `RenameCommitted`, 그 처리 안에서 같은 항목 `BeginRename` 이 오면 (금지 문자) 상자를 열어 둔다.
    pub(crate) fn end_rename(&self, commit: bool) {
        let edit = self.edit.get();
        if edit.is_invalid() {
            return;
        }
        if commit {
            let opened = {
                let mut st = self.st.borrow_mut();
                st.rename.as_mut().map(|open| {
                    open.keep = false;
                    (open.item.clone(), open.original.clone())
                })
            };
            if let (Some((item, original)), Some(inner)) = (opened, app::current()) {
                let origin = OpOrigin {
                    pane: self.pane,
                    surface: Surface::Column,
                };
                let text = window_text(edit);
                app::dispatch(
                    &inner,
                    Command::RenameCommitted {
                        origin,
                        item,
                        original,
                        text,
                    },
                );
            }
            let keep = self.st.borrow().rename.as_ref().is_some_and(|r| r.keep);
            if keep && self.edit.get() == edit {
                return;
            }
        }
        if self.edit.get() != edit {
            return;
        }
        self.edit.set(HWND::default());
        self.st.borrow_mut().rename = None;
        // SAFETY: 이 스레드 포커스 조회 후 우리가 만든 Edit 를 없애고 포커스를 칼럼뷰로 돌린다.
        unsafe {
            let had_focus = GetFocus() == edit;
            let _ = DestroyWindow(edit);
            if had_focus {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        self.invalidate();
    }

    /// 입력 단계에서 막은 금지 문자 (`WM_CHAR`, `app/shell_ui.rs`): 안내 풍선만.
    pub(crate) fn reject_char(&self, ch: char) {
        let edit = self.edit.get();
        if !edit.is_invalid() {
            show_balloon(edit, &NoticeKind::NameForbidden { ch }.text());
        }
    }

    fn show_forbidden_notice(&self, inner: &Inner, edit: HWND) {
        let notice = inner
            .state
            .borrow()
            .notices
            .iter()
            .find(|(_, kind)| matches!(kind, NoticeKind::NameForbidden { .. }))
            .map(|(id, kind)| (*id, kind.text()));
        if let Some((id, message)) = notice {
            show_balloon(edit, &message);
            app::dispatch(inner, Command::NoticeDismissed(id));
        }
    }

    fn rename_changed(&self) {
        let edit = self.edit.get();
        if edit.is_invalid() {
            return;
        }
        let value = window_text(edit);
        let (kept, Some(first)) = name_edit::strip_forbidden(&value) else {
            return;
        };
        let mut start = 0u32;
        let mut end = 0u32;
        // SAFETY: 우리 Edit 의 선택 범위 (지역 변수 2개에 받음).
        unsafe {
            SendMessageW(
                edit,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            )
        };
        let removed = value.encode_utf16().count() - kept.encode_utf16().count();
        let caret = (end as usize)
            .saturating_sub(removed)
            .min(kept.encode_utf16().count());
        super::set_text(edit, &kept);
        // SAFETY: 우리 Edit, 캐럿 위치 (UTF-16).
        unsafe {
            SendMessageW(
                edit,
                EM_SETSEL,
                Some(WPARAM(caret)),
                Some(LPARAM(caret as isize)),
            )
        };
        show_balloon(edit, &NoticeKind::NameForbidden { ch: first }.text());
    }

    // ---------- 메뉴 (BR-C-45) ----------

    /// 컨텍스트 메뉴 (클래식 전체 메뉴, NFR-03 예외). `lparam` = 화면 좌표, 키보드면 (-1, -1) = 활성 열 포커스 행.
    /// 마우스: 선택 안 된 행 = 그 행만 선택 후 항목 메뉴, 빈 공간 = 그 열 선택 해제 + 활성 후 그 열 폴더 배경 메뉴.
    fn context_menu(&self, inner: &Inner, lparam: LPARAM) {
        let x = i32::from((lparam.0 & 0xFFFF) as u16 as i16);
        let y = i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16);
        let metrics = Metrics::of(self.hwnd);
        let (point, hit) = if x == -1 && y == -1 {
            let mut point = self.focus_point(inner, metrics);
            // SAFETY: 우리 칼럼뷰 창 좌표 → 화면 좌표, 지역 점.
            let _ = unsafe { ClientToScreen(self.hwnd, &mut point) };
            (point, None)
        } else {
            let point = POINT { x, y };
            let mut client = point;
            // SAFETY: 화면 좌표 → 우리 칼럼뷰 창 좌표, 지역 점.
            let _ = unsafe { ScreenToClient(self.hwnd, &mut client) };
            (point, Some(input::hit_row(self, inner, client.x, client.y)))
        };
        let mut column_index = None;
        let mut blank = false;
        match hit {
            Some(input::RowHit::Row {
                column,
                item,
                selected,
                ..
            }) => {
                column_index = Some(column);
                if !selected {
                    app::dispatch(
                        inner,
                        Command::ColumnSelect {
                            pane: self.pane,
                            column,
                            item,
                            mode: SelectMode::Replace,
                        },
                    );
                }
            }
            Some(input::RowHit::Blank { column }) => {
                column_index = Some(column);
                blank = true;
                app::dispatch(
                    inner,
                    Command::ColumnClear {
                        pane: self.pane,
                        column,
                    },
                );
            }
            _ => {}
        }
        let target = {
            let state = inner.state.borrow();
            let Some(model) = state.pane(self.pane).and_then(|p| p.column.as_ref()) else {
                return;
            };
            let column = column_index
                .and_then(|k| model.columns.get(k))
                .or_else(|| model.active_column());
            match column {
                Some(c) if !blank && !c.selection.items.is_empty() => {
                    Some(MenuTarget::Items(c.selection.items.clone()))
                }
                Some(c) => match &c.folder {
                    Location::Item { id, .. } => Some(MenuTarget::Folder(id.clone())),
                    Location::ThisPc => None,
                },
                None => None,
            }
        };
        let target = match target {
            Some(target) => target,
            None => match Pidl::known_folder(&FOLDERID_ComputerFolder) {
                Ok(pidl) => MenuTarget::Folder(pidl.to_item_id()),
                Err(error) => {
                    log_warn!("배경 메뉴 위치를 찾지 못했습니다: {error}");
                    return;
                }
            },
        };
        show_menu(self.hwnd, inner, self.pane, &target, point);
    }

    /// 키보드 메뉴 위치 (활성 열 포커스 행, 창 좌표).
    fn focus_point(&self, inner: &Inner, metrics: Metrics) -> POINT {
        let state = inner.state.borrow();
        let st = self.st.borrow();
        state
            .pane(self.pane)
            .and_then(|p| p.column.as_ref())
            .and_then(|model| {
                let span = *strip_of(model, metrics.dpi).columns.get(model.active)?;
                let column = model.active_column()?;
                let scroll = st.col_ui(column.id).map_or(0, |c| c.scroll);
                let top = column
                    .selection
                    .focus
                    .as_ref()
                    .and_then(|f| st.row_of_item(column, f))
                    .map_or(0, |row| row_top(row, scroll, metrics.row));
                Some(POINT {
                    x: span.left - st.scroll_x + metrics.pad + metrics.icon,
                    y: top + metrics.row / 2,
                })
            })
            .unwrap_or(POINT { x: 0, y: 0 })
    }

    // ---------- 끌기 · 놓기 (BR-C-47) ----------

    /// 열 `column` 선택 항목으로 셸 드래그 (모달). 끝날 때까지 원본 (열 폴더 · 항목) 을 기억해 놓기 대상에서 뺀다.
    pub(super) fn begin_drag(&self, inner: &Inner, column: usize) {
        let source = {
            let state = inner.state.borrow();
            state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|m| m.columns.get(column))
                .and_then(|c| {
                    let folder = c.folder.item_id()?.clone();
                    Some((folder, c.selection.items.clone()))
                })
        };
        let Some((folder, items)) = source.filter(|(_, items)| !items.is_empty()) else {
            return;
        };
        self.st.borrow_mut().drop.source = Some((folder, items.clone()));
        let result = dragdrop::begin_drag(self.hwnd, &items);
        self.st.borrow_mut().drop.source = None;
        match result {
            Ok(effect) => log_info!("칼럼뷰 드래그 끝: 효과 {effect:?} (BR-C-47)"),
            Err(error) => log_debug!("칼럼뷰 드래그 실패: {error}"),
        }
    }

    /// 놓기 판별 (화면 좌표, UI 스레드 OLE 콜백 안): 폴더 행 = 그 폴더 (1초 머물면 열기), 그 밖 열 안 = 그 열
    /// 폴더. 원본 항목 · 원본 열 · 제외 위치 = 대상 아님. 강조 갱신.
    fn drop_decision(&self, inner: &Inner, point: POINT) -> DropDecision {
        let mut client = point;
        // SAFETY: 화면 좌표 → 우리 칼럼뷰 창 좌표, 지역 점.
        let _ = unsafe { ScreenToClient(self.hwnd, &mut client) };
        let (column, row_item) = match input::hit_row(self, inner, client.x, client.y) {
            input::RowHit::Row {
                column, item, kind, ..
            } => (column, (kind == ItemKind::Folder).then_some(item)),
            input::RowHit::Blank { column } => (column, None),
            input::RowHit::Outside => {
                self.set_drop_highlight(None);
                return DropDecision::Nothing;
            }
        };
        let column_folder = {
            let state = inner.state.borrow();
            state
                .pane(self.pane)
                .and_then(|p| p.column.as_ref())
                .and_then(|m| m.columns.get(column))
                .and_then(|c| c.folder.item_id().cloned())
        };
        let folder = drop_folder(
            row_item.as_ref(),
            column_folder,
            self.st.borrow().drop.source.as_ref(),
        );
        let Some(folder) = folder else {
            self.set_drop_highlight(None);
            return DropDecision::Nothing;
        };
        // 폴더 행 위 1초 머묾 = 그 폴더 열기 (명령은 우편함으로, OLE 콜백 안에서 reduce 를 돌리지 않음).
        let open = {
            let mut st = self.st.borrow_mut();
            match (&row_item, st.drop.hover.as_mut()) {
                (Some(item), Some((hovered, since, opened))) if hovered == item => {
                    if !*opened && since.elapsed() >= DROP_HOVER_OPEN {
                        *opened = true;
                        Some(item.clone())
                    } else {
                        None
                    }
                }
                (Some(item), _) => {
                    st.drop.hover = Some((item.clone(), Instant::now(), false));
                    None
                }
                (None, _) => {
                    st.drop.hover = None;
                    None
                }
            }
        };
        if let Some(item) = open {
            inner.sender.send(UiEvent::Command(Command::ColumnSelect {
                pane: self.pane,
                column,
                item,
                mode: SelectMode::Replace,
            }));
        }
        let cached = self.st.borrow().drop.allowed.get(&folder).copied();
        let allowed = cached.unwrap_or_else(|| {
            let drives = inner.state.borrow().drives;
            let allowed = Pidl::from_item_id(&folder)
                .and_then(|pidl| pidl.parsing_name())
                .is_ok_and(|name| drop_allowed(&name, &drives));
            self.st
                .borrow_mut()
                .drop
                .allowed
                .insert(folder.clone(), allowed);
            allowed
        });
        if !allowed {
            self.set_drop_highlight(None);
            return DropDecision::Blocked;
        }
        self.set_drop_highlight(Some((column, row_item)));
        DropDecision::Folder {
            site: DropSite::ColumnFolder(folder.clone()),
            folder,
        }
    }

    fn set_drop_highlight(&self, highlight: Option<(usize, Option<ItemId>)>) {
        let changed = {
            let mut st = self.st.borrow_mut();
            let changed = st.drop.highlight != highlight;
            st.drop.highlight = highlight;
            changed
        };
        if changed {
            self.invalidate();
        }
    }

    fn drop_finished(&self) {
        {
            let mut st = self.st.borrow_mut();
            st.drop.hover = None;
            st.drop.allowed.clear();
        }
        self.set_drop_highlight(None);
    }

    // ---------- 정리 ----------

    /// 창 정리 (이름 편집 · 드롭 대상 등록 · 그리기 대상).
    pub(crate) fn destroy(&self) {
        self.end_rename(false);
        self.drop_target.borrow_mut().take();
        self.st.borrow_mut().render = None;
        // SAFETY: 우리 칼럼뷰 창 (이미 없어졌으면 실패를 무시).
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// 놓을 폴더: 폴더 행 = 그 폴더, 그 밖 = 열 폴더. 끄는 항목 자신과 원본 열은 대상이 아니다. 마우스가 움직일 때마다
/// 부르므로 원본 목록 (수만 개일 수 있음) 은 빌려서만 본다.
fn drop_folder(
    row_item: Option<&ItemId>,
    column_folder: Option<ItemId>,
    source: Option<&(ItemId, Vec<ItemId>)>,
) -> Option<ItemId> {
    match (row_item, source) {
        (Some(item), Some((_, items))) if items.contains(item) => None,
        (Some(item), _) => Some(item.clone()),
        (None, Some((from, _))) if Some(from) == column_folder.as_ref() => None,
        (None, _) => column_folder,
    }
}

/// 모델 → 화면 상태 (열 짝 · 필터 · 세로 · 가로 위치).
fn apply_model(
    st: &mut ViewSt,
    model: &ColumnModel,
    filter: &str,
    previous: Option<&ViewKey>,
    metrics: Metrics,
) {
    // 활성 열 필터 (BR-C-53): 같은 열 · 세대 · 항목 수 · 필터면 다시 계산하지 않음.
    st.filtered = match model.active_column() {
        Some(column) if !filter.trim().is_empty() => {
            let reuse = st.filtered.as_ref().is_some_and(|(id, g, len, f, _)| {
                *id == column.id
                    && *g == column.generation
                    && *len == column.items.len()
                    && f == filter
            });
            if reuse {
                st.filtered.take()
            } else {
                Some((
                    column.id,
                    column.generation,
                    column.items.len(),
                    filter.to_owned(),
                    winder_core::filter::filter_items(&column.items, filter),
                ))
            }
        }
        _ => None,
    };
    let mut old = std::mem::take(&mut st.cols);
    st.cols = model
        .columns
        .iter()
        .map(|column| match old.iter().position(|c| c.id == column.id) {
            Some(i) => old.swap_remove(i),
            None => ColUi::new(column.id),
        })
        .collect();
    st.painted.retain(|id| model.find(*id).is_some());
    st.ended.retain(|id| model.find(*id).is_some());
    // 세로 위치: 포커스가 바뀌면 보이게, 같은 포커스가 다시 열거로 옮겨지면 화면 위치 유지 (BR-C-48).
    for column in &model.columns {
        let count = st.row_count(column);
        let focus = column.selection.focus.clone();
        let focus_row = focus.as_ref().and_then(|id| st.row_of_item(column, id));
        let Some(ui) = st.col_ui_mut(column.id) else {
            continue;
        };
        match (&focus, focus_row, &ui.focus) {
            (Some(id), Some(row), Some((was, was_row))) if was == id && row != *was_row => {
                let delta = (row as i64 - *was_row as i64) * i64::from(metrics.row);
                ui.scroll = i32::try_from(i64::from(ui.scroll) + delta).unwrap_or(0);
            }
            (Some(id), Some(_), Some((was, _))) if was == id => {}
            (Some(_), Some(row), _) => {
                ui.scroll = rows::scroll_to_show(ui.scroll, row, metrics.row, metrics.height);
            }
            _ => {}
        }
        ui.scroll = rows::clamp_scroll(ui.scroll, count, metrics.row, metrics.height);
        ui.focus = focus.zip(focus_row);
    }
    // 가로 자동 스크롤 (BR-C-26): 활성 열이 바뀌면 활성 열, 열 · 미리보기 열이 새로 생기면 가장 오른쪽 끝.
    let strip = strip_of(model, metrics.dpi);
    let total = strip.total();
    let active_id = model.active_column().map(|c| c.id);
    let active_changed = previous.is_none_or(|p| {
        p.active != model.active || p.columns.get(p.active).map(|c| c.id) != active_id
    });
    let grew = previous.is_some_and(|p| {
        p.columns.len() < model.columns.len()
            || p.columns.last().map(|c| c.id) != model.columns.last().map(|c| c.id)
            || (p.preview.is_none() && strip.preview.is_some())
    });
    let mut scroll = st.scroll_x;
    if active_changed && let Some(span) = strip.columns.get(model.active) {
        scroll = column_layout::scroll_to_show(scroll, metrics.width, total, *span);
    }
    if grew && let Some(span) = strip.rightmost() {
        scroll = column_layout::scroll_to_show(scroll, metrics.width, total, span);
    }
    st.scroll_x = column_layout::clamp_scroll(scroll, total, metrics.width);
}

/// 미리보기 열 큰 미리보기 칸 (창 좌표, 처리기 자리 · 썸네일 · 큰 아이콘).
pub(super) fn preview_box(span: Span, scroll_x: i32, metrics: Metrics) -> Rect {
    let left = span.left - scroll_x + metrics.pad;
    let right = span.right - scroll_x - metrics.pad;
    let side = (right - left).min(metrics.height / 2).max(0);
    let top = metrics.pad;
    let x = left + ((right - left) - side) / 2;
    Rect::new(x, top, x + side, top + side)
}

fn view_key(
    model: &ColumnModel,
    filter: &str,
    palette: Palette,
    preview: &PreviewState,
    look: String,
) -> ViewKey {
    ViewKey {
        columns: model
            .columns
            .iter()
            .map(|c| ColKey {
                id: c.id,
                generation: c.generation,
                len: c.items.len(),
                load: c.load.clone(),
                selected: c.selection.items.len(),
                first: c.selection.items.first().cloned(),
                focus: c.selection.focus.clone(),
                width: c.width,
                ends: (
                    c.items.first().map(|i| i.id.clone()),
                    c.items.last().map(|i| i.id.clone()),
                ),
            })
            .collect(),
        active: model.active,
        preview: (preview_target(model) != PreviewTarget::None).then_some(model.preview_width),
        filter: filter.to_owned(),
        palette,
        preview_phase: std::mem::discriminant(&preview.phase),
        preview_info: preview.info.as_ref().map(|i| i.item.clone()),
        look,
    }
}

/// 메뉴 대상.
pub(super) enum MenuTarget {
    /// 항목 메뉴 (칼럼뷰 = 열 선택 전체).
    Items(Vec<ItemId>),
    /// 빈 공간 (폴더 배경) 메뉴.
    Folder(ItemId),
}

/// 셸 메뉴 표시 · 결과 처리 (BR-O-25 · 26 · 27, BR-C-45): 오류 경계 · 측정 주입 지점 안.
fn show_menu(owner: HWND, inner: &Inner, pane: PaneId, target: &MenuTarget, point: POINT) {
    inner.mark_menu();
    let outcome = catch_panic("Winder 화면 메뉴", || {
        ops_measure::fault(OpsFault::SurfaceMenu);
        match target {
            MenuTarget::Items(ids) => menu::show_for_items(owner, ids, point),
            MenuTarget::Folder(id) => menu::show_for_background(owner, id, point),
        }
    })
    .and_then(|outcome| outcome);
    match outcome {
        Ok(MenuOutcome::App(verb)) => {
            let origin = OpOrigin {
                pane,
                surface: Surface::Column,
            };
            app::dispatch(inner, Command::MenuAppVerb(origin, verb));
        }
        Ok(other) => log_debug!("칼럼뷰 메뉴: {other:?}"),
        Err(error) => app::dispatch(inner, Command::MenuFailed(error.to_string())),
    }
}

/// 칼럼뷰 놓기 판별기 (LC-28 확장, BR-C-47). 등록한 창의 UI 스레드에서만 불린다 (주 창 상태 = 스레드 지역).
struct ColumnDrop {
    pane: PaneId,
}

impl ColumnDrop {
    fn view(&self) -> Option<(Rc<Inner>, Rc<ColumnView>)> {
        let inner = app::current()?;
        let view = column_ui::view(&inner, self.pane)?;
        Some((inner, view))
    }
}

impl DropResolver for ColumnDrop {
    fn resolve(&self, point: POINT) -> DropDecision {
        match self.view() {
            Some((inner, view)) => view.drop_decision(&inner, point),
            None => DropDecision::Nothing,
        }
    }

    fn finished(&self, dropped: Option<DropEffect>) {
        if let Some((_, view)) = self.view() {
            view.drop_finished();
        }
        if let Some(effect) = dropped {
            log_info!("칼럼뷰 드롭 끝: 효과 {effect:?} (Windows 결정, BR-C-47)");
        }
    }

    /// 놓기 → Winder 복사 · 이동 (U3 D-2 경로, 출처 = `Surface::Column`). 우편함에 넣고 바로 돌아간다.
    fn submit_drop(&self, folder: &ItemId, items: Vec<ItemId>, effect: DropEffect) -> bool {
        let Some(inner) = app::current() else {
            return false;
        };
        let origin = OpOrigin {
            pane: self.pane,
            surface: Surface::Column,
        };
        let count = items.len();
        let Some(request) = drop_request(origin, folder, items, effect) else {
            return false;
        };
        log_info!(
            "칼럼뷰 드롭 → Winder {} 조작 (pane {}, 항목 {count}, D-2)",
            request.kind.name(),
            self.pane.0
        );
        inner
            .sender
            .send(UiEvent::Command(Command::FileOpRequested(request)));
        true
    }
}

/// 편집 상자 안내 풍선 (`EM_SHOWBALLOONTIP`, Common Controls v6, 제목 없음 · 오류 아이콘). 다음 입력 · 포커스
/// 이동 때 Windows 가 닫는다.
pub(super) fn show_balloon(edit: HWND, message: &str) {
    let wide: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let empty = [0u16];
    let tip = EDITBALLOONTIP {
        cbStruct: size_of::<EDITBALLOONTIP>() as u32,
        pszTitle: PCWSTR(empty.as_ptr()),
        pszText: PCWSTR(wide.as_ptr()),
        ttiIcon: TTI_ERROR,
    };
    // SAFETY: 우리 Edit 에 크기를 채운 지역 구조체 (문자열은 이 호출 동안 유효).
    unsafe {
        SendMessageW(
            edit,
            EM_SHOWBALLOONTIP,
            None,
            Some(LPARAM(&tip as *const EDITBALLOONTIP as isize)),
        )
    };
}

/// 창 글자 (Edit 입력값).
pub(super) fn window_text(hwnd: HWND) -> String {
    // SAFETY: 우리 Edit 창, 길이만큼의 지역 버퍼 (끝 NUL 포함).
    unsafe {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(len)])
    }
}

/// U4 칼럼뷰 창 (`Winder.ColumnView`) 창 프로시저: 창 프로시저 경계 ([`guarded`]) 안에서 메뉴 메시지 (셸 하위
/// 메뉴) → 칼럼뷰 처리 (입력 [`input`] → 그리기 [`paint`] · 그 밖).
pub(crate) extern "system" fn column_view_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("칼럼뷰", hwnd, msg, wparam, lparam, || {
        if let Some(result) = menu::handle_menu_message(msg, wparam, lparam) {
            return result;
        }
        match column_ui::view_for(hwnd) {
            Some((inner, view)) => view.handle(&inner, msg, wparam, lparam),
            None => default_proc(hwnd, msg, wparam, lparam),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BR-C-47 · 이슈 #11: 목록을 빌려서만 판정해도 자기 자신 · 원본 열은 대상이 아니고 나머지는 그대로다.
    #[test]
    fn a_drag_skips_its_own_items_and_column() {
        let id = |n: u8| ItemId::new(vec![n]);
        let (home, elsewhere) = (id(1), id(2));
        let source = (home.clone(), vec![id(10), id(11)]);
        let row = |item: u8, source| drop_folder(Some(&id(item)), Some(home.clone()), source);
        assert_eq!(row(11, Some(&source)), None, "끄는 항목 자신");
        assert_eq!(row(12, Some(&source)), Some(id(12)));
        assert_eq!(row(11, None), Some(id(11)), "다른 창에서 시작한 끌기");
        let blank = |folder: &ItemId, source| drop_folder(None, Some(folder.clone()), source);
        assert_eq!(blank(&home, Some(&source)), None, "원본 열의 빈 곳");
        assert_eq!(blank(&elsewhere, Some(&source)), Some(elsewhere.clone()));
        assert_eq!(blank(&home, None), Some(home.clone()));
        assert_eq!(drop_folder(None, None, Some(&source)), None, "내 PC 열");
    }

    /// 판정 시간 기록용 (판정 없음): `cargo test --release -p winder-ui --lib drop_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "시간 측정"]
    fn drop_timing() {
        let id = |n: u32| {
            let mut bytes = vec![7u8; 300];
            bytes[290..294].copy_from_slice(&n.to_le_bytes());
            ItemId::new(bytes)
        };
        let source = Some((id(u32::MAX), (0..10_000).map(id).collect::<Vec<_>>()));
        let target = id(20_000);
        let run = |name: &str, f: &dyn Fn() -> Option<ItemId>| {
            let mut times: Vec<_> = (0..130)
                .map(|_| {
                    let started = Instant::now();
                    std::hint::black_box(f());
                    started.elapsed()
                })
                .skip(10)
                .collect();
            times.sort();
            println!("{name}: 중앙값 {:?}, p95 {:?}", times[60], times[113]);
        };
        run("이전 (목록 복사)", &|| {
            let copy = source.clone();
            drop_folder(Some(&target), None, copy.as_ref())
        });
        run("지금 (빌림)", &|| {
            drop_folder(Some(&target), None, source.as_ref())
        });
    }
}
