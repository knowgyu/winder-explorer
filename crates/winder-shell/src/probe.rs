//! 기술 검증 · 측정 보조 (debug 검증 메뉴의 TV 실행기, 계획 Step M21 · M25). `winder-app` 은 `unsafe` 를
//! 쓰지 않으므로 검증에 필요한 Win32 호출을 여기 모은다. 모두 작업 스레드 (검증 작업) 에서 부르며, 창은
//! 핸들 값 (`isize`) 으로 주고받는다 (`HWND` 는 스레드 사이로 보낼 수 없음).
//!
//! | 항목 | 쓰는 곳 | 내용 |
//! | --- | --- | --- |
//! | [`ResponsivenessProbe`] | TV-03 · 05 · 07 | 다른 스레드에서 주 창에 `WM_NULL` 을 250ms 제한으로 계속 보내 UI 스레드가 메시지를 처리하지 못한 가장 긴 구간과 응답 없음 표시 (`IsHungAppWindow`) 를 잰다 (S6 방식) |
//! | [`frame_attributes`] | TV-01 | 주 창 DWM 속성 (다크 모드 제목 표시줄 · 배경 종류) 읽기 |
//! | [`top_level_windows`] · [`close_window`] · [`wait_process_exit`] | TV-02 | 실행 단축키로 뜬 새 Winder 창 · 상주 프로세스의 보이는 창 세기, 시험이 연 창 닫기 |
//! | [`send_chord`] | TV-02 | 합성 키 입력 (`SendInput`) 1회. 사용자 입력과 같은 경로라 다른 앱에 갈 수 있으므로 검증 메뉴에서 사용자가 직접 시작한 경우에만 쓴다 |
//! | [`post_key`] | TV-05 | 우리 창에 키 메시지 게시 (시스템 입력 아님, 다른 앱에 가지 않음) |
//! | [`simple_item_id`] | TV-07 | 네트워크 · 파일 시스템을 건드리지 않고 경로 문자열로 PIDL 만들기 (응답 없는 서버 항목) |
//! | [`menu_summary`] | TV-03 · 07 | 클래식 전체 메뉴를 화면에 띄우지 않고 만들어 요약 + 만드는 시간 (이 스레드) |
//! | [`window_text`] · [`window_responds`] · [`terminate_process`] | TV-02 (U2 Ctrl+N, NFR-07) | 새 창 제목 (위치) 읽기, 응답 확인, 시험이 연 프로세스 1개 강제 종료 |
//! | [`view_windows`] · [`post_context_menu`] · [`cancel_mode`] · [`notify_folder_removed`] | TV-03 · 07 (U2) | 기본 보기 안 창 (폴더 보기 · 항목 창) 찾기, 키보드식 메뉴 열기 · 닫기, 셸 변경 알림 보내기 (패닉 주입 · 기본 보기 안 이동) |
//! | [`PanicSite`] · [`arm_panic`] · [`fire_panic`] (debug) | TV-03 (NFR-08) | 경계 안 지점에 의도적 패닉 1회 주입 |
//! | [`OpPanicSite`] · [`arm_op_panic`] · [`fire_op_panic`] (debug) | U3 (NFR-08) | 진행 알림 · 드롭 대상 의도적 패닉 1회 주입 (계획 Step O7 · O8) |
//! | [`arm_preview_fault`] · [`preview_fault`] (debug) | U4 TV-07 확장 (NFR-08, LC-46) | 미리보기 스레드 처리기 호출 앞 오류 주입 (`crate::preview::PreviewFault`, 계획 Step C2 골격 · C8 연결) |
//! | [`PaneFault`] · [`arm_pane_fault`] · [`pane_fault`] (debug) | U5 NFR-06 (LC-53) | 한 pane 의 폴더 · 열 열거 작업을 취소 신호까지 멈춤 (다른 pane · 트리 · 레이아웃 조작 응답성 측정) |
//!
//! 키보드 훅 · 입력 감시는 쓰지 않는다 (NFR-18).

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::hotkey::HotkeyCombo;
use winder_core::task::ItemId;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{SHCNE_RMDIR, SHCNF_PATHW, SHChangeNotify, SHSimpleIDListFromPath};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetParent, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_CANCELMODE, WM_CLOSE, WM_CONTEXTMENU, WM_KEYDOWN, WM_KEYUP, WM_NULL,
};
use windows::core::{BOOL, HSTRING};

