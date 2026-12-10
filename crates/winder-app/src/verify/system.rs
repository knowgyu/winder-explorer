//! 시스템 쪽 TV: TV-02 (U2 Ctrl+N 새 프로세스 + 실행 단축키 실행 · 원복), TV-04 (콜드 스타트 · 메모리), TV-06
//! (휴지통 삭제 · 복원, U3 Winder 복사 + 진행 알림 패닉 주입), TV-03 의 U2 새 COM 콜백 패닉 주입
//! ([`panic_injection`], NFR-08) · U3 새 콜백 · 경계 패닉 주입 ([`u3_panic_injection`], 계획 Step O20).
//!
//! - TV-02 의 실행 단축키 부분 · TV-06 은 사용자 환경을 실제로 바꾼다 (TV-02: 실제 Run 값 · 전역 단축키 등록 ·
//!   합성 키 입력, TV-06: 실제 휴지통 · 셸 실행 취소 기록). 검증 메뉴에서 사용자가 직접 시작했을 때만 실행하고,
//!   자동 실행 (`--verify`) 에서는 건너뛴다. 끝나면 시작 전 상태로 되돌리고 그 결과를 확인해 기록한다
//! - TV-02 의 Ctrl+N 부분 (U2, NFR-07) 은 시스템을 바꾸지 않아 자동 실행에서도 돈다: 이 창이 새 창 명령
//!   (`NewWindowRequested`, Ctrl+N 과 같은 명령) 3회로 새 프로세스 3개를 띄우고, 1개를 강제 종료한 뒤 나머지를
//!   확인하고, 시험이 연 창은 모두 닫는다
//! - TV-04 는 자동 실행 가능: 이 exe 를 `--measure-startup` 으로 10번 새 프로세스로 띄워 재고 (창이 잠깐
//!   보였다 닫힘), 이 창의 1분 유휴 메모리를 잰다

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::time::{Duration, Instant};

use winder_core::fileop::{FileOpKind, FileOpRequest, OpOrigin, Surface};
use winder_core::hotkey::{HotkeyCombo, HotkeyStatus, load_backup, read_run_value};
use winder_core::state::Command;
use winder_core::task::Location;
use winder_core::verify::{TvId, VerificationResult, median};
use winder_shell::agent::ProcessAgent;
use winder_shell::hotkey::LaunchHotkey;
use winder_shell::metrics;
use winder_shell::probe::{self, OpPanicSite, PanicSite, ResponsivenessProbe, TopWindow};
use winder_shell::recycle;
use winder_shell::registry::HkcuRegistry;
use winder_shell::system;
use winder_ui::ids::CLASS_MAIN_WINDOW;
use winder_ui::ops_measure::{self, OpsFault};

use super::runner::{
    Runner, TempDir, file_system_path, log_line_time_ms, log_text, ms, own_error_lines,
    own_log_lines, pass, verdict,
};
use crate::measure::{self, CSV_HEADER};

/// 자동 실행에서 건너뛴 TV 결과.
pub fn on_demand_only(id: TvId, what: &str) -> VerificationResult {
    let mut result = VerificationResult::new(id);
    result.note(format!(
        "자동 실행 (--verify) 에서는 건너뜀: {what}. debug 빌드 툴바 '검증' 메뉴에서 직접 시작할 때만 실행"
    ));
    result
}

// ---------- TV-02 ----------

/// 합성 입력 횟수 (TV-02 절차: 3회 → 새 프로세스 3개).
const PRESSES: usize = 3;
/// NFR-01 (입력 → 첫 프레임 중앙값).
const FIRST_FRAME_LIMIT_MS: f64 = 300.0;
/// NFR-18 상주 프로세스 개인 작업 집합.
const AGENT_LIMIT_MB: f64 = 10.0;

fn main_windows() -> Vec<TopWindow> {
    probe::top_level_windows()
        .into_iter()
        .filter(|w| w.class == CLASS_MAIN_WINDOW)
        .collect()
}

/// 로그에서 `pid` 의 시작 요약 줄 (`startup total=`) 시각.
fn first_frame_logged_at(log: &str, pid: u32) -> Option<u64> {
    let tag = format!(" pid={pid} ");
    log.lines()
        .filter(|line| line.contains(&tag) && line.contains("startup total="))
        .find_map(log_line_time_ms)
}

/// TV-02: (U2) Ctrl+N 3회 → 새 프로세스 3개 · 위치 · 1개 종료 뒤 나머지 유지 (NFR-07) + 실행 단축키 켜기 →
/// 합성 입력 3회 → 새 프로세스 3개 · 입력 → 첫 프레임 → 끄기 → Run 값 원복 (BR-F-41 ~ 49, NFR-07 · 14 · 18,
/// AC-20-2 · AC-20-3 · AC-21-1). 자동 실행에서는 Ctrl+N 부분만.
pub fn tv02(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv02);
    let new_window_failures = new_windows(runner, &mut result);
    if runner.auto {
        result.note("자동 실행 (--verify) 에서는 실행 단축키 부분을 건너뜀: 실제 Run 값 변경 · 전역 단축키 등록 · 합성 키 입력. debug 빌드 툴바 '검증' 메뉴에서 직접 시작할 때만 실행");
        result.outcome = verdict(new_window_failures, true);
        return result;
    }
    let registry = HkcuRegistry::new();
    let before = match read_run_value(&registry) {
        Ok(state) => state,
        Err(error) => {
            result.note(format!("Run 값을 읽지 못함: {}", error.summary()));
            result.outcome = verdict(1, true);
            return result;
        }
    };
    let mut hotkey = match LaunchHotkey::for_current_exe() {
        Ok(hotkey) => hotkey,
        Err(error) => {
            result.note(format!("실행 단축키 구성 실패: {}", error.summary()));
            result.outcome = verdict(1, true);
            return result;
        }
    };
    let initial = hotkey.status();
    result.measure(
        "시작 전 상태 · Run 값",
        format!(
            "{} · {}",
            initial
                .as_ref()
                .map_or_else(|e| e.summary(), HotkeyStatus::label),
            describe_run(&before)
        ),
    );
    // 사용자가 켜 둔 실행 단축키 (Winder 를 가리키는 Run 값) 는 바꾸지 않는다.
    if !matches!(
        initial,
        Ok(HotkeyStatus::Off | HotkeyStatus::ChangedByOther { .. })
    ) {
        result.note("실행 단축키가 이미 켜져 있거나 상태를 알 수 없어 시험하지 않음 (사용자 설정 보호). 끄고 (--hotkey-off) 다시 실행");
        result.outcome = verdict(1, true);
        return result;
    }

    let combo = HotkeyCombo::DEFAULT;
    let mut failures = new_window_failures;
    match hotkey.enable(combo) {
        Ok(HotkeyStatus::Ok) => {
            result.measure(format!("켜기 ({combo})"), "정상");
            failures += presses(runner, combo, &mut result);
        }
        Ok(other) => {
            result.measure(format!("켜기 ({combo})"), other.label());
            failures += 1;
        }
        Err(error) => {
            result.measure(
                format!("켜기 ({combo})"),
                format!("실패: {}", error.summary()),
            );
            failures += 1;
        }
    }

    // 끄기 → 원복 확인 (켜기가 실패했어도 확인).
    let disabled = hotkey.disable();
    result.measure(
        "끄기",
        disabled
            .as_ref()
            .map_or_else(|e| format!("실패: {}", e.summary()), HotkeyStatus::label),
    );
    let after = read_run_value(&registry);
    let restored = after.as_ref().is_ok_and(|a| *a == before);
    result.measure(
        format!(
            "Run 값 원복 (형식 · 바이트 비교, NFR-14, {})",
            pass(restored)
        ),
        after.as_ref().map_or_else(|e| e.summary(), describe_run),
    );
    let backup_gone = matches!(load_backup(&registry), Ok(None));
    result.measure(
        format!("백업 값 삭제 ({})", pass(backup_gone)),
        if backup_gone {
            "없음"
        } else {
            "남아 있음"
        },
    );
    let agent_gone = ProcessAgent::for_current_exe()
        .map(|agent| agent.running_pid().is_none())
        .unwrap_or(false);
    result.measure(
        format!(
            "끄기 뒤 상주 프로세스 종료 · 조합 해제 ({})",
            pass(agent_gone)
        ),
        if agent_gone {
            "없음"
        } else {
            "남아 있음"
        },
    );
    failures += usize::from(disabled.is_err())
        + usize::from(!restored)
        + usize::from(!backup_gone)
        + usize::from(!agent_gone);
    result.note(format!(
        "실행 exe = {} (빌드 {}), 원래 값이 {} 인 경우를 실제 레지스트리로 1회. 다른 초기 상태는 core 속성 시험 (메모리 구현)",
        system::exe_path().map(|p| p.display().to_string()).unwrap_or_default(),
        measure::profile(),
        if matches!(before, winder_core::hotkey::RunValueState::Absent) {
            "없음"
        } else {
            "있음"
        }
    ));
    result.note("확인 목록 (Build and Test): 실제 키 입력, 관리자 권한 창이 앞에 있을 때, 로그온 자동 시작 (HKCU Run)");
    result.outcome = verdict(failures, true);
    result
}

