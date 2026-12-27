//! U6 설정 · TOML 부분 집합 · 세션 예시 시험 (AC-22 · 23 · 26-3 · 27, BR-G-01 ~ 37).

use std::time::{Duration, Instant};

use winder_core::keymap::{KeyAction, KeyChord, KeyCode, KeyContext, default_keymap};
use winder_core::layout::{LayoutKind, LayoutModel, Ratios};
use winder_core::session::{
    Owner, SAVE_DELAY, SessionClock, SessionFile, SessionPane, WindowPlacement, classify_orphans,
    is_orphan, parse_session_file_name, session_file_name,
};
use winder_core::settings::{
    KeyOverride, Settings, StartKind, action_from_name, action_name, apply_overrides, chord_text,
    conflicts_with, default_actions, keymap_with, parse_chord, set_override, view_from_name,
    view_name,
};
use winder_core::state::{Command, DEFAULT_DPI, Effect, NoticeKind, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::ThemeInfo;
use winder_core::toml_lite::{Value, parse};
use winder_core::view::{SortKey, SortSpec, ViewMode};

#[test]
fn toml_subset_reads_tables_arrays_and_reports_bad_lines() {
    let doc = parse(
        "# c\nversion = 1\n[start]\nkind = \"folder\" # tail\nfolder = \"C:\\\\a \\\"b\\\"\"\n\
         [last]\nratios = [0.25, 1]\nbad line\nx = '''no'''\n[[keys]]\naction = \"refresh\"\n\
         [[keys]]\naction = \"up\"\n",
    );
    assert_eq!(doc.root.get("version"), Some(&Value::Int(1)));
    let start = doc.table("start").unwrap();
    assert_eq!(start.get("kind").unwrap().as_str(), Some("folder"));
    assert_eq!(start.get("folder").unwrap().as_str(), Some("C:\\a \"b\""));
    let ratios = doc.table("last").unwrap().get("ratios").unwrap();
    assert_eq!(ratios.as_array().unwrap().len(), 2);
    assert_eq!(doc.array("keys").len(), 2);
    assert_eq!(doc.errors.len(), 2, "{:?}", doc.errors);
}

#[test]
fn default_settings_round_trip_without_replacements() {
    let s = Settings::default();
    let report = Settings::from_toml(&s.to_toml());
    assert_eq!(report.settings, s);
    assert!(report.replaced.is_empty(), "{:?}", report.replaced);
    assert!(!report.backup_needed());
}

#[test]
fn custom_settings_round_trip() {
    let mut s = Settings::default();
    s.start.kind = StartKind::Folder;
    s.start.folder = "D:\\작업 \"폴더\"".to_owned();
    s.launch.enabled = true;
    s.last.layout = LayoutModel {
        kind: LayoutKind::Three,
        ratios: Ratios { x: 0.3, y: 0.6 },
    };
    s.last.views = vec![ViewMode::Column, ViewMode::List, ViewMode::Details];
    set_override(
        &mut s.keys,
        KeyAction::Refresh,
        0,
        Some(KeyChord::ctrl_shift(KeyCode::Letter('R'))),
    );
    let report = Settings::from_toml(&s.to_toml());
    assert_eq!(report.settings, s);
    assert!(report.replaced.is_empty(), "{:?}", report.replaced);
}

#[test]
fn damaged_items_fall_back_one_by_one() {
    let mut s = Settings::default();
    s.start.kind = StartKind::Desktop;
    let text = s
        .to_toml()
        .replace("layout = \"1\"", "layout = \"9\"")
        .replace("enabled = false", "enabled = 3");
    let report = Settings::from_toml(&text);
    assert_eq!(report.settings.start.kind, StartKind::Desktop);
    assert_eq!(report.settings.last.layout.kind, LayoutKind::One);
    assert!(report.replaced.contains(&"last.layout".to_owned()));
    assert!(
        report
            .replaced
            .contains(&"launch_hotkey.enabled".to_owned())
    );
    assert!(report.backup_needed());
}

#[test]
fn missing_items_are_reported_and_garbage_is_unreadable() {
    let report = Settings::from_toml("version = 1\n[start]\nkind = \"profile\"\n");
    assert_eq!(report.settings.start.kind, StartKind::Profile);
    assert!(report.replaced.contains(&"last.layout".to_owned()));
    let garbage = Settings::from_toml("\u{0}\u{1}not toml at all");
    assert!(garbage.unreadable);
    assert_eq!(garbage.settings, Settings::default());
}

#[test]
fn folder_kind_without_folder_becomes_this_pc() {
    let mut s = Settings::default();
    s.start.kind = StartKind::Folder;
    let report = Settings::from_toml(&s.to_toml());
    assert_eq!(report.settings.start.kind, StartKind::ThisPc);
    assert!(report.replaced.contains(&"start.kind".to_owned()));
}

#[test]
fn every_default_action_has_a_unique_round_trip_name() {
    let actions = default_actions();
    assert!(actions.contains(&KeyAction::OpenSettings));
    let mut names: Vec<String> = actions.iter().map(|a| action_name(*a)).collect();
    for a in &actions {
        assert_eq!(action_from_name(&action_name(*a)), Some(*a));
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), actions.len());
}

