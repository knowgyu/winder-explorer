//! U6 설정 · 세션 화면 연결 (LC-59 SessionKeeper · LC-60 SettingsSync · LC-61 RestoreOffer, 계획 Step G8 ~ G10).
//!
//! - 시작 ([`startup`]): 설정 · 키 표 반영, 마지막 보기 모드, 복원 (`--restore`), 첫 배너, 세션 켜기
//! - 세션 저장 (BR-G-31): 1초 타이머가 세션 내용을 만들어 바뀌었으면 [`SessionClock`] 으로 2초 지연 뒤 쓰기 요청.
//!   쓰기 · 삭제 · 주인 없는 세션 찾기 = 전용 작업 스레드 1개 ([`Job`], UI 스레드 파일 입출력 없음)
//! - 정상 종료 ([`shutdown`]): 마지막 레이아웃을 설정에 넣어 저장, 작업 스레드를 끝낸 뒤 자기 세션 파일 삭제
//! - 설정 저장 · 다른 창 알림 (BR-G-40): 작업 스레드가 원자 저장 성공 뒤 등록 메시지를 모든 최상위 창에
//!   보낸다 (wParam = 보낸 프로세스 ID). 받은 창은 작업 스레드에서 설정을 다시 읽어 `SettingsReloaded`
//! - 창 자리 (BR-G-16): 정상 종료 때 저장, 새 창은 그 자리 (모니터가 없으면 기본, 이미 창이 있으면 비켜서)
//! - 복원 제안 [복원] = 세션 파일마다 새 창 (`--restore <이름>`), [버리기] = 파일 삭제

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Instant;

use winder_core::placement::{self, WorkArea};
use winder_core::session::{SessionClock, SessionFile, WindowPlacement, classify_orphans};
use winder_core::settings::{LastLayout, Settings, keymap_with};
use winder_core::state::{Command, Effect};
use winder_core::strings::{StrKey, text_with};
use winder_core::task::PaneId;
use winder_core::view::ViewMode;
use winder_shell::settings::{self as files, ConfigPaths};
use winder_shell::{log_debug, log_warn, system};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromRect, MonitorFromWindow,
};
use windows::Win32::System::Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowPlacement, GetWindowRect, HWND_BROADCAST, IsWindowVisible,
    KillTimer, PostMessageW, RegisterWindowMessageW, SW_MINIMIZE, SW_SHOWMAXIMIZED,
    SW_SHOWMINIMIZED, SW_SHOWMINNOACTIVE, SWP_NOACTIVATE, SWP_NOZORDER, SetTimer, SetWindowPos,
    WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
};
use windows::core::{BOOL, w};

use super::{Inner, dispatch};
use crate::geometry::scale;
use crate::ids::{CLASS_MAIN_WINDOW, TIMER_SESSION, TIMER_SESSION_DUE};
use crate::win::{Sender, UiEvent, window_dpi};

/// 창 위치 변경 확인 간격 (ms, 명령 없이 바뀌는 값).
const TICK_MS: u32 = 1000;
/// 같은 자리에 창이 있으면 비키는 거리 (DIP).
const CASCADE_DIP: i32 = 32;

/// 시작 입력 (`MainWindowConfig` 의 U6 항목).
pub(crate) struct Startup {
    pub(crate) settings: Settings,
    pub(crate) config_paths: Option<ConfigPaths>,
    pub(crate) session: bool,
    pub(crate) notices: Vec<String>,
    pub(crate) restore: Option<SessionFile>,
    pub(crate) views: Vec<ViewMode>,
    /// 설정 저장 허용 (원본 백업 실패 = 이 실행 동안 저장 안 함, NFR Design 1절).
    pub(crate) save_allowed: bool,
}