// ---------- TV-02 (U2): Ctrl+N 새 창 = 새 프로세스 (NFR-07) ----------

/// Ctrl+N 횟수 (NFR-07 확인 방법: 3회 → 프로세스 3개).
const NEW_WINDOWS: usize = 3;
/// 새 창이 뜨기 · 위치에 도착하기를 기다리는 한도 (debug 빌드 시작 포함).
const NEW_WINDOW_WAIT: Duration = Duration::from_secs(20);

/// Ctrl+N 3회 (`NewWindowRequested` = Ctrl+N 키가 내는 명령, 시스템 입력 아님) → 새 프로세스 3개 · 각 창 위치 =
/// 이 창 pane 위치 (창 제목 비교) → 1개 강제 종료 뒤 나머지 2개 · 이 창 응답 → 시험 창 닫기 (BR-N-54, NFR-07,
/// AC-26-1). 반환 = 실패 수.
pub(super) fn new_windows(runner: &Runner<'_>, result: &mut VerificationResult) -> usize {
    let dir = match TempDir::new("ctrln") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(Ctrl+N) 시험 폴더", format!("만들지 못함: {error}"));
            return 1;
        }
    };
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(20)) {
        result.measure("(Ctrl+N) 시험 폴더로 이동", error.summary());
        return 1;
    }
    let own = runner.snapshot().hwnd;
    let folder = dir
        .path()
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // 창 제목 ("Winder - <위치 이름>") 이 도착한 폴더로 바뀔 때까지.
    let _ = runner.wait_for(Duration::from_secs(5), |_| {
        probe::window_text(own).contains(&folder)
    });
    let source_title = probe::window_text(own);

    let mut failures = 0;
    let mut known: HashSet<u32> = main_windows().iter().map(|w| w.pid).collect();
    let mut launched: Vec<TopWindow> = Vec::new();
    let started = Instant::now();
    for press in 1..=NEW_WINDOWS {
        if runner.cancelled() {
            break;
        }
        runner.send(Command::NewWindowRequested);
        let appeared = runner.wait_for(NEW_WINDOW_WAIT, |_| {
            main_windows().iter().any(|w| !known.contains(&w.pid))
        });
        match appeared.and_then(|_| main_windows().into_iter().find(|w| !known.contains(&w.pid))) {
            Some(window) => {
                known.insert(window.pid);
                launched.push(window);
            }
            None => {
                result.measure(
                    format!("(Ctrl+N) {press}회"),
                    format!("{} 안에 새 Winder 창 없음", ms(NEW_WINDOW_WAIT)),
                );
                failures += 1;
            }
        }
    }
    let processes = launched.len();
    let ok = processes == NEW_WINDOWS && launched.iter().all(|w| w.pid != std::process::id());
    result.measure(
        format!(
            "(Ctrl+N) {NEW_WINDOWS}회 → 새 프로세스 (NFR-07 {NEW_WINDOWS}개, {})",
            pass(ok)
        ),
        format!(
            "{processes}개 (PID {}), {} 동안",
            launched
                .iter()
                .map(|w| w.pid.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            ms(started.elapsed())
        ),
    );
    failures += usize::from(!ok);

    // 각 창 위치 = 이 창 pane 위치 (같은 제목).
    let mut titles = Vec::new();
    let mut same = 0;
    for window in &launched {
        let arrived = runner
            .wait_for(NEW_WINDOW_WAIT, |_| {
                probe::window_text(window.hwnd) == source_title
            })
            .is_some();
        same += usize::from(arrived);
        titles.push(probe::window_text(window.hwnd));
    }
    let ok = processes > 0 && same == processes;
    result.measure(
        format!(
            "(Ctrl+N) 새 창 위치 = 이 창 pane 위치 (창 제목 비교, {})",
            pass(ok)
        ),
        format!(
            "{same}/{processes} 일치 (기대 '{source_title}', 새 창: {})",
            titles
                .iter()
                .map(|t| format!("'{t}'"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    failures += usize::from(!ok);

    // 1개 강제 종료 → 나머지 · 이 창 유지.
    if let Some((victim, rest)) = launched.split_first() {
        let killed = probe::terminate_process(victim.pid)
            && probe::wait_process_exit(victim.pid, Duration::from_secs(10));
        let _ = runner.sleep(Duration::from_secs(2));
        let alive = rest
            .iter()
            .filter(|w| {
                !probe::wait_process_exit(w.pid, Duration::ZERO)
                    && probe::window_responds(w.hwnd, Duration::from_secs(2))
            })
            .count();
        let own_ok = probe::window_responds(own, Duration::from_secs(2));
        let ok = killed && alive == rest.len() && own_ok;
        result.measure(
            format!(
                "(Ctrl+N) 1개 강제 종료 뒤 나머지 유지 (NFR-07, {})",
                pass(ok)
            ),
            format!(
                "PID {} 종료 {}, 나머지 {alive}/{} 응답, 이 창 {}",
                victim.pid,
                if killed { "확인" } else { "실패" },
                rest.len(),
                if own_ok { "응답" } else { "응답 없음" }
            ),
        );
        failures += usize::from(!ok);

        // 시험이 연 창 닫기 (닫히지 않으면 강제 종료).
        let mut closed = usize::from(killed);
        for window in rest {
            probe::close_window(window.hwnd);
            let exited = probe::wait_process_exit(window.pid, Duration::from_secs(10))
                || (probe::terminate_process(window.pid)
                    && probe::wait_process_exit(window.pid, Duration::from_secs(5)));
            closed += usize::from(exited);
        }
        result.measure("(Ctrl+N) 시험 창 닫기", format!("{closed}/{processes}"));
    }
    runner.go_home(result);
    drop(dir);
    result.note("(Ctrl+N) 새 창 명령은 Ctrl+N 키가 내는 명령과 같음 (키 → 단축키 표 → NewWindowRequested). 실제 키 입력 · 검색 결과 화면의 Ctrl+N (범위 위치) 은 확인 목록");
    failures
}

// ---------- TV-03 (U2): 새 COM 콜백 패닉 주입 (NFR-08) ----------

/// 주입 1회를 기다리는 한도 (계기 1번당).
const INJECT_WAIT: Duration = Duration::from_secs(5);
/// 패닉 기록 뒤 후속 로그 (같은 원인의 다른 Error 줄) 를 기다리는 시간.
const INJECT_SETTLE: Duration = Duration::from_millis(800);

const VK_RETURN: u16 = 0x0D;
const VK_ESCAPE: u16 = 0x1B;
const VK_HOME: u16 = 0x24;
/// 팝업 메뉴 창 클래스.
const MENU_CLASS: &str = "#32768";

/// 주입 1건 결과.
#[derive(Debug, Default)]
struct Injection {
    /// 주입 지점이 불림 (패닉 줄이 생김).
    fired: bool,
    /// 이 지점 패닉 줄 수 (기대 1).
    site_lines: usize,
    /// 이 구간 이 프로세스 Error 줄 수 (기대 1).
    error_lines: usize,
    /// 계기 · 기능 관찰.
    detail: Vec<String>,
}

fn site_lines(log: &str, marker: &str) -> usize {
    own_log_lines(log).filter(|l| l.contains(marker)).count()
}

/// `site` 에 패닉을 걸고 `trigger` (시도 번호 → 관찰 문구) 를 최대 `attempts` 번 불러 지점이 불리기를 기다린다.
fn inject(
    runner: &Runner<'_>,
    site: PanicSite,
    attempts: usize,
    trigger: impl FnMut(usize) -> String,
) -> Injection {
    let arm = || probe::arm_panic(site);
    let disarm = || {
        let _ = probe::disarm_panic();
    };
    inject_marked(runner, &site.marker(), arm, disarm, attempts, trigger)
}

/// [`inject`] 의 일반형: `arm` 으로 걸고 `marker` 줄을 기다린 뒤 `disarm` 으로 푼다 (U3 지점 = 셸
/// `OpPanicSite` · 화면 `OpsFault`).
fn inject_marked(
    runner: &Runner<'_>,
    marker: &str,
    arm: impl FnOnce(),
    disarm: impl FnOnce(),
    attempts: usize,
    mut trigger: impl FnMut(usize) -> String,
) -> Injection {
    let log = log_text();
    let (errors_before, site_before) = (own_error_lines(&log), site_lines(&log, marker));
    let mut injection = Injection::default();
    arm();
    for attempt in 0..attempts {
        if runner.cancelled() {
            break;
        }
        let note = trigger(attempt);
        if !note.is_empty() {
            injection.detail.push(note);
        }
        let until = Instant::now() + INJECT_WAIT;
        while Instant::now() < until && !runner.cancelled() {
            if site_lines(&log_text(), marker) > site_before {
                injection.fired = true;
                break;
            }
            let _ = runner.sleep(Duration::from_millis(100));
        }
        if injection.fired {
            break;
        }
    }
    // 불리지 않았으면 풀어 둔다 (다음 지점 · 이후 사용에 남지 않게).
    disarm();
    let _ = runner.sleep(INJECT_SETTLE);
    let log = log_text();
    injection.fired |= site_lines(&log, marker) > site_before;
    injection.site_lines = site_lines(&log, marker).saturating_sub(site_before);
    injection.error_lines = own_error_lines(&log).saturating_sub(errors_before);
    injection
}

/// 기본 보기 항목 창에 Home → Enter (첫 항목 선택 → 기본 동작, 사용자가 키로 여는 것과 같은 창 메시지).
pub fn open_first_item(runner: &Runner<'_>) -> Result<(), String> {
    let (_, items) =
        probe::view_windows(runner.snapshot().hwnd).ok_or("기본 보기 항목 창을 찾지 못함")?;
    if !probe::post_key(items, VK_HOME) {
        return Err("Home 키 게시 실패".to_owned());
    }
    let _ = runner.sleep(Duration::from_millis(300));
    if !probe::post_key(items, VK_RETURN) {
        return Err("Enter 키 게시 실패".to_owned());
    }
    Ok(())
}

/// 이 프로세스의 보이는 팝업 메뉴 창.
pub(super) fn own_menus() -> Vec<TopWindow> {
    probe::top_level_windows()
        .into_iter()
        .filter(|w| w.class == MENU_CLASS && w.visible && w.pid == std::process::id())
        .collect()
}

/// 기본 보기에서 키보드식 메뉴 열기 → 보이면 Esc 로 닫기 (안 닫히면 메뉴 끝내기 요청). 관찰 문구.
fn open_and_close_menu(runner: &Runner<'_>) -> String {
    let Some((view, _)) = probe::view_windows(runner.snapshot().hwnd) else {
        return "기본 보기 창을 찾지 못함".to_owned();
    };
    if !probe::post_context_menu(view) {
        return "메뉴 요청 게시 실패".to_owned();
    }
    let shown = runner
        .wait_for(Duration::from_secs(5), |_| !own_menus().is_empty())
        .is_some();
    if !shown {
        return "메뉴가 5초 안에 보이지 않음".to_owned();
    }
    for menu in own_menus() {
        probe::post_key(menu.hwnd, VK_ESCAPE);
    }
    let mut closed = runner
        .wait_for(Duration::from_secs(2), |_| own_menus().is_empty())
        .is_some();
    if !closed {
        probe::cancel_mode(view);
        for menu in own_menus() {
            probe::cancel_mode(menu.hwnd);
        }
        closed = runner
            .wait_for(Duration::from_secs(2), |_| own_menus().is_empty())
            .is_some();
    }
    if closed {
        "메뉴 열림 → 닫힘".to_owned()
    } else {
        "메뉴가 닫히지 않음 (Esc 로 직접 닫기)".to_owned()
    }
}

/// 트리 펼침 계기 후보 (늦게 만듦): Windows 폴더 바로 아래 폴더의 첫 하위 폴더 (읽기만, 처음 펼치는 노드가
/// 되도록 서로 다른 부모). 큰 폴더 (트리가 펼치기를 거절할 수 있음) 는 뺀다. 열거 = 셸 열거 (이 작업 스레드).
struct TreeCandidates {
    parents: Option<std::vec::IntoIter<PathBuf>>,
}

impl TreeCandidates {
    const SKIP: [&'static str; 8] = [
        "system32",
        "syswow64",
        "winsxs",
        "servicing",
        "installer",
        "assembly",
        "logs",
        "temp",
    ];

    fn new() -> Self {
        Self { parents: None }
    }

    /// `dir` 의 하위 폴더 경로 (이름순).
    fn folders(runner: &Runner<'_>, dir: &Path) -> Vec<PathBuf> {
        let Ok(location) = runner.resolve(dir) else {
            return Vec::new();
        };
        let mut folders: Vec<PathBuf> = runner
            .items(&location)
            .unwrap_or_default()
            .iter()
            .filter(|item| item.is_folder)
            .filter_map(file_system_path)
            .filter(|p| p.is_dir())
            .collect();
        folders.sort();
        folders
    }

    fn next(&mut self, runner: &Runner<'_>) -> Option<PathBuf> {
        let parents = self.parents.get_or_insert_with(|| {
            let root = std::env::var_os("SystemRoot").map(PathBuf::from);
            root.map(|root| Self::folders(runner, &root))
                .unwrap_or_default()
                .into_iter()
                .filter(|p| {
                    p.file_name().is_some_and(|n| {
                        !Self::SKIP.contains(&n.to_string_lossy().to_lowercase().as_str())
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
        });
        parents.find_map(|parent| Self::folders(runner, &parent).into_iter().next())
    }
}

/// TV-03 (U2): 새 COM 콜백 · 연동 경계마다 의도적 패닉 1회 → 프로세스 유지 · Error 로그 1줄 · 그 기능만
/// 실패 (NFR-08, nfr-design 패턴 "새 COM 콜백 경계"). 반환 = (실패 수, 확인 목록으로 넘긴 지점 수).
pub fn panic_injection(runner: &Runner<'_>, result: &mut VerificationResult) -> (usize, usize) {
    let mut failures = 0;
    let mut manual = 0;
    let dir = match TempDir::new("nfr08") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(NFR-08) 시험 폴더", format!("만들지 못함: {error}"));
            return (1, 0);
        }
    };
    for (name, text) in [("a.txt", "a"), ("b.txt", "b")] {
        let _ = dir.write(name, text);
    }
    for sub in ["sub", "v1", "v2", "v3"] {
        let _ = std::fs::create_dir(dir.path().join(sub));
    }
    let root = dir.path().to_path_buf();
    if let Err(error) = runner.go_to(&root, Duration::from_secs(20)) {
        result.measure("(NFR-08) 시험 폴더로 이동", error.summary());
        return (1, 0);
    }
    let pane = runner.pane();
    let mut trees = TreeCandidates::new();

    for site in PanicSite::U2 {
        if runner.cancelled() {
            break;
        }
        // 계기마다 시작 위치를 시험 폴더로 (트리 · 이동 계기는 각자 이동).
        if matches!(
            site,
            PanicSite::FolderFilter
                | PanicSite::DefaultCommand
                | PanicSite::BrowserNotify
                | PanicSite::ShellChange
                | PanicSite::PrepareSearch
        ) && !runner
            .snapshot()
            .location
            .as_ref()
            .and_then(|l| winder_shell::pidl::Pidl::from_location(l).ok())
            .and_then(|p| p.file_system_path())
            .is_some_and(|p| p.eq_ignore_ascii_case(&root.display().to_string()))
        {
            let _ = runner.go_to(&root, Duration::from_secs(20));
        }
        let go = |path: &Path| match runner.go_to(path, Duration::from_secs(20)) {
            Ok(elapsed) => format!("{} 이동 {}", path.display(), ms(elapsed)),
            Err(error) => format!("{} 이동 실패: {}", path.display(), error.summary()),
        };
        let injection = match site {
            PanicSite::ViewCreated => inject(runner, site, 1, |_| go(&root.join("v1"))),
            PanicSite::ViewEvents => inject(runner, site, 1, |_| go(&root.join("v2"))),
            PanicSite::QueryService => inject(runner, site, 1, |_| go(&root.join("v3"))),
            // 1차 = 필터 변경 (보기 새로 고침), 2차 = 필터를 건 채 다른 폴더 열거 (다시 열거).
            PanicSite::FolderFilter => inject(runner, site, 2, |attempt| {
                if attempt == 0 {
                    runner.send(Command::FilterChanged(pane, "a".to_owned()));
                    let applied = runner
                        .wait_for(Duration::from_secs(5), |s| s.view_filter == "a")
                        .is_some();
                    format!(
                        "1차 필터 'a' 적용 상태 {}",
                        if applied { "유지" } else { "보지 못함" }
                    )
                } else {
                    format!("2차 {}", go(&root.join("v1")))
                }
            }),
            PanicSite::DefaultCommand => {
                inject(runner, site, 1, |_| match open_first_item(runner) {
                    Ok(()) => "Home → Enter 게시".to_owned(),
                    Err(text) => text,
                })
            }
            PanicSite::BrowserNotify => inject(runner, site, 1, |_| open_and_close_menu(runner)),
            PanicSite::TreeFilter | PanicSite::TreeExpanded | PanicSite::TreeItemAdded => {
                inject(runner, site, 3, |_| match trees.next(runner) {
                    Some(path) => go(&path),
                    None => "트리 펼침 후보 폴더 없음".to_owned(),
                })
            }
            PanicSite::ShellChange => inject(runner, site, 1, |_| {
                let gone = root.join("gone");
                let made = std::fs::create_dir(&gone).is_ok();
                let removed = made && std::fs::remove_dir(&gone).is_ok();
                if removed {
                    probe::notify_folder_removed(&gone.display().to_string());
                    "하위 폴더 만들고 지움 → 폴더 삭제 알림".to_owned()
                } else {
                    "시험 하위 폴더를 만들거나 지우지 못함".to_owned()
                }
            }),
            PanicSite::PrepareSearch => inject(runner, site, 1, |_| {
                runner.send(Command::SearchSubmitted(pane, "a".to_owned()));
                "검색 'a' 제출".to_owned()
            }),
            PanicSite::NavigationComplete => continue,
        };
        // 뒷정리 (기능 상태를 시험 전으로).
        match site {
            PanicSite::FolderFilter => {
                runner.send(Command::FilterChanged(pane, String::new()));
                let _ = runner.wait_for(Duration::from_secs(5), |s| s.view_filter.is_empty());
            }
            PanicSite::PrepareSearch => {
                runner.send(Command::SearchClosed(pane));
                let _ = runner.sleep(Duration::from_millis(500));
            }
            _ => {}
        }
        let responds = probe::window_responds(runner.snapshot().hwnd, Duration::from_secs(2))
            && !runner.cancelled();
        let label = format!("(NFR-08) {}", site.name());
        let detail = injection.detail.join(" · ");
        if !injection.fired {
            manual += 1;
            result.measure(
                format!("{label} (불리지 않음, 확인 목록)"),
                format!(
                    "주입 지점이 불리지 않음 ({detail}), 창 응답 {}",
                    pass(responds)
                ),
            );
            failures += usize::from(!responds);
            continue;
        }
        let ok = injection.site_lines == 1 && injection.error_lines == 1 && responds;
        result.measure(
            format!("{label} ({})", pass(ok)),
            format!(
                "패닉 줄 {} · Error 줄 {} (기대 1 · 1), 창 응답 {}, {detail}",
                injection.site_lines,
                injection.error_lines,
                if responds { "있음" } else { "없음" }
            ),
        );
        failures += usize::from(!ok);
    }

    // 주입 뒤 다음 이동 정상 (그 기능만 실패했는지).
    let next = runner.go_to(&root.join("sub"), Duration::from_secs(20));
    let ok = next.is_ok();
    result.measure(
        format!("(NFR-08) 주입 뒤 프로세스 유지 · 다음 이동 ({})", pass(ok)),
        match next {
            Ok(elapsed) => format!("이동 {}", ms(elapsed)),
            Err(error) => error.summary(),
        },
    );
    failures += usize::from(!ok);

    // 기본 동작 (주입 없음): 첫 항목 Home → Enter 가 기본 보기 안 이동이 되는지 (OnDefaultCommand 주입 뒤에도
    // 그 기능이 다시 동작 · TV-07 (5) 가 쓰는 계기 확인).
    let opened = runner.go_to(&root, Duration::from_secs(20)).is_ok()
        && open_first_item(runner).is_ok()
        && runner
            .wait_for(Duration::from_secs(10), |s| {
                !s.navigating
                    && s.location.as_ref().is_some_and(|l| {
                        winder_shell::pidl::Pidl::from_location(l)
                            .ok()
                            .and_then(|p| p.file_system_path())
                            .is_some_and(|p| {
                                p.eq_ignore_ascii_case(&root.join("sub").display().to_string())
                            })
                    })
            })
            .is_some();
    result.measure(
        format!(
            "(NFR-08) 주입 없이 Home → Enter = 기본 보기 안 이동 (sub 도착, {})",
            pass(opened)
        ),
        if opened {
            "도착"
        } else {
            "도착하지 않음"
        },
    );
    failures += usize::from(!opened);
    // 시험 폴더를 지우기 전에 떠난다 (보던 폴더가 사라지면 상위로 가는 복구가 끼어듦).
    runner.go_home(result);
    drop(dir);
    result.note("(NFR-08) 주입 = 지점마다 debug 전용 1회 패닉 (`winder_shell::probe::arm_panic`), 계기 = 이동 · 필터 · 기본 보기에 키 메시지 게시 (Home → Enter) · 키보드식 메뉴 열고 Esc · 폴더 삭제 알림 (SHChangeNotify) · 검색 제출. 시스템 입력 · 설정 변경 없음");
    result.note("(NFR-08) Error 줄 = 이 프로세스 (pid) 의 ERROR 줄 수 차이 (패닉 기록 1줄만 기대). 불리지 않은 지점은 실패가 아니라 확인 목록 (트리 노드가 이미 펼쳐져 있는 등 계기가 맞지 않음)");
    (failures, manual)
}

// ---------- TV-03 (U3): 새 콜백 · 경계 패닉 주입 (NFR-08, 계획 Step O20) ----------

/// 주입 1건 보고 (U2 [`panic_injection`] 과 같은 판정: 패닉 줄 1 · Error 줄 1 · 창 응답, U3 는 주입 뒤 같은
/// 기능이 다시 동작하는지 `after` 까지). 반환 = (실패 수, 확인 목록 수).
fn report_u3(
    runner: &Runner<'_>,
    result: &mut VerificationResult,
    name: &str,
    injection: &Injection,
    after: (bool, String),
) -> (usize, usize) {
    let responds = probe::window_responds(runner.snapshot().hwnd, Duration::from_secs(2))
        && !runner.cancelled();
    let label = format!("(NFR-08, U3) {name}");
    let detail = injection.detail.join(" · ");
    if !injection.fired {
        result.measure(
            format!("{label} (불리지 않음, 확인 목록)"),
            format!(
                "주입 지점이 불리지 않음 ({detail}), 창 응답 {}",
                pass(responds)
            ),
        );
        return (usize::from(!responds), 1);
    }
    let (works, after_text) = after;
    let ok = injection.site_lines == 1 && injection.error_lines == 1 && responds && works;
    result.measure(
        format!("{label} ({})", pass(ok)),
        format!(
            "패닉 줄 {} · Error 줄 {} (기대 1 · 1), 창 응답 {}, 주입 뒤 같은 기능 {after_text}, {detail}",
            injection.site_lines,
            injection.error_lines,
            if responds { "있음" } else { "없음" }
        ),
    );
    (usize::from(!ok), 0)
}

/// 드롭 대상 확인 1회 (UI 스레드에 맡김) → (들어옴 성공, 관찰 문구).
fn drag_once(runner: &Runner<'_>, items: &[winder_core::task::ItemId]) -> (bool, String) {
    let hwnd = runner.snapshot().hwnd;
    match ops_measure::debug_drag(hwnd, items.to_vec(), Duration::from_secs(5)) {
        None => (false, "UI 스레드가 5초 안에 답하지 않음".to_owned()),
        Some(check) => match check.entered {
            Ok(effect) => (
                true,
                format!(
                    "breadcrumb 구간 {}개, 마지막 구간 들어옴 효과 {effect}, 셸 드롭 처리 조회 {}회",
                    check.segments, check.lookups
                ),
            ),
            Err(text) => (
                false,
                format!("구간 {}개, 들어옴 실패 ({text})", check.segments),
            ),
        },
    }
}

/// 키보드식 메뉴 열기 (`owner` 창에 WM_CONTEXTMENU 게시) → 보이면 닫기. 반환 = (메뉴가 보였음, 관찰 문구).
fn menu_once(runner: &Runner<'_>, owner: isize) -> (bool, String) {
    if !probe::post_context_menu(owner) {
        return (false, "메뉴 요청 게시 실패".to_owned());
    }
    let shown = runner
        .wait_for(Duration::from_secs(3), |_| !own_menus().is_empty())
        .is_some();
    if !shown {
        return (false, "메뉴가 3초 안에 보이지 않음".to_owned());
    }
    for menu in own_menus() {
        probe::post_key(menu.hwnd, VK_ESCAPE);
    }
    let mut closed = runner
        .wait_for(Duration::from_secs(2), |_| own_menus().is_empty())
        .is_some();
    if !closed {
        probe::cancel_mode(owner);
        for menu in own_menus() {
            probe::cancel_mode(menu.hwnd);
        }
        closed = runner
            .wait_for(Duration::from_secs(2), |_| own_menus().is_empty())
            .is_some();
    }
    let text = if closed {
        "메뉴 열림 → 닫힘"
    } else {
        "메뉴가 닫히지 않음 (Esc 로 직접 닫기)"
    };
    (true, text.to_owned())
}

/// TV-03 (U3): 시스템을 바꾸지 않는 U3 경계마다 의도적 패닉 1회 → 프로세스 유지 · Error 로그 1줄 · 그 기능만
/// 실패 (주입 뒤 같은 기능이 다시 동작, NFR-08, AC-08-4). 지점 = 클립보드 변경 알림 (`OpsFault::ClipboardNotify`,
/// 계기 = 주 창에 `WM_CLIPBOARDUPDATE` 게시, 시스템 클립보드는 바꾸지 않음) · breadcrumb 드롭 대상
/// (`OpPanicSite::DropTarget`, 계기 = UI 스레드에서 드롭 대상에 들어옴 → 떠남, 놓기 없음) · Winder 화면 메뉴
/// (`OpsFault::SurfaceMenu`, 계기 = U4 칼럼뷰 창에 키보드식 메뉴 열고 Esc, 계획 C19 = U1 시험 패널 대체). 진행 알림 (`ProgressSink`) 은 실제
/// 복사가 필요해 TV-06 (요청 실행) 에서. 반환 = (실패 수, 확인 목록으로 넘긴 지점 수).
pub fn u3_panic_injection(runner: &Runner<'_>, result: &mut VerificationResult) -> (usize, usize) {
    let (mut failures, mut manual) = (0, 0);
    let mut add = |(f, m): (usize, usize)| {
        failures += f;
        manual += m;
    };
    let dir = match TempDir::new("nfr08-u3") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(NFR-08, U3) 시험 폴더", format!("만들지 못함: {error}"));
            return (1, 0);
        }
    };
    let names = ["a.txt", "b.txt"];
    for name in names {
        let _ = dir.write(name, name);
    }
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(20)) {
        result.measure("(NFR-08, U3) 시험 폴더로 이동", error.summary());
        return (1, 0);
    }
    let hwnd = runner.snapshot().hwnd;

    // 1. 클립보드 변경 알림 (C0 경계 `catch_panic`).
    let site = OpsFault::ClipboardNotify;
    let injection = inject_marked(
        runner,
        &site.marker(),
        || ops_measure::arm_fault(site),
        || {
            let _ = ops_measure::disarm_fault();
        },
        1,
        |_| {
            if ops_measure::post_clipboard_update(hwnd) {
                "WM_CLIPBOARDUPDATE 게시".to_owned()
            } else {
                "WM_CLIPBOARDUPDATE 게시 실패".to_owned()
            }
        },
    );
    let errors = own_error_lines(&log_text());
    let posted = ops_measure::post_clipboard_update(hwnd);
    let _ = runner.sleep(INJECT_SETTLE);
    let quiet = posted && own_error_lines(&log_text()) == errors;
    add(report_u3(
        runner,
        result,
        site.name(),
        &injection,
        (
            quiet,
            format!(
                "(다시 게시 → 새 Error 줄 {})",
                if quiet { "없음" } else { "있음" }
            ),
        ),
    ));

    // 2. breadcrumb 드롭 대상 (C2 등록, 셸 `guard_callback`).
    match file_ids(runner, dir.path(), &names) {
        Ok(items) => {
            let site = OpPanicSite::DropTarget;
            let injection = inject_marked(
                runner,
                &site.marker(),
                || probe::arm_op_panic(site),
                || {
                    let _ = probe::disarm_panic();
                },
                1,
                |_| drag_once(runner, &items).1,
            );
            add(report_u3(
                runner,
                result,
                site.name(),
                &injection,
                drag_once(runner, &items),
            ));
        }
        Err(text) => {
            result.measure("(NFR-08, U3) IDropTarget::DragEnter", text);
            add((1, 0));
        }
    }

    // 3. Winder 화면 메뉴 (U3 C2 메뉴 경계를 U4 칼럼뷰에서, 계획 C19).
    let shown =
        super::column::enter_column(runner, names.len(), Duration::from_secs(10)).and_then(|_| {
            runner.wait_for(Duration::from_secs(5), |s| {
                super::column::menu_target(s) != 0
            })
        });
    match shown {
        Some(snapshot) => {
            let column = super::column::menu_target(&snapshot);
            let site = OpsFault::SurfaceMenu;
            let injection = inject_marked(
                runner,
                &site.marker(),
                || ops_measure::arm_fault(site),
                || {
                    let _ = ops_measure::disarm_fault();
                },
                1,
                |_| menu_once(runner, column).1,
            );
            add(report_u3(
                runner,
                result,
                site.name(),
                &injection,
                menu_once(runner, column),
            ));
        }
        None => {
            result.measure(
                "(NFR-08, U3) SurfaceMenu",
                "칼럼뷰 (열 0 · 창) 가 15초 안에 보이지 않음",
            );
            add((1, 0));
        }
    }
    runner.show_explorer();
    runner.go_home(result);
    drop(dir);
    result.note("(NFR-08, U3) 주입 = debug 전용 1회 패닉 (셸 지점 `winder_shell::probe::arm_op_panic`, 화면 지점 `winder_ui::ops_measure::arm_fault`). 계기 = 주 창에 클립보드 변경 알림 게시 (시스템 클립보드 안 바꿈) · UI 스레드에서 breadcrumb 드롭 대상 들어옴 → 떠남 (놓기 없음) · 칼럼뷰 창 키보드식 메뉴 열고 Esc. 불리지 않은 지점 = 트랙 C1 · C2 병합 전 (드롭 대상 · 메뉴 경계 없음) 또는 계기 불일치 → 확인 목록");
    (failures, manual)
}

// ---------- TV-06 (U3): Winder 복사 + 진행 알림 패닉 주입 (NFR-08 · NFR-11, 계획 Step O20) ----------

/// TV-06 (4): Winder 복사 1건 (명령 모음과 같은 `FileOpRequested(Copy)`, 셸 실행 취소 기록에 남음) 의 진행 알림
/// 콜백 (`OpPanicSite::ProgressSink`) 에 의도적 패닉 1회 → 조작은 끝까지 진행 (대상에 같은 내용), Error 줄 1,
/// 창 응답 (NFR-08 · NFR-11 Winder 보장 (1)). 반환 = 실패 수.
fn progress_sink_copy(
    runner: &Runner<'_>,
    dir: &TempDir,
    result: &mut VerificationResult,
) -> usize {
    let name = "copy-src.txt";
    let target_dir = dir.path().join("copy-dst");
    let made = dir.write(name, "copy").is_ok() && std::fs::create_dir_all(&target_dir).is_ok();
    let prepared = made
        .then(|| {
            let items = file_ids(runner, dir.path(), &[name]).ok()?;
            let target = runner.resolve(&target_dir).ok()?;
            Some((items, target))
        })
        .flatten();
    let Some((items, target)) = prepared else {
        result.measure(
            "(4) 진행 알림 패닉 주입 복사",
            "시험 파일 · 대상 폴더 준비 실패",
        );
        return 1;
    };
    let copied = target_dir.join(name);
    let pane = runner.pane();
    let started = Instant::now();
    let site = OpPanicSite::ProgressSink;
    let injection = inject_marked(
        runner,
        &site.marker(),
        || probe::arm_op_panic(site),
        || {
            let _ = probe::disarm_panic();
        },
        1,
        |_| {
            runner.send(Command::FileOpRequested(FileOpRequest {
                kind: FileOpKind::Copy,
                items: items.clone(),
                target: Some(target.clone()),
                origin: OpOrigin {
                    pane,
                    surface: Surface::CommandBar,
                },
            }));
            let appeared = runner
                .wait_for(Duration::from_secs(30), |_| copied.exists())
                .is_some();
            let settled = runner
                .wait_for(Duration::from_secs(30), |s| {
                    s.ops_running == 0 && s.op_threads == 0
                })
                .is_some();
            format!(
                "복사 제출 → 대상 파일 {} · 조작 끝 {} ({})",
                if appeared { "생김" } else { "없음" },
                if settled {
                    "조작 0 · 스레드 0"
                } else {
                    "끝나지 않음"
                },
                ms(started.elapsed())
            )
        },
    );
    let content = std::fs::read_to_string(&copied).unwrap_or_default();
    let completed = content == "copy";
    let responds = probe::window_responds(runner.snapshot().hwnd, Duration::from_secs(2));
    let ok = injection.fired
        && injection.site_lines == 1
        && injection.error_lines == 1
        && completed
        && responds;
    result.measure(
        format!(
            "(4) 진행 알림 패닉 주입 → 조작 완료 (NFR-08 · 11, {})",
            pass(ok)
        ),
        format!(
            "주입 지점 {}, 패닉 줄 {} · Error 줄 {} (기대 1 · 1), 대상 내용 {}, 창 응답 {}, {}",
            if injection.fired {
                "불림"
            } else {
                "불리지 않음"
            },
            injection.site_lines,
            injection.error_lines,
            if completed {
                "같음"
            } else {
                "다름 · 없음"
            },
            if responds { "있음" } else { "없음" },
            injection.detail.join(" · ")
        ),
    );
    usize::from(!ok)
}

// ---------- TV-07 (U3): 응답 없는 주소로 복사 (NFR-06 · 07, 계획 Step O20) ----------

/// TV-07 (7): 응답 없는 문서용 주소 (`dead`, TEST-NET) 로 Winder 복사 1건 → 그 조작 스레드만 대기하는 동안 같은
/// 창 이동 · 다른 Winder 복사 · UI 응답 (NFR-06), 새 창 3개 (Ctrl+N, NFR-07: 막힌 조작이 있는 프로세스와 별개)
/// → 막힌 조작이 끝나기를 기다림 (한도 150 s, Windows 오류 대화상자가 뜨면 사용자가 닫음). 반환 = 실패 수.
pub fn stuck_copy(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    dead: &str,
    result: &mut VerificationResult,
) -> usize {
    let mut failures = 0;
    let dir = match TempDir::new("tv07-ops") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure("(7) 시험 폴더", format!("만들지 못함: {error}"));
            return 1;
        }
    };
    let name = "src.txt";
    let local = dir.path().join("local-dst");
    let made = dir.write(name, "src").is_ok() && std::fs::create_dir_all(&local).is_ok();
    let prepared = made
        .then(|| {
            let items = file_ids(runner, dir.path(), &[name]).ok()?;
            let local_target = runner.resolve(&local).ok()?;
            let dead_target = Location::Item {
                id: probe::simple_item_id(dead).ok()?,
                name: dead.to_owned(),
            };
            Some((items, local_target, dead_target))
        })
        .flatten();
    let Some((items, local_target, dead_target)) = prepared else {
        result.measure("(7) 응답 없는 주소로 복사", "시험 파일 · 대상 준비 실패");
        return 1;
    };
    let pane = runner.pane();
    let copy = |target: &Location| {
        Command::FileOpRequested(FileOpRequest {
            kind: FileOpKind::Copy,
            items: items.clone(),
            target: Some(target.clone()),
            origin: OpOrigin {
                pane,
                surface: Surface::CommandBar,
            },
        })
    };

    // 막힌 조작 시작: 조작 스레드 1개가 대기.
    let started = Instant::now();
    runner.send(copy(&dead_target));
    let stuck = runner
        .wait_for(Duration::from_secs(10), |s| {
            s.ops_running >= 1 && s.op_threads >= 1
        })
        .is_some();
    result.measure(
        format!(
            "(7) {dead} 로 Winder 복사 → 조작 스레드 대기 ({})",
            pass(stuck)
        ),
        format!(
            "조작 {} · 조작 스레드 {}",
            runner.snapshot().ops_running,
            runner.snapshot().op_threads
        ),
    );
    failures += usize::from(!stuck);

    // 그동안 같은 창 이동 · 다른 Winder 복사 · UI 응답.
    let mark = runner.span_start(probe);
    let moved = runner.go_to(dir.path(), Duration::from_secs(20));
    let other_started = Instant::now();
    runner.send(copy(&local_target));
    let other_done = runner
        .wait_for(Duration::from_secs(10), |_| local.join(name).exists())
        .map(|_| other_started.elapsed());
    let still_stuck = runner.snapshot().ops_running >= 1;
    let span = runner.span_end(mark, probe);
    let ok = moved.is_ok() && other_done.is_some() && still_stuck && span.ok();
    result.measure(
        format!(
            "(7) 막힌 조작 중 이동 · 다른 복사 · UI 응답 (NFR-06, {})",
            pass(ok)
        ),
        format!(
            "이동 {}, 다른 복사 {}, 막힌 조작 {}, {}",
            match &moved {
                Ok(elapsed) => ms(*elapsed),
                Err(error) => format!("실패 ({})", error.summary()),
            },
            other_done.map_or_else(|| "10초 안에 끝나지 않음".to_owned(), ms),
            if still_stuck {
                "진행 중"
            } else {
                "이미 끝남"
            },
            span.describe()
        ),
    );
    failures += usize::from(!ok);

    // 막힌 조작이 있는 동안 새 창 (Ctrl+N = 새 프로세스, NFR-07).
    failures += new_windows(runner, result);

    // 막힌 조작 끝 (실패로 끝나도 됨, 프로세스 유지).
    let ended = runner.wait_for(Duration::from_secs(150), |s| s.ops_running == 0);
    result.measure(
        "(7) 막힌 조작 끝 (Windows 오류 대화상자가 뜨면 직접 닫음)",
        match ended {
            Some(_) => format!("{} 뒤 조작 0", ms(started.elapsed())),
            None => "150 s 안에 끝나지 않음 (확인 목록: 대화상자 · 상태 표시줄 작업 수)".to_owned(),
        },
    );
    runner.go_home(result);
    drop(dir);
    failures
}

fn describe_run(state: &winder_core::hotkey::RunValueState) -> String {
    match state {
        winder_core::hotkey::RunValueState::Absent => "Run 값 없음".to_owned(),
        winder_core::hotkey::RunValueState::Present(value) => format!(
            "Run 값 있음 (형식 {}, {} 바이트)",
            value.value_type.0,
            value.data.len()
        ),
    }
}

/// 켜진 상태에서: 상주 프로세스 자원 (NFR-18) → 합성 입력 3회 → 새 창 · 입력 → 첫 프레임 → 시험 창 닫기.
fn presses(runner: &Runner<'_>, combo: HotkeyCombo, result: &mut VerificationResult) -> usize {
    let mut failures = 0;
    let agent_pid = ProcessAgent::for_current_exe()
        .ok()
        .and_then(|agent| agent.running_pid());
    match agent_pid {
        Some(pid) => {
            let visible = probe::top_level_windows()
                .iter()
                .filter(|w| w.pid == pid && w.visible)
                .count();
            result.measure(
                format!(
                    "상주 프로세스 보이는 창 (NFR-18 0개, {})",
                    pass(visible == 0)
                ),
                visible.to_string(),
            );
            failures += usize::from(visible != 0);
            let _ = runner.sleep(Duration::from_secs(2));
            match metrics::process_memory_usage(pid) {
                Ok(memory) => {
                    let mb = memory.private_working_set_mb();
                    let ok = mb <= AGENT_LIMIT_MB;
                    result.measure(
                        format!("상주 프로세스 개인 작업 집합 (NFR-18 ≤ 10MB, {})", pass(ok)),
                        format!("{mb:.1} MB"),
                    );
                    failures += usize::from(!ok);
                }
                Err(error) => result.measure("상주 프로세스 메모리", error.summary()),
            }
        }
        None => {
            result.measure("상주 프로세스", "찾지 못함");
            failures += 1;
        }
    }

    let mut known: HashSet<u32> = main_windows().iter().map(|w| w.pid).collect();
    let mut launched: Vec<(TopWindow, u64)> = Vec::new();
    for press in 1..=PRESSES {
        if runner.cancelled() {
            break;
        }
        let sent_at = system::now_ms();
        if let Err(error) = probe::send_chord(combo) {
            result.measure(format!("합성 입력 {press}"), error.summary());
            failures += 1;
            continue;
        }
        let appeared = runner.wait_for(Duration::from_secs(15), |_| {
            main_windows().iter().any(|w| !known.contains(&w.pid))
        });
        match appeared.and_then(|_| main_windows().into_iter().find(|w| !known.contains(&w.pid))) {
            Some(window) => {
                known.insert(window.pid);
                launched.push((window, sent_at));
            }
            None => {
                result.measure(format!("합성 입력 {press}"), "15초 안에 새 Winder 창 없음");
                failures += 1;
            }
        }
        let _ = runner.sleep(Duration::from_millis(1500));
    }
    let processes = launched.len();
    result.measure(
        format!(
            "새 프로세스 · 새 창 (입력 {PRESSES}회 → {PRESSES}개, 기존 창 활성화 없음, NFR-07, {})",
            pass(processes == PRESSES)
        ),
        format!(
            "{processes}개 (PID {})",
            launched
                .iter()
                .map(|(w, _)| w.pid.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    failures += usize::from(processes != PRESSES);

    // 입력 → 첫 프레임 = 새 프로세스 시작 요약 줄 기록 시각 (첫 프레임 직후) - 입력 보낸 시각.
    let _ = runner.sleep(Duration::from_millis(500));
    let log = log_text();
    let times: Vec<f64> = launched
        .iter()
        .filter_map(|(w, sent)| {
            first_frame_logged_at(&log, w.pid).map(|at| at.saturating_sub(*sent) as f64)
        })
        .collect();
    let values = times
        .iter()
        .map(|t| format!("{t:.0}"))
        .collect::<Vec<_>>()
        .join(", ");
    match median(&times) {
        Some(value) => {
            let ok = value <= FIRST_FRAME_LIMIT_MS;
            result.measure(
                format!(
                    "입력 → 첫 프레임 중앙값 (NFR-01 ≤ 300ms, 빌드 {}, {})",
                    measure::profile(),
                    pass(ok)
                ),
                format!("{value:.0} ms ({values} ms)"),
            );
            failures += usize::from(!ok);
        }
        None => {
            result.measure("입력 → 첫 프레임", "로그에서 시작 요약 줄을 찾지 못함");
            failures += 1;
        }
    }

    // 시험이 연 창 닫기.
    for (window, _) in &launched {
        probe::close_window(window.hwnd);
    }
    let closed = launched
        .iter()
        .filter(|(w, _)| probe::wait_process_exit(w.pid, Duration::from_secs(10)))
        .count();
    result.measure("시험 창 닫기", format!("{closed}/{processes}"));
    result.note("입력 → 첫 프레임 = 입력 시각부터 새 프로세스의 시작 요약 줄 (첫 프레임 직후 기록) 시각까지, 밀리초 단위 로그 시각 기준");
    failures
}

// ---------- TV-04 ----------

/// 콜드 스타트 반복 횟수.
const RUNS: usize = 10;
/// 1 pane 개인 작업 집합 (NFR-04).
const MEMORY_LIMIT_MB: f64 = 100.0;
/// 유휴 시간 (NFR-04 측정 조건).
const IDLE: Duration = Duration::from_secs(60);

/// 측정 CSV 의 이름 열 값 목록.
fn column(rows: &[Vec<String>], name: &str) -> Vec<f64> {
    let Some(index) = CSV_HEADER.split(',').position(|h| h == name) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| row.get(index)?.parse::<f64>().ok())
        .collect()
}

fn stats(values: &[f64], unit: &str) -> String {
    let Some(mid) = median(values) else {
        return "값 없음".to_owned();
    };
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    format!(
        "중앙값 {mid:.1} {unit} (최소 {min:.1}, 최대 {max:.1}, n={})",
        values.len()
    )
}

/// 이 exe 를 `--measure-startup` 으로 `RUNS` 번 (한 번에 하나씩, 끝날 때까지) 실행.
fn measure_runs(runner: &Runner<'_>, csv: &Path, result: &mut VerificationResult) -> usize {
    let exe = match system::exe_path() {
        Ok(exe) => exe,
        Err(error) => {
            result.note(format!("exe 경로를 읽지 못함: {}", error.summary()));
            return 0;
        }
    };
    let mut finished = 0;
    for _ in 0..RUNS {
        if runner.cancelled() {
            break;
        }
        let child = Process::new(&exe)
            .arg("--measure-startup")
            .arg("--measure-out")
            .arg(csv)
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                result.note(format!("측정 프로세스를 시작하지 못함: {error}"));
                break;
            }
        };
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    finished += usize::from(status.success());
                    break;
                }
                Ok(None) if Instant::now() < deadline && !runner.cancelled() => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    result.note("측정 프로세스가 끝나지 않아 종료함");
                    break;
                }
            }
        }
        // 각 회 사이 프로세스 완전 종료 + 잠깐 쉼.
        let _ = runner.sleep(Duration::from_millis(500));
    }
    finished
}

