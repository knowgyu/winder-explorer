//! S2b / TV-02b: launch Winder with a user-chosen key combination through the "Shortcut key" of a
//! Start-menu shortcut. Replaces Win+E (user decision 2026-12-07T15:37:05Z): on this build explorer
//! handles Win+E through its internal DirectLaunch path, so the HKCU verb override never sees it.
//!
//! No window. The controller (`--hotkey check`):
//! - creates a test shortcut in the per-user Start Menu Programs folder (IShellLinkW::SetHotkey),
//! - tells whether a combination is held by some program with a RegisterHotKey probe
//!   (ERROR_HOTKEY_ALREADY_REGISTERED; register + unregister at once),
//! - presses the combination with SendInput only while it is held after our shortcut appeared, so
//!   the keys cannot reach another application,
//! - watches which spike processes start and how fast, then deletes the shortcut.
//!
//! The launched spike runs with `--hotkey-child default|swallow` (win.rs): it logs its STARTUPINFO
//! (STARTF_USEHOTKEY) and WM_SETHOTKEY, and either passes WM_SETHOTKEY to DefWindowProc (default)
//! or swallows it, to see which one keeps FR-14 (every press starts a new process).
//!
//! Usage: --hotkey probe [combo] | on [combo] | off | check [combo]   (combo e.g. ctrl+alt+e)

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HWND, LPARAM, WAIT_OBJECT_0};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    IPersistFile, STGM_READ,
};
use windows::Win32::System::Threading::{
    CreateProcessW, GetProcessTimes, GetStartupInfoW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTF_USEHOTKEY,
    STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MapVirtualKeyW, RegisterHotKey, SendInput,
    UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_CREATE, SHCNE_DELETE, SHCNE_ID, SHCNE_UPDATEITEM,
    SHCNF_FLAGS, SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HINSTANCE, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::SHQueryUserNotificationState;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClassNameW,
    GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IDC_ARROW, LoadCursorW, MSG, PM_REMOVE,
    PeekMessageW, RegisterClassExW, SetForegroundWindow, TranslateMessage,
    WINDOW_EX_STYLE, WM_HOTKEY, WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::w;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, Result};

use crate::record::{self, Section, verdict};
use crate::{sys, wine};

/// Combinations whose global registration state is reported (default candidates for the product).
const CANDIDATES: [&str; 6] = ["ctrl+alt+e", "ctrl+shift+e", "alt+shift+e", "ctrl+alt+shift+e", "ctrl+alt+w", "ctrl+alt+f"];
const DEFAULT_COMBO: &str = "ctrl+alt+e";
const LINK_NAME: &str = "Winder TV Spike.lnk";
/// Marks our test shortcut (checked before deleting a file of that name).
const LINK_DESCRIPTION: &str = "tv-spike S2b test shortcut (deleted after the test)";
const PROBE_ID: i32 = 0x0B1E;
const REGISTER_WAIT: Duration = Duration::from_secs(20);
const LAUNCH_WAIT: Duration = Duration::from_secs(10);
const SECOND_PRESS_WAIT: Duration = Duration::from_secs(5);
const READY_WAIT: Duration = Duration::from_secs(15);
/// Extra presses (swallow mode) for latency statistics, each one closed after it is ready.
const EXTRA_PRESSES: usize = 3;

// ---------- combination ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    ctrl: bool,
    alt: bool,
    shift: bool,
    vk: u16,
}

impl Combo {
    /// `ctrl+alt+e`, `Ctrl+Shift+F9`, ... (letters, digits, F1 - F24). Case and spaces are ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, vk: 0 };
        for part in text.split('+') {
            let p = part.trim().to_ascii_lowercase();
            match p.as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
                    c.vk = k.to_ascii_uppercase().as_bytes()[0] as u16;
                }
                k if k.len() >= 2 && k.starts_with('f') => match k[1..].parse::<u16>() {
                    Ok(n @ 1..=24) => c.vk = 0x6F + n, // VK_F1 = 0x70
                    _ => return None,
                },
                _ => return None,
            }
        }
        (c.vk != 0).then_some(c)
    }

    fn modifiers(self) -> HOT_KEY_MODIFIERS {
        let mut m = HOT_KEY_MODIFIERS(0);
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.alt {
            m |= MOD_ALT;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        m
    }

    /// IShellLinkW::SetHotkey WORD: virtual key in the low byte, HOTKEYF_* in the high byte
    /// (HOTKEYF_SHIFT 0x01, HOTKEYF_CONTROL 0x02, HOTKEYF_ALT 0x04).
    pub fn link_hotkey(self) -> u16 {
        let f = (self.shift as u16) | ((self.ctrl as u16) << 1) | ((self.alt as u16) << 2);
        (f << 8) | (self.vk & 0xFF)
    }

    pub fn label(self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        if (0x70..=0x87).contains(&self.vk) {
            s.push_str(&format!("F{}", self.vk - 0x6F));
        } else {
            s.push(self.vk as u8 as char);
        }
        s
    }
}

// ---------- probe ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    Free,
    Taken,
}

impl Held {
    fn text(self) -> &'static str {
        match self {
            Held::Free => "비어 있음 (등록 가능)",
            Held::Taken => "다른 프로그램이 등록 중",
        }
    }
}

/// Whether some program holds the combination as a RegisterHotKey hotkey. Registers and unregisters
/// at once (a press in that instant would come to this thread and be dropped).
fn probe(c: Combo) -> Result<Held> {
    match unsafe { RegisterHotKey(None, PROBE_ID, c.modifiers() | MOD_NOREPEAT, c.vk as u32) } {
        Ok(()) => {
            let _ = unsafe { UnregisterHotKey(None, PROBE_ID) };
            Ok(Held::Free)
        }
        Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => Ok(Held::Taken),
        Err(e) => Err(e),
    }
}

