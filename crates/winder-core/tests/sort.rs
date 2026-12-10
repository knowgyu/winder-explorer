//! 칼럼뷰 정렬 예시 테스트 (U4 계획 Step C4). 대상: BR-C-21 (C-05 `sort_items` · `logical_cmp`), AC-13-5 순서.
//!
//! 탐색기 순서 사례 (숫자 · 한글 · 대소문자 · 폴더 먼저) 와 Windows `StrCmpLogicalW` 와 다른 사례 기록.

mod common;

use std::cmp::Ordering;

use common::column_item;
use winder_core::sort::{item_cmp, logical_cmp, sort_items};
use winder_core::task::{FileTime, Item, ItemId, ItemKind};
use winder_core::view::{SortKey, SortSpec};

fn sorted(names: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    names.sort_by(|a, b| logical_cmp(a, b));
    names
}

fn item(n: u8, name: &str, kind: ItemKind) -> Item {
    column_item(&ItemId::new(vec![n]), name, kind)
}

fn names(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.name.as_str()).collect()
}

fn spec(key: &str, descending: bool) -> SortSpec {
    SortSpec {
        key: SortKey::new(key),
        descending,
    }
}

/// BR-C-21: 숫자 구간 = 수 값 (`a2 < a10`), 대소문자 무시 (같으면 원래 문자열 순서로 고정), 구두점 · 공백 <
/// 숫자 < 글자, 한글 = 글자 (코드 순서).
#[test]
fn names_compare_like_the_explorer() {
    assert_eq!(
        sorted(&["a10", "a2", "a1", "A3"]),
        ["a1", "a2", "A3", "a10"]
    );
    assert_eq!(
        sorted(&["보고서 10", "보고서 2", "보고서 1", "가나", "보고서"]),
        ["가나", "보고서", "보고서 1", "보고서 2", "보고서 10"]
    );
    assert_eq!(sorted(&["b", "B", "a", "A"]), ["A", "a", "B", "b"]);
    assert_eq!(
        sorted(&["file", "_tmp", "10", "9", " x", "Zeta"]),
        [" x", "_tmp", "9", "10", "file", "Zeta"]
    );
    assert_eq!(
        sorted(&["x2y10", "x2y9", "x10y1", "x2"]),
        ["x2", "x2y9", "x2y10", "x10y1"]
    );
    // 아주 긴 숫자 (u64 범위 밖) 도 자리 수로 비교.
    assert_eq!(
        sorted(&["n123456789012345678901234567890", "n99"]),
        ["n99", "n123456789012345678901234567890"]
    );
    assert_eq!(logical_cmp("abc", "abc"), Ordering::Equal);
    assert_eq!(
        logical_cmp("Straße", "STRASSE").reverse(),
        logical_cmp("STRASSE", "Straße")
    );
}

/// BR-C-21: 폴더 먼저 (zip 은 파일과 함께), 기준 · 방향은 같은 묶음 안에서만, 같으면 이름 → `ItemId`.
#[test]
fn folders_come_first_then_the_key_then_name_and_id() {
    let mut items = vec![
        item(1, "zz", ItemKind::File),
        item(2, "b.zip", ItemKind::Zip),
        item(3, "Z folder", ItemKind::Folder),
        item(4, "a folder", ItemKind::Folder),
        item(5, "a", ItemKind::File),
        item(6, "a", ItemKind::File),
    ];
    sort_items(&mut items, &SortSpec::default());
    assert_eq!(
        names(&items),
        ["a folder", "Z folder", "a", "a", "b.zip", "zz"]
    );
    assert_eq!(items[2].id, ItemId::new(vec![5]));
    sort_items(&mut items, &spec(SortKey::NAME, true));
    assert_eq!(
        names(&items),
        ["Z folder", "a folder", "zz", "b.zip", "a", "a"]
    );
    // 같은 이름 = ItemId 오름차순 (방향과 무관).
    assert_eq!(items[4].id, ItemId::new(vec![5]));
}

/// BR-C-21: 수정한 날짜 · 유형 · 크기 기준 (값 없음 = 오름차순 앞), 4종 밖 기준 = 이름 오름차순 (방향 무시).
#[test]
fn date_type_size_and_unknown_keys() {
    let mut a = item(1, "a", ItemKind::File);
    let mut b = item(2, "b", ItemKind::File);
    let mut c = item(3, "c", ItemKind::File);
    a.modified = Some(FileTime(30));
    b.modified = Some(FileTime(10));
    c.modified = None;
    a.size = Some(5);
    b.size = Some(500);
    c.size = Some(50);
    a.type_text = Some("텍스트 문서".to_owned());
    b.type_text = Some("PNG 파일".to_owned());
    c.type_text = None;
    let all = vec![a, b, c];
    let order = |key: &str, descending: bool| {
        let mut items = all.clone();
        sort_items(&mut items, &spec(key, descending));
        names(&items).join("")
    };
    assert_eq!(order(SortKey::DATE_MODIFIED, false), "cba");
    assert_eq!(order(SortKey::DATE_MODIFIED, true), "abc");
    assert_eq!(order(SortKey::SIZE, false), "acb");
    assert_eq!(order(SortKey::SIZE, true), "bca");
    assert_eq!(order(SortKey::TYPE, false), "cba");
    assert_eq!(order(SortKey::TYPE, true), "abc");
    assert_eq!(order("System.Author", true), "abc");
    assert_eq!(
        item_cmp(&all[0], &all[1], &spec(SortKey::SIZE, false)),
        Ordering::Less
    );
}

/// Windows `StrCmpLogicalW` (탐색기 이름 순서) 와 다를 수 있는 사례 기록 (BR-C-21 "드문 차이 허용"). 이 시험은
/// Winder 결과를 고정하고, 주석에 Windows 결과 (단어 정렬 · 지역 규칙) 를 적는다.
#[test]
fn differences_from_strcmplogicalw_are_recorded() {
    // 1. 하이픈 · 작은따옴표: Windows 단어 정렬은 무시 ("a-b" ~ "ab" → "aa" < "a-b"). Winder = 구두점 (글자 앞).
    assert_eq!(sorted(&["aa", "a-b"]), ["a-b", "aa"]);
    // 2. 앞 0: 수 값이 같으면 Winder = 원래 문자열 순서 ("a01" < "a1"). Windows 는 지역 · 버전에 따라 다름.
    assert_eq!(sorted(&["a1", "a01"]), ["a01", "a1"]);
    // 3. 전각 숫자: Windows = 숫자로 비교 ("ａ２" < "ａ１０"). Winder = 글자 (ASCII 숫자만 수 값).
    assert_eq!(sorted(&["x１０", "x２"]), ["x１０", "x２"]);
    // 4. 한글 · 지역 정렬: Windows = 지역 규칙 (한글 자모 · 기호 가중치). Winder = 대문자 접기 뒤 코드 순서.
    assert_eq!(sorted(&["나", "가", "ㄱ"]), ["ㄱ", "가", "나"]);
    // 5. 구두점 사이 순서: Winder = ASCII 코드 순서 ("!" < "_"), Windows = 지역 기호 가중치.
    assert_eq!(sorted(&["_a", "!a"]), ["!a", "_a"]);
}
