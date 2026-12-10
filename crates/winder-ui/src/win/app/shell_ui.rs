//! Winder 화면 셸 연결 (트랙 C2, 계획 Step O16 ~ O18): 화면 메뉴 · 앱 처리 동사 · 이름 편집 상자 · 드래그 ·
//! 드롭 · 실행 취소 경로 · 숨긴 기본 보기.
//!
//! 계획 Step O12 (C0) 가 주 창 (`win/app.rs` 파일 끝 절 "U3 (계획 Step O12)") 의 연결 줄과 이 파일의 함수
//! 시그니처 · 빈 몸통을 고정했다. 트랙 C2 는 `win/app.rs` 를 고치지 않고 이 파일 (과 소유 파일 `column.rs` ·
//! `tree.rs` · `address.rs` · `keys.rs` · `crumbs.rs` · `undo_view.rs`) 만 채운다. 시그니처를 바꿔야 하면 멈추고
//! Phase E 병합 목록에 적는다.
//!
//! 키 경로 (C0 연결): 포커스 창 → [`focus_of`] (C2 가 `keys::Focus` 에 `Column` · `NameEdit` 변형을 더하고
//! `keys::context` 로 `KeyContext::Column` · `NameEdit` 에 잇는다) → 단축키 표 → [`key_action`] (Undo · Redo ·
//! `FileKey` → `UndoRequested` · `FileOpRequested` 등, 선택 = [`selection`]) → 처리 안 하면 U2 `action_command`.
//! `win/app.rs` 의 `Focus` match 는 모두 와일드카드 갈래가 있어 변형을 더해도 고칠 곳이 없다.
//!
//! 실측 결과 (계획 Step O16 ~ O18, 2026-12-08): 실행 취소 = 셸 명령 (`undo_view` 머리말, `NON_VIEW_UNDO_METHOD`
//! = `ShellCommand`, 숨긴 기본 보기 안 만듦), 폴더 트리 = 기본 메뉴 · 드래그 · 드롭 · F2 모두 컨트롤 기본 기능
//! (C-14 · C-15 연결 없음), 주 창 소유 셸 메뉴 없음.
//!
//! 모든 함수는 UI 스레드에서 불린다. 재진입 규칙 (`win/app.rs` 머리말): Win32 · COM 호출 동안 `RefCell` 을
//! 빌려 두지 않는다.

use std::sync::{Arc, Mutex};

use winder_core::fileop::{
    DropEffect, DropSite, OpOrigin, SelectionSnapshot, Surface, drop_allowed, drop_request,
};
use winder_core::keymap::KeyAction;
use winder_core::state::Command;
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::undo::UndoAction;
use winder_shell::dragdrop::{self, DropDecision, DropRegistration, DropResolver};
use winder_shell::pidl::Pidl;
use winder_shell::{log_debug, log_info, log_warn};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Ole::IDropTarget;
use windows::Win32::UI::WindowsAndMessaging::{MSG, WM_CHAR};

use super::super::UiEvent;
use super::{Inner, column_ui, current, dispatch, input_header, input_headers};
use crate::keys::{self, FileKeyCommand, Focus, name_edit};

/// 창당 C2 상태 (`Inner::shell_ui`, UI 스레드 전용): breadcrumb 드롭 대상 등록 (pane 마다).
#[derive(Default)]
pub(crate) struct ShellUi {
    crumb_drops: Vec<CrumbDrop>,
    /// 첫 프레임 뒤 등록을 시작함 (U5: 뒤에 생기는 pane 은 바로 등록).
    crumbs_ready: bool,
}

impl std::fmt::Debug for ShellUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellUi")
            .field("crumb_drops", &self.crumb_drops.len())
            .finish()
    }
}

/// pane 1개의 breadcrumb 드롭 대상 (등록 = 버리면 해제).
struct CrumbDrop {
    pane: PaneId,
    host: HWND,
    resolver: Arc<CrumbResolver>,
    _registration: DropRegistration,
}

