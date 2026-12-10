//! 칼럼뷰 열 배치 (순수 계산, 물리 픽셀, U4 LC-38 `ColumnLayout`, 계획 Step C13 · C15).
//!
//! - 열마다 x 범위 (열 너비 DIP → 픽셀, 마지막 열 오른쪽 미리보기 열 포함, [`strip`])
//! - 가로 스크롤 위치: 대상 열이 보이는 최소 이동 ([`scroll_to_show`], BR-C-26). 열 합계 ≤ 보이는 폭이면 0,
//!   대상 열이 보이는 폭보다 넓으면 왼쪽 끝 맞춤 (속성 P-09)
//! - 너비 범위 맞춤 (열 120 ~ 1200, 미리보기 열 200 ~ 1200 DIP, BR-C-24), 경계 끌기 너비 ([`dragged_width`]),
//!   두 번 클릭 맞춤 폭 ([`fit_width`]) · 측정 표본 (이름 길이 상위 64개, [`fit_sample`], BR-C-25)
//! - 좌표 판정 ([`hit_test`]): 열 경계 · 열 · 미리보기 열 · 빈 곳. 열 세로 스크롤 손잡이 ([`thumb`])
//!
//! 창 · Win32 호출 없음 (`tests/column_layout.rs` · `tests/column_layout_prop.rs` P-09 시험 대상).

use std::ops::Range;

use winder_core::column::{COLUMN_WIDTH_RANGE, ColumnRef, FIT_WIDTH_SAMPLE, PREVIEW_WIDTH_RANGE};

use crate::geometry::BASE_DPI;

/// 열 경계를 잡는 폭 (경계 양쪽, DIP).
pub const DIVIDER_GRAB_DIP: i32 = 4;

/// 내용 좌표 (가로 스크롤 전) 의 가로 구간 `[left, right)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    /// 왼쪽 (포함).
    pub left: i32,
    /// 오른쪽 (제외).
    pub right: i32,
}

impl Span {
    /// 폭.
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
}

/// 열 띠 배치: 열마다 구간 + 미리보기 열 구간 (있으면 마지막 열 바로 오른쪽).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Strip {
    /// 열 구간 (열 번호 순서).
    pub columns: Vec<Span>,
    /// 미리보기 열 구간.
    pub preview: Option<Span>,
}

impl Strip {
    /// 전체 폭 (열 + 미리보기 열).
    pub fn total(&self) -> i32 {
        self.preview
            .map(|p| p.right)
            .or_else(|| self.columns.last().map(|c| c.right))
            .unwrap_or(0)
    }

    /// 가장 오른쪽 구간 (미리보기 열 또는 마지막 열).
    pub fn rightmost(&self) -> Option<Span> {
        self.preview.or_else(|| self.columns.last().copied())
    }

    /// 가로 위치 `scroll`, 보이는 폭 `viewport` 에서 일부라도 보이는 열 번호 범위.
    pub fn visible_columns(&self, scroll: i32, viewport: i32) -> Range<usize> {
        let end_x = scroll.saturating_add(viewport.max(0));
        let first = self
            .columns
            .iter()
            .position(|c| c.right > scroll)
            .unwrap_or(self.columns.len());
        let end = self
            .columns
            .iter()
            .rposition(|c| c.left < end_x)
            .map_or(first, |i| (i + 1).max(first));
        first..end
    }
}

/// DIP → 물리 픽셀 (반올림).
pub fn to_px(dip: u32, dpi: u32) -> i32 {
    let value = (u64::from(dip) * u64::from(dpi) + u64::from(BASE_DPI) / 2) / u64::from(BASE_DPI);
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// 물리 픽셀 → DIP (반올림, 음수 = 0).
pub fn to_dip(px: i32, dpi: u32) -> u32 {
    let dpi = u64::from(dpi.max(1));
    let px = u64::try_from(px.max(0)).unwrap_or(0);
    u32::try_from((px * u64::from(BASE_DPI) + dpi / 2) / dpi).unwrap_or(u32::MAX)
}

/// 열 너비 범위 맞춤 (BR-C-24).
pub fn clamp_column_width(dip: u32) -> u32 {
    dip.clamp(COLUMN_WIDTH_RANGE.0, COLUMN_WIDTH_RANGE.1)
}

/// 미리보기 열 너비 범위 맞춤 (BR-C-24).
pub fn clamp_preview_width(dip: u32) -> u32 {
    dip.clamp(PREVIEW_WIDTH_RANGE.0, PREVIEW_WIDTH_RANGE.1)
}

/// 대상 (열 · 미리보기 열) 의 너비 범위 맞춤.
pub fn clamp_width(target: ColumnRef, dip: u32) -> u32 {
    match target {
        ColumnRef::Index(_) => clamp_column_width(dip),
        ColumnRef::Preview => clamp_preview_width(dip),
    }
}

/// 열 너비 (픽셀) 목록 · 미리보기 열 너비 (픽셀) → 열 띠 배치 (왼쪽부터 빈틈 없이).
pub fn strip(widths: &[i32], preview: Option<i32>) -> Strip {
    let mut x = 0i32;
    let columns = widths
        .iter()
        .map(|w| {
            let left = x;
            x = x.saturating_add((*w).max(0));
            Span { left, right: x }
        })
        .collect();
    let preview = preview.map(|w| Span {
        left: x,
        right: x.saturating_add(w.max(0)),
    });
    Strip { columns, preview }
}

/// 가장 오른쪽까지 스크롤한 가로 위치.
pub fn max_scroll(total: i32, viewport: i32) -> i32 {
    (total - viewport.max(0)).max(0)
}

/// 가로 위치를 0 ~ [`max_scroll`] 로 맞춘다.
pub fn clamp_scroll(scroll: i32, total: i32, viewport: i32) -> i32 {
    scroll.clamp(0, max_scroll(total, viewport))
}

/// `target` 이 보이게 하는 최소 이동 가로 위치 (BR-C-26, 속성 P-09). 합계 ≤ 폭 = 0, 대상이 폭보다 넓으면 왼쪽
/// 끝 맞춤, 이미 다 보이면 그대로 (범위 밖이면 범위 안으로).
pub fn scroll_to_show(scroll: i32, viewport: i32, total: i32, target: Span) -> i32 {
    let viewport = viewport.max(0);
    if total <= viewport {
        return 0;
    }
    let scroll = clamp_scroll(scroll, total, viewport);
    let wanted = if target.width() >= viewport || target.left < scroll {
        target.left
    } else if target.right > scroll + viewport {
        target.right - viewport
    } else {
        scroll
    };
    clamp_scroll(wanted, total, viewport)
}

/// 좌표 판정 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripHit {
    /// 열 · 미리보기 열 오른쪽 경계 (끌기 · 두 번 클릭 맞춤).
    Divider(ColumnRef),
    /// 열 안.
    Column(usize),
    /// 미리보기 열 안.
    Preview,
    /// 열 띠 오른쪽 빈 곳.
    Empty,
}

