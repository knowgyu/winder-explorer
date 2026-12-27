//! 주 창 배치 (C-21 MainWindow 의 배치 계산, frontend-components 1절, 순수 함수).
//!
//! 위에서 아래로 안내 배너 (알림 수만큼 줄) → 툴바 (U2 = 명령 모음) → [폴더 트리 | pane 영역] → 상태 표시줄.
//! pane 영역은 처음부터 여러 pane 을 받는다 (리뷰 M9, U1 = 1개, 분할 종류 · 경계 끌기는 U5 의 LayoutModel).
//! pane 마다 위에서 아래로 머리 줄 (U2: 이동 버튼 · 주소창 · 검색창, FR-11 "pane 마다 1개") → 대기 표시 띠
//! (대기 중일 때만, BR-F-83) → 내용 (기본 보기 · 칼럼뷰 시험 패널).
//! 창이 아주 작아도 사각형은 클라이언트 영역 안에 있고 서로 겹치지 않는다.
//!
//! 명령 모음 안 단추 배치 ([`command_bar_layout`], U3 BR-O-41): 파일 조작 7개 → 보기 · 정렬 · 그룹 · 표시 →
//! debug 단추. 좁은 창에서는 단추를 줄이고, 그래도 넘치면 뒤에서부터 감춘다.
//!
//! U4 창 오른쪽 패널 ([`reserve_side`], BR-C-38, 계획 Step C16): 켜져 있으면 pane 영역 오른쪽에서 [경계 | 패널]
//! 을 떼어 낸다 (폭 = 200 DIP ~ 창 폭 절반). pane 은 남은 폭에 비례해 줄어든다 (U5 분할에서도 패널 1개).

use winder_core::layout::{
    ACTIVE_BORDER_DIP, LayoutModel, RectF, SPLITTER_DIP, SPLITTER_HIT_DIP, Splitter, compute_rects,
    splitter_rects,
};
use winder_core::preview::SIDE_WIDTH_MIN;

use crate::geometry::{BASE_DPI, Rect, scale, scale_f32};

/// 툴바 높이 (DIP).
pub const TOOLBAR_HEIGHT_DIP: i32 = 40;
/// 안내 배너 한 줄 높이 (DIP).
pub const BANNER_ROW_HEIGHT_DIP: i32 = 32;
/// 안내 배너 최대 줄 수 (알림 종류 3가지 + 여유, 넘는 알림은 감춤).
pub const MAX_BANNER_ROWS: usize = 4;
/// 상태 표시줄 높이 (DIP).
pub const STATUS_HEIGHT_DIP: i32 = 24;
/// 폴더 트리 너비 (DIP, pane 영역의 절반을 넘지 않음).
pub const TREE_WIDTH_DIP: i32 = winder_core::sidebar::WIDTH_DEFAULT_DIP;
/// 사이드바 경계 끌기 판정 여유 (경계 양쪽, DIP, U9).
pub const TREE_GRIP_DIP: i32 = 3;
/// pane 대기 표시 띠 높이 (DIP).
pub const PANE_STRIP_HEIGHT_DIP: i32 = 28;
/// pane 머리 줄 높이 (DIP, U2: 이동 버튼 · 주소창 · 검색창).
pub const PANE_HEADER_HEIGHT_DIP: i32 = 40;
/// pane 사이 간격 (DIP, pane 2개 이상일 때).
pub const PANE_GAP_DIP: i32 = 4;
/// 처음 창 크기 (DIP).
pub const INITIAL_WINDOW_SIZE_DIP: (i32, i32) = (1200, 760);
/// 최소 창 크기 (DIP).
pub const MIN_WINDOW_SIZE_DIP: (i32, i32) = (480, 360);

/// 배치 입력.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutInput {
    /// 클라이언트 영역 (물리 픽셀).
    pub client: Rect,
    /// 창 DPI.
    pub dpi: u32,
    /// 보일 안내 배너 줄 수 ([`MAX_BANNER_ROWS`] 까지).
    pub banner_rows: usize,
    /// 보이는 pane 마다 대기 표시 띠를 보일지 (pane 번호 순서, 모자라면 안 보임).
    pub pane_strips: Vec<bool>,
    /// 분할 레이아웃 (U5, 종류 · 경계 비율).
    pub split: LayoutModel,
    /// 사이드바 (폴더 트리) 너비 (DIP, U9 FR-37). 0 = 숨김.
    pub tree_width_dip: i32,
}

