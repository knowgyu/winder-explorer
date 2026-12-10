//! 조작 측정 연결점 (U3 LC-33 OpsMetrics, 트랙 D, 계획 Step O19 · O20).
//!
//! 계획 Step O12 (C0) 가 주 창 (`win/app.rs`) 의 연결 줄과 이 파일의 함수 시그니처를 고정했다. 트랙 D 는
//! `win/app.rs` 를 고치지 않고 이 파일 (과 소유 파일 `win/probe.rs` · `crates/winder-app/**`) 만 채운다. `lib.rs`
//! 는 이 모듈 전체 (`winder_ui::ops_measure`) 와 [`OpsObserver`] 를 다시 내보내므로 새 공개 항목은 `lib.rs`
//! 수정 없이 winder-app 에서 보인다.
//!
//! `--measure-ops` 때만 winder-app 이 [`OpsObserver`] 를 주 창 설정 (`MainWindowConfig::ops_observer`) 에
//! 넣는다. 관찰자가 없으면 측정 연결점은 스레드 지역 값 1개만 보고 돌아간다 (U2 `folder_measure` 와 같은 구조,
//! LC-20 공유). 관찰자가 있으면:
//!
//! - 측정 지점 ([`OpsPoint`]): 조작 제출 (`Effect::SubmitTask(Op)`) · 조작 결과 (`TaskFinished(Op)`) · 닫기
//!   요청 (`CloseRequested`) · 클립보드 구간 (`clip_set` · `clip_notify`). 지점에서는 시각만 쌓고 다음 관찰 때
//!   차례로 넘긴다 (관찰자가 지점 안에서 화면을 건드리지 않게)
//! - 관찰 ([`OpsObserver::tick`]): 메시지 1건 처리마다 + 측정 중에만 켜는 5ms 타이머. 관찰자는 [`OpsDriver`]
//!   로 상태 (이동 · 항목 수 · 선택 수 · 진행 중 조작 · 셸 참조 · 조작 스레드 수 · 진행률 창) 를 읽고 입력을
//!   흉내 낸다 (주소 제출 · 항목 선택 · 명령 모음 버튼 · 기본 보기 Ctrl+C / Ctrl+V · 복사 제출 · breadcrumb
//!   드래그 · Ctrl+W). 흉내 낸 입력의 처리 시간도 UI 최대값 (`ui_max`) 에 넣는다
//! - UI 단일 작업 최대 (`ui_max`): LC-06 감시기의 메시지별 막힌 시간을 측정 구간 동안만 따로 모은다
//!
//! debug 검증 메뉴 (Step O20) 용: 오류 경계 안 주입 지점 ([`fault`], [`arm_fault`]) 과 검증 작업 스레드가 UI
//! 스레드에 드롭 대상 확인을 맡기는 요청 ([`debug_drag`]), 클립보드 변경 알림 게시 ([`post_clipboard_update`]).
//!
//! C0 연결 위치:
//!
//! | 함수 | 연결 위치 | 쓰는 측정 지점 (LC-33) |
//! | --- | --- | --- |
//! | [`install`] | 주 창 만들기 (`folder_measure::install` 다음) | - |
//! | [`is_measure_timer`] · [`after_message`] | 메시지 1건 처리 뒤 · 측정 타이머 (`process`), 모달 루프 안 `WM_TIMER` (`on_timer`) | `ui_max`, `last_op_end` (상태 관찰), `pws` |
//! | [`command`] | `dispatch` 에서 `reduce` 직전 | `op_done` (`TaskFinished(Op)`), `close_req` (`CloseRequested`) |
//! | [`effect`] | `execute` 에서 효과 실행 직전 | `op_submit` (`SubmitTask(Op)`), 이동 호출 수 |
//! | [`span`] | `Effect::SetClipboard` · `WM_CLIPBOARDUPDATE` 처리 앞뒤 | `clip_set`, `clip_notify` |
//! | [`fault`] | 오류 경계 안 주입 지점 (debug, Step O20) | - |
//! | [`fill_snapshot`] | `publish_snapshot` 끝 (검증 실행기용 상태 요약) | - |
//! | [`teardown`] | 창을 닫는 정리 | 마지막 CSV 줄 (`closewait`, 관찰자 [`OpsObserver::teardown`]) |
//!
//! 조작 스레드 수 (`op_threads`) = `TaskRunner` 의 `RunnerStats::file_ops_running` (`Inner::runner`), 진행률
//! 창 (`progress_shown`) = 이 프로세스의 보이는 `OperationStatusWindow` 창 (조작 스레드가 만듦).

use std::cell::{Cell, RefCell};
#[cfg(debug_assertions)]
use std::ffi::c_void;
use std::time::{Duration, Instant};

