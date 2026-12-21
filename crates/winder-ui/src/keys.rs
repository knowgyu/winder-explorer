//! 키 입력 → 단축키 표 연결 (C-21 MainWindow 의 키 처리, BR-N-51 ~ 55, AC-26-1 (U2) · AC-01-5, 순수 계산).
//!
//! 메시지 루프가 키 메시지 (`WM_KEYDOWN` · `WM_SYSKEYDOWN`) 를 받으면 가상 키 + 수정 키 → [`chord`],
//! 포커스 영역 → [`context`], core `Keymap::resolve` → [`KeyAction`] → [`action_command`] (활성 pane 기준
//! `Command` 또는 포커스 이동) 순서로 바꾼다. 표에 없으면 포커스 컨트롤 (기본 보기 가속키 · 트리 · 입력란) 이
//! 처리한다 (BR-N-52). 마우스 X1 · X2 = 뒤로 · 앞으로 (BR-N-53).
//!
//! 가상 키 번호는 Win32 `VK_*` 값 그대로 (이 모듈은 Win32 에 의존하지 않음).
//!
//! U3 (계획 Step O16 · O18, BR-O-39): 포커스 영역에 Winder 화면 ([`Focus::Column`]) 과 이름 편집 상자
//! ([`Focus::NameEdit`]) 를 더하고, 기본 보기 밖 실행 취소 ([`undo_command`]) · Winder 화면 파일 조작 키
//! ([`file_key_command`]) 를 선택 스냅숏 기준 `Command` 로 바꾼다. 이름 편집 상자의 입력 규칙 (시작 선택 범위 ·
//! 금지 문자 차단) 은 [`name_edit`].
//!
//! U3 결함 D-1 수정: 기본 보기 붙여넣기 키 (Ctrl+V · Shift+Insert) 는 기본 보기 가속키로 넘기지 않고 Winder
//! 붙여넣기로 처리한다 ([`view_paste_key`]). 그 밖 기본 보기 파일 키 (Ctrl+C · X · Z · Y, F2, Delete 등) 는
//! 그대로 기본 보기 가속키.

use winder_core::column::ColumnMove;
use winder_core::fileop::{
    ClipIntent, FORBIDDEN_NAME_CHARS, FileOpKind, FileOpRequest, OpOrigin, SelectionSnapshot,
};
use winder_core::keymap::{FileKeyOp, KeyAction, KeyChord, KeyCode, KeyContext};
use winder_core::preview::SidePanel;
use winder_core::state::{Command, PaneModel};
use winder_core::task::PaneId;
use winder_core::undo::UndoAction;
use winder_core::view::ViewMode;

/// 가상 키 번호 (Win32 `VK_*`, 이 모듈이 쓰는 것만).
pub mod vk {
    /// Backspace.
    pub const BACK: u16 = 0x08;
    /// Tab.
    pub const TAB: u16 = 0x09;
    /// Enter.
    pub const RETURN: u16 = 0x0D;
    /// Shift.
    pub const SHIFT: u16 = 0x10;
    /// Ctrl.
    pub const CONTROL: u16 = 0x11;
    /// Alt.
    pub const MENU: u16 = 0x12;
    /// Esc.
    pub const ESCAPE: u16 = 0x1B;
    /// Space.
    pub const SPACE: u16 = 0x20;
    /// PageUp.
    pub const PRIOR: u16 = 0x21;
    /// PageDown.
    pub const NEXT: u16 = 0x22;
    /// End.
    pub const END: u16 = 0x23;
    /// Home.
    pub const HOME: u16 = 0x24;
    /// ←.
    pub const LEFT: u16 = 0x25;
    /// ↑.
    pub const UP: u16 = 0x26;
    /// →.
    pub const RIGHT: u16 = 0x27;
    /// ↓.
    pub const DOWN: u16 = 0x28;
    /// Insert.
    pub const INSERT: u16 = 0x2D;
    /// Delete.
    pub const DELETE: u16 = 0x2E;
    /// 숫자 0 (위쪽 숫자 줄 0x30 ~ 0x39).
    pub const DIGIT_0: u16 = 0x30;
    /// 영문 A (0x41 ~ 0x5A).
    pub const LETTER_A: u16 = 0x41;
    /// 왼쪽 Windows 키.
    pub const LWIN: u16 = 0x5B;
    /// 오른쪽 Windows 키.
    pub const RWIN: u16 = 0x5C;
    /// F1 (F1 ~ F24 = 0x70 ~ 0x87).
    pub const F1: u16 = 0x70;
    /// 왼쪽 · 오른쪽 Shift · Ctrl · Alt (0xA0 ~ 0xA5).
    pub const LSHIFT: u16 = 0xA0;
    /// 오른쪽 Alt (마지막 수정 키).
    pub const RMENU: u16 = 0xA5;
    /// IME 처리 중인 키 (`VK_PROCESSKEY`).
    pub const PROCESSKEY: u16 = 0xE5;
}

