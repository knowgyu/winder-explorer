//! 세부 정보 창 내용 (C-26 DetailsPane, BR-C-41, AC-29-1, 계획 Step C12 골격 → 트랙 UP Step C16).
//!
//! `WindowState.preview.details` (`DetailsResult`, 작업 스레드 `LoadDetails` 결과) 를 속성 표로 그린다 (읽기
//! 전용, 속성 편집 없음). 여러 항목 = 개수 문구 (`StrKey::DetailsManySelected`) + 크기 1행 (shell 이 채움), 읽는
//! 중 = `StrKey::ColumnStateLoading`. 줄이 넘치면 세로 스크롤 (스크롤 막대 · 휠, 오른쪽 패널 창 `side_panel` 이
//! 받음). 색 = 팔레트만 (고대비 팔레트 포함, BR-F-63). 오른쪽 패널 내용 영역 안에서 GDI 로 그린다.

use winder_core::preview::{DetailsResult, DetailsTarget};
use winder_core::strings::{StrKey, text as label, text_with as label_with};
use winder_core::theme::Palette;
use windows::Win32::Graphics::Gdi::HDC;

use super::{GdiFont, text};
use crate::geometry::{Rect, scale};

/// 속성 1줄 높이 (DIP).
pub(crate) const DETAILS_ROW_DIP: i32 = 24;
/// 바깥 여백 (DIP).
pub(crate) const DETAILS_PADDING_DIP: i32 = 12;
/// 이름 칸 비율 (%, 나머지 = 값).
const LABEL_PERCENT: i32 = 40;

/// 세부 정보 창에 그릴 내용 (화면 반영 비교 · 그리기 공통).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailsView {
    /// 첫 줄 (여러 항목 = "{0}개 항목 선택").
    pub(crate) header: Option<String>,
    /// (속성 이름, 값).
    pub(crate) rows: Vec<(String, String)>,
    /// 아직 결과가 없음.
    pub(crate) loading: bool,
}

impl DetailsView {
    /// 결과 → 그릴 내용 (`None` = 아직 읽는 중).
    pub(crate) fn of(details: Option<&DetailsResult>) -> Self {
        let Some(details) = details else {
            return Self {
                header: None,
                rows: Vec::new(),
                loading: true,
            };
        };
        let header = match &details.target {
            DetailsTarget::Items(items) if items.len() > 1 => Some(label_with(
                StrKey::DetailsManySelected,
                &[&items.len().to_string()],
            )),
            _ => None,
        };
        Self {
            header,
            rows: details.rows.clone(),
            loading: false,
        }
    }

    /// 줄 수 (머리 줄 · 읽는 중 문구 포함).
    fn lines(&self) -> usize {
        usize::from(self.header.is_some()) + usize::from(self.loading) + self.rows.len()
    }
}

/// 내용 높이 (픽셀, 위아래 여백 포함).
pub(crate) fn content_height(view: &DetailsView, dpi: u32) -> i32 {
    let rows = i32::try_from(view.lines()).unwrap_or(i32::MAX);
    rows.saturating_mul(scale(DETAILS_ROW_DIP, dpi))
        .saturating_add(2 * scale(DETAILS_PADDING_DIP, dpi))
}

/// 스크롤 위치를 [0, 내용 높이 - 보이는 높이] 안으로.
pub(crate) fn clamp_scroll(scroll: i32, content: i32, visible: i32) -> i32 {
    scroll.clamp(0, (content - visible).max(0))
}

/// 그리기 (`client` = 오른쪽 패널 클라이언트, `scroll` = 위에서 밀려난 픽셀). 바탕은 부르는 쪽이 칠한다.
pub(crate) fn paint(
    hdc: HDC,
    client: Rect,
    view: &DetailsView,
    scroll: i32,
    palette: &Palette,
    font: Option<&GdiFont>,
    dpi: u32,
) {
    let pad = scale(DETAILS_PADDING_DIP, dpi);
    let row = scale(DETAILS_ROW_DIP, dpi);
    let left = client.left + pad;
    let right = (client.right - pad).max(left);
    let split = left + (right - left) * LABEL_PERCENT / 100;
    let mut top = client.top + pad - scroll;
    let line = |hdc: HDC, top: i32, first: &str, second: Option<&str>| {
        if top + row <= client.top || top >= client.bottom {
            return;
        }
        match second {
            None => text(
                hdc,
                first,
                Rect::new(left, top, right, top + row),
                palette.text,
                font,
            ),
            Some(value) => {
                text(
                    hdc,
                    first,
                    Rect::new(left, top, split, top + row),
                    palette.secondary_text,
                    font,
                );
                text(
                    hdc,
                    value,
                    Rect::new(split + pad / 2, top, right, top + row),
                    palette.text,
                    font,
                );
            }
        }
    };
    if view.loading {
        line(hdc, top, label(StrKey::ColumnStateLoading), None);
        top += row;
    }
    if let Some(header) = &view.header {
        line(hdc, top, header, None);
        top += row;
    }
    for (name, value) in &view.rows {
        line(hdc, top, name, Some(value));
        top += row;
    }
}
