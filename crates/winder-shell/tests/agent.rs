//! 실행 단축키 상주 프로세스 시험 (M14, AC-20-2 · AC-20-3, BR-F-41 ~ 43 · 48, NFR-07 · NFR-13 · NFR-18).
//!
//! `harness = false`: 이 시험 exe 를 `--hotkey-agent <조합> --agent-instance <이름>` 으로 다시 실행해
//! 상주 프로세스로 쓴다 (`main` 이 인수를 보고 상주 실행 모드로 들어감).
//!
//! - 키 입력은 보내지 않는다 (다른 앱에 키가 가지 않음). 조합이 잡혀 있는지는 이 프로세스가 같은 조합을
//!   잠깐 등록해 보는 방법 (`ERROR_HOTKEY_ALREADY_REGISTERED`) 으로 확인한다
//! - 시험 전용 조합 (Ctrl+Alt+Shift+F6 ~ F11 중 비어 있는 2개), 시험 전용 인스턴스 이름 (프로세스별 뮤텍스 ·
//!   창 제목). 시험 인스턴스는 단축키를 받아도 프로세스를 만들지 않는다
//! - 레지스트리는 `HKCU\Software\Winder\Test` 아래만. 끝나면 상주 프로세스 · 시험 키를 정리하고, 실제
//!   `Run` 값 · 실제 백업이 시험 전후로 같은지 확인한다

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use winder_core::hotkey::{
    APP_SUBKEY, AgentPort, AgentStart, AgentState, BACKUP_VALUE_NAME, HotkeyCombo, HotkeyStatus,
    RUN_SUBKEY, RUN_VALUE_NAME, Registration, RegistryPort, RunValueState, load_backup,
    read_run_value, run_value_for,
};
use winder_shell::agent::{
    AgentArgs, AgentExit, AgentInstance, ProcessAgent, agent_command_line, encode_combo, run_agent,
};
use winder_shell::hotkey::LaunchHotkey;
use winder_shell::metrics::process_memory_usage;
use winder_shell::registry::{
    HkcuRegistry, TEST_ROOT, delete_key_if_empty, delete_test_tree, key_exists,
};
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::BOOL;

/// 시험 함수.
type TestFn = fn(&Env);

/// 이미 실행 중이라 끝난 상주 프로세스의 종료 코드 (이 시험 exe 에서만 구분용).
const ALREADY_RUNNING_CODE: u8 = 10;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(agent) = AgentArgs::parse(&args) {
        return match run_agent(&agent) {
            AgentExit::Stopped => ExitCode::SUCCESS,
            AgentExit::AlreadyRunning => ExitCode::from(ALREADY_RUNNING_CODE),
            AgentExit::Failed(_) => ExitCode::from(3),
        };
    }
    let filter = args.iter().find(|a| !a.starts_with('-')).cloned();
    let tests: [(&str, TestFn); 4] = [
        (
            "starts_registers_reregisters_and_stops",
            starts_registers_reregisters_and_stops,
        ),
        (
            "only_one_agent_runs_per_session",
            only_one_agent_runs_per_session,
        ),
        (
            "a_taken_combination_keeps_the_previous_one",
            a_taken_combination_keeps_the_previous_one,
        ),
        (
            "enable_and_disable_with_the_test_key_and_a_real_agent",
            enable_and_disable_with_the_test_key_and_a_real_agent,
        ),
    ];
    let real_before = real_state();
    let env = Env::new();
    println!(
        "\nrunning {} tests (instance {}, combos {} / {})",
        tests.len(),
        env.instance.name(),
        env.combos[0],
        env.combos[1]
    );
    let mut failed = Vec::new();
    for (name, test) in tests {
        if filter.as_deref().is_some_and(|f| !name.contains(f)) {
            continue;
        }
        let result = catch_unwind(AssertUnwindSafe(|| test(&env)));
        // 실패해도 다음 시험이 깨끗한 상태에서 시작하도록 상주 프로세스를 끝낸다.
        let cleanup = env.agent().stop();
        match (result, cleanup) {
            (Ok(()), Ok(())) => println!("test {name} ... ok"),
            (Ok(()), Err(error)) => {
                println!("test {name} ... FAILED (정리 실패: {error})");
                failed.push(name);
            }
            (Err(_), _) => {
                println!("test {name} ... FAILED");
                failed.push(name);
            }
        }
    }
    let leftover = env.agent().state();
    if leftover != Ok(AgentState::NotRunning) {
        println!("남은 상주 프로세스: {leftover:?}");
        failed.push("cleanup");
    }
    if real_state() != real_before {
        println!("실제 Run 값 또는 백업이 바뀜");
        failed.push("real registry untouched");
    }
    if failed.is_empty() {
        println!("\ntest result: ok. {} passed", tests.len());
        ExitCode::SUCCESS
    } else {
        println!("\ntest result: FAILED. {failed:?}");
        ExitCode::FAILURE
    }
}

