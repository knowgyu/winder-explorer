//! 기본 보기 호스트 (C-23 ExplorerBrowserHost, BR-F-82 · 83, TV-03 · TV-07, AC-31-2, U2 BR-N-19 ~ 22 · 27 ~ 30 ·
//! 37 · 47 · 50).
//!
//! - `IExplorerBrowser` 를 주 창의 자식으로 만들고, 이벤트 수신 ([`BrowserEvents`]) 을 첫 이동 전에 연결한다
//!   (첫 `BrowseToIDList` 는 호출 안에서 끝남, 스파이크 실측). 해제는 이벤트 수신 해제 → `Destroy` → 참조 해제
//!   ([`ExplorerHost::release_timed`], LC-17)
//! - 이동 ([`ExplorerHost::navigate`]) 은 검사한 PIDL (`ItemId`) 로만 한다 (BR-F-82: 경로 문자열 해석은 작업
//!   스레드). 이동은 비동기라 (S6 실측 UI 정지 0 ms) 이동 시작 · 완료 · 실패 이벤트를 우편함으로 보내
//!   `NavigationPending` · `LocationChanged` · `NavigationFailed` 로 바꾼다 (BR-F-83). 이벤트에는 보기 번호
//!   ([`BrowserSerial`]) 를 붙인다: 응답 없는 경로로 가는 이동 중에는 보기가 새 이동을 거절해 (`ERROR_BUSY`)
//!   화면 계층이 새 보기로 바꾸므로, 교체된 보기의 늦은 이벤트를 지금 보기의 것과 구분해야 한다 (TV-07)
//! - 보기 상태 (U2 BR-N-19 ~ 22): 보기 상태 저장 끔 (`EBO_NOPERSISTVIEWSTATE`, Windows 폴더별 보기 기억을 읽지도
//!   쓰지도 않음). 폴더 보기가 만들어질 때 (`OnViewCreated`, 첫 그리기 전) pane 값을 적용하고 그 폴더에 없는
//!   정렬 · 그룹 열은 대체 (`ViewState::for_folder`). 사용자 조작 (보기 모드 · 정렬 · 아이콘 크기 변경 이벤트,
//!   빈 공간 · 항목 메뉴 닫힘) 뒤 되읽어 적용값과 달라진 항목만 pane 값에 반영 ([`ExplorerHost::read_back`])
//! - 이름 필터 (BR-N-27 ~ 29): 셸 폴더 필터 (`IFolderFilter::ShouldShow`, [`NameFilter`]) 가 core
//!   `name_matches` (LC-16 통과 집합이 있으면 집합 조회) 로 판정. 기본 보기는 호스트 `GetViewFlags` 가 0 일 때만
//!   항목마다 묻는다 (호스트 `IncludeObject` 는 불리지 않음, 실측). 필터는 적용한 폴더에서만 (다른 폴더로 가면 새
//!   폴더 열거는 거르지 않음), 바꾸면 보기 새로 고침
//! - zip (BR-N-37): 보기 호스트 콜백 (`ICommDlgBrowser::OnDefaultCommand`, [`BrowserSite`]) 이 단일 선택 `.zip`
//!   (셸이 폴더로 열 수 있음) 이면 기본 동작 대신 그 안으로 이동을 알린다
//! - 폴더 보기 이벤트 (`DShellFolderViewEvents`, [`ViewEvents`]): 열거 끝 (`EnumDone`, 측정 · 항목 선택 재시도),
//!   보기 상태 변경 (되읽기 계기). 폴더 보기가 바뀔 때마다 다시 연결
//! - 가속키 (F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z): 메시지 루프가 보기에 먼저 넘긴다
//!   (`IInputObject::TranslateAcceleratorIO`, S3 실측). 래퍼가 `S_FALSE` 를 성공으로 접으므로 원시 vtable 로
//!   부른다
//! - 콜백은 모두 `guard_callback` 경계 안 (패닉 → `E_FAIL`, 프로세스 유지, BR-F-11 · NFR-08)
//! - U3 파일 조작 (계획 Step O13, BR-O-14 · 36 · 41 · 42): 선택 공급 ([`ExplorerHost::selected_items`], 화면
//!   순서 절대 식별자), 선택 바뀜 · 내용 바뀜 이벤트 → 우편함 `UiEvent::Ops` (버튼 활성 다시 계산 · 대기 선택
//!   재시도), 조작 뒤 항목 선택 ([`ExplorerHost::select_items`]) · 이름 편집 시작 ([`ExplorerHost::begin_rename`],
//!   `SVSI_EDIT`). 조작 결과는 셸 변경 알림보다 먼저 올 수 있어 (새 항목이 보기에 아직 없음) 선택 · 편집은
//!   항목이 보일 때까지 [`PENDING_OPS_LIMIT`] 동안 다시 한다 (내용 바뀜 · 열거 끝 · 화면 반영 · 1초 상태 갱신 때).
//!   기본 보기 밖 Ctrl+Z · Y 는 보기에 넘기지 않고 셸 명령으로 실행한다 (`undo_view` 머리말, O18 실측)
//! - U4 (계획 Step C16, BR-C-17 · 39): 선택 나눠 읽기 ([`SelectionReader`]) = 선택 바뀜 → `DefaultViewSelection`
//!   (큰 선택도 UI 스레드 메시지 1개당 기한 안, `app/preview_ui.rs`)

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winder_core::error::AppResult;
use winder_core::filter::{FilterSet, name_matches};
use winder_core::search::{ResultList, SearchSpec};
use winder_core::state::ResultsChange;
use winder_core::strings::{StrKey, text};
use winder_core::task::{Item, ItemId, ItemKind, Location, PaneId};
use winder_core::view::{GroupSpec, SortKey, SortSpec, ViewMode, ViewState};
use winder_shell::boundary::{ShellResultExt, guard, guard_callback};
use winder_shell::log_debug;
use winder_shell::pidl::Pidl;
#[cfg(debug_assertions)]
use winder_shell::probe::PanicSite;
use winder_shell::task::CancelToken;
use windows::Win32::Foundation::{
    E_NOINTERFACE, E_NOTIMPL, E_POINTER, HWND, LPARAM, PROPERTYKEY, S_FALSE, S_OK, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO,
    IConnectionPoint, IConnectionPointContainer, IDispatch, IDispatch_Impl, IServiceProvider,
    IServiceProvider_Impl, ITypeInfo,
};
use windows::Win32::System::Ole::IObjectWithSite;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::PropertiesSystem::{
    PSGetNameFromPropertyKey, PSGetPropertyKeyFromName,
};
use windows::Win32::UI::Shell::{
    _SVGIO, CDB2N_CONTEXTMENU_DONE, CM_ENUM_ALL, DISPID_CONTENTSCHANGED, DISPID_FILELISTENUMDONE,
    DISPID_ICONSIZECHANGED, DISPID_SELECTIONCHANGED, DISPID_SORTDONE, DISPID_VIEWMODECHANGED,
    DShellFolderViewEvents, DShellFolderViewEvents_Impl, EBO_NOBORDER, EBO_NOPERSISTVIEWSTATE,
    ExplorerBrowser, FOLDERID_ComputerFolder, FOLDERSETTINGS, FOLDERVIEWMODE, FVM_CONTENT,
    FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_SMALLICON, FVM_THUMBNAIL, FVM_THUMBSTRIP, FVM_TILE,
    FVST_EMPTYTEXT, IColumnManager, ICommDlgBrowser, ICommDlgBrowser_Impl, ICommDlgBrowser2,
    ICommDlgBrowser2_Impl, IExplorerBrowser, IExplorerBrowserEvents, IExplorerBrowserEvents_Impl,
    IFolderFilter, IFolderFilter_Impl, IFolderFilterSite, IFolderView, IFolderView2, IInputObject,
    ILFindLastID, ILGetSize, ILIsEqual, IResultsFolder, IShellFolder, IShellFolderView,
    IShellItemArray, IShellView, SBSP_ABSOLUTE, SHGDN_FORPARSING, SHGDN_INFOLDER, SHGDN_NORMAL,
    SHGDNF, SHGetIDListFromObject, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SVGIO_ALLVIEW,
    SVGIO_BACKGROUND, SVGIO_FLAG_VIEWORDER, SVGIO_SELECTION, SVSI_DESELECTOTHERS, SVSI_EDIT,
    SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT, SVUIA_ACTIVATE_FOCUS, StrRetToStrW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GA_PARENT, GWL_STYLE, GetAncestor, GetClassNameW, GetParent, GetScrollInfo,
    GetWindowLongW, IsChild, MSG, SB_CTL, SB_THUMBPOSITION, SBS_VERT, SCROLLINFO, SIF_PAGE,
    SIF_POS, SIF_RANGE, SW_HIDE, SW_SHOWNA, SendMessageW, ShowWindow, WM_HSCROLL, WM_VSCROLL,
};
use windows::core::{
    BOOL, ComObject, Error, GUID, HSTRING, IUnknownImpl, Interface, PWSTR, Ref, implement,
};

use super::app::folder_measure;
use super::app::ops::OpsEvent;
use super::watcher::{ItemChange, ResultsWatch};
use super::{BrowserEvent, Sender, UiEvent, rect_to_win};
use crate::geometry::Rect;
use crate::nav::{BrowserSerial, merge_read_back};

/// 위치 → PIDL (내 PC = 알려진 폴더, 그 밖 = 모양을 검사한 `ItemId` 복사, BR-F-82).
pub(crate) fn location_pidl(location: &Location) -> AppResult<Pidl> {
    match location {
        Location::ThisPc => Pidl::known_folder(&FOLDERID_ComputerFolder),
        Location::Item { id, .. } => Pidl::from_item_id(id),
    }
}

/// 콜백이 받은 PIDL 을 복사 (null = `None`).
fn copy_pidl(pidl: *const ITEMIDLIST) -> Option<ItemId> {
    if pidl.is_null() {
        return None;
    }
    // SAFETY: 셸이 콜백 동안 유효한 PIDL 을 넘긴다 (null 은 위에서 걸렀음).
    let len = unsafe { ILGetSize(Some(pidl)) } as usize;
    if len < 2 {
        return None;
    }
    // SAFETY: ILGetSize 가 알려 준 길이 (끝 표시 포함) 만큼이 이 PIDL 블록이다.
    let bytes = unsafe { std::slice::from_raw_parts(pidl.cast::<u8>(), len) };
    Some(ItemId::new(bytes.to_vec()))
}

/// 선택 읽개가 처음에 잡아 두는 목록 칸 수 상한 (큰 선택은 읽으면서 늘림).
const SELECTION_RESERVE: u32 = 1024;
/// 읽개가 기한을 확인하는 항목 간격 (`Instant::now` 호출 줄이기).
const SELECTION_CHECK_EVERY: u32 = 32;

/// 기본 보기 선택 항목 나눠 읽기 (U4 계획 Step C16, [`ExplorerHost::read_selection`]). 선택 항목 배열을 보관하고
/// [`SelectionReader::step`] 마다 기한까지 절대 PIDL 을 복사한다. 그사이 선택이 바뀌면 부르는 쪽이 새 읽개로
/// 바꾼다 (배열은 만든 순간의 선택). UI 스레드 전용 (STA 배열).
#[derive(Debug, Default)]
pub(crate) struct SelectionReader {
    array: Option<IShellItemArray>,
    count: u32,
    next: u32,
    items: Vec<ItemId>,
}

impl SelectionReader {
    /// 선택 항목 수 (읽기 전에 알 수 있음).
    pub(crate) fn len(&self) -> u32 {
        self.count
    }