/// TV-04: 콜드 스타트 10회 첫 프레임 · `ready` · 참고 지표 2개 + 1분 유휴 메모리 (NFR-01 · 04, AC-33-1 · AC-33-3).
pub fn tv04(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv04);
    let mut failures = 0;
    let release = measure::profile() == "release";
    let csv: PathBuf =
        std::env::temp_dir().join(format!("winder-verify-{}-startup.csv", std::process::id()));
    let _ = std::fs::remove_file(&csv);
    let finished = measure_runs(runner, &csv, &mut result);
    let rows: Vec<Vec<String>> = std::fs::read_to_string(&csv)
        .unwrap_or_default()
        .lines()
        .skip(1)
        .map(|line| line.split(',').map(str::to_owned).collect())
        .collect();
    let _ = std::fs::remove_file(&csv);
    result.measure(
        format!("콜드 스타트 (새 프로세스, 빌드 {})", measure::profile()),
        format!("{finished}/{RUNS} 회 정상 종료, 측정 {}줄", rows.len()),
    );
    let first = column(&rows, "first_frame_ms");
    let first_ok = median(&first).is_some_and(|m| m <= 300.0);
    result.measure(
        format!(
            "첫 프레임 (프로세스 생성 → 첫 WM_PAINT + DwmFlush, NFR-01 ≤ 300ms, {})",
            if release {
                pass(first_ok)
            } else {
                "debug 값: 판정은 release"
            }
        ),
        stats(&first, "ms"),
    );
    if release && !first_ok {
        failures += 1;
    }
    for (name, label) in [
        (
            "process_to_main_ms",
            "그중 main 진입 전 (로더 · 정적 초기화)",
        ),
        ("ready_ms", "첫 폴더 표시 완료 (ready)"),
        ("full_frame_ms", "참고: 창 전체 첫 그리기"),
        ("items_shown_ms", "항목 처음 보임"),
        ("content_frame_ms", "참고: 항목 그리기 끝"),
        ("browser_ms", "단계: 기본 보기 만들기"),
        ("tree_ms", "단계: 폴더 트리 만들기"),
        ("frame_ms", "단계: 첫 프레임 (트리 뒤 → DwmFlush)"),
        ("pws_mb", "시작 직후 개인 작업 집합 (MB)"),
    ] {
        let unit = if name.ends_with("_mb") { "MB" } else { "ms" };
        result.measure(label, stats(&column(&rows, name), unit));
    }

    // 이 창: 1분 유휴 뒤 개인 작업 집합 (NFR-04).
    let location = runner
        .snapshot()
        .location
        .map(|l| l.display_name().to_owned())
        .unwrap_or_default();
    if runner.sleep(IDLE) {
        match metrics::memory_usage() {
            Ok(memory) => {
                let mb = memory.private_working_set_mb();
                let ok = mb <= MEMORY_LIMIT_MB;
                result.measure(
                    format!(
                        "이 창 1분 유휴 개인 작업 집합 (위치 {location}, NFR-04 ≤ 100MB, {})",
                        pass(ok)
                    ),
                    format!(
                        "{mb:.1} MB (PrivateUsage {:.1} MB)",
                        memory.private_usage as f64 / (1024.0 * 1024.0)
                    ),
                );
                failures += usize::from(!ok);
            }
            Err(error) => result.measure("이 창 메모리", error.summary()),
        }
    }
    result.note("콜드 스타트 = 매회 새 프로세스 (OS 파일 캐시는 따뜻한 상태). 재부팅 직후 1회는 Build and Test");
    result.note("1분 유휴 측정 동안 이 창을 조작하지 말 것. 기본 보기 4개 동시 메모리는 U1 에 다중 pane 화면이 없어 U5 에서 (S4 실측 8.0 MB)");
    result.note("release 10회 반복 = tools/measure-startup.ps1 (같은 --measure-startup 측정)");
    result.outcome = verdict(failures, !release);
    result
}

