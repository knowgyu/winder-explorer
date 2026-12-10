//! 로그 형식 · 순환 계획 · 쓰기 실패 쉼 (C-20, LC-07, BR-F-20 ~ BR-F-25, NFR-10).
//!
//! 파일 입출력 (줄마다 열고 닫기, 이름 있는 전역 잠금) 은 `winder-shell` 의 Logger 가 맡고,
//! 여기는 순수 계산만 둔다: 한 줄 형식, 순환 계획, 연속 실패 시 쉼 판정.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// 로그 폴더 (`%LOCALAPPDATA%` 기준 상대 경로, BR-F-22).
pub const LOG_DIR: &str = r"Winder\logs";

/// 줄 끝. [`format_line`] 결과에 붙여 한 번의 쓰기 호출로 기록한다 (BR-F-24).
pub const LINE_END: &str = "\n";

/// 순환 잠금 대기 한도 (LC-07). 넘으면 순환을 건너뛰고 계속 쓴다.
pub const LOG_ROTATE_LOCK_TIMEOUT: Duration = Duration::from_secs(1);

/// 연속 쓰기 실패 허용 횟수 (LC-07, 설계 Q4-A). 이 횟수에 닿으면 [`LOG_FAIL_PAUSE`] 동안 쉰다.
pub const LOG_FAIL_LIMIT: u32 = 3;

/// 연속 실패 후 파일 쓰기를 쉬는 시간 (LC-07).
pub const LOG_FAIL_PAUSE: Duration = Duration::from_secs(30);

/// 로그 수준.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    /// 기능 실패 · 패닉.
    Error,
    /// 복구 가능한 실패.
    Warn,
    /// 정보 (release 에서는 시작 요약만).
    Info,
    /// 개발용 상세 (debug 빌드만).
    Debug,
}

impl LogLevel {
    /// 줄에 쓰는 표기.
    pub fn as_str(self) -> &'static str {
        match self {
            LogLevel::Error => "ERROR",
            LogLevel::Warn => "WARN",
            LogLevel::Info => "INFO",
            LogLevel::Debug => "DEBUG",
        }
    }
}

/// 기록 여부 (BR-F-20). release = Error · Warn + `forced` (시작 요약 Info 1줄), debug = 전체.
pub fn should_write(level: LogLevel, release: bool, forced: bool) -> bool {
    if forced || !release {
        return true;
    }
    matches!(level, LogLevel::Error | LogLevel::Warn)
}

/// 로그 1건 (BR-F-21 의 필드).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogRecord<'a> {
    /// UNIX epoch 기준 밀리초 (UTC).
    pub time_ms: u64,
    /// 수준.
    pub level: LogLevel,
    /// 프로세스 ID.
    pub pid: u32,
    /// 스레드 ID.
    pub tid: u32,
    /// 호출 위치 파일.
    pub file: &'a str,
    /// 호출 위치 줄.
    pub line: u32,
    /// 내용.
    pub message: &'a str,
}

/// 한 줄 형식 (BR-F-21): `<UTC ISO 8601 밀리초> <LEVEL> pid=<n> tid=<n> [<file>:<line>] <message>`.
///
/// 결과에는 줄 끝이 없다 (파일에 쓸 때 [`LINE_END`] 를 붙임). 메시지 · 파일 이름 안의 줄바꿈 ·
/// 탭은 `\n` · `\r` · `\t` 문자열로, 그 밖의 제어 문자와 유니코드 줄 · 문단 구분 문자는
/// `\u{XXXX}` 로 바꿔 결과는 항상 한 줄이다. 역슬래시는 바꾸지 않는다 (경로 가독성).
pub fn format_line(record: &LogRecord<'_>) -> String {
    let mut out = String::with_capacity(64 + record.file.len() + record.message.len());
    out.push_str(&format_utc_millis(record.time_ms));
    let _ = write!(
        out,
        " {} pid={} tid={} [",
        record.level.as_str(),
        record.pid,
        record.tid
    );
    escape_into(&mut out, record.file);
    let _ = write!(out, ":{}] ", record.line);
    escape_into(&mut out, record.message);
    out
}

fn escape_into(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => {
                let _ = write!(out, "\\u{{{:04X}}}", c as u32);
            }
            c => out.push(c),
        }
    }
}

/// UNIX epoch 밀리초 → `YYYY-MM-DDTHH:MM:SS.mmmZ` (UTC).
pub fn format_utc_millis(ms: u64) -> String {
    let secs = ms / 1000;
    let millis = ms % 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// 1970-01-01 기준 일 수 → (년, 월, 일). Howard Hinnant 의 `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 순환 한도 (NFR-10). `max_files` = 현재 파일 포함 전체 개수.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotationLimits {
    /// 현재 파일 최대 크기 (바이트).
    pub max_bytes: u64,
    /// 현재 파일 포함 최대 파일 수.
    pub max_files: u32,
}

impl Default for RotationLimits {
    /// 10MB x 5 (BR-F-22 · 23).
    fn default() -> Self {
        Self {
            max_bytes: 10 * 1024 * 1024,
            max_files: 5,
        }
    }
}

