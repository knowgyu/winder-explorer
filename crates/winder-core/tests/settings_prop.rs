//! U6 설정 · 세션 속성 기반 시험 (business-logic-model 8절 P-G1 ~ G4, AC-23-5 · 26-3 · 27-2 · 27-3).

mod common;

use proptest::prelude::*;
use winder_core::keymap::{KeyAction, KeyChord, KeyCode};
use winder_core::layout::{LayoutKind, LayoutModel, Ratios};
use winder_core::session::{SessionFile, SessionPane, WindowPlacement};
use winder_core::settings::{
    KeyOverride, LastLayout, LaunchSetting, Settings, StartKind, StartSetting, action_name,
    apply_overrides, default_actions, keymap_with,
};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::view::ViewMode;
use winder_core::view::{SortKey, SortSpec};

fn text() -> BoxedStrategy<String> {
    prop_oneof![
        "[ -~]{0,24}",
        "[가-힣 a-z\\\\\"#=\\[\\]]{0,16}",
        Just(String::new()),
    ]
    .boxed()
}

fn ratio() -> BoxedStrategy<f32> {
    (0u16..=1000).prop_map(|v| f32::from(v) / 1000.0).boxed()
}

fn view() -> BoxedStrategy<ViewMode> {
    proptest::sample::select(
        ViewMode::STANDARD
            .into_iter()
            .chain([ViewMode::Column])
            .collect::<Vec<_>>(),
    )
    .boxed()
}

fn chord() -> BoxedStrategy<KeyChord> {
    (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop_oneof![
            (b'A'..=b'Z').prop_map(|c| KeyCode::Letter(c as char)),
            (0u8..=9).prop_map(KeyCode::Digit),
            (1u8..=24).prop_map(KeyCode::Function),
            Just(KeyCode::Other(0xBC)),
        ],
    )
        .prop_map(|(ctrl, alt, shift, key)| KeyChord {
            ctrl,
            alt,
            shift,
            key,
        })
        .boxed()
}

fn key_override() -> BoxedStrategy<KeyOverride> {
    (
        proptest::sample::select(default_actions()),
        0u8..2,
        proptest::option::of(chord()),
    )
        .prop_map(|(action, slot, key)| KeyOverride {
            action: action_name(action),
            slot,
            key,
        })
        .boxed()
}

/// 정렬: 메뉴 4종 + 열 머리글로 고른 다른 속성.
fn sort() -> impl Strategy<Value = SortSpec> {
    let keys = [
        SortKey::NAME,
        SortKey::DATE_MODIFIED,
        SortKey::TYPE,
        SortKey::SIZE,
        "System.DateCreated",
    ];
    (proptest::sample::select(keys.to_vec()), any::<bool>()).prop_map(|(key, descending)| {
        SortSpec {
            key: SortKey::new(key),
            descending,
        }
    })
}

/// 적용 가능한 (충돌 · 중복 · 없는 자리 없는) 재정의 목록.
fn valid_overrides() -> BoxedStrategy<Vec<KeyOverride>> {
    proptest::collection::vec(key_override(), 0..6)
        .prop_map(|list| {
            let mut kept: Vec<KeyOverride> = Vec::new();
            for o in list {
                let mut trial = kept.clone();
                trial.push(o);
                if apply_overrides(&trial).1.is_empty() {
                    kept = trial;
                }
            }
            kept
        })
        .boxed()
}

fn settings() -> BoxedStrategy<Settings> {
    (
        proptest::sample::select(StartKind::ALL.to_vec()),
        "[A-Z]:\\\\[a-z가-힣 ]{1,12}",
        any::<bool>(),
        common::valid_combo(),
        proptest::sample::select(LayoutKind::ALL.to_vec()),
        ratio(),
        ratio(),
        proptest::collection::vec(view(), 1..=4),
        valid_overrides(),
        proptest::option::of(window_place()),
        sort(),
    )
        .prop_map(
            |(kind, folder, enabled, combo, layout, x, y, views, keys, window, sort)| Settings {
                start: StartSetting { kind, folder },
                keys,
                launch: LaunchSetting { enabled, combo },
                sidebar: winder_core::sidebar::SidebarSetting::default(),
                general: winder_core::settings::GeneralSetting::default(),
                last: LastLayout {
                    layout: LayoutModel {
                        kind: layout,
                        ratios: Ratios { x, y },
                    },
                    views,
                    window,
                    sort,
                },
            },
        )
        .boxed()
}

fn window_place() -> impl Strategy<Value = WindowPlacement> {
    (
        any::<i32>(),
        any::<i32>(),
        1..=i32::MAX,
        1..=i32::MAX,
        any::<bool>(),
    )
        .prop_map(|(left, top, width, height, maximized)| WindowPlacement {
            left,
            top,
            width,
            height,
            maximized,
        })
}

