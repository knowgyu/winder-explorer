//! 실행 단축키 엔진 예시 테스트 (M7). 대상: BR-F-40 ~ 46, AC-20-2 · AC-20-3 · AC-20-4 (엔진), NFR-13 · NFR-14,
//! 리뷰 M1 회귀 (Run 값 롤백 · 자기 백업), 구현 세부 1 ~ 5. 레지스트리 · 상주 프로세스 = 메모리 구현.

use winder_core::AppResult;
use winder_core::error::ErrorKind;
use winder_core::hotkey::{
    AGENT_ARG, APP_SUBKEY, AgentPort, AgentState, BACKUP_VALUE_NAME, DISMISSED_VALUE_NAME,
    EXE_FILE_NAME, HOTKEY_OFF_ARG, HotkeyBackup, HotkeyCombo, HotkeyKey, HotkeyStatus,
    MAX_DISMISSALS, MemoryAgent, MemoryRegistry, NoticeDismissal, RUN_SUBKEY, RUN_VALUE_NAME,
    RegType, RegValue, RegistryFault, RegistryPort, RunTarget, RunValueState, classify_run_value,
    command_exe_path, disable, enable, is_allowed_registry_target, load_backup, load_dismissals,
    path_mismatch_message, points_to_winder, run_value_for, save_dismissal, startup_notice, status,
    status_from,
};
use winder_core::startup::{LaunchMode, parse_launch_args};
use winder_core::state::NoticeKind;
use winder_core::strings::{StrKey, text, text_with};

const EXE: &str = r"C:\Program Files\Winder\winder.exe";
const OTHER: &str = r#""C:\Tools\tray.exe" --minimized"#;
const EVIL: &str = r"C:\Evil\x.exe";

fn sz(text: &str) -> RunValueState {
    RunValueState::Present(RegValue::sz(text))
}

/// 켜기가 쓰는 값 (구현 세부 1).
fn ours() -> RunValueState {
    sz(r#""C:\Program Files\Winder\winder.exe" --hotkey-agent"#)
}

fn combo(text: &str) -> HotkeyCombo {
    text.parse().expect("valid combination")
}

fn turn_on(registry: &mut MemoryRegistry, agent: &mut MemoryAgent) -> AppResult<HotkeyStatus> {
    enable(registry, agent, HotkeyCombo::DEFAULT, EXE, 1_000)
}

fn backup_of(state: RunValueState) -> RegValue {
    HotkeyBackup {
        state,
        saved_at_ms: 5,
    }
    .encode()
}

/// 바뀐 레지스트리 값 (`하위 키\값 이름`, 삭제 여부).
fn changes(registry: &MemoryRegistry) -> Vec<(String, bool)> {
    registry
        .changes()
        .iter()
        .map(|c| (format!(r"{}\{}", c.subkey, c.name), c.deleted))
        .collect()
}

/// BR-F-40 · NFR-13: 쓰기 대상 = HKCU 의 `Run\Winder` 값 1개와 `Software\Winder` 아래뿐 (대소문자 무시).
#[test]
fn writes_are_limited_to_the_run_value_and_the_app_key() {
    assert_eq!(RUN_SUBKEY, r"Software\Microsoft\Windows\CurrentVersion\Run");
    assert_eq!(RUN_VALUE_NAME, "Winder");
    assert_eq!(APP_SUBKEY, r"Software\Winder");
    for (subkey, name, allowed) in [
        (RUN_SUBKEY, "Winder", true),
        (
            r"software\microsoft\windows\currentversion\run\",
            "WINDER",
            true,
        ),
        (RUN_SUBKEY, "OneDrive", false),
        (
            r"Software\Microsoft\Windows\CurrentVersion\RunOnce",
            "Winder",
            false,
        ),
        (r"Software\Winder", "HotkeyBackup", true),
        (r"Software\Winder\Test", "x", true),
        (r"Software\WinderX", "x", false),
        (r"Software\Classes\Folder\shell\open", "", false),
        (
            r"Software\Microsoft\Windows\CurrentVersion\Explorer",
            "x",
            false,
        ),
    ] {
        assert_eq!(
            is_allowed_registry_target(subkey, name),
            allowed,
            r"{subkey} [{name}]"
        );
    }
    let mut registry = MemoryRegistry::new();
    let error = registry
        .write_value(RUN_SUBKEY, "OneDrive", &RegValue::dword(1))
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
    assert!(registry.delete_value(r"Software\Other", "x").is_err());
    assert!(registry.changes().is_empty());
}

/// 구현 세부 1: Run 값 = REG_SZ `"<exe>" --hotkey-agent` (끝 NUL, 조합 없음), 상주 실행 인수 · 복구 인수.
#[test]
fn the_run_value_starts_the_agent_of_this_exe() {
    assert_eq!(AGENT_ARG, "--hotkey-agent");
    assert_eq!(HOTKEY_OFF_ARG, "--hotkey-off");
    assert_eq!(EXE_FILE_NAME, "winder.exe");
    let value = run_value_for(EXE);
    assert_eq!(value.value_type, RegType::SZ);
    assert_eq!(
        value.text().as_deref(),
        Some(r#""C:\Program Files\Winder\winder.exe" --hotkey-agent"#)
    );
    assert_eq!(value.data[value.data.len() - 2..], [0, 0]);
    assert_eq!(
        parse_launch_args(["--hotkey-agent"]),
        LaunchMode::HotkeyAgent { combo: None }
    );
}

/// AC-20-2 (값 없음) · NFR-14 · BR-F-41 · 42: 켜기 → 끄기 → 값 없음, 백업 없음, 상주 프로세스 종료.
/// AC-20-3: 바뀐 값 = `Run\Winder` 와 `Software\Winder\HotkeyBackup` 뿐.
#[test]
fn round_trip_from_no_value() {
    let mut registry = MemoryRegistry::new();
    let mut agent = MemoryAgent::new();
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    assert_eq!(registry.run_value(), ours());
    assert_eq!(
        registry.backup(),
        Some(HotkeyBackup {
            state: RunValueState::Absent,
            saved_at_ms: 1_000,
        })
    );
    assert_eq!(
        agent.state(),
        Ok(AgentState::Registered(HotkeyCombo::DEFAULT))
    );
    assert_eq!(status(&registry, &agent, EXE), Ok(HotkeyStatus::Ok));

    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), RunValueState::Absent);
    assert_eq!(registry.backup(), None);
    assert!(!agent.is_running());
    assert_eq!(registry.value_count(), 0);
    let run = format!(r"{RUN_SUBKEY}\{RUN_VALUE_NAME}");
    let backup = format!(r"{APP_SUBKEY}\{BACKUP_VALUE_NAME}");
    assert_eq!(
        changes(&registry),
        [
            (backup.clone(), false),
            (run.clone(), false),
            (run, true),
            (backup, true),
        ]
    );
}

