//! 칼럼뷰 화면 연결 (트랙 UC, 계획 Step C13 ~ C14): 칼럼뷰 창 만들기 · 보이기 · 배치, 그래픽 장치 준비 함수 ·
//! UI 스레드 단계 · 장치 손실, 열 폴더 감시 (LC-36), 칼럼뷰 키 우선, 상태 표시줄.
//!
//! 계획 Step C12 (C0) 가 주 창 (`win/app.rs` 끝 절 "U4 (계획 Step C12)") 의 연결 줄과 이 파일의 함수 시그니처를
//! 고정했다. 트랙 UC 는 `win/app.rs` 를 고치지 않고 이 파일과 소유 파일만 채웠다 (연결 줄이 더 필요한 것은
//! `aidlc-docs/construction/column-view/code/ui-summary-column.md` "C20 연결 줄 추가 필요").
//!
//! C12 연결 위치 (모두 UI 스레드, `win/app.rs` 재진입 규칙: Win32 · COM 호출 동안 `RefCell` 을 빌려 두지 않음):
//!
//! | 함수 | 연결 위치 |
//! | --- | --- |
//! | [`graphics_preparer`] | 주 창 만들기 끝 (`u4_install`) → `ShellTaskHandler::set_graphics_preparer` |
//! | [`prepare_graphics`] | `Effect::PrepareGraphics` |
//! | [`show_default_view`] | `Effect::ShowDefaultView` (주 창이 기본 보기를 숨기거나 보인 뒤, 배치 전) |
//! | [`layout`] | 배치 (`layout`, pane 마다) |
//! | [`view_hwnd`] | 포커스 순환 · 내용 포커스 (`stop_contains` · `focus_content`) |
//! | [`watch_folders`] | `Effect::WatchFolders` |
//! | [`on_column_change`] | 주 창 `WM_APP_COLUMN_CHANGE` (`win/watcher.rs`) |
//! | [`on_rescan_timer`] | 주 창 타이머 `TIMER_COLUMN_RESCAN` |
//! | [`pre_translate`] | 번역 전 처리 (U3 Winder 화면 · 파일 조작 다음, 단축키 표 앞) |
//! | [`render`] | 화면 반영 (`render` 반복마다, 상태가 바뀌었을 수 있음) |
//! | [`status_parts`] | 상태 표시줄 3칸 (`refresh_status`, U3 파일 작업 수 앞) |
//! | [`teardown`] | 창을 닫는 정리 (`u4_teardown`, 자식 창이 아직 있을 때) |
//!
//! 그래픽 장치 경로 (LC-37, BR-C-55): 작업 스레드 준비 ([`graphics_preparer`] → `win::column::graphics::prepare`)
//! → `TaskFinished(Graphics)` → `WindowState.graphics = Ready` → [`render`] 에서 보이는 칼럼뷰 창마다 UI 스레드
//! 단계 (장치 컨텍스트 + 플립 스왑 체인, 측정 지점 `GraphicsUi{Worker}`). 준비 실패 (`Failed`) · UI 단계 실패 =
//! 대체 경로 (`ID2D1HwndRenderTarget` UI 스레드 1회, `GraphicsUi{Fallback}`). 그것도 실패 = GDI 배경 (`Gdi`).
//! 장치 손실 = 그리기 대상을 떼고 작업 스레드 다시 준비 (core 에 다시 준비 명령이 없어 이 모듈이 스레드 1개로
//! 같은 준비 함수를 부름), 1분 안 `RETRY_LIMIT` 회 넘으면 대체 경로.
//!
//! 열 폴더 감시 (LC-36, BR-C-48): 등록 표 = 폴더 → 등록 1개 (창 안 같은 폴더는 1개, pane 사이 공유), 상한
//! `WATCH_LIMIT` 64 (넘으면 보이는 열 폴더 먼저, 나머지 = 해제 · stale), stale 폴더 열이 다시 보이면 1회 다시
//! 열거 후 등록. 알림 → 폴더별 500 ms 묶음 → `next_rescan_at` (직전 열거 끝 + max(500 ms, 직전 열거 x 2)) 까지
//! "다시 열거 필요" 1개 → `ColumnChanged`. 진행 중 판정 = 그 폴더 열의 `rescan.pending` (core), 끝나면 직전 열거
//! 시간 기록 · 측정 지점 `RescanApplied`.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winder_core::column::{ColumnId, GraphicsStatus, RESCAN_MIN, WATCH_LIMIT, next_rescan_at};
use winder_core::state::Command;
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::{ItemId, Location, PaneId};
use winder_shell::pidl::Pidl;
use winder_shell::shell_tasks::GraphicsPreparer;
use winder_shell::task::TaskContext;
use winder_shell::{log_debug, log_error, log_info, log_warn};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, MSG, SetTimer, WM_CHAR, WM_KEYDOWN};