/// 수정 키 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Ctrl.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
}

/// 가상 키 → [`KeyCode`].
pub fn key_code(virtual_key: u16) -> KeyCode {
    match virtual_key {
        vk::BACK => KeyCode::Backspace,
        vk::TAB => KeyCode::Tab,
        vk::RETURN => KeyCode::Enter,
        vk::ESCAPE => KeyCode::Escape,
        vk::SPACE => KeyCode::Space,
        vk::END => KeyCode::End,
        vk::HOME => KeyCode::Home,
        vk::LEFT => KeyCode::Left,
        vk::UP => KeyCode::Up,
        vk::RIGHT => KeyCode::Right,
        vk::DOWN => KeyCode::Down,
        vk::DELETE => KeyCode::Delete,
        k if (vk::DIGIT_0..=vk::DIGIT_0 + 9).contains(&k) => {
            KeyCode::Digit((k - vk::DIGIT_0) as u8)
        }
        k if (vk::LETTER_A..vk::LETTER_A + 26).contains(&k) => {
            KeyCode::Letter(char::from(b'A' + (k - vk::LETTER_A) as u8))
        }
        k if (vk::F1..vk::F1 + 24).contains(&k) => KeyCode::Function((k - vk::F1 + 1) as u8),
        k => KeyCode::Other(k),
    }
}

/// 가상 키 + 수정 키 → [`KeyChord`]. 수정 키 자체 · Windows 키 · IME 처리 키는 `None` (표를 보지 않음).
pub fn chord(virtual_key: u16, modifiers: Modifiers) -> Option<KeyChord> {
    let is_modifier = matches!(
        virtual_key,
        vk::SHIFT | vk::CONTROL | vk::MENU | vk::LWIN | vk::RWIN | vk::PROCESSKEY
    ) || (vk::LSHIFT..=vk::RMENU).contains(&virtual_key);
    if is_modifier {
        return None;
    }
    Some(KeyChord {
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
        shift: modifiers.shift,
        key: key_code(virtual_key),
    })
}

/// 키보드 포커스 영역 (화면 계층이 포커스 창으로 판정).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Focus {
    /// 기본 보기.
    View,
    /// Winder 화면 (U3 = debug 칼럼뷰 시험 패널, U4 = 칼럼뷰, BR-O-39).
    Column,
    /// Winder 이름 편집 상자 (BR-F-73 · BR-O-15): 글자 편집 키는 편집 상자가 처리.
    NameEdit,
    /// 폴더 트리.
    Tree,
    /// 주소창 (`editing` = 편집 모드).
    Address {
        /// 편집 모드인지.
        editing: bool,
    },
    /// 검색창.
    Search,
    /// 그 밖의 입력란 (기본 보기 · 트리 안 이름 바꾸기 Edit 등): 글자 편집 키는 입력란이 처리하고 전역 키만
    /// 표를 본다 (주소창 편집 모드와 같은 맥락, BR-N-52).
    Text,
    /// 그 밖 (명령 모음 · 이동 버튼 · 배너 등).
    Other,
}