/// AC-20-2 (값 있음) · NFR-14: 다른 프로그램 값을 형식 · 바이트 그대로 되돌린다 (끝 NUL 없는 값 포함).
#[test]
fn round_trip_restores_another_programs_value_byte_for_byte() {
    for original in [
        RegValue::sz(OTHER),
        RegValue::expand_sz(r"%LOCALAPPDATA%\Tool\tool.exe --x"),
        RegValue::dword(1),
        RegValue::binary(vec![1, 2, 3]),
        RegValue {
            value_type: RegType::SZ,
            data: vec![0x41, 0x00, 0x42],
        },
        RegValue::multi_sz(&[EXE, "x"]),
    ] {
        let initial = RunValueState::Present(original.clone());
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        let mut agent = MemoryAgent::new();
        assert_eq!(
            turn_on(&mut registry, &mut agent),
            Ok(HotkeyStatus::Ok),
            "{original:?}"
        );
        assert_eq!(
            registry.backup().map(|b| b.state),
            Some(initial.clone()),
            "{original:?}"
        );
        assert_eq!(
            disable(&mut registry, &mut agent, EXE),
            Ok(HotkeyStatus::Off),
            "{original:?}"
        );
        assert_eq!(registry.run_value(), initial, "{original:?}");
        assert_eq!(registry.backup(), None, "{original:?}");
    }
}

/// 리뷰 M1 회귀 (자기 백업): 켜기 직전 값이 다른 위치의 Winder 면 원래 상태를 알 수 없어 `Absent` 로 백업 →
/// 끄면 옛 Winder 값으로 되돌리지 않고 값 삭제.
#[test]
fn a_value_of_another_winder_is_backed_up_as_absent() {
    for initial in [
        sz(r#""D:\Old\winder.exe" --hotkey-agent"#),
        sz(r"D:\한글 경로\Winder.exe"),
        RunValueState::Present(RegValue::expand_sz(
            r"%LOCALAPPDATA%\Programs\Winder\winder.exe",
        )),
    ] {
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        let mut agent = MemoryAgent::new();
        assert!(points_to_winder(&initial, EXE), "{initial:?}");
        assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
        assert_eq!(
            registry.backup().map(|b| b.state),
            Some(RunValueState::Absent)
        );
        assert_eq!(registry.run_value(), ours());
        assert_eq!(
            disable(&mut registry, &mut agent, EXE),
            Ok(HotkeyStatus::Off)
        );
        assert_eq!(registry.run_value(), RunValueState::Absent);
    }
}

/// BR-F-41 (3) · 리뷰 M1: 이미 현재 exe 를 가리키면 (표기가 달라도) 쓰지도 백업하지도 않음 → 끄면 값 삭제.
#[test]
fn a_value_already_pointing_to_this_exe_is_kept_without_a_backup() {
    let initial = sz(r"c:\program files\WINDER\Winder.EXE");
    let mut registry = MemoryRegistry::with_run_value(initial.clone());
    let mut agent = MemoryAgent::new();
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    assert!(registry.changes().is_empty());
    assert_eq!(registry.run_value(), initial);
    assert_eq!(registry.backup(), None);
    assert!(agent.is_running());
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), RunValueState::Absent);
}

