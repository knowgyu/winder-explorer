//! 실행 단축키 속성 기반 테스트 (M8, business-logic-model 7절, PBT-02 · 03 · 07 · 08).
//!
//! 레지스트리 · 상주 프로세스 = 메모리 구현 (`MemoryRegistry` · `MemoryAgent`). 정답은 생성기가 정한
//! Run 값 분류 ([`RunKind`]) 와 BR 에서 얻고, 구현의 판정 함수 (`points_to_winder` 등) 로 계산하지 않는다.

mod common;

use common::{
    RunCase, RunKind, any_combo, any_reg_value, any_run_state, exe_path, other_program_value,
    run_case, valid_combo,
};
use proptest::prelude::*;
use proptest::sample::{Index, select};
use winder_core::hotkey::{
    APP_SUBKEY, AgentPort, AgentState, BACKUP_VALUE_NAME, DISMISSED_VALUE_NAME, HotkeyBackup,
    HotkeyCombo, HotkeyKey, HotkeyStatus, MemoryAgent, MemoryRegistry, NoticeDismissal, RUN_SUBKEY,
    RUN_VALUE_NAME, RegType, RegValue, RegistryChange, RegistryFault, RunTarget, RunValueState,
    classify_run_value, command_exe_path, disable, enable, load_dismissals, run_value_for,
    save_dismissal, status, status_from,
};
use winder_core::startup::{LaunchMode, parse_launch_args};

/// 켜기가 쓰는 Run 값 (구현 세부 1: REG_SZ `"<exe>" --hotkey-agent`, 조합 없음).
fn written_value(exe: &str) -> RunValueState {
    RunValueState::Present(RegValue::sz(&format!("\"{exe}\" --hotkey-agent")))
}

/// 끄기 뒤 기대 상태 = 처음 값이 Winder 를 가리켰으면 `Absent`, 아니면 처음 값 (NFR-14, BR-F-41 (4)).
fn original(case: &RunCase) -> RunValueState {
    if case.kind.points_to_winder() {
        RunValueState::Absent
    } else {
        case.state.clone()
    }
}

