//! Main window of the spike: class, state, layout, test menu, timers, message loop.
//!
//! State lives in a thread-local RefCell. Rule: never call Win32 / COM while the state is borrowed
//! (calls such as SetRect or SendMessage re-enter the window procedure); copy or clone what is
//! needed out of the state first. A re-entrant borrow panics, is caught in wndproc and logged.

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::{COLORREF, FALSE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmFlush,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_BTNFACE, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetSysColor, InvalidateRect,
    PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, SB_SETPARTS, SB_SETTEXTW, SBARS_SIZEGRIP,
    STATUSCLASSNAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::{
    FOLDERID_ComputerFolder, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, IExplorerBrowser,
    IExplorerBrowserEvents, INameSpaceTreeControl, INameSpaceTreeControlEvents,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, DrawMenuBar, GetClientRect, GetMessageW, GetWindowRect, HMENU, IDC_ARROW,
    GetQueueStatus, IsChild, IsWindow, KillTimer, LoadCursorW, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, MoveWindow,
    PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, QS_PAINT, RegisterClassExW, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER,
    SendMessageW, SetMenu, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, WA_INACTIVE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_KEYFIRST, WM_KEYLAST,
    WM_PAINT, WM_QUIT, WM_SETFOCUS, WM_SETHOTKEY, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    WM_TIMER, GetForegroundWindow, SC_HOTKEY, WM_SYSCOMMAND,
    WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{BOOL, ComObject, Error, HSTRING, PCWSTR, Result, w};

use crate::checks::{self, Snapshot, Timings};
use crate::events::{BrowserEvents, TreeEvents, WM_APP_NAV_COMPLETE, WM_APP_TREE_SELECTED};
use crate::record::{self, verdict};
use crate::{host, hotkey, menu, s3, s4, s5, s6, sys};

const CLASS_NAME: PCWSTR = w!("Winder.TvSpike");
const TREE_WIDTH_DIP: i32 = 260;
/// Light background behind the panes (spike constant; the product takes colors from Palette).
const BACKGROUND: COLORREF = COLORREF(0x00F3_F3F3);

const IDC_STATUS: usize = 100;
const IDM_S1: u16 = 1001;
const IDM_CAPTURE: u16 = 1002;
const IDM_S3: u16 = 1003;
const IDM_EXIT: u16 = 1099;

const TIMER_READY: usize = 1;
const TIMER_STATUS: usize = 2;
const TIMER_AUTO: usize = 3;
// 4 = menu::TIMER_MENU_CAPTURE
const TIMER_MEASURE: usize = 5;
/// --hotkey-child: safety close if the S2b controller never closes this window.
const TIMER_HOLD: usize = 6;
const HOLD_MS: u32 = 90_000;
/// --measure startup: after ready, wait at most this long for the items to be painted.
const CONTENT_FRAME_WAIT_MS: f64 = 1_000.0;
/// --measure quad: memory is read this long after all four views show items.
const QUAD_SETTLE_MS: u32 = 10_000;
const READY_POLL_MS: u32 = 10;
const READY_TIMEOUT_MS: f64 = 15_000.0;
const AUTO_SETTLE_MS: u32 = 1_500;

const WM_APP_CREATE_HOSTS: u32 = WM_APP + 1;

/// `--auto s1` exit code until the checks have run (window closed early, or a panic in the checks).
const EXIT_NOT_RUN: i32 = 4;

/// S4 measurement runs (`--measure ...`): each appends one CSV line (s4.rs) and exits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// Startup timing: record once the items are painted after ready.
    Startup,
    /// One pane: record memory after this many seconds of idle time once ready.
    Idle(u32),
    /// Four default views at once (2 x 2, no tree): record memory 10 s after all show items.
    Quad,
}

impl Measure {
    pub fn name(self) -> String {
        match self {
            Measure::Startup => "startup".into(),
            Measure::Idle(s) => format!("idle{s}"),
            Measure::Quad => "quad".into(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    /// `--auto s1`: run the S1 checks after the view is ready, record, exit.
    pub auto_s1: bool,
    /// `--auto s3`: run the S3 tests (TV-01, TV-03) after the view is ready, record, exit.
    pub auto_s3: bool,
    /// `--auto s5`: run the S5 tests (TV-06 recycle / restore / undo), record, exit.
    pub auto_s5: bool,
    /// `--auto s6`: run the S6 tests (TV-07 unresponsive network path), record, exit.
    pub auto_s6: bool,
    /// `--deferred`: create view and tree after the first frame (S4 comparison).
    pub deferred: bool,
    /// `--measure startup|idle60|quad` (S4).
    pub measure: Option<Measure>,
    /// `--tag <name>`: groups S4 CSV lines of one batch.
    pub tag: &'static str,
    /// `--start <path>`: the default view starts in this folder instead of This PC (S4, NFR-04).
    pub start: &'static str,
    /// `--hotkey-child default|swallow` (S2b): started by a Start-menu shortcut key; Some(true) =
    /// swallow WM_SETHOTKEY instead of passing it to DefWindowProc.
    pub hotkey_child: Option<bool>,
}

impl Options {
    pub fn parse(args: &[String]) -> Self {
        let mut o = Self::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--auto" if args.get(i + 1).map(String::as_str) == Some("s1") => {
                    o.auto_s1 = true;
                    i += 1;
                }
                "--auto" if args.get(i + 1).map(String::as_str) == Some("s3") => {
                    o.auto_s3 = true;
                    i += 1;
                }
                "--auto" if args.get(i + 1).map(String::as_str) == Some("s5") => {
                    o.auto_s5 = true;
                    i += 1;
                }
                "--auto" if args.get(i + 1).map(String::as_str) == Some("s6") => {
                    o.auto_s6 = true;
                    i += 1;
                }
                "--deferred" => o.deferred = true,
                "--measure" if i + 1 < args.len() => {
                    o.measure = match args[i + 1].as_str() {
                        "startup" => Some(Measure::Startup),
                        "idle60" => Some(Measure::Idle(60)),
                        "quad" => Some(Measure::Quad),
                        other => {
                            record::log(format_args!("unknown --measure ignored: {other}"));
                            None
                        }
                    };
                    i += 1;
                }
                "--hotkey-child" if i + 1 < args.len() => {
                    o.hotkey_child = match args[i + 1].as_str() {
                        "default" => Some(false),
                        "swallow" => Some(true),
                        other => {
                            record::log(format_args!("unknown --hotkey-child ignored: {other}"));
                            None
                        }
                    };
                    i += 1;
                }
                "--start" if i + 1 < args.len() => {
                    o.start = Box::leak(args[i + 1].clone().into_boxed_str());
                    i += 1;
                }
                "--tag" if i + 1 < args.len() => {
                    // Lives for the whole process (spike): leaking keeps Options Copy.
                    o.tag = Box::leak(args[i + 1].clone().into_boxed_str());
                    i += 1;
                }
                other => record::log(format_args!("unknown argument ignored: {other}")),
            }
            i += 1;
        }
        o
    }
}

#[derive(Default)]
struct State {
    opts: Options,
    hwnd: HWND,
    status: HWND,
    tree_hwnd: HWND,
    eb: Option<IExplorerBrowser>,
    eb_cookie: u32,
    nstc: Option<INameSpaceTreeControl>,
    tree_cookie: u32,
    browser_events: Option<ComObject<BrowserEvents>>,
    tree_events: Option<ComObject<TreeEvents>>,
    /// --measure quad: the three views besides `eb` (browser, Advise cookie).
    extra: Vec<(IExplorerBrowser, u32)>,
    t: Timings,
    /// Hosts exist and ready is not decided yet: poll after every message and on TIMER_READY.
    polling: bool,
    /// finish_ready has run (items seen, or timed out).
    ready_done: bool,
    painted: bool,
    dwm_backdrop: Option<bool>,
    dwm_light: Option<bool>,
    keys_forwarded: u32,
    last_focus: HWND,
    exit_code: i32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn scale(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

fn loword(v: usize) -> u16 {
    (v & 0xFFFF) as u16
}

/// Runs the window until it closes. Returns the process exit code.
pub fn run(opts: Options, t_main: u64) -> Result<i32> {
    // OLE (not only COM): the hosted view needs it for drag and drop and the clipboard.
    unsafe { OleInitialize(None)? };
    let result = run_window(opts, t_main);
    release_hosts(); // no-op when WM_DESTROY already did it
    unsafe { OleUninitialize() };
    result
}

fn run_window(opts: Options, t_main: u64) -> Result<i32> {
    with(|s| {
        s.opts = opts;
        s.t.created = sys::process_created_filetime();
        s.t.main = t_main;
        if opts.auto_s1 || opts.auto_s3 || opts.auto_s5 || opts.auto_s6 || opts.measure.is_some() {
            s.exit_code = EXIT_NOT_RUN; // only an auto run that finished sets 0 or 1 (review COM-2)
        }
    });
    if let Some(swallow) = opts.hotkey_child {
        hotkey::log_child_start(swallow);
    }
    let hwnd = unsafe {
        let icc = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
        let _ = InitCommonControlsEx(&icc);
        let hinstance: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            w!("tv-spike - Winder Phase S"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1200,
            760,
            None,
            None,
            Some(hinstance),
            None,
        )?;
        with(|s| {
            s.hwnd = hwnd;
            s.t.window = sys::now_filetime();
        });
        let dpi = GetDpiForWindow(hwnd);
        let _ = SetWindowPos(hwnd, None, 0, 0, scale(1200, dpi), scale(760, dpi), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        build_menu(hwnd)?;
        apply_dwm(hwnd);
        let status = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            STATUSCLASSNAMEW,
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SBARS_SIZEGRIP),
            0,
            0,
            0,
            0,
            Some(hwnd),
            Some(HMENU(IDC_STATUS as *mut c_void)),
            Some(hinstance),
            None,
        )?;
        with(|s| s.status = status);
        hwnd
    };
    record::log("window created");
    if !opts.deferred {
        create_hosts(hwnd);
    }
    layout(hwnd);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
        if opts.deferred {
            PostMessageW(Some(hwnd), WM_APP_CREATE_HOSTS, WPARAM(0), LPARAM(0))?;
        }
        // Fallback sampling and the timeout; the main sampling is after every message (message_loop).
        if !with(|s| s.ready_done) {
            SetTimer(Some(hwnd), TIMER_READY, READY_POLL_MS, None);
        }
        SetTimer(Some(hwnd), TIMER_STATUS, 1000, None);
    }
    message_loop();
    Ok(with(|s| s.exit_code))
}

fn build_menu(hwnd: HWND) -> Result<()> {
    unsafe {
        let bar = CreateMenu()?;
        let test = CreatePopupMenu()?;
        AppendMenuW(test, MF_STRING, IDM_S1 as usize, w!("S1 상태 기록(&1)"))?;
        AppendMenuW(test, MF_STRING, IDM_S3 as usize, w!("S3 시험 실행(&3)"))?;
        AppendMenuW(test, MF_STRING, IDM_CAPTURE as usize, w!("창 캡처(&C)"))?;
        AppendMenuW(test, MF_SEPARATOR, 0, PCWSTR::null())?;
        AppendMenuW(test, MF_STRING, IDM_EXIT as usize, w!("끝내기(&X)"))?;
        AppendMenuW(bar, MF_POPUP, test.0 as usize, w!("시험(&T)"))?;
        SetMenu(hwnd, Some(bar))?;
        DrawMenuBar(hwnd)?;
    }
    Ok(())
}

/// Mica behind the frame (shows only where nothing opaque is painted) and an explicitly light title bar.
fn apply_dwm(hwnd: HWND) {
    let (backdrop_ok, light_ok) = unsafe {
        let backdrop: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW;
        let r1 = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const DWM_SYSTEMBACKDROP_TYPE as *const c_void,
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        let dark: BOOL = FALSE; // 4-byte BOOL, not a Rust bool
        let r2 = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const BOOL as *const c_void,
            size_of::<BOOL>() as u32,
        );
        (r1.is_ok(), r2.is_ok())
    };
    with(|s| {
        s.dwm_backdrop = Some(backdrop_ok);
        s.dwm_light = Some(light_ok);
    });
}

