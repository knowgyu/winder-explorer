//! U4 칼럼뷰 검증 (계획 Step C19, AC-15-4 · AC-16-2, NFR-02 · 03 · 06 · 08): 실제 칼럼뷰 (U1 시험 패널 대체,
//! BR-C-58) 를 대상으로 한다.
//!
//! | 함수 | TV | 내용 | 실행 |
//! | --- | --- | --- | --- |
//! | [`column_case`] | TV-05 | 임시 폴더 1천 · 1만 파일을 칼럼뷰 열 1개 (열 0) 로 열기 → 첫 묶음 · 마지막 묶음, 열 이동 명령으로 스크롤 중 UI 응답 | 자동 (`--verify safe`) |
//! | [`preview_faults`] | TV-03 | 미리보기 오류 주입 (LC-46, `winder_shell::probe::arm_preview_fault`): `Panic` · `ComError` → 프로세스 유지 · 그 미리보기만 실패 · 로그 1줄 · 다음 선택 정상, `Hang` 3회 → 5 s 시간 초과 · 끔 여부 기록 (NFR-08) | 자동 (시스템을 바꾸지 않음, 약 30 s) |
//! | [`enter_column`] · [`menu_target`] | TV-03 (U3) | U3 `SurfaceMenu` 주입 계기 = 칼럼뷰 창에 키보드식 메뉴 (`system::u3_panic_injection` 3) | 자동 |
//! | [`unresponsive_column`] | TV-07 (8) | 응답 없는 문서용 주소 폴더를 칼럼뷰 열로 엶 → 대기 표시 · 다른 동작 · 다른 폴더 열 지연 없음 · 중지 = `Stopped` (NFR-06) | 메뉴에서 직접 시작할 때만 (네트워크 연결 시도) |
//!
//! 입력 = 칼럼뷰 명령 (`SetViewMode` · `ColumnMove` · `NavigateRequested` · `StopLoading`) 을 우편함으로 보냄
//! (키 · 마우스 입력과 같은 명령, 시스템 입력 아님). 상태는 `UiSnapshot::column_view` 로 기다린다.

use std::time::{Duration, Instant};

use winder_core::column::{ColumnLoad, ColumnMove};
use winder_core::preview::SidePanel;
use winder_core::state::Command;
use winder_core::task::Location;
use winder_core::verify::VerificationResult;
use winder_core::view::ViewMode;
use winder_shell::preview::PreviewFault;
use winder_shell::probe::{self, ResponsivenessProbe};
use winder_ui::UiSnapshot;
use winder_ui::column_measure::{ColumnState, PreviewStage};

use super::runner::{
    Runner, TempDir, log_line_level, log_text, ms, own_error_lines, own_log_lines, pass,
};

/// 열 0 (칼럼뷰일 때만).
fn first_column(s: &UiSnapshot) -> Option<&ColumnState> {
    s.column_view
        .column_view
        .then(|| s.column_view.columns.first())
        .flatten()
}

/// 칼럼뷰로 전환하고 열 0 이 `Ready` (항목 `min_items` 개 이상) 가 될 때까지 기다린다.
pub fn enter_column(
    runner: &Runner<'_>,
    min_items: usize,
    timeout: Duration,
) -> Option<UiSnapshot> {
    runner.send(Command::SetViewMode(runner.pane(), ViewMode::Column));
    runner.wait_for(timeout, |s| {
        first_column(s).is_some_and(|c| c.ready() && c.items >= min_items)
    })
}

/// 칼럼뷰 창이 보일 때 그 창 핸들 값 (U3 `SurfaceMenu` 메뉴 계기 대상, 0 = 아직 없음).
pub fn menu_target(snapshot: &UiSnapshot) -> isize {
    snapshot.column_view.view_hwnd
}

/// 활성 열 이동 명령 1개.
fn key(runner: &Runner<'_>, mv: ColumnMove) {
    runner.send(Command::ColumnMove {
        pane: runner.pane(),
        mv,
        extend: false,
    });
}