/// 로그 파일 번호: 0 = `winder.log` (현재), k = `winder.k.log` (k 가 작을수록 최근).
pub type LogIndex = u32;

/// 번호 → 파일 이름 (BR-F-22).
pub fn log_file_name(index: LogIndex) -> String {
    if index == 0 {
        "winder.log".to_owned()
    } else {
        format!("winder.{index}.log")
    }
}

/// 파일 이름 → 번호 ([`log_file_name`] 의 역, 대소문자 무시). 다른 파일 · 0 으로 시작하는 번호는 `None`.
pub fn parse_log_file_name(name: &str) -> Option<LogIndex> {
    let lower = name.to_ascii_lowercase();
    if lower == "winder.log" {
        return Some(0);
    }
    let digits = lower.strip_prefix("winder.")?.strip_suffix(".log")?;
    let valid = !digits.is_empty()
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit());
    if valid { digits.parse().ok() } else { None }
}

/// 순환이 필요한지 (BR-F-23): (현재 크기 + 줄 크기) > 한도. 현재 파일이 비어 있으면 한 줄이 한도보다
/// 커도 순환하지 않는다 (빈 파일만 밀려나는 순환 방지).
pub fn needs_rotation(current_size: u64, line_len: u64, limits: RotationLimits) -> bool {
    current_size > 0 && current_size.saturating_add(line_len) > limits.max_bytes
}

/// 순환 계획 (순수 계산 결과).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotationPlan {
    /// 순환 안 함.
    NoRotate,
    /// 순환: `delete` 를 먼저 지우고 `renames` 를 순서대로 실행.
    Rotate {
        /// 지울 파일 번호 (오름차순). 가장 오래된 보관 번호와 그보다 큰 번호 전부 (BR-F-22, 리뷰 M7).
        delete: Vec<LogIndex>,
        /// 이름 변경 (from, to), 큰 번호부터.
        renames: Vec<(LogIndex, LogIndex)>,
    },
}

/// 순환 계획 계산 (BR-F-22 · 23). 잠금을 얻은 뒤 크기를 다시 확인한 값으로 부른다.
///
/// - `existing`: 지금 있는 로그 파일 번호 ([`parse_log_file_name`] 결과). 현재 크기가 0 보다 크면
///   목록에 없어도 0 (현재 파일) 은 있는 것으로 본다
/// - `current_size`: 현재 파일 (`winder.log`) 크기, `line_len`: 쓰려는 줄 크기 (줄 끝 포함)
///
/// 보관 번호 = 1 ~ `max_files - 1`. 가장 큰 보관 번호 이상인 파일은 모두 지우고 (번호 5 이상 잔여
/// 파일 포함), 나머지를 한 칸씩 민다 (`4 <- 3 <- 2 <- 1 <- 현재`).
pub fn rotation_plan(
    existing: &[LogIndex],
    current_size: u64,
    line_len: u64,
    limits: RotationLimits,
) -> RotationPlan {
    if !needs_rotation(current_size, line_len, limits) {
        return RotationPlan::NoRotate;
    }
    let last = limits.max_files.max(1) - 1;
    let mut present: BTreeSet<LogIndex> = existing.iter().copied().collect();
    present.insert(0);
    let delete = present.iter().copied().filter(|&i| i >= last).collect();
    let renames = (0..last)
        .rev()
        .filter(|i| present.contains(i))
        .map(|i| (i, i + 1))
        .collect();
    RotationPlan::Rotate { delete, renames }
}

/// 계획을 모델에 적용할 때의 오류 (계획 검증용).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanError {
    /// 이름 변경 대상이 이미 있음.
    Collision(LogIndex),
    /// 이름 변경 원본이 없음.
    MissingSource(LogIndex),
}

impl RotationPlan {
    /// 파일 번호 → 크기 모델에 계획 적용 (테스트 · 검증용). 실제 적용 순서와 같다.
    pub fn apply_to_model(&self, files: &mut BTreeMap<LogIndex, u64>) -> Result<(), PlanError> {
        let RotationPlan::Rotate { delete, renames } = self else {
            return Ok(());
        };
        for index in delete {
            files.remove(index);
        }
        for &(from, to) in renames {
            if files.contains_key(&to) {
                return Err(PlanError::Collision(to));
            }
            let size = files.remove(&from).ok_or(PlanError::MissingSource(from))?;
            files.insert(to, size);
        }
        Ok(())
    }
}

/// 연속 쓰기 실패 시 쉼 (LC-07): [`LOG_FAIL_LIMIT`] 회 연속 실패하면 [`LOG_FAIL_PAUSE`] 동안
/// 파일 쓰기를 시도하지 않고 (그동안은 디버거 출력만), 지나면 다시 시도한다 (BR-F-25).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WriteBackoff {
    consecutive_failures: u32,
    paused_until: Option<Instant>,
}

impl WriteBackoff {
    /// 실패 기록 없음.
    pub fn new() -> Self {
        Self::default()
    }