/// 작업 스레드 일.
enum Job {
    /// 세션 파일 쓰기.
    Session(String),
    /// 설정 파일 쓰기 (성공 = 다른 창 알림).
    Settings(String),
    /// 세션 파일 삭제 (버리기 · 복원 적용 · 오래된 것).
    Delete(Vec<String>),
    /// 주인 없는 세션 찾기 → 제안 · 오래된 것 삭제.
    Orphans,
    /// 설정 다시 읽기 (다른 창 알림).
    Reload,
}

struct Keeper {
    paths: Option<ConfigPaths>,
    /// 세션 저장 켬 (측정 · 검증 = 끔).
    session: bool,
    name: String,
    started_ms: u64,
    clock: SessionClock,
    written: Option<String>,
    jobs: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
    /// 설정 저장 허용 (백업 실패 = 이 실행 동안 저장 안 함).
    save_allowed: bool,
}

/// 설정 파일 폴더 (설정 창 [설정 폴더 열기], U10).
pub(crate) fn settings_dir() -> Option<std::path::PathBuf> {
    KEEPER.with(|k| {
        k.borrow()
            .as_ref()
            .and_then(|k| k.paths.as_ref().map(|p| p.settings_dir.clone()))
    })
}

/// 설정 · 세션 폴더 (U12 빠른 이동 기록 파일 위치). 측정 · 검증 (`--config-dir`) 이면 그 폴더.
pub(crate) fn config_paths() -> Option<ConfigPaths> {
    KEEPER.with(|k| k.borrow().as_ref().and_then(|k| k.paths.clone()))
}

thread_local! {
    static KEEPER: RefCell<Option<Keeper>> = const { RefCell::new(None) };
}

/// 설정 변경 알림 등록 메시지 (프로세스 사이 같은 값).
pub(crate) fn settings_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: 상수 이름 문자열.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Winder.SettingsChanged.U6")) })
}

/// 시작 (주 창 만들기 끝, 첫 프레임 전).
pub(crate) fn startup(inner: &Inner, start: Startup) {
    let Startup {
        settings,
        config_paths,
        session,
        notices,
        restore,
        views,
        save_allowed,
    } = start;
    let last_window = settings.last.window;
    inner.state.borrow_mut().settings = settings;
    use_keymap(inner);
    let started_ms = files::own_start_ms();
    let name = winder_core::session::session_file_name(std::process::id(), started_ms);
    let jobs = config_paths
        .clone()
        .map(|paths| spawn_worker(paths, inner.sender.clone()));
    let (jobs, worker) = match jobs {
        Some((jobs, worker)) => (Some(jobs), Some(worker)),
        None => (None, None),
    };
    KEEPER.with(|k| {
        *k.borrow_mut() = Some(Keeper {
            paths: config_paths,
            session,
            name,
            started_ms,
            clock: SessionClock::default(),
            written: None,
            jobs,
            worker,
            save_allowed,
        });
    });

    let (sort, panes) = {
        let state = inner.state.borrow();
        let panes: Vec<PaneId> = state.panes.iter().map(|p| p.id).collect();
        (state.settings.last.sort.clone(), panes)
    };
    for pane in panes {
        dispatch(inner, Command::SetSort(pane, sort.clone()));
    }
    match restore {
        Some(file) => apply_restore(inner, file),
        None => {
            // 측정 · 검증은 늘 같은 자리와 크기에서 잰다.
            if session {
                open_window(inner, last_window);
            }
            for (index, view) in views.into_iter().enumerate() {
                let pane = PaneId(u8::try_from(index).unwrap_or(0));
                let current = inner.state.borrow().pane(pane).map(|p| p.view.mode);
                if current.is_some_and(|mode| mode != view) {
                    dispatch(inner, Command::SetViewMode(pane, view));
                }
            }
        }
    }
    for notice in notices {
        dispatch(inner, Command::Notify(notice));
    }
    if session {
        send(Job::Orphans);
        let hwnd = inner.hwnd.get();
        // SAFETY: 우리 주 창의 반복 타이머.
        unsafe { SetTimer(Some(hwnd), TIMER_SESSION, TICK_MS, None) };
    }
}

