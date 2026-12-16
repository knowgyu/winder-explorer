//! HKCU 레지스트리 (`RegistryPort` 실제 구현, LC-11, BR-F-40, NFR-13 · NFR-14).
//!
//! - 값 단위 읽기 · 쓰기 · 삭제만 한다. 키는 지우지 않는다 (자동 시작 `Run` 키 자체를 지우는 경로 없음)
//! - 쓰기 · 삭제는 core 의 허용 대상 (`Run` 의 `Winder` 값 1개, `HKCU\Software\Winder` 아래) 만
//!   (`winder_core::hotkey::is_allowed_registry_target`, 쓰기 대상 고정 = 보안 패턴 Allow-list)
//! - 값 형식 · 바이트를 그대로 읽고 쓴다 (`REG_EXPAND_SZ` 확장 안 함, 원복 정확성 NFR-14)
//! - 시험용 [`HkcuRegistry::redirected`]: 모든 하위 키를 `HKCU\Software\Winder\Test\<이름>` 아래로 옮긴다.
//!   허용 대상 판정은 옮기기 전 (논리) 경로로 하므로 실제 `Run` 키에는 닿지 않는다 (M14)

use winder_core::error::{AppError, AppResult};
use winder_core::hotkey::{
    APP_SUBKEY, RegType, RegValue, RegistryPort, is_allowed_registry_target,
};
use winder_core::path::fold_case;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW,
    RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::boundary::win32_error;

/// 시험용 키 (HKCU 기준). [`HkcuRegistry::redirected`] 와 시험 정리 함수는 이 아래만 다룬다.
pub const TEST_ROOT: &str = r"Software\Winder\Test";

/// 연 키. Drop 에서 닫는다 (미리 정의된 루트는 감싸지 않음).
pub(crate) struct Key(pub(crate) HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: RegOpenKeyExW · RegCreateKeyExW 가 연 키, 1번만 닫는다.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// HKCU 하위 키 열기. 없으면 `Ok(None)`.
pub(crate) fn open_key(subkey: &str, access: REG_SAM_FLAGS) -> AppResult<Option<Key>> {
    let mut raw = HKEY::default();
    // SAFETY: HKCU 루트, NUL 로 끝나는 하위 키 이름, out 키는 지역 변수.
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            None,
            access,
            &mut raw,
        )
    };
    match code {
        ERROR_SUCCESS => Ok(Some(Key(raw))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        other => Err(win32_error(
            other,
            &format!("레지스트리 키 열기 HKCU\\{subkey}"),
        )),
    }
}

/// HKCU 하위 키 만들기 (없는 상위 키 포함) · 열기.
pub(crate) fn create_key(subkey: &str) -> AppResult<Key> {
    let mut raw = HKEY::default();
    // SAFETY: HKCU 루트, 하위 키 이름, 클래스 없음, 기본 보안, out 키는 지역 변수.
    let code = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(subkey),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut raw,
            None,
        )
    };
    if code == ERROR_SUCCESS {
        Ok(Key(raw))
    } else {
        Err(win32_error(
            code,
            &format!("레지스트리 키 만들기 HKCU\\{subkey}"),
        ))
    }
}

/// 값 읽기 (형식 · 바이트 그대로). 없으면 `Ok(None)`.
pub(crate) fn query_value(key: &Key, name: &str, context: &str) -> AppResult<Option<RegValue>> {
    let name = HSTRING::from(name);
    let mut size: u32 = 0;
    // SAFETY: 열린 키, NUL 로 끝나는 값 이름, 크기만 묻는다.
    match unsafe { RegQueryValueExW(key.0, &name, None, None, None, Some(&mut size)) } {
        ERROR_SUCCESS => {}
        ERROR_FILE_NOT_FOUND => return Ok(None),
        other => return Err(win32_error(other, context)),
    }
    loop {
        let mut value_type = REG_VALUE_TYPE::default();
        // 크기를 물은 뒤 값이 커졌으면 ERROR_MORE_DATA 가 나오도록 0 길이 버퍼는 쓰지 않는다.
        let mut buffer = vec![0u8; (size as usize).max(2)];
        let mut written = buffer.len() as u32;
        // SAFETY: 열린 키, 버퍼와 그 길이 (written) 를 함께 넘긴다.
        let code = unsafe {
            RegQueryValueExW(
                key.0,
                &name,
                None,
                Some(&mut value_type),
                Some(buffer.as_mut_ptr()),
                Some(&mut written),
            )
        };
        match code {
            ERROR_SUCCESS => {
                buffer.truncate(written as usize);
                return Ok(Some(RegValue {
                    value_type: RegType(value_type.0),
                    data: buffer,
                }));
            }
            ERROR_MORE_DATA => size = written,
            ERROR_FILE_NOT_FOUND => return Ok(None),
            other => return Err(win32_error(other, context)),
        }
    }
}

