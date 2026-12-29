//! 주 창 (C-21 MainWindow) · 메시지 루프 · 명령 처리 · 화면 반영.
//!
//! 대상: BR-F-01 · 02 (시작 단계 · 첫 프레임 · `ready`), 07 (창마다 새 프로세스: 단일 인스턴스 검사 없음),
//! 08 (Per-Monitor V2, `WM_DPICHANGED`), 14 (창 프로시저 · 메시지 루프 패닉 = 잡고 루프 밖 안내 후 종료 코드 4),
//! 49 (`WM_SETHOTKEY` 를 `DefWindowProc` 에 넘기지 않음), 60 ~ 63 (Mica · 제목 표시줄 · 팔레트), 80 ~ 83
//! (트리 ↔ 보기, 비동기 이동 대기 표시), LC-04 (우편함 8ms 예산), LC-06 (메시지 처리 시간 감시).
//!
//! 단방향 흐름: 창 메시지 · COM 이벤트 · 작업 결과 → `Command` → `reduce` (core) → 상태 + `Effect` → 효과 실행 →
//! 화면 반영 ([`render`], 바뀐 부분만). UI 상태는 UI 스레드만 바꾼다 (BR-F-36). 다른 스레드 · COM 콜백은
//! 우편함 ([`super::Sender`]) 으로만 보낸다.
//!
//! 재진입 규칙: Win32 · COM 호출 (창 메시지를 동기로 보낼 수 있음) 동안 `RefCell` 을 빌려 두지 않는다. 필요한
//! 값은 짧게 빌려 복사 · 복제한 뒤 호출한다. `reduce` 는 대기열로 처리해 효과 실행 중 들어온 명령도 순서대로.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winder_core::address::drive_letter;
use winder_core::error::{AppError, AppResult, ErrorKind};
use winder_core::fileop::Surface;
use winder_core::keymap::Keymap;
use winder_core::layout::LayoutModel;
use winder_core::search::{NameScan, ScanPhase};
use winder_core::startup::{ExitCode, StartupStage, StartupTiming, ready_line};
use winder_core::state::{
    CloseCheck, Command, DEFAULT_DPI, Effect, NoticeId, ResultsChange, WindowState, reduce,
};
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::{Palette, ThemeInfo};
use winder_core::verify::{TvId, VerificationResult, render_section};
use winder_core::view::{
    DisplayOption, DisplayOptions, GroupSpec, SortKey, SortSpec, ViewMode, ViewState,
};
use winder_core::watch::{ChangeEvent, LocationChange, is_recycle_bin_path, location_change};
use winder_shell::boundary::{self, guard};
use winder_shell::display::{self, DisplayToggle};
use winder_shell::hotkey::LaunchHotkey;
use winder_shell::keepalive;
use winder_shell::log::{self, LogLevel};
use winder_shell::metrics;
use winder_shell::pidl::Pidl;
use winder_shell::scan::check_names;
use winder_shell::shell_tasks::ShellTaskHandler;
use winder_shell::system;
use winder_shell::task::{TaskEvent, TaskEventSink, TaskHandler, TaskRunner, TaskRunnerConfig};
use winder_shell::{log_debug, log_error, log_info, log_warn};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    InvalidateRect, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow, UpdateWindow,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_APPS, VK_CONTROL, VK_F10, VK_MENU,
    VK_RETURN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyDescription, PSGetPropertyDescriptionByName,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BM_CLICK, CreatePopupMenu, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetMessageW, GetQueueStatus, GetWindowRect, IDC_WAIT, IsChild, IsWindow, IsWindowVisible,
    KillTimer, LoadCursorW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MINMAXINFO, MSG, PostMessageW,
    PostQuitMessage, QS_PAINT, SW_HIDE, SW_SHOWDEFAULT, SW_SHOWMAXIMIZED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
    TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenuEx, TranslateMessage, WA_INACTIVE, WINDOW_EX_STYLE,
    WM_ACTIVATE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KEYFIRST, WM_KEYLAST, WM_PAINT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETFOCUS, WM_SETHOTKEY, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOLORCHANGE,
    WM_SYSKEYDOWN, WM_THEMECHANGED, WM_TIMER, WNDCLASS_STYLES, WS_CHILD, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_VOLUME, DEV_BROADCAST_HDR,
    DEV_BROADCAST_VOLUME, MF_GRAYED, WM_DEVICECHANGE, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN,
    WM_XBUTTONUP, XBUTTON1,
};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_CLIPBOARDUPDATE, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{HSTRING, Interface};

use super::address::{self, AddressBar, AddressView};
use super::banner::{self, Banner};
use super::explorer::{ExplorerHost, location_pidl};
use super::nav_buttons::{self, NavButtons, NavView};
use super::probe::UiSnapshot;
use super::search_box::{self, SearchBox, SearchView};
use super::status;
use super::theme;
use super::toolbar::{self, Toolbar};
use super::tree::NavTree;
use super::watcher::{
    LocationWatcher, ResultsWatch, WM_APP_COLUMN_CHANGE, WM_APP_RESULTS_CHANGE, WM_APP_SHELL_CHANGE,
};
use super::{
    BrowserEvent, GdiFont, Painter, Sender, SolidBrush, UiEvent, WM_APP_AFTER_FIRST_FRAME,
    WM_APP_MAILBOX, WM_APP_REFS, WM_APP_RETIRE, client_rect, create_window, default_proc, fill,
    guarded, panicked, place, record_panic, register_class, set_text, set_visible,
    show_panic_dialog, take_panic, window_dpi,
};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_MAIN_WINDOW, CLASS_NOTICE_BANNER, CLASS_PANE_STATUS, CLASS_STATUS_BAR, CLASS_TOOLBAR,
    IDC_GROUP_MENU_FIRST, IDC_PANE_STATUS_FIRST, IDC_SHOW_MENU_FIRST, IDC_SORT_MENU_FIRST,
    IDC_STATUS_BAR, IDC_TOOLBAR_GROUP, IDC_TOOLBAR_SHOW, IDC_TOOLBAR_SORT, IDC_TOOLBAR_VERIFY,
    IDC_TOOLBAR_VIEW, IDC_VERIFY_MENU_FIRST, IDC_VERIFY_MENU_PALETTE, IDC_VIEW_MENU_FIRST,
};
use crate::ids::{
    IDC_TOOLBAR_FILE_OPS, TIMER_CLOSE_EXIT_CONFIRM, TIMER_CLOSE_REF_WARN, TIMER_OPS_MEASURE,
};
use crate::keys::{self, Focus, KeyCommand, Modifiers, MouseButton};
use crate::layout::{
    INITIAL_WINDOW_SIZE_DIP, LayoutInput, MAX_BANNER_ROWS, MIN_WINDOW_SIZE_DIP, MainLayout,
    PaneRects, main_layout,
};
use crate::mailbox::UI_BUDGET_PER_WAKE;
use crate::nav::{BrowserRole, BrowserSerial, BrowserSlot, RETIRED_BROWSER_CAP, needs_new_browser};
use crate::watchdog::{HEARTBEAT_INTERVAL, Verdict, Watchdog, WatchdogStats};

// ---------- 폴더 측정 연결점 (U2 N23 · N26, LC-20) ----------
// 구현은 하위 모듈 `app/folder_measure.rs`. 이 파일의 연결점은 `folder_measure::` 한 줄 호출뿐이고
// (`process` 앞뒤, `Effect::Navigate`, 이동 완료, `EnumDone`, `apply_filter`, 주 창 만들기), 관찰자가 없으면
// 모두 스레드 지역 값 1개만 보고 돌아간다.
pub(crate) mod folder_measure;
use folder_measure::{FolderObserver, FolderPoint};
// ---------- 폴더 측정 연결점 끝 ----------

// ---------- U3 하위 모듈 (계획 Step O12) ----------
// 연결 줄은 파일 끝 절 "U3 (계획 Step O12)" 와 위 U1 · U2 함수의 한 줄 호출뿐이다. 트랙 C1 = `ops`, C2 =
// `shell_ui`, D = `ops_measure` 를 채우고 이 파일은 고치지 않는다.
pub(crate) mod ops;
pub mod ops_measure;
pub(crate) mod shell_ui;
use ops_measure::{OpsFault, OpsObserver, OpsSpan};
// ---------- U3 하위 모듈 끝 ----------

// ---------- U4 하위 모듈 (계획 Step C12) ----------
// 연결 줄은 파일 끝 절 "U4 (계획 Step C12)" 와 위 U1 ~ U3 함수의 한 줄 호출뿐이다. 트랙 UC = `column_ui`, UP =
// `preview_ui` (+ `win/preview_host.rs`), D = `column_measure` 를 채우고 이 파일은 고치지 않는다.
pub mod column_measure;
// U5 (계획 Step S15): 분할 측정 연결점 (LC-52).
pub(crate) mod column_ui;
pub(crate) mod preview_ui;
pub mod split_measure;
// U5 분할 (계획 Step S8 · S9): pane 대기열 · 경계 끌기 · 활성 pane · 테두리.
pub(crate) mod split_ui;
// U6 설정 · 세션 화면 연결 (LC-59 ~ 61).
pub(crate) mod session_ui;
// U9 사이드바 (FR-36 ~ 39): 너비 끌기 · 숨기기 · 고정.
mod caption;
pub(crate) mod cover;
pub(crate) mod jump_ui;
pub(crate) mod sidebar_ui;
pub(crate) mod tab_cache;
pub(crate) mod tabs_ui;
use super::preview_host::{self, PreviewHost};
use crate::ids::{
    IDC_SHOW_MENU_DETAILS_PANE, IDC_SHOW_MENU_PREVIEW_PANE, IDC_VIEW_MENU_COLUMN,
    IDC_VIEW_MENU_ICONS, TIMER_COLUMN_RESCAN, TIMER_PREVIEW_SETTLE, TIMER_PREVIEW_WATCH,
};
use winder_core::preview::{
    PREVIEW_CANCEL_GRACE, PREVIEW_SETTLE, PREVIEW_TIMEOUT, PreviewPhase, PreviewSlot, SidePanel,
};
use windows::Win32::UI::WindowsAndMessaging as u;
// ---------- U4 하위 모듈 끝 ----------

/// 심장 박동 타이머 (메시지 처리 중에만 켬, LC-06).
const TIMER_HEARTBEAT: usize = 1;
/// 상태 표시줄 갱신 (항목 수 · UI 최대값).
const TIMER_STATUS: usize = 2;
/// 자동 업데이트 다시 확인 (U20): 창이 열려 있는 동안 이 간격으로 [`start_update_check`] (주기 · 시간대 판단은
/// `updater::due`).
const TIMER_UPDATE_CHECK: usize = 3;
const UPDATE_CHECK_POLL_MS: u32 = 10 * 60 * 1000;
/// pane 이동 대기 표시 기한 (pane n = 이 값 + n, BR-F-83).
const TIMER_NAV_SLOW_FIRST: usize = 10;
const STATUS_INTERVAL_MS: u32 = 1000;
/// 폴더 트리 따라가기 재시도 (노드 펼침 대기 중에만, U2 BR-N-42).
const TIMER_TREE_FOLLOW: usize = 40;
const TREE_FOLLOW_RETRY_MS: u32 = 200;
/// 첫 폴더 항목이 보이기를 기다리는 한도 (항목 그리기 끝 참고 지표).
const ITEMS_SHOWN_TIMEOUT: Duration = Duration::from_secs(15);

// ---------- 공개 API (winder-app 이 쓴다) ----------

/// 시작 시간 기록 (winder-app 이 `main` 진입 시각과 로그 · OS · COM 단계를 기록해 넘긴다, BR-F-02).
#[derive(Debug, Clone)]
pub struct StartupClock {
    /// `main` 진입 시각 (`total` 기준).
    pub main_start: Instant,
    /// 지금까지의 단계 시간 (창 · 기본 보기 · 폴더 트리 · 첫 프레임은 주 창이 더한다).
    pub timing: StartupTiming,
}

impl StartupClock {
    /// `main_start` 부터 재는 빈 기록.
    pub fn new(main_start: Instant) -> Self {
        Self {
            main_start,
            timing: StartupTiming::new(),
        }
    }
}

/// 시작 측정 결과 (프로세스 생성 시각 기준, NFR-01 · M21 측정기).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupReport {
    /// 첫 프레임 때의 단계 시간 (시작 요약 1줄과 같은 값).
    pub timing: Option<StartupTiming>,
    /// 첫 폴더 표시 완료 (기본 보기 첫 이동 완료 이벤트, `ready`).
    pub ready: Option<Duration>,
    /// 참고 지표: 창 전체 첫 그리기 (첫 프레임 뒤 그릴 창이 남지 않은 첫 시점).
    pub full_frame: Option<Duration>,
    /// 기본 보기에 항목이 처음 보인 시점 (`IFolderView::ItemCount` > 0).
    pub items_shown: Option<Duration>,
    /// 참고 지표: 항목 그리기 끝 (항목이 보인 뒤 그릴 창이 남지 않은 첫 시점).
    pub content_frame: Option<Duration>,
}

/// 시작 단계 관찰 (측정 모드 등, UI 스레드에서 불림). 기본 구현 = 아무것도 안 함.
pub trait StartupObserver {
    /// 첫 프레임 (시작 요약 1줄을 쓴 뒤).
    fn first_frame(&mut self, _timing: &StartupTiming, _ui: &UiHandle) {}
    /// 첫 폴더 표시 완료 (`ready` 1줄을 쓴 뒤).
    fn ready(&mut self, _since_process_create: Duration, _ui: &UiHandle) {}
    /// 참고 지표까지 모두 잼 (또는 기다림 한도를 넘김).
    fn measured(&mut self, _report: &StartupReport, _ui: &UiHandle) {}
}

/// 주 창 설정.
pub struct MainWindowConfig {
    /// 시작 위치 (U1 = 내 PC, BR-F-06).
    pub start: Location,
    /// 명령줄 경로 (작업 스레드에서 해석해 성공하면 이동, BR-F-06 · 82).
    pub open_path: Option<String>,
    /// U5 시작 레이아웃 (새 창 `--layout` · `--ratios`, BR-S-24). pane 1 = 명령줄 경로, 나머지 = 시작 위치.
    pub layout: LayoutModel,
    /// 작업 실행기 (`winder_shell::shell_tasks::ShellTaskHandler`, debug 는 검증 실행기 포함).
    pub task_handler: Arc<dyn TaskHandler>,
    /// TaskRunner 설정 (기본 = 시작 1개, 나머지 작업 스레드는 첫 프레임 뒤).
    pub runner: TaskRunnerConfig,
    /// 실행 단축키 (첫 프레임 뒤 경로 불일치 안내 확인 · 켜기 · 끄기 · 닫은 안내 저장). `None` = 쓰지 않음.
    pub hotkey: Option<LaunchHotkey>,
    /// 시작 시간 기록.
    pub startup: StartupClock,
    /// 시작 단계 관찰자.
    pub observer: Option<Box<dyn StartupObserver>>,
    /// 폴더 측정 관찰자 (`--measure-folder`, LC-20). `None` = 측정 연결점 모두 꺼짐.
    pub folder_observer: Option<Box<dyn FolderObserver>>,
    /// 조작 측정 관찰자 (`--measure-ops`, U3 LC-33). `None` = 측정 연결점 모두 꺼짐.
    pub ops_observer: Option<Box<dyn OpsObserver>>,
    /// U4: `task_handler` 와 같은 셸 실행기 (주 창이 그래픽 장치 준비 함수를 넣고 빼려고, LC-37). `None` = 준비
    /// 함수 없음 (칼럼뷰 그래픽 장치 준비 = 실패 → GDI 배경).
    pub shell_tasks: Option<Arc<ShellTaskHandler>>,
    /// U6 설정 (시작 위치 · 키 재정의 · 실행 단축키 · 마지막 레이아웃).
    pub settings: winder_core::settings::Settings,
    /// U6 설정 · 세션 폴더 (`None` = 설정 저장 · 세션 끔).
    pub config_paths: Option<winder_shell::settings::ConfigPaths>,
    /// U6 세션 저장 · 복원 제안 켬 (측정 · 검증 모드 = 끔, BR-G-38).
    pub session: bool,
    /// U6 첫 창 배너 (설정 대체 · 시작 폴더 안내 등).
    pub notices: Vec<String>,
    /// U6 복원할 세션 (`--restore`).
    pub restore: Option<winder_core::session::SessionFile>,
    /// U6 시작 pane 보기 모드 (pane 번호 순, 마지막 레이아웃 `last.views`, BR-G-13).
    pub views: Vec<winder_core::view::ViewMode>,
    /// U6 설정 저장 허용 (원본 백업 실패 = `false`).
    pub save_settings: bool,
}

impl MainWindowConfig {
    /// 기본 설정 (내 PC, 명령줄 경로 없음, 기본 TaskRunner, 실행 단축키 없음, 관찰자 없음).
    pub fn new(task_handler: Arc<dyn TaskHandler>, startup: StartupClock) -> Self {
        Self {
            start: Location::ThisPc,
            open_path: None,
            layout: LayoutModel::default(),
            task_handler,
            runner: TaskRunnerConfig::default(),
            hotkey: None,
            startup,
            observer: None,
            folder_observer: None,
            ops_observer: None,
            shell_tasks: None,
            settings: winder_core::settings::Settings::default(),
            config_paths: None,
            session: false,
            notices: Vec::new(),
            restore: None,
            views: Vec::new(),
            save_settings: true,
        }
    }
}

/// 메시지 루프가 끝난 결과.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    /// 프로세스 종료 코드 (정상 0, 창 프로시저 · 메시지 루프 패닉 4).
    pub exit_code: ExitCode,
    /// 잡은 UI 스레드 패닉 (안내창은 이미 보였음, BR-F-14).
    pub panic: Option<AppError>,
    /// 시작 측정.
    pub startup: StartupReport,
    /// 메시지 처리 시간 감시 누적 값 (LC-06).
    pub watchdog: WatchdogStats,
}

/// 다른 스레드에서 주 창에 명령을 보내는 손잡이 (`Send + Sync`, 우편함 경유).
#[derive(Debug, Clone)]
pub struct UiHandle {
    sender: Sender,
    probe: Arc<Mutex<UiSnapshot>>,
}

impl UiHandle {
    /// 명령 보내기 (UI 스레드의 `reduce` 로 들어간다).
    pub fn send(&self, command: Command) {
        self.sender.send(UiEvent::Command(command));
    }

    /// 창 닫기 요청 (`CloseRequested` → 종료 코드 0).
    pub fn close(&self) {
        self.send(Command::CloseRequested);
    }

    /// 마지막으로 반영된 UI 상태 요약 (검증 · 측정용, 아무 스레드).
    pub fn snapshot(&self) -> UiSnapshot {
        self.probe
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }
}

/// 주 창 (C-21). UI 스레드 전용 (`Send` 아님). [`MainWindow::create`] → [`MainWindow::run`].
pub struct MainWindow {
    inner: Rc<Inner>,
}

impl MainWindow {
    /// 창 · 기본 보기 · 폴더 트리를 만든다 (보이기 전, BR-F-01). UI 스레드에서 COM (OLE) 을 초기화한 뒤
    /// 부른다.
    ///
    /// 실패: 필수 단계면 `ErrorKind::Startup(단계)` (부른 쪽이 안내창 + 종료 코드 3, BR-F-05). 만드는 중
    /// 패닉이면 `ErrorKind::Panic`: BR-F-14 안내창은 이미 보였으므로 부른 쪽은 종료 코드 4 로 끝내기만 한다.
    pub fn create(config: MainWindowConfig) -> AppResult<Self> {
        let created = boundary::catch_panic("주 창 만들기", || create_inner(config));
        let error = match created {
            Ok(Ok(inner)) => match take_panic() {
                None => return Ok(Self { inner }),
                // 만드는 중 창 프로시저에서 잡은 패닉.
                Some(panic) => panic,
            },
            Ok(Err(error)) => take_panic().unwrap_or(error),
            Err(panic) => {
                // `create_inner` 안에서 바로 잡힌 패닉: 정리 동안 창 프로시저가 기본 처리만 하게 표시한다.
                record_panic(panic.clone());
                take_panic().unwrap_or(panic)
            }
        };
        abandon_creation();
        if error.kind == ErrorKind::Panic {
            show_panic_dialog();
        }
        Err(error)
    }

    /// 주 창 핸들 (`ShellTaskHandler::set_owner` 등).
    pub fn hwnd(&self) -> HWND {
        self.inner.hwnd.get()
    }

    /// 다른 스레드용 손잡이.
    pub fn handle(&self) -> UiHandle {
        UiHandle {
            sender: self.inner.sender.clone(),
            probe: Arc::clone(&self.inner.probe),
        }
    }

    /// 창을 보이고 (첫 프레임) 메시지 루프를 돌린다. 창이 닫히면 돌아온다.
    pub fn run(self) -> RunOutcome {
        let inner = self.inner;
        inner.loop_running.set(true);
        let hwnd = inner.hwnd.get();
        let shown = boundary::catch_panic("주 창 보이기", || {
            // 바로 가기는 보통 "기본 창" 을 준다: 그대로 따르면 최대화가 풀린다. "최소화" 로 실행한 것만 따른다.
            let show = if inner.maximize.get() && !session_ui::started_minimized() {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWDEFAULT
            };
            // SAFETY: 우리 주 창, 실행한 쪽이 준 표시 방식을 따른다. UpdateWindow 가 첫 WM_PAINT 를 보낸다.
            unsafe {
                let _ = ShowWindow(hwnd, show);
                let _ = UpdateWindow(hwnd);
            }
        });
        if let Err(error) = shown {
            record_panic(error);
        }
        let code = if panicked() { 4 } else { message_loop(&inner) };
        let panic = take_panic();
        let exit_code = if panic.is_some() || code == 4 {
            ExitCode::Panic
        } else {
            inner.exit_code.get()
        };
        if panic.is_some() {
            // BR-F-14: unwind 가 끝난 뒤, 메시지 루프 밖에서 안내 → 정리 (창 프로시저는 기본 처리만 한다).
            // SAFETY: 우리 주 창을 감춘다 (손상됐을 수 있는 화면을 더 보이지 않게).
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            show_panic_dialog();
            let _ = boundary::catch_panic("패닉 뒤 정리", || {
                teardown(&inner);
                destroy_main(&inner);
            });
        }
        if let Some(runner) = inner.runner.borrow_mut().take() {
            runner.shutdown();
        }
        let outcome = RunOutcome {
            exit_code,
            panic,
            startup: inner.startup.borrow().report.clone(),
            watchdog: inner.watchdog.borrow().stats(),
        };
        set_current(None);
        outcome
    }
}

// ---------- UI 상태 ----------

/// pane 1개의 화면 부품.
struct PaneUi {
    id: PaneId,
    /// 기본 보기 (지금 보기 + 이전 이동을 기다리는 교체된 보기, BR-F-83 · TV-07).
    browsers: BrowserSlot<Rc<ExplorerHost>>,
    strip: HWND,
    strip_text: String,
    nav_since: Option<Instant>,
    nav_slow: bool,
    strip_visible: bool,
    rects: Option<PaneRects>,
    /// U4: 기본 보기를 숨김 (`Effect::ShowDefaultView(pane, false)`, 칼럼뷰 창이 내용 자리).
    default_hidden: bool,
}

/// 색 · 글꼴 · DPI.
struct Look {
    /// 테마 선택 (U13, 설정이 바뀌었는지 비교).
    mode: winder_core::theme::ThemeMode,
    theme: ThemeInfo,
    palette: Palette,
    palette_override: Option<Palette>,
    dpi: u32,
    font: Option<GdiFont>,
    background: SolidBrush,
    banner: SolidBrush,
}

/// 시작 측정 진행.
struct StartupProgress {
    clock: StartupClock,
    after_tree: Option<Instant>,
    first_frame: bool,
    ready_seen: bool,
    ready_at: Option<Instant>,
    measured: bool,
    report: StartupReport,
}

/// 화면 반영용 상태 요약 (바뀐 부분만 반영).
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    title: String,
    notices: Vec<(NoticeId, String)>,
    panes: Vec<PaneSnap>,
    startup: bool,
    /// U4 오른쪽 패널 · 폭 (바뀌면 다시 배치).
    side: (SidePanel, u32),
}

#[derive(Debug, Clone, PartialEq)]
struct PaneSnap {
    id: PaneId,
    navigating: bool,
}

