//! 폴더 트리 → 기본 보기 연결 판정 시험 (M19). 대상: BR-F-80 (클릭 · 키 입력 뒤 2초 안의 선택만 이동, 시작
//! 직후 트리 자동 선택 무시), TV-03. 같은 폴더 생략은 core `reduce` 시험이 맡는다.
//!
//! U2 (N22): 교체된 보기 상한 · 강제 해제 계획 (BR-N-47, LC-17 예시. 속성 P-10 은 `nav_prop.rs`), 되읽기 병합
//! (BR-N-20 · 21), 트리 따라가기 경로 관계 (BR-N-42).

use std::time::{Duration, Instant};

use winder_core::error::{AppError, ErrorKind};
use winder_core::view::{GroupSpec, SortKey, SortSpec, ViewMode, ViewState};
use winder_ui::nav::{
    BrowserRole, BrowserSerial, BrowserSlot, NAVIGATION_BUSY_HR, PathRelation, RETIRED_BROWSER_CAP,
    RetiredBrowser, SelectionGate, TREE_SELECTION_WINDOW, merge_read_back, needs_new_browser,
    path_relation, retire_plan,
};

/// BR-F-80: 2초.
#[test]
fn the_window_is_two_seconds() {
    assert_eq!(TREE_SELECTION_WINDOW, Duration::from_secs(2));
}

/// 시작 직후 트리가 스스로 루트를 고르는 선택 (입력 없음, 약 0.5 s 뒤 알림) 은 사용자 선택이 아니다.
#[test]
fn selection_without_input_is_ignored() {
    let gate = SelectionGate::default();
    let now = Instant::now();
    assert!(!gate.accepts(now));
    assert!(!gate.accepts(now + Duration::from_millis(500)));
}

/// 클릭 · 키 입력 뒤 2초 안 (트리는 키보드 선택을 약 0.5 s 늦게 알림, S3 실측) 은 사용자 선택.
#[test]
fn selection_within_two_seconds_of_input_is_accepted() {
    let mut gate = SelectionGate::default();
    let input = Instant::now();
    gate.note_input(input);
    assert!(gate.accepts(input));
    assert!(gate.accepts(input + Duration::from_millis(510)));
    assert!(gate.accepts(input + Duration::from_secs(2)));
    assert!(!gate.accepts(input + Duration::from_millis(2001)));
}

/// 새 입력이 오면 기준이 새로 시작된다. 입력보다 앞선 시각의 선택은 받지 않는다.
#[test]
fn the_latest_input_counts() {
    let mut gate = SelectionGate::default();
    let first = Instant::now();
    gate.note_input(first);
    let second = first + Duration::from_secs(5);
    assert!(!gate.accepts(second));
    gate.note_input(second);
    assert!(gate.accepts(second + Duration::from_secs(1)));
    assert!(!gate.accepts(first + Duration::from_secs(1)));
}

/// 표시 옵션이 바뀌어 트리를 다시 구성하면 트리가 `OnItemClick` 을 스스로 보내고 약 0.5 s 뒤 내 PC 를 고른다
/// (실측, 이슈 #16). 그 선택은 사용자 선택이 아니고, 그 뒤 진짜 입력은 다시 받는다.
#[test]
fn a_click_sent_while_rebuilding_is_forgotten() {
    let mut gate = SelectionGate::default();
    let rebuilt = Instant::now();
    gate.note_input(rebuilt);
    gate.forget_input();
    assert!(!gate.accepts(rebuilt + Duration::from_millis(500)));
    let click = rebuilt + Duration::from_secs(1);
    gate.note_input(click);
    assert!(gate.accepts(click + Duration::from_millis(500)));
}

/// 다른 시간 창 (시험 조정용).
#[test]
fn custom_window() {
    let mut gate = SelectionGate::new(Duration::from_millis(100));
    let input = Instant::now();
    gate.note_input(input);
    assert!(gate.accepts(input + Duration::from_millis(100)));
    assert!(!gate.accepts(input + Duration::from_millis(101)));
}

/// BR-F-83 · TV-07: 진행 중인 이동 때문에 거절된 이동 (ERROR_BUSY, 실측 0x800700AA) 만 새 보기로 바꿔 이동한다.
/// 다른 실패 (경로 없음 등) 는 그대로 이동 실패.
#[test]
fn only_a_busy_refusal_needs_a_new_browser() {
    assert_eq!(NAVIGATION_BUSY_HR as u32, 0x8007_00AA);
    assert!(needs_new_browser(&AppError::new(
        ErrorKind::Shell(NAVIGATION_BUSY_HR),
        "기본 보기 이동"
    )));
    for other in [
        AppError::new(ErrorKind::Shell(0x8007_0035_u32 as i32), "기본 보기 이동"),
        AppError::new(ErrorKind::Shell(0x8000_4005_u32 as i32), "기본 보기 이동"),
        AppError::io("기본 보기 이동"),
        AppError::cancelled(),
    ] {
        assert!(!needs_new_browser(&other), "{other:?}");
    }
}