use winder_core::fileop::{FileOpKind, FileOpRequest, OpOrigin, Surface, command_states};
use winder_core::state::{CloseState, Command, Effect};
use winder_core::task::{ItemId, Location, TaskKey};
use winder_shell::clipboard::create_data_object;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, SetKeyboardState, VK_CONTROL, VK_LCONTROL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowExW, GetDlgCtrlID, GetWindowThreadProcessId, IsWindowVisible,
    KillTimer, MSG, SendMessageW, SetTimer, WM_COMMAND, WM_KEYDOWN, WM_TIMER,
};
use windows::core::{BOOL, w};

use super::super::probe::UiSnapshot;
use super::{Inner, UiHandle, dispatch, ops, shell_ui};
use crate::ids::{IDC_TOOLBAR_COPY, IDC_TOOLBAR_CUT, IDC_TOOLBAR_PASTE, TIMER_OPS_MEASURE};

/// 관찰 주기 (LC-20 `MEASURE_POLL` 과 같음). 시스템 타이머 단위 (약 15.6ms) 보다 짧아 단위마다 온다.
const MEASURE_POLL_MS: u32 = 5;

/// 창당 D 상태 (`Inner::ops_measure`, UI 스레드 전용). 관찰자 · 측정 값은 `folder_measure` 처럼 스레드 지역
/// 값에 둔다 (관찰자가 연결점 안에서 다시 불려도 빌림이 겹치지 않게).
#[derive(Debug, Default)]
pub(crate) struct OpsMeasureUi {}

/// 시간 구간 측정 지점 ([`span`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsSpan {
    /// 복사 · 잘라내기 처리 (`Effect::SetClipboard`) UI 스레드 시간 (`clip_set`, NFR-03 클립보드).
    ClipSet,
    /// 클립보드 변경 알림 (`WM_CLIPBOARDUPDATE`) 처리 시간 (`clip_notify`, NFR-03 클립보드).
    ClipNotify,
}

/// 오류 경계 안 패닉 주입 지점 ([`fault`], debug, Step O20). 셸 쪽 지점 (진행 알림 · 드롭 대상) 은
/// `winder_shell::probe::OpPanicSite`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsFault {
    /// 클립보드 변경 알림 처리 (C0 가 `win/app.rs` 의 경계 안에서 부름).
    ClipboardNotify,
    /// Winder 화면 메뉴 처리 (트랙 C2 가 `column.rs` 메뉴 경계 안에서 `super::app::ops_measure::fault` 로 부름).
    SurfaceMenu,
}

impl OpsFault {
    /// 주입 지점 전체 (순서 = 검증 순서).
    pub const ALL: [OpsFault; 2] = [OpsFault::ClipboardNotify, OpsFault::SurfaceMenu];

    /// 경계 이름 (로그 · 보고서).
    pub fn name(self) -> &'static str {
        match self {
            OpsFault::ClipboardNotify => "WM_CLIPBOARDUPDATE",
            OpsFault::SurfaceMenu => "SurfaceMenu",
        }
    }

    /// 패닉 문구 (로그에서 이 지점의 줄을 찾는 표시, `winder_shell::probe::OpPanicSite::marker` 와 같은 꼴).
    #[cfg(debug_assertions)]
    pub fn marker(self) -> String {
        format!("{} ({},", winder_shell::probe::PANIC_MARKER, self.name())
    }

    /// 슬롯 번호 (0 = 없음).
    #[cfg(debug_assertions)]
    pub(crate) fn slot(self) -> u8 {
        self as u8 + 1
    }
}

/// 측정 지점 (LC-33). 지점 시각은 [`OpsObserver::point`] 의 `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsPoint {
    /// Winder 조작 제출 (`Effect::SubmitTask(TaskKey::Op(n))`, `op_submit`).
    OpSubmitted(u64),
    /// Winder 조작 결과 도착 (`TaskFinished(TaskKey::Op(n))`, `op_done`).
    OpFinished(u64),
    /// 창 닫기 요청 (`CloseRequested` = Ctrl+W, `close_req`).
    CloseRequested,
    /// 시간 구간 (`clip_set` · `clip_notify`): 처리에 걸린 시간.
    Span(OpsSpan, Duration),
}

/// 조작 측정 관찰자 (UI 스레드에서만 불림).
pub trait OpsObserver {
    /// 측정 지점 (`at` = 지점 시각). 기록만 한다.
    fn point(&mut self, point: OpsPoint, at: Instant);
    /// 관찰 (메시지 1건 처리 뒤 · 측정 타이머). 상태를 읽고 입력을 흉내 낼 수 있다.
    fn tick(&mut self, ui: &OpsDriver<'_>);
    /// 창을 닫는 정리 (`teardown`, 프로세스 종료 전 마지막 기회). 기록 쓰기가 남았으면 끝날 때까지 기다린다.
    fn teardown(&mut self) {}
}

/// 명령 모음 파일 조작 버튼 (측정이 누르는 것).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsButton {
    /// 잘라내기.
    Cut,
    /// 복사.
    Copy,
    /// 붙여넣기.
    Paste,
}

