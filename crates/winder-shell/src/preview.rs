//! check:preview-module — 미리보기 처리기 생성 · 호출은 이 모듈에서만 (프로세스 밖 생성만, U4 BR-C-36).
//! check:worker-module — UI 스레드에서 부르지 않는다: 처리기 조회 · 생성 · 호출은 전용 미리보기 스레드에서만
//! (계획 계약 10, AC-33-4). UI 스레드는 [`PreviewThread::send`] (우편함 + `PostThreadMessageW`) 와 [`cancel_call`] 만.
//!
//! 미리보기 호스트 (LC-39 PreviewHost 의 shell 쪽, LC-40 · 46, U4 NFR Q2-A · Q3-A):
//!
//! - 창당 미리보기 STA 스레드 1개 ([`PreviewThread`], 메시지 루프, `CoEnableCallCancellation`) + 그 스레드가
//!   소유하는 자리 창 (창 클래스 `Winder.PreviewSlot`, 부모 = 화면 계층이 넘긴 창, 사각형 = 부모 클라이언트 좌표)
//! - 명령 = 스레드 우편함 + `PostThreadMessageW` ([`PreviewThread::send`], [`PreviewCommand`]). UI 스레드는
//!   기다리지 않는다. 한 번에 꺼낸 명령 중 뒤에 `Load` · `Unload` · `Quit` 이 있는 `Load` 는 건너뛴다 (결과
//!   없음, 화면 계층은 마지막 `Load` 의 세대만 기다림)
//! - 처리기 조회 (`AssocQueryStringW` `ASSOCSTR_SHELLEXTENSION`, 확장자) → `CoCreateInstance(CLSCTX_LOCAL_SERVER)`
//!   만 ([`create_handler`], 생성 실패 = 프로세스 안 전용 처리기 포함 `NoHandler`) → 초기화 (스트림 → 항목 →
//!   파일, 지원하는 것 없음 = `NoHandler`) → `SetWindow` · `SetRect` · `DoPreview` → 자리 창 보임 → 결과
//!   ([`PreviewReport`]) 를 [`PreviewSink`] 로 (화면 계층이 `Command::PreviewReported` 로 바꿈, 세대가 다르면 버림)
//! - 오류 · 패닉 = 오류 경계 (`guard`) → 처리기 해제 · 자리 창 숨김 → `Failed(요약)`. `NoHandler` · `Failed` 면
//!   자리 창은 숨겨 둔다 (화면 계층의 썸네일 · 아이콘이 보이게)
//! - `Unload` = 처리기 해제 + 자리 창 숨김 → `Unloaded` (로딩한 대상이 있을 때만). `Resize` = 자리 창 위치 · 크기
//!   + 처리기 `SetRect`
//! - 시간 상한: 화면 계층이 core `preview_watch` 판정대로 [`cancel_call`] (`CoCancelCall`) · [`PreviewThread::abandon`].
//!   버린 스레드는 막힌 호출에서 돌아오면 결과를 보내지 않고 해제 · 자리 창 파괴 · 종료한다
//! - debug 오류 주입 [`PreviewFault`] (`crate::probe::arm_preview_fault`, LC-46): 처리기 조회 앞 1곳. `Hang` =
//!   이 스레드의 취소 이벤트를 기다림 ([`cancel_call`] 이 신호)

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use winder_core::error::{AppError, AppResult};
use winder_core::preview::{PreviewOutcome, PreviewSlot};
use winder_core::task::ItemId;
use windows::Win32::Foundation::{
    CO_E_CANCEL_DISABLED, E_NOINTERFACE, HINSTANCE, HWND, LPARAM, LRESULT, RECT,
    RPC_E_CALL_CANCELED, RPC_E_CALL_COMPLETE, RPC_E_NO_CONTEXT, WPARAM,
};
use windows::Win32::System::Com as com;
use windows::Win32::System::Com::{
    CoCancelCall, CoDisableCallCancellation, CoEnableCallCancellation, IStream, STGM_READ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_DEFAULTTOSTAR, ASSOCF_NOTRUNCATE, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW,
    BHID_Stream, IInitializeWithItem, IPreviewHandler, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetParent, MSG,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNA,
    SWP_NOACTIVATE, SWP_NOZORDER, SetParent, SetWindowPos, ShowWindow, TranslateMessage, WM_APP,
    WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
};
use windows::core::{GUID, HSTRING, IUnknown, Interface, PWSTR, w};

