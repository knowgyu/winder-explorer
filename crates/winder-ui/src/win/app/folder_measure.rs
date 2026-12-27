//! 폴더 측정 연결점 (U2 LC-20 FolderMetrics, 계획 N23 · N26).
//!
//! `--measure-folder` 때만 winder-app 이 [`FolderObserver`] 를 주 창 설정에 넣는다
//! ([`super::MainWindowConfig::folder_observer`]). 관찰자가 없으면 모든 연결점은 스레드 지역 값 1개만 보고
//! 돌아간다 (정상 실행에는 타이머 · 기록 없음). 관찰자가 있으면:
//!
//! - 측정 지점 (LC-20, [`FolderPoint`]): 이동 호출 (`Effect::Navigate`) · 이동 완료 · 열거 끝 (`EnumDone`) ·
//!   필터 적용 (`Effect::ApplyFilter` 뒤 보기 채우기 시작) · 완성 목록 표시. 지점에서는 시각만 쌓고, 다음 관찰 때 차례로 넘긴다
//!   (관찰자가 지점 안에서 화면을 건드리지 않게)
//! - 관찰 ([`FolderObserver::tick`]): 메시지 1건 처리마다 + 측정 중에만 켜는 5ms 타이머 (`MEASURE_POLL`).
//!   관찰자는 [`FolderDriver`] 로 상태 (항목 수 · 그릴 창 남음 · UI 단일 작업 최대) 를 읽고 입력을 흉내 낸다
//!   (주소 제출 · 필터 입력 · 주소 편집 입력 · 끝까지 스크롤). 흉내 낸 입력의 처리 시간도 UI 최대값에 넣는다
//! - UI 단일 작업 최대 (`ui_max`): LC-06 감시기의 메시지별 막힌 시간을 시나리오 동안만 따로 모은다
//! - 보기 필터 판정 (N26): 판정 콜백이 불린 스레드 (UI · 그 밖) 별 호출 수 · 시간 ([`take_filter_stats`])

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use winder_core::state::Command;
use windows::Win32::UI::WindowsAndMessaging::{
    GetQueueStatus, KillTimer, MSG, QS_PAINT, SetTimer, WM_TIMER,
};

use super::super::address::set_edit_text;
use super::{Inner, UiHandle, dispatch, input_header};

/// 측정 관찰 타이머 (주 창, 측정 중에만). 다른 주 창 타이머와 겹치지 않는 번호.
const TIMER_MEASURE: usize = 0x5801;
/// 관찰 주기 (설계 `MEASURE_POLL`). 시스템 타이머 단위 (약 15.6ms) 보다 짧아 단위마다 온다.
const MEASURE_POLL_MS: u32 = 5;

/// LC-20 측정 지점.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderPoint {
    /// `Effect::Navigate` 로 기본 보기 이동을 호출함 (`nav_call`).
    NavCall,
    /// 기본 보기 이동 완료 이벤트 (`nav_complete`, 콜백 시각).
    NavComplete,
    /// 폴더 보기 열거 끝 (`EnumDone`, 콜백 시각).
    EnumDone,
    /// 이 필터 문자열로 보기를 채우기 시작함 (`filter_applied`). 빠르게 입력하면 앞 글자의 적용이 마지막 입력 뒤에
    /// 올 수 있어 어느 필터인지 함께 보낸다.
    FilterApplied(std::sync::Arc<str>),
    /// 주소창 완성 목록이 후보와 함께 보임 (`completion_shown`).
    CompletionShown,
}

/// 측정 관찰자 (UI 스레드에서만 불림).
pub trait FolderObserver {
    /// 측정 지점 (`at` = 지점 시각). 기록만 한다.
    fn point(&mut self, point: FolderPoint, at: Instant);
    /// 관찰 (메시지 1건 처리 뒤 · 측정 타이머). 상태를 읽고 입력을 흉내 낼 수 있다.
    fn tick(&mut self, ui: &FolderDriver<'_>);
}

/// 관찰자가 쓰는 주 창 조작 · 조회 (활성 pane 기준, UI 스레드).
pub struct FolderDriver<'a> {
    inner: &'a Inner,
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TIMER_ON: Cell<bool> = const { Cell::new(false) };
    static UI_MAX: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static OBSERVER: RefCell<Option<Box<dyn FolderObserver>>> = const { RefCell::new(None) };
    static POINTS: RefCell<Vec<(FolderPoint, Instant)>> = const { RefCell::new(Vec::new()) };
    static UI_THREAD: Cell<bool> = const { Cell::new(false) };
}

/// 관찰자 설치 (주 창 만들기, UI 스레드). `None` = 측정 안 함 (연결점 모두 꺼짐).
pub(super) fn install(observer: Option<Box<dyn FolderObserver>>) {
    let Some(observer) = observer else {
        return;
    };
    let _ = OBSERVER.try_with(|slot| *slot.borrow_mut() = Some(observer));
    let _ = UI_THREAD.try_with(|ui| ui.set(true));
    let _ = ACTIVE.try_with(|active| active.set(true));
    FILTER_MEASURE.store(true, Ordering::SeqCst);
}

