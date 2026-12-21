//! 파일 조작 화면 연결 (트랙 C1, 계획 Step O13 ~ O14): 명령 모음 버튼 · 선택 공급 · 클립보드 · 조작 결과 반영 ·
//! 창 닫기 중 작업 · 프로세스 유지.
//!
//! 계획 Step O12 (C0) 가 주 창 (`win/app.rs` 파일 끝 절 "U3 (계획 Step O12)") 의 연결 줄과 이 파일의 함수
//! 시그니처 · 빈 몸통을 고정했다. 트랙 C1 은 `win/app.rs` 를 고치지 않고 이 파일 (과 소유 파일 `toolbar.rs` ·
//! `explorer.rs` · `status.rs` · `layout.rs`) 만 채운다. 시그니처를 바꿔야 하면 멈추고 Phase E 병합 목록에 적는다.
//!
//! C0 가 `win/app.rs` 에서 직접 처리하는 것 (여기서 하지 않음):
//!
//! - `Effect::ScheduleCloseCheck` 타이머 (같은 종류 = 다시 시작) · 만료 → `Command::CloseCheckDue`, 셸 참조 30분
//!   Warn 1회 로그 (`WindowState::shell_ref_warned` 가 참이 되는 순간)
//! - `Effect::ExitWhenIdle` = 종료 코드 0 으로 창 닫기 (`FlushClipboard` 는 그 앞 효과로 따로 옴)
//! - `WM_APP_REFS` → `Command::ShellRefsChanged(keepalive::shell_refs())`. 이 파일은 `ProcessRef::register`
//!   콜백에서 주 창에 `WM_APP_REFS` 를 `PostMessage` 하기만 한다 (값은 쓰지 않음)
//! - `WM_CLIPBOARDUPDATE` 의 오류 경계 (`catch_panic`, 패닉 = 기능만 실패) · 측정 구간 (`clip_notify`)
//! - `Effect::SetClipboard` 측정 구간 (`clip_set`)
//!
//! C1 이 정한 것 (계획 Step O13 · O14, ui 요약 `ui-summary-ops.md`):
//!
//! - 버튼 → 명령: 대상 = 활성 pane 의 활성 화면 선택 ([`selection`], BR-O-41). 출처 화면은 휴지통 삭제 · 붙여넣기
//!   = `Surface::CommandBar` (뒤따르는 화면 효과 없음, 로그용), 새 폴더 · 이름 바꾸기 · 클립보드 · 속성 = 그 화면
//!   (새 폴더 완료 뒤 이름 편집이 그 화면으로 가야 함, BR-O-17)
//! - 버튼 활성 (BR-O-42): 화면 반영마다 선택 수 (기본 보기 = 선택 개수 조회만, 항목 목록은 누를 때만 만듦) ·
//!   클립보드 형식 · 폴더 능력으로 `command_states` → 바뀐 때만 단추 활성 변경
//! - 상태 표시줄: 진행 중 Winder 조작이 있으면 셋째 칸 앞에 "파일 작업 {0}건 진행 중" (칸 수는 U2 그대로)
//! - Ctrl+Shift+N (BR-O-18): 기본 보기 가속키 표 (shell32 기본 보기 표) 에 없음을 정적 실측 (탐색기 창 ·
//!   파일 대화상자 틀만 그 키를 가짐) → 기본 보기 포커스에서 Winder 가 `NewFolderRequested` 로 처리
//! - 클립보드: Winder 가 둔 데이터일 때만 확정 (`FlushClipboard` · 창 정리), 주인 = 클립보드 주인 창의 프로세스
//! - BR-O-04 (닫는 중 대화상자 부모): 주 창을 그대로 부모로 둔다 ([`hide_window`] 참조)
//!
//! 모든 함수는 UI 스레드에서 불린다. 재진입 규칙 (`win/app.rs` 머리말): Win32 · COM 호출 동안 `RefCell` 을
//! 빌려 두지 않는다.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

use winder_core::fileop::{
    ClipIntent, CommandStates, FileOpKind, FileOpRequest, OpOrigin, PropertiesTarget,
    SelectionSnapshot, Surface, command_states,
};
use winder_core::recycle::CompletedOp;
use winder_core::state::{CloseState, Command, Effect};
use winder_core::task::{ItemId, PaneId, TaskKey, TaskKind, TaskOutcome};
use winder_shell::keepalive::{self, ProcessRef, RefsChanged};
use winder_shell::log::{self, LogLevel};
use winder_shell::{clipboard, log_debug, log_info, log_warn, menu};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, GetClipboardOwner, RemoveClipboardFormatListener,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowThreadProcessId, MSG, PostMessageW, SW_HIDE, ShowWindow, WM_KEYDOWN,
};

