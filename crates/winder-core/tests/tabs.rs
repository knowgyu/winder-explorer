//! U15 탭 예시 시험 + 속성 시험 (FR-49 ~ 52).

mod common;

use proptest::prelude::*;
use winder_core::layout::LayoutKind;
use winder_core::state::{Command, DEFAULT_DPI, Effect, Residency, TAB_LIMIT, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::ThemeInfo;

const P0: PaneId = PaneId(0);

fn new_state() -> WindowState {
    WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
}

fn folder(n: u8) -> Location {
    Location::Item {
        id: ItemId::new(vec![n]),
        name: format!("폴더 {n}"),
    }
}

fn arrive(state: &mut WindowState, location: &Location) {
    let pane = state.active;
    reduce(state, Command::LocationChanged(pane, location.clone()));
}

#[test]
fn new_tab_copies_location_and_keeps_the_old_tab() {
    let mut state = new_state();
    arrive(&mut state, &folder(1));
    let fx = reduce(&mut state, Command::NewTab);
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(state.tab_index(), 1);
    assert_eq!(state.pane(P0).expect("pane").location, folder(1));
    assert!(fx.contains(&Effect::ParkPane(P0)));
    assert!(fx.contains(&Effect::ShowPane(P0)));
    assert_eq!(
        state.tab_titles(),
        vec!["폴더 1".to_owned(), "폴더 1".to_owned()]
    );
}

#[test]
fn new_tab_keeps_the_address_description() {
    let mut state = new_state();
    arrive(&mut state, &folder(1));
    state.panes[0].address.described = Some((
        folder(1),
        winder_core::address::Description {
            crumbs: Vec::new(),
            edit_text: "C:\\폴더 1".to_owned(),
        },
    ));
    reduce(&mut state, Command::NewTab);
    let pane = state.pane(P0).expect("pane");
    assert_eq!(
        pane.address
            .description_for(&folder(1))
            .map(|d| d.edit_text.as_str()),
        Some("C:\\폴더 1")
    );
}

#[test]
fn switching_tabs_restores_each_tab_location_and_layout() {
    let mut state = new_state();
    arrive(&mut state, &folder(1));
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    reduce(&mut state, Command::NewTab);
    arrive(&mut state, &folder(2));
    assert_eq!(state.layout.kind, LayoutKind::One);
    reduce(&mut state, Command::SelectTab(0));
    assert_eq!(state.layout.kind, LayoutKind::TwoColumns);
    assert_eq!(state.pane(P0).expect("pane").location, folder(1));
    assert_eq!(state.pane(P0).expect("pane").residency, Residency::Live);
    reduce(&mut state, Command::CycleTab { reverse: false });
    assert_eq!(state.pane(P0).expect("pane").location, folder(2));
    assert_eq!(
        state.tab_titles(),
        vec!["폴더 1".to_owned(), "폴더 2".to_owned()]
    );
}

#[test]
fn closing_the_last_tab_closes_the_window_and_others_just_close() {
    let mut state = new_state();
    reduce(&mut state, Command::NewTab);
    reduce(&mut state, Command::NewTab);
    reduce(&mut state, Command::CloseTab(Some(0)));
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(state.tab_index(), 1);
    reduce(&mut state, Command::CloseTab(None));
    assert_eq!(state.tabs.len(), 1);
    let fx = reduce(&mut state, Command::CloseTab(None));
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::Exit(_) | Effect::ExitWhenIdle)),
        "마지막 탭 닫기 = 창 닫기: {fx:?}"
    );
}

#[test]
fn tab_count_stops_at_the_limit_and_last_tab_selects_the_end() {
    let mut state = new_state();
    for _ in 0..TAB_LIMIT + 5 {
        reduce(&mut state, Command::NewTab);
    }
    assert_eq!(state.tabs.len(), TAB_LIMIT);
    reduce(&mut state, Command::SelectTab(0));
    reduce(&mut state, Command::SelectTab(usize::MAX));
    assert_eq!(state.tab_index(), TAB_LIMIT - 1);
}

#[derive(Debug, Clone)]
enum Op {
    New,
    Close,
    Select(usize),
    Next,
    Go(u8),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::New),
        Just(Op::Close),
        (0usize..6).prop_map(Op::Select),
        Just(Op::Next),
        (1u8..9).prop_map(Op::Go),
    ]
}