fn is_quad() -> bool {
    with(|s| s.opts.measure == Some(Measure::Quad))
}

/// --measure quad: four views (This PC, Desktop, Documents, Downloads) in a 2 x 2 grid, no tree.
fn create_quad(hwnd: HWND, sink: &IExplorerBrowserEvents) {
    let rects = quad_rects(hwnd);
    let folders = [&FOLDERID_ComputerFolder, &FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads];
    for (i, (rc, folder)) in rects.into_iter().zip(folders).enumerate() {
        match host::create_browser_at(hwnd, rc, sink, folder) {
            Ok((eb, cookie)) => with(|s| {
                if i == 0 {
                    s.eb = Some(eb);
                    s.eb_cookie = cookie;
                } else {
                    s.extra.push((eb, cookie));
                }
            }),
            Err(e) => record::log(format_args!("quad browser {i} create failed: {e}")),
        }
    }
}

fn create_hosts(hwnd: HWND) {
    let (tree_rc, view_rc) = pane_rects(hwnd);
    // Event sinks first: the browser's first navigation completes inside create_browser.
    let tree_events = ComObject::new(TreeEvents::default());
    tree_events.hwnd.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);
    let browser_events = ComObject::new(BrowserEvents::default());
    browser_events.hwnd.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);
    let tree_sink: INameSpaceTreeControlEvents = tree_events.to_interface();
    let browser_sink: IExplorerBrowserEvents = browser_events.to_interface();
    with(|s| {
        s.tree_events = Some(tree_events);
        s.browser_events = Some(browser_events);
    });
    if is_quad() {
        create_quad(hwnd, &browser_sink);
        with(|s| s.t.hosts = sys::now_filetime());
        record::log("four views created");
        layout(hwnd);
        with(|s| s.polling = true);
        poll_ready(hwnd);
        return;
    }
    match host::create_tree(hwnd, tree_rc, &tree_sink) {
        Ok((nstc, cookie, tree_hwnd)) => with(|s| {
            s.nstc = Some(nstc);
            s.tree_cookie = cookie;
            s.tree_hwnd = tree_hwnd;
        }),
        Err(e) => record::log(format_args!("tree create failed: {e}")),
    }
    let start = with(|s| s.opts.start);
    let created = if start.is_empty() {
        host::create_browser(hwnd, view_rc, &browser_sink)
    } else {
        host::create_browser_path(hwnd, view_rc, &browser_sink, start)
    };
    match created {
        Ok((eb, cookie)) => with(|s| {
            s.eb = Some(eb);
            s.eb_cookie = cookie;
        }),
        Err(e) => record::log(format_args!("browser create failed: {e}")),
    }
    with(|s| s.t.hosts = sys::now_filetime());
    record::log("view and tree created");
    layout(hwnd);
    // First sample right away (the first navigation of IExplorerBrowser is synchronous), so ready is
    // not gated by the first timer tick (review MEAS-2).
    with(|s| s.polling = true);
    poll_ready(hwnd);
}