use super::super::column::graphics::{self, FALLBACK_LIMIT, GraphicsSlot, RETRY_LIMIT};
use super::super::column::{ColumnView, WM_APP_GRAPHICS_RETRY};
use super::super::place;
use super::super::render::RenderContext;
use super::super::watcher::FolderWatch;
use super::column_measure::{self, ColumnPoint, GraphicsPath};
use super::{Inner, current, dispatch};
use crate::geometry::Rect;
use crate::ids::TIMER_COLUMN_RESCAN;
use crate::keys::Modifiers;

/// 장치 손실 횟수를 다시 세기 시작하는 간격 (이보다 오래 손실이 없었으면 "연속" 이 끊김).
const LOSS_WINDOW: Duration = Duration::from_secs(60);

/// 창당 칼럼뷰 화면 상태 (`Inner::column_ui`, UI 스레드 전용).
#[derive(Default)]
pub(crate) struct ColumnUi {
    /// pane 별 칼럼뷰 창 (처음 칼럼뷰로 바꿀 때 만듦).
    views: Vec<Rc<ColumnView>>,
    /// 작업 스레드 준비 함수와 나눠 가진 장치 자리.
    slot: GraphicsSlot,
    graphics: GraphicsUi,
    /// 열 폴더 감시 등록 표.
    watch: Vec<WatchEntry>,
    /// 마지막 `WatchFolders` 집합.
    wanted: Vec<Location>,
    /// 상한 초과로 등록하지 않은 폴더 (stale).
    unwatched: Vec<Location>,
    /// 폴더별 다시 열거 대기 · 진행.
    rescans: Vec<Rescan>,
}

impl std::fmt::Debug for ColumnUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColumnUi")
            .field("views", &self.views.len())
            .field("graphics", &self.graphics)
            .field("watch", &self.watch.len())
            .field("unwatched", &self.unwatched.len())
            .field("rescans", &self.rescans.len())
            .finish()
    }
}

/// 그래픽 경로 상태 (창 단위).
#[derive(Debug, Default)]
struct GraphicsUi {
    /// 지금 경로 (`None` = 아직 없음).
    path: Option<GraphicsPath>,
    /// `GraphicsUi` 측정 지점을 알렸음 (창당 1회).
    reported: bool,
    /// 대체 경로 실패 = GDI 배경만 (다시 시도하지 않음).
    gdi_only: bool,
    /// 장치 다시 준비 중.
    preparing: bool,
    losses: u32,
    last_loss: Option<Instant>,
}

/// 감시 등록 1개.
struct WatchEntry {
    folder: Location,
    id: ItemId,
    /// 알림과 맞춰 볼 파싱 이름 ([`watch_key`], 얻지 못하면 바이트 비교만).
    key: Option<String>,
    _registration: FolderWatch,
}

/// 폴더 비교 키 = 바탕 화면 기준 파싱 이름 (소문자). 셸 변경 알림의 PIDL 은 열거로 얻은 PIDL 과 바이트가 달라
/// (파일 시스템 PIDL 에 든 크기 · 시각 · 확장 블록) 바이트 비교만으로는 같은 폴더를 놓친다.
fn watch_key(id: &ItemId) -> Option<String> {
    Pidl::from_item_id(id)
        .and_then(|pidl| pidl.parsing_name())
        .ok()
        .map(|name| name.to_lowercase())
}

/// 폴더 1개의 다시 열거 상태 (LC-36).
#[derive(Debug, Clone)]
struct Rescan {
    folder: Location,
    id: ItemId,
    /// 처음 알림이 온 때 (묶음 시작, `None` = 대기 없음).
    dirty_since: Option<Instant>,
    /// `ColumnChanged` 를 보낸 때 (진행 중).
    sent_at: Option<Instant>,
    last_end: Option<Instant>,
    last_duration: Duration,
}

impl Rescan {
    fn new(folder: Location, id: ItemId) -> Self {
        Self {
            folder,
            id,
            dirty_since: None,
            sent_at: None,
            last_end: None,
            last_duration: Duration::ZERO,
        }
    }