fn apply_restore(inner: &Inner, file: SessionFile) {
    place_window(inner, file.window);
    dispatch(inner, Command::RestoreSession(Box::new(file.clone())));
    if let Some(first) = file.pane(PaneId(0)) {
        dispatch(inner, Command::SetViewMode(PaneId(0), first.view));
        dispatch(
            inner,
            Command::NavigateRequested(PaneId(0), first.location.clone()),
        );
    }
    let name = winder_core::session::session_file_name(file.pid, file.started_ms);
    send(Job::Delete(vec![name]));
}

/// U6 효과 실행.
pub(crate) fn run(inner: &Inner, effect: Effect) {
    match effect {
        Effect::ShowSettings => crate::win::settings_dialog::show(inner),
        Effect::WriteSettings(content) => {
            let allowed = KEEPER.with(|k| k.borrow().as_ref().is_some_and(|k| k.save_allowed));
            if allowed {
                send(Job::Settings(content));
            } else {
                log_warn!("설정 원본 백업에 실패해 이 실행 동안 설정을 저장하지 않습니다");
            }
        }
        // 알림은 작업 스레드가 저장 성공 뒤 보낸다 (Job::Settings).
        Effect::BroadcastSettingsChanged => {}
        Effect::UseKeymap => use_keymap(inner),
        Effect::RestoreSessions(names) => {
            let dir = KEEPER.with(|k| {
                k.borrow()
                    .as_ref()
                    .and_then(|k| k.paths.as_ref().map(|p| p.settings_dir.clone()))
            });
            for name in names {
                let mut options = vec!["--restore".to_owned(), name.clone()];
                if let Some(dir) = custom_dir(dir.as_deref()) {
                    options.push("--config-dir".to_owned());
                    options.push(dir);
                }
                if let Err(error) = system::launch_new_window(None, &options) {
                    log_warn!("세션 복원 창을 열지 못했습니다 ({name}): {error}");
                }
            }
        }
        Effect::DiscardSessions(names) => send(Job::Delete(names)),
        other => log_debug!("U6 효과 아님: {other:?}"),
    }
}

/// 기본 위치가 아닌 설정 폴더 (`--config-dir` 로 시작한 창이 연 복원 창도 같은 폴더를 쓴다).
fn custom_dir(dir: Option<&std::path::Path>) -> Option<String> {
    let dir = dir?;
    let user = ConfigPaths::user().ok()?;
    (user.settings_dir != dir).then(|| dir.display().to_string())
}

fn use_keymap(inner: &Inner) {
    let keymap = keymap_with(&inner.state.borrow().settings.keys);
    inner.input.borrow_mut().keymap = keymap;
}

/// 다른 창의 설정 변경 알림 (자기 알림은 무시).
pub(crate) fn on_settings_message(wparam: WPARAM) {
    if wparam.0 as u32 != std::process::id() {
        send(Job::Reload);
    }
}

/// 명령 처리 뒤 (dispatch 끝): 세션 내용이 바뀌었으면 첫 변경 시각을 남기고 남은 시간 1회 타이머 (BR-G-31).
pub(crate) fn after_dispatch(inner: &Inner) {
    super::sync_theme(inner);
    super::tabs_ui::sync(inner);
    super::sidebar_ui::sync(inner);
    super::jump_ui::observe(inner);
    check(inner, false);
}

/// 타이머 (지연 만료 · 창 위치만 바뀐 경우를 잡는 느린 확인).
pub(crate) fn tick(inner: &Inner) {
    super::jump_ui::tick();
    check(inner, true);
}