/// Releases the hosted controls (sinks unadvised first) before OLE is uninitialized.
fn release_hosts() {
    let (eb, eb_cookie, nstc, tree_cookie, events, extra) = with(|s| {
        let events = (s.browser_events.take(), s.tree_events.take());
        (s.eb.take(), s.eb_cookie, s.nstc.take(), s.tree_cookie, events, std::mem::take(&mut s.extra))
    });
    for (eb, cookie) in extra {
        host::destroy_browser(&eb, cookie);
    }
    if let Some(eb) = eb {
        host::destroy_browser(&eb, eb_cookie);
    }
    if let Some(nstc) = nstc {
        host::release_tree(&nstc, tree_cookie);
    }
    drop(events);
}

/// What the S3 runner needs (clones; nothing stays borrowed).
pub(crate) struct Handles {
    pub status: HWND,
    pub tree_hwnd: HWND,
    pub eb: Option<IExplorerBrowser>,
    pub nstc: Option<INameSpaceTreeControl>,
    pub browser_events: Option<ComObject<BrowserEvents>>,
    pub tree_events: Option<ComObject<TreeEvents>>,
}

pub(crate) fn handles() -> Handles {
    with(|s| Handles {
        status: s.status,
        tree_hwnd: s.tree_hwnd,
        eb: s.eb.clone(),
        nstc: s.nstc.clone(),
        browser_events: s.browser_events.clone(),
        tree_events: s.tree_events.clone(),
    })
}

