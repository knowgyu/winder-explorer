//! 오류 모델 (C-12, BR-F-10 ~ BR-F-16).
//!
//! 셸 · COM 호출 실패, 경계 안에서 잡은 패닉, 시작 단계 실패를 하나의 [`AppError`] 로
//! 표현한다. 실제 경계 (`guard` · `guard_callback` · 패닉 훅) 는 `winder-shell` 이 맡고,
//! 여기는 오류 값 · 패닉 내용 추출 · 훅 재진입 방지 같은 순수 부분만 둔다.

use std::any::Any;
use std::cell::Cell;
use std::fmt;
use std::panic::Location;

use crate::log::LogLevel;
use crate::startup::StartupStage;
use crate::strings::{StrKey, text, text_with};

/// 오류 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// 파일 · 레지스트리 등 입출력 오류.
    Io,
    /// 셸 · COM 호출 실패 (HRESULT, BR-F-10).
    Shell(i32),
    /// 경계 안에서 잡은 패닉 (BR-F-12).
    Panic,
    /// 대상 없음 (휴지통에서 찾지 못함 등, BR-F-52).
    NotFound,
    /// 취소. 오류로 보지 않음: 로그 · 안내 없음 (BR-F-16).
    Cancelled,
    /// 지원하지 않는 환경 · 입력 (허용하지 않는 실행 단축키 조합 등).
    Unsupported,
    /// 시작 필수 단계 실패 (BR-F-05).
    Startup(StartupStage),
}

impl ErrorKind {
    /// 사용자 안내용 이름 (문자열 표).
    pub fn label(self) -> String {
        match self {
            ErrorKind::Io => text(StrKey::ErrorIo).to_owned(),
            ErrorKind::Shell(hr) => {
                text_with(StrKey::ErrorShell, &[&format!("0x{:08X}", hr as u32)])
            }
            ErrorKind::Panic => text(StrKey::ErrorPanic).to_owned(),
            ErrorKind::NotFound => text(StrKey::ErrorNotFound).to_owned(),
            ErrorKind::Cancelled => text(StrKey::ErrorCancelled).to_owned(),
            ErrorKind::Unsupported => text(StrKey::ErrorUnsupported).to_owned(),
            ErrorKind::Startup(stage) => text_with(StrKey::ErrorStartup, &[stage.display_name()]),
        }
    }
}

/// 로그용 짧은 표기 (`io`, `shell hr=0x80004005` 등).
impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::Io => f.write_str("io"),
            ErrorKind::Shell(hr) => write!(f, "shell hr=0x{:08X}", *hr as u32),
            ErrorKind::Panic => f.write_str("panic"),
            ErrorKind::NotFound => f.write_str("not found"),
            ErrorKind::Cancelled => f.write_str("cancelled"),
            ErrorKind::Unsupported => f.write_str("unsupported"),
            ErrorKind::Startup(stage) => write!(f, "startup {}", stage.name()),
        }
    }
}

/// 오류 발생 위치 (`file:line`). 패닉 위치는 패닉 훅이 넘겨 주므로 소유 문자열로 보관한다.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Site {
    /// 소스 파일 경로.
    pub file: String,
    /// 줄 번호.
    pub line: u32,
}

impl Site {
    /// 이 함수를 부른 위치 (`#[track_caller]` 전파).
    #[track_caller]
    pub fn caller() -> Self {
        Self::from_location(Location::caller())
    }

    /// 표준 라이브러리 위치 값에서 변환 (패닉 훅의 위치 등).
    pub fn from_location(location: &Location<'_>) -> Self {
        Self {
            file: location.file().to_owned(),
            line: location.line(),
        }
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// 앱 공통 오류 (`kind` + 맥락 문장 + 발생 위치).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    /// 오류 종류.
    pub kind: ErrorKind,
    /// 무엇을 하다 실패했는지 (경로 · 단계 등).
    pub context: String,
    /// 발생 위치 (패닉이면 패닉 위치).
    pub site: Site,
}

impl AppError {
    /// 호출 위치를 담은 오류.
    #[track_caller]
    pub fn new(kind: ErrorKind, context: impl Into<String>) -> Self {
        Self {
            kind,
            context: context.into(),
            site: Site::caller(),
        }
    }

    /// 위치를 지정한 오류 (패닉 위치 등).
    pub fn at(kind: ErrorKind, context: impl Into<String>, site: Site) -> Self {
        Self {
            kind,
            context: context.into(),
            site,
        }
    }

    /// 입출력 오류.
    #[track_caller]
    pub fn io(context: impl Into<String>) -> Self {
        Self::new(ErrorKind::Io, context)
    }

