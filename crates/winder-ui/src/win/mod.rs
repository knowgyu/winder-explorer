//! 창 · 렌더 경계 (Win32 · COM). `unsafe` 는 이 모듈 아래에만 두고 블록마다 `// SAFETY:` 를 단다.
//!
//! 공통 도구: 창 클래스 등록 · 자식 창 만들기, 창 프로시저 패닉 경계 (BR-F-14), UI 스레드로 보내는 사건
//! ([`UiEvent`], LC-04 우편함), 시스템 글꼴 (GDI · DirectWrite), GDI 그리기 (팔레트 색만, BR-F-63).

pub(crate) mod address;
pub(crate) mod app;
pub(crate) mod banner;
pub(crate) mod column;
// U4 (계획 Step C12): 세부 정보 창 내용 (C-26, 트랙 UP).
pub(crate) mod details;
pub(crate) mod explorer;
pub(crate) mod icon_button;
pub(crate) mod icons;
pub(crate) mod motion;
pub(crate) mod nav_buttons;
// U4 (계획 Step C12): 미리보기 처리기 자리 (LC-39 화면 쪽, 트랙 UP). UC ↔ UP 경계 = 이 모듈의 공개 함수.
pub(crate) mod preview_host;
pub(crate) mod probe;
pub(crate) mod quick_jump;
pub(crate) mod render;
pub(crate) mod search_box;
pub(crate) mod settings_dialog;
pub(crate) mod sidebar_top;
// U4 (계획 Step C12): 창 오른쪽 패널 · 경계 (LC-44, 트랙 UP).
pub(crate) mod side_panel;
pub(crate) mod status;
pub(crate) mod theme;
pub(crate) mod toolbar;
pub(crate) mod tree;
// U3 (계획 Step O12): 숨긴 기본 보기 (LC-32). 내용은 트랙 C2 (Step O18) 가 채운다.
pub(crate) mod undo_view;
pub(crate) mod watcher;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use winder_core::error::{AppError, AppResult};
use winder_core::state::Command;
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::Rgb;
use winder_shell::boundary::{self, ShellResultExt};
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BACKGROUND_MODE, BeginPaint, CreateFontIndirectW, CreateSolidBrush, DRAW_TEXT_FORMAT,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
    EndPaint, FillRect, HBRUSH, HDC, HFONT, HGDIOBJ, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, HMENU, IDC_ARROW, LoadCursorW, MB_ICONERROR,
    MB_OK, MB_SETFOREGROUND, MSG, MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS, MessageBoxW, MoveWindow,
    MsgWaitForMultipleObjectsEx, NONCLIENTMETRICSW, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW,
    PostMessageW, PostQuitMessage, QS_SENDMESSAGE, RegisterClassExW, SPI_GETNONCLIENTMETRICS,
    SW_HIDE, SW_SHOWNA, SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASS_STYLES,
    WNDCLASSEXW, WNDPROC,
};
use windows::core::{HSTRING, PCWSTR};

use crate::geometry::{BASE_DPI, Rect};
use crate::mailbox::Mailbox;

/// 우편함 알림 (작업 결과 · 셸 이벤트, LC-04).
pub(crate) const WM_APP_MAILBOX: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
/// 첫 프레임 뒤 지연 단계 (작업 스레드 2 ~ 4, 실행 단축키 상태, 트리 즐겨찾기 루트, LC-08).
pub(crate) const WM_APP_AFTER_FIRST_FRAME: u32 = WM_APP_MAILBOX + 1;
/// 칼럼뷰 창: 이름 입력 끝내기 (포커스를 잃은 Edit 를 알림 처리 밖에서 없앰). `WM_APP_MAILBOX + 2` 는 U1 시험
/// 패널 아이콘 요청에 썼던 값 (C20 삭제).
pub(crate) const WM_APP_RENAME_END: u32 = WM_APP_MAILBOX + 3;
/// 교체된 기본 보기 강제 해제 1개 (U2 LC-17, BR-N-47, wparam = pane 번호). 메시지 1회에 1개씩.
pub(crate) const WM_APP_RETIRE: u32 = WM_APP_MAILBOX + 20;
/// 셸 프로세스 참조 수 변화 (U3 LC-26, BR-O-38). 아무 스레드 (`keepalive::ProcessRef` 콜백) 가 주 창에
/// `PostMessage` 한다. 값 (wparam · lparam) 은 쓰지 않고 받는 쪽이 `keepalive::shell_refs()` 로 최신 값을 읽는다
/// (여러 스레드가 보낸 알림의 도착 순서가 바뀌어도 마지막 값이 맞게).
pub(crate) const WM_APP_REFS: u32 = WM_APP_MAILBOX + 4;
/// U5 pane 대기열 일 1개 (LC-49, NFR Design Q1-A · Q2-A: 메시지 1회에 셸 보기 1개 생성 · 해제).
pub(crate) const WM_APP_SPLIT: u32 = WM_APP_MAILBOX + 21;

