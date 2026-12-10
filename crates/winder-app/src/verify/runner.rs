//! TV 실행기 공통 도구: UI 상태 기다리기 (`UiHandle::snapshot`), 주 창에 명령 보내기, 구간별 UI 응답 측정,
//! 임시 폴더, 셸 열거 · 경로 해석 (이 작업 스레드에서), 로그 읽기.
//!
//! 실행기는 검증 작업 (`Verify(TvId)`, 작업 스레드 STA) 안에서 돈다. UI 상태는 우편함 명령으로만 바꾸고
//! (BR-F-36), 결과는 요약을 짧은 간격으로 읽어 기다린다.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::state::Command;
use winder_core::task::{BatchPolicy, Item, Location, PaneId, TaskOutcome};
use winder_core::verify::{Outcome, VerificationResult};
use winder_shell::log;
use winder_shell::pidl::Pidl;
use winder_shell::probe::{Responsiveness, ResponsivenessProbe};
use winder_shell::shell_tasks::{self, EnumOptions};
use winder_shell::task::TaskContext;
use winder_ui::{UiHandle, UiSnapshot};

/// UI 상태 확인 간격.
const POLL: Duration = Duration::from_millis(10);

/// 실행기 1회의 문맥.
pub struct Runner<'a> {
    /// 주 창 손잡이.
    pub ui: UiHandle,
    /// 자동 실행 (`--verify`): 실제 시스템을 바꾸거나 입력을 보내는 부분은 건너뛴다.
    pub auto: bool,
    ctx: &'a TaskContext<'a>,
}

/// 한 구간의 UI 응답 (주 창 메시지 처리 시간 감시 + 다른 스레드의 응답 확인).
#[derive(Debug, Clone, Copy)]
pub struct UiSpan {
    /// 구간 동안 50ms 를 넘은 메시지 처리 수 (LC-06 경고 수 차이).
    pub warnings: u64,
    /// 구간 동안 최대 처리 시간이 새로 기록됐으면 그 값.
    pub new_max: Option<Duration>,
    /// 구간 전까지의 최대 처리 시간.
    pub previous_max: Duration,
    /// 다른 스레드의 응답 확인 결과.
    pub response: Responsiveness,
}

impl UiSpan {
    /// NFR-03 통과 (50ms 초과 처리 없음, 응답 확인 시간 초과 없음, 응답 없음 표시 없음).
    pub fn ok(&self) -> bool {
        self.warnings == 0 && self.response.longest_stall.is_zero() && !self.response.hung
    }

    /// 보고서 표기.
    pub fn describe(&self) -> String {
        let max = match self.new_max {
            Some(max) => format!("구간 최대 {}", ms(max)),
            None => format!("구간 최대 ≤ {} (이전 최대)", ms(self.previous_max)),
        };
        format!(
            "50ms 초과 {}건, {max}, 응답 확인 {}회 · 최장 무응답 {} · 응답 없음 표시 {}",
            self.warnings,
            self.response.probes,
            ms(self.response.longest_stall),
            if self.response.hung {
                "있음"
            } else {
                "없음"
            }
        )
    }
}

/// 구간 측정 시작점.
pub struct SpanMark {
    warnings: u64,
    max: Duration,
}

impl<'a> Runner<'a> {
    /// 검증 작업 문맥으로 만든다.
    pub fn new(ui: UiHandle, auto: bool, ctx: &'a TaskContext<'a>) -> Self {
        Self { ui, auto, ctx }
    }

    /// 검증 작업이 취소됐는지 (같은 TV 를 다시 실행 · 창 닫기).
    pub fn cancelled(&self) -> bool {
        self.ctx.is_cancelled()
    }

    /// 지금 UI 상태 요약.
    pub fn snapshot(&self) -> UiSnapshot {
        self.ui.snapshot()
    }

    /// 활성 pane (U1 = pane 0).
    pub fn pane(&self) -> PaneId {
        self.snapshot().pane.unwrap_or(PaneId(0))
    }

