//! 칼럼뷰 열 배치 속성 시험 (U4 계획 Step C15, 속성 P-09, PBT-03): 임의 조절 순서 뒤 모든 너비 ∈ 범위, Shift
//! 조절 뒤 모든 열 너비 같음 (core `reduce` `ColumnResize`), `scroll_to_show` 결과 x 는 0 ≤ x ≤ max(0, 합계 - 폭),
//! 대상 열 폭 ≤ 보이는 폭이면 대상 열 전체가 보임, 합계 ≤ 폭이면 x = 0.

use proptest::prelude::*;
use winder_core::column::{
    COLUMN_WIDTH_RANGE, Column, ColumnModel, ColumnRef, PREVIEW_WIDTH_RANGE,
};
use winder_core::state::{Command, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;
use winder_ui::column_layout::{Span, dragged_width, scroll_to_show, strip, to_px};

/// 열 `count` 개가 열린 칼럼뷰 pane 0 상태.
fn column_state(count: usize) -> WindowState {
    let root = Location::Item {
        id: ItemId::desktop(),
        name: "root".to_owned(),
    };
    let mut state = WindowState::new(root.clone(), ThemeInfo::default(), 96);
    let pane = &mut state.panes[0];
    pane.view.mode = ViewMode::Column;
    let mut model = ColumnModel::new(root.clone());
    for _ in 0..count {
        let id = model.issue_id();
        let width = model.default_width;
        model.columns.push(Column::new(id, root.clone(), width));
    }
    pane.column = Some(model);
    state
}

#[derive(Debug, Clone)]
enum Resize {
    Column {
        index: usize,
        width: u32,
        all: bool,
    },
    Preview {
        width: u32,
    },
    Drag {
        index: usize,
        start: u32,
        delta: i32,
        dpi: u32,
    },
}

fn resize() -> impl Strategy<Value = Resize> {
    prop_oneof![
        (0usize..8, 0u32..3000, any::<bool>()).prop_map(|(index, width, all)| Resize::Column {
            index,
            width,
            all
        }),
        (0u32..3000).prop_map(|width| Resize::Preview { width }),
        (
            0usize..8,
            0u32..3000,
            -5000i32..5000,
            prop_oneof![Just(96u32), Just(144), Just(192)]
        )
            .prop_map(|(index, start, delta, dpi)| Resize::Drag {
                index,
                start,
                delta,
                dpi
            }),
    ]
}

proptest! {
    /// P-09 (1) · (2): 임의 조절 순서 뒤 모든 너비 ∈ 범위, Shift (`all`) 조절 직후 모든 열 너비 = 기본 너비.
    #[test]
    fn widths_stay_in_range(count in 1usize..6, steps in prop::collection::vec(resize(), 1..24)) {
        let mut state = column_state(count);
        for step in steps {
            let (command, all) = match step {
                Resize::Column { index, width, all } => (Command::ColumnResize {
                    pane: PaneId(0), column: ColumnRef::Index(index % count), width, all,
                }, all),
                Resize::Preview { width } => (Command::ColumnResize {
                    pane: PaneId(0), column: ColumnRef::Preview, width, all: false,
                }, false),
                Resize::Drag { index, start, delta, dpi } => {
                    let target = ColumnRef::Index(index % count);
                    let width = dragged_width(target, start, delta, dpi);
                    prop_assert!((COLUMN_WIDTH_RANGE.0..=COLUMN_WIDTH_RANGE.1).contains(&width));
                    (Command::ColumnResize { pane: PaneId(0), column: target, width, all: false }, false)
                }
            };
            let _ = reduce(&mut state, command);
            let model = state.panes[0].column.as_ref().unwrap();
            for column in &model.columns {
                prop_assert!((COLUMN_WIDTH_RANGE.0..=COLUMN_WIDTH_RANGE.1).contains(&column.width));
            }
            prop_assert!((COLUMN_WIDTH_RANGE.0..=COLUMN_WIDTH_RANGE.1).contains(&model.default_width));
            prop_assert!((PREVIEW_WIDTH_RANGE.0..=PREVIEW_WIDTH_RANGE.1).contains(&model.preview_width));
            if all {
                prop_assert!(model.columns.iter().all(|c| c.width == model.default_width));
            }
        }
    }

    /// P-09 (3) · (4) · (5): `scroll_to_show` 범위 · 대상 열 보임 · 합계 ≤ 폭 = 0.
    #[test]
    fn scroll_to_show_keeps_the_target_visible(
        widths in prop::collection::vec(120u32..1200, 1..12),
        preview in prop::option::of(200u32..1200),
        viewport in 1i32..4000,
        start in -5000i32..20_000,
        pick in any::<prop::sample::Index>(),
        dpi in prop_oneof![Just(96u32), Just(120), Just(144), Just(192)],
    ) {
        let px: Vec<i32> = widths.iter().map(|w| to_px(*w, dpi)).collect();
        let strip = strip(&px, preview.map(|w| to_px(w, dpi)));
        let total = strip.total();
        let mut targets: Vec<Span> = strip.columns.clone();
        targets.extend(strip.preview);
        let target = targets[pick.index(targets.len())];
        let x = scroll_to_show(start, viewport, total, target);
        prop_assert!(x >= 0);
        prop_assert!(x <= (total - viewport).max(0));
        if target.width() <= viewport {
            prop_assert!(target.left >= x && target.right <= x + viewport, "x {x} target {target:?}");
        } else {
            prop_assert_eq!(x, target.left.min((total - viewport).max(0)));
        }
        if total <= viewport {
            prop_assert_eq!(x, 0);
        }
    }
}
