//! 키 입력 변환 시험 (계획 Step N22 · U3 O18). 대상: AC-26-1 (U2 키) · AC-01-5, BR-N-51 (기본 표), BR-N-52
//! (포커스별 맥락), BR-N-53 (마우스 X1 · X2), BR-N-55 (F6 순환), Esc = 중지 → 검색 닫기 순 (BR-N-46 · 34).
//! U3: Winder 화면 (`Column`) · 이름 편집 상자 (`NameEdit`) 맥락, 기본 보기 밖 Ctrl+Z · Y → `UndoRequested`
//! (BR-O-20), 파일 조작 키 → 명령 (BR-O-39), 이름 편집 상자 시작 선택 · 금지 문자 (BR-O-15 · 16, AC-06-2).

use winder_core::column::ColumnMove;
use winder_core::fileop::{
    ClipIntent, FORBIDDEN_NAME_CHARS, FileOpKind, FileOpRequest, OpOrigin, SelectionSnapshot,
    Surface,
};
use winder_core::keymap::{FileKeyOp, KeyAction, KeyChord, KeyCode, KeyContext, default_keymap};
use winder_core::search::{SearchSource, SearchSpec, SearchState};
use winder_core::state::{Command, PaneModel, ResolvePurpose, ResolveState};
use winder_core::task::{ItemId, Location, PaneId};
use winder_core::undo::UndoAction;
use winder_core::view::ViewMode;
use winder_ui::keys::{
    ColumnKey, FOCUS_CYCLE, FileKeyCommand, Focus, KeyCommand, Modifiers, MouseButton,
    action_command, chord, column_key, context, file_key_command, key_code, mouse_action,
    name_edit, next_focus, type_ahead_char, undo_command, vk,
};

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    alt: false,
    shift: false,
};
const ALT: Modifiers = Modifiers {
    ctrl: false,
    alt: true,
    shift: false,
};
const NONE: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: false,
};

#[test]
fn virtual_keys_map_to_key_codes() {
    assert_eq!(key_code(0x41), KeyCode::Letter('A'));
    assert_eq!(key_code(0x5A), KeyCode::Letter('Z'));
    assert_eq!(key_code(0x30), KeyCode::Digit(0));
    assert_eq!(key_code(0x38), KeyCode::Digit(8));
    assert_eq!(key_code(0x70), KeyCode::Function(1));
    assert_eq!(key_code(0x87), KeyCode::Function(24));
    assert_eq!(key_code(vk::LEFT), KeyCode::Left);
    assert_eq!(key_code(vk::UP), KeyCode::Up);
    assert_eq!(key_code(vk::BACK), KeyCode::Backspace);
    assert_eq!(key_code(vk::ESCAPE), KeyCode::Escape);
    assert_eq!(key_code(vk::RETURN), KeyCode::Enter);
    // 숫자 패드 등 이름 없는 키는 번호 그대로.
    assert_eq!(key_code(0x61), KeyCode::Other(0x61));
}

#[test]
fn modifier_keys_alone_are_not_chords() {
    for key in [
        vk::SHIFT,
        vk::CONTROL,
        vk::MENU,
        vk::LWIN,
        vk::RWIN,
        0xA0,
        0xA3,
        vk::RMENU,
        vk::PROCESSKEY,
    ] {
        assert_eq!(chord(key, CTRL), None, "{key:#x}");
    }
    assert_eq!(
        chord(0x4C, CTRL),
        Some(KeyChord::ctrl(KeyCode::Letter('L')))
    );
    assert_eq!(
        chord(
            0x31,
            Modifiers {
                ctrl: true,
                alt: false,
                shift: true
            }
        ),
        Some(KeyChord::ctrl_shift(KeyCode::Digit(1)))
    );
}

