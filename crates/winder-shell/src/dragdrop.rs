//! Winder 화면 드래그 · 드롭 (C-15 DragDrop, LC-28 SurfaceDropTarget · LC-29 DragStarter, U3 BR-O-29 ~ 32).
//!
//! - 드롭 대상 ([`register_drop_target`]): Winder 화면 창마다 `IDropTarget` 1개 (`RegisterDragDrop`). 좌표 →
//!   화면 계층의 [`DropResolver`] → 대상 폴더. 제외 위치 ([`DropDecision::Blocked`], core `drop_allowed` 거짓)
//!   는 셸 드롭 처리를 얻지 않고 효과 없음. 허용 대상은 들어올 때 그 폴더의 셸 드롭 처리를 1회 얻어
//!   들어옴 · 이동 · 떠남 · 놓기를 위임하고 떠남 · 놓기 때 해제. 진입점 = 오류 경계 (C-12)
//! - 놓기 (결함 D-2 수정): 셸 드롭 처리의 놓기는 UI 스레드에서 복사를 끝까지 한다 (O24 실측). 왼쪽 단추 드래그
//!   이고 Windows 가 정한 효과가 복사 · 이동이고 항목이 모두 파일 시스템 항목이면 판별기
//!   ([`DropResolver::submit_drop`]) 가 Winder 조작 (조작 스레드) 으로 받고, 셸 드롭 처리에는 떠남만 보낸 뒤
//!   바로 돌아간다. 이동은 Winder 가 옮기므로 원본에 "효과 없음" 을 돌려준다. 그 밖 (바로 가기 · 오른쪽 드래그
//!   메뉴 · 가상 항목 · 판별기가 받지 않음) 은 예전처럼 셸 드롭 처리에 놓기 위임
//! - 드래그 시작 ([`begin_drag`]): 셸 데이터 객체 + `SHDoDragDrop` (드래그 이미지 · 효과 = Windows)
//!
//! 모두 UI 스레드 (OLE 규약). 셸 드롭 처리 · 데이터 객체 (스레드 이동 불가 인터페이스) 는 [`UiThreadCell`]
//! 에 두어 COM 객체가 `Send + Sync` 를 만족하게 하고, 등록한 스레드가 아닌 곳에서는 만지지 않는다.

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::ThreadId;

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::{DropEffect, DropSite};
use winder_core::task::ItemId;
use windows::Win32::Foundation::{E_POINTER, HWND, POINT, POINTL};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget,
    IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{
    MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{IShellFolder, SHBindToParent, SHDoDragDrop, SHGetDesktopFolder};
use windows::core::{Ref, implement};

use crate::boundary::{ShellResultExt, guard_callback};
use crate::clipboard::{create_data_object, drop_effect, file_system_items};
use crate::log_debug;
use crate::pidl::Pidl;

/// 좌표 판별 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropDecision {
    /// 그 자리에 대상 없음 → 효과 없음.
    Nothing,
    /// 대상은 있으나 드롭 제외 위치 (UNC · 원격 · 모름, core `drop_allowed` 거짓) → 효과 없음, 셸 호출 없음.
    Blocked,
    /// 이 폴더의 셸 드롭 처리에 위임.
    Folder {
        /// 화면의 대상 자리 (같은 자리면 얻은 셸 드롭 처리를 다시 씀).
        site: DropSite,
        /// 대상 폴더 (절대 PIDL).
        folder: ItemId,
    },
}

/// 화면 계층이 넘기는 판별기. COM 객체가 들고 있으므로 `Send + Sync` (호출은 등록한 창의 UI 스레드에서만).
pub trait DropResolver: Send + Sync + 'static {
    /// 화면 좌표 → 판별 (들어옴 · 이동 때마다, 머무는 구간 강조도 여기서).
    fn resolve(&self, point: POINT) -> DropDecision;

    /// 드래그가 떠났거나 (`None`) 놓였을 때 (`Some(Windows 가 정한 효과)`): 강조 해제 · 로그.
    fn finished(&self, dropped: Option<DropEffect>) {
        let _ = dropped;
    }

    /// 놓기를 Winder 조작으로 받기 (결함 D-2): 대상 폴더 · 데이터 객체 항목 (모두 파일 시스템 항목) · Windows
    /// 가 정한 효과 (복사 · 이동). `true` = 받음 (드롭 대상은 셸 드롭 처리에 놓기를 보내지 않고 바로 돌아감).
    /// `false` (기본) = 셸 드롭 처리에 놓기 위임 (예전 동작: 셸이 UI 스레드에서 끝까지 복사).
    fn submit_drop(&self, folder: &ItemId, items: Vec<ItemId>, effect: DropEffect) -> bool {
        let _ = (folder, items, effect);
        false
    }
}