/// 트랙 D 측정 (`--measure-ops drag`) 용 breadcrumb 드롭 대상 ([`drop_probe`]).
pub(crate) struct DropProbe {
    /// 등록한 것과 같은 판별기로 만든 드롭 대상 (`dragdrop::drop_target(Some(창), 판별기)`). 측정은 여기에
    /// `DragEnter` · `DragOver` · `Drop` 을 직접 부른다.
    pub(crate) target: IDropTarget,
    /// 보이는 breadcrumb 구간 (구간 위치, 구간 가운데 화면 좌표), 왼쪽부터.
    pub(crate) segments: Vec<(Location, POINT)>,
}

/// breadcrumb 드롭 판별기 (LC-28, BR-O-31 · 32). 등록한 창의 UI 스레드에서만 불린다 (주 창 상태는 스레드
/// 지역 `current`). 판정 순서: 좌표 → 구간 ([`AddressBar::drop_target_at`](super::super::address::AddressBar))
/// → (1) 지금 위치의 경로 (위치 표시 편집 문자열) 가 로컬 드라이브가 아니면 (UNC · 원격 · 모름 · 가상 위치)
/// 셸 호출 없이 `Blocked` → (2) 구간 폴더의 파싱 이름으로 `drop_allowed` (로컬 위치의 앞부분이라 네트워크
/// 접근 없음). 허용 구간만 강조.
struct CrumbResolver {
    pane: PaneId,
    /// 마지막 판정 (구간 폴더, 허용) — 드래그 중 같은 구간에서 파싱 이름을 다시 구하지 않는다.
    last: Mutex<Option<(ItemId, bool)>>,
}

impl CrumbResolver {
    fn decide(&self, inner: &Inner, path: Option<String>, location: &Location) -> DropDecision {
        let Location::Item { id, .. } = location else {
            // 내 PC = 가상 위치 (드라이브 경로 아님).
            return DropDecision::Blocked;
        };
        let drives = inner.state.borrow().drives;
        if !path.is_some_and(|p| drop_allowed(&p, &drives)) {
            return DropDecision::Blocked;
        }
        let cached = self
            .last
            .lock()
            .ok()
            .and_then(|last| last.as_ref().filter(|(seen, _)| seen == id).map(|l| l.1));
        let allowed = cached.unwrap_or_else(|| {
            let allowed = Pidl::from_item_id(id)
                .and_then(|pidl| pidl.parsing_name())
                .is_ok_and(|name| drop_allowed(&name, &drives));
            if let Ok(mut last) = self.last.lock() {
                *last = Some((id.clone(), allowed));
            }
            allowed
        });
        if allowed {
            DropDecision::Folder {
                site: DropSite::Crumb(id.clone()),
                folder: id.clone(),
            }
        } else {
            DropDecision::Blocked
        }
    }
}

impl DropResolver for CrumbResolver {
    fn resolve(&self, point: POINT) -> DropDecision {
        let Some(inner) = current() else {
            return DropDecision::Nothing;
        };
        let Some(header) = input_header(&inner, self.pane) else {
            return DropDecision::Nothing;
        };
        let bar = header.address;
        let Some((index, location)) = bar.drop_target_at(point) else {
            bar.set_drop_highlight(None);
            return DropDecision::Nothing;
        };
        let decision = self.decide(&inner, bar.drop_path(), &location);
        let highlight = matches!(decision, DropDecision::Folder { .. }).then_some(index);
        bar.set_drop_highlight(highlight);
        decision
    }

    fn finished(&self, dropped: Option<winder_core::fileop::DropEffect>) {
        if let Some(header) = current().and_then(|inner| input_header(&inner, self.pane)) {
            header.address.set_drop_highlight(None);
        }
        if let Ok(mut last) = self.last.lock() {
            *last = None;
        }
        if let Some(effect) = dropped {
            log_info!("breadcrumb 드롭 끝: 효과 {effect:?} (Windows 결정, BR-O-31)");
        }
    }

