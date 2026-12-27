//! 가상화 행 계산 순수 함수 시험 (M19). 대상: BR-F-71 (보이는 행만), LC-09 (텍스트 배치 보이는 행 ± 1화면),
//! NFR 5절 키보드 조작 (방향키 · Home · End · PageUp · PageDown), BR-F-73 · frontend-components 4절 (금지 문자
//! 안내), NFR-02 (1만 항목 넘침 없음).

use winder_ui::rows::{
    NavKey, ROW_HEIGHT_DIP, clamp_scroll, content_height, max_scroll, move_selection, page_rows,
    retained_rows, row_at, scroll_to_show, visible_rows, wheel_scroll,
};

const ROW: i32 = 24;

/// BR-F-71: 스크롤 위치 · 보이는 높이로 그릴 행 범위 (일부만 보이는 행 포함).
#[test]
fn visible_rows_cover_partial_rows() {
    assert_eq!(visible_rows(0, 240, ROW, 1000), 0..10);
    assert_eq!(visible_rows(0, 250, ROW, 1000), 0..11);
    assert_eq!(visible_rows(12, 240, ROW, 1000), 0..11);
    assert_eq!(visible_rows(24, 240, ROW, 1000), 1..11);
    assert_eq!(visible_rows(23_976, 240, ROW, 1000), 999..1000);
    assert_eq!(visible_rows(0, 240, ROW, 3), 0..3);
}

/// 항목 없음 · 높이 없음 · 행 높이 0 · 음수 스크롤 · 끝 너머 스크롤.
#[test]
fn visible_rows_edge_cases() {
    assert_eq!(visible_rows(0, 240, ROW, 0), 0..0);
    assert_eq!(visible_rows(0, 0, ROW, 10), 0..0);
    assert_eq!(visible_rows(0, -5, ROW, 10), 0..0);
    assert_eq!(visible_rows(0, 240, 0, 10), 0..0);
    assert_eq!(visible_rows(-100, 48, ROW, 10), 0..2);
    let beyond = visible_rows(1_000_000, 240, ROW, 10);
    assert!(beyond.is_empty(), "{beyond:?}");
}

/// NFR-02 · TV-05: 1만 항목 끝까지 스크롤해도 행 범위가 항목 수 안이고 넘침 없음 (1백만 행도).
#[test]
fn ten_thousand_rows_scroll_to_the_end() {
    let count = 10_000;
    let viewport = 700;
    let bottom = max_scroll(count, ROW, viewport);
    assert_eq!(bottom, 10_000 * ROW - viewport);
    let visible = visible_rows(bottom, viewport, ROW, count);
    assert_eq!(visible.end, count);
    assert!(visible.len() <= (viewport / ROW) as usize + 1);
    for scroll in (0..=bottom).step_by(997) {
        let range = visible_rows(scroll, viewport, ROW, count);
        assert!(
            range.end <= count && range.start <= range.end,
            "{scroll}: {range:?}"
        );
        assert!(range.len() <= (viewport / ROW) as usize + 2);
    }
    let huge = 1_000_000usize;
    assert_eq!(content_height(huge, ROW), 24_000_000);
    assert_eq!(content_height(usize::MAX, ROW), i32::MAX);
    assert!(visible_rows(i32::MAX, viewport, ROW, huge).end <= huge);
}

/// LC-09: 텍스트 배치는 보이는 행 + 위아래 1화면.
#[test]
fn retained_rows_keep_one_screen_around() {
    assert_eq!(retained_rows(&(100..110), 1000), 90..120);
    assert_eq!(retained_rows(&(0..10), 1000), 0..20);
    assert_eq!(retained_rows(&(995..1000), 1000), 990..1000);
    assert_eq!(retained_rows(&(0..0), 0), 0..0);
    assert_eq!(retained_rows(&(5..5), 10), 4..6);
}

/// 스크롤 범위 맞추기: 0 ~ 끝 (내용이 짧으면 0).
#[test]
fn scroll_is_clamped_to_the_content() {
    assert_eq!(max_scroll(5, ROW, 240), 0);
    assert_eq!(max_scroll(100, ROW, 240), 2160);
    assert_eq!(clamp_scroll(-50, 100, ROW, 240), 0);
    assert_eq!(clamp_scroll(5000, 100, ROW, 240), 2160);
    assert_eq!(clamp_scroll(1000, 100, ROW, 240), 1000);
    assert_eq!(clamp_scroll(1000, 0, ROW, 240), 0);
}

/// 선택 행이 다 보이도록 스크롤 (이미 보이면 그대로).
#[test]
fn scroll_to_show_moves_only_when_needed() {
    // 보이는 범위 = 픽셀 240 ~ 480 (행 10 ~ 19).
    assert_eq!(scroll_to_show(240, 12, ROW, 240), 240);
    assert_eq!(scroll_to_show(240, 5, ROW, 240), 120);
    assert_eq!(scroll_to_show(240, 20, ROW, 240), 264);
    assert_eq!(scroll_to_show(250, 10, ROW, 240), 240);
    assert_eq!(scroll_to_show(0, 0, ROW, 240), 0);
}

