//! 이동 기록 예시 테스트 (U2 N8). 대상: BR-N-11 ~ 14, AC-01-4 (자동), AC-01-5 (기록 모델).

use winder_core::history::{HISTORY_LIMIT, HISTORY_MENU_ITEMS, History, HistoryEntry};
use winder_core::search::SearchSpec;
use winder_core::strings::{StrKey, text_with};
use winder_core::task::{ItemId, Location};

fn place(n: u16) -> HistoryEntry {
    HistoryEntry::Place(Location::Item {
        id: ItemId::new(n.to_le_bytes().to_vec()),
        name: format!("폴더 {n}"),
    })
}

fn names(entries: impl Iterator<Item = HistoryEntry>) -> Vec<String> {
    entries.map(|e| e.title()).collect()
}

fn back(history: &History) -> Vec<String> {
    names(history.back().cloned())
}

fn forward(history: &History) -> Vec<String> {
    names(history.forward().cloned())
}

/// A → B → C → D 순서로 도착한 기록 (현재 = D).
fn visited() -> History {
    let mut history = History::new();
    for n in 1..=3 {
        history.push(place(n));
    }
    history
}

/// BR-N-11: 도착 = 이전 현재 항목을 `back` 끝에 추가 + `forward` 비움.
#[test]
fn arriving_pushes_the_previous_entry_and_clears_forward() {
    let mut history = visited();
    assert_eq!(back(&history), ["폴더 1", "폴더 2", "폴더 3"]);
    assert!(history.can_go_back() && !history.can_go_forward());
    let target = history.jump(-1, place(4)).unwrap();
    assert_eq!(target, place(3));
    assert_eq!(forward(&history), ["폴더 4"]);
    history.push(place(3));
    assert_eq!(back(&history), ["폴더 1", "폴더 2", "폴더 3"]);
    assert!(!history.can_go_forward());
}

/// BR-N-11: `back` 은 최대 100개, 넘으면 가장 오래된 항목 삭제.
#[test]
fn back_keeps_at_most_one_hundred_entries() {
    assert_eq!(HISTORY_LIMIT, 100);
    let mut history = History::new();
    for n in 0..130 {
        history.push(place(n));
    }
    assert_eq!(history.back().len(), HISTORY_LIMIT);
    assert_eq!(history.back().next(), Some(&place(30)));
    assert_eq!(history.back().next_back(), Some(&place(129)));
}

/// BR-N-13: 기록 안 이동 대상 = 뒤로 |n| 번째 · 앞으로 n 번째, 없으면 없음. 도착하면 현재 + 건너뛴 항목을
/// 반대쪽 목록으로 순서대로 옮긴다.
#[test]
fn jumps_move_the_skipped_entries_to_the_other_side() {
    let mut history = visited();
    assert_eq!(history.target(-1), Some(&place(3)));
    assert_eq!(history.target(-3), Some(&place(1)));
    assert_eq!(history.target(-4), None);
    assert_eq!(history.target(0), None);
    assert_eq!(history.target(1), None);
    assert_eq!(history.target(i32::MIN), None);

    let target = history.jump(-2, place(4)).unwrap();
    assert_eq!(target, place(2));
    assert_eq!(back(&history), ["폴더 1"]);
    assert_eq!(forward(&history), ["폴더 4", "폴더 3"]);
    assert_eq!(history.target(1), Some(&place(3)));
    assert_eq!(history.target(2), Some(&place(4)));

    let target = history.jump(2, place(2)).unwrap();
    assert_eq!(target, place(4));
    assert_eq!(back(&history), ["폴더 1", "폴더 2", "폴더 3"]);
    assert!(!history.can_go_forward());

    let before = history.clone();
    assert_eq!(history.jump(-9, place(4)), None);
    assert_eq!(history, before, "대상이 없으면 바뀌지 않음");
}

/// BR-N-14: 목록 메뉴 = 그 방향 가까운 것부터 최대 20개, 값 = `HistoryJump` 인수.
#[test]
fn the_history_menu_lists_the_nearest_twenty() {
    assert_eq!(HISTORY_MENU_ITEMS, 20);
    let mut history = History::new();
    for n in 0..30 {
        history.push(place(n));
    }
    let menu = history.menu(false);
    assert_eq!(menu.len(), HISTORY_MENU_ITEMS);
    assert_eq!(menu[0], (-1, &place(29)));
    assert_eq!(menu[19], (-20, &place(10)));
    assert!(history.menu(true).is_empty());
    history.jump(-3, place(30));
    let menu = history.menu(true);
    assert_eq!(menu, [(1, &place(28)), (2, &place(29)), (3, &place(30))]);
}

/// BR-N-14: 검색 결과 항목 이름 = "검색 결과: {검색어}".
#[test]
fn search_entries_are_titled_with_the_query() {
    let entry = HistoryEntry::Search(SearchSpec {
        query: "보고서".to_owned(),
        scope: Location::ThisPc,
    });
    assert_eq!(
        entry.title(),
        text_with(StrKey::SearchResultsTitle, &["보고서"])
    );
}
