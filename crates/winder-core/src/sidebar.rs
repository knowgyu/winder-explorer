//! 사이드바 (폴더 트리) 설정 모델 (U9, FR-36 ~ 39, 이슈 #4). 순수 함수만 둔다.
//!
//! - 너비 (FR-37): [`WIDTH_MIN_DIP`] ~ [`WIDTH_MAX_DIP`], 기본 [`WIDTH_DEFAULT_DIP`]. 숨김은 너비와 따로 기억
//! - 따라가기 (FR-36): 켜면 활성 pane 의 폴더를 트리에서 선택 표시, 끄면 트리를 건드리지 않음
//! - 고정 폴더 (FR-39): Winder 자체 목록 (Windows 빠른 액세스는 바꾸지 않음). 같은 폴더 (대소문자 · 끝 `\`
//!   무시) 는 한 번만, 최대 [`MAX_PINS`] 개

/// 최소 너비 (DIP).
pub const WIDTH_MIN_DIP: i32 = 160;
/// 최대 너비 (DIP).
pub const WIDTH_MAX_DIP: i32 = 480;
/// 기본 너비 (DIP).
pub const WIDTH_DEFAULT_DIP: i32 = 260;
/// 고정 폴더 최대 수.
pub const MAX_PINS: usize = 32;

/// 사이드바 설정 (`settings.toml` 의 `[sidebar]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarSetting {
    /// 너비 (DIP, [`clamp_width`] 범위).
    pub width_dip: i32,
    /// 숨김 (Ctrl+B).
    pub hidden: bool,
    /// 활성 pane 따라가기.
    pub follow: bool,
    /// 따라갈 때 열린 폴더까지 펼치기 (U14 FR-55, 기본 끔 = 이미 보이는 노드만 선택).
    pub expand: bool,
    /// 고정 폴더 (파일 시스템 경로, 화면 순서).
    pub pins: Vec<String>,
}

impl Default for SidebarSetting {
    fn default() -> Self {
        Self {
            width_dip: WIDTH_DEFAULT_DIP,
            hidden: false,
            follow: true,
            expand: false,
            pins: Vec::new(),
        }
    }
}

/// 너비를 범위 안으로.
pub fn clamp_width(width_dip: i32) -> i32 {
    width_dip.clamp(WIDTH_MIN_DIP, WIDTH_MAX_DIP)
}

/// 끌기 결과 너비 (DIP): 시작 너비 + 마우스 이동 (DIP), 범위 안으로.
pub fn dragged_width(start_dip: i32, delta_dip: i32) -> i32 {
    clamp_width(start_dip.saturating_add(delta_dip))
}

/// 고정 폴더 경로 정리: 앞뒤 공백 제거, `/` → `\`, 끝 `\` 제거 (드라이브 루트 `C:\` 는 유지). 빈 값 = `None`.
pub fn normalize_pin(path: &str) -> Option<String> {
    let mut p = path.trim().replace('/', "\\");
    while p.len() > 3 && p.ends_with('\\') {
        p.pop();
    }
    if p.len() == 2 && p.ends_with(':') {
        p.push('\\');
    }
    (!p.is_empty()).then_some(p)
}

fn same_pin(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

impl SidebarSetting {
    /// 고정 폴더인지.
    pub fn is_pinned(&self, path: &str) -> bool {
        normalize_pin(path).is_some_and(|p| self.pins.iter().any(|q| same_pin(q, &p)))
    }

    /// 고정 (맨 뒤). 반환 = 바뀌었는지 (이미 있음 · 빈 경로 · 가득 참 = `false`).
    pub fn pin(&mut self, path: &str) -> bool {
        let Some(p) = normalize_pin(path) else {
            return false;
        };
        if self.pins.len() >= MAX_PINS || self.pins.iter().any(|q| same_pin(q, &p)) {
            return false;
        }
        self.pins.push(p);
        true
    }

    /// 고정 해제. 반환 = 바뀌었는지.
    pub fn unpin(&mut self, path: &str) -> bool {
        let Some(p) = normalize_pin(path) else {
            return false;
        };
        let before = self.pins.len();
        self.pins.retain(|q| !same_pin(q, &p));
        self.pins.len() != before
    }

    /// 순서 변경 (`from` 을 `to` 자리로). 범위 밖 · 같은 자리 = `false`.
    pub fn move_pin(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.pins.len() || to >= self.pins.len() {
            return false;
        }
        let item = self.pins.remove(from);
        self.pins.insert(to, item);
        true
    }

    /// 파일에서 읽은 목록 정리 (정리 · 중복 제거 · 최대 수).
    pub fn sanitize(&mut self) {
        self.width_dip = clamp_width(self.width_dip);
        let pins = std::mem::take(&mut self.pins);
        for p in pins {
            self.pin(&p);
        }
    }
}

/// 따라가기가 자동으로 펼친 노드 중 접을 것 (FR-36): `keep` (새 대상의 조상) 이 아닌 것, 깊은 것부터 (목록은
/// 펼친 순서 = 얕은 것부터). 반환 = 접을 노드 번호.
pub fn nodes_to_collapse<T>(expanded: &[T], keep: impl Fn(&T) -> bool) -> Vec<usize> {
    (0..expanded.len())
        .rev()
        .filter(|&i| !keep(&expanded[i]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_stays_in_range() {
        assert_eq!(clamp_width(10), WIDTH_MIN_DIP);
        assert_eq!(clamp_width(9999), WIDTH_MAX_DIP);
        assert_eq!(dragged_width(260, -500), WIDTH_MIN_DIP);
        assert_eq!(dragged_width(260, 40), 300);
    }

    #[test]
    fn pins_are_unique_and_normalized() {
        let mut s = SidebarSetting::default();
        assert!(s.pin("C:/Work/"));
        assert!(!s.pin("c:\\work"));
        assert_eq!(s.pins, vec!["C:\\Work".to_owned()]);
        assert!(s.pin("D:"));
        assert_eq!(s.pins[1], "D:\\");
        assert!(s.is_pinned("C:\\WORK\\"));
        assert!(s.move_pin(1, 0));
        assert_eq!(s.pins[0], "D:\\");
        assert!(s.unpin("c:\\work\\"));
        assert!(!s.unpin("c:\\work"));
        assert!(!s.pin("   "));
    }

    #[test]
    fn collapse_deepest_first_and_keep_ancestors() {
        let nodes = ["C:", "C:\\a", "C:\\a\\b", "D:"];
        let out = nodes_to_collapse(&nodes, |n| *n == "C:");
        assert_eq!(out, vec![3, 2, 1]);
    }
}
