//! 실행 단축키 상주 프로세스 (C-18 LaunchHotkey 일부, LC-11, BR-F-48, NFR-07 · NFR-13 · NFR-18).
//!
//! - 상주 실행 모드 [`run_agent`] (같은 exe 를 `--hotkey-agent [조합]` 으로 실행): 이름 있는 뮤텍스로
//!   사용자 세션당 1개, 보이는 창 없이 메시지 전용 창 1개, `RegisterHotKey(MOD_NOREPEAT)` 로 조합 1개만
//!   등록 (키 입력 감시 없음, NFR-18). `WM_HOTKEY` 마다 현재 exe 를 새 프로세스로 실행하고
//!   `AllowSetForegroundWindow` 로 앞에 뜰 권한을 넘긴다 (누를 때마다 새 창 · 새 프로세스, FR-14 · NFR-07).
//!   조합 변경 메시지 (설정 변경 알림) 를 받으면 다시 등록하고, 새 조합을 다른 프로그램이 쓰면 이전 조합을
//!   유지한다. 등록 실패 (`ERROR_HOTKEY_ALREADY_REGISTERED`) 는 상태 조회에서 `Taken` 으로 보인다 (BR-F-43)
//! - [`ProcessAgent`] (`AgentPort` 실제 구현): 메시지 전용 창을 찾아 상태 묻기 · 조합 변경 · 종료를 하고,
//!   없으면 상주 프로세스를 시작해 창이 뜰 때까지 (5초) 기다린다. 오류를 돌려줄 때 이번에 시작한 상주
//!   프로세스는 남기지 않는다
//! - 창 메시지는 이 앱 창 클래스 ([`AGENT_WINDOW_CLASS`]) 전용 `WM_APP` 범위 번호다
//! - 시험은 다른 인스턴스 이름 ([`AgentInstance::named`], `--agent-instance`) 으로 뮤텍스 · 창을 나누고,
//!   시험 인스턴스는 단축키를 받아도 프로세스를 만들지 않는다 (시험 중 실수로 누른 키가 시험 exe 를
//!   실행하지 않게)
//!
//! 로그온 자동 시작 (Run 값 `"<exe>" --hotkey-agent`) 에는 조합 인수가 없어 기본 조합 (Ctrl+Alt+E) 을
//! 등록한다. 사용자 조합 저장 · 읽기는 설정 (U6) 에서 더한다.

use std::cell::RefCell;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::hotkey::{
    AGENT_ARG, AgentPort, AgentStart, AgentState, HotkeyCombo, HotkeyKey, Registration,
};
use winder_core::startup::ExitCode;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CLASS_ALREADY_EXISTS, ERROR_HOTKEY_ALREADY_REGISTERED, GetLastError, HWND,
    LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::Console::FreeConsole;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, GetExitCodeProcess, OpenProcess, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW,
    TerminateProcess,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    FindWindowExW, GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, TranslateMessage,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WNDCLASSEXW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::boundary::{ShellResultExt, catch_panic, shell_error};
use crate::sync::{OwnedHandle, create_instance_marker};
use crate::{log_error, log_info, log_warn, system};

/// 상주 프로세스 메시지 전용 창 클래스 (자동화 친화 규칙 `Winder.<Component>`, 값 변경 금지).
pub const AGENT_WINDOW_CLASS: &str = "Winder.HotkeyAgent";

/// 실제 상주 프로세스의 인스턴스 이름 (뮤텍스 `Local\Winder.HotkeyAgent` · 창 제목).
pub const AGENT_INSTANCE_NAME: &str = "Winder.HotkeyAgent";

/// 인스턴스 이름 인수 (시험 전용: `--hotkey-agent <조합> --agent-instance <이름>`).
pub const AGENT_INSTANCE_ARG: &str = "--agent-instance";

/// 상태 묻기. 응답 = [`encode_reply`] (0 = 오류).
pub const WM_AGENT_QUERY: u32 = WM_APP + 1;
/// 조합 변경 (설정 변경 알림, BR-F-48). wParam = [`encode_combo`], 응답 = 등록 결과.
pub const WM_AGENT_SET_COMBO: u32 = WM_APP + 2;
/// 종료 (단축키 해제 후 끝냄, BR-F-42).
pub const WM_AGENT_STOP: u32 = WM_APP + 3;