// ---------- TV-06 ----------

/// TV-06: 휴지통 삭제 (셸 실행 취소 기록 합류) · 앱 복원 · 같은 경로 다시 삭제 (BR-F-50 ~ 53, NFR-11,
/// AC-05-1 · AC-07-1).
pub fn tv06(runner: &Runner<'_>) -> VerificationResult {
    if runner.auto {
        return on_demand_only(TvId::Tv06, "실제 휴지통 · 셸 실행 취소 기록 변경");
    }
    let mut result = VerificationResult::new(TvId::Tv06);
    let mut failures = 0;
    let dir = match TempDir::new("tv06") {
        Ok(dir) => dir,
        Err(error) => {
            result.note(format!("임시 폴더를 만들지 못함: {error}"));
            result.outcome = verdict(1, true);
            return result;
        }
    };
    let files = [("one.txt", "1"), ("two.txt", "22"), ("three.txt", "333")];
    for (name, text) in files {
        if let Err(error) = dir.write(name, text) {
            result.note(format!("시험 파일 {name}: {error}"));
            failures += 1;
        }
    }
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(20)) {
        result.note(format!("시험 폴더로 이동하지 못함: {}", error.summary()));
    }

    // (1) 3개 휴지통 삭제 → 앱 복원.
    let ids = match file_ids(runner, dir.path(), &files.map(|(name, _)| name)) {
        Ok(ids) => ids,
        Err(text) => {
            result.note(text);
            result.outcome = verdict(1, true);
            return result;
        }
    };
    let started = Instant::now();
    runner.send(Command::RecycleRequested(ids));
    let deleted = runner.wait_for(Duration::from_secs(30), |s| {
        s.recycle_last.is_some() && !s.recycle_busy
    });
    let gone = files
        .iter()
        .filter(|(name, _)| !dir.path().join(name).exists())
        .count();
    let recorded = deleted
        .as_ref()
        .and_then(|s| s.recycle_last.as_ref())
        .map_or(0, |r| {
            r.items.iter().filter(|i| i.bin_item.is_some()).count()
        });
    let ok = gone == 3 && recorded == 3;
    result.measure(
        format!("(1) 휴지통 삭제 3개 ({})", pass(ok)),
        format!(
            "{} · 원래 위치에서 사라짐 {gone}/3 · $R 경로 기록 {recorded}/3",
            ms(started.elapsed())
        ),
    );
    failures += usize::from(!ok);
    let in_bin = bin_entries_under(runner, dir.path());
    result.measure(
        "(1) 휴지통 목록 항목 (원래 위치 = 시험 폴더)",
        in_bin.clone(),
    );

    let started = Instant::now();
    runner.send(Command::UndoRecycle);
    let restored = runner.wait_for(Duration::from_secs(30), |s| {
        s.recycle_last.is_none() && !s.recycle_busy
    });
    let back = files
        .iter()
        .filter(|(name, text)| {
            std::fs::read_to_string(dir.path().join(name)).is_ok_and(|t| t == *text)
        })
        .count();
    let left = bin_entries_under(runner, dir.path());
    let ok = restored.is_some() && back == 3 && left == "0개";
    result.measure(
        format!(
            "(1) 앱 복원 (휴지통 목록 항목 + undelete, $I 잔류 없음, {})",
            pass(ok)
        ),
        format!(
            "{} · 원위치 · 내용 일치 {back}/3 · 남은 휴지통 항목 {left}",
            ms(started.elapsed())
        ),
    );
    failures += usize::from(!ok);

    // (3) 같은 경로를 두 번 지운 경우: 첫 기록은 첫 내용 (v1), 마지막 기록은 둘째 내용 (v2) 을 되돌린다.
    failures += same_path_twice(runner, &dir, &mut result);

    // (4) (U3) Winder 복사 + 진행 알림 패닉 주입 → 조작 완료 (NFR-08 · 11).
    failures += progress_sink_copy(runner, &dir, &mut result);

    runner.go_home(&mut result);
    drop(dir);
    result.note("확인 목록 (AC-07-1, 실제 키 입력): 명령 모음으로 복사 · 이동 · 이름 바꾸기 · 새 폴더 · 휴지통 삭제를 한 뒤 기본 보기 · 탐색기에서 Ctrl+Z → 되돌려짐 ((4) 의 복사도 셸 실행 취소 기록에 남음)");
    result.note("확인 목록 (직접 조작, 실제 키 입력): 앱으로 휴지통 삭제한 뒤 기본 보기에서 Ctrl+Z → 원위치 (셸 실행 취소 기록 합류, FR-03)");
    result.note(
        "확인 목록: 기본 보기 안 이름 바꾸기 · 삭제 뒤 Ctrl+Z, 탐색기에서 Ctrl+Z (실제 키 입력)",
    );
    result.outcome = verdict(failures, true);
    result
}