/// TV-05: 칼럼뷰 열 1개 (`count` 개 파일) 열기 · 스크롤 (NFR-02 기록, NFR-03 판정). 반환 = 실패 수.
pub fn column_case(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    count: usize,
    result: &mut VerificationResult,
) -> usize {
    let mut failures = 0;
    let dir = match TempDir::new(&format!("tv05-{count}")) {
        Ok(dir) => dir,
        Err(error) => {
            result.note(format!("{count}개 폴더를 만들지 못함: {error}"));
            return 1;
        }
    };
    let created = Instant::now();
    for index in 0..count {
        if runner.cancelled() {
            return 1;
        }
        if let Err(error) = dir.write(&format!("item-{index:05}.txt"), "") {
            result.note(format!("시험 파일을 만들지 못함: {error}"));
            return 1;
        }
    }
    result.note(format!(
        "{count}개 시험 폴더 만들기 {} (검증 준비, 측정 아님)",
        ms(created.elapsed())
    ));
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(60)) {
        result.measure(
            format!("[{count}개] 이동"),
            format!("실패: {}", error.summary()),
        );
        return 1;
    }

    // 칼럼뷰 전환 (뿌리 = 시험 폴더, 열 0 = 1개 열) → 첫 묶음 · 전체 (NFR-02 기록).
    let mark = runner.span_start(probe);
    let started = Instant::now();
    runner.send(Command::SetViewMode(runner.pane(), ViewMode::Column));
    let first = runner
        .wait_for(Duration::from_secs(30), |s| {
            first_column(s).is_some_and(|c| c.items > 0)
        })
        .map(|_| started.elapsed());
    let all = runner
        .wait_for(Duration::from_secs(60), |s| {
            first_column(s).is_some_and(|c| c.ready() && c.items >= count)
        })
        .map(|s| (started.elapsed(), first_column(&s).map_or(0, |c| c.items)));
    // 첫 그리기 (장치 준비 · UI 스레드 단계) 가 끝날 때까지 열기 구간에 넣는다.
    let _ = runner.sleep(Duration::from_secs(1));
    let load = runner.span_end(mark, probe);
    let shown = runner.snapshot().column_view;
    result.measure(
        format!("[{count}개] 첫 화면 (전환 → 열 0 첫 묶음 반영, NFR-02 200ms 기록)"),
        first.map_or_else(|| "시간 초과".to_owned(), ms),
    );
    result.measure(
        format!("[{count}개] 전체 (열 0 마지막 묶음 반영, NFR-02 1s 기록)"),
        all.map_or_else(
            || "시간 초과".to_owned(),
            |(elapsed, items)| format!("{} ({items}개)", ms(elapsed)),
        ),
    );
    result.measure(
        format!("[{count}개] 열기 · 열거 중 UI 응답 (기록)"),
        load.describe(),
    );
    result.measure(
        format!("[{count}개] 칼럼뷰 창 · 그래픽 장치 (기록)"),
        format!(
            "창 {}, 장치 {:?}",
            if shown.view_hwnd != 0 {
                "보임"
            } else {
                "없음"
            },
            shown.graphics
        ),
    );
    if all.is_none() {
        failures += 1;
    }
    // 스크롤 (열 이동 명령: PageDown 40, End, Home, 아래 50, End, 15 ms 간격).
    let mark = runner.span_start(probe);
    let mut moves: Vec<ColumnMove> = vec![ColumnMove::PageDown(20); 40];
    moves.extend([ColumnMove::End, ColumnMove::Home]);
    moves.extend(std::iter::repeat_n(ColumnMove::Down, 50));
    moves.push(ColumnMove::End);
    let mut sent = 0;
    for mv in moves {
        key(runner, mv);
        sent += 1;
        if !runner.sleep(Duration::from_millis(15)) {
            break;
        }
    }
    let _ = runner.sleep(Duration::from_millis(500));
    let scroll = runner.span_end(mark, probe);
    result.measure(
        format!(
            "[{count}개] 스크롤 중 UI 응답 (열 이동 명령 {sent}회, NFR-03 50ms, {})",
            pass(scroll.ok())
        ),
        scroll.describe(),
    );
    failures += usize::from(!scroll.ok());
    runner.show_explorer();
    failures
}

