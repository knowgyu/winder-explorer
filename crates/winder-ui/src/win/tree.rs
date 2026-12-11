//! 폴더 트리 (C-27 NavTree, BR-F-80 · 81 · 82, TV-03 · TV-07, U2 BR-N-41 ~ 44, AC-02-1 ~ 3).
//!
//! - `INameSpaceTreeControl` 을 주 창의 자식으로 만들고, 이벤트 수신 ([`TreeEvents`]) 을 루트 추가 전에
//!   연결한다 (`TreeAdvise` 먼저, 해제는 `TreeUnadvise`). 루트 = 즐겨찾기 (빠른 액세스) + 내 PC (펼침) 2개
//!   (BR-N-41, AC-02-1). 즐겨찾기는 작업 스레드에서 PIDL 을 얻어 첫 프레임 뒤 맨 앞에 넣는다
//! - 즐겨찾기 루트 (U2 N18 실측, 2026-12-08 이 PC): U1 의 `shell:::{679f85cb-...}` 는 Windows 11 에서 표시 이름이
//!   "홈" 인 Windows 홈 노드라 AC-02-1 ("홈" 없음) 에 어긋남. 같은 고정 · 자주 쓰는 폴더 목록을 주는 셸 폴더
//!   `{3936E9E4-...}` (Frequent Places Folder, 표시 이름 = Windows 문구) 로 바꿈
//! - 폴더만 (BR-N-41): 열거 = 폴더 (`SHCONTF_FOLDERS`), 파일 겸 폴더 (`SFGAO_STREAM`, zip 등) 는 항목
//!   거르개 ([`TreeFilter`]) 가 뺀다. 숨김 · 보호된 시스템 항목 = 표시 옵션 (BR-N-26), 바뀌면 루트를 다시 구성
//!   ([`NavTree::set_display`])
//! - 트리 → 보기 (BR-F-80): 클릭 · 키 입력 (`OnItemClick` · `OnKeyboardInput`) 시각을 기록하고, 선택 변경
//!   (`OnSelectionChanged`) 이 그 뒤 2초 안이면 사용자 선택으로 알린다 ([`crate::nav::SelectionGate`]).
//!   시작 직후 트리가 스스로 고르는 루트 선택은 입력이 없어 무시된다
//! - 보기 → 트리 따라가기 (BR-F-81 · BR-N-42, [`NavTree::follow`]): 위치가 내 PC 아래면 내 PC 부터 앞부분을
//!   차례로 찾고, 없으면 바로 위 노드를 펼쳐 (비동기) 펼침 · 항목 추가 이벤트 때 다시 찾는다. 마지막 노드를
//!   `SetItemState(NSTCIS_SELECTED)` (선택 이벤트가 생기지 않아 되돌이 이동 없음, S3 실측) + 보이게 스크롤.
//!   내 PC 아래가 아니면 선택 해제. 새 따라가기 · 사용자 트리 선택이 오면 이전 따라가기는 버린다 (세대)
//! - 펼치기는 비동기 (S6 실측 UI 정지 0 ms). 우클릭 메뉴는 트리가 클래식 메뉴를 띄우고, 만들기 전에 대기
//!   커서를 보인다 (`OnBeforeContextMenu`, NFR-03 예외)
//! - U3 파일 조작 (계획 Step O16 · O17 실측, 2026-12-08, BR-O-24 · 32 · 39): 컨트롤 기본 기능으로 우클릭 메뉴
//!   (클래식 전체 메뉴), 드래그 · 드롭 (트리 안 `SysTreeView32` 창에 OLE 드롭 대상이 이미 등록됨), F2 이름 편집
//!   (포커스 있는 트리에 F2 → 편집 컨트롤 생김) 이 모두 있어 Winder 메뉴 (C-14) · 드롭 대상 (C-15) · 파일 조작
//!   키를 연결하지 않는다. Winder 가 트리에서 처리하는 U3 키는 Ctrl+Z · Y (기본 보기 밖 실행 취소, BR-O-20) 뿐

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use winder_core::error::AppResult;
use winder_core::task::{ItemId, Location};
use winder_core::view::DisplayOptions;
use winder_shell::boundary::{ShellResultExt, guard, guard_callback};
use winder_shell::log_debug;
use winder_shell::pidl::Pidl;
#[cfg(debug_assertions)]
use winder_shell::probe::PanicSite;
use windows::Win32::Foundation::{E_NOTIMPL, HWND, LPARAM, S_FALSE, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::System::SystemServices::SFGAO_STREAM;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{
    FOLDERID_ComputerFolder, IContextMenu, ILIsEqual, INameSpaceTreeControl,
    INameSpaceTreeControlEvents, INameSpaceTreeControlEvents_Impl, IShellItem, IShellItemArray,
    IShellItemFilter, IShellItemFilter_Impl, NSTCGNI_CHILD, NSTCGNI_NEXT, NSTCIS_EXPANDED,
    NSTCIS_SELECTED, NSTCRS_EXPANDED, NSTCRS_VISIBLE, NSTCS_AUTOHSCROLL, NSTCS_FADEINOUTEXPANDOS,
    NSTCS_HASEXPANDOS, NSTCS_SHOWSELECTIONALWAYS, NSTCS_SINGLECLICKEXPAND, NSTCS_TABSTOP,
    NamespaceTreeControl, SHCONTF_FOLDERS, SHCONTF_INCLUDEHIDDEN, SHCONTF_INCLUDESUPERHIDDEN,
    SHGetIDListFromObject, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IDC_WAIT, IsChild, LoadCursorW, SetCursor,
};
use windows::core::{BOOL, ComObject, Error, GUID, Interface, PWSTR, Ref, implement, w};

use super::explorer::location_pidl;
use super::{Sender, UiEvent, place, rect_to_win};
use crate::geometry::Rect;
use crate::nav::{PathRelation, SelectionGate, path_relation};

/// 즐겨찾기 (빠른 액세스: 고정 · 자주 쓰는 폴더) 셸 폴더의 파싱 이름 (`shell:` 형식, `::{CLSID}` 만으로는
/// 바탕 화면이 받지 않음). Frequent Places Folder (Windows 11 "홈" 노드 `{679f85cb-...}` 가 아님, AC-02-1).
/// 작업 스레드에서만 해석한다 (BR-F-82).
pub(crate) const QUICK_ACCESS: &str = "shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}";

/// 트리 이벤트 수신 (`Send + Sync`: 판정기 · 우편함 · 원자값만 가진다).
#[implement(INameSpaceTreeControlEvents)]
pub(crate) struct TreeEvents {
    gate: Mutex<SelectionGate>,
    sender: Sender,
    /// 따라가기가 노드 펼침을 기다리는 중: 다음 펼침 끝 · 항목 추가 1회만 알린다 (알림 묶기).
    wake: AtomicBool,
}

impl TreeEvents {
    fn note_input(&self) {
        if let Ok(mut gate) = self.gate.lock() {
            gate.note_input(Instant::now());
        }
    }

    /// 트리 노드가 늘었을 수 있음 (펼침 끝 · 항목 추가): 따라가기가 기다리면 1회 알린다.
    fn tree_changed(&self) {
        if self.wake.swap(false, Ordering::SeqCst) {
            self.sender.send(UiEvent::TreeExpanded);
        }
    }
}

/// 트리 항목 거르개 (BR-N-41): 파일 겸 폴더 (`SFGAO_STREAM`, zip 등) 제외, 하위 열거 플래그 = 표시 옵션.
#[implement(IShellItemFilter)]
pub(crate) struct TreeFilter {
    flags: AtomicU32,
}

impl IShellItemFilter_Impl for TreeFilter_Impl {
    fn IncludeItem(&self, psi: Ref<IShellItem>) -> windows::core::Result<()> {
        guard_callback("IShellItemFilter::IncludeItem", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::TreeFilter);
            let Ok(item) = psi.ok() else {
                return Ok(());
            };
            // SAFETY: 트리가 넘긴 살아 있는 셸 항목의 속성 (파일 시스템 항목은 디스크를 읽지 않는 값).
            match unsafe { item.GetAttributes(SFGAO_STREAM) } {
                Ok(found) if found.0 & SFGAO_STREAM.0 != 0 => Err(not_handled()),
                _ => Ok(()),
            }
        })
    }

    fn GetEnumFlagsForItem(&self, _psi: Ref<IShellItem>) -> windows::core::Result<u32> {
        Ok(self.flags.load(Ordering::SeqCst))
    }
}

