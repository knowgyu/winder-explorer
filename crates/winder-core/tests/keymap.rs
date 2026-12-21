//! 기본 단축키 표 예시 테스트 (U2 N8, U3 O4). 대상: BR-N-51 ~ 56, AC-01-5, AC-26-1 (U2 키), AC-26-2 (U2: 맥락별
//! 중복 없음), U3 BR-O-39 (맥락별 추가분 · `View` 맥락 파일 조작 키 없음), AC-07-2 (기본 보기 밖 Ctrl+Z 경로).
//! 표가 작아 PBT 없이 전수 확인한다 (business-logic-model 17절, U3 business-logic-model 11절).

use winder_core::keymap::{
    FileKeyOp, KeyAction, KeyBinding, KeyChord, KeyCode, KeyConflict, KeyContext, Keymap,
    default_keymap,
};
use winder_core::layout::LayoutKind;
use winder_core::view::ViewMode;

use KeyCode::{Backspace, Delete, Digit, Enter, Escape, Function, Left, Letter, Right, Up};

fn global(map: &Keymap, chord: KeyChord, action: KeyAction) {
    for context in KeyContext::ALL {
        assert_eq!(
            map.resolve(chord, context),
            Some(action),
            "{chord:?} {context:?}"
        );
    }
}

/// BR-N-56 · AC-26-2: 같은 맥락에 같은 키 중복 없음.
#[test]
fn the_default_keymap_has_no_conflicts() {
    assert!(default_keymap().find_conflicts().is_empty());
    assert_eq!(Keymap::default(), default_keymap());
}

/// BR-N-51 표: 전역 키 = 모든 포커스 영역 (입력란 포함).
#[test]
fn global_keys_work_in_every_context() {
    let map = default_keymap();
    global(
        &map,
        KeyChord::ctrl_shift(Letter('T')),
        KeyAction::ReopenTab,
    );
    global(&map, KeyChord::alt(Left), KeyAction::Back);
    global(&map, KeyChord::alt(Right), KeyAction::Forward);
    global(&map, KeyChord::alt(Up), KeyAction::Up);
    for chord in [
        KeyChord::ctrl(Letter('L')),
        KeyChord::alt(Letter('D')),
        KeyChord::plain(Function(4)),
    ] {
        global(&map, chord, KeyAction::FocusAddress);
    }
    for chord in [
        KeyChord::ctrl(Letter('F')),
        KeyChord::ctrl(Letter('E')),
        KeyChord::plain(Function(3)),
    ] {
        global(&map, chord, KeyAction::FocusSearch);
    }
    global(&map, KeyChord::plain(Function(5)), KeyAction::Refresh);
    global(&map, KeyChord::ctrl(Letter('N')), KeyAction::NewWindow);
    // U15: Ctrl+W = 탭 닫기 (마지막 탭 = 창 닫기).
    global(&map, KeyChord::ctrl(Letter('W')), KeyAction::CloseTab);
    global(
        &map,
        KeyChord::plain(Function(6)),
        KeyAction::CycleFocus { reverse: false },
    );
    global(
        &map,
        KeyChord::shift(Function(6)),
        KeyAction::CycleFocus { reverse: true },
    );
}

/// BR-N-22 · AC-26-1: Ctrl+Shift+1 ~ 8 = 보기 모드 8종 (표준 순서).
#[test]
fn ctrl_shift_digits_pick_the_eight_view_modes() {
    let map = default_keymap();
    for n in 1..=8u8 {
        let mode = ViewMode::standard(n).unwrap();
        global(
            &map,
            KeyChord::ctrl_shift(Digit(n)),
            KeyAction::SetViewMode(mode),
        );
    }
    // Ctrl+Shift+9 = U4 칼럼뷰 (아래 시험), 0 = 없음.
    for context in KeyContext::ALL {
        assert_eq!(map.resolve(KeyChord::ctrl_shift(Digit(0)), context), None);
    }
}

