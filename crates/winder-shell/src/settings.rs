//! check:worker-module
//! 설정 · 세션 파일 (U6 LC-57 AtomicFile · LC-58 ConfigPaths, BR-G-01 ~ 05 · 30 ~ 37).
//!
//! - 위치: 설정 = `%APPDATA%\Winder\settings.toml`, 세션 = `%LOCALAPPDATA%\Winder\sessions\` ([`ConfigPaths`]).
//!   측정 · 검증은 숨은 인수 `--config-dir <폴더>` 로 두 폴더를 그 아래로 바꾼다 (사용자 설정 보호)
//! - 원자 저장 ([`write_atomic`]): 같은 폴더 임시 파일에 전체 쓰기 → 디스크 반영 → `MoveFileExW`
//!   (`REPLACE_EXISTING | WRITE_THROUGH`) 로 교체. 실패 = 임시 파일 삭제, 이전 파일 그대로 (AC-23-4)
//! - 주인 없는 세션 판정 ([`orphan_sessions`]): 파일 이름의 pid · 시작 시각과 그 pid 프로세스의 생성 시각 비교
//! - 파일 쓰기 · 읽기 · 목록은 작업 스레드에서 부른다. 시작 때 설정 읽기 1회만 UI 스레드 전 (`main`)
//! - debug 주입 [`arm_write_fault`]: 다음 원자 저장들이 교체 직전에 실패 (TV-09)

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant, SystemTime};

use winder_core::error::{AppError, AppResult};
use winder_core::jump::{JUMP_FILE, JumpIndex};
use winder_core::session::{Owner, is_orphan, parse_session_file_name, session_file_name};
use winder_core::settings::{LoadReport, SETTINGS_FILE, Settings};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION, FILETIME,
};
use windows::Win32::Storage::FileSystem::MoveFileExW; // check:allow-own-file
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH}; // check:allow-own-file
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::HSTRING;

use crate::boundary::catch_panic;
use crate::system::{APP_DIR_NAME, local_app_data};

/// 세션 폴더 이름 (`%LOCALAPPDATA%\Winder\` 아래).
pub const SESSIONS_DIR: &str = "sessions";

/// 설정 · 세션 폴더.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    /// 설정 파일 폴더.
    pub settings_dir: PathBuf,
    /// 세션 파일 폴더.
    pub sessions_dir: PathBuf,
}

impl ConfigPaths {
    /// 기본 위치 (`%APPDATA%\Winder`, `%LOCALAPPDATA%\Winder\sessions`).
    pub fn user() -> AppResult<Self> {
        let roaming = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| AppError::not_found("APPDATA 환경 변수 없음"))?;
        Ok(Self {
            settings_dir: roaming.join(APP_DIR_NAME),
            sessions_dir: local_app_data()?.join(APP_DIR_NAME).join(SESSIONS_DIR),
        })
    }

    /// 한 폴더 아래 (`--config-dir`, 측정 · 검증 · 시험).
    pub fn under(dir: &Path) -> Self {
        Self {
            settings_dir: dir.to_path_buf(),
            sessions_dir: dir.join(SESSIONS_DIR),
        }
    }

    /// 설정 파일 경로.
    pub fn settings_file(&self) -> PathBuf {
        self.settings_dir.join(SETTINGS_FILE)
    }

    /// 세션 파일 경로.
    pub fn session_file(&self, name: &str) -> PathBuf {
        self.sessions_dir.join(name)
    }

    /// 빠른 이동 기록 파일 (세션 폴더의 상위, `%LOCALAPPDATA%\Winder\jump.tsv`, U12 FR-47).
    pub fn jump_file(&self) -> PathBuf {
        self.sessions_dir
            .parent()
            .map_or_else(|| self.sessions_dir.join(JUMP_FILE), |p| p.join(JUMP_FILE))
    }
}

/// 설정 읽기 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSettings {
    /// 해석 결과.
    pub report: LoadReport,
    /// 원본 백업 파일 이름 (대체가 있었을 때, 백업 실패 = `None`).
    pub backup: Option<String>,
    /// 백업이 필요했는데 실패 (이 실행 동안 설정 저장 안 함, NFR Design 1절).
    pub backup_failed: bool,
}