use crate::boundary::ShellResultExt;
use crate::menu::{ContextMenu, MenuSummary};
use crate::pidl::Pidl;
use crate::sync::OwnedHandle;

fn hwnd_from(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

// ---------- UI 응답 확인 (S6 방식) ----------

/// 응답 확인 제한 시간 (이 안에 답이 없으면 그동안 UI 스레드가 메시지를 처리하지 못한 것).
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
/// 확인 간격.
pub const PROBE_INTERVAL: Duration = Duration::from_millis(50);

/// 응답 확인 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Responsiveness {
    /// 답하지 못한 가장 긴 구간 (0 = 모든 확인에 [`PROBE_TIMEOUT`] 안에 답함). 근사값: 확인 1회가 시간 초과로
    /// 끝난 구간만 센다.
    pub longest_stall: Duration,
    /// Windows 가 창을 응답 없음으로 표시한 적이 있음 (`IsHungAppWindow`, 약 5초 무응답).
    pub hung: bool,
    /// 확인 횟수.
    pub probes: u32,
}

/// 주 창 응답 확인 스레드 (S6 의 감시 스레드). 버리면 멈춘다.
pub struct ResponsivenessProbe {
    stop: Arc<AtomicBool>,
    longest_ms: Arc<AtomicU64>,
    hung: Arc<AtomicBool>,
    probes: Arc<AtomicU32>,
    thread: Option<JoinHandle<()>>,
}

impl ResponsivenessProbe {
    /// `hwnd` (UI 스레드 창 핸들 값) 확인을 시작한다. 부르는 스레드는 그 UI 스레드가 아니어야 한다.
    pub fn start(hwnd: isize) -> AppResult<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let longest_ms = Arc::new(AtomicU64::new(0));
        let hung = Arc::new(AtomicBool::new(false));
        let probes = Arc::new(AtomicU32::new(0));
        let (s, l, h, p) = (
            Arc::clone(&stop),
            Arc::clone(&longest_ms),
            Arc::clone(&hung),
            Arc::clone(&probes),
        );
        let thread = std::thread::Builder::new()
            .name("winder-verify-probe".to_owned())
            .spawn(move || probe_loop(hwnd, &s, &l, &h, &p))
            .map_err(|e| AppError::io(format!("응답 확인 스레드: {e}")))?;
        Ok(Self {
            stop,
            longest_ms,
            hung,
            probes,
            thread: Some(thread),
        })
    }

    /// 지금까지의 값을 지운다 (구간 측정 시작).
    pub fn reset(&self) {
        self.longest_ms.store(0, Ordering::SeqCst);
        self.hung.store(false, Ordering::SeqCst);
        self.probes.store(0, Ordering::SeqCst);
    }

    /// 마지막 [`ResponsivenessProbe::reset`] 뒤의 값.
    pub fn read(&self) -> Responsiveness {
        Responsiveness {
            longest_stall: Duration::from_millis(self.longest_ms.load(Ordering::SeqCst)),
            hung: self.hung.load(Ordering::SeqCst),
            probes: self.probes.load(Ordering::SeqCst),
        }
    }
}

impl Drop for ResponsivenessProbe {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn probe_loop(
    raw: isize,
    stop: &AtomicBool,
    longest_ms: &AtomicU64,
    hung: &AtomicBool,
    probes: &AtomicU32,
) {
    let hwnd = hwnd_from(raw);
    let mut stalled_since: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        let mut result = 0usize;
        // SAFETY: 창 핸들 값 (없어진 창이면 0 을 돌려받음), 인수 없는 WM_NULL, 결과 변수는 지역.
        let answered = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                PROBE_TIMEOUT.as_millis() as u32,
                Some(&mut result),
            )
        }
        .0 != 0;
        probes.fetch_add(1, Ordering::SeqCst);
        // SAFETY: 창 핸들 값 조회만.
        if unsafe { IsHungAppWindow(hwnd) }.as_bool() {
            hung.store(true, Ordering::SeqCst);
        }
        match (answered, stalled_since) {
            (false, None) => stalled_since = Some(Instant::now() - PROBE_TIMEOUT),
            (true, Some(_)) => stalled_since = None,
            _ => {}
        }
        if let Some(since) = stalled_since {
            longest_ms.fetch_max(since.elapsed().as_millis() as u64, Ordering::SeqCst);
        }
        std::thread::sleep(PROBE_INTERVAL);
    }
}

