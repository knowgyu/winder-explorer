//! 파일 조작 · 클립보드 · 메뉴 · 드래그의 화면 중립 타입과 순수 판정 (C-13 FileOperations · C-14 ·
//! C-15, U3 BR-O-02 ~ 42, LC-28).
//!
//! - 조작 요청은 셸 항목 목록 (`ItemId`) · 위치 (`Location`) · 출처 화면 ([`Surface`]) 만 담는다. 화면
//!   종류별 필드는 없다 (U4 칼럼뷰 재사용, BR-O-02)
//! - 실제 실행 (셸 파일 조작 · 셸 드롭 처리 · 클립보드 · 메뉴) 은 `winder-shell` · `winder-ui` 가 하고,
//!   여기는 플래그 결정 ([`flags_for`]) · 버튼 활성 ([`command_states`]) · 이름 검사 ([`check_name`]) ·
//!   드롭 대상 판정 ([`drop_allowed`]) 같은 순수 계산만 둔다 (NFR-17)

use crate::address::{DriveKinds, drive_letter};
use crate::error::{AppError, ErrorKind};
use crate::task::{ItemId, Location, PaneId};

/// 동시 Winder 조작이 이 수를 넘으면 Warn 로그만 남긴다 (제한 없음, BR-O-33).
pub const OP_CONCURRENCY_WARN: usize = 8;

/// 이름에 쓸 수 없는 문자 (BR-O-16). 제어 문자도 쓸 수 없다 ([`check_name`]).
pub const FORBIDDEN_NAME_CHARS: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// 조작 출처 화면. 로그 · 조작 뒤 선택 대상 결정에만 쓴다 (BR-O-36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// 기본 보기 (`IExplorerBrowser`).
    DefaultView,
    /// 폴더 트리 (컨트롤 기본 기능이 없는 부분).
    Tree,
    /// 주소창 breadcrumb 구간.
    Breadcrumb,
    /// 명령 모음 버튼 (대상 = 활성 pane 의 활성 화면, BR-O-41).
    CommandBar,
    /// 칼럼뷰 (U3 = debug 칼럼뷰 시험 패널, U4 = 칼럼뷰).
    Column,
}

/// 조작 종류. Winder 화면 드롭은 놓을 때 복사 · 이동으로 바뀌고 ([`drop_request`]), 그 밖 드롭은 셸이 직접
/// 처리해 조작 종류가 아니다 (BR-O-31).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FileOpKind {
    /// 복사 (대상 = `FileOpRequest::target`).
    Copy,
    /// 이동 (대상 = `FileOpRequest::target`).
    Move,
    /// 휴지통으로 삭제 (BR-O-11, BR-F-50).
    Recycle,
    /// 영구 삭제 (항상 Windows 확인, 실행 취소 기록 없음, BR-O-12).
    DeletePermanent,
    /// 이름 바꾸기 (항목 1개, `new_name` = [`check_name`] 을 통과한 이름).
    Rename {
        /// 새 이름.
        new_name: String,
    },
    /// 새 폴더 (위치 = `FileOpRequest::target`, 이름 = 문자열 표 "새 폴더", BR-O-17).
    NewFolder,
    /// 붙여넣기 = 클립보드 데이터를 대상 폴더의 셸 드롭 처리에 위임 (BR-O-09).
    Paste {
        /// 요청할 때의 클립보드 순번 ([`ClipboardState::sequence`]). 실행할 때 내용이 바뀌었으면 붙여넣지 않는다.
        sequence: u32,
    },
}

impl FileOpKind {
    /// 로그용 짧은 이름.
    pub fn name(&self) -> &'static str {
        match self {
            FileOpKind::Copy => "copy",
            FileOpKind::Move => "move",
            FileOpKind::Recycle => "recycle",
            FileOpKind::DeletePermanent => "delete-permanent",
            FileOpKind::Rename { .. } => "rename",
            FileOpKind::NewFolder => "new-folder",
            FileOpKind::Paste { .. } => "paste",
        }
    }
}

/// 조작 출처 (pane · 화면).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpOrigin {
    /// 출처 pane.
    pub pane: PaneId,
    /// 출처 화면.
    pub surface: Surface,
}

