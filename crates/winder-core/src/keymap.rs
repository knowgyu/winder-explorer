//! 기본 단축키 표 (C-08 Keymap, BR-N-51 ~ 56, AC-26-1 · AC-26-2 의 U2 부분).
//!
//! 키 표는 데이터 ([`Keymap`]): U5 전용 키 · U6 사용자 정의는 같은 표에 추가한다. 가상 키 → [`KeyChord`]
//! 변환 · 포커스 → [`KeyContext`] 판정 · [`KeyAction`] → `Command` 변환 (활성 pane 기준) 은 화면 계층이
//! 한다. 표에 없는 키는 포커스 컨트롤 (기본 보기 가속키 · 트리 · 입력란) 이 처리한다 (BR-N-52): 기본 보기
//! (`View`) 의 파일 조작 키 (Ctrl+C · X · V · Z · Y, F2, Delete, Shift+Delete, Ctrl+Shift+N, Alt+Enter, Enter)
//! 는 표에 넣지 않는다. U3: 칼럼뷰 (`Column`) 는 기본 보기와 맥락을 나누고, Winder 화면 파일 조작 키 ·
//! 기본 보기 밖 Ctrl+Z · Y 는 `Column` · `Tree` · `AddressBar` · `Other` 맥락에만 둔다 (BR-O-39).

use crate::layout::LayoutKind;
use crate::view::ViewMode;

/// 키 (가상 키 중 Winder 가 이름으로 다루는 것 + 그 밖 가상 키 번호).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    /// 영문자 (대문자로 저장).
    Letter(char),
    /// 숫자 0 ~ 9 (위쪽 숫자 줄).
    Digit(u8),
    /// 기능 키 F1 ~ F24.
    Function(u8),
    /// ←.
    Left,
    /// →.
    Right,
    /// ↑.
    Up,
    /// ↓.
    Down,
    /// Backspace.
    Backspace,
    /// Esc.
    Escape,
    /// Enter.
    Enter,
    /// Tab.
    Tab,
    /// Delete.
    Delete,
    /// Home.
    Home,
    /// End.
    End,
    /// Space.
    Space,
    /// 그 밖의 가상 키 (번호 그대로).
    Other(u16),
}

impl KeyCode {
    /// 메뉴 키 (응용 프로그램 키, 가상 키 `VK_APPS` = 0x5D). 이름 있는 키가 아니라 [`KeyCode::Other`] 로 온다.
    pub const MENU: KeyCode = KeyCode::Other(0x5D);
}

/// 키 조합 (U1 `HotkeyCombo` 와 별개: 실행 단축키는 전역 등록용).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    /// Ctrl.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// 키.
    pub key: KeyCode,
}

impl KeyChord {
    /// 수정 키 없는 키.
    pub const fn plain(key: KeyCode) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            key,
        }
    }

    /// Ctrl + 키.
    pub const fn ctrl(key: KeyCode) -> Self {
        Self {
            ctrl: true,
            ..Self::plain(key)
        }
    }

    /// Alt + 키.
    pub const fn alt(key: KeyCode) -> Self {
        Self {
            alt: true,
            ..Self::plain(key)
        }
    }

    /// Shift + 키.
    pub const fn shift(key: KeyCode) -> Self {
        Self {
            shift: true,
            ..Self::plain(key)
        }
    }

    /// Ctrl + Shift + 키.
    pub const fn ctrl_shift(key: KeyCode) -> Self {
        Self {
            ctrl: true,
            shift: true,
            ..Self::plain(key)
        }
    }

    /// Alt + Shift + 키.
    pub const fn alt_shift(key: KeyCode) -> Self {
        Self {
            alt: true,
            shift: true,
            ..Self::plain(key)
        }
    }

    /// Ctrl + Alt + 키 (U5 레이아웃).
    pub const fn ctrl_alt(key: KeyCode) -> Self {
        Self {
            ctrl: true,
            alt: true,
            ..Self::plain(key)
        }
    }

    /// Ctrl + Alt + Shift + 키 (U5 2분할 상하).
    pub const fn ctrl_alt_shift(key: KeyCode) -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: true,
            ..Self::plain(key)
        }
    }
}