/// 설정 읽기 (없으면 기본값, 대체가 있으면 원본 백업, BR-G-02 · 04).
pub fn load_settings(paths: &ConfigPaths) -> LoadedSettings {
    let path = paths.settings_file();
    let text = match fs::read(&path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return LoadedSettings {
                report: LoadReport::default(),
                backup: None,
                backup_failed: false,
            };
        }
        Err(error) => {
            crate::log_warn!("설정 파일을 읽지 못했습니다 ({}): {error}", path.display());
            String::new()
        }
    };
    let report = Settings::from_toml(&text);
    let mut loaded = LoadedSettings {
        report,
        backup: None,
        backup_failed: false,
    };
    if loaded.report.backup_needed() {
        crate::log_warn!(
            "설정 항목을 기본값으로 바꿈: {:?} (손상 · 누락)",
            loaded.report.replaced
        );
        match backup_copy(&path) {
            Ok(name) => loaded.backup = Some(name),
            Err(error) => {
                crate::log_warn!("설정 백업 실패: {error}");
                loaded.backup_failed = true;
            }
        }
    }
    loaded
}

/// 원본을 `.bak` (이미 있으면 `.bak-<UTC 시각>`) 로 복사. 반환 = 백업 파일 이름.
fn backup_copy(path: &Path) -> std::io::Result<String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut backup = path.with_file_name(format!("{name}.bak"));
    if backup.exists() {
        let stamp = winder_core::log::format_utc_millis(crate::system::now_ms())
            .replace([':', '-'], "")
            .replace('.', "");
        backup = path.with_file_name(format!("{name}.bak-{stamp}"));
    }
    fs::copy(path, &backup)?; // check:allow-own-file
    Ok(backup
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}

#[cfg(debug_assertions)]
static WRITE_FAULT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// debug 주입: 켜면 원자 저장이 교체 직전에 실패 (TV-09, AC-23-4).
#[cfg(debug_assertions)]
pub fn arm_write_fault(on: bool) {
    WRITE_FAULT.store(on, std::sync::atomic::Ordering::SeqCst);
}

fn write_fault() -> bool {
    #[cfg(debug_assertions)]
    {
        WRITE_FAULT.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

/// 원자 저장 (BR-G-05). 폴더가 없으면 만든다.
pub fn write_atomic(path: &Path, content: &str) -> AppResult<()> {
    let dir = path
        .parent()
        .ok_or_else(|| AppError::not_found("저장 폴더 없음"))?;
    fs::create_dir_all(dir)
        .map_err(|e| AppError::io(format!("폴더 만들기 {}: {e}", dir.display())))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!("{name}.tmp-{}", std::process::id()));
    let result = (|| -> AppResult<()> {
        let mut file =
            fs::File::create(&temp).map_err(|e| AppError::io(format!("임시 파일 만들기: {e}")))?;
        file.write_all(content.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| AppError::io(format!("임시 파일 쓰기: {e}")))?;
        drop(file);
        if write_fault() {
            return Err(AppError::io("원자 저장 실패 주입 (debug)"));
        }
        let (from, to) = (
            HSTRING::from(temp.as_os_str()),
            HSTRING::from(path.as_os_str()),
        );
        let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH; // check:allow-own-file
        // SAFETY: 두 경로 = 지역 HSTRING (호출 동안 살아 있음), 문서화된 플래그.
        let moved = unsafe { MoveFileExW(&from, &to, flags) }; // check:allow-own-file
        moved.map_err(|e| AppError::io(format!("파일 교체: {e}")))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp); // check:allow-own-file
    }
    result
}

/// 설정 저장 (작업 스레드).
pub fn save_settings(paths: &ConfigPaths, content: &str) -> AppResult<()> {
    write_atomic(&paths.settings_file(), content)
}

// ---------- 세션 ----------

/// 이 프로세스의 생성 시각 (Unix ms).
pub fn own_start_ms() -> u64 {
    // SAFETY: 현재 프로세스 의사 핸들 (닫지 않음).
    process_start_ms(unsafe { GetCurrentProcess() }).unwrap_or_else(crate::system::now_ms)
}

/// 이 프로세스의 세션 파일 이름.
pub fn own_session_name() -> String {
    session_file_name(std::process::id(), own_start_ms())
}

fn process_start_ms(process: windows::Win32::Foundation::HANDLE) -> Option<u64> {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: 열린 프로세스 핸들, 지역 출력 변수.
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    // FILETIME (1601 기준 100 ns) → Unix ms.
    const EPOCH_DIFF_MS: u64 = 11_644_473_600_000;
    (ticks / 10_000).checked_sub(EPOCH_DIFF_MS)
}

/// pid 프로세스 조회 (BR-G-33).
pub fn owner_of(pid: u32) -> Owner {
    // SAFETY: 조회 전용 권한으로 열기, 실패 = 없음.
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return Owner::Gone;
    };
    let started = process_start_ms(handle);
    // SAFETY: 방금 연 핸들.
    let _ = unsafe { CloseHandle(handle) };
    match started {
        Some(started_ms) => Owner::Running { started_ms },
        None => Owner::Gone,
    }
}