impl OpsButton {
    fn id(self) -> u16 {
        match self {
            OpsButton::Cut => IDC_TOOLBAR_CUT,
            OpsButton::Copy => IDC_TOOLBAR_COPY,
            OpsButton::Paste => IDC_TOOLBAR_PASTE,
        }
    }
}

/// 기본 보기 단축키 (측정 `--measure-via paste`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewShortcut {
    /// Ctrl+C.
    Copy,
    /// Ctrl+V.
    Paste,
}

impl ViewShortcut {
    fn key(self) -> u16 {
        match self {
            ViewShortcut::Copy => u16::from(b'C'),
            ViewShortcut::Paste => u16::from(b'V'),
        }
    }

    /// 같은 가속키가 내는 폴더 보기 명령 (`FCIDM_SHVIEW_COPY` · `FCIDM_SHVIEW_PASTE`).
    fn view_command(self) -> usize {
        match self {
            ViewShortcut::Copy => 0x7019,
            ViewShortcut::Paste => 0x701A,
        }
    }
}

/// 기본 보기 단축키를 처리한 경로.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPath {
    /// Winder 가 메시지 루프 번역 전 단계에서 처리 (기본 보기 Ctrl+V = Winder 붙여넣기, 결함 D-1).
    Winder,
    /// 보기 가속키 처리 (Ctrl 을 누른 키 상태로 `TranslateAcceleratorIO`, 실제 키 입력과 같은 S3 경로).
    Accelerator,
    /// 가속키를 받지 않아 같은 보기 명령 (`WM_COMMAND`) 을 보냄.
    ViewCommand,
    /// 보기가 없음.
    NoView,
}

/// 진행 중 조작 요약 (활성 창 기준).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpsCount {
    /// 진행 중 Winder 조작 수 (`ActiveOps::winder`).
    pub winder: usize,
    /// 셸 프로세스 참조 수 (`ActiveOps::shell_refs`).
    pub shell_refs: u32,
    /// 닫는 중 (`CloseState::Closing`, 창 숨김 · 작업 끝 대기).
    pub closing: bool,
}

impl OpsCount {
    /// Winder 조작도 셸 참조도 없음.
    pub fn idle(&self) -> bool {
        self.winder == 0 && self.shell_refs == 0
    }
}

/// 관찰자가 쓰는 주 창 조작 · 조회 (활성 pane 기준, UI 스레드). 트랙 C1 · C2 함수 (`ops::on_command_button` ·
/// `ops::select_items` · `shell_ui::drop_probe`) 를 부른다.
pub struct OpsDriver<'a> {
    inner: &'a Inner,
}

/// 드래그 흉내 1회 (UI 스레드 전용).
struct DragSession {
    target: IDropTarget,
    data: IDataObject,
    points: Vec<POINT>,
    entered: bool,
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TIMER_ON: Cell<bool> = const { Cell::new(false) };
    static UI_MAX: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static NAV_CALLS: Cell<u64> = const { Cell::new(0) };
    static OBSERVER: RefCell<Option<Box<dyn OpsObserver>>> = const { RefCell::new(None) };
    static POINTS: RefCell<Vec<(OpsPoint, Instant)>> = const { RefCell::new(Vec::new()) };
    static DRAG: RefCell<Option<DragSession>> = const { RefCell::new(None) };
}

/// 관찰자 설치 (주 창 만들기, UI 스레드). `None` = 측정 안 함 (연결점 모두 꺼짐).
pub(super) fn install(observer: Option<Box<dyn OpsObserver>>) {
    let Some(observer) = observer else {
        return;
    };
    let _ = OBSERVER.try_with(|slot| *slot.borrow_mut() = Some(observer));
    let _ = ACTIVE.try_with(|active| active.set(true));
}

fn active() -> bool {
    ACTIVE.try_with(Cell::get).unwrap_or(false)
}

fn push_point(point: OpsPoint, at: Instant) {
    let _ = POINTS.try_with(|points| points.borrow_mut().push((point, at)));
}

/// 메시지 루프가 꺼낸 측정 타이머 ([`TIMER_OPS_MEASURE`]) 인지. 그렇다면 `process` 는 [`after_message`] 만
/// 부르고 보통 처리 · 감시를 건너뛴다.
pub(super) fn is_measure_timer(inner: &Inner, msg: &MSG) -> bool {
    msg.message == WM_TIMER && msg.wParam.0 == TIMER_OPS_MEASURE && msg.hwnd == inner.hwnd.get()
}

