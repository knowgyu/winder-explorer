//! 로그 속성 기반 테스트 (M8, PBT-02 · 03): 순환 한도 (BR-F-22 · 23, AC-32-2), 한 줄 형식 (BR-F-21,
//! AC-32-1), UTC 시각 왕복, 파일 이름 왕복.
//!
//! 순환은 로그 파일 모델 (번호 → 생성 순번 · 크기) 에 쓰기를 차례로 적용해 확인한다. 실제 파일 입출력은
//! `winder-shell` 의 Logger (M11, M14) 가 맡는다.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::log_message;
use proptest::prelude::*;
use proptest::sample::select;
use winder_core::log::{
    LogIndex, LogLevel, LogRecord, RotationLimits, RotationPlan, format_line, format_utc_millis,
    log_file_name, parse_log_file_name, rotation_plan,
};

/// 9999-12-31T23:59:59.999Z (4자리 연도의 끝).
const MAX_TIME_MS: u64 = 253_402_300_799_999;

/// 로그 파일 1개 (모델).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct File {
    /// 만든 순서 (클수록 최근).
    id: u64,
    /// 크기 (바이트).
    size: u64,
}

/// 처음 있던 로그 파일: 번호 0 ~ 12 (번호 5 이상 잔여 파일 포함) 와 크기 (한도의 2배까지).
fn initial_files(max_bytes: u64) -> BoxedStrategy<BTreeMap<LogIndex, u64>> {
    prop::collection::btree_map(0u32..=12, 0..=2 * max_bytes, 0..8).boxed()
}

/// 한 줄 크기 (줄 끝 포함): 작은 줄 · 한도의 1/3 ~ 1/2 · 한도 부근 · 한도를 넘는 줄.
fn line_len(max_bytes: u64) -> BoxedStrategy<u64> {
    prop_oneof![
        6 => 1..=4096u64,
        3 => max_bytes / 3..=max_bytes / 2,
        1 => select(vec![max_bytes - 1, max_bytes, max_bytes + 1]),
        1 => max_bytes + 1..=2 * max_bytes,
    ]
    .boxed()
}