#[test]
fn focus_areas_map_to_contexts() {
    assert_eq!(context(Focus::View), KeyContext::View);
    assert_eq!(context(Focus::Tree), KeyContext::Tree);
    assert_eq!(
        context(Focus::Address { editing: false }),
        KeyContext::AddressBar
    );
    assert_eq!(
        context(Focus::Address { editing: true }),
        KeyContext::AddressEdit
    );
    assert_eq!(context(Focus::Search), KeyContext::SearchBox);
    // 기본 보기 · 트리 안 이름 바꾸기 Edit: Backspace 등은 입력란 몫 (전역 키만).
    assert_eq!(context(Focus::Text), KeyContext::AddressEdit);
    assert_eq!(
        default_keymap().resolve(KeyChord::plain(KeyCode::Backspace), context(Focus::Text)),
        None
    );
    assert_eq!(context(Focus::Other), KeyContext::Other);
}

/// AC-26-1 (U2): 기본 표를 키 메시지 모양 그대로 찾았을 때의 동작 (맥락별).
#[test]
fn key_messages_resolve_through_the_default_keymap() {
    let keymap = default_keymap();
    let resolve = |key: u16, modifiers: Modifiers, focus: Focus| {
        keymap.resolve(chord(key, modifiers)?, context(focus))
    };
    let editing = Focus::Address { editing: true };
    // 전역 키는 입력란에서도 (BR-N-51).
    assert_eq!(resolve(vk::LEFT, ALT, editing), Some(KeyAction::Back));
    assert_eq!(
        resolve(vk::RIGHT, ALT, Focus::Search),
        Some(KeyAction::Forward)
    );
    assert_eq!(resolve(vk::UP, ALT, Focus::Tree), Some(KeyAction::Up));
    assert_eq!(
        resolve(0x4C, CTRL, Focus::View),
        Some(KeyAction::FocusAddress)
    );
    assert_eq!(
        resolve(0x44, ALT, Focus::Other),
        Some(KeyAction::FocusAddress)
    );
    assert_eq!(resolve(0x73, NONE, editing), Some(KeyAction::FocusAddress));
    assert_eq!(
        resolve(0x46, CTRL, Focus::View),
        Some(KeyAction::FocusSearch)
    );
    assert_eq!(resolve(0x74, NONE, Focus::Search), Some(KeyAction::Refresh));
    assert_eq!(resolve(0x4E, CTRL, editing), Some(KeyAction::NewWindow));
    assert_eq!(resolve(0x57, CTRL, Focus::Tree), Some(KeyAction::CloseTab));
    assert_eq!(
        resolve(0x75, NONE, Focus::View),
        Some(KeyAction::CycleFocus { reverse: false })
    );
    assert_eq!(
        resolve(
            0x75,
            Modifiers {
                shift: true,
                ..NONE
            },
            Focus::View
        ),
        Some(KeyAction::CycleFocus { reverse: true })
    );
    let ctrl_shift = Modifiers {
        ctrl: true,
        alt: false,
        shift: true,
    };
    for (n, mode) in (1u16..).zip(ViewMode::STANDARD) {
        assert_eq!(
            resolve(0x30 + n, ctrl_shift, Focus::View),
            Some(KeyAction::SetViewMode(mode))
        );
    }
    // BR-N-52: 입력란의 글자 편집 키는 입력란이 처리 (표에 없음).
    assert_eq!(resolve(vk::BACK, NONE, editing), None);
    assert_eq!(resolve(vk::BACK, NONE, Focus::Search), None);
    assert_eq!(resolve(vk::BACK, NONE, Focus::View), Some(KeyAction::Back));
    assert_eq!(resolve(vk::ESCAPE, NONE, editing), None);
    assert_eq!(resolve(vk::ESCAPE, NONE, Focus::Search), None);
    assert_eq!(
        resolve(vk::ESCAPE, NONE, Focus::Address { editing: false }),
        Some(KeyAction::Cancel)
    );
    assert_eq!(resolve(0x43, CTRL, Focus::View), None, "Ctrl+C = 기본 보기");
    assert_eq!(resolve(0x71, NONE, Focus::View), None, "F2 = 기본 보기");
}

/// BR-N-53: X1 = 뒤로, X2 = 앞으로.
#[test]
fn mouse_side_buttons_go_back_and_forward() {
    assert_eq!(mouse_action(MouseButton::X1), KeyAction::Back);
    assert_eq!(mouse_action(MouseButton::X2), KeyAction::Forward);
}