/// 리뷰 M1 회귀 (Run 값 롤백): 쓰기 실패 · 확인 불일치 → 오래된 백업이 아니라 호출 직전 상태로 되돌리고
/// 오래된 백업은 그대로 둔다.
#[test]
fn a_failed_write_rolls_back_to_the_state_just_before_not_to_an_old_backup() {
    let stale = HotkeyBackup {
        state: sz("오래된 원래 값"),
        saved_at_ms: 5,
    };
    for fault in [
        RegistryFault::FailWrite,
        RegistryFault::WriteOther(RegValue::sz(EVIL)),
    ] {
        let before = sz(OTHER);
        let mut registry = MemoryRegistry::with_run_value(before.clone());
        registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, stale.encode());
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, fault.clone());
        let mut agent = MemoryAgent::new();
        let error = turn_on(&mut registry, &mut agent).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Io, "{fault:?}");
        assert_eq!(registry.run_value(), before, "{fault:?}");
        assert_eq!(registry.backup(), Some(stale.clone()), "{fault:?}");
        assert!(!agent.is_running(), "{fault:?}");
    }
}

/// BR-F-41 (6): 실패하면 이번 호출이 만든 백업은 되돌린 뒤 삭제, 이번 호출이 시작한 상주 프로세스는 종료.
#[test]
fn a_failed_write_removes_what_this_call_created() {
    let mismatch = || RegistryFault::WriteOther(RegValue::sz(EVIL));
    for (initial, fault) in [
        (RunValueState::Absent, RegistryFault::FailWrite),
        (RunValueState::Absent, mismatch()),
        (sz(OTHER), RegistryFault::FailWrite),
        (sz(r#""D:\Old\winder.exe""#), mismatch()),
    ] {
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, fault.clone());
        let mut agent = MemoryAgent::new();
        assert!(turn_on(&mut registry, &mut agent).is_err(), "{fault:?}");
        assert_eq!(registry.run_value(), initial, "{fault:?}");
        assert_eq!(registry.backup(), None, "{fault:?}");
        assert!(!agent.is_running(), "{fault:?}");
        assert_eq!(agent.start_count(), 1, "{fault:?}");
    }
}

/// 구현 세부 4: 되돌린 값이 직전 상태와 같지 않으면 (되돌리기 실패 · 되돌린 값 확인 실패) 원래 상태를 담은
/// 백업을 남긴다 → 다시 켜도 그 백업을 쓰고, 끄면 원래 값으로 복원.
#[test]
fn the_backup_stays_when_the_rollback_cannot_be_confirmed() {
    let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
    registry.inject(
        RUN_SUBKEY,
        RUN_VALUE_NAME,
        RegistryFault::WriteOther(RegValue::sz(EVIL)),
    );
    registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite);
    let mut agent = MemoryAgent::new();
    let error = turn_on(&mut registry, &mut agent).unwrap_err();
    assert!(error.context.contains("되돌리기도 실패"), "{error}");
    assert_eq!(registry.run_value(), sz(EVIL));
    assert_eq!(registry.backup().map(|b| b.state), Some(sz(OTHER)));
    assert!(!agent.is_running());

    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    assert_eq!(registry.backup().map(|b| b.state), Some(sz(OTHER)));
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), sz(OTHER));

    let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
    for other in ["x", "y"] {
        registry.inject(
            RUN_SUBKEY,
            RUN_VALUE_NAME,
            RegistryFault::WriteOther(RegValue::sz(other)),
        );
    }
    let error = turn_on(&mut registry, &mut agent).unwrap_err();
    assert!(error.context.contains("되돌린 값 확인 실패"), "{error}");
    assert_eq!(registry.backup().map(|b| b.state), Some(sz(OTHER)));
}

/// BR-F-41 (2) · 구현 세부 4: 조합을 다른 프로그램이 쓰면 `Ok(HotkeyTaken)`, Run 값 · 백업은 건드리지 않음.
/// 이번에 시작한 상주 프로세스는 종료, 실행 중이던 상주 프로세스는 이전 조합 유지.
#[test]
fn a_taken_combination_writes_nothing() {
    let wanted = combo("Ctrl+Shift+F5");
    let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
    let mut agent = MemoryAgent::new();
    agent.taken.push(wanted);
    assert_eq!(
        enable(&mut registry, &mut agent, wanted, EXE, 1),
        Ok(HotkeyStatus::HotkeyTaken { combo: wanted })
    );
    assert!(registry.changes().is_empty());
    assert!(!agent.is_running());
    assert_eq!(agent.start_count(), 1);

    let mut agent = MemoryAgent::running_with(HotkeyCombo::DEFAULT);
    agent.taken.push(wanted);
    assert_eq!(
        enable(&mut registry, &mut agent, wanted, EXE, 1),
        Ok(HotkeyStatus::HotkeyTaken { combo: wanted })
    );
    assert_eq!(
        agent.state(),
        Ok(AgentState::Registered(HotkeyCombo::DEFAULT))
    );
    assert!(registry.changes().is_empty());
}

