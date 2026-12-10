//! 시작 측정 모드 `--measure-startup` (LC-12 Metrics, TV-04 반복용, NFR-01 · NFR-04, AC-33-1 · AC-33-3).
//!
//! 주 창의 시작 관찰자 ([`StartupObserver`]) 로 붙어, 참고 지표까지 모두 잰 뒤 (`measured`) CSV 1줄을 쓰고
//! 창을 닫는다 (종료 코드 0). 모든 시간은 프로세스 생성 시각 (`GetProcessTimes`) 기준 (NFR-01 측정 정의):
//!
//! | 열 | 내용 |
//! | --- | --- |
//! | `first_frame_ms` | 첫 프레임 = 주 창 첫 `WM_PAINT` 처리 + `DwmFlush` 완료 (NFR-01 판정 값) |
//! | `process_to_main_ms` · `main_to_frame_ms` | 첫 프레임 시간을 `main` 진입 전 (로더 · 정적 초기화) 과 뒤로 나눔 |
//! | `log_ms` ~ `frame_ms` | 시작 요약 1줄의 단계 시간 (BR-F-02) |
//! | `ready_ms` | 첫 폴더 표시 완료 (기본 보기 첫 이동 완료 이벤트) |
//! | `full_frame_ms` | 참고 지표: 창 전체 첫 그리기 (첫 프레임 뒤 그릴 창이 남지 않은 첫 시점) |
//! | `items_shown_ms` | 기본 보기에 항목이 처음 보인 시점 |
//! | `content_frame_ms` | 참고 지표: 항목 그리기 끝 (항목이 보인 뒤 그릴 창이 남지 않은 첫 시점) |
//! | `pws_mb` · `private_mb` | 측정 직후 `PrivateWorkingSetSize` · `PrivateUsage` |
//! | `idle_s` · `idle_pws_mb` · `idle_private_mb` | `--measure-idle` 초 유휴 뒤 메모리 (NFR-04: 60초) |
//!
//! 기본 CSV = `%LOCALAPPDATA%\Winder\verify\startup-runs.csv`. 중앙값은 `tools/measure-startup.ps1` 이 낸다.
//!
//! U2 폴더 측정 모드 (`--measure-folder`, LC-20) 는 [`folder`], U4 칼럼뷰 시나리오 (`--measure-scenario column*`,
//! LC-45) 는 [`column`], U3 조작 측정 모드 (`--measure-ops`, LC-33) 는 [`ops`] 에 있고 CSV · 메모리 도구를 함께 쓴다.

pub mod column;
pub mod folder;
pub mod ops;
pub mod split;

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use winder_core::log::format_utc_millis;
use winder_core::startup::{StartupStage, StartupTiming};
use winder_shell::metrics::{self, MemoryUsage};
use winder_shell::system;
use winder_shell::{log_info, log_warn};
use winder_ui::{StartupObserver, StartupReport, UiHandle};

use crate::launch::MeasureArgs;

/// CSV 머리줄 (열 순서 고정, `tools/measure-startup.ps1` 이 이름으로 읽음).
pub const CSV_HEADER: &str = "utc,profile,pid,first_frame_ms,process_to_main_ms,main_to_frame_ms,log_ms,os_ms,com_ms,window_ms,browser_ms,tree_ms,frame_ms,ready_ms,full_frame_ms,items_shown_ms,content_frame_ms,pws_mb,private_mb,idle_s,idle_pws_mb,idle_private_mb";

/// 기본 CSV 파일 이름 (`%LOCALAPPDATA%\Winder\verify` 아래).
pub const DEFAULT_CSV: &str = "startup-runs.csv";

/// 첫 프레임 뒤 이 시간 안에 측정이 끝나지 않으면 (첫 이동이 끝나지 않음 등) 행 없이 창을 닫는다.
const MEASURE_TIMEOUT: Duration = Duration::from_secs(40);

/// 빌드 종류 (`release` · `debug`).
pub fn profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

/// 측정 모드 관찰자.
pub struct MeasureObserver {
    args: MeasureArgs,
    done: Arc<AtomicBool>,
}