const REPLY_REGISTERED: usize = 1;
const REPLY_TAKEN: usize = 2;
/// 상주 프로세스가 창을 띄울 때까지 기다리는 시간.
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// 상주 프로세스가 끝날 때까지 기다리는 시간.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
/// 창 메시지 응답 제한 (응답 없는 상주 프로세스에 묶이지 않게).
const MESSAGE_TIMEOUT_MS: u32 = 2_000;
/// `RegisterHotKey` ID 2개를 번갈아 쓴다 (새 조합 등록 성공 뒤에 이전 조합 해제).
const HOTKEY_IDS: [i32; 2] = [0x0A01, 0x0A02];

// ---------- 인스턴스 · 인수 ----------

/// 상주 프로세스 식별 (세션당 1개 판정 뮤텍스 `Local\<이름>` + 메시지 전용 창 제목 `<이름>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentInstance(String);

impl AgentInstance {
    /// 실제 상주 프로세스 ([`AGENT_INSTANCE_NAME`]).
    pub fn production() -> Self {
        Self(AGENT_INSTANCE_NAME.to_owned())
    }

    /// 다른 이름 (시험용). 1 ~ 64자의 ASCII 영문자 · 숫자 · `.` · `_` · `-` 만.
    pub fn named(name: &str) -> AppResult<Self> {
        let valid = (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if valid {
            Ok(Self(name.to_owned()))
        } else {
            Err(AppError::unsupported(format!(
                "상주 프로세스 인스턴스 이름이 올바르지 않습니다: {name}"
            )))
        }
    }

    /// 이름.
    pub fn name(&self) -> &str {
        &self.0
    }

    /// 실제 상주 프로세스인지.
    pub fn is_production(&self) -> bool {
        self.0 == AGENT_INSTANCE_NAME
    }

    /// 세션당 1개 판정 뮤텍스 이름.
    pub fn mutex_name(&self) -> String {
        format!(r"Local\{}", self.0)
    }
}

/// 상주 실행 모드 인수.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentArgs {
    /// 등록할 조합 (`None` = 기본 조합 Ctrl+Alt+E).
    pub combo: Option<HotkeyCombo>,
    /// 인스턴스.
    pub instance: AgentInstance,
}

impl AgentArgs {
    /// 실제 상주 프로세스 인수 (`winder_core::startup::LaunchMode::HotkeyAgent` 의 조합).
    pub fn production(combo: Option<HotkeyCombo>) -> Self {
        Self {
            combo,
            instance: AgentInstance::production(),
        }
    }

    /// `argv[0]` 을 뺀 인수 해석: 첫 인수가 `--hotkey-agent` 일 때만 `Some`. 이어지는 인수 중
    /// `--agent-instance <이름>` 은 인스턴스, 그 밖 첫 인수는 조합 (잘못된 조합 = 기본 조합).
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Option<Self> {
        let (first, rest) = args.split_first()?;
        if !first.as_ref().eq_ignore_ascii_case(AGENT_ARG) {
            return None;
        }
        let mut parsed = Self::production(None);
        let mut combo_seen = false;
        let mut iter = rest.iter().map(AsRef::as_ref);
        while let Some(arg) = iter.next() {
            if arg.eq_ignore_ascii_case(AGENT_INSTANCE_ARG) {
                if let Some(instance) = iter.next().and_then(|n| AgentInstance::named(n).ok()) {
                    parsed.instance = instance;
                }
            } else if !combo_seen {
                combo_seen = true;
                parsed.combo = arg.parse().ok();
            }
        }
        Some(parsed)
    }
}

/// 상주 프로세스 명령줄: `"<exe>" --hotkey-agent <조합> [--agent-instance <이름>]`.
pub fn agent_command_line(exe: &Path, combo: HotkeyCombo, instance: &AgentInstance) -> String {
    let mut line = format!("\"{}\" {AGENT_ARG} {combo}", exe.display());
    if !instance.is_production() {
        line.push_str(&format!(" {AGENT_INSTANCE_ARG} {}", instance.name()));
    }
    line
}

// ---------- 조합 · 응답 부호화 (창 메시지 인수) ----------

fn modifiers_of(combo: HotkeyCombo) -> HOT_KEY_MODIFIERS {
    let mut modifiers = HOT_KEY_MODIFIERS(0);
    if combo.ctrl {
        modifiers |= MOD_CONTROL;
    }
    if combo.alt {
        modifiers |= MOD_ALT;
    }
    if combo.shift {
        modifiers |= MOD_SHIFT;
    }
    modifiers
}

