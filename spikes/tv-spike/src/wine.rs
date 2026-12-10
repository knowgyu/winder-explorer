//! S2 / TV-02: point Win+E at this exe through HKCU, then restore the exact previous state.
//!
//! Touches only HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command
//! (and its parent keys when they did not exist). HKLM is read for reference only. No RegDeleteTreeW.
//! Values are kept as (type, raw bytes), so REG_EXPAND_SZ and non-string values come back unchanged.
//!
//!   --wine status   read only: HKCU key chain and values, HKLM reference, backup file state
//!   --wine on       refuse if a backup exists or the key already points at tv-spike. Write the backup
//!                   file (flushed to disk) first, then set (Default) = "<this exe>" and DelegateExecute = "",
//!                   read back, roll back on any mismatch, notify the shell (SHCNE_ASSOCCHANGED)
//!   --wine off      only if the key still holds exactly the value `on` wrote: restore the backed-up state,
//!                   read back, delete the backup file only when the state matches. When HKCU already
//!                   equals the backup (`on` stopped before writing, or restored by hand), only the backup
//!                   file is deleted
//!   --wine check    after `on` and the user's Win+E presses: count the other processes of this exe,
//!                   force-kill the newest (NFR-07: the others must keep running), close the rest with
//!                   WM_CLOSE. Touches no registry key and no process of another exe

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME, HANDLE, HWND, LPARAM, TRUE,
    WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_BINARY,
    REG_CREATE_KEY_DISPOSITION, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS,
    REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::record::{self, Section, verdict};
use crate::sys;

const CLSID_KEY: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
const SHELL_KEY: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell";
const VERB_KEY: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow";
const COMMAND_KEY: &str =
    r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";
/// Parent first, target last.
const CHAIN: [&str; 4] = [CLSID_KEY, SHELL_KEY, VERB_KEY, COMMAND_KEY];
const HKLM_COMMAND_KEY: &str =
    r"SOFTWARE\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\OpenNewWindow\command";
const DELEGATE_EXECUTE: PCWSTR = w!("DelegateExecute");
const BACKUP_MAGIC: &str = "tv-spike wine backup v2";

/// A registry value as stored: type and raw bytes (a REG_SZ keeps its terminating NUL).
#[derive(Clone, Debug, PartialEq, Eq)]
struct RegValue {
    ty: u32,
    data: Vec<u8>,
}

impl RegValue {
    /// REG_SZ as RegSetValueExW expects it: UTF-16LE plus one NUL.
    fn sz(text: &str) -> Self {
        let data = text.encode_utf16().chain(std::iter::once(0u16)).flat_map(u16::to_le_bytes).collect();
        RegValue { ty: REG_SZ.0, data }
    }

    /// Text of a REG_SZ / REG_EXPAND_SZ value without trailing NULs. None for other types.
    fn text(&self) -> Option<String> {
        if self.ty != REG_SZ.0 && self.ty != REG_EXPAND_SZ.0 {
            return None;
        }
        let mut units: Vec<u16> = self.data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        while units.last() == Some(&0) {
            units.pop();
        }
        Some(String::from_utf16_lossy(&units))
    }
}

/// HKCU state of the key chain and the two values of the command key.
#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    exists: [bool; 4],
    default: Option<RegValue>,
    delegate: Option<RegValue>,
}

/// What `on` saved before its first registry write.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Backup {
    before: State,
    /// The exact (Default) value `on` writes. `off` restores only while this value is still there.
    ours: RegValue,
}

// ---------- registry helpers (signatures from the API scout) ----------

/// Closes a key we opened or created. Never wraps a predefined root.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn open_key(root: HKEY, subkey: &str, sam: REG_SAM_FLAGS) -> Result<Option<Key>> {
    let mut raw = HKEY::default();
    match unsafe { RegOpenKeyExW(root, &HSTRING::from(subkey), None, sam, &mut raw) } {
        ERROR_SUCCESS => Ok(Some(Key(raw))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        err => Err(err.into()),
    }
}

/// Ok(None) = value absent. The stored type and bytes are returned unchanged (no expansion).
fn read_value(key: &Key, name: PCWSTR) -> Result<Option<RegValue>> {
    let mut cb: u32 = 0;
    match unsafe { RegQueryValueExW(key.0, name, None, None, None, Some(&mut cb)) } {
        ERROR_SUCCESS => {}
        ERROR_FILE_NOT_FOUND => return Ok(None),
        err => return Err(err.into()),
    }
    loop {
        let mut ty = REG_VALUE_TYPE::default();
        // Never a zero-length buffer: a value that grew since the size query must report MORE_DATA.
        let mut buf = vec![0u8; (cb as usize).max(2)];
        let mut cb_io = buf.len() as u32;
        let rc = unsafe {
            RegQueryValueExW(key.0, name, None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut cb_io))
        };
        match rc {
            ERROR_SUCCESS => {
                buf.truncate(cb_io as usize);
                return Ok(Some(RegValue { ty: ty.0, data: buf }));
            }
            ERROR_MORE_DATA => cb = cb_io,           // grew between the two calls
            ERROR_FILE_NOT_FOUND => return Ok(None), // deleted between the two calls
            err => return Err(err.into()),
        }
    }
}