fn check(inner: &Inner, timer: bool) {
    if inner.destroyed.get() {
        return;
    }
    let hwnd = inner.hwnd.get();
    let now = Instant::now();
    let mut arm = None;
    let mut dirty = false;
    let request = KEEPER.with(|k| {
        let mut keeper = k.borrow_mut();
        let keeper = keeper.as_mut()?;
        if !keeper.session {
            return None;
        }
        // 지연 대기 중 명령 처리 = 내용을 다시 만들 필요 없음 (만료 타이머가 최신 내용을 만든다).
        if !timer && keeper.clock.remaining(now).is_some() {
            dirty = true;
            return None;
        }
        let content = SessionFile::from_window_state(
            &inner.state.borrow(),
            std::process::id(),
            keeper.started_ms,
            placement(hwnd),
        )
        .to_toml();
        if keeper.written.as_deref() == Some(content.as_str()) {
            let _ = keeper.clock.take(content);
            return None;
        }
        if keeper.clock.changed(now) {
            arm = keeper.clock.remaining(now);
        }
        if !keeper.clock.due(now) {
            dirty = true;
            // 타이머가 기한보다 조금 일찍 울릴 수 있다 (WM_TIMER 해상도): 남은 시간만큼 다시 건다.
            if timer {
                arm = keeper.clock.remaining(now);
            }
            return None;
        }
        let content = keeper.clock.take(content)?;
        keeper.written = Some(content.clone());
        Some(content)
    });
    if let Some(delay) = arm {
        let ms = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX).max(1);
        // SAFETY: 우리 주 창의 지연 타이머 (같은 ID 를 다시 걸면 교체).
        unsafe { SetTimer(Some(hwnd), TIMER_SESSION_DUE, ms, None) };
    }
    if timer && !dirty {
        // SAFETY: 우리 주 창의 1회용 지연 타이머 (없으면 실패를 무시).
        let _ = unsafe { KillTimer(Some(hwnd), TIMER_SESSION_DUE) };
    }
    if let Some(content) = request {
        send(Job::Session(content));
    }
}
/// 정상 종료 (창 정리): 마지막 레이아웃 저장 → 작업 스레드 끝 → 자기 세션 파일 삭제 (BR-G-15 · 32).
pub(crate) fn shutdown(inner: &Inner) {
    let hwnd = inner.hwnd.get();
    // SAFETY: 우리 주 창의 타이머 (없으면 실패를 무시).
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_SESSION);
        let _ = KillTimer(Some(hwnd), TIMER_SESSION_DUE);
    }
    let Some(mut keeper) = KEEPER.with(|k| k.borrow_mut().take()) else {
        return;
    };
    if keeper.session && keeper.save_allowed {
        let content = {
            let mut state = inner.state.borrow_mut();
            let views = state.panes.iter().map(|p| p.view.mode).collect();
            state.settings.last = LastLayout {
                layout: state.layout,
                views,
                window: Some(placement(hwnd)).filter(|p| p.width > 0 && p.height > 0),
                sort: state.settings.last.sort.clone(),
            };
            state.settings.to_toml()
        };
        if let Some(jobs) = &keeper.jobs {
            let _ = jobs.send(Job::Settings(content));
        }
    }
    // 보내는 쪽을 닫아 작업 스레드가 남은 일을 끝내고 나오게 한다.
    keeper.jobs = None;
    if let Some(worker) = keeper.worker.take() {
        let _ = worker.join();
    }
    if keeper.session
        && let Some(paths) = &keeper.paths
    {
        files::delete_session(paths, &keeper.name);
    }
}

fn send(job: Job) {
    KEEPER.with(|k| {
        if let Some(jobs) = k.borrow().as_ref().and_then(|k| k.jobs.as_ref()) {
            let _ = jobs.send(job);
        }
    });
}

fn spawn_worker(paths: ConfigPaths, sender: Sender) -> (mpsc::Sender<Job>, JoinHandle<()>) {
    let (jobs, receiver) = mpsc::channel::<Job>();
    let name = files::own_session_name();
    let worker = std::thread::spawn(move || {
        for job in receiver {
            let _ = winder_shell::boundary::catch_panic("설정 · 세션 작업", || {
                work(&paths, &name, &sender, job);
            });
        }
    });
    (jobs, worker)
}

