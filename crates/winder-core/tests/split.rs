//! U5 분할 예시 시험 (BR-S-01 ~ 24, AC-17-1 · 17-2 · 18-1 · 18-3 · 18-4 · 19-2 · 19-3 · 19-4 · 02-4).

use winder_core::layout::{
    LayoutKind, LayoutModel, PANE_MIN_HEIGHT, PANE_MIN_WIDTH, Ratios, RectF, SPLITTER_DIP,
    Splitter, compute_rects, drag_ratio, parse_ratios, splitter_rects,
};
use winder_core::state::{Command, DEFAULT_DPI, Effect, Residency, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId, TaskKey};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;

const P0: PaneId = PaneId(0);
const P1: PaneId = PaneId(1);
const P2: PaneId = PaneId(2);
const P3: PaneId = PaneId(3);

fn new_state() -> WindowState {
    WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
}

fn folder(n: u8) -> Location {
    Location::Item {
        id: ItemId::new(vec![n]),
        name: format!("폴더 {n}"),
    }
}

/// 기본 보기 도착 (사용자 이동과 같은 경로).
fn arrive(state: &mut WindowState, pane: PaneId, location: &Location) -> Vec<Effect> {
    reduce(state, Command::LocationChanged(pane, location.clone()))
}

fn location_of(state: &WindowState, pane: PaneId) -> Location {
    state.pane(pane).expect("pane").location.clone()
}

fn residency(state: &WindowState, pane: PaneId) -> Residency {
    state.pane(pane).expect("pane").residency
}

// ---------- 레이아웃 전환 (BR-S-01 ~ 04, AC-17-1 · 17-2) ----------

/// BR-S-01 · 11: 처음 창 = 1분할. 4분할 = pane 2 ~ 4 를 활성 pane 위치 · 보기 모드로 만들고 다시 배치.
#[test]
fn four_panes_start_where_the_active_pane_is() {
    let mut state = new_state();
    assert_eq!(state.layout.kind, LayoutKind::One);
    let work = folder(1);
    arrive(&mut state, P0, &work);
    reduce(&mut state, Command::SetViewMode(P0, ViewMode::Details));
    let effects = reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    assert_eq!(state.panes.len(), 4);
    for pane in [P1, P2, P3] {
        assert!(effects.contains(&Effect::ShowPane(pane)), "{effects:?}");
        assert!(location_of(&state, pane).same_place(&work));
        assert_eq!(state.pane(pane).unwrap().view.mode, ViewMode::Details);
        assert!(!state.pane(pane).unwrap().history.can_go_back());
    }
    assert!(effects.contains(&Effect::Relayout));
    assert_eq!(state.active, P0);
}

/// BR-S-02 · 09 · 10, AC-17-2: 4 → 2 = pane 3 · 4 숨김 (상태 보존), 2 → 4 = 같은 위치 · 보기로 다시 보임.
#[test]
fn shrinking_parks_and_growing_restores_the_same_panes() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    arrive(&mut state, P2, &folder(3));
    reduce(&mut state, Command::SetViewMode(P3, ViewMode::Tiles));
    let shrink = reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    assert!(shrink.contains(&Effect::ParkPane(P2)));
    assert!(shrink.contains(&Effect::ParkPane(P3)));
    assert_eq!(residency(&state, P2), Residency::Parked);
    assert_eq!(residency(&state, P1), Residency::Live);
    let grow = reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    assert!(grow.contains(&Effect::ShowPane(P2)));
    assert!(grow.contains(&Effect::ShowPane(P3)));
    assert!(location_of(&state, P2).same_place(&folder(3)));
    assert_eq!(state.pane(P3).unwrap().view.mode, ViewMode::Tiles);
    assert_eq!(state.panes.len(), 4, "다시 늘려도 새로 만들지 않음");
}

/// BR-S-02: 숨김 = 해제가 먼저, 보이기는 활성 pane 다음 번호 순서. 같은 레이아웃 다시 = 변화 없음.
#[test]
fn park_comes_before_show_and_same_layout_is_ignored() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    reduce(
        &mut state,
        Command::ActivatePane {
            pane: P1,
            focus: false,
        },
    );
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoRows));
    let effects = reduce(&mut state, Command::SetLayout(LayoutKind::Three));
    let order: Vec<&Effect> = effects
        .iter()
        .filter(|e| matches!(e, Effect::ShowPane(_) | Effect::ParkPane(_)))
        .collect();
    assert_eq!(order, [&Effect::ShowPane(P2)]);
    assert!(reduce(&mut state, Command::SetLayout(LayoutKind::Three)).is_empty());
}

/// BR-S-03: 활성 pane 이 숨겨지면 활성 = pane 1 (트리 따라가기 · 포커스).
#[test]
fn hiding_the_active_pane_activates_pane_one() {
    let mut state = new_state();
    arrive(&mut state, P0, &folder(1));
    reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    arrive(&mut state, P3, &folder(4));
    reduce(
        &mut state,
        Command::ActivatePane {
            pane: P3,
            focus: false,
        },
    );
    let effects = reduce(&mut state, Command::SetLayout(LayoutKind::One));
    assert_eq!(state.active, P0);
    assert!(effects.contains(&Effect::FocusPane(P0)));
    assert!(effects.contains(&Effect::SyncTree(Some(folder(1)))));
}

