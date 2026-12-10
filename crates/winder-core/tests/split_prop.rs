//! U5 분할 속성 기반 시험 (business-logic-model P-01 ~ 05, AC-17-1 · 17-3 · 18-3 · 19-2, PBT-02 · 03).
//!
//! P-01 · 02 는 `compute_rects` 의 사각형 성질, P-03 ~ 05 는 임의 명령 순서를 실제 `reduce` 에 적용하며
//! 명령마다 불변 조건을 확인하는 상태 기반 시험이다.

mod common;

use proptest::prelude::*;
use winder_core::history::HistoryEntry;
use winder_core::layout::{
    LayoutKind, LayoutModel, PANE_MIN_HEIGHT, PANE_MIN_WIDTH, Ratios, RectF, SPLITTER_DIP,
    compute_rects,
};
use winder_core::state::{Command, DEFAULT_DPI, Residency, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;

fn layout_kind() -> BoxedStrategy<LayoutKind> {
    proptest::sample::select(LayoutKind::ALL.to_vec()).boxed()
}

fn ratios() -> BoxedStrategy<Ratios> {
    (0.0f32..=1.0, 0.0f32..=1.0)
        .prop_map(|(x, y)| Ratios { x, y })
        .boxed()
}

/// pane 영역 (창 최소 크기에서 큰 화면까지, 0 크기 포함).
fn area() -> BoxedStrategy<RectF> {
    (0.0f32..200.0, 0.0f32..200.0, 0.0f32..3000.0, 0.0f32..2000.0)
        .prop_map(|(l, t, w, h)| RectF::new(l, t, l + w.round(), t + h.round()))
        .boxed()
}

fn overlap(a: &RectF, b: &RectF) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn place(n: u8) -> Location {
    Location::Item {
        id: ItemId::new(vec![n]),
        name: format!("p{n}"),
    }
}

#[derive(Debug, Clone)]
enum Op {
    Layout(LayoutKind),
    Activate(u8),
    Cycle(bool),
    Arrive(u8, u8),
    Back(u8),
    Mode(u8, ViewMode),
    Filter(u8, String),
    Drag(Ratios),
}

fn op() -> BoxedStrategy<Op> {
    let mode = proptest::sample::select(vec![
        ViewMode::Details,
        ViewMode::List,
        ViewMode::Tiles,
        ViewMode::Content,
        ViewMode::Column,
    ]);
    prop_oneof![
        2 => layout_kind().prop_map(Op::Layout),
        1 => (0u8..4).prop_map(Op::Activate),
        1 => any::<bool>().prop_map(Op::Cycle),
        3 => (0u8..4, 0u8..6).prop_map(|(p, n)| Op::Arrive(p, n)),
        1 => (0u8..4).prop_map(Op::Back),
        1 => (0u8..4, mode).prop_map(|(p, m)| Op::Mode(p, m)),
        1 => (0u8..4, "[a-c]{0,2}").prop_map(|(p, f)| Op::Filter(p, f)),
        1 => ratios().prop_map(Op::Drag),
    ]
    .boxed()
}

/// pane 별 보존 상태 (P-03 · 04).
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    location: Location,
    mode: ViewMode,
    filter: String,
    back: Vec<HistoryEntry>,
    forward: Vec<HistoryEntry>,
}

fn kept(state: &WindowState, pane: PaneId) -> Option<Kept> {
    state.pane(pane).map(|p| Kept {
        location: p.location.clone(),
        mode: p.view.mode,
        filter: p.filter.text.clone(),
        back: p.history.back().cloned().collect(),
        forward: p.history.forward().cloned().collect(),
    })
}

/// 명령의 대상 pane (보이는 pane 만, 화면 계층은 숨긴 pane 에 명령을 보내지 않음).
fn target(state: &WindowState, op: &Op) -> Option<PaneId> {
    let n = match op {
        Op::Arrive(p, _) | Op::Back(p) | Op::Mode(p, _) | Op::Filter(p, _) => *p,
        _ => return None,
    };
    let pane = PaneId(n);
    (state.layout.kind.shows(pane) && state.pane(pane).is_some()).then_some(pane)
}