/// 다른 스레드 · COM 콜백이 UI 스레드로 보내는 사건 (BR-F-36: UI 상태는 UI 스레드만 바꾼다).
#[derive(Debug)]
pub(crate) enum UiEvent {
    /// `reduce` 에 넣을 명령 (작업 결과 · 실행 단축키 결과 · 앱이 보낸 명령).
    Command(Command),
    /// 기본 보기 이동 이벤트 (UI 스레드 콜백에서 PIDL 을 복사해 둔 것, 보낸 보기 번호 포함).
    Browser(PaneId, crate::nav::BrowserSerial, BrowserEvent),
    /// 폴더 트리 선택 변경 (`user` = 클릭 · 키 입력 뒤 2초 안, BR-F-80).
    TreeSelection {
        /// 사용자 선택인지.
        user: bool,
    },
    /// 빠른 이동 기록 · 알려진 폴더 · 드라이브 읽기 결과 (U12).
    JumpData(Box<app::jump_ui::JumpData>),
    /// 빠른 액세스 고정 폴더 다시 읽은 결과 (U17, 실패 = None).
    PinnedFolders(Option<Vec<(String, String)>>),
    /// 빠른 이동에서 고른 경로 확인 결과 (U12).
    JumpChosen {
        /// 경로.
        path: String,
        /// 확인 결과.
        check: winder_shell::known::FolderCheck,
        /// 새 탭으로 (거짓 = 이동에 실패한 경로의 기록 정리만).
        new_tab: bool,
    },
    /// 이름 검색 결과 화면에 새로 생긴 항목의 확인 결과.
    ResultsChecked {
        /// 검색 번호.
        id: u64,
        /// 검색에 맞는 항목.
        items: Vec<ItemId>,
        /// 확인 끝.
        last: bool,
    },
    /// 폴더 트리 노드가 늘었음 (`OnAfterExpand` · `OnItemAdded`, 따라가기 계속, U2 BR-N-42).
    TreeExpanded,
    /// U3 파일 조작 화면 사건 (트랙 C1 `app/ops.rs` 가 정의 · 처리, 계획 Step O12 연결).
    Ops(app::ops::OpsEvent),
    /// U4 미리보기 스레드 결과 (`winder_shell::preview` 의 결과 함수가 미리보기 스레드에서 보냄, LC-39). 세대
    /// 대조 · `PreviewReported` 변환은 트랙 UP (`app/preview_ui.rs` `on_report`, 계획 Step C12 연결).
    Preview(winder_shell::preview::PreviewReport),
}

/// 기본 보기 이동 이벤트 (`IExplorerBrowserEvents`, BR-F-83).
#[derive(Debug)]
pub(crate) enum BrowserEvent {
    /// `OnNavigationPending`.
    Pending,
    /// `OnNavigationComplete` (`at` = 콜백 시각, `ready` 측정).
    Complete {
        /// 도착 폴더 PIDL.
        id: Option<ItemId>,
        /// 콜백 시각.
        at: Instant,
    },
    /// `OnNavigationFailed`.
    Failed {
        /// 실패한 폴더 PIDL.
        id: Option<ItemId>,
    },
    /// 폴더 보기 열거 끝 (`DShellFolderViewEvents` `EnumDone`, U2 LC-20 측정 지점 `enum_done`).
    EnumDone {
        /// 이벤트 시각.
        at: Instant,
    },
    /// 기본 보기 자체 조작으로 보기 상태가 바뀌었을 수 있음 (되읽기 계기, U2 BR-N-21).
    ViewChanged,
    /// 기본 동작 가로채기: 단일 선택 zip 안으로 이동 (U2 BR-N-37).
    OpenFolder(Location),
}

/// 우편함에 넣고 필요하면 주 창에 알림 1회 (아무 스레드). `Send + Sync`.
#[derive(Debug, Clone)]
pub(crate) struct Sender {
    mailbox: Arc<Mailbox<UiEvent>>,
    hwnd: Arc<AtomicIsize>,
}

