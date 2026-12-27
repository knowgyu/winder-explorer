//! 설정 모델 (U6 C-06 SettingsModel, LC-55, BR-G-01 ~ 06 · 10 ~ 15 · 20 ~ 25).
//!
//! - 파일 형식 = TOML 부분 집합 ([`crate::toml_lite`]), 항목 단위 읽기: 읽지 못한 항목만 기본값으로 바꾸고
//!   [`LoadReport::replaced`] 에 이름을 남긴다 (AC-27-3)
//! - 키 재정의 = 기본 키 표의 (동작, 순번) 자리의 키를 바꾸거나 비운다 ([`apply_overrides`]). 충돌하는 재정의는
//!   버리고 기본값 (BR-G-20)

use crate::hotkey::HotkeyCombo;
use crate::keymap::{
    FileKeyOp, KeyAction, KeyBinding, KeyChord, KeyCode, KeyContext, Keymap, default_keymap,
};
use crate::layout::{LayoutKind, LayoutModel, Ratios};
use crate::session::WindowPlacement;
use crate::strings::{StrKey, text, text_with};
use crate::theme::ThemeMode;
use crate::toml_lite::{Doc, Table, Value, Writer};
use crate::view::{
    ICON_EXTRA_LARGE, ICON_LARGE, ICON_MEDIUM, ICON_SMALL, SortKey, SortSpec, ViewMode,
};

/// 설정 파일 이름 (`%APPDATA%\Winder\` 아래).
pub const SETTINGS_FILE: &str = "settings.toml";
/// 형식 판.
pub const SETTINGS_VERSION: i64 = 1;
/// `last.views` 최대 개수 (pane 수).
pub const MAX_VIEWS: usize = 4;

/// 시작 위치 종류 (BR-G-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartKind {
    /// 내 PC (기본).
    #[default]
    ThisPc,
    /// 사용자 폴더.
    Profile,
    /// 바탕화면.
    Desktop,
    /// 직접 지정 폴더.
    Folder,
}

impl StartKind {
    /// 모든 종류 (설정 창 순서).
    pub const ALL: [StartKind; 4] = [
        StartKind::ThisPc,
        StartKind::Profile,
        StartKind::Desktop,
        StartKind::Folder,
    ];

    /// 파일 표기.
    pub fn name(self) -> &'static str {
        match self {
            StartKind::ThisPc => "this_pc",
            StartKind::Profile => "profile",
            StartKind::Desktop => "desktop",
            StartKind::Folder => "folder",
        }
    }

    /// [`StartKind::name`] 의 반대.
    pub fn from_name(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == text)
    }
}

/// 시작 위치 설정.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StartSetting {
    /// 종류.
    pub kind: StartKind,
    /// 직접 지정 폴더 (`kind = Folder` 일 때만 씀).
    pub folder: String,
}

/// 키 재정의 1건: 기본 키 표에서 `action` 의 `slot` 번째 (0부터) 바인딩 키를 `key` 로 (`None` = 키 없음).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyOverride {
    /// 동작 이름 ([`action_name`]).
    pub action: String,
    /// 그 동작의 기본 바인딩 순번.
    pub slot: u8,
    /// 새 키 (`None` = 비움).
    pub key: Option<KeyChord>,
}

/// 실행 단축키 설정 (화면 초기값 기록, 실제 상태 = 레지스트리 · 상주 프로세스).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSetting {
    /// 켜짐.
    pub enabled: bool,
    /// 조합.
    pub combo: HotkeyCombo,
}

impl Default for LaunchSetting {
    fn default() -> Self {
        Self {
            enabled: false,
            combo: HotkeyCombo::DEFAULT,
        }
    }
}

/// 마지막으로 닫은 창의 레이아웃 (BR-G-13 · 15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastLayout {
    /// 레이아웃 · 비율.
    pub layout: LayoutModel,
    /// pane 번호 순 보기 모드 (최대 4, 모자라면 자세히).
    pub views: Vec<ViewMode>,
    /// 창 자리 (BR-G-16). 1.0.2 까지의 파일에는 없음 = 기본 자리.
    pub window: Option<WindowPlacement>,
    /// 마지막으로 고른 정렬. 창을 닫을 때가 아니라 고른 즉시 바뀐다 (먼저 연 창이 나중에 닫혀도 되돌아가지 않게).
    pub sort: SortSpec,
}

impl Default for LastLayout {
    fn default() -> Self {
        Self {
            layout: LayoutModel::default(),
            views: vec![ViewMode::Details],
            window: None,
            sort: SortSpec::default(),
        }
    }
}

impl LastLayout {
    /// pane 번호의 보기 모드 (없으면 자세히).
    pub fn view(&self, pane: usize) -> ViewMode {
        self.views.get(pane).copied().unwrap_or(ViewMode::Details)
    }
}