/// AC-20-3 · BR-F-40: 바꾼 값 = HKCU 의 Run\Winder 값과 `Software\Winder` 아래뿐.
fn is_allowed_change(change: &RegistryChange) -> bool {
    let subkey = change.subkey.to_ascii_lowercase();
    (subkey == r"software\microsoft\windows\currentversion\run"
        && change.name.eq_ignore_ascii_case("Winder"))
        || subkey == r"software\winder"
        || subkey.starts_with(r"software\winder\")
}

/// 켜기 실패 주입 (BR-F-41 의 실패 지점).
#[derive(Debug, Clone)]
enum Fault {
    /// Run 값 쓰기 실패.
    RunWrite,
    /// Run 값 쓰기는 성공했다고 하지만 다른 값이 남음 (다시 읽어 확인 불일치).
    RunMismatch(RegValue),
    /// Run 값 첫 읽기 (`before`) 실패.
    RunRead,
    /// 백업 쓰기 실패.
    BackupWrite,
    /// 백업 읽기 실패.
    BackupRead,
    /// 조합을 다른 프로그램이 사용 중 (`HotkeyTaken`).
    Taken,
    /// 상주 프로세스 시작 실패.
    AgentStart,
}

fn fault() -> BoxedStrategy<Fault> {
    prop_oneof![
        Just(Fault::RunWrite),
        // 남는 값 = 다른 프로그램 값 (켜기가 쓰려는 값과 다름)
        exe_path()
            .prop_flat_map(other_program_value)
            .prop_map(Fault::RunMismatch),
        Just(Fault::RunRead),
        Just(Fault::BackupWrite),
        Just(Fault::BackupRead),
        Just(Fault::Taken),
        Just(Fault::AgentStart),
    ]
    .boxed()
}

/// 켜기 전 백업: 없음 / 이전에 남은 백업 / 손상된 값 (구현 세부 2: 손상 = 백업 없음).
fn initial_backup() -> BoxedStrategy<Option<RegValue>> {
    prop_oneof![
        2 => Just(None),
        1 => (any_run_state(), any::<u64>()).prop_map(|(state, saved_at_ms)| {
            Some(HotkeyBackup { state, saved_at_ms }.encode())
        }),
        1 => any_reg_value().prop_map(Some),
    ]
    .boxed()
}

/// 조합 표기 변형: 순서 · 대소문자 · 공백 · 다른 이름 (control).
fn combo_spelling(combo: HotkeyCombo) -> BoxedStrategy<String> {
    let ctrl = select(vec!["Ctrl", "ctrl", "CTRL", "Control", "control"]);
    let alt = select(vec!["Alt", "alt", "ALT"]);
    let shift = select(vec!["Shift", "shift", "SHIFT"]);
    let key_text = combo.key.to_string();
    let key = select(vec![key_text.clone(), key_text.to_ascii_lowercase()]);
    (ctrl, alt, shift, key, any::<u64>())
        .prop_flat_map(move |(c, a, s, k, spaces)| {
            let mut tokens: Vec<String> = Vec::new();
            for (on, name) in [(combo.ctrl, c), (combo.alt, a), (combo.shift, s)] {
                if on {
                    tokens.push(name.to_owned());
                }
            }
            tokens.push(k);
            Just(tokens).prop_shuffle().prop_map(move |tokens| {
                tokens
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let pad = if (spaces >> i) & 1 == 1 { " " } else { "" };
                        format!("{pad}{t}{pad}")
                    })
                    .collect::<Vec<_>>()
                    .join("+")
            })
        })
        .boxed()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/hotkey_prop.txt"))]

    /// PBT-02 왕복 (NFR-14, AC-20-2, BR-F-41 · 42): 임의 초기 Run 값 · 유효 조합에서 enable 후 disable →
    /// Run 값 == (Winder 를 가리켰으면 Absent, 아니면 초기 상태 그대로: 형식 · 바이트), 백업 없음,
    /// 상주 프로세스 없음. 바꾼 레지스트리 값은 허용 대상뿐 (AC-20-3).
    #[test]
    fn enable_then_disable_restores_the_run_value(case in run_case(), combo in valid_combo()) {
        let mut registry = MemoryRegistry::with_run_value(case.state.clone());
        let mut agent = MemoryAgent::new();

        prop_assert_eq!(enable(&mut registry, &mut agent, combo, &case.exe, 7), Ok(HotkeyStatus::Ok));
        // 이미 현재 exe 를 가리키면 쓰지 않고 백업도 만들지 않음 (BR-F-41 (3))
        let after_enable = if case.kind == RunKind::CurrentExe {
            case.state.clone()
        } else {
            written_value(&case.exe)
        };
        prop_assert_eq!(registry.run_value(), after_enable);
        let backup = (case.kind != RunKind::CurrentExe).then(|| original(&case));
        prop_assert_eq!(registry.backup().map(|b| b.state), backup);
        prop_assert_eq!(agent.state(), Ok(AgentState::Registered(combo)));
        prop_assert_eq!(status(&registry, &agent, &case.exe), Ok(HotkeyStatus::Ok));

        prop_assert_eq!(disable(&mut registry, &mut agent, &case.exe), Ok(HotkeyStatus::Off));
        prop_assert_eq!(registry.run_value(), original(&case));
        prop_assert_eq!(registry.backup(), None);
        prop_assert!(!agent.is_running());
        for change in registry.changes() {
            prop_assert!(is_allowed_change(change), "{:?}", change);
        }
    }

    /// PBT-03 (BR-F-41 (2) · (6), 구현 세부 4): 켜기 실패 (쓰기 실패 · 확인 불일치 · 읽기 실패 · 백업 실패 ·
    /// 조합 사용 중 · 상주 프로세스 시작 실패) 를 주입하면 Run 값 == 호출 직전 상태, 이번 호출이 만든
    /// 백업 없음, 이번 호출이 시작한 상주 프로세스 없음 (실행 중이던 상주 프로세스는 계속, `HotkeyTaken`
    /// 이면 이전 조합 유지). 실패가 실제로 일어나는 경우에는 성공을 돌려주지 않는다.
    #[test]
    fn a_failed_enable_leaves_the_state_as_it_was(
        case in run_case(),
        combo in valid_combo(),
        fault in fault(),
        running in proptest::option::of(valid_combo()),
        backup in initial_backup(),
    ) {
        let mut registry = MemoryRegistry::with_run_value(case.state.clone());
        if let Some(value) = &backup {
            registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, value.clone());
        }
        let mut agent = running.map_or_else(MemoryAgent::new, MemoryAgent::running_with);
        match &fault {
            Fault::RunWrite => registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite),
            Fault::RunMismatch(value) => registry.inject(
                RUN_SUBKEY,
                RUN_VALUE_NAME,
                RegistryFault::WriteOther(value.clone()),
            ),
            Fault::RunRead => registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailRead),
            Fault::BackupWrite => {
                registry.inject(APP_SUBKEY, BACKUP_VALUE_NAME, RegistryFault::FailWrite);
            }
            Fault::BackupRead => {
                registry.inject(APP_SUBKEY, BACKUP_VALUE_NAME, RegistryFault::FailRead);
            }
            Fault::Taken => agent.taken.push(combo),
            Fault::AgentStart => agent.fail_next_start = true,
        }
        let backup_before = registry.backup();
        let agent_before = agent.state();

        let result = enable(&mut registry, &mut agent, combo, &case.exe, 9);

        // 실패가 일어나는 조건 (일어나지 않는 주입은 그대로 성공해야 함)
        let writes = case.kind != RunKind::CurrentExe;
        let must_fail = match fault {
            Fault::Taken => running != Some(combo),
            Fault::AgentStart | Fault::RunRead => true,
            Fault::RunWrite | Fault::RunMismatch(_) | Fault::BackupRead => writes,
            Fault::BackupWrite => writes && backup_before.is_none(),
        };
        let failed = result != Ok(HotkeyStatus::Ok);
        prop_assert_eq!(failed, must_fail, "{:?}", result);
        if failed {
            prop_assert_eq!(registry.run_value(), case.state.clone());
            prop_assert_eq!(registry.backup(), backup_before);
            prop_assert_eq!(agent.is_running(), running.is_some());
            if let Ok(HotkeyStatus::HotkeyTaken { combo: taken }) = result {
                prop_assert_eq!(taken, combo);
                prop_assert_eq!(agent.state(), agent_before);
            }
        } else {
            let expected = if writes { written_value(&case.exe) } else { case.state.clone() };
            prop_assert_eq!(registry.run_value(), expected);
            prop_assert_eq!(agent.state(), Ok(AgentState::Registered(combo)));
        }
    }

    /// PBT-03 (BR-F-41 (4), BR-F-48): enable 을 (다른 조합으로, 일부는 다른 프로그램이 쓰는 조합) 여러 번
    /// 해도 백업 == 최초로 성공한 enable 직전 상태, 실행 중인 상주 프로세스는 다시 시작하지 않음 (세션당 1개,
    /// 조합만 다시 등록), 등록된 조합 = 마지막으로 성공한 조합. 마지막에 끄면 왕복이 성립한다.
    #[test]
    fn repeated_enable_keeps_the_first_backup_and_one_agent(
        case in run_case(),
        steps in prop::collection::vec((valid_combo(), any::<bool>()), 1..8),
    ) {
        let taken: Vec<HotkeyCombo> = steps.iter().filter(|(_, t)| *t).map(|(c, _)| *c).collect();
        let mut registry = MemoryRegistry::with_run_value(case.state.clone());
        let mut agent = MemoryAgent::new();
        agent.taken = taken.clone();
        let mut last_ok: Option<HotkeyCombo> = None;
        for (i, (combo, _)) in steps.iter().enumerate() {
            let was_running = agent.is_running();
            let starts = agent.start_count();
            let result = enable(&mut registry, &mut agent, *combo, &case.exe, i as u64);
            if taken.contains(combo) {
                prop_assert_eq!(result, Ok(HotkeyStatus::HotkeyTaken { combo: *combo }));
            } else {
                prop_assert_eq!(result, Ok(HotkeyStatus::Ok));
                last_ok = Some(*combo);
            }
            if was_running {
                prop_assert_eq!(agent.start_count(), starts);
            }
            match last_ok {
                Some(registered) => {
                    prop_assert_eq!(agent.state(), Ok(AgentState::Registered(registered)));
                }
                None => prop_assert!(!agent.is_running()),
            }
            let backup = (last_ok.is_some() && case.kind != RunKind::CurrentExe)
                .then(|| original(&case));
            prop_assert_eq!(registry.backup().map(|b| b.state), backup);
        }
        let disabled = disable(&mut registry, &mut agent, &case.exe);
        if last_ok.is_none() && case.kind == RunKind::OtherProgram {
            // 한 번도 쓰지 않았으면 다른 프로그램 값은 그대로 두고 알림 (구현 세부 5)
            prop_assert!(
                matches!(disabled, Ok(HotkeyStatus::ChangedByOther { .. })),
                "{:?}",
                disabled
            );
        } else {
            prop_assert_eq!(disabled, Ok(HotkeyStatus::Off));
        }
        prop_assert_eq!(registry.run_value(), original(&case));
        prop_assert_eq!(registry.backup(), None);
        prop_assert!(!agent.is_running());
    }

    /// BR-F-43 판정 (오라클 = 생성 분류): 값 없음 → Off, 다른 프로그램 → ChangedByOther, 다른 위치 Winder →
    /// PathMismatch (현재 경로 = exe), 현재 exe → 상주 프로세스 상태에 따라 Ok · HotkeyTaken · AgentNotRunning.
    #[test]
    fn status_follows_the_kind_of_run_value(
        case in run_case(),
        agent in prop_oneof![
            Just(AgentState::NotRunning),
            valid_combo().prop_map(AgentState::Registered),
            valid_combo().prop_map(AgentState::Taken),
        ],
    ) {
        let status = status_from(&case.state, &agent, &case.exe);
        match case.kind {
            RunKind::Absent => prop_assert_eq!(status, HotkeyStatus::Off),
            RunKind::OtherProgram => {
                prop_assert!(matches!(status, HotkeyStatus::ChangedByOther { .. }), "{:?}", status);
            }
            RunKind::OtherWinder => {
                let current = match &status {
                    HotkeyStatus::PathMismatch { current, .. } => Some(current.clone()),
                    _ => None,
                };
                prop_assert_eq!(current, Some(case.exe.clone()), "{:?}", status);
            }
            RunKind::CurrentExe => {
                let expected = match agent {
                    AgentState::NotRunning => HotkeyStatus::AgentNotRunning,
                    AgentState::Taken(combo) => HotkeyStatus::HotkeyTaken { combo },
                    AgentState::Registered(_) => HotkeyStatus::Ok,
                };
                prop_assert_eq!(status, expected);
            }
        }
    }

    /// PBT-02 (구현 세부 1, BR-F-43): 켜기가 쓰는 Run 값에서 exe 경로를 다시 뽑으면 현재 exe 그대로이고,
    /// 그 값은 현재 exe 를 가리키는 것으로 판정된다 (공백 · 한글 · 점 있는 경로 포함).
    #[test]
    fn the_written_run_value_points_back_to_the_exe(exe in exe_path(), combo in valid_combo()) {
        let value = run_value_for(&exe);
        prop_assert_eq!(&value, &RegValue::sz(&format!("\"{exe}\" --hotkey-agent")));
        prop_assert_eq!(command_exe_path(&value.text().unwrap_or_default()), exe.clone());
        let state = RunValueState::Present(value);
        prop_assert_eq!(classify_run_value(&state, &exe), RunTarget::CurrentExe);
        prop_assert_eq!(
            status_from(&state, &AgentState::Registered(combo), &exe),
            HotkeyStatus::Ok
        );
    }

    /// PBT-02 (BR-F-47, 구현 세부 1): 조합 표기 ↔ 해석 왕복. 표기 순서 · 대소문자 · 공백 · 다른 이름이
    /// 달라도 같은 조합으로 읽고, 상주 실행 인수 `--hotkey-agent <조합>` 으로도 왕복한다. Win 을 더하면 거부.
    #[test]
    fn combo_text_round_trip(
        (combo, spelling) in valid_combo().prop_flat_map(|c| (Just(c), combo_spelling(c))),
        win_name in select(vec!["Win", "win", "Windows"]),
    ) {
        prop_assert_eq!(combo.to_string().parse::<HotkeyCombo>(), Ok(combo));
        prop_assert_eq!(spelling.parse::<HotkeyCombo>(), Ok(combo), "{}", spelling);
        prop_assert_eq!(
            parse_launch_args(["--hotkey-agent", combo.to_string().as_str()]),
            LaunchMode::HotkeyAgent { combo: Some(combo) }
        );
        let with_win = format!("{win_name}+{spelling}");
        prop_assert!(with_win.parse::<HotkeyCombo>().is_err(), "{}", with_win);
    }

    /// BR-F-47 (범위 밖 키를 포함한 입력 공간 전체): 허용 = (Ctrl · Alt · Shift 중 2개 이상 + A ~ Z · 0 ~ 9 ·
    /// F1 ~ F24) 또는 (Alt + A ~ Z · 0 ~ 9), Win 없음. 허용 조합만 표기 → 해석 왕복.
    #[test]
    fn the_combination_rule_over_the_whole_input_space(combo in any_combo()) {
        let key_ok = match combo.key {
            HotkeyKey::Letter(c) => c.is_ascii_uppercase(),
            HotkeyKey::Digit(d) => d <= 9,
            HotkeyKey::Function(n) => (1..=24).contains(&n),
        };
        let modifiers = [combo.ctrl, combo.alt, combo.shift].iter().filter(|&&m| m).count();
        let alt_character = combo.alt && !matches!(combo.key, HotkeyKey::Function(_));
        let allowed = key_ok && !combo.win && (modifiers >= 2 || alt_character);
        prop_assert_eq!(combo.validate().is_ok(), allowed);
        prop_assert_eq!(combo.to_string().parse::<HotkeyCombo>() == Ok(combo), allowed);
    }

    /// PBT-02 (구현 세부 2): 백업 저장 형식 (REG_BINARY, `WHB1`) 왕복. 잘리거나 덧붙거나 형식이 다른 값은
    /// 백업 없음 (`None`).
    #[test]
    fn backup_encoding_round_trip(
        state in any_run_state(),
        saved_at_ms in any::<u64>(),
        cut in any::<Index>(),
        extra in prop::collection::vec(any::<u8>(), 1..8),
        other_type in any::<u32>().prop_filter("not REG_BINARY", |t| *t != RegType::BINARY.0),
    ) {
        let backup = HotkeyBackup { state, saved_at_ms };
        let encoded = backup.encode();
        prop_assert_eq!(encoded.value_type, RegType::BINARY);
        prop_assert_eq!(HotkeyBackup::decode(&encoded), Some(backup));
        let truncated = RegValue::binary(encoded.data[..cut.index(encoded.data.len())].to_vec());
        prop_assert_eq!(HotkeyBackup::decode(&truncated), None);
        let mut longer = encoded.data.clone();
        longer.extend(extra);
        prop_assert_eq!(HotkeyBackup::decode(&RegValue::binary(longer)), None);
        let retyped = RegValue { value_type: RegType(other_type), data: encoded.data };
        prop_assert_eq!(HotkeyBackup::decode(&retyped), None);
    }

    /// 손상된 백업 (임의 형식 · 바이트) 을 읽어도 패닉 없이 값 또는 `None` (구현 세부 2: 손상 = 백업 없음).
    #[test]
    fn decoding_any_value_never_panics(value in any_reg_value()) {
        if let Some(backup) = HotkeyBackup::decode(&value) {
            prop_assert_eq!(backup.encode(), value);
        }
    }

    /// PBT-02: REG_SZ · REG_EXPAND_SZ 문자열 (UTF-16LE + 끝 NUL) 왕복, REG_MULTI_SZ 목록 왕복.
    #[test]
    fn registry_strings_round_trip(
        text in "[^\\x00]{0,40}",
        items in prop::collection::vec("[^\\x00]{1,20}", 0..6),
    ) {
        prop_assert_eq!(RegValue::sz(&text).text(), Some(text.clone()));
        prop_assert_eq!(RegValue::expand_sz(&text).text(), Some(text.clone()));
        prop_assert_eq!(RegValue::multi_sz(&items).strings(), Some(items));
    }

    /// PBT-02 (BR-F-44, 구현 세부 2): 닫은 안내 쌍 저장 → 읽기 왕복. 같은 쌍 (대소문자 다른 표기 포함) 은
    /// 1번만, 최근 8쌍이 저장 순서대로, 값 = `Software\Winder` 의 REG_MULTI_SZ `HotkeyNoticeDismissed`.
    #[test]
    fn dismissed_pairs_round_trip(saves in prop::collection::vec((0usize..12, any::<bool>()), 0..24)) {
        let pair = |k: usize, upper: bool| {
            let registered = format!(r"D:\Old{k}\winder.exe");
            let current = format!(r"C:\New{k}\Winder.exe");
            if upper {
                NoticeDismissal {
                    registered: registered.to_uppercase(),
                    current: current.to_uppercase(),
                }
            } else {
                NoticeDismissal { registered, current }
            }
        };
        let mut registry = MemoryRegistry::new();
        let mut model: Vec<(usize, NoticeDismissal)> = Vec::new();
        for (k, upper) in saves {
            let dismissal = pair(k, upper);
            prop_assert_eq!(save_dismissal(&mut registry, &dismissal), Ok(()));
            model.retain(|(m, _)| *m != k);
            model.push((k, dismissal));
            if model.len() > 8 {
                model.remove(0);
            }
            let expected: Vec<NoticeDismissal> = model.iter().map(|(_, d)| d.clone()).collect();
            prop_assert_eq!(load_dismissals(&registry), Ok(expected));
            let stored = registry.get(APP_SUBKEY, DISMISSED_VALUE_NAME).cloned();
            prop_assert_eq!(stored.as_ref().map(|v| v.value_type), Some(RegType::MULTI_SZ));
            let strings = stored.and_then(|v| v.strings()).unwrap_or_default();
            prop_assert_eq!(strings.len(), 2 * model.len());
        }
    }
}