/// BR-F-47 · 구현 세부 4: 허용하지 않는 조합 = `Err(Unsupported)`, 상주 프로세스 · 레지스트리 그대로.
#[test]
fn an_invalid_combination_is_rejected_before_anything_changes() {
    let base = HotkeyCombo::DEFAULT;
    for rejected in [
        HotkeyCombo { alt: false, ..base },
        HotkeyCombo {
            ctrl: false,
            alt: false,
            ..base
        },
        HotkeyCombo { win: true, ..base },
        HotkeyCombo {
            key: HotkeyKey::Function(25),
            ..base
        },
    ] {
        let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
        let mut agent = MemoryAgent::new();
        let error = enable(&mut registry, &mut agent, rejected, EXE, 1).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Unsupported, "{rejected}");
        assert_eq!(agent.start_count(), 0, "{rejected}");
        assert!(registry.changes().is_empty(), "{rejected}");
    }
}

/// BR-F-41: 상주 프로세스 시작 실패 = 오류, 아무것도 바꾸지 않음.
#[test]
fn an_agent_start_failure_changes_nothing() {
    let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
    let mut agent = MemoryAgent::new();
    agent.fail_next_start = true;
    assert!(turn_on(&mut registry, &mut agent).is_err());
    assert!(!agent.is_running());
    assert!(registry.changes().is_empty());
}

/// BR-F-41 (4) · BR-F-48: 조합을 바꿔 여러 번 켜도 백업은 처음 것, 상주 프로세스는 1번만 시작 (다시 등록).
#[test]
fn changing_the_combination_keeps_the_first_backup_and_one_agent() {
    let mut registry = MemoryRegistry::with_run_value(sz(OTHER));
    let mut agent = MemoryAgent::new();
    for (i, text) in ["Ctrl+Alt+E", "Ctrl+Shift+1", "Alt+Shift+F24", "Ctrl+Alt+E"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            enable(&mut registry, &mut agent, combo(text), EXE, i as u64),
            Ok(HotkeyStatus::Ok)
        );
        assert_eq!(
            registry.backup(),
            Some(HotkeyBackup {
                state: sz(OTHER),
                saved_at_ms: 0,
            })
        );
        assert_eq!(agent.state(), Ok(AgentState::Registered(combo(text))));
    }
    assert_eq!(agent.start_count(), 1);
}

/// BR-F-41 (4): 켜진 동안 다른 프로그램이 값을 바꾼 뒤 다시 켜도 백업은 최초 원래 상태.
#[test]
fn the_first_backup_survives_a_change_by_another_program() {
    let mut registry = MemoryRegistry::new();
    let mut agent = MemoryAgent::new();
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    registry.set(RUN_SUBKEY, RUN_VALUE_NAME, RegValue::sz(OTHER));
    assert!(matches!(
        status(&registry, &agent, EXE),
        Ok(HotkeyStatus::ChangedByOther { .. })
    ));
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    assert_eq!(
        registry.backup().map(|b| b.state),
        Some(RunValueState::Absent)
    );
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), RunValueState::Absent);
}

/// BR-F-42 · 구현 세부 5: Run 값이 Winder 를 가리키지 않으면 값은 그대로 두고 백업만 삭제. 다른 프로그램
/// 값이면 `ChangedByOther` (안내), 값이 없으면 `Off`.
#[test]
fn disable_leaves_another_programs_value_and_drops_the_backup() {
    let mut registry = MemoryRegistry::new();
    let mut agent = MemoryAgent::new();
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    registry.set(RUN_SUBKEY, RUN_VALUE_NAME, RegValue::sz(OTHER));
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::ChangedByOther {
            value: OTHER.to_owned()
        })
    );
    assert_eq!(registry.run_value(), sz(OTHER));
    assert_eq!(registry.backup(), None);
    assert!(!agent.is_running());

    let mut registry = MemoryRegistry::new();
    registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, backup_of(sz(OTHER)));
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), RunValueState::Absent);
    assert_eq!(registry.backup(), None);
}