/// 메시지 1건 처리 뒤 (또는 측정 타이머, 모달 루프 안에서 창 프로시저로 온 측정 타이머): UI 최대값 갱신 →
/// 쌓인 지점 전달 → 관찰. 측정 중이 아니면 바로 돌아감 (debug 는 검증 요청 확인 1회 더).
pub(super) fn after_message(inner: &Inner) {
    #[cfg(debug_assertions)]
    debug::serve(inner);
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
        // SAFETY: 우리 주 창의 반복 관찰 타이머 (측정 중에만, `stop` · `teardown` 이 끈다).
        unsafe {
            SetTimer(
                Some(inner.hwnd.get()),
                TIMER_OPS_MEASURE,
                MEASURE_POLL_MS,
                None,
            )
        };
    }
    // 관찰자가 다시 들어와도 빌림이 겹치지 않게 꺼냈다 돌려놓는다 (모달 루프 안 측정 타이머 = 건너뜀).
    let Some(mut observer) = OBSERVER.with(|slot| slot.borrow_mut().take()) else {
        return;
    };
    let points = POINTS.with(|points| std::mem::take(&mut *points.borrow_mut()));
    for (point, at) in points {
        observer.point(point, at);
    }
    if active() {
        observer.tick(&OpsDriver { inner });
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

/// 흉내 낸 입력 처리 시간을 UI 최대값에 넣는다 (메시지 처리 밖에서 하므로 감시기가 재지 않음).
fn timed<T>(f: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let value = f();
    note_busy(started.elapsed());
    value
}

/// 명령 1건을 `reduce` 에 넣기 직전 (보기만 함, 측정 중이 아니면 바로 돌아감).
pub(super) fn command(inner: &Inner, command: &Command) {
    let _ = inner;
    if !active() {
        return;
    }
    match command {
        Command::TaskFinished(TaskKey::Op(n), _, _) => {
            push_point(OpsPoint::OpFinished(*n), Instant::now());
        }
        Command::CloseRequested => push_point(OpsPoint::CloseRequested, Instant::now()),
        _ => {}
    }
}

/// 효과 1건을 실행하기 직전 (보기만 함, 측정 중이 아니면 바로 돌아감).
pub(super) fn effect(inner: &Inner, effect: &Effect) {
    let _ = inner;
    if !active() {
        return;
    }
    match effect {
        Effect::SubmitTask(spec) => {
            if let TaskKey::Op(n) = spec.key {
                push_point(OpsPoint::OpSubmitted(n), Instant::now());
            }
        }
        Effect::Navigate(..) => NAV_CALLS.with(|calls| calls.set(calls.get() + 1)),
        _ => {}
    }
}

/// 시간 구간 끝 (`started` = 구간 시작 시각, 측정 중이 아니면 바로 돌아감).
pub(super) fn span(span: OpsSpan, started: Instant) {
    if active() {
        let now = Instant::now();
        push_point(
            OpsPoint::Span(span, now.saturating_duration_since(started)),
            now,
        );
    }
}

/// 패닉 주입 지점 (debug 검증 메뉴, Step O20): `site` 가 걸려 있으면 1회 패닉 (release = 빈 함수). 오류 경계
/// (`catch_panic` · `guard`) 안에서만 부른다. 거는 쪽 = [`arm_fault`] (검증 실행기).
#[cfg_attr(debug_assertions, track_caller)]
pub(crate) fn fault(site: OpsFault) {
    #[cfg(debug_assertions)]
    super::super::probe::fire_fault(site);
    #[cfg(not(debug_assertions))]
    let _ = site;
}

/// `site` 에 의도적 패닉 1회를 건다 (debug, 이전에 걸어 둔 [`OpsFault`] 는 풀림). 셸 쪽 지점과 슬롯이 따로라
/// `winder_shell::probe::disarm_panic` 으로는 풀리지 않는다 ([`disarm_fault`]).
#[cfg(debug_assertions)]
pub fn arm_fault(site: OpsFault) {
    super::super::probe::arm_fault(site);
}

/// 걸어 둔 [`OpsFault`] 를 푼다 (debug). 아직 걸려 있었으면 (= 그 지점이 불리지 않음) `true`.
#[cfg(debug_assertions)]
pub fn disarm_fault() -> bool {
    super::super::probe::disarm_fault()
}

/// 검증 실행기용 상태 요약 채우기 (`publish_snapshot` 끝): U3 항목 (진행 중 조작 수 · 셸 참조 수 · 닫는 중 ·
/// 클립보드 파일 형식 · 조작 스레드 수).
pub(super) fn fill_snapshot(inner: &Inner, snapshot: &mut UiSnapshot) {
    if let Ok(state) = inner.state.try_borrow() {
        snapshot.ops_running = state.ops.winder.len();
        snapshot.shell_refs = state.ops.shell_refs;
        snapshot.closing = state.close == CloseState::Closing;
        snapshot.clipboard_has_files = state.clipboard.has_files;
    }
    snapshot.op_threads = op_threads(inner);
}

fn op_threads(inner: &Inner) -> usize {
    inner
        .runner
        .try_borrow()
        .ok()
        .and_then(|runner| runner.as_ref().map(|r| r.stats().file_ops_running))
        .unwrap_or(0)
}

/// 창을 닫는 정리 (`teardown`): 측정 타이머 끄기, 끝나지 않은 드래그 떠남, 관찰자 정리 (`closewait` 기록 쓰기
/// 대기), 창당 상태 비우기.
pub(super) fn teardown(inner: &Inner) {
    if TIMER_ON.with(|on| on.replace(false)) {
        // SAFETY: 우리 주 창의 관찰 타이머를 끈다.
        let _ = unsafe { KillTimer(Some(inner.hwnd.get()), TIMER_OPS_MEASURE) };
    }
    end_drag();
    if let Some(mut observer) = OBSERVER.with(|slot| slot.borrow_mut().take()) {
        observer.teardown();
    }
    let _ = ACTIVE.try_with(|active| active.set(false));
    let _ = inner.ops_measure.take();
}

fn end_drag() {
    if let Some(session) = DRAG.with(|drag| drag.borrow_mut().take())
        && session.entered
    {
        // SAFETY: 이 드래그 동안 들어옴을 보낸 드롭 대상.
        let _ = unsafe { session.target.DragLeave() };
    }
}

impl OpsDriver<'_> {
    /// 다른 스레드용 손잡이 (기록 · 창 닫기).
    pub fn handle(&self) -> UiHandle {
        self.inner.ui_handle()
    }

    /// 주 창 핸들 값 (응답 확인 `ResponsivenessProbe` 대상).
    pub fn hwnd(&self) -> isize {
        self.inner.hwnd.get().0 as isize
    }

    /// 첫 폴더 표시 완료 (시작 `ready`) 를 지났는지.
    pub fn ready(&self) -> bool {
        self.inner
            .startup
            .try_borrow()
            .is_ok_and(|progress| progress.ready_seen)
    }

    /// 주소 제출 (`AddressSubmitted`: 작업 스레드 해석 → 이동, 주소창 Enter 와 같음).
    pub fn open(&self, path: &str) {
        let pane = self.inner.active();
        timed(|| dispatch(self.inner, Command::AddressSubmitted(pane, path.to_owned())));
    }

    /// 지금까지 기본 보기 이동 호출 (`Effect::Navigate`) 수 (측정 시작부터).
    pub fn nav_calls(&self) -> u64 {
        NAV_CALLS.with(Cell::get)
    }

    /// 활성 pane 이 이동 · 해석 중이 아님 (Winder 가 요청한 이동이 도착했거나 실패함).
    pub fn nav_settled(&self) -> bool {
        self.inner.state.try_borrow().is_ok_and(|state| {
            state.active_pane().is_some_and(|p| {
                !p.nav.navigating && p.nav.pending.is_none() && p.nav.resolving.is_none()
            })
        })
    }

    /// 활성 pane 기본 보기 항목 수 (보기가 아직 없으면 `None`).
    pub fn items(&self) -> Option<i32> {
        self.inner
            .browser(self.inner.active())
            .and_then(|b| b.item_count())
    }

    /// 활성 pane 기본 보기 선택 항목 수.
    pub fn selected(&self) -> Option<i32> {
        self.inner
            .browser(self.inner.active())
            .and_then(|b| b.selected_count())
    }

    /// 활성 pane 기본 보기에서 `items` 선택 (`Effect::SelectItems` 와 같은 C1 처리 `ops::select_items`).
    pub fn select_items(&self, items: Vec<ItemId>) {
        let pane = self.inner.active();
        ops::select_items(self.inner, pane, items);
    }

    /// 명령 모음 버튼 누름 (`BN_CLICKED` 와 같은 C1 처리 `ops::on_command_button`).
    pub fn press(&self, button: OpsButton) {
        let id = button.id();
        let hwnd = child_with_id(self.inner.hwnd.get(), id);
        timed(|| ops::on_command_button(self.inner, id, hwnd));
    }

    /// 붙여넣기 버튼이 켜질 상태인지 (클립보드 파일 형식 + 지금 폴더가 붙여넣기를 받음, BR-O-42).
    pub fn paste_enabled(&self) -> bool {
        self.inner.state.try_borrow().is_ok_and(|state| {
            state
                .active_pane()
                .is_some_and(|p| command_states(0, state.clipboard, p.folder_caps()).paste)
        })
    }

    /// 기본 보기에 Ctrl+C · Ctrl+V. 보기에 포커스를 주고, 이 스레드 키 상태만 Ctrl 누름으로 바꿔 메시지 루프와
    /// 같은 순서로 넘긴다 (시스템 입력 아님, 다른 앱에 가지 않음): Winder 번역 전 처리 (`u3_pre_translate`,
    /// Ctrl+V = Winder 붙여넣기, D-1) → 보기 가속키 처리. 보기가 받지 않으면 같은 보기 명령.
    pub fn view_shortcut(&self, key: ViewShortcut) -> ShortcutPath {
        let Some(browser) = self.inner.browser(self.inner.active()) else {
            return ShortcutPath::NoView;
        };
        timed(|| {
            browser.focus();
            // SAFETY: 이 스레드 포커스 창 조회.
            let focused = unsafe { GetFocus() };
            let msg = MSG {
                hwnd: focused,
                message: WM_KEYDOWN,
                wParam: WPARAM(usize::from(key.key())),
                lParam: LPARAM(1),
                ..MSG::default()
            };
            if with_ctrl_down(|| super::u3_pre_translate(self.inner, &msg)) {
                return ShortcutPath::Winder;
            }
            if with_ctrl_down(|| browser.forward_accelerator(&msg)) {
                return ShortcutPath::Accelerator;
            }
            let Some(view) = browser.view_window() else {
                return ShortcutPath::NoView;
            };
            // SAFETY: 우리 기본 보기 창 (같은 스레드) 에 보기 명령 보내기.
            unsafe { SendMessageW(view, WM_COMMAND, Some(WPARAM(key.view_command())), None) };
            ShortcutPath::ViewCommand
        })
    }

    /// `items` 를 `targets` 폴더마다 복사 제출 (`FileOpRequested(Copy)`, 출처 = 명령 모음). 연달아 제출한다.
    pub fn copy_to(&self, items: &[ItemId], targets: &[Location]) {
        let pane = self.inner.active();
        timed(|| {
            for target in targets {
                let request = FileOpRequest {
                    kind: FileOpKind::Copy,
                    items: items.to_vec(),
                    target: Some(target.clone()),
                    origin: OpOrigin {
                        pane,
                        surface: Surface::CommandBar,
                    },
                };
                dispatch(self.inner, Command::FileOpRequested(request));
            }
        });
    }

    /// 창 닫기 요청 (Ctrl+W 와 같은 `CloseRequested`).
    pub fn close_window(&self) {
        timed(|| dispatch(self.inner, Command::CloseRequested));
    }

    /// 진행 중 조작 요약.
    pub fn ops(&self) -> OpsCount {
        self.inner
            .state
            .try_borrow()
            .map(|state| OpsCount {
                winder: state.ops.winder.len(),
                shell_refs: state.ops.shell_refs,
                closing: state.close == CloseState::Closing,
            })
            .unwrap_or_default()
    }

    /// 조작 스레드 수 (`RunnerStats::file_ops_running`).
    pub fn op_threads(&self) -> usize {
        op_threads(self.inner)
    }

    /// 이 프로세스의 진행률 창 (`OperationStatusWindow`) 이 보이는지.
    pub fn progress_visible(&self) -> bool {
        progress_window_visible()
    }

    /// breadcrumb 드래그 준비 (C2 `shell_ui::drop_probe`): `items` 의 셸 데이터 객체 (시스템 클립보드 안 씀)
    /// 를 만들고, 보이는 구간 이름 (왼쪽부터) 을 돌려준다. 드롭 대상이 아직 없으면 `Err`.
    pub fn drag_prepare(&self, items: &[ItemId]) -> Result<Vec<String>, String> {
        end_drag();
        let pane = self.inner.active();
        let Some(probe) = shell_ui::drop_probe(self.inner, pane) else {
            return Err("breadcrumb drop target not registered".to_owned());
        };
        let data = create_data_object(items, None).map_err(|e| e.summary())?;
        let names = probe
            .segments
            .iter()
            .map(|(location, _)| location.display_name().to_owned())
            .collect();
        let points = probe.segments.iter().map(|(_, point)| *point).collect();
        DRAG.with(|drag| {
            *drag.borrow_mut() = Some(DragSession {
                target: probe.target,
                data,
                points,
                entered: false,
            });
        });
        Ok(names)
    }

    /// 준비한 드래그를 구간 `segment` 위로 (처음이면 들어옴, 그 뒤 이동). 반환 = 대상이 효과를 냈는지 (효과
    /// 없음이 아님). 키 상태 = 왼쪽 단추 + Ctrl (복사).
    pub fn drag_over(&self, segment: usize) -> Result<bool, String> {
        timed(|| {
            DRAG.with(|drag| {
                let mut drag = drag.borrow_mut();
                let session = drag.as_mut().ok_or("no drag prepared")?;
                let point = *session.points.get(segment).ok_or("no such segment")?;
                let pt = POINTL {
                    x: point.x,
                    y: point.y,
                };
                let mut effect: DROPEFFECT = DROPEFFECT_COPY;
                let keys = drag_keys();
                // SAFETY: UI 스레드에서 만든 드롭 대상 · 데이터 객체, 효과 변수는 지역 값.
                let result = unsafe {
                    if session.entered {
                        session.target.DragOver(keys, pt, &mut effect)
                    } else {
                        session
                            .target
                            .DragEnter(&session.data, keys, pt, &mut effect)
                    }
                };
                session.entered = true;
                result.map_err(|e| e.message())?;
                Ok(effect != DROPEFFECT_NONE)
            })
        })
    }

    /// 준비한 드래그를 구간 `segment` 에 놓기. 반환 = 대상이 정한 효과가 복사인지.
    pub fn drag_drop(&self, segment: usize) -> Result<bool, String> {
        let session = DRAG
            .with(|drag| drag.borrow_mut().take())
            .ok_or("no drag prepared")?;
        timed(|| {
            let point = *session.points.get(segment).ok_or("no such segment")?;
            let pt = POINTL {
                x: point.x,
                y: point.y,
            };
            let mut effect: DROPEFFECT = DROPEFFECT_COPY;
            // SAFETY: UI 스레드에서 만든 드롭 대상 · 데이터 객체, 효과 변수는 지역 값.
            unsafe {
                session
                    .target
                    .Drop(&session.data, drag_keys(), pt, &mut effect)
            }
            .map_err(|e| e.message())?;
            Ok(effect == DROPEFFECT_COPY)
        })
    }

    /// 준비한 드래그 취소 (들어온 상태면 떠남).
    pub fn drag_cancel(&self) {
        end_drag();
    }

    /// [`Self::reset_ui_max`] 뒤 UI 단일 작업 최대 (LC-06 막힌 시간 + 흉내 낸 입력 처리 시간).
    pub fn ui_max(&self) -> Duration {
        UI_MAX.with(Cell::get)
    }

    /// UI 단일 작업 최대를 0 으로 (측정 구간 시작).
    pub fn reset_ui_max(&self) {
        UI_MAX.with(|max| max.set(Duration::ZERO));
    }

    /// 측정 끝: 관찰 타이머 · 연결점을 끈다 (관찰자는 더 불리지 않음, [`OpsObserver::teardown`] 은 불림).
    pub fn stop(&self) {
        let _ = ACTIVE.try_with(|active| active.set(false));
        end_drag();
        if TIMER_ON.with(|on| on.replace(false)) {
            // SAFETY: 위에서 켠 우리 주 창의 관찰 타이머를 끈다.
            let _ = unsafe { KillTimer(Some(self.inner.hwnd.get()), TIMER_OPS_MEASURE) };
        }
    }
}