/// BR-N-55: 트리 → 주소창 → 검색창 → 기본 보기 → 트리, Shift+F6 = 반대. 순환 밖 = 처음 (반대면 끝).
#[test]
fn f6_cycles_tree_address_search_view() {
    let mut focus = Focus::View;
    let mut seen = Vec::new();
    for _ in 0..FOCUS_CYCLE.len() {
        focus = next_focus(Some(focus), false);
        seen.push(focus);
    }
    assert_eq!(
        seen,
        vec![
            Focus::Tree,
            Focus::Address { editing: false },
            Focus::Search,
            Focus::View
        ]
    );
    assert_eq!(next_focus(Some(Focus::Tree), true), Focus::View);
    assert_eq!(
        next_focus(Some(Focus::Address { editing: true }), false),
        Focus::Search
    );
    assert_eq!(next_focus(Some(Focus::Other), false), Focus::Tree);
    assert_eq!(next_focus(None, true), Focus::View);
}

fn pane() -> PaneModel {
    PaneModel::new(PaneId(0), Location::ThisPc)
}

#[test]
fn actions_become_commands_for_the_active_pane() {
    let p = PaneModel::new(PaneId(2), Location::ThisPc);
    let id = PaneId(2);
    let cases = [
        (KeyAction::Back, Command::GoBack(id)),
        (KeyAction::Forward, Command::GoForward(id)),
        (KeyAction::Up, Command::GoUp(id)),
        (KeyAction::Refresh, Command::Refresh(id)),
        (KeyAction::NewWindow, Command::NewWindowRequested),
        (KeyAction::CloseWindow, Command::CloseRequested),
        (
            KeyAction::SetViewMode(ViewMode::List),
            Command::SetViewMode(id, ViewMode::List),
        ),
    ];
    for (action, command) in cases {
        assert_eq!(action_command(action, &p), KeyCommand::Send(command));
    }
    assert_eq!(
        action_command(KeyAction::FocusAddress, &p),
        KeyCommand::FocusAddress
    );
    assert_eq!(
        action_command(KeyAction::FocusSearch, &p),
        KeyCommand::FocusSearch
    );
    assert_eq!(
        action_command(KeyAction::CycleFocus { reverse: true }, &p),
        KeyCommand::CycleFocus { reverse: true }
    );
}

/// Esc (`Cancel`): 대기 중 = 중지, 아니면 검색 결과 화면 = 검색 닫기, 둘 다 아니면 넘김.
#[test]
fn cancel_stops_loading_before_closing_a_search() {
    let mut p = pane();
    assert_eq!(
        action_command(KeyAction::Cancel, &p),
        KeyCommand::PassThrough
    );

    p.search = SearchState::Showing {
        spec: SearchSpec {
            query: "q".to_owned(),
            scope: Location::ThisPc,
        },
        return_to: Location::ThisPc,
        location: Location::ThisPc,
        source: SearchSource::Indexed,
    };
    assert_eq!(
        action_command(KeyAction::Cancel, &p),
        KeyCommand::Send(Command::SearchClosed(PaneId(0)))
    );

    p.nav.navigating = true;
    assert_eq!(
        action_command(KeyAction::Cancel, &p),
        KeyCommand::Send(Command::StopLoading(PaneId(0)))
    );

    let mut resolving = pane();
    resolving.nav.resolving = Some(ResolveState {
        text: "C:\\x".to_owned(),
        slow: false,
        purpose: ResolvePurpose::Address,
    });
    assert_eq!(
        action_command(KeyAction::Cancel, &resolving),
        KeyCommand::Send(Command::StopLoading(PaneId(0)))
    );
}

const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: true,
};

/// U3 BR-O-39: 칼럼뷰 시험 패널 = `Column`, 그 안 이름 편집 상자 = `NameEdit`.
#[test]
fn winder_surfaces_have_their_own_contexts() {
    assert_eq!(context(Focus::Column), KeyContext::Column);
    assert_eq!(context(Focus::NameEdit), KeyContext::NameEdit);
}

