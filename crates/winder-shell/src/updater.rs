//! check:worker-module
//! 자동 업데이트 받기 · 교체 (U20, FR-63 ~ 66). 판단 (버전 · 정보 파일 · 주기) 은 `winder_core::update`.
//!
//! - 확인 = 작업 스레드에서 [`check_and_stage`]: 최신 태그 (`releases/latest` 리디렉션, 실패하면 API) → 새 버전이면
//!   그 태그의 `winder-update.txt` → 실행 파일을 받아 SHA-256 확인 → `%LOCALAPPDATA%\Winder\update\winder-<버전>.exe`
//!   + `pending.txt` (받은 exe 경로 포함). 주기 · 시간대는 [`due`] (창이 열려 있는 동안 화면 계층이 다시 부름)
//! - 적용 = 시작 직후 [`apply_pending`]: 받은 exe 와 같은 경로로 시작했고 새 버전 · 해시가 맞으면 지금 exe 를
//!   `winder.exe.old-<pid>` 로 이름을 바꾸고 (실행 중인 파일도 이름은 바꿀 수 있음) 새 파일을 그 자리에 복사한
//!   뒤 새 exe 경로를 돌려준다 (호출한 쪽이 같은 인수로 다시 실행하고 끝냄). 실패하면 원래 이름으로 되돌린다
//! - 통신 = WinHTTP (HTTPS, 리디렉션 따라감), 해시 = BCrypt SHA-256. 새 crate 없음

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use winder_core::error::{AppError, AppResult};
use winder_core::update::{
    MAX_EXE_BYTES, MAX_MANIFEST_BYTES, Manifest, Pending, Version, check_due, is_newer,
    latest_release_api_url, latest_release_page_url, manifest_url, tag_from_location,
    tag_from_release_json,
};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{HSTRING, PCWSTR};

use crate::{log_info, log_warn, system};

const UPDATE_DIR: &str = "update";
const PENDING_FILE: &str = "pending.txt";
const LAST_CHECK_FILE: &str = "last-check.txt";