/// 비정상 종료 뒤 남은 창 복원 방식 (U10 FR-42).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RestorePolicy {
    /// 안내 배너로 묻기 (U6 기본).
    #[default]
    Ask,
    /// 묻지 않고 복원.
    Always,
    /// 묻지 않고 버림.
    Never,
}

impl RestorePolicy {
    /// 파일 이름.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Always => "always",
            Self::Never => "never",
        }
    }

    /// 이름 → 값.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Ask, Self::Always, Self::Never]
            .into_iter()
            .find(|p| p.name() == name)
    }
}

/// 일반 설정 (U10 FR-42, `[general]`). 1 사이클 파일에는 없음 = 기본값.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralSetting {
    /// 마지막 레이아웃 · 보기 모드 기억 (끄면 새 창 = 1분할 + `default_view`).
    pub remember_layout: bool,
    /// 비정상 종료 뒤 복원.
    pub restore: RestorePolicy,
    /// 새 창 기본 보기 모드 (레이아웃 기억을 끈 경우).
    pub default_view: ViewMode,
    /// 설정 창 마지막 범주 (이름).
    pub settings_page: String,
    /// 테마 (U13 FR-53).
    pub theme: ThemeMode,
    /// 자동 업데이트 (U20 FR-63): 08 ~ 18시 2시간마다 확인 · 받기, 다음 시작 때 적용.
    pub auto_update: bool,
    /// Win+E 로 Winder 열기 (U21 FR-71, 기본 꺼짐). 실제 상태 = HKCU 레지스트리 (켜고 끌 때만 씀).
    pub win_e: bool,
}

impl Default for GeneralSetting {
    fn default() -> Self {
        Self {
            remember_layout: true,
            restore: RestorePolicy::Ask,
            default_view: ViewMode::Details,
            settings_page: String::new(),
            theme: ThemeMode::System,
            auto_update: true,
            win_e: false,
        }
    }
}

/// 설정 전체.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Settings {
    /// 일반 (U10).
    pub general: GeneralSetting,
    /// 시작 위치.
    pub start: StartSetting,
    /// 키 재정의.
    pub keys: Vec<KeyOverride>,
    /// 실행 단축키.
    pub launch: LaunchSetting,
    /// 마지막 레이아웃.
    pub last: LastLayout,
    /// 사이드바 (U9, FR-36 ~ 39). 1 사이클 파일에는 없음 (없으면 기본값, 대체로 기록하지 않음).
    pub sidebar: crate::sidebar::SidebarSetting,
}

/// 읽기 결과 (AC-27-3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadReport {
    /// 쓸 수 있는 설정 (항상 유효).
    pub settings: Settings,
    /// 기본값으로 바꾼 항목 이름 (`start.kind`, `keys[2]` 등).
    pub replaced: Vec<String>,
    /// 파일 내용을 하나도 쓰지 못함 (비어 있거나 모든 줄 오류).
    pub unreadable: bool,
}

impl LoadReport {
    /// 원본을 백업해야 함 (BR-G-04).
    pub fn backup_needed(&self) -> bool {
        self.unreadable || !self.replaced.is_empty()
    }
}

// ---------- 이름 표기 ----------

/// 보기 모드 파일 표기.
pub fn view_name(mode: ViewMode) -> String {
    match mode {
        ViewMode::Icons {
            size_px: ICON_EXTRA_LARGE,
        } => "extra_large_icons".to_owned(),
        ViewMode::Icons {
            size_px: ICON_LARGE,
        } => "large_icons".to_owned(),
        ViewMode::Icons {
            size_px: ICON_MEDIUM,
        } => "medium_icons".to_owned(),
        ViewMode::Icons {
            size_px: ICON_SMALL,
        } => "small_icons".to_owned(),
        ViewMode::Icons { size_px } => format!("icons_{size_px}"),
        ViewMode::List => "list".to_owned(),
        ViewMode::Details => "details".to_owned(),
        ViewMode::Tiles => "tiles".to_owned(),
        ViewMode::Content => "content".to_owned(),
        ViewMode::Column => "column".to_owned(),
    }
}

/// [`view_name`] 의 반대.
pub fn view_from_name(text: &str) -> Option<ViewMode> {
    let icons = |size_px| Some(ViewMode::Icons { size_px });
    match text {
        "extra_large_icons" => icons(ICON_EXTRA_LARGE),
        "large_icons" => icons(ICON_LARGE),
        "medium_icons" => icons(ICON_MEDIUM),
        "small_icons" => icons(ICON_SMALL),
        "list" => Some(ViewMode::List),
        "details" => Some(ViewMode::Details),
        "tiles" => Some(ViewMode::Tiles),
        "content" => Some(ViewMode::Content),
        "column" => Some(ViewMode::Column),
        _ => {
            let size: u16 = text.strip_prefix("icons_")?.parse().ok()?;
            (16..=256)
                .contains(&size)
                .then_some(ViewMode::Icons { size_px: size })
        }
    }
}