/// U3 BR-O-39 · BR-O-20: `Column` = 파일 조작 키 · Ctrl+Z · Y, 트리 · 주소창 · 그 밖 = Ctrl+Z · Y 만, 기본 보기 ·
/// 이름 편집 상자 = 표에 없음 (기본 보기 가속키 · 편집 상자 글자 취소). 전역 키는 편집 상자에서도.
#[test]
fn file_keys_and_undo_resolve_per_context() {
    let keymap = default_keymap();
    let resolve = |key: u16, modifiers: Modifiers, focus: Focus| {
        keymap.resolve(chord(key, modifiers)?, context(focus))
    };
    let file = |op| Some(KeyAction::FileKey(op));
    let ctrl_shift = Modifiers {
        ctrl: true,
        alt: false,
        shift: true,
    };
    assert_eq!(resolve(0x43, CTRL, Focus::Column), file(FileKeyOp::Copy));
    assert_eq!(resolve(0x58, CTRL, Focus::Column), file(FileKeyOp::Cut));
    assert_eq!(resolve(0x56, CTRL, Focus::Column), file(FileKeyOp::Paste));
    assert_eq!(resolve(0x71, NONE, Focus::Column), file(FileKeyOp::Rename));
    assert_eq!(
        resolve(vk::DELETE, NONE, Focus::Column),
        file(FileKeyOp::Delete)
    );
    assert_eq!(
        resolve(vk::DELETE, SHIFT, Focus::Column),
        file(FileKeyOp::DeletePermanent)
    );
    assert_eq!(
        resolve(0x4E, ctrl_shift, Focus::Column),
        file(FileKeyOp::NewFolder)
    );
    assert_eq!(
        resolve(vk::RETURN, ALT, Focus::Column),
        file(FileKeyOp::Properties)
    );
    assert_eq!(
        resolve(0x5D, NONE, Focus::Column),
        file(FileKeyOp::ContextMenu)
    );
    assert_eq!(
        resolve(0x79, SHIFT, Focus::Column),
        file(FileKeyOp::ContextMenu)
    );
    assert_eq!(resolve(0x5A, CTRL, Focus::Column), Some(KeyAction::Undo));
    assert_eq!(resolve(0x59, CTRL, Focus::Column), Some(KeyAction::Redo));
    // U2 `View` 줄은 `Column` 에도 (Backspace = 뒤로).
    assert_eq!(
        resolve(vk::BACK, NONE, Focus::Column),
        Some(KeyAction::Back)
    );

    for focus in [Focus::Tree, Focus::Address { editing: false }, Focus::Other] {
        assert_eq!(
            resolve(0x5A, CTRL, focus),
            Some(KeyAction::Undo),
            "{focus:?}"
        );
        assert_eq!(
            resolve(0x59, CTRL, focus),
            Some(KeyAction::Redo),
            "{focus:?}"
        );
        // 트리 F2 · Delete 는 컨트롤 기본 기능 (O16 실측), 표에 없음.
        assert_eq!(resolve(0x71, NONE, focus), None, "{focus:?}");
        assert_eq!(resolve(vk::DELETE, NONE, focus), None, "{focus:?}");
    }
    for focus in [Focus::View, Focus::NameEdit, Focus::Search] {
        assert_eq!(resolve(0x5A, CTRL, focus), None, "{focus:?}");
        assert_eq!(resolve(0x43, CTRL, focus), None, "{focus:?}");
        assert_eq!(resolve(vk::DELETE, NONE, focus), None, "{focus:?}");
    }
    assert_eq!(resolve(vk::BACK, NONE, Focus::NameEdit), None);
    assert_eq!(
        resolve(vk::LEFT, ALT, Focus::NameEdit),
        Some(KeyAction::Back)
    );
}