/// 포커스 영역 → 단축키 맥락 (BR-N-52).
pub fn context(focus: Focus) -> KeyContext {
    match focus {
        Focus::View => KeyContext::View,
        Focus::Column => KeyContext::Column,
        Focus::NameEdit => KeyContext::NameEdit,
        Focus::Tree => KeyContext::Tree,
        Focus::Address { editing: false } => KeyContext::AddressBar,
        Focus::Address { editing: true } | Focus::Text => KeyContext::AddressEdit,
        Focus::Search => KeyContext::SearchBox,
        Focus::Other => KeyContext::Other,
    }
}

/// F6 · Shift+F6 순환 순서 (BR-N-55): 트리 → 주소창 → 검색창 → 기본 보기.
pub const FOCUS_CYCLE: [Focus; 4] = [
    Focus::Tree,
    Focus::Address { editing: false },
    Focus::Search,
    Focus::View,
];

/// 순환의 다음 자리 (`current` = [`FOCUS_CYCLE`] 안 순번, 없으면 처음 (반대 방향이면 끝) 부터). Winder 화면 ·
/// 그 안 이름 편집 상자는 내용 자리 (`View`) 로 본다.
pub fn next_focus(current: Option<Focus>, reverse: bool) -> Focus {
    let count = FOCUS_CYCLE.len();
    let position = current.and_then(|focus| {
        let focus = match focus {
            Focus::Address { .. } => Focus::Address { editing: false },
            Focus::Column | Focus::NameEdit => Focus::View,
            other => other,
        };
        FOCUS_CYCLE.iter().position(|f| *f == focus)
    });
    let index = match (position, reverse) {
        (Some(i), false) => (i + 1) % count,
        (Some(i), true) => (i + count - 1) % count,
        (None, false) => 0,
        (None, true) => count - 1,
    };
    FOCUS_CYCLE[index]
}

/// 마우스 X 단추 (BR-N-53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    /// X1 (뒤로).
    X1,
    /// X2 (앞으로).
    X2,
}

/// 마우스 X 단추의 동작 (창 안 어디서든).
pub fn mouse_action(button: MouseButton) -> KeyAction {
    match button {
        MouseButton::X1 => KeyAction::Back,
        MouseButton::X2 => KeyAction::Forward,
    }
}

/// 단축키 동작의 실행 방법.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCommand {
    Transfer(bool),
    /// `reduce` 에 보낼 명령.
    Send(Command),
    /// 주소창 편집 시작 (전체 선택, BR-N-10).
    FocusAddress,
    /// 검색창 포커스 · 전체 선택.
    FocusSearch,
    /// 포커스 순환 (BR-N-55).
    CycleFocus {
        /// 반대 방향.
        reverse: bool,
    },
    /// 사이드바 숨기기 · 보이기 (U9 FR-37, 화면 계층 설정).
    ToggleSidebar,
    /// 빠른 이동 창 (U12 FR-46, 화면 계층).
    QuickJump,
    /// 할 일 없음 → 키를 포커스 컨트롤에 넘긴다 (예: 대기 중도 검색 결과 화면도 아닌 Esc).
    PassThrough,
}

