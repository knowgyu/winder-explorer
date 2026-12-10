//! 가상화 행 계산 (C-24 칼럼뷰 기초, BR-F-71 · 73, LC-09, 순수 함수).
//!
//! 칼럼뷰 시험 패널은 행 높이가 고정이라 스크롤 위치 (물리 픽셀) 만으로 그릴 행 범위를 계산한다
//! (BR-F-71). 텍스트 배치는 보이는 행과 위아래 1화면만 보관한다 (LC-09). 키보드 이동 · 행 찾기도
//! 여기서 계산한다 (이름 금지 문자 검사 = U3 core `fileop`). 1만 행 이상도 `i64` 로 넘침 없이 다룬다.

use std::ops::Range;

/// 행 높이 (DIP).
pub const ROW_HEIGHT_DIP: i32 = 24;
/// 아이콘 크기 (DIP).
pub const ICON_SIZE_DIP: i32 = 16;
/// 마우스 휠 한 칸 (WHEEL_DELTA).
pub const WHEEL_DELTA: i32 = 120;

/// 항목 수 → `i64` (넘치면 최대값).
fn count64(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// `i64` 행 번호 → `usize` (음수 = 0).
fn index(value: i64) -> usize {
    usize::try_from(value.max(0)).unwrap_or(usize::MAX)
}

/// 그릴 행 범위 (보이는 행만, BR-F-71). `scroll` = 맨 위에서 내려간 픽셀, `viewport` = 보이는 높이,
/// `row` = 행 높이. 일부만 보이는 행도 포함한다.
pub fn visible_rows(scroll: i32, viewport: i32, row: i32, count: usize) -> Range<usize> {
    if count == 0 || viewport <= 0 || row <= 0 {
        return 0..0;
    }
    let scroll = i64::from(scroll.max(0));
    let row = i64::from(row);
    let first = index((scroll / row).min(count64(count)));
    let end = index(((scroll + i64::from(viewport) + row - 1) / row).min(count64(count)));
    first..end.max(first)
}

/// 텍스트 배치를 보관할 행 범위: 보이는 행 + 위아래 1화면 (LC-09).
pub fn retained_rows(visible: &Range<usize>, count: usize) -> Range<usize> {
    let page = visible.end.saturating_sub(visible.start).max(1);
    let start = visible.start.saturating_sub(page);
    let end = visible.end.saturating_add(page).min(count);
    start..end.max(start)
}

/// 전체 내용 높이 (픽셀, `i32` 를 넘으면 잘라 냄).
pub fn content_height(count: usize, row: i32) -> i32 {
    let total = count64(count).saturating_mul(i64::from(row.max(0)));
    i32::try_from(total).unwrap_or(i32::MAX)
}

/// 가장 아래까지 스크롤한 위치.
pub fn max_scroll(count: usize, row: i32, viewport: i32) -> i32 {
    (content_height(count, row) - viewport.max(0)).max(0)
}

/// 스크롤 위치를 0 ~ [`max_scroll`] 로 맞춘다.
pub fn clamp_scroll(scroll: i32, count: usize, row: i32, viewport: i32) -> i32 {
    scroll.clamp(0, max_scroll(count, row, viewport))
}

/// `index` 행이 다 보이도록 고친 스크롤 위치 (이미 보이면 그대로).
pub fn scroll_to_show(scroll: i32, index: usize, row: i32, viewport: i32) -> i32 {
    let row64 = i64::from(row.max(0));
    let top = count64(index).saturating_mul(row64);
    let bottom = top + row64;
    let scroll64 = i64::from(scroll);
    let fixed = if top < scroll64 {
        top
    } else if bottom > scroll64 + i64::from(viewport.max(0)) {
        bottom - i64::from(viewport.max(0))
    } else {
        scroll64
    };
    i32::try_from(fixed.max(0)).unwrap_or(i32::MAX)
}

/// 패널 안 `y` (픽셀) 의 행. 항목이 없는 빈 곳이면 `None`.
pub fn row_at(y: i32, scroll: i32, row: i32, count: usize) -> Option<usize> {
    if y < 0 || row <= 0 {
        return None;
    }
    let index = (i64::from(y) + i64::from(scroll.max(0))) / i64::from(row);
    usize::try_from(index).ok().filter(|&i| i < count)
}

/// 한 화면에 다 보이는 행 수 (최소 1, PageUp · PageDown 이동 폭).
pub fn page_rows(viewport: i32, row: i32) -> usize {
    if row <= 0 {
        return 1;
    }
    usize::try_from(viewport.max(0) / row).unwrap_or(0).max(1)
}

/// 키보드 이동 키 (NFR 5절: 방향키 · Home · End · PageUp · PageDown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKey {
    /// 위.
    Up,
    /// 아래.
    Down,
    /// 한 화면 위.
    PageUp,
    /// 한 화면 아래.
    PageDown,
    /// 처음.
    Home,
    /// 끝.
    End,
}

/// 선택 이동. 선택이 없으면 아래쪽 키는 첫 행, 위쪽 키는 마지막 행 쪽에서 시작한다. 항목이 없으면 `None`.
pub fn move_selection(
    current: Option<usize>,
    key: NavKey,
    count: usize,
    page: usize,
) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    let page = page.max(1);
    let next = match (current.map(|c| c.min(last)), key) {
        (_, NavKey::Home) => 0,
        (_, NavKey::End) => last,
        (None, NavKey::Down | NavKey::PageDown) => 0,
        (None, NavKey::Up | NavKey::PageUp) => last,
        (Some(c), NavKey::Up) => c.saturating_sub(1),
        (Some(c), NavKey::Down) => (c + 1).min(last),
        (Some(c), NavKey::PageUp) => c.saturating_sub(page),
        (Some(c), NavKey::PageDown) => c.saturating_add(page).min(last),
    };
    Some(next)
}

/// 마우스 휠 → 스크롤 픽셀 (아래로 = 양수). `lines` = 한 칸에 움직일 줄 수 (시스템 설정).
pub fn wheel_scroll(delta: i32, lines: u32, row: i32) -> i32 {
    let lines = i64::from(lines.clamp(1, 100));
    let pixels = -(i64::from(delta) * lines * i64::from(row.max(0))) / i64::from(WHEEL_DELTA);
    i32::try_from(pixels).unwrap_or(if pixels < 0 { i32::MIN } else { i32::MAX })
}