    /// `deadline` 까지 (`None` = 끝까지) 읽는다. 한 번 부르면 최소 1개는 읽는다. 반환 = 다 읽었는지.
    pub(crate) fn step(&mut self, deadline: Option<Instant>) -> bool {
        let Some(array) = &self.array else {
            self.next = self.count;
            return true;
        };
        let start = self.next;
        while self.next < self.count {
            if let Some(deadline) = deadline
                && self.next != start
                && (self.next - start).is_multiple_of(SELECTION_CHECK_EVERY)
                && Instant::now() >= deadline
            {
                return false;
            }
            let index = self.next;
            self.next += 1;
            // SAFETY: 보관한 선택 배열의 범위 안 번호, 셸이 할당한 PIDL 은 복사 뒤 바로 해제한다.
            unsafe {
                let Ok(item) = array.GetItemAt(index) else {
                    continue;
                };
                let Ok(pidl) = SHGetIDListFromObject(&item) else {
                    continue;
                };
                if let Some(id) = copy_pidl(pidl) {
                    self.items.push(id);
                }
                CoTaskMemFree(Some(pidl as *const c_void));
            }
        }
        self.array = None;
        true
    }

    /// 읽은 항목 (화면 순서, 읽지 못한 항목은 빠짐).
    pub(crate) fn into_items(self) -> Vec<ItemId> {
        self.items
    }
}

/// 폴더 보기에서 항목 1개 선택 · 편집 (`flags` = `SVSI_*`). 보기에 없는 항목이면 `false`.
fn select_in(view: &IShellView, id: &ItemId, flags: u32) -> bool {
    let Ok(pidl) = Pidl::from_item_id(id) else {
        return false;
    };
    // SAFETY: 살아 있는 폴더 보기, 소유한 절대 PIDL 의 마지막 구간 (상대 PIDL, 호출 동안 유효).
    unsafe { view.SelectItem(ILFindLastID(pidl.as_ptr()), flags) }.is_ok()
}

/// "처리 안 함" (`S_FALSE`) 응답.
fn not_handled() -> Error {
    Error::from_hresult(S_FALSE)
}

/// `CoTaskMemAlloc` 문자열을 읽고 해제한다.
///
/// # Safety
/// `text` 는 null 이거나 NUL 로 끝나는 `CoTaskMemAlloc` 문자열이어야 하고, 이 뒤로 쓰지 않는다.
unsafe fn take_co_text(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: 호출 측 약속대로 NUL 로 끝나는 유효한 UTF-16 문자열.
    let value = String::from_utf16_lossy(unsafe { text.as_wide() });
    // SAFETY: 호출 측 약속대로 CoTaskMemAlloc 블록.
    unsafe { CoTaskMemFree(Some(text.0 as *const c_void)) };
    value
}

// ---------- 보기 상태 ↔ 기본 보기 (BR-N-19 ~ 22) ----------

/// 검색 순위 (`PKEY_Search_Rank`, [`sort_by_arrival`]).
const PKEY_SEARCH_RANK: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x49691c90_7e17_101a_a91c_08002b2ecda9),
    pid: 3,
};

/// 그룹 없음 (`PKEY_Null`).
const PKEY_NULL: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::zeroed(),
    pid: 0,
};

/// 보기 모드 → 셸 보기 모드 · 아이콘 크기 (작은 아이콘 = `FVM_SMALLICON`, 그 밖 크기 = `FVM_ICON`).
fn mode_to_shell(mode: ViewMode) -> (FOLDERVIEWMODE, i32) {
    match mode {
        ViewMode::Icons { size_px } if size_px <= winder_core::view::ICON_SMALL => {
            (FVM_SMALLICON, i32::from(size_px))
        }
        ViewMode::Icons { size_px } => (FVM_ICON, i32::from(size_px)),
        ViewMode::List => (FVM_LIST, 16),
        ViewMode::Details => (FVM_DETAILS, 16),
        ViewMode::Tiles => (FVM_TILE, 48),
        ViewMode::Content => (FVM_CONTENT, 32),
        // 칼럼뷰 (U4) 는 기본 보기 모드가 아니다. 칼럼뷰 동안 기본 보기가 보일 때 (검색 결과, BR-C-52) = 자세히.
        ViewMode::Column => (FVM_DETAILS, 16),
    }
}

/// 셸 보기 모드 · 아이콘 크기 → 보기 모드 (Ctrl+마우스 휠 크기 보존, BR-N-22).
fn mode_from_shell(mode: FOLDERVIEWMODE, size: i32) -> ViewMode {
    let size_px = u16::try_from(size.clamp(1, i32::from(u16::MAX))).unwrap_or(48);
    match mode {
        FVM_ICON | FVM_SMALLICON | FVM_THUMBNAIL | FVM_THUMBSTRIP => ViewMode::Icons { size_px },
        FVM_LIST => ViewMode::List,
        FVM_TILE => ViewMode::Tiles,
        FVM_CONTENT => ViewMode::Content,
        _ => ViewMode::Details,
    }
}

/// 정렬 · 그룹 기준 속성 이름 → 속성 키.
fn property_key(key: &SortKey) -> Option<PROPERTYKEY> {
    let mut found = PROPERTYKEY::default();
    // SAFETY: NUL 로 끝나는 속성 이름 (HSTRING), out 은 지역 변수.
    unsafe { PSGetPropertyKeyFromName(&HSTRING::from(key.as_str()), &mut found) }.ok()?;
    Some(found)
}

/// 속성 키 → 정식 이름 (`System.ItemNameDisplay` 등).
fn property_name(key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: 지역 속성 키, 돌려받은 CoTaskMemAlloc 문자열은 바로 읽고 해제한다.
    let raw = unsafe { PSGetNameFromPropertyKey(key) }.ok()?;
    // SAFETY: 위 함수가 돌려준 CoTaskMemAlloc 문자열.
    let name = unsafe { take_co_text(raw) };
    (!name.is_empty()).then_some(name)
}

/// 이 폴더 보기가 가진 모든 열 (보이지 않는 열 포함). 알 수 없으면 `None` (= 대체하지 않음).
fn folder_columns(view: &IFolderView2) -> Option<Vec<PROPERTYKEY>> {
    let manager: IColumnManager = view.cast().ok()?;
    // SAFETY: 살아 있는 보기의 열 관리자에 열 수를 묻는다.
    let count = unsafe { manager.GetColumnCount(CM_ENUM_ALL) }.ok()?;
    if count == 0 {
        return None;
    }
    let mut keys = vec![PROPERTYKEY::default(); count as usize];
    // SAFETY: 열 수만큼의 지역 배열.
    unsafe { manager.GetColumns(CM_ENUM_ALL, &mut keys) }.ok()?;
    Some(keys)
}

/// 폴더 보기의 첫 정렬 기준.
fn view_sort(view: &IFolderView2) -> Option<(PROPERTYKEY, bool)> {
    // SAFETY: 살아 있는 폴더 보기.
    let count = unsafe { view.GetSortColumnCount() }.ok()?;
    let mut columns = vec![SORTCOLUMN::default(); usize::try_from(count).ok()?];
    // SAFETY: 정렬 열 수만큼의 지역 배열.
    unsafe { view.GetSortColumns(&mut columns) }.ok()?;
    let first = columns.first()?;
    Some((first.propkey, first.direction == SORT_DESCENDING))
}

/// 찾은 순서 = 셸 결과 폴더의 처음 정렬 (검색 순위). 결과에 값이 없어 더한 순서대로 보이고, 열이 없어 정렬 표시도
/// 없다 (`PKEY_NULL` 은 셸이 거절, 실측).
fn sort_by_arrival(view: &IFolderView2) {
    let rank = SORTCOLUMN {
        propkey: PKEY_SEARCH_RANK,
        direction: SORT_DESCENDING,
    };
    // SAFETY: 살아 있는 폴더 보기, 정렬 기준 1개 (지역 배열).
    let _ = unsafe { view.SetSortColumns(&[rank]) };
}

fn sorted_by_arrival(view: &IFolderView2) -> bool {
    view_sort(view).is_some_and(|(key, _)| key == PKEY_SEARCH_RANK)
}

/// 정렬 기준 적용 (지금과 같은 기준이면 셸이 아무것도 하지 않음).
fn apply_sort(view: &IFolderView2, sort: &SortSpec) {
    if let Some(propkey) = property_key(&sort.key) {
        let direction = if sort.descending {
            SORT_DESCENDING
        } else {
            SORT_ASCENDING
        };
        let wanted = SORTCOLUMN { propkey, direction };
        // 내림차순이면 셸은 폴더를 맨 아래로 보낸다. 둘째 기준으로 폴더를 붙이면 칼럼 보기처럼 폴더가 먼저 오고,
        // 첫 기준 (머리글 화살표 · 되읽기) 은 그대로다. 받지 않는 폴더 (휴지통) 는 기준 1개로 (실측).
        let folders = property_key(&SortKey::new("System.IsFolder")).filter(|_| sort.descending);
        if let Some(propkey) = folders {
            let first = SORTCOLUMN {
                propkey,
                direction: SORT_DESCENDING,
            };
            // SAFETY: 살아 있는 폴더 보기, 정렬 기준 2개 (지역 배열).
            if unsafe { view.SetSortColumns(&[wanted, first]) }.is_ok() {
                return;
            }
        }
        // SAFETY: 살아 있는 폴더 보기, 정렬 기준 1개 (지역 배열).
        let _ = unsafe { view.SetSortColumns(&[wanted]) };
    }
}

/// pane 값을 지금 폴더 보기에 적용하고 (`sort` = 정렬도) 실제 적용값 (열이 없어 대체한 값 포함, BR-N-20) 을 돌려준다.
fn apply_view_state(view: &IFolderView2, wanted: &ViewState, sort: bool) -> ViewState {
    // 열 목록은 이름 밖의 기준이 있을 때만 읽는다 (모든 열 나열은 비쌈).
    let columns = OnceCell::new();
    let effective = wanted.for_folder(|key| {
        key.as_str() == SortKey::NAME
            || match (
                columns.get_or_init(|| folder_columns(view)),
                property_key(key),
            ) {
                (Some(columns), Some(found)) => columns.contains(&found),
                (None, Some(_)) => true,
                (_, None) => false,
            }
    });
    let (mode, size) = mode_to_shell(effective.mode);
    // SAFETY: 살아 있는 폴더 보기, 문서화된 보기 모드 값.
    let _ = unsafe { view.SetViewModeAndIconSize(mode, size) };
    if sort {
        apply_sort(view, &effective.sort);
    }
    let group = effective
        .group
        .as_ref()
        .and_then(|g| property_key(&g.key).map(|key| (key, !g.descending)));
    let (key, ascending) = group.unwrap_or((PKEY_NULL, true));
    // SAFETY: 살아 있는 폴더 보기, 지역 속성 키 (`PKEY_Null` = 그룹 없음).
    let _ = unsafe { view.SetGroupBy(&key, ascending) };
    effective
}

/// 지금 폴더 보기의 보기 상태 읽기 (되읽기, BR-N-21).
fn read_view_state(view: &IFolderView2) -> Option<ViewState> {
    let mut mode = FOLDERVIEWMODE::default();
    let mut size = 0i32;
    // SAFETY: 살아 있는 폴더 보기, out 은 지역 변수.
    unsafe { view.GetViewModeAndIconSize(&mut mode, &mut size) }.ok()?;
    let sort = view_sort(view)
        .and_then(|(key, descending)| {
            Some(SortSpec {
                key: SortKey::new(property_name(&key)?),
                descending,
            })
        })
        .unwrap_or_default();
    let mut key = PKEY_NULL;
    let mut ascending = BOOL(1);
    // SAFETY: 살아 있는 폴더 보기, out 은 지역 변수.
    let group = match unsafe { view.GetGroupBy(&mut key, Some(&mut ascending)) } {
        Ok(()) if key != PKEY_NULL => property_name(&key).map(|name| GroupSpec {
            key: SortKey::new(name),
            descending: !ascending.as_bool(),
        }),
        _ => None,
    };
    Some(ViewState {
        mode: mode_from_shell(mode, size),
        sort,
        group,
    })
}

