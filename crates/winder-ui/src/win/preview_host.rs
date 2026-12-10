//! 미리보기 처리기 자리 (C-25 PreviewHostWindow 의 화면 계층 쪽, LC-39 · 40, 계획 Step C12 골격 → 트랙 UP Step
//! C16).
//!
//! **UC ↔ UP 경계 (계획 2절 "트랙 사이 계약", C12 에서 시그니처 고정)**: 칼럼뷰 (트랙 UC) 는 이 모듈의 공개
//! 함수만 부른다. 실제로 UC 가 부르는 것은 [`place`] (미리보기 열 사각형이 바뀔 때마다) 하나이고, [`load`] ·
//! [`unload`] · [`cancel_call`] · [`abandon`] · [`on_timer`] · [`teardown`] 은 주 창 효과 · 타이머 (`app/preview_ui.rs`
//! · `win/app.rs` 끝 절 "U4") 에서 불린다. 오른쪽 패널 (트랙 UP, `app/preview_ui.rs` `layout`) 도 같은 [`place`]
//! 로 자리를 알린다.
//!
//! 동작 (계획 Step C16):
//!
//! | 항목 | 내용 |
//! | --- | --- |
//! | 미리보기 스레드 | 창당 1개 (`winder_shell::preview::PreviewThread`), 첫 로딩 때 시작. 결과 함수 = 주 창 우편함 `UiEvent::Preview` 에 넣고 깨우기만 (미리보기 스레드에서 불림) |
//! | 자리 | 자리마다 마지막 부모 창 · 사각형 기억. 로딩 = 그 값으로 `PreviewCommand::Load` (빈 사각형도 보냄 = 크기 0 자리 창, 보이면 `Resize`) |
//! | 세대 | 로딩마다 +1 (`Load.generation`). 결과 대조 = [`accept`] (`app/preview_ui.rs` `on_report`). 버림 · 부모 바뀜도 +1 |
//! | 배치 | 로딩 · 표시 중 자리 사각형이 바뀌면 `PreviewCommand::Resize` 만 (자리 창은 미리보기 스레드가 옮김) |
//! | 시간 감시 | `cancel_call(thread_id)` → `abandon()` (기다리지 않음) → 다음 로딩 때 새 스레드. 버린 스레드 자리 창 = `ShowWindowAsync(SW_HIDE)` 만 |
//! | 실패 보고 | 스레드 시작 · 명령 보내기 실패 = 그 세대의 `Failed` 결과를 우편함으로 (5 s 시간 감시를 기다리지 않음) |
//!
//! 부모 창을 알기 전 (`place` 전) 의 로딩은 대상만 기억하고 첫 `place` 에서 보낸다. 칼럼뷰가 `place` 를 부르지
//! 않으면 시간 감시가 결국 `Failed` 로 끝낸다 (그때 버린 수가 늘어남, 연결 누락 진단은 Debug 로그).
//!
//! 스레드 · 재진입 규칙: 모든 함수는 UI 스레드에서 불린다. 미리보기 스레드 소유 창에 동기 호출 (`SendMessage` ·
//! 동기 `SetWindowPos` · `DestroyWindow`) 을 하지 않는다. `Inner::preview_host` 를 빌린 동안에는 창 메시지를 보낼
//! 수 있는 호출을 하지 않는다 (`PostThreadMessageW` · `ShowWindowAsync` · `IsWindow` 만, 스레드 시작은 빌림 밖).
//!
//! 창 닫기 ([`teardown`]): 지금 · 버린 스레드에 `cancel_call` (debug `Hang` 주입 · 진행 중 호출을 풀어 줌) 뒤 지금
//! 스레드에 `Quit` (Drop) 만 보내고 기다리지 않는다. 자리 창은 다른 스레드 소유 자식이라 주 창 파괴가 그 스레드의
//! 메시지 처리를 기다린다. 정상 스레드는 메시지 루프에 있어 바로 풀리고, 막힌 처리기 호출은 COM 대기 중 메시지를
//! 처리한다. 대기 없이 닫히는지는 C25 실측 (shell-summary "UP must know").

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::preview::{PREVIEW_ABANDON_LIMIT, PreviewOutcome, PreviewSlot};
use winder_core::task::ItemId;
use winder_shell::preview::{
    self as shell_preview, PreviewCommand, PreviewReport, PreviewSink, PreviewThread,
};
use winder_shell::{log_debug, log_info, log_warn};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SW_HIDE, ShowWindowAsync};

use super::app::Inner;
use super::{UiEvent, hwnd_from, rect_to_win};
use crate::geometry::Rect;

/// 자리 1개의 부모 창 (핸들 값) · 사각형 (부모 클라이언트 좌표).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Place {
    parent: isize,
    rect: Rect,
}