/// 셸 드롭 처리를 얻은 횟수 (프로세스 전체, 붙여넣기 포함). 시험이 "제외 위치에서 셸 호출 0건" 을 본다.
static SHELL_TARGET_LOOKUPS: AtomicU64 = AtomicU64::new(0);

/// 지금까지 폴더의 셸 드롭 처리를 얻은 횟수 (진단 · 시험).
pub fn shell_target_lookups() -> u64 {
    SHELL_TARGET_LOOKUPS.load(Ordering::SeqCst)
}

/// 폴더의 셸 드롭 처리 (`IShellFolder::GetUIObjectOf(IDropTarget)`, 바탕 화면 = `CreateViewObject`).
/// 드롭 대상 (UI 스레드) 과 붙여넣기 (조작 스레드, [`crate::fileop`]) 가 함께 쓴다.
pub(crate) fn folder_drop_target(owner: Option<HWND>, folder: &Pidl) -> AppResult<IDropTarget> {
    SHELL_TARGET_LOOKUPS.fetch_add(1, Ordering::SeqCst);
    let owner = owner.unwrap_or_default();
    if folder.is_desktop() {
        // SAFETY: 인수 없는 바탕 화면 폴더 얻기.
        let desktop: IShellFolder =
            unsafe { SHGetDesktopFolder() }.or_shell("바탕 화면 폴더 열기")?;
        // SAFETY: 살아 있는 폴더, 소유 창 (없으면 null).
        return unsafe { desktop.CreateViewObject(owner) }.or_shell("바탕 화면 드롭 처리 얻기");
    }
    let mut last: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: 소유한 올바른 절대 PIDL, `last` 는 그 블록 안을 가리킨다 (해제 안 함).
    let parent: IShellFolder =
        unsafe { SHBindToParent(folder.as_ptr(), Some(&mut last)) }.or_shell("상위 폴더 열기")?;
    let children = [last.cast_const()];
    // SAFETY: 같은 상위 폴더 기준 상대 PIDL 1개 (folder 가 살아 있는 동안), 소유 창 (없으면 null).
    unsafe { parent.GetUIObjectOf(owner, &children, None) }.or_shell("폴더 드롭 처리 얻기")
}

/// UI 스레드 전용 값. 만든 스레드에서만 꺼내 쓰고, 다른 스레드에서 버려지면 값을 놓지 않고 남긴다 (그
/// 스레드 아파트의 COM 인터페이스를 다른 스레드에서 해제하지 않음).
struct UiThreadCell<T> {
    owner: ThreadId,
    value: ManuallyDrop<RefCell<T>>,
}

// SAFETY: 값은 `owner` 스레드에서만 꺼내고 (`with` 가 스레드를 확인), 다른 스레드의 Drop 은 값을 만지지
// 않는다. 따라서 어느 스레드가 이 포장을 들고 있어도 값 자체는 한 스레드에서만 쓰인다.
unsafe impl<T> Send for UiThreadCell<T> {}
// SAFETY: 위와 같음 (공유 참조로도 `owner` 스레드에서만 값에 닿음).
unsafe impl<T> Sync for UiThreadCell<T> {}

impl<T> UiThreadCell<T> {
    fn new(value: T) -> Self {
        Self {
            owner: std::thread::current().id(),
            value: ManuallyDrop::new(RefCell::new(value)),
        }
    }

    /// 만든 스레드이고 재진입이 아니면 `f` 실행.
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        if std::thread::current().id() != self.owner {
            return None;
        }
        let mut value = self.value.try_borrow_mut().ok()?;
        Some(f(&mut value))
    }
}

impl<T> Drop for UiThreadCell<T> {
    fn drop(&mut self) {
        if std::thread::current().id() == self.owner {
            // SAFETY: 1번만 해제 (Drop), 이 뒤로 쓰지 않는다.
            unsafe { ManuallyDrop::drop(&mut self.value) };
        }
    }
}