    /// 보낼 수 있는 가장 이른 시각 (대기 없음 · 진행 중 = `None`): 묶음 500 ms 뒤 · 다시 열거 간격 뒤.
    fn due(&self, now: Instant) -> Option<Instant> {
        let since = self.dirty_since?;
        if self.sent_at.is_some() {
            return None;
        }
        Some((since + RESCAN_MIN).max(next_rescan_at(self.last_end, self.last_duration, now)))
    }
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: 가상 키 번호로 이 스레드 키 상태 조회.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// `hwnd` 칼럼뷰 창 (창 프로시저 · 놓기 판별기가 부름).
pub(crate) fn view_for(hwnd: HWND) -> Option<(Rc<Inner>, Rc<ColumnView>)> {
    let inner = current()?;
    let view = inner
        .column_ui
        .try_borrow()
        .ok()?
        .views
        .iter()
        .find(|v| v.hwnd() == hwnd)
        .cloned()?;
    Some((inner, view))
}

/// `pane` 칼럼뷰 창 (만들었으면, 보임 여부 무관).
pub(crate) fn view(inner: &Inner, pane: PaneId) -> Option<Rc<ColumnView>> {
    inner
        .column_ui
        .try_borrow()
        .ok()?
        .views
        .iter()
        .find(|v| v.pane() == pane)
        .cloned()
}

/// 보이는 칼럼뷰 창 (`pane` 의).
pub(crate) fn shown_view(inner: &Inner, pane: PaneId) -> Option<Rc<ColumnView>> {
    view(inner, pane).filter(|v| v.is_shown())
}

/// 모든 칼럼뷰 창.
pub(crate) fn views(inner: &Inner) -> Vec<Rc<ColumnView>> {
    inner
        .column_ui
        .try_borrow()
        .map(|ui| ui.views.clone())
        .unwrap_or_default()
}

/// 그래픽 장치 준비 함수 (LC-37). 주 창을 만들 때 1번 불려 `ShellTaskHandler::set_graphics_preparer` 에 들어간다
/// (창을 닫을 때 `None` 으로 해제). 돌려준 함수는 작업 스레드에서 장치를 만들어 이 창의 장치 자리에 넣고 결과만
/// 돌려준다 (화면 창 · `Inner` 에 손대지 않음).
pub(crate) fn graphics_preparer(inner: &Inner) -> Option<Arc<GraphicsPreparer>> {
    let slot = Arc::clone(&inner.column_ui.borrow().slot);
    let prepare = move |_: &TaskContext<'_>| graphics::prepare(&slot);
    Some(Arc::new(prepare))
}

/// `Effect::PrepareGraphics` (흐름 11): 알림일 뿐이다 (작업은 `reduce` 가 바로 뒤에 낸 `SubmitTask(Graphics)`).
pub(crate) fn prepare_graphics(inner: &Inner) {
    let _ = inner;
    log_debug!("칼럼뷰 그래픽 장치 준비 시작 (작업 스레드, LC-37)");
}

/// `Effect::ShowDefaultView(pane, show)` (흐름 1 · BR-C-52): `show = false` = 칼럼뷰 창을 (처음이면 만들어) 보이고,
/// `true` = 숨김 (이름 편집 취소 · 처리기 자리 비움). 만들기 실패 = Error 로그 (다음 전환에서 다시 시도).
pub(crate) fn show_default_view(inner: &Inner, pane: PaneId, show: bool) {
    if show {
        if let Some(view) = view(inner, pane) {
            view.set_shown(inner, false);
        }
        return;
    }
    let view = match view(inner, pane) {
        Some(view) => view,
        None => match ColumnView::create(inner.hwnd.get(), pane) {
            Ok(view) => {
                inner.column_ui.borrow_mut().views.push(Rc::clone(&view));
                view
            }
            Err(error) => {
                log_error!("칼럼뷰 창을 만들지 못했습니다 (pane {}): {error}", pane.0);
                return;
            }
        },
    };
    view.set_shown(inner, true);
    attach_graphics(inner);
    view.sync(inner);
}

/// 배치 (주 창 `layout`, pane 마다): 칼럼뷰 창이 있으면 옮기고 (보임 · 숨김 그대로) 처리기 자리를 알린다.
pub(crate) fn layout(inner: &Inner, pane: PaneId, content: Rect) {
    if let Some(view) = view(inner, pane) {
        place(view.hwnd(), content);
        view.place_preview(inner);
    }
}

/// 칼럼뷰 스크롤 위치 (탭 보관함이 탭마다 가짐).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ColumnMarks {
    /// 가로.
    pub(crate) x: i32,
    /// 열마다 (모델의 열 순서).
    pub(crate) columns: Vec<ColumnMark>,
}