pub(crate) fn keys_forwarded() -> u32 {
    with(|s| s.keys_forwarded)
}

/// Navigates the view to the tree's selection (the tree drives the view, as in Explorer), but only
/// when the selection followed a click or a key in the tree.
fn on_tree_selected(user: bool) {
    let (eb, nstc) = with(|s| (s.eb.clone(), s.nstc.clone()));
    let (Some(eb), Some(nstc)) = (eb, nstc) else {
        return;
    };
    // The tree selects its root by itself after start-up and reports it about 0.5 s later, after
    // ready. That is not a user choice and must not move the view away from its start folder
    // (observed in S4 with --start).
    if !user {
        record::log("tree selection without user input ignored (automatic root selection)");
        return;
    }
    if let Some(item) = host::tree_selection(&nstc) {
        let target = host::parsing_name(&item);
        // The tree selects its root by itself at startup: do not navigate again to the folder the
        // view already shows (it would add a second navigation to the startup measurement).
        if host::view_state(&eb).is_some_and(|(_, here)| here.eq_ignore_ascii_case(&target)) {
            record::log(format_args!("tree selection = current folder, no navigation: {}", short_target(&target)));
            return;
        }
        match host::browse_to(&eb, &item) {
            Ok(()) => record::log(format_args!("tree selection -> view: {}", short_target(&target))),
            Err(e) => record::log(format_args!("tree selection -> view failed: {e}")),
        }
    }
}

/// Drive or known-folder names only (no user folder names in the run log).
fn short_target(path: &str) -> &str {
    if path.len() <= 3 || path.starts_with("::") { path } else { "(folder)" }
}

fn pane_rects(hwnd: HWND) -> (RECT, RECT) {
    let status = with(|s| s.status);
    let mut client = RECT::default();
    let mut bar = RECT::default();
    let dpi = unsafe {
        let _ = GetClientRect(hwnd, &mut client);
        if !status.is_invalid() {
            let _ = GetWindowRect(status, &mut bar);
        }
        GetDpiForWindow(hwnd)
    };
    let bottom = (client.bottom - (bar.bottom - bar.top)).max(0);
    let tree_w = scale(TREE_WIDTH_DIP, dpi).min(client.right);
    (
        RECT { left: 0, top: 0, right: tree_w, bottom },
        RECT { left: tree_w, top: 0, right: client.right, bottom },
    )
}