/// 드래그 1회 상태.
#[derive(Default)]
struct DragState {
    /// 들어온 데이터 객체 (떠남 · 놓기 때 놓음).
    data: Option<IDataObject>,
    /// 지금 위임 중인 자리와 셸 드롭 처리.
    current: Option<(DropSite, IDropTarget)>,
    /// 마지막 들어옴 · 이동 때 눌린 마우스 단추 (놓기 때는 단추가 이미 떼어져 있어 여기서 판단).
    buttons: u32,
}

/// 마우스 단추 비트 (왼쪽 · 오른쪽 · 가운데).
const MOUSE_BUTTONS: u32 = MK_LBUTTON.0 | MK_RBUTTON.0 | MK_MBUTTON.0;

/// Winder 화면 드롭 대상 (LC-28).
#[implement(IDropTarget)]
struct SurfaceDropTarget {
    /// 셸 드롭 처리의 소유 창 (HWND 값, 0 = 없음).
    owner: isize,
    resolver: Arc<dyn DropResolver>,
    state: UiThreadCell<DragState>,
}

impl SurfaceDropTarget {
    fn owner(&self) -> Option<HWND> {
        (self.owner != 0).then_some(HWND(self.owner as *mut c_void))
    }

    /// 지금 위임 중인 셸 드롭 처리를 떠나게 하고 놓는다.
    fn leave_current(&self) {
        if let Some(Some((_, target))) = self.state.with(|s| s.current.take()) {
            // SAFETY: 이 드래그 동안 DragEnter 를 보낸 셸 드롭 처리.
            let _ = unsafe { target.DragLeave() };
        }
    }

    /// 좌표 → 자리. 같은 자리면 그 셸 드롭 처리, 바뀌면 이전 자리를 떠나고 새 셸 드롭 처리에 들어옴을
    /// 보낸 뒤 돌려준다 (셸 드롭 처리, 새로 들어옴인지, 대상 폴더). 대상 없음 · 제외 = `None` (`effect` = 효과
    /// 없음).
    fn retarget(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: &mut DROPEFFECT,
    ) -> AppResult<Option<(IDropTarget, bool, ItemId)>> {
        let decision = self.resolver.resolve(POINT { x: pt.x, y: pt.y });
        let DropDecision::Folder { site, folder } = decision else {
            self.leave_current();
            *effect = DROPEFFECT_NONE;
            return Ok(None);
        };
        let same = self
            .state
            .with(|s| match &s.current {
                Some((current, target)) if *current == site => Some(target.clone()),
                _ => None,
            })
            .flatten();
        if let Some(target) = same {
            return Ok(Some((target, false, folder)));
        }
        self.leave_current();
        let Some(Some(data)) = self.state.with(|s| s.data.clone()) else {
            *effect = DROPEFFECT_NONE;
            return Ok(None);
        };
        let target = folder_drop_target(self.owner(), &Pidl::from_item_id(&folder)?)?;
        // SAFETY: 살아 있는 셸 드롭 처리 · 데이터 객체, 효과 변수는 호출자의 것.
        unsafe { target.DragEnter(&data, keys, *pt, effect) }.or_shell("셸 드롭 처리 들어옴")?;
        self.state
            .with(|s| s.current = Some((site, target.clone())));
        Ok(Some((target, true, folder)))
    }

    fn forget(&self) {
        self.state.with(|s| {
            s.current = None;
            s.data = None;
            s.buttons = 0;
        });
    }

    /// 들어옴 · 이동 때 눌린 마우스 단추를 기억한다 (놓기 판단용).
    fn note_buttons(&self, keys: MODIFIERKEYS_FLAGS) {
        self.state.with(|s| s.buttons = keys.0 & MOUSE_BUTTONS);
    }