/// 세션 폴더의 주인 없는 세션 파일 (이름, 수정 뒤 경과). 이 프로세스 파일 · 다른 이름 파일 제외.
pub fn orphan_sessions(paths: &ConfigPaths) -> Vec<(String, Duration)> {
    let Ok(listing) = fs::read_dir(&paths.sessions_dir) else {
        return Vec::new();
    };
    let own = std::process::id();
    let now = SystemTime::now();
    let mut found = Vec::new();
    for entry in listing.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((pid, started_ms)) = parse_session_file_name(&name) else {
            continue;
        };
        if pid == own || !is_orphan(started_ms, owner_of(pid)) {
            continue;
        }
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .unwrap_or_default();
        found.push((name, age));
    }
    found
}

/// 세션 파일 읽기.
pub fn read_session(paths: &ConfigPaths, name: &str) -> AppResult<String> {
    fs::read_to_string(paths.session_file(name))
        .map_err(|e| AppError::io(format!("세션 파일 읽기 {name}: {e}")))
}

/// 세션 저장 (작업 스레드).
pub fn save_session(paths: &ConfigPaths, name: &str, content: &str) -> AppResult<()> {
    write_atomic(&paths.session_file(name), content)
}

/// 세션 파일 삭제 (정상 종료 · 버리기 · 복원 적용, 없으면 성공).
pub fn delete_session(paths: &ConfigPaths, name: &str) {
    if parse_session_file_name(name).is_none() {
        return;
    }
    let removed = fs::remove_file(paths.session_file(name)); // check:allow-own-file
    match removed {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => crate::log_warn!("세션 파일 삭제 실패 {name}: {error}"),
    }
}

// ---------- 빠른 이동 기록 (U12 FR-47) ----------

/// 저장 잠금과 붙잡힌 기록 파일을 기다리는 시간 (저장 1번은 보통 수십 ms). 종료를 오래 붙잡지 않는다.
const JUMP_LOCK_WAIT: Duration = Duration::from_secs(2);

/// 저장 잠금 (버리면 풀림, 프로세스가 죽어도 Windows 가 푼다). 잠금 파일은 지우지 않는다.
fn lock_jump(paths: &ConfigPaths, until: Instant) -> AppResult<fs::File> {
    let path = paths.jump_file().with_extension("lock");
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| AppError::io(format!("기록 폴더 만들기: {e}")))?;
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| AppError::io(format!("기록 잠금 파일 열기: {e}")))?;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(AppError::io(format!("기록 잠금: {error}"))),
        }
    }
}

/// 빠른 이동 기록 읽기 (작업 스레드). 파일이 없으면 빈 기록, 읽지 못하거나 글자가 깨졌으면 오류.
pub fn load_jump(paths: &ConfigPaths) -> AppResult<JumpIndex> {
    read_jump(paths, Instant::now() + JUMP_LOCK_WAIT)
}