/// 2 x 2 grid over the area above the status bar.
fn quad_rects(hwnd: HWND) -> [RECT; 4] {
    let (tree, view) = pane_rects(hwnd);
    let (w, h) = (view.right, tree.bottom);
    let (mx, my) = (w / 2, h / 2);
    [
        RECT { left: 0, top: 0, right: mx, bottom: my },
        RECT { left: mx, top: 0, right: w, bottom: my },
        RECT { left: 0, top: my, right: mx, bottom: h },
        RECT { left: mx, top: my, right: w, bottom: h },
    ]
}

fn layout(hwnd: HWND) {
    let (status, tree_hwnd, eb, extra) =
        with(|s| (s.status, s.tree_hwnd, s.eb.clone(), s.extra.iter().map(|(e, _)| e.clone()).collect::<Vec<_>>()));
    if !status.is_invalid() {
        // The status bar docks itself when it receives WM_SIZE.
        unsafe {
            let _ = SendMessageW(status, WM_SIZE, None, None);
        }
    }
    if is_quad() {
        let rects = quad_rects(hwnd);
        for (eb, rc) in eb.iter().chain(extra.iter()).zip(rects) {
            host::resize_browser(eb, rc);
        }
        return;
    }
    let (tree_rc, view_rc) = pane_rects(hwnd);
    if !tree_hwnd.is_invalid() {
        unsafe {
            let _ = MoveWindow(
                tree_hwnd,
                tree_rc.left,
                tree_rc.top,
                tree_rc.right - tree_rc.left,
                tree_rc.bottom - tree_rc.top,
                true,
            );
        }
    }
    if let Some(eb) = eb {
        host::resize_browser(&eb, view_rc);
    }
    if !status.is_invalid() {
        let parts: [i32; 2] = [view_rc.right * 3 / 5, -1];
        unsafe {
            let _ = SendMessageW(status, SB_SETPARTS, Some(WPARAM(parts.len())), Some(LPARAM(parts.as_ptr() as isize)));
        }
    }
}

fn update_status(hwnd: HWND) {
    let (status, t) = with(|s| (s.status, s.t));
    if status.is_invalid() {
        return;
    }
    let first = sys::ms_between(t.created, t.first_frame);
    let ready = sys::ms_between(t.created, t.ready);
    let left = if t.ready == 0 {
        HSTRING::from(format!("첫 프레임 {first:.0} ms, 보기 표시 측정 중 (프로세스 생성 기준)"))
    } else {
        HSTRING::from(format!("첫 프레임 {first:.0} ms, 보기 표시 {ready:.0} ms (프로세스 생성 기준)"))
    };
    let (pws, _) = sys::private_memory();
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let right = HSTRING::from(format!("개인 작업 집합 {:.1} MB, DPI {dpi}", sys::mb(pws)));
    unsafe {
        let _ = SendMessageW(status, SB_SETTEXTW, Some(WPARAM(0)), Some(LPARAM(left.as_ptr() as isize)));
        let _ = SendMessageW(status, SB_SETTEXTW, Some(WPARAM(1)), Some(LPARAM(right.as_ptr() as isize)));
    }
}

/// Samples the view until it shows items: right after the hosts are created, after every message
/// and on TIMER_READY. Items arrive through messages on this thread, so the sample after each
/// message brackets the moment tightly: ready lies in [last_not_ready, ready].
fn poll_ready(hwnd: HWND) {
    let (polling, done, eb, extra, view_seen, created) = with(|s| {
        let extra: Vec<IExplorerBrowser> = s.extra.iter().map(|(e, _)| e.clone()).collect();
        (s.polling, s.ready_done, s.eb.clone(), extra, s.t.view != 0, s.t.created)
    });
    if done {
        return;
    }
    let now = sys::now_filetime();
    if polling {
        // Quad: ready = every view shows items (count = the smallest view count).
        let count = std::iter::once(eb.as_ref()).chain(extra.iter().map(Some)).try_fold(i32::MAX, |acc, eb| {
            eb.and_then(host::item_count).map(|c| acc.min(c))
        });
        match count {
            Some(count) => {
                if !view_seen {
                    with(|s| s.t.view = now);
                    record::log("view exists");
                }
                if count > 0 {
                    with(|s| s.t.ready = now);
                    record::log(format_args!("view ready: {count} items"));
                    finish_ready(hwnd);
                    return;
                }
                with(|s| s.t.last_not_ready = now);
            }
            None => with(|s| s.t.last_not_ready = now),
        }
    }
    if sys::ms_between(created, now) > READY_TIMEOUT_MS {
        record::log("view ready timeout");
        finish_ready(hwnd);
    }
}