/// 열 1개의 위치.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColumnMark {
    pub(crate) id: ColumnId,
    /// 세로 스크롤 (픽셀).
    pub(crate) scroll: i32,
    /// 마지막 포커스 항목 · 그 행.
    pub(crate) focus: Option<(ItemId, usize)>,
}

/// 탭을 떠남: 보이던 칼럼뷰 창을 감추고 스크롤 위치를 꺼낸다. 창은 남겨 다음 탭의 같은 pane 이 다시 쓴다.
pub(crate) fn take_marks(inner: &Inner, pane: PaneId) -> Option<ColumnMarks> {
    let view = shown_view(inner, pane)?;
    let marks = view.take_marks();
    view.set_shown(inner, false);
    Some(marks)
}

/// 돌아온 탭의 스크롤 위치를 넣는다 (없으면 처음 상태). 칼럼뷰를 보이기 전에 부른다.
pub(crate) fn put_marks(inner: &Inner, pane: PaneId, marks: Option<ColumnMarks>) {
    if let Some(view) = view(inner, pane) {
        view.put_marks(marks.unwrap_or_default());
    }
}

/// U5 (S8, BR-S-09): 숨긴 pane 의 칼럼뷰 창 · 그리기 대상 해제 (다시 보이면 `show_default_view` 가 새로 만듦).
pub(crate) fn release_view(inner: &Inner, pane: PaneId) {
    let view = {
        let mut ui = inner.column_ui.borrow_mut();
        let index = ui.views.iter().position(|v| v.pane() == pane);
        index.map(|i| ui.views.remove(i))
    };
    if let Some(view) = view {
        view.destroy();
        log_debug!("칼럼뷰 창 해제 (pane {})", pane.0);
    }
}

/// `pane` 의 칼럼뷰 창 (지금 보이는 중일 때만).
pub(crate) fn view_hwnd(inner: &Inner, pane: PaneId) -> Option<HWND> {
    shown_view(inner, pane).map(|v| v.hwnd())
}

// ---------- 그래픽 장치 (LC-37) ----------

/// 그리기 대상이 없는 보이는 칼럼뷰 창에 경로를 붙인다 (상태가 그대로면 할 일 없음).
fn attach_graphics(inner: &Inner) {
    let waiting: Vec<Rc<ColumnView>> = views(inner)
        .into_iter()
        .filter(|v| v.is_shown() && !v.has_render())
        .collect();
    if waiting.is_empty() {
        return;
    }
    let status = inner.state.borrow().graphics;
    let (path, gdi_only, preparing, slot) = {
        let ui = inner.column_ui.borrow();
        (
            ui.graphics.path,
            ui.graphics.gdi_only,
            ui.graphics.preparing,
            Arc::clone(&ui.slot),
        )
    };
    if gdi_only || preparing {
        return;
    }
    let worker = match status {
        GraphicsStatus::Ready if path != Some(GraphicsPath::Fallback) => true,
        GraphicsStatus::Ready | GraphicsStatus::Failed => false,
        GraphicsStatus::NotStarted | GraphicsStatus::Preparing => return,
    };
    if status == GraphicsStatus::Failed && path.is_none() {
        log_warn!("작업 스레드 그래픽 장치 준비 실패: 대체 그리기 대상으로 그립니다 (LC-37)");
    }
    for view in waiting {
        if worker {
            let Some(devices) = graphics::take_shared(&slot) else {
                log_debug!("그래픽 장치 자리가 비어 있어 다음 반영을 기다립니다");
                return;
            };
            let started = Instant::now();
            match RenderContext::with_devices(view.hwnd(), &devices) {
                Ok(render) => {
                    let elapsed = started.elapsed();
                    log_info!(
                        "칼럼뷰 그래픽 UI 스레드 단계 (장치 컨텍스트 · 스왑 체인, {}): {:.1}ms, 작업 스레드 준비 {:.1}ms (LC-37)",
                        if devices.warp { "WARP" } else { "하드웨어" },
                        elapsed.as_secs_f64() * 1000.0,
                        devices.prepared_in.as_secs_f64() * 1000.0
                    );
                    view.set_render(Some(render));
                    report(inner, GraphicsPath::Worker, elapsed);
                    continue;
                }
                Err(error) => {
                    log_warn!(
                        "스왑 체인 경로를 만들지 못해 대체 그리기 대상으로 그립니다: {error}"
                    );
                }
            }
        }
        fallback(inner, &view);
    }
}

