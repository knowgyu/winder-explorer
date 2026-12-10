//! 셸 프로세스 참조 (C-21, LC-26 ProcessKeepAlive, U3 BR-O-37 · 38).
//!
//! 프로세스 참조 객체 (`IUnknown`, 원자적 참조 수) 를 `SHSetInstanceExplorer` 로 등록하면 기본 보기 기본
//! 기능 · 셸 드롭 처리 · 셸 복사 엔진이 작업 중 참조를 잡는다 (`SHGetInstanceExplorer`). 참조 수가 바뀔
//! 때마다 콜백 (아무 스레드) → 화면 계층이 UI 스레드 메시지 (`WM_APP_REFS`) → `Command::ShellRefsChanged` 로
//! 넘긴다.
//!
//! 참조 수 변화를 직접 봐야 하므로 `#[implement]` (참조 수를 숨김) 대신 `IUnknown` 표를 손으로 만든다.
//! 참조 수 · 콜백은 모두 원자적 값 · `Send + Sync` 함수라 아무 스레드에서 불려도 된다 (자유 스레드 객체,
//! `IAgileObject` 응답).

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use winder_core::error::AppResult;
use windows::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
use windows::Win32::UI::Shell::SHSetInstanceExplorer;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface};

use crate::boundary::catch_panic;

/// 참조 수 변화 콜백 (새 참조 수, 아무 스레드에서 불림).
pub type RefsChanged = dyn Fn(u32) + Send + Sync + 'static;

/// 지금 등록된 프로세스 참조의 셸 참조 수 (등록 전 · 해제 뒤 = 0). 붙여넣기 스레드가 셸 드롭 처리의
/// 뒤처리 스레드가 끝날 때까지 기다릴 때 읽는다 ([`crate::fileop`]).
static SHELL_REFS: AtomicU32 = AtomicU32::new(0);

/// 지금 셸이 잡고 있는 프로세스 참조 수 (아무 스레드, 등록 전 = 0).
pub fn shell_refs() -> u32 {
    SHELL_REFS.load(Ordering::SeqCst)
}

/// `IAgileObject` (objidl.h): 자유 스레드 객체 표시.
const IID_IAGILE_OBJECT: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

/// 손으로 만든 COM 객체 (첫 필드 = 표 포인터).
#[repr(C)]
struct RefObject {
    vtable: *const IUnknown_Vtbl,
    /// 전체 참조 수 (Winder 자신 + 셸 등록 + 셸 작업).
    total: AtomicU32,
    /// 등록 직후의 참조 수 (Winder 자신 + 셸 등록). 셸 참조 = 전체 - 이 값.
    baseline: AtomicU32,
    /// 마지막 셸 참조 수.
    shell: AtomicU32,
    /// 알림 여부 (등록 중 · 해제 뒤 = 거짓).
    active: AtomicBool,
    on_change: Arc<RefsChanged>,
}

static VTABLE: IUnknown_Vtbl = IUnknown_Vtbl {
    QueryInterface: query_interface,
    AddRef: add_ref,
    Release: release,
};

impl RefObject {
    fn changed(&self, total: u32) {
        let shell = total.saturating_sub(self.baseline.load(Ordering::SeqCst));
        self.shell.store(shell, Ordering::SeqCst);
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        SHELL_REFS.store(shell, Ordering::SeqCst);
        let on_change = &self.on_change;
        // 셸 스레드에서 불리므로 패닉이 COM 경계를 넘지 않게 막는다 (기록은 경계가 함).
        let _ = catch_panic("프로세스 참조 수 알림", || on_change(shell));
    }
}

