//! 분할 레이아웃 (U5 C-02 LayoutModel, BR-S-01 · 05 ~ 08, LC-47).
//!
//! 레이아웃 종류 5가지와 경계 비율, pane 사각형 계산 (`compute_rects`), 경계 판정 사각형 (`splitter_rects`),
//! 경계 끌기 비율 (`drag_ratio`). 모두 DIP 실수 좌표의 순수 함수 (화면 계층이 물리 픽셀로 바꿈).

use crate::task::PaneId;

/// pane 최소 폭 (DIP, BR-S-06).
pub const PANE_MIN_WIDTH: f32 = 240.0;
/// pane 최소 높이 (DIP, BR-S-06).
pub const PANE_MIN_HEIGHT: f32 = 160.0;
/// 경계 두께 = pane 간격 (DIP, BR-S-05).
pub const SPLITTER_DIP: f32 = 4.0;
/// 경계 끌기 판정 여유 (경계 양쪽, DIP).
pub const SPLITTER_HIT_DIP: f32 = 3.0;
/// 활성 pane 테두리 두께 (DIP, BR-S-16).
pub const ACTIVE_BORDER_DIP: f32 = 2.0;
/// pane 상한 (FR-10).
pub const MAX_PANES: usize = 4;

/// 레이아웃 종류 (BR-S-01). 칸 번호 = `PaneId.0 + 1`, 칸 순서 고정.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LayoutKind {
    /// 1분할 = [1].
    #[default]
    One,
    /// 2분할 좌우 = [1 | 2].
    TwoColumns,
    /// 2분할 상하 = [1 / 2].
    TwoRows,
    /// 3분할 = [1 (왼쪽 전체 높이) | 2 (오른쪽 위) / 3 (오른쪽 아래)].
    Three,
    /// 4분할 = [1 2 / 3 4].
    Four,
}

impl LayoutKind {
    /// 모든 종류 (메뉴 순서).
    pub const ALL: [LayoutKind; 5] = [
        LayoutKind::One,
        LayoutKind::TwoColumns,
        LayoutKind::TwoRows,
        LayoutKind::Three,
        LayoutKind::Four,
    ];

    /// 보이는 pane 수.
    pub fn visible_count(self) -> usize {
        match self {
            LayoutKind::One => 1,
            LayoutKind::TwoColumns | LayoutKind::TwoRows => 2,
            LayoutKind::Three => 3,
            LayoutKind::Four => 4,
        }
    }

    /// 보이는 pane 인지 (번호 순서 고정, BR-S-02).
    pub fn shows(self, pane: PaneId) -> bool {
        usize::from(pane.0) < self.visible_count()
    }

    /// 이 레이아웃에 있는 경계 (BR-S-05).
    pub fn splitters(self) -> &'static [Splitter] {
        match self {
            LayoutKind::One => &[],
            LayoutKind::TwoColumns => &[Splitter::Vertical],
            LayoutKind::TwoRows => &[Splitter::Horizontal],
            LayoutKind::Three => &[Splitter::Vertical, Splitter::Horizontal],
            LayoutKind::Four => &[Splitter::Vertical, Splitter::Horizontal, Splitter::Cross],
        }
    }

    /// 명령줄 · 로그용 이름 (`--layout`, BR-S-24).
    pub fn name(self) -> &'static str {
        match self {
            LayoutKind::One => "1",
            LayoutKind::TwoColumns => "2",
            LayoutKind::TwoRows => "2v",
            LayoutKind::Three => "3",
            LayoutKind::Four => "4",
        }
    }

    /// 메뉴 · 설정 창 표시 이름.
    pub fn label(self) -> &'static str {
        crate::strings::text(match self {
            LayoutKind::One => crate::strings::StrKey::LayoutOne,
            LayoutKind::TwoColumns => crate::strings::StrKey::LayoutTwoColumns,
            LayoutKind::TwoRows => crate::strings::StrKey::LayoutTwoRows,
            LayoutKind::Three => crate::strings::StrKey::LayoutThree,
            LayoutKind::Four => crate::strings::StrKey::LayoutFour,
        })
    }
    /// [`LayoutKind::name`] 의 반대 (모르는 값 = `None`).
    pub fn from_name(text: &str) -> Option<Self> {
        LayoutKind::ALL.into_iter().find(|k| k.name() == text)
    }
}