/// BR-F-42 · 구현 세부 2: Winder 값이면 백업 상태로 복원 (`Absent` = 삭제), 백업 없음 · 손상 = 값 삭제.
/// 다른 위치의 Winder 값도 Winder 로 본다.
#[test]
fn disable_restores_the_backup_or_deletes_the_value() {
    let x = sz(OTHER);
    for (run, backup, expected) in [
        (ours(), Some(backup_of(x.clone())), x.clone()),
        (
            ours(),
            Some(backup_of(RunValueState::Absent)),
            RunValueState::Absent,
        ),
        (ours(), None, RunValueState::Absent),
        (
            ours(),
            Some(RegValue::binary(b"WHB9".to_vec())),
            RunValueState::Absent,
        ),
        (ours(), Some(RegValue::sz("WHB1")), RunValueState::Absent),
        (
            sz(r"D:\Old\winder.exe"),
            Some(backup_of(x.clone())),
            x.clone(),
        ),
    ] {
        let mut registry = MemoryRegistry::with_run_value(run.clone());
        if let Some(value) = &backup {
            registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, value.clone());
        }
        let mut agent = MemoryAgent::running_with(HotkeyCombo::DEFAULT);
        assert_eq!(
            disable(&mut registry, &mut agent, EXE),
            Ok(HotkeyStatus::Off),
            "{run:?} {backup:?}"
        );
        assert_eq!(registry.run_value(), expected, "{run:?} {backup:?}");
        assert_eq!(registry.get(APP_SUBKEY, BACKUP_VALUE_NAME), None);
        assert!(!agent.is_running());
    }
}

/// BR-F-42: 복원 쓰기 실패 · 복원 확인 불일치 → 오류, 백업을 남겨 다시 끄기로 재시도.
#[test]
fn a_failed_restore_keeps_the_backup_for_another_try() {
    let mut registry = MemoryRegistry::with_run_value(ours());
    registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, backup_of(sz(OTHER)));
    registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite);
    let mut agent = MemoryAgent::new();
    assert!(disable(&mut registry, &mut agent, EXE).is_err());
    assert_eq!(registry.run_value(), ours());
    assert!(registry.backup().is_some());
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), sz(OTHER));
    assert_eq!(registry.backup(), None);

    let mut registry = MemoryRegistry::with_run_value(ours());
    registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, backup_of(sz(OTHER)));
    registry.inject(
        RUN_SUBKEY,
        RUN_VALUE_NAME,
        RegistryFault::WriteOther(RegValue::sz(EVIL)),
    );
    let error = disable(&mut registry, &mut agent, EXE).unwrap_err();
    assert!(error.context.contains("복원 확인 실패"), "{error}");
    assert_eq!(registry.backup().map(|b| b.state), Some(sz(OTHER)));
}

/// 구현 세부 5: 상주 프로세스 종료에 실패해도 Run 값은 처리하고, 그 뒤 종료 오류를 돌려준다.
#[test]
fn disable_continues_with_the_run_value_when_stopping_the_agent_fails() {
    let mut registry = MemoryRegistry::new();
    let mut agent = MemoryAgent::new();
    assert_eq!(turn_on(&mut registry, &mut agent), Ok(HotkeyStatus::Ok));
    agent.fail_next_stop = true;
    let error = disable(&mut registry, &mut agent, EXE).unwrap_err();
    assert_eq!(error.context, "주입한 상주 프로세스 종료 실패");
    assert_eq!(registry.run_value(), RunValueState::Absent);
    assert_eq!(registry.backup(), None);
    assert!(agent.is_running());
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert!(!agent.is_running());
}

/// BR-F-46: `--hotkey-off` = 창 없이 끄기만 (상주 프로세스가 없어도, exe 를 옮기기 전 복구용).
#[test]
fn hotkey_off_disables_without_a_running_agent() {
    assert_eq!(parse_launch_args(["--hotkey-off"]), LaunchMode::HotkeyOff);
    let mut registry = MemoryRegistry::with_run_value(ours());
    registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, backup_of(sz(OTHER)));
    let mut agent = MemoryAgent::new();
    assert_eq!(
        disable(&mut registry, &mut agent, EXE),
        Ok(HotkeyStatus::Off)
    );
    assert_eq!(registry.run_value(), sz(OTHER));
    assert_eq!(registry.backup(), None);
}

/// BR-F-43 · AC-20-4: 상태 6가지 (Off · Ok · AgentNotRunning · HotkeyTaken · PathMismatch · ChangedByOther).
#[test]
fn status_has_the_six_states_of_br_f_43() {
    let registered = AgentState::Registered(HotkeyCombo::DEFAULT);
    let cases = [
        (RunValueState::Absent, registered, HotkeyStatus::Off),
        (ours(), registered, HotkeyStatus::Ok),
        (
            ours(),
            AgentState::NotRunning,
            HotkeyStatus::AgentNotRunning,
        ),
        (
            ours(),
            AgentState::Taken(HotkeyCombo::DEFAULT),
            HotkeyStatus::HotkeyTaken {
                combo: HotkeyCombo::DEFAULT,
            },
        ),
        (
            sz(r#""D:\Old\Winder.exe" --hotkey-agent"#),
            registered,
            HotkeyStatus::PathMismatch {
                registered: r"D:\Old\Winder.exe".to_owned(),
                current: EXE.to_owned(),
            },
        ),
        (
            sz(OTHER),
            registered,
            HotkeyStatus::ChangedByOther {
                value: OTHER.to_owned(),
            },
        ),
    ];
    for (run, agent, expected) in cases {
        assert_eq!(
            status_from(&run, &agent, EXE),
            expected,
            "{run:?} {agent:?}"
        );
    }
    let mut registry = MemoryRegistry::with_run_value(ours());
    registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailRead);
    assert!(status(&registry, &MemoryAgent::new(), EXE).is_err());
}

