//! 정수 사각형 · DPI 배율 (순수 계산, 물리 픽셀).
//!
//! 창 배치 · 칼럼뷰 행 계산은 모두 물리 픽셀 정수로 하고, 크기 상수는 DIP (96 DPI = 100%) 로 둔 뒤
//! [`scale`] 로 바꾼다 (Per-Monitor V2, NFR-15).

/// 기본 DPI (배율 100%).
pub const BASE_DPI: u32 = 96;

/// 사각형 (물리 픽셀). 왼쪽 · 위는 포함, 오른쪽 · 아래는 제외.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// 왼쪽.
    pub left: i32,
    /// 위.
    pub top: i32,
    /// 오른쪽 (제외).
    pub right: i32,
    /// 아래 (제외).
    pub bottom: i32,
}

impl Rect {
    /// 네 변으로 만든다.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// 너비 (음수면 0).
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    /// 높이 (음수면 0).
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    /// 넓이가 0 인지.
    pub fn is_empty(&self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    /// 점이 안에 있는지.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// 두 사각형이 넓이 있게 겹치는지.
    pub fn intersects(&self, other: &Rect) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// `other` 가 이 사각형 안에 들어 있는지 (빈 사각형은 늘 들어 있음).
    pub fn contains_rect(&self, other: &Rect) -> bool {
        other.is_empty()
            || (other.left >= self.left
                && other.top >= self.top
                && other.right <= self.right
                && other.bottom <= self.bottom)
    }
}

/// DIP → 물리 픽셀 (반올림). `dpi` 0 은 96 으로 본다.
pub fn scale(dip: i32, dpi: u32) -> i32 {
    let dpi = i64::from(if dpi == 0 { BASE_DPI } else { dpi });
    let value = (i64::from(dip) * dpi + i64::from(BASE_DPI) / 2).div_euclid(i64::from(BASE_DPI));
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// DIP (실수) → 물리 픽셀 (실수). 글꼴 크기 등.
pub fn scale_f32(dip: f32, dpi: u32) -> f32 {
    let dpi = if dpi == 0 { BASE_DPI } else { dpi };
    dip * dpi as f32 / BASE_DPI as f32
}
