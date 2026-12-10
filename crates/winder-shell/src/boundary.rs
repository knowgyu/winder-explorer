//! 오류 경계 · 패닉 훅 (C-12 ErrorBoundary, LC-05, BR-F-10 ~ BR-F-16, AC-31-1 · AC-31-2, NFR-08).
//!
//! - [`guard`]: 셸 · COM 호출 묶음의 경계. 패닉 → `AppError::Panic` (Error 로그), 오류 → 오류 수준에
//!   맞게 로그 (취소는 기록 안 함, BR-F-16)
//! - [`guard_callback`] · [`guard_callback_hr`]: 앱이 구현한 COM 콜백 진입점. 패닉 → Error 로그 +
//!   `E_FAIL` 반환 (패닉이 COM 경계를 넘지 않음, BR-F-11)
//! - [`catch_panic`]: 위 둘과 창 프로시저 · 작업 실행이 함께 쓰는 패닉 포착
//! - [`install_panic_hook`]: 로그만 남기는 패닉 훅 (대화상자 없음, 재진입 방지, BR-F-14 · 15)
//!
//! 패닉 1건 = Error 로그 1줄 (NFR-08 합격 기준): 훅이 패닉 위치 · 경계 이름과 함께 기록하고, 경계는
//! 훅이 이미 기록한 패닉을 다시 기록하지 않는다. 훅이 없으면 (시험 등) 경계가 기록한다.

use std::any::Any;
use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo};
use std::sync::Once;

use winder_core::error::{AppError, AppResult, ErrorKind, PanicHookGuard, Site, panic_message};
use winder_core::log::LogLevel;
use windows::Win32::Foundation::{E_FAIL, WIN32_ERROR};
use windows::core::HRESULT;

use crate::log;

/// 훅이 기록한 마지막 패닉 (같은 스레드의 경계가 읽어 간다).
struct PanicRecord {
    site: Site,
    logged: bool,
}

thread_local! {
    /// 지금 실행 중인 경계 이름 (안쪽이 마지막). 훅이 패닉 줄에 함께 쓴다.
    static BOUNDARIES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static LAST_PANIC: RefCell<Option<PanicRecord>> = const { RefCell::new(None) };
}

/// 경계 이름을 스택에 올리고, 끝나면 (패닉 unwind 포함) 내린다.
struct BoundaryScope;

impl BoundaryScope {
    fn enter(name: &str) -> Self {
        let _ = BOUNDARIES.try_with(|stack| {
            if let Ok(mut stack) = stack.try_borrow_mut() {
                stack.push(name.to_owned());
            }
        });
        BoundaryScope
    }
}

impl Drop for BoundaryScope {
    fn drop(&mut self) {
        let _ = BOUNDARIES.try_with(|stack| {
            if let Ok(mut stack) = stack.try_borrow_mut() {
                stack.pop();
            }
        });
    }
}

fn take_last_panic() -> Option<PanicRecord> {
    LAST_PANIC
        .try_with(|slot| slot.try_borrow_mut().ok().and_then(|mut s| s.take()))
        .ok()
        .flatten()
}

/// 패닉 값의 `Drop` 이 다시 패닉해도 경계 밖으로 나가지 않게 버린다.
fn drop_payload(payload: Box<dyn Any + Send>) {
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(payload)));
}

/// 패닉 포착 (BR-F-12 · 13). 패닉이면 `AppError::Panic` (위치 = 패닉 위치, 훅이 없으면 호출 위치) 을
/// 돌려주고 Error 로그 1줄을 남긴다 (훅이 이미 남겼으면 다시 쓰지 않음). `name` = 경계 이름 (로그용).
#[track_caller]
pub fn catch_panic<T>(name: &str, f: impl FnOnce() -> T) -> AppResult<T> {
    let caller = Site::caller();
    let _ = take_last_panic();
    let scope = BoundaryScope::enter(name);
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    drop(scope);
    match result {
        Ok(value) => Ok(value),
        Err(payload) => {
            let (site, logged) = match take_last_panic() {
                Some(record) => (record.site, record.logged),
                None => (caller, false),
            };
            let error = AppError::from_panic(payload.as_ref(), site);
            drop_payload(payload);
            if !logged {
                log::write_at(
                    LogLevel::Error,
                    &error.site,
                    &format!("패닉 (경계 {name}): {}", error.context),
                );
            }
            Err(error)
        }
    }
}

/// 셸 · COM 호출 경계 (BR-F-10 · 12, AC-31-1). 패닉 → `AppError::Panic`, 해당 기능만 실패하고 프로세스는
/// 유지된다. 오류는 수준 ([`AppError::log_level`]) 에 맞게 1줄 기록한다 (취소 = 기록 안 함).
#[track_caller]
pub fn guard<T>(name: &str, f: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
    match catch_panic(name, f) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            // 안쪽 경계에서 잡은 패닉은 그곳에서 이미 기록했다.
            if error.kind != ErrorKind::Panic {
                log_error(name, &error);
            }
            Err(error)
        }
        Err(panic) => Err(panic),
    }
}