/// 쓰기를 차례로 적용하며 BR-F-22 · 23 을 확인한다.
///
/// - 순환 여부: (현재 크기 + 줄 크기) > 한도일 때만. 현재 파일이 비어 있으면 순환하지 않음 (빈 파일만
///   밀려나는 순환 방지, 한 줄이 한도보다 큰 경우)
/// - 순환: 가장 오래된 보관 번호 (`max_files - 1`) 이상인 파일 (번호 5 이상 잔여 포함) 삭제 후 나머지를
///   한 칸씩 밂. 남는 파일 = 순환 전 번호 < `max_files - 1` 인 파일, 이름 충돌 · 없는 원본 없음
/// - 순환을 한 번이라도 한 뒤에는 파일 수 <= `max_files`, 번호 < `max_files`
/// - 현재 파일 크기 <= 한도 (한도보다 큰 한 줄만 있는 경우 제외)
/// - 번호가 작을수록 최근 파일 (1 이 가장 최근 보관 파일)
fn check_rotation(
    initial: &BTreeMap<LogIndex, u64>,
    writes: &[u64],
    limits: RotationLimits,
) -> Result<(), TestCaseError> {
    // 처음 파일은 번호가 작을수록 최근이라고 본다.
    let mut files: BTreeMap<LogIndex, File> = initial
        .iter()
        .map(|(&index, &size)| {
            (
                index,
                File {
                    id: 1_000 - u64::from(index),
                    size,
                },
            )
        })
        .collect();
    let mut next_id = 1_001;
    let mut rotated = false;
    let keep_below = limits.max_files.max(1) - 1;
    for &len in writes {
        let current = files.get(&0).map_or(0, |f| f.size);
        let existing: Vec<LogIndex> = files.keys().copied().collect();
        let plan = rotation_plan(&existing, current, len, limits);
        let must_rotate = current > 0 && current + len > limits.max_bytes;
        match &plan {
            RotationPlan::NoRotate => prop_assert!(!must_rotate, "{} + {}", current, len),
            RotationPlan::Rotate { delete, renames } => {
                prop_assert!(must_rotate, "{} + {}", current, len);
                let survivors: BTreeSet<u64> = files
                    .iter()
                    .filter(|(index, _)| **index < keep_below)
                    .map(|(_, f)| f.id)
                    .collect();
                let mut sizes: BTreeMap<LogIndex, u64> =
                    files.iter().map(|(&i, f)| (i, f.size)).collect();
                prop_assert_eq!(plan.apply_to_model(&mut sizes), Ok(()));
                for index in delete {
                    prop_assert!(
                        files.remove(index).is_some(),
                        "delete of a missing file {}",
                        index
                    );
                }
                for &(from, to) in renames {
                    prop_assert!(!files.contains_key(&to), "rename collides at {}", to);
                    let moved = files.remove(&from);
                    prop_assert!(moved.is_some(), "rename of a missing file {}", from);
                    if let Some(file) = moved {
                        files.insert(to, file);
                    }
                }
                prop_assert!(!files.contains_key(&0));
                prop_assert_eq!(
                    files.values().map(|f| f.id).collect::<BTreeSet<_>>(),
                    survivors
                );
                prop_assert!(files.keys().all(|&i| i < limits.max_files.max(1)));
                let model_sizes: BTreeMap<LogIndex, u64> =
                    files.iter().map(|(&i, f)| (i, f.size)).collect();
                prop_assert_eq!(sizes, model_sizes);
                rotated = true;
            }
        }
        let file = files.entry(0).or_insert_with(|| {
            next_id += 1;
            File {
                id: next_id,
                size: 0,
            }
        });
        file.size += len;
        let current = *file;
        if rotated {
            prop_assert!(files.len() as u64 <= u64::from(limits.max_files.max(1)));
        }
        prop_assert!(
            current.size <= limits.max_bytes || current.size == len,
            "current file grew to {} with line {}",
            current.size,
            len
        );
        let ids: Vec<u64> = files.values().map(|f| f.id).collect();
        prop_assert!(
            ids.windows(2).all(|w| w[0] > w[1]),
            "recency order {:?}",
            files
        );
    }
    Ok(())
}

fn level_name(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "ERROR",
        LogLevel::Warn => "WARN",
        LogLevel::Info => "INFO",
        LogLevel::Debug => "DEBUG",
    }
}

/// BR-F-21 의 치환 (함수 문서의 약속): 줄바꿈 · CR · 탭 = `\n` · `\r` · `\t`, 그 밖 제어 문자와 U+2028 ·
/// U+2029 = `\u{XXXX}`, 나머지 (역슬래시 포함) 는 그대로.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{{{:04X}}}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out
}