/// BR-O-20: Ctrl+Z · Y = `UndoRequested(동작, 포커스 맥락)` (경로는 core `undo_route`), 그 밖 동작 = 없음.
#[test]
fn undo_keys_carry_the_focus_context() {
    assert_eq!(
        undo_command(KeyAction::Undo, Focus::Column),
        Some(Command::UndoRequested(UndoAction::Undo, KeyContext::Column))
    );
    assert_eq!(
        undo_command(KeyAction::Redo, Focus::Tree),
        Some(Command::UndoRequested(UndoAction::Redo, KeyContext::Tree))
    );
    assert_eq!(
        undo_command(KeyAction::Undo, Focus::Address { editing: false }),
        Some(Command::UndoRequested(
            UndoAction::Undo,
            KeyContext::AddressBar
        ))
    );
    assert_eq!(undo_command(KeyAction::Back, Focus::Column), None);
    assert_eq!(
        undo_command(KeyAction::FileKey(FileKeyOp::Copy), Focus::Column),
        None
    );
    // 표가 넘기지 않는 동작은 U2 변환에서도 넘김.
    let p = pane();
    for action in [
        KeyAction::Undo,
        KeyAction::Redo,
        KeyAction::FileKey(FileKeyOp::Delete),
    ] {
        assert_eq!(action_command(action, &p), KeyCommand::PassThrough);
    }
}

fn snapshot(items: Vec<ItemId>) -> SelectionSnapshot {
    SelectionSnapshot {
        pane: PaneId(1),
        surface: Surface::Column,
        folder: Location::Item {
            id: ItemId::new(vec![9]),
            name: "f".to_owned(),
        },
        items,
    }
}

/// BR-O-39: 파일 조작 키 → 선택 기준 명령 (출처 = 화면), 메뉴 키 = 화면에 넘김.
#[test]
fn file_keys_become_commands_for_the_surface_selection() {
    let items = vec![ItemId::new(vec![1]), ItemId::new(vec![2])];
    let snap = snapshot(items.clone());
    let origin = OpOrigin {
        pane: PaneId(1),
        surface: Surface::Column,
    };
    let send = |op| file_key_command(op, snap.clone());
    assert_eq!(
        send(FileKeyOp::Copy),
        FileKeyCommand::Send(Command::ClipboardRequested(ClipIntent::Copy, snap.clone()))
    );
    assert_eq!(
        send(FileKeyOp::Cut),
        FileKeyCommand::Send(Command::ClipboardRequested(ClipIntent::Cut, snap.clone()))
    );
    assert_eq!(
        send(FileKeyOp::Paste),
        FileKeyCommand::Send(Command::PasteRequested(
            PaneId(1),
            Surface::Column,
            snap.folder.clone()
        ))
    );
    assert_eq!(
        send(FileKeyOp::Rename),
        FileKeyCommand::Send(Command::RenameRequested(snap.clone()))
    );
    for (op, kind) in [
        (FileKeyOp::Delete, FileOpKind::Recycle),
        (FileKeyOp::DeletePermanent, FileOpKind::DeletePermanent),
    ] {
        assert_eq!(
            send(op),
            FileKeyCommand::Send(Command::FileOpRequested(FileOpRequest {
                kind,
                items: items.clone(),
                target: None,
                origin,
            }))
        );
    }
    assert_eq!(
        send(FileKeyOp::NewFolder),
        FileKeyCommand::Send(Command::NewFolderRequested(
            PaneId(1),
            Surface::Column,
            snap.folder.clone()
        ))
    );
    assert_eq!(
        send(FileKeyOp::Properties),
        FileKeyCommand::Send(Command::PropertiesRequested(snap.clone()))
    );
    assert_eq!(send(FileKeyOp::ContextMenu), FileKeyCommand::SurfaceMenu);
    // 선택이 없어도 명령은 보낸다 (`reduce` 가 버튼 활성 규칙대로 무시).
    assert_eq!(
        file_key_command(FileKeyOp::Delete, snapshot(Vec::new())),
        FileKeyCommand::Send(Command::FileOpRequested(FileOpRequest {
            kind: FileOpKind::Recycle,
            items: Vec::new(),
            target: None,
            origin,
        }))
    );
}