/// HKCU 레지스트리 (`RegistryPort`). 기본 = 실제 HKCU, [`HkcuRegistry::redirected`] = 시험 키 아래.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HkcuRegistry {
    /// 시험용 앞머리 (`TEST_ROOT` 아래). `None` = 실제 위치.
    prefix: Option<String>,
}

impl HkcuRegistry {
    /// 실제 HKCU.
    pub fn new() -> Self {
        Self::default()
    }

    /// 시험용: 모든 하위 키를 `HKCU\<prefix>\<하위 키>` 로 옮긴다. `prefix` 는 [`TEST_ROOT`] 이거나 그 아래여야
    /// 한다 (아니면 `Unsupported`).
    pub fn redirected(prefix: &str) -> AppResult<Self> {
        let prefix = prefix.trim_end_matches('\\');
        if !is_under_test_root(prefix) {
            return Err(AppError::unsupported(format!(
                "시험 레지스트리는 HKCU\\{TEST_ROOT} 아래만 쓸 수 있습니다: {prefix}"
            )));
        }
        Ok(Self {
            prefix: Some(prefix.to_owned()),
        })
    }

    /// 실제로 다룰 하위 키 (HKCU 기준).
    pub fn physical_subkey(&self, subkey: &str) -> String {
        let subkey = subkey.trim_matches('\\');
        match &self.prefix {
            Some(prefix) => format!("{prefix}\\{subkey}"),
            None => subkey.to_owned(),
        }
    }

    fn check_allowed(subkey: &str, name: &str) -> AppResult<()> {
        if is_allowed_registry_target(subkey, name) {
            Ok(())
        } else {
            Err(AppError::unsupported(format!(
                "허용하지 않는 레지스트리 대상: HKCU\\{subkey} [{name}]"
            )))
        }
    }
}

impl RegistryPort for HkcuRegistry {
    fn read_value(&self, subkey: &str, name: &str) -> AppResult<Option<RegValue>> {
        let physical = self.physical_subkey(subkey);
        let Some(key) = open_key(&physical, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        query_value(
            &key,
            name,
            // check:diagnostic-context: 레지스트리 읽기 오류 문맥.
            &format!("레지스트리 값 읽기 HKCU\\{physical} [{name}]"),
        )
    }

    fn write_value(&mut self, subkey: &str, name: &str, value: &RegValue) -> AppResult<()> {
        Self::check_allowed(subkey, name)?;
        let physical = self.physical_subkey(subkey);
        let key = create_key(&physical)?;
        // SAFETY: 열린 키, NUL 로 끝나는 값 이름, 형식 번호와 바이트 그대로.
        let code = unsafe {
            RegSetValueExW(
                key.0,
                &HSTRING::from(name),
                None,
                REG_VALUE_TYPE(value.value_type.0),
                Some(&value.data),
            )
        };
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(win32_error(
                code,
                &format!("레지스트리 값 쓰기 HKCU\\{physical} [{name}]"),
            ))
        }
    }

    fn delete_value(&mut self, subkey: &str, name: &str) -> AppResult<()> {
        Self::check_allowed(subkey, name)?;
        let physical = self.physical_subkey(subkey);
        let Some(key) = open_key(&physical, KEY_SET_VALUE)? else {
            return Ok(());
        };
        // SAFETY: 열린 키, NUL 로 끝나는 값 이름. 값만 지운다 (키는 그대로).
        match unsafe { RegDeleteValueW(key.0, &HSTRING::from(name)) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(win32_error(
                other,
                &format!("레지스트리 값 삭제 HKCU\\{physical} [{name}]"),
            )),
        }
    }
}

pub(crate) fn is_under_test_root(subkey: &str) -> bool {
    let key = fold_case(subkey.trim_end_matches('\\'));
    let root = fold_case(TEST_ROOT);
    key == root || key.starts_with(&format!("{root}\\"))
}

/// HKCU `REG_DWORD` 읽기 (읽기 전용 조회: 테마 설정 등). 없거나 형식이 다르면 `None`.
pub fn read_dword(subkey: &str, name: &str) -> Option<u32> {
    let key = open_key(subkey, KEY_QUERY_VALUE).ok()??;
    // check:diagnostic-context: 레지스트리 읽기 오류 문맥.
    let value = query_value(&key, name, "레지스트리 값 읽기").ok()??;
    let bytes: [u8; 4] = value.data.as_slice().try_into().ok()?;
    (value.value_type == RegType(REG_DWORD.0)).then(|| u32::from_le_bytes(bytes))
}