    /// 놓기를 Winder 조작으로 넘김 (결함 D-2). 오른쪽 · 가운데 단추 드래그 (셸 메뉴) 가 아니고, Windows 가 정한
    /// 효과가 복사 · 이동이고, 항목이 모두 파일 시스템 항목이고, 판별기가 받으면 셸 드롭 처리에는 떠남만
    /// 보내고 `true`. 아니면 `false` (호출자가 셸 드롭 처리에 놓기 위임).
    fn hand_over(
        &self,
        target: &IDropTarget,
        data: &IDataObject,
        folder: &ItemId,
        decided: DROPEFFECT,
    ) -> bool {
        let buttons = self.state.with(|s| s.buttons).unwrap_or(0);
        if buttons & (MK_RBUTTON.0 | MK_MBUTTON.0) != 0 {
            return false;
        }
        let effect = drop_effect(decided);
        if !matches!(effect, DropEffect::Copy | DropEffect::Move) {
            return false;
        }
        let Some(items) = file_system_items(data) else {
            return false;
        };
        if !self.resolver.submit_drop(folder, items, effect) {
            return false;
        }
        // SAFETY: 들어옴을 보낸 셸 드롭 처리 (놓기는 보내지 않음).
        let _ = unsafe { target.DragLeave() };
        true
    }
}

/// 진입점 공통: 효과 출력을 먼저 "없음" 으로 두고, 허용 효과 (입력값) 를 넘겨 `f` 를 경계 안에서 실행.
fn enter(
    name: &str,
    pdweffect: *mut DROPEFFECT,
    f: impl FnOnce(&mut DROPEFFECT) -> AppResult<()>,
) -> windows::core::Result<()> {
    if pdweffect.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: OLE 가 넘긴 효과 변수 (null 아님 확인), 이 호출 동안 유효.
    let slot = unsafe { &mut *pdweffect };
    let allowed = *slot;
    *slot = DROPEFFECT_NONE;
    guard_callback(name, || {
        let mut effect = allowed;
        match f(&mut effect) {
            Ok(()) => *slot = effect,
            Err(error) => log_debug!("{name}: {error}"),
        }
        Ok(())
    })
}

impl IDropTarget_Impl for SurfaceDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<IDataObject>,
        grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let data = pdataobj.cloned();
        let entered = enter("IDropTarget::DragEnter", pdweffect, |effect| {
            #[cfg(debug_assertions)]
            crate::probe::fire_op_panic(crate::probe::OpPanicSite::DropTarget);
            self.leave_current();
            self.state.with(|s| s.data = data);
            self.note_buttons(grfkeystate);
            if let Some((target, false, _)) = self.retarget(grfkeystate, pt, effect)? {
                // 같은 자리 그대로 (드물게 떠남 없이 다시 들어옴): 이동으로 위임.
                // SAFETY: 위임 중인 셸 드롭 처리.
                unsafe { target.DragOver(grfkeystate, *pt, effect) }
                    .or_shell("셸 드롭 처리 이동")?;
            }
            Ok(())
        });
        if entered.is_err() {
            self.forget();
        }
        entered
    }

    fn DragOver(
        &self,
        grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        enter("IDropTarget::DragOver", pdweffect, |effect| {
            self.note_buttons(grfkeystate);
            if let Some((target, false, _)) = self.retarget(grfkeystate, pt, effect)? {
                // SAFETY: 위임 중인 셸 드롭 처리.
                unsafe { target.DragOver(grfkeystate, *pt, effect) }
                    .or_shell("셸 드롭 처리 이동")?;
            }
            Ok(())
        })
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        guard_callback("IDropTarget::DragLeave", || {
            self.leave_current();
            self.forget();
            self.resolver.finished(None);
            Ok(())
        })
    }

    fn Drop(
        &self,
        pdataobj: Ref<IDataObject>,
        grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if let Some(data) = pdataobj.cloned() {
            self.state.with(|s| s.data = Some(data));
        }
        let dropped = enter("IDropTarget::Drop", pdweffect, |effect| {
            // 새 자리면 들어옴이 효과를 바꾸므로, 놓기에는 드래그 원본이 허용한 효과를 다시 넘긴다.
            let allowed = *effect;
            let Some((target, entered, folder)) = self.retarget(grfkeystate, pt, effect)? else {
                return Ok(());
            };
            let Some(Some(data)) = self.state.with(|s| s.data.clone()) else {
                *effect = DROPEFFECT_NONE;
                return Ok(());
            };
            // 놓는 자리에서 Windows 가 정하는 효과 (새 자리 = 들어옴 결과, 같은 자리 = 이동 한 번 더, 놓기 때는
            // 단추가 떼어져 있어 드래그 중 단추를 함께 넘김).
            let decided = if entered {
                *effect
            } else {
                let buttons = self.state.with(|s| s.buttons).unwrap_or(0);
                let mut over = allowed;
                let keys = MODIFIERKEYS_FLAGS(grfkeystate.0 | buttons);
                // SAFETY: 위임 중인 셸 드롭 처리, 효과 변수는 지역.
                unsafe { target.DragOver(keys, *pt, &mut over) }.or_shell("셸 드롭 처리 이동")?;
                over
            };
            // 놓기 · 떠남을 보낸 셸 드롭 처리는 다시 떠남을 받지 않는다 (위임 상태에서 먼저 뺀다).
            self.state.with(|s| s.current = None);
            // 결함 D-2: 복사 · 이동은 Winder 조작 (조작 스레드) 으로 넘기고 바로 돌아간다. 이동은 Winder 가 옮기므로
            // 원본 쪽에는 "효과 없음" 을 돌려준다 (원본이 지우지 않게).
            if decided != DROPEFFECT_NONE && self.hand_over(&target, &data, &folder, decided) {
                *effect = match drop_effect(decided) {
                    DropEffect::Copy => DROPEFFECT_COPY,
                    _ => DROPEFFECT_NONE,
                };
                return Ok(());
            }
            *effect = allowed;
            // SAFETY: 위임 중인 셸 드롭 처리 · 데이터 객체 (Windows 가 효과를 정함).
            unsafe { target.Drop(&data, grfkeystate, *pt, effect) }.or_shell("셸 드롭 처리 놓기")
        });
        self.leave_current();
        self.forget();
        let effect = if pdweffect.is_null() {
            DROPEFFECT_NONE
        } else {
            // SAFETY: OLE 가 넘긴 효과 변수 (null 아님 확인).
            unsafe { *pdweffect }
        };
        let resolver = &self.resolver;
        let _ = guard_callback("IDropTarget::Drop 끝", || {
            resolver.finished(Some(drop_effect(effect)));
            Ok(())
        });
        dropped
    }
}