// ---------- 지금 폴더 보기와의 연결 ----------

/// 기본 보기 1개가 지금 폴더 보기와 나누는 상태 (UI 스레드 전용). 폴더 보기는 이동마다 새로 만들어진다.
struct ViewLink {
    /// pane 보기 상태 (새 폴더 보기마다 적용할 값).
    wanted: RefCell<ViewState>,
    /// 지금 폴더 보기에 마지막으로 적용 · 확인한 값 (대체 포함). 되읽기 비교 기준.
    applied: RefCell<Option<ViewState>>,
    /// 지금 폴더 보기 이벤트 연결 (`DShellFolderViewEvents`).
    events: RefCell<Option<(IConnectionPoint, u32)>>,
    /// 폴더 보기 이벤트 수신 (보기마다 같은 개체를 다시 연결).
    sink: DShellFolderViewEvents,
    /// 지금 폴더 보기의 열거가 끝났는지.
    enum_done: Cell<bool>,
    /// 열거가 끝나면 선택할 항목 (주소창 파일 경로, BR-N-04).
    pending_select: RefCell<Option<ItemId>>,
    /// 조작 뒤 선택 · 이름 편집 대기 (U3 BR-O-36 · 17, 항목이 보기에 들어올 때까지).
    pending_ops: RefCell<Option<PendingOps>>,
    /// 다시 만든 보기에 되살릴 스크롤 · 선택 (첫 열거 끝에 1회).
    marks: RefCell<Option<ViewMarks>>,
    /// 되살렸지만 아직 확인하지 않은 스크롤 (처음 해 본 때).
    scroll: RefCell<Option<(Vec<BarMark>, Instant)>>,
    /// 필터를 바꾸느라 비우고 다시 채우는 중인 폴더 보기 ([`ExplorerHost::empty_for_refill`]).
    refill: RefCell<Option<Refill>>,
    /// 다 찾은 이름 검색 결과의 정렬을 맞출 차례 (`Some(false)` = 찾은 순서로 둠).
    sort_due: Cell<Option<bool>>,
    /// 이름 검색 결과 화면의 항목.
    listed: RefCell<Option<Listed>>,
}

/// 다음 검색 번호 ([`Listed::id`]).
static NEXT_RESULTS: AtomicU64 = AtomicU64::new(1);

/// 이름 검색 결과 화면의 항목과 그 범위의 변경 알림.
struct Listed {
    list: ResultList,
    /// 이 검색의 번호 (늦게 온 확인 결과가 다른 검색에 섞이지 않게).
    id: u64,
    spec: SearchSpec,
    /// 새로 찾거나 화면을 떠나면 하던 확인을 그만둔다.
    cancel: CancelToken,
    watch: Option<ResultsWatch>,
}

impl Drop for Listed {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// 결과 화면에 새로 생긴 경로 확인 1번 (작업 스레드에서 `scan::check_names`).
pub(crate) struct ResultsCheck {
    pub(crate) id: u64,
    pub(crate) spec: SearchSpec,
    pub(crate) made: Vec<String>,
    pub(crate) cancel: CancelToken,
}

/// 결과 항목을 찾는 이름 (파일을 열지 않고 PIDL 의 글자만 읽음).
fn listed_path(id: &ItemId) -> Option<String> {
    Pidl::from_item_id(id).ok()?.file_system_path()
}

/// 비운 때부터 다시 채운 열거가 끝날 때까지.
struct Refill {
    view: IShellView,
    /// 비우기 전 선택 · 초점.
    marks: ViewMarks,
    /// 비웠고 새로 고침은 아직.
    emptied: bool,
}

/// 되살릴 막대를 기다리는 시간.
const SCROLL_LIMIT: Duration = Duration::from_secs(1);

/// 선택을 기억하는 항목 수 상한 (넘으면 스크롤 · 초점만).
const MARKED_SELECTION: usize = 500;

/// 스크롤 막대 1개의 위치 (눈금은 보기 방식마다 다름).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BarMark {
    vertical: bool,
    at: i32,
    /// 끝 눈금 (모두 보이면 `page` 보다 작음).
    last: i32,
    page: i32,
}

impl BarMark {
    /// 넘쳐서 움직일 수 있는지.
    fn scrolls(&self) -> bool {
        self.page > 0 && self.last >= self.page
    }

    /// 지금 막대 `now` 에서 같은 자리. 범위가 같으면 그대로, 그사이 항목 수 · 창 크기 · 배율이 바뀌었으면 비율대로.
    fn position_in(&self, now: &Self) -> i32 {
        let end = i64::from(now.last) - i64::from(now.page) + 1;
        let at = if self.last == now.last {
            i64::from(self.at)
        } else {
            i64::from(self.at) * (i64::from(now.last) + 1) / (i64::from(self.last) + 1).max(1)
        };
        i32::try_from(at.clamp(0, end.max(0))).unwrap_or(0)
    }
}

/// 해제한 보기의 스크롤 · 선택 기록. 항목 = 폴더 기준 상대 식별자.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ViewMarks {
    /// 처음 자리가 아닌 스크롤 막대.
    bars: Vec<BarMark>,
    selected: Vec<ItemId>,
    focused: Option<ItemId>,
}

/// 조작 뒤 선택 · 이름 편집이 이 시간 안에 되지 않으면 그만둔다 (셸 변경 알림이 늦거나 항목이 다른 곳에 생김).
pub(crate) const PENDING_OPS_LIMIT: Duration = Duration::from_secs(5);

/// 조작 뒤 선택 · 이름 편집 대기 (U3 BR-O-14 · 17 · 36).
struct PendingOps {
    /// 아직 선택하지 못한 항목 (화면 순서).
    items: Vec<ItemId>,
    /// 첫 선택 (다른 선택 해제 · 보이게 · 초점) 을 했는지.
    first_done: bool,
    /// 선택이 끝나면 이름 편집을 시작할 항목.
    edit: Option<ItemId>,
    /// 요청 시각.
    since: Instant,
}

impl ViewLink {
    /// 새 폴더 보기 (`OnViewCreated`, 첫 그리기 전): 이전 보기 연결을 끊고 pane 값 적용 · 이벤트 연결.
    fn view_created(&self, view: &IShellView) {
        self.disconnect();
        self.enum_done.set(false);
        self.pending_select.borrow_mut().take();
        // 다른 폴더 보기: 조작 뒤 선택 · 편집 대기는 이전 폴더 것 (BR-O-36: 대상 폴더를 볼 때만).
        self.pending_ops.borrow_mut().take();
        let wanted = self.wanted.borrow().clone();
        if let Ok(folder_view) = view.cast::<IFolderView2>() {
            // 이름 검색 결과 화면은 처음에 찾은 순서다. 여기서 정렬을 바꾸면 곧 더할 항목을 셸이 잃는다 (실측).
            // SAFETY: 살아 있는 폴더 보기의 폴더.
            let results = unsafe { folder_view.GetFolder::<IResultsFolder>() }.is_ok();
            let applied = apply_view_state(&folder_view, &wanted, !results);
            self.sort_due.set(None);
            self.listed.take();
            *self.applied.borrow_mut() = Some(applied);
        }
        // SAFETY: 살아 있는 폴더 보기의 자동화 개체 (배경) → 연결점 → 이벤트 수신 연결.
        let connected = unsafe {
            view.GetItemObject::<IDispatch>(SVGIO_BACKGROUND)
                .and_then(|automation| automation.cast::<IConnectionPointContainer>())
                .and_then(|container| container.FindConnectionPoint(&DShellFolderViewEvents::IID))
                .and_then(|point| point.Advise(&self.sink).map(|cookie| (point, cookie)))
        };
        match connected {
            Ok(link) => *self.events.borrow_mut() = Some(link),
            Err(error) => log_debug!("폴더 보기 이벤트 연결 실패: {error}"),
        }
    }

    /// 폴더 보기 이벤트 연결 끊기.
    fn disconnect(&self) {
        let link = self.events.borrow_mut().take();
        if let Some((point, cookie)) = link {
            // SAFETY: 연결할 때 받은 연결점 · 쿠키.
            let _ = unsafe { point.Unadvise(cookie) };
        }
    }
}

thread_local! {
    /// UI 스레드의 기본 보기별 폴더 보기 연결 (보기 번호로 찾음). COM 이벤트 수신 개체는 `Send + Sync` 여야
    /// 해서 (UI 스레드 전용 COM 개체를 가진) 연결 상태를 직접 갖지 않고 여기서 찾는다.
    static LINKS: RefCell<Vec<(PaneId, BrowserSerial, Rc<ViewLink>)>> = const { RefCell::new(Vec::new()) };
}

fn register_link(pane: PaneId, serial: BrowserSerial, link: &Rc<ViewLink>) {
    let _ = LINKS.try_with(|links| {
        if let Ok(mut links) = links.try_borrow_mut() {
            links.push((pane, serial, Rc::clone(link)));
        }
    });
}

fn unregister_link(pane: PaneId, serial: BrowserSerial) {
    let _ = LINKS.try_with(|links| {
        if let Ok(mut links) = links.try_borrow_mut() {
            links.retain(|(p, s, _)| !(*p == pane && *s == serial));
        }
    });
}

fn find_link(pane: PaneId, serial: BrowserSerial) -> Option<Rc<ViewLink>> {
    LINKS
        .try_with(|links| {
            links.try_borrow().ok().and_then(|links| {
                links
                    .iter()
                    .find(|(p, s, _)| *p == pane && *s == serial)
                    .map(|(_, _, link)| Rc::clone(link))
            })
        })
        .ok()
        .flatten()
}

// ---------- 이벤트 수신 ----------

/// 기본 보기 이벤트 수신 (`Send + Sync`: 우편함 · 번호만 가진다, 콜백은 UI 스레드).
#[implement(IExplorerBrowserEvents)]
pub(crate) struct BrowserEvents {
    pane: PaneId,
    serial: BrowserSerial,
    sender: Sender,
}

impl IExplorerBrowserEvents_Impl for BrowserEvents_Impl {
    fn OnNavigationPending(&self, _pidlfolder: *const ITEMIDLIST) -> windows::core::Result<()> {
        guard_callback("OnNavigationPending", || {
            self.sender.send(UiEvent::Browser(
                self.pane,
                self.serial,
                BrowserEvent::Pending,
            ));
            Ok(())
        })
    }

    fn OnViewCreated(&self, psv: Ref<IShellView>) -> windows::core::Result<()> {
        guard_callback("OnViewCreated", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::ViewCreated);
            if let (Ok(view), Some(link)) = (psv.ok(), find_link(self.pane, self.serial)) {
                link.view_created(view);
            }
            Ok(())
        })
    }

    fn OnNavigationComplete(&self, pidlfolder: *const ITEMIDLIST) -> windows::core::Result<()> {
        guard_callback("OnNavigationComplete", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::NavigationComplete);
            let at = Instant::now();
            let id = copy_pidl(pidlfolder);
            self.sender.send(UiEvent::Browser(
                self.pane,
                self.serial,
                BrowserEvent::Complete { id, at },
            ));
            Ok(())
        })
    }

    fn OnNavigationFailed(&self, pidlfolder: *const ITEMIDLIST) -> windows::core::Result<()> {
        guard_callback("OnNavigationFailed", || {
            let id = copy_pidl(pidlfolder);
            self.sender.send(UiEvent::Browser(
                self.pane,
                self.serial,
                BrowserEvent::Failed { id },
            ));
            Ok(())
        })
    }
}