use super::super::{WM_APP_REFS, status};
use super::{Inner, dispatch, key_down, pane_surface, refresh_status, shell_ui};
use crate::ids::{
    IDC_TOOLBAR_COPY, IDC_TOOLBAR_CUT, IDC_TOOLBAR_DELETE, IDC_TOOLBAR_NEW_FOLDER,
    IDC_TOOLBAR_PASTE, IDC_TOOLBAR_PROPERTIES, IDC_TOOLBAR_RENAME,
};
use crate::keys::{self, Modifiers, ViewKeyPlace, ViewPasteKey};

/// 창당 C1 상태 (`Inner::ops`, UI 스레드 전용).
#[derive(Default)]
pub(crate) struct OpsUi {
    /// 셸 프로세스 참조 (LC-26, 첫 프레임 뒤 등록, 버리면 등록 해제).
    process_ref: Option<ProcessRef>,
    /// 클립보드 변경 알림 등록 여부 (LC-27).
    clipboard_listener: bool,
    /// Winder 가 클립보드에 데이터를 둔 뒤 아직 확정하지 않았는지 (확정 대상 판단).
    clipboard_set: bool,
    /// 마지막으로 단추에 반영한 활성 상태 (BR-O-42, 바뀐 때만 반영).
    states: Option<CommandStates>,
    /// 제출한 조작 (결과 로그의 종류 · 출처 · 항목 수 · 걸린 시간, NFR-10).
    submitted: BTreeMap<TaskKey, Submitted>,
}

impl std::fmt::Debug for OpsUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpsUi")
            .field("process_ref", &self.process_ref.is_some())
            .field("clipboard_listener", &self.clipboard_listener)
            .field("clipboard_set", &self.clipboard_set)
            .field("states", &self.states)
            .field("submitted", &self.submitted.len())
            .finish()
    }
}

/// 제출한 조작 1건 (결과 로그용).
#[derive(Debug, Clone)]
struct Submitted {
    /// 조작 종류 (`FileOpKind::name`, 휴지통 복원 = "restore").
    kind: &'static str,
    /// 출처 화면 (휴지통 복원 = 없음).
    surface: Option<Surface>,
    /// 요청 항목 수.
    items: usize,
    /// 제출 시각.
    started: Instant,
}

/// 다른 스레드 · COM 콜백이 우편함 (`UiEvent::Ops`) 으로 보내는 C1 사건.
#[derive(Debug)]
pub(crate) enum OpsEvent {
    /// 기본 보기 선택이 바뀜 (`DShellFolderViewEvents` `SelectionChanged`, `explorer.rs` 가 보냄). 받으면 버튼
    /// 활성 상태 (BR-O-42) · 선택 수를 다시 계산한다.
    SelectionChanged(PaneId),
    /// 기본 보기 내용이 바뀜 (`DShellFolderViewEvents` `ContentsChanged`, 셸 변경 알림 반영). 받으면 조작 뒤
    /// 선택 · 이름 편집 대기 (BR-O-36 · 17) 를 다시 해 본다.
    ContentsChanged(PaneId),
}