/// 창 x (가로 스크롤 반영 전 창 좌표) → 판정. `grab` = 경계 잡기 폭 (픽셀, 경계 양쪽). 경계가 열 안보다 먼저.
pub fn hit_test(strip: &Strip, scroll: i32, x: i32, grab: i32) -> StripHit {
    let x = x.saturating_add(scroll);
    let grab = grab.max(0);
    let near = |edge: i32| (x - edge).abs() <= grab;
    if let Some(preview) = strip.preview
        && near(preview.right)
    {
        return StripHit::Divider(ColumnRef::Preview);
    }
    if let Some(index) = strip.columns.iter().position(|c| near(c.right)) {
        return StripHit::Divider(ColumnRef::Index(index));
    }
    if let Some(index) = strip
        .columns
        .iter()
        .position(|c| x >= c.left && x < c.right)
    {
        return StripHit::Column(index);
    }
    match strip.preview {
        Some(p) if x >= p.left && x < p.right => StripHit::Preview,
        _ => StripHit::Empty,
    }
}

/// 경계 끌기 너비 (DIP, 범위 맞춤): 끌기 시작 너비 (DIP) + 마우스 이동 (픽셀).
pub fn dragged_width(target: ColumnRef, start_dip: u32, delta_px: i32, dpi: u32) -> u32 {
    let start = to_px(start_dip, dpi);
    clamp_width(target, to_dip(start.saturating_add(delta_px), dpi))
}

/// 두 번 클릭 맞춤 폭 (DIP, 열 범위 맞춤, BR-C-24 · 25): 이름 글자 최대 폭 (픽셀) + 아이콘 · 여백 · 화살표 (픽셀).
pub fn fit_width(max_text_px: f32, extra_px: i32, dpi: u32) -> u32 {
    let text = if max_text_px.is_finite() {
        max_text_px.max(0.0).ceil() as i32
    } else {
        0
    };
    clamp_column_width(to_dip(text.saturating_add(extra_px.max(0)), dpi))
}

/// 맞춤 폭 측정 표본 (BR-C-25): 이름 길이 (UTF-16 단위) 상위 [`FIT_WIDTH_SAMPLE`] 개 항목 번호 (순서 무관).
pub fn fit_sample<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut lengths: Vec<(usize, usize)> = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name.encode_utf16().count(), i))
        .collect();
    if lengths.len() > FIT_WIDTH_SAMPLE {
        let cut = lengths.len() - FIT_WIDTH_SAMPLE;
        lengths.select_nth_unstable(cut);
        lengths.drain(..cut);
    }
    lengths.into_iter().map(|(_, i)| i).collect()
}

/// 열 세로 스크롤 손잡이 (길이, 위쪽) 픽셀: `viewport` = 열 높이, `content` = 내용 높이. 스크롤할 것이 없으면
/// `None`. 손잡이 최소 길이 = `min_thumb`.
pub fn thumb(scroll: i32, viewport: i32, content: i32, min_thumb: i32) -> Option<(i32, i32)> {
    if viewport <= 0 || content <= viewport {
        return None;
    }
    let length = (i64::from(viewport) * i64::from(viewport) / i64::from(content)) as i32;
    let length = length.max(min_thumb.min(viewport)).min(viewport);
    let travel = i64::from(viewport - length);
    let range = i64::from(content - viewport);
    let top = (i64::from(scroll.clamp(0, content - viewport)) * travel / range) as i32;
    Some((length, top))
}

/// 손잡이 끌기 → 세로 스크롤: 손잡이 위쪽이 `thumb_top` 일 때의 스크롤 위치.
pub fn scroll_from_thumb(thumb_top: i32, thumb_len: i32, viewport: i32, content: i32) -> i32 {
    let travel = i64::from((viewport - thumb_len).max(1));
    let range = i64::from((content - viewport).max(0));
    let top = i64::from(thumb_top.clamp(0, (viewport - thumb_len).max(0)));
    i32::try_from(top * range / travel).unwrap_or(i32::MAX)
}