/// 지금 로딩 · 표시 대상.
#[derive(Debug, Clone)]
struct Target {
    slot: PreviewSlot,
    item: ItemId,
    generation: u64,
    /// 보낸 `Load` 의 자리 값 (`None` = 부모를 몰라 아직 안 보냄).
    sent: Option<Place>,
    /// 로딩 요청 시각 (로그 · 걸린 시간).
    started: Instant,
}

/// 버린 미리보기 스레드 (자리 창 숨김 확인 · 창 닫기 때 호출 풀어 주기).
#[derive(Debug, Clone, Copy)]
struct Abandoned {
    thread_id: u32,
    window: isize,
}

/// 창당 미리보기 처리기 자리 상태 (`Inner::preview_host`, UI 스레드 전용).
#[derive(Debug, Default)]
pub(crate) struct PreviewHost {
    thread: Option<PreviewThread>,
    places: HashMap<PreviewSlot, Place>,
    target: Option<Target>,
    generation: u64,
    abandoned: Vec<Abandoned>,
}

/// [`place`] 뒤 할 일.
enum PlaceAction {
    None,
    Load(Place),
    Resize(Rect),
}

/// 처리기 자리 `slot` 의 부모 창 · 사각형 알림 (UC: 미리보기 열, UP: 오른쪽 패널).
///
/// - `parent` = 자리 창의 부모가 될 우리 창 (칼럼뷰 창 · 오른쪽 패널 창), `rect` = `parent` 클라이언트 좌표
///   (물리 픽셀). 빈 사각형 = 자리가 화면에 안 보임 (스크롤로 밀려남 · 창 숨김) → 자리 창 크기 0
/// - 같은 값이면 아무것도 하지 않는다 (그릴 때마다 불러도 됨). 로딩 · 표시 중이면 자리 창만 비동기로 옮긴다
///   (`PreviewCommand::Resize`), 부모가 바뀌면 새 부모로 다시 로딩 (새 세대), 부모를 몰라 미뤄 둔 로딩은 지금 보냄
/// - 지금 자리 (`winder_core::preview::preview_slot`) 가 아닌 `slot` 값도 기억만 한다 (자리가 바뀌면 바로 쓰게)
pub(crate) fn place(inner: &Inner, slot: PreviewSlot, parent: HWND, rect: Rect) {
    let new = Place {
        parent: parent.0 as isize,
        rect,
    };
    let action = {
        let mut host = inner.preview_host.borrow_mut();
        let unchanged = host.places.insert(slot, new) == Some(new);
        let next_generation = host.generation + 1;
        let action = match host.target.as_mut() {
            Some(target) if target.slot == slot => match target.sent {
                None => PlaceAction::Load(new),
                Some(_) if unchanged => PlaceAction::None,
                Some(sent) if sent.parent != new.parent => {
                    target.generation = next_generation;
                    PlaceAction::Load(new)
                }
                Some(sent) if sent.rect != new.rect => {
                    target.sent = Some(new);
                    PlaceAction::Resize(rect)
                }
                Some(_) => PlaceAction::None,
            },
            _ => PlaceAction::None,
        };
        if host
            .target
            .as_ref()
            .is_some_and(|t| t.generation == next_generation)
        {
            host.generation = next_generation;
        }
        action
    };
    match action {
        PlaceAction::None => {}
        PlaceAction::Load(place) => send_load(inner, place),
        PlaceAction::Resize(rect) => {
            if let Err(error) = send(inner, PreviewCommand::Resize(rect_to_win(rect))) {
                log_debug!("미리보기 자리 크기 변경을 보내지 못함: {error}");
            }
        }
    }
}

/// 처리기 로딩 (`Effect::LoadPreview` → `app/preview_ui.rs` `load` 가 부름).
///
/// `slot` 의 마지막 [`place`] 값 (부모 · 사각형) 으로 `PreviewCommand::Load` 를 보낸다 (스레드가 없으면 시작).
/// 아직 [`place`] 가 없으면 대상만 기억하고 다음 [`place`] 에서 보낸다. 결과는 미리보기 스레드 → 우편함
/// `UiEvent::Preview` → `app/preview_ui.rs` `on_report` 로 돌아온다 (이 함수는 기다리지 않음).
pub(crate) fn load(inner: &Inner, slot: PreviewSlot, item: &ItemId) {
    let place = {
        let mut host = inner.preview_host.borrow_mut();
        host.generation += 1;
        let generation = host.generation;
        host.target = Some(Target {
            slot,
            item: item.clone(),
            generation,
            sent: None,
            started: Instant::now(),
        });
        host.places.get(&slot).copied()
    };
    match place {
        Some(place) => send_load(inner, place),
        None => log_debug!("미리보기 자리 {slot:?} 의 부모 창을 아직 모름 (place 뒤 로딩)"),
    }
}