/// Winder 조작 요청 1건 (`TaskKind::FileOp`). 대화상자 부모 창은 shell 이 주 창으로 채운다 (BR-O-04).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileOpRequest {
    /// 조작 종류.
    pub kind: FileOpKind,
    /// 대상 항목 (새 폴더 · 붙여넣기 = 빈 목록).
    pub items: Vec<ItemId>,
    /// 대상 폴더 (복사 · 이동 · 새 폴더 · 붙여넣기). 그 밖 = `None`.
    pub target: Option<Location>,
    /// 출처.
    pub origin: OpOrigin,
}

/// Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 값 (shell 이 조작마다 읽음, BR-O-11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DeleteConfirm {
    /// 휴지통 삭제 때 확인 대화상자를 보이는지 (Windows 11 기본 = 꺼짐).
    pub confirm_recycle: bool,
}

/// 조작 플래그 (BR-O-05 ~ 07). shell 이 Windows 상수로 바꾼다. 진행률 숨김 · 오류 UI 숨김은 항목 자체가
/// 없다 (늘 Windows 기본 대화상자, BR-O-07).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct OpFlags {
    /// 실행 취소 허용 (`FOF_ALLOWUNDO`).
    pub allow_undo: bool,
    /// 셸 실행 취소 기록 추가 (`FOFX_ADDUNDORECORD`).
    pub add_undo_record: bool,
    /// 휴지통으로 (`FOFX_RECYCLEONDELETE`).
    pub recycle: bool,
    /// 확인 생략 (`FOF_NOCONFIRMATION`).
    pub no_confirmation: bool,
    /// 휴지통에 못 넣어 영구 삭제될 때 경고 (`FOF_WANTNUKEWARNING`).
    pub want_nuke_warning: bool,
    /// 충돌 시 이름 자동 변경 (`FOF_RENAMEONCOLLISION`, 새 폴더만).
    pub rename_on_collision: bool,
}

/// 조작별 플래그 (BR-O-05 · 06 표, 속성 P-01).
///
/// | 조작 | 실행 취소 합류 | 휴지통 | 확인 생략 | 영구 삭제 경고 | 충돌 시 이름 변경 |
/// | --- | --- | --- | --- | --- | --- |
/// | 복사 · 이동 · 이름 바꾸기 · 붙여넣기 | O | X | X | X | X |
/// | 휴지통 삭제 | O | O | 확인 설정이 꺼졌을 때만 | O | X |
/// | 영구 삭제 | X | X | X | X | X |
/// | 새 폴더 | O | X | X | X | O |
pub fn flags_for(kind: &FileOpKind, confirm: DeleteConfirm) -> OpFlags {
    let undo = OpFlags {
        allow_undo: true,
        add_undo_record: true,
        ..OpFlags::default()
    };
    match kind {
        FileOpKind::Copy
        | FileOpKind::Move
        | FileOpKind::Rename { .. }
        | FileOpKind::Paste { .. } => undo,
        FileOpKind::Recycle => OpFlags {
            recycle: true,
            no_confirmation: !confirm.confirm_recycle,
            want_nuke_warning: true,
            ..undo
        },
        FileOpKind::DeletePermanent => OpFlags::default(),
        FileOpKind::NewFolder => OpFlags {
            rename_on_collision: true,
            ..undo
        },
    }
}

/// 작업 시작 전 실패 오류 (원본 사라짐 · 대상 없음 · 클립보드 비었음, BR-O-35). 종류 = `NotFound`.
/// `Op` 작업 결과 `Failed` 중 이 종류만 배너 `OpNotStarted` 대상이다 ([`is_not_started`]).
#[track_caller]
pub fn not_started(context: impl Into<String>) -> AppError {
    AppError::not_found(context)
}

/// `Op` 작업 실패가 시작 전 실패인지 (BR-O-35). 그 밖 실패는 Windows 대화상자가 이미 알려 로그만.
pub fn is_not_started(error: &AppError) -> bool {
    error.kind == ErrorKind::NotFound
}

/// 클립보드에 둘 때의 의도 ("Preferred DropEffect" 값, BR-O-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipIntent {
    /// 복사.
    Copy,
    /// 잘라내기 (붙여넣으면 이동).
    Cut,
}

/// 클립보드 상태. 데이터 자체는 Windows 클립보드에만 두고 형식 존재와 순번만 본다 (BR-O-08 · 10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ClipboardState {
    /// 파일 형식 (셸 항목 목록 · 파일 경로 목록) 이 있는지.
    pub has_files: bool,
    /// 내용이 바뀔 때마다 오르는 Windows 순번 (붙여넣기 요청이 가리키는 내용).
    pub sequence: u32,
}