/// pane 1개의 사각형.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneRects {
    /// pane 전체.
    pub area: Rect,
    /// 머리 줄 (이동 버튼 · 주소창 · 검색창, 영역 맨 위).
    pub header: Rect,
    /// 대기 표시 띠 (보일 때만, 머리 줄 아래).
    pub strip: Option<Rect>,
    /// 내용 (기본 보기 · 칼럼뷰 시험 패널).
    pub content: Rect,
}

/// 주 창 배치 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainLayout {
    /// 안내 배너 전체 (알림 없으면 높이 0).
    pub banner: Rect,
    /// 배너 줄마다 사각형.
    pub banner_rows: Vec<Rect>,
    /// 툴바.
    pub toolbar: Rect,
    /// 폴더 트리 (숨김 = 폭 0).
    pub tree: Rect,
    /// 사이드바 경계 끌기 판정 사각형 (U9, 숨김 = None).
    pub tree_divider: Option<Rect>,
    /// 보이는 pane 들 (번호 순서, `PaneId(i)` = `panes[i]`).
    pub panes: Vec<PaneRects>,
    /// 상태 표시줄.
    pub status: Rect,
    /// pane 영역 전체 (U5 경계 끌기 비율 계산 기준, 오른쪽 패널을 뗀 뒤).
    pub pane_area: Rect,
    /// 경계 판정 사각형 (U5, 교차점 먼저).
    pub splitters: Vec<SplitterBand>,
    /// 배치에 쓴 분할 레이아웃.
    pub split: LayoutModel,
    /// 배치에 쓴 대기 표시 띠 (오른쪽 패널 뒤 다시 배치용).
    pub strips: Vec<bool>,
}

/// 경계 1개 (U5 BR-S-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitterBand {
    /// 경계 종류.
    pub splitter: Splitter,
    /// 끌기 판정 사각형 (간격 + 양쪽 여유, 물리 픽셀).
    pub rect: Rect,
    /// 경계 띠 자체 (간격, 그리기용).
    pub band: Rect,
}

/// 주 창 배치 계산.
pub fn main_layout(input: &LayoutInput) -> MainLayout {
    let client = Rect::new(
        input.client.left,
        input.client.top,
        input.client.right.max(input.client.left),
        input.client.bottom.max(input.client.top),
    );
    let dpi = input.dpi;
    let rows = input.banner_rows.min(MAX_BANNER_ROWS);
    let mut y = client.top;
    let mut band = |height: i32| -> Rect {
        let top = y;
        let bottom = (top + height.max(0)).min(client.bottom);
        y = bottom;
        Rect::new(client.left, top, client.right, bottom)
    };
    let row_height = scale(BANNER_ROW_HEIGHT_DIP, dpi);
    let banner = band(row_height.saturating_mul(rows as i32));
    let toolbar = band(scale(TOOLBAR_HEIGHT_DIP, dpi));
    let banner_rows = (0..rows)
        .map(|i| {
            let top = (banner.top + row_height * i as i32).min(banner.bottom);
            let bottom = (top + row_height).min(banner.bottom);
            Rect::new(banner.left, top, banner.right, bottom)
        })
        .collect();

    let status_height = scale(STATUS_HEIGHT_DIP, dpi).min(client.bottom - y);
    let status = Rect::new(
        client.left,
        client.bottom - status_height,
        client.right,
        client.bottom,
    );
    let middle = Rect::new(client.left, y, client.right, status.top);
    let tree_width = scale(input.tree_width_dip.max(0), dpi).min(middle.width() / 2);
    let tree = Rect::new(
        middle.left,
        middle.top,
        middle.left + tree_width,
        middle.bottom,
    );
    let pane_area = Rect::new(tree.right, middle.top, middle.right, middle.bottom);
    let grip = scale(TREE_GRIP_DIP, dpi).max(2);
    let tree_divider = (tree_width > 0).then(|| {
        Rect::new(
            tree.right - grip,
            middle.top,
            tree.right + grip,
            middle.bottom,
        )
    });

    let mut out = MainLayout {
        banner,
        banner_rows,
        toolbar,
        tree,
        tree_divider,
        panes: Vec::new(),
        status,
        pane_area,
        splitters: Vec::new(),
        split: input.split,
        strips: input.pane_strips.clone(),
    };
    split_panes(&mut out, pane_area, dpi);
    out
}

