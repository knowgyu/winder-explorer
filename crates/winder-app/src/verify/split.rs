//! TV-08 분할 보기 (U5 계획 Step S16, US-17 · US-19, AC-17-1 · AC-19-1 · AC-19-3, NFR-03 · 06, BR-S-25).
//!
//! 레이아웃 명령 (Ctrl+Alt+숫자 · [레이아웃] 메뉴와 같은 `SetLayout`) 으로 5종을 차례로 바꾸고 보이는 pane 마다
//! 기본 보기 첫 항목을 기다린다. 4분할에서 `ActivatePane` (Alt+숫자) · `CyclePane` (Ctrl+F6) 으로 활성 pane 을
//! 바꾼다. 마지막으로 pane 4 의 열거를 멈춘 채 (`PaneFault::HangEnumerate`, debug) 4분할을 열어 다른 pane 조작
//! 구간의 UI 응답을 잰다 (NFR-06 격리). 끝나면 1분할로 돌린다.

use std::time::{Duration, Instant};

use winder_core::layout::LayoutKind;
use winder_core::state::Command;
use winder_core::task::PaneId;
use winder_core::verify::{TvId, VerificationResult};
use winder_core::view::ViewMode;
use winder_shell::probe::{PaneFault, arm_pane_fault};
use winder_ui::UiSnapshot;

use super::runner::{Runner, log_text, ms, own_log_lines, pass, verdict};

/// 레이아웃 1번을 기다리는 한도.
const LAYOUT_WAIT: Duration = Duration::from_secs(5);
/// 멈춘 pane 4 와 함께 다른 pane 조작을 지켜보는 시간.
const FAULT_OBSERVE: Duration = Duration::from_secs(2);

/// 보이는 pane 이 모두 첫 항목을 보임 (`except` 는 보지 않음).
fn panes_filled(s: &UiSnapshot, kind: LayoutKind, except: Option<PaneId>) -> bool {
    s.split == kind
        && s.pane_items.len() == kind.visible_count()
        && s.pane_items
            .iter()
            .filter(|(p, _)| Some(*p) != except)
            .all(|(_, items)| items.is_some_and(|n| n > 0))
}