struct Env {
    exe: PathBuf,
    instance: AgentInstance,
    combos: [HotkeyCombo; 2],
}

impl Env {
    fn new() -> Self {
        let free: Vec<HotkeyCombo> = (6..=11)
            .rev()
            .map(|n| format!("Ctrl+Alt+Shift+F{n}").parse().unwrap())
            .filter(|c| is_free(*c))
            .collect();
        assert!(
            free.len() >= 2,
            "시험 조합 Ctrl+Alt+Shift+F6 ~ F11 중 2개가 비어 있어야 함"
        );
        Self {
            exe: std::env::current_exe().unwrap(),
            instance: AgentInstance::named(&format!("Winder.Test.Agent.{}", std::process::id()))
                .unwrap(),
            combos: [free[0], free[1]],
        }
    }

    fn agent(&self) -> ProcessAgent {
        ProcessAgent::new(self.exe.clone(), self.instance.clone())
    }
}

fn modifiers_and_vk(combo: HotkeyCombo) -> (HOT_KEY_MODIFIERS, u32) {
    let code = encode_combo(combo);
    (
        HOT_KEY_MODIFIERS((code >> 16) as u32),
        (code & 0xFFFF) as u32,
    )
}

/// 이 프로세스가 조합을 잠깐 등록해 본다: 성공 = 아무도 안 잡고 있음 (바로 해제).
fn is_free(combo: HotkeyCombo) -> bool {
    const PROBE_ID: i32 = 0x0B30;
    let (modifiers, vk) = modifiers_and_vk(combo);
    // SAFETY: 이 스레드에 묶인 등록 (창 없음), 시험 범위 ID.
    let registered = unsafe { RegisterHotKey(None, PROBE_ID, modifiers | MOD_NOREPEAT, vk) };
    if registered.is_ok() {
        // SAFETY: 방금 등록한 ID.
        let _ = unsafe { UnregisterHotKey(None, PROBE_ID) };
    }
    registered.is_ok()
}

/// "다른 프로그램" 역할: 이 프로세스가 조합을 잡고 있다가 버리면 해제.
struct Held(i32);

impl Held {
    fn new(combo: HotkeyCombo) -> Self {
        const HELD_ID: i32 = 0x0B31;
        let (modifiers, vk) = modifiers_and_vk(combo);
        // SAFETY: 이 스레드에 묶인 등록 (창 없음), 시험 범위 ID.
        unsafe { RegisterHotKey(None, HELD_ID, modifiers | MOD_NOREPEAT, vk) }.unwrap();
        Self(HELD_ID)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: new 에서 이 스레드가 등록한 ID.
        let _ = unsafe { UnregisterHotKey(None, self.0) };
    }
}

fn process_exited(pid: u32, within: Duration) -> bool {
    // SAFETY: 대기 권한만 요청 (이미 끝나 열 수 없으면 끝난 것으로 본다).
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return true;
    };
    // SAFETY: OpenProcess 가 준 핸들, 아래에서 닫는다.
    let waited = unsafe { WaitForSingleObject(handle, within.as_millis() as u32) };
    // SAFETY: 위에서 연 핸들.
    let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
    waited == WAIT_OBJECT_0
}