/// 대체 경로 (U1 `ID2D1HwndRenderTarget`, UI 스레드 1회 생성, 걸린 시간 Info, 상한 넘으면 Warn).
fn fallback(inner: &Inner, view: &ColumnView) {
    let started = Instant::now();
    let made = RenderContext::new(view.hwnd()).and_then(|mut render| {
        render.prepare_target()?;
        Ok(render)
    });
    let elapsed = started.elapsed();
    match made {
        Ok(render) => {
            if elapsed > FALLBACK_LIMIT {
                log_warn!(
                    "대체 그리기 대상 생성 {:.1}ms (상한 {}ms 초과, NFR-03 1회성 예외, LC-37)",
                    elapsed.as_secs_f64() * 1000.0,
                    FALLBACK_LIMIT.as_millis()
                );
            } else {
                log_info!(
                    "대체 그리기 대상 생성 (UI 스레드 1회): {:.1}ms (LC-37)",
                    elapsed.as_secs_f64() * 1000.0
                );
            }
            view.set_render(Some(render));
            report(inner, GraphicsPath::Fallback, elapsed);
        }
        Err(error) => {
            log_error!("칼럼뷰 그리기 대상을 만들지 못해 배경만 그립니다: {error}");
            inner.column_ui.borrow_mut().graphics.gdi_only = true;
            report(inner, GraphicsPath::Gdi, elapsed);
        }
    }
}

fn report(inner: &Inner, path: GraphicsPath, elapsed: Duration) {
    let first = {
        let mut ui = inner.column_ui.borrow_mut();
        ui.graphics.path = Some(path);
        !std::mem::replace(&mut ui.graphics.reported, true)
    };
    if first {
        column_measure::point(ColumnPoint::GraphicsUi { path, elapsed });
    }
}

/// 스왑 체인 경로 장치 손실 (`win/column/paint.rs`): 모든 칼럼뷰 창의 그리기 대상을 떼고 작업 스레드에서 다시
/// 준비 (그동안 GDI 배경). 1분 안 `RETRY_LIMIT` 회 넘으면 대체 경로.
pub(crate) fn device_lost(inner: &Inner) {
    let (fallback_now, slot, all) = {
        let mut ui = inner.column_ui.borrow_mut();
        if ui.graphics.preparing {
            return;
        }
        let now = Instant::now();
        if ui
            .graphics
            .last_loss
            .is_none_or(|at| now.duration_since(at) > LOSS_WINDOW)
        {
            ui.graphics.losses = 0;
        }
        ui.graphics.losses += 1;
        ui.graphics.last_loss = Some(now);
        let fallback_now = ui.graphics.losses > RETRY_LIMIT;
        if fallback_now {
            ui.graphics.path = Some(GraphicsPath::Fallback);
        } else {
            ui.graphics.preparing = true;
        }
        (fallback_now, Arc::clone(&ui.slot), ui.views.clone())
    };
    for view in &all {
        view.set_render(None);
    }
    if fallback_now {
        log_warn!(
            "그래픽 장치 손실이 {RETRY_LIMIT}회를 넘어 대체 그리기 대상으로 바꿉니다 (LC-37)"
        );
        attach_graphics(inner);
        return;
    }
    let Some(hwnd) = all.first().map(|v| v.hwnd()) else {
        inner.column_ui.borrow_mut().graphics.preparing = false;
        return;
    };
    if !graphics::reprepare(&slot, hwnd, WM_APP_GRAPHICS_RETRY) {
        log_warn!("장치 다시 준비 스레드를 만들지 못해 대체 그리기 대상으로 바꿉니다");
        {
            let mut ui = inner.column_ui.borrow_mut();
            ui.graphics.preparing = false;
            ui.graphics.path = Some(GraphicsPath::Fallback);
        }
        attach_graphics(inner);
    }
}

/// 장치 다시 준비 끝 (`WM_APP_GRAPHICS_RETRY`, 칼럼뷰 창): 성공 = 다시 붙임, 실패 = 손실 1회 더.
pub(crate) fn graphics_retry(inner: &Inner, ok: bool) {
    inner.column_ui.borrow_mut().graphics.preparing = false;
    if ok {
        attach_graphics(inner);
    } else {
        device_lost(inner);
    }
}

// ---------- 열 폴더 감시 (LC-36) ----------

/// `Effect::WatchFolders(folders)` (집합이 바뀔 때만 옴): 등록 표와의 차이만 등록 · 해제. 상한 64 초과 = 보이지
/// 않는 열 폴더부터 해제 (stale). 빈 목록 = 모두 해제.
pub(crate) fn watch_folders(inner: &Inner, folders: Vec<Location>) {
    inner.column_ui.borrow_mut().wanted = folders;
    apply_watch(inner);
}