/// 시험 폴더의 `names` 항목 ID (열거 순서가 아닌 `names` 순서).
pub(super) fn file_ids(
    runner: &Runner<'_>,
    dir: &Path,
    names: &[&str],
) -> Result<Vec<winder_core::task::ItemId>, String> {
    let location = runner
        .resolve(dir)
        .map_err(|e| format!("시험 폴더 해석 실패: {}", e.summary()))?;
    let items = runner
        .items(&location)
        .map_err(|e| format!("시험 폴더 열거 실패: {}", e.summary()))?;
    names
        .iter()
        .map(|name| {
            items
                .iter()
                .find(|item| {
                    file_system_path(item)
                        .is_some_and(|p| p.file_name().is_some_and(|n| n == *name))
                })
                .map(|item| item.id.clone())
                .ok_or_else(|| format!("열거 결과에 {name} 없음"))
        })
        .collect()
}

/// 휴지통 목록에서 원래 위치가 `dir` 아래인 항목 수 ("n개" 또는 오류 문구).
fn bin_entries_under(runner: &Runner<'_>, dir: &Path) -> String {
    let prefix = format!("{}\\", dir.display()).to_lowercase();
    match runner.with_context(recycle::recycle_bin_entries) {
        Ok(entries) => format!(
            "{}개",
            entries
                .iter()
                .filter(|e| e.original_path.to_lowercase().starts_with(&prefix))
                .count()
        ),
        Err(error) => format!("목록 읽기 실패: {}", error.summary()),
    }
}