impl Snapshot {
    fn of(state: &WindowState) -> Self {
        let title = state
            .active_pane()
            .map(|p| p.location.display_name().to_owned())
            .unwrap_or_default();
        Self {
            title,
            notices: state
                .notices
                .iter()
                .map(|(id, kind)| (*id, kind.text()))
                .collect(),
            panes: state
                .panes
                .iter()
                .map(|p| PaneSnap {
                    id: p.id,
                    navigating: p.nav.navigating,
                })
                .collect(),
            startup: state.startup.is_some(),
            side: (state.side_panel, state.side_width),
        }
    }
}

/// 주 창 전체 상태 (UI 스레드 전용, 필드마다 짧게 빌린다).
pub(crate) struct Inner {
    pub(crate) hwnd: Cell<HWND>,
    pub(crate) sender: Sender,
    pub(crate) state: RefCell<WindowState>,
    look: RefCell<Look>,
    runner: RefCell<Option<TaskRunner>>,
    panes: RefCell<Vec<PaneUi>>,
    tree: RefCell<Option<Rc<NavTree>>>,
    toolbar: Cell<Option<Toolbar>>,
    banner: RefCell<Option<Banner>>,
    banner_rows: RefCell<Vec<(NoticeId, String)>>,
    /// U6 배너 줄별 동작 단추 유무 (복원 제안).
    banner_actions: RefCell<Vec<bool>>,
    status: Cell<HWND>,
    status_parts: RefCell<[String; 3]>,
    watchdog: RefCell<Watchdog>,
    startup: RefCell<StartupProgress>,
    queue: RefCell<VecDeque<Command>>,
    reducing: Cell<bool>,
    defer_render: Cell<bool>,
    rendering: Cell<bool>,
    render_again: Cell<bool>,
    rendered: RefCell<Option<Snapshot>>,
    exit: Cell<Option<ExitCode>>,
    exit_code: Cell<ExitCode>,
    hotkey: Option<Arc<Mutex<LaunchHotkey>>>,
    observer: RefCell<Option<Box<dyn StartupObserver>>>,
    last_focus: Cell<HWND>,
    loop_running: Cell<bool>,
    /// 처음 보일 때 최대화 (마지막 창 자리 · 복원, BR-G-16).
    pub(crate) maximize: Cell<bool>,
    destroyed: Cell<bool>,
    probe: Arc<Mutex<UiSnapshot>>,
    /// U2 기본 보기 · 트리 효과 상태 (N17 · N18).
    wiring: RefCell<ViewWiring>,
    /// U2 입력 부품 (pane 머리 줄 · 단축키 표 · 위치 감시, N19 · N20).
    input: RefCell<InputUi>,
    /// U3 파일 조작 화면 상태 (트랙 C1, `app/ops.rs`).
    ops: RefCell<ops::OpsUi>,
    /// U3 Winder 화면 셸 연결 상태 (트랙 C2, `app/shell_ui.rs`).
    shell_ui: RefCell<shell_ui::ShellUi>,
    /// U3 조작 측정 상태 (트랙 D, `app/ops_measure.rs`).
    ops_measure: RefCell<ops_measure::OpsMeasureUi>,
    /// U4 칼럼뷰 화면 상태 (트랙 UC, `app/column_ui.rs`).
    column_ui: RefCell<column_ui::ColumnUi>,
    /// U4 미리보기 · 오른쪽 패널 화면 상태 (트랙 UP, `app/preview_ui.rs`).
    preview_ui: RefCell<preview_ui::PreviewUi>,
    /// U5 분할 화면 상태 (`app/split_ui.rs`).
    split_ui: RefCell<split_ui::SplitUi>,
    /// 숨은 탭의 셸 보기.
    tab_cache: RefCell<tab_cache::TabCache>,
    /// U4 미리보기 처리기 자리 (트랙 UP, `win/preview_host.rs`, UC 는 그 모듈의 공개 함수로만).
    pub(crate) preview_host: RefCell<PreviewHost>,
    /// U4 셸 실행기 (그래픽 장치 준비 함수 넣기 · 빼기, 아래 "U4" 절).
    shell_tasks: Option<Arc<ShellTaskHandler>>,
    /// U4 미리보기 타이머 대상 (아래 "U4" 절).
    u4: RefCell<U4Timers>,
}

impl Inner {
    /// 지금 그리는 색 (debug 시험용 팔레트가 있으면 그것, BR-F-63).
    pub(crate) fn palette(&self) -> Palette {
        let look = self.look.borrow();
        look.palette_override.unwrap_or(look.palette)
    }

    /// 지금 테마 판정 값 (U16 설정 창이 같은 테마를 쓰게).
    pub(crate) fn theme_info(&self) -> winder_core::theme::ThemeInfo {
        self.look.borrow().theme
    }

    /// 주 창 DPI.
    pub(crate) fn dpi(&self) -> u32 {
        self.look.borrow().dpi
    }

    /// GDI 글꼴로 그리기 (빌린 동안 창 메시지를 보내는 호출을 하지 말 것).
    pub(crate) fn with_font<R>(&self, f: impl FnOnce(Option<&GdiFont>) -> R) -> R {
        let look = self.look.borrow();
        f(look.font.as_ref())
    }

    /// 툴바 단추 뒤 바탕 붓 (`WM_CTLCOLORBTN`).
    pub(crate) fn background_brush(&self) -> windows::Win32::Graphics::Gdi::HBRUSH {
        self.look.borrow().background.handle()
    }

    /// 배너 단추 뒤 바탕 붓.
    pub(crate) fn banner_brush(&self) -> windows::Win32::Graphics::Gdi::HBRUSH {
        self.look.borrow().banner.handle()
    }

    /// 배너 줄 글자.
    pub(crate) fn banner_texts(&self) -> Vec<String> {
        self.banner_rows
            .borrow()
            .iter()
            .map(|(_, text)| text.clone())
            .collect()
    }

    /// 상태 표시줄 3칸.
    pub(crate) fn status_parts(&self) -> [String; 3] {
        self.status_parts.borrow().clone()
    }

    /// 대기 표시 띠 글자.
    pub(crate) fn strip_text(&self, hwnd: HWND) -> String {
        self.panes
            .borrow()
            .iter()
            .find(|p| p.strip == hwnd)
            .map(|p| p.strip_text.clone())
            .unwrap_or_default()
    }

    /// 지금 처리 중인 메시지 안에 셸 컨텍스트 메뉴 생성 · 실행이 있음 (NFR-03 예외 구간, LC-06).
    pub(crate) fn mark_menu(&self) {
        if let Ok(mut watchdog) = self.watchdog.try_borrow_mut() {
            watchdog.mark_menu();
        }
    }

    fn browser(&self, pane: PaneId) -> Option<Rc<ExplorerHost>> {
        self.panes
            .borrow()
            .iter()
            .find(|p| p.id == pane)
            .and_then(|p| p.browsers.current().cloned())
    }

    fn browsers(&self) -> Vec<Rc<ExplorerHost>> {
        self.panes
            .borrow()
            .iter()
            .filter_map(|p| p.browsers.current().cloned())
            .collect()
    }

    fn tree(&self) -> Option<Rc<NavTree>> {
        self.tree.borrow().clone()
    }

    fn active(&self) -> PaneId {
        self.state.borrow().active
    }

    fn ui_handle(&self) -> UiHandle {
        UiHandle {
            sender: self.sender.clone(),
            probe: Arc::clone(&self.probe),
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<Inner>>> = const { RefCell::new(None) };
}

/// 이 (UI) 스레드의 주 창 상태.
pub(crate) fn current() -> Option<Rc<Inner>> {
    CURRENT
        .try_with(|slot| slot.try_borrow().ok().and_then(|s| s.clone()))
        .ok()
        .flatten()
}

fn set_current(inner: Option<Rc<Inner>>) {
    let _ = CURRENT.try_with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            *slot = inner;
        }
    });
}

// ---------- 만들기 ----------

fn register_classes() -> AppResult<()> {
    let plain = WNDCLASS_STYLES(0);
    // 크기가 바뀌면 전체를 다시 그림 (FR-31, 이슈 #5): 이 창들은 그릴 때 너비로 배치를 계산하므로, 새로 드러난
    // 부분만 다시 그리면 이전 배치가 남는다.
    let redraw = super::RESIZE_REDRAW;
    register_class(CLASS_MAIN_WINDOW, Some(main_proc), plain)?;
    register_class(CLASS_TOOLBAR, Some(toolbar::toolbar_proc), redraw)?;
    register_class(CLASS_NOTICE_BANNER, Some(banner::banner_proc), redraw)?;
    register_class(CLASS_STATUS_BAR, Some(status::status_proc), redraw)?;
    register_class(CLASS_PANE_STATUS, Some(status::strip_proc), redraw)?;
    register_class(
        super::sidebar_top::CLASS,
        Some(super::sidebar_top::proc),
        redraw,
    )?;
    register_class(tabs_ui::CLASS, Some(tabs_ui::proc), redraw)?;
    register_input_classes()?;
    super::register_u4_classes()
}

/// Per-Monitor V2 인지 확인 (매니페스트, BR-F-08). 아니면 경고만 (흐림 원인 진단용).
fn check_dpi_awareness() {
    // SAFETY: 이 스레드의 DPI 문맥 조회와 비교 (부작용 없음).
    let per_monitor_v2 = unsafe {
        AreDpiAwarenessContextsEqual(
            GetThreadDpiAwarenessContext(),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
    }
    .as_bool();
    if !per_monitor_v2 {
        log_warn!("Per-Monitor V2 DPI 인식이 아닙니다 (매니페스트 확인 필요, BR-F-08)");
    }
}

fn stage_error(stage: StartupStage, error: AppError) -> AppError {
    if error.kind == ErrorKind::Panic {
        return error;
    }
    AppError::new(ErrorKind::Startup(stage), error.summary())
}

fn create_inner(config: MainWindowConfig) -> AppResult<Rc<Inner>> {
    let MainWindowConfig {
        start,
        open_path,
        layout: initial_layout,
        task_handler,
        runner,
        hotkey,
        startup,
        observer,
        folder_observer,
        ops_observer,
        shell_tasks,
        settings,
        config_paths,
        session,
        notices,
        restore,
        views,
        save_settings,
    } = config;
    let window_started = Instant::now();
    let window_error = |e| stage_error(StartupStage::WindowCreate, e);
    register_classes().map_err(window_error)?;
    check_dpi_awareness();
    let sender = Sender::new();
    let theme_info = theme::current_theme(settings.general.theme);
    theme::apply_app_mode(theme_info.dark);
    let palette = theme::palette_for(&theme_info);
    let hwnd = create_window(
        CLASS_MAIN_WINDOW,
        "Winder",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        WINDOW_EX_STYLE::default(),
        None,
        0,
    )
    .map_err(window_error)?;
    let dpi = window_dpi(hwnd);
    super::set_app_icon(hwnd, dpi);
    let mut state = WindowState::new(start.clone(), theme_info, DEFAULT_DPI);
    state.dpi = dpi;
    let pane_ids: Vec<PaneId> = state.panes.iter().map(|p| p.id).collect();
    let inner = Rc::new(Inner {
        hwnd: Cell::new(hwnd),
        sender: sender.clone(),
        state: RefCell::new(state),
        look: RefCell::new(Look {
            mode: settings.general.theme,
            theme: theme_info,
            palette,
            palette_override: None,
            dpi,
            font: GdiFont::message(dpi),
            background: SolidBrush::new(palette.background),
            banner: SolidBrush::new(palette.banner_background),
        }),
        runner: RefCell::new(None),
        panes: RefCell::new(Vec::new()),
        tree: RefCell::new(None),
        toolbar: Cell::new(None),
        banner: RefCell::new(None),
        banner_rows: RefCell::new(Vec::new()),
        banner_actions: RefCell::new(Vec::new()),
        status: Cell::new(HWND::default()),
        status_parts: RefCell::new(Default::default()),
        watchdog: RefCell::new(Watchdog::default()),
        startup: RefCell::new(StartupProgress {
            clock: startup,
            after_tree: None,
            first_frame: false,
            ready_seen: false,
            ready_at: None,
            measured: false,
            report: StartupReport::default(),
        }),
        queue: RefCell::new(VecDeque::new()),
        reducing: Cell::new(false),
        defer_render: Cell::new(false),
        rendering: Cell::new(false),
        render_again: Cell::new(false),
        rendered: RefCell::new(None),
        exit: Cell::new(None),
        exit_code: Cell::new(ExitCode::Normal),
        hotkey: hotkey.map(|h| Arc::new(Mutex::new(h))),
        observer: RefCell::new(observer),
        last_focus: Cell::new(HWND::default()),
        loop_running: Cell::new(false),
        maximize: Cell::new(false),
        destroyed: Cell::new(false),
        probe: Arc::new(Mutex::new(UiSnapshot {
            hwnd: hwnd.0 as isize,
            ..UiSnapshot::default()
        })),
        wiring: RefCell::new(ViewWiring::default()),
        input: RefCell::new(InputUi::new()),
        ops: RefCell::default(),
        shell_ui: RefCell::default(),
        ops_measure: RefCell::default(),
        column_ui: RefCell::default(),
        preview_ui: RefCell::default(),
        split_ui: RefCell::default(),
        tab_cache: RefCell::default(),
        preview_host: RefCell::default(),
        shell_tasks,
        u4: RefCell::default(),
    });
    set_current(Some(Rc::clone(&inner)));
    folder_measure::install(folder_observer);
    ops_measure::install(ops_observer);
    sender.attach(hwnd);

    // 처음 크기 (창 DPI 기준), 제목 표시줄 · Mica (BR-F-60 · 62).
    let (width, height) = INITIAL_WINDOW_SIZE_DIP;
    // SAFETY: 방금 만든 주 창, 위치 · Z 순서는 그대로 크기만.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            scale(width, dpi),
            scale(height, dpi),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    theme::apply_frame(hwnd, &theme_info);

    // 툴바 · 배너 · 상태 표시줄 · pane 대기 표시 띠.
    let built = (|| -> AppResult<()> {
        let toolbar = Toolbar::create(hwnd)?;
        let banner = Banner::create(hwnd)?;
        let status = create_window(
            CLASS_STATUS_BAR,
            "",
            WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE,
            WINDOW_EX_STYLE::default(),
            Some(hwnd),
            IDC_STATUS_BAR,
        )?;
        inner.with_font(|font| {
            if let Some(font) = font {
                toolbar.set_font(font);
                banner.set_font(font);
            }
        });
        inner.toolbar.set(Some(toolbar));
        *inner.banner.borrow_mut() = Some(banner);
        inner.status.set(status);
        let mut panes = Vec::with_capacity(pane_ids.len());
        for id in &pane_ids {
            let strip = create_window(
                CLASS_PANE_STATUS,
                "",
                WS_CHILD,
                WINDOW_EX_STYLE::default(),
                Some(hwnd),
                IDC_PANE_STATUS_FIRST + u16::from(id.0),
            )?;
            panes.push(PaneUi {
                id: *id,
                browsers: BrowserSlot::default(),
                strip,
                strip_text: String::new(),
                nav_since: None,
                nav_slow: false,
                strip_visible: false,
                rects: None,
                default_hidden: false,
            });
        }
        *inner.panes.borrow_mut() = panes;
        Ok(())
    })();
    built.map_err(window_error)?;
    create_input_widgets(&inner, hwnd, &pane_ids).map_err(window_error)?;
    u4_install(&inner);

    // 작업 실행기 (작업 스레드 1개 먼저, 나머지는 첫 프레임 뒤, LC-08).
    let task_sink: Arc<dyn TaskEventSink> = Arc::new(TaskSink(sender.clone()));
    let task_runner = TaskRunner::new(runner, task_handler, task_sink).map_err(window_error)?;
    *inner.runner.borrow_mut() = Some(task_runner);
    inner
        .startup
        .borrow_mut()
        .clock
        .timing
        .record(StartupStage::WindowCreate, window_started.elapsed());
    layout(&inner);

    // 기본 보기 (첫 이동은 호출 안에서 끝남).
    let browser_started = Instant::now();
    for id in &pane_ids {
        let rect = pane_content_rect(&inner, *id);
        let serial = reserve_browser(&inner, *id);
        let view = pane_view(&inner, *id);
        let host = ExplorerHost::create(hwnd, rect, *id, serial, &start, &view, sender.clone())
            .map_err(|e| stage_error(StartupStage::BrowserCreate, e))?;
        if let Some(pane) = inner.panes.borrow_mut().iter_mut().find(|p| p.id == *id) {
            pane.browsers.install(serial, Rc::new(host));
        }
    }
    inner
        .startup
        .borrow_mut()
        .clock
        .timing
        .record(StartupStage::BrowserCreate, browser_started.elapsed());

    // 폴더 트리.
    let tree_started = Instant::now();
    let tree_rect = tree_rect(&inner);
    let tree = NavTree::create(hwnd, tree_rect, sender.clone(), tree_display(&inner))
        .map_err(|e| stage_error(StartupStage::TreeCreate, e))?;
    theme::apply_control(tree.window(), inner.look.borrow().theme.dark);
    theme::apply_tree_colors(tree.window(), &inner.palette());
    *inner.tree.borrow_mut() = Some(Rc::new(tree));
    // U14 (FR-55): 사이드바 고정 영역 (트리 위).
    sidebar_ui::create_top(&inner);
    // U15 (FR-49): 탭 줄.
    tabs_ui::create(&inner);
    // U18: 기본 제목 표시줄 없애기 (탭 줄이 그 자리).
    caption::apply(inner.hwnd.get());
    {
        let mut progress = inner.startup.borrow_mut();
        progress
            .clock
            .timing
            .record(StartupStage::TreeCreate, tree_started.elapsed());
        progress.after_tree = Some(Instant::now());
    }
    layout(&inner);

    // 명령줄 경로는 작업 스레드에서 해석 (BR-F-06 · 82). 우편함 뒤로 보낸다: 첫 보기 이동 (내 PC) 의 시작 ·
    // 완료 이벤트가 이미 우편함에 있어, 바로 처리하면 그 도착이 "해석 결과가 아닌 이동" 으로 해석을 취소한다
    // (BR-N-45, N17 실측: 명령줄 경로가 열리지 않음).
    // U5 (S14, BR-S-24): 새 창 레이아웃 (pane 2 ~ 4 = 시작 위치, 대기열로 하나씩).
    if initial_layout != LayoutModel::default() {
        dispatch(&inner, Command::DragSplitter(initial_layout.ratios));
        dispatch(&inner, Command::SetLayout(initial_layout.kind));
    }
    // U6 (BR-G-13 · 34): 설정 · 보기 모드 · 복원 · 첫 배너 (세션 기능 연결).
    session_ui::startup(
        &inner,
        session_ui::Startup {
            settings,
            config_paths,
            session,
            notices,
            restore,
            views,
            save_allowed: save_settings,
        },
    );
    jump_ui::startup(&inner);
    jump_ui::watch_pins(&inner);
    if let Some(path) = open_path {
        let pane = inner.active();
        sender.send(UiEvent::Command(Command::OpenPathRequested(pane, path)));
    }
    render(&inner);
    Ok(inner)
}

/// 만들다 실패: 만든 것을 정리한다 (메시지 루프 전이라 종료 메시지는 보내지 않음).
fn abandon_creation() {
    if let Some(inner) = current() {
        let _ = boundary::catch_panic("만들기 실패 정리", || {
            teardown(&inner);
            destroy_main(&inner);
        });
    }
    set_current(None);
}

fn destroy_main(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창 (이미 없어졌으면 실패를 무시).
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
    }
}

// ---------- 메시지 루프 ----------

/// 메시지 루프. 반환 = 종료 코드 (WM_QUIT 의 값, 패닉이면 4).
fn message_loop(inner: &Rc<Inner>) -> i32 {
    let mut msg = MSG::default();
    loop {
        if panicked() {
            return 4;
        }
        // SAFETY: 이 스레드의 모든 창 메시지를 지역 MSG 로 받는다.
        let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if got.0 == 0 {
            return msg.wParam.0 as i32;
        }
        if got.0 == -1 {
            log_error!("메시지 루프 오류 (GetMessageW = -1)");
            return 0;
        }
        if let Err(error) = boundary::catch_panic("메시지 루프", || process(inner, &msg)) {
            record_panic(error);
            return 4;
        }
    }
}