/// 업데이트 폴더 `%LOCALAPPDATA%\Winder\update` (만들지는 않음).
pub fn update_dir() -> AppResult<PathBuf> {
    Ok(system::app_data_dir()?.join(UPDATE_DIR))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 확인할 때인지 (마지막 확인 기록 · 현지 시각 기준, 08 ~ 18시 사이 2시간마다).
pub fn due() -> bool {
    let last = update_dir()
        .ok()
        .and_then(|dir| fs::read_to_string(dir.join(LAST_CHECK_FILE)).ok())
        .and_then(|text| text.trim().parse::<u64>().ok());
    // SAFETY: 인수 없는 시각 조회.
    let hour = u32::from(unsafe { GetLocalTime() }.wHour);
    check_due(last, now_secs(), hour)
}

/// 최신 Release 태그를 `releases/latest` 리디렉션에서 읽는다 (GitHub API 호출 한도와 무관).
pub fn latest_version_by_redirect() -> AppResult<Version> {
    let location = redirect_location(&latest_release_page_url())?;
    tag_from_location(&location)
        .ok_or_else(|| AppError::io(format!("최신 Release 주소에 태그가 없습니다: {location}")))
}

/// 최신 Release 태그: 리디렉션 ([`latest_version_by_redirect`]), 읽지 못하면 GitHub API.
fn latest_version() -> AppResult<Version> {
    match latest_version_by_redirect() {
        Ok(version) => Ok(version),
        Err(error) => {
            log_warn!("최신 Release 리디렉션 확인 실패, API 로 다시 확인: {error}");
            let json = http_get(&latest_release_api_url(), MAX_MANIFEST_BYTES * 64)?;
            tag_from_release_json(&String::from_utf8_lossy(&json))
                .ok_or_else(|| AppError::io("최신 Release 태그를 읽지 못했습니다"))
        }
    }
}

/// 확인 · 받기 (작업 스레드). 반환 = 받아 둔 (또는 이미 받아 둔) 새 버전, 새 버전이 없으면 `None`.
pub fn check_and_stage(current: &str) -> AppResult<Option<String>> {
    let dir = update_dir()?;
    fs::create_dir_all(&dir).map_err(|e| AppError::io(format!("업데이트 폴더 만들기: {e}")))?;
    let _ = fs::write(dir.join(LAST_CHECK_FILE), now_secs().to_string());
    let base = source_base();
    let url = match base.as_deref() {
        Some(b) => format!("{b}/{}", winder_core::update::MANIFEST_NAME),
        None => {
            // `releases/latest/download/...` 는 캐시 때문에 이전 버전을 가리킬 수 있어 태그를 먼저 확인.
            let latest = latest_version()?;
            if !is_newer(current, latest) {
                return Ok(None);
            }
            manifest_url(latest)
        }
    };
    let text = String::from_utf8(http_get(&url, MAX_MANIFEST_BYTES)?)
        .map_err(|_| AppError::io("업데이트 정보가 UTF-8 이 아닙니다"))?;
    let Some(manifest) = Manifest::parse(&text) else {
        return Err(AppError::io("업데이트 정보 형식이 올바르지 않습니다"));
    };
    if !is_newer(current, manifest.version) {
        return Ok(None);
    }
    let exe = system::exe_path()?.display().to_string();
    let staged = dir.join(staged_name(&manifest));
    let already = read_pending(&dir).is_some_and(|p| p.manifest == manifest && p.exe == exe)
        && fs::read(&staged)
            .is_ok_and(|bytes| sha256_hex(&bytes).as_deref() == Ok(&manifest.sha256));
    if !already {
        let url = base.as_deref().map_or_else(
            || manifest.asset_url(),
            |b| format!("{b}/{}", manifest.file),
        );
        let bytes = http_get(&url, MAX_EXE_BYTES)?;
        if sha256_hex(&bytes)? != manifest.sha256 {
            return Err(AppError::io(
                "받은 파일의 SHA-256 이 업데이트 정보와 다릅니다",
            ));
        }
        fs::write(&staged, &bytes).map_err(|e| AppError::io(format!("받은 파일 저장: {e}")))?;
        let pending = Pending {
            manifest: manifest.clone(),
            exe,
        };
        fs::write(dir.join(PENDING_FILE), pending.to_text())
            .map_err(|e| AppError::io(format!("업데이트 기록 저장: {e}")))?;
        log_info!(
            "새 버전 {} 을 받았습니다 (다음 시작 때 적용)",
            manifest.version
        );
    }
    Ok(Some(manifest.version.to_string()))
}

/// 시작 직후 (주 창 · 상주 실행 모드): 받아 둔 새 버전이 있으면 이 exe 를 바꾼다. 반환 = 다시 실행할 exe.
/// 새 버전이 아니거나 이미 적용됐으면 받아 둔 파일 · 남은 `.old-*` 파일을 정리한다.
pub fn apply_pending(current: &str) -> Option<PathBuf> {
    let exe = system::exe_path().ok()?;
    cleanup_old(&exe);
    let dir = update_dir().ok()?;
    let pending = read_pending(&dir)?;
    let staged = dir.join(staged_name(&pending.manifest));
    if !is_newer(current, pending.manifest.version) {
        let _ = fs::remove_file(&staged); // check:allow-own-file
        let _ = fs::remove_file(dir.join(PENDING_FILE)); // check:allow-own-file
        return None;
    }
    if !same_path(&exe, Path::new(&pending.exe)) {
        return None;
    }
    let bytes = fs::read(&staged).ok()?;
    if sha256_hex(&bytes).ok()? != pending.manifest.sha256 {
        log_warn!("받아 둔 업데이트 파일이 손상되어 버립니다");
        let _ = fs::remove_file(&staged); // check:allow-own-file
        let _ = fs::remove_file(dir.join(PENDING_FILE)); // check:allow-own-file
        return None;
    }
    let old = exe.with_extension(format!("exe.old-{}", std::process::id()));
    let renamed = fs::rename(&exe, &old); // check:allow-own-file
    if let Err(error) = renamed {
        log_warn!("업데이트 적용 실패 (이름 바꾸기): {error}");
        return None;
    }
    if let Err(error) = fs::write(&exe, &bytes) {
        log_warn!("업데이트 적용 실패 (새 파일 쓰기): {error}");
        let _ = fs::remove_file(&exe); // check:allow-own-file
        let _ = fs::rename(&old, &exe); // check:allow-own-file
        return None;
    }
    let _ = fs::remove_file(&staged); // check:allow-own-file
    let _ = fs::remove_file(dir.join(PENDING_FILE)); // check:allow-own-file
    log_info!("Winder {} 로 업데이트했습니다", pending.manifest.version);
    Some(exe)
}

/// exe 폴더의 `winder.exe.old-*` 정리 (아직 실행 중이면 지우지 못하고 다음에 다시).
fn cleanup_old(exe: &Path) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    let prefix = format!("{name}.old-").to_ascii_lowercase();
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if file.starts_with(&prefix) {
            let _ = fs::remove_file(entry.path()); // check:allow-own-file
        }
    }
}

fn read_pending(dir: &Path) -> Option<Pending> {
    Pending::parse(&fs::read_to_string(dir.join(PENDING_FILE)).ok()?)
}

fn staged_name(manifest: &Manifest) -> String {
    format!("winder-{}.exe", manifest.version)
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// 시험용 받는 곳 (debug 빌드만): 환경 변수 `WINDER_UPDATE_BASE` = 정보 파일 · 실행 파일이 있는 주소 앞부분.
fn source_base() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("WINDER_UPDATE_BASE")
            .ok()
            .map(|b| b.trim_end_matches('/').to_owned())
    } else {
        None
    }
}