fn finish_ready(hwnd: HWND) {
    with(|s| {
        s.polling = false;
        s.ready_done = true;
    });
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_READY);
    }
    update_status(hwnd);
    focus_view_if_frame_focused(hwnd);
    if with(|s| s.opts.auto_s1 || s.opts.auto_s3 || s.opts.auto_s5 || s.opts.auto_s6) {
        unsafe {
            SetTimer(Some(hwnd), TIMER_AUTO, AUTO_SETTLE_MS, None);
        }
    }
    if with(|s| s.opts.hotkey_child.is_some()) {
        let (created, ready) = with(|s| (s.t.created, s.t.ready));
        let foreground = unsafe { GetForegroundWindow() } == hwnd;
        record::log(format_args!(
            "HOTKEY-CHILD ready_ms={:.1} foreground={foreground}",
            sys::ms_between(created, ready)
        ));
        unsafe {
            SetTimer(Some(hwnd), TIMER_HOLD, HOLD_MS, None);
        }
    }
    let delay = match with(|s| s.opts.measure) {
        Some(Measure::Startup) => Some(20), // checks for the content frame every 20 ms (on_measure_timer)
        Some(Measure::Idle(secs)) => Some(secs * 1_000),
        Some(Measure::Quad) => Some(QUAD_SETTLE_MS),
        None => None,
    };
    if let Some(ms) = delay {
        unsafe {
            SetTimer(Some(hwnd), TIMER_MEASURE, ms, None);
        }
    }
}

/// TIMER_MEASURE: write the S4 CSV line and close (startup waits for the content frame first).
fn on_measure_timer(hwnd: HWND) {
    let (measure, ready, content, tag, deferred) =
        with(|s| (s.opts.measure, s.t.ready, s.t.content_frame, s.opts.tag, s.opts.deferred));
    let Some(measure) = measure else {
        return;
    };
    if measure == Measure::Startup && ready != 0 && content == 0 && sys::ms_between(ready, sys::now_filetime()) < CONTENT_FRAME_WAIT_MS {
        return; // items not painted yet: try again on the next tick
    }
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_MEASURE);
    }
    let snap = snapshot(hwnd);
    let views = 1 + with(|s| s.extra.len());
    let items = snap.eb.as_ref().and_then(host::item_count).unwrap_or(-1);
    let ok = s4::append_row(tag, &measure.name(), deferred, &snap.t, views, items);
    drop(snap);
    with(|s| s.exit_code = if ok { 0 } else { 1 });
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

fn snapshot(hwnd: HWND) -> Snapshot {
    with(|s| Snapshot {
        hwnd,
        t: Timings {
            nav_complete: s
                .browser_events
                .as_ref()
                .map_or(0, |e| e.first_complete.load(std::sync::atomic::Ordering::SeqCst)),
            ..s.t
        },
        eb: s.eb.clone(),
        nstc: s.nstc.clone(),
        dwm_backdrop: s.dwm_backdrop,
        dwm_light: s.dwm_light,
        keys_forwarded: s.keys_forwarded,
        deferred: s.opts.deferred,
    })
}

