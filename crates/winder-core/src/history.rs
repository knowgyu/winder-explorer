//! pane 이동 기록 (C-03, BR-N-11 ~ 14, P-02 ~ P-04).
//!
//! 현재 위치는 pane 의 `location` (+ 검색 결과 화면이면 검색) 이 맡고 기록에는 없다. `back` 끝 · `forward`
//! 끝이 현재에서 가장 가까운 항목이다. 기록은 도착 때만 바뀐다 (요청 · 실패 · 취소 · 같은 위치 도착은
//! 바꾸지 않음, BR-N-12): 호출 측 (`reduce`) 이 도착 때만 [`History::push`] · [`History::jump`] 를 부른다.

use std::collections::VecDeque;

use crate::search::SearchSpec;
use crate::strings::{StrKey, text_with};
use crate::task::Location;

/// `back` 최대 항목 수 (BR-N-11). 넘으면 가장 오래된 항목 삭제.
pub const HISTORY_LIMIT: usize = 100;

/// 기록 목록 메뉴의 한 방향 최대 항목 수 (BR-N-14).
pub const HISTORY_MENU_ITEMS: usize = 20;

/// 기록 항목 (BR-N-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryEntry {
    /// 위치 (다시 가면 저장된 셸 항목으로 바로 이동, 경로 재해석 없음).
    Place(Location),
    /// 검색 결과 화면 (다시 가면 같은 검색을 다시 실행).
    Search(SearchSpec),
}

impl HistoryEntry {
    /// 목록 메뉴 표시 이름 (BR-N-14): 위치 표시 이름 또는 "검색 결과: {검색어}".
    pub fn title(&self) -> String {
        match self {
            HistoryEntry::Place(location) => location.display_name().to_owned(),
            HistoryEntry::Search(spec) => text_with(StrKey::SearchResultsTitle, &[&spec.query]),
        }
    }
}

/// 이동 기록 (`back` 은 최대 [`HISTORY_LIMIT`] 개).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    back: VecDeque<HistoryEntry>,
    forward: Vec<HistoryEntry>,
}

impl History {
    /// 빈 기록.
    pub fn new() -> Self {
        Self::default()
    }

    /// 뒤로 목록 (오래된 것부터, 끝 = 바로 이전).
    pub fn back(&self) -> impl ExactSizeIterator<Item = &HistoryEntry> + DoubleEndedIterator {
        self.back.iter()
    }

    /// 앞으로 목록 (먼 것부터, 끝 = 바로 다음).
    pub fn forward(&self) -> impl ExactSizeIterator<Item = &HistoryEntry> + DoubleEndedIterator {
        self.forward.iter()
    }

    /// 뒤로 갈 곳이 있는지 (버튼 활성, BR-N-17).
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// 앞으로 갈 곳이 있는지 (버튼 활성, BR-N-17).
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// 일반 도착 (BR-N-11): 이전 현재 항목을 `back` 끝에 추가하고 `forward` 를 비운다. `back` 이 한도를
    /// 넘으면 가장 오래된 항목부터 삭제.
    pub fn push(&mut self, previous: HistoryEntry) {
        self.back.push_back(previous);
        self.forward.clear();
        self.trim();
    }

    /// 기록 안 이동 대상 (BR-N-13): `n < 0` = 뒤로 `|n|` 번째, `n > 0` = 앞으로 `n` 번째. 없으면 `None`.
    pub fn target(&self, n: i32) -> Option<&HistoryEntry> {
        let steps = usize::try_from(n.unsigned_abs()).ok()?;
        if steps == 0 {
            return None;
        }
        if n < 0 {
            self.back
                .len()
                .checked_sub(steps)
                .and_then(|i| self.back.get(i))
        } else {
            self.forward
                .len()
                .checked_sub(steps)
                .and_then(|i| self.forward.get(i))
        }
    }

    /// 기록 안 이동 도착 (BR-N-13): 대상까지의 항목과 현재 항목을 반대쪽 목록으로 순서대로 옮기고 대상을
    /// 돌려준다 (새 현재 항목). 대상이 없으면 아무것도 바꾸지 않고 `None`.
    ///
    /// 예: `back = [A, B, C]`, 현재 `D`, `jump(-2)` → 대상 `B`, `back = [A]`, `forward = [D, C]`.
    pub fn jump(&mut self, n: i32, current: HistoryEntry) -> Option<HistoryEntry> {
        self.target(n)?;
        let steps = usize::try_from(n.unsigned_abs()).ok()?;
        let target = if n < 0 {
            let mut moved: Vec<HistoryEntry> = self.back.split_off(self.back.len() - steps).into();
            let target = moved.remove(0);
            self.forward.push(current);
            self.forward.extend(moved.into_iter().rev());
            target
        } else {
            let mut moved = self.forward.split_off(self.forward.len() - steps);
            let target = moved.remove(0);
            self.back.push_back(current);
            self.back.extend(moved.into_iter().rev());
            target
        };
        self.trim();
        Some(target)
    }

    /// 목록 메뉴 항목 (BR-N-14): `forward = false` 면 뒤로 방향, 가까운 것부터 최대
    /// [`HISTORY_MENU_ITEMS`] 개. 값 = (`HistoryJump` 인수, 항목).
    pub fn menu(&self, forward: bool) -> Vec<(i32, &HistoryEntry)> {
        let items: Vec<&HistoryEntry> = if forward {
            self.forward.iter().rev().collect()
        } else {
            self.back.iter().rev().collect()
        };
        items
            .into_iter()
            .take(HISTORY_MENU_ITEMS)
            .zip(1i32..)
            .map(|(entry, k)| (if forward { k } else { -k }, entry))
            .collect()
    }

    fn trim(&mut self) {
        while self.back.len() > HISTORY_LIMIT {
            self.back.pop_front();
        }
    }
}