fn location() -> BoxedStrategy<Location> {
    prop_oneof![
        Just(Location::ThisPc),
        (
            proptest::collection::vec(proptest::collection::vec(any::<u8>(), 1..8), 0..4),
            text()
        )
            .prop_map(|(segments, name)| {
                let mut bytes = Vec::new();
                for s in segments {
                    let len = u16::try_from(s.len() + 2).unwrap_or(2);
                    bytes.extend_from_slice(&len.to_le_bytes());
                    bytes.extend(s);
                }
                bytes.extend([0, 0]);
                Location::Item {
                    id: ItemId::new(bytes),
                    name,
                }
            }),
    ]
    .boxed()
}

fn session() -> BoxedStrategy<SessionFile> {
    (
        any::<u32>(),
        0u64..=i64::MAX as u64,
        (
            any::<i32>(),
            any::<i32>(),
            any::<i32>(),
            any::<i32>(),
            any::<bool>(),
        ),
        proptest::sample::select(LayoutKind::ALL.to_vec()),
        ratio(),
        ratio(),
        0u8..4,
        proptest::collection::vec((location(), view(), any::<bool>()), 0..=4),
    )
        .prop_map(
            |(
                pid,
                started_ms,
                (left, top, width, height, maximized),
                kind,
                x,
                y,
                active,
                panes,
            )| {
                SessionFile {
                    pid,
                    started_ms,
                    window: WindowPlacement {
                        left,
                        top,
                        width,
                        height,
                        maximized,
                    },
                    layout: LayoutModel {
                        kind,
                        ratios: Ratios { x, y },
                    },
                    active: PaneId(active),
                    panes: panes
                        .into_iter()
                        .enumerate()
                        .map(|(i, (location, view, parked))| SessionPane {
                            id: PaneId(i as u8),
                            location,
                            view,
                            parked,
                        })
                        .collect(),
                }
            },
        )
        .boxed()
}

/// 설정 파일에서 지울 · 망가뜨릴 수 있는 항목 줄 (`표.키` 이름, 줄 앞부분).
const ITEMS: [(&str, &str); 7] = [
    ("start.kind", "kind = "),
    ("start.folder", "folder = "),
    ("launch_hotkey.enabled", "enabled = "),
    ("launch_hotkey.combo", "combo = "),
    ("last.layout", "layout = "),
    ("last.ratios", "ratios = "),
    ("last.views", "views = "),
];

proptest! {
    #![proptest_config(common::config("settings_prop"))]

    /// P-G1: 설정 왕복 (AC-27-2).
    #[test]
    fn settings_round_trip(s in settings()) {
        let report = Settings::from_toml(&s.to_toml());
        prop_assert!(report.replaced.is_empty(), "{:?}", report.replaced);
        prop_assert_eq!(report.settings, s);
    }

    /// P-G2: 세션 왕복 (AC-23-5).
    #[test]
    fn session_round_trip(s in session()) {
        prop_assert_eq!(SessionFile::from_toml(&s.to_toml()), Some(s));
    }

    /// P-G3: 항목 1개를 지우거나 망가뜨리면 그 항목만 기본값, 나머지는 그대로 (AC-27-3).
    #[test]
    fn one_damaged_item_only_falls_back(s in settings(), which in 0..ITEMS.len(), remove in any::<bool>()) {
        let (name, prefix) = ITEMS[which];
        let text: String = s
            .to_toml()
            .lines()
            .filter_map(|line| {
                if line.starts_with(prefix) {
                    if remove { None } else { Some(format!("{prefix}@@broken")) }
                } else {
                    Some(line.to_owned())
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let report = Settings::from_toml(&text);
        prop_assert!(report.replaced.iter().any(|r| r == name || r.starts_with("line ")), "{:?}", report.replaced);
        let got = report.settings;
        let def = Settings::default();
        let mut expect = s.clone();
        match name {
            "start.kind" => expect.start.kind = def.start.kind,
            "start.folder" => {
                expect.start.folder = def.start.folder;
                if expect.start.kind == StartKind::Folder { expect.start.kind = StartKind::ThisPc; }
            }
            "launch_hotkey.enabled" => expect.launch.enabled = def.launch.enabled,
            "launch_hotkey.combo" => expect.launch.combo = def.launch.combo,
            "last.layout" => expect.last.layout.kind = def.last.layout.kind,
            "last.ratios" => expect.last.layout.ratios = def.last.layout.ratios,
            _ => expect.last.views = def.last.views,
        }
        prop_assert_eq!(got, expect);
    }

    /// P-G4: 임의 재정의를 적용한 키 표에는 같은 맥락 중복이 없다 (AC-26-3).
    #[test]
    fn applied_overrides_never_conflict(list in proptest::collection::vec(key_override(), 0..12)) {
        prop_assert!(keymap_with(&list).find_conflicts().is_empty());
        let _ = KeyAction::Refresh;
    }
}
