//! 결과 전달 우편함 시험 (M19). 대상: LC-04 ResultMailbox (공유 큐 + 알림 대기 플래그, 알림 1회, UI 1회 8ms
//! 예산 처리 후 남으면 다시 알림, 설계 Q12-A), BR-F-36 (작업 스레드 → UI 스레드 전달만).

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use winder_ui::mailbox::{Drained, Mailbox, UI_BUDGET_PER_WAKE};

/// 설계 Q12-A: 1회 예산 8ms.
#[test]
fn the_budget_is_8ms() {
    assert_eq!(UI_BUDGET_PER_WAKE, Duration::from_millis(8));
}

/// 알림은 처리 전까지 1번만 필요하다 (PostMessage 1회).
#[test]
fn only_the_first_push_needs_a_notification() {
    let mailbox = Mailbox::new();
    assert!(mailbox.push(1));
    assert!(!mailbox.push(2));
    assert!(!mailbox.push(3));
    assert!(mailbox.is_notified());
    let mut got = Vec::new();
    let drained = mailbox.drain(UI_BUDGET_PER_WAKE, Instant::now, |item| got.push(item));
    assert_eq!(
        drained,
        Drained {
            handled: 3,
            more: false
        }
    );
    assert_eq!(got, vec![1, 2, 3]);
    assert!(!mailbox.is_notified());
    assert!(mailbox.is_empty());
    // 다 비운 뒤 다시 넣으면 새 알림이 필요하다.
    assert!(mailbox.push(4));
}

/// 예산을 넘기면 멈추고 다시 알림이 필요하다고 알린다 (플래그는 켜진 채, 입력 · 그리기가 밀리지 않게).
#[test]
fn draining_stops_at_the_budget() {
    let mailbox = Mailbox::new();
    for item in 0..10 {
        mailbox.push(item);
    }
    let start = Instant::now();
    let clock = Cell::new(start);
    // 항목 하나에 3ms 걸린다고 본다.
    let drained = mailbox.drain(
        UI_BUDGET_PER_WAKE,
        || clock.get(),
        |_| clock.set(clock.get() + Duration::from_millis(3)),
    );
    assert_eq!(
        drained,
        Drained {
            handled: 3,
            more: true
        }
    );
    assert_eq!(mailbox.len(), 7);
    assert!(mailbox.is_notified(), "남은 항목 알림 대기 중");
    let rest = mailbox.drain(Duration::from_secs(1), Instant::now, |_| {});
    assert_eq!(
        rest,
        Drained {
            handled: 7,
            more: false
        }
    );
}

/// 한 항목이 예산보다 오래 걸려도 알림마다 최소 1개는 처리한다 (진행 보장).
#[test]
fn at_least_one_item_per_wake() {
    let mailbox = Mailbox::new();
    mailbox.push("slow");
    mailbox.push("next");
    let start = Instant::now();
    let clock = Cell::new(start);
    let drained = mailbox.drain(
        Duration::ZERO,
        || clock.get(),
        |_| clock.set(clock.get() + Duration::from_millis(20)),
    );
    assert_eq!(drained.handled, 1);
    assert!(drained.more);
}

/// 처리 중에 넣은 항목 (같은 스레드) 도 예산 안이면 이어서 처리한다.
#[test]
fn items_pushed_while_draining_are_handled() {
    let mailbox = Arc::new(Mailbox::new());
    mailbox.push(0);
    let inner = Arc::clone(&mailbox);
    let mut seen = Vec::new();
    let drained = mailbox.drain(UI_BUDGET_PER_WAKE, Instant::now, |item| {
        seen.push(item);
        if item < 3 {
            assert!(!inner.push(item + 1), "처리 중에는 이미 알림 대기 중");
        }
    });
    assert_eq!(seen, vec![0, 1, 2, 3]);
    assert!(!drained.more);
    assert!(!mailbox.is_notified());
}

/// 빈 우편함 처리 (중복 알림) 는 아무 일 없이 플래그만 정리한다.
#[test]
fn an_empty_drain_is_harmless() {
    let mailbox: Mailbox<u8> = Mailbox::new();
    let drained = mailbox.drain(UI_BUDGET_PER_WAKE, Instant::now, |_| panic!("항목 없음"));
    assert_eq!(
        drained,
        Drained {
            handled: 0,
            more: false
        }
    );
    assert!(!mailbox.is_notified());
}

/// 여러 작업 스레드가 동시에 넣어도 잃는 항목이 없고, 알림이 필요한 순간마다 알림이 나간다 (알림 받은 쪽이
/// 다 비운다).
#[test]
fn concurrent_producers_lose_nothing() {
    let mailbox = Arc::new(Mailbox::new());
    let notifications = Arc::new(AtomicUsize::new(0));
    let producers: Vec<_> = (0..4)
        .map(|p| {
            let mailbox = Arc::clone(&mailbox);
            let notifications = Arc::clone(&notifications);
            std::thread::spawn(move || {
                for i in 0..2500u32 {
                    if mailbox.push(p * 10_000 + i) {
                        notifications.fetch_add(1, Ordering::SeqCst);
                    }
                }
            })
        })
        .collect();
    let mut received = Vec::new();
    let mut handled_notifications = 0usize;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let finished = producers.iter().all(|p| p.is_finished());
        // UI 스레드 흉내: 알림이 왔을 때만 꺼낸다.
        if notifications.load(Ordering::SeqCst) > handled_notifications {
            handled_notifications += 1;
            loop {
                let drained =
                    mailbox.drain(UI_BUDGET_PER_WAKE, Instant::now, |item| received.push(item));
                if !drained.more {
                    break;
                }
            }
        } else if finished && notifications.load(Ordering::SeqCst) == handled_notifications {
            break;
        }
        assert!(Instant::now() < deadline, "시간 초과");
        std::thread::yield_now();
    }
    for producer in producers {
        producer.join().unwrap();
    }
    assert!(mailbox.is_empty(), "알림 없이 남은 항목 {}", mailbox.len());
    received.sort_unstable();
    let mut expected: Vec<u32> = (0..4)
        .flat_map(|p| (0..2500u32).map(move |i| p * 10_000 + i))
        .collect();
    expected.sort_unstable();
    assert_eq!(received, expected);
}