fn work(paths: &ConfigPaths, name: &str, sender: &Sender, job: Job) {
    match job {
        Job::Session(content) => {
            if let Err(error) = files::save_session(paths, name, &content) {
                log_warn!("세션 저장 실패: {error}");
            }
        }
        Job::Settings(content) => match files::save_settings(paths, &content) {
            // SAFETY: 모든 최상위 창에 등록 메시지 (막지 않는 Post), wParam = 이 프로세스 ID.
            Ok(()) => unsafe {
                let _ = PostMessageW(
                    Some(HWND_BROADCAST),
                    settings_message(),
                    WPARAM(std::process::id() as usize),
                    LPARAM(0),
                );
            },
            Err(error) => {
                log_warn!("설정 저장 실패: {error}");
                let text = text_with(StrKey::SettingsSaveFailed, &[&error.summary()]);
                sender.send(UiEvent::Command(Command::Notify(text)));
            }
        },
        Job::Delete(names) => {
            for name in names {
                files::delete_session(paths, &name);
            }
        }
        Job::Orphans => {
            let found = files::orphan_sessions(paths);
            let (offer, stale) = classify_orphans(&found);
            for name in stale {
                files::delete_session(paths, &name);
            }
            if !offer.is_empty() {
                sender.send(UiEvent::Command(Command::RestoreOffered(offer)));
            }
        }
        Job::Reload => {
            let loaded = files::load_settings(paths);
            sender.send(UiEvent::Command(Command::SettingsReloaded(Box::new(
                loaded.report.settings,
            ))));
        }
    }
}

// ---------- 창 위치 ----------

/// 창 자리 (화면 좌표). `WINDOWPLACEMENT` 의 보통 크기 자리는 작업 영역 기준이라 작업 표시줄이 왼쪽 · 위에 있으면
/// 그만큼 어긋난다: 보통 창은 보이는 자리를 그대로, 최대화 · 최소화한 창만 화면 좌표로 바꿔 쓴다.
fn placement(hwnd: HWND) -> WindowPlacement {
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let mut shown = RECT::default();
    // SAFETY: 우리 주 창 (또는 열거로 받은 창), 크기를 채운 지역 구조체.
    if unsafe { GetWindowPlacement(hwnd, &mut wp).and_then(|()| GetWindowRect(hwnd, &mut shown)) }
        .is_err()
    {
        return WindowPlacement::default();
    }
    let zoomed = wp.showCmd == SW_SHOWMAXIMIZED.0 as u32;
    let iconic = wp.showCmd == SW_SHOWMINIMIZED.0 as u32;
    let window = |r: RECT, maximized| WindowPlacement {
        left: r.left,
        top: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
        maximized,
    };
    if !zoomed && !iconic {
        return window(shown, false);
    }
    let normal = wp.rcNormalPosition;
    // SAFETY: 지역 사각형.
    let monitor = unsafe { MonitorFromRect(&normal, MONITOR_DEFAULTTONEAREST) };
    let Some((full, from)) = monitor_areas(monitor) else {
        return window(normal, zoomed);
    };
    // 최소화한 채 닫아도 최대화했던 창은 최대화로 기억한다.
    let mut place = window(normal, zoomed || wp.flags.contains(WPF_RESTORETOMAXIMIZED));
    place.left += from.left - full.left;
    place.top += from.top - full.top;
    if iconic {
        return place;
    }
    // SAFETY: 위와 같은 창.
    match monitor_areas(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }) {
        Some((_, to)) => placement::carry(place, from, to),
        None => place,
    }
}

/// 모니터 전체와 작업 영역.
fn monitor_areas(monitor: HMONITOR) -> Option<(WorkArea, WorkArea)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let area = |r: RECT| WorkArea {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    };
    // SAFETY: 크기를 채운 지역 구조체 (모니터 핸들이 틀리면 실패만 한다).
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then(|| (area(info.rcMonitor), area(info.rcWork)))
}