use crate::boundary::{ShellResultExt, catch_panic, guard};
use crate::com::ComApartment;
use crate::pidl::Pidl;
use crate::sync::OwnedHandle;

/// 미리보기 처리기 셸 확장 GUID (`IPreviewHandler` 의 IID, `ShellEx` 키 이름).
const PREVIEW_HANDLER_KEY: windows::core::PCWSTR = w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}");
/// 우편함에 명령이 있음 (스레드 메시지, 창 없음).
const WM_PREVIEW_WAKE: u32 = WM_APP + 0x50;

/// 미리보기 스레드 명령 (LC-39).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewCommand {
    /// 처리기 로딩. `parent` = 자리 창의 부모 창 핸들 값 (`HWND` 는 스레드 사이로 보낼 수 없어 값으로),
    /// `rect` = 부모 클라이언트 좌표 (픽셀), `generation` = 결과 대조용 (화면 계층 발급).
    Load {
        /// 처리기 자리.
        slot: PreviewSlot,
        /// 대상 항목.
        item: ItemId,
        /// 부모 창 핸들 값.
        parent: isize,
        /// 자리 사각형.
        rect: RECT,
        /// 세대.
        generation: u64,
    },
    /// 자리 크기 · 위치 변경 (부모 클라이언트 좌표).
    Resize(RECT),
    /// 처리기 해제 (자리 창 숨김). 결과 = `PreviewOutcome::Unloaded`.
    Unload,
    /// 스레드 종료 (해제 후).
    Quit,
}

/// 미리보기 스레드 결과 (미리보기 스레드에서 [`PreviewSink`] 로 보냄).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewReport {
    /// 처리기 자리.
    pub slot: PreviewSlot,
    /// 대상 항목.
    pub item: ItemId,
    /// `PreviewCommand::Load` 의 세대.
    pub generation: u64,
    /// 결과.
    pub outcome: PreviewOutcome,
}

/// 결과 받는 함수 (미리보기 스레드에서 부름: 화면 계층 우편함에 넣고 창을 깨우기만).
pub type PreviewSink = dyn Fn(PreviewReport) + Send + Sync;

/// UI 스레드와 미리보기 스레드가 함께 보는 값.
#[derive(Default)]
struct Shared {
    mailbox: Mutex<VecDeque<PreviewCommand>>,
    abandoned: AtomicBool,
    slot_window: AtomicIsize,
}

impl Shared {
    fn mailbox(&self) -> MutexGuard<'_, VecDeque<PreviewCommand>> {
        self.mailbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_abandoned(&self) -> bool {
        self.abandoned.load(Ordering::SeqCst)
    }
}

/// 창당 미리보기 STA 스레드 (첫 필요 시 시작, 막히면 버리고 새로 시작, LC-39 · 40). 버리면 (Drop) `Quit` 을
/// 보내고 기다리지 않는다.
pub struct PreviewThread {
    thread_id: u32,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for PreviewThread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewThread")
            .field("thread_id", &self.thread_id)
            .field("abandoned", &self.shared.is_abandoned())
            .finish()
    }
}

impl PreviewThread {
    /// 스레드 시작 (COM STA · 호출 취소 · 메시지 큐 준비가 끝난 뒤 돌아옴).
    pub fn start(sink: Arc<PreviewSink>) -> AppResult<Self> {
        let shared = Arc::new(Shared::default());
        let (ready_tx, ready_rx) = mpsc::channel::<AppResult<u32>>();
        let thread_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("winder-preview".to_owned())
            .spawn(move || run_thread(thread_shared, sink, ready_tx))
            .map_err(|e| AppError::io(format!("미리보기 스레드를 시작하지 못했습니다: {e}")))?;
        let thread_id = ready_rx
            .recv()
            .map_err(|_| AppError::io("미리보기 스레드가 준비 전에 끝났습니다"))??;
        Ok(Self { thread_id, shared })
    }

