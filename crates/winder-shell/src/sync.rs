//! 커널 개체 핸들 · 이름 있는 뮤텍스 · 메시지를 처리하며 기다리기 (LC-02 · LC-07 · LC-11).
//!
//! - [`OwnedHandle`]: 닫기를 Drop 1회로 맡는 핸들 (이벤트 · 세마포어 · 뮤텍스 · 프로세스)
//! - [`NamedMutexGuard`]: 로그 순환 잠금 `Local\Winder.LogRotate` (대기 한도 1초, BR-F-23)
//! - [`create_instance_marker`]: 상주 프로세스 세션당 1개 판정 (BR-F-48)
//! - [`wait_pumping`]: STA 스레드가 COM 메시지를 처리하며 기다리기 (`MsgWaitForMultipleObjectsEx`, 리뷰 M10)

use std::marker::PhantomData;
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_FAILED,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, CreateSemaphoreW, INFINITE, ReleaseMutex, ReleaseSemaphore,
    SetEvent, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};
use windows::core::HSTRING;

use crate::boundary::ShellResultExt;

/// 소유한 커널 개체 핸들. Drop 에서 1번 닫는다.
#[derive(Debug)]
pub struct OwnedHandle(HANDLE);

// SAFETY: 커널 개체 핸들 값은 프로세스 전체에서 유효하고 스레드에 묶이지 않는다. 대기 · 신호 API 는
// 여러 스레드에서 동시에 불러도 되며, 닫기는 소유자의 Drop 1번뿐이다.
unsafe impl Send for OwnedHandle {}
// SAFETY: 위와 같음 (공유 참조로는 대기 · 신호만 하고 닫지 않는다).
unsafe impl Sync for OwnedHandle {}

impl OwnedHandle {
    /// 이미 소유한 핸들을 맡긴다 (null · 무효 값이면 `None`).
    ///
    /// # Safety
    ///
    /// `handle` 은 호출 측이 소유한 열린 커널 개체 핸들이어야 하고, 이 뒤로 다른 곳에서 닫지 않아야 한다.
    pub unsafe fn from_raw(handle: HANDLE) -> Option<Self> {
        (!handle.is_invalid()).then_some(Self(handle))
    }

    /// 원시 핸들 (소유권은 그대로).
    pub fn raw(&self) -> HANDLE {
        self.0
    }

    /// 이름 없는 이벤트 (`manual_reset` = 수동 재설정, 처음 = 신호 없음).
    pub fn event(manual_reset: bool) -> AppResult<Self> {
        // SAFETY: 기본 보안 · 이름 없음. 성공한 핸들은 이 값이 소유한다.
        let handle =
            unsafe { CreateEventW(None, manual_reset, false, None) }.or_shell("이벤트 만들기")?;
        Ok(Self(handle))
    }

    /// 이름 없는 세마포어 (처음 0, 최대 `i32::MAX`).
    pub fn semaphore() -> AppResult<Self> {
        // SAFETY: 기본 보안 · 이름 없음. 성공한 핸들은 이 값이 소유한다.
        let handle =
            unsafe { CreateSemaphoreW(None, 0, i32::MAX, None) }.or_shell("세마포어 만들기")?;
        Ok(Self(handle))
    }

    /// 이벤트 신호.
    pub fn set(&self) {
        // SAFETY: 이 값이 소유한 열린 이벤트 핸들.
        let _ = unsafe { SetEvent(self.0) };
    }

    /// 세마포어 1 증가 (작업 1개 도착). 최대값에 닿은 경우의 실패는 무시한다 (깨울 스레드가 이미 많음).
    pub fn release_one(&self) {
        // SAFETY: 이 값이 소유한 열린 세마포어 핸들.
        let _ = unsafe { ReleaseSemaphore(self.0, 1, None) };
    }