// ---------- TV-03 (U4): 미리보기 오류 주입 (LC-46, NFR-08) ----------

/// 미리보기 결과 (처리기 단계 끝) 를 기다리는 한도 (시간 초과 5 s + 버림 1 s 보다 김).
const PREVIEW_WAIT: Duration = Duration::from_secs(10);
/// `Hang` 시간 초과 판정 범위 (NFR-08: 5 s ± 0.5 s).
const HANG_RANGE: (Duration, Duration) = (Duration::from_millis(4500), Duration::from_millis(5500));
/// 시험 파일 수 (선택마다 다음 파일, 대상이 바뀌어야 새 미리보기).
const PREVIEW_FILES: usize = 10;

/// 오류 주입 로그 줄 (셸 `preview.rs` 주입 문구) 수 · 그중 WARN 수.
fn inject_lines(log: &str) -> (usize, usize) {
    let lines: Vec<&str> = own_log_lines(log)
        .filter(|l| l.contains("미리보기 처리기 오류 주입"))
        .collect();
    let warns = lines
        .iter()
        .filter(|l| log_line_level(l) == Some("WARN"))
        .count();
    (lines.len(), warns)
}

/// ↓ 1회 → 새 대상의 처리기 단계가 끝날 때까지 (`Settling` 을 지나서). 반환 = 끝난 단계 (한도 = `None`).
fn next_preview(runner: &Runner<'_>) -> Option<PreviewStage> {
    key(runner, ColumnMove::Down);
    // 대상이 바뀌면 `reduce` 가 바로 `Settling` (머묾) 으로 바꾼다.
    let _ = runner.wait_for(Duration::from_secs(1), |s| !s.column_view.preview.settled());
    runner
        .wait_for(PREVIEW_WAIT, |s| s.column_view.preview.settled())
        .map(|s| s.column_view.preview)
}

/// TV-03 (U4): 미리보기 오류 주입 `Panic` · `ComError` · `Hang` (NFR-08 · AC-15-4). 반환 = (실패 수, 확인 목록 수).
pub fn preview_faults(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    result: &mut VerificationResult,
) -> (usize, usize) {
    let label = "(NFR-08, U4) 미리보기";
    let dir = match TempDir::new("nfr08-u4") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure(
                format!("{label} 시험 폴더"),
                format!("만들지 못함: {error}"),
            );
            return (1, 0);
        }
    };
    for n in 0..PREVIEW_FILES {
        let _ = dir.write(&format!("p{n:02}.txt"), "Winder preview fault test\r\n");
    }
    if let Err(error) = runner.go_to(dir.path(), Duration::from_secs(20)) {
        result.measure(format!("{label} 시험 폴더로 이동"), error.summary());
        return (1, 0);
    }
    let outcome = preview_fault_steps(runner, probe, label, result);
    probe::arm_preview_fault(None);
    runner.show_explorer();
    runner.go_home(result);
    drop(dir);
    result.note("(NFR-08, U4) 미리보기 주입 = `winder_shell::probe::arm_preview_fault` (미리보기 스레드 처리기 조회 앞 1곳, 켠 동안 매 로딩). 계기 = 칼럼뷰 열 0 에서 ↓ (다음 .txt 파일 선택 → 미리보기 열 로딩). 시스템 · 사용자 파일 변경 없음");
    result.note("(NFR-08, U4) Hang = 취소 가능 대기 (트랙 B): 5 s 시간 감시의 COM 호출 취소로 풀려 `Failed` (시간 초과) 가 되고 버림 (+1 s) 은 일어나지 않는다. 그래서 '3회 연속 = 처리기 미리보기 끔' 은 이 주입으로 재현되지 않아 기록만 (끔 경로 = core `preview_watch` 단위 시험, 버림 2회 초과)");
    outcome
}