/// 명령 모음 파일 조작 버튼 (`BN_CLICKED`, `id` ∈ [`crate::ids::IDC_TOOLBAR_FILE_OPS`]).
///
/// 대상 = 활성 pane 의 활성 화면 (BR-O-41, [`selection`]) → `NewFolderRequested` · `ClipboardRequested` (복사 ·
/// 잘라내기) · `PasteRequested` · `RenameRequested` · `FileOpRequested(Recycle)` · `PropertiesRequested` 를
/// `dispatch`. 비활성 버튼 (BR-O-42) 은 Windows 가 누름을 막지만, 상태가 그새 바뀌었으면 `command_states` 로
/// 다시 확인해 무시한다.
pub(super) fn on_command_button(inner: &Inner, id: u16, button: HWND) {
    let _ = button;
    let pane = inner.active();
    let Some(snapshot) = selection(inner, pane) else {
        log_debug!("명령 모음 단추 {id}: 활성 화면의 선택을 알 수 없어 무시합니다");
        return;
    };
    let states = {
        let state = inner.state.borrow();
        let Some(p) = state.pane(pane) else {
            return;
        };
        command_states(
            snapshot.items.len(),
            state.clipboard,
            p.caps_at(&snapshot.folder),
        )
    };
    let command = match id {
        IDC_TOOLBAR_NEW_FOLDER if states.new_folder => {
            Command::NewFolderRequested(pane, snapshot.surface, snapshot.folder)
        }
        IDC_TOOLBAR_CUT if states.cut => Command::ClipboardRequested(ClipIntent::Cut, snapshot),
        IDC_TOOLBAR_COPY if states.copy => Command::ClipboardRequested(ClipIntent::Copy, snapshot),
        IDC_TOOLBAR_PASTE if states.paste => {
            Command::PasteRequested(pane, Surface::CommandBar, snapshot.folder)
        }
        IDC_TOOLBAR_RENAME if states.rename => Command::RenameRequested(snapshot),
        IDC_TOOLBAR_DELETE if states.delete => Command::FileOpRequested(FileOpRequest {
            kind: FileOpKind::Recycle,
            items: snapshot.items,
            target: None,
            origin: OpOrigin {
                pane,
                surface: Surface::CommandBar,
            },
        }),
        IDC_TOOLBAR_PROPERTIES if states.properties => Command::PropertiesRequested(snapshot),
        _ => {
            log_debug!("명령 모음 단추 {id}: 지금 상태에서 쓸 수 없어 무시합니다 ({states:?})");
            return;
        }
    };
    dispatch(inner, command);
}

/// 화면 반영 (`render` 마다 1번 이상, 상태 반영 뒤): `command_states(선택 수, state.clipboard,
/// pane.folder_caps())` 로 버튼 7개 활성 상태 갱신 (바뀐 것만), 조작 뒤 선택 · 편집 대기 재시도.
pub(super) fn render(inner: &Inner) {
    sync_buttons(inner);
    retry_pending(inner);
}

/// 버튼 활성 (BR-O-42, 속성 P-04): 이동 중 · 검색 준비 중에도 지금 위치 기준. 닫는 중 (창 숨김) 은 하지 않음.
fn sync_buttons(inner: &Inner) {
    let Some(toolbar) = inner.toolbar.get() else {
        return;
    };
    let pane = inner.active();
    let (clipboard, caps) = {
        let state = inner.state.borrow();
        if state.close == CloseState::Closing {
            return;
        }
        let Some(p) = state.pane(pane) else {
            return;
        };
        (state.clipboard, p.folder_caps())
    };
    let count = selection_count(inner, pane);
    let states = command_states(count, clipboard, caps);
    let changed = {
        let mut ui = inner.ops.borrow_mut();
        let changed = ui.states != Some(states);
        ui.states = Some(states);
        changed
    };
    if changed {
        toolbar.set_file_states(&states);
    }
}

/// 활성 화면의 선택 수 (기본 보기 = 개수 조회만, Winder 화면 = C2 선택 공급).
fn selection_count(inner: &Inner, pane: PaneId) -> usize {
    match pane_surface(inner, pane) {
        Surface::DefaultView => inner
            .browser(pane)
            .and_then(|b| b.selected_count())
            .map_or(0, |n| usize::try_from(n).unwrap_or(0)),
        _ => shell_ui::selection(inner, pane).map_or(0, |s| s.items.len()),
    }
}

/// 기본 보기마다 조작 뒤 선택 · 이름 편집 대기를 다시 해 본다 (대기가 없으면 바로 돌아옴).
fn retry_pending(inner: &Inner) {
    for browser in inner.browsers() {
        browser.retry_pending_ops();
    }
}

/// 상태 표시줄 3칸 (`[항목 수, 선택 수, debug 시간]`) 을 그리기 전에 손봄 (`refresh_status`, 1초 주기 + 화면
/// 반영 뒤): 진행 중 Winder 조작이 있으면 셋째 칸 앞에 "파일 작업 {0}건 진행 중" (BR-O-34,
/// [`status::with_file_ops`]). 1초 주기를 함께 써서 조작 뒤 선택 · 편집 대기도 다시 해 본다 (셸 변경 알림이 보기에
/// 늦게 닿고 내용 바뀜 이벤트가 오지 않는 경우).
pub(super) fn status_parts(inner: &Inner, parts: &mut [String; 3]) {
    let count = inner.state.borrow().ops.winder.len();
    parts[2] = status::with_file_ops(count, &parts[2]);
    retry_pending(inner);
}

