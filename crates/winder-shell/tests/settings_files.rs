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
    assert_eq!(load_jump(&paths).unwrap().entries.len(), 40);
    let _ = fs::remove_dir_all(&dir);
}

fn jump_file_paths(paths: &ConfigPaths) -> Vec<String> {
    let text = fs::read_to_string(paths.jump_file()).unwrap();
    let mut found: Vec<String> = winder_core::jump::JumpIndex::parse(&text)
        .entries
        .into_iter()
        .map(|e| e.path)
        .collect();
    found.sort();
    found
}

fn visited(folders: &[&str], at: u64) -> winder_core::jump::JumpIndex {
    let mut index = winder_core::jump::JumpIndex::default();
    for folder in folders {
        index.record(folder, at);
    }
    index
}

/// 다른 프로그램이 읽기 공유 없이 연 것처럼 기록 파일을 붙잡는다.
fn block_reads(paths: &ConfigPaths) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_DELETE: u32 = 4;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_DELETE)
        .open(paths.jump_file())
        .unwrap()
}

/// 이슈 #13: 기록 파일을 읽지 못한 저장은 실패로 끝나고 파일을 바꾸지 않는다. 읽을 수 있게 되면 모두 합쳐진다.
#[test]
fn an_unreadable_history_file_is_not_overwritten() {
    use std::time::Duration;
    use winder_shell::settings::save_jump;

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    // 파일이 없으면 새로 만든다.
    save_jump(&paths, &visited(&["C:\\a", "C:\\gone"], 100), 100).unwrap();
    let before = fs::read(paths.jump_file()).unwrap();
    let mut mine = visited(&["C:\\b"], 200);
    mine.remove("C:\\gone", 200);

    // 붙잡은 핸들은 저장이 교체 직전 (임시 파일) 까지 가거나 끝나면 놓는다.
    let held = block_reads(&paths);
    let saved = std::thread::scope(|scope| {
        let (paths, mine) = (&paths, &mine);
        let saving = scope.spawn(move || save_jump(paths, mine, 200));
        while !saving.is_finished() {
            let replacing = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().contains(".tmp-"));
            if replacing {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(held);
        saving.join().unwrap()
    });
    assert_eq!(fs::read(paths.jump_file()).unwrap(), before);
    assert!(saved.is_err());

    save_jump(&paths, &mine, 201).unwrap();
    assert_eq!(jump_file_paths(&paths), ["C:\\a", "C:\\b"]);
    // 지우기 전에 읽어 둔 다른 창이 저장해도 지운 기록은 돌아오지 않는다.
    save_jump(&paths, &visited(&["C:\\gone"], 100), 202).unwrap();
    assert_eq!(jump_file_paths(&paths), ["C:\\a", "C:\\b"]);

    // 글자로 읽을 수 없는 파일도 그대로 둔다.
    let mut broken = fs::read(paths.jump_file()).unwrap();
    broken.extend([0xFF, 0xFE, b'\n']);
    fs::write(paths.jump_file(), &broken).unwrap();
    let saved = save_jump(&paths, &visited(&["C:\\c"], 300), 300);
    assert_eq!(fs::read(paths.jump_file()).unwrap(), broken);
    assert!(saved.is_err());
    let _ = fs::remove_dir_all(&dir);
}

/// 이슈 #13: 잠깐 (대기 한도 안) 읽지 못한 것은 저장 1번 안에서 넘긴다.
#[test]
fn a_briefly_unreadable_history_file_is_merged() {
    use std::time::Duration;
    use winder_shell::settings::save_jump;

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    save_jump(&paths, &visited(&["C:\\a"], 100), 100).unwrap();
    let held = block_reads(&paths);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        save_jump(&paths, &visited(&["C:\\b"], 200), 200).unwrap();
    });
    assert_eq!(jump_file_paths(&paths), ["C:\\a", "C:\\b"]);
    let _ = fs::remove_dir_all(&dir);
}

/// `jump.lock` 을 다른 창처럼 붙잡는다 (버리면 풀림).
fn hold_history_lock(paths: &ConfigPaths) -> fs::File {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(paths.jump_file().with_extension("lock"))
        .unwrap();
    file.try_lock().unwrap();
    file
}

const CLOSE_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// 이슈 #14: 주기 저장이 잠금을 기다리는 중에 닫아도 마지막 방문이 남는다. 그사이 더 방문한 폴더도 같다.
#[test]
fn closing_during_a_periodic_save_keeps_the_last_visits() {
    use std::time::Duration;
    use winder_shell::settings::{JumpSaver, save_jump};

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for more in [false, true] {
        let dir = temp_dir();
        let paths = ConfigPaths::under(&dir);
        save_jump(&paths, &visited(&["C:\\a"], 100), 100).unwrap();
        let lock = hold_history_lock(&paths);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            drop(lock);
        });
        let mut saver = JumpSaver::default();
        let mut index = visited(&["C:\\b"], 200);
        saver.mark();
        assert!(saver.save(&paths, &index, 200));
        std::thread::sleep(Duration::from_millis(200));
        let mut expected = vec!["C:\\a", "C:\\b"];
        if more {
            index.record("C:\\c", 201);
            saver.mark();
            expected.push("C:\\c");
        }
        saver.finish(&paths, &index, 201, CLOSE_LIMIT);
        // 프로세스는 여기서 끝난다: 남은 보조 스레드를 기다리지 않고 읽는다.
        assert_eq!(jump_file_paths(&paths), expected, "더 방문 = {more}");
        assert!(!saver.is_dirty());
        release.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}

/// 이슈 #14 대조군: 주기 저장 없이 바로 닫음, 바뀐 것 없음, 잠금이 풀리지 않음 (정한 시간 안에 포기, 변경은 남음).
#[test]
fn closing_saves_directly_and_never_waits_past_the_limit() {
    use std::time::{Duration, Instant};
    use winder_shell::settings::{JumpSaver, save_jump};

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_dir();
    let paths = ConfigPaths::under(&dir);
    save_jump(&paths, &visited(&["C:\\a"], 100), 100).unwrap();
    let index = visited(&["C:\\b"], 200);
    let mut saver = JumpSaver::default();
    saver.mark();
    saver.finish(&paths, &index, 200, CLOSE_LIMIT);
    assert_eq!(jump_file_paths(&paths), ["C:\\a", "C:\\b"]);

    let lock = hold_history_lock(&paths);
    let started = Instant::now();
    saver.finish(&paths, &index, 201, CLOSE_LIMIT);
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "바뀐 것 없음"
    );

    let before = fs::read(paths.jump_file()).unwrap();
    for periodic in [false, true] {
        let index = visited(&["C:\\c"], 300);
        let mut saver = JumpSaver::default();
        saver.mark();
        if periodic {
            assert!(saver.save(&paths, &index, 300));
        }
        let started = Instant::now();
        saver.finish(&paths, &index, 300, CLOSE_LIMIT);
        assert!(started.elapsed() < CLOSE_LIMIT + Duration::from_millis(500));
        assert!(saver.is_dirty());
        assert_eq!(fs::read(paths.jump_file()).unwrap(), before);
    }
    drop(lock);
    let _ = fs::remove_dir_all(&dir);
}