fn active() -> bool {
    ACTIVE.try_with(Cell::get).unwrap_or(false)
}

/// 측정 지점 (지금 시각).
pub(crate) fn point(point: FolderPoint) {
    if active() {
        point_at(point, Instant::now());
    }
}

/// 측정 지점 (콜백 시각 `at`).
pub(crate) fn point_at(point: FolderPoint, at: Instant) {
    if active() {
        let _ = POINTS.try_with(|points| points.borrow_mut().push((point, at)));
    }
}

/// 메시지 루프가 꺼낸 측정 타이머인지 (그렇다면 관찰만 하고 보통 처리 · 감시는 건너뜀).
pub(super) fn is_measure_timer(inner: &Inner, msg: &MSG) -> bool {
    msg.message == WM_TIMER && msg.wParam.0 == TIMER_MEASURE && msg.hwnd == inner.hwnd.get()
}

/// 메시지 1건 처리 뒤 (또는 측정 타이머): UI 최대값 갱신 → 쌓인 지점 전달 → 관찰.
pub(super) fn after_message(inner: &Inner) {
    if !active() {
        return;
    }
    if let Ok(watchdog) = inner.watchdog.try_borrow()
        && let Some((_, busy)) = watchdog.last_busy()
    {
        note_busy(busy);
    }
    if !TIMER_ON.with(Cell::get) {
        TIMER_ON.with(|on| on.set(true));
        // SAFETY: 우리 주 창의 반복 관찰 타이머 (측정 중에만, `stop` 이 끈다).
        unsafe { SetTimer(Some(inner.hwnd.get()), TIMER_MEASURE, MEASURE_POLL_MS, None) };
    }
    // 관찰자가 다시 들어와도 빌림이 겹치지 않게 꺼냈다 돌려놓는다.
    let Some(mut observer) = OBSERVER.with(|slot| slot.borrow_mut().take()) else {
        return;
    };
    let points = POINTS.with(|points| std::mem::take(&mut *points.borrow_mut()));
    for (point, at) in points {
        observer.point(point, at);
    }
    if active() {
        observer.tick(&FolderDriver { inner });
    }
    OBSERVER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = Some(observer);
        }
    });
}

fn note_busy(busy: Duration) {
    UI_MAX.with(|max| max.set(max.get().max(busy)));
}

impl FolderDriver<'_> {
    /// 첫 폴더 표시 완료 (시작 `ready`) 를 지났는지.
    pub fn ready(&self) -> bool {
        self.inner
            .startup
            .try_borrow()
            .is_ok_and(|progress| progress.ready_seen)
    }

    /// 드라이브 종류 표에 `letter` 가 있는지 (자동 완성은 아는 로컬 드라이브에서만 동작, LC-22).
    pub fn drive_known(&self, letter: char) -> bool {
        self.inner
            .state
            .try_borrow()
            .is_ok_and(|state| state.drives.is_known(letter))
    }

    /// 활성 pane 기본 보기 항목 수 (보기가 아직 없으면 `None`).
    pub fn items(&self) -> Option<i32> {
        let pane = self.inner.active();
        self.inner.browser(pane).and_then(|b| b.item_count())
    }

    /// 이 스레드 큐에 그릴 창이 남아 있는지 (`QS_PAINT`, U1 "항목 그리기 끝" 방식).
    pub fn paint_pending(&self) -> bool {
        // SAFETY: 이 스레드 큐 상태 조회 (상위 16비트 = 큐에 있는 종류).
        let status = unsafe { GetQueueStatus(QS_PAINT) };
        (status >> 16) & QS_PAINT.0 != 0
    }

    /// [`Self::reset_ui_max`] 뒤 UI 단일 작업 최대 (LC-06 막힌 시간 + 흉내 낸 입력 처리 시간).
    pub fn ui_max(&self) -> Duration {
        UI_MAX.with(Cell::get)
    }

    /// UI 단일 작업 최대를 0 으로 (시나리오 시작).
    pub fn reset_ui_max(&self) {
        UI_MAX.with(|max| max.set(Duration::ZERO));
    }

    /// 주소 제출 (`AddressSubmitted`: 작업 스레드 해석 → 이동, 사용자가 주소창에 Enter 한 것과 같음).
    pub fn open(&self, path: &str) {
        let pane = self.inner.active();
        timed(|| dispatch(self.inner, Command::AddressSubmitted(pane, path.to_owned())));
    }

    /// 검색창 입력을 `text` 로 바꿈 (글자 1개 입력과 같음: `EN_CHANGE` → 150ms 뒤 `FilterChanged`).
    pub fn type_filter(&self, text: &str) -> bool {
        let Some(header) = input_header(self.inner, self.inner.active()) else {
            return false;
        };
        timed(|| set_edit_text(header.search.edit, text, false));
        true
    }

    /// 주소창 편집 시작 (Ctrl+L 과 같음, `text` 전체 선택, 입력 변경 아님).
    pub fn begin_address_edit(&self, text: &str) -> bool {
        let Some(header) = input_header(self.inner, self.inner.active()) else {
            return false;
        };
        timed(|| header.address.begin_edit(self.inner, Some(text.to_owned())));
        true
    }

    /// 편집 중인 주소창 입력을 `text` 로 바꿈 (`EN_CHANGE` → 100ms 뒤 `AddressEditChanged`).
    pub fn type_address(&self, text: &str) -> bool {
        let Some(header) = input_header(self.inner, self.inner.active()) else {
            return false;
        };
        if !header.address.is_editing() {
            return false;
        }
        timed(|| set_edit_text(header.address.edit, text, false));
        true
    }

    /// 활성 pane 기본 보기의 마지막 항목이 보이게 스크롤 (선택은 바꾸지 않음).
    pub fn scroll_to_end(&self) -> bool {
        let pane = self.inner.active();
        let Some(browser) = self.inner.browser(pane) else {
            return false;
        };
        timed(|| browser.scroll_to_end())
    }

    /// 다른 스레드용 손잡이 (기록 · 창 닫기).
    pub fn handle(&self) -> UiHandle {
        self.inner.ui_handle()
    }

    /// 측정 끝: 관찰 타이머 · 연결점 · 필터 판정 기록을 끈다 (관찰자는 더 불리지 않음).
    pub fn stop(&self) {
        let _ = ACTIVE.try_with(|active| active.set(false));
        FILTER_MEASURE.store(false, Ordering::SeqCst);
        if TIMER_ON.with(|on| on.replace(false)) {
            // SAFETY: 위에서 켠 우리 주 창의 관찰 타이머를 끈다.
            let _ = unsafe { KillTimer(Some(self.inner.hwnd.get()), TIMER_MEASURE) };
        }
    }
}