fn preview_fault_steps(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    label: &str,
    result: &mut VerificationResult,
) -> (usize, usize) {
    let (mut failures, mut manual) = (0, 0);
    if enter_column(runner, PREVIEW_FILES, Duration::from_secs(20)).is_none() {
        result.measure(format!("{label} 칼럼뷰"), "20초 안에 열 0 이 준비되지 않음");
        return (1, 0);
    }
    if runner.snapshot().column_view.preview_disabled {
        result.measure(
            format!("{label} (확인 목록)"),
            "이 창의 처리기 미리보기가 이미 꺼져 있음 (창을 다시 열면 복구) → 새 창에서 다시 실행",
        );
        return (0, 1);
    }
    // 기준: 주입 없이 첫 파일 (Home) 미리보기.
    key(runner, ColumnMove::Home);
    let baseline = runner
        .wait_for(PREVIEW_WAIT, |s| s.column_view.preview.settled())
        .map(|s| s.column_view.preview);
    result.measure(
        format!("{label} 기준 (주입 없음, .txt)"),
        format!("{baseline:?}"),
    );
    match baseline {
        Some(PreviewStage::Shown) => {}
        Some(PreviewStage::NoHandler) => {
            manual += 1;
            result.note("확인 목록 (NFR-08, U4): 이 PC 에 .txt 미리보기 처리기가 없어 '다음 선택 정상' 은 처리기 없음까지로 판정");
        }
        _ => {
            result.measure(
                format!("{label} (실패)"),
                "주입 없는 미리보기가 끝나지 않음 (칼럼뷰 미리보기 열 · 처리기 자리 연결 확인)",
            );
            return (failures + 1, manual);
        }
    }
    let healthy = |stage: Option<PreviewStage>| {
        matches!(stage, Some(PreviewStage::Shown | PreviewStage::NoHandler))
    };
    let mark = runner.span_start(probe);

    // Panic · ComError: 그 미리보기만 실패 · 로그 · 다음 선택 정상.
    for fault in [PreviewFault::Panic, PreviewFault::ComError] {
        let log = log_text();
        let (errors_before, (inject_before, warn_before)) =
            (own_error_lines(&log), inject_lines(&log));
        probe::arm_preview_fault(Some(fault));
        let stage = next_preview(runner);
        probe::arm_preview_fault(None);
        let _ = runner.sleep(Duration::from_millis(300));
        let log = log_text();
        let errors = own_error_lines(&log).saturating_sub(errors_before);
        let (inject, warns) = inject_lines(&log);
        let (inject, warns) = (
            inject.saturating_sub(inject_before),
            warns.saturating_sub(warn_before),
        );
        let after = next_preview(runner);
        let responds = probe::window_responds(runner.snapshot().hwnd, Duration::from_secs(2));
        let logged = match fault {
            // 패닉 = 오류 경계의 Error 1줄.
            PreviewFault::Panic => errors == 1,
            // COM 오류 = Warn (Error 없음).
            _ => errors == 0 && warns >= 1,
        };
        let ok = stage == Some(PreviewStage::Failed) && logged && healthy(after) && responds;
        result.measure(
            format!("{label} {fault:?} ({})", pass(ok)),
            format!(
                "주입 선택 = {stage:?} (기대 Failed), Error 줄 {errors} · 주입 줄 {inject} (WARN {warns}), 다음 선택 = {after:?}, 창 응답 {}",
                if responds { "있음" } else { "없음" }
            ),
        );
        failures += usize::from(!ok);
    }

    // Hang 3회 연속: 매번 5 s ± 0.5 s 뒤 시간 초과 (`Failed`).
    probe::arm_preview_fault(Some(PreviewFault::Hang));
    let warns_before = own_log_lines(&log_text())
        .filter(|l| log_line_level(l) == Some("WARN"))
        .count();
    let mut times = Vec::new();
    let mut hang_ok = true;
    for round in 1..=3 {
        key(runner, ColumnMove::Down);
        let loading = runner.wait_for(Duration::from_secs(3), |s| {
            s.column_view.preview == PreviewStage::Loading
        });
        let Some(_) = loading else {
            times.push(format!("{round}회: 로딩을 보지 못함"));
            hang_ok = false;
            break;
        };
        let started = Instant::now();
        let ended = runner.wait_for(PREVIEW_WAIT, |s| {
            s.column_view.preview != PreviewStage::Loading
        });
        let elapsed = started.elapsed();
        let stage = ended.as_ref().map(|s| s.column_view.preview);
        let in_range = (HANG_RANGE.0..=HANG_RANGE.1).contains(&elapsed);
        hang_ok &= stage == Some(PreviewStage::Failed) && in_range;
        times.push(format!("{round}회: {} → {stage:?}", ms(elapsed)));
        if runner.cancelled() {
            break;
        }
    }
    probe::arm_preview_fault(None);
    let _ = runner.sleep(Duration::from_millis(300));
    let snapshot = runner.snapshot();
    let warns = own_log_lines(&log_text())
        .filter(|l| log_line_level(l) == Some("WARN"))
        .count()
        .saturating_sub(warns_before);
    result.measure(
        format!("{label} Hang 시간 초과 (5 s ± 0.5 s, {})", pass(hang_ok)),
        times.join(", "),
    );
    result.measure(
        format!("{label} Hang 3회 뒤 처리기 미리보기 (기록)"),
        format!(
            "{} (Warn 줄 {warns})",
            if snapshot.column_view.preview_disabled {
                "꺼짐"
            } else {
                "켜짐 (버림 없음: 취소로 풀림)"
            }
        ),
    );
    failures += usize::from(!hang_ok);
    if !snapshot.column_view.preview_disabled {
        let after = next_preview(runner);
        let ok = healthy(after);
        result.measure(
            format!("{label} Hang 뒤 다음 선택 ({})", pass(ok)),
            format!("{after:?}"),
        );
        failures += usize::from(!ok);
    }
    let span = runner.span_end(mark, probe);
    result.measure(
        format!("{label} 주입 동안 UI 응답 (NFR-03, {})", pass(span.ok())),
        span.describe(),
    );
    failures += usize::from(!span.ok());
    (failures, manual)
}