    /// 신호 대기 (`None` = 무한). `true` = 신호 받음 (뮤텍스면 버려진 뮤텍스 포함).
    pub fn wait(&self, timeout: Option<Duration>) -> bool {
        // SAFETY: 이 값이 소유한 열린 핸들.
        let result = unsafe { WaitForSingleObject(self.0, millis(timeout)) };
        result == WAIT_OBJECT_0 || result == WAIT_ABANDONED
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: 생성 시 소유권을 받은 열린 핸들, 여기서 1번만 닫는다.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn millis(timeout: Option<Duration>) -> u32 {
    timeout.map_or(INFINITE, |t| {
        u32::try_from(t.as_millis())
            .unwrap_or(INFINITE - 1)
            .min(INFINITE - 1)
    })
}

/// 잡은 이름 있는 뮤텍스. Drop 에서 놓는다 (잡은 스레드에서 놓아야 하므로 `Send` 아님).
#[derive(Debug)]
pub struct NamedMutexGuard {
    handle: OwnedHandle,
    _thread_bound: PhantomData<*const ()>,
}

impl NamedMutexGuard {
    /// 이름 있는 뮤텍스 (`Local\...` = 사용자 세션 범위) 를 `timeout` 까지 기다려 잡는다.
    /// 시간 안에 못 잡으면 `Ok(None)`. 소유자가 놓지 않고 끝난 (버려진) 뮤텍스는 잡은 것으로 본다.
    pub fn acquire(name: &str, timeout: Duration) -> AppResult<Option<Self>> {
        // SAFETY: 기본 보안, 처음 소유 안 함, 이름 문자열은 호출 동안 유효.
        let raw = unsafe { CreateMutexW(None, false, &HSTRING::from(name)) }
            .or_shell(&format!("뮤텍스 열기 {name}"))?;
        let handle = OwnedHandle(raw);
        // SAFETY: 방금 연 뮤텍스 핸들.
        let result = unsafe { WaitForSingleObject(handle.raw(), millis(Some(timeout))) };
        if result == WAIT_OBJECT_0 || result == WAIT_ABANDONED {
            Ok(Some(Self {
                handle,
                _thread_bound: PhantomData,
            }))
        } else if result == WAIT_TIMEOUT {
            Ok(None)
        } else {
            Err(AppError::io(format!(
                "뮤텍스 대기 실패 {name} (결과 0x{:X})",
                result.0
            )))
        }
    }
}

impl Drop for NamedMutexGuard {
    fn drop(&mut self) {
        // SAFETY: 이 스레드가 잡은 뮤텍스 (생성자에서 대기 성공), 1번만 놓는다.
        let _ = unsafe { ReleaseMutex(self.handle.raw()) };
    }
}

/// 세션당 1개 판정용 이름 있는 뮤텍스 (BR-F-48). 새로 만들었으면 `Ok(Some(핸들))` (살려 두는 동안
/// 다른 프로세스는 `Ok(None)` 을 받음), 이미 있으면 `Ok(None)`. 소유권은 쓰지 않는다 (존재 표시).
pub fn create_instance_marker(name: &str) -> AppResult<Option<OwnedHandle>> {
    // SAFETY: 기본 보안, 처음 소유 안 함, 이름 문자열은 호출 동안 유효.
    let raw = unsafe { CreateMutexW(None, false, &HSTRING::from(name)) }
        .or_shell(&format!("뮤텍스 만들기 {name}"))?;
    // SAFETY: 바로 앞 CreateMutexW 의 마지막 오류 (다른 API 호출 없음).
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = OwnedHandle(raw);
    Ok((!existed).then_some(handle))
}

/// [`wait_pumping`] 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    /// `handles[i]` 신호.
    Signaled(usize),
    /// 시간 초과.
    TimedOut,
    /// `WM_QUIT` 을 받음 (메시지 루프를 끝내야 함).
    Quit,
    /// 대기 실패.
    Failed,
}

/// `handles` 중 하나가 신호되거나 `timeout` 이 지날 때까지, 이 스레드의 메시지 (COM STA 호출 포함) 를
/// 처리하며 기다린다 (리뷰 M10: STA 작업 스레드는 `Condvar` 대신 이 방식으로 대기).
pub fn wait_pumping(handles: &[HANDLE], timeout: Option<Duration>) -> WaitOutcome {
    let deadline = timeout.map(|t| Instant::now() + t);
    loop {
        let remaining = deadline.map(|d| d.saturating_duration_since(Instant::now()));
        // SAFETY: 호출 측이 넘긴 열린 핸들 목록 (호출 동안 유효), 문서화된 플래그.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(handles),
                millis(remaining),
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        let index = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index < handles.len() {
            return WaitOutcome::Signaled(index);
        }
        if index == handles.len() {
            if pump_messages() {
                return WaitOutcome::Quit;
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return WaitOutcome::TimedOut;
            }
            continue;
        }
        let abandoned = result.0.wrapping_sub(WAIT_ABANDONED.0) as usize;
        return if abandoned < handles.len() {
            WaitOutcome::Signaled(abandoned)
        } else if result == WAIT_TIMEOUT {
            WaitOutcome::TimedOut
        } else {
            debug_assert!(result == WAIT_FAILED || result.0 > WAIT_ABANDONED.0);
            WaitOutcome::Failed
        };
    }
}

/// 대기 중인 메시지를 모두 처리한다. `true` = `WM_QUIT` 을 받음.
pub fn pump_messages() -> bool {
    let mut msg = MSG::default();
    loop {
        // SAFETY: 이 스레드의 메시지 큐에서 꺼낸다 (msg 는 지역 변수).
        let got = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) };
        if !got.as_bool() {
            return false;
        }
        if msg.message == WM_QUIT {
            return true;
        }
        // SAFETY: 방금 꺼낸 메시지를 그대로 넘긴다.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
