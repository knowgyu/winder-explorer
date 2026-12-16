//! Win+E 로 Winder 열기 (U21, FR-71 ~ 73): 내 계정 (HKCU) 의 "파일 탐색기 새 창" 명령을 Winder 로 바꾼다.
//!
//! - Win+E 는 Windows 가 잡고 있는 조합이라 실행 단축키 (RegisterHotKey) 로는 받을 수 없다. 대신 Win+E 가 실행하는
//!   `CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command` 를 HKCU 에 두어 덮는다
//!   (관리자 권한 없음, 내 계정만)
//! - 켜기: 지금 값 (다른 앱이 쓴 값) 이 있으면 `HKCU\Software\Winder\WinE` 에 백업한 뒤 `"<exe>"` +
//!   `DelegateExecute` (빈 값) 을 쓴다
//! - 끄기: 명령이 이 exe 를 가리킬 때만 되돌린다. 백업이 있으면 그 값으로, 없으면 이번에 만든 키를 지운다
//! - 다루는 키는 위 두 곳뿐 (고정). 시험은 [`WinE::redirected`] 로 `HKCU\Software\Winder\Test\...` 아래에서만

use crate::registry::{
    TEST_ROOT, WIN_E_BACKUP_KEY, WIN_E_CLSID_KEY, is_under_test_root,
    win_e_delete_if_empty as delete_if_empty, win_e_delete_tree as delete_tree,
    win_e_delete_value as delete_value, win_e_read_string as read_string,
    win_e_write_string as write_string,
};
use winder_core::error::{AppError, AppResult};
use winder_core::path::fold_case;

/// "파일 탐색기" (내 PC) 클래스 키 (HKCU\Software\Classes 아래).
pub const CLSID_KEY: &str = WIN_E_CLSID_KEY;
const SHELL_SUB: &str = "shell";
const OPEN_SUB: &str = r"shell\opennewwindow";
const COMMAND_SUB: &str = r"shell\opennewwindow\command";
const DELEGATE: &str = "DelegateExecute";
/// 켜기 전 값 백업 (Winder 앱 키 아래).
pub const BACKUP_KEY: &str = WIN_E_BACKUP_KEY;
const BACKUP_COMMAND: &str = "Command";
const BACKUP_DELEGATE: &str = "Delegate";

/// Win+E 상태.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinEStatus {
    /// Windows 기본 (HKCU 명령 없음).
    Default,
    /// 이 exe 로 열림.
    Winder,
    /// 다른 프로그램 명령 (값 그대로).
    Other(String),
}

/// Win+E 설정 (HKCU). 기본 = 실제 위치, [`WinE::redirected`] = 시험 키 아래.
#[derive(Debug, Clone, Default)]
pub struct WinE {
    prefix: Option<String>,
}

impl WinE {
    /// 실제 HKCU.
    pub fn new() -> Self {
        Self::default()
    }

    /// 시험용: 두 키를 `HKCU\<prefix>\...` 아래로 옮긴다 ([`TEST_ROOT`] 아래만).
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

    fn physical(&self, subkey: &str) -> String {
        match &self.prefix {
            Some(prefix) => format!("{prefix}\\{subkey}"),
            None => subkey.to_owned(),
        }
    }

    fn clsid(&self, sub: &str) -> String {
        self.physical(&format!("{CLSID_KEY}\\{sub}"))
    }

    /// 지금 상태 (`exe` = 이 Winder 실행 파일 전체 경로).
    pub fn status(&self, exe: &str) -> AppResult<WinEStatus> {
        Ok(match read_string(&self.clsid(COMMAND_SUB), "")? {
            None => WinEStatus::Default,
            Some(command) if points_to(&command, exe) => WinEStatus::Winder,
            Some(command) => WinEStatus::Other(command),
        })
    }

    /// 켜기: Win+E = `"<exe>"`. 다른 값이 있었으면 백업. 이미 켜져 있으면 그대로.
    pub fn enable(&self, exe: &str) -> AppResult<()> {
        let command_key = self.clsid(COMMAND_SUB);
        let backup_key = self.physical(BACKUP_KEY);
        match self.status(exe)? {
            WinEStatus::Winder => return Ok(()),
            WinEStatus::Other(command) => {
                write_string(&backup_key, BACKUP_COMMAND, &command)?;
                match read_string(&command_key, DELEGATE)? {
                    Some(delegate) => write_string(&backup_key, BACKUP_DELEGATE, &delegate)?,
                    None => delete_value(&backup_key, BACKUP_DELEGATE)?,
                }
            }
            WinEStatus::Default => {
                delete_value(&backup_key, BACKUP_COMMAND)?;
                delete_value(&backup_key, BACKUP_DELEGATE)?;
            }
        }
        write_string(&command_key, "", &format!("\"{exe}\""))?;
        write_string(&command_key, DELEGATE, "")
    }

