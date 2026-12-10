//! 칼럼뷰 항목 정렬 (C-05 `sort_items`, U4 BR-C-21, 속성 P-06).
//!
//! 폴더 먼저 → 기준 (이름 · 수정한 날짜 · 유형 · 크기, 방향) → 같으면 이름 → `ItemId`. 4종 밖 기준 = 이름
//! 오름차순. 이름 비교 = [`logical_cmp`] (숫자 인식, `fold_case`). Windows `StrCmpLogicalW` 는 core 순수성
//! 때문에 쓰지 않는다 (U4 tech-stack-decisions 1절).
//!
//! "폴더" = `ItemKind::Folder` (zip 은 파일과 함께 정렬, 탐색기와 같음). 방향은 기준 비교에만 적용하고
//! 폴더 먼저 · 이름 · `ItemId` 보조 비교는 항상 오름차순이다 (같은 입력 = 같은 결과).

use std::cmp::Ordering;

use crate::task::{Item, ItemKind};
use crate::view::{SortKey, SortSpec};

/// 칼럼뷰 열 정렬 (BR-C-21). 같은 입력 = 같은 결과 (전순서: 마지막 비교 = `ItemId`).
pub fn sort_items(items: &mut [Item], spec: &SortSpec) {
    items.sort_by(|a, b| item_cmp(a, b, spec));
}

/// 두 항목의 정렬 순서 ([`sort_items`] 와 같은 비교, 묶음 합치기 · 시험용).
pub fn item_cmp(a: &Item, b: &Item, spec: &SortSpec) -> Ordering {
    let folder_first = (b.kind == ItemKind::Folder).cmp(&(a.kind == ItemKind::Folder));
    folder_first
        .then_with(|| key_cmp(a, b, spec))
        .then_with(|| logical_cmp(&a.name, &b.name))
        .then_with(|| a.id.cmp(&b.id))
}

/// 기준 비교 (방향 포함). 값이 없는 항목 (`None`) 은 오름차순에서 앞. 4종 밖 기준 = 이름 오름차순.
fn key_cmp(a: &Item, b: &Item, spec: &SortSpec) -> Ordering {
    let ordering = match spec.key.as_str() {
        SortKey::NAME => logical_cmp(&a.name, &b.name),
        SortKey::DATE_MODIFIED => a.modified.cmp(&b.modified),
        SortKey::TYPE => match (&a.type_text, &b.type_text) {
            (Some(x), Some(y)) => logical_cmp(x, y),
            (x, y) => x.is_some().cmp(&y.is_some()),
        },
        SortKey::SIZE => a.size.cmp(&b.size),
        _ => return logical_cmp(&a.name, &b.name),
    };
    if spec.descending {
        ordering.reverse()
    } else {
        ordering
    }
}

/// 숫자 인식 이름 비교 (`a2 < a10`, 대소문자 무시). 전순서: 글자 단위 비교 (숫자 구간 = 수 값, 구두점 ·
/// 공백 < 숫자 < 그 밖 글자, 그 밖 글자 = `fold_case` 값) 가 같으면 원래 문자열 순서 (`"A" < "a"`,
/// `"a1" < "a01"`).
pub fn logical_cmp(a: &str, b: &str) -> Ordering {
    let mut x = Tokens::new(a);
    let mut y = Tokens::new(b);
    loop {
        match (x.next(), y.next()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => {
                let ordering = p.cmp(&q);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

/// 비교 단위. 순서 = 구두점 · 공백 < 숫자 구간 < 그 밖 글자 (변형 선언 순서).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Token<'a> {
    /// ASCII 구두점 · 공백 · 제어 문자 (탐색기처럼 글자보다 앞).
    Punct(char),
    /// 숫자 구간 (앞 0 을 뗀 자리 수, 앞 0 을 뗀 숫자). 자리 수가 같으면 글자 순서 = 수 값 순서.
    Number(usize, &'a str),
    /// 그 밖 글자 (`fold_case` 값).
    Letter(char),
}

/// 문자열을 비교 단위로 나눈다 (할당 없음).
struct Tokens<'a> {
    rest: &'a str,
}

impl<'a> Tokens<'a> {
    fn new(text: &'a str) -> Self {
        Self { rest: text }
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        let c = self.rest.chars().next()?;
        if c.is_ascii_digit() {
            let end = self
                .rest
                .find(|ch: char| !ch.is_ascii_digit())
                .unwrap_or(self.rest.len());
            let digits = &self.rest[..end];
            self.rest = &self.rest[end..];
            let significant = digits.trim_start_matches('0');
            return Some(Token::Number(significant.len(), significant));
        }
        self.rest = &self.rest[c.len_utf8()..];
        if c.is_ascii() && !c.is_ascii_alphanumeric() {
            Some(Token::Punct(c))
        } else {
            Some(Token::Letter(fold_char(c)))
        }
    }
}

/// 글자 1개의 `path::fold_case` 값 (대문자가 1글자일 때만 바꿈).
fn fold_char(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}