/// 보이는 칼럼뷰 창들의 보이는 열 폴더.
fn visible_folders(inner: &Inner) -> Vec<Location> {
    views(inner)
        .iter()
        .filter(|v| v.is_shown())
        .flat_map(|v| v.visible_folders(inner))
        .collect()
}

/// 폴더 집합 중 등록할 것 (보이는 것 먼저, 상한 64) 과 등록하지 않을 것 (stale).
fn choose_watch(wanted: &[Location], visible: &[Location]) -> (Vec<Location>, Vec<Location>) {
    let is_visible = |f: &Location| visible.iter().any(|v| v.same_place(f));
    let mut chosen: Vec<Location> = Vec::new();
    let ordered = wanted
        .iter()
        .filter(|f| is_visible(f))
        .chain(wanted.iter().filter(|f| !is_visible(f)));
    for folder in ordered {
        if chosen.len() >= WATCH_LIMIT {
            break;
        }
        if !chosen.iter().any(|c| c.same_place(folder)) {
            chosen.push(folder.clone());
        }
    }
    let unwatched = wanted
        .iter()
        .filter(|f| !chosen.iter().any(|c| c.same_place(f)))
        .cloned()
        .collect();
    (chosen, unwatched)
}

fn apply_watch(inner: &Inner) {
    let wanted = inner.column_ui.borrow().wanted.clone();
    let (chosen, unwatched) = choose_watch(&wanted, &visible_folders(inner));
    if !unwatched.is_empty() {
        log_info!(
            "열 폴더 감시 상한 {WATCH_LIMIT} 초과: 보이지 않는 열 {}개 해제 (다시 보이면 다시 열거, LC-36)",
            unwatched.len()
        );
    }
    // 차이: 빠진 등록 해제 (버림), 새 폴더 등록 (Win32 호출 동안 빌리지 않음).
    let (removed, missing) = {
        let mut ui = inner.column_ui.borrow_mut();
        ui.unwatched = unwatched;
        let (keep, removed): (Vec<WatchEntry>, Vec<WatchEntry>) = std::mem::take(&mut ui.watch)
            .into_iter()
            .partition(|e| chosen.iter().any(|c| c.same_place(&e.folder)));
        ui.watch = keep;
        ui.rescans
            .retain(|r| chosen.iter().any(|c| c.same_place(&r.folder)));
        let missing: Vec<(Location, ItemId)> = chosen
            .iter()
            .filter(|c| !ui.watch.iter().any(|e| e.folder.same_place(c)))
            .filter_map(|c| c.item_id().map(|id| (c.clone(), id.clone())))
            .collect();
        (removed, missing)
    };
    drop(removed);
    let hwnd = inner.hwnd.get();
    let mut added = Vec::new();
    for (folder, id) in missing {
        match FolderWatch::register(hwnd, &id) {
            Ok(registration) => added.push(WatchEntry {
                folder,
                key: watch_key(&id),
                id,
                _registration: registration,
            }),
            Err(error) => log_debug!(
                "열 폴더 감시 등록 실패 ({}): {error}",
                folder.display_name()
            ),
        }
    }
    let mut ui = inner.column_ui.borrow_mut();
    ui.watch.extend(added);
    log_debug!("열 폴더 감시 {}개 (LC-36)", ui.watch.len());
}

/// 주 창 `WM_APP_COLUMN_CHANGE` (열 폴더 변경 알림 1건): 잠금 안 PIDL 복사만 (오류 경계 안) → 등록한 폴더면 그
/// 폴더 "다시 열거 필요" (처음 알림 시각 = 500 ms 묶음 시작) → 다시 열거 타이머.
pub(crate) fn on_column_change(inner: &Inner, wparam: WPARAM, lparam: LPARAM) {
    let candidates = FolderWatch::read(wparam, lparam);
    if candidates.is_empty() {
        return;
    }
    // 알림 PIDL 은 열거로 얻은 PIDL 과 바이트가 다를 수 있다 (파일 시스템 PIDL 의 크기 · 시각 등 부가 정보). 바이트가
    // 같거나 파싱 이름이 같으면 같은 폴더로 본다.
    let candidate_keys: Vec<String> = candidates.iter().filter_map(watch_key).collect();
    let now = Instant::now();
    {
        let mut ui = inner.column_ui.borrow_mut();
        let hits: Vec<(Location, ItemId)> = ui
            .watch
            .iter()
            .filter(|e| {
                candidates.contains(&e.id)
                    || e.key.as_ref().is_some_and(|k| candidate_keys.contains(k))
            })
            .map(|e| (e.folder.clone(), e.id.clone()))
            .collect();
        for (folder, id) in hits {
            let index = match ui.rescans.iter().position(|r| r.id == id) {
                Some(index) => index,
                None => {
                    ui.rescans.push(Rescan::new(folder, id));
                    ui.rescans.len() - 1
                }
            };
            ui.rescans[index].dirty_since.get_or_insert(now);
        }
    }
    schedule_rescan(inner);
}