// ---------- TV-07 (8): 응답 없는 폴더를 칼럼뷰 열로 (NFR-06) ----------

/// TV-07 (8): 응답 없는 문서용 주소 `path` 를 칼럼뷰 열로 엶 → 그 열만 대기 표시, 그동안 다른 동작 (오른쪽 패널
/// 전환) · 다른 폴더 열 (로컬 시험 폴더로 이동 → 열 0 · 하위 열) 이 지연 없음, 다시 열고 중지 = `Stopped`
/// (BR-C-23 · 54, BR-F-39). 반환 = 실패 수.
pub fn unresponsive_column(
    runner: &Runner<'_>,
    probe: Option<&ResponsivenessProbe>,
    path: &str,
    result: &mut VerificationResult,
) -> usize {
    let label = "(8) 응답 없는 칼럼뷰 열 (NFR-06)";
    let mut failures = 0;
    let dir = match TempDir::new("tv07-column") {
        Ok(dir) => dir,
        Err(error) => {
            result.measure(label, format!("시험 폴더를 만들지 못함: {error}"));
            return 1;
        }
    };
    for sub in ["a", "b"] {
        let _ = std::fs::create_dir(dir.path().join(sub));
        let _ = dir.write(&format!("{sub}\\item.txt"), sub);
    }
    let (local, dead) = match (runner.resolve(dir.path()), probe::simple_item_id(path)) {
        (Ok(local), Ok(id)) => (
            local,
            Location::Item {
                id,
                name: path.to_owned(),
            },
        ),
        (Err(error), _) | (_, Err(error)) => {
            result.measure(label, format!("경로 준비 실패: {}", error.summary()));
            return 1;
        }
    };
    if runner.go_to(dir.path(), Duration::from_secs(20)).is_err()
        || enter_column(runner, 2, Duration::from_secs(20)).is_none()
    {
        result.measure(label, "로컬 시험 폴더 칼럼뷰를 열지 못함");
        runner.show_explorer();
        runner.go_home(result);
        return 1;
    }
    let pane = runner.pane();
    let mark = runner.span_start(probe);

    // 1. 응답 없는 폴더를 열 0 으로 (뿌리 밖 = 새 뿌리) → 대기 표시.
    runner.send(Command::NavigateRequested(pane, dead.clone()));
    let slow = runner
        .wait_for(Duration::from_secs(3), |s| {
            first_column(s).is_some_and(|c| c.load == ColumnLoad::Loading { slow: true })
        })
        .is_some();
    result.measure(
        format!("{label} 열 대기 표시 (BR-C-23, {})", pass(slow)),
        if slow {
            "표시됨"
        } else {
            "3초 안에 보지 못함"
        },
    );
    failures += usize::from(!slow);

    // 2. 그 열이 막힌 동안 다른 동작 (오른쪽 패널 켜고 끄기) · 다른 폴더 열.
    let started = Instant::now();
    runner.send(Command::ToggleSidePanel(SidePanel::Details));
    let panel = runner
        .wait_for(Duration::from_secs(2), |s| {
            s.column_view.side_panel == SidePanel::Details
        })
        .map(|_| started.elapsed());
    runner.send(Command::ToggleSidePanel(SidePanel::Details));
    let started = Instant::now();
    runner.send(Command::NavigateRequested(pane, local));
    let other = runner
        .wait_for(Duration::from_secs(3), |s| {
            first_column(s).is_some_and(|c| c.ready() && c.items >= 2)
        })
        .map(|_| started.elapsed());
    let started = Instant::now();
    if other.is_some() {
        key(runner, ColumnMove::Home);
    }
    let child = other
        .and_then(|_| {
            runner.wait_for(Duration::from_secs(2), |s| {
                s.column_view.columns.get(1).is_some_and(ColumnState::ready)
            })
        })
        .map(|_| started.elapsed());
    let ok = panel.is_some() && other.is_some() && child.is_some();
    let show = |value: Option<Duration>| value.map_or_else(|| "시간 초과".to_owned(), ms);
    result.measure(
        format!("{label} 막힌 동안 다른 동작 · 다른 열 ({})", pass(ok)),
        format!(
            "오른쪽 패널 {}, 로컬 폴더 열 0 {}, 하위 열 {}",
            show(panel),
            show(other),
            show(child)
        ),
    );
    failures += usize::from(!ok);

    // 3. 다시 열고 중지 → `Stopped` (BR-C-54).
    runner.send(Command::NavigateRequested(pane, dead));
    let loading = runner
        .wait_for(Duration::from_secs(3), |s| {
            first_column(s).is_some_and(|c| matches!(c.load, ColumnLoad::Loading { .. }))
        })
        .is_some();
    let started = Instant::now();
    runner.send(Command::StopLoading(pane));
    let stopped = runner
        .wait_for(Duration::from_secs(2), |s| {
            first_column(s).is_some_and(|c| c.load == ColumnLoad::Stopped)
        })
        .map(|_| started.elapsed());
    let ok = loading && stopped.is_some();
    result.measure(
        format!("{label} 중지 = 열 열거 취소 (Stopped, {})", pass(ok)),
        if loading {
            show(stopped)
        } else {
            "다시 열기 로딩을 보지 못함".to_owned()
        },
    );
    failures += usize::from(!ok);

    let span = runner.span_end(mark, probe);
    result.measure(
        format!("{label} 구간 UI 응답 (NFR-03 · 06, {})", pass(span.ok())),
        span.describe(),
    );
    failures += usize::from(!span.ok());
    runner.show_explorer();
    runner.go_home(result);
    drop(dir);
    failures
}