fn run_s1(hwnd: HWND, exit_after: bool) {
    let snap = snapshot(hwnd);
    let mut section = checks::s1(&snap);
    drop(snap);
    let path = record::artifacts_dir().join(format!("s1-{}.bmp", record::profile()));
    match sys::capture_window_bmp(hwnd, &path) {
        Ok(()) => section.row("창 캡처 (results/, git 제외)", path.file_name().unwrap_or_default().to_string_lossy(), verdict::OBSERVED),
        Err(e) => section.row("창 캡처", e, verdict::FAIL),
    }
    let failures = section.failures();
    section.append_to_results();
    if exit_after {
        with(|s| s.exit_code = if failures == 0 { 0 } else { 1 });
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// S3 (TV-01, TV-03). Runs inside a WM_TIMER / WM_COMMAND handler and pumps messages itself.
fn run_s3(hwnd: HWND, exit_after: bool) {
    let mut section = s3::run(hwnd);
    let failures = section.failures();
    section.note(format!("실패 행 {failures}개"));
    section.append_to_results();
    if exit_after {
        with(|s| s.exit_code = if failures == 0 { 0 } else { 1 });
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Runs a test section (S6 ...) inside the window, records it, optionally exits.
fn run_section(hwnd: HWND, exit_after: bool, f: fn(HWND) -> record::Section) {
    let mut section = f(hwnd);
    let failures = section.failures();
    section.note(format!("실패 행 {failures}개"));
    section.append_to_results();
    if exit_after {
        with(|s| s.exit_code = if failures == 0 { 0 } else { 1 });
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// S5 (TV-06). Same shape as run_s3.
fn run_s5(hwnd: HWND, exit_after: bool) {
    let mut section = s5::run(hwnd);
    let failures = section.failures();
    section.note(format!("실패 행 {failures}개"));
    section.append_to_results();
    if exit_after {
        with(|s| s.exit_code = if failures == 0 { 0 } else { 1 });
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// One message, handled exactly as the main loop does: keys go to the view first
/// (TranslateAcceleratorIO), then the ready sampling.
fn dispatch(msg: &MSG) {
    let forwarded = (WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) && forward_key(msg);
    if !forwarded {
        unsafe {
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
    let (polling, hwnd) = with(|s| (s.polling, s.hwnd));
    if polling {
        poll_ready(hwnd);
    }
    note_frames();
}

/// Observes (without forcing anything) the first moment no window of this thread has a pending
/// paint: after the first frame = every window painted once ("full frame", review MEAS-1), after
/// ready = the items painted ("content frame"). GDI paint done; composition follows within a frame.
fn note_frames() {
    let (first, full, ready, content) = with(|s| (s.t.first_frame, s.t.full_frame, s.t.ready, s.t.content_frame));
    let want_full = first != 0 && full == 0;
    let want_content = ready != 0 && content == 0;
    if !want_full && !want_content {
        return;
    }
    // HIWORD = message types currently in the queue; QS_PAINT = some window still needs painting.
    let pending = (unsafe { GetQueueStatus(QS_PAINT) } >> 16) & QS_PAINT.0;
    if pending != 0 {
        return;
    }
    let now = sys::now_filetime();
    with(|s| {
        if want_full {
            s.t.full_frame = now;
        }
        if want_content {
            s.t.content_frame = now;
        }
    });
}

/// Nested message pump for the S3 runner: processes messages like the main loop until `done`
/// returns true or `timeout_ms` passes. WM_QUIT is posted again for the main loop.
pub(crate) fn pump_until(timeout_ms: u64, mut done: impl FnMut() -> bool) -> bool {
    let start = std::time::Instant::now();
    let limit = std::time::Duration::from_millis(timeout_ms);
    loop {
        if done() {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        let mut msg = MSG::default();
        let mut any = false;
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            any = true;
            if msg.message == WM_QUIT {
                unsafe { PostQuitMessage(msg.wParam.0 as i32) };
                return false;
            }
            dispatch(&msg);
            if done() {
                return true;
            }
        }
        if !any {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

pub(crate) fn pump_for(ms: u64) {
    pump_until(ms, || false);
}

fn capture(hwnd: HWND) {
    let name = format!("capture-{}.bmp", record::utc_now().replace([':', '.'], "-"));
    let path = record::artifacts_dir().join(name);
    match sys::capture_window_bmp(hwnd, &path) {
        Ok(()) => record::log(format_args!("captured {}", path.display())),
        Err(e) => record::log(format_args!("capture failed: {e}")),
    }
}

/// Gives focus back to the last focused pane, else to the view.
fn focus_child(hwnd: HWND) -> bool {
    let (last, eb) = with(|s| (s.last_focus, s.eb.clone()));
    unsafe {
        if !last.is_invalid() && IsWindow(Some(last)).as_bool() && IsChild(hwnd, last).as_bool() {
            let _ = SetFocus(Some(last));
            return true;
        }
        if let Some(view) = eb.as_ref().and_then(host::view_window) {
            let _ = SetFocus(Some(view));
            return true;
        }
    }
    false
}

/// Moves focus into the view when the frame itself still holds it: with --deferred the frame is
/// activated before any host exists (review COM-1). Never takes focus from a pane or another app
/// (GetFocus() is null while this app is inactive).
fn focus_view_if_frame_focused(hwnd: HWND) {
    if unsafe { GetFocus() } == hwnd {
        focus_child(hwnd);
    }
}

fn forward_key(msg: &MSG) -> bool {
    let Some(eb) = with(|s| s.eb.clone()) else {
        return false;
    };
    let handled = host::forward_accelerator(&eb, msg);
    if handled {
        with(|s| s.keys_forwarded += 1);
    }
    handled
}

fn message_loop() {
    let mut msg = MSG::default();
    loop {
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 == 0 || r.0 == -1 {
            break; // 0 = WM_QUIT, -1 = error (as_bool() would treat -1 as true)
        }
        dispatch(&msg);
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A panic must not unwind out of an extern "system" fn (that aborts): catch, log, fall back.
    match catch_unwind(AssertUnwindSafe(|| handle(hwnd, msg, wparam, lparam))) {
        Ok(r) => r,
        Err(_) => {
            record::log(format_args!("wndproc panic caught (msg=0x{msg:04X})"));
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // A context menu is being tracked: its handler draws owner-drawn items and fills submenus.
    if let Some(r) = menu::wndproc_hook(msg, wparam, lparam) {
        return r;
    }
    match msg {
        WM_SIZE => {
            layout(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            layout(hwnd);
            LRESULT(0)
        }
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let color = if sys::high_contrast() { COLORREF(GetSysColor(COLOR_BTNFACE)) } else { BACKGROUND };
                let brush = CreateSolidBrush(color);
                FillRect(hdc, &ps.rcPaint, brush);
                let _ = DeleteObject(brush.into());
                let _ = EndPaint(hwnd, &ps);
            }
            if !with(|s| std::mem::replace(&mut s.painted, true)) {
                // First frame = first paint handled and the next DWM composition pass done.
                unsafe {
                    let _ = DwmFlush();
                }
                with(|s| s.t.first_frame = sys::now_filetime());
                record::log("first frame");
                let (child, created, first) = with(|s| (s.opts.hotkey_child.is_some(), s.t.created, s.t.first_frame));
                if child {
                    record::log(format_args!("HOTKEY-CHILD first_frame_ms={:.1}", sys::ms_between(created, first)));
                }
                update_status(hwnd);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_READY => poll_ready(hwnd),
                TIMER_STATUS => update_status(hwnd),
                TIMER_AUTO => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_AUTO);
                    }
                    if with(|s| s.opts.auto_s3) {
                        run_s3(hwnd, true);
                    } else if with(|s| s.opts.auto_s5) {
                        run_s5(hwnd, true);
                    } else if with(|s| s.opts.auto_s6) {
                        run_section(hwnd, true, s6::run);
                    } else {
                        run_s1(hwnd, true);
                    }
                }
                menu::TIMER_MENU_CAPTURE => menu::on_capture_timer(hwnd),
                TIMER_MEASURE => on_measure_timer(hwnd),
                TIMER_HOLD => unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_HOLD);
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                },
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CREATE_HOSTS => {
            create_hosts(hwnd);
            focus_view_if_frame_focused(hwnd);
            LRESULT(0)
        }
        WM_APP_TREE_SELECTED => {
            on_tree_selected(wparam.0 != 0);
            LRESULT(0)
        }
        WM_APP_NAV_COMPLETE => LRESULT(0),
        WM_COMMAND => match loword(wparam.0) {
            IDM_S1 => {
                run_s1(hwnd, false);
                LRESULT(0)
            }
            IDM_S3 => {
                run_s3(hwnd, false);
                LRESULT(0)
            }
            IDM_CAPTURE => {
                capture(hwnd);
                LRESULT(0)
            }
            IDM_EXIT => {
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        },
        WM_ACTIVATE => {
            if loword(wparam.0) as u32 == WA_INACTIVE {
                let focused = unsafe { GetFocus() };
                with(|s| s.last_focus = focused);
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            } else if focus_child(hwnd) {
                LRESULT(0) // DefWindowProc would move focus back to the frame
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_SETFOCUS => {
            focus_child(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
            let status = with(|s| s.status);
            unsafe {
                if !status.is_invalid() {
                    let _ = SendMessageW(status, msg, Some(wparam), Some(lparam));
                }
                let _ = InvalidateRect(Some(hwnd), None, true);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_HOTKEY && with(|s| s.opts.hotkey_child.is_some()) => {
            record::log("HOTKEY-CHILD syscommand_hotkey=1");
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SETHOTKEY if with(|s| s.opts.hotkey_child.is_some()) => {
            // S2b: the launcher's STARTF_USEHOTKEY hands the shortcut key to this first window; kept,
            // a later press may re-activate this window instead of starting a new process (FR-14).
            if with(|s| s.opts.hotkey_child == Some(true)) {
                record::log(format_args!(
                    "HOTKEY-CHILD sethotkey sethotkey_wparam=0x{:04X} sethotkey_action=swallow sethotkey_ret=0",
                    wparam.0
                ));
                LRESULT(0)
            } else {
                let r = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                record::log(format_args!(
                    "HOTKEY-CHILD sethotkey sethotkey_wparam=0x{:04X} sethotkey_action=default sethotkey_ret={}",
                    wparam.0, r.0
                ));
                r
            }
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            with(|s| s.polling = false);
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_READY);
                let _ = KillTimer(Some(hwnd), TIMER_STATUS);
                let _ = KillTimer(Some(hwnd), TIMER_AUTO);
                let _ = KillTimer(Some(hwnd), TIMER_MEASURE);
                let _ = KillTimer(Some(hwnd), TIMER_HOLD);
            }
            release_hosts();
            let code = with(|s| s.exit_code);
            unsafe { PostQuitMessage(code) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