/// 가상 키 → 허용 키 (문자 · 숫자 · F1 ~ F24).
fn key_from_vk(vk: u16) -> Option<HotkeyKey> {
    match vk {
        0x41..=0x5A => Some(HotkeyKey::Letter(char::from(vk as u8))),
        0x30..=0x39 => Some(HotkeyKey::Digit((vk - 0x30) as u8)),
        0x70..=0x87 => Some(HotkeyKey::Function((vk - 0x6F) as u8)),
        _ => None,
    }
}

/// 조합 → 메시지 인수 (가상 키 | 수정 키 << 16).
pub fn encode_combo(combo: HotkeyCombo) -> usize {
    usize::from(combo.key.vk()) | ((modifiers_of(combo).0 as usize) << 16)
}

/// [`encode_combo`] 의 역. 허용하지 않는 조합 (BR-F-47) 이면 `None`.
pub fn decode_combo(code: usize) -> Option<HotkeyCombo> {
    let vk = u16::try_from(code & 0xFFFF).ok()?;
    let modifiers = (code >> 16) as u32;
    let combo = HotkeyCombo {
        ctrl: modifiers & MOD_CONTROL.0 != 0,
        alt: modifiers & MOD_ALT.0 != 0,
        shift: modifiers & MOD_SHIFT.0 != 0,
        win: false,
        key: key_from_vk(vk)?,
    };
    combo.validate().ok().map(|()| combo)
}

/// 상태 응답: 등록 상태 (1 = 등록, 2 = 다른 프로그램이 사용 중) | 조합 << 8.
pub fn encode_reply(registered: bool, combo: HotkeyCombo) -> usize {
    let state = if registered {
        REPLY_REGISTERED
    } else {
        REPLY_TAKEN
    };
    state | (encode_combo(combo) << 8)
}

/// [`encode_reply`] 의 역 (0 · 알 수 없는 값 = `None`).
pub fn decode_reply(reply: usize) -> Option<AgentState> {
    let combo = decode_combo(reply >> 8)?;
    match reply & 0xFF {
        REPLY_REGISTERED => Some(AgentState::Registered(combo)),
        REPLY_TAKEN => Some(AgentState::Taken(combo)),
        _ => None,
    }
}

// ---------- 상주 실행 모드 ----------

/// 상주 실행 모드 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentExit {
    /// 종료 요청으로 끝남.
    Stopped,
    /// 같은 인스턴스가 이미 실행 중이라 바로 끝남 (세션당 1개, BR-F-48).
    AlreadyRunning,
    /// 시작 실패 (창 · 뮤텍스).
    Failed(AppError),
}

impl AgentExit {
    /// 프로세스 종료 코드: 끝남 · 이미 실행 중 = 0, 시작 실패 = 3.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            AgentExit::Stopped | AgentExit::AlreadyRunning => ExitCode::Normal,
            AgentExit::Failed(_) => ExitCode::StartupFailed,
        }
    }
}

/// 상주 창 상태 (창을 만든 스레드 전용).
struct AgentWindow {
    hwnd: HWND,
    /// 마지막으로 등록했거나 등록하려던 조합.
    combo: HotkeyCombo,
    /// 등록된 ID (`None` = 다른 프로그램이 사용 중이라 등록 못 함).
    registered: Option<i32>,
    /// `WM_HOTKEY` 때 실행할 exe (`None` = 시험 인스턴스: 실행 안 함).
    launch: Option<PathBuf>,
}

thread_local! {
    static AGENT: RefCell<Option<AgentWindow>> = const { RefCell::new(None) };
}