/// 첫 프레임 뒤 지연 단계 (LC-08 확장): 프로세스 참조 등록 (`keepalive::ProcessRef::register`, 콜백 = 주 창에
/// `WM_APP_REFS` `PostMessage`, LC-26) · 클립보드 변경 알림 등록 (`AddClipboardFormatListener`, LC-27) · 처음
/// 클립보드 상태 1회 (`ClipboardChanged`). 실패 = Warn, 그 기능만 꺼짐.
pub(super) fn after_first_frame(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // 콜백은 아무 스레드에서 불린다: 창 핸들 값만 들고 알림만 보낸다 (받는 쪽이 지금 값을 다시 읽음).
    let raw = hwnd.0 as isize;
    let on_change: Arc<RefsChanged> = Arc::new(move |_refs| {
        // SAFETY: 주 창 핸들 값 (없어진 창이면 실패를 무시), 인수 없는 앱 메시지.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(raw as *mut c_void)),
                WM_APP_REFS,
                WPARAM(0),
                LPARAM(0),
            )
        };
    });
    match ProcessRef::register(on_change) {
        Ok(process_ref) => inner.ops.borrow_mut().process_ref = Some(process_ref),
        Err(error) => log_warn!(
            "셸 프로세스 참조를 등록하지 못했습니다 (창을 닫으면 셸 작업을 기다리지 않음, LC-26): {error}"
        ),
    }
    // SAFETY: 우리 주 창을 클립보드 변경 알림 대상으로 등록 (해제는 teardown).
    match unsafe { AddClipboardFormatListener(hwnd) } {
        Ok(()) => inner.ops.borrow_mut().clipboard_listener = true,
        Err(error) => log_warn!(
            "클립보드 변경 알림을 등록하지 못했습니다 (붙여넣기 단추 상태가 늦게 바뀜, LC-27): {error}"
        ),
    }
    on_clipboard_update(inner);
}

/// `WM_CLIPBOARDUPDATE` (C0 가 오류 경계 · 측정 구간으로 감싸 부름): 형식 존재만 조회
/// (`clipboard::clipboard_state`) → 바뀌었으면 `Command::ClipboardChanged` (BR-O-10). 다른 앱이 클립보드를
/// 가져갔으면 Winder 확정 대상도 지운다.
pub(super) fn on_clipboard_update(inner: &Inner) {
    let clipboard = clipboard::clipboard_state();
    if !owns_clipboard() {
        inner.ops.borrow_mut().clipboard_set = false;
    }
    let changed = inner.state.borrow().clipboard != clipboard;
    if changed {
        dispatch(inner, Command::ClipboardChanged(clipboard));
    }
}

/// 우편함 사건 ([`OpsEvent`]).
pub(super) fn on_event(inner: &Inner, event: OpsEvent) {
    match event {
        OpsEvent::SelectionChanged(pane) => {
            if pane == inner.active() {
                sync_buttons(inner);
                refresh_status(inner);
            }
        }
        OpsEvent::ContentsChanged(pane) => {
            if let Some(browser) = inner.browser(pane) {
                browser.retry_pending_ops();
            }
        }
    }
}

/// 명령 1건을 `reduce` 에 넣기 직전 (`dispatch`, 보기만 하고 바꾸지 않음): 조작 결과
/// (`TaskFinished(TaskKey::Op(_), ..)`) 로그 (NFR-10: 종류 · 출처 화면 · 항목 수 · 결과 · 중단 여부 · 걸린 시간,
/// 완료 · 취소 = Info, 실패 = Warn, `reduce` 는 기록하지 않음), `MenuFailed` Warn (BR-O-25).
pub(super) fn observe_command(inner: &Inner, command: &Command) {
    match command {
        Command::TaskFinished(key @ TaskKey::Op(_), _, outcome) if outcome.is_final() => {
            let submitted = inner.ops.borrow_mut().submitted.remove(key);
            log_op_result(key, submitted.as_ref(), outcome);
        }
        Command::MenuFailed(summary) => {
            log_warn!("Winder 화면 메뉴를 열지 못했습니다 (메뉴 닫힘, BR-O-25): {summary}");
        }
        _ => {}
    }
}