/// BR-N-55: Winder 화면 · 이름 편집 상자는 내용 자리 (기본 보기와 같은 순환 위치).
#[test]
fn winder_surfaces_cycle_like_the_view() {
    for focus in [Focus::Column, Focus::NameEdit] {
        assert_eq!(next_focus(Some(focus), false), Focus::Tree);
        assert_eq!(next_focus(Some(focus), true), Focus::Search);
    }
}

/// BR-O-15: 시작 선택 = 확장자 앞까지 (UTF-16 위치), 폴더 · 확장명 숨김 · 점으로 시작하는 이름 = 전체.
#[test]
fn name_edit_selects_the_name_before_the_extension() {
    use name_edit::initial_selection;
    assert_eq!(initial_selection("report.txt", false, true), (0, 6));
    assert_eq!(initial_selection("a.tar.gz", false, true), (0, 5));
    assert_eq!(initial_selection("보고서 2026.docx", false, true), (0, 8));
    assert_eq!(initial_selection("\u{1F600}.txt", false, true), (0, 2));
    assert_eq!(initial_selection("README", false, true), (0, 6));
    assert_eq!(initial_selection(".gitignore", false, true), (0, 10));
    assert_eq!(initial_selection("v1.2", true, true), (0, 4));
    assert_eq!(initial_selection("report.txt", false, false), (0, 10));
    assert_eq!(initial_selection("", false, true), (0, 0));
}

/// BR-O-15 · 16 · AC-06-2: 입력 단계 = 금지 문자만 막음 (제어 문자 `WM_CHAR` = 편집 명령), 붙여넣기 = 금지 ·
/// 제어 문자를 빼고 처음 뺀 문자를 알림.
#[test]
fn name_edit_blocks_forbidden_characters() {
    for ch in FORBIDDEN_NAME_CHARS {
        assert!(name_edit::blocks_char(ch), "{ch}");
    }
    for ch in ['a', '가', '.', ' ', '-', '\u{8}', '\u{1}', '\u{16}'] {
        assert!(!name_edit::blocks_char(ch), "{ch:?}");
    }
    assert_eq!(
        name_edit::strip_forbidden("보고서.txt"),
        ("보고서.txt".to_owned(), None)
    );
    assert_eq!(
        name_edit::strip_forbidden("a:b?c"),
        ("abc".to_owned(), Some(':'))
    );
    assert_eq!(
        name_edit::strip_forbidden("x\ty\u{1}"),
        ("xy".to_owned(), Some('\t'))
    );
    assert_eq!(name_edit::strip_forbidden(""), (String::new(), None));
}

// ---------- 기본 보기 붙여넣기 키 (결함 D-1) ----------

/// D-1: 기본 보기 Ctrl+V · Shift+Insert = Winder 붙여넣기 (조작 스레드), 자동 반복 = 삼킴.
#[test]
fn view_paste_keys_go_to_the_winder_paste_path() {
    use winder_ui::keys::{ViewKeyPlace, ViewPasteKey, view_paste_key};
    let shift = Modifiers {
        shift: true,
        ..NONE
    };
    for (key, modifiers) in [(u16::from(b'V'), CTRL), (vk::INSERT, shift)] {
        assert_eq!(
            view_paste_key(key, modifiers, ViewKeyPlace::View, false, true),
            ViewPasteKey::Paste,
            "{key:#x}"
        );
        assert_eq!(
            view_paste_key(key, modifiers, ViewKeyPlace::View, true, true),
            ViewPasteKey::Swallow,
            "{key:#x} 자동 반복"
        );
    }
}