/// 메시지 1건 처리 + 시간 감시 (LC-06).
fn process(inner: &Inner, msg: &MSG) {
    // U6: 설정 창 대화 키 (Tab · Enter · Esc).
    if super::settings_dialog::pre_translate(msg) {
        return;
    }
    // U12: 빠른 이동 창 ↑ ↓ Enter Esc.
    if super::quick_jump::pre_translate(msg) {
        return;
    }
    let main = inner.hwnd.get();
    if msg.message == WM_TIMER && msg.hwnd == main && msg.wParam.0 == TIMER_HEARTBEAT {
        // 처리가 끝난 뒤 늦게 꺼낸 심장 박동: 증거가 아니므로 버린다.
        return;
    }
    if folder_measure::is_measure_timer(inner, msg) {
        folder_measure::after_message(inner);
        return;
    }
    if ops_measure::is_measure_timer(inner, msg) {
        ops_measure::after_message(inner);
        return;
    }
    let menu = is_menu_trigger(inner, msg);
    {
        let mut watchdog = inner.watchdog.borrow_mut();
        watchdog.begin(msg.message, Instant::now());
        if menu {
            watchdog.mark_menu();
        }
    }
    // SAFETY: 우리 주 창의 심장 박동 타이머 (처리 중 모달 루프가 돌면 주기적으로 옴).
    unsafe {
        SetTimer(
            Some(main),
            TIMER_HEARTBEAT,
            HEARTBEAT_INTERVAL.as_millis() as u32,
            None,
        )
    };
    let previous_cursor = menu.then(|| {
        // 기본 보기 · 트리의 클래식 메뉴를 만들기 전 대기 커서 (NFR-03 예외).
        // SAFETY: 시스템 대기 커서를 이 스레드 커서로 지정한다.
        unsafe {
            LoadCursorW(None, IDC_WAIT)
                .ok()
                .map(|wait| SetCursor(Some(wait)))
        }
    });
    if !pre_translate(inner, msg) {
        // SAFETY: GetMessageW 로 받은 메시지를 그대로 넘긴다.
        unsafe {
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
    if let Some(Some(previous)) = previous_cursor {
        // SAFETY: 앞에서 SetCursor 가 돌려준 이전 커서로 되돌린다.
        unsafe { SetCursor(Some(previous)) };
    }
    // SAFETY: 위의 심장 박동 타이머를 끈다.
    let _ = unsafe { KillTimer(Some(main), TIMER_HEARTBEAT) };
    let verdict = inner.watchdog.borrow_mut().end(Instant::now());
    publish_watchdog(inner);
    match verdict {
        Verdict::Slow {
            message,
            busy,
            total,
        } => log_warn!(
            "UI 메시지 처리 {} ({}) {:.1}ms (전체 {:.1}ms, NFR-03 기준 50ms 초과)",
            message_name(message),
            class_name(msg.hwnd),
            busy.as_secs_f64() * 1000.0,
            total.as_secs_f64() * 1000.0
        ),
        Verdict::Menu {
            message,
            busy,
            total,
        } => log_debug!(
            "셸 메뉴 구간 {} ({}) {:.1}ms (전체 {:.1}ms, NFR-03 예외)",
            message_name(message),
            class_name(msg.hwnd),
            busy.as_secs_f64() * 1000.0,
            total.as_secs_f64() * 1000.0
        ),
        Verdict::Normal => {}
    }
    note_frames(inner);
    folder_measure::after_message(inner);
    ops_measure::after_message(inner);
}

/// 로그용 창 클래스 이름 (우리 창 · 셸 보기 창 구분).
fn class_name(hwnd: HWND) -> String {
    if hwnd.is_invalid() {
        // check:diagnostic-context: 로그 줄의 창 클래스 자리 (느린 메시지 Warn).
        return "스레드 메시지".to_owned();
    }
    let mut buffer = [0u16; 64];
    // SAFETY: 창 핸들 값 (없어진 창이면 0 글자), 버퍼 길이는 슬라이스가 알려 준다.
    let len = unsafe { windows::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

/// 로그용 메시지 이름.
fn message_name(message: u32) -> String {
    let name = match message {
        WM_PAINT => "WM_PAINT",
        WM_TIMER => "WM_TIMER",
        WM_SIZE => "WM_SIZE",
        WM_KEYDOWN => "WM_KEYDOWN",
        WM_COMMAND => "WM_COMMAND",
        WM_APP_MAILBOX => "WM_APP_MAILBOX",
        WM_RBUTTONDOWN => "WM_RBUTTONDOWN",
        WM_RBUTTONUP => "WM_RBUTTONUP",
        0x0200 => "WM_MOUSEMOVE",
        0x0201 => "WM_LBUTTONDOWN",
        0x0202 => "WM_LBUTTONUP",
        0x0203 => "WM_LBUTTONDBLCLK",
        0x020A => "WM_MOUSEWHEEL",
        0x00A1 => "WM_NCLBUTTONDOWN",
        0x0102 => "WM_CHAR",
        0x0114 => "WM_HSCROLL",
        0x0115 => "WM_VSCROLL",
        _ => return format!("0x{message:04X}"),
    };
    name.to_owned()
}

/// 기본 보기 · 트리의 우클릭 · 메뉴 키: 셸 메뉴를 만드는 메시지 (NFR-03 예외 구간 + 대기 커서).
fn is_menu_trigger(inner: &Inner, msg: &MSG) -> bool {
    let key = msg.wParam.0 as u16;
    let trigger = match msg.message {
        WM_RBUTTONDOWN | WM_RBUTTONUP => true,
        WM_KEYDOWN | WM_SYSKEYDOWN => key == VK_APPS.0 || (key == VK_F10.0 && key_down(VK_SHIFT)),
        _ => false,
    };
    trigger && in_shell_control(inner, msg.hwnd)
}

/// 기본 보기 · 트리 창 (또는 그 자손) 인지.
fn in_shell_control(inner: &Inner, hwnd: HWND) -> bool {
    if inner.tree().is_some_and(|t| t.contains(hwnd)) {
        return true;
    }
    inner.browsers().iter().any(|b| b.contains(hwnd))
}

fn key_down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    // SAFETY: 가상 키 번호로 이 스레드 키 상태 조회.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// 번역 전 처리. `true` = 처리함 (Translate · Dispatch 생략).
fn pre_translate(inner: &Inner, msg: &MSG) -> bool {
    // U5 (S9): 마우스 누름 · 키 입력 = 그 pane 활성화 (메시지는 그대로 계속 처리).
    split_ui::pre_translate(inner, msg);
    if msg.message == u::WM_LBUTTONDBLCLK
        && inner
            .browser(inner.active())
            .is_some_and(|b| b.contains(msg.hwnd))
        && list_background(msg)
    {
        dispatch(inner, Command::GoUp(inner.active()));
        return true;
    }
    // 0. 마우스 X1 · X2 = 뒤로 · 앞으로 (창 안 어디서든, BR-N-53, U2 입력 N20).
    if is_x_button(msg.message) {
        return on_x_button(inner, msg);
    }
    if !(WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) {
        return false;
    }
    let key = msg.wParam.0 as u16;
    // 0-1. U3 (O12): Winder 화면 (이름 편집 상자 · 칼럼뷰 창, C2) → 파일 조작 화면 (C1).
    if u3_pre_translate(inner, msg) {
        return true;
    }
    // 0-2. U4 (C12 → UC): 칼럼뷰 컨트롤 키 우선 (BR-C-55).
    if column_ui::pre_translate(inner, msg) {
        return true;
    }
    // 1-1. 단축키 표 → 입력란 키 (주소창 · 검색창 Enter · Esc · ↑ · ↓ · Tab, U2 입력 N20, BR-N-51 · 52).
    if input_key(inner, msg) {
        return true;
    }
    // 2. 기본 보기 가속키 (F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z, S3 실측 경로).
    if inner.browsers().iter().any(|b| b.forward_accelerator(msg)) {
        return true;
    }
    // 3. Tab · Shift+Tab: 툴바 → 트리 → 내용 → 배너 닫기 단추 순서 (NFR 5절).
    if msg.message == WM_KEYDOWN
        && key == VK_TAB.0
        && !key_down(VK_CONTROL)
        && !key_down(VK_MENU)
        && cycle_focus(inner, key_down(VK_SHIFT))
    {
        return true;
    }
    // 4. 우리 단추에서 Enter = 누름 (Space 는 단추가 처리).
    if msg.message == WM_KEYDOWN && key == VK_RETURN.0 && is_our_button(inner, msg.hwnd) {
        // SAFETY: 우리 단추 창에 누름 메시지 (BN_CLICKED 가 부모로 간다).
        unsafe { SendMessageW(msg.hwnd, BM_CLICK, None, None) };
        return true;
    }
    false
}

fn is_our_button(inner: &Inner, hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let in_toolbar = inner
        .toolbar
        .get()
        .is_some_and(|t| t.buttons().contains(&hwnd));
    in_toolbar
        || is_nav_button(inner, hwnd)
        || inner
            .banner
            .borrow()
            .as_ref()
            .is_some_and(|b| b.closes.contains(&hwnd))
}

// ---------- 포커스 ----------

#[derive(Debug, Clone, Copy)]
enum Stop {
    Window(HWND),
    Tree,
    Content(PaneId),
}

fn focus_stops(inner: &Inner) -> Vec<Stop> {
    let mut stops: Vec<Stop> = inner
        .toolbar
        .get()
        .map(|t| t.buttons().into_iter().map(Stop::Window).collect())
        .unwrap_or_default();
    if inner.tree().is_some() {
        stops.push(Stop::Tree);
    }
    let live = inner.state.borrow().layout.kind;
    let pane_ids: Vec<PaneId> = inner
        .panes
        .borrow()
        .iter()
        .map(|p| p.id)
        .filter(|p| live.shows(*p))
        .collect();
    for pane in pane_ids {
        // pane 머리 줄 (이동 버튼 · 주소창 · 검색창, U2) → 내용.
        stops.extend(
            header_focus_stops(inner, pane)
                .into_iter()
                .map(Stop::Window),
        );
        stops.push(Stop::Content(pane));
    }
    let banner_rows = inner.banner_rows.borrow().len();
    if let Some(banner) = inner.banner.borrow().as_ref() {
        let actions = inner.banner_actions.borrow();
        for row in 0..banner_rows {
            if actions.get(row).copied().unwrap_or(false) {
                stops.push(Stop::Window(banner.actions[row]));
            }
            if let Some(close) = banner.closes.get(row) {
                stops.push(Stop::Window(*close));
            }
        }
    }
    stops
}

fn stop_contains(inner: &Inner, stop: Stop, hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    match stop {
        Stop::Window(window) => window == hwnd,
        Stop::Tree => inner.tree().is_some_and(|t| t.contains(hwnd)),
        Stop::Content(pane) => {
            // U4 (C12 → UC): 칼럼뷰 창이 보이는 중이면 그것이 pane 내용.
            if let Some(view) = column_ui::view_hwnd(inner, pane) {
                // SAFETY: 창 핸들 값만 비교한다.
                return view == hwnd || unsafe { IsChild(view, hwnd) }.as_bool();
            }
            inner
                .browser(pane)
                .is_some_and(|browser| browser.contains(hwnd))
        }
    }
}

fn focus_stop(inner: &Inner, stop: Stop) -> bool {
    match stop {
        Stop::Window(window) => {
            // SAFETY: 우리 단추 창 (보일 때만) 에 포커스.
            unsafe { IsWindowVisible(window).as_bool() && SetFocus(Some(window)).is_ok() }
        }
        Stop::Tree => inner.tree().is_some_and(|t| t.focus()),
        Stop::Content(pane) => focus_content(inner, pane),
    }
}

fn focus_content(inner: &Inner, pane: PaneId) -> bool {
    // U4 (C12 → UC): 칼럼뷰 창이 보이는 중이면 그 창에.
    if let Some(view) = column_ui::view_hwnd(inner, pane) {
        // SAFETY: 우리 칼럼뷰 창에 포커스.
        return unsafe { SetFocus(Some(view)).is_ok() };
    }
    inner.browser(pane).is_some_and(|browser| browser.focus())
}

/// Tab 순환. `true` = 포커스를 옮김.
fn cycle_focus(inner: &Inner, backwards: bool) -> bool {
    let stops = focus_stops(inner);
    if stops.is_empty() {
        return false;
    }
    // SAFETY: 이 스레드의 포커스 창 조회.
    let focused = unsafe { GetFocus() };
    let current = stops
        .iter()
        .position(|stop| stop_contains(inner, *stop, focused));
    let count = stops.len();
    for step in 1..=count {
        let index = match (current, backwards) {
            (Some(c), false) => (c + step) % count,
            (Some(c), true) => (c + count - step % count) % count,
            (None, false) => step - 1,
            (None, true) => count - step,
        };
        if focus_stop(inner, stops[index]) {
            return true;
        }
    }
    false
}

/// 주 창이 다시 활성화될 때 포커스 복원 (마지막 자식, 없으면 활성 pane 내용).
fn restore_focus(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    let last = inner.last_focus.get();
    // SAFETY: 창 핸들 값 검사 후 우리 자식 창에 포커스.
    let restored = unsafe {
        !last.is_invalid()
            && IsWindow(Some(last)).as_bool()
            && IsChild(hwnd, last).as_bool()
            && IsWindowVisible(last).as_bool()
            && SetFocus(Some(last)).is_ok()
    };
    if !restored {
        let pane = inner.active();
        focus_content(inner, pane);
    }
}

// ---------- 첫 프레임 · 시작 측정 (BR-F-02, NFR-01) ----------

fn since_process_start() -> Option<Duration> {
    metrics::since_process_start().ok()
}

/// 첫 WM_PAINT 처리 뒤 DwmFlush 완료 = 첫 프레임 (설계 Q8-A). 시작 요약 1줄 (release 에서도).
fn first_frame(inner: &Inner) {
    // SAFETY: 다음 DWM 합성까지 기다린다 (인수 없음).
    let _ = unsafe { DwmFlush() };
    let timing = {
        let mut progress = inner.startup.borrow_mut();
        if progress.first_frame {
            return;
        }
        progress.first_frame = true;
        let frame = progress.after_tree.map(|t| t.elapsed()).unwrap_or_default();
        progress
            .clock
            .timing
            .record(StartupStage::FirstFrame, frame);
        progress.clock.timing.total = progress.clock.main_start.elapsed();
        progress.clock.timing.since_process_create = since_process_start();
        let timing = progress.clock.timing.clone();
        progress.report.timing = Some(timing.clone());
        timing
    };
    log::write_forced(LogLevel::Info, &timing.summary_line());
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창에 지연 단계 메시지 (첫 프레임 처리 밖에서).
    let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_AFTER_FIRST_FRAME, WPARAM(0), LPARAM(0)) };
}

/// 첫 프레임 뒤 지연 단계 (LC-08): 작업 스레드 2 ~ 4, 실행 단축키 안내, 트리 즐겨찾기 루트, 상태 갱신.
fn after_first_frame(inner: &Inner) {
    if let Some(runner) = inner.runner.borrow().as_ref() {
        runner.start_remaining_workers();
    }
    let timing = inner.startup.borrow().report.timing.clone();
    if let Some(timing) = timing {
        dispatch(inner, Command::Started(timing.clone()));
        let handle = inner.ui_handle();
        with_observer(inner, |observer| observer.first_frame(&timing, &handle));
    }
    if let Some(hotkey) = inner.hotkey.clone() {
        let sender = inner.sender.clone();
        spawn_helper("winder-hotkey-check", move || {
            let notice = hotkey
                .lock()
                .map_err(|_| AppError::io("실행 단축키 잠금 실패"))
                .and_then(|h| h.startup_notice());
            match notice {
                Ok(notice) => sender.send(UiEvent::Command(Command::HotkeyNotice(notice))),
                Err(error) => log_debug!("실행 단축키 상태 확인 실패: {error}"),
            }
        });
    }
    start_update_check(inner);
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 상태 표시줄 갱신 · 업데이트 다시 확인 타이머.
    unsafe {
        SetTimer(Some(hwnd), TIMER_STATUS, STATUS_INTERVAL_MS, None);
        SetTimer(Some(hwnd), TIMER_UPDATE_CHECK, UPDATE_CHECK_POLL_MS, None);
    }
    refresh_status(inner);
    input_after_first_frame(inner);
    u3_after_first_frame(inner);
}

/// 첫 이동 완료 = `ready` (BR-F-02). `at` = 콜백 시각.
fn note_ready(inner: &Inner, at: Instant) {
    let ready = {
        let mut progress = inner.startup.borrow_mut();
        if progress.ready_seen {
            return;
        }
        progress.ready_seen = true;
        progress.ready_at = Some(Instant::now());
        let ready = since_process_start().map(|now| now.saturating_sub(at.elapsed()));
        progress.report.ready = ready;
        ready
    };
    if let Some(ready) = ready {
        log::write_forced(LogLevel::Info, &ready_line(ready));
        let handle = inner.ui_handle();
        with_observer(inner, |observer| observer.ready(ready, &handle));
    }
}

/// 참고 지표 (그릴 창이 남지 않은 첫 시점): 창 전체 첫 그리기 · 항목 그리기 끝 (M21 측정기).
fn note_frames(inner: &Inner) {
    let (want_full, want_items, want_content, ready_at) = {
        let progress = inner.startup.borrow();
        if progress.measured || !progress.first_frame {
            return;
        }
        let report = &progress.report;
        (
            report.full_frame.is_none(),
            progress.ready_seen && report.items_shown.is_none(),
            report.items_shown.is_some() && report.content_frame.is_none(),
            progress.ready_at,
        )
    };
    if want_items {
        let pane = inner.active();
        let shown = inner
            .browser(pane)
            .and_then(|b| b.item_count())
            .is_some_and(|count| count > 0);
        let timed_out = ready_at.is_some_and(|t| t.elapsed() > ITEMS_SHOWN_TIMEOUT);
        if shown || timed_out {
            let now = since_process_start();
            let mut progress = inner.startup.borrow_mut();
            progress.report.items_shown = if shown { now } else { None };
            if timed_out && !shown {
                progress.measured = true;
            }
        }
    }
    if want_full || want_content {
        // SAFETY: 이 스레드 큐 상태 조회 (상위 16비트 = 큐에 있는 종류).
        let pending = (unsafe { GetQueueStatus(QS_PAINT) } >> 16) & QS_PAINT.0;
        if pending == 0 {
            let now = since_process_start();
            let mut progress = inner.startup.borrow_mut();
            if want_full {
                progress.report.full_frame = now;
            }
            if want_content {
                progress.report.content_frame = now;
                progress.measured = true;
            }
        }
    }
    let finished = {
        let progress = inner.startup.borrow();
        progress.measured.then(|| progress.report.clone())
    };
    if let Some(report) = finished {
        let handle = inner.ui_handle();
        with_observer(inner, |observer| observer.measured(&report, &handle));
    }
}

fn with_observer(inner: &Inner, f: impl FnOnce(&mut dyn StartupObserver)) {
    // 관찰자가 다시 들어와도 빌림이 겹치지 않게 꺼냈다 돌려놓는다.
    let taken = inner.observer.borrow_mut().take();
    if let Some(mut observer) = taken {
        f(observer.as_mut());
        let mut slot = inner.observer.borrow_mut();
        if slot.is_none() {
            *slot = Some(observer);
        }
    }
}

pub(crate) fn spawn_helper(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _ = boundary::catch_panic("보조 스레드", job);
        });
    if let Err(error) = spawned {
        log_warn!("보조 스레드 {name} 를 만들지 못했습니다: {error}");
    }
}

// ---------- 창 프로시저 ----------

/// 주 창 프로시저 (BR-F-14 경계).
extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("주 창", hwnd, msg, wparam, lparam, || match current() {
        Some(inner) if inner.hwnd.get() == hwnd => main_message(&inner, hwnd, msg, wparam, lparam),
        _ => default_proc(hwnd, msg, wparam, lparam),
    })
}

fn main_message(inner: &Inner, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            on_timer(inner, wparam.0);
            LRESULT(0)
        }
        WM_APP_MAILBOX => {
            drain_mailbox(inner);
            LRESULT(0)
        }
        WM_APP_AFTER_FIRST_FRAME => {
            after_first_frame(inner);
            LRESULT(0)
        }
        super::WM_APP_SPLIT => {
            split_ui::on_job(inner);
            LRESULT(0)
        }
        msg if msg == session_ui::settings_message() => {
            session_ui::on_settings_message(wparam);
            LRESULT(0)
        }
        u::WM_SETCURSOR
            if (lparam.0 & 0xFFFF) as u32 == u::HTCLIENT
                && (sidebar_ui::set_cursor(inner) || split_ui::set_cursor(inner)) =>
        {
            LRESULT(1)
        }
        u::WM_LBUTTONDOWN if sidebar_ui::button_down(inner, x_of(lparam), y_of(lparam)) => {
            LRESULT(0)
        }
        u::WM_MOUSEMOVE if sidebar_ui::mouse_move(inner, x_of(lparam)) => LRESULT(0),
        u::WM_LBUTTONUP if sidebar_ui::button_up(inner, x_of(lparam)) => LRESULT(0),
        u::WM_LBUTTONDOWN if split_ui::button_down(inner, x_of(lparam), y_of(lparam)) => LRESULT(0),
        u::WM_MOUSEMOVE if split_ui::mouse_move(inner, x_of(lparam), y_of(lparam)) => LRESULT(0),
        u::WM_LBUTTONUP if split_ui::button_up(inner, x_of(lparam), y_of(lparam)) => LRESULT(0),
        u::WM_CAPTURECHANGED => {
            sidebar_ui::capture_lost();
            split_ui::capture_lost(inner);
            default_proc(hwnd, msg, wparam, lparam)
        }
        WM_APP_RETIRE => {
            retire_excess(inner, PaneId(u8::try_from(wparam.0).unwrap_or(u8::MAX)));
            LRESULT(0)
        }
        WM_SIZE => {
            layout(inner);
            LRESULT(0)
        }
        u::WM_NCCALCSIZE => caption::calc_size(hwnd, wparam, lparam),
        u::WM_NCHITTEST => caption::hit_test(hwnd, wparam, lparam, tabs_ui::height(inner.dpi())),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            {
                let painter = Painter::begin(hwnd);
                fill(painter.hdc(), client_rect(hwnd), inner.palette().background);
                split_ui::paint(inner, painter.hdc());
            }
            if !inner.startup.borrow().first_frame {
                first_frame(inner);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            on_dpi_changed(inner, (wparam.0 & 0xFFFF) as u32, lparam);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let dpi = window_dpi(hwnd);
            let (width, height) = MIN_WINDOW_SIZE_DIP;
            // SAFETY: WM_GETMINMAXINFO 의 lparam 은 호출 동안 유효한 MINMAXINFO 포인터.
            unsafe {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                info.ptMinTrackSize.x = scale(width, dpi);
                info.ptMinTrackSize.y = scale(height, dpi);
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            refresh_theme(inner, msg == WM_SETTINGCHANGE);
            if msg == WM_SETTINGCHANGE {
                schedule_display_read(inner);
            }
            default_proc(hwnd, msg, wparam, lparam)
        }
        // U2 입력 (N20): 장치 변경 (드라이브 종류 · 제거된 볼륨, LC-22), 셸 변경 알림 (LC-19).
        WM_DEVICECHANGE => {
            on_device_change(inner, wparam, lparam);
            default_proc(hwnd, msg, wparam, lparam)
        }
        WM_APP_SHELL_CHANGE => {
            on_shell_change(inner, wparam, lparam);
            LRESULT(0)
        }
        // U4 (C12 → UC): 칼럼뷰 열 폴더 변경 알림 (LC-36).
        WM_APP_RESULTS_CHANGE => {
            on_results_change(inner, wparam, lparam);
            LRESULT(0)
        }
        WM_APP_COLUMN_CHANGE => {
            column_ui::on_column_change(inner, wparam, lparam);
            LRESULT(0)
        }
        // U3 (O12): 클립보드 변경 알림 (LC-27) · 셸 프로세스 참조 수 (LC-26) · 주 창 소유 메뉴 메시지 (LC-30).
        WM_CLIPBOARDUPDATE => {
            on_clipboard_update(inner);
            LRESULT(0)
        }
        WM_APP_REFS => {
            on_shell_refs(inner);
            LRESULT(0)
        }
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            shell_ui::menu_message(inner, msg, wparam, lparam)
                .unwrap_or_else(|| default_proc(hwnd, msg, wparam, lparam))
        }
        // BR-F-49 (FR-14 보호): 실행할 때 넘어온 단축키를 창에 묶지 않는다 (묶이면 다음 입력이 이 창을 활성화하고
        // 새 프로세스를 만들지 않음, S2b 실측). 기본 처리에 넘기지 않고 "묶지 않음" 을 돌려준다.
        WM_SETHOTKEY => LRESULT(0),
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                // SAFETY: 이 스레드의 포커스 창 조회.
                inner.last_focus.set(unsafe { GetFocus() });
                default_proc(hwnd, msg, wparam, lparam)
            } else {
                restore_focus(inner);
                jump_ui::refresh_pins(inner);
                LRESULT(0)
            }
        }
        WM_SETFOCUS => {
            restore_focus(inner);
            LRESULT(0)
        }
        WM_CLOSE => {
            dispatch(inner, Command::CloseRequested);
            LRESULT(0)
        }
        WM_DESTROY => {
            teardown(inner);
            if inner.loop_running.get() {
                // SAFETY: 이 스레드 메시지 루프 끝내기 (종료 코드).
                unsafe { PostQuitMessage(i32::from(inner.exit_code.get().code())) };
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}

fn on_timer(inner: &Inner, id: usize) {
    match id {
        TIMER_HEARTBEAT => inner.watchdog.borrow_mut().heartbeat(Instant::now()),
        TIMER_STATUS => refresh_status(inner),
        TIMER_UPDATE_CHECK => start_update_check(inner),
        TIMER_TREE_FOLLOW => {
            if let Some(tree) = inner.tree() {
                tree.tree_changed();
            }
            arm_tree_follow(inner);
        }
        id if is_input_timer(id) => on_input_timer(inner, id),
        // U3 (O12): 닫는 중 시간 확인 (LC-26) · 모달 루프 안에서 창 프로시저로 온 조작 측정 타이머 (LC-33).
        id if is_close_check_timer(id) => on_close_check_timer(inner, id),
        TIMER_OPS_MEASURE => ops_measure::after_message(inner),
        crate::ids::TIMER_SPLIT_JOB => split_ui::on_deferred(inner),
        crate::ids::TIMER_COVER => cover::on_timer(inner),
        crate::ids::TIMER_FILTER_REFILL => refill_filtered(inner),
        crate::ids::TIMER_RESULTS_SORT => sort_results(inner),
        crate::ids::TIMER_SCROLL_BACK => split_ui::on_scroll_back(inner),
        crate::ids::TIMER_SESSION | crate::ids::TIMER_SESSION_DUE => session_ui::tick(inner),
        // U4 (C12): 미리보기 머묾 · 시간 감시 (LC-40 · 44), 열 감시 다시 열거 (LC-36, UC).
        id if is_u4_timer(id) => on_u4_timer(inner, id),
        id if id >= TIMER_NAV_SLOW_FIRST => {
            let hwnd = inner.hwnd.get();
            // SAFETY: 우리 주 창의 이동 대기 기한 타이머 (1회용).
            let _ = unsafe { KillTimer(Some(hwnd), id) };
            let pane = PaneId(u8::try_from(id - TIMER_NAV_SLOW_FIRST).unwrap_or(u8::MAX));
            let mut changed = false;
            if let Some(p) = inner.panes.borrow_mut().iter_mut().find(|p| p.id == pane)
                && p.nav_since.is_some()
            {
                p.nav_slow = true;
                changed = true;
            }
            if changed {
                refresh_strips(inner);
            }
        }
        _ => {}
    }
}

fn on_dpi_changed(inner: &Inner, dpi: u32, lparam: LPARAM) {
    let dpi = if dpi == 0 { DEFAULT_DPI } else { dpi };
    let font = GdiFont::message(dpi);
    {
        let mut look = inner.look.borrow_mut();
        look.dpi = dpi;
        look.font = font;
    }
    let toolbar = inner.toolbar.get();
    let banner = inner.banner.borrow().clone();
    inner.with_font(|font| {
        if let Some(font) = font {
            if let Some(toolbar) = toolbar {
                toolbar.set_font(font);
            }
            if let Some(banner) = &banner {
                banner.set_font(font);
            }
        }
    });
    set_input_fonts(inner);
    // SAFETY: WM_DPICHANGED 의 lparam 은 권장 창 사각형 (RECT) 포인터.
    let suggested = unsafe { *(lparam.0 as *const RECT) };
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창을 권장 사각형으로 (WM_SIZE 가 배치를 다시 한다, BR-F-08).
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            suggested.left,
            suggested.top,
            suggested.right - suggested.left,
            suggested.bottom - suggested.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    layout(inner);
    // 숨은 보기는 옛 배율로 그려져 있다: 돌아올 때 다시 만든다.
    tab_cache::trim(inner, 0);
    dispatch(inner, Command::DpiChanged(dpi));
    redraw_all(inner);
}

/// 시스템 색 · 강조색 · 고대비 변경 (BR-F-61): 다시 판정해 팔레트를 바꾸고 `ThemeChanged`.
fn refresh_theme(inner: &Inner, fonts: bool) {
    let mode = inner.state.borrow().settings.general.theme;
    let info = theme::current_theme(mode);
    theme::apply_app_mode(info.dark);
    let palette = theme::palette_for(&info);
    if let Some(tree) = inner.tree() {
        theme::apply_control(tree.window(), info.dark);
        theme::apply_tree_colors(tree.window(), &palette);
    }
    let changed = {
        let mut look = inner.look.borrow_mut();
        let changed = look.palette != palette;
        if changed {
            look.palette = palette;
            // 시험용 팔레트를 켠 동안에는 붓도 그 팔레트를 따른다 (TV-05).
            let effective = look.palette_override.unwrap_or(palette);
            look.background = SolidBrush::new(effective.background);
            look.banner = SolidBrush::new(effective.banner_background);
        }
        if fonts {
            look.font = GdiFont::message(look.dpi);
        }
        changed
    };
    if fonts {
        let toolbar = inner.toolbar.get();
        let banner = inner.banner.borrow().clone();
        inner.with_font(|font| {
            if let Some(font) = font {
                if let Some(toolbar) = toolbar {
                    toolbar.set_font(font);
                }
                if let Some(banner) = &banner {
                    banner.set_font(font);
                }
            }
        });
        set_input_fonts(inner);
    }
    dispatch(inner, Command::ThemeChanged(info));
    if changed || fonts {
        tab_cache::trim(inner, 0);
        redraw_all(inner);
    }
}

/// 설정의 테마 선택이 지금 그리는 테마와 다르면 다시 판정 (U13 FR-53, 즉시 적용).
fn sync_theme(inner: &Inner) {
    let mode = inner.state.borrow().settings.general.theme;
    if inner.look.borrow().mode == mode {
        return;
    }
    inner.look.borrow_mut().mode = mode;
    if inner.look.borrow().theme.dark != theme::current_theme(mode).dark {
        refresh_theme(inner, false);
        if let Some(tree) = inner.tree() {
            tree.tree_changed();
        }
    }
}

/// `Effect::ApplyTheme`: 제목 표시줄 · Mica (BR-F-60 · 62).
fn apply_theme(inner: &Inner, info: ThemeInfo) {
    inner.look.borrow_mut().theme = info;
    let (light, backdrop) = theme::apply_frame(inner.hwnd.get(), &info);
    if !light || !backdrop {
        log_debug!("DWM 창 외형 일부 적용 실패 (라이트 제목 {light}, Mica {backdrop})");
    }
}

fn redraw_all(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창과 모든 자식 창을 다시 그리게 한다.
    let _ = unsafe {
        RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        )
    };
}