impl Sender {
    pub(crate) fn new() -> Self {
        Self {
            mailbox: Arc::new(Mailbox::new()),
            hwnd: Arc::new(AtomicIsize::new(0)),
        }
    }

    pub(crate) fn mailbox(&self) -> &Mailbox<UiEvent> {
        &self.mailbox
    }

    /// 사건 보내기.
    pub(crate) fn send(&self, event: UiEvent) {
        if self.mailbox.push(event) {
            self.post();
        }
    }

    /// 알림 메시지 1개 (창이 아직 없으면 [`Sender::attach`] 가 보낸다).
    pub(crate) fn post(&self) {
        let raw = self.hwnd.load(Ordering::SeqCst);
        if raw != 0 {
            // SAFETY: 주 창 핸들 값 (없어진 창이면 실패를 무시), 인수 없는 앱 메시지.
            let _ =
                unsafe { PostMessageW(Some(hwnd_from(raw)), WM_APP_MAILBOX, WPARAM(0), LPARAM(0)) };
        }
    }

    /// 알림 받을 창 지정. 그 전에 쌓인 사건이 있으면 알린다.
    pub(crate) fn attach(&self, hwnd: HWND) {
        self.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        if !self.mailbox.is_empty() {
            self.post();
        }
    }

    /// 알림을 끊는다 (창이 없어진 뒤).
    pub(crate) fn detach(&self) {
        self.hwnd.store(0, Ordering::SeqCst);
    }
}

pub(crate) fn hwnd_from(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

// ---------- UI 스레드 패닉 (BR-F-14) ----------

thread_local! {
    /// 창 프로시저 · 메시지 루프에서 잡은 첫 패닉 (꺼내 가기 전까지).
    static PANIC: RefCell<Option<AppError>> = const { RefCell::new(None) };
    /// 이 스레드에서 패닉이 있었는지. 패닉을 꺼내 간 뒤에도 남아, 안내창 · 정리 중에도 우리 처리를 하지 않고
    /// 기본 처리만 하게 한다 (패닉 뒤에는 계속 실행하지 않음).
    static PANICKED: Cell<bool> = const { Cell::new(false) };
}

/// 이 스레드에서 창 프로시저 · 메시지 루프 패닉이 있었는지.
pub(crate) fn panicked() -> bool {
    PANICKED.try_with(Cell::get).unwrap_or(true)
}

/// 패닉 기록 (첫 패닉만) + 메시지 루프 끝내기 요청 (종료 코드 4). 중첩 모달 루프 (메뉴 · 크기 조절 등)
/// 안에서 일어나도 `WM_QUIT` 로 빠져나온다.
pub(crate) fn record_panic(error: AppError) {
    let _ = PANICKED.try_with(|flag| flag.set(true));
    let _ = PANIC.try_with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut()
            && slot.is_none()
        {
            *slot = Some(error);
        }
    });
    // SAFETY: 이 스레드 메시지 큐에 WM_QUIT 를 넣는다 (인수 = 종료 코드).
    unsafe { PostQuitMessage(i32::from(winder_core::startup::ExitCode::Panic.code())) };
}

/// 기록된 패닉을 꺼낸다 (패닉 표시는 남는다).
pub(crate) fn take_panic() -> Option<AppError> {
    PANIC
        .try_with(|slot| slot.try_borrow_mut().ok().and_then(|mut s| s.take()))
        .ok()
        .flatten()
}

