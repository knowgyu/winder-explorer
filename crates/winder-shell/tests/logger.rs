//! Logger 시험 (M14, AC-32-1 ~ AC-32-3, BR-F-20 ~ BR-F-25, LC-07, NFR-10).
//!
//! - 자식 프로세스 4개가 같은 폴더에 동시에 쓰고 작은 한도로 여러 번 순환: 모든 줄이 형식대로 온전하고
//!   (섞임 없음), 프로세스별 순번이 파일 순서대로 늘어나며, 파일 수 ≤ 5 · 번호 ≤ 4, 마지막 줄 보존
//! - 번호 5 이상 잔여 파일도 순환 때 지운다 (리뷰 M7)
//! - 쓰기 실패 → 디버거 출력 + 연속 3회 뒤 쉼 (30초), 폴더를 못 만들면 디버거 출력만
//! - release 수준: Error · Warn + 강제 줄만
//!
//! 자식 프로세스 = 이 시험 exe 를 `child_log_writer --exact` 로 다시 실행 (환경 변수가 있을 때만 쓰기).
//! 시험 폴더는 임시 폴더 아래에 만들고 끝나면 지운다. 순환 잠금 이름도 시험 전용이다.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use winder_core::log::{LogLevel, RotationLimits};
use winder_shell::log::{LogConfig, Logger};

const CHILDREN: u32 = 4;
const LINES_PER_CHILD: u32 = 400;
const MAX_BYTES: u64 = 8 * 1024;
const PAYLOAD_LEN: usize = 60;
const ENV_DIR: &str = "WINDER_TEST_LOG_DIR";
const ENV_CHILD: &str = "WINDER_TEST_LOG_CHILD";
const ENV_MUTEX: &str = "WINDER_TEST_LOG_MUTEX";

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 시험 폴더 (끝나면 지움).
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("winder-logger-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn config(dir: &Path, max_bytes: u64, mutex: &str) -> LogConfig {
    LogConfig {
        dir: Some(dir.to_path_buf()),
        limits: RotationLimits {
            max_bytes,
            max_files: 5,
        },
        release: false,
        rotate_mutex: mutex.to_owned(),
    }
}

fn payload(child: u32, seq: u32) -> String {
    let fill = char::from(b'a' + (child as u8 % 26));
    format!(
        "child={child} seq={seq} payload={}",
        fill.to_string().repeat(PAYLOAD_LEN)
    )
}

/// 자식 프로세스 진입점: 환경 변수가 없으면 (일반 시험 실행) 아무것도 하지 않는다.
#[test]
fn child_log_writer() {
    let (Ok(dir), Ok(child), Ok(mutex)) = (
        std::env::var(ENV_DIR),
        std::env::var(ENV_CHILD),
        std::env::var(ENV_MUTEX),
    ) else {
        return;
    };
    let child: u32 = child.parse().unwrap();
    let logger = Logger::new(config(Path::new(&dir), MAX_BYTES, &mutex));
    for seq in 0..LINES_PER_CHILD {
        logger.write(LogLevel::Info, "tests/logger.rs", 1, &payload(child, seq));
    }
    assert_eq!(logger.stats().failures, 0);
}

/// 한 줄 해석: `<시각> <LEVEL> pid=<n> tid=<n> [<file>:<line>] <message>` → message.
fn message_of(line: &str) -> Option<&str> {
    let mut parts = line.splitn(5, ' ');
    let time = parts.next()?;
    let level = parts.next()?;
    let pid = parts.next()?;
    let tid = parts.next()?;
    let rest = parts.next()?;
    let well_formed = time.len() == 24
        && time.ends_with('Z')
        && time.as_bytes()[10] == b'T'
        && ["ERROR", "WARN", "INFO", "DEBUG"].contains(&level)
        && pid.strip_prefix("pid=")?.parse::<u32>().is_ok()
        && tid.strip_prefix("tid=")?.parse::<u32>().is_ok()
        && rest.starts_with('[');
    if !well_formed {
        return None;
    }
    let close = rest.find("] ")?;
    let location = &rest[1..close];
    let (_, line_no) = location.rsplit_once(':')?;
    line_no.parse::<u32>().ok()?;
    Some(&rest[close + 2..])
}

