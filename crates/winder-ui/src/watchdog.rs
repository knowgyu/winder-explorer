//! 메시지 처리 시간 감시 (LC-06 UiWatchdog, NFR-03, 설계 Q10-A, 순수 계산).
//!
//! 메시지 루프가 메시지 1건을 꺼내 처리하는 동안을 [`Watchdog::begin`] ~ [`Watchdog::end`] 로 잰다
//! (`Instant` = QPC). 처리 안에서 모달 루프 (창 이동 · 크기 조절, 메뉴, 대화상자, 스크롤 막대 끌기, 끌어
//! 놓기) 가 돌면 사용자를 기다린 시간이 섞이므로, 그동안 주기적으로 오는 심장 박동 타이머
//! ([`Watchdog::heartbeat`]) 를 "메시지를 처리하고 있음" 증거로 보고, 증거 사이 가장 긴 간격을 UI 스레드가
//! 실제로 막힌 시간 (`busy`) 으로 판정한다. 모달 루프가 없으면 `busy` = 처리 전체 시간.
//!
//! - `busy` 가 기준 (50ms) 을 넘으면 [`Verdict::Slow`] → 호출 측이 Warn 로그 (메시지 종류 · 시간)
//! - 셸 컨텍스트 메뉴 생성 · 실행 구간 ([`Watchdog::mark_menu`]) 은 NFR-03 예외: [`Verdict::Menu`] 로 따로
//!   기록하고 최대값 판정에서 뺀다
//! - 최대값 · 건수는 [`WatchdogStats`] 로 보관 (상태 표시줄 · 검증 보고서)

use std::time::{Duration, Instant};

/// UI 스레드 단일 작업 기준 (`UI_WARN_THRESHOLD`, NFR-03).
pub const UI_WARN_THRESHOLD: Duration = Duration::from_millis(50);

/// 심장 박동 타이머 간격 (메시지 처리 중에만 켬). 시스템 타이머 단위 (약 15.6ms) 마다 오도록 짧게 둔다.
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(15);

/// 판정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// 기준 이내 (또는 바깥 처리 안에 중첩된 처리).
    Normal,
    /// 기준 초과 (NFR-03 위반 후보, Warn 로그).
    Slow {
        /// 메시지 번호.
        message: u32,
        /// 막힌 시간 (증거 사이 가장 긴 간격).
        busy: Duration,
        /// 처리 전체 시간 (모달 루프 대기 포함).
        total: Duration,
    },
    /// 셸 컨텍스트 메뉴 구간 (NFR-03 예외, 따로 기록).
    Menu {
        /// 메시지 번호.
        message: u32,
        /// 막힌 시간.
        busy: Duration,
        /// 처리 전체 시간.
        total: Duration,
    },
}

/// 누적 값.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WatchdogStats {
    /// 판정한 메시지 수.
    pub dispatches: u64,
    /// 메뉴 예외를 뺀 최대 막힌 시간.
    pub max_busy: Duration,
    /// 그 메시지 번호.
    pub max_message: u32,
    /// 기준 초과 수.
    pub warnings: u64,
    /// 메뉴 예외 구간 최대 막힌 시간.
    pub menu_max: Duration,
    /// 메뉴 예외 구간 수.
    pub menus: u64,
    /// 모달 루프가 돈 처리 수 (심장 박동을 받은 처리).
    pub modal: u64,
}

#[derive(Debug, Clone, Copy)]
struct Segment {
    message: u32,
    start: Instant,
    last_evidence: Instant,
    max_gap: Duration,
    heartbeats: u64,
    menu: bool,
    discarded: bool,
}

/// 감시기 (UI 스레드 전용).
#[derive(Debug, Clone)]
pub struct Watchdog {
    threshold: Duration,
    current: Option<Segment>,
    nested: u32,
    stats: WatchdogStats,
    /// 마지막으로 판정한 바깥 처리의 메시지 번호 · 막힌 시간 (메뉴 예외 · 버린 처리는 `None`, LC-20 측정용).
    last: Option<(u32, Duration)>,
}