/// 다시 열거 타이머를 가장 이른 대기 시각에 맞춘다 (없으면 끔).
fn schedule_rescan(inner: &Inner) {
    let now = Instant::now();
    let due = inner
        .column_ui
        .borrow()
        .rescans
        .iter()
        .filter_map(|r| r.due(now))
        .min();
    let hwnd = inner.hwnd.get();
    match due {
        Some(at) => {
            let ms = u32::try_from(at.saturating_duration_since(now).as_millis())
                .unwrap_or(u32::MAX)
                .max(1);
            // SAFETY: 우리 주 창의 다시 열거 타이머 (같은 번호 = 다시 시작).
            unsafe { SetTimer(Some(hwnd), TIMER_COLUMN_RESCAN, ms, None) };
        }
        None => {
            // SAFETY: 우리 주 창의 다시 열거 타이머를 끈다 (없으면 실패를 무시).
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_COLUMN_RESCAN) };
        }
    }
}

/// `folder` 를 열로 연 pane 마다 `ColumnChanged`.
fn send_changed(inner: &Inner, folder: &Location) {
    let panes: Vec<PaneId> = {
        let state = inner.state.borrow();
        state
            .panes
            .iter()
            .filter(|p| {
                p.column
                    .as_ref()
                    .is_some_and(|m| m.columns.iter().any(|c| c.folder.same_place(folder)))
            })
            .map(|p| p.id)
            .collect()
    };
    for pane in panes {
        dispatch(
            inner,
            Command::ColumnChanged {
                pane,
                folder: folder.clone(),
            },
        );
    }
}

/// 주 창 타이머 `TIMER_COLUMN_RESCAN` (LC-36): 때가 된 폴더마다 그 폴더를 연 pane 에 `ColumnChanged` 를 보내고
/// 진행 중으로 표시, 남은 대기에 맞춰 타이머를 다시 켜거나 끈다.
pub(crate) fn on_rescan_timer(inner: &Inner) {
    let now = Instant::now();
    let due: Vec<Location> = {
        let mut ui = inner.column_ui.borrow_mut();
        ui.rescans
            .iter_mut()
            .filter(|r| r.due(now).is_some_and(|at| at <= now))
            .map(|r| {
                r.dirty_since = None;
                r.sent_at = Some(now);
                r.folder.clone()
            })
            .collect()
    };
    for folder in &due {
        send_changed(inner, folder);
    }
    schedule_rescan(inner);
}

/// 진행 중 다시 열거가 끝났는지 (그 폴더 열의 `rescan.pending` 이 모두 거짓) → 직전 열거 시간 기록 · 측정 지점.
fn rescan_progress(inner: &Inner) {
    let in_flight: Vec<(usize, Location, Instant)> = {
        let ui = inner.column_ui.borrow();
        ui.rescans
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.sent_at.map(|at| (i, r.folder.clone(), at)))
            .collect()
    };
    if in_flight.is_empty() {
        return;
    }
    let now = Instant::now();
    let mut done = Vec::new();
    {
        let state = inner.state.borrow();
        for (index, folder, sent) in in_flight {
            let mut pending = false;
            let mut applied = None;
            for pane in &state.panes {
                for column in pane.column.iter().flat_map(|m| m.columns.iter()) {
                    if column.folder.same_place(&folder) {
                        pending |= column.rescan.pending;
                        applied.get_or_insert((pane.id, column.id));
                    }
                }
            }
            if !pending {
                done.push((index, sent, applied));
            }
        }
    }
    if done.is_empty() {
        return;
    }
    {
        let mut ui = inner.column_ui.borrow_mut();
        for (index, sent, _) in &done {
            if let Some(rescan) = ui.rescans.get_mut(*index) {
                rescan.sent_at = None;
                rescan.last_end = Some(now);
                rescan.last_duration = now.duration_since(*sent);
            }
        }
    }
    for (_, sent, applied) in done {
        if let Some((pane, column)) = applied {
            column_measure::point(ColumnPoint::RescanApplied {
                pane,
                column,
                busy: now.duration_since(sent),
            });
        }
    }
    schedule_rescan(inner);
}