/// pane 영역 `area` 를 `layout.split` 로 나눠 `panes` · `splitters` · `pane_area` 를 채운다 (U5 LC-48):
/// 물리 픽셀 → DIP 로 바꿔 core `compute_rects` 로 나눈 뒤 다시 물리 픽셀 (반올림, 끝 = 영역 끝).
pub fn split_panes(layout: &mut MainLayout, area: Rect, dpi: u32) {
    let dpi_f = if dpi == 0 { BASE_DPI } else { dpi } as f32;
    let to_dip = |px: i32| px as f32 * BASE_DPI as f32 / dpi_f;
    let dip_area = RectF::new(
        0.0,
        0.0,
        to_dip(area.width().max(0)),
        to_dip(area.height().max(0)),
    );
    let to_px_x = |x: f32| {
        (area.left + (x * dpi_f / BASE_DPI as f32).round() as i32)
            .clamp(area.left, area.right.max(area.left))
    };
    let to_px_y = |y: f32| {
        (area.top + (y * dpi_f / BASE_DPI as f32).round() as i32)
            .clamp(area.top, area.bottom.max(area.top))
    };
    let to_rect = |r: RectF| {
        Rect::new(
            to_px_x(r.left),
            to_px_y(r.top),
            to_px_x(r.right),
            to_px_y(r.bottom),
        )
    };
    let strip_height = scale(PANE_STRIP_HEIGHT_DIP, dpi);
    let header_height = scale(PANE_HEADER_HEIGHT_DIP, dpi);
    let strips = layout.strips.clone();
    let border = if layout.split.kind.visible_count() >= 2 {
        scale_f32(ACTIVE_BORDER_DIP, dpi).round() as i32
    } else {
        0
    };
    layout.pane_area = area;
    layout.panes = compute_rects(dip_area, &layout.split, SPLITTER_DIP)
        .into_iter()
        .map(|slot| {
            // U5 BR-S-16: 보이는 pane 2개 이상 = 활성 테두리 자리 (모든 pane 같은 여백, 활성 바뀌어도 배치 그대로).
            let area = inset(to_rect(slot.rect), border);
            let waiting = strips
                .get(usize::from(slot.pane.0))
                .copied()
                .unwrap_or(false);
            let header_bottom = (area.top + header_height).min(area.bottom);
            let header = Rect::new(area.left, area.top, area.right, header_bottom);
            if waiting {
                let bottom = (header_bottom + strip_height).min(area.bottom);
                let strip = Rect::new(area.left, header_bottom, area.right, bottom);
                PaneRects {
                    area,
                    header,
                    strip: Some(strip),
                    content: Rect::new(area.left, bottom, area.right, area.bottom),
                }
            } else {
                PaneRects {
                    area,
                    header,
                    strip: None,
                    content: Rect::new(area.left, header_bottom, area.right, area.bottom),
                }
            }
        })
        .collect();
    let band_of = |s: Splitter| -> Rect {
        splitter_rects(dip_area, &layout.split, SPLITTER_DIP, 0.0)
            .into_iter()
            .find(|b| b.splitter == s)
            .map(|b| to_rect(b.rect))
            .unwrap_or_default()
    };
    layout.splitters = splitter_rects(dip_area, &layout.split, SPLITTER_DIP, SPLITTER_HIT_DIP)
        .into_iter()
        .map(|b| SplitterBand {
            splitter: b.splitter,
            rect: to_rect(b.rect),
            band: band_of(b.splitter),
        })
        .collect();
}

// ---------- 명령 모음 단추 배치 (U3 계획 Step O13, BR-O-41, NFR-15) ----------

