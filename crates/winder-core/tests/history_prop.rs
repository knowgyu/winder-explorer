//! 이동 기록 속성 기반 테스트 (U2 N9, business-logic-model 17절 P-02 · P-03 · P-04, AC-01-4, PBT-02 · 03,
//! PBT-06 권고).
//!
//! P-03 은 상태 기반: 임의 순서의 이동 명령을 실제 `reduce` 와 단순 모델 (항목 목록 + 현재 인덱스, 도착
//! 때만 변경) 에 함께 적용하고 명령마다 `back` · `forward` 를 비교한다.

mod common;

use common::HistoryOp;
use proptest::prelude::*;
use winder_core::AppError;
use winder_core::history::{HISTORY_LIMIT, History, HistoryEntry};
use winder_core::state::{Command, DEFAULT_DPI, Effect, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::ThemeInfo;

const P0: PaneId = PaneId(0);
const PLACES: u8 = 5;

fn place(n: u8) -> Location {
    let segments = [common::shitem(b"P"), common::shitem(&[n])];
    Location::Item {
        id: ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap(),
        name: format!("p{n}"),
    }
}

fn number(entry: &HistoryEntry) -> u8 {
    match entry {
        HistoryEntry::Place(Location::Item { id, .. }) => id.last_segment().unwrap()[2],
        other => panic!("{other:?}"),
    }
}

fn navigations(effects: &[Effect]) -> Vec<Location> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Navigate(_, location) => Some(location.clone()),
            _ => None,
        })
        .collect()
}

fn arrive(state: &mut WindowState, location: &Location) {
    reduce(state, Command::NavigationPending(P0));
    reduce(state, Command::LocationChanged(P0, location.clone()));
}

/// 기록 단순 모델: 지나온 위치 목록과 현재 인덱스.
#[derive(Debug, Clone)]
struct Model {
    entries: Vec<u8>,
    index: usize,
}

impl Model {
    fn current(&self) -> u8 {
        self.entries[self.index]
    }