/// U4 BR-C-59 · BR-C-16 · 38: Ctrl+Shift+9 = 칼럼뷰, Alt+P = 미리보기 창, Alt+Shift+P = 세부 정보 창 (모두 전역),
/// 맥락별 중복 없음.
#[test]
fn column_view_and_side_panel_keys_are_global() {
    let map = default_keymap();
    global(&map, KeyChord::ctrl_shift(Digit(9)), KeyAction::ViewColumn);
    global(
        &map,
        KeyChord::alt(Letter('P')),
        KeyAction::TogglePreviewPane,
    );
    global(
        &map,
        KeyChord::alt_shift(Letter('P')),
        KeyAction::ToggleDetailsPane,
    );
    assert_eq!(
        KeyChord::alt_shift(Letter('P')),
        KeyChord {
            ctrl: false,
            alt: true,
            shift: true,
            key: Letter('P'),
        }
    );
    // 열 안 이동 · 입력 검색 키는 칼럼뷰 컨트롤이 처리 (표에 없음, BR-C-28 · 30).
    for chord in [
        KeyChord::plain(KeyCode::Down),
        KeyChord::plain(Right),
        KeyChord::plain(KeyCode::Home),
        KeyChord::plain(Letter('A')),
        KeyChord::shift(KeyCode::Down),
    ] {
        assert_eq!(map.resolve(chord, KeyContext::Column), None, "{chord:?}");
    }
    assert!(map.find_conflicts().is_empty());
}

/// BR-N-51 · 52: Backspace = 기본 보기 · 트리에서만 뒤로 (입력란은 글자 지우기), Esc = 기본 보기 · 주소창 표시
/// 모드에서만 중지 · 검색 닫기 (입력란 Esc 는 입력란이 처리).
#[test]
fn backspace_and_escape_depend_on_focus() {
    let map = default_keymap();
    for (context, back, cancel) in [
        (KeyContext::View, true, true),
        (KeyContext::Tree, true, false),
        (KeyContext::AddressBar, false, true),
        (KeyContext::AddressEdit, false, false),
        (KeyContext::SearchBox, false, false),
        (KeyContext::Other, false, false),
    ] {
        assert_eq!(
            map.resolve(KeyChord::plain(Backspace), context),
            back.then_some(KeyAction::Back),
            "{context:?}"
        );
        assert_eq!(
            map.resolve(KeyChord::plain(Escape), context),
            cancel.then_some(KeyAction::Cancel),
            "{context:?}"
        );
    }
}

/// BR-N-52 · BR-O-01 · 39: 기본 보기 (`View`) · 입력란 맥락에는 파일 조작 · 글자 편집 키가 표에 없음 (기본 보기
/// 가속키 · 입력란으로 전달). Enter · Ctrl+A · 방향 · Home · Tab 은 어느 맥락에도 없음.
#[test]
fn file_operation_and_editing_keys_are_not_in_the_table() {
    let map = default_keymap();
    let file_keys = [
        KeyChord::ctrl(Letter('C')),
        KeyChord::ctrl(Letter('X')),
        KeyChord::ctrl(Letter('V')),
        KeyChord::ctrl(Letter('Z')),
        KeyChord::ctrl(Letter('Y')),
        KeyChord::plain(Function(2)),
        KeyChord::plain(Delete),
        KeyChord::shift(Delete),
        KeyChord::ctrl_shift(Letter('N')),
        KeyChord::alt(Enter),
        KeyChord::plain(KeyCode::MENU),
        KeyChord::shift(Function(10)),
    ];
    let passed_everywhere = [
        KeyChord::ctrl(Letter('A')),
        KeyChord::plain(Enter),
        KeyChord::plain(Left),
        KeyChord::plain(KeyCode::Home),
        KeyChord::plain(KeyCode::Tab),
    ];
    for chord in file_keys.iter().chain(&passed_everywhere) {
        for context in [
            KeyContext::View,
            KeyContext::AddressEdit,
            KeyContext::SearchBox,
            KeyContext::NameEdit,
        ] {
            assert_eq!(map.resolve(*chord, context), None, "{chord:?} {context:?}");
        }
    }
    for chord in passed_everywhere {
        for context in KeyContext::ALL {
            assert_eq!(map.resolve(chord, context), None, "{chord:?} {context:?}");
        }
    }
    for binding in map.bindings() {
        assert!(
            !binding.contexts.contains(&KeyContext::View)
                || !matches!(
                    binding.action,
                    KeyAction::FileKey(_) | KeyAction::Undo | KeyAction::Redo
                ),
            "{binding:?}"
        );
    }
}

