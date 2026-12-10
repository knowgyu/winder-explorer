//! 시스템 정보 · 경로 · 시각 (C-17 SystemPaths 일부, BR-F-03 · 04, NFR-12).
//!
//! - OS 버전 = `RtlGetVersion` (매니페스트 호환 모드의 영향을 받지 않는 실제 빌드, 판정은
//!   `winder_core::os::is_supported_build`)
//! - 앱 폴더 = `%LOCALAPPDATA%\Winder` (알려진 폴더 API), 로그 폴더 = 그 아래 `logs` (BR-F-22)
//! - exe 경로 = `GetModuleFileNameW` (실행 단축키 Run 값 · 상주 프로세스 시작에 사용)
//! - 새 창 (U2 Ctrl+N, BR-N-54 · NFR-07) = 현재 exe 를 새 프로세스로 (`CreateProcessW`, 큰따옴표로 감싼 인수
//!   1개) + `AllowSetForegroundWindow`. 인수 따옴표 규칙 = [`quote_arg`] (순수)

use std::mem::size_of;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use winder_core::error::{AppError, AppResult};
use winder_core::log::LOG_DIR;
use winder_core::verify::VERIFICATION_LOG;
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{GetCurrentThreadId, PROCESS_CREATION_FLAGS};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use crate::boundary::ShellResultExt;
use crate::com::take_co_string;

/// 앱 폴더 이름 (`%LOCALAPPDATA%` 아래).
pub const APP_DIR_NAME: &str = "Winder";

/// OS 버전 (`RtlGetVersion`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsInfo {
    /// 주 버전 (Windows 11 = 10).
    pub major: u32,
    /// 부 버전.
    pub minor: u32,
    /// 빌드 번호 (22621 = Windows 11 22H2, NFR-12).
    pub build: u32,
}

/// 실제 OS 버전 (BR-F-01 OS 확인 단계).
pub fn os_info() -> AppResult<OsInfo> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: 크기 필드를 채운 OSVERSIONINFOW 를 넘긴다 (문서: 크기가 맞으면 항상 성공).
    let status = unsafe { RtlGetVersion(&mut info) };
    if status.is_err() {
        return Err(AppError::unsupported(format!(
            "OS 버전을 읽지 못했습니다 (NTSTATUS 0x{:08X})",
            status.0 as u32
        )));
    }
    Ok(OsInfo {
        major: info.dwMajorVersion,
        minor: info.dwMinorVersion,
        build: info.dwBuildNumber,
    })
}

/// OS 빌드 번호 (C-17 `os_build`).
pub fn os_build() -> AppResult<u32> {
    os_info().map(|info| info.build)
}

/// `%LOCALAPPDATA%` (알려진 폴더 `FOLDERID_LocalAppData`).
pub fn local_app_data() -> AppResult<PathBuf> {
    // SAFETY: 알려진 폴더 GUID 상수의 주소, 기본 플래그, 현재 사용자 토큰 (None).
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }
        .or_shell("LOCALAPPDATA 폴더 찾기")?;
    // SAFETY: SHGetKnownFolderPath 가 돌려준 CoTaskMemAlloc 문자열, 이 뒤로 쓰지 않는다.
    let path = unsafe { take_co_string(raw) };
    Ok(PathBuf::from(path))
}

/// 앱 폴더 `%LOCALAPPDATA%\Winder` (만들지는 않음).
pub fn app_data_dir() -> AppResult<PathBuf> {
    Ok(local_app_data()?.join(APP_DIR_NAME))
}

/// 로그 폴더 `%LOCALAPPDATA%\Winder\logs` (BR-F-22, 만들지는 않음).
pub fn log_dir() -> AppResult<PathBuf> {
    Ok(local_app_data()?.join(LOG_DIR))
}

/// 검증 보고서 파일 `%LOCALAPPDATA%\Winder\verify\verification-log.md` (debug 검증 메뉴).
pub fn verification_log_path() -> AppResult<PathBuf> {
    Ok(local_app_data()?.join(VERIFICATION_LOG))
}

/// 현재 실행 파일 전체 경로 (`GetModuleFileNameW`, 긴 경로면 버퍼를 늘려 다시 읽음).
pub fn exe_path() -> AppResult<PathBuf> {
    let mut capacity = 512usize;
    loop {
        let mut buffer = vec![0u16; capacity];
        // SAFETY: 이 프로세스의 exe 모듈 (None), 버퍼 길이는 슬라이스가 알려 준다.
        let len =
            unsafe { windows::Win32::System::LibraryLoader::GetModuleFileNameW(None, &mut buffer) }
                as usize;
        if len == 0 {
            return Err(AppError::io("실행 파일 경로를 읽지 못했습니다"));
        }
        if len < capacity {
            return Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len])));
        }
        if capacity >= 32_768 {
            return Err(AppError::io("실행 파일 경로가 너무 깁니다"));
        }
        capacity *= 2;
    }
}

/// 지금 시각 (UTC, UNIX epoch 밀리초). 로그 · 백업 시각 · 휴지통 삭제 시작 시각에 쓴다.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// 현재 스레드 ID (로그 `tid=`).
pub fn current_thread_id() -> u32 {
    // SAFETY: 인수 없는 조회 함수.
    unsafe { GetCurrentThreadId() }
}

/// 명령줄 인수 1개를 큰따옴표로 감싼다 (`CommandLineToArgvW` · Rust 표준 인수 해석 규칙): 안쪽 `"` 는 `\"`,
/// `"` 앞 · 끝의 역슬래시는 두 배로 (`C:\` → `"C:\\"`). Windows 파일 이름에는 `"` 가 없지만 셸 파싱 이름
/// 전체를 안전하게 넘기려고 일반 규칙을 따른다 (BR-N-54, nfr-design-patterns 4절).
pub fn quote_arg(arg: &str) -> String {
    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                quoted.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.extend(std::iter::repeat_n('\\', backslashes));
                quoted.push(c);
                backslashes = 0;
            }
        }
    }
    quoted.extend(std::iter::repeat_n('\\', backslashes * 2));
    quoted.push('"');
    quoted
}

/// 새 Winder 창 (Ctrl+N, `Effect::LaunchNewWindow`, BR-N-54 · NFR-07): 현재 exe 를 새 프로세스로 실행하고
/// 앞에 뜰 권한을 넘긴다. `arg` = 활성 pane 위치의 파싱 이름 (없으면 인수 없음 = 시작 위치), `options` = 경로 앞에 붙일`r`n/// 옵션 (U5 `--layout` · `--ratios`, BR-S-24). 반환 = 새 프로세스 ID.
pub fn launch_new_window(arg: Option<&str>, options: &[String]) -> AppResult<u32> {
    let exe = exe_path()?;
    let mut command = quote_arg(&exe.display().to_string());
    for option in options {
        command.push(' ');
        command.push_str(&quote_arg(option));
    }
    if let Some(arg) = arg {
        command.push(' ');
        command.push_str(&quote_arg(arg));
    }
    let (process, pid) =
        crate::agent::spawn_process(&exe, &command, PROCESS_CREATION_FLAGS(0), None)?;
    drop(process);
    // SAFETY: 방금 만든 프로세스 ID (사용자 입력을 받은 이 프로세스가 앞 창 권한을 넘긴다). 실패해도 창은 뜬다.
    let _ = unsafe { AllowSetForegroundWindow(pid) };
    Ok(pid)
}