/// `pid` 프로세스의 보이는 최상위 창 수 (NFR-18: 상주 프로세스는 0).
fn visible_windows_of(pid: u32) -> usize {
    struct Search {
        pid: u32,
        count: usize,
    }
    extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam 은 아래 EnumWindows 호출 동안 살아 있는 Search 의 주소.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut owner = 0u32;
        // SAFETY: 열거 중인 창 핸들, out 변수는 지역.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        // SAFETY: 열거 중인 창 핸들.
        if owner == search.pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            search.count += 1;
        }
        BOOL(1)
    }
    let mut search = Search { pid, count: 0 };
    // SAFETY: 콜백은 lparam 의 Search 만 쓰고, Search 는 호출이 끝날 때까지 살아 있다.
    let _ = unsafe {
        EnumWindows(
            Some(visit),
            LPARAM(&mut search as *mut Search as *mut c_void as isize),
        )
    };
    search.count
}

fn starts_registers_reregisters_and_stops(env: &Env) {
    let [c1, c2] = env.combos;
    let mut agent = env.agent();
    assert_eq!(agent.state().unwrap(), AgentState::NotRunning);
    assert_eq!(
        agent.start_or_reregister(c1).unwrap(),
        AgentStart {
            started: true,
            registration: Registration::Registered
        }
    );
    assert_eq!(agent.state().unwrap(), AgentState::Registered(c1));
    assert!(!is_free(c1), "상주 프로세스가 조합을 잡고 있어야 함");
    let pid = agent.running_pid().unwrap();
    assert_eq!(visible_windows_of(pid), 0, "보이는 창 없음 (NFR-18)");
    let memory = process_memory_usage(pid).unwrap();
    println!(
        "  상주 프로세스 개인 작업 집합 {:.1} MB (시험 exe, debug)",
        memory.private_working_set_mb()
    );
    assert!(
        memory.private_working_set_mb() <= 10.0,
        "NFR-18: {memory:?}"
    );

    // 같은 조합 다시 = 새 프로세스 없음.
    assert_eq!(
        agent.start_or_reregister(c1).unwrap(),
        AgentStart {
            started: false,
            registration: Registration::Registered
        }
    );
    assert_eq!(agent.running_pid(), Some(pid));
    // 조합 변경 = 다시 등록 (설정 변경 알림).
    assert_eq!(
        agent.start_or_reregister(c2).unwrap(),
        AgentStart {
            started: false,
            registration: Registration::Registered
        }
    );
    assert_eq!(agent.state().unwrap(), AgentState::Registered(c2));
    assert!(is_free(c1), "이전 조합은 해제");
    assert!(!is_free(c2));

    agent.stop().unwrap();
    assert_eq!(agent.state().unwrap(), AgentState::NotRunning);
    assert!(process_exited(pid, Duration::from_secs(5)));
    assert!(is_free(c2), "끝나면 조합 해제");
    agent.stop().unwrap(); // 실행 중이 아니면 아무것도 하지 않음
}

fn only_one_agent_runs_per_session(env: &Env) {
    let [c1, _] = env.combos;
    let mut agent = env.agent();
    agent.start_or_reregister(c1).unwrap();
    let pid = agent.running_pid().unwrap();
    let command = agent_command_line(&env.exe, c1, &env.instance);
    let tail = command.split_once("\" ").unwrap().1;
    let mut second = Command::new(&env.exe)
        .args(tail.split(' '))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = second.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(10) {
            let _ = second.kill();
            panic!("두 번째 상주 프로세스가 끝나지 않음");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(i32::from(ALREADY_RUNNING_CODE)));
    assert_eq!(agent.running_pid(), Some(pid), "처음 것이 그대로");
    assert_eq!(agent.state().unwrap(), AgentState::Registered(c1));
    agent.stop().unwrap();
}

fn a_taken_combination_keeps_the_previous_one(env: &Env) {
    let [c1, c2] = env.combos;
    let held = Held::new(c2);
    let mut agent = env.agent();
    // 처음부터 다른 프로그램이 쓰는 조합: 상주 프로세스는 뜨지만 등록 실패 상태 (BR-F-43 HotkeyTaken).
    assert_eq!(
        agent.start_or_reregister(c2).unwrap(),
        AgentStart {
            started: true,
            registration: Registration::Taken
        }
    );
    assert_eq!(agent.state().unwrap(), AgentState::Taken(c2));
    assert_eq!(
        agent.start_or_reregister(c1).unwrap(),
        AgentStart {
            started: false,
            registration: Registration::Registered
        }
    );
    // 다시 쓰이는 조합으로 바꾸려 하면 실패하고 이전 조합을 유지 (BR-F-41).
    assert_eq!(
        agent.start_or_reregister(c2).unwrap().registration,
        Registration::Taken
    );
    assert_eq!(agent.state().unwrap(), AgentState::Registered(c1));
    agent.stop().unwrap();
    drop(held);
    assert!(is_free(c1) && is_free(c2));
}