/// 명령 모음 · 메뉴 · 키 처리 시점의 화면 선택 (화면 계층 `SelectionSource` 가 만듦).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelectionSnapshot {
    /// pane.
    pub pane: PaneId,
    /// 화면.
    pub surface: Surface,
    /// 그 화면의 현재 폴더.
    pub folder: Location,
    /// 선택 항목 (화면 순서).
    pub items: Vec<ItemId>,
}

/// 폴더 능력 (이동 도착 때 작업 스레드가 조회, `TaskOutcome::Described` 에 담김, BR-O-10 · 17).
/// 기본값 = 모두 아님 (모를 때 버튼 비활성).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FolderCaps {
    /// 파일 시스템 폴더 (`SFGAO_FILESYSTEM`): 새 폴더 가능.
    pub file_system: bool,
    /// 셸 드롭을 받는 위치 (`SFGAO_DROPTARGET`, zip 포함): 붙여넣기 가능.
    pub accepts_paste: bool,
}

/// 명령 모음 파일 조작 버튼 활성 상태 (BR-O-41 · 42).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CommandStates {
    /// 새 폴더.
    pub new_folder: bool,
    /// 잘라내기.
    pub cut: bool,
    /// 복사.
    pub copy: bool,
    /// 붙여넣기.
    pub paste: bool,
    /// 이름 바꾸기 (여러 개 = 기본 보기의 여러 항목 이름 바꾸기).
    pub rename: bool,
    /// 삭제 (휴지통).
    pub delete: bool,
    /// 속성 (선택 없음 = 현재 폴더).
    pub properties: bool,
}

/// 버튼 활성 (BR-O-42, 속성 P-04): 새 폴더 = 파일 시스템 폴더, 잘라내기 · 복사 · 이름 바꾸기 · 삭제 =
/// 선택 1개 이상, 붙여넣기 = 클립보드 파일 형식 + 붙여넣기 받는 위치, 속성 = 항상.
pub fn command_states(
    selection_count: usize,
    clipboard: ClipboardState,
    caps: FolderCaps,
) -> CommandStates {
    let selected = selection_count > 0;
    CommandStates {
        new_folder: caps.file_system,
        cut: selected,
        copy: selected,
        paste: clipboard.has_files && caps.accepts_paste,
        rename: selected,
        delete: selected,
        properties: true,
    }
}

/// 이름 검사 결과 (BR-O-16).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NameCheck {
    /// 쓸 수 있는 이름 (앞뒤 공백 제거). 그 밖 무효 이름 (예약 이름 · 끝 마침표 · 길이 · 같은 이름) 은
    /// Windows 가 조작 때 판정한다.
    Ok(String),
    /// 공백뿐 → 변경 없이 편집 종료.
    Empty,
    /// 금지 문자 · 제어 문자 (입력에서 처음 나온 것).
    Forbidden(char),
}

/// 이름 검사 (BR-O-16, 속성 P-02). 순서: (1) 입력 전체에서 처음 나온 금지 문자 ([`FORBIDDEN_NAME_CHARS`]) ·
/// 제어 문자 (`char::is_control`) → `Forbidden`, (2) 앞뒤 공백 (`str::trim`) 을 뗀 결과가 비면 `Empty`,
/// (3) 아니면 `Ok(뗀 이름)`. 탭 · 줄바꿈은 제어 문자라 앞뒤에 있어도 `Forbidden` 이다.
pub fn check_name(input: &str) -> NameCheck {
    if let Some(ch) = input
        .chars()
        .find(|c| c.is_control() || FORBIDDEN_NAME_CHARS.contains(c))
    {
        return NameCheck::Forbidden(ch);
    }
    match input.trim() {
        "" => NameCheck::Empty,
        name => NameCheck::Ok(name.to_owned()),
    }
}

/// 드롭 대상 종류 (화면이 좌표 → 대상 폴더로 판별, C-15 resolver).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DropSite {
    /// breadcrumb 구간 (그 구간의 폴더).
    Crumb(ItemId),
    /// 폴더 트리 노드 (트리 컨트롤 기본 기능이 없을 때만).
    TreeNode(ItemId),
    /// 칼럼뷰 폴더 (U4).
    ColumnFolder(ItemId),
    /// pane 영역 (U5, 그 pane 의 현재 폴더).
    PaneArea(PaneId),
}

/// 드롭 효과. Windows 가 정한 값을 로그에만 남긴다 (BR-O-31).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropEffect {
    /// 효과 없음 (거부 · 취소 · 제외 위치).
    None,
    /// 복사.
    Copy,
    /// 이동.
    Move,
    /// 바로 가기.
    Link,
}

