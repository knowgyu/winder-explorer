//! U6 설정 · 세션 화면 연결 (LC-59 SessionKeeper · LC-60 SettingsSync · LC-61 RestoreOffer, 계획 Step G8 ~ G10).
//!
//! - 시작 ([`startup`]): 설정 · 키 표 반영, 마지막 보기 모드, 복원 (`--restore`), 첫 배너, 세션 켜기
//! - 세션 저장 (BR-G-31): 1초 타이머가 세션 내용을 만들어 바뀌었으면 [`SessionClock`] 으로 2초 지연 뒤 쓰기 요청.
//!   쓰기 · 삭제 · 주인 없는 세션 찾기 = 전용 작업 스레드 1개 ([`Job`], UI 스레드 파일 입출력 없음)
//! - 정상 종료 ([`shutdown`]): 마지막 레이아웃을 설정에 넣어 저장, 작업 스레드를 끝낸 뒤 자기 세션 파일 삭제
//! - 설정 저장 · 다른 창 알림 (BR-G-40): 작업 스레드가 원자 저장 성공 뒤 등록 메시지를 모든 최상위 창에
//!   보낸다 (wParam = 보낸 프로세스 ID). 받은 창은 작업 스레드에서 설정을 다시 읽어 `SettingsReloaded`
//! - 복원 제안 [복원] = 세션 파일마다 새 창 (`--restore <이름>`), [버리기] = 파일 삭제

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Instant;

use winder_core::session::{SessionClock, SessionFile, WindowPlacement, classify_orphans};
use winder_core::settings::{LastLayout, Settings, keymap_with};
use winder_core::state::{Command, Effect};
use winder_core::strings::{StrKey, text_with};
use winder_core::task::PaneId;
use winder_core::view::ViewMode;
use winder_shell::settings::{self as files, ConfigPaths};
use winder_shell::{log_debug, log_warn, system};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowPlacement, HWND_BROADCAST, KillTimer, PostMessageW, RegisterWindowMessageW, SW_HIDE,
    SW_SHOWMAXIMIZED, SetTimer, SetWindowPlacement, WINDOWPLACEMENT,
};
use windows::core::w;

use super::{Inner, dispatch};
use crate::ids::{TIMER_SESSION, TIMER_SESSION_DUE};
use crate::win::{Sender, UiEvent};

/// 창 위치 변경 확인 간격 (ms, 명령 없이 바뀌는 값).
const TICK_MS: u32 = 1000;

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

    match restore {
        Some(file) => apply_restore(inner, file),
        None => {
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
    place_window(inner.hwnd.get(), file.window);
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

fn placement(hwnd: HWND) -> WindowPlacement {
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: 우리 주 창, 크기를 채운 지역 구조체.
    if unsafe { GetWindowPlacement(hwnd, &mut wp) }.is_err() {
        return WindowPlacement::default();
    }
    let r = wp.rcNormalPosition;
    WindowPlacement {
        left: r.left,
        top: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
        maximized: wp.showCmd == SW_SHOWMAXIMIZED.0 as u32,
    }
}

/// 복원 창 위치 (보이기 전). 최대화 = 바로 최대화로 보임, 그 밖 = 감춘 채 위치만 (보이기는 `run`).
fn place_window(hwnd: HWND, window: WindowPlacement) {
    if window.width <= 0 || window.height <= 0 {
        return;
    }
    let show = if window.maximized {
        SW_SHOWMAXIMIZED
    } else {
        SW_HIDE
    };
    let wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: show.0 as u32,
        rcNormalPosition: windows::Win32::Foundation::RECT {
            left: window.left,
            top: window.top,
            right: window.left + window.width,
            bottom: window.top + window.height,
        },
        ..Default::default()
    };
    // SAFETY: 우리 주 창, 크기를 채운 지역 구조체.
    if let Err(error) = unsafe { SetWindowPlacement(hwnd, &wp) } {
        log_warn!("복원 창 위치 적용 실패: {error}");
    }
}
