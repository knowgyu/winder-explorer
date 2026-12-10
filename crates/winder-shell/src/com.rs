//! COM 아파트 RAII (BR-F-01 · 05 · 30, LC-02 · LC-14).
//!
//! - UI 스레드 = [`ComApartment::ole`] (STA + OLE: 끌어 놓기 · 클립보드, 기본 보기 호스팅)
//! - 작업 스레드 · 파일 조작 스레드 = [`ComApartment::sta`] (STA, BR-F-30)
//!
//! 값이 살아 있는 동안 그 스레드의 초기화가 유지되고, 버리면 같은 스레드에서 해제한다 (`Send` 아님).
//! 이미 같은 방식으로 초기화된 스레드 (`S_FALSE`) 도 짝을 맞춰 해제한다.

use std::ffi::c_void;
use std::marker::PhantomData;

use winder_core::error::AppResult;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::core::PWSTR;

use crate::boundary::{ShellResultExt, shell_error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Com,
    Ole,
}

/// 이 스레드의 COM 초기화. 버리면 해제한다.
#[derive(Debug)]
pub struct ComApartment {
    kind: Kind,
    /// 초기화한 스레드에서만 해제해야 하므로 다른 스레드로 옮기지 못하게 한다.
    _thread_bound: PhantomData<*const ()>,
}

impl ComApartment {
    /// STA 로 COM 초기화 (작업 스레드). 다른 방식 (MTA) 으로 이미 초기화된 스레드면
    /// `Shell(RPC_E_CHANGED_MODE)` 오류.
    pub fn sta() -> AppResult<Self> {
        // SAFETY: 예약 인수는 None, 플래그는 문서화된 값. 성공 (S_OK · S_FALSE) 하면 Drop 에서 같은
        // 스레드가 CoUninitialize 로 짝을 맞춘다 (PhantomData 로 스레드 이동 금지).
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if hr.is_err() {
            return Err(shell_error(hr, "COM 초기화 (STA)"));
        }
        Ok(Self {
            kind: Kind::Com,
            _thread_bound: PhantomData,
        })
    }

    /// OLE 초기화 (UI 스레드: STA + 끌어 놓기 · 클립보드). 실패 = 시작 실패 사유 (BR-F-05 `ComInit`).
    pub fn ole() -> AppResult<Self> {
        // SAFETY: 예약 인수는 None. 성공하면 Drop 에서 같은 스레드가 OleUninitialize 로 짝을 맞춘다.
        unsafe { OleInitialize(None) }.or_shell("OLE 초기화 (UI 스레드 STA)")?;
        Ok(Self {
            kind: Kind::Ole,
            _thread_bound: PhantomData,
        })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        match self.kind {
            // SAFETY: 생성자가 이 스레드에서 성공한 초기화 1회에 대한 해제 1회.
            Kind::Com => unsafe { CoUninitialize() },
            // SAFETY: 같은 이유 (OleInitialize 성공 1회에 대한 해제).
            Kind::Ole => unsafe { OleUninitialize() },
        }
    }
}

/// 셸이 `CoTaskMemAlloc` 으로 돌려준 문자열을 `String` 으로 바꾸고 해제한다. null 이면 빈 문자열.
///
/// # Safety
///
/// `text` 는 null 이거나, NUL 로 끝나는 UTF-16 문자열을 담은 `CoTaskMemAlloc` 블록이어야 하고, 호출 뒤에는
/// 다시 쓰지 않아야 한다 (이 함수가 해제한다).
pub(crate) unsafe fn take_co_string(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: 호출 측 약속대로 NUL 로 끝나는 유효한 UTF-16 문자열 (짝 없는 서로게이트는 손실 변환).
    let value = String::from_utf16_lossy(unsafe { text.as_wide() });
    // SAFETY: 호출 측 약속대로 CoTaskMemAlloc 블록, 이 뒤로 쓰지 않는다.
    unsafe { CoTaskMemFree(Some(text.0 as *const c_void)) };
    value
}