/// 명령 모음 파일 조작 단추 수 (새 폴더 · 잘라내기 · 복사 · 붙여넣기 · 이름 바꾸기 · 삭제 · 속성, BR-O-41).
pub const FILE_BUTTON_COUNT: usize = 7;
/// 명령 모음 메뉴 단추 수 (보기 · 정렬 · 그룹 · 표시 (U2) · 레이아웃 (U5, BR-S-19)).
pub const MENU_BUTTON_COUNT: usize = 5;
/// 명령 모음 단추 높이 (DIP).
pub const COMMAND_BUTTON_HEIGHT_DIP: i32 = 28;
/// 파일 조작 단추 (아이콘만) 너비: (보통, 좁은 폭) (DIP).
pub const FILE_BUTTON_WIDTH_DIP: (i32, i32) = (36, 26);
/// 메뉴 단추 너비: (보통, 좁은 폭) (DIP).
pub const MENU_BUTTON_WIDTH_DIP: (i32, i32) = (96, 44);
/// 파일 조작 단추 사이 간격 (DIP, 한 묶음으로 보이게 좁게).
pub const FILE_BUTTON_GAP_DIP: i32 = 2;
/// 명령 모음 바깥 여백 · 메뉴 단추 사이 간격 (DIP). 좁은 폭에서는 묶음 사이도 이 값.
pub const COMMAND_PADDING_DIP: i32 = 8;
/// 보통 크기에서 파일 조작 묶음과 메뉴 묶음 사이 간격 (DIP). 한 줄로 이어져 보이지 않게 넓게.
pub const COMMAND_GROUP_GAP_DIP: i32 = 24;

/// 명령 모음 단추 배치 결과 (툴바 창 클라이언트 좌표). `None` = 자리가 모자라 감춤.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBarLayout {
    /// 파일 조작 단추 (Windows 11 탐색기 순서, `ids::IDC_TOOLBAR_FILE_OPS` 순서).
    pub file: [Option<Rect>; FILE_BUTTON_COUNT],
    /// 보기 · 정렬 · 그룹 · 표시 · 레이아웃.
    pub menus: [Option<Rect>; MENU_BUTTON_COUNT],
    /// 뒤에 붙는 고정 폭 단추 (debug 칼럼뷰 시험 · 검증 메뉴, 입력 순서).
    pub extras: Vec<Option<Rect>>,
    /// 좁은 폭 크기를 썼는지.
    pub compact: bool,
}

