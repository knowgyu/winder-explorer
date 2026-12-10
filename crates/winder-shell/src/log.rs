//! Logger (C-20, LC-07, BR-F-20 ~ BR-F-25, NFR-10, AC-32-1 ~ AC-32-3).
//!
//! - 한 줄 형식 · 순환 계획 · 실패 쉼 판정 = `winder_core::log` (순수 계산). 여기는 파일 입출력만
//! - 줄마다 파일을 추가 전용 (`FILE_APPEND_DATA`, 표준 라이브러리 `append`) 으로 열고 한 줄 전체를 한 번에
//!   쓴 뒤 닫는다 (BR-F-24): 여러 프로세스가 같은 파일에 써도 줄이 섞이지 않고, 순환 뒤 옛 파일에 계속
//!   쓰지 않는다. 다른 프로세스가 연 파일도 이름을 바꿀 수 있게 삭제 공유로 연다 (표준 라이브러리 기본값)
//! - 순환 (BR-F-22 · 23): 크기가 넘으면 이름 있는 뮤텍스 [`ROTATE_MUTEX_NAME`] 을 1초까지 기다려 잡고,
//!   크기를 다시 확인한 뒤 계획대로 지우고 이름을 바꾼다. 못 잡으면 순환을 건너뛰고 계속 쓴다
//! - 실패 (BR-F-25): 그 줄은 디버거 출력 (`OutputDebugStringW`) 으로만 쓰고, 연속 3회 실패하면 30초 동안
//!   파일 쓰기를 쉰다. 로그 폴더를 만들 수 없으면 디버거 출력만 쓴다 (BR-F-03)
//! - 기록 수준 (BR-F-20): release = Error · Warn + 시작 요약 1줄 ([`write_forced`]), debug = 전체
//! - 프로세스 전역 Logger 1개 ([`init`]) 와 기록 매크로 ([`log_error!`] 등, 위치 = 매크로를 쓴 곳).
//!   초기화 전 기록은 디버거 출력으로 간다

use std::cell::Cell;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use winder_core::error::Site;
pub use winder_core::log::LogLevel;
use winder_core::log::{
    LINE_END, LOG_ROTATE_LOCK_TIMEOUT, LogIndex, LogRecord, RotationLimits, RotationPlan,
    WriteBackoff, format_line, log_file_name, needs_rotation, parse_log_file_name, rotation_plan,
    should_write,
};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::core::HSTRING;

use crate::sync::NamedMutexGuard;
use crate::system;

/// 로그 순환 잠금 이름 (LC-07, 사용자 세션 범위).
pub const ROTATE_MUTEX_NAME: &str = r"Local\Winder.LogRotate";

/// 순환을 시도했는데도 현재 파일이 그대로 크면 (다른 프로그램이 파일을 붙잡음 등) 이 시간 동안 순환을
/// 다시 시도하지 않는다 (줄마다 잠금 · 폴더 나열을 반복하지 않게).
const ROTATE_RETRY_PAUSE: Duration = Duration::from_secs(30);

/// Logger 설정.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogConfig {
    /// 로그 폴더 (`None` = 디버거 출력만).
    pub dir: Option<PathBuf>,
    /// 순환 한도 (10MB x 5).
    pub limits: RotationLimits,
    /// release 기록 수준 (Error · Warn + 강제 줄) 을 쓸지.
    pub release: bool,
    /// 순환 잠금 이름 (시험은 다른 이름을 써 실제 앱과 섞이지 않게 한다).
    pub rotate_mutex: String,
}

impl LogConfig {
    /// `dir` 에 쓰는 기본 설정 (한도 10MB x 5, 빌드 종류에 맞는 기록 수준, 순환 잠금 [`ROTATE_MUTEX_NAME`]).
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            limits: RotationLimits::default(),
            release: !cfg!(debug_assertions),
            rotate_mutex: ROTATE_MUTEX_NAME.to_owned(),
        }
    }

    /// 앱 설정: `%LOCALAPPDATA%\Winder\logs` (경로를 못 구하면 디버거 출력만, BR-F-03).
    pub fn for_app() -> Self {
        Self::new(system::log_dir().ok())
    }
}

/// 쓰기 상태 (프로세스 안 `Mutex` 로 보호, 줄마다 열고 닫아 핸들은 보관하지 않음).
#[derive(Debug, Default)]
struct WriterState {
    backoff: WriteBackoff,
    failures: u64,
    rotations: u64,
    rotate_paused_until: Option<Instant>,
}

/// 진단 값 (시험 · 검증 보고서용).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoggerStats {
    /// 파일 쓰기 실패 누계.
    pub failures: u64,
    /// 이 프로세스가 실행한 순환 수.
    pub rotations: u64,
    /// 지금 파일 쓰기를 쉬는 중인지 (연속 3회 실패 후 30초).
    pub paused: bool,
}