impl Default for Watchdog {
    fn default() -> Self {
        Self::new(UI_WARN_THRESHOLD)
    }
}

impl Watchdog {
    /// 기준 `threshold` 로 만든다.
    pub fn new(threshold: Duration) -> Self {
        Self {
            threshold,
            current: None,
            nested: 0,
            stats: WatchdogStats::default(),
            last: None,
        }
    }

    /// 판정 기준.
    pub fn threshold(&self) -> Duration {
        self.threshold
    }

    /// 메시지 처리 시작. 이미 처리 중이면 (중첩된 루프) 바깥 처리가 함께 잰다.
    pub fn begin(&mut self, message: u32, now: Instant) {
        if self.current.is_some() {
            self.nested += 1;
            return;
        }
        self.current = Some(Segment {
            message,
            start: now,
            last_evidence: now,
            max_gap: Duration::ZERO,
            heartbeats: 0,
            menu: false,
            discarded: false,
        });
    }

    /// 처리 중인지.
    pub fn is_active(&self) -> bool {
        self.current.is_some()
    }

    /// 심장 박동 (처리 중에 모달 루프가 메시지를 꺼내고 있다는 증거).
    pub fn heartbeat(&mut self, now: Instant) {
        if let Some(segment) = self.current.as_mut() {
            let gap = now.saturating_duration_since(segment.last_evidence);
            segment.max_gap = segment.max_gap.max(gap);
            segment.last_evidence = segment.last_evidence.max(now);
            segment.heartbeats += 1;
        }
    }

    /// 지금 처리 안에 셸 컨텍스트 메뉴 생성 · 실행이 있음 (NFR-03 예외).
    pub fn mark_menu(&mut self) {
        if let Some(segment) = self.current.as_mut() {
            segment.menu = true;
        }
    }

    /// 지금 처리는 판정하지 않는다 (창을 닫으며 셸 컨트롤을 정리하는 처리 등, 사용자가 기다리는 화면 작업이
    /// 아님). 건수만 센다.
    pub fn discard(&mut self) {
        if let Some(segment) = self.current.as_mut() {
            segment.discarded = true;
        }
    }

    /// 메시지 처리 끝 → 판정.
    pub fn end(&mut self, now: Instant) -> Verdict {
        if self.nested > 0 {
            self.nested -= 1;
            return Verdict::Normal;
        }
        let Some(segment) = self.current.take() else {
            return Verdict::Normal;
        };
        self.last = None;
        let total = now.saturating_duration_since(segment.start);
        let busy = segment
            .max_gap
            .max(now.saturating_duration_since(segment.last_evidence));
        let stats = &mut self.stats;
        stats.dispatches += 1;
        if segment.heartbeats > 0 {
            stats.modal += 1;
        }
        if segment.discarded {
            return Verdict::Normal;
        }
        if segment.menu {
            stats.menus += 1;
            stats.menu_max = stats.menu_max.max(busy);
            return if busy > self.threshold {
                Verdict::Menu {
                    message: segment.message,
                    busy,
                    total,
                }
            } else {
                Verdict::Normal
            };
        }
        self.last = Some((segment.message, busy));
        if busy > stats.max_busy {
            stats.max_busy = busy;
            stats.max_message = segment.message;
        }
        if busy > self.threshold {
            stats.warnings += 1;
            Verdict::Slow {
                message: segment.message,
                busy,
                total,
            }
        } else {
            Verdict::Normal
        }
    }

    /// 누적 값.
    pub fn stats(&self) -> WatchdogStats {
        self.stats
    }

    /// 마지막으로 판정한 바깥 처리 (메시지 번호, 막힌 시간). 메뉴 예외 · 버린 처리 뒤에는 `None` (LC-20 측정
    /// 모드가 시나리오 동안의 최대값을 따로 모을 때 쓴다).
    pub fn last_busy(&self) -> Option<(u32, Duration)> {
        self.last
    }
}