/// 조작 결과 1줄 (NFR-10). 파일 내용은 쓰지 않고 오류 요약 (U1 로그 정책) 만. 완료 · 일부 중단 · 복원 ·
/// 취소 Info 줄은 release 에서도 쓴다 (`log::write_forced`, 결함 D-3: release 기록 수준 = Warn 이상이라
/// `log_info!` 로는 남지 않음). 조작 1건당 1줄이라 흘러넘치지 않는다.
fn log_op_result(key: &TaskKey, submitted: Option<&Submitted>, outcome: &TaskOutcome) {
    let kind = submitted.map_or("unknown", |s| s.kind);
    let surface = submitted
        .and_then(|s| s.surface)
        .map_or_else(|| "-".to_owned(), |s| format!("{s:?}"));
    let items = submitted.map_or(0, |s| s.items);
    let ms = submitted.map_or(0, |s| s.started.elapsed().as_millis());
    let (result, done, aborted) = match outcome {
        TaskOutcome::Completed(CompletedOp::Recycled(record)) => {
            ("completed", record.items.len(), false)
        }
        TaskOutcome::Completed(CompletedOp::Done {
            created, aborted, ..
        }) => ("completed", created.len(), *aborted),
        TaskOutcome::Restored(report) => ("restored", report.restored(), false),
        TaskOutcome::Done => ("completed", 0, false),
        TaskOutcome::Cancelled => ("cancelled", 0, true),
        TaskOutcome::Failed(error) if error.is_cancelled() => ("cancelled", 0, true),
        TaskOutcome::Failed(error) => {
            log_warn!(
                "파일 작업 실패: 종류={kind} 출처={surface} 항목={items} 걸린시간={ms}ms 작업={key:?} 오류={}",
                error.summary()
            );
            return;
        }
        other => {
            log_debug!("파일 작업 결과 (예상 밖 형식): 종류={kind} 작업={key:?} 결과={other:?}");
            return;
        }
    };
    log::write_forced(
        LogLevel::Info,
        &format!(
            "파일 작업 결과: 종류={kind} 출처={surface} 항목={items} 결과={result} 결과항목={done} 중단={aborted} 걸린시간={ms}ms 작업={key:?}"
        ),
    );
}

/// 효과 1건을 실행하기 직전 (`execute`, 보기만 함): `SubmitTask(TaskKey::Op(_))` 의 요청을 기억해 결과 로그에
/// 종류 · 출처 · 항목 수 · 걸린 시간을 넣는다.
pub(super) fn observe_effect(inner: &Inner, effect: &Effect) {
    let Effect::SubmitTask(spec) = effect else {
        return;
    };
    if !spec.key.is_file_op() {
        return;
    }
    let submitted = match &spec.kind {
        TaskKind::FileOp(request) => Submitted {
            kind: request.kind.name(),
            surface: Some(request.origin.surface),
            items: request.items.len(),
            started: Instant::now(),
        },
        TaskKind::RecycleRestore(record) => Submitted {
            kind: "restore",
            surface: None,
            items: record.items.len(),
            started: Instant::now(),
        },
        _ => return,
    };
    inner.ops.borrow_mut().submitted.insert(spec.key, submitted);
}