// ---------- 툴바 · 배너 ----------

/// 툴바 단추 (`BN_CLICKED`).
pub(crate) fn on_toolbar_command(inner: &Inner, id: u16, button: HWND) {
    match id {
        IDC_TOOLBAR_VERIFY => show_verify_menu(inner, button),
        // U2 명령 모음 (N19, BR-N-22 · 23 · 25).
        IDC_TOOLBAR_VIEW | IDC_TOOLBAR_SORT | IDC_TOOLBAR_GROUP | IDC_TOOLBAR_SHOW => {
            show_command_menu(inner, id, button);
        }
        // U5 (S10, BR-S-19): 레이아웃 메뉴.
        crate::ids::IDC_TOOLBAR_LAYOUT => show_layout_menu(inner, button),
        crate::ids::IDC_TOOLBAR_SETTINGS => dispatch(inner, Command::OpenSettings),
        // U3 명령 모음 파일 조작 버튼 (O12 → C1 O13, BR-O-41 · 42).
        id if IDC_TOOLBAR_FILE_OPS.contains(&id) => ops::on_command_button(inner, id, button),
        _ => {}
    }
}

/// 검증 메뉴 (debug): TV 항목 → `RunVerification`, 시험용 팔레트 전환 (TV-05).
fn show_verify_menu(inner: &Inner, button: HWND) {
    // SAFETY: 팝업 메뉴를 만들어 항목을 붙이고, 단추 아래에 띄운 뒤 없앤다.
    let picked = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        for (index, id) in TvId::ALL.iter().enumerate() {
            let label = HSTRING::from(format!("{} {}", id.code(), id.title()));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                usize::from(IDC_VERIFY_MENU_FIRST) + index,
                &label,
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let checked = if inner.look.borrow().palette_override.is_some() {
            MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING | checked,
            usize::from(IDC_VERIFY_MENU_PALETTE),
            &HSTRING::from(text(StrKey::VerifyTestPalette)),
        );
        let mut rect = RECT::default();
        let _ = GetWindowRect(button, &mut rect);
        let picked = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_TOPALIGN).0,
            rect.left,
            rect.bottom,
            inner.hwnd.get(),
            None,
        );
        let _ = DestroyMenu(menu);
        picked.0 as u32
    };
    if picked == u32::from(IDC_VERIFY_MENU_PALETTE) {
        {
            let mut look = inner.look.borrow_mut();
            look.palette_override = match look.palette_override {
                Some(_) => None,
                None => Some(Palette::verification()),
            };
            let palette = look.palette_override.unwrap_or(look.palette);
            look.background = SolidBrush::new(palette.background);
            look.banner = SolidBrush::new(palette.banner_background);
        }
        redraw_all(inner);
        return;
    }
    let first = u32::from(IDC_VERIFY_MENU_FIRST);
    if let Some(id) = picked
        .checked_sub(first)
        .and_then(|i| TvId::ALL.get(i as usize))
    {
        run_verification(inner, *id);
    }
}

#[cfg(debug_assertions)]
fn run_verification(inner: &Inner, id: TvId) {
    dispatch(inner, Command::RunVerification(id));
}

#[cfg(not(debug_assertions))]
fn run_verification(_inner: &Inner, _id: TvId) {}

/// 배너 닫기 단추 (`row` = 배너 줄 순번).
/// U6 배너 동작 단추 (복원 제안 [복원], BR-G-34).
pub(crate) fn on_banner_action(inner: &Inner, row: usize) {
    let id = inner.banner_rows.borrow().get(row).map(|(id, _)| *id);
    if let Some(id) = id {
        dispatch(inner, Command::NoticeAction(id));
    }
}

pub(crate) fn on_banner_close(inner: &Inner, row: usize) {
    let id = inner.banner_rows.borrow().get(row).map(|(id, _)| *id);
    if let Some(id) = id {
        dispatch(inner, Command::NoticeDismissed(id));
    }
}

// ---------- 우편함 (LC-04) ----------

/// 작업 결과 → 우편함 (작업 스레드 · 감시 스레드에서 불림, 막지 않음).
struct TaskSink(Sender);

impl TaskEventSink for TaskSink {
    fn deliver(&self, event: TaskEvent) {
        self.0.send(UiEvent::Command(event.into_command()));
    }
}

/// 알림 1회에 8ms 분량 처리, 남으면 다시 알림 (설계 Q12-A). 화면 반영은 끝에 1번.
fn drain_mailbox(inner: &Inner) {
    let sender = inner.sender.clone();
    let deferred = inner.defer_render.replace(true);
    let drained = sender
        .mailbox()
        .drain(UI_BUDGET_PER_WAKE, Instant::now, |event| {
            handle_event(inner, event)
        });
    inner.defer_render.set(deferred);
    if !deferred {
        render(inner);
        finish_exit(inner);
    }
    if drained.more {
        sender.post();
    }
}

fn handle_event(inner: &Inner, event: UiEvent) {
    match event {
        UiEvent::Command(command) => dispatch(inner, command),
        UiEvent::Browser(pane, serial, event) => match browser_role(inner, pane, serial) {
            BrowserRole::Current => on_browser_event(inner, pane, event),
            BrowserRole::Retired => on_retired_browser_event(inner, pane, serial, &event),
            BrowserRole::Gone => {
                tab_cache::on_event(inner, pane, serial, &event);
            }
        },
        UiEvent::ResultsChecked { id, items, last } => {
            on_results_checked(inner, id, &items, last);
        }
        UiEvent::TreeSelection { user } => on_tree_selection(inner, user),
        UiEvent::JumpData(data) => {
            jump_ui::loaded(*data);
            sidebar_ui::refresh_top(inner);
            render(inner);
        }
        UiEvent::PinnedFolders(pinned) => {
            jump_ui::pins_loaded(pinned);
            sidebar_ui::refresh_top(inner);
            render(inner);
        }
        UiEvent::JumpChosen {
            path,
            check,
            new_tab,
        } => jump_ui::checked(inner, path, check, new_tab),
        UiEvent::TreeExpanded => {
            if let Some(tree) = inner.tree() {
                tree.tree_changed();
            }
            arm_tree_follow(inner);
        }
        // U3 (O12 → C1): 파일 조작 화면 사건. U4 (C12 → UP): 기본 보기 선택 → `DefaultViewSelection`.
        UiEvent::Ops(event) => {
            let selection = match &event {
                ops::OpsEvent::SelectionChanged(pane) => Some(*pane),
                ops::OpsEvent::ContentsChanged(_) => None,
            };
            ops::on_event(inner, event);
            if let Some(pane) = selection {
                preview_ui::on_default_selection(inner, pane);
            }
        }
        // U4 (C12 → UP): 미리보기 스레드 결과 (세대 대조 → `PreviewReported`).
        UiEvent::Preview(report) => preview_ui::on_report(inner, report),
    }
}

/// 지금 보기의 이동 이벤트 → 명령 (BR-F-83).
fn on_browser_event(inner: &Inner, pane: PaneId, event: BrowserEvent) {
    match event {
        BrowserEvent::Pending => dispatch(inner, Command::NavigationPending(pane)),
        BrowserEvent::Complete { id, at } => {
            folder_measure::point_at(FolderPoint::NavComplete, at);
            note_ready(inner, at);
            if let Some(id) = id {
                let name = display_name(&id);
                dispatch(
                    inner,
                    Command::LocationChanged(pane, Location::Item { id, name }),
                );
            }
        }
        BrowserEvent::Failed { id } => {
            let name = id.as_ref().map(display_name).unwrap_or_default();
            dispatch(inner, Command::NavigationFailed(pane, AppError::io(name)));
        }
        BrowserEvent::EnumDone { at } => on_enum_done(inner, pane, at),
        BrowserEvent::ViewChanged => on_view_changed(inner, pane),
        BrowserEvent::OpenFolder(location) => {
            dispatch(inner, Command::NavigateRequested(pane, location));
        }
    }
}

/// 보기 `serial` 의 역할 (pane 이 없으면 없앤 보기로 본다).
fn browser_role(inner: &Inner, pane: PaneId, serial: BrowserSerial) -> BrowserRole {
    inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .map_or(BrowserRole::Gone, |p| p.browsers.role(serial))
}

/// 교체된 보기의 이전 이동이 끝남 (완료 · 실패) → 그 보기를 없앤다. 이동 시작 이벤트는 무시 (BR-F-83).
fn on_retired_browser_event(
    inner: &Inner,
    pane: PaneId,
    serial: BrowserSerial,
    event: &BrowserEvent,
) {
    let reason = match event {
        BrowserEvent::Complete { .. } => RetireReason::Completed,
        BrowserEvent::Failed { .. } => RetireReason::Failed,
        BrowserEvent::Pending
        | BrowserEvent::EnumDone { .. }
        | BrowserEvent::ViewChanged
        | BrowserEvent::OpenFolder(_) => return,
    };
    release_retired(inner, pane, serial, reason);
}

/// pane 의 새 보기 번호.
fn reserve_browser(inner: &Inner, pane: PaneId) -> BrowserSerial {
    inner
        .panes
        .borrow_mut()
        .iter_mut()
        .find(|p| p.id == pane)
        .map_or(BrowserSerial(0), |p| p.browsers.reserve())
}

/// 진행 중인 이동 (응답 없는 경로 등) 때문에 보기가 새 이동을 거절함 (`ERROR_BUSY`, TV-07 실측) → 새 보기를
/// 만들어 `location` 으로 이동하고, 거절한 보기는 감춰 두었다가 그 이동이 끝나면 없앤다 (BR-F-83 "취소 = 다른
/// 폴더로 이동"). 새 보기의 첫 이동은 호출 안에서 끝나므로 (스파이크 실측) 내 PC 로 만들고, 목적지로는 그
/// 뒤 비동기 이동한다 (목적지가 응답 없는 경로여도 UI 스레드가 기다리지 않게).
fn replace_browser(inner: &Inner, pane: PaneId, location: &Location) {
    let started = Instant::now();
    let serial = reserve_browser(inner, pane);
    let hidden = inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .is_none_or(|p| p.default_hidden);
    let rect = if hidden {
        Rect::default()
    } else {
        pane_content_rect(inner, pane)
    };
    let view = pane_view(inner, pane);
    let created = ExplorerHost::create(
        inner.hwnd.get(),
        rect,
        pane,
        serial,
        &Location::ThisPc,
        &view,
        inner.sender.clone(),
    );
    let host = match created {
        Ok(host) => Rc::new(host),
        Err(error) => {
            log_error!("진행 중인 이동을 대신할 기본 보기를 만들지 못했습니다: {error}");
            inner
                .queue
                .borrow_mut()
                .push_back(Command::NavigationFailed(pane, error));
            return;
        }
    };
    let retired = inner
        .panes
        .borrow_mut()
        .iter_mut()
        .find(|p| p.id == pane)
        .and_then(|p| p.browsers.install(serial, Rc::clone(&host)).cloned());
    if let Some(retired) = retired {
        // SAFETY: 이 스레드의 포커스 창 핸들만 읽는다.
        let had_focus = retired.contains(unsafe { GetFocus() });
        retired.set_rect(Rect::default());
        if had_focus {
            focus_content(inner, pane);
        }
    }
    if *location != Location::ThisPc
        && let Err(error) = guard("기본 보기 이동", || host.navigate(location))
    {
        inner
            .queue
            .borrow_mut()
            .push_back(Command::NavigationFailed(pane, error));
    }
    log_warn!(
        "기본 보기 교체: 진행 중인 이동이 새 이동을 거절 (ERROR_BUSY) → pane {} 새 보기 {} 로 이동 ({:.1} ms, 교체 보기 {}개, 개인 작업 집합 {})",
        pane.0,
        serial.0,
        started.elapsed().as_secs_f64() * 1000.0,
        retired_count(inner, pane),
        private_ws_text()
    );
    post_retire(inner, pane);
}

/// 이동을 마친 (또는 실패한) 폴더의 표시 이름. 셸이 이미 해석한 PIDL 이라 경로 해석이 아니다 (BR-F-82).
fn display_name(id: &winder_core::task::ItemId) -> String {
    winder_shell::pidl::Pidl::from_item_id(id)
        .and_then(|p| p.name(windows::Win32::UI::Shell::SIGDN_NORMALDISPLAY))
        .unwrap_or_default()
}

/// 트리 선택 → 보기 이동 (BR-F-80): 사용자 선택만, 같은 폴더면 `reduce` 가 생략.
fn on_tree_selection(inner: &Inner, user: bool) {
    if !user {
        log_debug!("사용자 입력 없는 트리 선택 무시 (시작 직후 자동 선택 등, BR-F-80)");
        return;
    }
    let Some(tree) = inner.tree() else {
        return;
    };
    tree.cancel_follow();
    let Some(location) = tree.selected_location() else {
        return;
    };
    let pane = inner.active();
    dispatch(inner, Command::NavigateRequested(pane, location));
}

// ---------- 명령 처리 · 효과 ----------

/// 명령 처리: `reduce` → 효과 실행 → 화면 반영. 효과 실행 중 들어온 명령은 대기열로 이어서 처리한다.
pub(crate) fn dispatch(inner: &Inner, command: Command) {
    // FR-62: 사용자 새로 고침 (F5 · Ctrl+R · 단추) 은 바뀐 것이 없어도 상태 표시줄로 알린다.
    let refreshed = matches!(command, Command::Refresh(_));
    if matches!(command, Command::PasteRequested(..)) {
        // 변경 알림을 아직 처리하지 않았어도 누른 순간의 클립보드를 요청에 담는다.
        let clipboard = winder_shell::clipboard::clipboard_state();
        inner
            .queue
            .borrow_mut()
            .push_back(Command::ClipboardChanged(clipboard));
    }
    inner.queue.borrow_mut().push_back(command);
    if refreshed {
        REFRESHED_AT.with(|r| r.set(Some(Instant::now())));
    }
    if inner.reducing.replace(true) {
        return;
    }
    loop {
        let next = inner.queue.borrow_mut().pop_front();
        let Some(command) = next else {
            break;
        };
        // U3 (O12): 조작 결과 로그 (C1) · 측정 지점 (D). 보기만 한다.
        ops::observe_command(inner, &command);
        ops_measure::command(inner, &command);
        // U4 (C12 → D): 칼럼뷰 측정 지점. 보기만 한다.
        column_measure::command(inner, &command);
        let resizing = matches!(command, Command::DragSplitter(_) | Command::SetLayout(_));
        let effects = reduce(&mut inner.state.borrow_mut(), command);
        for effect in effects {
            execute(inner, effect, resizing);
        }
    }
    inner.reducing.set(false);
    if !inner.defer_render.get() {
        render(inner);
        finish_exit(inner);
    }
    // U6: 세션 내용 변경 감지 (지연 저장, BR-G-31).
    session_ui::after_dispatch(inner);
    if refreshed {
        refresh_status(inner);
    }
}