/// Writes the value with its own type and bytes, or deletes it when None.
fn write_value(key: &Key, name: PCWSTR, value: Option<&RegValue>) -> Result<()> {
    match value {
        Some(v) => unsafe { RegSetValueExW(key.0, name, None, REG_VALUE_TYPE(v.ty), Some(v.data.as_slice())) }.ok(),
        None => match unsafe { RegDeleteValueW(key.0, name) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            err => Err(err.into()),
        },
    }
}

/// False also when the key cannot be opened; callers only use it to skip work, never to delete.
fn key_exists(root: HKEY, subkey: &str) -> bool {
    matches!(open_key(root, subkey, KEY_QUERY_VALUE), Ok(Some(_)))
}

/// (subkeys, values) of HKCU\subkey. None = key absent or unreadable.
fn counts(subkey: &str) -> Option<(u32, u32)> {
    let key = open_key(HKEY_CURRENT_USER, subkey, KEY_READ).ok()??;
    let (mut subkeys, mut values) = (0u32, 0u32);
    let rc = unsafe {
        RegQueryInfoKeyW(
            key.0,
            None,
            None,
            None,
            Some(&mut subkeys),
            None,
            None,
            Some(&mut values),
            None,
            None,
            None,
            None,
        )
    };
    (rc == ERROR_SUCCESS).then_some((subkeys, values))
}

/// Deletes HKCU\subkey only when it has no subkeys and no values. Ok(true) = deleted.
fn delete_key_if_empty(subkey: &str) -> Result<bool> {
    assert!(subkey.starts_with(CLSID_KEY), "refusing to touch keys outside the Win+E CLSID");
    if counts(subkey) != Some((0, 0)) {
        return Ok(false);
    }
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        err => Err(err.into()),
    }
}

fn read_values(root: HKEY, subkey: &str) -> Result<(Option<RegValue>, Option<RegValue>)> {
    match open_key(root, subkey, KEY_QUERY_VALUE)? {
        Some(key) => Ok((read_value(&key, PCWSTR::null())?, read_value(&key, DELEGATE_EXECUTE)?)),
        None => Ok((None, None)),
    }
}

/// Creates the command key (and missing parents) and sets / deletes both values.
fn write_values(default: Option<&RegValue>, delegate: Option<&RegValue>) -> Result<()> {
    let mut raw = HKEY::default();
    let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(COMMAND_KEY),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut raw,
            Some(&mut disposition),
        )
    }
    .ok()?;
    let key = Key(raw);
    write_value(&key, PCWSTR::null(), default)?;
    write_value(&key, DELEGATE_EXECUTE, delegate)
}

fn read_state() -> Result<State> {
    let mut exists = [false; 4];
    for (slot, key) in exists.iter_mut().zip(CHAIN) {
        *slot = key_exists(HKEY_CURRENT_USER, key);
    }
    let (default, delegate) = read_values(HKEY_CURRENT_USER, COMMAND_KEY)?;
    Ok(State { exists, default, delegate })
}

/// Tells running shells that an association changed, so a cached verb lookup is not reused
/// (review WINE-5). Public API, the product's Win+E switch will do the same.
fn notify_shell(sec: &mut Section) {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    sec.row("셸 알림 (SHChangeNotify SHCNE_ASSOCCHANGED)", "보냄", verdict::OBSERVED);
}

// ---------- backup file ----------

fn backup_path() -> PathBuf {
    record::artifacts_dir().join("wine-backup.txt")
}

