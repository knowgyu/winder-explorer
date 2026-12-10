//! 이름 필터 판정 (C-05, BR-N-27 · 30, LC-16, P-01).
//!
//! 같은 판정 함수 [`name_matches`] 를 기본 보기 필터와 칼럼뷰 (U4, [`filter_items`]) 가 함께 쓴다. 기본
//! 보기 항목 다시 채우기는 기본 보기가 하고 여기는 판정만 한다.

use std::collections::HashSet;
use std::sync::Arc;

use crate::path::fold_case;
use crate::task::Item;

/// 필터 판정 (BR-N-27): 필터 앞뒤 공백 제거, 빈 문자열 = 통과. 비교 이름 ([`Item::match_name`]: 확장자
/// 포함 파일 이름, 가상 항목은 표시 이름) 의 `fold_case` 가 필터의 `fold_case` 를 포함하면 통과. 와일드카드 ·
/// 정규식 없음 (`*` `?` 는 글자 그대로), 유니코드 정규화 안 함.
pub fn name_matches(item: &Item, filter: &str) -> bool {
    let filter = filter.trim();
    filter.is_empty() || fold_case(item.match_name()).contains(&fold_case(filter))
}

/// 통과 항목 인덱스 (오름차순, AC-10-2). 필터를 한 번만 접는다.
pub fn filter_items(items: &[Item], filter: &str) -> Vec<usize> {
    let filter = filter.trim();
    if filter.is_empty() {
        return (0..items.len()).collect();
    }
    let folded = fold_case(filter);
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| fold_case(item.match_name()).contains(&folded))
        .map(|(i, _)| i)
        .collect()
}

/// 통과 항목 집합 (LC-16 조건부 대안): 통과 항목의 PIDL 마지막 구간 바이트. 보기 필터 콜백은 자식 상대
/// PIDL 바이트로 조회한다. 구간을 읽을 수 없는 항목은 넣지 않는다 (콜백이 직접 판정).
pub fn pass_set(items: &[Item], filter: &str) -> HashSet<Vec<u8>> {
    filter_items(items, filter)
        .into_iter()
        .filter_map(|i| items[i].id.last_segment().map(<[u8]>::to_vec))
        .collect()
}

/// 작업 스레드가 계산한 필터 통과 집합 (LC-16). 보기 필터 콜백과 읽기 전용으로 나눠 쓴다 (`Arc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterSet {
    /// 계산에 쓴 필터 (앞뒤 공백 제거).
    pub text: String,
    /// 통과 항목의 마지막 구간 바이트.
    pub keys: Arc<HashSet<Vec<u8>>>,
    /// 계산 때 열거한 모든 항목의 마지막 구간 바이트 (여기 없는 항목 = 계산 뒤 새로 생긴 항목 = 직접 판정).
    pub seen: Arc<HashSet<Vec<u8>>>,
}

impl FilterSet {
    /// 항목 목록에서 계산한다.
    pub fn compute(items: &[Item], filter: &str) -> Self {
        Self {
            text: filter.trim().to_owned(),
            keys: Arc::new(pass_set(items, filter)),
            seen: Arc::new(
                items
                    .iter()
                    .filter_map(|item| item.id.last_segment().map(<[u8]>::to_vec))
                    .collect(),
            ),
        }
    }

    /// 집합 조회 판정 (LC-16): `Some(통과 여부)` = 계산 때 본 항목, `None` = 처음 보는 항목 (호출 측이
    /// [`name_matches`] 로 직접 판정).
    pub fn lookup(&self, segment: &[u8]) -> Option<bool> {
        if self.keys.contains(segment) {
            Some(true)
        } else if self.seen.contains(segment) {
            Some(false)
        } else {
            None
        }
    }

    /// 자식 상대 PIDL (마지막 구간) 이 통과 집합에 있는지.
    pub fn contains(&self, segment: &[u8]) -> bool {
        self.keys.contains(segment)
    }
}