/// BR-O-39 · 20: Ctrl+Z · Y = 기본 보기 밖 (`Column` · `Tree` · `AddressBar` · `Other`) 실행 취소 · 다시 실행.
/// 기본 보기 (`View`) = 기본 보기 가속키, 입력란 (`AddressEdit` · `SearchBox` · `NameEdit`) = 글자 취소.
#[test]
fn undo_and_redo_keys_work_outside_the_default_view() {
    let map = default_keymap();
    for context in KeyContext::ALL {
        let outside_view = matches!(
            context,
            KeyContext::Column | KeyContext::Tree | KeyContext::AddressBar | KeyContext::Other
        );
        assert_eq!(
            map.resolve(KeyChord::ctrl(Letter('Z')), context),
            outside_view.then_some(KeyAction::Undo),
            "{context:?}"
        );
        assert_eq!(
            map.resolve(KeyChord::ctrl(Letter('Y')), context),
            outside_view.then_some(KeyAction::Redo),
            "{context:?}"
        );
        // Ctrl+Shift+Z 같은 다른 조합은 없음.
        assert_eq!(
            map.resolve(KeyChord::ctrl_shift(Letter('Z')), context),
            None
        );
    }
}

/// BR-O-39: Winder 화면 (`Column`) 파일 조작 키 전수, 다른 맥락에는 없음 (트리 추가분은 Step O16 실측 뒤).
#[test]
fn winder_surface_file_keys_are_only_in_the_column_context() {
    let map = default_keymap();
    let table = [
        (KeyChord::ctrl(Letter('C')), FileKeyOp::Copy),
        (KeyChord::ctrl(Letter('X')), FileKeyOp::Cut),
        (KeyChord::ctrl(Letter('V')), FileKeyOp::Paste),
        (KeyChord::plain(Function(2)), FileKeyOp::Rename),
        (KeyChord::plain(Delete), FileKeyOp::Delete),
        (KeyChord::shift(Delete), FileKeyOp::DeletePermanent),
        (KeyChord::ctrl_shift(Letter('N')), FileKeyOp::NewFolder),
        (KeyChord::alt(Enter), FileKeyOp::Properties),
        (KeyChord::plain(KeyCode::MENU), FileKeyOp::ContextMenu),
        (KeyChord::shift(Function(10)), FileKeyOp::ContextMenu),
    ];
    for (chord, op) in table {
        for context in KeyContext::ALL {
            let expected = (context == KeyContext::Column).then_some(KeyAction::FileKey(op));
            assert_eq!(
                map.resolve(chord, context),
                expected,
                "{chord:?} {context:?}"
            );
        }
    }
    let file_bindings = map
        .bindings()
        .iter()
        .filter(|b| matches!(b.action, KeyAction::FileKey(_)))
        .count();
    assert_eq!(file_bindings, table.len());
    assert_eq!(KeyCode::MENU, KeyCode::Other(0x5D));
}

/// BR-N-51 · BR-O-39: 칼럼뷰 (`Column`) 는 U2 의 기본 보기 (`View`) 키를 그대로 갖는다 (뒤로 · 중지 등) - U3
/// 추가분 (파일 조작 키 · Ctrl+Z · Y) 만 다르다.
#[test]
fn the_column_context_keeps_the_view_keys() {
    let map = default_keymap();
    for binding in map.bindings() {
        let in_view = binding.contexts.contains(&KeyContext::View);
        let in_column = binding.contexts.contains(&KeyContext::Column);
        let u3 = matches!(
            binding.action,
            KeyAction::FileKey(_) | KeyAction::Undo | KeyAction::Redo
        );
        assert_eq!(in_view || u3, in_column, "{binding:?}");
    }
}