fn backup_tmp_path() -> PathBuf {
    record::artifacts_dir().join("wine-backup.txt.tmp")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    // from_str_radix alone would also take a '+' sign
    if s.len() % 2 != 0 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// "none" or "<type>:<hex bytes>".
fn encode_value(v: Option<&RegValue>) -> String {
    match v {
        Some(v) => format!("{}:{}", v.ty, hex(&v.data)),
        None => "none".into(),
    }
}

/// Some(None) = "none", None = malformed.
fn decode_value(s: &str) -> Option<Option<RegValue>> {
    if s == "none" {
        return Some(None);
    }
    let (ty, data) = s.split_once(':')?;
    Some(Some(RegValue { ty: ty.parse().ok()?, data: unhex(data)? }))
}

fn backup_text(b: &Backup) -> String {
    let exists: Vec<&str> = b.before.exists.iter().map(|e| if *e { "1" } else { "0" }).collect();
    format!(
        "{BACKUP_MAGIC}\nexists={}\ndefault={}\ndelegate={}\nours={}\n",
        exists.join(","),
        encode_value(b.before.default.as_ref()),
        encode_value(b.before.delegate.as_ref()),
        encode_value(Some(&b.ours)),
    )
}

fn parse_backup(text: &str) -> Option<Backup> {
    let mut lines = text.lines();
    if lines.next()? != BACKUP_MAGIC {
        return None;
    }
    let flags: Option<Vec<bool>> = lines
        .next()?
        .strip_prefix("exists=")?
        .split(',')
        .map(|f| match f {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        })
        .collect();
    let exists: [bool; 4] = flags?.try_into().ok()?;
    let default = decode_value(lines.next()?.strip_prefix("default=")?)?;
    let delegate = decode_value(lines.next()?.strip_prefix("delegate=")?)?;
    let ours = decode_value(lines.next()?.strip_prefix("ours=")?)??;
    Some(Backup { before: State { exists, default, delegate }, ours })
}

/// Temp file + flush + rename, then flush again and read back. The registry is only touched after
/// this returns Ok, so a power loss right after `on` cannot leave a changed key without its backup
/// (review WINE-4), and a crash mid-write never leaves a half-written file under the real name.
fn write_backup(b: &Backup) -> std::io::Result<()> {
    let tmp = backup_tmp_path();
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(backup_text(b).as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, backup_path())?;
    // FlushFileBuffers needs write access; this also commits the rename's metadata on NTFS.
    fs::OpenOptions::new().write(true).open(backup_path())?.sync_all()?;
    if read_backup().as_ref() != Some(b) {
        return Err(std::io::Error::other("백업 파일 다시 읽기 결과가 다름"));
    }
    Ok(())
}

fn read_backup() -> Option<Backup> {
    parse_backup(&fs::read_to_string(backup_path()).ok()?)
}

fn remove_backup() {
    let _ = fs::remove_file(backup_path());
    let _ = fs::remove_file(backup_tmp_path());
}

// ---------- reporting ----------

/// Hides the user-specific spike folder in results.md (drive letter case may differ).
fn masked(s: &str) -> String {
    let needle = record::SPIKE_DIR.as_bytes();
    let hay = s.as_bytes();
    if needle.is_empty() {
        return s.to_string();
    }
    let (mut out, mut i, mut last) = (String::new(), 0usize, 0usize);
    while i + needle.len() <= hay.len() {
        // The needle starts and ends with ASCII, so a match starts and ends on char boundaries.
        if hay[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            out.push_str(&s[last..i]);
            out.push_str("<spike>");
            i += needle.len();
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[last..]);
    out
}

fn type_name(ty: u32) -> String {
    let known = [
        (REG_SZ, "REG_SZ"),
        (REG_EXPAND_SZ, "REG_EXPAND_SZ"),
        (REG_MULTI_SZ, "REG_MULTI_SZ"),
        (REG_DWORD, "REG_DWORD"),
        (REG_BINARY, "REG_BINARY"),
    ];
    known.iter().find(|(t, _)| t.0 == ty).map_or_else(|| format!("type {ty}"), |(_, name)| (*name).to_string())
}

fn show(v: Option<&RegValue>) -> String {
    match v {
        None => "(없음)".into(),
        Some(v) => match v.text() {
            Some(t) if t.is_empty() => format!("\"\" (빈 문자열, {})", type_name(v.ty)),
            Some(t) => format!("{} ({})", masked(&t), type_name(v.ty)),
            None => format!("({}, {} bytes)", type_name(v.ty), v.data.len()),
        },
    }
}

fn show_exists(exists: &[bool; 4]) -> String {
    exists.iter().map(|e| if *e { "있음" } else { "없음" }).collect::<Vec<_>>().join(" / ")
}

fn report_state(sec: &mut Section, label: &str, st: &State) {
    sec.row(format!("{label}: 키 (CLSID / shell / opennewwindow / command)"), show_exists(&st.exists), verdict::OBSERVED);
    sec.row(format!("{label}: command (기본값)"), show(st.default.as_ref()), verdict::OBSERVED);
    sec.row(format!("{label}: command DelegateExecute"), show(st.delegate.as_ref()), verdict::OBSERVED);
}

fn report_hklm(sec: &mut Section) {
    match read_values(HKEY_LOCAL_MACHINE, HKLM_COMMAND_KEY) {
        Ok((default, delegate)) => {
            sec.row("HKLM 참고: command (기본값)", show(default.as_ref()), verdict::OBSERVED);
            sec.row("HKLM 참고: command DelegateExecute", show(delegate.as_ref()), verdict::OBSERVED);
        }
        Err(e) => sec.row("HKLM 참고 읽기", e, verdict::OBSERVED),
    }
}

/// Loose check (any string value mentioning tv-spike.exe), for display and for refusing `on`.
fn points_to_spike(st: &State) -> bool {
    st.default.as_ref().and_then(RegValue::text).is_some_and(|d| d.to_lowercase().contains("tv-spike.exe"))
}

// ---------- restore ----------

/// What to do with the command key when restoring.
#[derive(Debug, PartialEq, Eq)]
enum CommandAction {
    /// It existed before `on`: write both values back exactly (None deletes the value).
    WriteBack,
    /// `on` created it and it holds only what `on` wrote: delete it.
    Delete,
    /// `on` would have created it, but it is not there (`on` failed before creating it): skip.
    Nothing,
    /// `on` created it, but it now holds something `on` did not write: leave it and report.
    Refuse(&'static str),
}

/// Pure decision for the command key. `now` = current HKCU state, `now_counts` = (subkeys, values)
/// of the command key now.
fn plan_command(before: &State, ours: &RegValue, now: &State, now_counts: Option<(u32, u32)>) -> CommandAction {
    if before.exists[3] {
        return CommandAction::WriteBack;
    }
    if !now.exists[3] {
        // Review WINE-3: the old code refused here and skipped the parent-key cleanup.
        return CommandAction::Nothing;
    }
    let empty = RegValue::sz("");
    let default_ok = now.default.as_ref().is_none_or(|d| d == ours);
    let delegate_ok = now.delegate.as_ref().is_none_or(|d| *d == empty);
    // Exactly the values read above: no other value name may be present.
    let expected_values = u32::from(now.default.is_some()) + u32::from(now.delegate.is_some());
    match now_counts {
        Some((0, n)) if n == expected_values && default_ok && delegate_ok => CommandAction::Delete,
        Some(_) => CommandAction::Refuse("command 키에 스파이크가 쓰지 않은 값 또는 하위 키가 있어 삭제하지 않음"),
        None => CommandAction::Refuse("command 키 정보를 읽지 못해 삭제하지 않음"),
    }
}

/// Puts HKCU back to `before`. `ours` = the (Default) value `on` wrote.
fn restore(before: &State, ours: &RegValue) -> std::result::Result<(), String> {
    let now = read_state().map_err(|e| e.to_string())?;
    match plan_command(before, ours, &now, counts(COMMAND_KEY)) {
        CommandAction::WriteBack => {
            write_values(before.default.as_ref(), before.delegate.as_ref()).map_err(|e| e.to_string())?;
        }
        CommandAction::Delete => match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(COMMAND_KEY)) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => {}
            err => return Err(format!("command 키 삭제 실패: {err:?}")),
        },
        CommandAction::Nothing => {}
        CommandAction::Refuse(why) => return Err(why.into()),
    }
    // Parent keys `on` created: remove when empty, deepest first.
    for i in (0..3).rev() {
        if !before.exists[i] {
            delete_key_if_empty(CHAIN[i]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---------- commands ----------

fn status(sec: &mut Section) -> bool {
    match read_state() {
        Ok(st) => {
            report_state(sec, "현재 HKCU", &st);
            sec.row("현재 HKCU: 스파이크를 가리킴", points_to_spike(&st), verdict::OBSERVED);
        }
        Err(e) => sec.row("현재 HKCU 읽기", e, verdict::FAIL),
    }
    report_hklm(sec);
    let backup = match (backup_path().exists(), read_backup()) {
        (false, _) => "없음".to_string(),
        (true, Some(b)) => format!("있음 (켜기 전 키 {})", show_exists(&b.before.exists)),
        (true, None) => "있음 (형식 오류)".to_string(),
    };
    sec.row("백업 파일 (results/wine-backup.txt)", backup, verdict::OBSERVED);
    true
}

fn on(sec: &mut Section) -> bool {
    if backup_path().exists() {
        sec.row("켜기", "백업 파일이 이미 있음: 먼저 --wine off", verdict::FAIL);
        return false;
    }
    let before = match read_state() {
        Ok(st) => st,
        Err(e) => {
            sec.row("켜기 전 HKCU 읽기", e, verdict::FAIL);
            return false;
        }
    };
    report_state(sec, "켜기 전 HKCU", &before);
    report_hklm(sec);
    if points_to_spike(&before) {
        // Review WINE-1: the original state is unknown (an earlier backup was lost). Backing this up
        // would let `off` "restore" the spike and report success.
        sec.row(
            "켜기",
            "켜기 전 값이 이미 스파이크를 가리킴 (이전 백업 없음): 변경 없음. 원래 상태를 알 수 없어 수동 확인 필요",
            verdict::FAIL,
        );
        return false;
    }
    let ours = RegValue::sz(&format!("\"{}\"", sys::exe_path()));
    let backup = Backup { before: before.clone(), ours: ours.clone() };
    if let Err(e) = write_backup(&backup) {
        remove_backup(); // the registry is untouched, so the backup has no use
        sec.row("백업 파일 쓰기 (디스크 반영) + 재확인", e, verdict::FAIL);
        return false;
    }
    sec.row("백업 파일 쓰기 (디스크 반영) + 재확인", "results/wine-backup.txt", verdict::PASS);

    let empty = RegValue::sz("");
    let wrote = write_values(Some(&ours), Some(&empty));
    let after = read_state();
    let ok = wrote.is_ok()
        && matches!(&after, Ok(st) if st.exists == [true; 4]
            && st.default.as_ref() == Some(&ours)
            && st.delegate.as_ref() == Some(&empty));
    if ok {
        sec.row("HKCU 쓰기 + 재확인", show(Some(&ours)), verdict::PASS);
        notify_shell(sec);
        sec.note("이 상태에서 Win+E 를 누르면 스파이크가 새 프로세스로 떠야 함 (run-log 의 start 줄로 확인)");
        return true;
    }
    let detail = match &after {
        Ok(st) => format!(
            "쓰기 {} / 키 {} / 기본값 {} / DelegateExecute {}",
            wrote.as_ref().map_or_else(|e| e.to_string(), |_| "성공".into()),
            show_exists(&st.exists),
            show(st.default.as_ref()),
            show(st.delegate.as_ref())
        ),
        Err(e) => format!("쓰기 {wrote:?} / 다시 읽기 실패 {e}"),
    };
    sec.row("HKCU 쓰기 + 재확인", detail, verdict::FAIL);
    match restore(&before, &ours) {
        Ok(()) => {
            let same = read_state().is_ok_and(|st| st == before);
            sec.row("실패 후 롤백 = 켜기 전 상태", same, if same { verdict::PASS } else { verdict::FAIL });
            if same {
                remove_backup();
            }
        }
        Err(e) => sec.row("실패 후 롤백", e, verdict::FAIL),
    }
    false
}

fn off(sec: &mut Section) -> bool {
    let Some(backup) = read_backup() else {
        sec.row("끄기", "백업 파일 없음 또는 형식 오류: 레지스트리 변경 없음", verdict::FAIL);
        return false;
    };
    let before = &backup.before;
    let current = match read_state() {
        Ok(st) => st,
        Err(e) => {
            sec.row("끄기 전 HKCU 읽기", e, verdict::FAIL);
            return false;
        }
    };
    report_state(sec, "끄기 전 HKCU", &current);
    if current == *before {
        // `on` stopped between the backup and the registry write, or the key was restored by hand.
        // Nothing to restore, and keeping the backup would block both `on` and `off`.
        remove_backup();
        sec.row("끄기", "HKCU 가 이미 켜기 전 상태와 같음: 레지스트리 변경 없음, 백업 파일만 삭제", verdict::PASS);
        return true;
    }
    let ours_present = current.default.as_ref() == Some(&backup.ours);
    // `on` created the command key and it is gone already: only empty parent keys can be left.
    let ours_gone = !before.exists[3] && !current.exists[3];
    if !ours_present && !ours_gone {
        sec.row("끄기", "현재 값이 켜기 때 쓴 값과 다름 (다른 프로그램이 바꿈): 변경 없음, 백업 유지", verdict::FAIL);
        return false;
    }
    if let Err(e) = restore(before, &backup.ours) {
        sec.row("원복", e, verdict::FAIL);
        return false;
    }
    notify_shell(sec);
    match read_state() {
        Ok(after) => {
            report_state(sec, "원복 후 HKCU", &after);
            let same = after == *before;
            sec.row(
                "원복 후 상태 = 켜기 전 상태 (키 존재 + 두 값의 형식 · 바이트)",
                same,
                if same { verdict::PASS } else { verdict::FAIL },
            );
            if same {
                remove_backup();
                sec.note("백업 파일 삭제. 이제 Win+E 는 기본 탐색기를 열어야 함 (사용자 확인)");
            }
            same
        }
        Err(e) => {
            sec.row("원복 후 HKCU 읽기", e, verdict::FAIL);
            false
        }
    }
}

// ---------- check: processes started by Win+E ----------

/// Window class of the spike's main window (win.rs CLASS_NAME).
pub(crate) const SPIKE_CLASS: &str = "Winder.TvSpike";

/// Owned process handle.
pub(crate) struct Proc(pub(crate) HANDLE);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(crate) struct SpikeProc {
    pub(crate) pid: u32,
    pub(crate) created: u64,
    pub(crate) handle: Proc,
}

fn image_path(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// Other running processes of this same exe (same full image path), oldest first.
pub(crate) fn spike_processes() -> Vec<SpikeProc> {
    let me = std::process::id();
    let exe = sys::exe_path();
    let mut pids = vec![0u32; 8192];
    let mut needed = 0u32;
    let listed =
        unsafe { K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * size_of::<u32>()) as u32, &mut needed) };
    if !listed.as_bool() {
        return Vec::new();
    }
    pids.truncate((needed as usize / size_of::<u32>()).min(pids.len()));
    let mut out = Vec::new();
    for pid in pids.into_iter().filter(|&p| p != 0 && p != me) {
        // Query first; only a process of this exact exe is reopened with terminate / wait rights.
        let Ok(query) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            continue;
        };
        let query = Proc(query);
        if !image_path(query.0).is_some_and(|p| p.eq_ignore_ascii_case(&exe)) {
            continue;
        }
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        let Ok(handle) = (unsafe { OpenProcess(rights, false, pid) }) else {
            continue;
        };
        let handle = Proc(handle);
        let (mut c, mut e, mut k, mut u) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let created = match unsafe { GetProcessTimes(handle.0, &mut c, &mut e, &mut k, &mut u) } {
            Ok(()) => sys::ft_to_u64(c),
            Err(_) => 0,
        };
        out.push(SpikeProc { pid, created, handle });
    }
    out.sort_by_key(|p| p.created);
    out
}

/// The command line a process logged at start (run-log line "pid=<pid> start <profile> cmd=...").
fn logged_start(log: &str, pid: u32) -> Option<String> {
    let tag = format!(" pid={pid} start ");
    log.lines().rev().find_map(|l| l.split_once(&tag).map(|(_, rest)| rest.to_string()))
}

struct CloseCtx {
    pid: u32,
    posted: u32,
}

unsafe extern "system" fn close_spike_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut CloseCtx passed to EnumWindows below, alive for the whole call.
    let ctx = unsafe { &mut *(lparam.0 as *mut CloseCtx) };
    let mut owner = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
    if owner == ctx.pid {
        let mut class = [0u16; 64];
        let n = unsafe { GetClassNameW(hwnd, &mut class) };
        let is_spike = n > 0 && String::from_utf16_lossy(&class[..n as usize]) == SPIKE_CLASS;
        if is_spike && unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
            ctx.posted += 1;
        }
    }
    TRUE // keep enumerating
}

/// Posts WM_CLOSE to the spike's top-level windows of `pid`. Returns how many were posted.
pub(crate) fn close_spike_windows(pid: u32) -> u32 {
    let mut ctx = CloseCtx { pid, posted: 0 };
    let _ = unsafe { EnumWindows(Some(close_spike_window), LPARAM(&mut ctx as *mut CloseCtx as isize)) };
    ctx.posted
}

fn pass_if(ok: bool) -> &'static str {
    if ok { verdict::PASS } else { verdict::FAIL }
}