fn execute(inner: &Inner, effect: Effect, resizing: bool) {
    // U3 (O12): 조작 요청 기억 (C1) · 측정 지점 (D). 보기만 한다.
    ops::observe_effect(inner, &effect);
    ops_measure::effect(inner, &effect);
    // U4 (C12 → D): 칼럼뷰 측정 지점. 보기만 한다.
    column_measure::effect(inner, &effect);
    match effect {
        Effect::SubmitTask(spec) => {
            if let Some(runner) = inner.runner.borrow().as_ref() {
                runner.submit(spec);
            }
        }
        Effect::CancelTask(key) => {
            if let Some(runner) = inner.runner.borrow().as_ref() {
                runner.cancel(&key);
            }
        }
        Effect::Navigate(pane, location) => {
            folder_measure::point(FolderPoint::NavCall);
            let Some(browser) = inner.browser(pane) else {
                return;
            };
            match guard("기본 보기 이동", || browser.navigate(&location)) {
                Ok(()) => {}
                Err(error) if needs_new_browser(&error) => {
                    replace_browser(inner, pane, &location);
                }
                Err(error) => inner
                    .queue
                    .borrow_mut()
                    .push_back(Command::NavigationFailed(pane, error)),
            }
        }
        Effect::ApplyTheme(info) => apply_theme(inner, info),
        Effect::ApplyHotkey(combo) => {
            let Some(hotkey) = inner.hotkey.clone() else {
                log_warn!("실행 단축키 구성이 없어 켜기 · 끄기를 건너뜁니다");
                return;
            };
            // 상주 프로세스 시작 · 종료를 기다릴 수 있어 (최대 5초) UI 스레드 밖에서 (NFR-03).
            let sender = inner.sender.clone();
            spawn_helper("winder-hotkey-apply", move || {
                let result = hotkey
                    .lock()
                    .map_err(|_| AppError::io("실행 단축키 잠금 실패"))
                    .and_then(|mut h| h.apply(combo));
                sender.send(UiEvent::Command(Command::HotkeyToggled(result)));
            });
        }
        Effect::ApplyWinE(on) => {
            let sender = inner.sender.clone();
            spawn_helper("winder-win-e", move || {
                let win_e = winder_shell::win_e::WinE::new();
                let result = system::exe_path().and_then(|exe| {
                    let exe = exe.display().to_string();
                    if on {
                        win_e.enable(&exe)
                    } else {
                        win_e.disable(&exe).map(|_| ())
                    }
                });
                let message = match result {
                    Ok(()) if on => text(StrKey::WinEOn).to_owned(),
                    Ok(()) => text(StrKey::WinEOff).to_owned(),
                    Err(error) => {
                        log_warn!("Win+E 설정 실패: {error}");
                        text_with(StrKey::WinEFailed, &[error.summary().as_str()])
                    }
                };
                sender.send(UiEvent::Command(Command::Notify(message)));
            });
        }
        Effect::SaveNoticeDismissal(dismissal) => {
            let Some(hotkey) = inner.hotkey.clone() else {
                return;
            };
            spawn_helper("winder-notice-save", move || {
                let saved = hotkey
                    .lock()
                    .map_err(|_| AppError::io("실행 단축키 잠금 실패"))
                    .and_then(|mut h| h.save_dismissal(&dismissal));
                if let Err(error) = saved {
                    log_debug!("닫은 안내 저장 실패: {error}");
                }
            });
        }
        Effect::WriteVerificationReport(results) => {
            spawn_helper("winder-verify-report", move || write_report(&results));
        }
        Effect::Exit(code) => inner.exit.set(Some(code)),
        // U2 기본 보기 · 트리 효과 (N17 · N18, 아래 "기본 보기 · 트리 효과" 절).
        Effect::ApplyView(pane, view) => apply_view(inner, pane, &view),
        Effect::JumpFailed(path) => jump_ui::failed(inner, path),
        Effect::ApplyFilter(pane, text) => apply_filter(inner, pane, &text),
        Effect::SelectItem(pane, id) => select_item(inner, pane, &id),
        Effect::RefreshView(pane) => refresh_view(inner, pane),
        Effect::Results(pane, change) => {
            if let Some(browser) = inner.browser(pane) {
                browser.change_results(inner.hwnd.get(), &change);
                check_results(inner, &browser);
            }
            if matches!(change, ResultsChange::Done { .. }) {
                arm_results_sort(inner);
            }
            refresh_status(inner);
        }
        Effect::SyncTree(target) => sync_tree(inner, target.as_ref()),
        // U2 입력 · 창 효과 (N19 · N20).
        // U2 입력 (N20): 표시 옵션 쓰기 (사용자 조작만, LC-23) · 새 창 (BR-N-54).
        Effect::WriteDisplayOption(option, value) => write_display_option(inner, option, value),
        Effect::LaunchNewWindow(location, layout) => launch_new_window(location.as_ref(), layout),
        Effect::RestartForUpdate(location, layout) => {
            // 새 프로세스가 시작하면서 받아 둔 새 버전으로 바꾼 뒤 다시 실행된다 (main 3-1).
            launch_new_window(location.as_ref(), layout);
            // SAFETY: 우리 주 창에 닫기 요청.
            let _ = unsafe { PostMessageW(Some(inner.hwnd.get()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        // U3 파일 조작 효과 (계획 Step O12, 아래 "U3" 절): C1 = `ops`, C2 = `shell_ui`, 타이머 · 종료 = 이 파일.
        Effect::SetClipboard(intent, items) => {
            let started = Instant::now();
            ops::set_clipboard(inner, intent, items);
            ops_measure::span(OpsSpan::ClipSet, started);
        }
        Effect::BeginRename(pane, Surface::DefaultView, item) => {
            ops::begin_rename(inner, pane, item)
        }
        Effect::BeginRename(pane, surface, item) => {
            shell_ui::begin_rename(inner, pane, surface, item);
        }
        Effect::SelectItems(pane, items) => match pane_surface(inner, pane) {
            Surface::DefaultView => ops::select_items(inner, pane, items),
            surface => shell_ui::select_items(inner, pane, surface, items),
        },
        Effect::ShowProperties(target) => ops::show_properties(inner, target),
        Effect::ForwardUndo(pane, action) => shell_ui::forward_undo(inner, pane, action),
        Effect::UndoNonView(pane, action) => shell_ui::undo_non_view(inner, pane, action),
        Effect::HideWindow => ops::hide_window(inner),
        // 클립보드 확정은 앞 효과 (`FlushClipboard`) 로 따로 온다 (BR-O-37, 종료 코드 0).
        Effect::ExitWhenIdle => inner.exit.set(Some(ExitCode::Normal)),
        Effect::ScheduleCloseCheck(check, delay) => schedule_close_check(inner, check, delay),
        Effect::FlushClipboard => ops::flush_clipboard(inner),
        // U4 칼럼뷰 · 미리보기 · 장치 효과 (계획 Step C12, 아래 "U4" 절): UC = `column_ui`, UP = `preview_ui`,
        // 미리보기 타이머 · 기본 보기 숨김 = 이 파일.
        Effect::WatchFolders(folders) => column_ui::watch_folders(inner, folders),
        Effect::PrepareGraphics => column_ui::prepare_graphics(inner),
        Effect::ShowDefaultView(pane, show) => show_default_view(inner, pane, show),
        Effect::SchedulePreview(slot, item) => schedule_preview(inner, slot, item),
        Effect::LoadPreview(slot, item) => load_preview(inner, slot, item),
        Effect::UnloadPreview(slot) => unload_preview(inner, slot),
        Effect::CancelPreviewCall => preview_ui::cancel_call(inner),
        Effect::AbandonPreviewThread => preview_ui::abandon_thread(inner),
        // U5 분할 (계획 Step S8 · S9): pane 대기열 · 배치 = `split_ui`.
        Effect::ShowPane(pane) => split_ui::show_pane(inner, pane),
        Effect::ParkPane(pane) => split_ui::park_pane(inner, pane),
        Effect::LeaveTab { tab, drop } => tab_cache::leave(inner, tab, &drop),
        Effect::EnterTab(tab) => tab_cache::enter(inner, tab),
        Effect::DropTab(tab) => tab_cache::drop_tab(inner, tab),
        Effect::FocusPane(pane) => split_ui::focus_pane(inner, pane),
        Effect::Relayout => split_ui::relayout(inner, resizing),
        // U6 설정 · 세션 (LC-59 ~ 61).
        Effect::ShowSettings
        | Effect::WriteSettings(_)
        | Effect::BroadcastSettingsChanged
        | Effect::UseKeymap
        | Effect::RestoreSessions(_)
        | Effect::DiscardSessions(_) => session_ui::run(inner, effect),
    }
}

/// 검증 보고서에 절 덧붙이기 (보조 스레드, `%LOCALAPPDATA%\Winder\verify\verification-log.md`).
fn write_report(results: &[VerificationResult]) {
    use std::io::Write as _;
    let written = (|| -> std::io::Result<()> {
        let path =
            system::verification_log_path().map_err(|e| std::io::Error::other(e.to_string()))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        for result in results {
            file.write_all(render_section(result, system::now_ms()).as_bytes())?;
        }
        Ok(())
    })();
    if let Err(error) = written {
        log_warn!("검증 보고서를 쓰지 못했습니다: {error}");
    }
}

/// `Effect::Exit` 를 받았으면 (명령 처리 밖에서) 창을 닫는다 → WM_DESTROY → 메시지 루프 끝.
fn finish_exit(inner: &Inner) {
    if inner.reducing.get() {
        return;
    }
    if let Some(code) = inner.exit.take() {
        inner.exit_code.set(code);
        destroy_main(inner);
    }
}

// ---------- 화면 반영 ----------

/// 상태 → 화면 (바뀐 부분만). 다시 들어오면 한 번 더 돌게 표시만 한다.
fn render(inner: &Inner) {
    if inner.destroyed.get() {
        return;
    }
    if inner.rendering.replace(true) {
        inner.render_again.set(true);
        return;
    }
    loop {
        inner.render_again.set(false);
        render_once(inner);
        render_input(inner);
        ops::render(inner);
        // U4 (C12 → UC · UP): 칼럼뷰 · 오른쪽 패널 화면 반영.
        column_ui::render(inner);
        preview_ui::render(inner);
        if !inner.render_again.get() || inner.destroyed.get() {
            break;
        }
    }
    inner.rendering.set(false);
    publish_snapshot(inner);
}

/// 검증 · 측정용 상태 요약 갱신 ([`UiHandle::snapshot`], 화면 반영 뒤).
fn publish_snapshot(inner: &Inner) {
    let (palette_override, retired_browsers, wait_strip) = {
        let active = inner.active();
        let panes = inner.panes.borrow();
        let pane = panes.iter().find(|p| p.id == active);
        (
            inner.look.borrow().palette_override.is_some(),
            pane.map_or(0, |p| p.browsers.retired_len()),
            pane.is_some_and(|p| p.strip_visible),
        )
    };
    let state = inner.state.borrow();
    let pane = state.active_pane();
    let mut snapshot = UiSnapshot {
        hwnd: inner.hwnd.get().0 as isize,
        pane: pane.map(|p| p.id),
        location: pane.map(|p| p.location.clone()),
        navigating: pane.is_some_and(|p| p.nav.navigating),
        resolving: pane.and_then(|p| p.nav.resolving.as_ref().map(|r| (r.text.clone(), r.slow))),
        recycle_last: state.recycle.last.clone(),
        recycle_busy: !state.recycle.deleting.is_empty() || state.recycle.restoring.is_some(),
        notices: state.notices.iter().map(|(_, kind)| kind.text()).collect(),
        test_palette: palette_override,
        retired_browsers,
        wait_strip,
        ..UiSnapshot::default()
    };
    drop(state);
    fill_view_snapshot(inner, &mut snapshot);
    ops_measure::fill_snapshot(inner, &mut snapshot);
    column_measure::fill_snapshot(inner, &mut snapshot);
    split_measure::fill_snapshot(inner, &mut snapshot);
    if let Ok(mut shared) = inner.probe.lock() {
        snapshot.updates = shared.updates + 1;
        snapshot.watchdog = shared.watchdog;
        *shared = snapshot;
    }
}

/// 메시지 처리 시간 감시 누적 값 갱신 (메시지 1건마다, LC-06).
fn publish_watchdog(inner: &Inner) {
    let stats = inner.watchdog.borrow().stats();
    if let Ok(mut shared) = inner.probe.lock() {
        shared.watchdog = stats;
    }
}

fn render_once(inner: &Inner) {
    let snapshot = Snapshot::of(&inner.state.borrow());
    let previous = inner.rendered.borrow().clone();
    if previous.as_ref() == Some(&snapshot) {
        return;
    }
    let first = previous.is_none();
    // U4 (C12): 오른쪽 패널 켜기 · 끄기 · 폭 = pane 영역이 바뀜.
    let mut relayout = first || previous.as_ref().is_some_and(|p| p.side != snapshot.side);
    // 배너 줄 수가 바뀌면 그 아래 자식 창 (셸 보기 · 칼럼뷰 · 트리) 이 위아래로 옮겨진다.
    let mut banner_resized = false;

    if first || previous.as_ref().is_some_and(|p| p.title != snapshot.title) {
        set_text(inner.hwnd.get(), &format!("Winder - {}", snapshot.title));
    }

    if first
        || previous
            .as_ref()
            .is_some_and(|p| p.notices != snapshot.notices)
    {
        let rows: Vec<(NoticeId, String)> = snapshot
            .notices
            .iter()
            .take(MAX_BANNER_ROWS)
            .cloned()
            .collect();
        let labels: Vec<(Option<&'static str>, &'static str)> = {
            let state = inner.state.borrow();
            rows.iter()
                .map(|(id, _)| {
                    state.notices.iter().find(|(n, _)| n == id).map_or(
                        (None, winder_core::strings::text(StrKey::BannerClose)),
                        |(_, kind)| (kind.action_label(), kind.close_label()),
                    )
                })
                .collect()
        };
        let actions: Vec<bool> = labels.iter().map(|(a, _)| a.is_some()).collect();
        relayout |= *inner.banner_actions.borrow() != actions;
        inner.banner_actions.replace(actions);
        let old = inner.banner_rows.replace(rows.clone());
        banner_resized = old.len() != rows.len();
        relayout |= banner_resized;
        if let Some(banner) = inner.banner.borrow().clone() {
            banner.set_labels(&labels);
            // SAFETY: 우리 배너 창 전체를 다시 그리게 한다.
            let _ = unsafe { InvalidateRect(Some(banner.host), None, true) };
        }
    }

    for pane in &snapshot.panes {
        let old = previous
            .as_ref()
            .and_then(|p| p.panes.iter().find(|q| q.id == pane.id));
        if old.is_none_or(|o| o.navigating != pane.navigating) {
            navigation_timer(inner, pane.id, pane.navigating);
        }
    }

    *inner.rendered.borrow_mut() = Some(snapshot);
    relayout |= update_strip_texts(inner);
    if relayout {
        layout(inner);
    }
    if banner_resized && !first {
        // 옮겨진 자식 창이 이전 위치의 그림을 남기므로 (배너를 닫은 뒤 화면 깨짐) 자식까지 다시 그린다.
        redraw_all(inner);
    }
    refresh_status(inner);
}

/// 이동 대기 구간 시작 · 끝 (BR-F-83): 300ms 넘게 이어지면 대기 표시 띠.
fn navigation_timer(inner: &Inner, pane: PaneId, navigating: bool) {
    let hwnd = inner.hwnd.get();
    let timer = TIMER_NAV_SLOW_FIRST + usize::from(pane.0);
    let changed = {
        let mut panes = inner.panes.borrow_mut();
        let Some(p) = panes.iter_mut().find(|p| p.id == pane) else {
            return;
        };
        if navigating {
            if p.nav_since.is_none() {
                p.nav_since = Some(Instant::now());
            }
            false
        } else {
            let was_slow = p.nav_slow;
            p.nav_since = None;
            p.nav_slow = false;
            was_slow
        }
    };
    let threshold = winder_core::task::SLOW_THRESHOLD.as_millis() as u32;
    // SAFETY: 우리 주 창의 1회용 기한 타이머를 켜거나 끈다.
    unsafe {
        if navigating {
            SetTimer(Some(hwnd), timer, threshold, None);
        } else {
            let _ = KillTimer(Some(hwnd), timer);
        }
    }
    if changed {
        refresh_strips(inner);
    }
}

/// 대기 표시 띠 글자 · 보임 갱신. 반환 = 보임이 바뀌어 배치를 다시 해야 하는지.
fn update_strip_texts(inner: &Inner) -> bool {
    let resolving: Vec<(PaneId, Option<(String, bool)>)> = inner
        .state
        .borrow()
        .panes
        .iter()
        .map(|p| {
            let resolving = p.nav.resolving.as_ref().map(|r| (r.text.clone(), r.slow));
            (p.id, resolving)
        })
        .collect();
    let mut relayout = false;
    let mut repaint = Vec::new();
    {
        let mut panes = inner.panes.borrow_mut();
        for p in panes.iter_mut() {
            let resolve = resolving
                .iter()
                .find(|(id, _)| *id == p.id)
                .and_then(|(_, r)| r.clone());
            let text = match (&resolve, p.nav_slow) {
                (Some((value, true)), _) => text_with(StrKey::StripResolving, &[value]),
                (_, true) => text(StrKey::StripNavigating).to_owned(),
                _ => String::new(),
            };
            let visible = !text.is_empty();
            if visible != p.strip_visible {
                p.strip_visible = visible;
                relayout = true;
            }
            if text != p.strip_text {
                p.strip_text = text;
                repaint.push(p.strip);
            }
        }
    }
    for strip in repaint {
        // SAFETY: 우리 대기 표시 띠 창을 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(strip), None, true) };
    }
    relayout
}

fn refresh_strips(inner: &Inner) {
    if update_strip_texts(inner) {
        layout(inner);
        // 띠 보임은 상태 반영 (render) 밖의 기한 타이머에서도 바뀐다: 검증 · 측정용 상태 요약도 갱신.
        publish_snapshot(inner);
    }
}

/// 상태 표시줄 3칸 갱신 (BR-N-61): 항목 수 (검색 결과 수 · 필터 표시 수) | 선택 수 | debug = 시작 · 준비 · UI
/// 최대 처리 시간 (U1).
fn refresh_status(inner: &Inner) {
    let pane = inner.active();
    let (searching, filtering, location, scan) = {
        let state = inner.state.borrow();
        match state.pane(pane) {
            Some(p) => (
                p.search.is_showing(),
                !p.filter.text.is_empty(),
                Some(p.location.clone()),
                p.scan,
            ),
            None => (false, false, None, None),
        }
    };
    let (items, selected) = {
        let browser = inner.browser(pane);
        let count = browser.as_ref().and_then(|b| b.item_count());
        let items = count
            .map(|count| {
                if let Some(text) = scan.and_then(|scan| scan_text(scan, count)) {
                    return text;
                }
                explorer_items_text(inner, pane, location.as_ref(), count, searching, filtering)
            })
            .unwrap_or_default();
        let selected = browser
            .and_then(|b| b.selected_count())
            .filter(|n| *n > 0)
            .map(|n| text_with(StrKey::StatusSelected, &[&n.to_string()]))
            .unwrap_or_default();
        (items, selected)
    };
    let timing = if cfg!(debug_assertions) {
        debug_status_text(inner)
    } else {
        String::new()
    };
    let timing = if refreshed_recently() {
        text(StrKey::StatusRefreshed).to_string()
    } else {
        timing
    };
    let mut parts = [items, selected, timing];
    // U4 (C12 → UC): 칼럼뷰 = 활성 열 항목 · 선택 수.
    column_ui::status_parts(inner, pane, &mut parts);
    // U3 (O12 → C1): 진행 중 파일 작업 수 (BR-O-34).
    ops::status_parts(inner, &mut parts);
    let changed = *inner.status_parts.borrow() != parts;
    if changed {
        *inner.status_parts.borrow_mut() = parts;
        let status = inner.status.get();
        // SAFETY: 우리 상태 표시줄 창을 다시 그리게 한다.
        let _ = unsafe { InvalidateRect(Some(status), None, false) };
    }
}

thread_local! {
    /// 마지막 새로 고침 명령 시각 (FR-62, 상태 표시줄 셋째 칸에 잠깐 표시).
    static REFRESHED_AT: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

fn refreshed_recently() -> bool {
    REFRESHED_AT.with(|r| {
        r.get()
            .is_some_and(|at| at.elapsed() < Duration::from_millis(1500))
    })
}

/// debug 상태 표시줄 셋째 칸: 시작 · 준비 시간 (BR-F-02) · UI 최대 처리 시간 (LC-06).
fn debug_status_text(inner: &Inner) -> String {
    let report = inner.startup.borrow().report.clone();
    let ms = |d: Duration| format!("{:.0}", d.as_secs_f64() * 1000.0);
    let mut parts = Vec::new();
    if let Some(first) = report
        .timing
        .as_ref()
        .map(|t| t.since_process_create.unwrap_or(t.total))
    {
        parts.push(text_with(StrKey::StatusStartup, &[&ms(first)]));
    }
    if let Some(ready) = report.ready {
        parts.push(text_with(StrKey::StatusReady, &[&ms(ready)]));
    }
    let stats = inner.watchdog.borrow().stats();
    parts.push(text_with(StrKey::StatusUiMax, &[&ms(stats.max_busy)]));
    parts.join(" · ")
}

// ---------- 배치 ----------

fn layout_input(inner: &Inner) -> LayoutInput {
    let mut client = client_rect(inner.hwnd.get());
    // U15: 맨 위 탭 줄 아래부터 배치.
    client.top = (client.top + tabs_ui::height(inner.dpi())).min(client.bottom);
    let split = inner.state.borrow().layout;
    let panes = inner.panes.borrow();
    LayoutInput {
        client,
        dpi: inner.dpi(),
        banner_rows: inner.banner_rows.borrow().len(),
        // U5: 보이는 pane 번호 순서 (`PaneId(i)` = i 번째).
        pane_strips: (0..split.kind.visible_count())
            .map(|i| {
                panes
                    .iter()
                    .find(|p| usize::from(p.id.0) == i)
                    .is_some_and(|p| p.strip_visible)
            })
            .collect(),
        split,
        tree_width_dip: sidebar_ui::width_dip(inner),
    }
}

/// 배치 계산 (U4: 오른쪽 패널 폭을 pane 영역에서 뗀 결과, `preview_ui::reserve_side`). 창은 옮기지 않는다.
fn computed_layout(inner: &Inner) -> MainLayout {
    let mut computed = main_layout(&layout_input(inner));
    preview_ui::reserve_side(inner, &mut computed);
    computed
}

fn pane_content_rect(inner: &Inner, pane: PaneId) -> Rect {
    let computed = computed_layout(inner);
    computed
        .panes
        .get(usize::from(pane.0))
        .map(|r| r.content)
        .unwrap_or_default()
}

fn tree_rect(inner: &Inner) -> Rect {
    computed_layout(inner).tree
}

/// 배치 계산 ([`crate::layout`]) → 창 이동. 빌림 없이 창을 옮긴다 (WM_SIZE 가 동기로 온다).
fn layout(inner: &Inner) {
    layout_panes(inner, false);
}

fn layout_panes(inner: &Inner, resizing: bool) {
    if inner.destroyed.get() {
        return;
    }
    let computed = computed_layout(inner);
    let dpi = inner.dpi();
    {
        let client = client_rect(inner.hwnd.get());
        tabs_ui::place(Rect::new(
            client.left,
            client.top,
            client.right,
            client.top + tabs_ui::height(dpi),
        ));
    }
    if let Some(toolbar) = inner.toolbar.get() {
        toolbar.layout(computed.toolbar, dpi);
    }
    let banner = inner.banner.borrow().clone();
    if let Some(banner) = banner {
        let actions = inner.banner_actions.borrow().clone();
        banner.layout(computed.banner, &computed.banner_rows, &actions, dpi);
    }
    place(inner.status.get(), computed.status);
    set_visible(inner.status.get(), true);
    let tree_area = sidebar_ui::place_top(inner, computed.tree, dpi);
    if let Some(tree) = inner.tree() {
        tree.set_rect(tree_area);
    }
    if !resizing {
        split_ui::cancel_resizes(inner);
    }
    // 연속 배치 (경계 끌기 · 레이아웃 바꾸기) 중에는 활성 pane 만 바로 옮기고, 보이는 다른 pane 의 머리 줄 ·
    // 기본 보기는 pane 대기열로 미룬다 (앱 메시지 1개에 pane 1개, 실행 때 최신 배치를 읽음).
    let active = inner.active();
    let deferred: Vec<PaneId> = if resizing {
        computed
            .panes
            .iter()
            .enumerate()
            .filter(|(_, rects)| !rects.area.is_empty())
            .filter_map(|(i, _)| u8::try_from(i).ok().map(PaneId))
            .filter(|&pane| pane != active)
            .collect()
    } else {
        Vec::new()
    };
    let placements: Vec<PanePlacement> = {
        let mut panes = inner.panes.borrow_mut();
        // U5: 보이지 않는 (숨긴) pane = 빈 사각형 (머리 줄 · 띠 숨김, 셸 보기는 해제돼 없음).
        panes
            .iter_mut()
            .map(|p| {
                let rects = computed
                    .panes
                    .get(usize::from(p.id.0))
                    .copied()
                    .unwrap_or(PaneRects {
                        area: Rect::default(),
                        header: Rect::default(),
                        strip: None,
                        content: Rect::default(),
                    });
                p.rects = Some(rects);
                PanePlacement {
                    pane: p.id,
                    strip: p.strip,
                    strip_visible: p.strip_visible,
                    default_hidden: p.default_hidden,
                    browser: p.browsers.current().cloned(),
                    rects,
                }
            })
            .collect()
    };
    layout_input_widgets(inner, &computed.panes, dpi, &deferred);
    for pane in placements {
        match pane.rects.strip {
            Some(area) if pane.strip_visible => {
                place(pane.strip, area);
                set_visible(pane.strip, true);
            }
            _ => set_visible(pane.strip, false),
        }
        if let Some(browser) = &pane.browser {
            // U4: 칼럼뷰 동안 기본 보기는 숨김 (빈 사각형).
            let rect = if pane.default_hidden {
                Rect::default()
            } else {
                pane.rects.content
            };
            if pane.default_hidden || rect.is_empty() || !deferred.contains(&pane.pane) {
                browser.set_rect(rect);
            }
        }
        // U4 (C12 → UC): 칼럼뷰 창 배치.
        column_ui::layout(inner, pane.pane, pane.rects.content);
    }
    for pane in deferred {
        split_ui::schedule_resize(inner, pane);
    }
    // U4 (C12 → UP): 오른쪽 패널 · 경계 배치.
    preview_ui::layout(inner, &computed);
    // 주 창이 직접 그리는 부분 (머리 줄 바탕 · 활성 pane 테두리 · 칸 사이) 은 배치가 바뀌면 이전 그림이 남으므로
    // 다시 그린다 (FR-31, 이슈 #5). 자식 창은 `WS_CLIPCHILDREN` 으로 빠진다.
    // SAFETY: 우리 주 창.
    let _ = unsafe { InvalidateRect(Some(inner.hwnd.get()), None, true) };
}

/// 배치할 pane 부품 (빌림 없이 창을 옮기려고 복제해 둔 것).
struct PanePlacement {
    pane: PaneId,
    strip: HWND,
    strip_visible: bool,
    default_hidden: bool,
    browser: Option<Rc<ExplorerHost>>,
    rects: PaneRects,
}

// ---------- 정리 ----------

/// 창이 없어질 때 (WM_DESTROY) 셸 컨트롤 · 렌더링 자원을 COM 해제 전에 정리한다.
fn teardown(inner: &Inner) {
    if inner.destroyed.replace(true) {
        return;
    }
    // 창을 닫는 정리 (셸 컨트롤 해제) 는 화면 응답 판정 대상이 아니다 (LC-06).
    if let Ok(mut watchdog) = inner.watchdog.try_borrow_mut() {
        watchdog.discard();
    }
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_HEARTBEAT);
        let _ = KillTimer(Some(hwnd), TIMER_STATUS);
        let _ = KillTimer(Some(hwnd), TIMER_UPDATE_CHECK);
        let _ = KillTimer(Some(hwnd), TIMER_TREE_FOLLOW);
        for pane in 0..4usize {
            let _ = KillTimer(Some(hwnd), TIMER_NAV_SLOW_FIRST + pane);
        }
    }
    // U6: 마지막 레이아웃 저장 · 세션 파일 정리 (정상 종료, BR-G-15 · 32).
    // 방문 기록은 세션이 가진 설정 경로로 저장하므로 먼저 한다.
    jump_ui::shutdown();
    session_ui::shutdown(inner);
    super::quick_jump::close();
    split_ui::teardown(inner);
    u4_teardown(inner);
    u3_teardown(inner);
    inner.sender.detach();
    input_teardown(inner);
    let panes = std::mem::take(&mut *inner.panes.borrow_mut());
    for mut pane in panes {
        for browser in pane.browsers.take_all() {
            browser.destroy();
        }
    }
    for browser in tab_cache::teardown(inner) {
        browser.destroy();
    }
    let tree = inner.tree.borrow_mut().take();
    if let Some(tree) = tree {
        tree.destroy();
    }
}

// ---------- 기본 보기 · 트리 효과 (U2 N17 · N18) ----------

/// U2 기본 보기 · 트리 효과 상태 (UI 스레드 전용).
#[derive(Debug, Default)]
struct ViewWiring {
    /// 트리가 마지막으로 본 상태의 표시 옵션 (`WindowState.display` 가 바뀔 때만 루트 다시 구성, BR-N-41).
    display_seen: Option<DisplayOptions>,
    /// pane 별 폴더 보기 열거 끝 (`EnumDone`) 수 · 마지막 시각 (LC-20 측정 지점, 상태 요약).
    enum_done: Vec<(PaneId, u64, Instant)>,
    /// 비운 뒤 새 필터로 채울 차례를 기다리는 보기 (필터 문자열).
    refills: Vec<(std::rc::Weak<ExplorerHost>, String)>,
}

/// pane 보기 상태 (새 기본 보기에 처음부터 적용, BR-N-19).
fn pane_view(inner: &Inner, pane: PaneId) -> ViewState {
    inner
        .state
        .borrow()
        .pane(pane)
        .map(|p| p.view.clone())
        .unwrap_or_default()
}

/// 트리를 처음 만들 때의 표시 옵션: Windows 표시 옵션을 바로 읽는다 (짧은 셸 호출, 첫 프레임 뒤 읽기 (N20)
/// 를 기다리지 않고 숨김 항목 설정대로 처음부터 구성).
fn tree_display(inner: &Inner) -> DisplayOptions {
    inner.wiring.borrow_mut().display_seen = Some(inner.state.borrow().display);
    let read = winder_shell::display::read_display_options();
    DisplayOptions {
        show_hidden: read.show_hidden,
        show_extensions: read.show_extensions,
        show_protected_os: read.show_protected_os,
    }
}

/// `Effect::ApplyView` (BR-N-19 ~ 22): 지금 보기에 즉시 적용 + 다음 폴더 보기부터 쓸 값.
fn apply_view(inner: &Inner, pane: PaneId, view: &ViewState) {
    if let Some(browser) = inner.browser(pane) {
        browser.apply_view(view);
    }
}

/// 기본 보기 자체 조작 뒤 되읽기 (BR-N-21): 사용자가 바꾼 항목이 있으면 `ViewReadBack`.
fn on_view_changed(inner: &Inner, pane: PaneId) {
    let read = inner.browser(pane).and_then(|b| b.read_back());
    if let Some(view) = read {
        dispatch(inner, Command::ViewReadBack(pane, view));
    }
}

/// 보기를 비운 뒤 다시 채우기까지. 셸이 이전 항목 화면을 걷는 메시지가 먼저 끝나야 새로 고침이 짧아진다 (바로 다음
/// 메시지로는 효과 없음, 실측 measure-notes 3.4절).
const FILTER_REFILL_MS: u32 = 30;

/// `Effect::ApplyFilter` (BR-N-28 · 29): 지금 위치에만 필터를 걸고, 보이는 항목이 바뀔 수 있으면 다시 채운다. 셸
/// 새로 고침 1번이 50 ms (NFR-03) 를 넘어 비우기와 채우기를 두 메시지로 나눈다.
fn apply_filter(inner: &Inner, pane: PaneId, text: &str) {
    let Some(browser) = inner.browser(pane) else {
        return;
    };
    let (location, set) = inner
        .state
        .borrow()
        .pane(pane)
        .map(|p| (Some(p.location.clone()), p.filter.set.clone()))
        .unwrap_or_default();
    let folder = location.and_then(|l| location_pidl(&l).ok().map(|p| p.to_item_id()));
    let set = set.filter(|s| s.text == text.trim());
    if !browser.set_filter(folder, text, set) {
        folder_measure::point(FolderPoint::FilterApplied(text.into()));
        return;
    }
    if !browser.is_emptied() && !browser.empty_for_refill() {
        refill(&browser, text);
        return;
    }
    let host = Rc::downgrade(&browser);
    {
        let refills = &mut inner.wiring.borrow_mut().refills;
        refills.retain(|(waiting, _)| !waiting.ptr_eq(&host));
        refills.push((host, text.to_owned()));
    }
    arm_refill(inner);
}

fn arm_refill(inner: &Inner) {
    // SAFETY: 우리 주 창의 1회용 타이머 (같은 번호 = 다시 시작).
    unsafe {
        SetTimer(
            Some(inner.hwnd.get()),
            crate::ids::TIMER_FILTER_REFILL,
            FILTER_REFILL_MS,
            None,
        )
    };
}

/// 이름 검색을 마친 뒤 정렬까지. 새 화면에 항목을 더하고 바로 정렬하면 셸이 항목을 모두 잃는다 (실측 20번 중 20번,
/// 100 ms 뒤 정렬 = 0번).
const RESULTS_SORT_MS: u32 = 100;

fn arm_results_sort(inner: &Inner) {
    // SAFETY: 우리 주 창의 1회용 타이머 (같은 번호 = 다시 시작).
    unsafe {
        SetTimer(
            Some(inner.hwnd.get()),
            crate::ids::TIMER_RESULTS_SORT,
            RESULTS_SORT_MS,
            None,
        )
    };
}

fn sort_results(inner: &Inner) {
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    let _ = unsafe { KillTimer(Some(inner.hwnd.get()), crate::ids::TIMER_RESULTS_SORT) };
    let mut again = false;
    for browser in inner.browsers() {
        again |= browser.sort_results();
    }
    if again {
        arm_results_sort(inner);
    }
}

/// 비운 보기 1개를 채운다 (남았으면 다음 메시지에). 그사이 탭을 떠나 숨은 보기도 빈 채로 두지 않는다.
fn refill_filtered(inner: &Inner) {
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    let _ = unsafe { KillTimer(Some(inner.hwnd.get()), crate::ids::TIMER_FILTER_REFILL) };
    let (next, more) = {
        let refills = &mut inner.wiring.borrow_mut().refills;
        let next = (!refills.is_empty()).then(|| refills.remove(0));
        (next, !refills.is_empty())
    };
    if more {
        arm_refill(inner);
    }
    if let Some((host, text)) = next
        && let Some(browser) = host.upgrade()
        && browser.is_emptied()
    {
        refill(&browser, &text);
    }
}

fn refill(browser: &ExplorerHost, text: &str) {
    folder_measure::point(FolderPoint::FilterApplied(text.into()));
    if let Err(error) = browser.refresh() {
        log_debug!("필터 적용 뒤 새로 고침 실패: {error}");
    }
}

/// `Effect::SelectItem` (BR-N-04): 주소창 파일 경로의 항목 선택 (열거가 아직이면 끝날 때).
fn select_item(inner: &Inner, pane: PaneId, id: &ItemId) {
    if let Some(browser) = inner.browser(pane) {
        browser.select_item(id);
    }
}

/// `Effect::RefreshView` (BR-N-50, 표시 옵션 변경): 같은 위치 다시 열거 (필터 · 보기 상태 유지).
fn refresh_view(inner: &Inner, pane: PaneId) {
    if let Some(browser) = inner.browser(pane)
        && let Err(error) = guard("기본 보기 새로 고침", || browser.refresh())
    {
        log_debug!("새로 고침 실패: {error}");
    }
}

/// `Effect::SyncTree` (BR-N-41 · 42): 표시 옵션이 바뀌었으면 트리 루트를 다시 구성하고 위치를 따라간다.
fn sync_tree(inner: &Inner, target: Option<&Location>) {
    let Some(tree) = inner.tree() else {
        return;
    };
    let display = inner.state.borrow().display;
    let changed = {
        let mut wiring = inner.wiring.borrow_mut();
        let changed = wiring.display_seen != Some(display);
        wiring.display_seen = Some(display);
        changed
    };
    if changed && tree.set_display(display) {
        log_info!("표시 옵션 변경으로 폴더 트리 루트를 다시 구성");
    }
    tree.follow(target);
    arm_tree_follow(inner);
}

/// 활성 pane 위치를 트리에서 다시 따라간다 (U9: 루트 다시 구성 · 따라가기 다시 켬 뒤).
pub(crate) fn follow_active_in_tree(inner: &Inner) {
    let target = inner
        .state
        .borrow()
        .active_pane()
        .and_then(|p| p.tree_target());
    if let Some(tree) = inner.tree() {
        tree.follow(target.as_ref());
    }
    arm_tree_follow(inner);
}

/// 트리 따라가기가 노드 펼침을 기다리면 재시도 타이머를 켜고, 아니면 끈다 (펼침 · 항목 추가 이벤트가 늦거나
/// 오지 않을 때 대비, N18 실측).
fn arm_tree_follow(inner: &Inner) {
    let waiting = inner.tree().is_some_and(|t| t.waiting());
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 재시도 타이머를 켜거나 끈다.
    unsafe {
        if waiting {
            SetTimer(Some(hwnd), TIMER_TREE_FOLLOW, TREE_FOLLOW_RETRY_MS, None);
        } else {
            let _ = KillTimer(Some(hwnd), TIMER_TREE_FOLLOW);
        }
    }
}

/// 폴더 보기 열거 끝 (`EnumDone`): 기다리던 항목 선택 + LC-20 `enum_done` 측정 지점 (`FolderObserver` 는
/// 여기서 `at` 을 받는다).
fn on_enum_done(inner: &Inner, pane: PaneId, at: Instant) {
    folder_measure::point_at(FolderPoint::EnumDone, at);
    if let Some(browser) = inner.browser(pane) {
        browser.enum_done();
        split_ui::watch_scroll(inner);
    }
    let mut wiring = inner.wiring.borrow_mut();
    match wiring.enum_done.iter_mut().find(|(p, _, _)| *p == pane) {
        Some(entry) => {
            entry.1 += 1;
            entry.2 = at;
        }
        None => wiring.enum_done.push((pane, 1, at)),
    }
}

/// 상태 요약에 기본 보기 · 트리 값 채우기 (활성 pane).
fn fill_view_snapshot(inner: &Inner, snapshot: &mut UiSnapshot) {
    let active = inner.active();
    if let Some((_, count, at)) = inner
        .wiring
        .borrow()
        .enum_done
        .iter()
        .find(|(p, _, _)| *p == active)
    {
        snapshot.enum_done = *count;
        snapshot.enum_done_at = Some(*at);
    }
    snapshot.view_filter = inner
        .browser(active)
        .map(|b| b.filter_text())
        .unwrap_or_default();
    snapshot.tree_following = inner.tree().is_some_and(|t| t.following());
}

/// pane 의 교체된 보기 수.
fn retired_count(inner: &Inner, pane: PaneId) -> usize {
    inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .map_or(0, |p| p.browsers.retired_len())
}

/// 프로세스 개인 작업 집합 (로그용 문자열).
fn private_ws_text() -> String {
    metrics::memory_usage().map_or_else(
        |_| "?".to_owned(),
        |usage| format!("{:.1} MB", usage.private_working_set_mb()),
    )
}

/// 교체된 보기 상한 확인을 다음 메시지 차례로 (LC-17: 메시지 1회에 1개).
fn post_retire(inner: &Inner, pane: PaneId) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창에 앱 메시지 (wparam = pane 번호).
    let _ = unsafe {
        PostMessageW(
            Some(hwnd),
            WM_APP_RETIRE,
            WPARAM(usize::from(pane.0)),
            LPARAM(0),
        )
    };
}

/// `WM_APP_RETIRE`: pane 당 교체된 보기가 상한 (3) 을 넘으면 가장 오래된 1개를 강제 해제하고, 더 남았으면
/// 다음 메시지로 (BR-N-47, LC-17).
fn retire_excess(inner: &Inner, pane: PaneId) {
    let plan = inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .map(|p| p.browsers.retire_plan(RETIRED_BROWSER_CAP))
        .unwrap_or_default();
    let Some(oldest) = plan.first().copied() else {
        return;
    };
    release_retired(inner, pane, oldest, RetireReason::OverCap);
    if plan.len() > 1 {
        post_retire(inner, pane);
    }
}

/// 교체된 보기를 해제하는 까닭 (로그).
#[derive(Debug, Clone, Copy)]
enum RetireReason {
    /// 이전 이동 완료 (U1).
    Completed,
    /// 이전 이동 실패 (U1).
    Failed,
    /// pane 당 상한 초과 강제 해제 (BR-N-47).
    OverCap,
}

/// 교체된 보기 1개 해제 (이벤트 수신 해제 → 파괴 → 참조 해제) + 단계별 시간 · Warn 로그 1줄 (BR-N-47, LC-17).
fn release_retired(inner: &Inner, pane: PaneId, serial: BrowserSerial, reason: RetireReason) {
    let released = inner
        .panes
        .borrow_mut()
        .iter_mut()
        .find(|p| p.id == pane)
        .and_then(|p| p.browsers.release(serial));
    let Some(browser) = released else {
        return;
    };
    let timing = ExplorerHost::release_timed(browser);
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let (unadvise, destroy, release, total) = (
        ms(timing.unadvise),
        ms(timing.destroy),
        ms(timing.release),
        ms(timing.total()),
    );
    let left = retired_count(inner, pane);
    let memory = private_ws_text();
    match reason {
        RetireReason::Completed | RetireReason::Failed => log_warn!(
            "교체된 기본 보기 해제 (이전 이동 끝, {reason:?}): pane {} 보기 {} (수신 해제 {unadvise:.1} ms, 파괴 {destroy:.1} ms, 참조 해제 {release:.1} ms, 합계 {total:.1} ms), 남은 교체 보기 {left}개, 개인 작업 집합 {memory}",
            pane.0,
            serial.0
        ),
        RetireReason::OverCap => log_warn!(
            "교체된 기본 보기 강제 해제 (상한 {RETIRED_BROWSER_CAP}개 초과): pane {} 보기 {} (수신 해제 {unadvise:.1} ms, 파괴 {destroy:.1} ms, 참조 해제 {release:.1} ms, 합계 {total:.1} ms), 남은 교체 보기 {left}개, 개인 작업 집합 {memory}",
            pane.0,
            serial.0
        ),
    }
}

// ---------- U2 입력 (계획 Step N19 · N20): pane 머리 줄 · 명령 모음 메뉴 · 단축키 · 위치 감시 · 표시 옵션 ----------
//
// 보기 · 트리 · 교체 보기 해제 (N17 · N18) 와 섞이지 않게 이 절에 모은다. 위의 U1 함수에는 한 줄 호출만 둔다
// (`register_classes` · `create_inner` · `pre_translate` · `focus_stops` · `after_first_frame` ·
// `main_message` · `on_timer` · 글꼴 · `on_toolbar_command` · `execute` · `render` · `layout` · `teardown`).

/// 셸 변경 알림 묶음 (LC-19 `CHANGE_NOTIFY_BATCH`).
const CHANGE_NOTIFY_BATCH_MS: u32 = 500;
/// 장치 변경 알림 묶음 (LC-22 `DEVICE_CHANGE_BATCH`).
const DEVICE_CHANGE_BATCH_MS: u32 = 500;
/// 설정 변경 알림 묶음 (LC-23 `SETTINGS_CHANGE_BATCH`).
const SETTINGS_CHANGE_BATCH_MS: u32 = 100;
/// 주 창 타이머 (U1 번호 · pane 대기 타이머와 겹치지 않는 값).
const TIMER_WATCH_BATCH: usize = 0x5701;
const TIMER_DEVICE_BATCH: usize = 0x5702;
const TIMER_SETTINGS_BATCH: usize = 0x5703;
/// pane 머리 줄 바깥 · 부품 사이 여백 (DIP).
const HEADER_PAD_DIP: i32 = 4;

/// pane 1개의 머리 줄 부품.
#[derive(Clone)]
struct PaneHeader {
    pane: PaneId,
    nav: Rc<NavButtons>,
    address: Rc<AddressBar>,
    search: Rc<SearchBox>,
}

/// U2 입력 상태 (UI 스레드 전용). Win32 호출 전에는 부품 (`Rc`) 을 복제해 빌림을 놓는다.
pub(crate) struct InputUi {
    /// 단축키 표 (C-08, BR-N-51 · 56).
    keymap: Keymap,
    headers: Vec<PaneHeader>,
    /// 창당 셸 변경 알림 1개 (LC-19, 첫 프레임 뒤 등록).
    watcher: Option<LocationWatcher>,
    /// 묶음 대기 중인 셸 변경 알림.
    changes: Vec<ChangeEvent>,
    watch_pending: bool,
    /// 묶음 대기 중 제거된 볼륨 문자 (비트 0 = A).
    removed_drives: u32,
    /// pane 별 필터 없을 때의 항목 수 (상태 표시줄 "전체 n개", 위치가 같을 때만).
    totals: Vec<(PaneId, Location, i32)>,
}

impl InputUi {
    fn new() -> Self {
        Self {
            keymap: Keymap::default(),
            headers: Vec::new(),
            watcher: None,
            changes: Vec::new(),
            watch_pending: false,
            removed_drives: 0,
            totals: Vec::new(),
        }
    }
}

fn register_input_classes() -> AppResult<()> {
    nav_buttons::register_classes()?;
    address::register_classes()?;
    search_box::register_classes()
}

/// pane 머리 줄 부품 (이동 버튼 · 주소창 · 검색창) 을 만든다 (창 생성 단계).
fn create_input_widgets(inner: &Inner, hwnd: HWND, panes: &[PaneId]) -> AppResult<()> {
    let mut headers = Vec::with_capacity(panes.len());
    for pane in panes {
        headers.push(PaneHeader {
            pane: *pane,
            nav: Rc::new(NavButtons::create(hwnd, *pane)?),
            address: AddressBar::create(hwnd, *pane)?,
            search: SearchBox::create(hwnd, *pane)?,
        });
    }
    inner.input.borrow_mut().headers = headers;
    set_input_fonts(inner);
    Ok(())
}

/// U5: pane 1개 머리 줄 부품 (처음 보일 때, `split_ui`).
fn add_input_widgets(inner: &Inner, hwnd: HWND, pane: PaneId) -> AppResult<()> {
    if input_header(inner, pane).is_some() {
        return Ok(());
    }
    let header = PaneHeader {
        pane,
        nav: Rc::new(NavButtons::create(hwnd, pane)?),
        address: AddressBar::create(hwnd, pane)?,
        search: SearchBox::create(hwnd, pane)?,
    };
    {
        let mut input = inner.input.borrow_mut();
        let at = input.headers.partition_point(|h| h.pane < pane);
        input.headers.insert(at, header.clone());
    }
    // 기존 머리 줄에는 이미 같은 글꼴이 적용돼 있다.
    inner.with_font(|font| {
        if let Some(font) = font {
            header.address.set_font(font);
            header.search.set_font(font);
        }
    });
    Ok(())
}

/// U5 분할 측정 연결점: 셸 보기를 다 만든 pane (계획 Step S15).
fn split_measure_shown(inner: &Inner, pane: PaneId) {
    let _ = inner;
    split_measure::pane_shown(pane);
}

fn input_headers(inner: &Inner) -> Vec<PaneHeader> {
    inner.input.borrow().headers.clone()
}

fn input_header(inner: &Inner, pane: PaneId) -> Option<PaneHeader> {
    inner
        .input
        .borrow()
        .headers
        .iter()
        .find(|h| h.pane == pane)
        .cloned()
}

/// `hwnd` (주소창 창 · 완성 목록 창) 의 주소창.
pub(crate) fn address_bar_for(hwnd: HWND) -> Option<(Rc<Inner>, Rc<AddressBar>)> {
    let inner = current()?;
    let bar = inner
        .input
        .try_borrow()
        .ok()?
        .headers
        .iter()
        .find(|h| h.address.host == hwnd || h.address.list == hwnd)
        .map(|h| Rc::clone(&h.address))?;
    Some((inner, bar))
}

/// `hwnd` (검색창 창) 의 검색창.
pub(crate) fn search_box_for(hwnd: HWND) -> Option<(Rc<Inner>, Rc<SearchBox>)> {
    let inner = current()?;
    let search = inner
        .input
        .try_borrow()
        .ok()?
        .headers
        .iter()
        .find(|h| h.search.host == hwnd)
        .map(|h| Rc::clone(&h.search))?;
    Some((inner, search))
}

/// `hwnd` (이동 버튼 묶음 창) 의 이동 버튼.
pub(crate) fn nav_buttons_for(hwnd: HWND) -> Option<(Rc<Inner>, Rc<NavButtons>)> {
    let inner = current()?;
    let nav = inner
        .input
        .try_borrow()
        .ok()?
        .headers
        .iter()
        .find(|h| h.nav.host == hwnd)
        .map(|h| Rc::clone(&h.nav))?;
    Some((inner, nav))
}

/// 활성 pane 내용 (기본 보기 · 칼럼뷰 창) 으로 포커스.
pub(crate) fn focus_active_content(inner: &Inner) {
    let pane = inner.active();
    focus_content(inner, pane);
}

fn set_input_fonts(inner: &Inner) {
    let headers = input_headers(inner);
    inner.with_font(|font| {
        if let Some(font) = font {
            for header in &headers {
                header.address.set_font(font);
                header.search.set_font(font);
            }
        }
    });
}

/// 머리 줄 배치: [이동 버튼][주소창 ......][검색창] (검색창 = 머리 줄 1/3, 120 ~ 260 DIP).
/// `skip` = 나중에 [`layout_pane_header`] 로 배치할 pane.
fn layout_input_widgets(inner: &Inner, panes: &[PaneRects], dpi: u32, skip: &[PaneId]) {
    let headers = input_headers(inner);
    for header in headers.iter().filter(|h| !skip.contains(&h.pane)) {
        // U5: 보이지 않는 pane 머리 줄 = 빈 사각형.
        let area = panes
            .get(usize::from(header.pane.0))
            .map(|r| r.header)
            .unwrap_or_default();
        place_header(header, area, dpi);
    }
}

/// pane 1개의 머리 줄 배치 (미뤄 둔 배치, [`split_ui`] 대기열).
fn layout_pane_header(inner: &Inner, pane: PaneId, area: Rect) {
    if let Some(header) = input_header(inner, pane) {
        place_header(&header, area, inner.dpi());
    }
}

fn place_header(header: &PaneHeader, area: Rect, dpi: u32) {
    let slots = crate::layout::header_slots(
        area,
        scale(HEADER_PAD_DIP, dpi),
        NavButtons::width(dpi),
        (
            scale(search_box::MIN_WIDTH_DIP, dpi),
            scale(search_box::MAX_WIDTH_DIP, dpi),
        ),
    );
    header.nav.layout(slots.nav, dpi);
    header.address.layout(slots.address, dpi);
    header.search.layout(slots.search, dpi);
}

/// 상태 → pane 머리 줄 (바뀐 것만, 화면 반영마다).
fn render_input(inner: &Inner) {
    if inner.destroyed.get() {
        return;
    }
    let views: Vec<(PaneId, NavView, AddressView, SearchView)> = {
        let state = inner.state.borrow();
        state
            .panes
            .iter()
            .map(|p| {
                let path = super::nav_buttons::location_path(&p.location);
                let nav = NavView {
                    back: p.history.can_go_back(),
                    forward: p.history.can_go_forward(),
                    up: p.up_target().is_some(),
                    loading: p.is_loading(),
                    pinnable: path.is_some(),
                    pinned: path
                        .as_deref()
                        .is_some_and(|x| jump_ui::is_pinned(&state.settings.sidebar, x)),
                };
                (p.id, nav, AddressView::of(p), SearchView::of(p))
            })
            .collect()
    };
    let headers = input_headers(inner);
    for (pane, nav, address, search) in views {
        if let Some(header) = headers.iter().find(|h| h.pane == pane) {
            header.nav.sync(nav);
            header.address.sync(inner, address);
            header.search.sync(search);
        }
    }
}

/// 이름 검색의 상태 표시줄 글자. 끝까지 찾았으면 `None` (색인 검색과 같은 글자).
fn scan_text(scan: NameScan, count: i32) -> Option<String> {
    let (key, count) = match scan.phase {
        ScanPhase::Running => (StrKey::StatusScanning, scan.found.to_string()),
        ScanPhase::Stopped => (StrKey::StatusScanStopped, count.to_string()),
        ScanPhase::Limited => (StrKey::StatusScanLimited, count.to_string()),
        ScanPhase::Complete | ScanPhase::Interrupted => return None,
    };
    Some(text_with(key, &[&count]))
}

/// 필터 없을 때의 항목 수를 기억하는 폴더 수.
const TOTALS_LIMIT: usize = 64;

/// 상태 표시줄 첫 칸 (BR-N-61): 검색 결과 수, 필터 중 "필터: n개 표시 (전체 m개)", 그 밖 "n개 항목". 전체 수 =
/// 같은 위치에서 필터 없을 때 본 항목 수 (모르면 항목 수만).
fn explorer_items_text(
    inner: &Inner,
    pane: PaneId,
    location: Option<&Location>,
    count: i32,
    searching: bool,
    filtering: bool,
) -> String {
    let count_text = count.to_string();
    if searching {
        return text_with(StrKey::StatusSearchResults, &[&count_text]);
    }
    let Some(location) = location else {
        return text_with(StrKey::StatusItems, &[&count_text]);
    };
    let mut input = inner.input.borrow_mut();
    if filtering {
        let total = input
            .totals
            .iter()
            .find(|(p, at, _)| *p == pane && at.same_place(location))
            .map(|(_, _, total)| *total);
        if let Some(total) = total {
            return text_with(StrKey::StatusFiltered, &[&count_text, &total.to_string()]);
        }
    } else {
        // 탭마다 다른 폴더의 수를 함께 기억한다 (필터를 건 탭으로 돌아왔을 때).
        input
            .totals
            .retain(|(p, at, _)| !(*p == pane && at.same_place(location)));
        input.totals.push((pane, location.clone(), count));
        if input.totals.len() > TOTALS_LIMIT {
            input.totals.remove(0);
        }
    }
    text_with(StrKey::StatusItems, &[&count_text])
}

// ---- 키 · 마우스 (N20, BR-N-51 ~ 55) ----

fn is_x_button(message: u32) -> bool {
    matches!(message, WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK)
}

/// 마우스 X1 · X2 (BR-N-53): 떼면 뒤로 · 앞으로. 누름 · 두 번 누름도 삼켜 셸 보기의 자체 기록 이동을 막는다.
fn on_x_button(inner: &Inner, msg: &MSG) -> bool {
    if msg.message == WM_XBUTTONUP {
        let button = match ((msg.wParam.0 >> 16) & 0xFFFF) as u16 {
            XBUTTON1 => MouseButton::X1,
            _ => MouseButton::X2,
        };
        run_key_action(inner, keys::mouse_action(button), Focus::Other);
    }
    true
}

/// 키보드 포커스 영역 (BR-N-52).
fn focus_area(inner: &Inner) -> Focus {
    // SAFETY: 이 스레드의 포커스 창 조회.
    let focused = unsafe { GetFocus() };
    if focused.is_invalid() {
        return Focus::Other;
    }
    // U3 (O12 → C2): Winder 화면 맥락 (`Column` · `NameEdit`, BR-O-39).
    if let Some(focus) = shell_ui::focus_of(inner, focused) {
        return focus;
    }
    for header in input_headers(inner) {
        if focused == header.address.edit {
            return Focus::Address { editing: true };
        }
        if focused == header.address.host {
            return Focus::Address { editing: false };
        }
        if focused == header.search.edit {
            return Focus::Search;
        }
    }
    if class_name(focused).eq_ignore_ascii_case("Edit") {
        return Focus::Text;
    }
    if inner.tree().is_some_and(|t| t.contains(focused)) {
        return Focus::Tree;
    }
    let pane = inner.active();
    if stop_contains(inner, Stop::Content(pane), focused) {
        return Focus::View;
    }
    Focus::Other
}

/// 키 메시지 → 단축키 표 (활성 pane) → 입력란 키. `true` = 처리함.
fn input_key(inner: &Inner, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return false;
    }
    let key = msg.wParam.0 as u16;
    let modifiers = Modifiers {
        ctrl: key_down(VK_CONTROL),
        alt: key_down(VK_MENU),
        shift: key_down(VK_SHIFT),
    };
    let Some(chord) = keys::chord(key, modifiers) else {
        return false;
    };
    let focus = focus_area(inner);
    let action = inner
        .input
        .borrow()
        .keymap
        .resolve(chord, keys::context(focus));
    if let Some(action) = action
        && run_key_action(inner, action, focus)
    {
        return true;
    }
    let pane = inner.active();
    let Some(header) = input_header(inner, pane) else {
        return false;
    };
    match focus {
        Focus::Address { editing: true } => {
            header
                .address
                .edit_key(inner, key, modifiers.ctrl || modifiers.alt)
        }
        Focus::Search if !modifiers.ctrl && !modifiers.alt => header.search.edit_key(inner, key),
        _ => false,
    }
}

/// 단축키 동작 실행. `false` = 할 일 없음 (키를 포커스 컨트롤에 넘김).
fn run_key_action(inner: &Inner, action: winder_core::keymap::KeyAction, focus: Focus) -> bool {
    // U3 (O12 → C2): 실행 취소 · Winder 화면 파일 조작 키 (BR-O-39).
    if let Some(handled) = shell_ui::key_action(inner, action, focus) {
        return handled;
    }
    let pane = inner.active();
    let command = {
        let state = inner.state.borrow();
        let Some(p) = state.pane(pane) else {
            return false;
        };
        keys::action_command(action, p)
    };
    match command {
        KeyCommand::Transfer(moving) => ops::transfer(inner, moving),
        KeyCommand::Send(command) => dispatch(inner, command),
        KeyCommand::FocusAddress => {
            if let Some(header) = input_header(inner, pane) {
                header.address.begin_edit(inner, None);
            }
        }
        KeyCommand::FocusSearch => {
            if let Some(header) = input_header(inner, pane) {
                header.search.focus();
            }
        }
        KeyCommand::CycleFocus { reverse } => cycle_area(inner, focus, reverse),
        KeyCommand::ToggleSidebar => sidebar_ui::toggle(inner),
        KeyCommand::QuickJump => jump_ui::open(inner),
        KeyCommand::PassThrough => return false,
    }
    true
}

/// F6 · Shift+F6 (BR-N-55): 트리 → 주소창 → 검색창 → 기본 보기 (못 옮기는 자리는 건너뜀).
fn cycle_area(inner: &Inner, from: Focus, reverse: bool) {
    let pane = inner.active();
    let header = input_header(inner, pane);
    let mut current = from;
    for _ in 0..keys::FOCUS_CYCLE.len() {
        let target = keys::next_focus(Some(current), reverse);
        let moved = match target {
            Focus::Tree => inner.tree().is_some_and(|t| t.focus()),
            Focus::Address { .. } => header.as_ref().is_some_and(|h| {
                // SAFETY: 우리 주소창 창에 포커스 (표시 모드 자리).
                unsafe { SetFocus(Some(h.address.host)) }.is_ok()
            }),
            Focus::Search => header.as_ref().is_some_and(|h| h.search.focus()),
            Focus::View => focus_content(inner, pane),
            // `Text` · `Other` 와 U3 C2 가 더하는 맥락 (순환 자리 아님).
            _ => false,
        };
        if moved {
            return;
        }
        current = target;
    }
}

fn is_nav_button(inner: &Inner, hwnd: HWND) -> bool {
    inner
        .input
        .borrow()
        .headers
        .iter()
        .any(|h| h.nav.buttons().contains(&hwnd))
}

/// Tab 순환에 넣을 pane 머리 줄 자리 (켜진 이동 버튼 → 주소창 → 검색창).
fn header_focus_stops(inner: &Inner, pane: PaneId) -> Vec<HWND> {
    let Some(header) = input_header(inner, pane) else {
        return Vec::new();
    };
    let mut stops: Vec<HWND> = header
        .nav
        .buttons()
        .into_iter()
        // SAFETY: 우리 단추 창의 활성 상태 조회.
        .filter(|b| unsafe { IsWindowEnabled(*b) }.as_bool())
        .collect();
    stops.push(if header.address.is_editing() {
        header.address.edit
    } else {
        header.address.host
    });
    stops.push(header.search.edit);
    stops
}

// ---- 명령 모음 메뉴 (N19, BR-N-22 · 23 · 25) ----

/// 메뉴 항목.
enum MenuEntry {
    Item {
        id: u16,
        label: String,
        checked: bool,
        enabled: bool,
    },
    Separator,
}

fn menu_item(id: u16, label: impl Into<String>, checked: bool) -> MenuEntry {
    MenuEntry::Item {
        id,
        label: label.into(),
        checked,
        enabled: true,
    }
}

/// 단추 아래 팝업 메뉴 → 고른 명령 ID.
fn popup_menu(inner: &Inner, button: HWND, entries: &[MenuEntry]) -> Option<u16> {
    let mut rect = RECT::default();
    // SAFETY: 지역 사각형에 단추 위치 조회.
    let _ = unsafe { GetWindowRect(button, &mut rect) };
    popup_at(inner, rect.left, rect.bottom, entries)
}

fn popup_at(inner: &Inner, x: i32, y: i32, entries: &[MenuEntry]) -> Option<u16> {
    // SAFETY: 메뉴와 문자열은 호출 동안 유효하며 메뉴를 사용 후 해제한다.
    let picked = unsafe {
        let menu = CreatePopupMenu().ok()?;
        for entry in entries {
            match entry {
                MenuEntry::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                }
                MenuEntry::Item {
                    id,
                    label,
                    checked,
                    enabled,
                } => {
                    let mut flags = MF_STRING;
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    if !*enabled {
                        flags |= MF_GRAYED;
                    }
                    let label = HSTRING::from(label.as_str());
                    let _ = AppendMenuW(menu, flags, usize::from(*id), &label);
                }
            }
        }
        let picked = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_TOPALIGN).0,
            x,
            y,
            inner.hwnd.get(),
            None,
        );
        let _ = DestroyMenu(menu);
        picked.0 as u32
    };
    u16::try_from(picked).ok().filter(|id| *id != 0)
}