    /// 결함 D-2: 놓기 → Winder 복사 · 이동 (`fileop::drop_request`, 출처 = `Surface::Breadcrumb`). 드롭 대상
    /// 호출 안 (OLE 드래그 루프 · 원본 앱의 모달 루프 안일 수 있음) 에서 `reduce` 를 돌리지 않도록 우편함에
    /// 넣고 바로 돌아간다 → 다음 메시지 처리에서 `FileOpRequested` → 조작 스레드.
    fn submit_drop(&self, folder: &ItemId, items: Vec<ItemId>, effect: DropEffect) -> bool {
        let Some(inner) = current() else {
            return false;
        };
        let origin = OpOrigin {
            pane: self.pane,
            surface: Surface::Breadcrumb,
        };
        let count = items.len();
        let Some(request) = drop_request(origin, folder, items, effect) else {
            return false;
        };
        log_info!(
            "breadcrumb 드롭 → Winder {} 조작 (pane {}, 항목 {count}, D-2)",
            request.kind.name(),
            self.pane.0
        );
        inner
            .sender
            .send(UiEvent::Command(Command::FileOpRequested(request)));
        true
    }
}

/// 포커스 창 → 포커스 영역 (`focus_area` 맨 앞). `None` = U2 판정 그대로. U4 (BR-C-43, BR-O-39): 칼럼뷰 창 =
/// `Focus::Column`, 그 이름 편집 상자 = `Focus::NameEdit`.
pub(super) fn focus_of(inner: &Inner, focused: HWND) -> Option<Focus> {
    let view = column_ui::views(inner)
        .into_iter()
        .find(|v| v.is_shown() && (v.hwnd() == focused || v.is_rename_edit(focused)))?;
    Some(if view.is_rename_edit(focused) {
        Focus::NameEdit
    } else {
        Focus::Column
    })
}

/// 메시지 루프 번역 전 (키 메시지만). `true` = 처리함. 칼럼뷰 이름 편집 상자의 금지 문자 입력 (`WM_CHAR`) 은
/// 막고 안내 풍선 (BR-O-15 · 16).
pub(super) fn pre_translate(inner: &Inner, msg: &MSG) -> bool {
    if msg.message != WM_CHAR {
        return false;
    }
    let Some(ch) = char::from_u32(msg.wParam.0 as u32) else {
        return false;
    };
    if !name_edit::blocks_char(ch) {
        return false;
    }
    match column_ui::views(inner)
        .into_iter()
        .find(|v| v.is_rename_edit(msg.hwnd))
    {
        Some(view) => {
            view.reject_char(ch);
            true
        }
        None => false,
    }
}

/// 단축키 동작 실행 (`run_key_action` 맨 앞, BR-O-39). `None` = U3 가 처리하지 않음 (U2 `action_command`),
/// `Some(handled)` = 처리 결과 (`false` = 키를 포커스 컨트롤에 넘김).
///
/// - `Undo` · `Redo` (트리 · 주소창 표시 모드 · 그 밖 · Winder 화면) → `UndoRequested(동작, 포커스 맥락)`
/// - `FileKey` (Winder 화면만) → 그 화면 선택 ([`selection`]) 으로 `keys::file_key_command`. 메뉴 키 ·
///   Shift+F10 은 화면에 넘김 (`WM_CONTEXTMENU`)
pub(super) fn key_action(inner: &Inner, action: KeyAction, focus: Focus) -> Option<bool> {
    if let Some(command) = keys::undo_command(action, focus) {
        dispatch(inner, command);
        return Some(true);
    }
    let KeyAction::FileKey(op) = action else {
        return None;
    };
    let snapshot = focused_column_selection(inner)?;
    match keys::file_key_command(op, snapshot) {
        FileKeyCommand::Send(command) => {
            dispatch(inner, command);
            Some(true)
        }
        FileKeyCommand::SurfaceMenu => Some(false),
    }
}

/// 키보드 포커스가 있는 칼럼뷰 창 (또는 그 이름 편집 상자) 의 활성 열 선택 (U4 BR-C-42).
fn focused_column_selection(inner: &Inner) -> Option<SelectionSnapshot> {
    // SAFETY: 이 스레드의 포커스 창 조회.
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
    column_ui::views(inner)
        .into_iter()
        .find(|v| v.is_shown() && (v.hwnd() == focused || v.is_rename_edit(focused)))?
        .selection(inner)
}