    /// 명령 보내기 (우편함 + `PostThreadMessageW`, 기다리지 않음). 스레드가 끝났으면 오류.
    pub fn send(&self, command: PreviewCommand) -> AppResult<()> {
        self.shared.mailbox().push_back(command);
        self.wake()
    }

    fn wake(&self) -> AppResult<()> {
        // SAFETY: 스레드 메시지 (창 없음), 인수 없음. 대상 스레드가 끝났으면 실패를 돌려준다.
        unsafe { PostThreadMessageW(self.thread_id, WM_PREVIEW_WAKE, WPARAM(0), LPARAM(0)) }
            .or_shell("미리보기 스레드에 명령 알리기")
    }

    /// 스레드 ID ([`cancel_call`] 대상).
    pub fn thread_id(&self) -> u32 {
        self.thread_id
    }

    /// 자리 창 핸들 값 (아직 없으면 0). 화면 계층은 비동기 호출 (`ShowWindowAsync` · `SWP_ASYNCWINDOWPOS`) 에만
    /// 쓴다 (버린 스레드의 자리 창 숨김 등).
    pub fn slot_window(&self) -> isize {
        self.shared.slot_window.load(Ordering::SeqCst)
    }

    /// 버림 (LC-40): 스레드에 버림 표시만 하고 기다리지 않는다. 스레드는 막힌 호출에서 돌아오면 결과를 보내지
    /// 않고 해제 · 종료한다 (그사이 결과가 나와도 세대로 버려진다).
    pub fn abandon(self) {
        self.shared.abandoned.store(true, Ordering::SeqCst);
    }
}

impl Drop for PreviewThread {
    fn drop(&mut self) {
        if !self.shared.is_abandoned() {
            self.shared.mailbox().push_back(PreviewCommand::Quit);
        }
        // 끝난 스레드면 실패 (할 일 없음).
        let _ = self.wake();
    }
}

/// 미리보기 스레드별 취소 이벤트 (debug `Hang` 주입이 기다림, [`cancel_call`] 이 신호).
fn cancel_events() -> MutexGuard<'static, HashMap<u32, Arc<OwnedHandle>>> {
    static EVENTS: OnceLock<Mutex<HashMap<u32, Arc<OwnedHandle>>>> = OnceLock::new();
    EVENTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// 미리보기 스레드의 진행 중 처리기 호출 취소 (`CoCancelCall`, LC-40). 감시 쪽 (UI 스레드 타이머) 에서 부름.
/// 취소할 호출이 없음 (`RPC_E_NO_CONTEXT` · `E_NOINTERFACE`) · 이미 끝남 = 성공 (할 일 없음), 그 밖의 실패 = 오류.
pub fn cancel_call(thread_id: u32) -> AppResult<()> {
    let event = cancel_events().get(&thread_id).cloned();
    if let Some(event) = &event {
        event.set();
    }
    // SAFETY: 스레드 ID 값만 넘긴다 (서버 완료를 기다리지 않음 = 0초).
    match unsafe { CoCancelCall(thread_id, 0) } {
        Ok(()) => Ok(()),
        Err(error)
            if [
                E_NOINTERFACE,
                RPC_E_NO_CONTEXT,
                RPC_E_CALL_COMPLETE,
                RPC_E_CALL_CANCELED,
            ]
            .contains(&error.code()) =>
        {
            Ok(())
        }
        Err(error) if error.code() == CO_E_CANCEL_DISABLED && event.is_some() => Ok(()),
        Err(error) => Err(error).or_shell("미리보기 처리기 호출 취소"),
    }
}