/// 메시지 루프 번역 전 (키 메시지만, `pre_translate` 의 C2 갈래 뒤 · 단축키 표 앞). `true` = 처리함.
///
/// Ctrl+Shift+N (BR-O-18): 기본 보기는 이 키를 처리하지 않는다 (shell32 기본 보기 가속키 표에 없음, 탐색기 창 ·
/// 파일 대화상자 틀이 처리하는 키, 정적 실측 ui 요약 참조). 포커스가 활성 pane 의 기본 보기 안이면 (이름 편집
/// 상자 제외) Winder 가 새 폴더 (BR-O-17) 로 처리한다. 키 반복은 삼킨다. 키 표 (core `keymap` `View` 맥락) 로
/// 옮기지 않음 (Phase E 결정: 기본 보기 안 이름 편집 상자 제외 · 키 반복 처리를 이 함수가 맡음).
///
/// 붙여넣기 키 (Ctrl+V · Shift+Insert, 결함 D-1): 기본 보기 가속키는 셸 복사를 UI 스레드에서 끝까지 하므로
/// (O24 실측) 명령 모음 붙여넣기와 같은 `PasteRequested` (조작 스레드) 로 처리한다. 판정 = `keys::view_paste_key`
/// (이름 편집 상자 · 기본 보기 밖 · 붙여넣기 단추 비활성 상태 = 예전처럼 넘김).
pub(super) fn pre_translate(inner: &Inner, msg: &MSG) -> bool {
    const KEY_N: usize = b'N' as usize;
    if msg.message != WM_KEYDOWN {
        return false;
    }
    if paste_key(inner, msg) {
        return true;
    }
    if msg.wParam.0 != KEY_N {
        return false;
    }
    if !key_down(VK_CONTROL) || !key_down(VK_SHIFT) || key_down(VK_MENU) {
        return false;
    }
    let pane = inner.active();
    if pane_surface(inner, pane) != Surface::DefaultView {
        return false;
    }
    let Some(browser) = inner.browser(pane) else {
        return false;
    };
    if !browser.contains(msg.hwnd) || is_edit(msg.hwnd) {
        return false;
    }
    // lParam 30번 비트 = 이미 눌려 있던 키 (자동 반복): 새 폴더는 누를 때 1번만.
    if (msg.lParam.0 >> 30) & 1 == 1 {
        return true;
    }
    let folder = {
        let state = inner.state.borrow();
        match state.pane(pane) {
            Some(p) => p.location.clone(),
            None => return false,
        }
    };
    dispatch(
        inner,
        Command::NewFolderRequested(pane, Surface::DefaultView, folder),
    );
    true
}

/// 기본 보기 붙여넣기 키 (결함 D-1). `true` = 처리함 (Winder 붙여넣기 제출 또는 자동 반복 삼킴).
fn paste_key(inner: &Inner, msg: &MSG) -> bool {
    let key = msg.wParam.0 as u16;
    if key != u16::from(b'V') && key != keys::vk::INSERT {
        return false;
    }
    let modifiers = Modifiers {
        ctrl: key_down(VK_CONTROL),
        alt: key_down(VK_MENU),
        shift: key_down(VK_SHIFT),
    };
    let pane = inner.active();
    let in_view = pane_surface(inner, pane) == Surface::DefaultView
        && inner.browser(pane).is_some_and(|b| b.contains(msg.hwnd));
    let place = match (in_view, in_view && is_edit(msg.hwnd)) {
        (true, false) => ViewKeyPlace::View,
        (true, true) => ViewKeyPlace::ViewEdit,
        (false, _) => ViewKeyPlace::Elsewhere,
    };
    let folder = {
        let state = inner.state.borrow();
        let Some(p) = state.pane(pane) else {
            return false;
        };
        let can_paste = command_states(0, state.clipboard, p.caps_at(&p.location)).paste;
        // lParam 30번 비트 = 이미 눌려 있던 키 (자동 반복).
        let repeat = (msg.lParam.0 >> 30) & 1 == 1;
        match keys::view_paste_key(key, modifiers, place, repeat, can_paste) {
            ViewPasteKey::NotOurs => return false,
            ViewPasteKey::Swallow => return true,
            ViewPasteKey::Paste => p.location.clone(),
        }
    };
    log_debug!(
        "기본 보기 붙여넣기 키 → Winder 붙여넣기 (pane {}, D-1)",
        pane.0
    );
    dispatch(
        inner,
        Command::PasteRequested(pane, Surface::DefaultView, folder),
    );
    true
}

/// 현재 선택을 다른 패널로 복사하거나 이동한다.
pub(super) fn transfer(inner: &Inner, moving: bool) {
    use winder_core::{
        fileop::{DropEffect, drop_request},
        strings::{StrKey, text_with},
    };
    let pane = inner.active();
    let Some(src) = selection(inner, pane) else {
        return;
    };
    if src.items.is_empty() {
        return;
    }
    let targets = inner.state.borrow().transfer_targets(&src);
    let target = match targets.as_slice() {
        [] => return,
        [only] => only,
        _ => {
            let verb = if moving {
                StrKey::MoveToPane
            } else {
                StrKey::CopyToPane
            };
            let entries: Vec<_> = targets
                .iter()
                .enumerate()
                .map(|(i, (p, _, name))| {
                    super::menu_item(
                        i as u16 + 1,
                        text_with(verb, &[&(p.0 + 1).to_string(), &name.replace('&', "&&")]),
                        false,
                    )
                })
                .collect();
            let mut pt = windows::Win32::Foundation::POINT::default();
            // SAFETY: 주 창의 화면 좌표 조회.
            let _ =
                unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(inner.hwnd.get(), &mut pt) };
            let Some(id) = super::popup_at(inner, pt.x + 40, pt.y + 80, &entries) else {
                return;
            };
            let Some(target) = targets.get(usize::from(id) - 1) else {
                return;
            };
            target
        }
    };
    let effect = if moving {
        DropEffect::Move
    } else {
        DropEffect::Copy
    };
    if let Some(req) = drop_request(
        OpOrigin {
            pane,
            surface: src.surface,
        },
        &target.1,
        src.items,
        effect,
    ) {
        dispatch(inner, Command::FileOpRequested(req));
    }
}