/// 동작 → 실행 방법 (활성 pane 기준). `Cancel` = 대기 중이면 중지, 아니면 검색 결과 화면 · 준비 중이면 검색
/// 닫기 (BR-N-46 · 34), 둘 다 아니면 넘김.
pub fn action_command(action: KeyAction, pane: &PaneModel) -> KeyCommand {
    let id = pane.id;
    let send = KeyCommand::Send;
    match action {
        KeyAction::Back => send(Command::GoBack(id)),
        KeyAction::Forward => send(Command::GoForward(id)),
        KeyAction::Up => send(Command::GoUp(id)),
        KeyAction::FocusAddress => KeyCommand::FocusAddress,
        KeyAction::FocusSearch => KeyCommand::FocusSearch,
        KeyAction::Refresh => send(Command::Refresh(id)),
        KeyAction::Cancel => {
            if pane.is_loading() {
                send(Command::StopLoading(id))
            } else if pane.search.is_showing() || pane.search.is_preparing() {
                send(Command::SearchClosed(id))
            } else {
                KeyCommand::PassThrough
            }
        }
        KeyAction::SetViewMode(mode) => send(Command::SetViewMode(id, mode)),
        KeyAction::NewWindow => send(Command::NewWindowRequested),
        KeyAction::CloseWindow => send(Command::CloseRequested),
        KeyAction::CycleFocus { reverse } => KeyCommand::CycleFocus { reverse },
        // U3 (BR-O-39): 포커스 맥락 · 선택이 필요해 화면 계층 (`app/shell_ui.rs`) 이 [`undo_command`] ·
        // [`file_key_command`] 로 먼저 처리한다. 여기까지 오면 넘김.
        KeyAction::Undo | KeyAction::Redo | KeyAction::FileKey(_) => KeyCommand::PassThrough,
        // U4 (BR-C-16 · 38 · 59): 키 표 항목은 계획 Step C3, 칼럼뷰 컨트롤 키 우선 · 맥락은 Step C14.
        KeyAction::ViewColumn => send(Command::SetViewMode(id, ViewMode::Column)),
        KeyAction::TogglePreviewPane => send(Command::ToggleSidePanel(SidePanel::Preview)),
        KeyAction::ToggleDetailsPane => send(Command::ToggleSidePanel(SidePanel::Details)),
        // U5 (BR-S-14 · 15 · 17): 분할 키 (전역).
        KeyAction::SetLayout(kind) => send(Command::SetLayout(kind)),
        KeyAction::FocusPane(n) => send(Command::ActivatePane {
            pane: PaneId(n),
            focus: true,
        }),
        KeyAction::CyclePane { reverse } => send(Command::CyclePane { reverse }),
        // U6 (BR-G-50): 설정 창.
        KeyAction::OpenSettings => send(Command::OpenSettings),
        KeyAction::ToggleSidebar => KeyCommand::ToggleSidebar,
        KeyAction::QuickJump => KeyCommand::QuickJump,
        KeyAction::NewTab => send(Command::NewTab),
        KeyAction::ReopenTab => send(Command::ReopenTab),
        KeyAction::CopyPane => KeyCommand::Transfer(false),
        KeyAction::MovePane => KeyCommand::Transfer(true),
        KeyAction::CloseTab => send(Command::CloseTab(None)),
        KeyAction::CycleTab { reverse } => send(Command::CycleTab { reverse }),
        KeyAction::SelectTab(n) => send(Command::SelectTab(usize::from(n))),
        KeyAction::LastTab => send(Command::SelectTab(usize::MAX)),
    }
}

/// 실행 취소 · 다시 실행 키 → `UndoRequested(동작, 포커스 맥락)` (BR-O-20, 경로는 core `undo_route`). 그 밖
/// 동작 = `None`.
pub fn undo_command(action: KeyAction, focus: Focus) -> Option<Command> {
    let undo = match action {
        KeyAction::Undo => UndoAction::Undo,
        KeyAction::Redo => UndoAction::Redo,
        _ => return None,
    };
    Some(Command::UndoRequested(undo, context(focus)))
}

/// Winder 화면 파일 조작 키의 실행 방법 (BR-O-39).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKeyCommand {
    /// `reduce` 에 보낼 명령.
    Send(Command),
    /// 화면 메뉴 (메뉴 키 · Shift+F10): 키를 화면에 넘겨 화면이 `WM_CONTEXTMENU` (포커스 항목 위치) 로 띄운다
    /// (BR-O-24). Winder 가 키를 먹으면 메뉴 키를 뗄 때 Windows 가 만드는 `WM_CONTEXTMENU` 와 겹친다.
    SurfaceMenu,
}