/// BR-F-14 안내창 (메시지 루프 밖, 소유 창 없음) 을 띄우고 닫힐 때까지 기다린다.
///
/// 안내창은 새 스레드 (빈 메시지 큐) 에서 띄운다: UI 스레드 큐에는 패닉 때 보낸 종료 요청 (`WM_QUIT`) 이
/// 남아 있고 셸 컨트롤 보조 창이 그것을 꺼냈다 다시 넣기도 해, UI 스레드에서 띄우면 안내창의 모달 루프가
/// 보이자마자 끝난다 (실측: 미리 꺼내도 절반쯤 바로 닫힘). 기다리는 동안 UI 스레드는 다른 스레드가 보낸 (Send)
/// 메시지만 처리한다 (보낸 쪽이 멈추지 않게, 우리 창 프로시저는 패닉 뒤 기본 처리만 함).
pub(crate) fn show_panic_dialog() {
    let spawned = std::thread::Builder::new()
        .name("winder-panic-dialog".to_owned())
        .spawn(|| {
            let text = HSTRING::from(winder_core::startup::PANIC_EXIT_MESSAGE);
            // SAFETY: 소유 창 없는 안내창 (이 스레드 전용 큐), 문자열은 호출 동안 유효.
            unsafe {
                MessageBoxW(
                    None,
                    &text,
                    windows::core::w!("Winder"),
                    MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
                )
            };
        });
    let Ok(dialog) = spawned else {
        // 스레드를 못 만들면 안내 없이 끝낸다 (패닉은 이미 로그에 있음).
        return;
    };
    let thread = HANDLE(dialog.as_raw_handle());
    loop {
        // SAFETY: 안내 스레드 핸들 (`dialog` 가 소유, 아래 join 전까지 유효), 보낸 메시지가 오면 깬다.
        let woke = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&[thread]),
                INFINITE,
                QS_SENDMESSAGE,
                MSG_WAIT_FOR_MULTIPLE_OBJECTS_EX_FLAGS(0),
            )
        };
        if woke.0 != WAIT_OBJECT_0.0 + 1 {
            // 안내 스레드 끝 (또는 대기 실패: join 으로 마저 기다린다).
            break;
        }
        let mut msg = MSG::default();
        // SAFETY: 보낸 메시지만 처리한다 (큐에서 아무것도 꺼내지 않음, msg 는 지역 변수).
        let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) };
    }
    let _ = dialog.join();
}

/// 창 프로시저 공통 경계 (BR-F-14): 패닉이면 기록하고 기본 처리. 패닉 뒤에는 UI 상태가 손상됐을 수
/// 있으므로 우리 처리를 하지 않고 기본 처리만 한다 (안내 대화상자는 메시지 루프 밖에서).
pub(crate) fn guarded(
    name: &str,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    body: impl FnOnce() -> LRESULT,
) -> LRESULT {
    if panicked() {
        return default_proc(hwnd, msg, wparam, lparam);
    }
    match boundary::catch_panic(name, body) {
        Ok(result) => result,
        Err(error) => {
            record_panic(error);
            default_proc(hwnd, msg, wparam, lparam)
        }
    }
}

/// `DefWindowProcW`.
pub(crate) fn default_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: 창 프로시저가 받은 인수를 그대로 넘긴다.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ---------- 창 클래스 · 자식 창 ----------

/// U4 창 클래스 등록 (계획 Step C12): 칼럼뷰 창 (트랙 UC, 두 번 클릭 = 열 너비 맞춤 · 열기), 오른쪽 패널 · 경계
/// (트랙 UP). 미리보기 자리 창 (`Winder.PreviewSlot`) 은 미리보기 스레드가 등록한다.
pub(crate) fn register_u4_classes() -> AppResult<()> {
    use crate::ids::{CLASS_COLUMN_VIEW, CLASS_SIDE_DIVIDER, CLASS_SIDE_PANEL};
    use windows::Win32::UI::WindowsAndMessaging::CS_DBLCLKS;
    register_class(
        CLASS_COLUMN_VIEW,
        Some(column::column_view_proc),
        CS_DBLCLKS,
    )?;
    register_class(
        CLASS_SIDE_PANEL,
        Some(side_panel::side_panel_proc),
        RESIZE_REDRAW,
    )?;
    register_class(
        CLASS_SIDE_DIVIDER,
        Some(side_panel::divider_proc),
        WNDCLASS_STYLES(0),
    )
}

/// 그릴 때 너비로 배치를 계산하는 자식 창 클래스 스타일: 크기가 바뀌면 전체를 다시 그린다 (FR-31, 이슈 #5).
pub(crate) const RESIZE_REDRAW: WNDCLASS_STYLES = WNDCLASS_STYLES(
    windows::Win32::UI::WindowsAndMessaging::CS_HREDRAW.0
        | windows::Win32::UI::WindowsAndMessaging::CS_VREDRAW.0,
);

/// 이 exe 모듈 핸들.
pub(crate) fn instance() -> AppResult<HINSTANCE> {
    // SAFETY: None = 이 프로세스의 exe 모듈 (해제 불필요).
    let module = unsafe { GetModuleHandleW(None) }.or_shell("모듈 핸들 읽기")?;
    Ok(module.into())
}

