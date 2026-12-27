//! 검색 상태 예시 테스트 (U2 N8). 대상: BR-N-31 ~ 35, AC-11-1 · AC-11-3.

use winder_core::search::{NameQuery, SearchSource, SearchSpec, SearchState, ShownSearch};
use winder_core::task::{ItemId, Location};

fn place(n: u8, name: &str) -> Location {
    Location::Item {
        id: ItemId::new(vec![n]),
        name: name.to_owned(),
    }
}

fn spec(query: &str) -> SearchSpec {
    SearchSpec {
        query: query.to_owned(),
        scope: place(1, "문서"),
    }
}

/// BR-N-32 · 35: 검색 단계별 판정 (결과 화면 = 범위가 상대 경로 기준 · 위로 대상).
#[test]
fn search_states_report_what_is_on_screen() {
    let none = SearchState::default();
    assert_eq!(none, SearchState::None);
    assert!(!none.is_showing() && !none.is_preparing());
    assert_eq!(none.shown(), None);
    assert_eq!(none.return_to(), None);

    let showing = SearchState::Showing {
        spec: spec("보고서"),
        return_to: place(2, "작업"),
        location: place(9, "검색 결과"),
        source: SearchSource::Indexed,
    };
    assert!(showing.is_showing());
    assert_eq!(showing.shown_scope(), Some(place(1, "문서")));
    assert_eq!(showing.return_to(), Some(&place(2, "작업")));
    assert_eq!(showing.without_preparation(), showing);

    let preparing = SearchState::Preparing {
        spec: spec("새 검색"),
        return_to: place(2, "작업"),
        shown: None,
        ready: None,
    };
    assert!(preparing.is_preparing());
    assert_eq!(preparing.shown(), None);
    assert_eq!(preparing.without_preparation(), SearchState::None);
}

/// BR-N-31 · 34: 결과 화면에서 다시 검색하는 동안은 이전 결과가 보이고, 준비를 그만두면 그 결과 화면으로.
#[test]
fn cancelling_a_new_search_returns_to_the_shown_results() {
    let shown = ShownSearch {
        spec: spec("보고서"),
        location: place(9, "검색 결과"),
        source: SearchSource::Unindexed,
    };
    let preparing = SearchState::Preparing {
        spec: spec("새 검색"),
        return_to: place(2, "작업"),
        shown: Some(shown.clone()),
        ready: Some((place(10, "새 결과"), SearchSource::Indexed)),
    };
    assert_eq!(preparing.shown(), Some(shown));
    assert_eq!(
        preparing.without_preparation(),
        SearchState::Showing {
            spec: spec("보고서"),
            return_to: place(2, "작업"),
            location: place(9, "검색 결과"),
            source: SearchSource::Unindexed,
        }
    );
}

#[test]
fn name_queries_match_words_phrases_and_wildcards() {
    let hit = |query: &str, name: &str| {
        NameQuery::parse(query)
            .unwrap_or_else(|| panic!("{query}"))
            .matches(name)
    };
    assert!(hit("보고서 12월", "12월 최종 보고서.docx"));
    assert!(!hit("보고서 11월", "12월 최종 보고서.docx"));
    assert!(hit("REPORT", "my-report.txt"));
    assert!(hit("\"최종 보고서\"", "12월 최종 보고서.docx"));
    assert!(!hit("\"보고서 최종\"", "12월 최종 보고서.docx"));
    assert!(hit("*.pdf", "a.PDF") && !hit("*.pdf", "a.pdf.txt"));
    assert!(hit("a?c*e", "abcde") && !hit("a?c", "abcd"));
    assert!(hit("*b*b", "abab") && hit("**", ""));
}

#[test]
fn queries_that_need_more_than_the_name_are_left_to_windows() {
    for query in [
        "",
        "  ",
        "\"\"",
        "kind:document",
        "size:>1MB",
        "a/b",
        "a\\b",
        "a|b",
    ] {
        assert_eq!(NameQuery::parse(query), None, "{query}");
    }
}
