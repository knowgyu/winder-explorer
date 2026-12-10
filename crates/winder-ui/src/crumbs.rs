//! 주소창 breadcrumb 폭 맞춤 (C-28 AddressBar · BreadcrumbStrip, BR-N-07, AC-01-1, 순수 계산).
//!
//! 구간마다 [이름][`>`] 를 왼쪽부터 늘어놓는다 (`>` = 하위 폴더 메뉴, BR-N-08). 폭이 모자라면 앞 구간부터
//! 접어 맨 앞의 `«` 단추 (접힌 구간 메뉴) 로 모으고, 마지막 구간 (지금 위치) 은 항상 보인다. 마지막 구간만으로도
//! 모자라면 그 이름 폭을 줄인다 (그리는 쪽이 말줄임). 좌표는 주소창 안쪽 기준 픽셀 (`0 ..= available`).
//!
//! U3 (계획 Step O17, BR-O-32): 드롭 대상 판별 ([`drop_slot`]) 은 구간 이름 · `>` 자리 모두 그 구간 폴더로 본다
//! (`«` · 빈 곳 = 대상 없음). [`slot_center`] = 구간 가운데 x (측정 · 시험이 드롭 좌표로 씀).

/// 가로 구간 `[left, right)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    /// 왼쪽.
    pub left: i32,
    /// 오른쪽 (포함하지 않음).
    pub right: i32,
}

impl Span {
    /// 폭.
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    /// `x` 가 이 구간 안인지.
    pub fn contains(&self, x: i32) -> bool {
        self.left <= x && x < self.right
    }
}

/// 보이는 구간 1개.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrumbSlot {
    /// 구간 번호 (`Description.crumbs` 순번).
    pub index: usize,
    /// 이름 자리.
    pub label: Span,
    /// `>` 자리 (하위 폴더 메뉴).
    pub chevron: Span,
}

/// 배치 결과.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CrumbLayout {
    /// 앞에서 접힌 구간 수 (`0..hidden` 이 `«` 메뉴에 들어감).
    pub hidden: usize,
    /// `«` 단추 자리 (접힌 구간이 있을 때만).
    pub overflow: Option<Span>,
    /// 보이는 구간 (앞에서부터).
    pub crumbs: Vec<CrumbSlot>,
}

/// 클릭 위치 판정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrumbHit {
    /// `«` (접힌 구간 메뉴).
    Overflow,
    /// 구간 이름 (그 위치로 이동).
    Crumb(usize),
    /// 구간 뒤 `>` (하위 폴더 메뉴).
    Chevron(usize),
    /// 빈 곳 (편집 시작, BR-N-10).
    Empty,
}

/// 구간 배치. `widths` = 구간 이름 폭 (음수는 0), `chevron` = `>` 폭, `overflow` = `«` 폭,
/// `available` = 주소창 안쪽 폭. 구간이 없으면 빈 배치.
pub fn layout_crumbs(widths: &[i32], chevron: i32, overflow: i32, available: i32) -> CrumbLayout {
    if widths.is_empty() {
        return CrumbLayout::default();
    }
    let available = available.max(0);
    let chevron = chevron.max(0);
    let overflow = overflow.max(0);
    let width = |i: usize| widths[i].max(0);
    let total: i64 = (0..widths.len())
        .map(|i| i64::from(width(i)) + i64::from(chevron))
        .sum();
    let last = widths.len() - 1;
    let hidden = if total <= i64::from(available) {
        0
    } else {
        // 마지막 구간부터 앞으로, `«` 자리를 뺀 폭에 들어가는 만큼 보인다 (마지막은 항상).
        let room = i64::from(available) - i64::from(overflow);
        let mut used = i64::from(width(last)) + i64::from(chevron);
        let mut first = last;
        while first > 0 {
            let next = used + i64::from(width(first - 1)) + i64::from(chevron);
            if next > room {
                break;
            }
            used = next;
            first -= 1;
        }
        first
    };
    let mut x = 0;
    let overflow_span = (hidden > 0).then(|| {
        let span = Span {
            left: 0,
            right: overflow.min(available),
        };
        x = span.right;
        span
    });
    let mut crumbs = Vec::with_capacity(widths.len() - hidden);
    for index in hidden..widths.len() {
        let mut label_width = width(index);
        if index == last {
            // 마지막 구간은 남은 폭에 맞춰 줄인다 (`>` 자리 먼저).
            label_width = label_width.min((available - x - chevron).max(0));
        }
        let label = Span {
            left: x,
            right: (x + label_width).min(available),
        };
        let chevron_span = Span {
            left: label.right,
            right: (label.right + chevron).min(available),
        };
        x = chevron_span.right;
        crumbs.push(CrumbSlot {
            index,
            label,
            chevron: chevron_span,
        });
    }
    CrumbLayout {
        hidden,
        overflow: overflow_span,
        crumbs,
    }
}

/// `x` 의 클릭 대상.
pub fn hit_test(layout: &CrumbLayout, x: i32) -> CrumbHit {
    if layout.overflow.is_some_and(|s| s.contains(x)) {
        return CrumbHit::Overflow;
    }
    for slot in &layout.crumbs {
        if slot.label.contains(x) {
            return CrumbHit::Crumb(slot.index);
        }
        if slot.chevron.contains(x) {
            return CrumbHit::Chevron(slot.index);
        }
    }
    CrumbHit::Empty
}

/// 드롭 위치 `x` 의 구간 번호 (이름 또는 `>` 자리). `«` · 빈 곳 = `None` (드롭 대상 없음).
pub fn drop_slot(layout: &CrumbLayout, x: i32) -> Option<usize> {
    match hit_test(layout, x) {
        CrumbHit::Crumb(index) | CrumbHit::Chevron(index) => Some(index),
        CrumbHit::Overflow | CrumbHit::Empty => None,
    }
}

/// 보이는 구간 `index` 의 가운데 x (이름 + `>` 자리 전체의 가운데). 접혔거나 없는 구간 = `None`.
pub fn slot_center(layout: &CrumbLayout, index: usize) -> Option<i32> {
    let slot = layout.crumbs.iter().find(|c| c.index == index)?;
    let left = slot.label.left;
    let right = slot.chevron.right.max(slot.label.right);
    (right > left).then(|| left + (right - left) / 2)
}