/// 창 클래스 등록 (이미 있으면 그대로).
pub(crate) fn register_class(name: &str, proc: WNDPROC, style: WNDCLASS_STYLES) -> AppResult<()> {
    let class = HSTRING::from(name);
    // SAFETY: 시스템 커서 (모듈 없음).
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.or_shell("커서 읽기")?;
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style,
        lpfnWndProc: proc,
        hInstance: instance()?,
        hCursor: cursor,
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    // SAFETY: 크기를 채운 구조체, 클래스 이름 문자열은 호출 동안 유효 (등록 시 복사됨).
    if unsafe { RegisterClassExW(&wc) } == 0 {
        // SAFETY: 바로 앞 호출의 마지막 오류.
        let error = unsafe { GetLastError() };
        if error != ERROR_CLASS_ALREADY_EXISTS {
            return Err(boundary::win32_error(
                error,
                &format!("창 클래스 등록 {name}"),
            ));
        }
    }
    Ok(())
}

/// 창 만들기 (위치 · 크기 0, 배치는 따로).
pub(crate) fn create_window(
    class: &str,
    text: &str,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    parent: Option<HWND>,
    id: u16,
) -> AppResult<HWND> {
    let class = HSTRING::from(class);
    let text = HSTRING::from(text);
    let menu = parent.map(|_| HMENU(usize::from(id) as *mut c_void));
    // SAFETY: 등록된 (또는 시스템) 클래스 이름 · 제목 문자열은 호출 동안 유효, 자식 창이면 메뉴 자리에
    // 컨트롤 ID 를 넣는 문서화된 방식, 만들기 인수 없음.
    unsafe {
        CreateWindowExW(
            ex_style,
            &class,
            &text,
            style,
            0,
            0,
            0,
            0,
            parent,
            menu,
            Some(instance()?),
            None,
        )
    }
    .or_shell("창 만들기")
}

/// 클라이언트 영역.
pub(crate) fn client_rect(hwnd: HWND) -> Rect {
    let mut rect = RECT::default();
    // SAFETY: 살아 있는 창 핸들 (아니면 실패 → 빈 사각형), out 변수는 지역.
    let _ = unsafe { GetClientRect(hwnd, &mut rect) };
    Rect::new(rect.left, rect.top, rect.right, rect.bottom)
}

/// 창 DPI (0 이면 96).
pub(crate) fn window_dpi(hwnd: HWND) -> u32 {
    // SAFETY: 창 핸들 값만 넘긴다 (없는 창 = 0).
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { BASE_DPI } else { dpi }
}

/// 창 위치 · 크기 (부모 클라이언트 좌표).
pub(crate) fn place(hwnd: HWND, rect: Rect) {
    if hwnd.is_invalid() {
        return;
    }
    // MoveWindow(..., true)는 크기가 같아도 동기식으로 다시 그릴 수 있다.
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::{GetParent, GetWindowRect},
    };
    let mut bounds = RECT::default();
    // SAFETY: 자식 창 위치를 지역 변수에 받아 부모 좌표로 비교한다. 조회 실패 시 원래 배치를 수행한다.
    unsafe {
        if GetWindowRect(hwnd, &mut bounds).is_ok()
            && bounds.right - bounds.left == rect.width()
            && bounds.bottom - bounds.top == rect.height()
            && let Ok(parent) = GetParent(hwnd)
        {
            let mut pt = POINT {
                x: bounds.left,
                y: bounds.top,
            };
            if ScreenToClient(parent, &mut pt).as_bool() && pt.x == rect.left && pt.y == rect.top {
                return;
            }
        }
    }
    // SAFETY: 우리 자식 창 (없어진 창이면 실패를 무시), 다시 그림.
    let _ = unsafe { MoveWindow(hwnd, rect.left, rect.top, rect.width(), rect.height(), true) };
}

/// 보이기 · 감추기 (활성화하지 않음).
pub(crate) fn set_visible(hwnd: HWND, visible: bool) {
    if hwnd.is_invalid() {
        return;
    }
    // 부모가 감춰져 있어도 자식 자체의 표시 상태를 비교한다.
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_VISIBLE};
    // SAFETY: 이 UI 스레드가 소유한 자식 창의 스타일 조회.
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if style != 0 && (style & WS_VISIBLE.0 != 0) == visible {
        return;
    }
    // SAFETY: 우리 창 핸들, 문서화된 표시 명령.
    let _ = unsafe { ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE }) };
}