/// 모든 모니터의 작업 영역.
fn work_areas() -> Vec<WorkArea> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // SAFETY: 아래 호출이 넘긴 Vec (열거가 끝날 때까지 유효, 같은 스레드).
        let found = unsafe { &mut *(found.0 as *mut Vec<WorkArea>) };
        found.extend(monitor_areas(monitor).map(|(_, work)| work));
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: 열거는 이 호출 안에서 끝난다.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut found as isize)) };
    found
}

/// 보이는 다른 Winder 창의 왼쪽 위 (다른 프로세스 포함).
fn other_windows(own: HWND) -> Vec<(i32, i32)> {
    struct Search {
        own: HWND,
        found: Vec<(i32, i32)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, search: LPARAM) -> BOOL {
        // SAFETY: 아래 호출이 넘긴 값 (열거가 끝날 때까지 유효, 같은 스레드).
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut class = [0u16; 64];
        // SAFETY: 열거가 준 창, 지역 버퍼. 창이 그 사이 없어지면 실패만 한다.
        let ours = unsafe {
            hwnd != search.own && IsWindowVisible(hwnd).as_bool() && {
                let len = usize::try_from(GetClassNameW(hwnd, &mut class)).unwrap_or(0);
                String::from_utf16_lossy(&class[..len]) == CLASS_MAIN_WINDOW
            }
        };
        if ours {
            let p = placement(hwnd);
            search.found.push((p.left, p.top));
        }
        true.into()
    }
    let mut search = Search {
        own,
        found: Vec::new(),
    };
    // SAFETY: 열거는 이 호출 안에서 끝난다.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut search as isize)) };
    search.found
}

/// 새 창 자리 (BR-G-16): 마지막에 닫은 창의 자리, 쓸 수 없으면 만들 때의 기본 자리.
fn open_window(inner: &Inner, last: Option<WindowPlacement>) {
    let hwnd = inner.hwnd.get();
    let areas = work_areas();
    // 기본 자리도 작업 표시줄에 가리지 않게 맞춘다.
    let start = placement(hwnd);
    let base = last
        .and_then(|last| placement::fit(last, &areas))
        .or_else(|| placement::fit(start, &areas))
        .unwrap_or(start);
    let step = scale(CASCADE_DIP, window_dpi(hwnd));
    place_window(
        inner,
        placement::cascade(base, &other_windows(hwnd), step, &areas),
    );
}

/// "최소화된 창" 으로 실행했나 (바로 가기 설정 · `start /min`).
pub(crate) fn started_minimized() -> bool {
    let mut info = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: 크기를 채운 지역 구조체.
    unsafe { GetStartupInfoW(&mut info) };
    info.dwFlags.contains(STARTF_USESHOWWINDOW)
        && [SW_SHOWMINIMIZED, SW_MINIMIZE, SW_SHOWMINNOACTIVE]
            .iter()
            .any(|c| c.0 == i32::from(info.wShowWindow))
}

/// 창 위치 (보이기 전, 감춘 채 자리만). 보이기 · 최대화는 `run`.
fn place_window(inner: &Inner, window: WindowPlacement) {
    if window.width <= 0 || window.height <= 0 {
        return;
    }
    let hwnd = inner.hwnd.get();
    inner.maximize.set(window.maximized);
    // 배율이 다른 모니터로 옮겨 가면 WM_DPICHANGED 가 크기를 다시 정한다. 저장한 크기는 이미 그 모니터의
    // 물리 px 라서, 옮긴 뒤 한 번 더 놓는다.
    for _ in 0..2 {
        // SAFETY: 우리 주 창.
        let placed = unsafe {
            SetWindowPos(
                hwnd,
                None,
                window.left,
                window.top,
                window.width,
                window.height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if let Err(error) = placed {
            log_warn!("창 위치 적용 실패: {error}");
            return;
        }
    }
}