/// 파일 조작 키 + 화면 선택 → 실행 방법 (BR-O-39): Ctrl+C · X = 클립보드, Ctrl+V = 붙여넣기 (현재 폴더), F2 =
/// 이름 바꾸기 (선택 첫 항목), Delete = 휴지통, Shift+Delete = 영구 삭제, Ctrl+Shift+N = 새 폴더 (현재 폴더),
/// Alt+Enter = 속성 (선택 없음 = 현재 폴더). 선택이 비어도 명령은 보낸다 (`reduce` 가 버튼 활성 규칙과 같게 무시).
pub fn file_key_command(op: FileKeyOp, selection: SelectionSnapshot) -> FileKeyCommand {
    let origin = OpOrigin {
        pane: selection.pane,
        surface: selection.surface,
    };
    let delete = |kind: FileOpKind, selection: SelectionSnapshot| {
        Command::FileOpRequested(FileOpRequest {
            kind,
            items: selection.items,
            target: None,
            origin,
        })
    };
    let command = match op {
        FileKeyOp::Copy => Command::ClipboardRequested(ClipIntent::Copy, selection),
        FileKeyOp::Cut => Command::ClipboardRequested(ClipIntent::Cut, selection),
        FileKeyOp::Paste => {
            Command::PasteRequested(selection.pane, selection.surface, selection.folder)
        }
        FileKeyOp::Rename => Command::RenameRequested(selection),
        FileKeyOp::Delete => delete(FileOpKind::Recycle, selection),
        FileKeyOp::DeletePermanent => delete(FileOpKind::DeletePermanent, selection),
        FileKeyOp::NewFolder => {
            Command::NewFolderRequested(selection.pane, selection.surface, selection.folder)
        }
        FileKeyOp::Properties => Command::PropertiesRequested(selection),
        FileKeyOp::ContextMenu => return FileKeyCommand::SurfaceMenu,
    };
    FileKeyCommand::Send(command)
}

/// 기본 보기 안 키가 놓인 자리 (붙여넣기 키 판정용).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKeyPlace {
    /// 활성 pane 기본 보기 (항목 목록 등, 편집 상자 아님).
    View,
    /// 기본 보기 안 편집 상자 (이름 바꾸기 Edit): 글자 붙여넣기.
    ViewEdit,
    /// 기본 보기 밖 (주소창 · 검색창 · 트리 · Winder 화면 등).
    Elsewhere,
}

/// 기본 보기 붙여넣기 키의 처리 (BR-O-01 · 09 변경, 결함 D-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPasteKey {
    /// Winder 가 처리하지 않음 → 다음 경로 (단축키 표 · 기본 보기 가속키 · 입력란).
    NotOurs,
    /// 누르고 있는 동안의 자동 반복: 삼킴 (붙여넣기는 누를 때 1번).
    Swallow,
    /// Winder 붙여넣기 (`PasteRequested(pane, DefaultView, 지금 위치)` → 조작 스레드).
    Paste,
}

/// 기본 보기 붙여넣기 키 판정 (결함 D-1, 순수 계산). 붙여넣기 키 = Ctrl+V · Shift+Insert (다른 수정 키 없음).
/// 기본 보기 가속키로 넘기면 셸이 UI 스레드에서 복사를 끝까지 하므로 (O24 실측 최대 31 s) Winder 붙여넣기
/// (명령 모음 붙여넣기와 같은 경로) 로 처리한다. `can_paste` = 붙여넣기 단추 활성 규칙 (클립보드 파일 형식 +
/// 지금 폴더가 붙여넣기를 받음, BR-O-42) 이 거짓이면 예전처럼 기본 보기에 넘긴다 (상태를 아직 모르는 때 ·
/// 다른 형식 데이터). 편집 상자 안 · 기본 보기 밖은 늘 넘긴다 (글자 붙여넣기).
pub fn view_paste_key(
    virtual_key: u16,
    modifiers: Modifiers,
    place: ViewKeyPlace,
    repeat: bool,
    can_paste: bool,
) -> ViewPasteKey {
    let ctrl_v = virtual_key == u16::from(b'V')
        && modifiers
            == Modifiers {
                ctrl: true,
                ..Modifiers::default()
            };
    let shift_insert = virtual_key == vk::INSERT
        && modifiers
            == Modifiers {
                shift: true,
                ..Modifiers::default()
            };
    if !(ctrl_v || shift_insert) || place != ViewKeyPlace::View || !can_paste {
        return ViewPasteKey::NotOurs;
    }
    if repeat {
        ViewPasteKey::Swallow
    } else {
        ViewPasteKey::Paste
    }
}