fn drag_keys() -> MODIFIERKEYS_FLAGS {
    MK_LBUTTON | MK_CONTROL
}

/// 이 스레드 키 상태에서 Ctrl 을 누른 채 `f` 실행 (끝나면 되돌림, 시스템 입력 아님).
fn with_ctrl_down<T>(f: impl FnOnce() -> T) -> T {
    let mut saved = [0u8; 256];
    // SAFETY: 이 스레드 키 상태 읽기 (지역 배열).
    if unsafe { GetKeyboardState(&mut saved) }.is_err() {
        return f();
    }
    let mut pressed = saved;
    for vk in [VK_CONTROL, VK_LCONTROL] {
        pressed[usize::from(vk.0)] |= 0x80;
    }
    // SAFETY: 이 스레드 키 상태만 바꾼다 (다른 스레드 · 시스템 입력에 영향 없음).
    let _ = unsafe { SetKeyboardState(&pressed) };
    let value = f();
    // SAFETY: 위에서 읽은 키 상태로 되돌린다.
    let _ = unsafe { SetKeyboardState(&saved) };
    value
}

/// `parent` 의 자손 중 컨트롤 ID 가 `id` 인 창 (없으면 빈 핸들).
fn child_with_id(parent: HWND, id: u16) -> HWND {
    struct Search {
        id: i32,
        found: HWND,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `child_with_id` 가 넘긴 지역 `Search` 주소 (EnumChildWindows 가 돌아오기 전까지 유효).
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        // SAFETY: 열거 중인 창 핸들 조회만.
        if unsafe { GetDlgCtrlID(hwnd) } == search.id {
            search.found = hwnd;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search {
        id: i32::from(id),
        found: HWND::default(),
    };
    // SAFETY: 콜백은 이 호출 동안만 `search` 를 쓴다.
    let _ = unsafe {
        EnumChildWindows(
            Some(parent),
            Some(visit),
            LPARAM((&mut search as *mut Search) as isize),
        )
    };
    search.found
}

/// 이 프로세스의 보이는 진행률 창 (`OperationStatusWindow`, 조작 스레드 · 셸 복사 스레드가 만듦) 이 있는지.
fn progress_window_visible() -> bool {
    let own = std::process::id();
    let mut after: Option<HWND> = None;
    for _ in 0..64 {
        // SAFETY: 최상위 창을 클래스 이름으로 차례로 찾는다 (조회만).
        let Ok(hwnd) = (unsafe { FindWindowExW(None, after, w!("OperationStatusWindow"), None) })
        else {
            return false;
        };
        if hwnd.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        // SAFETY: 창 핸들 조회만, 결과 변수는 지역.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        // SAFETY: 창 핸들 조회만.
        if pid == own && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return true;
        }
        after = Some(hwnd);
    }
    false
}

// ---------- debug 검증 요청 (Step O20) ----------

/// UI 스레드 드롭 대상 확인 결과 ([`debug_drag`]).
#[cfg(debug_assertions)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragCheck {
    /// 보이는 breadcrumb 구간 수.
    pub segments: usize,
    /// 들어옴 결과: 효과 (`DROPEFFECT` 값) 또는 오류 문구.
    pub entered: Result<u32, String>,
    /// 이 확인 동안 셸 드롭 처리를 얻은 횟수 (`dragdrop::shell_target_lookups` 차이).
    pub lookups: u64,
}