/// 주 창이 받은 메뉴 메시지 (`WM_INITMENUPOPUP` · `WM_DRAWITEM` · `WM_MEASUREITEM` · `WM_MENUCHAR`). `None` =
/// 기본 처리. Winder 화면 메뉴는 모두 칼럼뷰 창이 소유 창이라 (`column.rs` 창 프로시저가 하위 메뉴
/// 메시지를 처리) 주 창이 소유한 셸 메뉴는 없다 → 늘 기본 처리 (주 창의 자체 그리기 컨트롤 메시지를 셸 메뉴로
/// 잘못 넘기지 않음).
pub(super) fn menu_message(
    inner: &Inner,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    let _ = (inner, msg, wparam, lparam);
    None
}

/// 첫 프레임 뒤 지연 단계 (LC-08 확장, LC-28): pane 마다 breadcrumb (주소창 창) 에 드롭 대상 등록. 폴더 트리는
/// 컨트롤 기본 드래그 · 드롭이 있어 (O16 · O17 실측: 트리 창에 OLE 드롭 대상 등록됨, F2 이름 편집 · 우클릭
/// 메뉴도 기본) 등록하지 않는다 (BR-O-32).
pub(super) fn after_first_frame(inner: &Inner) {
    inner.shell_ui.borrow_mut().crumbs_ready = true;
    register_crumb_drops(inner);
}

/// U5 (S11, BR-S-21): 처음 보이는 pane 의 breadcrumb 드롭 대상 등록 (첫 프레임 전이면 그때 한꺼번에).
pub(super) fn pane_added(inner: &Inner) {
    if inner.shell_ui.borrow().crumbs_ready {
        register_crumb_drops(inner);
    }
}

/// 아직 등록하지 않은 pane 머리 줄에만 breadcrumb 드롭 대상 등록.
fn register_crumb_drops(inner: &Inner) {
    let registered: Vec<PaneId> = inner
        .shell_ui
        .borrow()
        .crumb_drops
        .iter()
        .map(|d| d.pane)
        .collect();
    let mut drops = Vec::new();
    for header in input_headers(inner)
        .into_iter()
        .filter(|h| !registered.contains(&h.pane))
    {
        let host = header.address.host;
        let resolver = Arc::new(CrumbResolver {
            pane: header.pane,
            last: Mutex::new(None),
        });
        let shared: Arc<dyn DropResolver> = resolver.clone();
        match dragdrop::register_drop_target(host, shared) {
            Ok(registration) => drops.push(CrumbDrop {
                pane: header.pane,
                host,
                resolver,
                _registration: registration,
            }),
            Err(error) => log_warn!("breadcrumb 드롭 대상을 등록하지 못했습니다: {error}"),
        }
    }
    log_debug!("breadcrumb 드롭 대상 {}개 등록 (LC-28)", drops.len());
    inner.shell_ui.borrow_mut().crumb_drops.extend(drops);
}

/// `Effect::BeginRename` 중 기본 보기가 아닌 화면 (BR-O-15): 칼럼뷰 창 이름 편집 상자 (U4 BR-C-44, 같은 항목이
/// 열려 있으면 입력 그대로 유지). 그 밖 화면은 편집 상자가 없어 로그만.
pub(super) fn begin_rename(inner: &Inner, pane: PaneId, surface: Surface, item: ItemId) {
    match column_ui::shown_view(inner, pane).filter(|_| surface == Surface::Column) {
        Some(view) => view.begin_rename_item(inner, item),
        None => log_debug!(
            "이름 편집: {surface:?} 화면에 편집 상자 없음 (pane {})",
            pane.0
        ),
    }
}

/// `Effect::SelectItems` 중 pane 이 Winder 화면 (`surface`, U3 = `Surface::Column`) 을 보이는 경우 (BR-O-36):
/// 칼럼뷰 창 활성 열에서 그 항목 선택 · 보이게 (U4 BR-C-42).
pub(super) fn select_items(inner: &Inner, pane: PaneId, surface: Surface, items: Vec<ItemId>) {
    match column_ui::shown_view(inner, pane).filter(|_| surface == Surface::Column) {
        Some(view) => view.select_items(inner, items),
        None => log_debug!("항목 선택: {surface:?} 화면 없음 (pane {})", pane.0),
    }
}