/// 표시 옵션 → 트리 열거 플래그 (폴더만, 숨김 · 보호된 시스템 = 표시 옵션, BR-N-41).
fn enum_flags(display: DisplayOptions) -> u32 {
    let mut flags = SHCONTF_FOLDERS.0;
    if display.show_hidden {
        flags |= SHCONTF_INCLUDEHIDDEN.0;
    }
    if display.show_protected_os {
        flags |= SHCONTF_INCLUDESUPERHIDDEN.0;
    }
    flags as u32
}

/// 따라가기 대상 (BR-N-42).
enum FollowTarget {
    /// 드라이브 경로 (`X:\...`): 내 PC 부터 이 경로로 이어지는 자식 노드를 차례로.
    Path(String),
    /// 경로 없는 내 PC 아래 위치: 내 PC 다음부터의 앞부분 PIDL (빈 목록 = 내 PC 자체).
    Chain(Vec<ItemId>),
}

/// 진행 중인 따라가기 (BR-N-42).
struct Follow {
    target: FollowTarget,
    /// 지금까지 찾은 가장 깊은 노드 (처음 = 내 PC).
    node: IShellItem,
    /// 찾은 단계 수 (내 PC = 1).
    depth: usize,
    /// `node` 를 펼쳐 놓고 자식을 기다리는 중.
    expanding: bool,
    /// 시작 시각 (오래 기다리면 그만둠).
    started: Instant,
    /// 마지막 펼침 요청 시각.
    expand_at: Instant,
}

/// 펼침 요청 뒤 노드가 펼침 상태가 되기를 기다리는 시간 (그 뒤에도 아니면 트리가 요청을 받지 않은 것).
const EXPAND_GRACE: std::time::Duration = std::time::Duration::from_secs(1);

