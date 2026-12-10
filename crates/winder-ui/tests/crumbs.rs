//! 주소창 breadcrumb 폭 맞춤 시험 (계획 Step N22). 대상: BR-N-07 (폭이 모자라면 앞 구간부터 `«` 로 접고 마지막
//! 구간은 항상 표시), AC-01-1, 클릭 판정 (이름 = 이동, `>` = 하위 폴더 메뉴, 빈 곳 = 편집 시작, BR-N-08 · 10).
//! U3 (O17): 드롭 구간 판별 (이름 · `>` = 그 구간, `«` · 빈 곳 = 없음, BR-O-32) · 구간 가운데 좌표 (측정).

use winder_ui::crumbs::{
    CrumbHit, CrumbLayout, Span, drop_slot, hit_test, layout_crumbs, slot_center,
};

const CHEVRON: i32 = 16;
const OVERFLOW: i32 = 24;

/// 보이는 자리는 `[0, available]` 안, 왼쪽부터 겹치지 않게 이어지고, 구간 번호가 끝까지 연속.
fn assert_well_formed(layout: &CrumbLayout, count: usize, available: i32) {
    let mut x = 0;
    if let Some(overflow) = layout.overflow {
        assert_eq!(overflow.left, 0);
        x = overflow.right;
    }
    assert_eq!(layout.overflow.is_some(), layout.hidden > 0, "{layout:?}");
    let indices: Vec<usize> = layout.crumbs.iter().map(|c| c.index).collect();
    let expected: Vec<usize> = (layout.hidden..count).collect();
    assert_eq!(indices, expected, "{layout:?}");
    for slot in &layout.crumbs {
        for span in [slot.label, slot.chevron] {
            assert!(span.left >= x, "{layout:?}");
            assert!(span.width() >= 0, "{layout:?}");
            assert!(span.right <= available.max(0), "{layout:?}");
            x = span.right;
        }
    }
}

#[test]
fn everything_fits_when_wide_enough() {
    let widths = [60, 80, 40];
    let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, 1000);
    assert_eq!(layout.hidden, 0);
    assert_eq!(layout.overflow, None);
    assert_eq!(layout.crumbs.len(), 3);
    assert_eq!(layout.crumbs[0].label, Span { left: 0, right: 60 });
    assert_eq!(
        layout.crumbs[0].chevron,
        Span {
            left: 60,
            right: 76
        }
    );
    assert_eq!(layout.crumbs[2].label.width(), 40);
    assert_well_formed(&layout, widths.len(), 1000);

    // 정확히 맞는 폭 (경계) 도 접지 않는다.
    let exact = widths.iter().map(|w| w + CHEVRON).sum();
    assert_eq!(layout_crumbs(&widths, CHEVRON, OVERFLOW, exact).hidden, 0);
    assert_eq!(
        layout_crumbs(&widths, CHEVRON, OVERFLOW, exact - 1).hidden,
        1
    );
}

/// AC-01-1: 폭이 줄면 앞 구간부터 접히고 마지막 구간은 항상 보인다.
#[test]
fn leading_crumbs_fold_first_and_the_last_always_shows() {
    let widths = [50, 70, 90, 60, 120];
    let mut previous_hidden = 0;
    for available in (0..=600).rev().step_by(7) {
        let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, available);
        assert_well_formed(&layout, widths.len(), available);
        let last = layout.crumbs.last().expect("마지막 구간");
        assert_eq!(last.index, widths.len() - 1, "{available}: {layout:?}");
        assert!(
            layout.hidden >= previous_hidden,
            "폭이 줄면 접힌 수가 줄지 않음"
        );
        previous_hidden = layout.hidden;
    }
}

/// 마지막 구간만으로도 모자라면 이름 폭을 줄인다 (그리는 쪽이 말줄임), 음수 폭 없음.
#[test]
fn the_last_label_shrinks_in_a_tiny_bar() {
    let widths = [50, 300];
    let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, 120);
    assert_eq!(layout.hidden, 1);
    assert_eq!(layout.overflow, Some(Span { left: 0, right: 24 }));
    let last = layout.crumbs[0];
    assert_eq!(last.index, 1);
    assert_eq!(
        last.label,
        Span {
            left: 24,
            right: 104
        }
    );
    assert_eq!(
        last.chevron,
        Span {
            left: 104,
            right: 120
        }
    );

    for available in [-10, 0, 1, 10, 30] {
        let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, available);
        assert_well_formed(&layout, widths.len(), available);
    }
}

