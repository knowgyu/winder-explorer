//! 칼럼뷰 열 배치 시험 (U4 계획 Step C15, 예시 기반). 대상: AC-13-3 (가로 자동 스크롤) · AC-13-4 (열 너비),
//! BR-C-24 (너비 범위 · 끌기 · 맞춤) · BR-C-25 (맞춤 표본 64개) · BR-C-26 (`scroll_to_show`), 좌표 판정 · 손잡이.

use winder_core::column::{COLUMN_WIDTH_RANGE, ColumnRef, FIT_WIDTH_SAMPLE, PREVIEW_WIDTH_RANGE};
use winder_ui::column_layout::*;

fn span(left: i32, right: i32) -> Span {
    Span { left, right }
}

#[test]
fn strip_places_columns_then_preview() {
    let strip = strip(&[220, 300, 120], Some(320));
    assert_eq!(
        strip.columns,
        vec![span(0, 220), span(220, 520), span(520, 640)]
    );
    assert_eq!(strip.preview, Some(span(640, 960)));
    assert_eq!(strip.total(), 960);
    assert_eq!(strip.rightmost(), Some(span(640, 960)));
    let bare = column_layout_strip_without_preview();
    assert_eq!(bare.total(), 440);
    assert_eq!(bare.rightmost(), Some(span(220, 440)));
    assert_eq!(Strip::default().total(), 0);
}

fn column_layout_strip_without_preview() -> Strip {
    strip(&[220, 220], None)
}

#[test]
fn dip_and_pixels_round_trip() {
    assert_eq!(to_px(220, 96), 220);
    assert_eq!(to_px(220, 144), 330);
    assert_eq!(to_px(220, 192), 440);
    assert_eq!(to_dip(330, 144), 220);
    assert_eq!(to_dip(-5, 96), 0);
    for dpi in [96, 120, 144, 168, 192, 288] {
        for dip in [120, 220, 320, 1200] {
            assert_eq!(to_dip(to_px(dip, dpi), dpi), dip, "dpi {dpi} dip {dip}");
        }
    }
}

#[test]
fn widths_are_clamped_to_their_ranges() {
    assert_eq!(clamp_column_width(0), COLUMN_WIDTH_RANGE.0);
    assert_eq!(clamp_column_width(5000), COLUMN_WIDTH_RANGE.1);
    assert_eq!(clamp_column_width(300), 300);
    assert_eq!(clamp_preview_width(100), PREVIEW_WIDTH_RANGE.0);
    assert_eq!(clamp_width(ColumnRef::Index(3), 150), 150);
    assert_eq!(clamp_width(ColumnRef::Preview, 150), PREVIEW_WIDTH_RANGE.0);
}

#[test]
fn dragging_a_divider_changes_the_width_in_dip() {
    // 150 % (144 DPI): 오른쪽으로 60 픽셀 = 40 DIP.
    assert_eq!(dragged_width(ColumnRef::Index(0), 220, 60, 144), 260);
    assert_eq!(dragged_width(ColumnRef::Index(0), 220, -1000, 144), 120);
    assert_eq!(dragged_width(ColumnRef::Preview, 320, 10_000, 96), 1200);
    assert_eq!(dragged_width(ColumnRef::Preview, 320, -200, 96), 200);
}

#[test]
fn fit_width_adds_extras_and_clamps() {
    assert_eq!(fit_width(150.2, 60, 96), 211);
    assert_eq!(fit_width(10.0, 20, 96), 120);
    assert_eq!(fit_width(5000.0, 60, 96), 1200);
    assert_eq!(fit_width(f32::NAN, 60, 96), 120);
    assert_eq!(fit_width(300.0, 90, 192), 195);
}

#[test]
fn fit_sample_takes_the_longest_names() {
    let names: Vec<String> = (0..1000).map(|i| "a".repeat(i % 200 + 1)).collect();
    let sample = fit_sample(names.iter().map(String::as_str));
    assert_eq!(sample.len(), FIT_WIDTH_SAMPLE);
    let shortest = sample.iter().map(|&i| names[i].len()).min().unwrap();
    let longer_outside = names
        .iter()
        .enumerate()
        .filter(|(i, _)| !sample.contains(i))
        .any(|(_, n)| n.len() > shortest);
    assert!(!longer_outside, "표본 밖에 더 긴 이름이 있음");
    // 64개 이하 = 전부. 한글은 UTF-16 단위로 센다.
    let few = ["가나다", "ab"];
    let mut all = fit_sample(few);
    all.sort_unstable();
    assert_eq!(all, vec![0, 1]);
    assert!(fit_sample(std::iter::empty::<&str>()).is_empty());
}