/// 확장자 (`.txt` 처럼 점 포함) 의 미리보기 처리기 CLSID (`AssocQueryStringW`, 없으면 `None`).
pub fn handler_clsid(extension: &str) -> Option<GUID> {
    if !extension.starts_with('.') || extension.len() < 2 {
        return None;
    }
    let extension = HSTRING::from(extension);
    let mut buffer = [0u16; 64];
    let mut len = buffer.len() as u32;
    // SAFETY: NUL 종료 확장자 · 정적 GUID 문자열, 출력 = 지역 버퍼와 그 길이 (문자 수).
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_DEFAULTTOSTAR | ASSOCF_NOTRUNCATE,
            ASSOCSTR_SHELLEXTENSION,
            &extension,
            PREVIEW_HANDLER_KEY,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    };
    if hr.is_err() {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]);
    let hex = text.trim().trim_start_matches('{').trim_end_matches('}');
    let value = u128::from_str_radix(&hex.replace('-', ""), 16).ok()?;
    (hex.len() == 36).then(|| GUID::from_u128(value))
}

/// 처리기 생성 (BR-C-36, U4 NFR Q2-A): 프로세스 밖 (Windows 미리보기 대리 프로세스) 으로만. 프로세스 안 전용
/// 등록 · 대리 프로세스 실행 실패 = 오류 (호출자는 `NoHandler` 로 처리).
pub fn create_handler(clsid: &GUID) -> AppResult<IUnknown> {
    // SAFETY: CLSID 참조 (호출 동안 유효), 집합 없음, 프로세스 밖 서버만.
    unsafe { com::CoCreateInstance(clsid, None, com::CLSCTX_LOCAL_SERVER) }
        .or_shell("미리보기 처리기 만들기")
}