#[test]
fn empty_and_single_crumb_inputs() {
    assert_eq!(
        layout_crumbs(&[], CHEVRON, OVERFLOW, 500),
        CrumbLayout::default()
    );
    let one = layout_crumbs(&[80], CHEVRON, OVERFLOW, 500);
    assert_eq!(one.hidden, 0);
    assert_eq!(one.crumbs.len(), 1);
    // 구간 1개는 접을 것이 없다 (폭이 모자라도 `«` 없음).
    let narrow = layout_crumbs(&[80], CHEVRON, OVERFLOW, 40);
    assert_eq!(narrow.hidden, 0);
    assert_eq!(narrow.overflow, None);
    assert_eq!(narrow.crumbs[0].label.width(), 24);
    // 음수 폭 입력은 0 으로 본다.
    let negative = layout_crumbs(&[-5, 10], CHEVRON, OVERFLOW, 500);
    assert_eq!(negative.crumbs[0].label.width(), 0);
}

/// 클릭 판정: `«` · 구간 이름 · `>` · 빈 곳.
#[test]
fn hits_map_to_menu_navigation_and_edit() {
    let widths = [50, 70, 90, 60];
    let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, 200);
    assert!(layout.hidden > 0);
    assert_eq!(hit_test(&layout, 0), CrumbHit::Overflow);
    let first = layout.crumbs[0];
    assert_eq!(
        hit_test(&layout, first.label.left),
        CrumbHit::Crumb(first.index)
    );
    assert_eq!(
        hit_test(&layout, first.chevron.left),
        CrumbHit::Chevron(first.index)
    );
    let end = layout.crumbs.last().expect("구간").chevron.right;
    assert_eq!(hit_test(&layout, end), CrumbHit::Empty);
    assert_eq!(hit_test(&layout, -1), CrumbHit::Empty);

    let wide = layout_crumbs(&widths, CHEVRON, OVERFLOW, 1000);
    assert_eq!(hit_test(&wide, 0), CrumbHit::Crumb(0));
    assert_eq!(hit_test(&wide, 999), CrumbHit::Empty);
}

/// U3 BR-O-32: 드롭은 구간 이름 · `>` 자리 모두 그 구간 폴더, `«` · 빈 곳 = 대상 없음.
#[test]
fn drop_slots_cover_label_and_chevron() {
    let widths = [60, 80, 40];
    let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, 1000);
    assert_eq!(drop_slot(&layout, 0), Some(0));
    assert_eq!(drop_slot(&layout, 59), Some(0));
    assert_eq!(drop_slot(&layout, 60), Some(0), "첫 구간의 >");
    assert_eq!(drop_slot(&layout, 76), Some(1));
    assert_eq!(drop_slot(&layout, 76 + 80 + CHEVRON), Some(2));
    assert_eq!(drop_slot(&layout, 999), None, "빈 곳");
    assert_eq!(drop_slot(&layout, -1), None);

    let folded = layout_crumbs(&widths, CHEVRON, OVERFLOW, 100);
    assert!(folded.hidden > 0);
    assert_eq!(drop_slot(&folded, 0), None, "«");
    let last = folded.crumbs.last().unwrap();
    assert_eq!(drop_slot(&folded, last.label.left), Some(2));
    assert_eq!(drop_slot(&CrumbLayout::default(), 10), None);
}

/// 구간 가운데 x = 이름 + `>` 자리의 가운데, 그 x 의 드롭 판별 = 같은 구간. 접힌 구간 = 없음.
#[test]
fn slot_centers_hit_their_own_crumb() {
    let widths = [60, 80, 40];
    let layout = layout_crumbs(&widths, CHEVRON, OVERFLOW, 1000);
    assert_eq!(slot_center(&layout, 0), Some((60 + CHEVRON) / 2));
    for slot in &layout.crumbs {
        let x = slot_center(&layout, slot.index).unwrap();
        assert_eq!(drop_slot(&layout, x), Some(slot.index));
    }
    assert_eq!(slot_center(&layout, 3), None);
    let folded = layout_crumbs(&widths, CHEVRON, OVERFLOW, 100);
    assert_eq!(slot_center(&folded, 0), None);
    let last = folded.crumbs.last().unwrap().index;
    assert_eq!(
        drop_slot(&folded, slot_center(&folded, last).unwrap()),
        Some(last)
    );
}