// ---------- 창 · 프로세스 ----------

/// DWM 창 속성 (TV-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameAttributes {
    /// 다크 모드 제목 표시줄 (`DWMWA_USE_IMMERSIVE_DARK_MODE`). BR-F-60: `false`.
    pub dark_title_bar: bool,
    /// 배경 종류 (`DWMWA_SYSTEMBACKDROP_TYPE`: 1 = 없음, 2 = Mica, 0 = 자동). BR-F-62: 2 (고대비 = 1).
    pub backdrop: i32,
}

/// 창의 DWM 속성 읽기.
pub fn frame_attributes(hwnd: isize) -> AppResult<FrameAttributes> {
    let hwnd = hwnd_from(hwnd);
    let mut dark = BOOL(0);
    // SAFETY: 창 핸들 값, 속성 크기만큼의 지역 변수.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&mut dark as *mut BOOL).cast::<c_void>(),
            size_of::<BOOL>() as u32,
        )
    }
    .or_shell("DWM 다크 모드 속성 읽기")?;
    let mut backdrop = 0i32;
    // SAFETY: 위와 같음 (DWM_SYSTEMBACKDROP_TYPE = 32비트 정수).
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&mut backdrop as *mut i32).cast::<c_void>(),
            size_of::<i32>() as u32,
        )
    }
    .or_shell("DWM 배경 종류 읽기")?;
    Ok(FrameAttributes {
        dark_title_bar: dark.as_bool(),
        backdrop,
    })
}

/// 최상위 창 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopWindow {
    /// 창 핸들 값.
    pub hwnd: isize,
    /// 프로세스 ID.
    pub pid: u32,
    /// 창 클래스 이름.
    pub class: String,
    /// 보이는지.
    pub visible: bool,
}

/// 이 데스크톱의 최상위 창 (메시지 전용 창 제외).
pub fn top_level_windows() -> Vec<TopWindow> {
    let mut windows: Vec<TopWindow> = Vec::new();
    // SAFETY: 콜백은 이 호출 동안만 `windows` 를 쓴다 (LPARAM = 지역 Vec 주소).
    let _ = unsafe {
        EnumWindows(
            Some(collect_window),
            LPARAM((&mut windows as *mut Vec<TopWindow>) as isize),
        )
    };
    windows
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `top_level_windows` 가 넘긴 지역 Vec 주소 (EnumWindows 가 돌아오기 전까지 유효, 같은 스레드).
    let windows = unsafe { &mut *(lparam.0 as *mut Vec<TopWindow>) };
    let mut buffer = [0u16; 128];
    // SAFETY: 열거 중인 창, 버퍼 길이는 슬라이스가 알려 준다.
    let len = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    let mut pid = 0u32;
    // SAFETY: 열거 중인 창, out 변수는 지역.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    windows.push(TopWindow {
        hwnd: hwnd.0 as isize,
        pid,
        class: String::from_utf16_lossy(&buffer[..len]),
        // SAFETY: 열거 중인 창 조회.
        visible: unsafe { IsWindowVisible(hwnd) }.as_bool(),
    });
    BOOL(1)
}