/// 경계 위치 비율 (BR-S-04 · 06). `x` = 세로 경계 (폭 대비), `y` = 가로 경계 (높이 대비). 레이아웃끼리 공유.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ratios {
    /// 세로 경계 (0 ~ 1).
    pub x: f32,
    /// 가로 경계 (0 ~ 1).
    pub y: f32,
}

impl Default for Ratios {
    fn default() -> Self {
        Self { x: 0.5, y: 0.5 }
    }
}

impl Eq for Ratios {}

/// 레이아웃 상태 (C-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutModel {
    /// 종류.
    pub kind: LayoutKind,
    /// 경계 비율.
    pub ratios: Ratios,
}

/// 경계 종류 (BR-S-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Splitter {
    /// 세로 경계 (`x`).
    Vertical,
    /// 가로 경계 (`y`).
    Horizontal,
    /// 4분할 교차점 (`x` · `y` 함께).
    Cross,
}

/// DIP 실수 사각형 (`right` · `bottom` 제외).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    /// 왼쪽.
    pub left: f32,
    /// 위.
    pub top: f32,
    /// 오른쪽.
    pub right: f32,
    /// 아래.
    pub bottom: f32,
}

impl RectF {
    /// 새 사각형.
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// 폭 (음수 없음).
    pub fn width(&self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    /// 높이 (음수 없음).
    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    /// 점이 안에 있는지.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// 보이는 pane 1개의 사각형.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotRect {
    /// pane.
    pub pane: PaneId,
    /// 사각형 (DIP).
    pub rect: RectF,
}

/// 경계 끌기 판정 사각형.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitterRect {
    /// 경계.
    pub splitter: Splitter,
    /// 판정 사각형 (간격 + 양쪽 여유).
    pub rect: RectF,
}

/// 길이 `total` 을 비율 `ratio` 로 둘로 나눈 앞쪽 길이 (사이 간격 `gap` 제외). 남는 길이가 `min` 두 개 이상이면
/// 양쪽이 `min` 이상이 되게 자른다 (창 크기를 줄여도 최소 크기 유지, AC-17-3). 모자라면 비율 그대로 (BR-S-07).
fn first_len(total: f32, gap: f32, ratio: f32, min: f32) -> f32 {
    let usable = (total - gap).max(0.0);
    let first = (usable * ratio.clamp(0.0, 1.0)).round();
    if usable >= min * 2.0 {
        first.clamp(min, usable - min)
    } else {
        first
    }
}

/// 세로 경계 위치 (pane 영역 안 x 좌표, 경계 왼쪽 끝).
fn split_x(area: RectF, gap: f32, ratio: f32) -> f32 {
    area.left + first_len(area.width(), gap.min(area.width()), ratio, PANE_MIN_WIDTH)
}

/// 가로 경계 위치 (위 끝).
fn split_y(area: RectF, gap: f32, ratio: f32) -> f32 {
    area.top
        + first_len(
            area.height(),
            gap.min(area.height()),
            ratio,
            PANE_MIN_HEIGHT,
        )
}

/// pane 사각형 (BR-S-07): 보이는 pane 마다 1개 (번호 순서), 서로 겹치지 않음, 영역 안, 사각형 + 간격 = 영역.
pub fn compute_rects(area: RectF, model: &LayoutModel, gap: f32) -> Vec<SlotRect> {
    let area = RectF::new(
        area.left,
        area.top,
        area.right.max(area.left),
        area.bottom.max(area.top),
    );
    let gap_x = gap.max(0.0).min(area.width());
    let gap_y = gap.max(0.0).min(area.height());
    let x = split_x(area, gap_x, model.ratios.x);
    let y = split_y(area, gap_y, model.ratios.y);
    let left = RectF::new(area.left, area.top, x, area.bottom);
    let right = RectF::new(x + gap_x, area.top, area.right, area.bottom);
    let top = RectF::new(area.left, area.top, area.right, y);
    let bottom = RectF::new(area.left, y + gap_y, area.right, area.bottom);
    let rects = match model.kind {
        LayoutKind::One => vec![area],
        LayoutKind::TwoColumns => vec![left, right],
        LayoutKind::TwoRows => vec![top, bottom],
        LayoutKind::Three => vec![
            left,
            RectF::new(right.left, area.top, area.right, y),
            RectF::new(right.left, y + gap_y, area.right, area.bottom),
        ],
        LayoutKind::Four => vec![
            RectF::new(area.left, area.top, x, y),
            RectF::new(x + gap_x, area.top, area.right, y),
            RectF::new(area.left, y + gap_y, x, area.bottom),
            RectF::new(x + gap_x, y + gap_y, area.right, area.bottom),
        ],
    };
    rects
        .into_iter()
        .enumerate()
        .map(|(i, rect)| SlotRect {
            pane: PaneId(i as u8),
            rect,
        })
        .collect()
}