/// 명령 모음 배치 (순수 함수, BR-O-41): 왼쪽부터 [파일 조작 7개] [보기 · 정렬 · 그룹 · 표시] [`extra_widths_dip`
/// 고정 폭 단추]. 보통 크기면 파일 조작과 메뉴 사이를 넓게 띄우고, 고정 폭 단추 (설정) 는 오른쪽 끝에 붙인다. 보통 크기로 다 들어가지 않으면 파일 조작 · 메뉴 단추를 좁은 폭 크기로 줄이고, 그래도 넘치는
/// 단추는 뒤에서부터 감춘다 (넘친 단추부터 끝까지 `None`, debug 단추가 먼저 빠짐). 높이는
/// [`COMMAND_BUTTON_HEIGHT_DIP`] (막대보다 높으면 막대 높이), 세로 가운데. 결과 사각형은 모두 `bar` 안이고 서로
/// 겹치지 않는다.
pub fn command_bar_layout(bar: Rect, dpi: u32, extra_widths_dip: &[i32]) -> CommandBarLayout {
    let pad = scale(COMMAND_PADDING_DIP, dpi);
    let file_gap = scale(FILE_BUTTON_GAP_DIP, dpi);
    // (묶음 번호, 보통 너비, 좁은 폭 너비): 0 = 파일 조작, 1 = 메뉴, 2 = 고정 폭.
    let mut slots: Vec<(u8, i32, i32)> = Vec::new();
    slots.extend((0..FILE_BUTTON_COUNT).map(|_| {
        (
            0,
            scale(FILE_BUTTON_WIDTH_DIP.0, dpi),
            scale(FILE_BUTTON_WIDTH_DIP.1, dpi),
        )
    }));
    slots.extend((0..MENU_BUTTON_COUNT).map(|_| {
        (
            1,
            scale(MENU_BUTTON_WIDTH_DIP.0, dpi),
            scale(MENU_BUTTON_WIDTH_DIP.1, dpi),
        )
    }));
    slots.extend(extra_widths_dip.iter().map(|w| {
        let w = scale((*w).max(0), dpi);
        (2, w, w)
    }));
    // 앞 단추와의 간격: 같은 파일 묶음 안 = 좁은 간격, 파일 조작 → 메뉴 (보통 크기) = 넓은 간격, 그 밖 = 여백.
    let gap_before = |index: usize, compact: bool| -> i32 {
        match index
            .checked_sub(1)
            .map(|prev| (slots[prev].0, slots[index].0))
        {
            Some((0, 0)) => file_gap,
            Some((0, 1)) if !compact => scale(COMMAND_GROUP_GAP_DIP, dpi),
            _ => pad,
        }
    };
    let total = |compact: bool| -> i32 {
        let buttons: i32 = slots
            .iter()
            .enumerate()
            .map(|(i, s)| gap_before(i, compact) + if compact { s.2 } else { s.1 })
            .sum();
        buttons + pad
    };
    let compact = total(false) > bar.width();
    let height = scale(COMMAND_BUTTON_HEIGHT_DIP, dpi)
        .min(bar.height())
        .max(0);
    let top = bar.top + ((bar.height() - height) / 2).max(0);
    let limit = bar.right - pad;
    let mut rects: Vec<Option<Rect>> = Vec::with_capacity(slots.len());
    let mut left = bar.left;
    let mut overflow = false;
    for (i, slot) in slots.iter().enumerate() {
        let width = if compact { slot.2 } else { slot.1 };
        let start = left + gap_before(i, compact);
        let end = start + width;
        if overflow || width <= 0 || height <= 0 || end > limit {
            overflow = true;
            rects.push(None);
            continue;
        }
        rects.push(Some(Rect::new(start, top, end, top + height)));
        left = end;
    }
    if !compact && !overflow {
        // 고정 폭 단추를 오른쪽 끝으로 (사이 간격은 그대로).
        let shift = (limit - left).max(0);
        for rect in rects.iter_mut().skip(FILE_BUTTON_COUNT + MENU_BUTTON_COUNT) {
            *rect = rect.map(|r| Rect::new(r.left + shift, r.top, r.right + shift, r.bottom));
        }
    }
    let mut rest = rects.into_iter();
    let file = std::array::from_fn(|_| rest.next().flatten());
    let menus = std::array::from_fn(|_| rest.next().flatten());
    CommandBarLayout {
        file,
        menus,
        extras: rest.collect(),
        compact,
    }
}

// ---------- U4 창 오른쪽 패널 (계획 Step C16, BR-C-38, LC-44) ----------

/// 오른쪽 패널 경계 (끌기 손잡이) 폭 (DIP).
pub const SIDE_DIVIDER_DIP: i32 = 5;

/// 오른쪽 패널 사각형 (주 창 클라이언트 좌표).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideRects {
    /// 경계 (패널 왼쪽, 끌기 = 폭).
    pub divider: Rect,
    /// 패널 (미리보기 창 · 세부 정보 창).
    pub panel: Rect,
}

/// 오른쪽 패널 폭 (픽셀): `width_dip` 을 [`SIDE_WIDTH_MIN`] DIP ~ 창 폭 절반 안으로 (BR-C-38). 창 폭 절반이 최소보다
/// 작으면 창 폭 절반 (작은 창에서도 pane 이 남게).
pub fn side_width_px(width_dip: u32, dpi: u32, window_width: i32) -> i32 {
    let half = (window_width / 2).max(0);
    let min = scale(i32::try_from(SIDE_WIDTH_MIN).unwrap_or(i32::MAX), dpi);
    let want = scale(i32::try_from(width_dip).unwrap_or(i32::MAX), dpi);
    want.max(min).min(half)
}