/// 창 닫기 요청 (`WM_CLOSE` 게시). 게시하면 `true`.
pub fn close_window(hwnd: isize) -> bool {
    // SAFETY: 창 핸들 값 (없어진 창이면 실패), 인수 없는 닫기 요청.
    unsafe { PostMessageW(Some(hwnd_from(hwnd)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// 프로세스가 끝나기를 기다린다. 끝났거나 이미 없으면 `true`.
pub fn wait_process_exit(pid: u32, timeout: Duration) -> bool {
    // SAFETY: 기다리기 권한만 요청. 실패 = 이미 끝난 프로세스 (또는 권한 없음).
    let Ok(raw) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return true;
    };
    // SAFETY: OpenProcess 가 돌려준 핸들, 소유권을 넘긴다.
    let Some(process) = (unsafe { OwnedHandle::from_raw(raw) }) else {
        return true;
    };
    // SAFETY: 열린 프로세스 핸들.
    let waited = unsafe {
        WaitForSingleObject(
            process.raw(),
            timeout.as_millis().min(u32::MAX as u128) as u32,
        )
    };
    waited == WAIT_OBJECT_0
}

/// 창 제목 (없어진 창 = 빈 문자열).
pub fn window_text(hwnd: isize) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: 창 핸들 값 (없어진 창이면 0), 버퍼 길이는 슬라이스가 알려 준다.
    let len = unsafe { GetWindowTextW(hwnd_from(hwnd), &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
}

/// 창이 `timeout` 안에 메시지에 답하는지 (`WM_NULL`, 응답 없음 표시 창이면 바로 `false`).
pub fn window_responds(hwnd: isize, timeout: Duration) -> bool {
    let mut result = 0usize;
    // SAFETY: 창 핸들 값 (없어진 창이면 0 을 돌려받음), 인수 없는 WM_NULL, 결과 변수는 지역.
    unsafe {
        SendMessageTimeoutW(
            hwnd_from(hwnd),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            timeout.as_millis().min(u128::from(u32::MAX)) as u32,
            Some(&mut result),
        )
    }
    .0 != 0
}

/// 프로세스 강제 종료 (종료 코드 1). 시험이 연 Winder 프로세스에만 쓴다 (NFR-07 확인). 요청했으면 `true`.
pub fn terminate_process(pid: u32) -> bool {
    // SAFETY: 종료 권한만 요청. 실패 = 이미 끝난 프로세스 (또는 권한 없음).
    let Ok(raw) = (unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }) else {
        return false;
    };
    // SAFETY: OpenProcess 가 돌려준 핸들, 소유권을 넘긴다.
    let Some(process) = (unsafe { OwnedHandle::from_raw(raw) }) else {
        return false;
    };
    // SAFETY: 종료 권한으로 연 프로세스 핸들.
    unsafe { TerminateProcess(process.raw(), 1) }.is_ok()
}

// ---------- 기본 보기 안 창 (U2 N25) ----------

/// 자식 창 1개 (열거 결과).
#[derive(Debug, Clone)]
struct ChildWindow {
    hwnd: isize,
    parent: isize,
    class: String,
    visible: bool,
    area: i64,
}

unsafe extern "system" fn collect_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `child_windows` 가 넘긴 지역 Vec 주소 (EnumChildWindows 가 돌아오기 전까지 유효, 같은 스레드).
    let children = unsafe { &mut *(lparam.0 as *mut Vec<ChildWindow>) };
    let mut buffer = [0u16; 128];
    // SAFETY: 열거 중인 창, 버퍼 길이는 슬라이스가 알려 준다.
    let len = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    let mut rect = RECT::default();
    // SAFETY: 열거 중인 창, out 변수는 지역.
    let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
    // SAFETY: 열거 중인 창 조회.
    let parent = unsafe { GetParent(hwnd) }.map_or(0, |p| p.0 as isize);
    children.push(ChildWindow {
        hwnd: hwnd.0 as isize,
        parent,
        class: String::from_utf16_lossy(&buffer[..len]),
        // SAFETY: 열거 중인 창 조회.
        visible: unsafe { IsWindowVisible(hwnd) }.as_bool(),
        area: i64::from(rect.right - rect.left).max(0) * i64::from(rect.bottom - rect.top).max(0),
    });
    BOOL(1)
}

/// `hwnd` 아래 모든 자식 창 (손자 포함).
fn child_windows(hwnd: isize) -> Vec<ChildWindow> {
    let mut children: Vec<ChildWindow> = Vec::new();
    // SAFETY: 콜백은 이 호출 동안만 `children` 을 쓴다 (LPARAM = 지역 Vec 주소).
    let _ = unsafe {
        EnumChildWindows(
            Some(hwnd_from(hwnd)),
            Some(collect_child),
            LPARAM((&mut children as *mut Vec<ChildWindow>) as isize),
        )
    };
    children
}

/// 지금 보이는 기본 보기의 창: (폴더 보기 `SHELLDLL_DefView`, 그 안 항목 창 `DirectUIHWND`). 교체된 보기는
/// 크기 0 으로 숨겨 두므로 보이는 것 중 가장 큰 폴더 보기를 고른다. 없으면 `None`.
pub fn view_windows(main: isize) -> Option<(isize, isize)> {
    let children = child_windows(main);
    let view = children
        .iter()
        .filter(|c| c.class == "SHELLDLL_DefView" && c.visible && c.area > 0)
        .max_by_key(|c| c.area)?;
    let items = children
        .iter()
        .filter(|c| c.class == "DirectUIHWND" && c.parent == view.hwnd && c.visible)
        .max_by_key(|c| c.area)?;
    Some((view.hwnd, items.hwnd))
}

/// 키보드로 연 것과 같은 메뉴 요청 게시 (`WM_CONTEXTMENU`, 좌표 -1). 메뉴는 그 창 스레드가 띄운다.
pub fn post_context_menu(hwnd: isize) -> bool {
    let hwnd = hwnd_from(hwnd);
    // SAFETY: 창 핸들 값 (없어진 창이면 실패), wparam = 그 창, lparam = 키보드 메뉴 표시 (-1, -1).
    unsafe {
        PostMessageW(
            Some(hwnd),
            WM_CONTEXTMENU,
            WPARAM(hwnd.0 as usize),
            LPARAM(-1),
        )
    }
    .is_ok()
}

/// 메뉴 · 끌기 같은 내부 모드 끝내기 요청 게시 (`WM_CANCELMODE`, 기본 처리가 열린 메뉴를 닫음).
pub fn cancel_mode(hwnd: isize) -> bool {
    // SAFETY: 창 핸들 값 (없어진 창이면 실패), 인수 없는 요청.
    unsafe { PostMessageW(Some(hwnd_from(hwnd)), WM_CANCELMODE, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// 폴더를 지웠다고 셸 변경 알림을 보낸다 (`SHCNE_RMDIR`, 경로). 실제로 지운 폴더에만 쓴다 (다른 앱도
/// 받으므로).
pub fn notify_folder_removed(path: &str) {
    let path = HSTRING::from(path);
    // SAFETY: NUL 로 끝나는 경로 문자열 (HSTRING) 은 호출 동안 유효, 두 번째 항목 없음.
    unsafe {
        SHChangeNotify(
            SHCNE_RMDIR,
            SHCNF_PATHW,
            Some(path.as_ptr().cast::<c_void>()),
            None,
        );
    }
}

// ---------- 의도적 패닉 주입 (debug, NFR-08) ----------

/// 의도적 패닉을 넣을 수 있는 경계 안 지점 (U1 TV-03 + U2 새 COM 콜백 · 연동, NFR-08). 각 지점은 해당
/// 경계 (`guard_callback` · `catch_panic` · 작업 실행 경계) 안에서 [`fire_panic`] 을 부른다.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicSite {
    /// U1: 기본 보기 이동 완료 (`IExplorerBrowserEvents::OnNavigationComplete`).
    NavigationComplete,
    /// 폴더 보기 생성 (`IExplorerBrowserEvents::OnViewCreated`, 보기 상태 적용).
    ViewCreated,
    /// 폴더 보기 자동화 이벤트 (`DShellFolderViewEvents` `IDispatch::Invoke`, `EnumDone` · 되읽기 계기).
    ViewEvents,
    /// 보기 이름 필터 (`IFolderFilter::ShouldShow`, 실제 판정 경로. 호스트 `IncludeObject` 는 불리지 않음).
    FolderFilter,
    /// 보기 호스트 콜백 찾기 (`IServiceProvider::QueryService`).
    QueryService,
    /// 기본 동작 가로채기 (`ICommDlgBrowser::OnDefaultCommand`, zip).
    DefaultCommand,
    /// 보기 메뉴 알림 (`ICommDlgBrowser2::Notify`, 되읽기 계기).
    BrowserNotify,
    /// 트리 항목 거르개 (`IShellItemFilter::IncludeItem`).
    TreeFilter,
    /// 트리 펼침 끝 (`INameSpaceTreeControlEvents::OnAfterExpand`, 따라가기).
    TreeExpanded,
    /// 트리 항목 추가 (`INameSpaceTreeControlEvents::OnItemAdded`, 따라가기).
    TreeItemAdded,
    /// 셸 변경 알림 수신 (`SHChangeNotification_Lock` 뒤, 위치 감시).
    ShellChange,
    /// 색인 검색 준비 (작업 스레드, `prepare_search`).
    PrepareSearch,
}

#[cfg(debug_assertions)]
impl PanicSite {
    /// U2 에서 새로 생긴 지점 (NFR-08 확인 대상, 순서 = 검증 순서).
    pub const U2: [PanicSite; 11] = [
        PanicSite::ViewCreated,
        PanicSite::ViewEvents,
        PanicSite::QueryService,
        PanicSite::FolderFilter,
        PanicSite::DefaultCommand,
        PanicSite::BrowserNotify,
        PanicSite::TreeFilter,
        PanicSite::TreeExpanded,
        PanicSite::TreeItemAdded,
        PanicSite::ShellChange,
        PanicSite::PrepareSearch,
    ];

    /// 경계 이름 (로그 · 보고서).
    pub fn name(self) -> &'static str {
        match self {
            PanicSite::NavigationComplete => "OnNavigationComplete",
            PanicSite::ViewCreated => "OnViewCreated",
            PanicSite::ViewEvents => "DShellFolderViewEvents::Invoke",
            PanicSite::FolderFilter => "IFolderFilter::ShouldShow",
            PanicSite::QueryService => "IServiceProvider::QueryService",
            PanicSite::DefaultCommand => "ICommDlgBrowser::OnDefaultCommand",
            PanicSite::BrowserNotify => "ICommDlgBrowser2::Notify",
            PanicSite::TreeFilter => "IShellItemFilter::IncludeItem",
            PanicSite::TreeExpanded => "OnAfterExpand",
            PanicSite::TreeItemAdded => "OnItemAdded",
            PanicSite::ShellChange => "LocationWatcher::read",
            PanicSite::PrepareSearch => "prepare_search",
        }
    }

    /// 패닉 문구 (로그에서 이 지점의 줄을 찾는 표시).
    pub fn marker(self) -> String {
        format!("{PANIC_MARKER} ({},", self.name())
    }

    fn slot(self) -> u8 {
        self as u8 + 1
    }
}

/// 의도적 패닉 문구 앞부분 (로그 검색용).
#[cfg(debug_assertions)]
pub const PANIC_MARKER: &str = "검증용 의도적 패닉";

/// 걸어 둔 지점 (0 = 없음, n = `PanicSite` 순번 + 1).
#[cfg(debug_assertions)]
static ARMED_PANIC: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// `site` 에 의도적 패닉 1회를 건다 (이전에 걸어 둔 지점은 풀림).
#[cfg(debug_assertions)]
pub fn arm_panic(site: PanicSite) {
    ARMED_PANIC.store(site.slot(), Ordering::SeqCst);
}

/// 걸어 둔 패닉을 푼다. 아직 걸려 있었으면 (= 그 지점이 불리지 않음) `true`.
#[cfg(debug_assertions)]
pub fn disarm_panic() -> bool {
    ARMED_PANIC.swap(0, Ordering::SeqCst) != 0
}

/// `site` 에 패닉이 걸려 있으면 풀고 패닉 (경계 안에서 부름). 다른 지점에 걸린 패닉은 그대로 둔다. 로그의
/// 패닉 위치 = 부른 곳 (`track_caller`).
#[cfg(debug_assertions)]
#[track_caller]
pub fn fire_panic(site: PanicSite) {
    if ARMED_PANIC
        .compare_exchange(site.slot(), 0, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        panic!("{PANIC_MARKER} ({}, NFR-08)", site.name());
    }
}

/// U3 파일 조작 · 드롭 주입 지점 (계획 Step O7 · O8, NFR-08). [`PanicSite`] 와 같은 슬롯을 쓰므로 하나를
/// 걸면 다른 지점은 풀리고, [`disarm_panic`] 도 함께 쓴다. `PanicSite` 에 넣지 않은 이유 = 검증 실행기
/// (`winder-app`) 가 `PanicSite` 를 빠짐없이 나누어 처리하므로 변형을 늘리면 그 crate 가 컴파일되지 않음
/// (검증 메뉴 연결은 계획 Step O20).
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpPanicSite {
    /// 파일 조작 진행 알림 (`IFileOperationProgressSink::Post*Item`). 패닉이어도 조작은 끝까지 진행.
    ProgressSink,
    /// Winder 화면 드롭 대상 (`IDropTarget::DragEnter`). 패닉 = 그 드래그만 효과 없음.
    DropTarget,
}

#[cfg(debug_assertions)]
impl OpPanicSite {
    /// U3 지점 전체 (순서 = 검증 순서).
    pub const ALL: [OpPanicSite; 2] = [OpPanicSite::ProgressSink, OpPanicSite::DropTarget];

    /// 경계 이름 (로그 · 보고서).
    pub fn name(self) -> &'static str {
        match self {
            OpPanicSite::ProgressSink => "OpProgressSink::Post",
            OpPanicSite::DropTarget => "IDropTarget::DragEnter",
        }
    }

    /// 패닉 문구 (로그에서 이 지점의 줄을 찾는 표시).
    pub fn marker(self) -> String {
        format!("{PANIC_MARKER} ({},", self.name())
    }

    /// `PanicSite` 순번과 겹치지 않는 슬롯 (100 부터).
    fn slot(self) -> u8 {
        100 + self as u8
    }
}

/// U3 지점 `site` 에 의도적 패닉 1회를 건다 (이전에 걸어 둔 지점은 풀림).
#[cfg(debug_assertions)]
pub fn arm_op_panic(site: OpPanicSite) {
    ARMED_PANIC.store(site.slot(), Ordering::SeqCst);
}

/// U3 지점 `site` 에 패닉이 걸려 있으면 풀고 패닉 (경계 안에서 부름).
#[cfg(debug_assertions)]
#[track_caller]
pub fn fire_op_panic(site: OpPanicSite) {
    if ARMED_PANIC
        .compare_exchange(site.slot(), 0, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        panic!("{PANIC_MARKER} ({}, NFR-08)", site.name());
    }
}

/// U4 미리보기 오류 주입 (LC-46): 0 = 없음, 1 + `PreviewFault` 순번.
#[cfg(debug_assertions)]
static PREVIEW_FAULT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// U4 미리보기 스레드 오류 주입 켜기 (`Some`) · 끄기 (`None`, LC-46, 검증 메뉴).
#[cfg(debug_assertions)]
pub fn arm_preview_fault(fault: Option<crate::preview::PreviewFault>) {
    let value = fault.map_or(0, |f| 1 + f as u8);
    PREVIEW_FAULT.store(value, Ordering::SeqCst);
}

/// 지금 걸린 미리보기 오류 주입 (미리보기 스레드가 처리기 호출 앞에서 읽음, 계획 Step C8).
#[cfg(debug_assertions)]
pub fn preview_fault() -> Option<crate::preview::PreviewFault> {
    use crate::preview::PreviewFault;
    match PREVIEW_FAULT.load(Ordering::SeqCst) {
        1 => Some(PreviewFault::Panic),
        2 => Some(PreviewFault::ComError),
        3 => Some(PreviewFault::Hang),
        _ => None,
    }
}

/// U5 pane 격리 주입 (LC-53, NFR-06).
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFault {
    /// 그 pane 의 열거 작업 (`Enumerate` · `EnumerateColumn` · `FilterNames`) 이 취소될 때까지 멈춤.
    HangEnumerate(winder_core::task::PaneId),
}

/// 0 = 없음, 1 + pane 번호 = `HangEnumerate`.
#[cfg(debug_assertions)]
static PANE_FAULT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// U5 pane 격리 주입 켜기 (`Some`) · 끄기 (`None`, 검증 메뉴 · 측정).
#[cfg(debug_assertions)]
pub fn arm_pane_fault(fault: Option<PaneFault>) {
    let value = match fault {
        Some(PaneFault::HangEnumerate(pane)) => pane.0.saturating_add(1),
        None => 0,
    };
    PANE_FAULT.store(value, Ordering::SeqCst);
}

/// 지금 걸린 pane 격리 주입.
#[cfg(debug_assertions)]
pub fn pane_fault() -> Option<PaneFault> {
    match PANE_FAULT.load(Ordering::SeqCst) {
        0 => None,
        n => Some(PaneFault::HangEnumerate(winder_core::task::PaneId(n - 1))),
    }
}

// ---------- 입력 ----------

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// 조합 1회 합성 입력 (`SendInput`: 수정 키 누름 → 키 누름 · 뗌 → 수정 키 뗌). 실제 사용자 입력과 같은
/// 경로라 등록된 단축키가 없으면 앞 창으로 간다 (검증 메뉴에서 사용자가 시작한 TV-02 만).
pub fn send_chord(combo: HotkeyCombo) -> AppResult<()> {
    let mut modifiers = Vec::new();
    if combo.ctrl {
        modifiers.push(VK_CONTROL);
    }
    if combo.alt {
        modifiers.push(VK_MENU);
    }
    if combo.shift {
        modifiers.push(VK_SHIFT);
    }
    let key = VIRTUAL_KEY(combo.key.vk());
    let mut inputs: Vec<INPUT> = modifiers.iter().map(|vk| key_input(*vk, false)).collect();
    inputs.push(key_input(key, false));
    inputs.push(key_input(key, true));
    inputs.extend(modifiers.iter().rev().map(|vk| key_input(*vk, true)));
    // SAFETY: 지역 INPUT 배열과 그 원소 크기.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(AppError::io(format!(
            "합성 키 입력 {sent}/{} 개만 보냄 (다른 프로그램이 입력을 막았을 수 있음)",
            inputs.len()
        )))
    }
}