/// HKCU 키가 있는지 (읽기 전용).
pub fn key_exists(subkey: &str) -> bool {
    matches!(open_key(subkey, KEY_QUERY_VALUE), Ok(Some(_)))
}

/// 시험 키 정리: `HKCU\<subkey>` 와 그 아래 전체 삭제. [`TEST_ROOT`] 아래가 아니면 `Unsupported` (거부).
pub fn delete_test_tree(subkey: &str) -> AppResult<()> {
    if !is_under_test_root(subkey) {
        return Err(AppError::unsupported(format!(
            "시험 키가 아닌 곳은 지우지 않습니다: HKCU\\{subkey}"
        )));
    }
    // SAFETY: HKCU 루트, NUL 로 끝나는 하위 키 이름 (시험 키 아래만, 위에서 확인).
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => {}
        other => return Err(win32_error(other, &format!("시험 키 삭제 HKCU\\{subkey}"))),
    }
    // RegDeleteTreeW 는 지정한 키까지 지운다. 남아 있으면 (다른 프로세스가 그사이 만든 경우 등) 한 번 더.
    // SAFETY: 위와 같은 시험 키.
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(win32_error(other, &format!("시험 키 삭제 HKCU\\{subkey}"))),
    }
}

/// `HKCU\<subkey>` 가 비어 있으면 (하위 키 · 값 없음) 지운다. 앱 키 (`HKCU\Software\Winder`) 와 그 아래만
/// 받는다 (시험 뒤 정리용). 반환 = 지웠는지.
pub fn delete_key_if_empty(subkey: &str) -> AppResult<bool> {
    let key_name = fold_case(subkey.trim_end_matches('\\'));
    let app = fold_case(APP_SUBKEY);
    if key_name != app && !key_name.starts_with(&format!("{app}\\")) {
        return Err(AppError::unsupported(format!(
            "앱 키가 아닌 곳은 지우지 않습니다: HKCU\\{subkey}"
        )));
    }
    let Some(key) = open_key(subkey, KEY_READ)? else {
        return Ok(false);
    };
    let (mut subkeys, mut values) = (0u32, 0u32);
    // SAFETY: 열린 키, 하위 키 수 · 값 수만 받는다.
    let code = unsafe {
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
    drop(key);
    if code != ERROR_SUCCESS {
        return Err(win32_error(
            code,
            &format!("레지스트리 키 정보 HKCU\\{subkey}"),
        ));
    }
    if subkeys != 0 || values != 0 {
        return Ok(false);
    }
    // SAFETY: HKCU 루트, 비어 있음을 확인한 앱 키.
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        other => Err(win32_error(other, &format!("빈 키 삭제 HKCU\\{subkey}"))),
    }
}

// ---------- Win+E (U21, crate::win_e) ----------

/// Win+E 쓰기 허용 대상: "파일 탐색기" 클래스 키 · 백업 키와 그 아래 (시험 키 아래 사본 포함). 고정 Allow-list.
fn check_win_e_target(subkey: &str) -> AppResult<()> {
    let key = fold_case(subkey.trim_end_matches('\\'));
    let logical = if is_under_test_root(&key) {
        // 시험 키: <TEST_ROOT>\<이름>\ 뒤가 논리 경로.
        let rest = &key[fold_case(TEST_ROOT).len()..];
        rest.trim_start_matches('\\')
            .split_once('\\')
            .map_or(String::new(), |(_, logical)| logical.to_owned())
    } else {
        key
    };
    let allowed = [WIN_E_CLSID_KEY, WIN_E_BACKUP_KEY].iter().any(|root| {
        let root = fold_case(root);
        logical == root || logical.starts_with(&format!("{root}\\"))
    });
    if allowed {
        Ok(())
    } else {
        Err(AppError::unsupported(format!(
            "허용하지 않는 레지스트리 대상 (Win+E): HKCU\\{subkey}"
        )))
    }
}