/// BR-F-83 · TV-07: 교체하면 이전 보기는 교체된 보기로 남고 (감춤), 이벤트는 번호로 구분된다. 교체된 보기는
/// 이전 이동이 끝나면 빼서 없애고, 그 뒤 늦게 온 이벤트는 무시. 지금 보기는 `release` 로 빠지지 않는다.
#[test]
fn a_replaced_browser_waits_for_its_navigation_then_goes() {
    let mut slot: BrowserSlot<&str> = BrowserSlot::default();
    assert!(slot.current().is_none());
    let first = slot.reserve();
    assert!(slot.install(first, "첫 보기").is_none());
    assert_eq!(slot.current(), Some(&"첫 보기"));
    assert_eq!(slot.role(first), BrowserRole::Current);

    let second = slot.reserve();
    assert_ne!(first, second);
    assert_eq!(slot.install(second, "둘째 보기"), Some(&"첫 보기"));
    assert_eq!(slot.current(), Some(&"둘째 보기"));
    assert_eq!(slot.role(first), BrowserRole::Retired);
    assert_eq!(slot.role(second), BrowserRole::Current);
    assert_eq!(slot.retired_len(), 1);

    assert_eq!(slot.release(second), None, "지금 보기는 빼지 않음");
    assert_eq!(slot.release(first), Some("첫 보기"));
    assert_eq!(slot.role(first), BrowserRole::Gone);
    assert_eq!(slot.release(first), None);
    assert_eq!(slot.retired_len(), 0);
    assert_eq!(slot.role(BrowserSerial(99)), BrowserRole::Gone);
}

/// 응답 없는 경로에서 여러 번 교체해도 교체된 보기가 모두 남고, 창을 닫으면 지금 보기부터 모두 정리 대상.
#[test]
fn closing_takes_the_current_and_every_replaced_browser() {
    let mut slot = BrowserSlot::default();
    for name in ["가", "나", "다"] {
        let serial = slot.reserve();
        slot.install(serial, name);
    }
    assert_eq!(slot.retired_len(), 2);
    assert_eq!(slot.take_all(), ["다", "가", "나"]);
    assert!(slot.current().is_none());
    assert_eq!(slot.retired_len(), 0);
}

// ---------- U2 (N22) ----------

/// BR-N-47: pane 당 교체된 보기는 3개까지.
#[test]
fn the_retired_browser_cap_is_three() {
    assert_eq!(RETIRED_BROWSER_CAP, 3);
}

/// BR-N-47 · LC-17: 교체 4회 → 교체된 보기 4개 → 가장 오래된 1개 강제 해제 계획. 해제 뒤 남은 3개는 그대로,
/// 그 뒤 늦게 온 이벤트 (해제한 보기) 는 무시 대상 (`Gone`).
#[test]
fn the_fourth_replacement_releases_the_oldest() {
    let mut slot: BrowserSlot<&str> = BrowserSlot::default();
    let start = Instant::now();
    let mut serials = Vec::new();
    for (n, name) in ["지금", "1", "2", "3", "4"].into_iter().enumerate() {
        let serial = slot.reserve();
        serials.push(serial);
        slot.install_at(serial, name, start + Duration::from_millis(n as u64 * 10));
    }
    assert_eq!(slot.retired_len(), 4);
    let plan = slot.retire_plan(RETIRED_BROWSER_CAP);
    assert_eq!(plan, vec![serials[0]], "가장 먼저 교체된 보기 1개");
    assert_eq!(slot.release(plan[0]), Some("지금"));
    assert_eq!(slot.retired_len(), 3);
    assert!(slot.retire_plan(RETIRED_BROWSER_CAP).is_empty());
    assert_eq!(
        slot.role(serials[0]),
        BrowserRole::Gone,
        "늦은 이벤트는 무시"
    );
    assert_eq!(slot.role(serials[1]), BrowserRole::Retired);
    assert_eq!(slot.role(serials[4]), BrowserRole::Current);
}

/// 이전 이동이 끝나 먼저 해제된 보기는 계획에서 빠진다 (U1 즉시 해제와 상한이 겹치지 않음).
#[test]
fn a_finished_retired_browser_leaves_the_plan() {
    let mut slot: BrowserSlot<u8> = BrowserSlot::default();
    let start = Instant::now();
    let mut serials = Vec::new();
    for n in 0..5u8 {
        let serial = slot.reserve();
        serials.push(serial);
        slot.install_at(serial, n, start + Duration::from_millis(u64::from(n)));
    }
    assert_eq!(slot.release(serials[0]), Some(0));
    assert!(slot.retire_plan(RETIRED_BROWSER_CAP).is_empty());
}