/// 경계 판정 사각형 (BR-S-05): 간격 + 양쪽 `hit` 여유. 3분할 가로 경계 = 오른쪽 열 안만.
pub fn splitter_rects(area: RectF, model: &LayoutModel, gap: f32, hit: f32) -> Vec<SplitterRect> {
    let gap_x = gap.max(0.0).min(area.width());
    let gap_y = gap.max(0.0).min(area.height());
    let x = split_x(area, gap_x, model.ratios.x);
    let y = split_y(area, gap_y, model.ratios.y);
    let vertical = RectF::new(x - hit, area.top, x + gap_x + hit, area.bottom);
    let horizontal_left = if model.kind == LayoutKind::Three {
        x + gap_x
    } else {
        area.left
    };
    let horizontal = RectF::new(horizontal_left, y - hit, area.right, y + gap_y + hit);
    let cross = RectF::new(x - hit, y - hit, x + gap_x + hit, y + gap_y + hit);
    // 교차점을 먼저 둬 화면 계층이 앞에서부터 판정하면 교차점이 이긴다.
    let mut out = Vec::new();
    for s in model.kind.splitters().iter().rev() {
        let rect = match s {
            Splitter::Vertical => vertical,
            Splitter::Horizontal => horizontal,
            Splitter::Cross => cross,
        };
        out.push(SplitterRect { splitter: *s, rect });
    }
    out
}

/// 한 축의 끌기 비율: 포인터 위치 `pos` (경계 가운데) → 비율, 양쪽이 `min` 이상인 범위로 자름. 영역이
/// `min` 두 개 + 간격보다 작으면 자르지 않고 0.5 (BR-S-07).
fn axis_ratio(start: f32, length: f32, gap: f32, min: f32, pos: f32) -> f32 {
    let usable = (length - gap).max(0.0);
    if usable <= 0.0 {
        return 0.5;
    }
    if usable < min * 2.0 {
        return 0.5;
    }
    let first = (pos - start - gap / 2.0).clamp(min, usable - min);
    first / usable
}

/// 경계 끌기 (BR-S-06): 포인터 `(x, y)` (DIP) 로 새 비율.
pub fn drag_ratio(
    splitter: Splitter,
    x: f32,
    y: f32,
    area: RectF,
    model: &LayoutModel,
    gap: f32,
) -> Ratios {
    let mut ratios = model.ratios;
    let rx = axis_ratio(area.left, area.width(), gap, PANE_MIN_WIDTH, x);
    let ry = axis_ratio(area.top, area.height(), gap, PANE_MIN_HEIGHT, y);
    match splitter {
        Splitter::Vertical => ratios.x = rx,
        Splitter::Horizontal => ratios.y = ry,
        Splitter::Cross => {
            ratios.x = rx;
            ratios.y = ry;
        }
    }
    ratios
}

/// 경계 두 번 클릭 = 균등 (BR-S-06).
pub fn reset_ratio(splitter: Splitter, ratios: Ratios) -> Ratios {
    match splitter {
        Splitter::Vertical => Ratios { x: 0.5, ..ratios },
        Splitter::Horizontal => Ratios { y: 0.5, ..ratios },
        Splitter::Cross => Ratios::default(),
    }
}

/// 명령줄 `--ratios x,y` 해석 (BR-S-24, 범위 밖 · 모양 틀림 = `None`).
pub fn parse_ratios(text: &str) -> Option<Ratios> {
    let (x, y) = text.split_once(',')?;
    let x: f32 = x.trim().parse().ok()?;
    let y: f32 = y.trim().parse().ok()?;
    let ok = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
    (ok(x) && ok(y)).then_some(Ratios { x, y })
}