/// 칼럼뷰 컨트롤 키 (U4 BR-C-28 · 29 · 55, 계획 Step C14): 키 표가 아니라 칼럼뷰 창이 먼저 처리한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKey {
    /// 활성 열 이동 (`Command::ColumnMove`). `extend` = Shift 범위 확장.
    Move {
        /// 이동.
        mv: ColumnMove,
        /// Shift 범위 확장.
        extend: bool,
    },
    /// Enter = 포커스 항목 열기 (`Command::ColumnOpen`).
    Open,
    /// Ctrl+A = 활성 열 전체 선택 (`Command::ColumnSelectAll`).
    SelectAll,
}

/// 칼럼뷰 창에 포커스가 있을 때 `WM_KEYDOWN` → 칼럼뷰 컨트롤 키 (`None` = 키 표 · 기본 처리로 넘김). `page` =
/// 한 화면 행 수 (PageUp · PageDown). Alt 가 든 조합 (Alt+↑ = 위로 등) 과 Ctrl+방향키는 넘긴다.
pub fn column_key(virtual_key: u16, modifiers: Modifiers, page: usize) -> Option<ColumnKey> {
    if modifiers.alt {
        return None;
    }
    if modifiers.ctrl {
        return (virtual_key == vk::LETTER_A && !modifiers.shift).then_some(ColumnKey::SelectAll);
    }
    let extend = modifiers.shift;
    let page = page.max(1);
    let mv = match virtual_key {
        vk::UP => ColumnMove::Up,
        vk::DOWN => ColumnMove::Down,
        vk::HOME => ColumnMove::Home,
        vk::END => ColumnMove::End,
        vk::PRIOR => ColumnMove::PageUp(page),
        vk::NEXT => ColumnMove::PageDown(page),
        vk::LEFT if !extend => ColumnMove::Left,
        vk::RIGHT if !extend => ColumnMove::Right,
        vk::RETURN if !extend => return Some(ColumnKey::Open),
        _ => return None,
    };
    Some(ColumnKey::Move { mv, extend })
}

/// 칼럼뷰 입력 검색 글자 (`WM_CHAR`, BR-C-30): 제어 문자 · Ctrl · Alt 조합은 `None` (조합 중 글자는 `WM_CHAR` 로
/// 오지 않음 = 완성 글자만).
pub fn type_ahead_char(ch: char, modifiers: Modifiers) -> Option<char> {
    (!ch.is_control() && !modifiers.ctrl && !modifiers.alt).then_some(ch)
}

/// Winder 이름 편집 상자 입력 규칙 (BR-F-73 · BR-O-15 · 16, 순수 계산).
pub mod name_edit {
    use super::FORBIDDEN_NAME_CHARS;

    /// 편집 시작 때 선택할 범위 (UTF-16 위치 `[시작, 끝)`, `EM_SETSEL` 값). 파일 = 마지막 `.` 앞까지 (확장자 제외,
    /// 이름이 `.` 으로 시작하고 다른 `.` 이 없으면 전체), 폴더 · 확장명 숨김 설정 (`extension_shown` 거짓) = 전체.
    pub fn initial_selection(text: &str, is_folder: bool, extension_shown: bool) -> (usize, usize) {
        let all = text.encode_utf16().count();
        if is_folder || !extension_shown {
            return (0, all);
        }
        match text.rfind('.') {
            Some(dot) if dot > 0 => (0, text[..dot].encode_utf16().count()),
            _ => (0, all),
        }
    }

    /// 입력 단계에서 막을 글자 (`WM_CHAR`): 금지 문자 (BR-O-16). 제어 문자는 `WM_CHAR` 로 오는 편집 명령
    /// (Backspace · Ctrl+A · C · V · X · Z 등) 이라 막지 않는다 (붙여넣은 제어 문자는 [`strip_forbidden`]).
    pub fn blocks_char(ch: char) -> bool {
        FORBIDDEN_NAME_CHARS.contains(&ch)
    }

    /// 붙여넣기 등으로 들어온 금지 · 제어 문자를 뺀 글자와 처음 뺀 문자 (`None` = 그대로).
    pub fn strip_forbidden(text: &str) -> (String, Option<char>) {
        let mut first = None;
        let kept = text
            .chars()
            .filter(|&ch| {
                let bad = blocks_char(ch) || ch.is_control();
                if bad && first.is_none() {
                    first = Some(ch);
                }
                !bad
            })
            .collect();
        (kept, first)
    }
}