/// 상주 실행 모드 (BR-F-48). 종료 요청을 받을 때까지 돌아오지 않는다.
pub fn run_agent(args: &AgentArgs) -> AgentExit {
    let combo = args.combo.unwrap_or(HotkeyCombo::DEFAULT);
    let marker = match create_instance_marker(&args.instance.mutex_name()) {
        Ok(Some(marker)) => marker,
        Ok(None) => {
            log_info!(
                "실행 단축키 상주 프로세스가 이미 실행 중이라 끝냅니다 ({})",
                args.instance.name()
            );
            return AgentExit::AlreadyRunning;
        }
        Err(error) => return AgentExit::Failed(error),
    };
    // 콘솔 하위 시스템 빌드 (debug) 를 로그온 자동 시작으로 띄워도 콘솔 창이 남지 않게 (보이는 창 없음,
    // NFR-18). 콘솔이 없으면 (release 창 하위 시스템 · CREATE_NO_WINDOW) 아무 일도 없다.
    // SAFETY: 인수 없는 호출, 이 프로세스의 콘솔 연결만 끊는다.
    let _ = unsafe { FreeConsole() };
    let hwnd = match create_agent_window(&args.instance) {
        Ok(hwnd) => hwnd,
        Err(error) => {
            log_error!("실행 단축키 상주 창을 만들지 못했습니다: {error}");
            return AgentExit::Failed(error);
        }
    };
    let launch = if args.instance.is_production() {
        system::exe_path().ok()
    } else {
        None
    };
    let registered = match register(hwnd, HOTKEY_IDS[0], combo) {
        Ok(Registration::Registered) => Some(HOTKEY_IDS[0]),
        Ok(Registration::Taken) => {
            log_warn!("실행 단축키 {combo} 를 다른 프로그램이 사용 중이라 등록하지 못했습니다");
            None
        }
        Err(error) => {
            log_warn!("실행 단축키 {combo} 등록 실패: {error}");
            None
        }
    };
    AGENT.with(|slot| {
        *slot.borrow_mut() = Some(AgentWindow {
            hwnd,
            combo,
            registered,
            launch,
        });
    });
    log_info!(
        "실행 단축키 상주 프로세스 시작: {combo} ({}), 인스턴스 {}",
        if registered.is_some() {
            "등록"
        } else {
            "등록 못 함"
        },
        args.instance.name()
    );
    let mut msg = MSG::default();
    loop {
        // SAFETY: 이 스레드의 메시지 큐, msg 는 지역 변수.
        let got = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if got.0 <= 0 {
            break;
        }
        // SAFETY: 방금 받은 메시지를 그대로 넘긴다.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // 창이 이미 없어졌어도 (WM_DESTROY 에서 해제) 남은 등록이 있으면 해제한다.
    if let Some(window) = AGENT.with(|slot| slot.borrow_mut().take()) {
        unregister_all(window.hwnd);
        // SAFETY: 이 스레드가 만든 창 (이미 없으면 실패를 무시).
        let _ = unsafe { DestroyWindow(window.hwnd) };
    }
    drop(marker);
    log_info!("실행 단축키 상주 프로세스 끝 ({})", args.instance.name());
    AgentExit::Stopped
}

fn register(hwnd: HWND, id: i32, combo: HotkeyCombo) -> AppResult<Registration> {
    // SAFETY: 이 스레드의 창, 앱 범위 ID, 검증된 조합 (수정 키 + 문자 · 숫자 · F 키).
    let result = unsafe {
        RegisterHotKey(
            Some(hwnd),
            id,
            modifiers_of(combo) | MOD_NOREPEAT,
            u32::from(combo.key.vk()),
        )
    };
    match result {
        Ok(()) => Ok(Registration::Registered),
        Err(error) if error.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => {
            Ok(Registration::Taken)
        }
        Err(error) => Err(shell_error(
            error.code(),
            format!("실행 단축키 {combo} 등록"),
        )),
    }
}

fn unregister_all(hwnd: HWND) {
    for id in HOTKEY_IDS {
        // SAFETY: 이 스레드의 창 (등록되지 않은 ID 면 실패를 무시).
        let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
    }
}

static CLASS: OnceLock<Result<(), String>> = OnceLock::new();

fn create_agent_window(instance: &AgentInstance) -> AppResult<HWND> {
    // SAFETY: 이 exe 모듈 핸들 조회 (해제 불필요).
    let module = unsafe { GetModuleHandleW(None) }.or_shell("모듈 핸들 조회")?;
    let class_name = HSTRING::from(AGENT_WINDOW_CLASS);
    let registered = CLASS.get_or_init(|| {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(agent_wndproc),
            hInstance: module.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        // SAFETY: 크기를 채운 구조체, 클래스 이름 문자열은 호출 동안 유효 (등록 시 복사됨).
        let atom = unsafe { RegisterClassExW(&class) };
        // SAFETY: 바로 앞 RegisterClassExW 의 마지막 오류.
        if atom != 0 || unsafe { GetLastError() } == ERROR_CLASS_ALREADY_EXISTS {
            Ok(())
        } else {
            // check:diagnostic-context: 작업 실패 이유 (로그 문맥).
            Err("창 클래스 등록 실패".to_owned())
        }
    });
    if let Err(reason) = registered {
        return Err(AppError::io(format!("{reason}: {AGENT_WINDOW_CLASS}")));
    }
    // SAFETY: 등록한 클래스, 메시지 전용 창 (부모 HWND_MESSAGE), 문자열은 호출 동안 유효.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class_name,
            &HSTRING::from(instance.name()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        )
    }
    .or_shell("메시지 전용 창 만들기")
}