/// "파일 탐색기" (내 PC) 클래스 키 (HKCU\Software\Classes 아래). Win+E 가 여는 명령이 이 아래에 있다.
pub const WIN_E_CLSID_KEY: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
/// Win+E 켜기 전 값 백업 (Winder 앱 키 아래).
pub const WIN_E_BACKUP_KEY: &str = r"Software\Winder\WinE";
pub(crate) fn win_e_read_string(subkey: &str, name: &str) -> AppResult<Option<String>> {
    let Some(key) = open_key(subkey, KEY_QUERY_VALUE)? else {
        return Ok(None);
    };
    // check:diagnostic-context: 레지스트리 읽기 오류 문맥.
    let context = format!("레지스트리 값 읽기 HKCU\\{subkey} [{name}]");
    let Some(value) = query_value(&key, name, &context)? else {
        return Ok(None);
    };
    let units: Vec<u16> = value
        .data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    Ok(Some(String::from_utf16_lossy(&units)))
}

pub(crate) fn win_e_write_string(subkey: &str, name: &str, value: &str) -> AppResult<()> {
    check_win_e_target(subkey)?;
    let key = create_key(subkey)?;
    let bytes: Vec<u8> = value
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: 열린 키, NUL 로 끝나는 값 이름, REG_SZ 바이트 (NUL 포함).
    let code = unsafe { RegSetValueExW(key.0, &HSTRING::from(name), None, REG_SZ, Some(&bytes)) };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(win32_error(
            code,
            &format!("레지스트리 값 쓰기 HKCU\\{subkey} [{name}]"),
        ))
    }
}

pub(crate) fn win_e_delete_value(subkey: &str, name: &str) -> AppResult<()> {
    check_win_e_target(subkey)?;
    let Some(key) = open_key(subkey, KEY_SET_VALUE)? else {
        return Ok(());
    };
    // SAFETY: 열린 키, NUL 로 끝나는 값 이름.
    match unsafe { RegDeleteValueW(key.0, &HSTRING::from(name)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(win32_error(
            other,
            &format!("레지스트리 값 삭제 HKCU\\{subkey} [{name}]"),
        )),
    }
}

/// Win+E 키와 그 아래 전체 삭제.
pub(crate) fn win_e_delete_tree(subkey: &str) -> AppResult<()> {
    check_win_e_target(subkey)?;
    // SAFETY: HKCU 루트, NUL 로 끝나는 하위 키 이름.
    match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => {}
        other => {
            return Err(win32_error(
                other,
                &format!("레지스트리 키 삭제 HKCU\\{subkey}"),
            ));
        }
    }
    // SAFETY: 위와 같은 키 (RegDeleteTreeW 가 남긴 빈 키).
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(win32_error(
            other,
            &format!("레지스트리 키 삭제 HKCU\\{subkey}"),
        )),
    }
}

/// 비어 있으면 (하위 키 · 값 없음) 지운다. 다른 앱 값이 남은 키는 그대로.
pub(crate) fn win_e_delete_if_empty(subkey: &str) -> AppResult<()> {
    check_win_e_target(subkey)?;
    let Some(key) = open_key(subkey, KEY_READ)? else {
        return Ok(());
    };
    let (mut subkeys, mut values) = (0u32, 0u32);
    // SAFETY: 열린 키, 하위 키 수 · 값 수만 받는다.
    let code = unsafe {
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
    drop(key);
    if code != ERROR_SUCCESS || subkeys != 0 || values != 0 {
        return Ok(());
    }
    // SAFETY: HKCU 루트, 비어 있음을 확인한 키.
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(subkey)) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        other => Err(win32_error(other, &format!("빈 키 삭제 HKCU\\{subkey}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirection_stays_under_the_test_root() {
        let registry = HkcuRegistry::redirected(r"Software\Winder\Test\unit").unwrap();
        assert_eq!(
            registry.physical_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            r"Software\Winder\Test\unit\Software\Microsoft\Windows\CurrentVersion\Run"
        );
        for outside in [
            r"Software\Winder",
            r"Software\WinderTest",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "",
        ] {
            assert!(HkcuRegistry::redirected(outside).is_err(), "{outside}");
            assert!(delete_test_tree(outside).is_err(), "{outside}");
        }
        assert!(delete_key_if_empty(r"Software\Microsoft").is_err());
        assert_eq!(
            HkcuRegistry::new().physical_subkey(r"\Software\X\"),
            r"Software\X"
        );
    }

    #[test]
    fn writes_outside_the_allow_list_are_refused_before_touching_the_registry() {
        let mut registry = HkcuRegistry::redirected(r"Software\Winder\Test\unit-refuse").unwrap();
        let error = registry
            .write_value(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                "Other",
                &RegValue::dword(1),
            )
            .unwrap_err();
        assert_eq!(error.kind, winder_core::error::ErrorKind::Unsupported);
        assert!(registry.delete_value(r"Software\Other", "x").is_err());
    }
}