/// 오류 1건을 수준에 맞게 기록 (취소 = 기록 안 함, BR-F-16 · 37).
pub fn log_error(name: &str, error: &AppError) {
    if let Some(level) = error.log_level() {
        log::write_at(level, &error.site, &format!("{name}: {error}"));
    }
}

/// 앱이 구현한 COM 콜백 진입점 (BR-F-11, AC-31-2). 패닉 → Error 로그 + `E_FAIL`. 패닉이 아닌 오류는
/// 그대로 돌려준다 (`E_NOTIMPL` · `S_FALSE` 등 정상 응답이 많아 기록하지 않음).
#[track_caller]
pub fn guard_callback<T>(
    name: &str,
    f: impl FnOnce() -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    match catch_panic(name, f) {
        Ok(result) => result,
        Err(_) => Err(E_FAIL.into()),
    }
}

/// [`guard_callback`] 의 HRESULT 판 (`HRESULT` 를 직접 돌려주는 콜백용).
#[track_caller]
pub fn guard_callback_hr(name: &str, f: impl FnOnce() -> HRESULT) -> HRESULT {
    catch_panic(name, f).unwrap_or(E_FAIL)
}

static HOOK: Once = Once::new();

/// 패닉 훅 설치 (BR-F-01 두 번째 단계, BR-F-14 · 15). 여러 번 불러도 1번만 설치한다.
///
/// 훅은 Error 로그 1줄 (패닉 위치, 실행 중이던 경계 이름, 스레드 이름, 메시지) 만 쓰고 대화상자를
/// 띄우지 않는다. 같은 스레드에서 훅 안의 패닉은 기록하지 않고 (재진입 방지), 훅 안의 실패는 무시한다.
/// 이전 훅 (기본 훅 = 표준 오류 출력, 창 없는 release 에서는 출력 없음) 은 이어서 부른다.
pub fn install_panic_hook() {
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if let Some(_reentry) = PanicHookGuard::enter() {
                record_panic(info);
            }
            previous(info);
        }));
    });
}

fn record_panic(info: &PanicHookInfo<'_>) {
    let site = info.location().map_or_else(
        || Site {
            file: "<unknown>".to_owned(),
            line: 0,
        },
        Site::from_location,
    );
    let message = info
        .payload_as_str()
        .map_or_else(|| panic_message(info.payload()), str::to_owned);
    let boundary = BOUNDARIES
        .try_with(|stack| stack.try_borrow().ok().and_then(|s| s.last().cloned()))
        .ok()
        .flatten();
    let thread = std::thread::current();
    // check:diagnostic-context: 패닉 로그 줄의 스레드 이름 대체 문구.
    let thread_name = thread.name().unwrap_or("이름 없음");
    let text = match boundary {
        // check:diagnostic-context: 패닉 로그 줄 (바로 아래 `write_at`).
        Some(name) => format!("패닉 (경계 {name}, 스레드 {thread_name}): {message}"),
        None => format!("패닉 (경계 밖, 스레드 {thread_name}): {message}"),
    };
    log::write_at(LogLevel::Error, &site, &text);
    let _ = LAST_PANIC.try_with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            *slot = Some(PanicRecord { site, logged: true });
        }
    });
}

/// HRESULT 오류 → `AppError { kind: Shell(hr) }` (BR-F-10). `context` = 무엇을 하다 실패했는지.
#[track_caller]
pub fn shell_error(hr: HRESULT, context: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Shell(hr.0), context)
}

/// Win32 오류 코드 → `AppError { kind: Io }` (레지스트리 · 파일 등). 맥락 뒤에 코드와 설명을 붙인다.
#[track_caller]
pub fn win32_error(code: WIN32_ERROR, context: &str) -> AppError {
    let hr = code.to_hresult();
    AppError::new(
        ErrorKind::Io,
        format!(
            "{context}: Win32 오류 {} ({})",
            code.0,
            hr.message().trim_end()
        ),
    )
}

/// `windows::core::Result` → `AppResult` (BR-F-10). 오류 위치 = 이 메서드를 부른 곳.
pub trait ShellResultExt<T> {
    /// HRESULT 오류를 `ErrorKind::Shell(hr)` 로 바꾼다. 맥락 뒤에 시스템 설명 문구를 붙인다.
    fn or_shell(self, context: &str) -> AppResult<T>;
}

impl<T> ShellResultExt<T> for windows::core::Result<T> {
    #[track_caller]
    fn or_shell(self, context: &str) -> AppResult<T> {
        match self {
            Ok(value) => Ok(value),
            Err(error) => {
                let detail = error.message();
                let detail = detail.trim_end();
                let text = if detail.is_empty() {
                    context.to_owned()
                } else {
                    format!("{context}: {detail}")
                };
                Err(AppError::at(
                    ErrorKind::Shell(error.code().0),
                    text,
                    Site::caller(),
                ))
            }
        }
    }
}