    /// 명령 보내기.
    pub fn send(&self, command: Command) {
        self.ui.send(command);
    }

    /// 쉬기 (취소되면 `false`).
    pub fn sleep(&self, duration: Duration) -> bool {
        let until = Instant::now() + duration;
        while Instant::now() < until {
            if self.cancelled() {
                return false;
            }
            std::thread::sleep(POLL.min(until.saturating_duration_since(Instant::now())));
        }
        !self.cancelled()
    }

    /// `done` 이 참이 될 때까지 기다린다 (시간 초과 · 취소 = `None`).
    pub fn wait_for(
        &self,
        timeout: Duration,
        done: impl Fn(&UiSnapshot) -> bool,
    ) -> Option<UiSnapshot> {
        let until = Instant::now() + timeout;
        loop {
            let snapshot = self.snapshot();
            if done(&snapshot) {
                return Some(snapshot);
            }
            if self.cancelled() || Instant::now() >= until {
                return None;
            }
            std::thread::sleep(POLL);
        }
    }

    /// 구간 측정 시작 (응답 확인 값을 지우고 감시 누적 값을 기억).
    pub fn span_start(&self, probe: Option<&ResponsivenessProbe>) -> SpanMark {
        if let Some(probe) = probe {
            probe.reset();
        }
        let stats = self.snapshot().watchdog;
        SpanMark {
            warnings: stats.warnings,
            max: stats.max_busy,
        }
    }

    /// 구간 측정 끝.
    pub fn span_end(&self, mark: SpanMark, probe: Option<&ResponsivenessProbe>) -> UiSpan {
        // 마지막 메시지 처리 값까지 반영되게 잠깐 기다린다.
        std::thread::sleep(Duration::from_millis(30));
        let stats = self.snapshot().watchdog;
        UiSpan {
            warnings: stats.warnings.saturating_sub(mark.warnings),
            new_max: (stats.max_busy > mark.max).then_some(stats.max_busy),
            previous_max: mark.max,
            response: probe.map(ResponsivenessProbe::read).unwrap_or_default(),
        }
    }

    /// 주 창 응답 확인 시작 (실패하면 `None`, 보고서에 적음).
    pub fn probe(&self, result: &mut VerificationResult) -> Option<ResponsivenessProbe> {
        match ResponsivenessProbe::start(self.snapshot().hwnd) {
            Ok(probe) => Some(probe),
            Err(error) => {
                result.note(format!(
                    "응답 확인 스레드를 시작하지 못함: {}",
                    error.summary()
                ));
                None
            }
        }
    }