/// Expected: 3 processes from 3 Win+E presses. NFR-07: killing one leaves the others running.
fn check(sec: &mut Section) -> bool {
    const EXPECTED: usize = 3;
    let procs = spike_processes();
    let count_ok = procs.len() == EXPECTED;
    sec.row("실행 중인 스파이크 프로세스 수 (이 exe, 자신 제외)", procs.len(), pass_if(count_ok));
    sec.note(format!("기대값: Win+E {EXPECTED}회 → 서로 다른 프로세스 {EXPECTED}개 (NFR-07)"));
    let log = fs::read_to_string(record::artifacts_dir().join("run-log.txt")).unwrap_or_default();
    for p in &procs {
        let cmd = logged_start(&log, p.pid).map_or_else(|| "(run-log 에 start 줄 없음)".into(), |c| masked(&c));
        sec.row(
            format!("pid {}", p.pid),
            format!("생성 {} / {cmd}", record::utc_from_filetime(p.created)),
            verdict::OBSERVED,
        );
    }
    let Some((newest, rest)) = procs.split_last() else {
        sec.note("프로세스가 없어 강제 종료 시험 생략. Win+E 가 기본 탐색기를 열었다면 연결 실패");
        return false;
    };
    if rest.is_empty() {
        sec.note("1개뿐이라 강제 종료 시험 생략");
        return false;
    }
    // NFR-07: force-kill the newest; the others must keep running.
    let killed = unsafe { TerminateProcess(newest.handle.0, 1) }.is_ok()
        && unsafe { WaitForSingleObject(newest.handle.0, 5_000) } == WAIT_OBJECT_0;
    sec.row(format!("강제 종료 (가장 최근 pid {})", newest.pid), killed, pass_if(killed));
    std::thread::sleep(Duration::from_millis(1_500));
    let alive = rest.iter().filter(|p| unsafe { WaitForSingleObject(p.handle.0, 0) } == WAIT_TIMEOUT).count();
    let all_alive = alive == rest.len();
    sec.row("강제 종료 1.5초 뒤 나머지 프로세스 유지", format!("{alive} / {}", rest.len()), pass_if(all_alive));
    // Close the rest normally, so they release their shell objects as in a real close.
    let mut closed = 0;
    for p in rest {
        close_spike_windows(p.pid);
        if unsafe { WaitForSingleObject(p.handle.0, 10_000) } == WAIT_OBJECT_0 {
            closed += 1;
        }
    }
    let all_closed = closed == rest.len();
    sec.row("나머지 정상 종료 (WM_CLOSE, 10초 안)", format!("{closed} / {}", rest.len()), pass_if(all_closed));
    count_ok && killed && all_alive && all_closed
}