/// 로그 기록기. 보통은 [`init`] 으로 프로세스 전역 1개를 쓰고, 시험은 따로 만들어 쓴다.
#[derive(Debug)]
pub struct Logger {
    dir: Option<PathBuf>,
    file: Option<PathBuf>,
    limits: RotationLimits,
    release: bool,
    rotate_mutex: String,
    state: Mutex<WriterState>,
}

thread_local! {
    /// 이 스레드가 지금 기록 중인지 (기록 중 패닉 → 패닉 훅의 기록이 같은 잠금을 기다리지 않게).
    static IN_LOGGER: Cell<bool> = const { Cell::new(false) };
}

struct ReentryGuard;

impl ReentryGuard {
    fn enter() -> Option<Self> {
        let entered = IN_LOGGER
            .try_with(|flag| !flag.replace(true))
            .unwrap_or(false);
        entered.then_some(ReentryGuard)
    }
}

impl Drop for ReentryGuard {
    fn drop(&mut self) {
        let _ = IN_LOGGER.try_with(|flag| flag.set(false));
    }
}

impl Logger {
    /// 설정대로 만든다. 로그 폴더를 만들 수 없으면 디버거 출력만 쓰는 기록기가 된다 (BR-F-03).
    pub fn new(config: LogConfig) -> Self {
        let dir = config
            .dir
            .and_then(|dir| match std::fs::create_dir_all(&dir) {
                Ok(()) => Some(dir),
                Err(error) => {
                    debug_output(&format!(
                        "Winder: 로그 폴더를 만들지 못해 디버거 출력만 씁니다 ({}): {error}",
                        dir.display()
                    ));
                    None
                }
            });
        let file = dir.as_ref().map(|d| d.join(log_file_name(0)));
        Self {
            dir,
            file,
            limits: config.limits,
            release: config.release,
            rotate_mutex: config.rotate_mutex,
            state: Mutex::new(WriterState::default()),
        }
    }