/// 정렬 · 그룹 기준 표시 이름: 명령 모음 4가지 = 문자열 표, 그 밖 (열 머리글로 고른 속성) = 셸 속성 표시 이름.
fn property_label(key: &SortKey) -> String {
    if let Some(label) = key.label() {
        return label.to_owned();
    }
    let name = HSTRING::from(key.as_str());
    let mut raw = std::ptr::null_mut();
    // SAFETY: 속성 시스템 조회 (정식 이름 문자열은 호출 동안 유효), 결과 인터페이스는 아래에서 소유.
    let described =
        unsafe { PSGetPropertyDescriptionByName(&name, &IPropertyDescription::IID, &mut raw) };
    if described.is_err() || raw.is_null() {
        return key.as_str().to_owned();
    }
    // SAFETY: 위 호출이 돌려준 참조 1개를 넘겨받는다.
    let description = unsafe { IPropertyDescription::from_raw(raw) };
    // SAFETY: 살아 있는 속성 설명, 돌려받은 문자열은 CoTaskMemAlloc 이라 읽은 뒤 해제한다.
    unsafe {
        match description.GetDisplayName() {
            Ok(label) => {
                let value = label.to_string().unwrap_or_default();
                CoTaskMemFree(Some(label.0 as *const _));
                if value.is_empty() {
                    key.as_str().to_owned()
                } else {
                    value
                }
            }
            Err(_) => key.as_str().to_owned(),
        }
    }
}