proptest! {
    #![proptest_config(common::config("tabs"))]

    /// 탭 조작 뒤 불변 조건: 탭 1 ~ 상한, 활성 탭 = 유효 번호 · 자리 비움, 숨은 탭의 pane 은 모두 숨김,
    /// 활성 탭의 보이는 pane 은 모두 보임.
    #[test]
    fn tab_operations_keep_invariants(ops in prop::collection::vec(op(), 1..40)) {
        let mut state = new_state();
        for op in ops {
            match op {
                Op::New => { reduce(&mut state, Command::NewTab); }
                Op::Close => {
                    if state.tabs.len() > 1 {
                        reduce(&mut state, Command::CloseTab(None));
                    }
                }
                Op::Select(i) => { reduce(&mut state, Command::SelectTab(i)); }
                Op::Next => { reduce(&mut state, Command::CycleTab { reverse: false }); }
                Op::Go(n) => arrive(&mut state, &folder(n)),
            }
            let count = state.tabs.len();
            prop_assert!((1..=TAB_LIMIT).contains(&count));
            prop_assert!(state.tab_index() < count);
            prop_assert!(state.tabs.slots[state.tab_index()].is_none());
            for (i, slot) in state.tabs.slots.iter().enumerate() {
                if i == state.tab_index() {
                    continue;
                }
                let tab = slot.as_ref().expect("숨은 탭 자리");
                prop_assert!(tab.panes.iter().all(|p| p.residency == Residency::Parked));
            }
            for p in &state.panes {
                if state.layout.kind.shows(p.id) {
                    prop_assert_eq!(p.residency, Residency::Live);
                }
            }
            prop_assert_eq!(state.tab_titles().len(), count);
        }
    }
}

#[test]
fn pin_reorder_duplicate_and_restore_preserve_active_pane() {
    let mut s = new_state();
    arrive(&mut s, &folder(1));
    reduce(&mut s, Command::SetLayout(LayoutKind::TwoColumns));
    reduce(&mut s, Command::DuplicateTab(0));
    assert_eq!(s.layout.kind, LayoutKind::TwoColumns);
    arrive(&mut s, &folder(2));
    reduce(&mut s, Command::TogglePin(1));
    assert_eq!(s.tab_index(), 0);
    reduce(&mut s, Command::CloseTab(None));
    reduce(&mut s, Command::MoveTab(0, 1));
    assert_eq!(s.tab_titles(), ["폴더 2", "폴더 1"]);
    reduce(&mut s, Command::TogglePin(0));
    reduce(&mut s, Command::MoveTab(0, 1));
    assert_eq!(s.tab_index(), 1);
    reduce(&mut s, Command::CloseTab(Some(0)));
    reduce(&mut s, Command::ReopenTab);
    assert_eq!(s.tab_titles(), ["폴더 1", "폴더 2"]);
    assert_eq!(s.tab_index(), 0);
    assert_eq!(s.layout.kind, LayoutKind::TwoColumns);
}

#[test]
fn transfers_skip_hidden_read_only_same_folder_and_selected_destinations() {
    use winder_core::fileop::{FolderCaps, SelectionSnapshot, Surface};
    let mut s = new_state();
    arrive(&mut s, &folder(1));
    reduce(&mut s, Command::SetLayout(LayoutKind::TwoColumns));
    let src = SelectionSnapshot {
        pane: P0,
        folder: folder(1),
        surface: Surface::DefaultView,
        items: vec![ItemId::new(vec![3])],
    };
    for (n, allowed, expected) in [(1, true, 0), (2, false, 0), (3, true, 0), (2, true, 1)] {
        s.panes[1].location = folder(n);
        s.panes[1].caps = Some((
            folder(n),
            FolderCaps {
                file_system: true,
                accepts_paste: allowed,
            },
        ));
        assert_eq!(s.transfer_targets(&src).len(), expected);
    }
    reduce(&mut s, Command::SetLayout(LayoutKind::One));
    assert!(s.transfer_targets(&src).is_empty());
}

#[test]
fn reopen_is_lifo_and_respects_tab_limit() {
    let mut s = new_state();
    for n in 1..=12 {
        reduce(&mut s, Command::NewTab);
        arrive(&mut s, &folder(n));
        reduce(&mut s, Command::CloseTab(None));
    }
    for n in (3..=12).rev() {
        reduce(&mut s, Command::ReopenTab);
        assert_eq!(s.active_pane().unwrap().location, folder(n));
    }
    assert!(reduce(&mut s, Command::ReopenTab).is_empty());
    while s.tabs.len() < TAB_LIMIT {
        reduce(&mut s, Command::NewTab);
    }
    assert!(reduce(&mut s, Command::DuplicateTab(0)).is_empty());
    assert_eq!(s.tabs.len(), TAB_LIMIT);
}
