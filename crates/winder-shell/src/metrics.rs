//! 측정 (LC-12 Metrics 의 시스템 조회 부분, NFR-01 · NFR-04 · NFR-18, AC-33-3).
//!
//! - 메모리 = `GetProcessMemoryInfo` + `PROCESS_MEMORY_COUNTERS_EX2` 의 `PrivateWorkingSetSize` (요구 정의와
//!   같은 지표), 참고로 `PrivateUsage`
//! - 프로세스 시작 후 시간 = `GetProcessTimes` 의 생성 시각 → 지금 (`GetSystemTimePreciseAsFileTime`),
//!   시작 요약 로그의 `process=..ms` · `ready=..ms` (BR-F-02, NFR-01 측정 정의)
//!
//! 수집 · 보고서 기록은 `winder-app` (unsafe 금지) 가 이 함수들로 한다.

use std::mem::size_of;
use std::time::Duration;

use winder_core::error::{AppError, AppResult};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::boundary::ShellResultExt;
use crate::sync::OwnedHandle;

/// 이 프로세스의 메모리 (바이트).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUsage {
    /// 개인 작업 집합 (`PrivateWorkingSetSize`, NFR-04 ≤ 100MB, 상주 프로세스 NFR-18 ≤ 10MB).
    pub private_working_set: u64,
    /// 개인 커밋 (`PrivateUsage`, 참고).
    pub private_usage: u64,
}

impl MemoryUsage {
    /// 개인 작업 집합 MB (보고서 표기).
    pub fn private_working_set_mb(&self) -> f64 {
        self.private_working_set as f64 / (1024.0 * 1024.0)
    }
}

/// 이 프로세스의 메모리 (LC-12).
pub fn memory_usage() -> AppResult<MemoryUsage> {
    // SAFETY: 현재 프로세스 의사 핸들 (닫지 않음).
    read_memory(unsafe { GetCurrentProcess() })
}

/// 다른 프로세스의 메모리 (실행 단축키 상주 프로세스 NFR-18 측정 등). 같은 사용자의 프로세스만.
pub fn process_memory_usage(pid: u32) -> AppResult<MemoryUsage> {
    // SAFETY: 조회 권한만 요청, 성공한 핸들은 OwnedHandle 이 닫는다.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .or_shell(&format!("프로세스 열기 (PID {pid})"))?;
    // SAFETY: OpenProcess 가 돌려준 핸들, 소유권을 넘긴다.
    let process = unsafe { OwnedHandle::from_raw(raw) }
        .ok_or_else(|| AppError::io(format!("프로세스 핸들 없음 (PID {pid})")))?;
    read_memory(process.raw())
}

fn read_memory(process: HANDLE) -> AppResult<MemoryUsage> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // SAFETY: 열린 프로세스 핸들, 바인딩이 받는 기본 구조체 포인터로 EX2 를 넘기고 EX2 크기를 알려 준다
    // (문서화된 확장 구조체 사용법).
    unsafe {
        GetProcessMemoryInfo(
            process,
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        )
    }
    .or_shell("메모리 사용량 읽기")?;
    Ok(MemoryUsage {
        private_working_set: counters.PrivateWorkingSetSize as u64,
        private_usage: counters.PrivateUsage as u64,
    })
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// 프로세스 생성 시각부터 지금까지 (NFR-01 측정 기준, 설계 Q8-A).
pub fn since_process_start() -> AppResult<Duration> {
    let (mut creation, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: 현재 프로세스 의사 핸들 (닫지 않음), out 변수 4개는 지역.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .or_shell("프로세스 생성 시각 읽기")?;
    // SAFETY: 인수 없는 시각 조회.
    let now = ticks(unsafe { GetSystemTimePreciseAsFileTime() });
    Ok(Duration::from_nanos(
        now.saturating_sub(ticks(creation)) * 100,
    ))
}
