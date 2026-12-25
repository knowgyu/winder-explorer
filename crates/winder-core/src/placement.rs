//! 창 위치 (순수 계산, 물리 px): 마지막 창 자리를 지금 모니터 배치에 맞춘다 (BR-G-16).
//!
//! 모니터가 없어졌거나 해상도가 바뀌어도 제목 줄과 네 모서리를 잡을 수 있어야 한다. 이미 그렇다면 저장한 자리를
//! 그대로 쓴다 (두 모니터에 걸친 창 포함).

use crate::session::WindowPlacement;

/// 화면 끝에 붙인 창도 보이지 않는 테두리만큼 작업 영역을 벗어난다 (200% 배율에서 약 14px).
const EDGE: i32 = 16;
/// 같은 자리로 보는 차이.
const SAME: i32 = 8;

/// 모니터 작업 영역 (작업 표시줄 제외).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    /// 왼쪽.
    pub left: i32,
    /// 위.
    pub top: i32,
    /// 오른쪽 (제외).
    pub right: i32,
    /// 아래 (제외).
    pub bottom: i32,
}

impl WorkArea {
    fn contains(&self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    fn overlap(&self, w: &WindowPlacement) -> i64 {
        let x = right(w)
            .min(self.right)
            .saturating_sub(w.left.max(self.left));
        let y = bottom(w)
            .min(self.bottom)
            .saturating_sub(w.top.max(self.top));
        i64::from(x.max(0)) * i64::from(y.max(0))
    }
}

fn right(w: &WindowPlacement) -> i32 {
    w.left.saturating_add(w.width)
}

fn bottom(w: &WindowPlacement) -> i32 {
    w.top.saturating_add(w.height)
}

/// 저장한 자리를 지금 모니터에 맞춘다. 어느 모니터에도 걸치지 않으면 `None` (기본 자리로 연다).
pub fn fit(window: WindowPlacement, areas: &[WorkArea]) -> Option<WindowPlacement> {
    if window.width <= 0 || window.height <= 0 {
        return None;
    }
    // 설정 파일은 손으로 고칠 수 있다: 터무니없는 값도 넘치지 않게.
    let (l, t) = (
        window.left.saturating_add(EDGE),
        window.top.saturating_add(EDGE),
    );
    let (r, b) = (
        right(&window).saturating_sub(EDGE),
        bottom(&window).saturating_sub(EDGE),
    );
    if [(l, t), (r, t), (l, b), (r, b)]
        .iter()
        .all(|(x, y)| areas.iter().any(|a| a.contains(*x, *y)))
    {
        return Some(window);
    }
    let area = areas
        .iter()
        .max_by_key(|a| a.overlap(&window))
        .filter(|a| a.overlap(&window) > 0)?;
    let width = window.width.min(area.right - area.left);
    let height = window.height.min(area.bottom - area.top);
    Some(WindowPlacement {
        left: window.left.clamp(area.left, area.right - width),
        top: window.top.clamp(area.top, area.bottom - height),
        width,
        height,
        ..window
    })
}

/// 이미 열린 창 (`taken` = 왼쪽 위) 과 겹치지 않게 오른쪽 아래로 `step` 씩 비킨다.
pub fn cascade(
    mut window: WindowPlacement,
    taken: &[(i32, i32)],
    step: i32,
    areas: &[WorkArea],
) -> WindowPlacement {
    let hit = |w: &WindowPlacement| {
        taken
            .iter()
            .any(|(x, y)| (w.left - x).abs() <= SAME && (w.top - y).abs() <= SAME)
    };
    for _ in 0..=taken.len() {
        if !hit(&window) {
            break;
        }
        let moved = WindowPlacement {
            left: window.left + step,
            top: window.top + step,
            ..window
        };
        // 더 비킬 자리가 없으면 (화면 끝) 그대로 둔다.
        match fit(moved, areas) {
            Some(fitted) if (fitted.left, fitted.top) != (window.left, window.top) => {
                window = fitted;
            }
            _ => break,
        }
    }
    window
}

/// 최대화한 창의 보통 크기 자리를 지금 최대화된 모니터로 옮긴다. 다른 모니터로 끌어 최대화하면 Windows 는
/// 끌기 전 자리를 기억해서, 그대로 저장하면 다음 창이 엉뚱한 모니터에서 최대화된다.
pub fn carry(window: WindowPlacement, from: WorkArea, to: WorkArea) -> WindowPlacement {
    if from == to {
        return window;
    }
    let moved = WindowPlacement {
        left: window.left - from.left + to.left,
        top: window.top - from.top + to.top,
        ..window
    };
    fit(moved, &[to]).unwrap_or(moved)
}