/// 처리기 해제 (`Effect::UnloadPreview` → `app/preview_ui.rs` `unload`). `slot` 이 지금 로딩 · 표시 중인 자리일
/// 때만 `PreviewCommand::Unload` (결과 `Unloaded` 1회), 아니면 기억한 대상만 지운다.
pub(crate) fn unload(inner: &Inner, slot: PreviewSlot) {
    let sent = {
        let mut host = inner.preview_host.borrow_mut();
        match &host.target {
            Some(target) if target.slot == slot => {
                let sent = target.sent.is_some();
                host.target = None;
                sent
            }
            _ => false,
        }
    };
    if sent && let Err(error) = send(inner, PreviewCommand::Unload) {
        log_debug!("미리보기 해제를 보내지 못함: {error}");
    }
}

/// 처리기 호출 취소 (`Effect::CancelPreviewCall`, LC-40 5 s): 지금 미리보기 스레드에
/// `winder_shell::preview::cancel_call(thread_id)`. 스레드가 없으면 아무것도 하지 않는다.
pub(crate) fn cancel_call(inner: &Inner) {
    let (thread_id, elapsed) = {
        let host = inner.preview_host.borrow();
        (
            host.thread.as_ref().map(PreviewThread::thread_id),
            host.target.as_ref().map(|t| t.started.elapsed()),
        )
    };
    let Some(thread_id) = thread_id else {
        return;
    };
    log_info!(
        "미리보기 처리기 호출 취소 요청 (확장자 {}, {} ms)",
        target_extension(inner),
        elapsed.unwrap_or_default().as_millis()
    );
    if let Err(error) = shell_preview::cancel_call(thread_id) {
        log_warn!("미리보기 처리기 호출 취소 실패: {error}");
    }
}

/// 미리보기 스레드 버림 (`Effect::AbandonPreviewThread`, LC-40 +1 s): `abandon()` (기다리지 않음), 그 자리 창은
/// `ShowWindowAsync(SW_HIDE)` 만, 다음 [`load`] 때 새 스레드. 세대를 올려 버린 스레드의 늦은 결과를 버린다.
pub(crate) fn abandon(inner: &Inner) {
    let extension = target_extension(inner);
    let (thread, elapsed) = {
        let mut host = inner.preview_host.borrow_mut();
        host.generation += 1;
        let elapsed = host.target.take().map(|t| t.started.elapsed());
        (host.thread.take(), elapsed)
    };
    let Some(thread) = thread else {
        return;
    };
    let window = thread.slot_window();
    let thread_id = thread.thread_id();
    thread.abandon();
    hide_async(window);
    log_warn!(
        "미리보기 시간 초과: 스레드를 버림 (확장자 {extension}, {} ms)",
        elapsed.unwrap_or_default().as_millis()
    );
    let mut host = inner.preview_host.borrow_mut();
    host.abandoned.push(Abandoned { thread_id, window });
    let keep = usize::from(PREVIEW_ABANDON_LIMIT) + 1;
    if host.abandoned.len() > keep {
        let extra = host.abandoned.len() - keep;
        host.abandoned.drain(..extra);
    }
}

/// 처리기 시간 감시 틱 (`win/app.rs` 감시 타이머가 `PreviewTimer` 를 보내기 직전, 로딩 중에만, 5 s 뒤 · 이후 1 s
/// 마다). 호스트 쪽 정리만 하고 명령은 보내지 않는다 (판정은 core `preview_watch` → `CancelPreviewCall` ·
/// `AbandonPreviewThread` 효과): 버린 스레드의 자리 창이 남아 있으면 다시 숨기고, 없어진 것은 목록에서 뺀다.
pub(crate) fn on_timer(inner: &Inner, now: Instant) {
    let _ = now;
    let mut host = inner.preview_host.borrow_mut();
    host.abandoned.retain(|a| {
        if a.window == 0 || !window_exists(a.window) {
            return false;
        }
        hide_async(a.window);
        true
    });
}

/// 창을 닫는 정리 (주 창 자식 창이 아직 있을 때, `win/app.rs` `u4_teardown`): 버린 스레드 중 자리 창이 남은 것 ·
/// 지금 스레드에 `cancel_call` (막힌 호출 풀어 주기), 지금 스레드에 `Quit` (Drop) 을 보내고 기다리지 않는다.
pub(crate) fn teardown(inner: &Inner) {
    let (thread, abandoned) = {
        let mut host = inner.preview_host.borrow_mut();
        host.target = None;
        host.places.clear();
        (host.thread.take(), std::mem::take(&mut host.abandoned))
    };
    for a in abandoned {
        // 자리 창이 남았으면 그 스레드는 아직 살아 있다 (끝날 때 자리 창을 파괴하므로, 스레드 ID 재사용 방지).
        if a.window != 0 && window_exists(a.window) {
            let _ = shell_preview::cancel_call(a.thread_id);
            hide_async(a.window);
        }
    }
    if let Some(thread) = thread {
        let _ = shell_preview::cancel_call(thread.thread_id());
        drop(thread);
    }
}