/// 흉내 낸 입력 처리 시간을 UI 최대값에 넣는다 (메시지 처리 밖에서 하므로 감시기가 재지 않음).
fn timed<T>(f: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let value = f();
    note_busy(started.elapsed());
    value
}

// ---------- 보기 필터 판정 기록 (N26) ----------

static FILTER_MEASURE: AtomicBool = AtomicBool::new(false);
static FILTER_UI_CALLS: AtomicU64 = AtomicU64::new(0);
static FILTER_UI_NANOS: AtomicU64 = AtomicU64::new(0);
static FILTER_OTHER_CALLS: AtomicU64 = AtomicU64::new(0);
static FILTER_OTHER_NANOS: AtomicU64 = AtomicU64::new(0);

/// 보기 필터 판정 콜백 (`IFolderFilter::ShouldShow`) 호출 기록 ([`take_filter_stats`] 이후 누적).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilterStats {
    /// UI 스레드에서 불린 수.
    pub ui_calls: u64,
    /// UI 스레드에서 쓴 시간 합.
    pub ui_time: Duration,
    /// 그 밖의 스레드 (셸 열거 스레드 등) 에서 불린 수.
    pub other_calls: u64,
    /// 그 밖의 스레드에서 쓴 시간 합.
    pub other_time: Duration,
}

impl std::ops::Add for FilterStats {
    type Output = Self;

    /// 두 기록의 합.
    fn add(self, other: Self) -> Self {
        Self {
            ui_calls: self.ui_calls + other.ui_calls,
            ui_time: self.ui_time + other.ui_time,
            other_calls: self.other_calls + other.other_calls,
            other_time: self.other_time + other.other_time,
        }
    }
}

/// 판정 콜백 시작 (측정 중이 아니면 `None`, 비용 = 원자 읽기 1회).
pub(crate) fn filter_call_start() -> Option<Instant> {
    FILTER_MEASURE.load(Ordering::Relaxed).then(Instant::now)
}

/// 판정 콜백 끝 (`started` = [`filter_call_start`] 값).
pub(crate) fn filter_call_end(started: Instant) {
    let nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    let on_ui = UI_THREAD.try_with(Cell::get).unwrap_or(false);
    let (calls, total) = if on_ui {
        (&FILTER_UI_CALLS, &FILTER_UI_NANOS)
    } else {
        (&FILTER_OTHER_CALLS, &FILTER_OTHER_NANOS)
    };
    calls.fetch_add(1, Ordering::Relaxed);
    total.fetch_add(nanos, Ordering::Relaxed);
}

/// 지금까지의 판정 기록을 꺼내고 0 으로 (아무 스레드).
pub fn take_filter_stats() -> FilterStats {
    let take = |value: &AtomicU64| value.swap(0, Ordering::Relaxed);
    FilterStats {
        ui_calls: take(&FILTER_UI_CALLS),
        ui_time: Duration::from_nanos(take(&FILTER_UI_NANOS)),
        other_calls: take(&FILTER_OTHER_CALLS),
        other_time: Duration::from_nanos(take(&FILTER_OTHER_NANOS)),
    }
}