impl MeasureObserver {
    /// 옵션으로 만든다.
    pub fn new(args: MeasureArgs) -> Self {
        Self {
            args,
            done: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl StartupObserver for MeasureObserver {
    fn first_frame(&mut self, _timing: &StartupTiming, ui: &UiHandle) {
        let done = Arc::clone(&self.done);
        let ui = ui.clone();
        let limit = MEASURE_TIMEOUT + Duration::from_secs(self.args.idle_secs);
        spawn("winder-measure-timeout", move || {
            std::thread::sleep(limit);
            if !done.swap(true, Ordering::SeqCst) {
                log_warn!(
                    "시작 측정이 {}초 안에 끝나지 않아 기록 없이 닫습니다",
                    limit.as_secs()
                );
                ui.close();
            }
        });
    }

    fn measured(&mut self, report: &StartupReport, ui: &UiHandle) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        // 파일 쓰기 · 유휴 대기는 UI 스레드 밖에서.
        let report = report.clone();
        let ui = ui.clone();
        let args = self.args.clone();
        spawn("winder-measure-write", move || {
            let memory = metrics::memory_usage().ok();
            let idle = (args.idle_secs > 0).then(|| {
                std::thread::sleep(Duration::from_secs(args.idle_secs));
                metrics::memory_usage().ok()
            });
            let row = csv_row(
                &format_utc_millis(system::now_ms()),
                std::process::id(),
                &report,
                memory,
                args.idle_secs,
                idle.flatten(),
            );
            let written = csv_path(args.out.clone())
                .and_then(|path| append_row(&path, CSV_HEADER, &row).map(|()| path));
            match written {
                Ok(path) => log_info!("시작 측정 기록: {} ({row})", path.display()),
                Err(error) => log_warn!("시작 측정을 쓰지 못했습니다: {error}"),
            }
            ui.close();
        });
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.to_owned()).spawn(f) {
        log_warn!("{name} 스레드를 만들지 못했습니다: {error}");
    }
}

/// CSV 경로 (지정 없으면 기본 경로).
pub fn csv_path(out: Option<PathBuf>) -> std::io::Result<PathBuf> {
    match out {
        Some(path) => Ok(path),
        None => system::verification_log_path()
            .map_err(|e| std::io::Error::other(e.to_string()))
            .map(|log| log.with_file_name(DEFAULT_CSV)),
    }
}

/// 1줄 덧붙이기 (새 파일 · 빈 파일이면 머리줄 `header` 먼저).
fn append_row(path: &Path, header: &str, row: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    let mut text = String::new();
    if file.metadata()?.len() == 0 {
        text.push_str(header);
        text.push('\n');
    }
    text.push_str(row);
    text.push('\n');
    file.write_all(text.as_bytes())
}

fn ms(value: Option<Duration>) -> String {
    value.map_or_else(String::new, |d| format!("{:.1}", d.as_secs_f64() * 1000.0))
}

fn mb(value: Option<u64>) -> String {
    value.map_or_else(String::new, |bytes| {
        format!("{:.1}", bytes as f64 / (1024.0 * 1024.0))
    })
}

/// 측정 1회 → CSV 1줄 ([`CSV_HEADER`] 순서, 없는 값 = 빈 칸).
pub fn csv_row(
    utc: &str,
    pid: u32,
    report: &StartupReport,
    memory: Option<MemoryUsage>,
    idle_secs: u64,
    idle: Option<MemoryUsage>,
) -> String {
    let timing = report.timing.as_ref();
    let first_frame = timing.and_then(|t| t.since_process_create);
    let total = timing.map(|t| t.total);
    let before_main = first_frame.zip(total).map(|(f, t)| f.saturating_sub(t));
    let stage = |s: StartupStage| ms(timing.and_then(|t| t.stage(s)));
    let idle_text = if idle_secs > 0 {
        idle_secs.to_string()
    } else {
        String::new()
    };
    [
        utc.to_owned(),
        profile().to_owned(),
        pid.to_string(),
        ms(first_frame),
        ms(before_main),
        ms(total),
        stage(StartupStage::LogInit),
        stage(StartupStage::OsCheck),
        stage(StartupStage::ComInit),
        stage(StartupStage::WindowCreate),
        stage(StartupStage::BrowserCreate),
        stage(StartupStage::TreeCreate),
        stage(StartupStage::FirstFrame),
        ms(report.ready),
        ms(report.full_frame),
        ms(report.items_shown),
        ms(report.content_frame),
        mb(memory.map(|m| m.private_working_set)),
        mb(memory.map(|m| m.private_usage)),
        idle_text,
        mb(idle.map(|m| m.private_working_set)),
        mb(idle.map(|m| m.private_usage)),
    ]
    .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn millis(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_row_has_one_value_per_header_column() {
        let mut timing = StartupTiming::new();
        timing.record(StartupStage::LogInit, millis(1));
        timing.record(StartupStage::WindowCreate, millis(10));
        timing.record(StartupStage::FirstFrame, millis(20));
        timing.total = millis(100);
        timing.since_process_create = Some(millis(130));
        let report = StartupReport {
            timing: Some(timing),
            ready: Some(millis(140)),
            full_frame: Some(millis(135)),
            items_shown: None,
            content_frame: None,
        };
        let memory = MemoryUsage {
            private_working_set: 8 * 1024 * 1024,
            private_usage: 12 * 1024 * 1024,
        };
        let row = csv_row(
            "2026-12-08T00:00:00.000Z",
            7,
            &report,
            Some(memory),
            0,
            None,
        );
        let cells: Vec<&str> = row.split(',').collect();
        let header: Vec<&str> = CSV_HEADER.split(',').collect();
        assert_eq!(cells.len(), header.len());
        let cell = |name: &str| cells[header.iter().position(|h| *h == name).unwrap()];
        assert_eq!(cell("first_frame_ms"), "130.0");
        assert_eq!(cell("process_to_main_ms"), "30.0");
        assert_eq!(cell("main_to_frame_ms"), "100.0");
        assert_eq!(cell("log_ms"), "1.0");
        assert_eq!(cell("os_ms"), "");
        assert_eq!(cell("ready_ms"), "140.0");
        assert_eq!(cell("full_frame_ms"), "135.0");
        assert_eq!(cell("items_shown_ms"), "");
        assert_eq!(cell("pws_mb"), "8.0");
        assert_eq!(cell("private_mb"), "12.0");
        assert_eq!(cell("idle_s"), "");
        assert_eq!(cell("profile"), profile());
    }

    #[test]
    fn an_empty_report_still_fills_every_column() {
        let row = csv_row("t", 1, &StartupReport::default(), None, 60, None);
        assert_eq!(row.split(',').count(), CSV_HEADER.split(',').count());
        assert!(row.contains(",60,"));
    }
}