/// 다른 프로그램이 잠깐 붙잡은 파일은 `until` 까지 다시 읽는다.
fn read_jump(paths: &ConfigPaths, until: Instant) -> AppResult<JumpIndex> {
    let held = [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0];
    loop {
        match fs::read_to_string(paths.jump_file()) {
            Ok(text) => return Ok(JumpIndex::parse(&text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(JumpIndex::default());
            }
            Err(error)
                if Instant::now() < until
                    && error
                        .raw_os_error()
                        .is_some_and(|code| held.contains(&code.cast_unsigned())) =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(AppError::io(format!("기록 파일 읽기: {error}"))),
        }
    }
}

/// 빠른 이동 기록 저장 (작업 스레드): 파일의 기록 (다른 창이 쓴 것) 과 병합 후 원자 저장. 읽기부터 교체까지는 잠금
/// 파일로 한 번에 1곳만 한다. 겹치면 늦게 끝난 쪽이 그사이 다른 저장이 쓴 방문을 지운다. 있는 파일을 읽지 못하면
/// 병합할 수 없으므로 덮어쓰지 않고 실패한다 (이슈 #13).
pub fn save_jump(paths: &ConfigPaths, index: &JumpIndex, now: u64) -> AppResult<()> {
    let until = Instant::now() + JUMP_LOCK_WAIT;
    let _lock = lock_jump(paths, until)?;
    let mut merged = read_jump(paths, until)?;
    merged.merge(index, now);
    write_atomic(&paths.jump_file(), &merged.to_text())
}

/// 이 창의 빠른 이동 기록 저장 순서: 주기 저장 (기다리지 않음) 과 종료 저장. 변경은 그 변경을 담은 저장이 성공해야
/// 저장된 것으로 친다. 시작할 때 저장된 것으로 치면 그사이 닫을 때 마지막 방문이 빠진다 (이슈 #14).
#[derive(Debug, Default)]
pub struct JumpSaver {
    /// 마지막 변경의 번호.
    changed: u64,
    /// 저장에 성공한 변경의 번호.
    saved: Arc<AtomicU64>,
    /// 하고 있는 저장 (끝나면 보내는 쪽이 닫힘).
    running: Option<Receiver<()>>,
}

impl JumpSaver {
    /// 저장할 변경이 생김.
    pub fn mark(&mut self) {
        self.changed += 1;
    }

    /// 저장하지 못한 변경이 있는지 (저장하는 중 포함).
    pub fn is_dirty(&self) -> bool {
        self.saved.load(Ordering::SeqCst) < self.changed
    }

    /// 주기 저장: 바뀐 것이 있고 앞선 저장이 끝났으면 보조 스레드에서 저장을 시작한다. 반환 = 시작함.
    pub fn save(&mut self, paths: &ConfigPaths, index: &JumpIndex, now: u64) -> bool {
        let running = self
            .running
            .as_ref()
            .is_some_and(|done| done.try_recv() == Err(TryRecvError::Empty));
        if running || !self.is_dirty() {
            return false;
        }
        self.start(paths, index, now);
        true
    }

    /// 종료 저장: 하고 있는 저장을 기다린 뒤 남은 변경을 저장한다. 모두 합쳐 `limit` 까지만 기다린다.
    pub fn finish(&mut self, paths: &ConfigPaths, index: &JumpIndex, now: u64, limit: Duration) {
        let until = Instant::now() + limit;
        self.wait(until);
        if self.is_dirty() && Instant::now() < until {
            self.start(paths, index, now);
            self.wait(until);
        }
        if self.is_dirty() {
            crate::log_warn!("빠른 이동 기록을 저장하지 못한 채 닫습니다");
        }
    }

    fn wait(&mut self, until: Instant) {
        if let Some(done) = self.running.take() {
            let _ = done.recv_timeout(until.saturating_duration_since(Instant::now()));
        }
    }

    fn start(&mut self, paths: &ConfigPaths, index: &JumpIndex, now: u64) {
        let (paths, index) = (paths.clone(), index.clone());
        let (version, saved) = (self.changed, Arc::clone(&self.saved));
        let (sender, done) = channel::<()>();
        let spawned = std::thread::Builder::new()
            .name("winder-jump-save".to_owned())
            .spawn(move || {
                let _running = sender;
                match catch_panic("빠른 이동 기록 저장", || {
                    save_jump(&paths, &index, now)
                }) {
                    Ok(Ok(())) => {
                        saved.fetch_max(version, Ordering::SeqCst);
                    }
                    Ok(Err(error)) | Err(error) => {
                        crate::log_warn!("빠른 이동 기록 저장 실패: {error}");
                    }
                }
            });
        match spawned {
            Ok(_) => self.running = Some(done),
            Err(error) => crate::log_warn!("빠른 이동 기록 저장 스레드를 만들지 못함: {error}"),
        }
    }
}