extern "system" fn agent_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = catch_panic("실행 단축키 상주 창", || {
        handle_message(hwnd, msg, wparam)
    });
    match handled {
        Ok(Some(result)) => result,
        Ok(None) | Err(_) => {
            // SAFETY: 받은 메시지를 그대로 기본 처리에 넘긴다.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn with_agent<T>(f: impl FnOnce(&mut AgentWindow) -> T) -> Option<T> {
    AGENT.with(|slot| slot.try_borrow_mut().ok()?.as_mut().map(f))
}

fn handle_message(hwnd: HWND, msg: u32, wparam: WPARAM) -> Option<LRESULT> {
    match msg {
        WM_HOTKEY => {
            let launch =
                with_agent(|w| (w.registered == Some(wparam.0 as i32)).then(|| w.launch.clone()))
                    .flatten();
            match launch {
                Some(Some(exe)) => launch_window(&exe),
                Some(None) => log_info!("시험 인스턴스 단축키 수신 (프로세스를 만들지 않음)"),
                None => {}
            }
            Some(LRESULT(0))
        }
        WM_AGENT_QUERY => {
            let reply = with_agent(|w| encode_reply(w.registered.is_some(), w.combo)).unwrap_or(0);
            Some(LRESULT(reply as isize))
        }
        WM_AGENT_SET_COMBO => Some(LRESULT(set_combo(hwnd, wparam.0) as isize)),
        WM_AGENT_STOP | WM_CLOSE => {
            // 빌림을 놓은 뒤 없앤다 (DestroyWindow 가 WM_DESTROY 로 다시 들어옴).
            // SAFETY: 이 스레드가 만든 창.
            let _ = unsafe { DestroyWindow(hwnd) };
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            unregister_all(hwnd);
            with_agent(|w| w.registered = None);
            // SAFETY: 이 스레드의 메시지 루프를 끝낸다.
            unsafe { PostQuitMessage(0) };
            Some(LRESULT(0))
        }
        _ => None,
    }
}

/// 조합 변경 (BR-F-41 · 48): 새 조합을 다른 ID 로 등록한 뒤 이전 조합을 해제한다. 새 조합을 다른 프로그램이
/// 쓰면 이전 상태를 그대로 둔다. 응답 = 등록 · 사용 중 (0 = 잘못된 조합 · 오류).
fn set_combo(hwnd: HWND, code: usize) -> usize {
    let Some(combo) = decode_combo(code) else {
        return 0;
    };
    let Some((current, registered)) = with_agent(|w| (w.combo, w.registered)) else {
        return 0;
    };
    if registered.is_some() && current == combo {
        return REPLY_REGISTERED;
    }
    let next_id = if registered == Some(HOTKEY_IDS[0]) {
        HOTKEY_IDS[1]
    } else {
        HOTKEY_IDS[0]
    };
    match register(hwnd, next_id, combo) {
        Ok(Registration::Registered) => {
            if let Some(old) = registered {
                // SAFETY: 이 스레드의 창에 등록했던 ID.
                let _ = unsafe { UnregisterHotKey(Some(hwnd), old) };
            }
            with_agent(|w| {
                w.combo = combo;
                w.registered = Some(next_id);
            });
            log_info!("실행 단축키를 {combo} 로 다시 등록했습니다");
            REPLY_REGISTERED
        }
        Ok(Registration::Taken) => {
            log_warn!(
                "실행 단축키 {combo} 를 다른 프로그램이 사용 중이라 이전 조합 {current} 를 유지합니다"
            );
            REPLY_TAKEN
        }
        Err(error) => {
            log_warn!("실행 단축키 {combo} 다시 등록 실패: {error}");
            0
        }
    }
}

/// 새 Winder 창 실행 (`WM_HOTKEY`): 현재 exe 를 새 프로세스로 + 앞에 뜰 권한 넘기기.
fn launch_window(exe: &Path) {
    match spawn_process(
        exe,
        &format!("\"{}\"", exe.display()),
        PROCESS_CREATION_FLAGS(0),
        None,
    ) {
        Ok((process, pid)) => {
            // SAFETY: 방금 만든 프로세스 ID (단축키를 받은 이 프로세스가 앞 창 권한을 넘긴다).
            let _ = unsafe { AllowSetForegroundWindow(pid) };
            drop(process);
        }
        Err(error) => log_error!("실행 단축키로 새 창을 열지 못했습니다: {error}"),
    }
}

/// 프로세스 시작 (핸들 상속 없음). 반환 = 프로세스 핸들 · ID.
pub(crate) fn spawn_process(
    exe: &Path,
    command_line: &str,
    flags: PROCESS_CREATION_FLAGS,
    current_dir: Option<&Path>,
) -> AppResult<(OwnedHandle, u32)> {
    let mut command: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    let application = HSTRING::from(exe.as_os_str());
    let directory = current_dir.map(|d| HSTRING::from(d.as_os_str()));
    let directory_ptr = directory
        .as_ref()
        .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr()));
    // SAFETY: exe 경로 · 쓰기 가능한 명령줄 버퍼 · 시작 정보 · 결과 구조체는 모두 호출 동안 유효한 지역 값.
    unsafe {
        CreateProcessW(
            &application,
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            flags,
            None,
            directory_ptr,
            &startup,
            &mut info,
        )
    }
    .or_shell("프로세스 시작")?;
    // SAFETY: CreateProcessW 가 돌려준 스레드 핸들 (쓰지 않으므로 바로 닫음).
    let _ = unsafe { CloseHandle(info.hThread) };
    // SAFETY: CreateProcessW 가 돌려준 프로세스 핸들, 소유권을 넘긴다.
    let process = unsafe { OwnedHandle::from_raw(info.hProcess) }
        .ok_or_else(|| AppError::io("프로세스 핸들 없음"))?;
    Ok((process, info.dwProcessId))
}