/// Winder 화면 드롭 대상 판정 (BR-O-32, NFR Design Q3-A, LC-28, 순수).
///
/// `parsing_name` = 대상 폴더의 바탕 화면 기준 파싱 이름 (`SIGDN_DESKTOPABSOLUTEPARSING`, 화면 계층이 구함;
/// core `Location` 에는 경로 문자열이 없어서 인수로 받는다). 드라이브 문자로 시작하고 그 드라이브가
/// 드라이브 종류 표 (LC-22) 에서 로컬 (`Local` · `Removable`) 일 때만 `true`. UNC (`\\`) · 원격 · 모름
/// (조회 전 포함) · 드라이브 경로가 아닌 위치 (`::{GUID}` 가상 폴더 등) 는 `false` → 셸 드롭 처리를 얻지
/// 않고 효과 없음 (네트워크 폴더 드롭은 기본 보기 기본 기능으로).
pub fn drop_allowed(parsing_name: &str, drives: &DriveKinds) -> bool {
    if parsing_name.starts_with(r"\\") || parsing_name.starts_with("//") {
        return false;
    }
    drive_letter(parsing_name)
        .and_then(|letter| drives.get(letter))
        .is_some_and(|kind| kind.is_local())
}

/// Winder 화면 드롭 놓기 → Winder 조작 요청 (BR-O-31 변경, U3 결함 D-2, 순수).
///
/// 효과는 Windows 가 정한 값 (셸 드롭 처리의 들어옴 · 이동 결과) 을 그대로 쓴다: 복사 = `Copy`, 이동 = `Move`.
/// `None` = Winder 조작으로 바꾸지 않음 → 화면 계층은 예전처럼 셸 드롭 처리에 놓기를 위임한다. 해당: 바로 가기 ·
/// 효과 없음, 항목 없음, 대상 폴더 자신을 놓음, 이동인데 모든 항목이 이미 대상 폴더 안 (셸 = 변화 없음).
pub fn drop_request(
    origin: OpOrigin,
    folder: &ItemId,
    items: Vec<ItemId>,
    effect: DropEffect,
) -> Option<FileOpRequest> {
    let kind = match effect {
        DropEffect::Copy => FileOpKind::Copy,
        DropEffect::Move => FileOpKind::Move,
        DropEffect::Link | DropEffect::None => return None,
    };
    if items.is_empty() || items.iter().any(|item| item == folder) {
        return None;
    }
    if kind == FileOpKind::Move
        && items
            .iter()
            .all(|item| item.parent().as_ref() == Some(folder))
    {
        return None;
    }
    Some(FileOpRequest {
        kind,
        items,
        target: Some(crate::state::item_location(folder.clone())),
        origin,
    })
}

/// Winder 화면 메뉴 대상 (C-14, BR-O-24). Shift = 확장 동사 포함은 화면 계층이 판단.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MenuTarget {
    /// 선택 항목 메뉴.
    Items(SelectionSnapshot),
    /// 빈 공간 메뉴 (현재 폴더).
    Background {
        /// pane.
        pane: PaneId,
        /// 화면.
        surface: Surface,
        /// 현재 폴더.
        folder: Location,
    },
}

/// Winder 가 셸 대신 처리하는 메뉴 동사 (BR-O-26 · 27). 그 밖 동사는 셸이 실행한다.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppVerb {
    /// 이름 바꾸기 (`rename`) → 편집 시작.
    Rename(ItemId),
    /// 새로 만들기 > 폴더 → 새 폴더 (BR-O-17).
    NewFolder(Location),
    /// 열기 (폴더 · 폴더 바로 가기 · zip) → 같은 pane 이동.
    OpenFolder(ItemId),
    /// 새 창에서 열기 (`opennewwindow`) → 새 Winder 프로세스 (BR-N-54).
    OpenInNewWindow(ItemId),
    /// 파일 위치 열기 (`openfilelocation`) → 상위 폴더로 이동 후 항목 선택.
    OpenFileLocation(ItemId),
}

/// 속성 창 대상 (명령 모음 속성, BR-O-28, `Effect::ShowProperties`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PropertiesTarget {
    /// 선택 항목 (여러 개 = 합친 속성 창).
    Items(Vec<ItemId>),
    /// 선택 없음 = 현재 폴더.
    Folder(Location),
}