/// TV-08 실행.
pub fn tv08(runner: &Runner<'_>) -> VerificationResult {
    let mut result = VerificationResult::new(TvId::Tv08);
    let probe = runner.probe(&mut result);
    let mut failures = 0;

    // (1) 레이아웃 5종 (1 → 2 좌우 → 2 상하 → 3 → 4 → 1).
    let mark = runner.span_start(probe.as_ref());
    for kind in [
        LayoutKind::TwoColumns,
        LayoutKind::TwoRows,
        LayoutKind::Three,
        LayoutKind::Four,
        LayoutKind::One,
    ] {
        let started = Instant::now();
        runner.send(Command::SetLayout(kind));
        let done = runner.wait_for(LAYOUT_WAIT, |s| panes_filled(s, kind, None));
        failures += usize::from(done.is_none());
        result.measure(
            format!(
                "(1) 레이아웃 {} : pane {}개 첫 항목",
                kind.name(),
                kind.visible_count()
            ),
            match done {
                Some(_) => format!("{} {}", pass(true), ms(started.elapsed())),
                None => format!("{} ({}초 안에 못 봄)", pass(false), LAYOUT_WAIT.as_secs()),
            },
        );
        if runner.cancelled() {
            break;
        }
    }
    let span = runner.span_end(mark, probe.as_ref());
    failures += usize::from(!span.ok());
    result.measure(
        "(1) 전환 구간 UI 응답 (NFR-03)",
        format!("{} {}", pass(span.ok()), span.describe()),
    );

    // (2) 활성 pane 바꾸기 · 순환 (BR-S-14 · 15).
    runner.send(Command::SetLayout(LayoutKind::Four));
    let _ = runner.wait_for(LAYOUT_WAIT, |s| panes_filled(s, LayoutKind::Four, None));
    let mut active_ok = true;
    for n in [1u8, 2, 3, 0] {
        runner.send(Command::ActivatePane {
            pane: PaneId(n),
            focus: true,
        });
        active_ok &= runner
            .wait_for(Duration::from_secs(2), |s| s.pane == Some(PaneId(n)))
            .is_some();
    }
    runner.send(Command::CyclePane { reverse: true });
    active_ok &= runner
        .wait_for(Duration::from_secs(2), |s| s.pane == Some(PaneId(3)))
        .is_some();
    runner.send(Command::CyclePane { reverse: false });
    active_ok &= runner
        .wait_for(Duration::from_secs(2), |s| s.pane == Some(PaneId(0)))
        .is_some();
    failures += usize::from(!active_ok);
    result.measure(
        "(2) Alt+숫자 · Ctrl+F6 활성 pane 바꾸기 (2 → 3 → 4 → 1, 거꾸로 4, 앞으로 1)",
        pass(active_ok),
    );

    // (3) pane 4 열거 멈춤 주입 → 다른 pane 조작 (NFR-06). 기본 보기는 셸이 스스로 열거하므로 pane 4 를
    // 칼럼뷰로 바꿔 Winder 열거 (`EnumerateColumn`) 를 멈춘다: 숨겼다 다시 보이면 열을 다시 읽는다 (BR-S-10).
    runner.send(Command::SetViewMode(PaneId(3), ViewMode::Column));
    let _ = runner.sleep(Duration::from_millis(500));
    runner.send(Command::SetLayout(LayoutKind::TwoColumns));
    let _ = runner.wait_for(LAYOUT_WAIT, |s| s.split == LayoutKind::TwoColumns);
    arm_pane_fault(Some(PaneFault::HangEnumerate(PaneId(3))));
    let mark = runner.span_start(probe.as_ref());
    runner.send(Command::SetLayout(LayoutKind::Four));
    let others = runner
        .wait_for(LAYOUT_WAIT, |s| {
            panes_filled(s, LayoutKind::Four, Some(PaneId(3)))
        })
        .is_some();
    for n in [1u8, 2, 0] {
        runner.send(Command::ActivatePane {
            pane: PaneId(n),
            focus: true,
        });
    }
    let _ = runner.sleep(FAULT_OBSERVE);
    runner.send(Command::ActivatePane {
        pane: PaneId(3),
        focus: true,
    });
    // 다시 보인 pane 4 칼럼뷰는 이전 항목을 그대로 보이고 다시 읽기만 멈춘다: 멈춤 로그로 확인.
    let held = runner
        .wait_for(Duration::from_secs(2), |s| s.pane == Some(PaneId(3)))
        .is_some()
        && own_log_lines(&log_text()).any(|line| line.contains("pane 격리 주입: PaneId(3)"));
    runner.send(Command::ActivatePane {
        pane: PaneId(0),
        focus: true,
    });
    runner.send(Command::SetLayout(LayoutKind::TwoColumns));
    let parked = runner
        .wait_for(LAYOUT_WAIT, |s| s.split == LayoutKind::TwoColumns)
        .is_some();
    let span = runner.span_end(mark, probe.as_ref());
    arm_pane_fault(None);
    let isolated = others && parked && held && span.ok();
    failures += usize::from(!isolated);
    result.measure(
        "(3) pane 4 열거 멈춤 중 pane 1 ~ 3 첫 항목 · 활성 바꾸기 · 2분할로 숨김 (NFR-06)",
        format!(
            "{} (pane 1 ~ 3 첫 항목 {}, pane 4 멈춤 확인 {}, 숨김 {}, {})",
            pass(isolated),
            pass(others),
            if held { "예" } else { "아니오" },
            pass(parked),
            span.describe()
        ),
    );

    runner.send(Command::SetLayout(LayoutKind::Four));
    let _ = runner.wait_for(LAYOUT_WAIT, |s| s.split == LayoutKind::Four);
    runner.send(Command::SetViewMode(PaneId(3), ViewMode::Details));
    runner.send(Command::SetLayout(LayoutKind::One));
    let _ = runner.wait_for(LAYOUT_WAIT, |s| s.split == LayoutKind::One);
    drop(probe);
    result.note("대상 = 레이아웃 명령 (Ctrl+Alt+1 · 2 · Shift+2 · 3 · 4, [레이아웃] 메뉴와 같은 `SetLayout`), 활성 = `ActivatePane` · `CyclePane` (Alt+숫자 · Ctrl+F6 과 같은 명령, 시스템 입력 아님). 새 pane = 활성 pane 위치 복사 (BR-S-04)");
    result.note("확인 목록: 보이는 pane 2개 이상일 때만 활성 pane 강조 테두리, 마우스 · Tab 으로 다른 pane 누르면 테두리 이동 (BR-S-16)");
    result.note("확인 목록: 경계 끌기 (최소 240 x 160 유지) · 경계 두 번 클릭 = 균등, 창 크기 바꿔도 비율 유지 (BR-S-05 · 07)");
    result.note("확인 목록: pane 1 파일을 pane 2 기본 보기 · 주소창으로 끌어 놓기 (복사 · 이동 규칙), Ctrl+C → 다른 pane Ctrl+V (BR-S-21 · 22)");
    result.note("확인 목록: Ctrl+N 새 창이 같은 레이아웃으로 열림 (BR-S-24)");
    result.outcome = verdict(failures, true);
    result
}