/// 픽셀 → DIP (반올림, 음수 = 0). 경계 끌기 결과를 `Command::SideWidth` 로 보낼 때.
pub fn px_to_dip(px: i32, dpi: u32) -> u32 {
    let dpi = i64::from(if dpi == 0 { BASE_DPI } else { dpi });
    let value = (i64::from(px.max(0)) * i64::from(BASE_DPI) + dpi / 2) / dpi;
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// 오른쪽 패널 자리 떼어 내기 (`width_dip` = `WindowState.side_width`). pane 영역 (모든 pane 의 합친 사각형)
/// 오른쪽에서 [경계 | 패널] 을 떼고, 남은 폭을 [`split_panes`] 로 다시 나눈다 (U5: 비율 · 최소 크기 유지). 창 폭 = `layout.toolbar` 폭 (클라이언트 전체 폭).
/// pane 이 없거나 pane 영역 폭이 0 이면 `None` (그대로).
pub fn reserve_side(layout: &mut MainLayout, width_dip: u32, dpi: u32) -> Option<SideRects> {
    let first = layout.panes.first()?.area;
    let area = layout.panes.iter().fold(first, |acc, pane| {
        Rect::new(
            acc.left.min(pane.area.left),
            acc.top.min(pane.area.top),
            acc.right.max(pane.area.right),
            acc.bottom.max(pane.area.bottom),
        )
    });
    if area.width() <= 0 {
        return None;
    }
    let width = side_width_px(width_dip, dpi, layout.toolbar.width());
    let divider_width = scale(SIDE_DIVIDER_DIP, dpi);
    let take = width.saturating_add(divider_width).min(area.width());
    if width <= 0 || take <= 0 {
        return None;
    }
    let cut = area.right - take;
    let divider = Rect::new(
        cut,
        area.top,
        (cut + divider_width).min(area.right),
        area.bottom,
    );
    let panel = Rect::new(divider.right, area.top, area.right, area.bottom);
    // U5: 남은 폭으로 다시 나눔 (비율 · 최소 크기 규칙 그대로, BR-S-07).
    split_panes(
        layout,
        Rect::new(area.left, area.top, cut, area.bottom),
        dpi,
    );
    Some(SideRects { divider, panel })
}

/// 사각형 안쪽으로 `by` 만큼 (폭 · 높이가 모자라면 가운데 0 크기).
fn inset(rect: Rect, by: i32) -> Rect {
    if by <= 0 {
        return rect;
    }
    let left = (rect.left + by).min(rect.right);
    let top = (rect.top + by).min(rect.bottom);
    Rect::new(
        left,
        top,
        (rect.right - by).max(left),
        (rect.bottom - by).max(top),
    )
}

/// pane 머리 줄 칸 (이동 단추 · 주소창 · 검색창, FR-31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderSlots {
    /// 이동 단추.
    pub nav: Rect,
    /// 주소창.
    pub address: Rect,
    /// 검색창.
    pub search: Rect,
}

/// 머리 줄 배치: [이동 단추][주소창 ......][검색창]. 검색창 = 머리 줄 1/3 (`search_range` = 최소 · 최대 px).
/// 좁아지면 주소창이 먼저 줄되 검색창 최소 폭만큼은 남기고, 그다음 검색창이 준다 (주소창이 0 이 되어
/// 사라지지 않게, E2E 재확인). 세 칸은 항상 `area` 안에서 겹치지 않는다 (US-42 AC-42-1).
pub fn header_slots(area: Rect, pad: i32, nav_width: i32, search_range: (i32, i32)) -> HeaderSlots {
    let top = area.top + pad;
    let bottom = (area.bottom - pad).max(top);
    let left = (area.left + pad).min(area.right);
    let right = (area.right - pad).max(left);
    let nav_right = (left + nav_width).min(right);
    let (min, max) = search_range;
    let address_floor = min.max(0);
    let room = (right - nav_right - 2 * pad - address_floor).max(0);
    let search_width = (area.width() / 3).clamp(min, max.max(min)).min(room);
    let search_left = (right - search_width).max(nav_right);
    let address_left = (nav_right + pad).min(search_left);
    let address_right = (search_left - pad).max(address_left);
    HeaderSlots {
        nav: Rect::new(left, top, nav_right, bottom),
        address: Rect::new(address_left, top, address_right, bottom),
        search: Rect::new(search_left, top, right, bottom),
    }
}
