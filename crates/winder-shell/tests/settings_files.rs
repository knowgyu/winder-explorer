//! U6 설정 · 세션 파일 (LC-57 AtomicFile · LC-58 ConfigPaths, BR-G-02 · 04 · 05 · 33 · 37, AC-23-4).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use winder_core::session::session_file_name;
use winder_core::settings::{SETTINGS_FILE, Settings, StartKind};
use winder_shell::settings::{
    ConfigPaths, delete_session, load_settings, orphan_sessions, own_session_name, save_session,
    save_settings, write_atomic,
};

/// 실패 주입 스위치가 프로세스 전역이라 파일 시험은 한 번에 하나씩.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn temp_dir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "winder-u6-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn atomic_write_creates_and_replaces() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let path = dir.join("a.toml");
    write_atomic(&path, "one").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    write_atomic(&path, "two").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
    // 임시 파일이 남지 않음.
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.toml".to_owned()]);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(debug_assertions)]
#[test]
fn atomic_write_failure_keeps_previous_file() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // AC-23-4 / TV-09: 교체 직전 실패 = 이전 파일 그대로, 임시 파일 없음.
    let dir = temp_dir();
    let path = dir.join("b.toml");
    write_atomic(&path, "before").unwrap();
    winder_shell::settings::arm_write_fault(true);
    let result = write_atomic(&path, "after");
    winder_shell::settings::arm_write_fault(false);
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "before");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_settings_file_gives_defaults_without_backup() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let loaded = load_settings(&ConfigPaths::under(&dir));
    assert_eq!(loaded.report.settings, Settings::default());
    assert!(loaded.backup.is_none());
    assert!(!loaded.backup_failed);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_round_trip_through_file() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    let mut settings = Settings::default();
    settings.start.kind = StartKind::Desktop;
    save_settings(&paths, &settings.to_toml()).unwrap();
    let loaded = load_settings(&paths);
    assert_eq!(loaded.report.settings, settings);
    assert!(loaded.report.replaced.is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn damaged_settings_are_backed_up_once_per_name() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // BR-G-04: 대체가 있으면 원본을 .bak 으로, 이미 있으면 시각 붙은 이름으로.
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    fs::write(
        dir.join(SETTINGS_FILE),
        "version = 1\n[start]\nkind = \"nowhere\"\n",
    )
    .unwrap();
    let first = load_settings(&paths);
    assert!(!first.report.replaced.is_empty());
    assert_eq!(first.backup.as_deref(), Some("settings.toml.bak"));
    assert_eq!(first.report.settings.start.kind, StartKind::ThisPc);
    let second = load_settings(&paths);
    let name = second.backup.unwrap();
    assert!(name.starts_with("settings.toml.bak-"), "{name}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn orphan_sessions_skip_own_and_live_owner() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    // 이 프로세스 파일 = 제외.
    save_session(&paths, &own_session_name(), "x").unwrap();
    // 없는 pid (홀수 큰 값) = 주인 없음.
    let gone = session_file_name(0xFFFF_FFF1, 1_000);
    save_session(&paths, &gone, "x").unwrap();
    // 세션 이름이 아닌 파일 = 무시.
    fs::write(paths.sessions_dir.join("notes.txt"), "x").unwrap();
    let found: Vec<String> = orphan_sessions(&paths)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(found, vec![gone.clone()]);
    delete_session(&paths, &gone);
    delete_session(&paths, "notes.txt");
    assert!(paths.sessions_dir.join("notes.txt").exists());
    assert!(orphan_sessions(&paths).is_empty());
    fs::remove_dir_all(dir).unwrap();
}

/// 이슈 #4: 저장이 겹쳐도 (주기 저장 + 종료 저장, 다른 창) 어느 쪽 방문도 사라지지 않는다.
#[test]
fn overlapping_history_saves_keep_every_visit() {
    use winder_core::jump::JumpIndex;
    use winder_shell::settings::{load_jump, save_jump};

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let paths = &paths;
            scope.spawn(move || {
                for n in 0..10 {
                    let mut index = JumpIndex::default();
                    index.record(&format!("C:\\w{writer}\\d{n}"), 100);
                    save_jump(paths, &index, 100).unwrap();
                }
            });
        }
    });
    assert_eq!(load_jump(&paths).entries.len(), 40);
    let _ = fs::remove_dir_all(&dir);
}
