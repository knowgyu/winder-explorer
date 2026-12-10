//! 이름 필터 예시 테스트 (U2 N8). 대상: BR-N-27 · 30, AC-10-1 · AC-10-2 (예시), LC-16 (집합 계산).

use winder_core::filter::{FilterSet, filter_items, name_matches, pass_set};
use winder_core::task::{Item, ItemId, ItemKind};

fn shitem(payload: &[u8]) -> Vec<u8> {
    let mut bytes = u16::try_from(payload.len() + 2)
        .unwrap()
        .to_le_bytes()
        .to_vec();
    bytes.extend_from_slice(payload);
    bytes
}

fn item(n: u8, name: &str, file_name: Option<&str>) -> Item {
    let segments = [shitem(b"PC"), shitem(&[n])];
    Item {
        id: ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap(),
        name: name.to_owned(),
        is_folder: file_name.is_none(),
        icon: None,
        file_name: file_name.map(str::to_owned),
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(file_name.is_none()),
    }
}

fn items() -> Vec<Item> {
    vec![
        item(0, "보고서", Some("보고서.DOCX")),
        item(1, "Report", Some("Report.pdf")),
        item(2, "사진", Some("사진")),
        item(3, "제어판", None),
        item(4, "a*b?", Some("a*b?.txt")),
        item(5, "ReadMe", Some("readme.md")),
    ]
}

/// BR-N-27: 빈 필터 (공백만 포함) = 모두 통과.
#[test]
fn an_empty_filter_passes_everything() {
    let all = items();
    for filter in ["", "   ", "\t"] {
        assert_eq!(
            filter_items(&all, filter),
            (0..all.len()).collect::<Vec<_>>()
        );
        assert!(all.iter().all(|i| name_matches(i, filter)));
    }
}

/// BR-N-27 · AC-10-1: 대소문자 무시 부분 일치, 비교 이름 = 확장자 포함 파일 이름 (확장명 표시 설정과 무관),
/// 가상 항목 = 표시 이름, `*` `?` 는 글자 그대로, 앞뒤 공백 무시.
#[test]
fn filters_match_file_names_case_insensitively() {
    let all = items();
    assert_eq!(filter_items(&all, "re"), [1, 5]);
    assert_eq!(filter_items(&all, " RE "), [1, 5]);
    assert_eq!(filter_items(&all, ".docx"), [0]);
    assert_eq!(filter_items(&all, "보고"), [0]);
    assert_eq!(filter_items(&all, "제어"), [3]);
    assert_eq!(filter_items(&all, "*"), [4]);
    assert_eq!(filter_items(&all, "a*b?"), [4]);
    assert_eq!(filter_items(&all, "r*"), Vec::<usize>::new());
    assert_eq!(filter_items(&all, "md"), [5]);
    assert!(!name_matches(&all[1], "report.doc"));
    assert!(name_matches(&all[1], "PORT.P"));
}

/// LC-16 (조건부 대안): 통과 집합 = 통과 항목 PIDL 마지막 구간 바이트, 보기 콜백은 자식 상대 PIDL 로 조회.
#[test]
fn the_pass_set_holds_the_last_segment_of_passing_items() {
    let all = items();
    let set = pass_set(&all, "re");
    assert_eq!(set.len(), 2);
    assert!(set.contains(&shitem(&[1])));
    assert!(set.contains(&shitem(&[5])));
    let computed = FilterSet::compute(&all, "  re ");
    assert_eq!(computed.text, "re");
    assert!(computed.contains(&shitem(&[5])));
    assert!(!computed.contains(&shitem(&[0])));
    let malformed = Item {
        id: ItemId::new(vec![9]),
        ..item(9, "re", None)
    };
    assert!(pass_set(&[malformed], "re").is_empty());
}

/// LC-16: 계산 때 본 항목은 집합 조회로 판정, 처음 보는 항목 (계산 뒤 생김) 은 `None` (직접 판정).
#[test]
fn the_lookup_separates_known_failures_from_new_items() {
    let all = items();
    let set = FilterSet::compute(&all, "re");
    assert_eq!(set.lookup(&shitem(&[1])), Some(true));
    assert_eq!(set.lookup(&shitem(&[0])), Some(false));
    assert_eq!(set.lookup(&shitem(&[42])), None);
    assert_eq!(set.seen.len(), all.len());
}