/// Polls the probe every 100 ms until it reports `want`. Returns the elapsed milliseconds.
fn wait_held(c: Combo, want: Held, limit: Duration) -> Option<f64> {
    let t0 = Instant::now();
    loop {
        if probe(c).ok() == Some(want) {
            return Some(t0.elapsed().as_secs_f64() * 1_000.0);
        }
        if t0.elapsed() >= limit {
            return None;
        }
        pump(100);
    }
}

// ---------- shortcut ----------

fn programs_dir() -> Result<PathBuf> {
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)? };
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    Ok(PathBuf::from(s))
}

fn link_path() -> Result<PathBuf> {
    Ok(programs_dir()?.join(LINK_NAME))
}

fn notify(event: SHCNE_ID, path: &Path) {
    let w = HSTRING::from(path.as_os_str());
    let flags = SHCNF_FLAGS(SHCNF_PATHW.0 | SHCNF_FLUSH.0);
    unsafe { SHChangeNotify(event, flags, Some(w.as_ptr() as *const c_void), None) };
}

fn write_link(path: &Path, args: &str, c: Combo) -> Result<()> {
    let existed = path.exists();
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    unsafe {
        link.SetPath(&HSTRING::from(sys::exe_path()))?;
        link.SetArguments(&HSTRING::from(args))?;
        link.SetDescription(&HSTRING::from(LINK_DESCRIPTION))?;
        link.SetHotkey(c.link_hotkey())?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(path.as_os_str()), true)?;
    }
    notify(if existed { SHCNE_UPDATEITEM } else { SHCNE_CREATE }, path);
    Ok(())
}

struct LinkInfo {
    description: String,
    args: String,
    hotkey: u16,
}

fn read_link(path: &Path) -> Result<LinkInfo> {
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    let file: IPersistFile = link.cast()?;
    // GetPath needs WIN32_FIND_DATAW (feature Win32_Storage_FileSystem, not enabled): our shortcut is
    // recognised by its description and arguments instead.
    let mut description = vec![0u16; 1_024];
    let mut args = vec![0u16; 32_768];
    let hotkey = unsafe {
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
        link.GetDescription(&mut description)?;
        link.GetArguments(&mut args)?;
        link.GetHotkey()?
    };
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&x| x == 0).unwrap_or(b.len())]);
    Ok(LinkInfo { description: text(&description), args: text(&args), hotkey })
}

/// Deletes the test shortcut only when it points at this exe (never someone else's file).
fn remove_link(path: &Path) -> std::result::Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    let info = read_link(path).map_err(|e| format!("바로 가기 읽기 실패: {e}"))?;
    if info.description != LINK_DESCRIPTION || !info.args.starts_with("--hotkey-child") {
        return Err(format!("같은 이름의 다른 바로 가기 (설명 '{}'), 건드리지 않음", info.description));
    }
    record::log(format_args!("removing test shortcut: args={} hotkey=0x{:04X}", info.args, info.hotkey));
    fs::remove_file(path).map_err(|e| format!("삭제 실패: {e}"))?;
    notify(SHCNE_DELETE, path);
    Ok(true)
}

// ---------- key input ----------

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// One press of the combination (modifiers down, key down / up, modifiers up) as a single SendInput.
fn press(c: Combo) -> bool {
    let mods: Vec<VIRTUAL_KEY> = [(c.ctrl, VK_CONTROL), (c.alt, VK_MENU), (c.shift, VK_SHIFT)]
        .into_iter()
        .filter_map(|(on, vk)| on.then_some(vk))
        .collect();
    let mut seq: Vec<INPUT> = mods.iter().map(|&vk| key(vk, false)).collect();
    seq.push(key(VIRTUAL_KEY(c.vk), false));
    seq.push(key(VIRTUAL_KEY(c.vk), true));
    seq.extend(mods.iter().rev().map(|&vk| key(vk, true)));
    let sent = unsafe { SendInput(&seq, size_of::<INPUT>() as i32) };
    sent as usize == seq.len()
}

// ---------- launched processes ----------

fn wait_new_process(known: &HashSet<u32>, limit: Duration) -> Option<wine::SpikeProc> {
    let t0 = Instant::now();
    loop {
        if let Some(p) = wine::spike_processes().into_iter().find(|p| !known.contains(&p.pid)) {
            return Some(p);
        }
        if t0.elapsed() >= limit {
            return None;
        }
        pump(20);
    }
}