/// 폴더 보기 자동화 이벤트 수신 (`DShellFolderViewEvents`, `IDispatch::Invoke`). 우편함으로만 보낸다.
#[implement(DShellFolderViewEvents)]
struct ViewEvents {
    pane: PaneId,
    serial: BrowserSerial,
    sender: Sender,
}

impl DShellFolderViewEvents_Impl for ViewEvents_Impl {}

impl IDispatch_Impl for ViewEvents_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _itinfo: u32, _lcid: u32) -> windows::core::Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }

    fn GetIDsOfNames(
        &self,
        _riid: *const GUID,
        _rgsznames: *const windows::core::PCWSTR,
        _cnames: u32,
        _lcid: u32,
        _rgdispid: *mut i32,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(
        &self,
        dispidmember: i32,
        _riid: *const GUID,
        _lcid: u32,
        _wflags: DISPATCH_FLAGS,
        _pdispparams: *const DISPPARAMS,
        _pvarresult: *mut VARIANT,
        _pexcepinfo: *mut EXCEPINFO,
        _puargerr: *mut u32,
    ) -> windows::core::Result<()> {
        guard_callback("DShellFolderViewEvents::Invoke", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::ViewEvents);
            let dispid = u32::try_from(dispidmember).unwrap_or(0);
            // U3 (O13): 선택 바뀜 = 명령 모음 버튼 활성 다시 계산 (BR-O-42), 내용 바뀜 = 조작 뒤 선택 · 편집 재시도.
            let ops = match dispid {
                DISPID_SELECTIONCHANGED => Some(OpsEvent::SelectionChanged(self.pane)),
                DISPID_CONTENTSCHANGED => Some(OpsEvent::ContentsChanged(self.pane)),
                _ => None,
            };
            if let Some(ops) = ops {
                self.sender.send(UiEvent::Ops(ops));
            }
            let event = match dispid {
                DISPID_FILELISTENUMDONE => Some(BrowserEvent::EnumDone { at: Instant::now() }),
                DISPID_VIEWMODECHANGED | DISPID_SORTDONE | DISPID_ICONSIZECHANGED => {
                    Some(BrowserEvent::ViewChanged)
                }
                _ => None,
            };
            if let Some(event) = event {
                self.sender
                    .send(UiEvent::Browser(self.pane, self.serial, event));
            }
            Ok(())
        })
    }
}

// ---------- 이름 필터 (BR-N-27 ~ 29) ----------

/// 필터 문자열과 적용한 폴더.
#[derive(Debug, Clone, Default)]
struct FilterSpec {
    /// 필터를 적용한 폴더 (그 밖의 폴더는 거르지 않음).
    folder: Option<ItemId>,
    /// 필터 (앞뒤 공백 제거, 빈 문자열 = 없음).
    text: Arc<str>,
    /// 작업 스레드가 계산한 통과 집합 (LC-16, 이 필터 · 폴더 것). 없으면 항목마다 이름으로 판정.
    set: Option<FilterSet>,
}

impl FilterSpec {
    /// 필터를 적용한 폴더의 항목이 보이는지.
    fn passes(&self, folder: &IShellFolder, pidlitem: *const ITEMIDLIST) -> bool {
        // LC-16: 계산 때 본 항목이면 집합 조회만 (이름을 묻지 않음), 처음 보는 항목만 직접 판정.
        if let Some(set) = &self.set
            && let Some(pass) = child_segment(pidlitem).and_then(|key| set.lookup(key))
        {
            return pass;
        }
        // 비교 이름 = 확장자 포함 파일 이름, 경로 문자가 든 파싱 이름 (가상 항목) 이면 표시 이름 (BR-N-27).
        let file_name = child_name(
            folder,
            pidlitem,
            SHGDNF(SHGDN_INFOLDER.0 | SHGDN_FORPARSING.0),
        )
        .filter(|name| !name.is_empty() && !name.contains(['\\', '/', ':']));
        let name = match &file_name {
            Some(_) => String::new(),
            None => child_name(folder, pidlitem, SHGDNF(SHGDN_INFOLDER.0 | SHGDN_NORMAL.0))
                .unwrap_or_default(),
        };
        let item = Item {
            id: ItemId::desktop(),
            name,
            is_folder: false,
            icon: None,
            file_name,
            size: None,
            modified: None,
            type_text: None,
            kind: ItemKind::from_folder_flag(false),
        };
        name_matches(&item, &self.text)
    }
}

/// 셸 폴더 필터 (`IFolderFilter`). 기본 보기가 열거 스레드에서 부를 수 있어 `Send + Sync` (잠금 · 복사만).
#[implement(IFolderFilter)]
struct NameFilter {
    /// 지금 필터 (판정마다 `Arc` 복제만, 항목마다 폴더 PIDL 을 복사하지 않음).
    spec: Mutex<Arc<FilterSpec>>,
    /// 마지막으로 본 폴더 PIDL 바이트와 그것이 필터 폴더인지 (항목마다 PIDL 비교를 피함).
    seen: Mutex<Option<(Vec<u8>, bool)>>,
}

impl NameFilter {
    /// 지금 필터 (빈 문자열 = 없음 = `None`).
    fn active_spec(&self) -> Option<Arc<FilterSpec>> {
        let spec = Arc::clone(&*self.spec.lock().ok()?);
        (!spec.text.is_empty()).then_some(spec)
    }

    /// 판정 (BR-N-27 · 29): `Ok` = 보임, `S_FALSE` = 숨김. 필터를 적용한 폴더가 아니면 보임.
    fn judge(
        &self,
        spec: &FilterSpec,
        folder: &IShellFolder,
        pidlfolder: *const ITEMIDLIST,
        pidlitem: *const ITEMIDLIST,
    ) -> windows::core::Result<()> {
        if let Some(filter_folder) = &spec.folder
            && !self.is_filter_folder(filter_folder, pidlfolder)
        {
            return Ok(());
        }
        if spec.passes(folder, pidlitem) {
            Ok(())
        } else {
            Err(not_handled())
        }
    }

    /// `pidl_folder` 가 필터를 적용한 폴더인지 (바이트가 같으면 바로, 다르면 셸 비교 1회 후 기억).
    fn is_filter_folder(&self, folder: &ItemId, pidl_folder: *const ITEMIDLIST) -> bool {
        let Some(bytes) = copy_pidl(pidl_folder) else {
            return false;
        };
        let bytes = bytes.into_bytes();
        if bytes == folder.as_bytes() {
            return true;
        }
        if let Ok(seen) = self.seen.lock()
            && let Some((last, same)) = seen.as_ref()
            && *last == bytes
        {
            return *same;
        }
        let same = Pidl::from_item_id(folder).is_ok_and(|ours| {
            // SAFETY: 두 PIDL 모두 이 호출 동안 유효 (콜백 인수 · 소유한 복사본).
            unsafe { ILIsEqual(ours.as_ptr(), pidl_folder) }.as_bool()
        });
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Some((bytes, same));
        }
        same
    }
}

/// 자식 상대 PIDL 의 첫 구간 바이트 (`cb` 포함, core `ItemId::last_segment` 와 같은 모양). null · 빈 PIDL 은
/// `None`.
fn child_segment<'a>(pidl: *const ITEMIDLIST) -> Option<&'a [u8]> {
    if pidl.is_null() {
        return None;
    }
    // SAFETY: 기본 보기가 콜백 동안 유효한 PIDL 을 넘긴다. 첫 구간 길이 (`cb`) 만큼이 그 구간이다.
    unsafe {
        let cb = usize::from((*pidl).mkid.cb);
        (cb >= 2).then(|| std::slice::from_raw_parts(pidl.cast::<u8>(), cb))
    }
}

/// 폴더 안 항목 이름 (`flags` = `SHGDN_*`).
fn child_name(folder: &IShellFolder, child: *const ITEMIDLIST, flags: SHGDNF) -> Option<String> {
    let mut name = STRRET::default();
    // SAFETY: 기본 보기가 넘긴 폴더 · 상대 PIDL (콜백 동안 유효), STRRET 은 지역 변수.
    unsafe { folder.GetDisplayNameOf(child, flags, &mut name) }.ok()?;
    let mut text = PWSTR::null();
    // SAFETY: 방금 받은 STRRET (내부 메모리는 이 함수가 해제), 같은 상대 PIDL, out 은 지역.
    unsafe { StrRetToStrW(&mut name, Some(child), &mut text) }.ok()?;
    // SAFETY: StrRetToStrW 가 돌려준 CoTaskMemAlloc 문자열.
    Some(unsafe { take_co_text(text) })
}

impl IFolderFilter_Impl for NameFilter_Impl {
    fn ShouldShow(
        &self,
        psf: Ref<IShellFolder>,
        pidlfolder: *const ITEMIDLIST,
        pidlitem: *const ITEMIDLIST,
    ) -> windows::core::Result<()> {
        // N26 측정: 판정 호출 스레드 · 시간 (측정 모드에서만, 아니면 원자 읽기 1회).
        let measure = folder_measure::filter_call_start();
        let shown = guard_callback("IFolderFilter::ShouldShow", || {
            // 이름 필터의 실제 판정 경로 (기본 보기 → ExplorerBrowser → 이 필터, 실측) = 패닉 주입 지점.
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::FolderFilter);
            let (Some(spec), Ok(folder)) = (self.active_spec(), psf.ok()) else {
                return Ok(());
            };
            self.judge(&spec, folder, pidlfolder, pidlitem)
        });
        if let Some(started) = measure {
            folder_measure::filter_call_end(started);
        }
        shown
    }

    fn GetEnumFlags(
        &self,
        _psf: Ref<IShellFolder>,
        _pidlfolder: *const ITEMIDLIST,
        _phwnd: *mut HWND,
        _pgrfflags: *mut u32,
    ) -> windows::core::Result<()> {
        // 열거 플래그는 기본 보기에 맡긴다 (숨김 항목 = Windows 표시 옵션).
        Err(E_NOTIMPL.into())
    }
}

// ---------- 보기 호스트 콜백 (zip 기본 동작 가로채기, BR-N-37) ----------

/// 기본 보기의 site (`IServiceProvider`) 겸 보기 호스트 콜백 (`ICommDlgBrowser`, `ICommDlgBrowser2`).
#[implement(IServiceProvider, ICommDlgBrowser, ICommDlgBrowser2)]
struct BrowserSite {
    pane: PaneId,
    serial: BrowserSerial,
    sender: Sender,
}

impl IServiceProvider_Impl for BrowserSite_Impl {
    fn QueryService(
        &self,
        guidservice: *const GUID,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        guard_callback("IServiceProvider::QueryService", || {
            if ppvobject.is_null() || guidservice.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: out 포인터 (null 아님을 확인) 를 먼저 비운다.
            unsafe { *ppvobject = std::ptr::null_mut() };
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::QueryService);
            // `SID_SExplorerBrowserFrame` = `IID_ICommDlgBrowser` (shlguid.h): 기본 보기가 호스트 콜백을 찾는 서비스.
            // SAFETY: 셸이 넘긴 GUID 포인터 (null 아님을 확인).
            if unsafe { *guidservice } != ICommDlgBrowser::IID {
                return Err(E_NOINTERFACE.into());
            }
            // SAFETY: 셸이 넘긴 IID · out 포인터로 이 개체의 인터페이스를 찾는다 (참조 수 +1 은 셸 몫).
            unsafe { self.QueryInterface(riid, ppvobject) }.ok()
        })
    }
}