#[test]
fn chords_and_view_names_round_trip() {
    for binding in default_keymap().bindings() {
        assert_eq!(parse_chord(&chord_text(binding.chord)), Some(binding.chord));
    }
    assert_eq!(
        parse_chord("ctrl + shift + f12"),
        Some(KeyChord::ctrl_shift(KeyCode::Function(12)))
    );
    assert_eq!(parse_chord("Ctrl+"), None);
    assert_eq!(parse_chord("Ctrl+A+B"), None);
    for mode in ViewMode::STANDARD.into_iter().chain([ViewMode::Column]) {
        assert_eq!(view_from_name(&view_name(mode)), Some(mode));
    }
}

#[test]
fn ctrl_comma_opens_settings_everywhere() {
    let chord = KeyChord::ctrl(KeyCode::Other(0xBC));
    for context in KeyContext::ALL {
        assert_eq!(
            default_keymap().resolve(chord, context),
            Some(KeyAction::OpenSettings)
        );
    }
}

#[test]
fn conflicting_override_is_rejected_and_default_kept() {
    // Refresh 를 Ctrl+L (주소창, 전역) 로 바꾸면 충돌 → 버림.
    let overrides = vec![KeyOverride {
        action: action_name(KeyAction::Refresh),
        slot: 0,
        key: Some(KeyChord::ctrl(KeyCode::Letter('L'))),
    }];
    let (_, rejected) = apply_overrides(&overrides);
    assert_eq!(rejected, vec![0]);
    let keymap = keymap_with(&overrides);
    assert!(keymap.find_conflicts().is_empty());
    assert_eq!(
        keymap.resolve(KeyChord::plain(KeyCode::Function(5)), KeyContext::View),
        Some(KeyAction::Refresh)
    );
    let hits = conflicts_with(
        &[],
        KeyAction::Refresh,
        0,
        KeyChord::ctrl(KeyCode::Letter('L')),
    );
    assert!(hits.iter().any(|(a, _)| *a == KeyAction::FocusAddress));
}

#[test]
fn override_replaces_and_clears_keys() {
    let mut keys = Vec::new();
    set_override(
        &mut keys,
        KeyAction::Refresh,
        0,
        Some(KeyChord::ctrl_shift(KeyCode::Letter('R'))),
    );
    let keymap = keymap_with(&keys);
    assert_eq!(
        keymap.resolve(KeyChord::ctrl_shift(KeyCode::Letter('R')), KeyContext::View),
        Some(KeyAction::Refresh)
    );
    assert_eq!(
        keymap.resolve(KeyChord::plain(KeyCode::Function(5)), KeyContext::View),
        None
    );
    set_override(
        &mut keys,
        KeyAction::Refresh,
        0,
        Some(KeyChord::plain(KeyCode::Function(5))),
    );
    assert!(keys.is_empty(), "기본값과 같으면 재정의 삭제");
}

fn state() -> WindowState {
    WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
}

#[test]
fn saving_settings_writes_broadcasts_and_applies_hotkey_only_when_changed() {
    let mut state = state();
    let mut s = Settings::default();
    s.start.kind = StartKind::Profile;
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s.clone())));
    assert!(fx.contains(&Effect::UseKeymap));
    assert!(fx.contains(&Effect::BroadcastSettingsChanged));
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::WriteSettings(t) if t.contains("profile")))
    );
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyHotkey(_))));
    s.launch.enabled = true;
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s)));
    assert!(fx.iter().any(|e| matches!(e, Effect::ApplyHotkey(Some(_)))));
}

/// U21 FR-72: Win+E 확인란은 값이 바뀐 저장에서만 레지스트리 적용 효과를 낸다.
#[test]
fn saving_settings_applies_win_e_only_when_changed() {
    let mut state = state();
    let mut s = Settings::default();
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s.clone())));
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyWinE(_))));
    s.general.win_e = true;
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s.clone())));
    assert!(fx.contains(&Effect::ApplyWinE(true)));
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::WriteSettings(t) if t.contains("win_e = true")))
    );
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s.clone())));
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyWinE(_))));
    s.general.win_e = false;
    let fx = reduce(&mut state, Command::SettingsSaved(Box::new(s)));
    assert!(fx.contains(&Effect::ApplyWinE(false)));
}