    /// 현재 로그 파일 (`winder.log`) 경로. 디버거 출력만 쓰면 `None` (BR-F-05 안내의 로그 경로).
    pub fn path(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// 이 수준을 기록하는지 (BR-F-20).
    pub fn enabled(&self, level: LogLevel) -> bool {
        should_write(level, self.release, false)
    }

    /// 1줄 기록 (수준이 꺼져 있으면 아무것도 하지 않음).
    pub fn write(&self, level: LogLevel, file: &str, line: u32, message: &str) {
        if self.enabled(level) {
            self.write_record(level, file, line, message);
        }
    }

    /// release 에서도 쓰는 줄 (시작 요약 Info 1줄, BR-F-02 · 20).
    pub fn write_forced(&self, level: LogLevel, file: &str, line: u32, message: &str) {
        self.write_record(level, file, line, message);
    }

    /// 진단 값.
    pub fn stats(&self) -> LoggerStats {
        let state = self.lock();
        LoggerStats {
            failures: state.failures,
            rotations: state.rotations,
            paused: state.backoff.is_paused(Instant::now()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, WriterState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_record(&self, level: LogLevel, file: &str, line: u32, message: &str) {
        let text = format_line(&LogRecord {
            time_ms: system::now_ms(),
            level,
            pid: std::process::id(),
            tid: system::current_thread_id(),
            file,
            line,
            message,
        });
        let Some(_reentry) = ReentryGuard::enter() else {
            debug_output(&text);
            return;
        };
        let (Some(dir), Some(path)) = (self.dir.as_deref(), self.file.as_deref()) else {
            debug_output(&text);
            return;
        };
        let mut state = self.lock();
        let now = Instant::now();
        if !state.backoff.should_try(now) {
            debug_output(&text);
            return;
        }
        let mut bytes = Vec::with_capacity(text.len() + LINE_END.len());
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(LINE_END.as_bytes());
        self.rotate_if_needed(&mut state, dir, path, bytes.len() as u64, now);
        match append(path, &bytes) {
            Ok(()) => state.backoff.on_success(),
            Err(_) => {
                state.failures += 1;
                state.backoff.on_failure(now);
                debug_output(&text);
            }
        }
    }

    /// 순환 (BR-F-23): 크기 확인 → 잠금 (1초) → 크기 재확인 → 계획 적용. 실패는 무시 (BR-F-25).
    fn rotate_if_needed(
        &self,
        state: &mut WriterState,
        dir: &Path,
        path: &Path,
        line_len: u64,
        now: Instant,
    ) {
        if !needs_rotation(file_size(path), line_len, self.limits) {
            return;
        }
        if state.rotate_paused_until.is_some_and(|until| now < until) {
            return;
        }
        let Ok(Some(_lock)) = NamedMutexGuard::acquire(&self.rotate_mutex, LOG_ROTATE_LOCK_TIMEOUT)
        else {
            return;
        };
        // 다른 프로세스가 이미 순환했을 수 있다: 잠금 안에서 다시 잰 크기로 계획한다.
        let size = file_size(path);
        let RotationPlan::Rotate { delete, renames } =
            rotation_plan(&existing_indexes(dir), size, line_len, self.limits)
        else {
            return;
        };
        for index in delete {
            let _ = std::fs::remove_file(dir.join(log_file_name(index))); // check:allow-own-file
        }
        for (from, to) in renames {
            let _ = std::fs::rename(dir.join(log_file_name(from)), dir.join(log_file_name(to))); // check:allow-own-file
        }
        state.rotations += 1;
        state.rotate_paused_until = needs_rotation(file_size(path), line_len, self.limits)
            .then(|| now + ROTATE_RETRY_PAUSE);
    }
}

/// 한 줄 전체를 한 번에 추가하고 닫는다 (BR-F-24).
fn append(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    file.write_all(bytes)
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// 로그 폴더의 로그 파일 번호 (번호 5 이상 잔여 파일 포함, 리뷰 M7).
fn existing_indexes(dir: &Path) -> Vec<LogIndex> {
    // 이유: 순환할 때만 (10MB 마다 1회, 순환 잠금 안) 로그 폴더의 파일 이름만 나열한다.
    let listing = std::fs::read_dir(dir); // check:allow-ui-thread
    let Ok(entries) = listing else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| parse_log_file_name(&entry.file_name().to_string_lossy()))
        .collect()
}

/// 디버거 출력 (BR-F-03 · 25 대체 경로). 실패는 알 수 없고 무시된다.
pub fn debug_output(text: &str) {
    let line = HSTRING::from(format!("{text}\n"));
    // SAFETY: NUL 로 끝나는 UTF-16 문자열 (HSTRING), 호출 동안 유효.
    unsafe { OutputDebugStringW(&line) };
}

static GLOBAL: OnceLock<Logger> = OnceLock::new();

/// 프로세스 전역 Logger 초기화 (BR-F-01 첫 단계). 이미 있으면 그것을 돌려준다 (설정 무시).
/// 로그 폴더를 못 만들어도 실패하지 않는다 (BR-F-03: 디버거 출력만).
pub fn init(config: LogConfig) -> &'static Logger {
    GLOBAL.get_or_init(|| Logger::new(config))
}

/// 전역 Logger (초기화 전 = `None`).
pub fn global() -> Option<&'static Logger> {
    GLOBAL.get()
}

/// 전역 Logger 에 1줄 (초기화 전이면 디버거 출력, 수준 판정은 debug 기준).
pub fn write(level: LogLevel, file: &str, line: u32, message: &str) {
    match GLOBAL.get() {
        Some(logger) => logger.write(level, file, line, message),
        None => {
            if should_write(level, !cfg!(debug_assertions), false) {
                debug_output(&format!("{} [{file}:{line}] {message}", level.as_str()));
            }
        }
    }
}

/// 위치 값으로 1줄 (패닉 · 오류 위치 기록용).
pub fn write_at(level: LogLevel, site: &Site, message: &str) {
    write(level, &site.file, site.line, message);
}

/// release 에서도 쓰는 줄 (시작 요약 Info, BR-F-02). 위치 = 부른 곳.
#[track_caller]
pub fn write_forced(level: LogLevel, message: &str) {
    let site = std::panic::Location::caller();
    match GLOBAL.get() {
        Some(logger) => logger.write_forced(level, site.file(), site.line(), message),
        None => debug_output(&format!(
            "{} [{}:{}] {message}",
            level.as_str(),
            site.file(),
            site.line()
        )),
    }
}

/// 전역 Logger 가 이 수준을 기록하는지 (매크로가 문자열을 만들기 전에 확인).
pub fn enabled(level: LogLevel) -> bool {
    match GLOBAL.get() {
        Some(logger) => logger.enabled(level),
        None => should_write(level, !cfg!(debug_assertions), false),
    }
}

/// Error 1줄 (`format!` 인수, 위치 = 매크로를 쓴 곳).
#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {
        $crate::log_at!($crate::log::LogLevel::Error, $($arg)*)
    };
}

/// Warn 1줄.
#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        $crate::log_at!($crate::log::LogLevel::Warn, $($arg)*)
    };
}

/// Info 1줄 (release 에서는 기록 안 함, 시작 요약은 [`write_forced`]).
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        $crate::log_at!($crate::log::LogLevel::Info, $($arg)*)
    };
}

/// Debug 1줄 (debug 빌드만).
#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        $crate::log_at!($crate::log::LogLevel::Debug, $($arg)*)
    };
}

/// 수준을 지정한 1줄 (수준이 꺼져 있으면 문자열을 만들지 않음).
#[macro_export]
macro_rules! log_at {
    ($level:expr, $($arg:tt)*) => {{
        let level = $level;
        if $crate::log::enabled(level) {
            $crate::log::write(level, file!(), line!(), &format!($($arg)*));
        }
    }};
}