/// `Effect::ForwardUndo` (BR-O-20, LC-31): 트리 · 주소창 표시 모드 · 그 밖 포커스의 Ctrl+Z · Y. 그 pane 기본
/// 보기는 포커스가 없어 가속키 전달이 처리되지 않으므로 (O18 실측, `undo_view` 머리말) 같은 셸 실행 취소
/// 기록에 셸 명령으로 실행한다. 칼럼뷰 창이 보기를 대신하는 동안도 같은 경로.
pub(super) fn forward_undo(inner: &Inner, pane: PaneId, action: UndoAction) {
    let _ = inner;
    run_shell_undo(UndoPath::ForwardToView, pane, action);
}

/// `Effect::UndoNonView` (BR-O-22, LC-31 · 32): `undo::NON_VIEW_UNDO_METHOD` = `ShellCommand` (O18 실측 확정,
/// 숨긴 기본 보기는 만들지 않음).
pub(super) fn undo_non_view(inner: &Inner, pane: PaneId, action: UndoAction) {
    let _ = inner;
    run_shell_undo(UndoPath::NonViewSurface, pane, action);
}

/// 실행 취소 효과 갈래 (로그 구분용).
#[derive(Debug, Clone, Copy)]
enum UndoPath {
    /// `ForwardUndo` (기본 보기 전달 경로).
    ForwardToView,
    /// `UndoNonView` (Winder 화면).
    NonViewSurface,
}

fn run_shell_undo(route: UndoPath, pane: PaneId, action: UndoAction) {
    match super::super::undo_view::invoke(action) {
        Ok(elapsed) => log_info!(
            "실행 취소 경로 {route:?} (pane {}): {action:?} 셸 명령 {:.1}ms (BR-O-22)",
            pane.0,
            elapsed.as_secs_f64() * 1000.0
        ),
        Err(error) => log_warn!(
            "실행 취소 경로 {route:?} (pane {}): {action:?} 셸 명령 실패: {error}",
            pane.0
        ),
    }
}

/// 선택 공급 (Winder 화면): pane 이 칼럼뷰 창을 보이면 그 선택 · 현재 폴더 (U4 BR-C-42, `SelectionSource`),
/// 아니면 `None` (기본 보기는 C1 `ops::selection`). C1 명령 모음 · D 측정이 부른다.
pub(super) fn selection(inner: &Inner, pane: PaneId) -> Option<SelectionSnapshot> {
    column_ui::shown_view(inner, pane)?.selection(inner)
}

/// 트랙 D 측정용 breadcrumb 드롭 대상 ([`DropProbe`]): 등록한 것과 같은 판별기로 만든 새 드롭 대상 + 보이는
/// 구간 좌표. 드롭 대상을 아직 등록하지 않았으면 `None`.
pub(super) fn drop_probe(inner: &Inner, pane: PaneId) -> Option<DropProbe> {
    let (host, resolver) = {
        let ui = inner.shell_ui.borrow();
        let drop = ui.crumb_drops.iter().find(|d| d.pane == pane)?;
        (drop.host, Arc::clone(&drop.resolver))
    };
    let header = input_header(inner, pane)?;
    let shared: Arc<dyn DropResolver> = resolver;
    Some(DropProbe {
        target: dragdrop::drop_target(Some(host), shared),
        segments: header.address.crumb_points(),
    })
}

/// 창을 닫는 정리 (`teardown`, 셸 컨트롤 해제 전, 주 창 자식 창은 아직 있음): 열린 편집 상자 취소, 드롭 대상
/// 해제 (`DropRegistration` 버림 = `RevokeDragDrop`). 숨긴 기본 보기는 만들지 않으므로 해제할 것 없음.
pub(super) fn teardown(inner: &Inner) {
    for view in super::column_ui::views(inner) {
        view.end_rename(false);
    }
    let ui = inner.shell_ui.take();
    drop(ui);
}