/// 미리보기 스레드 본체: 준비 → 메시지 루프 → 정리.
fn run_thread(shared: Arc<Shared>, sink: Arc<PreviewSink>, ready: mpsc::Sender<AppResult<u32>>) {
    let _ = catch_panic("미리보기 스레드", move || {
        let apartment = match ComApartment::sta() {
            Ok(apartment) => apartment,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        // SAFETY: COM 을 초기화한 이 스레드, 예약 인수 없음.
        let enabled = unsafe { CoEnableCallCancellation(None) };
        if let Err(error) = enabled.or_shell("미리보기 호출 취소 켜기") {
            let _ = ready.send(Err(error));
            return;
        }
        let mut msg = MSG::default();
        // SAFETY: 이 스레드의 메시지 큐를 만든다 (꺼내지 않음, msg 는 지역 변수).
        let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
        // SAFETY: 인수 없음.
        let thread_id = unsafe { GetCurrentThreadId() };
        let cancel = match OwnedHandle::event(false) {
            Ok(event) => Arc::new(event),
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        cancel_events().insert(thread_id, Arc::clone(&cancel));
        let _ = ready.send(Ok(thread_id));
        let mut host = Host {
            shared,
            sink,
            cancel,
            window: None,
            handler: None,
            current: None,
        };
        host.run();
        host.shutdown();
        cancel_events().remove(&thread_id);
        // SAFETY: 위에서 켠 이 스레드의 호출 취소를 끈다.
        let _ = unsafe { CoDisableCallCancellation(None) };
        drop(apartment);
    });
}

/// 로딩한 대상 (결과 · `Unloaded` 보고용).
struct Target {
    slot: PreviewSlot,
    item: ItemId,
    generation: u64,
}

/// 미리보기 스레드 상태 (이 스레드 밖으로 나가지 않음).
struct Host {
    shared: Arc<Shared>,
    sink: Arc<PreviewSink>,
    /// 취소 이벤트 (debug `Hang` 주입만 기다림, release 에서는 등록만).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    cancel: Arc<OwnedHandle>,
    window: Option<HWND>,
    handler: Option<IPreviewHandler>,
    current: Option<Target>,
}

impl Host {
    /// 메시지 루프 (`Quit` · 버림 · `WM_QUIT` 까지). 자리 창 · 처리기 창 메시지와 COM 호출도 여기서 처리.
    fn run(&mut self) {
        let mut msg = MSG::default();
        loop {
            if self.shared.is_abandoned() {
                return;
            }
            // SAFETY: 이 스레드의 모든 메시지, msg 는 지역 변수.
            let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if got.0 <= 0 {
                return;
            }
            if msg.hwnd.is_invalid() && msg.message == WM_PREVIEW_WAKE {
                if !self.drain() {
                    return;
                }
                continue;
            }
            // SAFETY: 방금 꺼낸 메시지를 그대로 넘긴다.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// 우편함 명령 처리. `false` = 스레드 종료 (`Quit` · 버림).
    fn drain(&mut self) -> bool {
        let commands: Vec<PreviewCommand> = self.shared.mailbox().drain(..).collect();
        for (index, command) in commands.iter().enumerate() {
            if self.shared.is_abandoned() {
                return false;
            }
            let superseded = commands[index + 1..].iter().any(|later| {
                matches!(
                    later,
                    PreviewCommand::Load { .. } | PreviewCommand::Unload | PreviewCommand::Quit
                )
            });
            match command {
                PreviewCommand::Load {
                    slot,
                    item,
                    parent,
                    rect,
                    generation,
                } => {
                    if !superseded {
                        self.load(*slot, item, *parent, *rect, *generation);
                    }
                }
                PreviewCommand::Resize(rect) => self.resize(*rect),
                PreviewCommand::Unload => self.unload(),
                PreviewCommand::Quit => return false,
            }
        }
        !self.shared.is_abandoned()
    }

    fn report(&self, target: &Target, outcome: PreviewOutcome) {
        if self.shared.is_abandoned() {
            return;
        }
        let report = PreviewReport {
            slot: target.slot,
            item: target.item.clone(),
            generation: target.generation,
            outcome,
        };
        let sink = Arc::clone(&self.sink);
        let _ = catch_panic("미리보기 결과 전달", move || sink(report));
    }

    fn load(
        &mut self,
        slot: PreviewSlot,
        item: &ItemId,
        parent: isize,
        rect: RECT,
        generation: u64,
    ) {
        self.release_handler();
        self.hide();
        let target = Target {
            slot,
            item: item.clone(),
            generation,
        };
        let result = guard("미리보기 처리기 로딩", || {
            self.show_preview(item, parent, rect)
        });
        let outcome = match result {
            Ok(true) => PreviewOutcome::Shown,
            Ok(false) => PreviewOutcome::NoHandler,
            Err(error) => {
                self.release_handler();
                self.hide();
                PreviewOutcome::Failed(error.to_string())
            }
        };
        self.report(&target, outcome);
        self.current = Some(target);
    }

    /// 처리기 조회 · 생성 · 초기화 · 표시. `Ok(false)` = 처리기 없음.
    fn show_preview(&mut self, item: &ItemId, parent: isize, rect: RECT) -> AppResult<bool> {
        #[cfg(debug_assertions)]
        self.inject_fault()?;
        let pidl = Pidl::from_item_id(item)?;
        let Some(clsid) = item_extension(&pidl).and_then(|ext| handler_clsid(&ext)) else {
            return Ok(false);
        };
        let Ok(unknown) = create_handler(&clsid) else {
            return Ok(false);
        };
        let Ok(handler) = unknown.cast::<IPreviewHandler>() else {
            return Ok(false);
        };
        if !initialize(&unknown, &pidl)? {
            return Ok(false);
        }
        let window = self.ensure_window(parent, rect)?;
        let client = client_rect(rect);
        // SAFETY: 살아 있는 처리기 (프록시), 이 스레드 소유 자리 창, 지역 사각형.
        unsafe { handler.SetWindow(window, &client) }.or_shell("미리보기 처리기 창 지정")?;
        // SAFETY: 위와 같음.
        unsafe { handler.SetRect(&client) }.or_shell("미리보기 처리기 크기 지정")?;
        self.handler = Some(handler.clone());
        // SAFETY: 초기화 · 창 지정을 마친 처리기.
        unsafe { handler.DoPreview() }.or_shell("미리보기 표시")?;
        if self.shared.is_abandoned() {
            return Ok(true);
        }
        // SAFETY: 이 스레드 소유 자리 창 (활성화 없이 보임).
        let _ = unsafe { ShowWindow(window, SW_SHOWNA) };
        Ok(true)
    }

    /// debug 오류 주입 (LC-46): 처리기 조회 앞 1곳.
    #[cfg(debug_assertions)]
    fn inject_fault(&self) -> AppResult<()> {
        use crate::boundary::shell_error;
        match crate::probe::preview_fault() {
            None => Ok(()),
            Some(PreviewFault::Panic) => panic!("미리보기 처리기 오류 주입 (패닉, NFR-08)"),
            Some(PreviewFault::ComError) => Err(shell_error(
                windows::Win32::Foundation::E_FAIL,
                "미리보기 처리기 오류 주입 (COM 오류, NFR-08)",
            )),
            Some(PreviewFault::Hang) => {
                // 이전에 남은 신호를 비우고, 취소 (`cancel_call`) 신호까지 기다린다.
                let _ = self.cancel.wait(Some(std::time::Duration::ZERO));
                self.cancel.wait(None);
                Err(shell_error(
                    RPC_E_CALL_CANCELED,
                    "미리보기 처리기 오류 주입 (멈춤 취소됨, NFR-08)",
                ))
            }
        }
    }

    fn resize(&mut self, rect: RECT) {
        let Some(window) = self.window else {
            return;
        };
        // SAFETY: 이 스레드 소유 자리 창, 부모 클라이언트 좌표.
        let _ = unsafe {
            SetWindowPos(
                window,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if let Some(handler) = &self.handler {
            let client = client_rect(rect);
            let _ = guard("미리보기 처리기 크기 변경", || {
                // SAFETY: 살아 있는 처리기, 지역 사각형.
                unsafe { handler.SetRect(&client) }.or_shell("미리보기 처리기 크기 지정")
            });
        }
    }

    fn unload(&mut self) {
        self.release_handler();
        self.hide();
        if let Some(target) = self.current.take() {
            self.report(&target, PreviewOutcome::Unloaded);
        }
    }

    /// 처리기 해제 (`Unload` 후 참조 놓기, 오류 · 패닉은 경계에서 기록만).
    fn release_handler(&mut self) {
        if let Some(handler) = self.handler.take() {
            let _ = guard("미리보기 처리기 해제", || {
                // SAFETY: 살아 있는 처리기.
                unsafe { handler.Unload() }.or_shell("미리보기 처리기 해제")
            });
        }
    }

    fn hide(&self) {
        if let Some(window) = self.window {
            // SAFETY: 이 스레드 소유 자리 창.
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
        }
    }

    /// 자리 창 (없으면 만듦, 부모가 바뀌면 옮김) 을 `rect` 에 둔다 (숨긴 채).
    fn ensure_window(&mut self, parent: isize, rect: RECT) -> AppResult<HWND> {
        let parent = HWND(parent as *mut c_void);
        let window = match self.window {
            Some(window) => {
                // SAFETY: 이 스레드 소유 자리 창.
                let current = unsafe { GetParent(window) }.unwrap_or_default();
                if current != parent {
                    // SAFETY: 이 스레드 소유 자리 창, 화면 계층이 넘긴 부모 창.
                    unsafe { SetParent(window, Some(parent)) }
                        .or_shell("미리보기 자리 창 옮기기")?;
                }
                window
            }
            None => {
                let window = create_slot_window(parent, rect)?;
                self.window = Some(window);
                self.shared
                    .slot_window
                    .store(window.0 as isize, Ordering::SeqCst);
                window
            }
        };
        // SAFETY: 이 스레드 소유 자리 창, 부모 클라이언트 좌표.
        unsafe {
            SetWindowPos(
                window,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .or_shell("미리보기 자리 창 배치")?;
        Ok(window)
    }

    /// 스레드 끝 정리: 처리기 해제, 자리 창 파괴.
    fn shutdown(&mut self) {
        self.release_handler();
        self.current = None;
        if let Some(window) = self.window.take() {
            self.shared.slot_window.store(0, Ordering::SeqCst);
            // SAFETY: 이 스레드가 만든 자리 창, 1번만 파괴.
            let _ = unsafe { DestroyWindow(window) };
        }
    }
}

/// 처리기 초기화 (스트림 → 항목 → 파일 순, 처리기가 지원하는 첫 방식). `Ok(false)` = 지원 방식 없음.
fn initialize(handler: &IUnknown, pidl: &Pidl) -> AppResult<bool> {
    if let Ok(init) = handler.cast::<IInitializeWithStream>() {
        let item = pidl.shell_item()?;
        // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음, 정적 처리기 GUID (읽기 스트림).
        let stream: IStream =
            unsafe { item.BindToHandler(None, &BHID_Stream) }.or_shell("미리보기 스트림 열기")?;
        // SAFETY: 살아 있는 처리기 · 스트림, 읽기 전용.
        unsafe { init.Initialize(&stream, STGM_READ.0) }
            .or_shell("미리보기 처리기 초기화 (스트림)")?;
        return Ok(true);
    }
    if let Ok(init) = handler.cast::<IInitializeWithItem>() {
        let item = pidl.shell_item()?;
        // SAFETY: 살아 있는 처리기 · 셸 항목, 읽기 전용.
        unsafe { init.Initialize(&item, STGM_READ.0) }.or_shell("미리보기 처리기 초기화 (항목)")?;
        return Ok(true);
    }
    if let (Ok(init), Some(path)) = (
        handler.cast::<IInitializeWithFile>(),
        pidl.file_system_path(),
    ) {
        let path = HSTRING::from(path);
        // SAFETY: 살아 있는 처리기, NUL 종료 경로 (호출 동안 유효), 읽기 전용.
        unsafe { init.Initialize(&path, STGM_READ.0) }.or_shell("미리보기 처리기 초기화 (파일)")?;
        return Ok(true);
    }
    Ok(false)
}

/// 항목의 확장자 (`.` 포함, 폴더 안 파싱 이름 기준). 없으면 `None`.
fn item_extension(pidl: &Pidl) -> Option<String> {
    let name = pidl.name(SIGDN_PARENTRELATIVEPARSING).ok()?;
    let at = name.rfind('.')?;
    (at > 0 && at + 1 < name.len()).then(|| name[at..].to_owned())
}

/// 부모 좌표 사각형 → 자리 창 클라이언트 사각형 (원점 0, 0).
fn client_rect(rect: RECT) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: (rect.right - rect.left).max(0),
        bottom: (rect.bottom - rect.top).max(0),
    }
}

/// 자리 창 프로시저 (기본 처리만, 처리기 창이 내용을 그린다).
extern "system" fn slot_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: 창 관리자가 넘긴 인수 그대로.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 자리 창 만들기 (창 클래스 `Winder.PreviewSlot` 는 프로세스에서 1번 등록, 숨긴 채 생성).
fn create_slot_window(parent: HWND, rect: RECT) -> AppResult<HWND> {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    let class = w!("Winder.PreviewSlot");
    // SAFETY: 이 실행 파일 모듈 핸들 (해제하지 않음).
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None) }.or_shell("모듈 핸들")?.0);
    let registered = *REGISTERED.get_or_init(|| {
        let info = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(slot_window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        // SAFETY: 지역 클래스 정보 (정적 이름 · 프로시저).
        unsafe { RegisterClassExW(&info) != 0 }
    });
    if !registered {
        return Err(AppError::io(
            "미리보기 자리 창 클래스를 등록하지 못했습니다",
        ));
    }
    // SAFETY: 등록한 클래스, 화면 계층이 넘긴 부모 창, 지역 좌표 (숨긴 자식 창, 부모 알림 없음).
    unsafe {
        CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            class,
            None,
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            Some(parent),
            None,
            Some(instance),
            None,
        )
    }
    .or_shell("미리보기 자리 창 만들기")
}

/// debug 오류 주입 (LC-46, NFR-08): 미리보기 스레드 처리기 호출 앞 1곳. 켜기 · 끄기 = `crate::probe`.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewFault {
    /// 의도적 패닉 → 오류 경계 → `Failed`.
    Panic,
    /// COM 오류 반환 → `Failed`.
    ComError,
    /// 끝나지 않는 대기 (취소 가능 대기) → 시간 감시 → `cancel_call` 로 풀림.
    Hang,
}
