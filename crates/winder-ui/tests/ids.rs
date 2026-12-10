//! 자동화 식별자 시험 (M19, 계획 1절 "자동화 친화" 규칙): 창 클래스 이름 = `Winder.<Component>`, 컨트롤 ID 는
//! 겹치지 않고 값이 고정 (시험 자동화가 기대하는 값). U3 (계획 Step O15, AC-08-2 · BR-O-41): 명령 모음 파일 조작
//! 단추 7개 (Windows 11 탐색기 순서) · 이름 편집 상자 (U4 예약) · 닫는 중 · 측정 타이머.

use std::collections::HashSet;

use winder_ui::ids::*;
use winder_ui::layout::MAX_BANNER_ROWS;

#[test]
fn class_names_follow_the_rule() {
    let mut seen = HashSet::new();
    for name in CLASS_NAMES {
        let component = name.strip_prefix("Winder.").expect(name);
        assert!(!component.is_empty() && component.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(seen.insert(name), "중복 {name}");
    }
    assert_eq!(CLASS_MAIN_WINDOW, "Winder.MainWindow");
    assert_eq!(CLASS_ADDRESS_BAR, "Winder.AddressBar");
    assert_eq!(CLASS_SEARCH_BOX, "Winder.SearchBox");
    assert_eq!(CLASS_NAV_BUTTONS, "Winder.NavButtons");
    assert_eq!(CLASS_COMPLETION_LIST, "Winder.CompletionList");
    // U4 (계획 Step C12 · C15).
    assert_eq!(CLASS_COLUMN_VIEW, "Winder.ColumnView");
    assert_eq!(CLASS_SIDE_PANEL, "Winder.SidePanel");
    assert_eq!(CLASS_SIDE_DIVIDER, "Winder.SideDivider");
    assert_eq!(CLASS_PREVIEW_SLOT, "Winder.PreviewSlot");
    assert_eq!(CLASS_NAMES.len(), 13);
}

/// U4 (계획 Step C15): 칼럼뷰 창 · 오른쪽 패널 · 경계 · 메뉴 항목 · 타이머 값 고정, 서로 다름.
#[test]
fn u4_ids_are_fixed() {
    assert_eq!(IDC_COLUMN_VIEW_FIRST, 160);
    assert_eq!(IDC_SIDE_PANEL, 103);
    assert_eq!(IDC_SIDE_DIVIDER, 104);
    assert_eq!(IDC_VIEW_MENU_COLUMN, 609);
    assert_eq!(IDC_SHOW_MENU_PREVIEW_PANE, 638);
    assert_eq!(IDC_SHOW_MENU_DETAILS_PANE, 639);
    assert_eq!(IDC_NAME_EDIT, 401);
    let timers = [
        TIMER_PREVIEW_SETTLE,
        TIMER_PREVIEW_WATCH,
        TIMER_COLUMN_RESCAN,
        TIMER_SELECTION_READ,
        TIMER_CLOSE_EXIT_CONFIRM,
        TIMER_CLOSE_REF_WARN,
        TIMER_OPS_MEASURE,
    ];
    assert_eq!(TIMER_PREVIEW_SETTLE, 0x5A01);
    assert_eq!(TIMER_PREVIEW_WATCH, 0x5A02);
    assert_eq!(TIMER_COLUMN_RESCAN, 0x5A03);
    assert_eq!(TIMER_SELECTION_READ, 0x5A10);
    let unique: HashSet<usize> = timers.iter().copied().collect();
    assert_eq!(unique.len(), timers.len());
    // 주 창 내부 타이머 (U1 · U2: 1 · 2 · 10 ~ 13 · 40 · 0x5701 ~ 0x5703 · 0x5801) 와 겹치지 않는 범위.
    assert!(timers.iter().all(|&t| t >= 0x5800), "{timers:?}");
    assert!(
        !timers
            .iter()
            .any(|t| (0x5701..=0x5703).contains(t) || *t == 0x5801)
    );
}

/// U3 명령 모음 파일 조작 단추: 값 고정, 표 순서 = Windows 11 탐색기 순서 (새 폴더 · 잘라내기 · 복사 · 붙여넣기 ·
/// 이름 바꾸기 · 삭제 · 속성, BR-O-41), 서로 다르고 U2 명령 모음 단추와 겹치지 않음.
#[test]
fn file_op_buttons_are_fixed_and_in_explorer_order() {
    assert_eq!(IDC_TOOLBAR_NEW_FOLDER, 250);
    assert_eq!(IDC_TOOLBAR_CUT, 251);
    assert_eq!(IDC_TOOLBAR_COPY, 252);
    assert_eq!(IDC_TOOLBAR_PASTE, 253);
    assert_eq!(IDC_TOOLBAR_RENAME, 254);
    assert_eq!(IDC_TOOLBAR_DELETE, 255);
    assert_eq!(IDC_TOOLBAR_PROPERTIES, 256);
    assert_eq!(
        IDC_TOOLBAR_FILE_OPS,
        [
            IDC_TOOLBAR_NEW_FOLDER,
            IDC_TOOLBAR_CUT,
            IDC_TOOLBAR_COPY,
            IDC_TOOLBAR_PASTE,
            IDC_TOOLBAR_RENAME,
            IDC_TOOLBAR_DELETE,
            IDC_TOOLBAR_PROPERTIES,
        ]
    );
    assert_eq!(
        IDC_TOOLBAR_FILE_OPS.len(),
        winder_ui::layout::FILE_BUTTON_COUNT
    );
    let unique: HashSet<u16> = IDC_TOOLBAR_FILE_OPS.iter().copied().collect();
    assert_eq!(unique.len(), IDC_TOOLBAR_FILE_OPS.len());
    for u2 in [
        IDC_TOOLBAR_VIEW,
        IDC_TOOLBAR_SORT,
        IDC_TOOLBAR_GROUP,
        IDC_TOOLBAR_SHOW,
        IDC_TOOLBAR_VERIFY,
    ] {
        assert!(!unique.contains(&u2), "{u2}");
    }
    assert_eq!(IDC_NAME_EDIT, 401);
}

/// U3 타이머 번호: 서로 다르고 주 창 내부 타이머 (작은 번호, pane 별 범위 포함) 와 겹치지 않는 범위.
#[test]
fn u3_timer_ids_are_distinct() {
    let timers = [
        TIMER_CLOSE_EXIT_CONFIRM,
        TIMER_CLOSE_REF_WARN,
        TIMER_OPS_MEASURE,
    ];
    assert_eq!(TIMER_CLOSE_EXIT_CONFIRM, 0x5901);
    assert_eq!(TIMER_CLOSE_REF_WARN, 0x5902);
    assert_eq!(TIMER_OPS_MEASURE, 0x5802);
    let unique: HashSet<usize> = timers.iter().copied().collect();
    assert_eq!(unique.len(), timers.len());
    assert!(timers.iter().all(|&t| t >= 0x100), "{timers:?}");
}

/// 고정 값 (바꾸면 자동화 시험이 깨진다).
#[test]
fn control_ids_are_fixed() {
    assert_eq!(IDC_TOOLBAR_VERIFY, 201);
    assert_eq!(IDC_BANNER_CLOSE_FIRST, 300);
    assert_eq!(IDC_VERIFY_MENU_FIRST, 500);
    assert_eq!(IDC_VERIFY_MENU_PALETTE, 520);
    // U2 입력 (N19 · N20).
    assert_eq!(IDC_NAV_BUTTONS_FIRST, 130);
    assert_eq!(IDC_ADDRESS_BAR_FIRST, 140);
    assert_eq!(IDC_SEARCH_BOX_FIRST, 150);
    assert_eq!(IDC_TOOLBAR_VIEW, 202);
    assert_eq!(IDC_TOOLBAR_SORT, 203);
    assert_eq!(IDC_TOOLBAR_GROUP, 204);
    assert_eq!(IDC_TOOLBAR_SHOW, 205);
    assert_eq!(IDC_NAV_BACK, 210);
    assert_eq!(IDC_NAV_FORWARD, 211);
    assert_eq!(IDC_NAV_UP, 212);
    assert_eq!(IDC_NAV_REFRESH, 213);
    assert_eq!(IDC_ADDRESS_EDIT, 230);
    assert_eq!(IDC_SEARCH_EDIT, 240);
}

/// pane · 배너 줄 · TV 항목 · 메뉴 항목별로 늘어나는 범위까지 서로 겹치지 않는다 (pane 4개, 배너 최대 줄,
/// TV 7개, U2 명령 모음 · 기록 · 구간 메뉴).
#[test]
fn control_id_ranges_do_not_overlap() {
    let mut ids: Vec<u16> = vec![
        IDC_TOOLBAR_HOST,
        IDC_BANNER_HOST,
        IDC_STATUS_BAR,
        IDC_TOOLBAR_VERIFY,
        IDC_VERIFY_MENU_PALETTE,
        // U3 (O12): 이름 편집 상자 (U4 칼럼뷰).
        IDC_NAME_EDIT,
        // U4 (C12): 오른쪽 패널 · 경계, 보기 9번째 · 표시 메뉴 2항목.
        IDC_SIDE_PANEL,
        IDC_SIDE_DIVIDER,
        IDC_VIEW_MENU_COLUMN,
        IDC_SHOW_MENU_PREVIEW_PANE,
        IDC_SHOW_MENU_DETAILS_PANE,
    ];
    ids.extend((0..4).map(|pane| IDC_COLUMN_VIEW_FIRST + pane));
    // U3 (O12): 명령 모음 파일 조작 단추 7개.
    ids.extend(IDC_TOOLBAR_FILE_OPS);
    ids.extend((0..4).map(|pane| IDC_PANE_STATUS_FIRST + pane));
    ids.extend((0..MAX_BANNER_ROWS as u16).map(|row| IDC_BANNER_CLOSE_FIRST + row));
    ids.extend(
        (0..winder_core::verify::TvId::ALL.len() as u16).map(|tv| IDC_VERIFY_MENU_FIRST + tv),
    );
    // U2 입력: pane 별 창, 명령 모음 단추, 이동 버튼, Edit, 메뉴 범위 (각 범위 전체).
    for first in [
        IDC_NAV_BUTTONS_FIRST,
        IDC_ADDRESS_BAR_FIRST,
        IDC_SEARCH_BOX_FIRST,
    ] {
        ids.extend((0..4).map(|pane| first + pane));
    }
    ids.extend([
        IDC_TOOLBAR_VIEW,
        IDC_TOOLBAR_SORT,
        IDC_TOOLBAR_GROUP,
        IDC_TOOLBAR_SHOW,
        IDC_NAV_BACK,
        IDC_NAV_FORWARD,
        IDC_NAV_UP,
        IDC_NAV_REFRESH,
        IDC_ADDRESS_EDIT,
        IDC_SEARCH_EDIT,
    ]);
    ids.extend((0..9).map(|n| IDC_VIEW_MENU_FIRST + n));
    ids.extend((0..7).map(|n| IDC_SORT_MENU_FIRST + n));
    ids.extend((0..8).map(|n| IDC_GROUP_MENU_FIRST + n));
    ids.extend((0..2).map(|n| IDC_SHOW_MENU_FIRST + n));
    ids.extend((0..40).map(|n| IDC_HISTORY_MENU_FIRST + n));
    ids.extend((0..200).map(|n| IDC_CRUMB_OVERFLOW_MENU_FIRST + n));
    ids.extend((0..CRUMB_MENU_MAX).map(|n| IDC_CRUMB_MENU_FIRST + n));
    let unique: HashSet<u16> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
    assert!(ids.iter().all(|&id| id != 0));
}