/// `retire_plan` 예시: 입력 순서와 무관하게 교체 시각이 이른 것부터, 같은 시각이면 번호 순, 상한 이하면 빈 계획.
#[test]
fn retire_plan_orders_by_time_then_serial() {
    let t = Instant::now();
    let r = |serial: u64, ms: u64| RetiredBrowser {
        serial: BrowserSerial(serial),
        since: t + Duration::from_millis(ms),
    };
    let retired = [r(7, 30), r(3, 10), r(9, 10), r(1, 50), r(2, 40)];
    assert_eq!(
        retire_plan(&retired, 3),
        vec![BrowserSerial(3), BrowserSerial(9)]
    );
    assert_eq!(retire_plan(&retired, 0).len(), 5);
    assert!(retire_plan(&retired, 5).is_empty());
    assert!(retire_plan(&[], 3).is_empty());
}

fn view(mode: ViewMode, sort: &str, descending: bool, group: Option<&str>) -> ViewState {
    ViewState {
        mode,
        sort: SortSpec {
            key: SortKey::new(sort),
            descending,
        },
        group: group.map(|key| GroupSpec {
            key: SortKey::new(key),
            descending: false,
        }),
    }
}

/// BR-N-21: Winder 가 적용한 값 그대로면 (적용 · 대체 직후) 되읽기 없음.
#[test]
fn reading_back_the_applied_value_changes_nothing() {
    let wanted = view(ViewMode::Details, SortKey::SIZE, true, None);
    // 이 폴더엔 크기 열이 없어 이름으로 대체 적용됨 (BR-N-20).
    let applied = view(ViewMode::Details, SortKey::NAME, false, None);
    assert_eq!(merge_read_back(&wanted, &applied, &applied), None);
}

/// BR-N-20 · 21: 사용자가 바꾼 항목만 pane 값에 반영하고, 대체로 달라진 항목은 pane 값을 덮지 않는다.
#[test]
fn only_user_changed_parts_reach_the_pane_value() {
    let wanted = view(ViewMode::Details, SortKey::SIZE, true, None);
    let applied = view(ViewMode::Details, SortKey::NAME, false, None);
    // Ctrl+휠로 아이콘 크기만 바뀜: 정렬은 pane 값 (크기 내림차순) 유지.
    let read = view(ViewMode::Icons { size_px: 72 }, SortKey::NAME, false, None);
    assert_eq!(
        merge_read_back(&wanted, &applied, &read),
        Some(view(
            ViewMode::Icons { size_px: 72 },
            SortKey::SIZE,
            true,
            None
        ))
    );
    // 열 머리글 클릭 (AC-03-2): 정렬이 바뀜.
    let read = view(ViewMode::Details, SortKey::TYPE, false, None);
    assert_eq!(
        merge_read_back(&wanted, &applied, &read),
        Some(view(ViewMode::Details, SortKey::TYPE, false, None))
    );
    // 빈 공간 메뉴의 분류 방법.
    let read = view(ViewMode::Details, SortKey::NAME, false, Some(SortKey::TYPE));
    assert_eq!(
        merge_read_back(&wanted, &applied, &read),
        Some(view(
            ViewMode::Details,
            SortKey::SIZE,
            true,
            Some(SortKey::TYPE)
        ))
    );
}

/// BR-N-42 따라가기: 노드 경로가 대상의 상위인지 · 같은지 (대소문자 · 끝 `\` 무시, 이름 앞부분만 같은 건 아님).
#[test]
fn tree_path_relation() {
    let target = r"C:\Users\Me\Desktop\Work";
    assert_eq!(path_relation(r"C:\", target), PathRelation::Ancestor);
    assert_eq!(path_relation(r"c:\users", target), PathRelation::Ancestor);
    assert_eq!(
        path_relation(r"C:\Users\Me\", target),
        PathRelation::Ancestor
    );
    assert_eq!(
        path_relation(r"C:\Users\Me\Desktop\Work", target),
        PathRelation::Same
    );
    assert_eq!(
        path_relation(r"C:\users\me\desktop\work\", target),
        PathRelation::Same
    );
    assert_eq!(path_relation(r"C:\Us", target), PathRelation::Unrelated);
    assert_eq!(
        path_relation(r"C:\Users\Me\Desk", target),
        PathRelation::Unrelated
    );
    assert_eq!(path_relation(r"D:\", target), PathRelation::Unrelated);
    assert_eq!(
        path_relation(r"C:\Users\Me\Desktop\Work\Sub", target),
        PathRelation::Unrelated
    );
    assert_eq!(path_relation("", target), PathRelation::Unrelated);
    assert_eq!(
        path_relation(r"C:\한글 폴더", r"C:\한글 폴더\하위"),
        PathRelation::Ancestor
    );
}