/// BR-S-09: 숨김 = 그 pane 작업 취소 · 칼럼뷰 열 감시 해제.
#[test]
fn a_parked_column_pane_drops_its_watch_and_tasks() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    let entered = reduce(&mut state, Command::SetViewMode(P1, ViewMode::Column));
    assert!(
        entered
            .iter()
            .any(|e| matches!(e, Effect::SubmitTask(s) if matches!(s.key, TaskKey::Column(P1, _))))
    );
    let parked = reduce(&mut state, Command::SetLayout(LayoutKind::One));
    assert!(
        parked
            .iter()
            .any(|e| matches!(e, Effect::CancelTask(TaskKey::Column(P1, _)))),
        "{parked:?}"
    );
    assert!(
        parked
            .iter()
            .any(|e| matches!(e, Effect::WatchFolders(set) if set.is_empty())),
        "{parked:?}"
    );
    let revived = reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    assert!(
        revived
            .iter()
            .any(|e| matches!(e, Effect::SubmitTask(s) if matches!(s.key, TaskKey::Column(P1, _)))),
        "다시 보이면 열을 다시 열거: {revived:?}"
    );
}

/// BR-S-11: 활성 pane 이 칼럼뷰면 새 pane 도 칼럼뷰 (뿌리 = 같은 위치).
#[test]
fn a_new_pane_copies_the_column_view() {
    let mut state = new_state();
    reduce(&mut state, Command::SetViewMode(P0, ViewMode::Column));
    let effects = reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    assert!(state.pane(P1).unwrap().column.is_some());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SubmitTask(s) if matches!(s.key, TaskKey::Column(P1, _))))
    );
}

// ---------- 활성 pane (BR-S-12 ~ 15, AC-19-2 · 19-3 · 02-4) ----------

/// BR-S-12 · 13 · AC-02-4: 클릭 활성화 = 트리가 새 활성 pane 위치로, 포커스 효과 없음. 위치 · 기록 불변.
#[test]
fn activating_a_pane_moves_the_tree_only() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    arrive(&mut state, P1, &folder(2));
    let before = state.pane(P1).unwrap().history.clone();
    let effects = reduce(
        &mut state,
        Command::ActivatePane {
            pane: P1,
            focus: false,
        },
    );
    assert_eq!(state.active, P1);
    assert!(effects.contains(&Effect::SyncTree(Some(folder(2)))));
    assert!(!effects.iter().any(|e| matches!(e, Effect::FocusPane(_))));
    assert_eq!(state.pane(P1).unwrap().history, before);
}

/// BR-S-14: 숨긴 · 없는 pane 활성화 = 효과 없음, 키 활성화 = 포커스.
#[test]
fn only_visible_panes_can_be_activated() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoRows));
    assert!(
        reduce(
            &mut state,
            Command::ActivatePane {
                pane: P2,
                focus: true
            }
        )
        .is_empty()
    );
    assert_eq!(state.active, P0);
    let effects = reduce(
        &mut state,
        Command::ActivatePane {
            pane: P1,
            focus: true,
        },
    );
    assert!(effects.contains(&Effect::FocusPane(P1)));
}

/// BR-S-15: Ctrl+F6 순환 = 보이는 pane 번호 순서, 끝에서 처음으로. 1분할 = 효과 없음.
#[test]
fn cycling_wraps_around_visible_panes() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::CyclePane { reverse: false }).is_empty());
    reduce(&mut state, Command::SetLayout(LayoutKind::Three));
    let mut seen = Vec::new();
    for _ in 0..4 {
        reduce(&mut state, Command::CyclePane { reverse: false });
        seen.push(state.active);
    }
    assert_eq!(seen, [P1, P2, P0, P1]);
    reduce(&mut state, Command::CyclePane { reverse: true });
    assert_eq!(state.active, P0);
}

// ---------- pane 별 독립 상태 (AC-18-1 · 18-3 · 18-4 · 19-4) ----------

/// AC-18-3: pane 1 에서 이동 후 pane 2 에서 뒤로 = pane 2 기록만.
#[test]
fn back_uses_only_the_panes_own_history() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    arrive(&mut state, P0, &folder(1));
    arrive(&mut state, P0, &folder(2));
    arrive(&mut state, P1, &folder(7));
    let p0_before = state.pane(P0).unwrap().history.clone();
    reduce(&mut state, Command::GoBack(P1));
    assert_eq!(state.pane(P0).unwrap().history, p0_before);
    assert!(location_of(&state, P0).same_place(&folder(2)));
}

/// AC-18-4: pane 1 필터는 pane 1 에만.
#[test]
fn a_filter_stays_in_its_pane() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::TwoColumns));
    reduce(&mut state, Command::FilterChanged(P0, "abc".to_owned()));
    assert_eq!(state.pane(P0).unwrap().filter.text, "abc");
    assert!(state.pane(P1).unwrap().filter.text.is_empty());
}