unsafe extern "system" fn query_interface(
    this: *mut c_void,
    iid: *const GUID,
    interface: *mut *mut c_void,
) -> HRESULT {
    if interface.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM 규약대로 호출자가 넘긴 IID 포인터 (null 이면 거부).
    let wanted = unsafe { iid.as_ref() };
    let supported = wanted.is_some_and(|iid| *iid == IUnknown::IID || *iid == IID_IAGILE_OBJECT);
    if supported {
        // SAFETY: `this` = 이 표를 가진 살아 있는 RefObject (호출자가 참조를 가짐).
        unsafe { add_ref(this) };
    }
    // SAFETY: 위에서 null 이 아님을 확인한 출력 포인터.
    unsafe {
        *interface = if supported {
            this
        } else {
            std::ptr::null_mut()
        }
    };
    match (wanted, supported) {
        (None, _) => E_POINTER,
        (_, true) => S_OK,
        (_, false) => E_NOINTERFACE,
    }
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: `this` = 살아 있는 RefObject (호출자가 참조를 가짐).
    let object = unsafe { &*this.cast::<RefObject>() };
    let total = object.total.fetch_add(1, Ordering::SeqCst) + 1;
    object.changed(total);
    total
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    let total = {
        // SAFETY: `this` = 살아 있는 RefObject (호출자가 놓는 참조 1개가 아직 남아 있음).
        let object = unsafe { &*this.cast::<RefObject>() };
        let total = object
            .total
            .fetch_sub(1, Ordering::SeqCst)
            .saturating_sub(1);
        if total > 0 {
            object.changed(total);
        }
        total
    };
    if total == 0 {
        // SAFETY: 마지막 참조가 놓였다. register 에서 Box::into_raw 로 만든 블록을 1번만 되돌린다.
        drop(unsafe { Box::from_raw(this.cast::<RefObject>()) });
    }
    total
}

/// 등록한 프로세스 참조. 버리면 등록 해제 (`SHSetInstanceExplorer(None)`). UI 스레드에서 만들고 버린다.
pub struct ProcessRef {
    /// 참조 수를 읽을 객체 (`unknown` 이 참조 1개를 잡고 있어 살아 있음).
    object: NonNull<RefObject>,
    /// Winder 자신의 참조 (필드 해제 때 놓음).
    unknown: Option<IUnknown>,
}

impl ProcessRef {
    /// 프로세스 참조 객체를 만들어 셸에 등록 (첫 프레임 뒤, UI 스레드).
    pub fn register(on_change: Arc<RefsChanged>) -> AppResult<Self> {
        let raw = Box::into_raw(Box::new(RefObject {
            vtable: &VTABLE,
            total: AtomicU32::new(1),
            baseline: AtomicU32::new(1),
            shell: AtomicU32::new(0),
            active: AtomicBool::new(false),
            on_change,
        }));
        // SAFETY: Box::into_raw 결과는 null 이 아니다.
        let object = unsafe { NonNull::new_unchecked(raw) };
        // SAFETY: 첫 필드가 IUnknown 표인 COM 객체, 참조 1개 (위 total = 1) 의 소유권을 넘긴다.
        let unknown = unsafe { IUnknown::from_raw(raw.cast::<c_void>()) };
        // SAFETY: 살아 있는 IUnknown. 셸이 전역 자리에 참조를 잡는다 (해제는 Drop).
        unsafe { SHSetInstanceExplorer(&unknown) };
        // SAFETY: `unknown` 이 참조를 잡고 있어 살아 있는 객체.
        let inner = unsafe { object.as_ref() };
        let total = inner.total.load(Ordering::SeqCst);
        inner.baseline.store(total, Ordering::SeqCst);
        inner.active.store(true, Ordering::SeqCst);
        inner.changed(total);
        Ok(Self {
            object,
            unknown: Some(unknown),
        })
    }

    /// 지금 셸이 잡고 있는 참조 수 (등록 자체의 참조 제외).
    pub fn count(&self) -> u32 {
        // SAFETY: `self.unknown` 이 참조를 잡고 있어 살아 있는 객체.
        unsafe { self.object.as_ref() }.shell.load(Ordering::SeqCst)
    }
}

impl Drop for ProcessRef {
    fn drop(&mut self) {
        {
            // SAFETY: `self.unknown` 이 아직 참조를 잡고 있어 살아 있는 객체.
            let inner = unsafe { self.object.as_ref() };
            inner.active.store(false, Ordering::SeqCst);
        }
        SHELL_REFS.store(0, Ordering::SeqCst);
        // SAFETY: 셸 전역 자리를 비운다 (셸이 잡은 등록 참조를 놓음). 남은 셸 작업 참조는 끝날 때 놓인다.
        unsafe { SHSetInstanceExplorer(None::<&IUnknown>) };
        // Winder 자신의 참조를 놓는다 (셸 작업 참조가 없으면 여기서 객체가 해제됨).
        drop(self.unknown.take());
    }
}