fn command(op: &Op, pane: Option<PaneId>) -> Option<Command> {
    Some(match op {
        Op::Layout(kind) => Command::SetLayout(*kind),
        Op::Activate(n) => Command::ActivatePane {
            pane: PaneId(*n),
            focus: false,
        },
        Op::Cycle(reverse) => Command::CyclePane { reverse: *reverse },
        Op::Drag(r) => Command::DragSplitter(*r),
        Op::Arrive(_, n) => Command::LocationChanged(pane?, place(*n)),
        Op::Back(_) => Command::GoBack(pane?),
        Op::Mode(_, m) => Command::SetViewMode(pane?, *m),
        Op::Filter(_, f) => Command::FilterChanged(pane?, f.clone()),
    })
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/split_prop.txt"))]

    /// P-01 (BR-S-07, AC-17-1): 보이는 pane 수만큼, 영역 안, 서로 겹치지 않음, 사각형 + 경계 띠 = 영역.
    #[test]
    fn rects_tile_the_area(area in area(), kind in layout_kind(), ratios in ratios()) {
        let model = LayoutModel { kind, ratios };
        let rects = compute_rects(area, &model, SPLITTER_DIP);
        prop_assert_eq!(rects.len(), kind.visible_count());
        for (i, s) in rects.iter().enumerate() {
            prop_assert_eq!(s.pane, PaneId(i as u8));
            prop_assert!(s.rect.left >= area.left && s.rect.right <= area.right, "{:?}", s);
            prop_assert!(s.rect.top >= area.top && s.rect.bottom <= area.bottom, "{:?}", s);
            for t in &rects[i + 1..] {
                prop_assert!(!overlap(&s.rect, &t.rect), "{:?} {:?}", s, t);
            }
        }
        let covered: f32 = rects.iter().map(|s| s.rect.width() * s.rect.height()).sum();
        let total = area.width() * area.height();
        let bands = SPLITTER_DIP * (area.width() + area.height());
        prop_assert!(covered <= total + 1.0);
        prop_assert!(covered + bands + 1.0 >= total, "covered {} total {}", covered, total);
    }

    /// P-02 (BR-S-06 · 07, AC-17-3): 영역이 최소 크기 합 이상이면 어떤 비율이든 모든 pane 이 최소 크기 이상.
    #[test]
    fn panes_keep_the_minimum_when_there_is_room(
        w in (2.0 * PANE_MIN_WIDTH + SPLITTER_DIP)..3000.0f32,
        h in (2.0 * PANE_MIN_HEIGHT + SPLITTER_DIP)..2000.0f32,
        kind in layout_kind(),
        ratios in ratios(),
    ) {
        let area = RectF::new(0.0, 0.0, w.ceil(), h.ceil());
        for s in compute_rects(area, &LayoutModel { kind, ratios }, SPLITTER_DIP) {
            prop_assert!(s.rect.width() >= PANE_MIN_WIDTH, "{:?}", s);
            prop_assert!(s.rect.height() >= PANE_MIN_HEIGHT, "{:?}", s);
        }
    }

    /// P-03 · 04 · 05 (BR-S-02 · 03 · 09 · 10 · 12, AC-17-2 · 18-3 · 19-2): 임의 명령 순서에서
    /// - 레이아웃 전환 · 활성화 · 비율 = 어느 pane 의 위치 · 보기 · 필터 · 기록도 바꾸지 않음 (P-03)
    /// - pane 명령 = 다른 pane 의 상태를 바꾸지 않음 (P-04)
    /// - 활성 pane = 항상 있고 보이는 pane, 보이는 pane = Live, 숨긴 pane = Parked (P-05)
    #[test]
    fn panes_stay_independent_and_the_active_pane_stays_visible(
        ops in proptest::collection::vec(op(), 1..60),
    ) {
        let mut state = WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI);
        for op in &ops {
            let pane = target(&state, op);
            let Some(cmd) = command(op, pane) else { continue };
            let before: Vec<(PaneId, Option<Kept>)> =
                state.panes.iter().map(|p| (p.id, kept(&state, p.id))).collect();
            reduce(&mut state, cmd);
            for (id, was) in &before {
                if Some(*id) == pane {
                    continue;
                }
                prop_assert_eq!(&kept(&state, *id), was, "{:?} 이 {:?} 를 바꿈", op, id);
            }
            prop_assert!(state.layout.kind.shows(state.active), "{:?}", state.active);
            prop_assert!(state.pane(state.active).is_some());
            for p in &state.panes {
                let expected = if state.layout.kind.shows(p.id) {
                    Residency::Live
                } else {
                    Residency::Parked
                };
                prop_assert_eq!(p.residency, expected, "{:?}", p.id);
            }
            for n in 0..state.layout.kind.visible_count() {
                prop_assert!(state.pane(PaneId(n as u8)).is_some(), "보이는 pane {} 없음", n);
            }
        }
    }
}