/// BR-F-43 · 45: exe 경로는 따옴표 처리 후 추출해 정규화 후 대소문자 무시로 비교 (따옴표 · 인수 · 접두어 ·
/// 구분자 · `.` · `..` · 대소문자 · 앞 공백 · 닫지 않은 따옴표 · REG_EXPAND_SZ).
#[test]
fn the_current_exe_is_recognised_in_any_spelling() {
    let spellings = [
        r#""C:\Program Files\Winder\winder.exe" --hotkey-agent"#,
        r"C:\Program Files\Winder\winder.exe",
        r"c:\program files\winder\WINDER.EXE --hotkey-agent",
        r#""\\?\C:\Program Files\Winder\winder.exe""#,
        r"C:/Program Files/Winder/winder.exe --hotkey-agent",
        r"C:\Program Files\Tools\..\Winder\.\winder.exe",
        r#"   "C:\Program Files\Winder\winder.exe"#,
    ];
    for text in spellings {
        assert_eq!(
            classify_run_value(&sz(text), EXE),
            RunTarget::CurrentExe,
            "{text}"
        );
    }
    let expand = RunValueState::Present(RegValue::expand_sz(spellings[0]));
    assert_eq!(classify_run_value(&expand, EXE), RunTarget::CurrentExe);
}

/// BR-F-43 · 구현 세부 3: 다른 위치의 winder.exe = `PathMismatch` (등록 경로 = 값의 원문). 환경 변수는
/// 확장하지 않는다.
#[test]
fn another_winder_location_is_a_path_mismatch() {
    let registered = AgentState::Registered(HotkeyCombo::DEFAULT);
    for (text, path) in [
        (
            r#""D:\Old\winder.exe" --hotkey-agent"#,
            r"D:\Old\winder.exe",
        ),
        (
            r"%LOCALAPPDATA%\Programs\Winder\winder.exe",
            r"%LOCALAPPDATA%\Programs\Winder\winder.exe",
        ),
        ("winder.exe", "winder.exe"),
        (r"\\nas\apps\WINDER.EXE --x", r"\\nas\apps\WINDER.EXE"),
        (
            r"C:\Program Files\Winder\x\..\..\Old\winder.exe",
            r"C:\Program Files\Winder\x\..\..\Old\winder.exe",
        ),
    ] {
        assert_eq!(
            status_from(&sz(text), &registered, EXE),
            HotkeyStatus::PathMismatch {
                registered: path.to_owned(),
                current: EXE.to_owned(),
            },
            "{text}"
        );
    }
}

