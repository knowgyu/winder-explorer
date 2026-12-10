//! 레지스트리 시험 (M14, AC-20-2 · AC-20-3, BR-F-40 ~ BR-F-42, NFR-13 · NFR-14).
//!
//! 실제 `Run` 키 대신 `HKCU\Software\Winder\Test\<프로세스별 이름>` 아래로 옮긴 [`HkcuRegistry`] 만 쓴다:
//! - 값 형식 · 바이트 그대로 왕복 (REG_SZ · REG_EXPAND_SZ · REG_DWORD · REG_BINARY · REG_MULTI_SZ · 홀수 길이)
//! - 허용 대상 밖 쓰기 거부, 값 삭제만 (키는 남김), 없는 값 삭제 = 성공
//! - 실행 단축키 엔진 (`enable` → `disable`) 왕복: Run 값 원래 상태 복원 (Winder 를 가리키던 값 = 없음),
//!   백업 삭제 (상주 프로세스는 메모리 구현, 실제 상주 프로세스는 `tests/agent.rs`)
//! - 끝나면 시험 키를 지우고, 시험 전에 없던 `HKCU\Software\Winder` 도 비어 있으면 지운다. 실제 `Run` 값 ·
//!   실제 백업 값이 시험 전후로 같은지 확인한다

use winder_core::hotkey::{
    APP_SUBKEY, BACKUP_VALUE_NAME, HotkeyCombo, HotkeyStatus, MemoryAgent, RUN_SUBKEY,
    RUN_VALUE_NAME, RegType, RegValue, RegistryPort, RunValueState, disable, enable, load_backup,
    read_run_value, run_value_for, status,
};
use winder_shell::registry::{
    HkcuRegistry, TEST_ROOT, delete_key_if_empty, delete_test_tree, key_exists,
};

/// 시험 키 정리 (실패 · 패닉에도 실행).
struct TestKey {
    root: String,
    app_key_existed: bool,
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

fn real_state() -> (Option<RegValue>, Option<RegValue>) {
    let real = HkcuRegistry::new();
    (
        real.read_value(RUN_SUBKEY, RUN_VALUE_NAME).unwrap(),
        real.read_value(APP_SUBKEY, BACKUP_VALUE_NAME).unwrap(),
    )
}

#[test]
fn the_registry_port_and_engine_round_trip_under_the_test_key_only() {
    let real_before = real_state();
    let key = TestKey {
        root: format!(r"{TEST_ROOT}\registry-{}", std::process::id()),
        app_key_existed: key_exists(APP_SUBKEY),
    };
    let mut registry = HkcuRegistry::redirected(&key.root).unwrap();

    // 1. 값 형식 · 바이트 그대로 왕복 (앱 키 아래 시험 값).
    let values = [
        RegValue::sz(r#""C:\한글 경로\tool.exe" --tray"#),
        RegValue::expand_sz(r"%LOCALAPPDATA%\x\other.exe"),
        RegValue::dword(7),
        RegValue::binary(vec![0, 255, 16, 1]),
        RegValue::multi_sz(&["a", "나"]),
        RegValue {
            value_type: RegType::SZ,
            data: vec![0x41],
        },
    ];
    let sub = format!(r"{APP_SUBKEY}\Values");
    for (i, value) in values.iter().enumerate() {
        let name = format!("v{i}");
        registry.write_value(&sub, &name, value).unwrap();
        assert_eq!(
            registry.read_value(&sub, &name).unwrap().as_ref(),
            Some(value)
        );
    }
    registry.delete_value(&sub, "v0").unwrap();
    assert_eq!(registry.read_value(&sub, "v0").unwrap(), None);
    registry.delete_value(&sub, "v0").unwrap(); // 없는 값 삭제 = 성공
    assert!(
        key_exists(&registry.physical_subkey(&sub)),
        "값만 지우고 키는 남김"
    );
    assert_eq!(
        registry
            .read_value(r"Software\Winder\없는 키", "x")
            .unwrap(),
        None
    );
    assert!(
        registry
            .write_value(RUN_SUBKEY, "OtherProgram", &RegValue::dword(1))
            .is_err(),
        "Run 키의 다른 값은 쓰지 않음"
    );

    // 2. 실행 단축키 엔진 왕복 (BR-F-41 · 42, PBT-02 의 실제 레지스트리 대표 사례).
    let exe = r"C:\Tools\Winder\winder.exe";
    let initials = [
        RunValueState::Absent,
        RunValueState::Present(RegValue::sz(r#""C:\Other\tool.exe" --tray"#)),
        RunValueState::Present(RegValue::expand_sz(r"%LOCALAPPDATA%\x\other.exe")),
        RunValueState::Present(run_value_for(r"D:\Old\winder.exe")),
    ];
    for initial in initials {
        match &initial {
            RunValueState::Absent => registry.delete_value(RUN_SUBKEY, RUN_VALUE_NAME).unwrap(),
            RunValueState::Present(value) => {
                registry
                    .write_value(RUN_SUBKEY, RUN_VALUE_NAME, value)
                    .unwrap();
            }
        }
        let mut agent = MemoryAgent::new();
        let enabled = enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, exe, 1).unwrap();
        assert_eq!(enabled, HotkeyStatus::Ok, "{initial:?}");
        assert_eq!(
            read_run_value(&registry).unwrap(),
            RunValueState::Present(run_value_for(exe))
        );
        assert!(load_backup(&registry).unwrap().is_some());
        assert_eq!(status(&registry, &agent, exe).unwrap(), HotkeyStatus::Ok);
        assert_eq!(
            disable(&mut registry, &mut agent, exe).unwrap(),
            HotkeyStatus::Off
        );
        let expected = match &initial {
            RunValueState::Present(value) if value == &run_value_for(r"D:\Old\winder.exe") => {
                RunValueState::Absent
            }
            other => other.clone(),
        };
        assert_eq!(read_run_value(&registry).unwrap(), expected, "{initial:?}");
        assert_eq!(load_backup(&registry).unwrap(), None);
        assert!(!agent.is_running());
    }

    // 3. 실제 Run 값 · 실제 백업은 그대로.
    assert_eq!(real_state(), real_before);
    drop(key);
    assert!(!key_exists(&format!(
        r"{TEST_ROOT}\registry-{}",
        std::process::id()
    )));
}