/// 포커스 영역 (BR-N-52, U3 BR-O-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyContext {
    /// 기본 보기 (`IExplorerBrowser`).
    View,
    /// 칼럼뷰 (U3 = debug 칼럼뷰 시험 패널, U4 = 칼럼뷰). U2 까지는 `View` 에 포함.
    Column,
    /// 폴더 트리.
    Tree,
    /// 주소창 표시 모드 (breadcrumb).
    AddressBar,
    /// 주소창 편집 모드.
    AddressEdit,
    /// 검색창.
    SearchBox,
    /// Winder 이름 편집 상자 (BR-F-73 · BR-O-15). 글자 편집 키는 편집 상자가 처리.
    NameEdit,
    /// 그 밖 (명령 모음 · 배너 등).
    Other,
}

impl KeyContext {
    /// 모든 영역 ("전역" 키의 맥락).
    pub const ALL: [KeyContext; 8] = [
        KeyContext::View,
        KeyContext::Column,
        KeyContext::Tree,
        KeyContext::AddressBar,
        KeyContext::AddressEdit,
        KeyContext::SearchBox,
        KeyContext::NameEdit,
        KeyContext::Other,
    ];
}

/// Winder 가 처리하는 동작 (BR-N-51). `Command` 변환은 화면 계층.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyAction {
    /// 뒤로 (`GoBack`).
    Back,
    /// 앞으로 (`GoForward`).
    Forward,
    /// 위로 (`GoUp`).
    Up,
    /// 주소창 편집 시작 (BR-N-10).
    FocusAddress,
    /// 검색창 포커스 · 전체 선택.
    FocusSearch,
    /// 새로 고침 (`Refresh`, BR-N-50).
    Refresh,
    /// 중지 (대기 중) → 검색 닫기 (검색 결과 화면) 순 (BR-N-46 · 34).
    Cancel,
    /// 보기 모드 (Ctrl+Shift+1 ~ 8, BR-N-22).
    SetViewMode(ViewMode),
    /// 새 창 (`NewWindowRequested`, BR-N-54).
    NewWindow,
    /// 창 닫기 (`CloseRequested`, BR-N-55).
    CloseWindow,
    /// 포커스 순환 (트리 → 주소창 → 검색창 → 기본 보기, `reverse` = 반대, BR-N-55).
    CycleFocus {
        /// 반대 방향 (Shift+F6).
        reverse: bool,
    },
    /// 실행 취소 (Ctrl+Z, 기본 보기 밖, BR-O-20 · 39).
    Undo,
    /// 다시 실행 (Ctrl+Y, 기본 보기 밖, BR-O-20 · 39).
    Redo,
    /// Winder 화면 파일 조작 키 (`Column` 맥락만, BR-O-39).
    FileKey(FileKeyOp),
    /// 칼럼뷰로 전환 (Ctrl+Shift+9, 전역, U4 BR-C-16 · 59).
    ViewColumn,
    /// 미리보기 창 켜기 · 끄기 (Alt+P, 전역, U4 BR-C-38 · 59).
    TogglePreviewPane,
    /// 세부 정보 창 켜기 · 끄기 (Alt+Shift+P, 전역, U4 BR-C-38 · 59).
    ToggleDetailsPane,
    /// 레이아웃 전환 (Ctrl+Alt+1 · 2 · Shift+2 · 3 · 4, 전역, U5 BR-S-17).
    SetLayout(LayoutKind),
    /// 번호 pane 활성화 + 포커스 (Alt+1 ~ 4, 값 = 0 ~ 3, 전역, U5 BR-S-14).
    FocusPane(u8),
    /// 보이는 pane 순환 (Ctrl+F6 · Ctrl+Shift+F6, 전역, U5 BR-S-15).
    CyclePane {
        /// 이전 방향.
        reverse: bool,
    },
    /// 설정 창 (Ctrl+, , U6 BR-G-50).
    OpenSettings,
    /// 사이드바 (폴더 트리) 숨기기 · 보이기 (Ctrl+B, U9 FR-37).
    ToggleSidebar,
    /// 빠른 이동 (Ctrl+P, U12 FR-46).
    QuickJump,
    /// 새 탭 (Ctrl+T, U15 FR-51).
    NewTab,
    /// 탭 닫기 (Ctrl+W, 마지막 탭 = 창 닫기).
    CloseTab,
    CopyPane,
    MovePane,
    ReopenTab,
    /// 다음 · 이전 탭 (Ctrl+Tab · Ctrl+Shift+Tab).
    CycleTab {
        /// 이전 방향.
        reverse: bool,
    },
    /// n 번째 탭 (Ctrl+1 ~ 8, 0 부터).
    SelectTab(u8),
    /// 마지막 탭 (Ctrl+9).
    LastTab,
}