/// 메뉴 이름 + 지금 쓰는 단축키 (설정에서 바꾼 키, 비웠으면 이름만).
fn with_key(inner: &Inner, label: &str, action: winder_core::keymap::KeyAction) -> String {
    let input = inner.input.borrow();
    match input.keymap.bindings().iter().find(|b| b.action == action) {
        Some(b) => format!("{label}\t{}", winder_core::settings::chord_text(b.chord)),
        None => label.to_owned(),
    }
}

/// U5 레이아웃 메뉴 (BR-S-19): 5항목 + 단축키 문구, 지금 레이아웃 체크.
fn show_layout_menu(inner: &Inner, button: HWND) {
    use winder_core::keymap::KeyAction;
    use winder_core::layout::LayoutKind;
    let current = inner.state.borrow().layout.kind;
    let entries: Vec<MenuEntry> = (0u16..)
        .zip(LayoutKind::ALL)
        .map(|(n, kind)| {
            menu_item(
                crate::ids::IDC_LAYOUT_MENU_FIRST + n,
                with_key(inner, kind.label(), KeyAction::SetLayout(kind)),
                kind == current,
            )
        })
        .collect();
    let picked = popup_menu(inner, button, &entries)
        .and_then(|id| id.checked_sub(crate::ids::IDC_LAYOUT_MENU_FIRST))
        .and_then(|n| LayoutKind::ALL.get(usize::from(n)).copied());
    if let Some(kind) = picked {
        dispatch(inner, Command::SetLayout(kind));
    }
}

/// 명령 모음 메뉴 (활성 pane, 현재 값 표시 BR-N-23).
fn show_command_menu(inner: &Inner, id: u16, button: HWND) {
    let pane = inner.active();
    let (view, display) = {
        let state = inner.state.borrow();
        let Some(p) = state.pane(pane) else {
            return;
        };
        (p.view.clone(), state.display)
    };
    let menu_keys: Vec<SortKey> = SortKey::MENU.iter().map(|k| SortKey::new(*k)).collect();
    match id {
        IDC_TOOLBAR_VIEW => {
            use winder_core::keymap::KeyAction;
            // 자주 쓰는 칼럼을 맨 위에. 아이콘 크기 4종은 한 줄로 (크기 = Ctrl+휠 · Ctrl+Shift+1 ~ 4).
            let mut entries = vec![
                menu_item(
                    IDC_VIEW_MENU_COLUMN,
                    with_key(inner, &ViewMode::Column.label(), KeyAction::ViewColumn),
                    view.mode == ViewMode::Column,
                ),
                MenuEntry::Separator,
            ];
            let item = |mode: ViewMode| {
                let n = ViewMode::STANDARD.iter().position(|m| *m == mode);
                menu_item(
                    IDC_VIEW_MENU_FIRST + n.and_then(|n| u16::try_from(n).ok()).unwrap_or(0),
                    with_key(inner, &mode.label(), KeyAction::SetViewMode(mode)),
                    mode == view.mode,
                )
            };
            entries.extend(
                [
                    ViewMode::Details,
                    ViewMode::List,
                    ViewMode::Tiles,
                    ViewMode::Content,
                ]
                .map(item),
            );
            entries.push(MenuEntry::Separator);
            let icons = matches!(view.mode, ViewMode::Icons { .. });
            entries.push(menu_item(
                IDC_VIEW_MENU_ICONS,
                text(StrKey::ViewIcons),
                icons,
            ));
            let picked = popup_menu(inner, button, &entries).and_then(|id| {
                if id == IDC_VIEW_MENU_COLUMN {
                    return Some(ViewMode::Column);
                }
                if id == IDC_VIEW_MENU_ICONS {
                    // 이미 아이콘이면 지금 크기 그대로.
                    return (!icons).then_some(ViewMode::Icons {
                        size_px: winder_core::view::ICON_LARGE,
                    });
                }
                id.checked_sub(IDC_VIEW_MENU_FIRST)
                    .and_then(|n| ViewMode::STANDARD.get(usize::from(n)).copied())
            });
            if let Some(mode) = picked {
                dispatch(inner, Command::SetViewMode(pane, mode));
            }
        }
        IDC_TOOLBAR_SORT => {
            let current = view.sort.clone();
            let mut entries = Vec::new();
            if !menu_keys.contains(&current.key) {
                entries.push(MenuEntry::Item {
                    id: IDC_SORT_MENU_FIRST + 4,
                    label: property_label(&current.key),
                    checked: true,
                    enabled: false,
                });
                entries.push(MenuEntry::Separator);
            }
            for (n, key) in (0u16..).zip(&menu_keys) {
                entries.push(menu_item(
                    IDC_SORT_MENU_FIRST + n,
                    property_label(key),
                    *key == current.key,
                ));
            }
            entries.push(MenuEntry::Separator);
            entries.push(menu_item(
                IDC_SORT_MENU_FIRST + 5,
                text(StrKey::SortAscending),
                !current.descending,
            ));
            entries.push(menu_item(
                IDC_SORT_MENU_FIRST + 6,
                text(StrKey::SortDescending),
                current.descending,
            ));
            let Some(n) = popup_menu(inner, button, &entries)
                .and_then(|id| id.checked_sub(IDC_SORT_MENU_FIRST))
            else {
                return;
            };
            let sort = match n {
                0..=3 => {
                    let key = menu_keys[usize::from(n)].clone();
                    let descending = if key == current.key {
                        current.descending
                    } else {
                        key.starts_descending()
                    };
                    SortSpec { key, descending }
                }
                5 | 6 => SortSpec {
                    key: current.key,
                    descending: n == 6,
                },
                _ => return,
            };
            dispatch(inner, Command::SetSort(pane, sort));
        }
        IDC_TOOLBAR_GROUP => {
            let current = view.group.clone();
            let mut entries = vec![menu_item(
                IDC_GROUP_MENU_FIRST,
                text(StrKey::GroupNone),
                current.is_none(),
            )];
            if let Some(group) = current.as_ref().filter(|g| !menu_keys.contains(&g.key)) {
                entries.push(MenuEntry::Item {
                    id: IDC_GROUP_MENU_FIRST + 5,
                    label: property_label(&group.key),
                    checked: true,
                    enabled: false,
                });
            }
            for (n, key) in (0u16..).zip(&menu_keys) {
                entries.push(menu_item(
                    IDC_GROUP_MENU_FIRST + 1 + n,
                    property_label(key),
                    current.as_ref().is_some_and(|g| g.key == *key),
                ));
            }
            entries.push(MenuEntry::Separator);
            let descending = current.as_ref().is_some_and(|g| g.descending);
            for (offset, label, checked) in [
                (6, StrKey::SortAscending, !descending),
                (7, StrKey::SortDescending, descending),
            ] {
                entries.push(MenuEntry::Item {
                    id: IDC_GROUP_MENU_FIRST + offset,
                    label: text(label).to_owned(),
                    checked: current.is_some() && checked,
                    enabled: current.is_some(),
                });
            }
            let Some(n) = popup_menu(inner, button, &entries)
                .and_then(|id| id.checked_sub(IDC_GROUP_MENU_FIRST))
            else {
                return;
            };
            let group = match n {
                0 => None,
                1..=4 => Some(GroupSpec {
                    key: menu_keys[usize::from(n - 1)].clone(),
                    descending,
                }),
                6 | 7 => match current {
                    Some(group) => Some(GroupSpec {
                        key: group.key,
                        descending: n == 7,
                    }),
                    None => return,
                },
                _ => return,
            };
            dispatch(inner, Command::SetGroup(pane, group));
        }
        IDC_TOOLBAR_SHOW => {
            let mut entries: Vec<MenuEntry> = (0u16..)
                .zip(DisplayOption::ALL)
                .map(|(n, option)| {
                    menu_item(IDC_SHOW_MENU_FIRST + n, option.label(), display.get(option))
                })
                .collect();
            // U4 (C12): 창 오른쪽 패널 (BR-C-38, 같은 항목 다시 = 끔).
            let side = inner.state.borrow().side_panel;
            entries.push(MenuEntry::Separator);
            entries.push(menu_item(
                IDC_SHOW_MENU_PREVIEW_PANE,
                text(StrKey::ShowPreviewPane),
                side == SidePanel::Preview,
            ));
            entries.push(menu_item(
                IDC_SHOW_MENU_DETAILS_PANE,
                text(StrKey::ShowDetailsPane),
                side == SidePanel::Details,
            ));
            let picked_id = popup_menu(inner, button, &entries);
            let panel = match picked_id {
                Some(IDC_SHOW_MENU_PREVIEW_PANE) => Some(SidePanel::Preview),
                Some(IDC_SHOW_MENU_DETAILS_PANE) => Some(SidePanel::Details),
                _ => None,
            };
            if let Some(panel) = panel {
                dispatch(inner, Command::ToggleSidePanel(panel));
                return;
            }
            let picked = picked_id
                .and_then(|id| id.checked_sub(IDC_SHOW_MENU_FIRST))
                .and_then(|n| DisplayOption::ALL.get(usize::from(n)).copied());
            if let Some(option) = picked {
                // Windows 전역 설정 쓰기 (사용자가 고른 경우만, BR-N-25).
                dispatch(inner, Command::ToggleDisplayOption(option));
            }
        }
        _ => {}
    }
}

// ---- 효과 (N20): 표시 옵션 쓰기 · 새 창 ----

/// `Effect::WriteDisplayOption` (LC-23): 셸 설정 API 쓰기 (사용자 조작으로만 옴, 자동 호출 없음). 결과는 설정
/// 변경 알림 · 다시 읽기 (100ms 묶음) 로 `DisplayOptionsChanged` 가 되어 돌아온다.
fn write_display_option(inner: &Inner, option: DisplayOption, value: bool) {
    let toggle = match option {
        DisplayOption::Hidden => DisplayToggle::Hidden,
        DisplayOption::Extensions => DisplayToggle::Extensions,
    };
    display::write_display_option(toggle, value);
    log_info!("표시 옵션 쓰기: {option:?} = {value} (Windows 전역 설정, BR-N-25)");
    schedule_display_read(inner);
}

/// `Effect::LaunchNewWindow` (BR-N-54): 위치의 파싱 이름을 인수 1개로 새 프로세스 (없으면 인수 없이).
/// U20 (FR-63 · 65): 자동 업데이트를 켰고 확인할 때 (08 ~ 18시, 마지막 확인에서 2시간) 면 작업 스레드에서
/// 확인 · 받기. 첫 프레임 뒤 1회 + [`TIMER_UPDATE_CHECK`] 마다.
fn start_update_check(inner: &Inner) {
    if !inner.state.borrow().settings.general.auto_update || !winder_shell::updater::due() {
        return;
    }
    let sender = inner.sender.clone();
    spawn_helper(
        "winder-update-check",
        move || match winder_shell::updater::check_and_stage(env!("CARGO_PKG_VERSION")) {
            Ok(Some(version)) => sender.send(UiEvent::Command(Command::UpdateReady(version))),
            Ok(None) => log_debug!("새 버전 없음"),
            Err(error) => log_warn!("업데이트 확인 실패: {error}"),
        },
    );
}

fn launch_new_window(location: Option<&Location>, layout: LayoutModel) {
    let argument = match location {
        Some(Location::Item { id, .. }) => {
            match Pidl::from_item_id(id).and_then(|p| p.parsing_name()) {
                Ok(name) => Some(name),
                Err(error) => {
                    log_debug!("새 창 위치의 파싱 이름을 구하지 못함 (인수 없이 엶): {error}");
                    None
                }
            }
        }
        Some(Location::ThisPc) | None => None,
    };
    // U5 BR-S-24: 레이아웃 · 비율 (1분할 기본값이면 생략).
    let mut options = Vec::new();
    if layout != LayoutModel::default() {
        options.push("--layout".to_owned());
        options.push(layout.kind.name().to_owned());
        options.push("--ratios".to_owned());
        options.push(format!("{},{}", layout.ratios.x, layout.ratios.y));
    }
    match system::launch_new_window(argument.as_deref(), &options) {
        Ok(pid) => log_info!("새 창 프로세스 시작 (pid {pid})"),
        Err(error) => log_warn!("새 창을 열지 못했습니다: {error}"),
    }
}

// ---- 첫 프레임 뒤 · 알림 (N20, LC-19 · 22 · 23) ----

/// 첫 프레임 뒤 지연 단계 (LC-08 확장): 드라이브 종류 1회, 표시 옵션 읽기, 셸 변경 알림 등록.
fn input_after_first_frame(inner: &Inner) {
    dispatch(inner, Command::RefreshDriveKinds);
    read_display_options_now(inner);
    match LocationWatcher::register(inner.hwnd.get()) {
        Ok(watcher) => inner.input.borrow_mut().watcher = Some(watcher),
        Err(error) => log_warn!("위치 감시를 시작하지 못했습니다 (LC-19): {error}"),
    }
}

/// 표시 옵션 다시 읽기 예약 (`WM_SETTINGCHANGE` 100ms 묶음).
fn schedule_display_read(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 1회용 묶음 타이머 (같은 번호 = 다시 시작).
    unsafe {
        SetTimer(
            Some(hwnd),
            TIMER_SETTINGS_BATCH,
            SETTINGS_CHANGE_BATCH_MS,
            None,
        )
    };
}

/// 표시 옵션 읽기 (UI 스레드 짧은 호출) → 바뀌었으면 `DisplayOptionsChanged` (BR-N-26).
fn read_display_options_now(inner: &Inner) {
    let read = display::read_display_options();
    let options = DisplayOptions {
        show_hidden: read.show_hidden,
        show_extensions: read.show_extensions,
        show_protected_os: read.show_protected_os,
    };
    if inner.state.borrow().display != options {
        tab_cache::mark_stale(inner);
        dispatch(inner, Command::DisplayOptionsChanged(options));
    }
}

/// `WM_DEVICECHANGE`: 볼륨 도착 · 제거 → 500ms 묶음 → 드라이브 종류 다시 조회 (LC-22), 제거된 볼륨 위의
/// pane = 위치 확인 (보조 계기, LC-19).
fn on_device_change(inner: &Inner, wparam: WPARAM, lparam: LPARAM) {
    let event = wparam.0 as u32;
    if (event != DBT_DEVICEARRIVAL && event != DBT_DEVICEREMOVECOMPLETE) || lparam.0 == 0 {
        return;
    }
    // SAFETY: 이 두 알림의 lparam 은 처리 동안 유효한 DEV_BROADCAST_HDR 포인터.
    let header = unsafe { &*(lparam.0 as *const DEV_BROADCAST_HDR) };
    if header.dbch_devicetype != DBT_DEVTYP_VOLUME {
        return;
    }
    if event == DBT_DEVICEREMOVECOMPLETE {
        // SAFETY: 장치 종류가 볼륨이면 같은 포인터가 DEV_BROADCAST_VOLUME 이다.
        let volume = unsafe { &*(lparam.0 as *const DEV_BROADCAST_VOLUME) };
        inner.input.borrow_mut().removed_drives |= volume.dbcv_unitmask;
    }
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 1회용 묶음 타이머 (같은 번호 = 다시 시작).
    unsafe { SetTimer(Some(hwnd), TIMER_DEVICE_BATCH, DEVICE_CHANGE_BATCH_MS, None) };
}