#[test]
fn restore_offer_accept_and_discard() {
    let mut state = state();
    reduce(
        &mut state,
        Command::RestoreOffered(vec!["1-2.toml".into(), "3-4.toml".into()]),
    );
    let (id, kind) = state.notices.last().cloned().unwrap();
    assert!(matches!(kind, NoticeKind::RestoreOffer { .. }));
    assert!(kind.action_label().is_some());
    let fx = reduce(&mut state, Command::NoticeAction(id));
    assert_eq!(
        fx,
        vec![Effect::RestoreSessions(vec![
            "1-2.toml".into(),
            "3-4.toml".into()
        ])]
    );
    reduce(&mut state, Command::RestoreOffered(vec!["5-6.toml".into()]));
    let (id, _) = state.notices.last().cloned().unwrap();
    let fx = reduce(&mut state, Command::NoticeDismissed(id));
    assert_eq!(fx, vec![Effect::DiscardSessions(vec!["5-6.toml".into()])]);
}

fn sample_session() -> SessionFile {
    SessionFile {
        pid: 1234,
        started_ms: 1_765_000_000_000,
        window: WindowPlacement {
            left: -8,
            top: 10,
            width: 1200,
            height: 800,
            maximized: true,
        },
        layout: LayoutModel {
            kind: LayoutKind::TwoColumns,
            ratios: Ratios { x: 0.4, y: 0.5 },
        },
        active: PaneId(1),
        panes: vec![
            SessionPane {
                id: PaneId(0),
                location: Location::ThisPc,
                view: ViewMode::Details,
                parked: false,
            },
            SessionPane {
                id: PaneId(1),
                location: Location::Item {
                    id: ItemId::new(vec![4, 0, 1, 2, 0, 0]),
                    name: "문서 \"A\"".to_owned(),
                },
                view: ViewMode::Column,
                parked: false,
            },
        ],
    }
}

#[test]
fn session_round_trips_and_rejects_damage() {
    let s = sample_session();
    let text = s.to_toml();
    assert_eq!(SessionFile::from_toml(&text), Some(s));
    assert_eq!(
        SessionFile::from_toml(&text.replace("pidl = \"", "pidl = \"0")),
        None
    );
    assert_eq!(SessionFile::from_toml(""), None);
}

#[test]
fn session_names_and_orphans() {
    assert_eq!(session_file_name(12, 34), "12-34.toml");
    assert_eq!(parse_session_file_name("12-34.toml"), Some((12, 34)));
    assert_eq!(parse_session_file_name("12-x.toml"), None);
    assert_eq!(parse_session_file_name("settings.toml"), None);
    assert!(is_orphan(1000, Owner::Gone));
    assert!(!is_orphan(1000, Owner::Running { started_ms: 1500 }));
    assert!(is_orphan(
        1000,
        Owner::Running {
            started_ms: 900_000
        }
    ));
    let week = Duration::from_secs(8 * 24 * 3600);
    let (offer, stale) = classify_orphans(&[
        ("a".into(), Duration::from_secs(50)),
        ("b".into(), Duration::from_secs(5)),
        ("c".into(), week),
    ]);
    assert_eq!(offer, vec!["b".to_owned(), "a".to_owned()]);
    assert_eq!(stale, vec!["c".to_owned()]);
}

#[test]
fn session_clock_waits_two_seconds_and_skips_same_content() {
    let t0 = Instant::now();
    let mut clock = SessionClock::default();
    assert!(clock.changed(t0));
    assert!(!clock.changed(t0 + Duration::from_millis(500)));
    assert!(!clock.due(t0 + Duration::from_millis(1999)));
    assert!(clock.due(t0 + SAVE_DELAY));
    assert_eq!(clock.take("a".into()), Some("a".into()));
    assert!(clock.changed(t0 + SAVE_DELAY));
    assert_eq!(clock.take("a".into()), None);
    clock.write_failed();
    clock.changed(t0);
    assert_eq!(clock.take("a".into()), Some("a".into()));
}

#[test]
fn session_from_window_state_marks_parked_panes() {
    let mut state = state();
    reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    let file = SessionFile::from_window_state(&state, 1, 2, WindowPlacement::default());
    assert_eq!(file.layout.kind, LayoutKind::TwoColumns);
    assert_eq!(file.panes.len(), 4);
    assert!(!file.pane(PaneId(1)).unwrap().parked);
    assert!(file.pane(PaneId(2)).unwrap().parked);
    assert_eq!(SessionFile::from_toml(&file.to_toml()), Some(file));
}