/// 시험 키 정리 (실패 · 패닉에도 실행).
struct TestKey {
    root: String,
    app_key_existed: bool,
}

impl TestKey {
    fn new(tag: &str) -> Self {
        Self {
            root: format!(r"{TEST_ROOT}\{tag}-{}", std::process::id()),
            app_key_existed: key_exists(APP_SUBKEY),
        }
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        let _ = delete_test_tree(&self.root);
        let _ = delete_key_if_empty(TEST_ROOT);
        if !self.app_key_existed {
            let _ = delete_key_if_empty(APP_SUBKEY);
        }
    }
}

fn real_state() -> (
    Option<winder_core::hotkey::RegValue>,
    Option<winder_core::hotkey::RegValue>,
) {
    let real = HkcuRegistry::new();
    (
        real.read_value(RUN_SUBKEY, RUN_VALUE_NAME).unwrap(),
        real.read_value(APP_SUBKEY, BACKUP_VALUE_NAME).unwrap(),
    )
}

fn enable_and_disable_with_the_test_key_and_a_real_agent(env: &Env) {
    let [c1, c2] = env.combos;
    let key = TestKey::new("agent");
    let exe = env.exe.display().to_string();
    let check = HkcuRegistry::redirected(&key.root).unwrap();
    let mut hotkey = LaunchHotkey::new(
        HkcuRegistry::redirected(&key.root).unwrap(),
        env.agent(),
        exe.clone(),
    );
    assert_eq!(hotkey.status().unwrap(), HotkeyStatus::Off);

    // 켜기: 상주 프로세스 등록 → Run 값 (시험 키) 쓰기 · 확인, 백업 = 원래 없음.
    assert_eq!(hotkey.enable(c1).unwrap(), HotkeyStatus::Ok);
    assert_eq!(hotkey.status().unwrap(), HotkeyStatus::Ok);
    assert_eq!(
        read_run_value(&check).unwrap(),
        RunValueState::Present(run_value_for(&exe))
    );
    assert_eq!(
        load_backup(&check).unwrap().map(|b| b.state),
        Some(RunValueState::Absent)
    );
    assert!(!is_free(c1));

    // 상주 프로세스만 끝나면 (자동 시작이 꺼진 경우) = AgentNotRunning (BR-F-43).
    env.agent().stop().unwrap();
    assert_eq!(hotkey.status().unwrap(), HotkeyStatus::AgentNotRunning);

    // 끄기: Run 값 원래대로 (없음), 백업 삭제, 상주 프로세스 없음.
    assert_eq!(hotkey.enable(c1).unwrap(), HotkeyStatus::Ok);
    assert_eq!(hotkey.disable().unwrap(), HotkeyStatus::Off);
    assert_eq!(read_run_value(&check).unwrap(), RunValueState::Absent);
    assert_eq!(load_backup(&check).unwrap(), None);
    assert_eq!(env.agent().state().unwrap(), AgentState::NotRunning);
    assert!(is_free(c1));

    // 다른 프로그램이 쓰는 조합: HotkeyTaken, Run 값은 쓰지 않고, 이번에 시작한 상주 프로세스는 끝냄.
    let held = Held::new(c2);
    assert_eq!(
        hotkey.apply(Some(c2)).unwrap(),
        HotkeyStatus::HotkeyTaken { combo: c2 }
    );
    assert_eq!(env.agent().state().unwrap(), AgentState::NotRunning);
    assert_eq!(read_run_value(&check).unwrap(), RunValueState::Absent);
    assert_eq!(load_backup(&check).unwrap(), None);
    drop(held);
    assert_eq!(hotkey.apply(None).unwrap(), HotkeyStatus::Off);
    drop(key);
}
