//! 보기 상태 · 표시 옵션 예시 테스트 (U2 N8). 대상: BR-N-18 ~ 23 · 25 · 26, AC-03-1 ~ 4. U4: `ViewMode::Column` (BR-C-16).

use winder_core::strings::{StrKey, text};
use winder_core::view::{
    DisplayOption, DisplayOptions, GroupSpec, ICON_EXTRA_LARGE, ICON_LARGE, ICON_MEDIUM,
    ICON_SMALL, SortKey, SortSpec, ViewMode, ViewState,
};

/// BR-N-22: 탐색기 8종 = Ctrl+Shift+1 ~ 8 순서 (아이콘 256 · 96 · 48 · 16, 목록, 자세히, 타일, 내용).
#[test]
fn there_are_eight_standard_view_modes() {
    assert_eq!(
        (ICON_EXTRA_LARGE, ICON_LARGE, ICON_MEDIUM, ICON_SMALL),
        (256, 96, 48, 16)
    );
    let modes: Vec<ViewMode> = (1..=8).filter_map(ViewMode::standard).collect();
    assert_eq!(
        modes,
        [
            ViewMode::Icons { size_px: 256 },
            ViewMode::Icons { size_px: 96 },
            ViewMode::Icons { size_px: 48 },
            ViewMode::Icons { size_px: 16 },
            ViewMode::List,
            ViewMode::Details,
            ViewMode::Tiles,
            ViewMode::Content,
        ]
    );
    assert_eq!(ViewMode::standard(0), None);
    assert_eq!(ViewMode::standard(9), None);
    let labels: Vec<String> = ViewMode::STANDARD.iter().map(|m| m.label()).collect();
    let keys = [
        StrKey::ViewExtraLargeIcons,
        StrKey::ViewLargeIcons,
        StrKey::ViewMediumIcons,
        StrKey::ViewSmallIcons,
        StrKey::ViewList,
        StrKey::ViewDetails,
        StrKey::ViewTiles,
        StrKey::ViewContent,
    ];
    assert_eq!(labels, keys.map(|k| text(k).to_owned()));
    // U4 BR-C-16: 칼럼뷰 = 9번째 (표준 8종 · Ctrl+Shift+1 ~ 8 밖, Ctrl+Shift+9 는 키 표의 `ViewColumn`).
    assert!(!ViewMode::STANDARD.contains(&ViewMode::Column));
    assert_eq!(ViewMode::Column.label(), text(StrKey::ViewColumn));
    assert_eq!(ViewMode::Column.label(), "칼럼");
    // Ctrl+마우스 휠로 바뀐 그 밖의 크기도 보존 (표준 이름이 아님).
    let custom = ViewMode::Icons { size_px: 72 };
    assert!(!ViewMode::STANDARD.contains(&custom));
    assert!(custom.label().contains("72"));
}

/// BR-N-18: 새 pane 기본값 = 자세히 · 이름 오름차순 · 그룹 없음.
#[test]
fn a_new_pane_shows_details_sorted_by_name() {
    let view = ViewState::default();
    assert_eq!(view.mode, ViewMode::Details);
    assert_eq!(
        view.sort,
        SortSpec {
            key: SortKey::new("System.ItemNameDisplay"),
            descending: false,
        }
    );
    assert_eq!(view.group, None);
}

/// BR-N-20: 정렬 · 그룹 기준 열이 없는 폴더에서는 그 폴더만 이름 오름차순 · 그룹 없음 (pane 값은 그대로).
#[test]
fn missing_columns_fall_back_only_for_that_folder() {
    let view = ViewState {
        mode: ViewMode::Tiles,
        sort: SortSpec {
            key: SortKey::new(SortKey::SIZE),
            descending: true,
        },
        group: Some(GroupSpec {
            key: SortKey::new(SortKey::TYPE),
            descending: false,
        }),
    };
    assert_eq!(view.for_folder(|_| true), view);
    let without_size = view.for_folder(|key| key.as_str() != SortKey::SIZE);
    assert_eq!(without_size.mode, ViewMode::Tiles);
    assert_eq!(without_size.sort, SortSpec::default());
    assert_eq!(without_size.group, view.group);
    let nothing = view.for_folder(|_| false);
    assert_eq!(nothing.sort, SortSpec::default());
    assert_eq!(nothing.group, None);
    assert_eq!(view.sort.key.as_str(), SortKey::SIZE, "pane 값은 그대로");
}

/// BR-N-23: 명령 모음 정렬 · 그룹 기준 4가지 (이름 · 수정한 날짜 · 유형 · 크기), 다른 속성은 셸 이름.
#[test]
fn the_sort_menu_has_four_named_keys() {
    let labels: Vec<Option<&str>> = SortKey::MENU
        .iter()
        .map(|p| SortKey::new(*p).label())
        .collect();
    assert_eq!(
        labels,
        [
            Some(text(StrKey::SortName)),
            Some(text(StrKey::SortDateModified)),
            Some(text(StrKey::SortType)),
            Some(text(StrKey::SortSize)),
        ]
    );
    assert_eq!(SortKey::new("System.Author").label(), None);
    assert_eq!(SortKey::name().as_str(), SortKey::NAME);
}

/// BR-N-25 · 26: 토글 대상 = 숨긴 항목 · 파일 확장명 (보호된 운영 체제 파일은 읽기만).
#[test]
fn display_options_toggle_hidden_items_and_extensions() {
    let options = DisplayOptions {
        show_hidden: true,
        show_extensions: false,
        show_protected_os: true,
    };
    assert!(options.get(DisplayOption::Hidden));
    assert!(!options.get(DisplayOption::Extensions));
    assert_eq!(
        DisplayOption::ALL.map(DisplayOption::label),
        [text(StrKey::DisplayHidden), text(StrKey::DisplayExtensions)]
    );
    assert_eq!(
        DisplayOptions::default(),
        DisplayOptions {
            show_hidden: false,
            show_extensions: false,
            show_protected_os: false,
        }
    );
}