/// 미리보기 결과가 지금 로딩 대상 (자리 · 항목 · 세대) 의 것인지. 맞으면 로딩 요청 뒤 걸린 시간.
pub(crate) fn accept(inner: &Inner, report: &PreviewReport) -> Option<Duration> {
    let host = inner.preview_host.borrow();
    let target = host.target.as_ref()?;
    (target.generation == report.generation
        && target.slot == report.slot
        && target.item == report.item)
        .then(|| target.started.elapsed())
}

/// 지금 대상의 확장자 (로그용, NFR-10: 파일 이름 대신 확장자만). 정보가 아직 없으면 `?`.
pub(crate) fn target_extension(inner: &Inner) -> String {
    let item = inner
        .preview_host
        .borrow()
        .target
        .as_ref()
        .map(|t| t.item.clone());
    let state = inner.state.borrow();
    state
        .preview
        .info
        .as_ref()
        .filter(|info| item.as_ref().is_none_or(|item| *item == info.item))
        .and_then(|info| {
            info.name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_lowercase())
        })
        .unwrap_or_else(|| "?".to_owned())
}

/// 미리보기 스레드 (없으면 시작, 빌림 밖).
fn ensure_thread(inner: &Inner) -> bool {
    if inner.preview_host.borrow().thread.is_some() {
        return true;
    }
    let sender = inner.sender.clone();
    let sink: Arc<PreviewSink> = Arc::new(move |report: PreviewReport| {
        sender.send(UiEvent::Preview(report));
    });
    match PreviewThread::start(sink) {
        Ok(thread) => {
            log_debug!("미리보기 스레드 시작 (스레드 {})", thread.thread_id());
            inner.preview_host.borrow_mut().thread = Some(thread);
            true
        }
        Err(error) => {
            log_warn!("미리보기 스레드를 시작하지 못함: {error}");
            false
        }
    }
}

/// 지금 대상의 `Load` 를 `place` 값으로 보낸다. 실패 = 그 세대의 `Failed` 결과를 우편함으로.
fn send_load(inner: &Inner, place: Place) {
    if !ensure_thread(inner) {
        fail_current(inner, "preview thread did not start");
        return;
    }
    let command = {
        let mut host = inner.preview_host.borrow_mut();
        let Some(target) = host.target.as_mut() else {
            return;
        };
        target.sent = Some(place);
        PreviewCommand::Load {
            slot: target.slot,
            item: target.item.clone(),
            parent: place.parent,
            rect: rect_to_win(place.rect),
            generation: target.generation,
        }
    };
    if let Err(error) = send(inner, command) {
        log_warn!("미리보기 로딩을 보내지 못함: {error}");
        // 끝난 스레드는 버리고 다음 로딩에서 새로 시작한다 (Drop = 알림 실패만).
        let old = inner.preview_host.borrow_mut().thread.take();
        drop(old);
        fail_current(inner, "preview thread is gone");
    }
}

/// 지금 스레드에 명령 보내기 (우편함 + `PostThreadMessageW`, 창 메시지 없음).
fn send(inner: &Inner, command: PreviewCommand) -> AppResult<()> {
    let host = inner.preview_host.borrow();
    match &host.thread {
        Some(thread) => thread.send(command),
        None => Err(AppError::unsupported("미리보기 스레드 없음")),
    }
}

/// 지금 대상의 실패를 우편함으로 보낸다 (`on_report` 가 세대 대조 뒤 `PreviewReported`).
fn fail_current(inner: &Inner, summary: &str) {
    let report = inner
        .preview_host
        .borrow()
        .target
        .as_ref()
        .map(|t| PreviewReport {
            slot: t.slot,
            item: t.item.clone(),
            generation: t.generation,
            outcome: PreviewOutcome::Failed(summary.to_owned()),
        });
    if let Some(report) = report {
        inner.sender.send(UiEvent::Preview(report));
    }
}

/// 창이 아직 있는지 (메시지를 보내지 않는 조회).
fn window_exists(raw: isize) -> bool {
    // SAFETY: 핸들 값 조회만 (없어진 창 = FALSE).
    unsafe { IsWindow(Some(hwnd_from(raw))) }.as_bool()
}

/// 다른 스레드 소유 자리 창 숨김 (비동기, 기다리지 않음).
fn hide_async(raw: isize) {
    if raw == 0 {
        return;
    }
    // SAFETY: 비동기 표시 명령 (대상 스레드 큐에 넣기만, 없어진 창이면 실패를 무시).
    let _ = unsafe { ShowWindowAsync(hwnd_from(raw), SW_HIDE) };
}