    /// 끄기: 명령이 이 exe 를 가리킬 때만 백업으로 되돌리거나 (없으면) 만든 키를 지운다. 반환 = 되돌렸는지.
    pub fn disable(&self, exe: &str) -> AppResult<bool> {
        if self.status(exe)? != WinEStatus::Winder {
            return Ok(false);
        }
        let command_key = self.clsid(COMMAND_SUB);
        let backup_key = self.physical(BACKUP_KEY);
        match read_string(&backup_key, BACKUP_COMMAND)? {
            Some(previous) => {
                write_string(&command_key, "", &previous)?;
                match read_string(&backup_key, BACKUP_DELEGATE)? {
                    Some(delegate) => write_string(&command_key, DELEGATE, &delegate)?,
                    None => delete_value(&command_key, DELEGATE)?,
                }
            }
            None => {
                delete_tree(&self.clsid(OPEN_SUB))?;
                delete_if_empty(&self.clsid(SHELL_SUB))?;
                delete_if_empty(&self.physical(CLSID_KEY))?;
            }
        }
        delete_tree(&backup_key)?;
        Ok(true)
    }
}

/// 명령 문자열이 `exe` 를 실행하는지 (따옴표 · 대소문자 무시, 뒤 인수 허용).
pub fn points_to(command: &str, exe: &str) -> bool {
    let command = fold_case(command.trim());
    let exe = fold_case(exe.trim());
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => command.split(' ').next().unwrap_or(""),
    };
    !exe.is_empty() && program == exe
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{delete_test_tree, open_key};
    use windows::Win32::System::Registry::KEY_READ;

    const EXE: &str = r"C:\Users\me\AppData\Local\Programs\Winder\winder.exe";

    #[test]
    fn command_matching_ignores_quotes_case_and_arguments() {
        assert!(points_to(&format!("\"{EXE}\""), EXE));
        assert!(points_to(&format!("\"{}\" %1", EXE.to_uppercase()), EXE));
        assert!(points_to(EXE, EXE));
        assert!(!points_to(r#""C:\Program Files\Files\files.exe""#, EXE));
        assert!(!points_to("", EXE));
        assert!(!points_to(&format!("\"{EXE}\""), ""));
    }

    #[test]
    fn redirection_stays_under_the_test_root() {
        assert!(WinE::redirected(r"Software\Classes").is_err());
        assert!(WinE::redirected(r"Software\Winder").is_err());
        assert!(WinE::redirected(r"Software\Winder\Test\win-e").is_ok());
    }

    #[test]
    fn enable_then_disable_leaves_nothing_behind() {
        let root = r"Software\Winder\Test\win-e-clean";
        let _ = delete_test_tree(root);
        let w = WinE::redirected(root).unwrap();
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Default);
        w.enable(EXE).unwrap();
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Winder);
        let command = format!(r"{root}\{CLSID_KEY}\{COMMAND_SUB}");
        assert_eq!(
            read_string(&command, DELEGATE).unwrap(),
            Some(String::new())
        );
        w.enable(EXE).unwrap();
        assert!(w.disable(EXE).unwrap());
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Default);
        assert!(
            open_key(&format!(r"{root}\{CLSID_KEY}"), KEY_READ)
                .unwrap()
                .is_none()
        );
        assert!(!w.disable(EXE).unwrap());
        delete_test_tree(root).unwrap();
    }

    #[test]
    fn another_apps_command_is_backed_up_and_restored() {
        let root = r"Software\Winder\Test\win-e-other";
        let _ = delete_test_tree(root);
        let w = WinE::redirected(root).unwrap();
        let command = format!(r"{root}\{CLSID_KEY}\{COMMAND_SUB}");
        let other = r#""C:\Apps\Files\files.exe""#;
        write_string(&command, "", other).unwrap();
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Other(other.to_owned()));
        // 다른 앱 명령일 때 끄기는 아무것도 하지 않는다.
        assert!(!w.disable(EXE).unwrap());
        w.enable(EXE).unwrap();
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Winder);
        assert!(w.disable(EXE).unwrap());
        assert_eq!(w.status(EXE).unwrap(), WinEStatus::Other(other.to_owned()));
        assert_eq!(read_string(&command, DELEGATE).unwrap(), None);
        delete_test_tree(root).unwrap();
    }
}