/// D-1: 이름 바꾸기 편집 상자 · 기본 보기 밖 = 글자 붙여넣기 그대로, 붙여넣을 수 없는 상태 = 기본 보기
/// 가속키 그대로, 다른 키 · 수정 키 조합은 손대지 않음.
#[test]
fn other_paste_keys_are_left_to_the_focused_control() {
    use winder_ui::keys::{ViewKeyPlace, ViewPasteKey, view_paste_key};
    let v = u16::from(b'V');
    for place in [ViewKeyPlace::ViewEdit, ViewKeyPlace::Elsewhere] {
        assert_eq!(
            view_paste_key(v, CTRL, place, false, true),
            ViewPasteKey::NotOurs,
            "{place:?}"
        );
    }
    assert_eq!(
        view_paste_key(v, CTRL, ViewKeyPlace::View, false, false),
        ViewPasteKey::NotOurs,
        "붙여넣기 단추 비활성 상태"
    );
    let ctrl_shift = Modifiers {
        shift: true,
        ..CTRL
    };
    let ctrl_alt = Modifiers { alt: true, ..CTRL };
    for (key, modifiers) in [
        (v, NONE),
        (v, ctrl_shift),
        (v, ctrl_alt),
        (v, ALT),
        (vk::INSERT, NONE),
        (vk::INSERT, CTRL),
        (u16::from(b'C'), CTRL),
        (u16::from(b'X'), CTRL),
        (u16::from(b'Z'), CTRL),
    ] {
        assert_eq!(
            view_paste_key(key, modifiers, ViewKeyPlace::View, false, true),
            ViewPasteKey::NotOurs,
            "{key:#x} {modifiers:?}"
        );
    }
}

// ---------- U4 칼럼뷰 (계획 Step C15, BR-C-28 · 29 · 30 · 43 · 55 · 59) ----------

/// 칼럼뷰 컨트롤 키: 방향키 · Home · End · Page (Shift = 범위), → · ← · Enter (Shift 없이), Ctrl+A. 그 밖 (Alt 조합 ·
/// Ctrl+방향키 · 문자 키 · F2 · Delete) 은 키 표로 넘긴다.
#[test]
fn column_control_keys() {
    let mv = |mv, extend| Some(ColumnKey::Move { mv, extend });
    assert_eq!(column_key(vk::UP, NONE, 20), mv(ColumnMove::Up, false));
    assert_eq!(column_key(vk::DOWN, SHIFT, 20), mv(ColumnMove::Down, true));
    assert_eq!(column_key(vk::HOME, NONE, 20), mv(ColumnMove::Home, false));
    assert_eq!(column_key(vk::END, SHIFT, 20), mv(ColumnMove::End, true));
    assert_eq!(
        column_key(vk::PRIOR, NONE, 20),
        mv(ColumnMove::PageUp(20), false)
    );
    assert_eq!(
        column_key(vk::NEXT, NONE, 0),
        mv(ColumnMove::PageDown(1), false)
    );
    assert_eq!(column_key(vk::LEFT, NONE, 20), mv(ColumnMove::Left, false));
    assert_eq!(
        column_key(vk::RIGHT, NONE, 20),
        mv(ColumnMove::Right, false)
    );
    assert_eq!(column_key(vk::RETURN, NONE, 20), Some(ColumnKey::Open));
    assert_eq!(
        column_key(vk::LETTER_A, CTRL, 20),
        Some(ColumnKey::SelectAll)
    );
    // 넘김: Shift+← · →, Shift+Enter, Alt+↑ (위로), Ctrl+방향키, 문자 키, F2, Delete, Ctrl+Shift+A.
    assert_eq!(column_key(vk::LEFT, SHIFT, 20), None);
    assert_eq!(column_key(vk::RETURN, SHIFT, 20), None);
    assert_eq!(column_key(vk::UP, ALT, 20), None);
    assert_eq!(column_key(vk::DOWN, CTRL, 20), None);
    assert_eq!(column_key(vk::LETTER_A, NONE, 20), None);
    assert_eq!(column_key(vk::F1 + 1, NONE, 20), None);
    assert_eq!(column_key(vk::DELETE, NONE, 20), None);
    let ctrl_shift = Modifiers {
        ctrl: true,
        alt: false,
        shift: true,
    };
    assert_eq!(column_key(vk::LETTER_A, ctrl_shift, 20), None);
}