/// 검증 작업 스레드 → UI 스레드: breadcrumb 드롭 대상 (C2 `shell_ui::drop_probe`) 의 마지막 구간에 `items`
/// 로 들어옴 → 떠남을 UI 스레드에서 실행하고 결과를 기다린다 (debug). `hwnd` = 주 창 핸들 값. 측정 타이머
/// 메시지를 게시해 깨우므로 모달 루프 안에서도 처리된다. 시간 안에 답이 없으면 `None`.
#[cfg(debug_assertions)]
pub fn debug_drag(hwnd: isize, items: Vec<ItemId>, timeout: Duration) -> Option<DragCheck> {
    debug::request(hwnd, items, timeout)
}

/// 주 창에 클립보드 변경 알림 (`WM_CLIPBOARDUPDATE`) 을 게시한다 (debug 검증: 클립보드 알림 경계 주입 계기).
/// 시스템 클립보드는 바꾸지 않는다 (알림 처리는 형식 존재만 읽음).
#[cfg(debug_assertions)]
pub fn post_clipboard_update(hwnd: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLIPBOARDUPDATE};
    // SAFETY: 창 핸들 값에 인수 없는 알림 메시지 게시 (없는 창이면 실패만).
    unsafe {
        PostMessageW(
            Some(HWND(hwnd as *mut c_void)),
            WM_CLIPBOARDUPDATE,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .is_ok()
}

#[cfg(debug_assertions)]
mod debug {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::time::Duration;

    use winder_core::task::ItemId;
    use winder_shell::clipboard::create_data_object;
    use winder_shell::dragdrop::shell_target_lookups;
    use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
    use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_TIMER};

    use super::super::{Inner, shell_ui};
    use super::{DragCheck, c_void, drag_keys};
    use crate::ids::TIMER_OPS_MEASURE;

    type Request = (Vec<ItemId>, Sender<DragCheck>);

    static PENDING: AtomicBool = AtomicBool::new(false);
    static QUEUE: Mutex<Vec<Request>> = Mutex::new(Vec::new());

    pub(super) fn request(hwnd: isize, items: Vec<ItemId>, timeout: Duration) -> Option<DragCheck> {
        let (sender, receiver) = mpsc::channel();
        QUEUE.lock().ok()?.push((items, sender));
        PENDING.store(true, Ordering::SeqCst);
        // SAFETY: 창 핸들 값에 측정 타이머 메시지 게시 (`process` · `on_timer` 가 `after_message` 로 보냄).
        unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut c_void)),
                WM_TIMER,
                WPARAM(TIMER_OPS_MEASURE),
                LPARAM(0),
            )
        }
        .ok()?;
        receiver.recv_timeout(timeout).ok()
    }

    /// 쌓인 요청 처리 (UI 스레드, 메시지 1건 처리 뒤마다 원자 값 1회 확인).
    pub(super) fn serve(inner: &Inner) {
        if !PENDING.swap(false, Ordering::SeqCst) {
            return;
        }
        let requests = QUEUE
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default();
        for (items, reply) in requests {
            let _ = reply.send(drag_check(inner, &items));
        }
    }

    fn drag_check(inner: &Inner, items: &[ItemId]) -> DragCheck {
        let before = shell_target_lookups();
        let pane = inner.active();
        let Some(probe) = shell_ui::drop_probe(inner, pane) else {
            return DragCheck {
                segments: 0,
                entered: Err("breadcrumb drop target not registered".to_owned()),
                lookups: 0,
            };
        };
        let segments = probe.segments.len();
        let entered = (|| {
            let (_, point) = probe.segments.last().ok_or("no visible segment")?;
            let data = create_data_object(items, None).map_err(|e| e.summary())?;
            let pt = POINTL {
                x: point.x,
                y: point.y,
            };
            let mut effect: DROPEFFECT = DROPEFFECT_COPY;
            // SAFETY: UI 스레드에서 만든 드롭 대상 · 데이터 객체, 효과 변수는 지역 값.
            unsafe { probe.target.DragEnter(&data, drag_keys(), pt, &mut effect) }
                .map_err(|e| e.message())?;
            // SAFETY: 위에서 들어옴을 보낸 드롭 대상.
            let _ = unsafe { probe.target.DragLeave() };
            Ok(effect.0)
        })();
        DragCheck {
            segments,
            entered,
            lookups: shell_target_lookups().saturating_sub(before),
        }
    }
}