    /// 대상 없음.
    #[track_caller]
    pub fn not_found(context: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, context)
    }

    /// 지원하지 않는 환경 · 입력.
    #[track_caller]
    pub fn unsupported(context: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unsupported, context)
    }

    /// 취소 (BR-F-16).
    #[track_caller]
    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "cancelled")
    }

    /// 경계에서 잡은 패닉 → `Panic` 오류 (BR-F-12). `site` = 패닉 위치 (모르면 경계 위치).
    pub fn from_panic(payload: &(dyn Any + Send), site: Site) -> Self {
        Self::at(ErrorKind::Panic, panic_message(payload), site)
    }

    /// 취소 여부 (BR-F-16: 취소는 로그 · 안내 대상 아님).
    pub fn is_cancelled(&self) -> bool {
        self.kind == ErrorKind::Cancelled
    }

    /// 이 오류를 기록할 수준 (BR-F-16 · BR-F-37): 취소 = 기록 안 함, 패닉 = Error, 그 밖 = Warn.
    pub fn log_level(&self) -> Option<LogLevel> {
        match self.kind {
            ErrorKind::Cancelled => None,
            ErrorKind::Panic | ErrorKind::Startup(_) => Some(LogLevel::Error),
            _ => Some(LogLevel::Warn),
        }
    }

    /// 사용자 안내용 짧은 요약 (`맥락 (종류)`).
    pub fn summary(&self) -> String {
        if self.context.is_empty() {
            self.kind.label()
        } else {
            format!("{} ({})", self.context, self.kind.label())
        }
    }
}

/// 로그용 표기: `<종류>: <맥락> (<file>:<line>)`.
impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} ({})", self.kind, self.context, self.site)
    }
}

impl std::error::Error for AppError {}

/// `Result<T, AppError>` 줄임.
pub type AppResult<T> = Result<T, AppError>;

/// 패닉 값에서 메시지 추출 (`panic!` 의 `&str` · `String`, 그 밖은 고정 문구).
pub fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        // check:diagnostic-context: 패닉 내용을 대신하는 진단 문구 (AppError 문맥 · 로그).
        "<문자열이 아닌 패닉 값>".to_owned()
    }
}

thread_local! {
    static IN_PANIC_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// 패닉 훅 재진입 방지 (BR-F-15).
///
/// 훅 안에서 다시 패닉이 나면 같은 스레드의 두 번째 진입은 `None` 을 받아 기록을 건너뛴다.
/// 스레드 종료 중 (thread-local 해제 후) 에도 `None` 을 돌려 훅이 실패하지 않게 한다.
#[derive(Debug)]
pub struct PanicHookGuard {
    _private: (),
}

impl PanicHookGuard {
    /// 진입 시도. 이미 이 스레드에서 훅을 실행 중이면 `None`.
    pub fn enter() -> Option<Self> {
        let entered = IN_PANIC_HOOK
            .try_with(|flag| !flag.replace(true))
            .unwrap_or(false);
        entered.then_some(Self { _private: () })
    }
}

impl Drop for PanicHookGuard {
    fn drop(&mut self) {
        let _ = IN_PANIC_HOOK.try_with(|flag| flag.set(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_message_reads_str_and_string_payloads() {
        let caught = std::panic::catch_unwind(|| panic!("boom")).unwrap_err();
        assert_eq!(panic_message(caught.as_ref()), "boom");
        let caught = std::panic::catch_unwind(|| panic!("{} {}", "formatted", 1)).unwrap_err();
        assert_eq!(panic_message(caught.as_ref()), "formatted 1");
        let caught = std::panic::catch_unwind(|| std::panic::panic_any(7_u8)).unwrap_err();
        assert_eq!(panic_message(caught.as_ref()), "<문자열이 아닌 패닉 값>");
    }

    #[test]
    fn hook_guard_blocks_reentry_on_the_same_thread() {
        let first = PanicHookGuard::enter();
        assert!(first.is_some());
        assert!(PanicHookGuard::enter().is_none());
        drop(first);
        assert!(PanicHookGuard::enter().is_some());
    }

    #[test]
    fn cancelled_is_not_logged_and_panic_is_an_error() {
        assert_eq!(AppError::cancelled().log_level(), None);
        let panic = AppError::at(ErrorKind::Panic, "x", Site::caller());
        assert_eq!(panic.log_level(), Some(LogLevel::Error));
        assert_eq!(AppError::io("x").log_level(), Some(LogLevel::Warn));
    }

    #[test]
    fn site_records_the_caller() {
        let error = AppError::not_found("x");
        assert!(error.site.file.ends_with("error.rs"));
        assert!(error.to_string().starts_with("not found: x ("));
    }
}