/// 마우스 · 클릭 위치의 행 (빈 곳 = 없음).
#[test]
fn row_at_maps_pixels_to_rows() {
    assert_eq!(row_at(0, 0, ROW, 10), Some(0));
    assert_eq!(row_at(23, 0, ROW, 10), Some(0));
    assert_eq!(row_at(24, 0, ROW, 10), Some(1));
    assert_eq!(row_at(10, 48, ROW, 10), Some(2));
    assert_eq!(row_at(240, 0, ROW, 10), None);
    assert_eq!(row_at(-1, 0, ROW, 10), None);
    assert_eq!(row_at(5, 0, 0, 10), None);
}

/// PageUp · PageDown 이동 폭 = 다 보이는 행 수 (최소 1).
#[test]
fn page_rows_is_at_least_one() {
    assert_eq!(page_rows(240, ROW), 10);
    assert_eq!(page_rows(250, ROW), 10);
    assert_eq!(page_rows(10, ROW), 1);
    assert_eq!(page_rows(0, ROW), 1);
    assert_eq!(page_rows(240, 0), 1);
}

/// NFR 5절 키보드: 선택 없음에서 시작, 끝에서 멈춤, Home · End.
#[test]
fn keyboard_moves_the_selection() {
    let count = 50;
    let page = 10;
    assert_eq!(move_selection(None, NavKey::Down, count, page), Some(0));
    assert_eq!(move_selection(None, NavKey::PageDown, count, page), Some(0));
    assert_eq!(move_selection(None, NavKey::Up, count, page), Some(49));
    assert_eq!(move_selection(Some(0), NavKey::Up, count, page), Some(0));
    assert_eq!(move_selection(Some(3), NavKey::Down, count, page), Some(4));
    assert_eq!(
        move_selection(Some(49), NavKey::Down, count, page),
        Some(49)
    );
    assert_eq!(
        move_selection(Some(5), NavKey::PageUp, count, page),
        Some(0)
    );
    assert_eq!(
        move_selection(Some(25), NavKey::PageUp, count, page),
        Some(15)
    );
    assert_eq!(
        move_selection(Some(45), NavKey::PageDown, count, page),
        Some(49)
    );
    assert_eq!(
        move_selection(Some(20), NavKey::PageDown, count, page),
        Some(30)
    );
    assert_eq!(move_selection(Some(20), NavKey::Home, count, page), Some(0));
    assert_eq!(move_selection(Some(20), NavKey::End, count, page), Some(49));
    // 목록이 줄어 선택이 범위 밖이면 마지막 행 기준.
    assert_eq!(move_selection(Some(80), NavKey::Up, count, page), Some(48));
    assert_eq!(move_selection(Some(1), NavKey::Down, 0, page), None);
    assert_eq!(move_selection(Some(1), NavKey::PageDown, count, 0), Some(2));
}

/// 휠: 한 칸 (120) = 설정 줄 수 x 행 높이, 아래로 = 양수.
#[test]
fn wheel_scrolls_lines_of_rows() {
    assert_eq!(wheel_scroll(-120, 3, ROW), 72);
    assert_eq!(wheel_scroll(120, 3, ROW), -72);
    assert_eq!(wheel_scroll(-60, 3, ROW), 36);
    assert_eq!(wheel_scroll(-240, 1, ROW), 48);
    assert_eq!(wheel_scroll(-120, 0, ROW), 24);
}

/// 칼럼 줄 높이 (DIP) = 자세히 보기의 줄 높이.
#[test]
fn row_height_matches_the_details_view() {
    assert_eq!(ROW_HEIGHT_DIP, 28);
}

/// U4 칼럼뷰 열 단위 가상화 (계획 Step C15, BR-C-56 · LC-38): 열마다 자기 세로 위치로 보이는 행 · 보관 행을
/// 따로 계산한다. 1만 항목 열을 끝까지 내린 열과 맨 위 열이 서로 영향 없고, 보관 범위는 보이는 행 ± 1화면.
#[test]
fn rows_are_virtualized_per_column() {
    let row = 24;
    let viewport = 600;
    let counts = [10_000usize, 3, 0];
    let scrolls = [max_scroll(counts[0], row, viewport), 0, 0];
    let visible: Vec<_> = counts
        .iter()
        .zip(scrolls)
        .map(|(&count, scroll)| visible_rows(scroll, viewport, row, count))
        .collect();
    assert_eq!(visible[0], 9975..10_000);
    assert_eq!(visible[1], 0..3);
    assert_eq!(visible[2], 0..0);
    assert_eq!(retained_rows(&visible[0], counts[0]), 9950..10_000);
    assert_eq!(retained_rows(&visible[1], counts[1]), 0..3);
    // 열마다 그리는 행 수 ≤ 한 화면 + 1 (부분 행).
    for range in &visible {
        assert!(range.len() <= (viewport / row) as usize + 1);
    }
}