fn is_edit(hwnd: HWND) -> bool {
    let mut name = [0u16; 16];
    // SAFETY: 창 핸들 값으로 클래스 이름을 지역 버퍼에 읽는다 (길이 = 버퍼 크기).
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    let len = usize::try_from(len).unwrap_or(0).min(name.len());
    String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case("Edit")
}

/// `Effect::SetClipboard` (BR-O-08, LC-27): `clipboard::set_clipboard(items, intent)` (UI 스레드, 메모리 작업만),
/// 실패 = Warn + 기능만 실패. UI 스레드 1회 > 50ms 실측이면 클립보드 전용 스레드 (LC-27 조건부, O24 측정 뒤).
pub(super) fn set_clipboard(inner: &Inner, intent: ClipIntent, items: Vec<ItemId>) {
    match clipboard::set_clipboard(&items, intent) {
        Ok(()) => {
            inner.ops.borrow_mut().clipboard_set = true;
            log_debug!(
                "클립보드에 항목 {}개를 두었습니다 ({intent:?})",
                items.len()
            );
        }
        Err(error) => log_warn!(
            "클립보드에 항목 {}개를 두지 못했습니다 ({intent:?}): {error}",
            items.len()
        ),
    }
}

/// `Effect::ShowProperties` (BR-O-28, AC-08-2): `menu::show_properties(주 창, &target)`. 실패 = Warn.
pub(super) fn show_properties(inner: &Inner, target: PropertiesTarget) {
    let hwnd = inner.hwnd.get();
    if let Err(error) = menu::show_properties(hwnd, &target) {
        log_warn!("속성 창을 열지 못했습니다: {error}");
    }
}

/// `Effect::SelectItems` 중 pane 이 기본 보기를 보이는 경우 (BR-O-36): 첫 항목 = 다른 선택 해제 · 보이게 ·
/// 초점, 나머지 = 선택 추가 (`ExplorerHost::select_items`, 보기에 아직 없으면 잠시 다시 함).
pub(super) fn select_items(inner: &Inner, pane: PaneId, items: Vec<ItemId>) {
    if let Some(browser) = inner.browser(pane) {
        browser.select_items(items);
    }
}

/// `Effect::BeginRename(pane, Surface::DefaultView, item)` (BR-O-14 · 17): 기본 보기 이름 편집 시작
/// (`SVSI_EDIT`, `ExplorerHost::begin_rename`).
pub(super) fn begin_rename(inner: &Inner, pane: PaneId, item: ItemId) {
    if let Some(browser) = inner.browser(pane) {
        browser.begin_rename(item);
    }
}

/// `Effect::HideWindow` (닫는 중 작업 대기, BR-O-37): 주 창 숨김 (`SW_HIDE`, 메시지 루프 · 셸 컨트롤은 그대로).
///
/// BR-O-04 결정: 진행률 · 충돌 대화상자의 부모 (주 창) 를 바꾸지 않는다 (`ShellTaskHandler::set_owner(None)` 하지
/// 않음). 이유: (1) Windows 는 소유 창을 소유자가 최소화될 때만 숨기고 `SW_HIDE` 로는 숨기지 않는다, (2) 소유 창은
/// 조작 제출 때 정해져 숨긴 뒤 바꿔도 진행 중인 조작에는 효과가 없고 숨긴 창으로는 새 조작이 제출되지 않는다,
/// (3) 화면 계층은 실행기 (`Arc<dyn TaskHandler>`) 의 소유 창을 바꿀 수단이 없다 (바꾸려면 연결 줄 필요). 실제
/// 표시는 O24 `closewait` · GUI 통합 실행으로 확인 (함께 숨으면 O24 결과로 부모 없음 연결 추가).
pub(super) fn hide_window(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    let (ops, refs) = {
        let state = inner.state.borrow();
        (state.ops.winder.len(), state.ops.shell_refs)
    };
    // SAFETY: 우리 주 창을 숨긴다 (활성 창 · 작업 표시줄 단추가 사라짐, 창과 자식은 그대로).
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
    log_info!(
        "창을 닫았지만 파일 작업 {ops}건 · 셸 참조 {refs}개가 남아 창만 숨기고 끝나기를 기다립니다 (BR-O-37)"
    );
}