/// BR-F-43: Winder 를 가리키지 않는 값 = `ChangedByOther` (비슷한 이름 · 빈 값 · 문자열이 아닌 형식 포함).
#[test]
fn other_values_are_changed_by_another_program() {
    for (value, shown) in [
        (
            RegValue::sz(r#""C:\Tools\winder-helper.exe""#),
            r#""C:\Tools\winder-helper.exe""#.to_owned(),
        ),
        (
            RegValue::sz(r"C:\x\winder.exe.bak"),
            r"C:\x\winder.exe.bak".to_owned(),
        ),
        (RegValue::sz(""), String::new()),
        (RegValue::dword(7), "[REG_DWORD] 4바이트".to_owned()),
        (
            RegValue::multi_sz(&[EXE]),
            format!(
                "[REG_MULTI_SZ] {}바이트",
                RegValue::multi_sz(&[EXE]).data.len()
            ),
        ),
        (
            RegValue {
                value_type: RegType(0x1234),
                data: vec![1, 2],
            },
            "[REG_TYPE_4660] 2바이트".to_owned(),
        ),
    ] {
        let state = RunValueState::Present(value.clone());
        assert!(!points_to_winder(&state, EXE), "{value:?}");
        assert_eq!(
            status_from(&state, &AgentState::NotRunning, EXE),
            HotkeyStatus::ChangedByOther { value: shown },
            "{value:?}"
        );
    }
}

/// BR-F-43 경로 추출: 따옴표가 있으면 따옴표 안 (닫는 따옴표가 없으면 끝까지), 없으면 경로 구분자 없는 첫
/// 낱말은 명령 이름 그대로, 경로는 바로 뒤에 공백 · 끝이 오는 가장 앞의 실행 파일 확장자 (`.exe` · `.com` ·
/// `.bat` · `.cmd`) 까지 (중간 `.exe` 에서 자르지 않음), 확장자가 없으면 첫 공백 앞까지.
#[test]
fn the_exe_path_is_taken_from_the_front_of_the_command() {
    for (command, path) in [
        (
            r#""C:\a b\winder.exe" --hotkey-agent"#,
            r"C:\a b\winder.exe",
        ),
        (r#""C:\a b\winder.exe"--x"#, r"C:\a b\winder.exe"),
        (r#"  "C:\a b\winder.exe"#, r"C:\a b\winder.exe"),
        (
            r"C:\Program Files\Winder\winder.exe --x",
            r"C:\Program Files\Winder\winder.exe",
        ),
        (
            r"C:\Program Files\x.exe.d\winder.exe --x",
            r"C:\Program Files\x.exe.d\winder.exe",
        ),
        (
            r"C:\Tools\tool.exe D:\Apps\winder.exe",
            r"C:\Tools\tool.exe",
        ),
        ("C:\\Tools\\WINDER.EXE\t--x", r"C:\Tools\WINDER.EXE"),
        (r"C:\x\run.bat arg", r"C:\x\run.bat"),
        (
            r"C:\Tools\launch.cmd D:\Apps\winder.exe",
            r"C:\Tools\launch.cmd",
        ),
        (r"cmd /c C:\Program Files\Winder\winder.exe", "cmd"),
        ("rundll32 shell32.dll,Control_RunDLL", "rundll32"),
        ("", ""),
        ("   ", ""),
    ] {
        assert_eq!(command_exe_path(command), path, "{command}");
    }
}

/// BR-F-42 · 43: 따옴표 없는 .exe 가 아닌 프로그램 (`.cmd` · 경로 없는 명령 이름) 뒤의 인수가 winder.exe
/// 경로로 끝나도 "값 데이터 앞의 실행 프로그램" 은 앞 프로그램이므로 다른 프로그램 값 (끄기에서 지우지
/// 않음). M7 미결 사항을 앞 프로그램 기준 추출로 해소.
#[test]
fn a_launcher_with_a_winder_argument_is_another_program() {
    for text in [
        r"C:\Tools\launch.cmd D:\Apps\winder.exe",
        r"cmd /c C:\Program Files\Winder\winder.exe",
    ] {
        let state = sz(text);
        assert!(!points_to_winder(&state, EXE), "{text}");
        assert!(
            matches!(
                status_from(&state, &AgentState::NotRunning, EXE),
                HotkeyStatus::ChangedByOther { .. }
            ),
            "{text}"
        );
    }
}

/// AC-20-4: 상태 표시 문구.
#[test]
fn status_labels() {
    for (status, label) in [
        (HotkeyStatus::Off, text(StrKey::HotkeyStatusOff).to_owned()),
        (HotkeyStatus::Ok, text(StrKey::HotkeyStatusOk).to_owned()),
        (
            HotkeyStatus::PathMismatch {
                registered: r"D:\Old\winder.exe".to_owned(),
                current: EXE.to_owned(),
            },
            text_with(StrKey::HotkeyStatusPathMismatch, &[r"D:\Old\winder.exe"]),
        ),
        (
            HotkeyStatus::ChangedByOther {
                value: OTHER.to_owned(),
            },
            text_with(StrKey::HotkeyStatusChangedByOther, &[OTHER]),
        ),
        (
            HotkeyStatus::HotkeyTaken {
                combo: HotkeyCombo::DEFAULT,
            },
            text_with(StrKey::HotkeyStatusTaken, &["Ctrl+Alt+E"]),
        ),
        (
            HotkeyStatus::AgentNotRunning,
            text(StrKey::HotkeyStatusAgentNotRunning).to_owned(),
        ),
    ] {
        assert_eq!(status.label(), label);
    }
}

/// BR-F-44: 경로 불일치면 시작 시 안내 (자동 수정 안 함), 닫은 `(등록 경로, 현재 경로)` 쌍은 다시 안내하지
/// 않음 (정규화 후 대소문자 무시 비교). 다른 상태는 안내 없음.
#[test]
fn the_path_mismatch_notice_is_shown_until_dismissed() {
    let mismatch = HotkeyStatus::PathMismatch {
        registered: r"D:\Old\winder.exe".to_owned(),
        current: EXE.to_owned(),
    };
    assert_eq!(
        startup_notice(&mismatch, &[]),
        Some(NoticeKind::HotkeyPathMismatch {
            registered: r"D:\Old\winder.exe".to_owned(),
            current: EXE.to_owned(),
        })
    );
    assert_eq!(
        path_mismatch_message(r"D:\Old\winder.exe"),
        text_with(StrKey::HotkeyPathMismatch, &[r"D:\Old\winder.exe"])
    );
    let dismissed = NoticeDismissal {
        registered: r"d:/old/WINDER.EXE".to_owned(),
        current: r"c:\program files\winder\winder.exe\".to_owned(),
    };
    assert_eq!(
        startup_notice(&mismatch, std::slice::from_ref(&dismissed)),
        None
    );
    let another_pair = NoticeDismissal {
        registered: r"E:\Old\winder.exe".to_owned(),
        current: EXE.to_owned(),
    };
    assert!(startup_notice(&mismatch, &[another_pair]).is_some());
    for status in [
        HotkeyStatus::Off,
        HotkeyStatus::Ok,
        HotkeyStatus::AgentNotRunning,
        HotkeyStatus::ChangedByOther {
            value: OTHER.to_owned(),
        },
    ] {
        assert_eq!(startup_notice(&status, &[]), None, "{status:?}");
    }
}

/// 구현 세부 2: 닫은 안내 = `Software\Winder` 의 REG_MULTI_SZ `HotkeyNoticeDismissed` (등록 경로, 현재
/// 경로, ...), 같은 쌍은 1번만, 최근 8쌍. 형식이 다른 값은 빈 목록.
#[test]
fn dismissed_pairs_are_kept_as_a_multi_string_of_at_most_eight_pairs() {
    assert_eq!(DISMISSED_VALUE_NAME, "HotkeyNoticeDismissed");
    assert_eq!(MAX_DISMISSALS, 8);
    let mut registry = MemoryRegistry::new();
    assert_eq!(load_dismissals(&registry), Ok(Vec::new()));
    for i in 0..10 {
        let dismissal = NoticeDismissal {
            registered: format!(r"D:\Old{i}\winder.exe"),
            current: EXE.to_owned(),
        };
        assert_eq!(save_dismissal(&mut registry, &dismissal), Ok(()));
    }
    let again = NoticeDismissal {
        registered: r"d:\old5\WINDER.EXE".to_owned(),
        current: EXE.to_owned(),
    };
    assert_eq!(save_dismissal(&mut registry, &again), Ok(()));
    let list = load_dismissals(&registry).unwrap();
    let registered: Vec<&str> = list.iter().map(|d| d.registered.as_str()).collect();
    assert_eq!(
        registered,
        [
            r"D:\Old2\winder.exe",
            r"D:\Old3\winder.exe",
            r"D:\Old4\winder.exe",
            r"D:\Old6\winder.exe",
            r"D:\Old7\winder.exe",
            r"D:\Old8\winder.exe",
            r"D:\Old9\winder.exe",
            r"d:\old5\WINDER.EXE",
        ]
    );
    let stored = registry.get(APP_SUBKEY, DISMISSED_VALUE_NAME).unwrap();
    assert_eq!(stored.value_type, RegType::MULTI_SZ);
    assert_eq!(stored.strings().map(|s| s.len()), Some(16));

    registry.set(APP_SUBKEY, DISMISSED_VALUE_NAME, RegValue::dword(1));
    assert_eq!(load_dismissals(&registry), Ok(Vec::new()));
}

/// 구현 세부 2: 백업 = `HKCU\Software\Winder` 의 REG_BINARY `HotkeyBackup` (`WHB1` + 있음 + 시각 [+ 형식 + 길이
/// + 바이트]), 손상 (머리말 · 형식 · 길이 · 남는 바이트) = 백업 없음.
#[test]
fn the_backup_is_a_binary_value_and_corruption_means_no_backup() {
    assert_eq!(BACKUP_VALUE_NAME, "HotkeyBackup");
    let absent = HotkeyBackup {
        state: RunValueState::Absent,
        saved_at_ms: 0x0102,
    }
    .encode();
    assert_eq!(absent.value_type, RegType::BINARY);
    assert_eq!(
        absent.data,
        b"WHB1\x00\x02\x01\x00\x00\x00\x00\x00\x00".to_vec()
    );
    let present = HotkeyBackup {
        state: RunValueState::Present(RegValue::dword(7)),
        saved_at_ms: 0,
    }
    .encode();
    assert_eq!(
        present.data,
        b"WHB1\x01\x00\x00\x00\x00\x00\x00\x00\x00\x04\x00\x00\x00\x04\x00\x00\x00\x07\x00\x00\x00"
            .to_vec()
    );
    let mut longer = absent.data.clone();
    longer.push(0);
    let mut wrong_length = present.data.clone();
    wrong_length.pop();
    for corrupt in [
        RegValue::binary(b"WHB2\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec()),
        RegValue::binary(longer),
        RegValue::binary(wrong_length),
        RegValue::binary(b"WHB1\x02\x00\x00\x00\x00\x00\x00\x00\x00".to_vec()),
        RegValue {
            value_type: RegType::SZ,
            data: absent.data.clone(),
        },
    ] {
        assert_eq!(HotkeyBackup::decode(&corrupt), None, "{corrupt:?}");
        let mut registry = MemoryRegistry::new();
        registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, corrupt);
        assert_eq!(load_backup(&registry), Ok(None));
    }
}