/// Winder 화면 파일 조작 키의 동작 (BR-O-39). 기본 보기에서는 쓰지 않는다 (기본 보기 가속키, BR-O-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKeyOp {
    /// 복사 (Ctrl+C).
    Copy,
    /// 잘라내기 (Ctrl+X).
    Cut,
    /// 붙여넣기 (Ctrl+V).
    Paste,
    /// 이름 바꾸기 (F2).
    Rename,
    /// 휴지통으로 삭제 (Delete).
    Delete,
    /// 영구 삭제 (Shift+Delete).
    DeletePermanent,
    /// 새 폴더 (Ctrl+Shift+N).
    NewFolder,
    /// 속성 (Alt+Enter).
    Properties,
    /// 메뉴 (메뉴 키 · Shift+F10).
    ContextMenu,
}

/// 표 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding {
    /// 키 조합.
    pub chord: KeyChord,
    /// 이 키가 동작하는 포커스 영역.
    pub contexts: Vec<KeyContext>,
    /// 동작.
    pub action: KeyAction,
}

/// 단축키 표 (BR-N-56).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<KeyBinding>,
}

impl Default for Keymap {
    fn default() -> Self {
        default_keymap()
    }
}

/// 같은 맥락에 같은 키가 2번 이상 있는 경우 (BR-N-56).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyConflict {
    /// 키.
    pub chord: KeyChord,
    /// 맥락.
    pub context: KeyContext,
}

impl Keymap {
    /// 표로 만든다.
    pub fn new(bindings: Vec<KeyBinding>) -> Self {
        Self { bindings }
    }

    /// 표 줄 목록.
    pub fn bindings(&self) -> &[KeyBinding] {
        &self.bindings
    }

    /// 이 맥락에서 이 키의 동작 (BR-N-52). 없으면 `None` = 포커스 컨트롤이 처리. 겹치면 표의 앞 줄.
    pub fn resolve(&self, chord: KeyChord, context: KeyContext) -> Option<KeyAction> {
        self.bindings
            .iter()
            .find(|b| b.chord == chord && b.contexts.contains(&context))
            .map(|b| b.action)
    }

    /// 같은 맥락 · 같은 키 중복 목록 (기본 표 = 빈 목록, BR-N-56).
    pub fn find_conflicts(&self) -> Vec<KeyConflict> {
        let mut seen = std::collections::HashSet::new();
        let mut conflicts = Vec::new();
        for binding in &self.bindings {
            for &context in &binding.contexts {
                let conflict = KeyConflict {
                    chord: binding.chord,
                    context,
                };
                if !seen.insert(conflict) && !conflicts.contains(&conflict) {
                    conflicts.push(conflict);
                }
            }
        }
        conflicts
    }
}