/// BR-N-56: 같은 맥락 · 같은 키가 2번 있으면 충돌로 보고 (U5 · U6 추가 키 검사용), 맥락이 다르면 충돌 아님.
#[test]
fn conflicts_are_reported_per_context() {
    let chord = KeyChord::ctrl(Letter('T'));
    let map = Keymap::new(vec![
        KeyBinding {
            chord,
            contexts: vec![KeyContext::View, KeyContext::Tree],
            action: KeyAction::NewWindow,
        },
        KeyBinding {
            chord,
            contexts: vec![KeyContext::SearchBox, KeyContext::View],
            action: KeyAction::Refresh,
        },
        KeyBinding {
            chord,
            contexts: vec![KeyContext::View],
            action: KeyAction::Up,
        },
    ]);
    assert_eq!(
        map.find_conflicts(),
        [KeyConflict {
            chord,
            context: KeyContext::View,
        }]
    );
    assert_eq!(
        map.resolve(chord, KeyContext::View),
        Some(KeyAction::NewWindow)
    );
    assert_eq!(
        map.resolve(chord, KeyContext::SearchBox),
        Some(KeyAction::Refresh)
    );
}

/// U5 BR-S-17 · 18, AC-19-3 · AC-26-2: 레이아웃 · pane 이동 키는 전역, 탐색기 키 (Ctrl+Shift+숫자 · Alt+D ·
/// Alt+P · F6 · Ctrl+Tab) · 실행 단축키 기본값 (Ctrl+Alt+E) 과 겹치지 않음.
#[test]
fn split_keys_are_global_and_do_not_shadow_explorer_keys() {
    let map = default_keymap();
    let layouts = [
        (KeyChord::ctrl_alt(Digit(1)), LayoutKind::One),
        (KeyChord::ctrl_alt(Digit(2)), LayoutKind::TwoColumns),
        (KeyChord::ctrl_alt_shift(Digit(2)), LayoutKind::TwoRows),
        (KeyChord::ctrl_alt(Digit(3)), LayoutKind::Three),
        (KeyChord::ctrl_alt(Digit(4)), LayoutKind::Four),
    ];
    for (chord, kind) in layouts {
        global(&map, chord, KeyAction::SetLayout(kind));
    }
    for n in 0u8..4 {
        global(&map, KeyChord::alt(Digit(n + 1)), KeyAction::FocusPane(n));
    }
    global(
        &map,
        KeyChord::ctrl(Function(6)),
        KeyAction::CyclePane { reverse: false },
    );
    global(
        &map,
        KeyChord::ctrl_shift(Function(6)),
        KeyAction::CyclePane { reverse: true },
    );
    // 탐색기 · 기존 키는 그대로.
    global(
        &map,
        KeyChord::plain(Function(6)),
        KeyAction::CycleFocus { reverse: false },
    );
    global(&map, KeyChord::alt(Letter('D')), KeyAction::FocusAddress);
    global(
        &map,
        KeyChord::alt(Letter('P')),
        KeyAction::TogglePreviewPane,
    );
    for context in KeyContext::ALL {
        assert_eq!(map.resolve(KeyChord::ctrl_alt(Letter('E')), context), None);
        // U15: Ctrl+Tab = 다음 탭 (탐색기 탭과 같음).
        assert_eq!(
            map.resolve(KeyChord::ctrl(KeyCode::Tab), context),
            Some(KeyAction::CycleTab { reverse: false })
        );
    }
    assert!(map.find_conflicts().is_empty());
}

#[test]
fn transfer_shortcuts_only_work_in_file_views() {
    let map = default_keymap();
    for context in KeyContext::ALL {
        for (n, action) in [(5, KeyAction::CopyPane), (6, KeyAction::MovePane)] {
            let expected =
                matches!(context, KeyContext::View | KeyContext::Column).then_some(action);
            assert_eq!(
                map.resolve(KeyChord::ctrl_alt(Function(n)), context),
                expected
            );
        }
    }
}