fn same_path_twice(runner: &Runner<'_>, dir: &TempDir, result: &mut VerificationResult) -> usize {
    let name = "same.txt";
    let mut records = Vec::new();
    for version in ["v1", "v2"] {
        if let Err(error) = dir.write(name, version) {
            result.note(format!("(3) {name} {version}: {error}"));
            return 1;
        }
        let ids = match file_ids(runner, dir.path(), &[name]) {
            Ok(ids) => ids,
            Err(text) => {
                result.note(format!("(3) {text}"));
                return 1;
            }
        };
        let previous = runner.snapshot().recycle_last;
        runner.send(Command::RecycleRequested(ids));
        let done = runner.wait_for(Duration::from_secs(30), |s| {
            !s.recycle_busy && s.recycle_last.is_some() && s.recycle_last != previous
        });
        match done.and_then(|s| s.recycle_last) {
            Some(record) => records.push(record),
            None => {
                result.note(format!("(3) {version} 삭제 기록을 받지 못함"));
                return 1;
            }
        }
    }
    let mut failures = 0;
    // 첫 기록 (v1) 을 직접 복원 (shell `restore`, 같은 경로의 나중 항목을 고르지 않아야 함, 리뷰 H6).
    let first = runner.with_context(|ctx| recycle::restore(None, &records[0], ctx));
    let v1 = std::fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    let ok = first.is_ok() && v1 == "v1";
    result.measure(
        format!(
            "(3) 같은 경로 재삭제: 첫 기록 복원 = 첫 내용 ({})",
            pass(ok)
        ),
        format!("내용 '{v1}'"),
    );
    failures += usize::from(!ok);
    // 둘째 기록은 앱 되돌리기 (충돌하지 않게 v1 은 이름을 바꿔 둠).
    let _ = std::fs::rename(dir.path().join(name), dir.path().join("same-v1.txt"));
    runner.send(Command::UndoRecycle);
    let restored = runner.wait_for(Duration::from_secs(30), |s| {
        s.recycle_last.is_none() && !s.recycle_busy
    });
    let v2 = std::fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    let ok = restored.is_some() && v2 == "v2";
    result.measure(
        format!(
            "(3) 같은 경로 재삭제: 마지막 기록 되돌리기 = 둘째 내용 ({})",
            pass(ok)
        ),
        format!(
            "내용 '{v2}' · 남은 휴지통 항목 {}",
            bin_entries_under(runner, dir.path())
        ),
    );
    failures + usize::from(!ok)
}