/// AC-18-1: pane 별 보기 모드.
#[test]
fn view_modes_are_per_pane() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::Four));
    reduce(&mut state, Command::SetViewMode(P1, ViewMode::Tiles));
    reduce(&mut state, Command::SetViewMode(P2, ViewMode::Column));
    assert_ne!(state.pane(P0).unwrap().view.mode, ViewMode::Tiles);
    assert_eq!(state.pane(P1).unwrap().view.mode, ViewMode::Tiles);
    assert!(state.pane(P2).unwrap().column.is_some());
    assert!(state.pane(P3).unwrap().column.is_none());
}

/// BR-S-24: 새 창 = 지금 레이아웃 · 비율 전달.
#[test]
fn a_new_window_carries_the_layout() {
    let mut state = new_state();
    reduce(&mut state, Command::SetLayout(LayoutKind::Three));
    reduce(&mut state, Command::DragSplitter(Ratios { x: 0.3, y: 0.6 }));
    let effects = reduce(&mut state, Command::NewWindowRequested);
    let expected = LayoutModel {
        kind: LayoutKind::Three,
        ratios: Ratios { x: 0.3, y: 0.6 },
    };
    assert!(
        matches!(&effects[..], [Effect::LaunchNewWindow(_, layout)] if *layout == expected),
        "{effects:?}"
    );
}

// ---------- 경계 · 사각형 (BR-S-05 ~ 07) ----------

/// BR-S-06: 비율은 0 ~ 1 로 자르고 같은 값이면 다시 배치 없음. 두 번 클릭 = 0.5.
#[test]
fn ratios_are_clamped_and_reset() {
    let mut state = new_state();
    let effects = reduce(
        &mut state,
        Command::DragSplitter(Ratios { x: 1.7, y: -2.0 }),
    );
    assert_eq!(state.layout.ratios, Ratios { x: 1.0, y: 0.0 });
    assert_eq!(effects, [Effect::Relayout]);
    assert!(reduce(&mut state, Command::DragSplitter(Ratios { x: 1.0, y: 0.0 })).is_empty());
    reduce(&mut state, Command::ResetSplitter(Splitter::Vertical));
    assert_eq!(state.layout.ratios, Ratios { x: 0.5, y: 0.0 });
    reduce(&mut state, Command::ResetSplitter(Splitter::Cross));
    assert_eq!(state.layout.ratios, Ratios::default());
}

/// BR-S-01 · 07: 3분할 = 왼쪽 전체 높이 + 오른쪽 위아래, 사각형 넓이 + 간격 = 영역.
#[test]
fn three_panes_have_a_tall_left_pane() {
    let area = RectF::new(0.0, 0.0, 1000.0, 600.0);
    let model = LayoutModel {
        kind: LayoutKind::Three,
        ratios: Ratios::default(),
    };
    let rects = compute_rects(area, &model, SPLITTER_DIP);
    assert_eq!(rects.len(), 3);
    assert_eq!(rects[0].rect.height(), 600.0);
    assert_eq!(rects[1].rect.left, rects[2].rect.left);
    assert_eq!(rects[1].rect.top, 0.0);
    assert_eq!(rects[2].rect.bottom, 600.0);
    let horizontal = splitter_rects(area, &model, SPLITTER_DIP, 3.0)
        .into_iter()
        .find(|s| s.splitter == Splitter::Horizontal)
        .unwrap();
    assert!(
        horizontal.rect.left > rects[0].rect.right,
        "가로 경계는 오른쪽 열 안만"
    );
}

/// BR-S-06: 끌기는 양쪽이 최소 크기 이상인 범위로 자름, 영역이 작으면 0.5.
#[test]
fn dragging_keeps_the_minimum_size() {
    let area = RectF::new(0.0, 0.0, 1000.0, 800.0);
    let model = LayoutModel {
        kind: LayoutKind::Four,
        ratios: Ratios::default(),
    };
    let r = drag_ratio(Splitter::Cross, 5.0, 795.0, area, &model, SPLITTER_DIP);
    let rects = compute_rects(area, &LayoutModel { ratios: r, ..model }, SPLITTER_DIP);
    for s in &rects {
        assert!(s.rect.width() >= PANE_MIN_WIDTH - 1.0, "{s:?}");
        assert!(s.rect.height() >= PANE_MIN_HEIGHT - 1.0, "{s:?}");
    }
    let small = RectF::new(0.0, 0.0, 300.0, 200.0);
    let r = drag_ratio(Splitter::Vertical, 10.0, 0.0, small, &model, SPLITTER_DIP);
    assert_eq!(r.x, 0.5);
}

/// BR-S-24: `--layout` · `--ratios` 이름 왕복, 범위 밖 = 거부.
#[test]
fn layout_names_and_ratios_round_trip() {
    for kind in LayoutKind::ALL {
        assert_eq!(LayoutKind::from_name(kind.name()), Some(kind));
    }
    assert_eq!(LayoutKind::from_name("5"), None);
    assert_eq!(parse_ratios("0.25,0.75"), Some(Ratios { x: 0.25, y: 0.75 }));
    assert_eq!(parse_ratios("1.5,0.5"), None);
    assert_eq!(parse_ratios("x"), None);
}