/// 창 제목 · 컨트롤 글자.
pub(crate) fn set_text(hwnd: HWND, text: &str) {
    if hwnd.is_invalid() {
        return;
    }
    // SAFETY: 우리 창 핸들, NUL 로 끝나는 문자열 (HSTRING) 은 호출 동안 유효.
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
}

/// 컨트롤 글자 읽기 (U6 설정 창).
pub(crate) fn get_text(hwnd: HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW};
    if hwnd.is_invalid() {
        return String::new();
    }
    // SAFETY: 우리 창 핸들.
    let length = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    // SAFETY: 우리 창 핸들, 지역 버퍼.
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied.min(length)])
}
pub(crate) fn rect_to_win(rect: Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

// ---------- 시스템 글꼴 ----------

/// 시스템 메시지 글꼴 (`NONCLIENTMETRICSW.lfMessageFont`) 을 `dpi` 크기로.
fn message_logfont(dpi: u32) -> Option<windows::Win32::Graphics::Gdi::LOGFONTW> {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: 크기를 채운 구조체의 주소 · 크기를 넘긴다 (읽기만, 설정 변경 없음).
    unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            size_of::<NONCLIENTMETRICSW>() as u32,
            Some((&mut metrics as *mut NONCLIENTMETRICSW).cast::<c_void>()),
            0,
            dpi,
        )
    }
    .ok()?;
    Some(metrics.lfMessageFont)
}

/// DirectWrite 용 시스템 기본 글꼴 (이름, 96 DPI 기준 크기 = DIP). 읽지 못하면 Segoe UI 9pt.
pub(crate) fn system_font() -> (String, f32) {
    match message_logfont(BASE_DPI) {
        Some(font) => {
            let len = font
                .lfFaceName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(font.lfFaceName.len());
            let name = String::from_utf16_lossy(&font.lfFaceName[..len]);
            let size = font.lfHeight.unsigned_abs() as f32;
            if name.is_empty() || size <= 0.0 {
                ("Segoe UI".to_owned(), 12.0)
            } else {
                (name, size)
            }
        }
        None => ("Segoe UI".to_owned(), 12.0),
    }
}

/// GDI 글꼴 (Drop 에서 지움).
#[derive(Debug)]
pub(crate) struct GdiFont(HFONT);

impl GdiFont {
    /// 시스템 메시지 글꼴을 `dpi` 크기로.
    pub(crate) fn message(dpi: u32) -> Option<Self> {
        let logfont = message_logfont(dpi)?;
        // SAFETY: 위에서 채운 LOGFONTW, 결과는 Drop 에서 DeleteObject.
        let font = unsafe { CreateFontIndirectW(&logfont) };
        (!font.is_invalid()).then_some(Self(font))
    }

    /// 메시지 글꼴을 키우고 굵기를 바꾼 글꼴 (설정 창 제목 등, U10).
    pub(crate) fn message_sized(dpi: u32, percent: i32, weight: i32) -> Option<Self> {
        let mut logfont = message_logfont(dpi)?;
        logfont.lfHeight = logfont.lfHeight * percent / 100;
        logfont.lfWeight = weight;
        // SAFETY: 위에서 채운 LOGFONTW, 결과는 Drop 에서 DeleteObject.
        let font = unsafe { CreateFontIndirectW(&logfont) };
        (!font.is_invalid()).then_some(Self(font))
    }

    pub(crate) fn handle(&self) -> HFONT {
        self.0
    }

    /// `WM_SETFONT` 인수.
    pub(crate) fn wparam(&self) -> WPARAM {
        WPARAM(self.0.0 as usize)
    }
}

impl Drop for GdiFont {
    fn drop(&mut self) {
        // SAFETY: CreateFontIndirectW 로 만든 글꼴, 1번만 지운다 (쓰는 컨트롤보다 오래 살게 보관).
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

/// 단색 붓 (Drop 에서 지움, `WM_CTLCOLOR*` 응답용).
#[derive(Debug)]
pub(crate) struct SolidBrush(HBRUSH);

impl SolidBrush {
    pub(crate) fn new(color: Rgb) -> Self {
        // SAFETY: 팔레트 색으로 붓을 만든다 (실패 = 무효 핸들, Drop 에서 무시).
        Self(unsafe { CreateSolidBrush(COLORREF(color.to_colorref())) })
    }

    pub(crate) fn handle(&self) -> HBRUSH {
        self.0
    }
}

impl Drop for SolidBrush {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: CreateSolidBrush 로 만든 붓, 1번만 지운다.
            let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
        }
    }
}

