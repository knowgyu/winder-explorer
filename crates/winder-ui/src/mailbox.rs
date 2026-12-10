//! 결과 전달 우편함 (LC-04 ResultMailbox, BR-F-36, NFR-03, 설계 Q12-A).
//!
//! 작업 스레드 · 감시 스레드 · 셸 이벤트 수신이 [`Mailbox::push`] 로 공유 큐 (`Mutex<VecDeque>`) 에
//! 넣고, 알림 대기 플래그 (`AtomicBool`) 가 꺼져 있을 때만 UI 스레드에 알림 1회 (`PostMessage`) 가 필요하다고
//! 알린다. UI 스레드는 알림을 받으면 [`Mailbox::drain`] 으로 1회 최대 8ms 분량을 처리하고, 남으면 다시
//! 알린다 (입력 · 그리기 메시지가 밀리지 않게). 늦은 결과 폐기 (세대 판정) 는 `reduce` 가 한다.
//!
//! 알림 경합: 소비 측은 큐가 비면 플래그를 끈 뒤 큐를 한 번 더 확인하고, 그 사이 들어온 항목이 있으면
//! 플래그를 다시 잡아 계속 처리한다 (알림 누락 없음, 중복 알림은 빈 처리로 끝남).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// UI 스레드가 알림 1회에 처리하는 시간 예산 (`UI_BUDGET_PER_WAKE`).
pub const UI_BUDGET_PER_WAKE: Duration = Duration::from_millis(8);

/// [`Mailbox::drain`] 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drained {
    /// 이번에 처리한 수.
    pub handled: usize,
    /// 예산을 다 써서 남은 항목이 있음 → 호출 측이 알림을 다시 보낸다 (플래그는 켜진 채).
    pub more: bool,
}

/// 우편함.
#[derive(Debug)]
pub struct Mailbox<T> {
    queue: Mutex<VecDeque<T>>,
    notified: AtomicBool,
}

impl<T> Default for Mailbox<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Mailbox<T> {
    /// 빈 우편함.
    pub fn new() -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            notified: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<T>> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 넣기 (아무 스레드). 반환 = 알림 (`PostMessage`) 을 보내야 하는지 (이미 알림이 가 있으면 `false`).
    pub fn push(&self, item: T) -> bool {
        self.lock().push_back(item);
        !self.notified.swap(true, Ordering::SeqCst)
    }

    /// 대기 항목 수.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// 비었는지.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 알림이 가 있는지 (진단 · 시험용).
    pub fn is_notified(&self) -> bool {
        self.notified.load(Ordering::SeqCst)
    }

    /// 알림 플래그를 다시 켠다. 반환 = 알림을 보내야 하는지 (꺼져 있었음). 알림을 보낼 창이 늦게 생겨
    /// 그동안 쌓인 항목을 알릴 때 쓴다.
    pub fn renotify(&self) -> bool {
        !self.is_empty() && !self.notified.swap(true, Ordering::SeqCst)
    }

    /// 꺼내 처리 (UI 스레드). 하나 이상 처리한 뒤 `clock() - 시작` 이 `budget` 을 넘으면 멈춘다.
    /// `handle` 안에서 다시 넣은 항목도 예산 안이면 이어서 처리한다.
    pub fn drain(
        &self,
        budget: Duration,
        mut clock: impl FnMut() -> Instant,
        mut handle: impl FnMut(T),
    ) -> Drained {
        let start = clock();
        let mut handled = 0usize;
        loop {
            if handled > 0 && clock().saturating_duration_since(start) >= budget && !self.is_empty()
            {
                return Drained {
                    handled,
                    more: true,
                };
            }
            let next = self.lock().pop_front();
            match next {
                Some(item) => {
                    handle(item);
                    handled += 1;
                }
                None => {
                    self.notified.store(false, Ordering::SeqCst);
                    // 플래그를 끄는 사이 들어온 항목: 그쪽이 알림을 보냈으면 (플래그가 이미 켜짐) 그 알림이
                    // 처리하고, 아니면 플래그를 다시 잡아 이어서 처리한다.
                    if self.is_empty() || self.notified.swap(true, Ordering::SeqCst) {
                        return Drained {
                            handled,
                            more: false,
                        };
                    }
                }
            }
        }
    }
}