/// SHA-256 (소문자 16진수).
pub fn sha256_hex(bytes: &[u8]) -> AppResult<String> {
    let mut out = [0u8; 32];
    // SAFETY: 운영체제 제공 SHA-256 가짜 핸들, 입력 · 출력 버퍼는 호출 동안 유효.
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) };
    if status.is_err() {
        return Err(AppError::io(format!("SHA-256 계산 실패 ({:#x})", status.0)));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// 주소 나누기: (HTTPS 여부, 호스트, 포트, 경로).
fn split_url(url: &str) -> AppResult<(bool, String, u16, String)> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(AppError::unsupported(format!("지원하지 않는 주소: {url}")));
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (
            host,
            port.parse()
                .map_err(|_| AppError::unsupported(format!("주소의 포트: {url}")))?,
        ),
        None => (authority, if secure { 443 } else { 80 }),
    };
    if !secure && !cfg!(debug_assertions) {
        return Err(AppError::unsupported("HTTPS 가 아닌 주소"));
    }
    Ok((secure, host.to_owned(), port, format!("/{path}")))
}

/// WinHTTP 핸들 (닫기 보장).
struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: WinHTTP 가 돌려준 핸들, 한 번만 닫는다.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn open(handle: *mut core::ffi::c_void, what: &str) -> AppResult<Handle> {
    if handle.is_null() {
        Err(AppError::io(format!(
            "{what} 실패: {}",
            windows::core::Error::from_thread()
        )))
    } else {
        Ok(Handle(handle))
    }
}

/// 응답을 받은 요청 (핸들은 요청 → 연결 → 세션 순으로 닫힘).
struct Exchange {
    request: Handle,
    _connect: Handle,
    _session: Handle,
    status: u32,
}

/// GET 을 보내고 응답 머리까지 받는다. `follow_redirects = false` 면 3xx 를 그대로 돌려준다.
fn send_get(url: &str, follow_redirects: bool) -> AppResult<Exchange> {
    let (secure, host, port, path) = split_url(url)?;
    let agent = HSTRING::from(format!("Winder/{}", env!("CARGO_PKG_VERSION")));
    // SAFETY: WinHTTP 호출 (문자열 · 옵션 버퍼는 호출 동안 유효, 핸들은 `Handle` 이 닫음).
    unsafe {
        let session = open(
            WinHttpOpen(
                &agent,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ),
            "WinHttpOpen",
        )?;
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 60_000);
        let connect = open(
            WinHttpConnect(session.0, &HSTRING::from(host.as_str()), port, 0),
            "WinHttpConnect",
        )?;
        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = open(
            WinHttpOpenRequest(
                connect.0,
                &HSTRING::from("GET"),
                &HSTRING::from(path.as_str()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            ),
            "WinHttpOpenRequest",
        )?;
        if !follow_redirects {
            let option = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&option),
            )
            .map_err(|e| AppError::io(format!("리디렉션 끄기: {e}")))?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| AppError::io(format!("업데이트 서버 연결: {e}")))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| AppError::io(format!("업데이트 서버 응답: {e}")))?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(|e| AppError::io(format!("응답 상태 읽기: {e}")))?;
        Ok(Exchange {
            request,
            _connect: connect,
            _session: session,
            status,
        })
    }
}

/// 리디렉션 응답 (3xx) 의 `Location` 머리 값.
fn redirect_location(url: &str) -> AppResult<String> {
    let exchange = send_get(url, false)?;
    if !(300..400).contains(&exchange.status) {
        return Err(AppError::not_found(format!(
            "{url} 응답 {} (리디렉션 아님)",
            exchange.status
        )));
    }
    let mut buffer = [0u16; 2048];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: 받은 요청 핸들, 버퍼 · 크기는 호출 동안 유효 (크기 = 바이트).
    unsafe {
        WinHttpQueryHeaders(
            exchange.request.0,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr().cast()),
            &mut size,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| AppError::io(format!("Location 읽기: {e}")))?;
    let len = (size as usize / 2).min(buffer.len());
    Ok(String::from_utf16_lossy(&buffer[..len]))
}

/// GET (상태 200 만, `limit` 바이트 넘으면 실패).
pub fn http_get(url: &str, limit: usize) -> AppResult<Vec<u8>> {
    let exchange = send_get(url, true)?;
    if exchange.status != 200 {
        return Err(AppError::not_found(format!(
            "{url} 응답 {}",
            exchange.status
        )));
    }
    let request = &exchange.request;
    // SAFETY: 받은 요청 핸들, 버퍼는 호출 동안 유효.
    unsafe {
        let mut body = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
            .map_err(|e| AppError::io(format!("받기: {e}")))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..read as usize]);
            if body.len() > limit {
                return Err(AppError::io("받는 파일이 너무 큽니다"));
            }
        }
        Ok(body)
    }
}
