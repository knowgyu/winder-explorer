//! 메시지 처리 시간 감시 판정 시험 (M19). 대상: LC-06 UiWatchdog (메시지마다 측정, 50ms 초과 Warn, 최대값
//! 보관), NFR-03 (셸 컨텍스트 메뉴 구간 예외), 모달 루프 대기 시간 제외 (심장 박동 증거).

use std::time::{Duration, Instant};

use winder_ui::watchdog::{UI_WARN_THRESHOLD, Verdict, Watchdog};

const WM_PAINT: u32 = 0x000F;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_RBUTTONUP: u32 = 0x0205;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// NFR-03: 기준 50ms.
#[test]
fn the_threshold_is_50ms() {
    assert_eq!(UI_WARN_THRESHOLD, ms(50));
    assert_eq!(Watchdog::default().threshold(), ms(50));
}

/// 기준 이하 = 정상, 초과 = Warn 대상 (메시지 · 시간), 최대값 보관.
#[test]
fn slow_messages_are_reported_with_their_time() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_PAINT, t0);
    assert!(watchdog.is_active());
    assert_eq!(watchdog.end(t0 + ms(50)), Verdict::Normal);
    assert!(!watchdog.is_active());

    watchdog.begin(WM_PAINT, t0 + ms(100));
    assert_eq!(
        watchdog.end(t0 + ms(181)),
        Verdict::Slow {
            message: WM_PAINT,
            busy: ms(81),
            total: ms(81)
        }
    );
    let stats = watchdog.stats();
    assert_eq!(stats.dispatches, 2);
    assert_eq!(stats.warnings, 1);
    assert_eq!(stats.max_busy, ms(81));
    assert_eq!(stats.max_message, WM_PAINT);
}

/// 모달 루프 (창 끌기 · 스크롤 막대 끌기 등) 안에서 심장 박동이 오면 사용자를 기다린 시간은 빼고, 증거 사이
/// 가장 긴 간격만 막힌 시간으로 본다.
#[test]
fn modal_loop_waiting_is_not_counted() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_NCLBUTTONDOWN, t0);
    let mut now = t0;
    for _ in 0..200 {
        now += ms(16);
        watchdog.heartbeat(now);
    }
    assert_eq!(watchdog.end(now + ms(5)), Verdict::Normal);
    let stats = watchdog.stats();
    assert_eq!(stats.modal, 1);
    assert_eq!(stats.max_busy, ms(16));
    assert_eq!(stats.warnings, 0);
}

/// 모달 루프 안이라도 한 번에 오래 막히면 (박동 사이 간격) Warn 대상.
#[test]
fn a_long_gap_inside_a_modal_loop_is_slow() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_NCLBUTTONDOWN, t0);
    watchdog.heartbeat(t0 + ms(16));
    watchdog.heartbeat(t0 + ms(32));
    watchdog.heartbeat(t0 + ms(120));
    watchdog.heartbeat(t0 + ms(136));
    assert_eq!(
        watchdog.end(t0 + ms(140)),
        Verdict::Slow {
            message: WM_NCLBUTTONDOWN,
            busy: ms(88),
            total: ms(140)
        }
    );
}

/// 마지막 박동 뒤 처리 끝까지의 간격도 막힌 시간이다.
#[test]
fn the_tail_after_the_last_heartbeat_counts() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_NCLBUTTONDOWN, t0);
    watchdog.heartbeat(t0 + ms(10));
    let verdict = watchdog.end(t0 + ms(80));
    assert_eq!(
        verdict,
        Verdict::Slow {
            message: WM_NCLBUTTONDOWN,
            busy: ms(70),
            total: ms(80)
        }
    );
}