/// Entry for `--wine <status|on|off|check|check-dry>`. Returns the process exit code.
/// `check-dry` = the same check on windows started by hand (rehearsal before the real Win+E run).
pub fn main(cmd: Option<&str>) -> i32 {
    let Some(cmd @ ("status" | "on" | "off" | "check" | "check-dry")) = cmd else {
        record::log("usage: --wine status|on|off|check|check-dry");
        return 2;
    };
    let title = match cmd {
        "check-dry" => "S2 TV-02 Win+E (check 사전 시험: Win+E 아닌 직접 실행 창)".to_string(),
        _ => format!("S2 TV-02 Win+E ({cmd})"),
    };
    let mut sec = Section::new(title);
    let ok = match cmd {
        "on" => on(&mut sec),
        "off" => off(&mut sec),
        "check" | "check-dry" => check(&mut sec),
        _ => status(&mut sec),
    };
    sec.append_to_results();
    if ok && sec.failures() == 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand_sz(text: &str) -> RegValue {
        RegValue { ty: REG_EXPAND_SZ.0, data: RegValue::sz(text).data }
    }

    fn state(exists: [bool; 4], default: Option<RegValue>, delegate: Option<RegValue>) -> State {
        State { exists, default, delegate }
    }

    #[test]
    fn value_encoding_keeps_type_and_bytes() {
        let values = [
            RegValue::sz(""),
            RegValue::sz("\"C:\\a b\\한글 경로\\tv-spike.exe\""),
            expand_sz("%LOCALAPPDATA%\\Files\\Files.App.Launcher.exe"),
            RegValue { ty: REG_DWORD.0, data: 7u32.to_le_bytes().to_vec() },
            RegValue { ty: REG_BINARY.0, data: vec![0, 255, 16, 1] },
            RegValue { ty: REG_SZ.0, data: vec![] },
            RegValue { ty: REG_SZ.0, data: vec![0x41] }, // odd length, stored as is
        ];
        for v in values {
            assert_eq!(decode_value(&encode_value(Some(&v))), Some(Some(v.clone())));
        }
        assert_eq!(decode_value("none"), Some(None));
        for bad in ["", "hex:00", "1:zz", "1:0", "x:00", "1:+f", "-1:00"] {
            assert_eq!(decode_value(bad), None, "{bad}");
        }
    }

    #[test]
    fn backup_round_trip_and_rejects_malformed() {
        let b = Backup {
            before: state([true; 4], Some(expand_sz("%X%\\x.exe")), None),
            ours: RegValue::sz("\"C:\\s\\tv-spike.exe\""),
        };
        let text = backup_text(&b);
        assert_eq!(parse_backup(&text), Some(b.clone()));
        assert_eq!(parse_backup(&text.replace("exists=1,1,1,1", "exists=1,1,1")), None);
        assert_eq!(parse_backup(&text.replace("exists=1,1,1,1", "exists=1,1,1,x")), None);
        assert_eq!(parse_backup(&text.replace(BACKUP_MAGIC, "tv-spike wine backup v1")), None);
        let no_ours: String = text.lines().take(4).map(|l| format!("{l}\n")).collect();
        assert_eq!(parse_backup(&no_ours), None);
    }

    #[test]
    fn text_only_for_string_types() {
        assert_eq!(RegValue::sz("abc").text().as_deref(), Some("abc"));
        assert_eq!(expand_sz("%X%").text().as_deref(), Some("%X%"));
        assert_eq!(RegValue { ty: REG_DWORD.0, data: vec![1, 0, 0, 0] }.text(), None);
    }

    #[test]
    fn points_to_spike_is_loose() {
        let with = |v: RegValue| state([true; 4], Some(v), None);
        assert!(points_to_spike(&with(RegValue::sz("\"C:\\X\\TV-SPIKE.EXE\""))));
        assert!(points_to_spike(&with(expand_sz("%X%\\tv-spike.exe"))));
        assert!(!points_to_spike(&with(RegValue::sz("explorer.exe"))));
        assert!(!points_to_spike(&with(RegValue { ty: REG_BINARY.0, data: b"tv-spike.exe".to_vec() })));
        assert!(!points_to_spike(&state([true; 4], None, None)));
    }

    #[test]
    fn plan_command_cases() {
        let ours = RegValue::sz("\"C:\\s\\tv-spike.exe\"");
        let empty = RegValue::sz("");
        let absent = state([true, false, false, false], None, None);
        let present = state([true; 4], Some(expand_sz("%X%")), None);
        let now_ours = state([true; 4], Some(ours.clone()), Some(empty.clone()));

        // existed before `on`: always write back, whatever is there now
        assert_eq!(plan_command(&present, &ours, &now_ours, Some((0, 2))), CommandAction::WriteBack);
        // created by `on` and holds only its two values
        assert_eq!(plan_command(&absent, &ours, &now_ours, Some((0, 2))), CommandAction::Delete);
        // created by `on`, gone already (WINE-3)
        assert_eq!(plan_command(&absent, &ours, &absent, None), CommandAction::Nothing);
        // an extra value or a subkey
        assert!(matches!(plan_command(&absent, &ours, &now_ours, Some((0, 3))), CommandAction::Refuse(_)));
        assert!(matches!(plan_command(&absent, &ours, &now_ours, Some((1, 2))), CommandAction::Refuse(_)));
        assert!(matches!(plan_command(&absent, &ours, &now_ours, None), CommandAction::Refuse(_)));
        // only DelegateExecute left: delete if it is the only value, refuse if another value exists
        let partial = state([true; 4], None, Some(empty.clone()));
        assert_eq!(plan_command(&absent, &ours, &partial, Some((0, 1))), CommandAction::Delete);
        assert!(matches!(plan_command(&absent, &ours, &partial, Some((0, 2))), CommandAction::Refuse(_)));
        // default changed by someone else, or same text with another type
        let other = state([true; 4], Some(RegValue::sz("other.exe")), Some(empty.clone()));
        assert!(matches!(plan_command(&absent, &ours, &other, Some((0, 2))), CommandAction::Refuse(_)));
        let retyped = state([true; 4], Some(RegValue { ty: REG_EXPAND_SZ.0, data: ours.data.clone() }), None);
        assert!(matches!(plan_command(&absent, &ours, &retyped, Some((0, 1))), CommandAction::Refuse(_)));
        // DelegateExecute changed
        let delegated = state([true; 4], Some(ours.clone()), Some(RegValue::sz("{52205fd8-5dfb-447d-801a-d0b52f2e83e1}")));
        assert!(matches!(plan_command(&absent, &ours, &delegated, Some((0, 2))), CommandAction::Refuse(_)));
    }

    #[test]
    fn logged_start_takes_the_latest_line_of_that_pid() {
        let log = "t pid=7 start release cmd=\"a\"\nt pid=77 start release cmd=\"b\"\nt pid=7 start debug cmd=\"c\" --x\n";
        assert_eq!(logged_start(log, 7).as_deref(), Some("debug cmd=\"c\" --x"));
        assert_eq!(logged_start(log, 77).as_deref(), Some("release cmd=\"b\""));
        assert_eq!(logged_start(log, 8), None);
    }

    #[test]
    fn masked_ignores_drive_letter_case() {
        let dir = record::SPIKE_DIR;
        let flipped: String = dir
            .chars()
            .enumerate()
            .map(|(i, c)| if i == 0 { if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() } } else { c })
            .collect();
        assert_eq!(masked(&format!("\"{flipped}\\target\\release\\tv-spike.exe\"")), "\"<spike>\\target\\release\\tv-spike.exe\"");
        assert_eq!(masked("한글 경로 없음"), "한글 경로 없음");
    }
}