/// U10 FR-42: 일반 설정 (레이아웃 기억 · 복원 방식 · 기본 보기 · 마지막 범주) 저장 · 읽기, 1 사이클 파일은 조용히 기본값.
#[test]
fn general_settings_round_trip_and_old_files_stay_quiet() {
    use winder_core::settings::{GeneralSetting, RestorePolicy};
    let s = Settings {
        general: GeneralSetting {
            remember_layout: false,
            restore: RestorePolicy::Never,
            default_view: ViewMode::List,
            settings_page: "keys".into(),
            theme: winder_core::theme::ThemeMode::Dark,
            auto_update: false,
            win_e: true,
        },
        ..Settings::default()
    };
    let report = Settings::from_toml(&s.to_toml());
    assert!(report.replaced.is_empty(), "{:?}", report.replaced);
    assert_eq!(report.settings.general, s.general);

    let old = Settings::default()
        .to_toml()
        .replace("[general]", "[unused]");
    let report = Settings::from_toml(&old);
    assert!(
        !report.replaced.iter().any(|r| r.starts_with("general")),
        "{:?}",
        report.replaced
    );
    assert_eq!(report.settings.general, GeneralSetting::default());
}

/// U10 FR-42: 복원 방식 = 항상 · 안 함이면 배너 없이 바로 복원 · 버림.
#[test]
fn restore_policy_skips_the_banner() {
    use winder_core::settings::RestorePolicy;
    for (policy, expect_restore) in [(RestorePolicy::Always, true), (RestorePolicy::Never, false)] {
        let mut state = state();
        state.settings.general.restore = policy;
        let before = state.notices.len();
        let fx = reduce(&mut state, Command::RestoreOffered(vec!["1-2.toml".into()]));
        assert_eq!(state.notices.len(), before);
        let files = vec!["1-2.toml".to_owned()];
        let expected = if expect_restore {
            Effect::RestoreSessions(files)
        } else {
            Effect::DiscardSessions(files)
        };
        assert!(fx.contains(&expected), "{fx:?}");
    }
}

fn newest_first() -> SortSpec {
    SortSpec {
        key: SortKey::new(SortKey::DATE_MODIFIED),
        descending: true,
    }
}

/// 고른 정렬은 바로 저장되고, 같은 정렬을 다시 넣으면 저장하지 않는다. 열 머리글로 고른 것 (되읽기) 도 같다.
#[test]
fn a_chosen_sort_is_saved_at_once() {
    let writes = |fx: &[Effect]| {
        fx.iter()
            .filter(|e| matches!(e, Effect::WriteSettings(_)))
            .count()
    };
    let p = PaneId(0);
    let mut state = WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI);
    let fx = reduce(&mut state, Command::SetSort(p, newest_first()));
    assert_eq!(writes(&fx), 1);
    assert_eq!(
        Settings::from_toml(&state.settings.to_toml())
            .settings
            .last
            .sort,
        newest_first()
    );
    assert_eq!(
        writes(&reduce(&mut state, Command::SetSort(p, newest_first()))),
        0
    );
    let mut view = state.pane(p).unwrap().view.clone();
    view.sort = SortSpec::default();
    assert_eq!(
        writes(&reduce(&mut state, Command::ViewReadBack(p, view))),
        1
    );
    assert_eq!(state.settings.last.sort, SortSpec::default());
}

/// 다른 창에서 고른 정렬을 이어받아, 먼저 열어 둔 창이 나중에 닫혀도 옛 정렬로 덮지 않는다. 지금 화면은 그대로.
#[test]
fn a_sort_chosen_in_another_window_is_kept() {
    let mut state = WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI);
    state.settings.last.views = vec![ViewMode::Column];
    let mut other = Settings::default();
    other.last.sort = newest_first();
    reduce(&mut state, Command::SettingsReloaded(Box::new(other)));
    assert_eq!(state.settings.last.sort, newest_first());
    assert_eq!(state.settings.last.views, vec![ViewMode::Column]);
    assert_eq!(
        state.pane(PaneId(0)).unwrap().view.sort,
        SortSpec::default()
    );
}

/// 1.0.4 까지의 파일 (정렬 줄 없음) 은 이름순이고, 고칠 항목으로 세지 않는다.
#[test]
fn settings_without_a_sort_load_cleanly() {
    let text: String = Settings::default()
        .to_toml()
        .lines()
        .filter(|l| !l.starts_with("sort"))
        .map(|l| format!("{l}\n"))
        .collect();
    let report = Settings::from_toml(&text);
    assert_eq!(report.settings, Settings::default());
    assert!(report.replaced.is_empty(), "{:?}", report.replaced);
}