/// 단일 선택 항목이 zip (확장자 `.zip` + 셸이 폴더로 열 수 있음) 이면 그 위치 (BR-N-37).
fn zip_target(view: &IShellView) -> Option<Location> {
    let folder_view: IFolderView2 = view.cast().ok()?;
    // SAFETY: 살아 있는 폴더 보기의 선택 항목 (UI 스레드 콜백 안).
    let item = unsafe {
        let items = folder_view.GetSelection(false).ok()?;
        if items.GetCount().ok()? != 1 {
            return None;
        }
        items.GetItemAt(0).ok()?
    };
    // SAFETY: 살아 있는 셸 항목의 속성 (파일 시스템 항목은 디스크를 읽지 않는 값).
    let attributes = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.ok()?;
    if attributes.0 & SFGAO_FOLDER.0 == 0 {
        return None;
    }
    // SAFETY: 살아 있는 셸 항목의 PIDL (CoTaskMemAlloc, Pidl 이 해제).
    let raw = unsafe { SHGetIDListFromObject(&item) }.ok()?;
    // SAFETY: 위 함수가 돌려준 절대 PIDL 의 소유권을 받는다.
    let pidl = unsafe { Pidl::from_raw(raw) }?;
    let is_zip = [SIGDN_FILESYSPATH, SIGDN_PARENTRELATIVEPARSING]
        .into_iter()
        .filter_map(|kind| pidl.name(kind).ok())
        .any(|name| {
            name.len() >= 4
                && name.is_char_boundary(name.len() - 4)
                && name[name.len() - 4..].eq_ignore_ascii_case(".zip")
        });
    is_zip.then(|| Location::Item {
        id: pidl.to_item_id(),
        name: pidl.name(SIGDN_NORMALDISPLAY).unwrap_or_default(),
    })
}

impl ICommDlgBrowser_Impl for BrowserSite_Impl {
    fn OnDefaultCommand(&self, ppshv: Ref<IShellView>) -> windows::core::Result<()> {
        guard_callback("ICommDlgBrowser::OnDefaultCommand", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::DefaultCommand);
            let Some(location) = ppshv.ok().ok().and_then(zip_target) else {
                // 기본 동작 그대로 (여러 선택 · 다른 압축 형식 · 폴더로 열 수 없는 zip, BR-N-37).
                return Err(not_handled());
            };
            self.sender.send(UiEvent::Browser(
                self.pane,
                self.serial,
                BrowserEvent::OpenFolder(location),
            ));
            Ok(())
        })
    }

    fn OnStateChange(&self, _ppshv: Ref<IShellView>, _uchange: u32) -> windows::core::Result<()> {
        Ok(())
    }

    /// 모두 보임. 이름 필터는 `IFolderFilter::ShouldShow` ([`NameFilter`]) 가 한다: ExplorerBrowser 가 보기와
    /// 호스트 사이에서 항목 판정을 자기 필터 경로로 처리해 이 콜백은 불리지 않는다 (U2 실측: 필터 변경 1회당
    /// `ShouldShow` 약 2만 회, 여기 0회).
    fn IncludeObject(
        &self,
        _ppshv: Ref<IShellView>,
        _pidl: *const ITEMIDLIST,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

impl ICommDlgBrowser2_Impl for BrowserSite_Impl {
    fn Notify(&self, _ppshv: Ref<IShellView>, dwnotifytype: u32) -> windows::core::Result<()> {
        guard_callback("ICommDlgBrowser2::Notify", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::BrowserNotify);
            // 빈 공간 · 항목 메뉴가 닫힘: 보기 · 정렬 기준 · 분류 방법이 바뀌었을 수 있다 (되읽기, BR-N-21).
            if dwnotifytype == CDB2N_CONTEXTMENU_DONE {
                self.sender.send(UiEvent::Browser(
                    self.pane,
                    self.serial,
                    BrowserEvent::ViewChanged,
                ));
            }
            Ok(())
        })
    }

    fn GetDefaultMenuText(
        &self,
        _ppshv: Ref<IShellView>,
        _psztext: PWSTR,
        _cchmax: i32,
    ) -> windows::core::Result<()> {
        // 기본 메뉴 글자 그대로.
        Err(not_handled())
    }

    fn GetViewFlags(&self) -> windows::core::Result<u32> {
        // 0 = 항목마다 판정을 묻게 둔다. `CDB2GVF_NOINCLUDEITEM` 이면 기본 보기가 항목 판정을 건너뛰어
        // `IFolderFilter::ShouldShow` (이름 필터) 도 불리지 않는다 (N26 실측).
        Ok(0)
    }
}

// ---------- 기본 보기 ----------

/// 교체된 보기 해제 단계별 UI 스레드 시간 (LC-17, BR-N-47).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ReleaseTiming {
    /// 이벤트 수신 해제 (보기 · 폴더 보기 이벤트, 필터, site).
    pub(crate) unadvise: Duration,
    /// 보기 파괴 (`Destroy`).
    pub(crate) destroy: Duration,
    /// COM 참조 해제.
    pub(crate) release: Duration,
}

impl ReleaseTiming {
    /// 합계.
    pub(crate) fn total(&self) -> Duration {
        self.unadvise + self.destroy + self.release
    }
}

/// 기본 보기 1개 (pane 마다).
pub(crate) struct ExplorerHost {
    last_rect: Cell<Option<Rect>>,
    /// 주 창.
    parent: HWND,
    browser: IExplorerBrowser,
    cookie: u32,
    pane: PaneId,
    serial: BrowserSerial,
    link: Rc<ViewLink>,
    filter: ComObject<NameFilter>,
    _events: ComObject<BrowserEvents>,
    _site: ComObject<BrowserSite>,
    _view_events: ComObject<ViewEvents>,
}

impl ExplorerHost {
    /// 만들고 `start` 로 첫 이동 (호출 안에서 끝남). `view` = pane 보기 상태 (첫 보기부터 적용). 실패 = 기본
    /// 보기 생성 실패 (BR-F-05).
    pub(crate) fn create(
        parent: HWND,
        rect: Rect,
        pane: PaneId,
        serial: BrowserSerial,
        start: &Location,
        view: &ViewState,
        sender: Sender,
    ) -> AppResult<Self> {
        let host = Self::create_blank(parent, rect, pane, serial, view, sender)?;
        if let Err(error) = host.navigate(start) {
            host.destroy();
            return Err(error);
        }
        Ok(host)
    }