// ---------- AgentPort 실제 구현 ----------

/// 상주 프로세스 제어 (`AgentPort`, BR-F-41 · 42 · 43 · 48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessAgent {
    exe: PathBuf,
    instance: AgentInstance,
}

impl ProcessAgent {
    /// `exe` 를 상주 실행 모드로 시작하는 제어기.
    pub fn new(exe: PathBuf, instance: AgentInstance) -> Self {
        Self { exe, instance }
    }

    /// 현재 exe · 실제 인스턴스.
    pub fn for_current_exe() -> AppResult<Self> {
        Ok(Self::new(system::exe_path()?, AgentInstance::production()))
    }

    /// 인스턴스.
    pub fn instance(&self) -> &AgentInstance {
        &self.instance
    }

    /// 실행 중인 상주 프로세스의 프로세스 ID (없으면 `None`).
    pub fn running_pid(&self) -> Option<u32> {
        let hwnd = self.find_window()?;
        let mut pid = 0u32;
        // SAFETY: 찾은 창 핸들 (이미 없어졌으면 0 을 돌려줌), out 변수는 지역.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        (pid != 0).then_some(pid)
    }

    fn find_window(&self) -> Option<HWND> {
        // SAFETY: 메시지 전용 창 범위에서 클래스 · 제목 문자열로 찾는다 (문자열은 호출 동안 유효).
        unsafe {
            FindWindowExW(
                Some(HWND_MESSAGE),
                None,
                &HSTRING::from(AGENT_WINDOW_CLASS),
                &HSTRING::from(self.instance.name()),
            )
        }
        .ok()
        .filter(|hwnd| !hwnd.is_invalid())
    }