/// 입력 검색 글자 (BR-C-30): 완성 글자만 (한글 · 공백 포함), 제어 문자 · Ctrl · Alt 조합은 아님.
#[test]
fn type_ahead_takes_printable_characters_only() {
    assert_eq!(type_ahead_char('a', NONE), Some('a'));
    assert_eq!(type_ahead_char('한', NONE), Some('한'));
    assert_eq!(type_ahead_char(' ', SHIFT), Some(' '));
    assert_eq!(type_ahead_char('A', SHIFT), Some('A'));
    for control in ['\u{1}', '\r', '\t', '\u{1b}', '\u{8}', '\u{7f}'] {
        assert_eq!(type_ahead_char(control, NONE), None, "{control:?}");
    }
    assert_eq!(type_ahead_char('a', CTRL), None);
    assert_eq!(type_ahead_char('a', ALT), None);
}

/// 칼럼뷰 맥락 (BR-C-43 · 59): 칼럼뷰 창 = `Column` (파일 키 · 전역 키), 편집 상자 = `NameEdit`. 새 전역 키
/// (Ctrl+Shift+9 · Alt+P · Alt+Shift+P) 는 칼럼뷰 · 편집 상자 맥락에서도 같은 동작이고, 열 안 이동 키 (방향키 ·
/// Enter) 는 `Column` 맥락 표에 없다 (칼럼뷰 컨트롤이 먼저 처리).
#[test]
fn column_context_keys() {
    let keymap = default_keymap();
    assert_eq!(context(Focus::Column), KeyContext::Column);
    assert_eq!(context(Focus::NameEdit), KeyContext::NameEdit);
    let ctrl_shift = Modifiers {
        ctrl: true,
        alt: false,
        shift: true,
    };
    let alt_shift = Modifiers {
        ctrl: false,
        alt: true,
        shift: true,
    };
    let view_column = chord(vk::DIGIT_0 + 9, ctrl_shift).unwrap();
    let preview = chord(vk::LETTER_A + (b'P' - b'A') as u16, ALT).unwrap();
    let details = chord(vk::LETTER_A + (b'P' - b'A') as u16, alt_shift).unwrap();
    for focus in [Focus::Column, Focus::View, Focus::Tree, Focus::Other] {
        let ctx = context(focus);
        assert_eq!(
            keymap.resolve(view_column, ctx),
            Some(KeyAction::ViewColumn),
            "{focus:?}"
        );
        assert_eq!(
            keymap.resolve(preview, ctx),
            Some(KeyAction::TogglePreviewPane),
            "{focus:?}"
        );
        assert_eq!(
            keymap.resolve(details, ctx),
            Some(KeyAction::ToggleDetailsPane),
            "{focus:?}"
        );
    }
    for key in [vk::UP, vk::DOWN, vk::LEFT, vk::RIGHT, vk::HOME, vk::END] {
        let plain = chord(key, NONE).unwrap();
        assert_eq!(keymap.resolve(plain, KeyContext::Column), None, "{key:#x}");
    }
    assert_eq!(
        keymap.resolve(chord(vk::F1 + 1, NONE).unwrap(), KeyContext::Column),
        Some(KeyAction::FileKey(FileKeyOp::Rename))
    );
    assert_eq!(
        keymap.resolve(chord(vk::DELETE, NONE).unwrap(), KeyContext::Column),
        Some(KeyAction::FileKey(FileKeyOp::Delete))
    );
}

/// U5 BR-S-14 · 15 · 17 (AC-19-3): 분할 키 → 명령 (활성 pane 과 무관, 번호 pane = 포커스 이동).
#[test]
fn split_actions_become_split_commands() {
    use winder_core::layout::LayoutKind;
    let p = PaneModel::new(PaneId(1), Location::ThisPc);
    for kind in LayoutKind::ALL {
        assert_eq!(
            action_command(KeyAction::SetLayout(kind), &p),
            KeyCommand::Send(Command::SetLayout(kind))
        );
    }
    assert_eq!(
        action_command(KeyAction::FocusPane(3), &p),
        KeyCommand::Send(Command::ActivatePane {
            pane: PaneId(3),
            focus: true
        })
    );
    assert_eq!(
        action_command(KeyAction::CyclePane { reverse: true }, &p),
        KeyCommand::Send(Command::CyclePane { reverse: true })
    );
}