/// 드롭 대상 COM 객체 (등록 전, 시험 · [`register_drop_target`] 용). `owner` = 셸 드롭 처리 소유 창. 만든
/// 스레드 (UI 스레드) 에서만 쓴다.
pub fn drop_target(owner: Option<HWND>, resolver: Arc<dyn DropResolver>) -> IDropTarget {
    SurfaceDropTarget {
        owner: owner.map_or(0, |hwnd| hwnd.0 as isize),
        resolver,
        state: UiThreadCell::new(DragState::default()),
    }
    .into()
}

/// 드롭 대상 등록. 버리면 해제 (`RevokeDragDrop`). UI 스레드 전용.
#[derive(Debug)]
pub struct DropRegistration {
    hwnd: HWND,
}

impl DropRegistration {
    /// 등록한 창.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for DropRegistration {
    fn drop(&mut self) {
        // SAFETY: 이 값이 등록한 창 (같은 UI 스레드). 창이 이미 없어졌으면 실패만 돌려준다.
        let _ = unsafe { RevokeDragDrop(self.hwnd) };
    }
}

/// 창에 드롭 대상 등록 (UI 스레드, OLE 초기화됨).
pub fn register_drop_target(
    hwnd: HWND,
    resolver: Arc<dyn DropResolver>,
) -> AppResult<DropRegistration> {
    let target = drop_target(Some(hwnd), resolver);
    // SAFETY: 이 스레드의 창, 살아 있는 드롭 대상 (OLE 가 참조를 잡음, 해제 = RevokeDragDrop).
    unsafe { RegisterDragDrop(hwnd, &target) }.or_shell("드롭 대상 등록")?;
    Ok(DropRegistration { hwnd })
}

/// 항목 드래그 시작 (모달 드래그 루프, UI 스레드). 결과 = Windows 가 정한 효과 (로그용, 이동이어도 원본 정리는
/// 드롭 측 셸, BR-O-30).
pub fn begin_drag(owner: HWND, items: &[ItemId]) -> AppResult<DropEffect> {
    if items.is_empty() {
        return Err(AppError::not_found("끌 항목이 없습니다"));
    }
    let data = create_data_object(items, None)?;
    let allowed = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    // SAFETY: 이 스레드의 창, 살아 있는 데이터 객체, 기본 드롭 원본 (셸).
    let effect = unsafe { SHDoDragDrop(Some(owner), &data, None, allowed) }.or_shell("드래그")?;
    Ok(drop_effect(effect))
}