/// NFR-03 예외: 셸 컨텍스트 메뉴 생성 · 실행 구간은 따로 기록하고 최대값 · Warn 판정에서 뺀다.
#[test]
fn shell_menus_are_recorded_separately() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_RBUTTONUP, t0);
    watchdog.mark_menu();
    watchdog.heartbeat(t0 + ms(460));
    assert_eq!(
        watchdog.end(t0 + ms(2000)),
        Verdict::Menu {
            message: WM_RBUTTONUP,
            busy: ms(1540),
            total: ms(2000)
        }
    );
    let stats = watchdog.stats();
    assert_eq!(stats.menus, 1);
    assert_eq!(stats.menu_max, ms(1540));
    assert_eq!(stats.max_busy, Duration::ZERO);
    assert_eq!(stats.warnings, 0);

    // 짧은 메뉴 구간은 판정 없이 수만 센다.
    watchdog.begin(WM_RBUTTONUP, t0 + ms(3000));
    watchdog.mark_menu();
    assert_eq!(watchdog.end(t0 + ms(3010)), Verdict::Normal);
    assert_eq!(watchdog.stats().menus, 2);
}

/// 처리가 아닐 때의 박동 · 표시는 무시된다.
#[test]
fn signals_outside_a_dispatch_are_ignored() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.heartbeat(t0);
    watchdog.mark_menu();
    watchdog.discard();
    assert_eq!(watchdog.end(t0 + ms(500)), Verdict::Normal);
    assert_eq!(watchdog.stats().dispatches, 0);
}

/// 중첩된 처리 (처리 안에서 다시 메시지 루프) 는 바깥 처리가 함께 잰다.
#[test]
fn nested_dispatches_are_measured_by_the_outer_one() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_PAINT, t0);
    watchdog.begin(WM_RBUTTONUP, t0 + ms(10));
    assert_eq!(watchdog.end(t0 + ms(90)), Verdict::Normal);
    assert!(watchdog.is_active());
    assert_eq!(
        watchdog.end(t0 + ms(100)),
        Verdict::Slow {
            message: WM_PAINT,
            busy: ms(100),
            total: ms(100)
        }
    );
    assert_eq!(watchdog.stats().dispatches, 1);
}

/// 창을 닫는 정리 처리 (`discard`) 는 판정하지 않는다.
#[test]
fn discarded_dispatches_are_not_judged() {
    let mut watchdog = Watchdog::default();
    let t0 = Instant::now();
    watchdog.begin(WM_PAINT, t0);
    watchdog.discard();
    assert_eq!(watchdog.end(t0 + ms(300)), Verdict::Normal);
    let stats = watchdog.stats();
    assert_eq!(stats.dispatches, 1);
    assert_eq!(stats.warnings, 0);
    assert_eq!(stats.max_busy, Duration::ZERO);
}

/// 다른 기준으로 만들 수 있다 (시험 · 검증 조정용).
#[test]
fn custom_threshold() {
    let mut watchdog = Watchdog::new(ms(16));
    let t0 = Instant::now();
    watchdog.begin(WM_PAINT, t0);
    assert!(matches!(watchdog.end(t0 + ms(17)), Verdict::Slow { .. }));
}

/// LC-20 측정 모드용: 마지막 바깥 처리의 막힌 시간 (중첩 · 메뉴 예외 · 버린 처리는 바꾸지 않거나 `None`).
#[test]
fn the_last_judged_dispatch_is_kept_for_the_measure_mode() {
    let mut watchdog = Watchdog::default();
    assert_eq!(watchdog.last_busy(), None);
    let t0 = Instant::now();
    watchdog.begin(WM_PAINT, t0);
    watchdog.begin(WM_RBUTTONUP, t0 + ms(1));
    watchdog.end(t0 + ms(2));
    assert_eq!(watchdog.last_busy(), None, "중첩된 처리는 바깥 처리가 잰다");
    watchdog.end(t0 + ms(12));
    assert_eq!(watchdog.last_busy(), Some((WM_PAINT, ms(12))));

    watchdog.begin(WM_RBUTTONUP, t0 + ms(20));
    watchdog.mark_menu();
    watchdog.end(t0 + ms(120));
    assert_eq!(watchdog.last_busy(), None, "셸 메뉴 구간은 예외");

    watchdog.begin(WM_NCLBUTTONDOWN, t0 + ms(200));
    watchdog.discard();
    watchdog.end(t0 + ms(300));
    assert_eq!(watchdog.last_busy(), None, "버린 처리");
}