/// 기본 단축키 표 (U2 BR-N-51 표, U2 의 `View` 줄은 `Column` 에도 둠) + U3 추가분 (BR-O-39):
///
/// - `Tree` · `AddressBar` · `Other` = Ctrl+Z · Y (기본 보기 밖 실행 취소, BR-O-20). 트리의 그 밖 파일 조작
///   키는 없음 (계획 Step O16 실측: 트리 메뉴 · 드래그 · 드롭 · F2 모두 컨트롤 기본 기능)
/// - `Column` (Winder 화면) = 파일 조작 키 · 메뉴 키 · Shift+F10 · Ctrl+Z · Y
/// - `View` (기본 보기) = 추가 없음 (기본 보기 가속키, BR-O-01). Ctrl+Shift+N 은 기본 보기가 처리하지 않아
///   (BR-O-18, Step O13 실측) 화면 계층이 단축키 표 앞에서 새 폴더로 처리한다 (이름 편집 상자 제외)
///
/// U4 추가분 (BR-C-59, 전역): Ctrl+Shift+9 = 칼럼뷰, Alt+P = 미리보기 창, Alt+Shift+P = 세부 정보 창. 열 안
/// 이동 · 입력 검색 키는 칼럼뷰 컨트롤이 처리한다 (표 아님, BR-C-28 · 30).
pub fn default_keymap() -> Keymap {
    use KeyCode::{Backspace, Delete, Enter, Escape, Function, Left, Letter, Right, Up};
    let global = || KeyContext::ALL.to_vec();
    let mut bindings = vec![
        bind(
            KeyChord::ctrl_alt(Function(5)),
            vec![KeyContext::View, KeyContext::Column],
            KeyAction::CopyPane,
        ),
        bind(
            KeyChord::ctrl_alt(Function(6)),
            vec![KeyContext::View, KeyContext::Column],
            KeyAction::MovePane,
        ),
        bind(KeyChord::alt(Left), global(), KeyAction::Back),
        bind(KeyChord::alt(Right), global(), KeyAction::Forward),
        bind(KeyChord::alt(Up), global(), KeyAction::Up),
        bind(
            KeyChord::plain(Backspace),
            vec![KeyContext::View, KeyContext::Column, KeyContext::Tree],
            KeyAction::Back,
        ),
        bind(
            KeyChord::ctrl(Letter('L')),
            global(),
            KeyAction::FocusAddress,
        ),
        bind(
            KeyChord::alt(Letter('D')),
            global(),
            KeyAction::FocusAddress,
        ),
        bind(
            KeyChord::plain(Function(4)),
            global(),
            KeyAction::FocusAddress,
        ),
        bind(
            KeyChord::ctrl(Letter('F')),
            global(),
            KeyAction::FocusSearch,
        ),
        bind(
            KeyChord::ctrl(Letter('E')),
            global(),
            KeyAction::FocusSearch,
        ),
        bind(
            KeyChord::plain(Function(3)),
            global(),
            KeyAction::FocusSearch,
        ),
        bind(KeyChord::plain(Function(5)), global(), KeyAction::Refresh),
        // FR-62: Ctrl+R = 새로 고침 (탐색기와 같음).
        bind(KeyChord::ctrl(Letter('R')), global(), KeyAction::Refresh),
        bind(
            KeyChord::plain(Escape),
            vec![KeyContext::View, KeyContext::Column, KeyContext::AddressBar],
            KeyAction::Cancel,
        ),
        bind(KeyChord::ctrl(Letter('N')), global(), KeyAction::NewWindow),
        // U15 (FR-51): Ctrl+W = 탭 닫기 (마지막 탭이면 창 닫기, 탐색기 탭과 같음).
        bind(
            KeyChord::ctrl_shift(Letter('T')),
            global(),
            KeyAction::ReopenTab,
        ),
        bind(KeyChord::ctrl(Letter('W')), global(), KeyAction::CloseTab),
        bind(
            KeyChord::plain(Function(6)),
            global(),
            KeyAction::CycleFocus { reverse: false },
        ),
        bind(
            KeyChord::shift(Function(6)),
            global(),
            KeyAction::CycleFocus { reverse: true },
        ),
    ];
    for (n, mode) in (1u8..).zip(ViewMode::STANDARD) {
        bindings.push(bind(
            KeyChord::ctrl_shift(KeyCode::Digit(n)),
            global(),
            KeyAction::SetViewMode(mode),
        ));
    }
    // U4 (BR-C-59): 칼럼뷰 · 오른쪽 패널 (전역).
    bindings.push(bind(
        KeyChord::ctrl_shift(KeyCode::Digit(9)),
        global(),
        KeyAction::ViewColumn,
    ));
    bindings.push(bind(
        KeyChord::alt(Letter('P')),
        global(),
        KeyAction::TogglePreviewPane,
    ));
    bindings.push(bind(
        KeyChord::alt_shift(Letter('P')),
        global(),
        KeyAction::ToggleDetailsPane,
    ));
    // U5 (BR-S-17): 레이아웃 · pane 이동 (전역, 탐색기 키와 겹치지 않음).
    let layouts = [
        (KeyChord::ctrl_alt(KeyCode::Digit(1)), LayoutKind::One),
        (
            KeyChord::ctrl_alt(KeyCode::Digit(2)),
            LayoutKind::TwoColumns,
        ),
        (
            KeyChord::ctrl_alt_shift(KeyCode::Digit(2)),
            LayoutKind::TwoRows,
        ),
        (KeyChord::ctrl_alt(KeyCode::Digit(3)), LayoutKind::Three),
        (KeyChord::ctrl_alt(KeyCode::Digit(4)), LayoutKind::Four),
    ];
    for (chord, kind) in layouts {
        bindings.push(bind(chord, global(), KeyAction::SetLayout(kind)));
    }
    for n in 0u8..4 {
        bindings.push(bind(
            KeyChord::alt(KeyCode::Digit(n + 1)),
            global(),
            KeyAction::FocusPane(n),
        ));
    }
    bindings.push(bind(
        KeyChord::ctrl(Function(6)),
        global(),
        KeyAction::CyclePane { reverse: false },
    ));
    bindings.push(bind(
        KeyChord::ctrl_shift(Function(6)),
        global(),
        KeyAction::CyclePane { reverse: true },
    ));
    // U6 (BR-G-50): 설정 창 Ctrl+, (탐색기 키와 겹치지 않음).
    bindings.push(bind(
        KeyChord::ctrl(KeyCode::Other(0xBC)),
        global(),
        KeyAction::OpenSettings,
    ));
    // U9 (FR-37): 사이드바 숨기기 · 보이기 Ctrl+B (탐색기 키와 겹치지 않음).
    bindings.push(bind(
        KeyChord::ctrl(Letter('B')),
        global(),
        KeyAction::ToggleSidebar,
    ));
    // U15 (FR-51): 탭 키 (탐색기 탭과 같음).
    bindings.push(bind(
        KeyChord::ctrl(Letter('T')),
        global(),
        KeyAction::NewTab,
    ));
    bindings.push(bind(
        KeyChord::ctrl(KeyCode::Tab),
        global(),
        KeyAction::CycleTab { reverse: false },
    ));
    bindings.push(bind(
        KeyChord::ctrl_shift(KeyCode::Tab),
        global(),
        KeyAction::CycleTab { reverse: true },
    ));
    for n in 1..=8u8 {
        bindings.push(bind(
            KeyChord::ctrl(KeyCode::Digit(n)),
            global(),
            KeyAction::SelectTab(n - 1),
        ));
    }
    bindings.push(bind(
        KeyChord::ctrl(KeyCode::Digit(9)),
        global(),
        KeyAction::LastTab,
    ));
    // U12 (FR-46): 빠른 이동 Ctrl+P (탐색기 키와 겹치지 않음).
    bindings.push(bind(
        KeyChord::ctrl(Letter('P')),
        global(),
        KeyAction::QuickJump,
    ));
    // U3 (BR-O-39): 기본 보기 밖 Ctrl+Z · Y.
    let undo_contexts = || {
        vec![
            KeyContext::Column,
            KeyContext::Tree,
            KeyContext::AddressBar,
            KeyContext::Other,
        ]
    };
    bindings.push(bind(
        KeyChord::ctrl(Letter('Z')),
        undo_contexts(),
        KeyAction::Undo,
    ));
    bindings.push(bind(
        KeyChord::ctrl(Letter('Y')),
        undo_contexts(),
        KeyAction::Redo,
    ));
    // U3 (BR-O-39): Winder 화면 (칼럼뷰) 파일 조작 키.
    for (chord, op) in [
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
    ] {
        bindings.push(bind(
            chord,
            vec![KeyContext::Column],
            KeyAction::FileKey(op),
        ));
    }
    Keymap::new(bindings)
}

fn bind(chord: KeyChord, contexts: Vec<KeyContext>, action: KeyAction) -> KeyBinding {
    KeyBinding {
        chord,
        contexts,
        action,
    }
}
