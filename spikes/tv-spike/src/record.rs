//! Result recording for the spike: console, run log, and markdown sections appended to results.md.
//!
//! Throwaway code (Phase S). Uses std only so the recording path cannot fail because of COM state.

use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Spike folder (compile-time absolute path, so results land in the same place whatever the cwd is,
/// e.g. when Win+E starts the exe from System32).
pub const SPIKE_DIR: &str = env!("CARGO_MANIFEST_DIR");

pub fn results_md() -> PathBuf {
    PathBuf::from(SPIKE_DIR).join("results.md")
}

/// Raw artifacts (screenshots, logs). Ignored by git.
pub fn artifacts_dir() -> PathBuf {
    let dir = PathBuf::from(SPIKE_DIR).join("results");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn profile() -> &'static str {
    if cfg!(debug_assertions) { "debug" } else { "release" }
}

/// UTC timestamp `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn utc_now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    utc_from_unix_ms(d.as_millis() as i64)
}

/// UTC timestamp of a FILETIME tick value (100 ns units since 1601-01-01).
pub fn utc_from_filetime(ticks: u64) -> String {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    if ticks < UNIX_EPOCH_TICKS {
        return "(시각 없음)".into();
    }
    utc_from_unix_ms(((ticks - UNIX_EPOCH_TICKS) / 10_000) as i64)
}

fn utc_from_unix_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, dd) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

/// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// One line to stdout (if any) and to results/run-log.txt. Never fails.
pub fn log(line: impl Display) {
    let text = format!("{} pid={} {}", utc_now(), std::process::id(), line);
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(artifacts_dir().join("run-log.txt"))
    {
        let _ = writeln!(f, "{text}");
    }
}

/// Verdict labels used in result tables.
pub mod verdict {
    pub const PASS: &str = "통과";
    pub const FAIL: &str = "실패";
    pub const OBSERVED: &str = "관찰";
    pub const USER_CHECK: &str = "사용자 확인 필요";
}

/// A markdown section appended to results.md when finished.
pub struct Section {
    title: String,
    rows: Vec<[String; 3]>,
    notes: Vec<String>,
}

impl Section {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), rows: Vec::new(), notes: Vec::new() }
    }

    /// Adds a table row and echoes it to the log.
    pub fn row(&mut self, item: impl Display, value: impl Display, verdict: &str) {
        let item = item.to_string();
        let value = sanitize_cell(&value.to_string());
        log(format_args!("[{}] {item} = {value} ({verdict})", self.title));
        self.rows.push([item, value, verdict.to_string()]);
    }

    pub fn note(&mut self, text: impl Display) {
        let text = text.to_string();
        log(format_args!("[{}] note: {text}", self.title));
        self.notes.push(text);
    }

    pub fn failures(&self) -> usize {
        self.rows.iter().filter(|r| r[2] == verdict::FAIL).count()
    }

    pub fn to_markdown(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!(
            "\n## {} - {} ({}, pid {})\n\n",
            self.title,
            utc_now(),
            profile(),
            std::process::id()
        ));
        s.push_str("| 항목 | 값 | 판정 |\n| --- | --- | --- |\n");
        for [item, value, verdict] in &self.rows {
            s.push_str(&format!("| {item} | {value} | {verdict} |\n"));
        }
        if !self.notes.is_empty() {
            s.push('\n');
            for n in &self.notes {
                s.push_str(&format!("- {n}\n"));
            }
        }
        s
    }

    /// Appends this section to results.md (creates the file with a header if missing).
    pub fn append_to_results(&self) {
        let path = results_md();
        let new_file = !path.exists();
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(mut f) => {
                if new_file {
                    let _ = f.write_all(RESULTS_HEADER.as_bytes());
                }
                let _ = f.write_all(self.to_markdown().as_bytes());
                log(format_args!("results.md 에 '{}' 절 추가", self.title));
            }
            Err(e) => log(format_args!("results.md 쓰기 실패: {e}")),
        }
    }
}

/// Table cells must stay on one line and must not break the markdown table.
fn sanitize_cell(s: &str) -> String {
    s.replace(['\r', '\n'], " ").replace('|', "/")
}

const RESULTS_HEADER: &str = "# tv-spike 결과 기록 (Phase S)\n\n\
- 일회용 기술 검증 스파이크의 결과 원본. 본 코드 (`crates/`) 에서 참조하지 않음\n\
- 계획: `aidlc-docs/construction/plans/foundation-code-generation-plan.md` 3절 (S1 ~ S7)\n\
- 종합 · 판정은 S7 의 `aidlc-docs/construction/foundation/spike-report.md` 에서 정리\n\
- 아래 절은 프로그램이 실행할 때마다 끝에 덧붙임 (최신이 아래). 화면 캡처 · 실행 로그 원본은 `results/` (git 제외)\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_794), (2026, 12, 7));
    }

    #[test]
    fn filetime_to_utc() {
        assert_eq!(utc_from_filetime(116_444_736_000_000_000), "1970-01-01T00:00:00.000Z");
        // 20794 days after 1970-01-01, plus 1.5 s
        assert_eq!(utc_from_filetime(134_410_752_015_000_000), "2026-12-07T00:00:01.500Z");
        assert_eq!(utc_from_filetime(0), "(시각 없음)");
    }

    #[test]
    fn cells_are_single_line() {
        assert_eq!(sanitize_cell("a|b\r\nc"), "a/b  c");
    }
}