#[test]
fn four_processes_write_and_rotate_without_mixing_lines() {
    let dir = TempDir::new("multi");
    let mutex = format!(r"Local\Winder.Test.LogRotate.{}", std::process::id());
    let exe = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..CHILDREN)
        .map(|child| {
            Command::new(&exe)
                .args([
                    "child_log_writer",
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ENV_DIR, &dir.0)
                .env(ENV_CHILD, child.to_string())
                .env(ENV_MUTEX, &mutex)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "자식 프로세스 실패: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let mut files: BTreeMap<u32, PathBuf> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir.0).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let index = winder_core::log::parse_log_file_name(&name)
            .unwrap_or_else(|| panic!("로그가 아닌 파일: {name}"));
        files.insert(index, entry.path());
    }
    assert!(files.len() <= 5, "{files:?}");
    assert!(files.keys().all(|&i| i <= 4), "{files:?}");
    assert!(
        files.contains_key(&0) && files.contains_key(&4),
        "순환이 일어나야 함: {files:?}"
    );

    // 한 줄 = 시각 · 수준 · pid · tid · 위치 + 내용 (약 160바이트): 넉넉히 256.
    let line_len = 256;
    let mut last_seq: HashMap<u32, i64> = HashMap::new();
    let mut total = 0;
    // 오래된 파일 (큰 번호) 부터 읽으면 프로세스별 순번이 늘어나야 한다.
    for (index, path) in files.iter().rev() {
        let size = std::fs::metadata(path).unwrap().len();
        // 동시에 크기를 본 프로세스들이 한 줄씩 더 쓸 수 있다 (프로세스 수만큼 허용).
        assert!(
            size <= MAX_BYTES + u64::from(CHILDREN) * line_len,
            "winder.{index}: {size}"
        );
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.ends_with('\n'));
        for line in text.lines() {
            let message = message_of(line).unwrap_or_else(|| panic!("형식이 깨진 줄: {line:?}"));
            let mut fields = message.split(' ');
            let child: u32 = fields
                .next()
                .unwrap()
                .strip_prefix("child=")
                .unwrap()
                .parse()
                .unwrap();
            let seq: u32 = fields
                .next()
                .unwrap()
                .strip_prefix("seq=")
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(message, payload(child, seq), "섞인 줄: {line:?}");
            let previous = last_seq.insert(child, i64::from(seq)).unwrap_or(-1);
            assert!(i64::from(seq) > previous, "순서가 뒤바뀐 줄: {line:?}");
            total += 1;
        }
    }
    // 가장 최근 줄은 남아 있어야 한다 (순환은 가장 오래된 파일만 지움).
    for child in 0..CHILDREN {
        assert_eq!(last_seq.get(&child), Some(&i64::from(LINES_PER_CHILD - 1)));
    }
    assert!(total > 0);
}

#[test]
fn rotation_also_deletes_leftover_files_above_the_limit() {
    let dir = TempDir::new("leftover");
    let write = |name: &str, text: &str| std::fs::write(dir.0.join(name), text).unwrap();
    write("winder.log", &"x".repeat(1000));
    for k in 1..=4 {
        write(&format!("winder.{k}.log"), &format!("old {k}"));
    }
    write("winder.7.log", "leftover");
    write("notes.txt", "not a log");
    let logger = Logger::new(config(
        &dir.0,
        1000,
        &format!(r"Local\Winder.Test.LogRotate.{}.left", std::process::id()),
    ));
    logger.write(LogLevel::Warn, "t.rs", 1, "after rotation");
    let read = |name: &str| std::fs::read_to_string(dir.0.join(name)).ok();
    assert!(read("winder.7.log").is_none());
    assert_eq!(read("winder.4.log").as_deref(), Some("old 3"));
    assert_eq!(read("winder.2.log").as_deref(), Some("old 1"));
    assert_eq!(read("winder.1.log").map(|t| t.len()), Some(1000));
    assert!(read("winder.log").unwrap().contains("after rotation"));
    assert_eq!(read("notes.txt").as_deref(), Some("not a log"));
    assert_eq!(logger.stats().rotations, 1);
}

#[test]
fn write_failures_fall_back_and_pause_after_three() {
    let dir = TempDir::new("fail");
    // 현재 로그 파일 자리에 폴더가 있으면 파일을 열 수 없다.
    std::fs::create_dir_all(dir.0.join("winder.log")).unwrap();
    let logger = Logger::new(config(
        &dir.0,
        MAX_BYTES,
        &format!(r"Local\Winder.Test.LogRotate.{}.fail", std::process::id()),
    ));
    for _ in 0..3 {
        logger.write(LogLevel::Error, "t.rs", 1, "cannot be written");
    }
    let stats = logger.stats();
    assert_eq!(stats.failures, 3);
    assert!(stats.paused);
    logger.write(LogLevel::Error, "t.rs", 1, "skipped while paused");
    assert_eq!(
        logger.stats().failures,
        3,
        "쉬는 동안은 파일 쓰기를 시도하지 않음"
    );
}

#[test]
fn an_unusable_folder_means_debugger_output_only() {
    let dir = TempDir::new("nodir");
    let file = dir.0.join("plain.txt");
    std::fs::write(&file, "x").unwrap();
    let logger = Logger::new(LogConfig::new(Some(file.join("logs"))));
    assert!(logger.path().is_none());
    logger.write(LogLevel::Error, "t.rs", 1, "goes to the debugger");
    assert_eq!(logger.stats().failures, 0);
}

#[test]
fn release_level_keeps_errors_warnings_and_forced_lines_only() {
    let dir = TempDir::new("release");
    let mut config = config(
        &dir.0,
        MAX_BYTES,
        &format!(r"Local\Winder.Test.LogRotate.{}.rel", std::process::id()),
    );
    config.release = true;
    let logger = Logger::new(config);
    logger.write(LogLevel::Debug, "t.rs", 1, "debug-line");
    logger.write(LogLevel::Info, "t.rs", 2, "info-line");
    logger.write(LogLevel::Warn, "t.rs", 3, "warn-line");
    logger.write(LogLevel::Error, "t.rs", 4, "error-line\nsecond");
    logger.write_forced(LogLevel::Info, "t.rs", 5, "startup total=1.0ms");
    let text = std::fs::read_to_string(logger.path().unwrap()).unwrap();
    let messages: Vec<&str> = text.lines().filter_map(message_of).collect();
    assert_eq!(
        messages,
        ["warn-line", "error-line\\nsecond", "startup total=1.0ms"]
    );
}