/// "key=value" words the child logged (run-log lines "pid=<pid> HOTKEY-CHILD ...").
fn child_fields(pid: u32) -> Vec<(String, String)> {
    let log = fs::read_to_string(record::artifacts_dir().join("run-log.txt")).unwrap_or_default();
    let tag = format!(" pid={pid} HOTKEY-CHILD ");
    log.lines()
        .filter_map(|l| l.split_once(&tag).map(|(_, rest)| rest.to_string()))
        .flat_map(|rest| {
            rest.split_whitespace()
                .filter_map(|w| w.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn field(fields: &[(String, String)], key: &str) -> Option<String> {
    fields.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn wait_child_ready(pid: u32) -> Vec<(String, String)> {
    let t0 = Instant::now();
    loop {
        let f = child_fields(pid);
        if field(&f, "ready_ms").is_some() || t0.elapsed() >= READY_WAIT {
            return f;
        }
        pump(50);
    }
}

fn foreground_pid() -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid
}

fn close_and_wait(p: &wine::SpikeProc) -> bool {
    wine::close_spike_windows(p.pid);
    let waited = unsafe { WaitForSingleObject(p.handle.0, 10_000) };
    waited == WAIT_OBJECT_0
}

/// Latencies of one press that launched a process (ms).
#[derive(Clone, Copy)]
struct Launch {
    to_process: f64,
    to_first_frame: Option<f64>,
}

fn launch_rows(sec: &mut Section, label: &str, t_press: u64, p: &wine::SpikeProc) -> Launch {
    let f = wait_child_ready(p.pid);
    let to_process = sys::ms_between(t_press, p.created);
    let first = field(&f, "first_frame_ms").and_then(|v| v.parse::<f64>().ok());
    sec.row(format!("{label}: 입력 → 프로세스 생성"), format!("{to_process:.1} ms (pid {})", p.pid), verdict::OBSERVED);
    match first {
        Some(ff) => {
            sec.row(format!("{label}: 생성 → 첫 프레임"), format!("{ff:.1} ms"), verdict::OBSERVED);
            sec.row(format!("{label}: 입력 → 첫 프레임"), format!("{:.1} ms", to_process + ff), verdict::OBSERVED);
        }
        None => sec.row(format!("{label}: 첫 프레임 기록"), "없음 (15 s 안에 ready 기록 없음)", verdict::FAIL),
    }
    sec.row(
        format!("{label}: STARTUPINFO (STARTF_USEHOTKEY, 단축키 값)"),
        format!(
            "startf={} usehotkey={} hotkey={}",
            field(&f, "startf").unwrap_or_default(),
            field(&f, "usehotkey").unwrap_or_default(),
            field(&f, "hotkey").unwrap_or_default()
        ),
        verdict::OBSERVED,
    );
    sec.row(
        format!("{label}: WM_SETHOTKEY 수신 · 처리"),
        match field(&f, "sethotkey_action") {
            Some(action) => format!(
                "wParam={} 처리={action} 반환={}",
                field(&f, "sethotkey_wparam").unwrap_or_default(),
                field(&f, "sethotkey_ret").unwrap_or_default()
            ),
            None => "수신 안 함".into(),
        },
        verdict::OBSERVED,
    );
    sec.row(
        format!("{label}: 새 창이 앞에 표시 (ready 시점 전경 창)"),
        field(&f, "foreground").unwrap_or_else(|| "(기록 없음)".into()),
        verdict::OBSERVED,
    );
    Launch { to_process, to_first_frame: first.map(|ff| to_process + ff) }
}

/// QUNS_BUSY / D3D full screen / presentation: explorer ignores shortcut keys then (first S2b run).
fn is_busy() -> bool {
    matches!(unsafe { SHQueryUserNotificationState() }.map(|s| s.0), Ok(2..=4))
}

/// Before a press: if a full-screen window is in front, bring the focus window back (recorded).
fn ensure_not_busy(sec: &mut Section, label: &str, focus: HWND) {
    if is_busy() {
        let before = notification_state();
        let front = bring_to_front(focus);
        sec.row(
            format!("{label}: 입력 전 전체 화면 상태라 시험 창을 앞으로"),
            format!("{before} → 앞으로={front}, {}", notification_state()),
            verdict::OBSERVED,
        );
    }
}

fn count_field(pid: u32, key: &str) -> usize {
    child_fields(pid).iter().filter(|(k, _)| k == key).count()
}

/// Press 1 (new process expected), then press 2 while the first window is still open and in front:
/// a new process (FR-14), or the first window activated through its WM_SETHOTKEY association
/// (it then receives WM_SYSCOMMAND SC_HOTKEY and no process starts).
fn run_mode(
    sec: &mut Section,
    c: Combo,
    mode: &str,
    swallow: bool,
    known: &mut HashSet<u32>,
    lat: &mut Vec<Launch>,
    focus: HWND,
) -> bool {
    ensure_not_busy(sec, &format!("[{mode}] 1회차"), focus);
    let t1 = sys::now_filetime();
    if !press(c) {
        sec.row(format!("[{mode}] 1회차 입력 (SendInput)"), "실패", verdict::FAIL);
        return false;
    }
    let Some(p1) = wait_new_process(known, LAUNCH_WAIT) else {
        sec.row(format!("[{mode}] 1회차: 새 프로세스"), format!("10 s 안에 없음 (알림 상태 {})", notification_state()), verdict::FAIL);
        return false;
    };
    known.insert(p1.pid);
    sec.row(format!("[{mode}] 1회차: 새 프로세스"), format!("pid {}", p1.pid), verdict::PASS);
    lat.push(launch_rows(sec, &format!("[{mode}] 1회차"), t1, &p1));

    ensure_not_busy(sec, &format!("[{mode}] 2회차"), focus);
    let fg_before = foreground_pid();
    let sc_before = count_field(p1.pid, "syscommand_hotkey");
    let t2 = sys::now_filetime();
    let pressed = press(c);
    let p2 = if pressed { wait_new_process(known, SECOND_PRESS_WAIT) } else { None };
    pump(1_500);
    let activated = count_field(p1.pid, "syscommand_hotkey") > sc_before;
    let fg_text = |pid: u32| {
        if pid == p1.pid {
            "1회차 창".to_string()
        } else if p2.as_ref().is_some_and(|p| p.pid == pid) {
            "2회차 새 창".to_string()
        } else {
            format!("다른 창 (pid {pid})")
        }
    };
    sec.row(format!("[{mode}] 2회차 입력 직전 전경 창"), fg_text(fg_before), verdict::OBSERVED);
    sec.row(
        format!("[{mode}] 2회차 (1회차 창이 열려 있는 상태): 새 프로세스"),
        p2.as_ref().map_or_else(|| "없음".to_string(), |p| format!("pid {}", p.pid)),
        verdict::OBSERVED,
    );
    sec.row(
        format!("[{mode}] 2회차: 1회차 창이 WM_SYSCOMMAND SC_HOTKEY 받음 (기존 창 활성화)"),
        activated,
        verdict::OBSERVED,
    );
    let fr14 = p2.is_some() && !activated;
    let fr14_verdict = if swallow {
        if fr14 { verdict::PASS } else { verdict::FAIL }
    } else {
        verdict::OBSERVED
    };
    sec.row(format!("[{mode}] FR-14 (누를 때마다 새 프로세스, 기존 창 활성화 없음)"), fr14, fr14_verdict);
    if let Some(p2) = &p2 {
        known.insert(p2.pid);
        lat.push(launch_rows(sec, &format!("[{mode}] 2회차"), t2, p2));
    }
    let closed = close_and_wait(&p1) as u32 + p2.as_ref().map_or(0, |p| close_and_wait(p) as u32);
    sec.row(format!("[{mode}] 시험 창 정상 종료"), closed, verdict::OBSERVED);
    !swallow || fr14
}

/// Median of values already sorted ascending.
fn median(sorted: &[f64]) -> Option<f64> {
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / 2.0),
    }
}

/// Sorts in place and describes median / min / max.
fn stats(values: &mut [f64]) -> String {
    values.sort_by(f64::total_cmp);
    match median(values) {
        None => "(값 없음)".into(),
        Some(m) => format!("중앙값 {m:.1} ms (최소 {:.1}, 최대 {:.1}, n={})", values[0], values[values.len() - 1], values.len()),
    }
}

fn check(sec: &mut Section, c: Combo) -> bool {
    let path = match link_path() {
        Ok(p) => p,
        Err(e) => {
            sec.row("시작 메뉴 프로그램 폴더 (FOLDERID_Programs)", e, verdict::FAIL);
            return false;
        }
    };
    sec.row("시험 바로 가기", path.display(), verdict::OBSERVED);
    for cand in CANDIDATES.iter().filter_map(|t| Combo::parse(t)) {
        let held = probe(cand).map_or_else(|e| format!("확인 실패: {e}"), |h| h.text().to_string());
        sec.row(format!("전역 등록 상태 (RegisterHotKey 확인): {}", cand.label()), held, verdict::OBSERVED);
    }
    sec.note("전역 등록 상태는 RegisterHotKey 로 등록된 조합만 알 수 있음. 앱 안 단축키 (예: VS Code 의 Ctrl+Shift+E) 는 포함 안 됨");
    match remove_link(&path) {
        Ok(true) => sec.note("이전 시험이 남긴 바로 가기를 먼저 삭제"),
        Ok(false) => {}
        Err(e) => {
            sec.row("시험 전 바로 가기 상태", e, verdict::FAIL);
            return false;
        }
    }
    match probe(c) {
        Ok(Held::Free) => sec.row(format!("시험 조합 {} 사용 가능", c.label()), "비어 있음", verdict::PASS),
        Ok(Held::Taken) => {
            sec.row(format!("시험 조합 {} 사용 가능", c.label()), "이미 다른 프로그램이 등록, 시험 중단", verdict::FAIL);
            return false;
        }
        Err(e) => {
            sec.row(format!("시험 조합 {} 확인", c.label()), e, verdict::FAIL);
            return false;
        }
    }

    let before: HashSet<u32> = wine::spike_processes().iter().map(|p| p.pid).collect();
    let mut known = before.clone();
    let mut lat: Vec<Launch> = Vec::new();
    let mut ok = true;

    // 1) Shortcut with the default WM_SETHOTKEY handling in the launched window.
    if let Err(e) = write_link(&path, "--hotkey-child default", c) {
        sec.row("바로 가기 만들기 (IShellLinkW::SetHotkey + IPersistFile::Save)", e, verdict::FAIL);
        return false;
    }
    sec.row("바로 가기 만들기 (IShellLinkW::SetHotkey + IPersistFile::Save + SHChangeNotify)", format!("단축키 값 0x{:04X}", c.link_hotkey()), verdict::PASS);
    match wait_held(c, Held::Taken, REGISTER_WAIT) {
        Some(ms) => sec.row("바로 가기 생성 → 탐색기가 조합 등록 (탐색기 재시작 없음)", format!("{ms:.0} ms"), verdict::PASS),
        None => {
            sec.row("바로 가기 생성 → 탐색기가 조합 등록", "20 s 안에 등록 안 됨 (입력 시험 생략)", verdict::FAIL);
            ok = false;
        }
    }
    // A full-screen window in front (QUNS_BUSY): one press, expected to start nothing.
    if ok && is_busy() {
        let state = notification_state();
        let t = sys::now_filetime();
        let pressed = press(c);
        let launched = if pressed { wait_new_process(&known, SECOND_PRESS_WAIT) } else { None };
        sec.row(
            format!("전체 화면 창이 앞에 있을 때 (알림 상태 {state}) 입력 → 실행"),
            launched.as_ref().map_or_else(|| "실행 안 됨 (5 s)".to_string(), |p| format!("실행됨 pid {} ({:.1} ms)", p.pid, sys::ms_between(t, p.created))),
            verdict::OBSERVED,
        );
        if let Some(p) = launched {
            known.insert(p.pid);
            close_and_wait(&p);
        }
    }
    let focus = match create_focus_window() {
        Ok(h) => h,
        Err(e) => {
            sec.row("시험 창 만들기", e, verdict::FAIL);
            HWND::default()
        }
    };
    if ok && !focus.is_invalid() {
        let front = bring_to_front(focus);
        sec.row("시험 창을 앞으로 (일반 크기 창)", format!("앞으로={front}, 알림 상태 {}", notification_state()), verdict::OBSERVED);
        ok &= run_mode(sec, c, "기본 처리", false, &mut known, &mut lat, focus);
    }

    // 2) Same shortcut, launched window swallows WM_SETHOTKEY (candidate rule for the product).
    if ok {
        match write_link(&path, "--hotkey-child swallow", c) {
            Ok(()) => {
                let still = probe(c).ok() == Some(Held::Taken);
                sec.row("인자만 바꿔 다시 저장한 직후 등록 유지", still, verdict::OBSERVED);
                if !still {
                    match wait_held(c, Held::Taken, REGISTER_WAIT) {
                        Some(ms) => sec.row("다시 저장 → 다시 등록", format!("{ms:.0} ms"), verdict::OBSERVED),
                        None => {
                            sec.row("다시 저장 → 다시 등록", "20 s 안에 없음", verdict::FAIL);
                            ok = false;
                        }
                    }
                }
            }
            Err(e) => {
                sec.row("바로 가기 인자 바꾸기", e, verdict::FAIL);
                ok = false;
            }
        }
    }
    if ok {
        ok &= run_mode(sec, c, "WM_SETHOTKEY 무시", true, &mut known, &mut lat, focus);
    }
    if ok {
        for i in 0..EXTRA_PRESSES {
            ensure_not_busy(sec, &format!("[추가 {}]", i + 1), focus);
            let t = sys::now_filetime();
            if !press(c) {
                sec.row(format!("[추가 {}] 입력", i + 1), "SendInput 실패", verdict::FAIL);
                break;
            }
            match wait_new_process(&known, LAUNCH_WAIT) {
                Some(p) => {
                    known.insert(p.pid);
                    let f = wait_child_ready(p.pid);
                    let to_process = sys::ms_between(t, p.created);
                    let first = field(&f, "first_frame_ms").and_then(|v| v.parse::<f64>().ok());
                    lat.push(Launch { to_process, to_first_frame: first.map(|ff| to_process + ff) });
                    close_and_wait(&p);
                }
                None => {
                    sec.row(format!("[추가 {}] 새 프로세스", i + 1), "10 s 안에 없음", verdict::FAIL);
                    break;
                }
            }
        }
        let mut to_process: Vec<f64> = lat.iter().map(|l| l.to_process).collect();
        let mut to_frame: Vec<f64> = lat.iter().filter_map(|l| l.to_first_frame).collect();
        sec.row("입력 → 프로세스 생성 (전체 실행)", stats(&mut to_process), verdict::OBSERVED);
        let frame_text = stats(&mut to_frame);
        let median_ok = median(&to_frame).is_some_and(|m| m <= 300.0);
        sec.row("입력 → 첫 프레임 (NFR-01 기준 300 ms, 따뜻한 캐시)", frame_text, if median_ok { verdict::PASS } else { verdict::FAIL });
    }

    // 3) Switch off: delete the shortcut, the combination must be released without an explorer restart.
    match remove_link(&path) {
        Ok(_) => match wait_held(c, Held::Free, REGISTER_WAIT) {
            Some(ms) => sec.row("바로 가기 삭제 → 조합 등록 해제 (탐색기 재시작 없음)", format!("{ms:.0} ms"), verdict::PASS),
            None => {
                sec.row("바로 가기 삭제 → 조합 등록 해제", "20 s 안에 해제 안 됨", verdict::FAIL);
                ok = false;
            }
        },
        Err(e) => {
            sec.row("바로 가기 삭제", e, verdict::FAIL);
            ok = false;
        }
    }
    if !focus.is_invalid() {
        let _ = unsafe { DestroyWindow(focus) };
        pump(50);
    }
    // Any spike process started during the test and still running (e.g. a launch seen too late).
    let mut stray = 0;
    for p in wine::spike_processes().into_iter().filter(|p| !before.contains(&p.pid)) {
        stray += 1;
        close_and_wait(&p);
    }
    sec.row("정리: 바로 가기 남음", path.exists(), if path.exists() { verdict::FAIL } else { verdict::PASS });
    sec.row("정리: 남은 시험 창 (닫음)", stray, verdict::OBSERVED);
    sec.note("합성 입력 (SendInput) 은 조합이 등록된 것을 확인한 뒤에만 보냄: 등록돼 있으면 키가 단축키로 소비되어 다른 앱에 전달되지 않음");
    ok
}

/// `--hotkey lnk-busy`: controlled A/B for the shortcut key. Press once while a full-screen window is
/// in front (QUNS_BUSY), then once with our normal-size window in front. 8 s waits (launch takes ~3 s).
fn lnk_busy_check(sec: &mut Section, c: Combo) -> bool {
    let Ok(path) = link_path() else {
        sec.row("시작 메뉴 프로그램 폴더", "확인 실패", verdict::FAIL);
        return false;
    };
    if !is_busy() {
        sec.row("시작 시 알림 상태", format!("{} (전체 화면 아님, 대조 시험 불가)", notification_state()), verdict::FAIL);
        return false;
    }
    if probe(c).ok() != Some(Held::Free) {
        sec.row(format!("시험 조합 {} 사용 가능", c.label()), "아님, 시험 중단", verdict::FAIL);
        return false;
    }
    if let Err(e) = write_link(&path, "--hotkey-child swallow", c) {
        sec.row("바로 가기 만들기", e, verdict::FAIL);
        return false;
    }
    let mut ok = wait_held(c, Held::Taken, REGISTER_WAIT).is_some();
    sec.row("바로 가기 생성 → 등록", ok, if ok { verdict::PASS } else { verdict::FAIL });
    let mut known: HashSet<u32> = wine::spike_processes().iter().map(|p| p.pid).collect();
    let wait = Duration::from_secs(8);
    if ok {
        let state = notification_state();
        let pressed = press(c);
        let launched = if pressed { wait_new_process(&known, wait) } else { None };
        sec.row(
            format!("A. 전체 화면 창이 앞 (알림 상태 {state}) 입력 → 8 s 안 실행"),
            launched.as_ref().map_or_else(|| "실행 안 됨".to_string(), |p| format!("실행됨 pid {}", p.pid)),
            if launched.is_none() { verdict::PASS } else { verdict::FAIL },
        );
        if let Some(p) = launched {
            known.insert(p.pid);
            close_and_wait(&p);
            ok = false;
        }
    }
    let focus = create_focus_window().unwrap_or_default();
    if ok && !focus.is_invalid() {
        let front = bring_to_front(focus);
        let state = notification_state();
        let t = sys::now_filetime();
        let pressed = press(c);
        let launched = if pressed { wait_new_process(&known, wait) } else { None };
        sec.row(
            format!("B. 일반 크기 시험 창이 앞 (앞으로={front}, 알림 상태 {state}) 입력 → 실행"),
            launched.as_ref().map_or_else(|| "실행 안 됨".to_string(), |p| format!("실행됨 pid {}, 입력 → 생성 {:.1} ms", p.pid, sys::ms_between(t, p.created))),
            if launched.is_some() { verdict::PASS } else { verdict::FAIL },
        );
        if let Some(p) = launched {
            wait_child_ready(p.pid);
            close_and_wait(&p);
        } else {
            ok = false;
        }
    }
    if !focus.is_invalid() {
        let _ = unsafe { DestroyWindow(focus) };
        pump(50);
    }
    let removed = remove_link(&path).is_ok() && wait_held(c, Held::Free, REGISTER_WAIT).is_some();
    sec.row("바로 가기 삭제 → 해제", removed, if removed { verdict::PASS } else { verdict::FAIL });
    ok && removed
}

// ---------- alternative: a resident helper that owns the combination (RegisterHotKey) ----------

const AGENT_ID: i32 = 0x0B20;
const AGENT_PRESSES: usize = 6;

/// Waits for WM_HOTKEY `id` on this thread (1 ms polling, other messages keep flowing).
fn wait_hotkey(id: i32, limit: Duration) -> Option<u64> {
    let t0 = Instant::now();
    let mut msg = MSG::default();
    loop {
        if unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool()
            && msg.wParam.0 as i32 == id
        {
            return Some(sys::now_filetime());
        }
        if t0.elapsed() >= limit {
            return None;
        }
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// CreateProcess of this exe (what the resident helper would do on WM_HOTKEY), plus
/// AllowSetForegroundWindow: the hotkey receiver may hand its foreground right to the new window.
fn launch_child(args: &str) -> Result<wine::SpikeProc> {
    let exe = sys::exe_path();
    let mut cmd: Vec<u16> = format!("\"{exe}\" {args}").encode_utf16().chain(Some(0)).collect();
    let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            &HSTRING::from(exe.as_str()),
            Some(PWSTR(cmd.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            PCWSTR::null(),
            &si,
            &mut pi,
        )?;
        let _ = CloseHandle(pi.hThread);
        let _ = AllowSetForegroundWindow(pi.dwProcessId);
    }
    let (mut c, mut e, mut k, mut u) =
        (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    let created = match unsafe { GetProcessTimes(pi.hProcess, &mut c, &mut e, &mut k, &mut u) } {
        Ok(()) => sys::ft_to_u64(c),
        Err(_) => 0,
    };
    Ok(wine::SpikeProc { pid: pi.dwProcessId, created, handle: wine::Proc(pi.hProcess) })
}

/// `--hotkey agent-check`: this process plays the resident helper. It registers the combination,
/// each SendInput press arrives as WM_HOTKEY, and it starts a new spike window with CreateProcess.
/// No focus window on purpose: the press is measured with whatever window is in front.
fn agent_check(sec: &mut Section, c: Combo) -> bool {
    match probe(c) {
        Ok(Held::Free) => sec.row(format!("시험 조합 {} 사용 가능", c.label()), "비어 있음", verdict::PASS),
        other => {
            sec.row(format!("시험 조합 {} 사용 가능", c.label()), format!("{other:?}, 시험 중단"), verdict::FAIL);
            return false;
        }
    }
    if let Err(e) = unsafe { RegisterHotKey(None, AGENT_ID, c.modifiers() | MOD_NOREPEAT, c.vk as u32) } {
        sec.row("RegisterHotKey (상주 프로세스 역할)", e, verdict::FAIL);
        return false;
    }
    sec.row("RegisterHotKey (상주 프로세스 역할)", "등록", verdict::PASS);
    let mut to_hotkey = Vec::new();
    let mut to_process = Vec::new();
    let mut to_frame = Vec::new();
    let mut ok = true;
    for i in 1..=AGENT_PRESSES {
        let state = notification_state();
        let t_press = sys::now_filetime();
        if !press(c) {
            sec.row(format!("{i}회차 입력"), "SendInput 실패", verdict::FAIL);
            ok = false;
            break;
        }
        let Some(t_hot) = wait_hotkey(AGENT_ID, Duration::from_secs(2)) else {
            sec.row(format!("{i}회차 WM_HOTKEY"), format!("2 s 안에 없음 (알림 상태 {state})"), verdict::FAIL);
            ok = false;
            break;
        };
        let child = match launch_child("--hotkey-child swallow") {
            Ok(p) => p,
            Err(e) => {
                sec.row(format!("{i}회차 CreateProcess"), e, verdict::FAIL);
                ok = false;
                break;
            }
        };
        let f = wait_child_ready(child.pid);
        let hot = sys::ms_between(t_press, t_hot);
        let proc_ms = sys::ms_between(t_press, child.created);
        let first = field(&f, "first_frame_ms").and_then(|v| v.parse::<f64>().ok());
        to_hotkey.push(hot);
        to_process.push(proc_ms);
        if let Some(ff) = first {
            to_frame.push(proc_ms + ff);
        }
        sec.row(
            format!("{i}회차 (입력 시 알림 상태 {state})"),
            format!(
                "입력 → WM_HOTKEY {hot:.1} ms, → 프로세스 생성 {proc_ms:.1} ms, → 첫 프레임 {}, 새 창 앞에 표시 {}",
                first.map_or_else(|| "(기록 없음)".to_string(), |ff| format!("{:.1} ms", proc_ms + ff)),
                field(&f, "foreground").unwrap_or_else(|| "(기록 없음)".into())
            ),
            verdict::OBSERVED,
        );
        close_and_wait(&child);
    }
    let _ = unsafe { UnregisterHotKey(None, AGENT_ID) };
    sec.row("UnregisterHotKey 직후 조합 해제", probe(c).ok() == Some(Held::Free), verdict::OBSERVED);
    sec.row("입력 → WM_HOTKEY", stats(&mut to_hotkey), verdict::OBSERVED);
    sec.row("입력 → 프로세스 생성", stats(&mut to_process), verdict::OBSERVED);
    let text = stats(&mut to_frame);
    let median_ok = median(&to_frame).is_some_and(|m| m <= 300.0);
    sec.row("입력 → 첫 프레임 (NFR-01 기준 300 ms, 따뜻한 캐시)", text, if median_ok { verdict::PASS } else { verdict::FAIL });
    sec.note("이 프로세스가 상주 프로세스 역할: RegisterHotKey(MOD_NOREPEAT) → WM_HOTKEY → CreateProcess + AllowSetForegroundWindow. 키보드 훅 · 자동 시작 등록은 시험하지 않음");
    ok && median_ok
}

/// Does injected input fire a RegisterHotKey hotkey at all? Registers an unused combination on this
/// thread, presses it with SendInput and waits for WM_HOTKEY (the keys are consumed by our own hotkey).
fn selftest() -> i32 {
    let Some(c) = Combo::parse("ctrl+alt+shift+f12") else {
        return 2;
    };
    const SELF_ID: i32 = 0x0B1F;
    if let Err(e) = unsafe { RegisterHotKey(None, SELF_ID, c.modifiers() | MOD_NOREPEAT, c.vk as u32) } {
        record::log(format_args!("selftest: {} not registrable: {e}", c.label()));
        return 1;
    }
    let t0 = Instant::now();
    let sent = press(c);
    let mut got = None;
    let mut msg = MSG::default();
    while t0.elapsed() < Duration::from_secs(2) {
        if unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
            got = Some(t0.elapsed().as_secs_f64() * 1_000.0);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = unsafe { UnregisterHotKey(None, SELF_ID) };
    record::log(format_args!("selftest: SendInput sent={sent}, WM_HOTKEY on own registration = {got:?} ms"));
    if got.is_some() { 0 } else { 1 }
}

// ---------- focus window (a normal-size foreground window during the presses) ----------

extern "system" fn focus_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn pump(ms: u64) {
    let t0 = Instant::now();
    let mut msg = MSG::default();
    while t0.elapsed() < Duration::from_millis(ms) {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A small visible window of this process; the caller tries to bring it to the foreground.
fn create_focus_window() -> Result<HWND> {
    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
    let class = w!("Winder.TvSpike.Focus");
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(focus_wndproc),
        hInstance: hinstance,
        lpszClassName: class,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("tv-spike S2b (시험 중, 자동으로 닫힘)"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            640,
            240,
            None,
            None,
            Some(hinstance),
            None,
        )?
    };
    pump(100);
    Ok(hwnd)
}

/// Tries SetForegroundWindow on our window; returns whether it is the foreground window afterwards.
fn bring_to_front(hwnd: HWND) -> bool {
    let _ = unsafe { SetForegroundWindow(hwnd) };
    pump(300);
    let fg = unsafe { GetForegroundWindow() };
    fg == hwnd
}

fn notification_state() -> String {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(s) => match s.0 {
            1 => "1 (QUNS_NOT_PRESENT)".into(),
            2 => "2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)".into(),
            3 => "3 (QUNS_RUNNING_D3D_FULL_SCREEN)".into(),
            4 => "4 (QUNS_PRESENTATION_MODE)".into(),
            5 => "5 (QUNS_ACCEPTS_NOTIFICATIONS)".into(),
            6 => "6 (QUNS_QUIET_TIME)".into(),
            7 => "7 (QUNS_APP)".into(),
            n => format!("{n}"),
        },
        Err(e) => format!("확인 실패: {e}"),
    }
}

/// `--hotkey fg`: can this process bring a normal window to the foreground (and leave QUNS_BUSY)?
fn fg_test() -> i32 {
    let before = notification_state();
    let Ok(hwnd) = create_focus_window() else {
        return 1;
    };
    let front = bring_to_front(hwnd);
    let after = notification_state();
    record::log(format_args!("fg: before={before} SetForegroundWindow -> foreground={front} after={after}"));
    let _ = unsafe { DestroyWindow(hwnd) };
    pump(100);
    if front { 0 } else { 1 }
}

/// Foreground window and the shell's notification state (full-screen / busy suppresses some hotkeys).
fn env_report() {
    let fg = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    let mut class = [0u16; 128];
    let n = unsafe { GetClassNameW(fg, &mut class) }.max(0) as usize;
    let mut rc = RECT::default();
    let _ = unsafe { GetWindowRect(fg, &mut rc) };
    let mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(mon, &mut mi) };
    let covers = rc.left <= mi.rcMonitor.left
        && rc.top <= mi.rcMonitor.top
        && rc.right >= mi.rcMonitor.right
        && rc.bottom >= mi.rcMonitor.bottom;
    let state = unsafe { SHQueryUserNotificationState() };
    record::log(format_args!(
        "env: foreground class={} pid={pid} rect=({},{})-({},{}) monitor=({},{})-({},{}) covers_monitor={covers} notification_state={:?}",
        String::from_utf16_lossy(&class[..n]),
        rc.left,
        rc.top,
        rc.right,
        rc.bottom,
        mi.rcMonitor.left,
        mi.rcMonitor.top,
        mi.rcMonitor.right,
        mi.rcMonitor.bottom,
        state.map(|s| s.0)
    ));
}

/// Child side (win.rs): one line with the STARTUPINFO the launcher gave this process.
pub fn log_child_start(swallow: bool) {
    let mut si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    unsafe { GetStartupInfoW(&mut si) };
    let use_hotkey = si.dwFlags.0 & STARTF_USEHOTKEY.0 != 0;
    record::log(format_args!(
        "HOTKEY-CHILD start mode={} startf=0x{:08X} usehotkey={use_hotkey} hotkey=0x{:04X}",
        if swallow { "swallow" } else { "default" },
        si.dwFlags.0,
        si.hStdInput.0 as usize & 0xFFFF
    ));
}

/// Entry for `--hotkey <probe|on|off|check> [combo]`. Returns the process exit code.
pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let combo_text = args.get(1).map(String::as_str).unwrap_or(DEFAULT_COMBO);
    let Some(c) = Combo::parse(combo_text) else {
        record::log(format_args!("unknown combination: {combo_text}"));
        return 2;
    };
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        record::log("CoInitializeEx failed");
        return 1;
    }
    let code = match cmd {
        "probe" => {
            let list: Vec<Combo> = if args.len() > 1 { vec![c] } else { CANDIDATES.iter().filter_map(|t| Combo::parse(t)).collect() };
            for k in list {
                record::log(format_args!("{} = {:?}", k.label(), probe(k)));
            }
            0
        }
        "selftest" => selftest(),
        "fg" => fg_test(),
        "agent-mem" => {
            // Minimal resident state: the combination registered, a message loop, nothing else.
            let ok = unsafe { RegisterHotKey(None, AGENT_ID, c.modifiers() | MOD_NOREPEAT, c.vk as u32) }.is_ok();
            let (ws0, pu0) = sys::private_memory();
            let _ = wait_hotkey(AGENT_ID, Duration::from_secs(10)); // idle 10 s (a press would end it early)
            let (ws, pu) = sys::private_memory();
            let _ = unsafe { UnregisterHotKey(None, AGENT_ID) };
            let mut sec = Section::new(format!("S2b 상주 프로세스 메모리 (RegisterHotKey 만, {})", c.label()));
            sec.row("RegisterHotKey", ok, if ok { verdict::PASS } else { verdict::FAIL });
            sec.row(
                "PrivateWorkingSetSize (등록 직후 → 10 s 유휴 뒤)",
                format!("{:.1} MB → {:.1} MB (PrivateUsage {:.1} → {:.1} MB)", sys::mb(ws0), sys::mb(ws), sys::mb(pu0), sys::mb(pu)),
                if sys::mb(ws) <= 10.0 { verdict::PASS } else { verdict::FAIL },
            );
            sec.note("스파이크 exe 전체 (UI 코드 포함) 를 창 · COM 초기화 없이 실행한 상태. CoInitializeEx 는 main 에서 호출됨");
            sec.append_to_results();
            if sec.failures() == 0 { 0 } else { 1 }
        }
        "lnk-busy" => {
            let mut sec = Section::new(format!("S2b 바로 가기 키 - 전체 화면 창 앞 대조 ({})", c.label()));
            let ok = lnk_busy_check(&mut sec, c);
            sec.append_to_results();
            if ok && sec.failures() == 0 { 0 } else { 1 }
        }
        "agent-check" => {
            let mut sec = Section::new(format!("S2b 실행 단축키 (상주 RegisterHotKey, {})", c.label()));
            let ok = agent_check(&mut sec, c);
            sec.append_to_results();
            if ok && sec.failures() == 0 { 0 } else { 1 }
        }
        "env" => {
            env_report();
            0
        }
        "on" => match link_path().and_then(|p| write_link(&p, "--hotkey-child swallow", c).map(|()| p)) {
            Ok(p) => {
                record::log(format_args!("shortcut written: {} ({})", p.display(), c.label()));
                0
            }
            Err(e) => {
                record::log(format_args!("shortcut write failed: {e}"));
                1
            }
        },
        "off" => match link_path().map_err(|e| e.to_string()).and_then(|p| remove_link(&p)) {
            Ok(removed) => {
                record::log(format_args!("shortcut removed: {removed}"));
                0
            }
            Err(e) => {
                record::log(format_args!("shortcut remove failed: {e}"));
                1
            }
        },
        "check" => {
            let mut sec = Section::new(format!("S2b 실행 단축키 (시작 메뉴 바로 가기 키, {})", c.label()));
            let ok = check(&mut sec, c);
            sec.append_to_results();
            if ok && sec.failures() == 0 { 0 } else { 1 }
        }
        _ => {
            record::log("usage: --hotkey probe [combo] | on [combo] | off | check [combo]");
            2
        }
    };
    unsafe { CoUninitialize() };
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_encode() {
        let c = Combo::parse("Ctrl+Alt+E").unwrap();
        assert_eq!(c.label(), "Ctrl+Alt+E");
        assert_eq!(c.link_hotkey(), 0x0645); // HOTKEYF_CONTROL | HOTKEYF_ALT = 0x06, 'E' = 0x45
        assert_eq!(c.modifiers(), MOD_CONTROL | MOD_ALT);
        let f = Combo::parse("ctrl + shift + f9").unwrap();
        assert_eq!(f.label(), "Ctrl+Shift+F9");
        assert_eq!(f.link_hotkey(), 0x0378);
        assert_eq!(Combo::parse("alt+shift+1").unwrap().link_hotkey(), 0x0531);
        assert!(Combo::parse("ctrl+alt").is_none());
        assert!(Combo::parse("ctrl+f25").is_none());
        assert!(Combo::parse("win+e").is_none());
    }
}