// ---------- GDI 그리기 (팔레트 색만, BR-F-63) ----------

/// `BeginPaint` ~ `EndPaint` 구간.
pub(crate) struct Painter {
    hwnd: HWND,
    paint: PAINTSTRUCT,
    hdc: HDC,
    /// 먼저 없어져야 (= 화면으로 옮겨져야) `EndPaint` 를 부를 수 있다.
    buffer: Option<PaintBuffer>,
}

thread_local! {
    /// [`Painter::begin`] 의 `BeginPaint` 안에서 배경 지우기 메시지를 받는 창.
    static BEGINNING: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) };
}

/// `WM_ERASEBKGND` 가 우리 [`Painter::begin`] 때문에 온 것인지: 곧 버퍼에 배경부터 모두 그리므로 화면을 먼저
/// 지우면 깜빡인다. 단추가 부모 바탕을 빌릴 때 보내는 것 (다른 DC) 은 아니다.
pub(crate) fn erase_deferred(hwnd: HWND) -> bool {
    BEGINNING.with(std::cell::Cell::get) == hwnd
}

impl Painter {
    /// 메모리에 다 그린 뒤 한 번에 화면으로 옮긴다 (배경만 칠해진 중간 모습이 보이지 않음). 창 전체를 그리는
    /// `WM_PAINT` 에 쓴다.
    pub(crate) fn begin(hwnd: HWND) -> Self {
        let previous = BEGINNING.with(|b| b.replace(hwnd));
        let mut painter = Self::direct(hwnd);
        BEGINNING.with(|b| b.set(previous));
        let area = painter.paint.rcPaint;
        painter.buffer = PaintBuffer::new(painter.hdc, area);
        painter
    }

    /// 화면에 바로 그린다: 스왑 체인이 그리는 창, 일부만 덧그리는 창.
    pub(crate) fn direct(hwnd: HWND) -> Self {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: WM_PAINT 처리 중인 우리 창, 구조체는 이 값이 보관해 EndPaint 에 넘긴다.
        let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
        Self {
            hwnd,
            paint,
            hdc,
            buffer: None,
        }
    }

    pub(crate) fn hdc(&self) -> HDC {
        self.buffer.as_ref().map_or(self.hdc, |b| b.hdc)
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.buffer = None;
        // SAFETY: BeginPaint 와 짝을 맞춘다.
        let _ = unsafe { EndPaint(self.hwnd, &self.paint) };
    }
}

/// 대상 DC 의 한 구역을 대신하는 메모리 DC (같은 좌표). 없어질 때 그 구역을 한 번에 옮긴다.
pub(crate) struct PaintBuffer {
    handle: isize,
    hdc: HDC,
}

impl PaintBuffer {
    /// 만들지 못하면 (빈 구역 · 자원 부족) `None` = 대상에 바로 그리면 된다. 내용은 비어 있으므로 부르는 쪽이 구역
    /// 전체를 배경부터 칠한다 (화면에서 복사해 오면 시작 첫 그리기가 40 ms 쯤 느려진다, 실측).
    pub(crate) fn new(target: HDC, area: RECT) -> Option<Self> {
        use windows::Win32::UI::Controls::{
            BPBF_COMPATIBLEBITMAP, BeginBufferedPaint, BufferedPaintInit,
        };
        thread_local! {
            // 이 스레드의 버퍼를 다시 쓰게 한다 (그릴 때마다 비트맵을 만들지 않음).
            static READY: bool = {
                // SAFETY: 스레드마다 1번. 스레드가 끝날 때까지 쓴다.
                unsafe { BufferedPaintInit() }.is_ok()
            };
        }
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if target.is_invalid() || width <= 0 || height <= 0 || !READY.with(|r| *r) {
            return None;
        }
        let mut hdc = HDC::default();
        // SAFETY: 그리는 중인 DC 와 지역 사각형, out 은 지역 변수.
        let handle =
            unsafe { BeginBufferedPaint(target, &area, BPBF_COMPATIBLEBITMAP, None, &mut hdc) };
        if handle == 0 || hdc.is_invalid() {
            return None;
        }
        Some(Self { handle, hdc })
    }

    pub(crate) fn hdc(&self) -> HDC {
        self.hdc
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        // SAFETY: BeginBufferedPaint 와 짝을 맞춘다 (대상으로 옮기고 버퍼를 돌려준다).
        let _ = unsafe { windows::Win32::UI::Controls::EndBufferedPaint(self.handle, true) };
    }
}