/// 동작 표시 이름 (설정 창 목록, 한국어).
pub fn action_label(action: KeyAction) -> String {
    let plain = |key| text(key).to_owned();
    match action {
        KeyAction::Back => plain(StrKey::ActionBack),
        KeyAction::Forward => plain(StrKey::ActionForward),
        KeyAction::Up => plain(StrKey::ActionUp),
        KeyAction::FocusAddress => plain(StrKey::ActionFocusAddress),
        KeyAction::FocusSearch => plain(StrKey::ActionFocusSearch),
        KeyAction::Refresh => plain(StrKey::ActionRefresh),
        KeyAction::Cancel => plain(StrKey::ActionCancel),
        KeyAction::SetViewMode(mode) => text_with(StrKey::ActionViewMode, &[&mode.label()]),
        KeyAction::NewWindow => plain(StrKey::ActionNewWindow),
        KeyAction::CloseWindow => plain(StrKey::ActionCloseWindow),
        KeyAction::CycleFocus { reverse: false } => plain(StrKey::ActionCycleFocus),
        KeyAction::CycleFocus { reverse: true } => plain(StrKey::ActionCycleFocusReverse),
        KeyAction::Undo => plain(StrKey::ActionUndo),
        KeyAction::Redo => plain(StrKey::ActionRedo),
        KeyAction::FileKey(op) => {
            let name = text(match op {
                FileKeyOp::Copy => StrKey::FileCopy,
                FileKeyOp::Cut => StrKey::FileCut,
                FileKeyOp::Paste => StrKey::FilePaste,
                FileKeyOp::Rename => StrKey::FileRename,
                FileKeyOp::Delete => StrKey::FileDelete,
                FileKeyOp::DeletePermanent => StrKey::FileDeletePermanent,
                FileKeyOp::NewFolder => StrKey::FileNewFolder,
                FileKeyOp::Properties => StrKey::FileProperties,
                FileKeyOp::ContextMenu => StrKey::FileContextMenu,
            });
            text_with(StrKey::ActionFile, &[name])
        }
        KeyAction::ViewColumn => text_with(StrKey::ActionViewMode, &[&ViewMode::Column.label()]),
        KeyAction::TogglePreviewPane => plain(StrKey::ActionTogglePreview),
        KeyAction::ToggleDetailsPane => plain(StrKey::ActionToggleDetails),
        KeyAction::SetLayout(kind) => text_with(StrKey::ActionLayout, &[kind.label()]),
        KeyAction::FocusPane(n) => {
            text_with(StrKey::ActionFocusPane, &[&(u16::from(n) + 1).to_string()])
        }
        KeyAction::CyclePane { reverse: false } => plain(StrKey::ActionCyclePane),
        KeyAction::CyclePane { reverse: true } => plain(StrKey::ActionCyclePaneReverse),
        KeyAction::OpenSettings => plain(StrKey::Settings),
        KeyAction::ToggleSidebar => plain(StrKey::ActionToggleSidebar),
        KeyAction::QuickJump => plain(StrKey::ActionQuickJump),
        KeyAction::NewTab => plain(StrKey::ActionNewTab),
        KeyAction::ReopenTab => plain(StrKey::ActionReopenTab),
        KeyAction::CopyPane => plain(StrKey::ActionCopyPane),
        KeyAction::MovePane => plain(StrKey::ActionMovePane),
        KeyAction::CloseTab => plain(StrKey::ActionCloseTab),
        KeyAction::CycleTab { reverse: false } => plain(StrKey::ActionNextTab),
        KeyAction::CycleTab { reverse: true } => plain(StrKey::ActionPrevTab),
        KeyAction::SelectTab(n) => {
            text_with(StrKey::ActionSelectTab, &[&(u16::from(n) + 1).to_string()])
        }
        KeyAction::LastTab => plain(StrKey::ActionLastTab),
    }
}