    fn arrive(&mut self, n: u8) {
        if n == self.current() {
            return;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(n);
        self.index += 1;
        if self.index > HISTORY_LIMIT {
            self.entries.remove(0);
            self.index -= 1;
        }
    }

    fn target(&self, n: i32) -> Option<usize> {
        let target = self.index as i64 + i64::from(n);
        (0..self.entries.len() as i64)
            .contains(&target)
            .then_some(target as usize)
    }

    fn back(&self) -> Vec<u8> {
        self.entries[..self.index].to_vec()
    }

    /// 앞으로 목록 (먼 것부터 = `History::forward` 순서).
    fn forward(&self) -> Vec<u8> {
        self.entries[self.index + 1..]
            .iter()
            .rev()
            .copied()
            .collect()
    }
}

/// 명령 1개를 `reduce` 와 모델에 적용.
fn apply(state: &mut WindowState, model: &mut Model, op: HistoryOp) {
    match op {
        HistoryOp::RequestArrive(n) => {
            let effects = reduce(state, Command::NavigateRequested(P0, place(n)));
            if !navigations(&effects).is_empty() {
                arrive(state, &place(n));
            }
            model.arrive(n);
        }
        HistoryOp::ViewArrive(n) => {
            arrive(state, &place(n));
            model.arrive(n);
        }
        HistoryOp::RequestFail(n) | HistoryOp::RequestCancel(n) => {
            let effects = reduce(state, Command::NavigateRequested(P0, place(n)));
            if !navigations(&effects).is_empty() {
                reduce(state, Command::NavigationPending(P0));
                let error = if matches!(op, HistoryOp::RequestFail(_)) {
                    AppError::io("x")
                } else {
                    AppError::cancelled()
                };
                reduce(state, Command::NavigationFailed(P0, error));
            }
        }
        HistoryOp::Jump(n) => {
            let effects = reduce(state, Command::HistoryJump(P0, n));
            match model.target(n) {
                Some(target) => {
                    let expected = model.entries[target];
                    assert_eq!(navigations(&effects), [place(expected)]);
                    arrive(state, &place(expected));
                    model.index = target;
                }
                None => assert!(effects.is_empty(), "{effects:?}"),
            }
        }
        HistoryOp::JumpInterrupted(n, other) => {
            let effects = reduce(state, Command::HistoryJump(P0, n));
            if !navigations(&effects).is_empty() {
                reduce(state, Command::NavigationPending(P0));
            }
            let effects = reduce(state, Command::NavigateRequested(P0, place(other)));
            if !navigations(&effects).is_empty() {
                arrive(state, &place(other));
            }
            model.arrive(other);
        }
        HistoryOp::SameArrive => {
            let here = place(model.current());
            arrive(state, &here);
        }
    }
}

fn observed(state: &WindowState) -> (Vec<u8>, Vec<u8>) {
    let history = &state.panes[0].history;
    (
        history.back().map(number).collect(),
        history.forward().map(number).collect(),
    )
}

fn history_ops() -> BoxedStrategy<Vec<HistoryOp>> {
    prop::collection::vec(common::history_op(PLACES), 0..160).boxed()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/history_prop.txt"))]

    /// P-02 (BR-N-13, PBT-02 왕복): 임의 기록에서 `jump(-k)` 뒤 `jump(+k)` = 원래 기록 · 현재 위치.
    #[test]
    fn jumping_back_and_forward_returns_to_the_same_history(
        pushes in prop::collection::vec(0u8..PLACES, 1..40),
        current in 0u8..PLACES,
        k in 1usize..40,
    ) {
        let mut history = History::new();
        for n in pushes {
            history.push(HistoryEntry::Place(place(n)));
        }
        let k = k.min(history.back().len());
        let original = history.clone();
        let here = HistoryEntry::Place(place(current));
        let steps = i32::try_from(k).unwrap();
        let target = history.jump(-steps, here.clone()).unwrap();
        let back_home = history.jump(steps, target).unwrap();
        prop_assert_eq!(back_home, here);
        prop_assert_eq!(history, original);
    }

    /// P-03 (BR-N-11 ~ 13, 상태 기반 오라클): `reduce` 수준 기록 = 단순 모델 (도착 때만 변경), 항상
    /// `back` ≤ 100, 일반 도착 뒤 `forward` 비어 있음.
    #[test]
    fn the_history_follows_the_simple_model(ops in history_ops()) {
        let mut state = WindowState::new(place(0), ThemeInfo::default(), DEFAULT_DPI);
        let mut model = Model { entries: vec![0], index: 0 };
        for op in ops {
            let before = model.current();
            apply(&mut state, &mut model, op);
            let (back, forward) = observed(&state);
            prop_assert_eq!(&back, &model.back(), "{:?}", op);
            prop_assert_eq!(&forward, &model.forward(), "{:?}", op);
            prop_assert!(back.len() <= HISTORY_LIMIT);
            prop_assert!(state.panes[0].location.same_place(&place(model.current())));
            if let HistoryOp::RequestArrive(n) | HistoryOp::ViewArrive(n) = op
                && n != before
            {
                prop_assert!(forward.is_empty(), "{:?}", op);
            }
        }
    }

    /// P-04 (BR-N-12): 임의 기록 상태에서 같은 위치 도착 · 이동 실패 · 취소는 `back` · `forward` 를 바꾸지
    /// 않는다.
    #[test]
    fn same_place_arrivals_failures_and_cancels_keep_the_history(
        ops in history_ops(),
        last in prop_oneof![
            Just(HistoryOp::SameArrive),
            (0u8..PLACES).prop_map(HistoryOp::RequestFail),
            (0u8..PLACES).prop_map(HistoryOp::RequestCancel),
        ],
    ) {
        let mut state = WindowState::new(place(0), ThemeInfo::default(), DEFAULT_DPI);
        let mut model = Model { entries: vec![0], index: 0 };
        for op in ops {
            apply(&mut state, &mut model, op);
        }
        let before = state.panes[0].history.clone();
        apply(&mut state, &mut model, last);
        prop_assert_eq!(&state.panes[0].history, &before);
    }
}