#[test]
fn scroll_to_show_moves_minimally() {
    // 열 4개 x 220, 보이는 폭 500.
    let strip = strip(&[220, 220, 220, 220], None);
    let total = strip.total();
    // 이미 보이면 그대로.
    assert_eq!(scroll_to_show(0, 500, total, strip.columns[1]), 0);
    // 오른쪽 넘침 = 오른쪽 끝 맞춤.
    assert_eq!(scroll_to_show(0, 500, total, strip.columns[2]), 660 - 500);
    // 왼쪽 넘침 = 왼쪽 끝 맞춤.
    assert_eq!(scroll_to_show(380, 500, total, strip.columns[0]), 0);
    assert_eq!(scroll_to_show(380, 500, total, strip.columns[1]), 220);
    // 마지막 열 = 최대 스크롤.
    assert_eq!(scroll_to_show(0, 500, total, strip.columns[3]), 880 - 500);
}

#[test]
fn scroll_to_show_edge_cases() {
    // 합계 < 폭 = 왼쪽 정렬 (BR-C-26).
    assert_eq!(scroll_to_show(100, 1000, 440, span(220, 440)), 0);
    // 대상이 폭보다 넓으면 왼쪽 끝.
    assert_eq!(scroll_to_show(0, 300, 2000, span(500, 1100)), 500);
    // 범위 밖 시작 위치도 맞춤.
    assert_eq!(scroll_to_show(9999, 500, 880, span(0, 220)), 0);
    assert_eq!(scroll_to_show(-50, 500, 880, span(0, 220)), 0);
    assert_eq!(clamp_scroll(9999, 880, 500), 380);
    assert_eq!(max_scroll(100, 500), 0);
}

#[test]
fn visible_columns_follow_the_scroll() {
    let strip = strip(&[220, 220, 220, 220], Some(320));
    assert_eq!(strip.visible_columns(0, 500), 0..3);
    assert_eq!(strip.visible_columns(220, 220), 1..2);
    assert_eq!(strip.visible_columns(230, 220), 1..3);
    assert_eq!(strip.visible_columns(880, 300), 4..4);
    assert_eq!(Strip::default().visible_columns(0, 500), 0..0);
}

#[test]
fn hit_test_finds_dividers_columns_and_preview() {
    let strip = strip(&[220, 220], Some(320));
    assert_eq!(hit_test(&strip, 0, 10, 4), StripHit::Column(0));
    assert_eq!(
        hit_test(&strip, 0, 218, 4),
        StripHit::Divider(ColumnRef::Index(0))
    );
    assert_eq!(
        hit_test(&strip, 0, 223, 4),
        StripHit::Divider(ColumnRef::Index(0))
    );
    assert_eq!(hit_test(&strip, 0, 300, 4), StripHit::Column(1));
    assert_eq!(hit_test(&strip, 0, 500, 4), StripHit::Preview);
    assert_eq!(
        hit_test(&strip, 0, 760, 4),
        StripHit::Divider(ColumnRef::Preview)
    );
    assert_eq!(hit_test(&strip, 0, 900, 4), StripHit::Empty);
    // 가로 스크롤 반영: 창 x 10 = 내용 x 230.
    assert_eq!(hit_test(&strip, 220, 10, 4), StripHit::Column(1));
    // 잡기 폭 0 = 경계 무시.
    assert_eq!(hit_test(&strip, 0, 219, 0), StripHit::Column(0));
}

#[test]
fn thumb_reflects_scroll_position() {
    assert_eq!(thumb(0, 500, 400, 24), None);
    let (length, top) = thumb(0, 500, 5000, 24).unwrap();
    assert_eq!((length, top), (50, 0));
    let (length, top) = thumb(4500, 500, 5000, 24).unwrap();
    assert_eq!(top + length, 500);
    // 1만 행: 최소 길이.
    let (length, _) = thumb(0, 500, 240_000, 24).unwrap();
    assert_eq!(length, 24);
    // 손잡이 → 스크롤 왕복.
    assert_eq!(scroll_from_thumb(0, 50, 500, 5000), 0);
    assert_eq!(scroll_from_thumb(450, 50, 500, 5000), 4500);
    assert_eq!(scroll_from_thumb(9999, 50, 500, 5000), 4500);
}