    /// 만들기만 하고 첫 이동은 하지 않는다 (U5 pane 대기열: 만들기 · 첫 이동을 메시지 2개로 나눠 UI 단일 작업
    /// 50 ms 를 지킴, D-U5-02). 호출자가 이어서 [`Self::navigate`] 를 부른다.
    pub(crate) fn create_blank(
        parent: HWND,
        rect: Rect,
        pane: PaneId,
        serial: BrowserSerial,
        view: &ViewState,
        sender: Sender,
    ) -> AppResult<Self> {
        guard("기본 보기 만들기", || {
            // SAFETY: 등록된 셸 COM 클래스를 이 STA (UI 스레드) 에서 만든다.
            let browser: IExplorerBrowser =
                unsafe { CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER) }
                    .or_shell("기본 보기 (IExplorerBrowser) 만들기")?;
            let filter = ComObject::new(NameFilter {
                spec: Mutex::new(Arc::new(FilterSpec::default())),
                seen: Mutex::new(None),
            });
            // 보기 호스트 콜백 (zip · 메뉴 닫힘) 은 초기화 전에 site 로 넘긴다.
            let site = ComObject::new(BrowserSite {
                pane,
                serial,
                sender: sender.clone(),
            });
            // SAFETY: 방금 만든 보기에 site (IServiceProvider) 지정.
            unsafe {
                browser.cast::<IObjectWithSite>().and_then(|with_site| {
                    with_site.SetSite(&site.to_interface::<IServiceProvider>())
                })
            }
            .or_shell("기본 보기 site 지정")?;
            // SAFETY: 방금 만든 보기, 문서화된 옵션 (보기 상태 저장 끔, BR-N-19).
            unsafe { browser.SetOptions(EBO_NOBORDER | EBO_NOPERSISTVIEWSTATE) }
                .or_shell("기본 보기 옵션")?;
            let settings = FOLDERSETTINGS {
                ViewMode: mode_to_shell(view.mode).0.0 as u32,
                fFlags: 0,
            };
            // SAFETY: 부모 = 살아 있는 주 창, 사각형 · 설정은 지역 변수.
            unsafe { browser.Initialize(parent, &rect_to_win(rect), Some(&settings)) }
                .or_shell("기본 보기 초기화")?;
            let cleanup = |browser: &IExplorerBrowser| {
                // SAFETY: 초기화한 보기를 정리한다 (site 를 먼저 끊음).
                unsafe {
                    if let Ok(with_site) = browser.cast::<IObjectWithSite>() {
                        let _ = with_site.SetSite(None);
                    }
                    let _ = browser.Destroy();
                }
            };
            // SAFETY: 살아 있는 보기의 필터 지정 (보기가 참조를 가진다).
            let filtered = unsafe {
                browser
                    .cast::<IFolderFilterSite>()
                    .and_then(|site| site.SetFilter(&filter.to_interface::<IFolderFilter>()))
            };
            if let Err(error) = filtered {
                cleanup(&browser);
                return Err(error).or_shell("기본 보기 필터 지정");
            }
            let view_events = ComObject::new(ViewEvents {
                pane,
                serial,
                sender: sender.clone(),
            });
            let link = Rc::new(ViewLink {
                wanted: RefCell::new(view.clone()),
                applied: RefCell::new(None),
                events: RefCell::new(None),
                sink: view_events.to_interface::<DShellFolderViewEvents>(),
                enum_done: Cell::new(false),
                pending_select: RefCell::new(None),
                pending_ops: RefCell::new(None),
                marks: RefCell::new(None),
                scroll: RefCell::new(None),
                refill: RefCell::new(None),
                sort_due: Cell::new(None),
                listed: RefCell::new(None),
            });
            register_link(pane, serial, &link);
            let events = ComObject::new(BrowserEvents {
                pane,
                serial,
                sender,
            });
            let sink: IExplorerBrowserEvents = events.to_interface();
            // SAFETY: 살아 있는 보기와 이벤트 수신 인터페이스 (보기가 참조를 가진다).
            let cookie = match unsafe { browser.Advise(&sink) } {
                Ok(cookie) => cookie,
                Err(error) => {
                    unregister_link(pane, serial);
                    cleanup(&browser);
                    return Err(error).or_shell("기본 보기 이벤트 연결");
                }
            };
            let host = Self {
                last_rect: Cell::new(None),
                parent,
                browser,
                cookie,
                pane,
                serial,
                link,
                filter,
                _events: events,
                _site: site,
                _view_events: view_events,
            };
            Ok(host)
        })
    }

    /// 이동 (비동기, BR-F-83). 응답 없는 경로로 가는 이동이 진행 중이면 보기가 새 이동을 `ERROR_BUSY` 로
    /// 거절한다 (TV-07 실측): 호출자가 [`crate::nav::needs_new_browser`] 로 보고 새 보기로 바꾼다.
    pub(crate) fn navigate(&self, location: &Location) -> AppResult<()> {
        let pidl = location_pidl(location)?;
        // SAFETY: 소유한 올바른 절대 PIDL (호출 동안 유효), 문서화된 플래그.
        unsafe { self.browser.BrowseToIDList(pidl.as_ptr(), SBSP_ABSOLUTE) }
            .or_shell("기본 보기 이동")
    }

    /// 위치 · 크기 (빈 사각형 = 감춤: 칼럼뷰 시험 패널을 보일 때).
    pub(crate) fn set_rect(&self, rect: Rect) {
        if self.last_rect.replace(Some(rect)) == Some(rect) {
            return;
        }
        // SAFETY: 살아 있는 보기, 지역 사각형. 실패하면 다음 배치 때 재시도한다.
        if unsafe { self.browser.SetRect(None, rect_to_win(rect)) }.is_err() {
            self.last_rect.set(None);
        }
    }

    /// 지금 폴더의 항목을 다 받았는지.
    pub(crate) fn listed(&self) -> bool {
        self.link.enum_done.get()
    }

    /// 지금 보기 창 (DefView, 이동마다 바뀔 수 있음).
    pub(crate) fn view_window(&self) -> Option<HWND> {
        // SAFETY: 살아 있는 보기에서 지금 보기 인터페이스를 얻어 창을 묻는다.
        unsafe {
            let view: IShellView = self.browser.GetCurrentView().ok()?;
            view.GetWindow().ok()
        }
    }

    /// `hwnd` 가 보기 창이거나 그 자손인지 (우클릭 메뉴 · 포커스 판정).
    pub(crate) fn contains(&self, hwnd: HWND) -> bool {
        self.view_window().is_some_and(|view| {
            // SAFETY: 창 핸들 값만 비교한다.
            view == hwnd || unsafe { IsChild(view, hwnd) }.as_bool()
        })
    }

    /// 키 메시지를 보기의 가속키 처리에 먼저 넘긴다 (S3 경로). `true` = 보기가 처리함.
    pub(crate) fn forward_accelerator(&self, msg: &MSG) -> bool {
        let Ok(input) = self.browser.cast::<IInputObject>() else {
            return false;
        };
        // SAFETY: 원시 vtable 호출 (S_OK 와 S_FALSE 를 구분하려고): 살아 있는 인터페이스, 메시지는 호출 동안
        // 유효한 지역 값.
        unsafe {
            let vtable = input.vtable();
            if (vtable.HasFocusIO)(input.as_raw()) != S_OK {
                return false;
            }
            (vtable.TranslateAcceleratorIO)(input.as_raw(), msg) == S_OK
        }
    }

    /// 창 전체를 감추거나 다시 보인다 (크기 · 스크롤 · 선택은 그대로, 탭 보관용). 보기가 아직 없으면 할 일 없음.
    pub(crate) fn set_shown(&self, shown: bool) {
        let Some(mut window) = self.view_window() else {
            return;
        };
        // 기본 보기가 만든 바깥 창 = 주 창 바로 아래 자식.
        while window != self.parent {
            // SAFETY: 살아 있는 창의 부모 핸들 조회.
            let parent = unsafe { GetAncestor(window, GA_PARENT) };
            if parent == self.parent {
                // SAFETY: 이 스레드가 소유한 창의 보임 상태만 바꾼다 (활성화하지 않음).
                let _ = unsafe { ShowWindow(window, if shown { SW_SHOWNA } else { SW_HIDE }) };
                return;
            }
            if parent.is_invalid() {
                return;
            }
            window = parent;
        }
    }

    /// 지금 스크롤 · 선택 기록 (보기가 없으면 `None`).
    pub(crate) fn marks(&self) -> Option<ViewMarks> {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기에 위치 · 선택을 묻는다. 돌려받은 상대 PIDL 은 복사한 뒤 해제한다.
        unsafe {
            let view: IFolderView2 = self.browser.GetCurrentView().ok()?;
            let item = |index: i32| {
                let pidl = view.Item(index).ok()?;
                let id = copy_pidl(pidl);
                CoTaskMemFree(Some(pidl.cast()));
                id
            };
            let mut selected = Vec::new();
            if view.ItemCount(SVGIO_SELECTION).ok()? as usize <= MARKED_SELECTION {
                let mut at = -1;
                while let Ok(next) = view.GetSelectedItem(at) {
                    if next <= at {
                        break;
                    }
                    selected.extend(item(next));
                    at = next;
                }
            }
            Some(ViewMarks {
                bars: self
                    .scroll_bars()
                    .into_iter()
                    .map(|(_, mark)| mark)
                    .filter(|mark| mark.at > 0)
                    .collect(),
                selected,
                focused: view.GetFocusedItem().ok().and_then(item),
            })
        }
    }

    /// 보기 안의 스크롤 막대 (창, 지금 위치). 보기 방식에 따라 세로 · 가로 · 둘 다 쓴다.
    fn scroll_bars(&self) -> Vec<(HWND, BarMark)> {
        unsafe extern "system" fn each(hwnd: HWND, found: LPARAM) -> BOOL {
            let mut class = [0u16; 16];
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
                ..Default::default()
            };
            // SAFETY: 열거가 준 창과 지역 버퍼. `found` 는 아래 호출 동안 유효한 지역 변수의 주소.
            unsafe {
                let len = GetClassNameW(hwnd, &mut class).max(0) as usize;
                if String::from_utf16_lossy(&class[..len]) == "ScrollBar"
                    && GetScrollInfo(hwnd, SB_CTL, &mut info).is_ok()
                {
                    let mark = BarMark {
                        vertical: GetWindowLongW(hwnd, GWL_STYLE) & SBS_VERT != 0,
                        at: info.nPos,
                        last: info.nMax,
                        page: i32::try_from(info.nPage).unwrap_or(i32::MAX),
                    };
                    (*(found.0 as *mut Vec<(HWND, BarMark)>)).push((hwnd, mark));
                }
            }
            true.into()
        }
        let mut found: Vec<(HWND, BarMark)> = Vec::new();
        if let Some(view) = self.view_window() {
            // SAFETY: 살아 있는 보기 창의 자식 열거, 콜백은 이 호출 안에서만 불린다.
            let _ = unsafe {
                EnumChildWindows(
                    Some(view),
                    Some(each),
                    LPARAM(std::ptr::from_mut(&mut found) as isize),
                )
            };
        }
        found
    }

    /// 막대를 `marks` 자리로 옮긴다 (막대를 끌어 놓은 것과 같은 알림, 모든 보기 방식에서 됨을 실측). 반환 = 모두
    /// 이미 그 자리. 첫 배치가 끝나기 전에 옮긴 자리는 지워질 수 있어 (가로 · 세로로 다 넘치는 자세히 보기에서 실측)
    /// 호출자가 거짓이면 잠시 뒤 다시 부른다.
    fn scroll_to(&self, marks: &[BarMark]) -> bool {
        let bars = self.scroll_bars();
        let mut settled = true;
        for mark in marks {
            let bar = bars
                .iter()
                .find(|(_, now)| now.vertical == mark.vertical && now.scrolls());
            let Some((hwnd, now)) = bar else {
                settled = false;
                continue;
            };
            let at = mark.position_in(now);
            if now.at == at {
                continue;
            }
            settled = false;
            let info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_POS,
                nPos: at,
                ..Default::default()
            };
            let message = if mark.vertical {
                WM_VSCROLL
            } else {
                WM_HSCROLL
            };
            let code = SB_THUMBPOSITION.0 as usize | ((at as usize & 0xFFFF) << 16);
            // SAFETY: 이 스레드가 소유한 보기의 막대와 그 부모. 65,535 를 넘는 위치는 받는 쪽이 막대에서 읽는다.
            unsafe {
                SetScrollInfo(*hwnd, SB_CTL, &info, true);
                if let Ok(parent) = GetParent(*hwnd) {
                    SendMessageW(
                        parent,
                        message,
                        Some(WPARAM(code)),
                        Some(LPARAM(hwnd.0 as isize)),
                    );
                }
            }
        }
        settled
    }

    /// 다시 만든 보기의 첫 열거가 끝나면 `marks` 를 되살린다.
    pub(crate) fn restore_marks(&self, marks: ViewMarks) {
        *self.link.marks.borrow_mut() = Some(marks);
    }

    fn apply_marks(&self, marks: &ViewMarks) {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기 (이 함수 안에서만 씀).
        let Ok(view) = (unsafe { self.browser.GetCurrentView::<IShellView>() }) else {
            return;
        };
        // `SVSI_SELECT` 없는 호출은 그 항목의 선택을 푼다 (실측): 초점 → 선택 → 스크롤 순서로 한다.
        if let Some(id) = &marks.focused {
            select_in(&view, id, SVSI_FOCUSED.0 as u32);
        }
        for (n, id) in marks.selected.iter().enumerate() {
            let first = if n == 0 { SVSI_DESELECTOTHERS.0 } else { 0 };
            select_in(&view, id, (SVSI_SELECT.0 | first) as u32);
        }
        if !self.scroll_to(&marks.bars) {
            // 옮긴 직후에는 제자리로 보여도 셸이 뒤이어 다시 배치하며 되돌릴 수 있다 (실측) → 잠시 뒤 확인.
            *self.link.scroll.borrow_mut() = Some((marks.bars.clone(), Instant::now()));
        }
    }

    /// 되살린 스크롤을 아직 확인하지 않았는지.
    pub(crate) fn scroll_pending(&self) -> bool {
        self.link.scroll.borrow().is_some()
    }

    /// 되살린 스크롤이 그대로인지 보고 아니면 다시 옮긴다. 반환 = 아직 기다림 ([`SCROLL_LIMIT`] 까지).
    pub(crate) fn retry_scroll(&self) -> bool {
        let Some((bars, since)) = self.link.scroll.borrow_mut().take() else {
            return false;
        };
        if self.scroll_to(&bars) || since.elapsed() > SCROLL_LIMIT {
            return false;
        }
        *self.link.scroll.borrow_mut() = Some((bars, since));
        true
    }

    /// 키보드 포커스를 보기로 (UI 활성화 + `SetFocus`).
    pub(crate) fn focus(&self) -> bool {
        // SAFETY: 살아 있는 보기의 지금 보기를 활성화하고 그 창에 포커스를 준다.
        unsafe {
            let Ok(view) = self.browser.GetCurrentView::<IShellView>() else {
                return false;
            };
            let _ = view.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32);
            match view.GetWindow() {
                Ok(window) => SetFocus(Some(window)).is_ok(),
                Err(_) => false,
            }
        }
    }

    /// 보기 항목 수 (보기가 아직 없으면 `None`). 상태 표시줄 · 항목 그리기 끝 측정용.
    pub(crate) fn item_count(&self) -> Option<i32> {
        // SAFETY: 살아 있는 보기의 지금 보기에 항목 수를 묻는다.
        unsafe {
            let view: IFolderView = self.browser.GetCurrentView().ok()?;
            view.ItemCount(SVGIO_ALLVIEW).ok()
        }
    }

    /// 선택한 항목 수 (보기가 아직 없으면 `None`). 상태 표시줄 (BR-N-61, U2 입력 N19).
    pub(crate) fn selected_count(&self) -> Option<i32> {
        // SAFETY: 살아 있는 보기의 지금 보기에 선택 항목 수를 묻는다.
        unsafe {
            let view: IFolderView = self.browser.GetCurrentView().ok()?;
            view.ItemCount(SVGIO_SELECTION).ok()
        }
    }

    // ---------- U2 보기 효과 (N17) ----------

    /// pane 보기 상태 적용 (`Effect::ApplyView`, BR-N-19 ~ 22): 다음 폴더 보기부터 쓸 값 갱신 + 지금 폴더
    /// 보기에 즉시 적용 (열이 없으면 이 폴더만 대체).
    pub(crate) fn apply_view(&self, view: &ViewState) {
        *self.link.wanted.borrow_mut() = view.clone();
        let settings = FOLDERSETTINGS {
            ViewMode: mode_to_shell(view.mode).0.0 as u32,
            fFlags: 0,
        };
        // SAFETY: 살아 있는 보기, 지역 설정 (새 폴더 보기의 처음 보기 모드).
        let _ = unsafe { self.browser.SetFolderSettings(&settings) };
        // SAFETY: 살아 있는 보기의 지금 폴더 보기.
        if let Ok(folder_view) = unsafe { self.browser.GetCurrentView::<IFolderView2>() } {
            let applied = apply_view_state(&folder_view, view, true);
            *self.link.applied.borrow_mut() = Some(applied);
        }
    }

    /// 사용자 조작 뒤 되읽기 (BR-N-21): 지금 폴더 보기 값이 마지막 적용값과 다르면 달라진 항목만 pane 값에
    /// 반영한 새 값을 돌려준다 (Winder 의 적용 · 대체 직후의 같은 값은 `None`).
    pub(crate) fn read_back(&self) -> Option<ViewState> {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기.
        let folder_view = unsafe { self.browser.GetCurrentView::<IFolderView2>() }.ok()?;
        let mut read = read_view_state(&folder_view)?;
        let applied = self.link.applied.borrow().clone()?;
        if sorted_by_arrival(&folder_view) {
            // 우리가 잠시 푼 정렬이지 사용자가 바꾼 것이 아니다.
            read.sort = applied.sort.clone();
        }
        if read == applied {
            return None;
        }
        if read.sort != applied.sort && read.sort.descending {
            // 머리글을 눌러 정하면 기준이 1개라 폴더가 아래로 간다: 폴더 먼저로 다시.
            apply_sort(&folder_view, &read.sort);
        }
        *self.link.applied.borrow_mut() = Some(read.clone());
        let wanted = self.link.wanted.borrow().clone();
        let merged = merge_read_back(&wanted, &applied, &read)?;
        *self.link.wanted.borrow_mut() = merged.clone();
        Some(merged)
    }

    /// 이름 필터 지정 (`Effect::ApplyFilter`, BR-N-28 · 29). `folder` = 필터를 적용할 폴더 (지금 위치), `set` =
    /// 작업 스레드가 계산한 이 필터의 통과 집합 (LC-16). 반환 = 보기를 다시 채워야 하는지 (이 폴더에서 실제로
    /// 보이는 항목이 바뀔 수 있는 경우만).
    pub(crate) fn set_filter(
        &self,
        folder: Option<ItemId>,
        text: &str,
        set: Option<FilterSet>,
    ) -> bool {
        let Ok(mut spec) = self.filter.spec.lock() else {
            return false;
        };
        let was_here = !spec.text.is_empty() && spec.folder == folder;
        let changed = text != &*spec.text || spec.folder != folder;
        *spec = Arc::new(FilterSpec {
            folder,
            text: Arc::from(text),
            set,
        });
        changed && (was_here || !text.is_empty())
    }

    /// 지금 필터 문자열 (적용한 폴더와 함께, 시험 · 상태 요약용).
    pub(crate) fn filter_text(&self) -> String {
        self.filter
            .spec
            .lock()
            .map(|spec| spec.text.to_string())
            .unwrap_or_default()
    }

    /// 마지막 항목이 보이게 스크롤 (선택은 그대로, LC-20 zip 측정의 스크롤). 항목이 없으면 `false`.
    pub(crate) fn scroll_to_end(&self) -> bool {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기에 항목 수를 묻고 마지막 항목 위치로 스크롤한다.
        unsafe {
            let Ok(view) = self.browser.GetCurrentView::<IFolderView>() else {
                return false;
            };
            match view.ItemCount(SVGIO_ALLVIEW) {
                Ok(count) if count > 0 => view
                    .SelectItem(count - 1, SVSI_ENSUREVISIBLE.0 as u32)
                    .is_ok(),
                _ => false,
            }
        }
    }

    /// 다시 채우기 전에 항목만 비운다. 이어지는 [`Self::refresh`] 가 이전 항목 화면을 걷는 시간을 덜어 준다. 비우면
    /// 풀리는 선택은 다시 채운 뒤 되살린다. `false` = 이 보기에서 할 수 없음 (바로 새로 고침).
    pub(crate) fn empty_for_refill(&self) -> bool {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기.
        let Ok(view) = (unsafe { self.browser.GetCurrentView::<IShellView>() }) else {
            return false;
        };
        let Ok(items) = view.cast::<IShellFolderView>() else {
            return false;
        };
        // 앞 글자의 열거가 아직 끝나지 않았으면 그때 기억한 선택을 이어 쓴다.
        let kept = self.link.refill.borrow_mut().take();
        let marks = match kept.filter(|refill| refill.view == view) {
            Some(refill) => refill.marks,
            None => {
                let Some(marks) = self.marks() else {
                    return false;
                };
                ViewMarks {
                    bars: Vec::new(),
                    ..marks
                }
            }
        };
        // SAFETY: 살아 있는 폴더 보기, null = 모든 항목을 화면 목록에서 뺀다 (파일은 그대로).
        if unsafe { items.RemoveObject(None) }.is_err() {
            return false;
        }
        *self.link.refill.borrow_mut() = Some(Refill {
            view,
            marks,
            emptied: true,
        });
        true
    }

    /// 비운 채 다시 채우기를 기다리는지. 그사이 다른 폴더 보기로 바뀌었으면 거짓.
    pub(crate) fn is_emptied(&self) -> bool {
        self.link.refill.borrow().as_ref().is_some_and(|refill| {
            // SAFETY: 살아 있는 보기의 지금 폴더 보기 (비교만).
            refill.emptied
                && unsafe { self.browser.GetCurrentView() }.is_ok_and(|now| refill.view == now)
        })
    }

    /// 다시 채운 뒤 비우기 전 선택을 되살린다. 셸은 보기에 없는 항목의 선택을 기억했다가 나중에 나타나면 고르므로 새
    /// 필터가 가린 항목은 넘기지 않는다 (필터를 지울 때 사용자가 새로 고른 항목에 더해지지 않게).
    fn restore_refilled(&self, mut refill: Refill) {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기 (비교만).
        if !unsafe { self.browser.GetCurrentView() }.is_ok_and(|now| refill.view == now) {
            return;
        }
        if let Some(spec) = self.filter.active_spec() {
            // SAFETY: 살아 있는 폴더 보기의 폴더.
            let folder = refill
                .view
                .cast::<IFolderView>()
                .and_then(|view| unsafe { view.GetFolder::<IShellFolder>() });
            let Ok(folder) = folder else {
                return;
            };
            let shown = |id: &ItemId| {
                // SAFETY: 소유한 PIDL 의 마지막 구간 (호출 동안 유효).
                Pidl::from_item_id(id)
                    .is_ok_and(|pidl| spec.passes(&folder, unsafe { ILFindLastID(pidl.as_ptr()) }))
            };
            refill.marks.selected.retain(shown);
            refill.marks.focused = refill.marks.focused.filter(shown);
        }
        self.apply_marks(&refill.marks);
    }

    /// 같은 위치 다시 열거 (`Effect::RefreshView`, BR-N-50 · 필터 변경).
    pub(crate) fn refresh(&self) -> AppResult<()> {
        if let Some(refill) = self.link.refill.borrow_mut().as_mut() {
            refill.emptied = false;
        }
        // SAFETY: 살아 있는 보기의 지금 폴더 보기를 다시 채운다.
        unsafe {
            let view: IShellView = self
                .browser
                .GetCurrentView()
                .or_shell("기본 보기 지금 보기")?;
            view.Refresh().or_shell("기본 보기 새로 고침")
        }
    }

    /// 이름 검색 결과 화면의 항목을 바꾼다 (`Effect::Results`). 결과 폴더가 아닌 보기 (떠나는 중) 면 아무것도 안 함.
    /// `hwnd` = 변경 알림을 받을 주 창.
    pub(crate) fn change_results(&self, hwnd: HWND, change: &ResultsChange) {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기와 그 폴더.
        let Ok(view) = (unsafe { self.browser.GetCurrentView::<IFolderView2>() }) else {
            return;
        };
        // SAFETY: 같은 이유.
        let Ok(results) = (unsafe { view.GetFolder::<IResultsFolder>() }) else {
            return;
        };
        let note = |key| {
            // SAFETY: NUL 로 끝나는 글자 (호출 동안 유효).
            let _ = unsafe { view.SetText(FVST_EMPTYTEXT, &HSTRING::from(text(key))) };
        };
        match change {
            ResultsChange::Clear(spec) => {
                // SAFETY: 살아 있는 결과 폴더의 항목을 목록에서만 뺀다 (파일은 그대로).
                let _ = unsafe { results.RemoveAll() };
                note(StrKey::ResultsSearching);
                let watch = spec.scope.item_id().and_then(|folder| {
                    ResultsWatch::register(hwnd, folder)
                        .inspect_err(|error| log_debug!("{error}"))
                        .ok()
                });
                *self.link.listed.borrow_mut() = Some(Listed {
                    list: ResultList::searching(),
                    id: NEXT_RESULTS.fetch_add(1, Ordering::Relaxed),
                    spec: spec.clone(),
                    cancel: CancelToken::new(),
                    watch,
                });
                self.link.sort_due.set(None);
            }
            ResultsChange::Add(items) => self.add_results(&results, items),
            ResultsChange::Done { sort } => {
                note(StrKey::ResultsEmpty);
                self.link.sort_due.set(Some(*sort));
                if let Some(listed) = self.link.listed.borrow_mut().as_mut() {
                    listed.list.finished();
                }
            }
        }
    }

    /// 찾은 항목을 목록과 화면에 더한다.
    fn add_results(&self, results: &IResultsFolder, items: &[ItemId]) {
        let found = items
            .iter()
            .filter_map(|id| Some((listed_path(id)?, id.clone())))
            .collect();
        let add = match self.link.listed.borrow_mut().as_mut() {
            Some(listed) => listed.list.arrived(found),
            None => return,
        };
        for pidl in add.iter().filter_map(|id| Pidl::from_item_id(id).ok()) {
            // SAFETY: 소유한 올바른 절대 PIDL (호출 동안 유효), 결과 PIDL 은 받지 않음.
            let _ = unsafe { results.AddIDList(pidl.as_ptr(), None) };
        }
    }

    /// 지금 보기가 이름 검색 결과면 그 폴더.
    fn results_folder(&self) -> Option<IResultsFolder> {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기와 그 폴더.
        unsafe {
            self.browser
                .GetCurrentView::<IFolderView2>()
                .and_then(|view| view.GetFolder::<IResultsFolder>())
                .ok()
        }
    }

    /// 검색 범위의 항목이 없어지거나 이름이 바뀌면 목록에서 뺀다. 생긴 항목은 [`Self::next_check`] 로 확인한 뒤 더한다.
    /// 반환 = 목록이 바뀜.
    pub(crate) fn update_results(&self, change: &ItemChange) -> bool {
        let gone = change.gone.as_ref().and_then(listed_path);
        let made = change.made.as_ref().and_then(listed_path);
        let removed = match self.link.listed.borrow_mut().as_mut() {
            Some(listed) if listed.watch.is_some() => {
                listed.list.changed(gone.as_deref(), made.as_deref())
            }
            _ => return false,
        };
        if removed.is_empty() {
            return false;
        }
        let Some(results) = self.results_folder() else {
            return false;
        };
        for pidl in removed.iter().filter_map(|id| Pidl::from_item_id(id).ok()) {
            // SAFETY: 더할 때와 같은 절대 PIDL (알림의 PIDL 은 셸이 거절, 실측). 목록에서만 빠진다.
            let _ = unsafe { results.RemoveIDList(pidl.as_ptr()) };
        }
        true
    }

    /// 새로 생긴 경로의 확인을 시작할 차례면 그 내용 (한 번에 1개).
    pub(crate) fn next_check(&self) -> Option<ResultsCheck> {
        let mut listed = self.link.listed.borrow_mut();
        let listed = listed.as_mut()?;
        Some(ResultsCheck {
            made: listed.list.next_check()?,
            id: listed.id,
            spec: listed.spec.clone(),
            cancel: listed.cancel.clone(),
        })
    }

    /// 확인 결과 도착 (`last` = 확인 끝). 반환 = 이 보기의 검색 것임.
    pub(crate) fn checked(&self, id: u64, items: &[ItemId], last: bool) -> bool {
        match self.link.listed.borrow_mut().as_mut() {
            Some(listed) if listed.id == id => {
                if last {
                    listed.list.finished();
                }
            }
            _ => return false,
        }
        if !items.is_empty()
            && let Some(results) = self.results_folder()
        {
            self.add_results(&results, items);
        }
        true
    }

    /// 다 찾은 결과의 정렬을 맞춘다 ([`Self::change_results`] 뒤 타이머에서). 반환 = 한 번 더 불러야 함.
    pub(crate) fn sort_results(&self) -> bool {
        let Some(sort) = self.link.sort_due.get() else {
            return false;
        };
        if !self.link.enum_done.get() {
            return true;
        }
        // SAFETY: 살아 있는 보기의 지금 폴더 보기.
        let Ok(view) = (unsafe { self.browser.GetCurrentView::<IFolderView2>() }) else {
            return false;
        };
        if !sorted_by_arrival(&view) {
            // 같은 화면에서 다시 찾았거나 찾는 동안 사용자가 정렬함: 셸은 같은 기준을 무시하므로 먼저 푼다.
            sort_by_arrival(&view);
            return true;
        }
        self.link.sort_due.set(None);
        if sort {
            apply_sort(&view, &self.link.wanted.borrow().sort);
        }
        false
    }

    /// 항목 선택 (`Effect::SelectItem`, BR-N-04): 지금 선택해 보고, 열거가 아직이면 끝날 때 다시 한다.
    pub(crate) fn select_item(&self, id: &ItemId) {
        let selected = self.try_select(id);
        if !selected || !self.link.enum_done.get() {
            *self.link.pending_select.borrow_mut() = Some(id.clone());
        }
    }

    fn try_select(&self, id: &ItemId) -> bool {
        let Ok(pidl) = Pidl::from_item_id(id) else {
            return false;
        };
        let flags =
            (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32;
        // SAFETY: 살아 있는 보기의 지금 폴더 보기, 소유한 절대 PIDL 의 마지막 구간 (상대 PIDL, 호출 동안 유효).
        unsafe {
            let Ok(view) = self.browser.GetCurrentView::<IShellView>() else {
                return false;
            };
            view.SelectItem(ILFindLastID(pidl.as_ptr()), flags).is_ok()
        }
    }

    /// 폴더 보기 열거 끝 (`EnumDone`): 기다리던 항목 선택을 다시 한다.
    pub(crate) fn enum_done(&self) {
        self.link.enum_done.set(true);
        let marks = self.link.marks.borrow_mut().take();
        if let Some(marks) = marks {
            self.apply_marks(&marks);
        }
        // 비워 두고 새로 고침을 기다리는 동안 온 이전 열거의 끝은 넘긴다.
        let refilled = self.link.refill.borrow_mut().take_if(|r| !r.emptied);
        if let Some(refill) = refilled {
            self.restore_refilled(refill);
        }
        let pending = self.link.pending_select.borrow_mut().take();
        if let Some(id) = pending {
            self.try_select(&id);
        }
        self.retry_pending_ops();
    }

    // ---------- U3 파일 조작 (계획 Step O13) ----------

    /// 선택 항목 (화면 순서, 절대 식별자). 보기가 아직 없으면 `None`, 선택 없음 = 빈 목록 (선택 공급
    /// `SelectionSource`, BR-O-02 · 41).
    pub(crate) fn selected_items(&self) -> Option<Vec<ItemId>> {
        let mut reader = self.read_selection()?;
        reader.step(None);
        Some(reader.into_items())
    }

    /// U4 (계획 Step C16): 선택 항목을 나눠 읽는 읽개 (화면 순서, [`SelectionReader::step`]). 보기가 아직 없으면
    /// `None`. 큰 선택 (Ctrl+A) 을 메시지 여러 개에 나눠 복사해 UI 스레드 50 ms (NFR-03) 를 지키려고 쓴다
    /// (`app/preview_ui.rs` `on_default_selection`).
    pub(crate) fn read_selection(&self) -> Option<SelectionReader> {
        // SAFETY: 살아 있는 보기의 지금 폴더 보기에서 선택 수와 선택 항목 배열을 얻는다 (배열은 읽개가 보관).
        unsafe {
            let view: IFolderView = self.browser.GetCurrentView().ok()?;
            if view.ItemCount(SVGIO_SELECTION).ok()? <= 0 {
                return Some(SelectionReader::default());
            }
            let array: IShellItemArray =
                match view.Items(_SVGIO(SVGIO_SELECTION.0 | SVGIO_FLAG_VIEWORDER.0)) {
                    Ok(array) => array,
                    Err(_) => view.cast::<IFolderView2>().ok()?.GetSelection(false).ok()?,
                };
            let count = array.GetCount().ok()?;
            Some(SelectionReader {
                array: Some(array),
                count,
                next: 0,
                items: Vec::with_capacity(count.min(SELECTION_RESERVE) as usize),
            })
        }
    }

    /// 조작 뒤 항목 선택 (`Effect::SelectItems`, BR-O-36): 첫 항목 = 다른 선택 해제 · 보이게 · 초점, 나머지 =
    /// 선택 추가. 보기에 아직 없는 항목은 [`PENDING_OPS_LIMIT`] 동안 다시 한다.
    pub(crate) fn select_items(&self, items: Vec<ItemId>) {
        *self.link.pending_ops.borrow_mut() = Some(PendingOps {
            items,
            first_done: false,
            edit: None,
            since: Instant::now(),
        });
        self.retry_pending_ops();
    }

    /// 이름 편집 시작 (`Effect::BeginRename` 기본 보기, BR-O-14 · 17): 보기에 포커스를 주고 `SVSI_EDIT` (이미
    /// 선택된 다른 항목은 그대로 = 여러 항목 이름 바꾸기는 Windows 기본). 같은 대기 중 선택이 있으면 그 뒤에.
    pub(crate) fn begin_rename(&self, item: ItemId) {
        self.focus();
        {
            let mut slot = self.link.pending_ops.borrow_mut();
            match slot.as_mut() {
                Some(pending) => {
                    pending.edit = Some(item);
                    pending.since = Instant::now();
                }
                None => {
                    *slot = Some(PendingOps {
                        items: Vec::new(),
                        first_done: true,
                        edit: Some(item),
                        since: Instant::now(),
                    });
                }
            }
        }
        self.retry_pending_ops();
    }

    /// 대기 중인 조작 뒤 선택 · 이름 편집을 다시 해 본다. 반환 = 아직 기다리는 것이 있는지. 기한
    /// ([`PENDING_OPS_LIMIT`]) 이 지나면 그만둔다 (Debug 로그).
    pub(crate) fn retry_pending_ops(&self) -> bool {
        let Some(mut pending) = self.link.pending_ops.borrow_mut().take() else {
            return false;
        };
        if pending.since.elapsed() > PENDING_OPS_LIMIT {
            log_debug!(
                "조작 뒤 선택 · 이름 편집을 그만둡니다: 항목 {}개가 {}초 안에 보기에 나타나지 않음",
                pending.items.len() + usize::from(pending.edit.is_some()),
                PENDING_OPS_LIMIT.as_secs()
            );
            return false;
        }
        // SAFETY: 살아 있는 보기의 지금 폴더 보기 (이 함수 안에서만 씀).
        let Ok(view) = (unsafe { self.browser.GetCurrentView::<IShellView>() }) else {
            *self.link.pending_ops.borrow_mut() = Some(pending);
            return true;
        };
        let first_flags =
            (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32;
        pending.items.retain(|id| {
            let flags = if pending.first_done {
                SVSI_SELECT.0 as u32
            } else {
                first_flags
            };
            let selected = select_in(&view, id, flags);
            if selected {
                pending.first_done = true;
            }
            !selected
        });
        if pending.items.is_empty()
            && let Some(edit) = pending.edit.clone()
        {
            // 편집 상자는 보기가 포커스를 가져야 열린다 (`begin_rename` 이 요청 때 1번 줌). 그 뒤 사용자가 포커스를
            // 옮겼으면 다시 빼앗지 않는다 (편집이 열리지 않을 수 있음).
            let flags = (SVSI_EDIT.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32;
            if select_in(&view, &edit, flags) {
                pending.edit = None;
            }
        }
        let waiting = !pending.items.is_empty() || pending.edit.is_some();
        if waiting {
            *self.link.pending_ops.borrow_mut() = Some(pending);
        }
        waiting
    }

    /// 이벤트 수신 해제 (보기 · 폴더 보기 이벤트, 필터, site). 두 번 불려도 실패만 무시한다.
    fn unadvise(&self) {
        self.link.disconnect();
        unregister_link(self.pane, self.serial);
        // SAFETY: 생성 때 받은 쿠키로 연결을 끊고, 필터 · site 참조를 놓게 한다.
        unsafe {
            let _ = self.browser.Unadvise(self.cookie);
            if let Ok(site) = self.browser.cast::<IFolderFilterSite>() {
                let _ = site.SetFilter(None);
            }
            if let Ok(with_site) = self.browser.cast::<IObjectWithSite>() {
                let _ = with_site.SetSite(None);
            }
        }
    }

    /// 정리: 이벤트 연결을 먼저 끊고 (보기가 수신 참조를 가짐) 보기를 없앤다.
    pub(crate) fn destroy(&self) {
        self.unadvise();
        // SAFETY: 살아 있는 보기를 없앤다 (두 번 불려도 실패만 돌려줌).
        let _ = unsafe { self.browser.Destroy() };
    }

    /// 교체된 보기 해제 (LC-17, BR-N-47): 이벤트 수신 해제 → 파괴 → 참조 해제, 단계별 시간. 다른 곳이 아직
    /// 참조를 가지면 참조 해제 시간은 0 (그쪽이 놓을 때 해제).
    pub(crate) fn release_timed(host: Rc<ExplorerHost>) -> ReleaseTiming {
        let started = Instant::now();
        host.unadvise();
        let unadvised = Instant::now();
        // SAFETY: 살아 있는 보기를 없앤다.
        let _ = unsafe { host.browser.Destroy() };
        let destroyed = Instant::now();
        drop(host);
        let released = Instant::now();
        ReleaseTiming {
            unadvise: unadvised - started,
            destroy: destroyed - unadvised,
            release: released - destroyed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::BarMark;

    #[test]
    fn a_scroll_mark_returns_to_the_same_place_or_the_same_share() {
        let bar = |at, last, page| BarMark {
            vertical: true,
            at,
            last,
            page,
        };
        let old = bar(123_456, 249_999, 739);
        assert_eq!(old.position_in(&bar(0, 249_999, 739)), 123_456);
        assert_eq!(
            old.position_in(&bar(0, 124_999, 739)),
            61_728,
            "항목이 절반"
        );
        assert_eq!(
            bar(900, 999, 100).position_in(&bar(0, 999, 400)),
            600,
            "창이 커짐"
        );
        assert!(!bar(0, 1054, 1055).scrolls());
        assert!(!bar(0, 0, 0).scrolls());
        assert_eq!(old.position_in(&bar(0, 0, 0)), 0);
    }
}