/// `escaped` 의 역 (역슬래시가 없는 원문에서만 정확).
fn unescaped(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'u' => {
                let rest: String = chars.by_ref().take_while(|&d| d != '}').collect();
                let hex = rest.strip_prefix('{')?;
                out.push(char::from_u32(u32::from_str_radix(hex, 16).ok()?)?);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn is_leap(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` → UNIX epoch 밀리초 (시험용 독립 구현, 달력 범위 검사 포함).
fn parse_utc(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    let separators = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'.'),
        (23, b'Z'),
    ];
    if b.len() != 24 || separators.iter().any(|&(i, s)| b[i] != s) {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<u64> {
        let digits = text.get(from..to)?;
        if digits.bytes().all(|d| d.is_ascii_digit()) {
            digits.parse().ok()
        } else {
            None
        }
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second, millis) = (
        number(11, 13)?,
        number(14, 16)?,
        number(17, 19)?,
        number(20, 23)?,
    );
    let valid = year >= 1970
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !valid {
        return None;
    }
    let days: u64 = (1970..year)
        .map(|y| if is_leap(y) { 366 } else { 365 })
        .sum::<u64>()
        + (1..month).map(|m| days_in_month(year, m)).sum::<u64>()
        + (day - 1);
    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + millis)
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/log_prop.txt"))]

    /// PBT-03 (BR-F-22 · 23, AC-32-2): 임의 기존 파일 (번호 5 이상 포함) · 연속 쓰기 크기에서 10MB x 5 한도.
    #[test]
    fn rotation_keeps_the_ten_megabyte_five_file_limit(
        initial in initial_files(RotationLimits::default().max_bytes),
        writes in prop::collection::vec(line_len(RotationLimits::default().max_bytes), 0..64),
    ) {
        check_rotation(&initial, &writes, RotationLimits::default())?;
    }

    /// 같은 규칙을 작은 한도 (파일 1 ~ 8개, 1 ~ 64바이트) 로: 순환이 자주 일어나는 입력에서도 성립.
    #[test]
    fn rotation_rules_hold_for_any_limits(
        (limits, initial, writes) in (1u32..=8, 1u64..=64).prop_flat_map(|(max_files, max_bytes)| {
            let limits = RotationLimits { max_bytes, max_files };
            (
                Just(limits),
                initial_files(max_bytes),
                prop::collection::vec(1..=max_bytes + max_bytes / 2 + 1, 0..64),
            )
        }),
    ) {
        check_rotation(&initial, &writes, limits)?;
    }

    /// PBT-03 (BR-F-21, AC-32-1): 임의 메시지 · 파일 이름 (줄바꿈 · 탭 · 제어 문자 · U+2028 · 서로게이트 쌍 ·
    /// 한글) 에서 결과는 항상 한 줄이고 `<시각> <LEVEL> pid=<n> tid=<n> [<file>:<line>] <message>` 형식.
    /// 역슬래시가 없는 원문은 치환을 되돌리면 그대로 (줄 정보 손실 없음).
    #[test]
    fn a_record_is_always_one_well_formed_line(
        time_ms in 0..=MAX_TIME_MS,
        level in select(vec![LogLevel::Error, LogLevel::Warn, LogLevel::Info, LogLevel::Debug]),
        pid in any::<u32>(),
        tid in any::<u32>(),
        file in log_message(),
        line in any::<u32>(),
        message in log_message(),
    ) {
        let record = LogRecord { time_ms, level, pid, tid, file: &file, line, message: &message };
        let text = format_line(&record);
        prop_assert!(
            !text.chars().any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}'),
            "{:?}",
            text
        );
        prop_assert_eq!(text.get(..24).and_then(parse_utc), Some(time_ms));
        let expected_rest = format!(
            " {} pid={pid} tid={tid} [{}:{line}] {}",
            level_name(level),
            escaped(&file),
            escaped(&message)
        );
        prop_assert_eq!(text.get(24..), Some(expected_rest.as_str()));
        if !message.contains('\\') {
            prop_assert_eq!(unescaped(&escaped(&message)), Some(message.clone()));
        }
    }

    /// PBT-02: UTC 시각 형식 ↔ 해석 왕복 (해석 = 시험용 독립 구현, 윤년 · 월말 · 연말 포함).
    #[test]
    fn utc_timestamps_round_trip(ms in 0..=MAX_TIME_MS) {
        let text = format_utc_millis(ms);
        prop_assert_eq!(parse_utc(&text), Some(ms), "{}", text);
    }

    /// PBT-02 (BR-F-22): 로그 파일 이름 ↔ 번호 왕복. 읽을 수 있는 이름은 표준 이름 (대소문자만 다를 수 있음).
    #[test]
    fn log_file_names_round_trip(
        index in any::<u32>(),
        name in "[Ww][Ii][Nn][Dd][Ee][Rr](\\.[0-9]{1,11})?\\.[Ll][Oo][Gg]|[a-z0-9.]{0,14}",
    ) {
        prop_assert_eq!(parse_log_file_name(&log_file_name(index)), Some(index));
        if let Some(parsed) = parse_log_file_name(&name) {
            prop_assert!(log_file_name(parsed).eq_ignore_ascii_case(&name), "{} -> {}", name, parsed);
        }
    }
}