/// stale (상한으로 해제한) 폴더 열이 다시 보이면 등록 맞춤 + 1회 다시 열거 (LC-36).
fn revisit_unwatched(inner: &Inner) {
    let unwatched = inner.column_ui.borrow().unwatched.clone();
    if unwatched.is_empty() {
        return;
    }
    let visible = visible_folders(inner);
    let back: Vec<Location> = unwatched
        .into_iter()
        .filter(|f| visible.iter().any(|v| v.same_place(f)))
        .collect();
    if back.is_empty() {
        return;
    }
    apply_watch(inner);
    for folder in &back {
        send_changed(inner, folder);
    }
}

// ---------- 키 · 화면 반영 · 상태 표시줄 ----------

/// 번역 전 처리 (키 메시지만): 칼럼뷰 이름 편집 상자의 Enter (확정) · Esc (취소), 칼럼뷰 창 포커스의 칼럼뷰
/// 컨트롤 키 (`WM_KEYDOWN`) · 입력 검색 글자 (`WM_CHAR`, BR-C-30). 처리하면 `true` (단축키 표 · 기본 처리 생략).
pub(crate) fn pre_translate(inner: &Inner, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN && msg.message != WM_CHAR {
        return false;
    }
    for view in views(inner).into_iter().filter(|v| v.is_shown()) {
        if view.is_rename_edit(msg.hwnd) {
            let key = msg.wParam.0 as u16;
            if msg.message == WM_KEYDOWN && (key == VK_RETURN.0 || key == VK_ESCAPE.0) {
                view.end_rename(key == VK_RETURN.0);
                return true;
            }
            return false;
        }
        if view.hwnd() != msg.hwnd {
            continue;
        }
        let modifiers = Modifiers {
            ctrl: key_down(VK_CONTROL),
            alt: key_down(VK_MENU),
            shift: key_down(VK_SHIFT),
        };
        return match msg.message {
            WM_KEYDOWN => view.on_key(inner, msg.wParam.0 as u16, modifiers),
            _ => char::from_u32(msg.wParam.0 as u32)
                .is_some_and(|ch| view.on_char(inner, ch, modifiers)),
        };
    }
    false
}

/// 화면 반영 (주 창 `render` 반복마다): 그래픽 경로 붙이기 (`graphics` = `Ready` · `Failed` 뒤), 보이는 칼럼뷰
/// 창마다 상태 반영 (바뀌었을 때만), 다시 열거 진행 확인, stale 폴더 다시 보임 확인.
pub(crate) fn render(inner: &Inner) {
    if inner
        .column_ui
        .try_borrow()
        .map_or(true, |ui| ui.views.is_empty())
    {
        return;
    }
    attach_graphics(inner);
    for view in views(inner).into_iter().filter(|v| v.is_shown()) {
        view.sync(inner);
    }
    rescan_progress(inner);
    revisit_unwatched(inner);
}

/// 상태 표시줄 3칸 (BR-N-61 · BR-C-53 · 54): `pane` 이 칼럼뷰 창을 보이는 중이면 첫 칸 = 활성 열 항목 수 (필터면
/// 표시 수 / 전체, 불러오는 중 표시), 둘째 칸 = 선택 수.
pub(crate) fn status_parts(inner: &Inner, pane: PaneId, parts: &mut [String; 3]) {
    let Some((shown, total, selected, loading)) =
        shown_view(inner, pane).and_then(|v| v.status(inner))
    else {
        return;
    };
    let mut items = if shown != total {
        text_with(
            StrKey::StatusFiltered,
            &[&shown.to_string(), &total.to_string()],
        )
    } else {
        text_with(StrKey::StatusItems, &[&total.to_string()])
    };
    if loading {
        items.push(' ');
        items.push_str(text(StrKey::StatusReading));
    }
    parts[0] = items;
    parts[1] = if selected > 0 {
        text_with(StrKey::StatusSelected, &[&selected.to_string()])
    } else {
        String::new()
    };
}

/// 창을 닫는 정리 (주 창 자식 창이 아직 있을 때): 열 감시 등록 해제, 칼럼뷰 창 · 그리기 대상 · 장치 해제.
pub(crate) fn teardown(inner: &Inner) {
    let (views, watch) = {
        let mut ui = inner.column_ui.borrow_mut();
        ui.rescans.clear();
        ui.unwatched.clear();
        ui.wanted.clear();
        if let Ok(mut slot) = ui.slot.lock() {
            *slot = None;
        }
        (std::mem::take(&mut ui.views), std::mem::take(&mut ui.watch))
    };
    drop(watch);
    for view in views {
        view.destroy();
    }
}