/// 맥락 표시 (모든 맥락 = 전역).
pub fn context_label(contexts: &[KeyContext]) -> String {
    if KeyContext::ALL.iter().all(|c| contexts.contains(c)) {
        return text(StrKey::ContextGlobal).to_owned();
    }
    contexts
        .iter()
        .map(|c| {
            text(match c {
                KeyContext::View => StrKey::ContextView,
                KeyContext::Column => StrKey::ContextColumn,
                KeyContext::Tree => StrKey::ContextTree,
                KeyContext::AddressBar => StrKey::ContextAddressBar,
                KeyContext::AddressEdit => StrKey::ContextAddressEdit,
                KeyContext::SearchBox => StrKey::ContextSearch,
                KeyContext::NameEdit => StrKey::ContextNameEdit,
                KeyContext::Other => StrKey::ContextOther,
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 동작 이름 (설정 파일 · 설정 창 공통 고정 표기).
pub fn action_name(action: KeyAction) -> String {
    match action {
        KeyAction::Back => "back".to_owned(),
        KeyAction::Forward => "forward".to_owned(),
        KeyAction::Up => "up".to_owned(),
        KeyAction::FocusAddress => "focus_address".to_owned(),
        KeyAction::FocusSearch => "focus_search".to_owned(),
        KeyAction::Refresh => "refresh".to_owned(),
        KeyAction::Cancel => "cancel".to_owned(),
        KeyAction::SetViewMode(mode) => format!("view_{}", view_name(mode)),
        KeyAction::NewWindow => "new_window".to_owned(),
        KeyAction::CloseWindow => "close_window".to_owned(),
        KeyAction::CycleFocus { reverse: false } => "cycle_focus".to_owned(),
        KeyAction::CycleFocus { reverse: true } => "cycle_focus_reverse".to_owned(),
        KeyAction::Undo => "undo".to_owned(),
        KeyAction::Redo => "redo".to_owned(),
        KeyAction::FileKey(op) => format!(
            "file_{}",
            match op {
                FileKeyOp::Copy => "copy",
                FileKeyOp::Cut => "cut",
                FileKeyOp::Paste => "paste",
                FileKeyOp::Rename => "rename",
                FileKeyOp::Delete => "delete",
                FileKeyOp::DeletePermanent => "delete_permanent",
                FileKeyOp::NewFolder => "new_folder",
                FileKeyOp::Properties => "properties",
                FileKeyOp::ContextMenu => "context_menu",
            }
        ),
        KeyAction::ViewColumn => "view_column_toggle".to_owned(),
        KeyAction::TogglePreviewPane => "toggle_preview".to_owned(),
        KeyAction::ToggleDetailsPane => "toggle_details".to_owned(),
        KeyAction::SetLayout(kind) => format!("layout_{}", kind.name()),
        KeyAction::FocusPane(n) => format!("focus_pane_{}", u16::from(n) + 1),
        KeyAction::CyclePane { reverse: false } => "cycle_pane".to_owned(),
        KeyAction::CyclePane { reverse: true } => "cycle_pane_reverse".to_owned(),
        KeyAction::OpenSettings => "open_settings".to_owned(),
        KeyAction::ToggleSidebar => "toggle_sidebar".to_owned(),
        KeyAction::QuickJump => "quick_jump".to_owned(),
        KeyAction::NewTab => "new_tab".to_owned(),
        KeyAction::ReopenTab => "reopen_tab".to_owned(),
        KeyAction::CopyPane => "copy_pane".to_owned(),
        KeyAction::MovePane => "move_pane".to_owned(),
        KeyAction::CloseTab => "close_tab".to_owned(),
        KeyAction::CycleTab { reverse: false } => "next_tab".to_owned(),
        KeyAction::CycleTab { reverse: true } => "prev_tab".to_owned(),
        KeyAction::SelectTab(n) => format!("tab_{}", u16::from(n) + 1),
        KeyAction::LastTab => "last_tab".to_owned(),
    }
}

/// 기본 키 표의 동작 (처음 나온 순서, 중복 없음).
pub fn default_actions() -> Vec<KeyAction> {
    let mut actions: Vec<KeyAction> = Vec::new();
    for binding in default_keymap().bindings() {
        if !actions.contains(&binding.action) {
            actions.push(binding.action);
        }
    }
    actions
}

/// 이름 → 동작 (기본 키 표에 있는 동작만).
pub fn action_from_name(name: &str) -> Option<KeyAction> {
    default_actions()
        .into_iter()
        .find(|a| action_name(*a) == name)
}

/// 키 조합 표기 (`Ctrl+Alt+Shift+K`).
pub fn chord_text(chord: KeyChord) -> String {
    let mut parts: Vec<String> = Vec::new();
    if chord.ctrl {
        parts.push("Ctrl".to_owned());
    }
    if chord.alt {
        parts.push("Alt".to_owned());
    }
    if chord.shift {
        parts.push("Shift".to_owned());
    }
    parts.push(key_text(chord.key));
    parts.join("+")
}

fn key_text(key: KeyCode) -> String {
    match key {
        KeyCode::Letter(c) => c.to_ascii_uppercase().to_string(),
        KeyCode::Digit(d) => d.to_string(),
        KeyCode::Function(n) => format!("F{n}"),
        KeyCode::Left => "Left".to_owned(),
        KeyCode::Right => "Right".to_owned(),
        KeyCode::Up => "Up".to_owned(),
        KeyCode::Down => "Down".to_owned(),
        KeyCode::Backspace => "Backspace".to_owned(),
        KeyCode::Escape => "Esc".to_owned(),
        KeyCode::Enter => "Enter".to_owned(),
        KeyCode::Tab => "Tab".to_owned(),
        KeyCode::Delete => "Delete".to_owned(),
        KeyCode::Home => "Home".to_owned(),
        KeyCode::End => "End".to_owned(),
        KeyCode::Space => "Space".to_owned(),
        KeyCode::Other(vk) => match vk {
            0x5D => "Menu".to_owned(),
            0xBC => "Comma".to_owned(),
            0xBE => "Period".to_owned(),
            0xBF => "Slash".to_owned(),
            0xBA => "Semicolon".to_owned(),
            0xBD => "Minus".to_owned(),
            0xBB => "Plus".to_owned(),
            vk => format!("VK{vk:02X}"),
        },
    }
}

/// [`chord_text`] 의 반대 (대소문자 무시, 공백 허용).
pub fn parse_chord(text: &str) -> Option<KeyChord> {
    let mut chord = KeyChord::plain(KeyCode::Space);
    let mut key = None;
    for token in text.split('+').map(str::trim) {
        if token.is_empty() {
            return None;
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => chord.ctrl = true,
            "alt" => chord.alt = true,
            "shift" => chord.shift = true,
            _ if key.is_none() => key = Some(parse_key(token)?),
            _ => return None,
        }
    }
    chord.key = key?;
    Some(chord)
}

fn parse_key(token: &str) -> Option<KeyCode> {
    let lower = token.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if let [c] = bytes {
        if c.is_ascii_alphabetic() {
            return Some(KeyCode::Letter(c.to_ascii_uppercase() as char));
        }
        if c.is_ascii_digit() {
            return Some(KeyCode::Digit(c - b'0'));
        }
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(KeyCode::Function(n));
    }
    if let Some(hex) = lower.strip_prefix("vk") {
        let vk = u16::from_str_radix(hex, 16).ok()?;
        return (vk > 0 && vk < 0xFF).then_some(KeyCode::Other(vk));
    }
    Some(match lower.as_str() {
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "backspace" => KeyCode::Backspace,
        "esc" | "escape" => KeyCode::Escape,
        "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "delete" | "del" => KeyCode::Delete,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "space" => KeyCode::Space,
        "menu" => KeyCode::MENU,
        "comma" => KeyCode::Other(0xBC),
        "period" => KeyCode::Other(0xBE),
        "slash" => KeyCode::Other(0xBF),
        "semicolon" => KeyCode::Other(0xBA),
        "minus" => KeyCode::Other(0xBD),
        "plus" => KeyCode::Other(0xBB),
        _ => return None,
    })
}

// ---------- 키 재정의 적용 (BR-G-20) ----------

/// 기본 키 표에서 (동작, 순번) 의 바인딩 위치.
fn slot_index(bindings: &[KeyBinding], action: KeyAction, slot: u8) -> Option<usize> {
    bindings
        .iter()
        .enumerate()
        .filter(|(_, b)| b.action == action)
        .nth(usize::from(slot))
        .map(|(i, _)| i)
}

/// 동작 · 순번 자리 목록 (설정 창 행): (동작, 순번, 맥락, 지금 키).
pub fn key_rows(
    keymap_with: &[KeyOverride],
) -> Vec<(KeyAction, u8, Vec<KeyContext>, Option<KeyChord>)> {
    let (applied, _) = apply_overrides(keymap_with);
    let base = default_keymap();
    let mut rows = Vec::new();
    let mut counts: Vec<(KeyAction, u8)> = Vec::new();
    for (index, binding) in base.bindings().iter().enumerate() {
        let slot = match counts.iter_mut().find(|(a, _)| *a == binding.action) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                counts.push((binding.action, 0));
                0
            }
        };
        rows.push((
            binding.action,
            slot,
            binding.contexts.clone(),
            applied[index],
        ));
    }
    rows
}

/// 재정의를 적용한 키 표와 버린 재정의 순번 (`overrides` 의 index). 결과 키 표에는 같은 맥락 중복이 없다.
pub fn apply_overrides(overrides: &[KeyOverride]) -> (Vec<Option<KeyChord>>, Vec<usize>) {
    let base = default_keymap();
    let bindings = base.bindings();
    let mut chords: Vec<Option<KeyChord>> = bindings.iter().map(|b| Some(b.chord)).collect();
    let mut owner: Vec<Option<usize>> = vec![None; bindings.len()];
    let mut rejected = Vec::new();
    for (i, o) in overrides.iter().enumerate() {
        let target = action_from_name(&o.action).and_then(|a| slot_index(bindings, a, o.slot));
        match target {
            Some(at) if owner[at].is_none() => {
                chords[at] = o.key;
                owner[at] = Some(i);
            }
            _ => rejected.push(i),
        }
    }
    // 충돌하는 재정의를 뒤에서부터 되돌림 (기본 표 자체는 충돌 없음).
    while let Some(at) = first_conflict(bindings, &chords, &owner) {
        if let Some(i) = owner[at].take() {
            rejected.push(i);
        }
        chords[at] = Some(bindings[at].chord);
    }
    rejected.sort_unstable();
    rejected.dedup();
    (chords, rejected)
}

/// 재정의된 자리 중 다른 바인딩과 같은 맥락 · 같은 키인 첫 자리 (뒤쪽 재정의 우선 반환).
fn first_conflict(
    bindings: &[KeyBinding],
    chords: &[Option<KeyChord>],
    owner: &[Option<usize>],
) -> Option<usize> {
    let mut found: Option<(usize, usize)> = None;
    for (a, chord) in chords.iter().enumerate() {
        let Some(chord) = chord else { continue };
        for (b, other) in chords.iter().enumerate() {
            if a == b || other.as_ref() != Some(chord) {
                continue;
            }
            let shared = bindings[a]
                .contexts
                .iter()
                .any(|c| bindings[b].contexts.contains(c));
            if !shared {
                continue;
            }
            for at in [a, b] {
                if let Some(i) = owner[at]
                    && found.is_none_or(|(_, j)| i > j)
                {
                    found = Some((at, i));
                }
            }
        }
    }
    found.map(|(at, _)| at)
}

/// 재정의를 적용한 키 표 (버린 재정의 = 기본값).
pub fn keymap_with(overrides: &[KeyOverride]) -> Keymap {
    let (chords, _) = apply_overrides(overrides);
    let bindings = default_keymap()
        .bindings()
        .iter()
        .zip(chords)
        .filter_map(|(b, chord)| {
            chord.map(|chord| KeyBinding {
                chord,
                contexts: b.contexts.clone(),
                action: b.action,
            })
        })
        .collect();
    Keymap::new(bindings)
}

/// 새 키 `chord` 를 (동작, 순번) 자리에 넣으면 겹치는 다른 자리 (동작, 순번) 목록 (BR-G-21).
pub fn conflicts_with(
    overrides: &[KeyOverride],
    action: KeyAction,
    slot: u8,
    chord: KeyChord,
) -> Vec<(KeyAction, u8)> {
    let rows = key_rows(overrides);
    let Some(contexts) = rows
        .iter()
        .find(|(a, s, _, _)| *a == action && *s == slot)
        .map(|(_, _, c, _)| c.clone())
    else {
        return Vec::new();
    };
    rows.into_iter()
        .filter(|(a, s, c, k)| {
            !(*a == action && *s == slot)
                && *k == Some(chord)
                && c.iter().any(|x| contexts.contains(x))
        })
        .map(|(a, s, _, _)| (a, s))
        .collect()
}

/// 재정의 목록에 (동작, 순번) = `key` 를 넣음 (있으면 교체). 기본값과 같으면 항목을 지움.
pub fn set_override(
    overrides: &mut Vec<KeyOverride>,
    action: KeyAction,
    slot: u8,
    key: Option<KeyChord>,
) {
    let name = action_name(action);
    overrides.retain(|o| !(o.action == name && o.slot == slot));
    let default = slot_index(default_keymap().bindings(), action, slot)
        .map(|i| default_keymap().bindings()[i].chord);
    if default != key {
        overrides.push(KeyOverride {
            action: name,
            slot,
            key,
        });
    }
}

// ---------- 파일 읽기 · 쓰기 ----------

impl Settings {
    /// 파일 내용 (TOML 부분 집합, BR-G-01 · 06).
    pub fn to_toml(&self) -> String {
        let mut w = Writer::new();
        w.comment("Winder settings. Edit while Winder is closed, or use Settings (Ctrl+,).")
            .value("version", &Value::Int(SETTINGS_VERSION));
        w.table("start")
            .value("kind", &Value::Str(self.start.kind.name().to_owned()))
            .value("folder", &Value::Str(self.start.folder.clone()));
        w.table("launch_hotkey")
            .value("enabled", &Value::Bool(self.launch.enabled))
            .value("combo", &Value::Str(self.launch.combo.to_string()));
        w.table("last")
            .value(
                "layout",
                &Value::Str(self.last.layout.kind.name().to_owned()),
            )
            .value(
                "ratios",
                &Value::Array(vec![
                    Value::Float(f64::from(self.last.layout.ratios.x)),
                    Value::Float(f64::from(self.last.layout.ratios.y)),
                ]),
            )
            .value(
                "views",
                &Value::Array(
                    self.last
                        .views
                        .iter()
                        .map(|m| Value::Str(view_name(*m)))
                        .collect(),
                ),
            );
        // 바로 앞 표 (`last`) 에 이어 쓴다.
        if let Some(p) = &self.last.window {
            let sides = [p.left, p.top, p.width, p.height];
            w.value(
                "window",
                &Value::Array(sides.map(|v| Value::Int(i64::from(v))).to_vec()),
            )
            .value("maximized", &Value::Bool(p.maximized));
        }
        w.value("sort", &Value::Str(self.last.sort.key.0.clone()))
            .value("sort_descending", &Value::Bool(self.last.sort.descending));
        w.table("general")
            .value(
                "remember_layout",
                &Value::Bool(self.general.remember_layout),
            )
            .value("auto_update", &Value::Bool(self.general.auto_update))
            .value("win_e", &Value::Bool(self.general.win_e))
            .value(
                "restore",
                &Value::Str(self.general.restore.name().to_owned()),
            )
            .value(
                "default_view",
                &Value::Str(view_name(self.general.default_view)),
            )
            .value(
                "settings_page",
                &Value::Str(self.general.settings_page.clone()),
            )
            .value("theme", &Value::Str(self.general.theme.name().to_owned()));
        w.table("sidebar")
            .value("width", &Value::Int(i64::from(self.sidebar.width_dip)))
            .value("hidden", &Value::Bool(self.sidebar.hidden))
            .value("follow", &Value::Bool(self.sidebar.follow))
            .value("expand", &Value::Bool(self.sidebar.expand))
            .value(
                "pins",
                &Value::Array(
                    self.sidebar
                        .pins
                        .iter()
                        .map(|p| Value::Str(p.clone()))
                        .collect(),
                ),
            );
        for o in &self.keys {
            w.array_item("keys")
                .value("action", &Value::Str(o.action.clone()))
                .value("slot", &Value::Int(i64::from(o.slot)))
                .value(
                    "key",
                    &Value::Str(o.key.map(chord_text).unwrap_or_default()),
                );
        }
        w.finish()
    }

    /// 파일 내용 읽기 (항목 단위, BR-G-03).
    pub fn from_toml(text: &str) -> LoadReport {
        let doc = crate::toml_lite::parse(text);
        let mut report = LoadReport::default();
        let any_value = !doc.root.entries.is_empty()
            || doc.tables.iter().any(|(_, t)| !t.entries.is_empty())
            || !doc.arrays.is_empty();
        if !any_value {
            report.unreadable = !text.trim().is_empty();
            return report;
        }
        let mut r = Reader {
            doc: &doc,
            replaced: Vec::new(),
        };
        let mut s = Settings::default();
        if doc.root.get("version").and_then(Value::as_int).is_none() {
            r.replaced.push("version".to_owned());
        }
        if let Some(kind) = r.get("start", "kind", |v| {
            v.as_str().and_then(StartKind::from_name)
        }) {
            s.start.kind = kind;
        }
        if let Some(folder) = r.get("start", "folder", |v| v.as_str().map(str::to_owned)) {
            s.start.folder = folder;
        }
        if s.start.kind == StartKind::Folder && s.start.folder.trim().is_empty() {
            s.start.kind = StartKind::ThisPc;
            r.replaced.push("start.kind".to_owned());
        }
        if let Some(enabled) = r.get("launch_hotkey", "enabled", Value::as_bool) {
            s.launch.enabled = enabled;
        }
        if let Some(combo) = r.get("launch_hotkey", "combo", |v| {
            v.as_str()
                .and_then(|t| t.parse::<HotkeyCombo>().ok())
                .filter(|c| c.validate().is_ok())
        }) {
            s.launch.combo = combo;
        }
        if let Some(kind) = r.get("last", "layout", |v| {
            v.as_str().and_then(LayoutKind::from_name)
        }) {
            s.last.layout.kind = kind;
        }
        if let Some(ratios) = r.get("last", "ratios", |v| {
            let items = v.as_array()?;
            let [x, y] = items else { return None };
            #[allow(clippy::cast_possible_truncation)]
            let (x, y) = (x.as_f64()? as f32, y.as_f64()? as f32);
            let ok = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
            (ok(x) && ok(y)).then_some(Ratios { x, y })
        }) {
            s.last.layout.ratios = ratios;
        }
        if let Some(views) = r.get("last", "views", |v| {
            let items = v.as_array()?;
            if items.is_empty() || items.len() > MAX_VIEWS {
                return None;
            }
            items
                .iter()
                .map(|i| i.as_str().and_then(view_from_name))
                .collect::<Option<Vec<_>>>()
        }) {
            s.last.views = views;
        }
        if let Some(window) = r.optional("last", "window", |v| {
            let sides = v
                .as_array()?
                .iter()
                .map(|i| i.as_int().and_then(|n| i32::try_from(n).ok()))
                .collect::<Option<Vec<_>>>()?;
            let [left, top, width, height] = sides[..] else {
                return None;
            };
            (width > 0 && height > 0).then_some(WindowPlacement {
                left,
                top,
                width,
                height,
                maximized: false,
            })
        }) {
            let maximized = r.optional("last", "maximized", Value::as_bool);
            s.last.window = Some(WindowPlacement {
                maximized: maximized.unwrap_or(false),
                ..window
            });
        }
        if let Some(key) = r.optional("last", "sort", |v| {
            v.as_str()
                .filter(|name| name.starts_with("System."))
                .map(SortKey::new)
        }) {
            let descending = r.optional("last", "sort_descending", Value::as_bool);
            s.last.sort = SortSpec {
                key,
                descending: descending.unwrap_or(false),
            };
        }
        if let Some(on) = r.optional("general", "remember_layout", Value::as_bool) {
            s.general.remember_layout = on;
        }
        if let Some(on) = r.optional("general", "auto_update", Value::as_bool) {
            s.general.auto_update = on;
        }
        if let Some(on) = r.optional("general", "win_e", Value::as_bool) {
            s.general.win_e = on;
        }
        if let Some(policy) = r.optional("general", "restore", |v| {
            v.as_str().and_then(RestorePolicy::from_name)
        }) {
            s.general.restore = policy;
        }
        if let Some(view) = r.optional("general", "default_view", |v| {
            v.as_str().and_then(view_from_name)
        }) {
            s.general.default_view = view;
        }
        if let Some(page) = r.optional("general", "settings_page", |v| {
            v.as_str().map(str::to_owned)
        }) {
            s.general.settings_page = page;
        }
        if let Some(theme) = r.optional("general", "theme", |v| {
            v.as_str().and_then(ThemeMode::from_name)
        }) {
            s.general.theme = theme;
        }
        if let Some(width) = r.optional("sidebar", "width", |v| {
            v.as_int().and_then(|w| i32::try_from(w).ok())
        }) {
            s.sidebar.width_dip = width;
        }
        if let Some(hidden) = r.optional("sidebar", "hidden", Value::as_bool) {
            s.sidebar.hidden = hidden;
        }
        if let Some(follow) = r.optional("sidebar", "follow", Value::as_bool) {
            s.sidebar.follow = follow;
        }
        if let Some(expand) = r.optional("sidebar", "expand", Value::as_bool) {
            s.sidebar.expand = expand;
        }
        if let Some(pins) = r.optional("sidebar", "pins", |v| {
            v.as_array()?
                .iter()
                .map(|i| i.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        }) {
            s.sidebar.pins = pins;
        }
        s.sidebar.sanitize();
        for (i, table) in doc.array("keys").iter().enumerate() {
            match read_override(table) {
                Some(o) => s.keys.push(o),
                None => r.replaced.push(format!("keys[{i}]")),
            }
        }
        let (_, rejected) = apply_overrides(&s.keys);
        for i in rejected.iter().rev() {
            s.keys.remove(*i);
            r.replaced.push(format!("keys[{i}]"));
        }
        for (line, _) in &doc.errors {
            let name = format!("line {line}");
            if !r.replaced.contains(&name) {
                r.replaced.push(name);
            }
        }
        report.settings = s;
        report.replaced = r.replaced;
        report
    }
}

fn read_override(table: &Table) -> Option<KeyOverride> {
    let action = table.get("action")?.as_str()?;
    action_from_name(action)?;
    let slot = u8::try_from(table.get("slot")?.as_int()?).ok()?;
    let key_text = table.get("key")?.as_str()?;
    let key = if key_text.trim().is_empty() {
        None
    } else {
        Some(parse_chord(key_text)?)
    };
    Some(KeyOverride {
        action: action.to_owned(),
        slot,
        key,
    })
}

struct Reader<'a> {
    doc: &'a Doc,
    replaced: Vec<String>,
}

impl Reader<'_> {
    /// 표 · 키 값을 `read` 로 해석. 값이 없거나 해석 실패 = 대체 기록 후 `None` (AC-27-3 "빠진 · 잘못된 항목").
    fn get<T>(&mut self, table: &str, key: &str, read: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let read = self
            .doc
            .table(table)
            .and_then(|t| t.get(key))
            .and_then(read);
        if read.is_none() {
            self.replaced.push(format!("{table}.{key}"));
        }
        read
    }

    /// 2 사이클에 더한 항목: 없으면 조용히 기본값, 있는데 잘못됐으면 대체 기록.
    fn optional<T>(
        &mut self,
        table: &str,
        key: &str,
        read: impl Fn(&Value) -> Option<T>,
    ) -> Option<T> {
        let value = self.doc.table(table).and_then(|t| t.get(key))?;
        let read = read(value);
        if read.is_none() {
            self.replaced.push(format!("{table}.{key}"));
        }
        read
    }
}