    /// 지금 파일 쓰기를 시도할지. 쉼이 끝났으면 쉼을 풀고 `true`.
    pub fn should_try(&mut self, now: Instant) -> bool {
        match self.paused_until {
            Some(until) if now < until => false,
            Some(_) => {
                self.paused_until = None;
                true
            }
            None => true,
        }
    }

    /// 쓰기 성공.
    pub fn on_success(&mut self) {
        self.consecutive_failures = 0;
    }

    /// 쓰기 실패. 연속 실패가 한도에 닿으면 쉼 시작.
    pub fn on_failure(&mut self, now: Instant) {
        self.consecutive_failures += 1;
        if self.consecutive_failures >= LOG_FAIL_LIMIT {
            self.consecutive_failures = 0;
            self.paused_until = Some(now + LOG_FAIL_PAUSE);
        }
    }

    /// 쉬는 중인지.
    pub fn is_paused(&self, now: Instant) -> bool {
        self.paused_until.is_some_and(|until| now < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(message: &str) -> LogRecord<'_> {
        LogRecord {
            time_ms: 1_796_601_600_123, // 2026-12-07T00:00:00.123Z
            level: LogLevel::Warn,
            pid: 10,
            tid: 20,
            file: r"crates\winder-shell\src\log.rs",
            line: 7,
            message,
        }
    }

    #[test]
    fn line_has_the_fixed_format_and_stays_on_one_line() {
        let line = format_line(&record("a\nb\tc\rd\u{2028}e\u{85}f\u{7}"));
        assert_eq!(
            line,
            "2026-12-07T00:00:00.123Z WARN pid=10 tid=20 [crates\\winder-shell\\src\\log.rs:7] \
             a\\nb\\tc\\rd\\u{2028}e\\u{0085}f\\u{0007}"
        );
        assert!(!line.contains('\n') && !line.contains('\r'));
    }

    #[test]
    fn utc_format_handles_epoch_and_leap_day() {
        assert_eq!(format_utc_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            format_utc_millis(951_782_400_999),
            "2000-02-29T00:00:00.999Z"
        );
    }

    #[test]
    fn release_writes_only_errors_warnings_and_forced_lines() {
        assert!(should_write(LogLevel::Warn, true, false));
        assert!(!should_write(LogLevel::Info, true, false));
        assert!(should_write(LogLevel::Info, true, true));
        assert!(should_write(LogLevel::Debug, false, false));
    }

    #[test]
    fn file_names_round_trip() {
        for index in [0, 1, 4, 5, 12] {
            assert_eq!(parse_log_file_name(&log_file_name(index)), Some(index));
        }
        assert_eq!(parse_log_file_name("Winder.3.LOG"), Some(3));
        for other in [
            "winder.01.log",
            "winder..log",
            "winder.x.log",
            "other.log",
            "winder.log.1",
        ] {
            assert_eq!(parse_log_file_name(other), None, "{other}");
        }
    }

    #[test]
    fn rotation_deletes_the_oldest_and_leftovers_then_shifts() {
        let limits = RotationLimits::default();
        let plan = rotation_plan(&[0, 1, 2, 3, 4, 5, 9], limits.max_bytes, 1, limits);
        assert_eq!(
            plan,
            RotationPlan::Rotate {
                delete: vec![4, 5, 9],
                renames: vec![(3, 4), (2, 3), (1, 2), (0, 1)],
            }
        );
        assert_eq!(rotation_plan(&[0], 10, 10, limits), RotationPlan::NoRotate);
        assert_eq!(
            rotation_plan(&[], 0, u64::MAX, limits),
            RotationPlan::NoRotate
        );
    }

    /// 0 ~ 7 번 파일의 모든 조합 x 한도 1 ~ 6: 충돌 없음, 순환 후 파일 수 <= 한도, 현재 파일 없음.
    #[test]
    fn rotation_never_collides_and_keeps_the_file_limit() {
        for mask in 0u32..256 {
            let existing: Vec<LogIndex> = (0..8).filter(|i| mask & (1 << i) != 0).collect();
            for max_files in 1..=6 {
                let limits = RotationLimits {
                    max_bytes: 100,
                    max_files,
                };
                let plan = rotation_plan(&existing, 100, 1, limits);
                let mut model: BTreeMap<LogIndex, u64> = existing.iter().map(|&i| (i, 1)).collect();
                model.insert(0, 100);
                plan.apply_to_model(&mut model).unwrap();
                assert!((model.len() as u32) < max_files, "{existing:?} {max_files}");
                assert!(!model.contains_key(&0));
                assert!(model.keys().all(|&i| i < max_files));
            }
        }
    }

    #[test]
    fn backoff_pauses_after_three_failures() {
        let start = Instant::now();
        let mut backoff = WriteBackoff::new();
        backoff.on_failure(start);
        backoff.on_failure(start);
        assert!(backoff.should_try(start));
        backoff.on_failure(start);
        assert!(!backoff.should_try(start + Duration::from_secs(29)));
        assert!(backoff.should_try(start + LOG_FAIL_PAUSE));
        assert!(!backoff.is_paused(start + LOG_FAIL_PAUSE));
    }
}