/// `Effect::FlushClipboard` (LC-26 · 27, 종료 직전 `ExitWhenIdle` 앞): Winder 가 클립보드 주인일 때만
/// `clipboard::flush_clipboard`, 실패 = Warn.
pub(super) fn flush_clipboard(inner: &Inner) {
    let set = std::mem::take(&mut inner.ops.borrow_mut().clipboard_set);
    flush_if_owner(set);
}

/// Winder 가 둔 클립보드 데이터가 아직 클립보드에 있으면 확정 (종료 뒤에도 붙여넣을 수 있게).
fn flush_if_owner(set: bool) {
    if !set || !owns_clipboard() {
        return;
    }
    match clipboard::flush_clipboard() {
        Ok(()) => log_debug!("클립보드 내용을 확정했습니다 (종료 뒤에도 붙여넣기 가능)"),
        Err(error) => log_warn!("클립보드 내용을 확정하지 못했습니다: {error}"),
    }
}

/// 지금 클립보드 주인이 이 프로세스인지 (`OleSetClipboard` 가 만든 클립보드 창 = 이 프로세스의 창).
fn owns_clipboard() -> bool {
    // SAFETY: 클립보드 주인 창 핸들 · 그 창의 프로세스 번호만 읽는다 (out 변수는 지역).
    unsafe {
        let Ok(owner) = GetClipboardOwner() else {
            return false;
        };
        if owner.is_invalid() {
            return false;
        }
        let mut process = 0u32;
        GetWindowThreadProcessId(owner, Some(&mut process));
        process == GetCurrentProcessId()
    }
}

/// 선택 공급 (`SelectionSource`, 명령 모음 · 측정 공용): pane 의 활성 화면 선택 · 현재 폴더. 기본 보기 = 보기의
/// 선택 (화면 순서, `ExplorerHost::selected_items`) + pane 의 지금 위치, Winder 화면 (칼럼뷰 창) =
/// `shell_ui::selection` (C2) 결과를 그대로. 화면이 아직 없거나 위치가 없으면 `None`. 트랙 D (`ops_measure.rs`)
/// 가 측정 시나리오에서 부를 수 있다.
pub(super) fn selection(inner: &Inner, pane: PaneId) -> Option<SelectionSnapshot> {
    if pane_surface(inner, pane) != Surface::DefaultView {
        return shell_ui::selection(inner, pane);
    }
    let folder = inner.state.borrow().pane(pane)?.location.clone();
    let items = inner.browser(pane)?.selected_items()?;
    Some(SelectionSnapshot {
        pane,
        surface: Surface::DefaultView,
        folder,
        items,
    })
}

/// 창을 닫는 정리 (`teardown`, `WM_DESTROY` · 만들기 실패, 셸 컨트롤 해제 전): 클립보드 변경 알림 해제, Winder 가
/// 클립보드 주인이면 확정 (`Exit(Normal)` 바로 종료 경로도 여기서 확정됨), 프로세스 참조 해제 (`ProcessRef` 버림 =
/// `SHSetInstanceExplorer(None)`), 창당 상태 비우기.
pub(super) fn teardown(inner: &Inner) {
    let ui = inner.ops.take();
    if ui.clipboard_listener {
        // SAFETY: after_first_frame 에서 등록한 우리 주 창의 알림을 해제한다 (실패 무시).
        let _ = unsafe { RemoveClipboardFormatListener(inner.hwnd.get()) };
    }
    flush_if_owner(ui.clipboard_set);
    if let Some(process_ref) = ui.process_ref {
        let refs = keepalive::shell_refs();
        if refs > 0 {
            log_debug!("셸 참조 {refs}개가 남은 채 프로세스 참조를 해제합니다");
        }
        drop(process_ref);
    }
}