/// 창에 키 누름 · 뗌 메시지 게시 (수정 키 없음). 시스템 입력이 아니라 그 창에만 간다.
pub fn post_key(hwnd: isize, vk: u16) -> bool {
    let hwnd = hwnd_from(hwnd);
    // SAFETY: 창 핸들 값 (없어진 창이면 실패), 키 메시지 인수 = 가상 키 · 반복 1.
    unsafe {
        PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(usize::from(vk)), LPARAM(1)).is_ok()
            && PostMessageW(
                Some(hwnd),
                WM_KEYUP,
                WPARAM(usize::from(vk)),
                LPARAM(0xC000_0001u32 as isize),
            )
            .is_ok()
    }
}

// ---------- 셸 항목 ----------

/// 경로 문자열 → PIDL (`SHSimpleIDListFromPath`: 파일 시스템 · 네트워크를 확인하지 않음). 응답 없는 서버
/// 항목을 UI 스레드를 막지 않고 만들 때 (TV-07). 존재하지 않아도 만들어진다.
pub fn simple_item_id(path: &str) -> AppResult<ItemId> {
    // SAFETY: NUL 로 끝나는 경로 문자열 (HSTRING), 돌려받은 PIDL 은 Pidl 이 소유 · 해제.
    let raw = unsafe { SHSimpleIDListFromPath(&HSTRING::from(path)) };
    // SAFETY: SHSimpleIDListFromPath 가 할당한 절대 PIDL (null 이면 None).
    let pidl = unsafe { Pidl::from_raw(raw) }
        .ok_or_else(|| AppError::not_found(format!("PIDL 을 만들 수 없음: {path}")))?;
    Ok(pidl.to_item_id())
}

/// 같은 폴더 항목들의 클래식 전체 메뉴를 화면에 띄우지 않고 만들어 요약한다 (소유 창 없음). 반환 = (요약,
/// 만드는 데 걸린 시간). COM 을 초기화한 스레드에서 부른다.
pub fn menu_summary(items: &[ItemId]) -> AppResult<(MenuSummary, Duration)> {
    let started = Instant::now();
    let menu = ContextMenu::for_items(HWND::default(), items)?;
    let summary = menu.summary();
    let elapsed = started.elapsed();
    drop(menu);
    Ok((summary, elapsed))
}