    /// 이 검증 작업의 취소 토큰을 쓰는 (중간 결과는 버리는) 작업 문맥으로 `f` 실행.
    pub fn with_context<T>(&self, f: impl FnOnce(&TaskContext<'_>) -> T) -> T {
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(self.ctx.cancel_token(), &emit);
        f(&ctx)
    }

    /// 경로 해석 (이 작업 스레드에서, winder-shell `resolve_path`).
    pub fn resolve(&self, path: &Path) -> AppResult<Location> {
        let text = path.display().to_string();
        self.with_context(|ctx| {
            shell_tasks::resolve_path(&text, None, ctx)
                .and_then(shell_tasks::ResolvedPath::into_folder)
        })
    }

    /// 폴더 항목 전체 (이 작업 스레드에서 열거).
    pub fn items(&self, location: &Location) -> AppResult<Vec<Item>> {
        let collected: RefCell<Vec<Item>> = RefCell::new(Vec::new());
        let emit = |outcome: TaskOutcome| {
            if let TaskOutcome::Items(items, _) = outcome {
                collected.borrow_mut().extend(items);
            }
        };
        let ctx = TaskContext::new(self.ctx.cancel_token(), &emit);
        let last = shell_tasks::enumerate(
            location,
            EnumOptions::default(),
            BatchPolicy::default(),
            &ctx,
        )?;
        let mut items = collected.into_inner();
        if let TaskOutcome::Items(rest, _) = last {
            items.extend(rest);
        }
        Ok(items)
    }

    /// 주 창을 `path` 로 이동 (명령줄 · 주소창과 같은 경로 해석 흐름 `OpenPathRequested`, BR-F-82) 하고 도착을
    /// 기다린다. 반환 = 보낸 뒤 도착까지 시간.
    pub fn go_to(&self, path: &Path, timeout: Duration) -> AppResult<Duration> {
        let target = self.resolve(path)?;
        let started = Instant::now();
        self.send(Command::OpenPathRequested(
            self.pane(),
            path.display().to_string(),
        ));
        self.wait_arrival(&target, None, timeout)
            .map(|()| started.elapsed())
            .map_err(|state| AppError::io(format!("{} 로 이동하지 못함 ({state})", path.display())))
    }

    /// `location` 으로 이동 (`NavigateRequested`) 하고 도착을 기다린다.
    pub fn navigate(&self, location: Location, timeout: Duration) -> AppResult<Duration> {
        let before = self.snapshot().location;
        let started = Instant::now();
        self.send(Command::NavigateRequested(self.pane(), location.clone()));
        self.wait_arrival(&location, before.as_ref(), timeout)
            .map(|()| started.elapsed())
            .map_err(|state| {
                AppError::io(format!(
                    "{} 로 이동하지 못함 ({state})",
                    location.display_name()
                ))
            })
    }

    /// 응답 없는 경로로 기본 보기 이동을 보낸다 (네트워크를 확인하지 않은 단순 PIDL, TV-07) 그리고 이동 시작
    /// (`OnNavigationPending`) 을 기다린다. 반환 = 보낸 시각.
    pub fn send_dead_navigation(&self, pane: PaneId, path: &str) -> Result<Instant, String> {
        let id = winder_shell::probe::simple_item_id(path)
            .map_err(|error| format!("PIDL 실패: {}", error.summary()))?;
        let started = Instant::now();
        self.send(Command::NavigateRequested(
            pane,
            Location::Item {
                id,
                name: path.to_owned(),
            },
        ));
        self.wait_for(Duration::from_secs(5), |s| s.navigating)
            .map(|_| started)
            .ok_or_else(|| "이동 시작 (OnNavigationPending) 을 보지 못함".to_owned())
    }

    /// 이동 · 해석이 끝나고 위치가 `target` (같은 폴더) 이 될 때까지. `left` 가 있으면 그 위치를 떠난 것으로도
    /// 도착으로 본다 (기본 보기는 내 PC 도 PIDL 위치로 알려 주므로 `ThisPc` 와 직접 비교할 수 없음).
    /// 시간 초과면 마지막 상태 설명.
    fn wait_arrival(
        &self,
        target: &Location,
        left: Option<&Location>,
        timeout: Duration,
    ) -> Result<(), String> {
        let arrived = |s: &UiSnapshot| {
            !s.navigating
                && s.resolving.is_none()
                && s.location.as_ref().is_some_and(|l| {
                    same_folder(l, target) || left.is_some_and(|old| !same_folder(l, old))
                })
        };
        match self.wait_for(timeout, arrived) {
            Some(_) => Ok(()),
            None => {
                let s = self.snapshot();
                Err(format!(
                    "{}: 위치 {}, 이동 중 {}, 해석 중 {}",
                    if self.cancelled() {
                        "취소"
                    } else {
                        "시간 초과"
                    },
                    s.location
                        .as_ref()
                        .map(|l| l.display_name().to_owned())
                        .unwrap_or_default(),
                    s.navigating,
                    s.resolving.is_some()
                ))
            }
        }
    }

    /// 내 PC 로 돌아가기 (실패해도 계속, 보고서에 적음).
    pub fn go_home(&self, result: &mut VerificationResult) {
        if let Err(error) = self.navigate(Location::ThisPc, Duration::from_secs(20)) {
            result.note(format!("내 PC 로 돌아가지 못함: {}", error.summary()));
        }
    }

    /// 기본 보기로 되돌림 (U4 칼럼뷰면 자세히로 전환, 계획 C19).
    pub fn show_explorer(&self) {
        if self.snapshot().column_view.column_view {
            self.send(Command::SetViewMode(
                self.pane(),
                winder_core::view::ViewMode::Details,
            ));
            let _ = self.wait_for(Duration::from_secs(5), |s| !s.column_view.column_view);
        }
    }
}

/// 이 실행기가 만든 임시 폴더 (`%TEMP%\winder-verify-<pid>-<이름>`). 버리면 지운다.
pub struct TempDir(PathBuf);

impl TempDir {
    /// 새로 만든다 (같은 이름이 남아 있으면 지우고 다시).
    pub fn new(name: &str) -> std::io::Result<Self> {
        let path =
            std::env::temp_dir().join(format!("winder-verify-{}-{name}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path)?;
        }
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// 경로.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// 파일 `name` 에 `text` 쓰기.
    pub fn write(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        let path = self.0.join(name);
        std::fs::write(&path, text)?;
        Ok(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 같은 폴더인지: 같은 PIDL 이거나, 둘 다 파일 시스템 폴더면 경로가 같음 (대소문자 무시), 둘 다 가상 폴더면
/// 파싱 이름이 같음. 기본 보기가 알려 주는 PIDL 과 경로 해석 PIDL 은 같은 폴더여도 바이트가 다를 수 있고, 기본
/// 보기는 내 PC 도 PIDL 위치로 알려 주므로 `ThisPc` 는 알려진 폴더 PIDL 로 바꿔 비교한다 (TV-07 첫 실행에서
/// 이미 내 PC 인데 돌아가기를 기다리다 시간 초과).
pub fn same_folder(a: &Location, b: &Location) -> bool {
    if a.same_place(b) {
        return true;
    }
    let (Ok(x), Ok(y)) = (Pidl::from_location(a), Pidl::from_location(b)) else {
        return false;
    };
    if x.to_bytes() == y.to_bytes() {
        return true;
    }
    match (x.file_system_path(), y.file_system_path()) {
        (Some(p), Some(q)) => p.eq_ignore_ascii_case(&q) || p.to_lowercase() == q.to_lowercase(),
        (None, None) => match (x.parsing_name(), y.parsing_name()) {
            (Ok(p), Ok(q)) => p.eq_ignore_ascii_case(&q),
            _ => false,
        },
        _ => false,
    }
}

/// 항목의 파일 시스템 경로 (없으면 `None`).
pub fn file_system_path(item: &Item) -> Option<PathBuf> {
    Pidl::from_item_id(&item.id)
        .ok()?
        .file_system_path()
        .map(PathBuf::from)
}

/// 밀리초 표기 (소수 1자리).
pub fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
}

/// 판정 합치기: 자동 확인 실패가 있으면 Fail, 없고 눈으로 볼 항목이 남으면 확인 필요, 모두 자동이면 Pass.
pub fn verdict(failures: usize, manual_items: bool) -> Outcome {
    if failures > 0 {
        Outcome::Fail
    } else if manual_items {
        Outcome::NeedsReview
    } else {
        Outcome::Pass
    }
}

/// 통과 · 실패 표기.
pub fn pass(ok: bool) -> &'static str {
    if ok { "통과" } else { "실패" }
}

/// 이 프로세스 로그 파일 전체 (없으면 빈 문자열). 순환 직후면 앞부분이 이전 파일에 있을 수 있다.
pub fn log_text() -> String {
    log::global()
        .and_then(|logger| logger.path())
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// 이 프로세스 로그 줄 (다른 Winder 프로세스도 같은 파일에 쓰므로 `pid=` 로 거름).
pub fn own_log_lines(log: &str) -> impl Iterator<Item = &str> {
    let tag = format!(" pid={} ", std::process::id());
    log.lines().filter(move |line| line.contains(&tag))
}

/// 로그 줄의 수준 (`ERROR` · `WARN` · ...).
pub fn log_line_level(line: &str) -> Option<&str> {
    line.split_whitespace().nth(1)
}

/// 이 프로세스 Error 로그 줄 수.
pub fn own_error_lines(log: &str) -> usize {
    own_log_lines(log)
        .filter(|line| log_line_level(line) == Some("ERROR"))
        .count()
}

/// 이 프로세스 개인 작업 집합 (MB, 읽기 실패 = `None`).
pub fn memory_mb() -> Option<f64> {
    winder_shell::metrics::memory_usage()
        .ok()
        .map(|m| m.private_working_set_mb())
}

/// 로그 줄의 시각 (`2026-12-08T03:38:14.444Z ...` → UNIX epoch 밀리초). 형식이 다르면 `None`.
pub fn log_line_time_ms(line: &str) -> Option<u64> {
    let stamp = line.split_whitespace().next()?;
    let bytes = stamp.as_bytes();
    if bytes.len() != 24 || bytes[23] != b'Z' {
        return None;
    }
    let num = |range: std::ops::Range<usize>| -> Option<u64> { stamp.get(range)?.parse().ok() };
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second, millis) = (num(11..13)?, num(14..16)?, num(17..19)?, num(20..23)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    // 그레고리력 날짜 → 1970-01-01 부터 일 수 (Howard Hinnant 의 days_from_civil).
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146_097 + doe).checked_sub(719_468)?;
    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winder_core::log::format_utc_millis;

    #[test]
    fn log_times_round_trip_with_the_log_format() {
        for ms in [0u64, 951_782_400_000, 1_765_165_094_444, 4_102_444_799_999] {
            let line = format!("{} INFO pid=1 tid=2 [a.rs:1] x", format_utc_millis(ms));
            assert_eq!(log_line_time_ms(&line), Some(ms), "{line}");
        }
        assert_eq!(log_line_time_ms("garbage"), None);
        assert_eq!(log_line_time_ms(""), None);
    }

    /// TV-07 첫 실행: 기본 보기는 내 PC 도 PIDL 위치로 알려 주므로 `ThisPc` 와 같은 폴더로 봐야 내 PC 로
    /// 돌아가기 · 도착 기다리기가 시간 초과로 끝나지 않는다. 파일 시스템 폴더는 경로 (대소문자 무시) 로 비교.
    #[test]
    fn this_pc_matches_the_pidl_the_view_reports() {
        let _com = winder_shell::com::ComApartment::sta().expect("COM");
        let pc = Pidl::from_location(&Location::ThisPc).expect("내 PC PIDL");
        let reported = Location::Item {
            id: pc.to_item_id(),
            name: "내 PC".to_owned(),
        };
        assert!(
            !reported.same_place(&Location::ThisPc),
            "식별자 비교만으로는 다름"
        );
        assert!(same_folder(&reported, &Location::ThisPc));
        assert!(same_folder(&Location::ThisPc, &reported));

        let temp = std::env::temp_dir().display().to_string();
        let folder = |path: &str| Location::Item {
            id: winder_shell::probe::simple_item_id(path).expect("PIDL"),
            name: path.to_owned(),
        };
        assert!(!same_folder(&folder(&temp), &Location::ThisPc));
        assert!(!same_folder(&Location::ThisPc, &folder(&temp)));
        assert!(same_folder(&folder(&temp), &folder(&temp.to_uppercase())));
        assert!(!same_folder(&folder(&temp), &folder(r"C:\Windows")));
    }

    #[test]
    fn verdicts_combine_failures_and_manual_items() {
        assert_eq!(verdict(1, true), Outcome::Fail);
        assert_eq!(verdict(0, true), Outcome::NeedsReview);
        assert_eq!(verdict(0, false), Outcome::Pass);
    }
}