    fn send(hwnd: HWND, msg: u32, wparam: usize) -> AppResult<usize> {
        let mut reply = 0usize;
        // SAFETY: 찾은 창에 응답 제한을 두고 보낸다 (창이 없어졌으면 실패로 돌아옴), out 변수는 지역.
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                msg,
                WPARAM(wparam),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                MESSAGE_TIMEOUT_MS,
                Some(&mut reply),
            )
        };
        if sent.0 == 0 {
            return Err(AppError::io(
                "실행 단축키 상주 프로세스가 응답하지 않습니다",
            ));
        }
        Ok(reply)
    }

    fn query(hwnd: HWND) -> AppResult<AgentState> {
        let reply = Self::send(hwnd, WM_AGENT_QUERY, 0)?;
        decode_reply(reply).ok_or_else(|| {
            AppError::io(format!(
                "상주 프로세스 상태 응답을 읽지 못했습니다 ({reply})"
            ))
        })
    }

    fn set_combo(hwnd: HWND, combo: HotkeyCombo) -> AppResult<Registration> {
        match Self::send(hwnd, WM_AGENT_SET_COMBO, encode_combo(combo))? {
            REPLY_REGISTERED => Ok(Registration::Registered),
            REPLY_TAKEN => Ok(Registration::Taken),
            other => Err(AppError::io(format!(
                "상주 프로세스가 조합 {combo} 를 다시 등록하지 못했습니다 (응답 {other})"
            ))),
        }
    }

    fn window_pid(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: 찾은 창 핸들, out 변수는 지역.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        pid
    }

    /// 상주 프로세스를 시작해 창이 뜰 때까지 기다린다 (BR-F-48).
    fn start(&self, combo: HotkeyCombo) -> AppResult<AgentStart> {
        let command = agent_command_line(&self.exe, combo, &self.instance);
        let (process, pid) =
            spawn_process(&self.exe, &command, CREATE_NO_WINDOW, self.exe.parent())?;
        let deadline = Instant::now() + START_TIMEOUT;
        let mut exited = None;
        loop {
            if let Some(hwnd) = self.find_window() {
                let ours = Self::window_pid(hwnd) == pid;
                let result = if ours {
                    Self::query(hwnd).and_then(|state| match state {
                        AgentState::Registered(c) if c == combo => Ok(Registration::Registered),
                        AgentState::Taken(_) => Ok(Registration::Taken),
                        _ => Self::set_combo(hwnd, combo),
                    })
                } else {
                    // 그사이 다른 상주 프로세스가 먼저 떴다 (우리 것은 이미 실행 중이라 끝남).
                    Self::set_combo(hwnd, combo)
                };
                return match result {
                    Ok(registration) => Ok(AgentStart {
                        started: ours,
                        registration,
                    }),
                    Err(error) => {
                        if ours {
                            terminate(&process);
                        }
                        Err(error)
                    }
                };
            }
            if exited.is_none() && process.wait(Some(Duration::ZERO)) {
                exited = Some(exit_code(&process));
            }
            if Instant::now() >= deadline {
                if exited.is_none() {
                    terminate(&process);
                }
                return Err(AppError::io(match exited {
                    Some(code) => format!(
                        "실행 단축키 상주 프로세스가 시작 직후 끝났습니다 (종료 코드 {code})"
                    ),
                    None => "실행 단축키 상주 프로세스가 5초 안에 준비되지 않았습니다".to_owned(),
                }));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn exit_code(process: &OwnedHandle) -> u32 {
    let mut code = 0u32;
    // SAFETY: 소유한 프로세스 핸들, out 변수는 지역.
    let _ = unsafe { GetExitCodeProcess(process.raw(), &mut code) };
    code
}

fn terminate(process: &OwnedHandle) {
    // SAFETY: 이번에 시작한 프로세스의 핸들 (CreateProcessW 가 준 전체 권한).
    let _ = unsafe { TerminateProcess(process.raw(), 1) };
    process.wait(Some(STOP_TIMEOUT));
}

impl AgentPort for ProcessAgent {
    fn start_or_reregister(&mut self, combo: HotkeyCombo) -> AppResult<AgentStart> {
        combo
            .validate()
            .map_err(|e| AppError::unsupported(format!("실행 단축키 조합 {combo}: {e}")))?;
        match self.find_window() {
            Some(hwnd) => Ok(AgentStart {
                started: false,
                registration: Self::set_combo(hwnd, combo)?,
            }),
            None => self.start(combo),
        }
    }

    fn stop(&mut self) -> AppResult<()> {
        // 같은 인스턴스가 여럿일 일은 없지만 (뮤텍스), 남김없이 끝낸다.
        for _ in 0..3 {
            let Some(hwnd) = self.find_window() else {
                return Ok(());
            };
            let pid = Self::window_pid(hwnd);
            // SAFETY: 찾은 창의 프로세스를 대기 · 조회 권한으로만 연다 (실패하면 창이 없어지기를 기다림).
            let process = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                )
            }
            .ok()
            // SAFETY: OpenProcess 가 돌려준 핸들, 소유권을 넘긴다.
            .and_then(|h| unsafe { OwnedHandle::from_raw(h) });
            // SAFETY: 찾은 창에 종료 요청을 게시한다 (창이 이미 없어졌으면 실패를 무시).
            let _ = unsafe { PostMessageW(Some(hwnd), WM_AGENT_STOP, WPARAM(0), LPARAM(0)) };
            let stopped = match &process {
                Some(process) => process.wait(Some(STOP_TIMEOUT)),
                None => {
                    let deadline = Instant::now() + STOP_TIMEOUT;
                    while self.find_window() == Some(hwnd) && Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    self.find_window() != Some(hwnd)
                }
            };
            if !stopped {
                return Err(AppError::io(format!(
                    "실행 단축키 상주 프로세스 (PID {pid}) 가 5초 안에 끝나지 않았습니다"
                )));
            }
        }
        match self.find_window() {
            None => Ok(()),
            Some(_) => Err(AppError::io(
                "실행 단축키 상주 프로세스가 계속 남아 있습니다",
            )),
        }
    }

    fn state(&self) -> AppResult<AgentState> {
        match self.find_window() {
            None => Ok(AgentState::NotRunning),
            Some(hwnd) => Self::query(hwnd),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_and_replies_round_trip() {
        for text in [
            "Ctrl+Alt+E",
            "Ctrl+Shift+1",
            "Alt+Shift+F24",
            "Ctrl+Alt+Shift+F11",
        ] {
            let combo: HotkeyCombo = text.parse().unwrap();
            assert_eq!(decode_combo(encode_combo(combo)), Some(combo), "{text}");
            assert_eq!(
                decode_reply(encode_reply(true, combo)),
                Some(AgentState::Registered(combo))
            );
            assert_eq!(
                decode_reply(encode_reply(false, combo)),
                Some(AgentState::Taken(combo))
            );
        }
        // 단일 수정 키 · 허용 밖 키는 받지 않는다 (BR-F-47).
        assert_eq!(decode_combo(0x45 | (2 << 16)), None);
        assert_eq!(decode_combo(0x20 | (3 << 16)), None);
        assert_eq!(decode_reply(0), None);
    }

    #[test]
    fn agent_args_parse_combo_and_instance() {
        assert_eq!(AgentArgs::parse(&["C:\\x"]), None);
        assert_eq!(
            AgentArgs::parse(&["--hotkey-agent"]),
            Some(AgentArgs::production(None))
        );
        let parsed = AgentArgs::parse(&[
            "--HOTKEY-AGENT",
            "ctrl+alt+shift+f11",
            "--agent-instance",
            "Winder.Test-1",
        ])
        .unwrap();
        assert_eq!(parsed.combo, Some("Ctrl+Alt+Shift+F11".parse().unwrap()));
        assert_eq!(parsed.instance.name(), "Winder.Test-1");
        assert!(!parsed.instance.is_production());
        assert_eq!(
            AgentArgs::parse(&["--hotkey-agent", "ctrl+e"])
                .unwrap()
                .combo,
            None
        );
        assert!(AgentInstance::named("bad name").is_err());
        assert!(AgentInstance::named("").is_err());
    }

    #[test]
    fn command_line_quotes_the_exe_and_adds_the_test_instance() {
        let exe = Path::new(r"C:\a b\winder.exe");
        assert_eq!(
            agent_command_line(exe, HotkeyCombo::DEFAULT, &AgentInstance::production()),
            r#""C:\a b\winder.exe" --hotkey-agent Ctrl+Alt+E"#
        );
        let test = AgentInstance::named("T.1").unwrap();
        assert_eq!(
            agent_command_line(exe, HotkeyCombo::DEFAULT, &test),
            r#""C:\a b\winder.exe" --hotkey-agent Ctrl+Alt+E --agent-instance T.1"#
        );
        assert_eq!(test.mutex_name(), r"Local\T.1");
    }
}