/// 이름 검색 결과를 보일 수 있는 보기 (숨은 탭 포함: 돌아왔을 때도 목록이 맞아야 한다).
fn results_views(inner: &Inner) -> Vec<Rc<ExplorerHost>> {
    let mut views = inner.browsers();
    views.extend(tab_cache::hosts(inner));
    views
}

/// 결과 화면에 새로 생긴 경로가 있으면 보조 스레드에서 검색 조건으로 확인한다.
fn check_results(inner: &Inner, browser: &ExplorerHost) {
    /// 확인이 어떻게 끝나도 (패닉 · 스레드 만들기 실패 포함) 끝을 알린다: 빠지면 다음 확인을 시작하지 못한다.
    struct Finish(Sender, u64);
    impl Drop for Finish {
        fn drop(&mut self) {
            self.0.send(UiEvent::ResultsChecked {
                id: self.1,
                items: Vec::new(),
                last: true,
            });
        }
    }
    let Some(check) = browser.next_check() else {
        return;
    };
    let finish = Finish(inner.sender.clone(), check.id);
    spawn_helper("winder-results-check", move || {
        let hidden = display::read_display_options().show_hidden;
        let checked = check_names(&check.spec, hidden, &check.made, &check.cancel, |items| {
            finish.0.send(UiEvent::ResultsChecked {
                id: check.id,
                items,
                last: false,
            });
        });
        if let Err(error) = checked {
            log_debug!("검색 결과 변경 확인 실패: {error}");
        }
    });
}

fn on_results_checked(inner: &Inner, id: u64, items: &[ItemId], last: bool) {
    let views = results_views(inner);
    let Some(browser) = views.iter().find(|b| b.checked(id, items, last)) else {
        return;
    };
    if last {
        check_results(inner, browser);
    }
    refresh_status(inner);
}

/// 검색 범위 안의 항목 변경 알림 1건: 없어진 항목은 목록에서 빼고 생긴 항목은 확인해서 더한다.
fn on_results_change(inner: &Inner, wparam: WPARAM, lparam: LPARAM) {
    let Some(change) = ResultsWatch::read(wparam, lparam) else {
        return;
    };
    let mut changed = false;
    for browser in results_views(inner) {
        changed |= browser.update_results(&change);
        check_results(inner, &browser);
    }
    if changed {
        refresh_status(inner);
    }
}

/// 셸 변경 알림 1건: PIDL 을 복사해 쌓고 500ms 묶음 시작 (첫 알림부터 500ms).
fn on_shell_change(inner: &Inner, wparam: WPARAM, lparam: LPARAM) {
    let Some(event) = LocationWatcher::read(wparam, lparam) else {
        return;
    };
    let start = {
        let mut input = inner.input.borrow_mut();
        input.changes.push(event);
        !std::mem::replace(&mut input.watch_pending, true)
    };
    if start {
        let hwnd = inner.hwnd.get();
        // SAFETY: 우리 주 창의 1회용 묶음 타이머.
        unsafe { SetTimer(Some(hwnd), TIMER_WATCH_BATCH, CHANGE_NOTIFY_BATCH_MS, None) };
    }
}

fn is_input_timer(id: usize) -> bool {
    matches!(
        id,
        TIMER_WATCH_BATCH | TIMER_DEVICE_BATCH | TIMER_SETTINGS_BATCH
    )
}

fn on_input_timer(inner: &Inner, id: usize) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 1회용 묶음 타이머를 끈다.
    let _ = unsafe { KillTimer(Some(hwnd), id) };
    match id {
        TIMER_WATCH_BATCH => apply_location_changes(inner),
        TIMER_DEVICE_BATCH => {
            dispatch(inner, Command::RefreshDriveKinds);
            let removed = std::mem::take(&mut inner.input.borrow_mut().removed_drives);
            if removed != 0 {
                check_removed_drives(inner, removed);
            }
        }
        TIMER_SETTINGS_BATCH => read_display_options_now(inner),
        _ => {}
    }
}

/// 묶음 판정 (LC-19): pane 마다 사라짐이 하나라도 있으면 `LocationVanished`, 아니면 마지막 이름 변경을
/// `LocationRenamed`. 이름 변경의 새 위치가 휴지통 안이면 사라짐 (core `location_change`).
fn apply_location_changes(inner: &Inner) {
    let events = {
        let mut input = inner.input.borrow_mut();
        input.watch_pending = false;
        std::mem::take(&mut input.changes)
    };
    if events.is_empty() {
        return;
    }
    let panes: Vec<(PaneId, ItemId)> = inner
        .state
        .borrow()
        .panes
        .iter()
        .filter_map(|p| p.location.item_id().map(|id| (p.id, id.clone())))
        .collect();
    let in_recycle_bin = |id: &ItemId| {
        Pidl::from_item_id(id)
            .and_then(|pidl| pidl.parsing_name())
            .is_ok_and(|name| is_recycle_bin_path(&name))
    };
    let judge = |location: &ItemId| {
        let mut outcome = None;
        for event in &events {
            match location_change(location, event, in_recycle_bin) {
                Some(LocationChange::Vanished) => return Some(LocationChange::Vanished),
                Some(renamed) => outcome = Some(renamed),
                None => {}
            }
        }
        outcome
    };
    // 숨은 탭: 돌아왔을 때 처리하게 적어만 둔다.
    for (tab, pane, location) in tab_cache::hidden_locations(inner) {
        let change = match judge(&location) {
            Some(LocationChange::Vanished) => tab_cache::Change::Vanished,
            Some(LocationChange::Renamed(id)) => tab_cache::Change::Renamed(id),
            None => continue,
        };
        tab_cache::note_change(inner, tab, pane, change);
    }
    for (pane, location) in panes {
        match judge(&location) {
            Some(LocationChange::Vanished) => {
                log_info!("위치 감시: pane {} 위치가 사라졌을 수 있음 (LC-19)", pane.0);
                dispatch(inner, Command::LocationVanished(pane));
            }
            Some(LocationChange::Renamed(id)) => {
                let name = display_name(&id);
                log_info!("위치 감시: pane {} 위치 이름 바뀜 (LC-19)", pane.0);
                dispatch(
                    inner,
                    Command::LocationRenamed(pane, Location::Item { id, name }),
                );
            }
            None => {}
        }
    }
}

/// 제거된 볼륨 문자 위의 pane (위치 표시의 편집 문자열 드라이브 문자) → `LocationVanished`.
fn check_removed_drives(inner: &Inner, removed: u32) {
    let on_removed = |p: &&winder_core::state::PaneModel| {
        p.address
            .description_for(&p.location)
            .and_then(|d| drive_letter(&d.edit_text))
            .map(|letter| u32::from(letter.to_ascii_uppercase()))
            .and_then(|code| code.checked_sub(u32::from('A')))
            .is_some_and(|bit| bit < 26 && removed & (1 << bit) != 0)
    };
    let (affected, hidden) = {
        let state = inner.state.borrow();
        let affected: Vec<PaneId> = state
            .panes
            .iter()
            .filter(on_removed)
            .map(|p| p.id)
            .collect();
        let hidden: Vec<_> = state
            .tabs
            .slots
            .iter()
            .flatten()
            .flat_map(|t| t.panes.iter().filter(on_removed).map(|p| (t.key, p.id)))
            .collect();
        (affected, hidden)
    };
    for (tab, pane) in hidden {
        tab_cache::note_change(inner, tab, pane, tab_cache::Change::Vanished);
    }
    for pane in affected {
        dispatch(inner, Command::LocationVanished(pane));
    }
}

/// 창을 닫는 정리: 묶음 타이머 · 셸 변경 알림 등록 해제.
fn input_teardown(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    unsafe {
        for id in [TIMER_WATCH_BATCH, TIMER_DEVICE_BATCH, TIMER_SETTINGS_BATCH] {
            let _ = KillTimer(Some(hwnd), id);
        }
    }
    if let Ok(mut input) = inner.input.try_borrow_mut() {
        input.watcher = None;
        input.changes.clear();
    }
}

// ---------- U3 (계획 Step O12): 파일 조작 · Winder 화면 셸 연결 · 조작 측정 연결 줄 ----------
//
// 트랙 C1 (`app/ops.rs`) · C2 (`app/shell_ui.rs`) · D (`app/ops_measure.rs`) 가 이 파일을 고치지 않게 연결 줄을
// 모두 여기와 위 U1 · U2 함수의 한 줄 호출에 모은다 (`create_inner` · `process` ·
// `pre_translate` · `after_first_frame` · `main_message` · `on_timer` · `on_toolbar_command` · `handle_event` ·
// `dispatch` · `execute` · `render` · `publish_snapshot` · `refresh_status` · `teardown` · `focus_area` ·
// `run_key_action`). 이 절에서 직접 하는 것은 설계 선택이 없는 연결뿐이다: 닫는 중 시간 확인 타이머 (LC-26),
// 셸 참조 수 알림 → 명령, 클립보드 알림 오류 경계, 화면 종류 판정.

/// 번역 전 처리 (키 메시지만): Winder 화면 (C2) → 파일 조작 화면 (C1). `true` = 처리함.
fn u3_pre_translate(inner: &Inner, msg: &MSG) -> bool {
    shell_ui::pre_translate(inner, msg) || ops::pre_translate(inner, msg)
}

/// 첫 프레임 뒤 지연 단계 (LC-08 확장): 프로세스 참조 · 클립보드 변경 알림 등록 (C1, LC-26 · 27), 드롭 대상 등록
/// (C2, LC-28).
fn u3_after_first_frame(inner: &Inner) {
    ops::after_first_frame(inner);
    shell_ui::after_first_frame(inner);
}

/// `WM_CLIPBOARDUPDATE` (LC-27): 오류 경계 (패닉 = 이 알림만 실패, 프로세스 유지, LC-05 · NFR-08) 안에서 C1
/// 처리, 처리 시간 = 측정 지점 `clip_notify` (LC-33).
fn on_clipboard_update(inner: &Inner) {
    let started = Instant::now();
    let _ = boundary::catch_panic("클립보드 변경 알림", || {
        ops_measure::fault(OpsFault::ClipboardNotify);
        ops::on_clipboard_update(inner);
    });
    ops_measure::span(OpsSpan::ClipNotify, started);
}

/// `WM_APP_REFS` (LC-26, BR-O-38): 알림 값 대신 지금 값을 읽어 `ShellRefsChanged` (같은 값이면 생략).
fn on_shell_refs(inner: &Inner) {
    let refs = keepalive::shell_refs();
    if inner.state.borrow().ops.shell_refs != refs {
        dispatch(inner, Command::ShellRefsChanged(refs));
    }
}

/// pane 이 지금 보이는 화면 (효과를 받을 화면, BR-O-41): 기본 보기 · 칼럼뷰 창.
fn pane_surface(inner: &Inner, pane: PaneId) -> Surface {
    let default_hidden = inner
        .panes
        .borrow()
        .iter()
        .find(|p| p.id == pane)
        .is_some_and(|p| p.default_hidden);
    // U4: 기본 보기를 숨긴 pane = 칼럼뷰 창 (`shell_ui` 가 받음).
    if default_hidden {
        Surface::Column
    } else {
        Surface::DefaultView
    }
}

fn close_check_timer(check: CloseCheck) -> usize {
    match check {
        CloseCheck::ExitConfirm => TIMER_CLOSE_EXIT_CONFIRM,
        CloseCheck::RefWarn => TIMER_CLOSE_REF_WARN,
    }
}

fn is_close_check_timer(id: usize) -> bool {
    id == TIMER_CLOSE_EXIT_CONFIRM || id == TIMER_CLOSE_REF_WARN
}

/// `Effect::ScheduleCloseCheck` (LC-26): 종류마다 1회용 타이머 1개, 같은 종류를 다시 예약하면 새로 시작 (이전
/// 예약 대체).
fn schedule_close_check(inner: &Inner, check: CloseCheck, delay: Duration) {
    let hwnd = inner.hwnd.get();
    let ms = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: 우리 주 창의 1회용 타이머 (같은 번호 = 다시 시작).
    unsafe { SetTimer(Some(hwnd), close_check_timer(check), ms, None) };
}

/// 닫는 중 시간 확인 타이머 만료 → `CloseCheckDue`. 셸 참조만 30분 남았다는 판정이 처음 나면 Warn 1회
/// (BR-O-38, `reduce` 는 기록하지 않음).
fn on_close_check_timer(inner: &Inner, id: usize) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 1회용 타이머를 끈다.
    let _ = unsafe { KillTimer(Some(hwnd), id) };
    let check = if id == TIMER_CLOSE_EXIT_CONFIRM {
        CloseCheck::ExitConfirm
    } else {
        CloseCheck::RefWarn
    };
    let warned = inner.state.borrow().shell_ref_warned();
    dispatch(inner, Command::CloseCheckDue(check));
    let (now_warned, refs) = {
        let state = inner.state.borrow();
        (state.shell_ref_warned(), state.ops.shell_refs)
    };
    if !warned && now_warned {
        log_warn!(
            "창을 닫은 뒤 셸 참조 {refs}개만 30분 넘게 남아 프로세스를 유지하고 있습니다 (BR-O-38, LC-26)"
        );
    }
}

/// 창을 닫는 정리 (셸 컨트롤 해제 전, 주 창 자식 창은 아직 있음): 닫는 중 타이머, 드롭 대상 · 숨긴 기본 보기
/// (C2), 클립보드 확정 · 알림 해제 · 프로세스 참조 해제 (C1), 측정 (D).
fn u3_teardown(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_CLOSE_EXIT_CONFIRM);
        let _ = KillTimer(Some(hwnd), TIMER_CLOSE_REF_WARN);
    }
    shell_ui::teardown(inner);
    ops::teardown(inner);
    ops_measure::teardown(inner);
}

// ---------- U4 (계획 Step C12): 칼럼뷰 · 미리보기 · 오른쪽 패널 · 칼럼뷰 측정 연결 줄 ----------
//
// 트랙 UC (`app/column_ui.rs`) · UP (`app/preview_ui.rs` · `win/preview_host.rs`) · D (`app/column_measure.rs`) 가
// 이 파일을 고치지 않게 연결 줄을 모두 여기와 위 U1 ~ U3 함수의 한 줄 호출에 모은다 (`register_classes` ·
// `create_inner` · `pre_translate` · `main_message` · `on_timer` · `handle_event` · `dispatch` · `execute` · `render`
// · `render_once` · `publish_snapshot` · `refresh_status` · `computed_layout` · `layout` · `stop_contains` ·
// `focus_content` · `pane_surface` · `show_command_menu` · `teardown`). 이 절에서 직접 하는 것은 설계 선택이 없는
// 연결뿐이다: 그래픽 장치 준비 함수 넣기 · 빼기, 기본 보기 숨김 · 보임 (+ 포커스 따라가기), 미리보기 머묾 · 시간
// 감시 타이머 (core-summary 2절 "효과 실행 쪽 약속"), U4 타이머 정리.

/// U4 미리보기 타이머 대상 (UI 스레드 전용).
#[derive(Debug, Default)]
struct U4Timers {
    /// 머묾 대기 (자리, 대상): `SchedulePreview` → [`PREVIEW_SETTLE`] → `PreviewSettled`.
    settle: Option<(PreviewSlot, ItemId)>,
    /// 처리기 시간 감시 (자리, 대상): `LoadPreview` → [`PREVIEW_TIMEOUT`] → [`PREVIEW_CANCEL_GRACE`] 마다
    /// `PreviewTimer` (처리기 단계가 그 대상 `Loading` 인 동안만).
    watch: Option<(PreviewSlot, ItemId)>,
}

/// 주 창 만들기 끝: 그래픽 장치 준비 함수 (UC, LC-37) 를 셸 실행기에 넣는다 (칼럼뷰 첫 필요 시 작업 스레드에서
/// 불림).
fn u4_install(inner: &Inner) {
    if let Some(handler) = &inner.shell_tasks {
        handler.set_graphics_preparer(column_ui::graphics_preparer(inner));
    }
}

/// `Effect::ShowDefaultView(pane, show)` (흐름 1 · BR-C-52): pane 의 기본 보기 숨김 표시 → 칼럼뷰 창 (UC) → 배치.
/// 포커스가 그 pane 내용 (기본 보기 · 칼럼뷰 창) 에 있었으면 보이게 된 쪽으로 옮긴다 (검색창 등 다른 곳의 포커스는
/// 그대로).
fn show_default_view(inner: &Inner, pane: PaneId, show: bool) {
    // SAFETY: 이 스레드의 포커스 창 조회.
    let focused = unsafe { GetFocus() };
    let had_focus = stop_contains(inner, Stop::Content(pane), focused);
    if let Some(p) = inner.panes.borrow_mut().iter_mut().find(|p| p.id == pane) {
        p.default_hidden = !show;
    }
    column_ui::show_default_view(inner, pane, show);
    layout(inner);
    if had_focus {
        focus_content(inner, pane);
    }
}

/// `WM_*BUTTON*` · `WM_MOUSEMOVE` lparam 의 클라이언트 x (부호 있음).
fn x_of(lparam: LPARAM) -> i32 {
    i32::from((lparam.0 & 0xFFFF) as u16 as i16)
}

/// 같은 lparam 의 y.
fn y_of(lparam: LPARAM) -> i32 {
    i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16)
}

fn timer_ms(delay: Duration) -> u32 {
    u32::try_from(delay.as_millis()).unwrap_or(u32::MAX)
}

/// `Effect::SchedulePreview(slot, item)`: 창당 머묾 타이머 1개 (새 예약 = 이전 예약 대체).
fn schedule_preview(inner: &Inner, slot: PreviewSlot, item: ItemId) {
    inner.u4.borrow_mut().settle = Some((slot, item));
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 1회용 타이머 (같은 번호 = 다시 시작).
    unsafe {
        SetTimer(
            Some(hwnd),
            TIMER_PREVIEW_SETTLE,
            timer_ms(PREVIEW_SETTLE),
            None,
        )
    };
}

/// 처리기 시간 감시 첫 틱 여유 (D-U4-03).
const PREVIEW_WATCH_MARGIN: Duration = Duration::from_millis(50);

/// `Effect::LoadPreview(slot, item)`: 처리기 로딩 (UP) → 시간 감시 시작. 시작 시각 `PreviewTimer(now)` 는 효과
/// 실행 중이라 명령 대기열 뒤에 넣는다 (`dispatch` 반복이 이어서 처리, `PreviewWatch.started_at`).
fn load_preview(inner: &Inner, slot: PreviewSlot, item: ItemId) {
    preview_ui::load(inner, slot, &item);
    inner.u4.borrow_mut().watch = Some((slot, item.clone()));
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 시간 감시 타이머 (같은 번호 = 다시 시작). 첫 틱 = 5 s + 여유: 타이머 해상도
    // (약 16 ms) 로 시작 시각 기록보다 일찍 울리면 "5 s 전" 으로 판정돼 다음 틱 (6 s) 으로 밀린다 (D-U4-03).
    unsafe {
        SetTimer(
            Some(hwnd),
            TIMER_PREVIEW_WATCH,
            timer_ms(PREVIEW_TIMEOUT + PREVIEW_WATCH_MARGIN),
            None,
        )
    };
    inner
        .queue
        .borrow_mut()
        .push_back(Command::PreviewTimer(slot, item, Instant::now()));
}

/// `Effect::UnloadPreview(slot)`: 그 자리의 머묾 · 시간 감시 타이머를 멈추고 처리기 해제 (UP).
fn unload_preview(inner: &Inner, slot: PreviewSlot) {
    let (settle, watch) = {
        let mut timers = inner.u4.borrow_mut();
        let settle = timers.settle.as_ref().is_some_and(|(s, _)| *s == slot);
        let watch = timers.watch.as_ref().is_some_and(|(s, _)| *s == slot);
        if settle {
            timers.settle = None;
        }
        if watch {
            timers.watch = None;
        }
        (settle, watch)
    };
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    unsafe {
        if settle {
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_SETTLE);
        }
        if watch {
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_WATCH);
        }
    }
    preview_ui::unload(inner, slot);
}

fn is_u4_timer(id: usize) -> bool {
    matches!(
        id,
        TIMER_PREVIEW_SETTLE | TIMER_PREVIEW_WATCH | TIMER_COLUMN_RESCAN
    )
}

fn on_u4_timer(inner: &Inner, id: usize) {
    let hwnd = inner.hwnd.get();
    match id {
        TIMER_PREVIEW_SETTLE => {
            // SAFETY: 우리 주 창의 1회용 머묾 타이머를 끈다.
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_PREVIEW_SETTLE) };
            let settle = inner.u4.borrow_mut().settle.take();
            if let Some((slot, item)) = settle {
                dispatch(inner, Command::PreviewSettled(slot, item));
            }
        }
        TIMER_PREVIEW_WATCH => on_preview_watch(inner),
        TIMER_COLUMN_RESCAN => column_ui::on_rescan_timer(inner),
        _ => {}
    }
}

/// 처리기 시간 감시 틱 (LC-40): 그 대상이 아직 `Loading` 이면 호스트 틱 (UP) 뒤 `PreviewTimer(now)` 를 보내고 1 s
/// 뒤 다시, 아니면 (표시 · 실패 · 해제 · 다른 대상) 멈춘다. 판정 (취소 · 버림 · 끔) 은 core `preview_watch`.
fn on_preview_watch(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    let watch = inner.u4.borrow().watch.clone();
    // 로딩 중, 또는 시간 초과 실패를 표시하고 취소한 호출의 버림 판정 대기 중 (D-U4-03).
    let loading = watch.as_ref().is_some_and(|(_, item)| {
        let state = inner.state.borrow();
        match &state.preview.phase {
            PreviewPhase::Loading(current) => current == item,
            PreviewPhase::Failed(current, _) => {
                current == item && state.preview.watch.as_ref().is_some_and(|w| w.cancel_sent)
            }
            _ => false,
        }
    });
    let Some((slot, item)) = watch.filter(|_| loading) else {
        inner.u4.borrow_mut().watch = None;
        // SAFETY: 우리 주 창의 시간 감시 타이머를 끈다.
        let _ = unsafe { KillTimer(Some(hwnd), TIMER_PREVIEW_WATCH) };
        return;
    };
    // SAFETY: 우리 주 창의 시간 감시 타이머 (같은 번호 = 다시 시작, 다음 틱 = 1 s 뒤).
    unsafe {
        SetTimer(
            Some(hwnd),
            TIMER_PREVIEW_WATCH,
            timer_ms(PREVIEW_CANCEL_GRACE),
            None,
        )
    };
    let now = Instant::now();
    preview_host::on_timer(inner, now);
    dispatch(inner, Command::PreviewTimer(slot, item, now));
}

/// 창을 닫는 정리 (U3 정리 · 셸 컨트롤 해제 전, 주 창 자식 창은 아직 있음): U4 타이머, 그래픽 장치 준비 함수
/// 빼기, 칼럼뷰 (UC) · 오른쪽 패널 (UP) · 미리보기 스레드 (UP, 기다리지 않음) · 측정 (D).
fn u4_teardown(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머를 끈다 (없는 타이머면 실패를 무시).
    unsafe {
        for id in [
            TIMER_PREVIEW_SETTLE,
            TIMER_PREVIEW_WATCH,
            TIMER_COLUMN_RESCAN,
        ] {
            let _ = KillTimer(Some(hwnd), id);
        }
    }
    if let Some(handler) = &inner.shell_tasks {
        handler.set_graphics_preparer(None);
    }
    column_ui::teardown(inner);
    preview_ui::teardown(inner);
    preview_host::teardown(inner);
    column_measure::teardown(inner);
}

/// 기본 보기의 목록 자체만 허용한다. 행 · 머리글 · 접근성 조회 실패는 셸로 보낸다.
fn list_background(msg: &MSG) -> bool {
    use windows::Win32::{
        System::Variant::{VARIANT, VariantToInt32},
        UI::Accessibility::{AccessibleObjectFromPoint, ROLE_SYSTEM_LIST},
    };
    let mut obj = None;
    let mut child = VARIANT::default();
    // SAFETY: 메시지의 화면 좌표와 초기화된 지역 출력 인자. COM 객체와 VARIANT는 이 블록 뒤 해제.
    unsafe {
        if AccessibleObjectFromPoint(msg.pt, &mut obj, &mut child).is_err() {
            return false;
        }
        obj.and_then(|a| a.get_accRole(&child).ok())
            .and_then(|role| VariantToInt32(&role).ok())
            == Some(ROLE_SYSTEM_LIST as i32)
    }
}