/// 따라가기 최대 대기 (느린 펼침 · 끝내 나타나지 않는 노드, 그 뒤는 선택 해제 상태로 둔다).
const FOLLOW_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// 따라가기 한 걸음의 결과.
enum Step {
    /// 지금 노드가 대상.
    Arrived,
    /// 다음 노드.
    Found(IShellItem),
    /// 다음 노드가 아직 트리에 없음.
    Missing,
}

/// 드라이브 경로 (`X:\`) 인지.
fn is_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

/// "처리 안 함, 기본 처리" (클릭 · 키 이벤트 응답, SDK 예제 값).
fn not_handled() -> Error {
    Error::from_hresult(S_FALSE)
}

fn not_implemented() -> Error {
    Error::from_hresult(E_NOTIMPL)
}

fn clear_out(ppv: *mut *mut c_void) {
    if !ppv.is_null() {
        // SAFETY: 트리가 넘긴 out 포인터 (null 이 아님을 확인), 인터페이스를 돌려주지 않는다.
        unsafe { *ppv = std::ptr::null_mut() };
    }
}

impl INameSpaceTreeControlEvents_Impl for TreeEvents_Impl {
    fn OnItemClick(
        &self,
        _psi: Ref<IShellItem>,
        _nstcehittest: u32,
        _nstceclicktype: u32,
    ) -> windows::core::Result<()> {
        self.note_input();
        Err(not_handled())
    }
    fn OnPropertyItemCommit(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Err(not_handled())
    }
    fn OnItemStateChanging(
        &self,
        _psi: Ref<IShellItem>,
        _nstcismask: u32,
        _nstcisstate: u32,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnItemStateChanged(
        &self,
        _psi: Ref<IShellItem>,
        _nstcismask: u32,
        _nstcisstate: u32,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnSelectionChanged(
        &self,
        _psiaselection: Ref<IShellItemArray>,
    ) -> windows::core::Result<()> {
        guard_callback("OnSelectionChanged", || {
            let user = self
                .gate
                .lock()
                .map(|gate| gate.accepts(Instant::now()))
                .unwrap_or(false);
            self.sender.send(UiEvent::TreeSelection { user });
            Ok(())
        })
    }
    fn OnKeyboardInput(
        &self,
        _umsg: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> windows::core::Result<()> {
        self.note_input();
        Err(not_handled())
    }
    fn OnBeforeExpand(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnAfterExpand(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        guard_callback("OnAfterExpand", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::TreeExpanded);
            self.tree_changed();
            Ok(())
        })
    }
    fn OnBeginLabelEdit(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnEndLabelEdit(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnGetToolTip(
        &self,
        _psi: Ref<IShellItem>,
        _psztip: PWSTR,
        _cchtip: i32,
    ) -> windows::core::Result<()> {
        Err(not_implemented())
    }
    fn OnBeforeItemDelete(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Err(not_implemented())
    }
    fn OnItemAdded(&self, _psi: Ref<IShellItem>, _fisroot: BOOL) -> windows::core::Result<()> {
        guard_callback("OnItemAdded", || {
            #[cfg(debug_assertions)]
            super::probe::fire_callback_panic(PanicSite::TreeItemAdded);
            self.tree_changed();
            Err(not_implemented())
        })
    }
    fn OnItemDeleted(&self, _psi: Ref<IShellItem>, _fisroot: BOOL) -> windows::core::Result<()> {
        Err(not_implemented())
    }
    fn OnBeforeContextMenu(
        &self,
        _psi: Ref<IShellItem>,
        _riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        clear_out(ppv);
        // 트리가 클래식 메뉴를 만들기 전 (타사 확장 코드 포함, NFR-03 예외): 대기 커서.
        // SAFETY: 시스템 커서를 이 (UI) 스레드 커서로 지정한다. 메뉴가 뜨면 시스템이 되돌린다.
        unsafe {
            if let Ok(wait) = LoadCursorW(None, IDC_WAIT) {
                SetCursor(Some(wait));
            }
        }
        Err(not_implemented())
    }
    fn OnAfterContextMenu(
        &self,
        _psi: Ref<IShellItem>,
        _pcmin: Ref<IContextMenu>,
        _riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        clear_out(ppv);
        Err(not_implemented())
    }
    fn OnBeforeStateImageChange(&self, _psi: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnGetDefaultIconIndex(
        &self,
        _psi: Ref<IShellItem>,
        _pidefaulticon: *mut i32,
        _piopenicon: *mut i32,
    ) -> windows::core::Result<()> {
        Err(not_implemented())
    }
}

/// 폴더 트리.
pub(crate) struct NavTree {
    tree: INameSpaceTreeControl,
    cookie: u32,
    hwnd: HWND,
    events: ComObject<TreeEvents>,
    filter: ComObject<TreeFilter>,
    /// 내 PC 셸 항목 · PIDL (루트, 따라가기 시작점).
    this_pc: (IShellItem, ItemId),
    /// 즐겨찾기 루트 위치 (첫 프레임 뒤 해석, 루트 다시 구성 때 재사용).
    quick_access: RefCell<Option<Location>>,
    /// 루트를 구성한 표시 옵션.
    display: Cell<DisplayOptions>,
    /// 진행 중인 따라가기.
    follow: RefCell<Option<Follow>>,
    /// 따라가기가 자동으로 펼친 노드 (펼친 순서, U9 FR-36: 다른 곳으로 가면 다시 접음).
    auto_expanded: RefCell<Vec<IShellItem>>,
    /// 따라가기 켜짐 (U9 FR-36 설정).
    follow_enabled: Cell<bool>,
    /// 고정 폴더 루트 (U9 FR-39, 맨 앞): 설정의 경로 목록 · 해석된 위치.
    pins: RefCell<(Vec<String>, Vec<Location>)>,
    /// 트리에 넣은 고정 루트 수 (즐겨찾기는 그 뒤에 넣음).
    pin_roots: Cell<usize>,
}

impl NavTree {
    /// 만들고 내 PC 루트를 펼쳐 넣는다 (열거 = 폴더만 + `display`). 실패 = 폴더 트리 생성 실패 (BR-F-05).
    pub(crate) fn create(
        parent: HWND,
        rect: Rect,
        sender: Sender,
        display: DisplayOptions,
    ) -> AppResult<Self> {
        guard("폴더 트리 만들기", || {
            // SAFETY: 등록된 셸 COM 클래스를 이 STA (UI 스레드) 에서 만든다.
            let tree: INameSpaceTreeControl =
                unsafe { CoCreateInstance(&NamespaceTreeControl, None, CLSCTX_INPROC_SERVER) }
                    .or_shell("폴더 트리 (INameSpaceTreeControl) 만들기")?;
            let style = (NSTCS_HASEXPANDOS.0
                | NSTCS_FADEINOUTEXPANDOS.0
                | NSTCS_AUTOHSCROLL.0
                | NSTCS_SHOWSELECTIONALWAYS.0
                | NSTCS_SINGLECLICKEXPAND.0
                | NSTCS_TABSTOP.0) as u32;
            // SAFETY: 부모 = 살아 있는 주 창, 사각형은 지역 변수, 문서화된 스타일.
            unsafe { tree.Initialize(parent, &rect_to_win(rect), style) }
                .or_shell("폴더 트리 초기화")?;
            let events = ComObject::new(TreeEvents {
                gate: Mutex::new(SelectionGate::default()),
                sender,
                wake: AtomicBool::new(false),
            });
            let sink: INameSpaceTreeControlEvents = events.to_interface();
            // SAFETY: 살아 있는 트리와 이벤트 수신 인터페이스 (트리가 참조를 가진다).
            let cookie = unsafe { tree.TreeAdvise(&sink) }.or_shell("폴더 트리 이벤트 연결")?;
            let unadvise = |error| {
                // SAFETY: 방금 받은 쿠키로 연결을 끊는다.
                let _ = unsafe { tree.TreeUnadvise(cookie) };
                error
            };
            let this_pc = this_pc_item().map_err(unadvise)?;
            let filter = ComObject::new(TreeFilter {
                flags: AtomicU32::new(enum_flags(display)),
            });
            let hwnd = append_root(&tree, &this_pc.0, &filter, true)
                .and_then(|()| {
                    // SAFETY: 살아 있는 트리 컨트롤의 창 (IOleWindow) 을 묻는다.
                    unsafe { tree.cast::<IOleWindow>().and_then(|w| w.GetWindow()) }
                        .or_shell("폴더 트리 창 찾기")
                })
                .map_err(unadvise)?;
            Ok(Self {
                tree,
                cookie,
                hwnd,
                events,
                filter,
                this_pc,
                quick_access: RefCell::new(None),
                display: Cell::new(display),
                follow: RefCell::new(None),
                auto_expanded: RefCell::new(Vec::new()),
                follow_enabled: Cell::new(true),
                pins: RefCell::new((Vec::new(), Vec::new())),
                pin_roots: Cell::new(0),
            })
        })
    }

    /// 위치 · 크기.
    pub(crate) fn set_rect(&self, rect: Rect) {
        place(self.hwnd, rect);
        // U9 FR-37: 숨김 (폭 0) = 창도 숨겨 Tab · 포커스가 가지 않게.
        super::set_visible(self.hwnd, !rect.is_empty());
    }

    /// 따라가기 켜기 · 끄기 (U9 FR-36). 끄면 진행 중 따라가기를 버리고 트리는 그대로 둔다.
    pub(crate) fn set_follow_enabled(&self, enabled: bool) {
        self.follow_enabled.set(enabled);
        if !enabled {
            self.cancel_follow();
        }
    }

    /// 고정 폴더 루트 바꾸기 (U9 FR-39). 반환 = 바뀌었는지 (호출 측이 현재 위치를 다시 따라감).
    pub(crate) fn set_pins(&self, pins: &[String], roots: Vec<Location>) -> bool {
        if self.pins.borrow().0.as_slice() == pins {
            return false;
        }
        *self.pins.borrow_mut() = (pins.to_vec(), roots);
        self.rebuild_roots();
        true
    }

    /// 즐겨찾기 루트를 맨 앞에 넣는다 (펼치지 않음: 고정 항목에 응답 없는 네트워크 폴더가 있어도 시작에 영향
    /// 없게). 루트 다시 구성 때 쓰려고 위치를 기억한다.
    pub(crate) fn insert_first_root(&self, location: &Location) -> AppResult<()> {
        *self.quick_access.borrow_mut() = Some(location.clone());
        let item = location_pidl(location)?.shell_item()?;
        let flags = self.filter.flags.load(Ordering::SeqCst);
        let filter: IShellItemFilter = self.filter.to_interface();
        // SAFETY: 살아 있는 트리, 셸 항목, 문서화된 플래그, 항목 거르개.
        unsafe {
            self.tree.InsertRoot(
                self.pin_roots.get() as i32,
                &item,
                flags,
                NSTCRS_VISIBLE.0 as u32,
                &filter,
            )
        }
        .or_shell("폴더 트리 루트 (즐겨찾기) 넣기")?;
        log_debug!(
            "폴더 트리 루트: '{}' + '{}'",
            item_name(&item),
            item_name(&self.this_pc.0)
        );
        Ok(())
    }

    /// 표시 옵션이 바뀌었으면 루트를 다시 구성한다 (BR-N-41 · 26). 반환 = 다시 구성했는지 (호출 측이 현재
    /// 위치를 다시 따라감).
    pub(crate) fn set_display(&self, display: DisplayOptions) -> bool {
        if self.display.get() == display {
            return false;
        }
        self.display.set(display);
        self.filter
            .flags
            .store(enum_flags(display), Ordering::SeqCst);
        self.rebuild_roots();
        true
    }

    /// 루트 다시 구성: [고정 폴더 ...] [즐겨찾기] [내 PC (펼침)] (U9 FR-38 · 39).
    fn rebuild_roots(&self) {
        self.follow.borrow_mut().take();
        self.auto_expanded.borrow_mut().clear();
        self.pin_roots.set(0);
        // SAFETY: 살아 있는 트리의 루트를 모두 뺀다.
        if let Err(error) = unsafe { self.tree.RemoveAllRoots() } {
            log_debug!("폴더 트리 루트 빼기 실패: {error}");
        }
        let quick = self.quick_access.borrow().clone();
        if let Err(error) = append_root(&self.tree, &self.this_pc.0, &self.filter, true) {
            log_debug!("폴더 트리 루트 (내 PC) 다시 넣기 실패: {error}");
        }
        if let Some(quick) = quick
            && let Err(error) = self.insert_first_root(&quick)
        {
            log_debug!("폴더 트리 루트 (즐겨찾기) 다시 넣기 실패: {error}");
        }
        let roots = self.pins.borrow().1.clone();
        for location in &roots {
            self.insert_pin(location);
        }
    }

    /// 고정 폴더 1개를 고정 루트 끝에 넣는다 (위치는 작업 스레드가 해석, U9 K-U9-02 경로 해석은 UI 밖).
    fn insert_pin(&self, location: &Location) {
        let item = match location_pidl(location).and_then(|p| p.shell_item()) {
            Ok(item) => item,
            Err(error) => {
                log_debug!("고정 폴더 항목을 만들지 못함: {error}");
                return;
            }
        };
        let flags = self.filter.flags.load(Ordering::SeqCst);
        let filter: IShellItemFilter = self.filter.to_interface();
        let index = self.pin_roots.get() as i32;
        // SAFETY: 살아 있는 트리, 셸 항목, 문서화된 플래그, 항목 거르개.
        let inserted = unsafe {
            self.tree
                .InsertRoot(index, &item, flags, NSTCRS_VISIBLE.0 as u32, &filter)
        };
        match inserted {
            Ok(()) => self.pin_roots.set(self.pin_roots.get() + 1),
            Err(error) => log_debug!("고정 폴더 루트 넣기 실패: {error}"),
        }
    }
    /// 새 따라가기 대상의 조상이 아닌, 따라가기가 펼친 노드를 깊은 것부터 접는다 (U9 FR-36).
    fn collapse_unrelated(&self, target: Option<&FollowTarget>) {
        let nodes = self.auto_expanded.borrow().clone();
        if nodes.is_empty() {
            return;
        }
        let keep = |node: &IShellItem| match target {
            Some(FollowTarget::Path(target)) => item_path(node)
                .is_some_and(|p| path_relation(&p, target) != PathRelation::Unrelated),
            Some(FollowTarget::Chain(chain)) => item_id(node).is_some_and(|id| chain.contains(&id)),
            None => false,
        };
        let collapse = winder_core::sidebar::nodes_to_collapse(&nodes, keep);
        let state = NSTCIS_EXPANDED.0 as u32;
        for index in &collapse {
            // SAFETY: 살아 있는 트리, 우리가 펼친 노드 (없어졌으면 오류 무시).
            let _ = unsafe { self.tree.SetItemState(&nodes[*index], state, 0) };
        }
        let mut kept = self.auto_expanded.borrow_mut();
        *kept = nodes
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !collapse.contains(i))
            .map(|(_, n)| n)
            .collect();
    }

    /// 지금 선택 항목 → 위치 (PIDL + 표시 이름).
    pub(crate) fn selected_location(&self) -> Option<Location> {
        // SAFETY: 살아 있는 트리에서 선택 목록의 첫 항목을 얻는다.
        let item: IShellItem = unsafe {
            let items = self.tree.GetSelectedItems().ok()?;
            if items.GetCount().ok()? == 0 {
                return None;
            }
            items.GetItemAt(0).ok()?
        };
        Some(Location::Item {
            id: item_id(&item)?,
            name: item_name(&item),
        })
    }

    /// 보기 → 트리 따라가기 시작 (`Effect::SyncTree`, BR-N-42). `None` · 내 PC 아래가 아닌 위치 = 선택 해제.
    /// 이전 따라가기는 버린다.
    pub(crate) fn follow(&self, location: Option<&Location>) {
        self.cancel_follow();
        if !self.follow_enabled.get() {
            return;
        }
        let target = location.and_then(|location| self.target_of(location));
        self.collapse_unrelated(target.as_ref());
        match target {
            Some(target) => {
                *self.follow.borrow_mut() = Some(Follow {
                    target,
                    node: self.this_pc.0.clone(),
                    depth: 1,
                    expanding: false,
                    started: Instant::now(),
                    expand_at: Instant::now(),
                });
                self.advance();
            }
            None => {
                log_debug!("트리 따라가기: 내 PC 아래가 아닌 위치라 선택 해제");
                self.clear_selection();
            }
        }
    }

    /// 트리 노드가 늘었을 수 있음 (펼침 끝 · 항목 추가 이벤트 [`UiEvent::TreeExpanded`], 또는 기다리는 동안
    /// 화면 계층의 재시도 타이머): 따라가기를 이어 간다. 너무 오래 기다렸으면 그만둔다 (선택 해제 상태).
    pub(crate) fn tree_changed(&self) {
        let timed_out = match self.follow.borrow().as_ref() {
            None => return,
            Some(follow) => follow.started.elapsed() > FOLLOW_TIMEOUT,
        };
        if timed_out {
            log_debug!("트리 따라가기: 노드가 나타나지 않아 그만둠 (선택 해제)");
            self.cancel_follow();
            return;
        }
        self.advance();
    }

    /// 따라가기가 노드 펼침을 기다리는 중인지 (화면 계층이 재시도 타이머를 켠다).
    pub(crate) fn waiting(&self) -> bool {
        self.follow.borrow().as_ref().is_some_and(|f| f.expanding)
    }

    /// 사용자가 트리에서 고름 · 새 따라가기: 진행 중인 따라가기를 버린다 (BR-N-42 · 44).
    pub(crate) fn cancel_follow(&self) {
        self.follow.borrow_mut().take();
        self.events.wake.store(false, Ordering::SeqCst);
    }

    /// 따라가기 중인지 (상태 요약용).
    pub(crate) fn following(&self) -> bool {
        self.follow.borrow().is_some()
    }

    /// 따라갈 대상. 드라이브 경로가 있으면 경로로 (사용자 폴더 아래 위치는 셸이 바탕 화면 → 사용자 폴더
    /// 쪽 PIDL 을 주므로 PIDL 앞부분으로는 내 PC 아래인지 알 수 없음, N18 실측), 없으면 PIDL 앞부분이 내 PC 로
    /// 시작할 때만. 그 밖 = `None` (선택 해제).
    fn target_of(&self, location: &Location) -> Option<FollowTarget> {
        let id = match location {
            Location::ThisPc => return Some(FollowTarget::Chain(Vec::new())),
            Location::Item { id, .. } => id,
        };
        let pidl = Pidl::from_item_id(id).ok()?;
        if let Some(path) = pidl.file_system_path().filter(|p| is_drive_path(p)) {
            return Some(FollowTarget::Path(path));
        }
        let chain = id.prefixes()?;
        let first = Pidl::from_item_id(chain.first()?).ok()?;
        let ours = Pidl::from_item_id(&self.this_pc.1).ok()?;
        // 바이트가 달라도 같은 항목일 수 있어 셸 비교 (루트 항목, 메모리 안 비교).
        // SAFETY: 두 PIDL 모두 이 호출 동안 유효한 소유 복사본.
        let same = unsafe { ILIsEqual(first.as_ptr(), ours.as_ptr()) }.as_bool();
        same.then(|| FollowTarget::Chain(chain.into_iter().skip(1).collect()))
    }

    /// 따라가기 한 걸음씩: 지금 노드 아래에서 다음 노드를 찾고, 없으면 지금 노드를 펼쳐 놓고 (비동기) 노드가
    /// 늘 때 다시 찾는다. 끝까지 찾으면 그 노드 선택 · 보이게 스크롤 (선택 이벤트 없음, BR-F-81).
    fn advance(&self) {
        loop {
            let step = {
                let follow = self.follow.borrow();
                let Some(follow) = follow.as_ref() else {
                    return;
                };
                let next = match &follow.target {
                    FollowTarget::Path(target) => {
                        match item_path(&follow.node).map(|p| path_relation(&p, target)) {
                            Some(PathRelation::Same) => Step::Arrived,
                            _ => self
                                .find_child(&follow.node, |child| {
                                    item_path(child).is_some_and(|p| {
                                        path_relation(&p, target) != PathRelation::Unrelated
                                    })
                                })
                                .map_or(Step::Missing, Step::Found),
                        }
                    }
                    FollowTarget::Chain(chain) => match chain.get(follow.depth - 1) {
                        None => Step::Arrived,
                        Some(id) => shell_item_of(id)
                            .filter(|item| self.has_node(item))
                            .map_or(Step::Missing, Step::Found),
                    },
                };
                (next, follow.node.clone(), follow.depth, follow.expanding)
            };
            let (next, node, depth, expanding) = step;
            match next {
                Step::Arrived => {
                    self.follow.borrow_mut().take();
                    self.select(&node);
                    log_debug!(
                        "트리 따라가기 끝: '{}' 선택 ({depth}단계)",
                        item_name(&node)
                    );
                    return;
                }
                Step::Found(child) => {
                    if let Some(follow) = self.follow.borrow_mut().as_mut() {
                        follow.node = child;
                        follow.depth += 1;
                        follow.expanding = false;
                    }
                }
                Step::Missing if expanding => {
                    // 펼침을 기다리는 중. 트리가 펼침 요청을 받지 않은 노드 (자식이 아주 많은 폴더: System32 ·
                    // Temp 등, N18 실측) 는 잠시 뒤 그만두고 선택 해제로 둔다 (UI 스레드에서 강제로 펼치면 수백 ms
                    // 멈춤, NFR-03).
                    let state = NSTCIS_EXPANDED.0 as u32;
                    // SAFETY: 살아 있는 트리, 셸 항목, 문서화된 상태 값.
                    let expanded = unsafe { self.tree.GetItemState(&node, state) }
                        .is_ok_and(|now| now & state != 0);
                    let refused = !expanded
                        && self
                            .follow
                            .borrow()
                            .as_ref()
                            .is_some_and(|f| f.expand_at.elapsed() > EXPAND_GRACE);
                    if refused {
                        log_debug!(
                            "트리 따라가기: '{}' 를 펼치지 않아 선택 해제로 둠",
                            item_name(&node)
                        );
                        self.cancel_follow();
                    } else {
                        self.events.wake.store(true, Ordering::SeqCst);
                    }
                    return;
                }
                Step::Missing => {
                    // 아직 트리에 없음: 지금 노드를 펼쳐 놓고 기다린다 (그 사이 선택 해제).
                    self.clear_selection();
                    if let Some(follow) = self.follow.borrow_mut().as_mut() {
                        follow.expanding = true;
                        follow.expand_at = Instant::now();
                    }
                    self.events.wake.store(true, Ordering::SeqCst);
                    let state = NSTCIS_EXPANDED.0 as u32;
                    // SAFETY: 살아 있는 트리, 셸 항목 (보이는 노드만 펼쳐짐, N18 실측), 문서화된 상태 값 (펼침은 비동기).
                    let _ = unsafe { self.tree.EnsureItemVisible(&node) };
                    // SAFETY: 위와 같음.
                    match unsafe { self.tree.SetItemState(&node, state, state) } {
                        Ok(()) => self.auto_expanded.borrow_mut().push(node.clone()),
                        Err(error) => {
                            log_debug!("트리 따라가기: 노드를 펼치지 못해 선택 해제 ({error})");
                            self.cancel_follow();
                        }
                    }
                    return;
                }
            }
        }
    }

    /// `node` 의 (이미 트리에 있는) 자식 중 `wanted` 를 만족하는 첫 노드.
    fn find_child(
        &self,
        node: &IShellItem,
        wanted: impl Fn(&IShellItem) -> bool,
    ) -> Option<IShellItem> {
        // SAFETY: 살아 있는 트리에서 노드의 첫 자식 · 다음 형제를 차례로 얻는다 (없으면 오류).
        let mut child = unsafe { self.tree.GetNextItem(node, NSTCGNI_CHILD) }.ok();
        while let Some(item) = child {
            if wanted(&item) {
                return Some(item);
            }
            // SAFETY: 위와 같음.
            child = unsafe { self.tree.GetNextItem(&item, NSTCGNI_NEXT) }.ok();
        }
        None
    }

    /// 트리에 이 항목 노드가 있는지.
    fn has_node(&self, item: &IShellItem) -> bool {
        // SAFETY: 살아 있는 트리, 셸 항목 (없는 노드면 오류).
        unsafe { self.tree.GetItemState(item, NSTCIS_SELECTED.0 as u32) }.is_ok()
    }

    /// 노드 선택 · 보이게 스크롤 (선택 이벤트 없음, BR-F-81).
    fn select(&self, item: &IShellItem) {
        let state = NSTCIS_SELECTED.0 as u32;
        // SAFETY: 살아 있는 트리, 셸 항목, 문서화된 상태 값.
        if let Err(error) = unsafe { self.tree.SetItemState(item, state, state) } {
            log_debug!("트리 선택 동기화 실패: {error}");
            self.clear_selection();
            return;
        }
        // SAFETY: 같은 항목이 보이도록 스크롤 (실패는 무시).
        let _ = unsafe { self.tree.EnsureItemVisible(item) };
    }

    /// 선택 해제 (BR-N-42: 내 PC 아래가 아닌 위치 · 트리에서 찾지 못한 위치).
    fn clear_selection(&self) {
        // SAFETY: 살아 있는 트리의 선택 항목마다 선택 상태를 끈다.
        unsafe {
            let Ok(items) = self.tree.GetSelectedItems() else {
                return;
            };
            let count = items.GetCount().unwrap_or(0);
            for index in 0..count {
                if let Ok(item) = items.GetItemAt(index) {
                    let _ = self.tree.SetItemState(&item, NSTCIS_SELECTED.0 as u32, 0);
                }
            }
        }
    }

    /// 키보드 포커스를 트리 목록으로.
    pub(crate) fn focus(&self) -> bool {
        // SAFETY: 트리 컨트롤 창 안의 목록 창을 찾아 포커스를 준다 (없으면 컨트롤 창).
        unsafe {
            let inner = FindWindowExW(Some(self.hwnd), None, w!("SysTreeView32"), None)
                .unwrap_or(self.hwnd);
            SetFocus(Some(inner)).is_ok()
        }
    }

    /// `hwnd` 가 트리 창이거나 그 자손인지.
    /// 키보드 포커스가 트리 안에 있는지 (U9: 숨기기 전 포커스 옮김).
    pub(crate) fn has_focus(&self) -> bool {
        // SAFETY: 포커스 창 조회 (UI 스레드).
        let focus = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
        !focus.is_invalid() && self.contains(focus)
    }

    pub(crate) fn contains(&self, hwnd: HWND) -> bool {
        // SAFETY: 창 핸들 값만 비교한다.
        self.hwnd == hwnd || unsafe { IsChild(self.hwnd, hwnd) }.as_bool()
    }

    /// 정리 (트리가 수신 참조를 가지므로 먼저 연결을 끊는다).
    pub(crate) fn destroy(&self) {
        self.cancel_follow();
        // SAFETY: 생성 때 받은 쿠키 (두 번 불려도 실패만 돌려줌).
        let _ = unsafe { self.tree.TreeUnadvise(self.cookie) };
    }
}

/// 루트 1개를 끝에 넣는다 (`expanded` = 펼친 채).
fn append_root(
    tree: &INameSpaceTreeControl,
    item: &IShellItem,
    filter: &ComObject<TreeFilter>,
    expanded: bool,
) -> AppResult<()> {
    let style = if expanded {
        NSTCRS_EXPANDED.0
    } else {
        NSTCRS_VISIBLE.0
    } as u32;
    let flags = filter.flags.load(Ordering::SeqCst);
    let filter: IShellItemFilter = filter.to_interface();
    // SAFETY: 살아 있는 트리, 셸 항목, 문서화된 열거 · 루트 플래그, 항목 거르개.
    unsafe { tree.AppendRoot(item, flags, style, &filter) }.or_shell("폴더 트리 루트 (내 PC) 넣기")
}

/// 내 PC 셸 항목과 PIDL.
fn this_pc_item() -> AppResult<(IShellItem, ItemId)> {
    let pidl = Pidl::known_folder(&FOLDERID_ComputerFolder)?;
    Ok((pidl.shell_item()?, pidl.to_item_id()))
}

/// PIDL → 셸 항목 (모양이 틀리면 `None`).
fn shell_item_of(id: &ItemId) -> Option<IShellItem> {
    Pidl::from_item_id(id).and_then(|p| p.shell_item()).ok()
}

/// 셸 항목 → PIDL.
fn item_id(item: &IShellItem) -> Option<ItemId> {
    // SAFETY: 살아 있는 셸 항목에서 PIDL 을 얻는다 (CoTaskMemAlloc, Pidl 이 해제).
    let raw = unsafe { SHGetIDListFromObject(item) }.ok()?;
    // SAFETY: 위 함수가 돌려준 절대 PIDL 의 소유권을 받는다.
    let pidl = unsafe { Pidl::from_raw(raw) }?;
    Some(pidl.to_item_id())
}

/// 셸 항목의 파일 시스템 경로 (가상 항목이면 `None`).
fn item_path(item: &IShellItem) -> Option<String> {
    // SAFETY: 살아 있는 셸 항목, 돌려받은 CoTaskMemAlloc 문자열은 읽은 뒤 해제한다.
    unsafe {
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        path.filter(|p| !p.is_empty())
    }
}

/// 셸 항목 표시 이름 (실패하면 빈 문자열).
fn item_name(item: &IShellItem) -> String {
    // SAFETY: 살아 있는 셸 항목, 돌려받은 CoTaskMemAlloc 문자열은 읽은 뒤 해제한다.
    unsafe {
        let Ok(raw) = item.GetDisplayName(SIGDN_NORMALDISPLAY) else {
            return String::new();
        };
        let name = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        name
    }
}