/// 사각형 칠하기.
pub(crate) fn fill(hdc: HDC, rect: Rect, color: Rgb) {
    if hdc.is_invalid() || rect.is_empty() {
        return;
    }
    let brush = SolidBrush::new(color);
    // SAFETY: 그리는 중인 DC, 지역 사각형, 방금 만든 붓 (Drop 에서 지움).
    unsafe { FillRect(hdc, &rect_to_win(rect), brush.handle()) };
}

/// 한 줄 글자 (세로 가운데, 넘치면 말줄임).
pub(crate) fn text(hdc: HDC, value: &str, rect: Rect, color: Rgb, font: Option<&GdiFont>) {
    text_with(hdc, value, rect, color, font, DT_LEFT);
}

/// 한 줄 글자 (정렬 지정).
pub(crate) fn text_with(
    hdc: HDC,
    value: &str,
    rect: Rect,
    color: Rgb,
    font: Option<&GdiFont>,
    align: DRAW_TEXT_FORMAT,
) {
    if hdc.is_invalid() || rect.is_empty() || value.is_empty() {
        return;
    }
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    let mut area = rect_to_win(rect);
    // SAFETY: 그리는 중인 DC 에 글꼴 · 색을 고르고 끝나면 이전 글꼴로 돌린다. 문자열 · 사각형은 지역.
    unsafe {
        let previous = font.map(|f| SelectObject(hdc, HGDIOBJ(f.handle().0)));
        SetTextColor(hdc, COLORREF(color.to_colorref()));
        SetBkMode(hdc, BACKGROUND_MODE(1)); // TRANSPARENT
        DrawTextW(
            hdc,
            &mut wide,
            &mut area,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if let Some(previous) = previous {
            SelectObject(hdc, previous);
        }
    }
}

/// exe 의 앱 아이콘 그룹 리소스 번호 (`crates/winder-app/build.rs` 의 `ICON_GROUP_ID`).
const APP_ICON_ID: usize = 1;

/// 창 제목 표시줄 · 작업 표시줄 · Alt+Tab 아이콘 (FR-32, US-43). 리소스가 없으면 (시험 exe 등) 그대로 둔다.
/// `LR_SHARED` 라 시스템이 해제한다.
pub(crate) fn set_app_icon(hwnd: HWND, dpi: u32) {
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, LoadImageW, SM_CXICON, SM_CXSMICON,
        SendMessageW, WM_SETICON,
    };
    let Ok(module) = instance() else {
        return;
    };
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: 시스템 지표 조회 (값만 읽음).
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) };
        // SAFETY: 이 exe 모듈의 번호 리소스 (MAKEINTRESOURCE), 공유 아이콘이라 해제하지 않는다.
        let Ok(icon) = (unsafe {
            LoadImageW(
                Some(module),
                PCWSTR(APP_ICON_ID as *const u16),
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            )
        }) else {
            return;
        };
        // SAFETY: 우리 주 창에 아이콘 핸들을 넘긴다 (이전 값은 공유 아이콘이라 버려도 됨).
        unsafe {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0 as isize)),
            )
        };
    }
}

/// 만든 글꼴의 실제 글꼴 이름이 `name` 인지 (설치되지 않은 글꼴은 GDI 가 다른 글꼴로 바꿔 만든다).
pub(crate) fn font_face_is(font: HFONT, name: &str) -> bool {
    use windows::Win32::Graphics::Gdi::{GetDC, GetTextFaceW, ReleaseDC};
    let mut buffer = [0u16; 64];
    // SAFETY: 화면 DC 를 빌려 글꼴을 고르고 이름을 읽은 뒤 이전 글꼴로 돌리고 DC 를 돌려준다.
    let len = unsafe {
        let hdc = GetDC(None);
        if hdc.is_invalid() {
            return false;
        }
        let previous = SelectObject(hdc, HGDIOBJ(font.0));
        let len = GetTextFaceW(hdc, Some(&mut buffer));
        SelectObject(hdc, previous);
        ReleaseDC(None, hdc);
        len
    };
    let len = usize::try_from(len).unwrap_or(0).min(buffer.len());
    let face = String::from_utf16_lossy(&buffer[..len]);
    face.trim_end_matches('\0').eq_ignore_ascii_case(name)
}
