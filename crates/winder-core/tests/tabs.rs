//! U15 탭 예시 시험 + 속성 시험 (FR-49 ~ 52).

mod common;

use proptest::prelude::*;
use winder_core::layout::LayoutKind;
use winder_core::state::{
    Command, DEFAULT_DPI, Effect, NavKind, PendingNav, Residency, TAB_LIMIT, TabKey, WindowState,
    reduce,
};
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
    let at = |e: &Effect| fx.iter().position(|x| x == e).expect("효과");
    let leave = at(&Effect::LeaveTab {
        tab: TabKey(0),
        drop: Vec::new(),
    });
    let enter = at(&Effect::EnterTab(TabKey(1)));
    assert!(leave < enter && enter < at(&Effect::ShowPane(P0)));
    assert!(!fx.contains(&Effect::ParkPane(P0)));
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

/// 이름표는 순서 바꾸기 · 닫기 · 다시 열기에 따라가고, 복제는 새 이름표를 받는다.
#[test]
fn tab_keys_follow_the_tab_and_are_never_reused() {
    let mut s = new_state();
    reduce(&mut s, Command::NewTab);
    reduce(&mut s, Command::NewTab);
    assert_eq!(s.tabs.key, TabKey(2));
    reduce(&mut s, Command::MoveTab(2, 0));
    assert_eq!(s.tabs.key, TabKey(2));
    let fx = reduce(&mut s, Command::CloseTab(None));
    assert!(fx.contains(&Effect::DropTab(TabKey(2))));
    assert!(s.tabs.knows(TabKey(2)), "다시 열 수 있는 탭");
    let fx = reduce(&mut s, Command::ReopenTab);
    assert!(fx.contains(&Effect::EnterTab(TabKey(2))));
    reduce(&mut s, Command::DuplicateTab(0));
    assert_eq!(s.tabs.key, TabKey(3));
    let other = usize::from(s.tab_index() == 0);
    let fx = reduce(&mut s, Command::CloseTab(Some(other)));
    assert!(fx.iter().any(|e| matches!(e, Effect::DropTab(_))));
}

/// 폴더가 열리는 중에 탭을 떠나도 이동 기록 방식이 남아, 돌아와 도착을 받으면 "뒤로" 가 기록을 옮긴다.
#[test]
fn a_navigation_in_flight_survives_leaving_the_tab() {
    let mut s = new_state();
    arrive(&mut s, &folder(1));
    arrive(&mut s, &folder(2));
    let p = &mut s.panes[0];
    p.nav.navigating = true;
    p.nav.pending = Some(PendingNav {
        target: folder(1),
        kind: NavKind::History(-1),
    });
    let back = p.history.back().len();
    reduce(&mut s, Command::NewTab);
    reduce(&mut s, Command::SelectTab(0));
    assert!(s.panes[0].nav.navigating);
    arrive(&mut s, &folder(1));
    let p = &s.panes[0];
    assert!(!p.nav.navigating);
    assert_eq!(p.location, folder(1));
    assert_eq!(p.history.back().len(), back - 1);
}

/// 여는 도중 떠난 탭은 숨은 채 도착해도 제목이 바뀌고, 위치 · 기록은 돌아와 도착을 받을 때 바뀐다.
#[test]
fn a_hidden_tab_shows_the_name_it_arrived_at() {
    let mut s = new_state();
    arrive(&mut s, &folder(1));
    reduce(&mut s, Command::NewTab);
    let old = s.tab_titles()[0].clone();
    let name = "새 위치".to_owned();
    reduce(&mut s, Command::HiddenArrived(TabKey(0), P0, name.clone()));
    assert_eq!(s.tab_titles(), [name.clone(), old.clone()]);
    let shown = s.tabs.key;
    reduce(&mut s, Command::HiddenArrived(shown, P0, name));
    assert_eq!(s.tab_titles()[1], old, "보이는 탭은 바꾸지 않음");
    reduce(&mut s, Command::SelectTab(0));
    assert_eq!(s.panes[0].location, folder(1));
    arrive(&mut s, &folder(2));
    reduce(&mut s, Command::SelectTab(1));
    assert_eq!(s.tab_titles()[0], "폴더 2", "옛 도착 이름은 남지 않음");
}

/// 필터를 계산하는 중에 떠나면 그 작업을 취소하고, 돌아오면 다시 계산한다.
#[test]
fn a_filter_waiting_for_its_result_is_resumed_on_return() {
    use winder_core::task::{TaskKey, TaskKind};
    let mut s = new_state();
    arrive(&mut s, &folder(1));
    reduce(&mut s, Command::FilterChanged(P0, "05".to_owned()));
    let fx = reduce(&mut s, Command::NewTab);
    assert!(fx.contains(&Effect::CancelTask(TaskKey::Filter(P0))));
    let fx = reduce(&mut s, Command::SelectTab(0));
    assert!(fx.iter().any(|e| matches!(e, Effect::SubmitTask(t)
        if matches!(&t.kind, TaskKind::FilterNames { location, text } if *location == folder(1) && text == "05"))));
}

/// 새 탭은 정렬까지 이어받는다 (전에는 이름순으로 돌아갔다).
#[test]
fn new_tab_keeps_the_sort() {
    let mut state = new_state();
    arrive(&mut state, &folder(1));
    let sort = winder_core::view::SortSpec {
        key: winder_core::view::SortKey::new(winder_core::view::SortKey::DATE_MODIFIED),
        descending: true,
    };
    reduce(&mut state, Command::SetSort(P0, sort.clone()));
    reduce(&mut state, Command::NewTab);
    assert_eq!(state.pane(P0).expect("pane").view.sort, sort);
}
