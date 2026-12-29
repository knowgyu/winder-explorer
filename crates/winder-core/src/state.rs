//! 창 상태 · 명령 · 효과 · `reduce` (C-01 WindowStore · C-03 PaneModel, U1 + U2 navigation).
//!
//! 단방향 흐름: 창 메시지 · COM 이벤트 · 작업 결과 → [`Command`] → [`reduce`] → 상태 변경 +
//! [`Effect`] 목록. 화면 계층 (`winder-ui`) 은 바뀐 상태를 그리고 효과를 순서대로 실행한다.
//! 처음부터 여러 pane 구조 (U1 · U2 = 1개, 리뷰 M9). 배너는 상태 (`notices`) 로만 표현한다.
//!
//! U2 이동 규칙 요약 (business-logic-model 1 ~ 15절):
//!
//! - Winder 가 요청한 이동은 `nav.pending` (대상 + 기록 방식) 으로 기억하고, 기록은 도착
//!   (`LocationChanged`) 때만 바뀐다 (BR-N-11 ~ 13)
//! - `Pane` key 작업 (경로 해석 · 검색 결과 위치 만들기 · 존재하는 상위 찾기) 은 그 결과가 아닌 이동이
//!   시작되거나 도착하면 취소한다 (BR-N-45, U1 core 미결 2). 늦은 결과는 세대 판정으로 버린다
//!
//! U3 파일 조작 규칙 요약 (file-operations business-logic-model 1 ~ 9절):
//!
//! - Winder 조작은 제출마다 고유 `Op(n)` key 로 진행 중 조작 ([`ActiveOps`]) 에 들어가고, 결과가 오면 빠진다.
//!   실패 중 시작 전 실패 (`fileop::is_not_started`) 만 배너 `OpNotStarted`, 그 밖 결과는 안내 없음 (BR-O-35)
//! - 창 닫기 때 조작 · 셸 참조가 남아 있으면 창을 숨기고 (`Closing`) 모두 0 이 된 뒤 500ms 확인을 거쳐 1회
//!   종료한다 (BR-O-37, LC-26). 타이머는 화면 계층, 판정은 여기
//!
//! U4 칼럼뷰 규칙 요약 (column-view business-logic-model 1 ~ 11절, 열 상태 기계 = 하위 모듈 `columns`, 미리보기 ·
//! 오른쪽 패널 = 하위 모듈 `side`):
//!
//! - 칼럼뷰 pane (`PaneModel.column = Some`) 의 현재 폴더 = 활성 열 폴더 (BR-C-01). 바깥 이동 (주소 · 트리 ·
//!   기록 · 위로 · 메뉴 "열기") 은 기본 보기 `Navigate` 대신 [`crate::column::plan_navigation`] 으로 열을 바꾸고
//!   도착 (U2 도착 처리 재사용) 은 활성 열이 바뀌는 순간 바로 한다 (BR-C-10 ~ 15)
//! - 칼럼뷰 동안 숨긴 기본 보기의 이동 이벤트는 pane 위치가 아니므로 무시한다. 검색 결과 화면 동안은 열 모델을
//!   버리고 기본 보기 (자세히) 로 보이며, 검색 밖 위치에 도착하면 그 위치를 뿌리로 칼럼뷰로 돌아온다 (BR-C-52)
//! - 모든 명령 뒤 감시 집합 (`WatchFolders`) 과 미리보기 · 세부 정보 대상을 다시 계산해 바뀐 것만 효과로 낸다
//! - 열 항목 아이콘: 열거가 인덱스를 못 준 항목 (빠른 아이콘이 없는 exe · lnk 등) 은 화면이 보이는 행을
//!   [`Command::IconsNeeded`] 로 요청해 pane 의 [`IconLookups`] 에 채운다 (BR-F-72, U1 시험 패널 경로를 칼럼뷰로
//!   옮김, 계획 Step C20). U1 칼럼뷰 시험 패널은 C20 에서 삭제 (BR-C-58)

mod columns;
mod side;
mod split;
mod tabs;

pub use tabs::{TAB_LIMIT, TabKey, TabSnapshot, Tabs};

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::mem;
use std::time::{Duration, Instant};

use crate::address::{
    CompletionScope, Description, DriveKinds, InputKind, ResolveRequest, ResolvedTarget, classify,
    clean, completion_candidates, completion_scope,
};
use crate::column::{
    ColumnId, ColumnLoad, ColumnModel, ColumnMove, ColumnRef, GraphicsStatus, SelectMode,
};
use crate::error::{AppError, ErrorKind};
use crate::fileop::{
    AppVerb, ClipIntent, ClipboardState, FORBIDDEN_NAME_CHARS, FileOpKind, FileOpRequest,
    FolderCaps, NameCheck, OpOrigin, PropertiesTarget, SelectionSnapshot, Surface, check_name,
    command_states, is_not_started,
};
use crate::filter::FilterSet;
use crate::history::{History, HistoryEntry};
use crate::hotkey::{HotkeyCombo, HotkeyStatus, NoticeDismissal, path_mismatch_message};
use crate::keymap::KeyContext;
use crate::layout::{LayoutKind, LayoutModel, Ratios, Splitter};
use crate::path::fold_case;
use crate::preview::{
    DEFAULT_SIDE_WIDTH, DetailsTarget, PreviewOutcome, PreviewSlot, PreviewState, SIDE_WIDTH_MIN,
    SidePanel,
};
use crate::recycle::{CompletedOp, RecycledRecord};
use crate::search::{NameScan, ScanPhase, SearchSource, SearchSpec, SearchState};
use crate::settings::Settings;
use crate::startup::{ExitCode, StartupTiming};
use crate::strings::{StrKey, text, text_with};
use crate::task::{
    Acceptance, Generation, Item, ItemId, ListTarget, Location, PaneId, Priority, TaskKey,
    TaskKind, TaskOutcome, TaskSpec, TaskTable,
};
use crate::theme::ThemeInfo;
use crate::undo::{UndoAction, UndoRoute, undo_route};
use crate::verify::{Outcome, TvId, VerificationResult};
use crate::view::{DisplayOption, DisplayOptions, GroupSpec, SortSpec, ViewMode, ViewState};

/// 기본 DPI (배율 100%).
pub const DEFAULT_DPI: u32 = 96;

/// pane 아이콘 조회 결과 보관 상한 (넘으면 비우고 다시 요청, BR-F-72).
pub const ICON_LOOKUP_LIMIT: usize = 4096;

/// 폴더 트리 선택 변경을 보기 이동으로 잇는 시간 (BR-F-80): 클릭 · 키 입력 뒤 이 시간 안의 선택만
/// [`Command::NavigateRequested`] 로 보낸다 (시작 직후 트리 자동 선택 무시). 판단은 화면 계층 (NavTree).
pub const TREE_SELECTION_WINDOW: Duration = Duration::from_secs(2);

/// 주소 자동 완성 입력 지연 (BR-N-09, 화면 계층 타이머).
pub const COMPLETION_DELAY: Duration = Duration::from_millis(100);

/// 이름 필터 입력 지연 (BR-N-28, 화면 계층 타이머).
pub const FILTER_DELAY: Duration = Duration::from_millis(150);

/// 닫는 중 작업 · 셸 참조가 모두 0 이 된 뒤 종료 전 확인 시간 (U3 LC-26, [`CloseCheck::ExitConfirm`]).
pub const EXIT_IDLE_CONFIRM: Duration = Duration::from_millis(500);

/// 닫는 중 셸 참조만 남아 이 시간이 지나면 Warn 1회 (U3 LC-26, [`CloseCheck::RefWarn`]).
pub const SHELL_REF_WARN_AFTER: Duration = Duration::from_secs(30 * 60);

/// 항목 아이콘 상태 (BR-F-72).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconState {
    /// 시스템 이미지 목록 인덱스.
    Known(i32),
    /// 조회했지만 없음 → 기본 아이콘 (다시 요청하지 않음).
    UseDefault,
    /// 아직 모름 → 보이면 `IconsNeeded` 로 요청 (그동안 기본 아이콘).
    Unknown,
}

/// 칼럼뷰 pane 의 아이콘 조회 결과 (BR-F-72): 열거가 인덱스를 주지 못한 항목만 `Icons` 작업으로 채운다.
/// 칼럼뷰를 떠나면 비우고, [`ICON_LOOKUP_LIMIT`] 를 넘으면 비운 뒤 보이는 행부터 다시 요청한다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IconLookups {
    icon_lookups: HashMap<ItemId, Option<i32>>,
    icons_pending: HashSet<ItemId>,
}

impl IconLookups {
    /// 항목 아이콘 상태: 열거 중 얻은 인덱스 → `Icons` 작업 결과 → 모름.
    pub fn icon(&self, item: &Item) -> IconState {
        if let Some(index) = item.icon {
            return IconState::Known(index);
        }
        match self.icon_lookups.get(&item.id) {
            Some(Some(index)) => IconState::Known(*index),
            Some(None) => IconState::UseDefault,
            None => IconState::Unknown,
        }
    }

    /// 진행 중인 아이콘 요청에 든 항목인지.
    pub fn is_icon_pending(&self, id: &ItemId) -> bool {
        self.icons_pending.contains(id)
    }

    /// 진행 중인 아이콘 요청의 항목 수 (요청 종료 시 0, BR-F-72).
    pub fn pending_icon_count(&self) -> usize {
        self.icons_pending.len()
    }

    /// 보관 중인 조회 결과 수 (상한 [`ICON_LOOKUP_LIMIT`]).
    pub fn lookup_count(&self) -> usize {
        self.icon_lookups.len()
    }
}

/// `Pane` key 작업의 목적 (결과 처리 · 실패 안내를 고르는 데 씀).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvePurpose {
    /// 명령줄 경로 (BR-F-06 · 82, `OpenPathRequested`).
    CommandLine,
    /// 주소창 입력 (BR-N-01 ~ 04, `AddressSubmitted`).
    Address,
    /// 검색 결과 위치 만들기 (BR-N-32). 값 = 도착 때 기록 방식 (기록 안 이동이면 `History(n)`).
    Search(NavKind),
    /// 존재하는 가장 가까운 상위 찾기 (BR-N-48).
    Ancestor,
    /// 빠른 이동에서 고른 폴더 (FR-48, `JumpRequested`).
    Jump,
}

/// `Pane` key 작업 진행 상태 (BR-F-82 · BR-N-45). 이름은 U1 그대로 (경로 해석 외 작업도 담음).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveState {
    /// 작업 대상 문자열 (주소 입력 · 검색어 · 위치 이름, 실패 안내용).
    pub text: String,
    /// 300ms 안에 결과 없음 → 대기 표시 (BR-F-35).
    pub slow: bool,
    /// 작업 목적.
    pub purpose: ResolvePurpose,
}

/// Winder 가 요청한 이동의 기록 방식 (BR-N-11 ~ 13 · 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavKind {
    /// 기록 추가.
    Normal,
    /// 기록 안 이동 (음수 = 뒤로, 양수 = 앞으로).
    History(i32),
    /// 현재 기록 항목만 교체 (이름이 바뀐 현재 폴더 따라가기).
    ReplaceCurrent,
}

/// Winder 가 요청한 이동 1건. 기본 보기 안에서 사용자가 시작한 이동 (더블클릭 등) 은 이것 없이 도착만 온다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNav {
    /// 대상.
    pub target: Location,
    /// 기록 방식.
    pub kind: NavKind,
}

/// pane 이동 상태 (U1 `navigating` · `resolving` + U2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavStatus {
    /// 기본 보기 이동 진행 중 (`OnNavigationPending` ~ 완료 · 실패, BR-F-83). 화면 계층은 이 상태가
    /// `SLOW_THRESHOLD` 넘게 이어지면 대기 표시를 그린다.
    pub navigating: bool,
    /// Winder 가 요청한 이동 (도착 때 기록 방식 결정).
    pub pending: Option<PendingNav>,
    /// `Pane` key 작업 진행 중 (경로 해석 · 검색 준비 · 상위 찾기).
    pub resolving: Option<ResolveState>,
    /// 도착 뒤 선택할 파일 (주소창 파일 경로, BR-N-04).
    pub select_after: Option<ItemId>,
    /// `pending` 이동의 시작 이벤트 (`NavigationPending`) 를 이미 받았는지. 받은 뒤 또 오는 시작 이벤트 =
    /// 다른 이동 (기본 보기 안 사용자 이동, BR-N-45).
    pub pending_started: bool,
}

/// 주소창 모드 (BR-N-10). 편집 중 입력 문자열 자체는 화면 계층 (Edit 컨트롤) 이 갖는다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AddressMode {
    /// 표시 (breadcrumb).
    #[default]
    Display,
    /// 편집.
    Edit,
}

/// 주소 자동 완성 상태 (BR-N-09, LC-15).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompletionState {
    /// 마지막으로 열거한 상위 부분 (없음 = 완성 없음).
    pub parent_text: Option<String>,
    /// 그 상위의 하위 폴더 (정렬 전).
    pub entries: Vec<Item>,
    /// 열거 중.
    pub loading: bool,
    /// 지금 입력의 끝부분 (후보 계산용).
    pub tail: String,
}

impl CompletionState {
    /// 보여 줄 후보 (이름순, 최대 50, BR-N-09). 완성 없음이면 빈 목록.
    pub fn candidates(&self) -> Vec<&Item> {
        if self.parent_text.is_none() {
            return Vec::new();
        }
        completion_candidates(&self.entries, &self.tail)
    }
}

/// 주소창 구간 하위 폴더 메뉴 (BR-N-08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrumbMenuState {
    /// 구간 번호.
    pub index: usize,
    /// 하위 폴더 (이름순). `None` = 불러오는 중.
    pub entries: Option<Vec<Item>>,
    /// 열거 실패 ("폴더를 열 수 없습니다").
    pub failed: bool,
}

/// 주소창 상태 (C-28).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressState {
    /// 모드.
    pub mode: AddressMode,
    /// 위치 표시 (구간 · 편집 문자열) 와 그 위치. 지금 위치와 다르면 쓰지 않는다 (결과 전 = 표시 이름 1구간).
    pub described: Option<(Location, Description)>,
    /// 자동 완성.
    pub completion: CompletionState,
    /// 구간 하위 폴더 메뉴.
    pub crumb_menu: Option<CrumbMenuState>,
    /// 해석에 실패한 입력 (편집 상태 유지 · 전체 선택, BR-N-04). 편집을 다시 시작하거나 끝내면 비움.
    pub failed_text: Option<String>,
}

impl AddressState {
    /// `location` 의 위치 표시 (작업 결과가 그 위치 것일 때만).
    pub fn description_for(&self, location: &Location) -> Option<&Description> {
        self.described
            .as_ref()
            .filter(|(at, _)| at.same_place(location))
            .map(|(_, d)| d)
    }

    /// 편집 시작 때 보여 줄 문자열 (BR-N-05 · 06): 위치 표시의 편집 문자열, 없으면 표시 이름.
    pub fn edit_text(&self, location: &Location) -> String {
        self.description_for(location).map_or_else(
            || location.display_name().to_owned(),
            |d| d.edit_text.clone(),
        )
    }
}

/// 이름 필터 상태 (BR-N-27 ~ 29).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterState {
    /// 적용된 필터 (앞뒤 공백 제거, 빈 문자열 = 없음).
    pub text: String,
    /// 작업 스레드가 계산한 통과 집합 (조건부 대안 LC-16, 그 밖에는 `None`).
    pub set: Option<FilterSet>,
}

/// pane (C-03 PaneModel). U1 `PaneStub` 을 대체한다 (이름은 [`PaneStub`] 별칭으로 유지).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneModel {
    /// 식별자.
    pub id: PaneId,
    /// 마지막으로 이동을 마친 위치 (트리 선택 동기화 · 상대 경로 기준, BR-F-81 · BR-N-03).
    pub location: Location,
    /// 이동 상태.
    pub nav: NavStatus,
    /// 이동 기록.
    pub history: History,
    /// 보기 상태 (pane 단위, BR-N-18).
    pub view: ViewState,
    /// 이름 필터.
    pub filter: FilterState,
    /// 색인 검색.
    pub search: SearchState,
    /// 이름 검색 결과 화면의 진행 (그 밖 = `None`).
    pub scan: Option<NameScan>,
    /// 주소창.
    pub address: AddressState,
    /// 칼럼뷰 열 항목 아이콘 조회 결과 (BR-F-72, 칼럼뷰 동안만 채움).
    pub icons: IconLookups,
    /// 칼럼뷰 열 모델 (U4, `view.mode == ViewMode::Column` 일 때만 `Some`, BR-C-16 · 17).
    pub column: Option<ColumnModel>,
    /// 폴더 능력 (U3 BR-O-10 · 17): `Describe` 결과와 함께 온 위치 · 능력. 지금 위치와 다르면 모름.
    pub caps: Option<(Location, FolderCaps)>,
    /// 보임 · 숨김 (U5 BR-S-09).
    pub residency: Residency,
}

/// pane 보임 상태 (U5 BR-S-09 · 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Residency {
    /// 보임 (셸 보기 · 감시 있음).
    #[default]
    Live,
    /// 숨김 (상태만 보존, 셸 보기 · 감시 · 작업 해제).
    Parked,
}

/// U1 이름 (U2 에서 [`PaneModel`] 로 바뀜).
pub type PaneStub = PaneModel;

impl PaneModel {
    /// `location` 을 보여 주는 기본 보기 pane (보기 상태 = 기본값, BR-N-18).
    pub fn new(id: PaneId, location: Location) -> Self {
        Self {
            id,
            location,
            nav: NavStatus::default(),
            history: History::new(),
            view: ViewState::default(),
            filter: FilterState::default(),
            search: SearchState::None,
            scan: None,
            address: AddressState::default(),
            icons: IconLookups::default(),
            column: None,
            caps: None,
            residency: Residency::Live,
        }
    }

    /// 이미 `location` 을 보여 주고 있어 이동을 생략해도 되는지 (BR-F-80 "같은 폴더면 생략"). 이동이 진행
    /// 중이면 `location` (마지막으로 마친 위치) 으로 돌아가는 요청도 진행 중인 이동의 취소라 생략하지 않는다
    /// (BR-F-83 "취소 = 다른 폴더로 이동", TV-07).
    pub fn already_at(&self, location: &Location) -> bool {
        !self.nav.navigating && self.location.same_place(location)
    }

    /// 대기 중인지 (`Pane` key 작업 진행 또는 기본 보기 이동 진행, U4 칼럼뷰 = 불러오는 중인 열 포함): 새로
    /// 고침 버튼 = 중지 (BR-N-46, BR-C-54).
    pub fn is_loading(&self) -> bool {
        let columns_loading = self.column.as_ref().is_some_and(|m| {
            m.columns
                .iter()
                .any(|c| matches!(c.load, ColumnLoad::Loading { .. }))
        });
        self.nav.navigating || self.nav.resolving.is_some() || columns_loading || self.is_scanning()
    }

    /// 이름 검색이 진행 중인지.
    pub fn is_scanning(&self) -> bool {
        self.scan
            .is_some_and(|scan| scan.phase == ScanPhase::Running)
    }

    /// 새 pane · 새 탭이 이어받을 위치. 이름 검색 결과는 이 pane 에만 있어 검색 범위로 연다.
    fn location_to_copy(&self) -> Location {
        match self.search.names_shown() {
            Some(spec) => spec.scope.clone(),
            None => self.location.clone(),
        }
    }

    /// 지금 기록 항목 (BR-N-11): 검색 결과 화면이면 그 검색, 아니면 위치.
    pub fn current_entry(&self) -> HistoryEntry {
        match self.search.shown() {
            Some(shown) => HistoryEntry::Search(shown.spec),
            None => HistoryEntry::Place(self.location.clone()),
        }
    }

    /// 상대 경로 기준 위치 (BR-N-03): 검색 결과 화면이면 검색 범위, 아니면 지금 위치.
    pub fn base_location(&self) -> Location {
        self.search
            .shown_scope()
            .unwrap_or_else(|| self.location.clone())
    }

    /// 위로 갈 위치 (BR-N-15): 검색 결과 화면 = 범위, 내 PC = 바탕 화면, 그 밖 = 마지막 구간을 뗀 위치.
    /// 바탕 화면 (셸 최상위) · 모양이 틀린 식별자 = `None` (버튼 비활성).
    pub fn up_target(&self) -> Option<Location> {
        if let Some(scope) = self.search.shown_scope() {
            return Some(scope);
        }
        self.parent_of(&self.location)
    }

    /// `location` 의 상위 (BR-N-15): 내 PC = 바탕 화면, 그 밖 = 마지막 구간을 뗀 위치 (이름 = 위치 표시
    /// 구간에서 찾음, 모르면 빈 문자열). 바탕 화면 · 모양이 틀린 식별자 = `None`.
    fn parent_of(&self, location: &Location) -> Option<Location> {
        match location {
            Location::ThisPc => Some(Location::desktop()),
            Location::Item { id, .. } => {
                let parent = id.parent()?;
                if parent.is_desktop() {
                    return Some(Location::desktop());
                }
                let name = self
                    .address
                    .description_for(location)
                    .and_then(|d| d.crumbs.iter().find(|c| c.id == parent))
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                Some(Location::Item { id: parent, name })
            }
        }
    }

    /// 트리 따라가기 대상 (BR-N-42): 검색 결과 화면 = `None` (선택 해제), 그 밖 = 지금 위치.
    pub fn tree_target(&self) -> Option<Location> {
        (!self.search.is_showing()).then(|| self.location.clone())
    }

    /// `folder` 의 폴더 능력 (U3 BR-O-10 · 17): 보관한 능력이 그 위치 것일 때만, 아니면 모름 = 기본값 (모두
    /// 아님 → 새 폴더 · 붙여넣기 비활성). U4 칼럼뷰 = 그 폴더 열의 능력 (열거 마지막 묶음, BR-C-42) 이 있으면
    /// 그것을 먼저 쓴다.
    pub fn caps_at(&self, folder: &Location) -> FolderCaps {
        if let Some(caps) = self
            .column
            .as_ref()
            .and_then(|m| m.columns.iter().find(|c| c.folder.same_place(folder)))
            .and_then(|c| c.caps)
        {
            return caps;
        }
        self.caps
            .as_ref()
            .filter(|(at, _)| at.same_place(folder))
            .map_or_else(FolderCaps::default, |(_, caps)| *caps)
    }

    /// 지금 위치의 폴더 능력 (명령 모음 버튼 활성 `fileop::command_states` 입력, BR-O-42).
    pub fn folder_caps(&self) -> FolderCaps {
        self.caps_at(&self.location)
    }
}

/// 배너 고유 번호 (순번 대신 사용, 닫기 경합 방지).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NoticeId(pub u64);

/// 배너 종류. 같은 종류는 최신 1개만 유지한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeKind {
    /// 실행 단축키가 다른 위치의 Winder 에 연결됨 (BR-F-44). 닫으면 쌍을 기억.
    HotkeyPathMismatch {
        /// Run 값의 exe 경로.
        registered: String,
        /// 현재 exe 경로.
        current: String,
    },
    /// 기술 검증 완료 (debug).
    VerificationDone {
        /// 항목.
        id: TvId,
        /// 판정.
        outcome: Outcome,
    },
    /// 주소창 경로를 찾을 수 없음 (BR-N-04, AC-01-3).
    PathNotFound {
        /// 입력.
        text: String,
    },
    /// 색인되지 않은 범위 (BR-N-33). 검색은 그대로 진행.
    NotIndexed {
        /// 범위 이름.
        scope_name: String,
    },
    /// 지금 위치가 사라져 상위로 이동 (BR-N-48).
    LocationGone {
        /// 사라진 위치 이름.
        name: String,
    },
    /// 파일 작업 시작 전 실패 (원본 사라짐 · 대상 없음 · 클립보드 비었음, U3 BR-O-35).
    OpNotStarted {
        /// 오류 요약.
        summary: String,
    },
    /// 이름 편집 상자 금지 문자 (U3 BR-O-15). 배너가 아니라 편집 상자 안내 풍선 문구로 쓴다.
    NameForbidden {
        /// 입력한 금지 문자.
        ch: char,
    },
    /// 비정상 종료 세션 복원 제안 (U6 BR-G-33 · 34). 동작 단추 = 복원, 닫기 단추 = 버리기.
    RestoreOffer {
        /// 세션 파일 이름 (최근 순).
        files: Vec<String>,
    },
    /// 새 버전을 받아 둠 (U20 FR-65). 동작 단추 = 지금 다시 시작.
    UpdateReady {
        /// 새 버전.
        version: String,
    },
    /// 일반 안내 (휴지통 · 경로 · 실행 단축키 결과 등).
    Message(String),
}

impl NoticeKind {
    /// 배너 문구.
    pub fn text(&self) -> String {
        match self {
            NoticeKind::HotkeyPathMismatch { registered, .. } => path_mismatch_message(registered),
            NoticeKind::VerificationDone { id, outcome } => text_with(
                StrKey::VerificationDone,
                &[id.code(), id.title(), outcome.as_str()],
            ),
            NoticeKind::PathNotFound { text } => text_with(StrKey::PathNotFound, &[text]),
            NoticeKind::NotIndexed { .. } => text(StrKey::NotIndexed).to_owned(),
            NoticeKind::LocationGone { name } => text_with(StrKey::LocationGone, &[name]),
            NoticeKind::OpNotStarted { summary } => text_with(StrKey::OpNotStarted, &[summary]),
            NoticeKind::NameForbidden { .. } => {
                let shown: Vec<String> = FORBIDDEN_NAME_CHARS.iter().map(char::to_string).collect();
                text_with(StrKey::NameForbidden, &[&shown.join(" ")])
            }
            NoticeKind::RestoreOffer { files } => {
                text_with(StrKey::RestoreOffer, &[&files.len().to_string()])
            }
            NoticeKind::UpdateReady { version } => text_with(StrKey::UpdateReady, &[version]),
            NoticeKind::Message(text) => text.clone(),
        }
    }

    /// 동작 단추 문구 (`None` = 닫기 단추만).
    pub fn action_label(&self) -> Option<&'static str> {
        match self {
            NoticeKind::RestoreOffer { .. } => Some(text(StrKey::RestoreAccept)),
            NoticeKind::UpdateReady { .. } => Some(text(StrKey::UpdateRestart)),
            _ => None,
        }
    }

    /// 닫기 단추 문구.
    pub fn close_label(&self) -> &'static str {
        match self {
            NoticeKind::RestoreOffer { .. } => text(StrKey::RestoreDiscard),
            _ => text(StrKey::BannerClose),
        }
    }
}

/// 휴지통 삭제 · 복원 진행 상태 (BR-F-50 ~ 52, 리뷰 H7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecycleState {
    /// 되돌릴 수 있는 마지막 휴지통 삭제 (복원 실패 항목은 남아 다시 시도 가능).
    pub last: Option<RecycledRecord>,
    /// 진행 중인 삭제 작업 (제출마다 고유 key).
    pub deleting: Vec<TaskKey>,
    /// 진행 중인 복원 작업 (동시에 1개).
    pub restoring: Option<TaskKey>,
}

/// 진행 중인 조작 (U3 BR-O-34 · 37 · 38, 속성 P-03).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveOps {
    /// 진행 중인 Winder 조작 (`TaskKey::Op(n)`). 상태 표시줄 작업 수.
    pub winder: BTreeSet<TaskKey>,
    /// 셸 프로세스 참조 수 (기본 보기 기본 기능 · 셸 드롭 처리 · 셸 복사 엔진, `ShellRefsChanged`).
    pub shell_refs: u32,
}

impl ActiveOps {
    /// Winder 조작도 셸 참조도 없는지 (창 닫기 판정, BR-O-37).
    pub fn is_idle(&self) -> bool {
        self.winder.is_empty() && self.shell_refs == 0
    }
}

/// 창 닫기 상태 (U3 BR-O-37).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CloseState {
    /// 보통.
    #[default]
    Open,
    /// 닫기 요청 뒤 창을 숨기고 작업 끝을 기다림.
    Closing,
}

/// 닫는 중 시간 확인 종류 (U3 LC-26). 타이머는 화면 계층 ([`Effect::ScheduleCloseCheck`]), 판정은 `reduce`
/// ([`Command::CloseCheckDue`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloseCheck {
    /// 모두 0 이 된 뒤 [`EXIT_IDLE_CONFIRM`] 확인: 그때도 0 이면 종료.
    ExitConfirm,
    /// 셸 참조만 [`SHELL_REF_WARN_AFTER`] 남음 → Warn 1회.
    RefWarn,
}

/// 창 상태.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowState {
    /// 테마 판정 값.
    pub theme: ThemeInfo,
    /// 창 DPI.
    pub dpi: u32,
    /// pane 목록 (U1 · U2 = 1개, U5 = 최대 4개).
    pub panes: Vec<PaneModel>,
    /// 활성 pane (불변 조건: 보이는 pane, U5 BR-S-03).
    pub active: PaneId,
    /// 분할 레이아웃 (U5 C-02, BR-S-01).
    pub layout: LayoutModel,
    /// 탭 (U15 FR-49 ~ 52). 활성 탭 = 위 `panes` · `active` · `layout`.
    pub tabs: Tabs,
    /// 배너 (표시 순서).
    pub notices: Vec<(NoticeId, NoticeKind)>,
    /// 작업 세대 표.
    pub tasks: TaskTable,
    /// 휴지통 삭제 · 복원.
    pub recycle: RecycleState,
    /// 시작 시간 (상태 표시줄).
    pub startup: Option<StartupTiming>,
    /// 마지막 실행 단축키 켜기 · 끄기 결과.
    pub hotkey: Option<HotkeyStatus>,
    /// 표시 옵션 (Windows 전역 설정 사본, 창 공통, BR-N-25 · 26).
    pub display: DisplayOptions,
    /// 드라이브 종류 표 (작업 스레드가 채움, BR-N-62 · LC-22).
    pub drives: DriveKinds,
    /// 진행 중인 조작 · 셸 참조 (U3 BR-O-34 · 37).
    pub ops: ActiveOps,
    /// 창 닫기 상태 (U3 BR-O-37).
    pub close: CloseState,
    /// 클립보드 파일 형식 여부 (U3 BR-O-10).
    pub clipboard: ClipboardState,
    /// 오른쪽 패널 (U4 창 단위 1개, BR-C-38).
    pub side_panel: SidePanel,
    /// 오른쪽 패널 폭 (DIP, U4 BR-C-38, 범위 = 200 ~ 창 폭 절반은 화면 계층이 맞춤).
    pub side_width: u32,
    /// 처리기 미리보기 끔 (버린 미리보기 스레드 > 2, U4 LC-40). 썸네일 · 정보는 계속 표시.
    pub preview_disabled: bool,
    /// 그래픽 장치 준비 상태 (U4 BR-C-55, LC-37).
    pub graphics: GraphicsStatus,
    /// 미리보기 · 세부 정보 표시 상태 (U4 처리기 자리 1개 기준, BR-C-34 ~ 41).
    pub preview: PreviewState,
    /// U6 설정 (시작 위치 · 키 재정의 · 실행 단축키 · 마지막 레이아웃, BR-G-01 ~ 28).
    pub settings: Settings,
    /// U4 칼럼뷰 · 미리보기 보조 상태 (`reduce` 내부용).
    aux: ColumnAux,
    last_notice: u64,
    /// 진행 중 Winder 조작의 출처 · 대상 폴더 (완료 때 선택 판단, BR-O-36).
    op_records: BTreeMap<TaskKey, OpRecord>,
    /// 종료 효과 (`Exit` · `ExitWhenIdle`) 를 이미 냈는지 (정확히 1회, 속성 P-03).
    exit_sent: bool,
    /// 닫는 중 셸 참조만 남은 상태가 [`SHELL_REF_WARN_AFTER`] 이어졌다고 판정했는지 (Warn 1회, LC-26).
    ref_warned: bool,
}

/// U4 칼럼뷰 · 미리보기 보조 상태 (화면 계층이 읽지 않는 `reduce` 내부 값).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ColumnAux {
    /// 기본 보기 선택 (`DefaultViewSelection`, pane 별, BR-C-17 · 39).
    view_selection: BTreeMap<PaneId, Vec<ItemId>>,
    /// 칼럼뷰 동안 숨긴 기본 보기가 머문 위치 (칼럼뷰에 들어갈 때의 위치, BR-C-18 이동 생략 판정).
    view_location: BTreeMap<PaneId, Location>,
    /// 칼럼뷰를 나간 뒤 기본 보기 도착 때 선택할 항목 (BR-C-18).
    view_select_after: BTreeMap<PaneId, Vec<ItemId>>,
    /// 감시 다시 열거 중인 열의 묶음 (마지막 묶음에서 한꺼번에 교체, BR-C-48).
    rescans: BTreeMap<(PaneId, ColumnId), Vec<Item>>,
    /// 마지막으로 낸 감시 집합 (`Effect::WatchFolders`).
    watch_set: Vec<Location>,
    /// 최근 식별자만 바뀐 열 폴더 (이전 → 새, 오래된 것부터, 최대 [`RENUMBER_MEMORY`] 개, D-U4-01): 알림을 받은
    /// 뒤 보내기 전에 폴더 식별자가 바뀐 `ColumnChanged` 를 새 식별자로 따라간다.
    renumbered: Vec<(ItemId, ItemId)>,
    /// 미리보기 · 세부 정보 대상 추적.
    preview: PreviewTrack,
}

/// [`ColumnAux::renumbered`] 에 남기는 수.
const RENUMBER_MEMORY: usize = 32;

/// 처리기 자리 · 대상 추적 (BR-C-34 ~ 41, LC-40).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewTrack {
    /// 마지막으로 계산한 처리기 자리.
    slot: PreviewSlot,
    /// 미리보기 대상 (pane, 파일 1개).
    target: Option<(PaneId, ItemId)>,
    /// 세부 정보 대상 (세부 정보 창이 켜졌을 때만).
    details: Option<DetailsTarget>,
    /// 이 창에서 버린 미리보기 스레드 수.
    abandoned: u8,
}

impl Default for PreviewTrack {
    fn default() -> Self {
        Self {
            slot: PreviewSlot::Nowhere,
            target: None,
            details: None,
            abandoned: 0,
        }
    }
}

/// 진행 중 Winder 조작 1건의 완료 처리용 기록 (BR-O-36).
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpRecord {
    /// 요청한 탭. 탭마다 같은 [`PaneId`] 를 쓰므로 출처와 함께 대조한다.
    tab: TabKey,
    /// 출처.
    origin: OpOrigin,
    /// 조작 대상 폴더: 복사 · 이동 · 새 폴더 · 붙여넣기 = 대상, 이름 바꾸기 = 항목의 상위. 모르면 `None`.
    folder: Option<Location>,
}

/// 닫기 판정용 진행 상태 (변화 순간을 찾는 데 씀, LC-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpsPhase {
    /// Winder 조작 0 · 셸 참조 0.
    idle: bool,
    /// Winder 조작 0 · 셸 참조 > 0.
    refs_only: bool,
}

impl OpsPhase {
    /// 닫기 요청 직전처럼 "아직 어느 상태에도 들어가지 않음" (닫기 시작 순간을 변화로 보게).
    const NONE: OpsPhase = OpsPhase {
        idle: false,
        refs_only: false,
    };

    fn of(ops: &ActiveOps) -> Self {
        Self {
            idle: ops.is_idle(),
            refs_only: ops.winder.is_empty() && ops.shell_refs > 0,
        }
    }
}

impl WindowState {
    /// 새 창: pane 0 하나가 `start` 를 기본 보기로 보여 준다 (U1 시작 위치 = 내 PC, BR-F-06).
    pub fn new(start: Location, theme: ThemeInfo, dpi: u32) -> Self {
        Self {
            theme,
            dpi,
            panes: vec![PaneModel::new(PaneId(0), start)],
            active: PaneId(0),
            layout: LayoutModel::default(),
            tabs: Tabs::single(),
            notices: Vec::new(),
            tasks: TaskTable::new(),
            recycle: RecycleState::default(),
            startup: None,
            hotkey: None,
            display: DisplayOptions::default(),
            drives: DriveKinds::new(),
            ops: ActiveOps::default(),
            close: CloseState::Open,
            clipboard: ClipboardState::default(),
            side_panel: SidePanel::None,
            side_width: DEFAULT_SIDE_WIDTH,
            preview_disabled: false,
            graphics: GraphicsStatus::NotStarted,
            preview: PreviewState::default(),
            settings: Settings::default(),
            aux: ColumnAux::default(),
            last_notice: 0,
            op_records: BTreeMap::new(),
            exit_sent: false,
            ref_warned: false,
        }
    }

    /// 닫는 중 셸 참조만 [`SHELL_REF_WARN_AFTER`] 남았다고 판정했는지 (LC-26). `CloseCheckDue(RefWarn)` 처리
    /// 뒤 `false` → `true` 로 바뀌면 화면 계층이 Warn 로그를 1회 남긴다 (`reduce` 는 로그를 쓰지 않음).
    pub fn shell_ref_warned(&self) -> bool {
        self.ref_warned
    }

    /// pane 조회.
    pub fn pane(&self, id: PaneId) -> Option<&PaneModel> {
        self.panes.iter().find(|p| p.id == id)
    }

    /// 활성 pane.
    pub fn active_pane(&self) -> Option<&PaneModel> {
        self.pane(self.active)
    }

    /// 보이는 다른 패널의 붙여넣기 가능한 폴더. 칼럼뷰는 현재 열을 쓴다.
    pub fn transfer_targets(&self, src: &SelectionSnapshot) -> Vec<(PaneId, ItemId, String)> {
        if src.items.is_empty() {
            return Vec::new();
        }
        self.panes
            .iter()
            .filter(|p| p.id != src.pane && self.layout.kind.shows(p.id))
            .filter_map(|p| {
                let folder = p
                    .column
                    .as_ref()
                    .and_then(|m| m.active_column())
                    .map_or(&p.location, |c| &c.folder);
                match folder {
                    Location::Item { id, name }
                        if p.caps_at(folder).accepts_paste
                            && !folder.same_place(&src.folder)
                            && !src.items.contains(id) =>
                    {
                        Some((p.id, id.clone(), name.clone()))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    fn pane_index(&self, id: PaneId) -> Option<usize> {
        self.panes.iter().position(|p| p.id == id)
    }

    fn pane_mut(&mut self, id: PaneId) -> Option<&mut PaneModel> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    /// 배너 추가 (같은 종류는 바꿔 끼움, 새 번호).
    fn push_notice(&mut self, kind: NoticeKind) -> NoticeId {
        self.notices
            .retain(|(_, k)| mem::discriminant(k) != mem::discriminant(&kind));
        self.last_notice += 1;
        let id = NoticeId(self.last_notice);
        self.notices.push((id, kind));
        id
    }

    fn message(&mut self, text: String) {
        self.push_notice(NoticeKind::Message(text));
    }

    fn remove_notice(&mut self, id: NoticeId) -> Option<NoticeKind> {
        let index = self.notices.iter().position(|(n, _)| *n == id)?;
        Some(self.notices.remove(index).1)
    }

    fn remove_path_mismatch_notice(&mut self) {
        self.notices
            .retain(|(_, k)| !matches!(k, NoticeKind::HotkeyPathMismatch { .. }));
    }

    fn remove_name_forbidden_notice(&mut self) {
        self.notices
            .retain(|(_, k)| !matches!(k, NoticeKind::NameForbidden { .. }));
    }
}

/// 명령.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// 첫 프레임 표시 후 시작 시간.
    Started(StartupTiming),
    /// 기본 보기 이동 완료 (`OnNavigationComplete`).
    LocationChanged(PaneId, Location),
    /// 기본 보기 이동 시작 (`OnNavigationPending`, BR-F-83).
    NavigationPending(PaneId),
    /// 기본 보기 이동 실패 (`OnNavigationFailed`, BR-F-83).
    NavigationFailed(PaneId, AppError),
    /// 이동 요청 (폴더 트리 · breadcrumb 구간 · 구간 메뉴 · 기록 메뉴 외 위치 · zip 열기, BR-F-80 ·
    /// BR-N-07 · 08 · 37). 같은 위치면 생략.
    NavigateRequested(PaneId, Location),
    /// 경로 문자열 열기 (명령줄 · 세션 복원 전용, BR-F-06 · 82): 작업 스레드에서 해석.
    OpenPathRequested(PaneId, String),
    /// 300ms 안에 첫 결과 없음 (BR-F-35).
    TaskSlow(TaskKey, Generation),
    /// 작업 결과 (부분 결과 포함).
    TaskFinished(TaskKey, Generation, TaskOutcome),
    /// 보이는 행 중 아이콘 없는 항목 전체 (BR-F-72).
    IconsNeeded(PaneId, Vec<ItemId>),
    /// 강조색 · 고대비 · 제목 표시줄 설정 변경 (BR-F-61).
    ThemeChanged(ThemeInfo),
    /// 창 DPI 변경.
    DpiChanged(u32),
    /// 시작 시 실행 단축키 상태 확인 결과 ([`crate::hotkey::startup_notice`]). `None` = 안내 없음.
    HotkeyNotice(Option<NoticeKind>),
    /// 실행 단축키 켜기 · 조합 변경 (`Some`) · 끄기 (`None`).
    HotkeyToggle(Option<HotkeyCombo>),
    /// 켜기 · 끄기 결과.
    HotkeyToggled(Result<HotkeyStatus, AppError>),
    /// 배너 닫기.
    NoticeDismissed(NoticeId),
    /// 휴지통으로 삭제 (BR-F-50). U3: `FileOpRequested(Recycle)` 의 별칭 (출처 = 활성 pane · 명령 모음).
    RecycleRequested(Vec<ItemId>),
    /// 마지막 휴지통 삭제 되돌리기 (BR-F-51).
    UndoRecycle,
    /// 창 닫기 (Ctrl+W 포함, BR-N-55).
    CloseRequested,
    /// 기술 검증 실행 (debug 빌드 전용, BR-F-75).
    #[cfg(debug_assertions)]
    RunVerification(TvId),

    // ---------- 주소창 (BR-N-01 ~ 10 · 62) ----------
    /// 주소창 Enter (편집 문자열 그대로).
    AddressSubmitted(PaneId, String),
    /// 편집 중 입력 변경 (100ms 지연 뒤, 자동 완성).
    AddressEditChanged(PaneId, String),
    /// 편집 종료 (Esc · 포커스 이동 · 제출 뒤).
    AddressEditEnded(PaneId),
    /// 구간 `i` 뒤 `>` 클릭 (하위 폴더 메뉴).
    CrumbMenuRequested(PaneId, usize),
    /// 구간 하위 폴더 메뉴 닫힘.
    CrumbMenuClosed(PaneId),

    // ---------- 기록 · 위로 · 새로 고침 · 중지 (BR-N-11 ~ 17 · 46 · 50) ----------
    /// 뒤로 (= `HistoryJump(-1)`).
    GoBack(PaneId),
    /// 앞으로 (= `HistoryJump(1)`).
    GoForward(PaneId),
    /// 기록 안 이동 (음수 = 뒤로, 양수 = 앞으로, 목록 메뉴 = ±k).
    HistoryJump(PaneId, i32),
    /// 위로.
    GoUp(PaneId),
    /// 새로 고침 (F5 · 버튼).
    Refresh(PaneId),
    /// 중지 (중지 버튼 · Esc, 대기 중).
    StopLoading(PaneId),

    // ---------- 보기 · 표시 옵션 (BR-N-18 ~ 26) ----------
    /// 보기 모드 (명령 모음 · Ctrl+Shift+1 ~ 8).
    SetViewMode(PaneId, ViewMode),
    /// 정렬.
    SetSort(PaneId, SortSpec),
    /// 그룹 (`None` = 없음).
    SetGroup(PaneId, Option<GroupSpec>),
    /// 기본 보기 자체 조작 직후 읽은 보기 상태 (BR-N-21).
    ViewReadBack(PaneId, ViewState),
    /// 표시 옵션 토글 (Windows 전역 설정 쓰기, BR-N-25).
    ToggleDisplayOption(DisplayOption),
    /// 표시 옵션 읽기 결과 (첫 프레임 뒤 · 설정 변경 알림, BR-N-26).
    DisplayOptionsChanged(DisplayOptions),

    // ---------- 이름 필터 · 색인 검색 (BR-N-27 ~ 36) ----------
    /// 검색창 입력 변경 (150ms 지연 뒤).
    FilterChanged(PaneId, String),
    /// 필터 통과 집합 계산 결과 (조건부 대안 LC-16).
    FilterSetReady(PaneId, FilterSet),
    /// 검색창 Enter.
    SearchSubmitted(PaneId, String),
    /// 검색 닫기 (검색 결과 화면에서 Esc, BR-N-34).
    SearchClosed(PaneId),

    // ---------- 위치 변화 · 드라이브 (BR-N-16 · 48 · 62) ----------
    /// 지금 위치 (또는 상위) 가 사라졌을 수 있음 (셸 변경 알림 · 새로 고침 실패).
    LocationVanished(PaneId),
    /// 지금 위치 (또는 상위) 이름이 바뀜 → 새 위치.
    LocationRenamed(PaneId, Location),
    /// 드라이브 종류 표 갱신 결과.
    DriveKindsChanged(DriveKinds),
    /// 드라이브 종류 표 다시 조회 (첫 프레임 뒤 · 장치 변경 알림 500ms 묶음, LC-22).
    RefreshDriveKinds,

    // ---------- 창 (BR-N-54) ----------
    /// 새 창 (Ctrl+N).
    NewWindowRequested,

    // ---------- 파일 조작 (U3 business-logic-model 1 ~ 9절) ----------
    /// Winder 조작 제출 (명령 모음 삭제 · Winder 화면 키 · 확정한 이름 바꾸기 등).
    FileOpRequested(FileOpRequest),
    /// 복사 · 잘라내기 (클립보드에 둠, BR-O-08).
    ClipboardRequested(ClipIntent, SelectionSnapshot),
    /// 붙여넣기 (pane, 화면, 대상 폴더, BR-O-09 · 10).
    PasteRequested(PaneId, Surface, Location),
    /// 빠른 이동에서 고른 폴더로 이동 (FR-48). 경로 해석이 끝날 때까지 다른 이동과 같은 규칙으로 대체 · 취소된다.
    JumpRequested(PaneId, String),
    /// 새 폴더 (pane, 화면, 위치, BR-O-17).
    NewFolderRequested(PaneId, Surface, Location),
    /// 이름 바꾸기 시작 (선택 첫 항목, BR-O-14 · 15).
    RenameRequested(SelectionSnapshot),
    /// Winder 편집 상자 확정 (Enter · 포커스 잃음, BR-O-15 · 16).
    RenameCommitted {
        /// 출처.
        origin: OpOrigin,
        /// 이름을 바꿀 항목.
        item: ItemId,
        /// 편집 상자를 열 때의 이름 (같으면 조작 없음).
        original: String,
        /// 입력한 이름 (검사 전).
        text: String,
    },
    /// 속성 (명령 모음, 선택 없음 = 현재 폴더, BR-O-28).
    PropertiesRequested(SelectionSnapshot),
    /// 기본 보기 밖 실행 취소 · 다시 실행 (포커스 맥락, BR-O-20).
    UndoRequested(UndoAction, KeyContext),
    /// Winder 화면 메뉴에서 고른 앱 처리 동사 (BR-O-26 · 27). 출처 화면 = 이름 편집 · 새 폴더의 편집 위치
    /// (기본 보기 편집 / Winder 편집 상자, BR-O-14 · 15 · 17).
    MenuAppVerb(OpOrigin, AppVerb),
    /// Winder 화면 메뉴 확장 오류 (메뉴 닫힘, 값 = 오류 요약, BR-O-25).
    MenuFailed(String),
    /// 클립보드 변경 알림 뒤 형식 조회 결과 (BR-O-10).
    ClipboardChanged(ClipboardState),
    /// 셸 프로세스 참조 수 변화 (BR-O-38).
    ShellRefsChanged(u32),
    /// 닫는 중 시간 확인 (화면 계층 타이머, LC-26).
    CloseCheckDue(CloseCheck),

    // ---------- 칼럼뷰 (U4 business-logic-model 2 · 4 · 6 · 9절, BR-C-05 ~ 31 · 48) ----------
    // 열 번호 `column` = 명령을 만든 순간의 `ColumnModel.columns` 번호 (UI 스레드에서 바로 처리).
    /// 행 클릭 · 선택 (BR-C-05 · 07 · 08).
    ColumnSelect {
        /// pane.
        pane: PaneId,
        /// 열 번호.
        column: usize,
        /// 항목.
        item: ItemId,
        /// 선택 방식.
        mode: SelectMode,
    },
    /// 열 빈 공간 클릭 = 그 열 선택 해제 + 활성 (BR-C-31).
    ColumnClear {
        /// pane.
        pane: PaneId,
        /// 열 번호.
        column: usize,
    },
    /// 활성 열 이동 키 (BR-C-28). `extend` = Shift 범위 확장.
    ColumnMove {
        /// pane.
        pane: PaneId,
        /// 이동.
        mv: ColumnMove,
        /// Shift 범위 확장.
        extend: bool,
    },
    /// Enter · 두 번 클릭 (BR-C-29): 파일 = 기본 동사, 폴더 · zip = → 와 같음.
    ColumnOpen {
        /// pane.
        pane: PaneId,
        /// 열 번호.
        column: usize,
        /// 항목.
        item: ItemId,
    },
    /// 입력 검색 글자 (`WM_CHAR`, BR-C-30).
    ColumnTypeAhead {
        /// pane.
        pane: PaneId,
        /// 글자.
        ch: char,
        /// 입력 시각.
        now: Instant,
    },
    /// 활성 열 전체 선택 (Ctrl+A).
    ColumnSelectAll(PaneId),
    /// 사각형 끌기 선택 (FR-61): 그 열 선택 = `items` (표시 순서로 정렬, 열에 없는 항목 무시) + 활성.
    ColumnSelectItems {
        /// pane.
        pane: PaneId,
        /// 열 번호.
        column: usize,
        /// 선택할 항목.
        items: Vec<ItemId>,
    },
    /// 열 너비 (DIP, BR-C-24). `all` = Shift+드래그 (모든 열 + 기본 너비).
    ColumnResize {
        /// pane.
        pane: PaneId,
        /// 대상 열.
        column: ColumnRef,
        /// 너비 (DIP, 범위 맞춤은 `reduce`).
        width: u32,
        /// 모든 열.
        all: bool,
    },
    /// 열 폴더 변경 알림 (폴더별 500 ms 묶음, BR-C-48, LC-36).
    ColumnChanged {
        /// pane.
        pane: PaneId,
        /// 바뀐 열 폴더.
        folder: Location,
    },

    // ---------- 오른쪽 패널 · 미리보기 (U4 business-logic-model 3 · 10절, BR-C-33 ~ 41, LC-40) ----------
    /// 미리보기 창 · 세부 정보 창 켜기 · 끄기 (같은 값 = 끔, BR-C-38).
    ToggleSidePanel(SidePanel),
    /// 오른쪽 패널 폭 (DIP, 경계 드래그).
    SideWidth(u32),
    /// 선택이 150 ms 머묾 (화면 계층 타이머, BR-C-34).
    PreviewSettled(PreviewSlot, ItemId),
    /// 미리보기 스레드 결과 (BR-C-34 ~ 36).
    PreviewReported(PreviewSlot, ItemId, PreviewOutcome),
    /// 처리기 시간 감시 타이머 (LC-40, `preview_watch`).
    PreviewTimer(PreviewSlot, ItemId, Instant),
    /// 처리기 미리보기 끔 (창 단위, 버린 스레드 > 2, LC-40).
    PreviewDisabled,
    /// 기본 보기 선택 변경 (미리보기 · 세부 정보 대상, BR-C-39).
    DefaultViewSelection(PaneId, Vec<ItemId>),

    // ---------- 그래픽 장치 (U4 business-logic-model 11절, BR-C-55, LC-37) ----------
    /// 작업 스레드 장치 준비 결과 (장치 자체는 화면 계층이 보관).
    GraphicsReady(Result<(), AppError>),
    // ---------- U5 분할 (BR-S-01 ~ 24) ----------
    /// 레이아웃 전환 (메뉴 · Ctrl+Alt+숫자).
    SetLayout(LayoutKind),
    /// 경계 끌기 결과 비율 (화면 계층이 `layout::drag_ratio` 로 계산, 0 ~ 1 로 자름).
    DragSplitter(Ratios),
    /// 경계 두 번 클릭 = 균등.
    ResetSplitter(Splitter),
    /// 활성 pane 바꾸기 (`focus` = 그 pane 내용에 키보드 포커스, 키 입력 때).
    ActivatePane {
        /// 대상.
        pane: PaneId,
        /// 포커스 이동.
        focus: bool,
    },
    /// 보이는 pane 순환 (Ctrl+F6 · Ctrl+Shift+F6).
    CyclePane {
        /// 이전 방향.
        reverse: bool,
    },
    // ---------- U15 탭 ----------
    /// 새 탭 (Ctrl+T, 활성 pane 위치 · 보기).
    NewTab,
    ReopenTab,
    DuplicateTab(usize),
    TogglePin(usize),
    MoveTab(usize, usize),
    /// 탭 닫기 (`None` = 지금 탭, 마지막 탭 = 창 닫기).
    CloseTab(Option<usize>),
    /// 탭 고르기 (`usize::MAX` = 마지막 탭).
    SelectTab(usize),
    /// 숨은 탭의 pane 이동이 끝남 (새 위치 이름, 제목 표시용).
    HiddenArrived(tabs::TabKey, PaneId, String),
    /// 다음 · 이전 탭 (Ctrl+Tab · Ctrl+Shift+Tab).
    CycleTab {
        /// 이전 방향.
        reverse: bool,
    },
    // ---------- U6 설정 · 세션 ----------
    /// 설정 창 열기 (Ctrl+, · [설정], BR-G-50).
    OpenSettings,
    /// 설정 창 [저장] (BR-G-52): 저장 · 전파 · 키 표 교체 · (바뀌었으면) 실행 단축키 적용.
    SettingsSaved(Box<Settings>),
    /// 다른 창이 바꾼 설정을 다시 읽음 (BR-G-40 · 41): 키 표 · 시작 위치만.
    SettingsReloaded(Box<Settings>),
    /// 주인 없는 세션 발견 (첫 프레임 뒤, BR-G-33).
    RestoreOffered(Vec<String>),
    /// 새 버전을 받아 둠 (U20 FR-65, 같은 버전 배너가 있으면 그대로).
    UpdateReady(String),
    /// 배너 동작 단추 (복원 제안 = 복원).
    NoticeAction(NoticeId),
    /// U6 세션 복원 (`--restore`, BR-G-34): 레이아웃 · 비율 · pane 2 ~ 4 위치 · 보기 · 활성 pane.
    RestoreSession(Box<crate::session::SessionFile>),
    /// U6 안내 문구 1줄 (설정 대체 · 저장 실패 · 시작 폴더 없음 등, 화면 계층이 문구를 만든다).
    Notify(String),
}

/// 이름 검색 결과 화면의 변화.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultsChange {
    /// 비우고 이 검색을 처음부터 시작.
    Clear(SearchSpec),
    /// 찾은 항목 더하기.
    Add(Vec<ItemId>),
    /// 찾기 끝 · 중지. `sort` = pane 의 기준으로 정렬 (상한에 걸리면 가까운 폴더부터 찾은 순서를 둔다).
    Done {
        /// 정렬할지.
        sort: bool,
    },
}

/// 효과 (서비스 · 화면 계층이 순서대로 실행).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// 작업 제출 (`Op` key = 조작마다 전용 STA 스레드 (U3 BR-O-33, LC-24), 그 밖 = 작업 스레드 큐). 같은
    /// 보기 작업 key 의 진행 중 작업은 실행 측이 취소 토큰을 설정한다 (BR-F-32).
    SubmitTask(TaskSpec),
    /// 작업 취소 (취소 토큰 설정 · 대기 중이면 큐에서 제거).
    CancelTask(TaskKey),
    /// 기본 보기 이동 (비동기, BR-F-83).
    Navigate(PaneId, Location),
    /// 테마 적용 (Mica · 제목 표시줄 · 팔레트, BR-F-60 ~ 62).
    ApplyTheme(ThemeInfo),
    /// 실행 단축키 켜기 (`Some`) · 끄기 (`None`) 실행 → 결과 = [`Command::HotkeyToggled`].
    ApplyHotkey(Option<HotkeyCombo>),
    /// Win+E 로 Winder 열기 켜기 (`true`) · 끄기 (U21 FR-72, HKCU 레지스트리). 결과 안내 = 화면 계층 ([`Command::Notify`]).
    ApplyWinE(bool),
    /// 닫은 경로 불일치 안내 쌍 저장 (BR-F-44, `HKCU\Software\Winder`).
    SaveNoticeDismissal(NoticeDismissal),
    /// 검증 보고서에 결과 추가 (debug).
    WriteVerificationReport(Vec<VerificationResult>),
    /// 프로세스 종료.
    Exit(ExitCode),
    /// 지금 기본 보기에 pane 보기 상태 적용 (BR-N-19 ~ 22, 열이 없으면 그 폴더만 대체).
    ApplyView(PaneId, ViewState),
    /// 기본 보기 이름 필터 적용 (빈 문자열 = 해제, BR-N-28 · 29).
    ApplyFilter(PaneId, String),
    /// 빠른 이동에서 고른 폴더를 열지 못함 (경로). 화면 계층이 사라졌는지 확인해 기록을 정리하고 안내한다.
    JumpFailed(String),
    /// 기본 보기에서 항목 선택 (주소창 파일 경로, BR-N-04).
    SelectItem(PaneId, ItemId),
    /// 같은 위치 다시 열거 (기록 변화 없음, 필터 · 보기 상태 유지, BR-N-50).
    RefreshView(PaneId),
    /// 이름 검색 결과 화면의 항목 바꾸기 (BR-N-33).
    Results(PaneId, ResultsChange),
    /// 폴더 트리 따라가기 (`None` = 선택 해제, BR-N-42).
    SyncTree(Option<Location>),
    /// 표시 옵션 쓰기 (셸 설정 API, 레지스트리 직접 쓰기 없음, BR-N-25).
    WriteDisplayOption(DisplayOption, bool),
    /// 새 프로세스로 새 창 (BR-N-54). 값 = 활성 pane 위치 (검색 결과 화면이면 범위). 화면 계층이 실행할 때
    /// 파싱 이름을 구해 명령줄 인수 1개로 넘기고, 파싱 이름이 없으면 인수 없이 (= 시작 위치) 연다.
    LaunchNewWindow(Option<Location>, LayoutModel),

    // ---------- 파일 조작 (U3) ----------
    /// 항목을 클립보드에 둠 (셸 데이터 객체 + "Preferred DropEffect", UI 스레드, BR-O-08).
    SetClipboard(ClipIntent, Vec<ItemId>),
    /// 이름 편집 시작 (기본 보기 = 기본 보기 편집, Winder 화면 = 편집 상자, BR-O-14 · 15).
    BeginRename(PaneId, Surface, ItemId),
    /// 항목 여러 개 선택 (첫 항목 보이게, BR-O-36). U2 [`Effect::SelectItem`] 의 확장.
    SelectItems(PaneId, Vec<ItemId>),
    /// 속성 창 (BR-O-28).
    ShowProperties(PropertiesTarget),
    /// 이 pane 의 기본 보기에 Ctrl+Z · Y 전달 (`UndoRoute::ForwardToView`, BR-O-20).
    ForwardUndo(PaneId, UndoAction),
    /// 기본 보기가 아닌 화면의 실행 취소 (`UndoRoute::NonViewSurface`, `undo::NON_VIEW_UNDO_METHOD`, BR-O-22).
    UndoNonView(PaneId, UndoAction),
    /// 창 숨김 (닫는 중 작업 대기, BR-O-37).
    HideWindow,
    /// 진행 중 작업이 모두 끝나 종료 (종료 코드 0, 클립보드 확정 뒤, BR-O-37).
    ExitWhenIdle,
    /// 닫는 중 시간 확인 타이머 (만료 → [`Command::CloseCheckDue`], LC-26).
    ScheduleCloseCheck(CloseCheck, Duration),
    /// 클립보드 내용 확정 (종료 뒤에도 붙여넣기 가능, LC-26 · 27).
    FlushClipboard,

    // ---------- 칼럼뷰 · 미리보기 (U4) ----------
    /// 열 폴더 감시 집합 (`column::column_watch_set`, 화면 계층이 등록 차이를 맞춤, BR-C-48, LC-36).
    WatchFolders(Vec<Location>),
    /// 150 ms 머묾 타이머 시작 (만료 → [`Command::PreviewSettled`], BR-C-34).
    SchedulePreview(PreviewSlot, ItemId),
    /// 처리기 로딩 (미리보기 스레드, LC-39).
    LoadPreview(PreviewSlot, ItemId),
    /// 처리기 해제.
    UnloadPreview(PreviewSlot),
    /// 처리기 호출 취소 (`CoCancelCall`, LC-40).
    CancelPreviewCall,
    /// 미리보기 스레드 버림 + 새 스레드 · 자리 창 (LC-40).
    AbandonPreviewThread,
    /// 그래픽 장치 준비 작업 제출 (창당 1회, 결과 → [`Command::GraphicsReady`], LC-37).
    PrepareGraphics,
    /// 기본 보기 보이기 (`true`) · 숨기기 (`false`, 칼럼뷰 동안, 파괴하지 않음, BR-C-17 · 18 · 52).
    ShowDefaultView(PaneId, bool),
    // ---------- U5 분할 ----------
    /// pane 보이기 (처음 = 만들기, 숨김에서 = 보존 상태로 다시 만들기, BR-S-10 · 11).
    ShowPane(PaneId),
    /// pane 숨기기 (셸 보기 · 칼럼뷰 자원 해제, 상태는 남김, BR-S-09).
    ParkPane(PaneId),
    /// 지금 탭을 떠남: 화면 계층이 보이던 셸 보기를 탭 이름표로 보관한다 (스크롤 · 선택 유지). `drop` 의 pane 은
    /// 보관하지 않고 해제 (검색 준비 중인 이동 · 이동식 드라이브).
    LeaveTab {
        /// 떠나는 탭.
        tab: TabKey,
        /// 보관하지 않을 pane.
        drop: Vec<PaneId>,
    },
    /// 탭으로 들어감: 이어지는 `ShowPane` 은 이 탭의 보관한 보기를 먼저 쓴다.
    EnterTab(TabKey),
    /// 탭을 닫음: 보관한 셸 보기 해제 (다시 열 때 쓸 스크롤 · 선택 기록은 남김).
    DropTab(TabKey),
    /// 그 pane 내용에 키보드 포커스 (BR-S-14).
    FocusPane(PaneId),
    /// pane 사각형 · 경계 다시 배치 (레이아웃 · 비율 변경).
    Relayout,
    // ---------- U6 설정 · 세션 ----------
    /// 설정 창 표시 (지금 `settings`, BR-G-51).
    ShowSettings,
    /// 설정 파일 원자 저장 (작업 스레드, 내용 = TOML, BR-G-05).
    WriteSettings(String),
    /// 다른 Winder 창에 설정 변경 알림 (BR-G-40).
    BroadcastSettingsChanged,
    /// 키 표를 `settings.keys` 로 다시 만듦 (BR-G-25).
    UseKeymap,
    /// 세션 복원 (첫 파일 = 이 창, 나머지 = 새 프로세스, BR-G-34).
    RestoreSessions(Vec<String>),
    /// 업데이트 적용 다시 시작 (U20 FR-65): 지금 위치 · 레이아웃으로 새 프로세스를 띄운 뒤 이 창을 닫는다.
    RestartForUpdate(Option<Location>, LayoutModel),
    /// 세션 파일 삭제 (버리기, BR-G-34).
    DiscardSessions(Vec<String>),
}

/// 명령 처리 (순수). 상태를 바꾸고 실행할 효과를 돌려준다.
///
/// 예외: 자동 완성 판정 (`AddressEditChanged`) 은 상위 부분의 환경 변수를 프로세스 환경 블록으로 확장한다
/// (BR-N-62, 표준 라이브러리 조회, 차단 없음).
pub fn reduce(state: &mut WindowState, command: Command) -> Vec<Effect> {
    let mut fx = Vec::new();
    match command {
        Command::Started(timing) => state.startup = Some(timing),
        Command::LocationChanged(pane, location) => {
            location_changed(state, pane, location, &mut fx);
        }
        Command::NavigationPending(pane) => navigation_pending(state, pane, &mut fx),
        Command::NavigationFailed(pane, error) => navigation_failed(state, pane, error, &mut fx),
        Command::NavigateRequested(pane, location) => {
            navigate_requested(state, pane, location, &mut fx);
        }
        Command::OpenPathRequested(pane, text) => open_path(state, pane, &text, &mut fx),
        Command::TaskSlow(key, generation) => task_slow(state, key, generation),
        Command::TaskFinished(key, generation, outcome) => {
            task_finished(state, key, generation, outcome, &mut fx);
        }
        Command::IconsNeeded(pane, ids) => icons_needed(state, pane, ids, &mut fx),
        Command::ThemeChanged(theme) => {
            if state.theme != theme {
                state.theme = theme;
                fx.push(Effect::ApplyTheme(theme));
            }
        }
        Command::DpiChanged(dpi) => {
            if dpi > 0 {
                state.dpi = dpi;
            }
        }
        Command::HotkeyNotice(Some(kind)) => {
            state.push_notice(kind);
        }
        Command::HotkeyNotice(None) => state.remove_path_mismatch_notice(),
        Command::HotkeyToggle(combo) => fx.push(Effect::ApplyHotkey(combo)),
        Command::HotkeyToggled(result) => hotkey_toggled(state, result),
        Command::NoticeDismissed(id) => match state.remove_notice(id) {
            Some(NoticeKind::HotkeyPathMismatch {
                registered,
                current,
            }) => fx.push(Effect::SaveNoticeDismissal(NoticeDismissal {
                registered,
                current,
            })),
            Some(NoticeKind::RestoreOffer { files }) => fx.push(Effect::DiscardSessions(files)),
            _ => {}
        },
        Command::RecycleRequested(items) => {
            let request = FileOpRequest {
                kind: FileOpKind::Recycle,
                items,
                target: None,
                origin: OpOrigin {
                    pane: state.active,
                    surface: Surface::CommandBar,
                },
            };
            file_op_requested(state, request, &mut fx);
        }
        Command::UndoRecycle => {
            if state.recycle.restoring.is_none()
                && let Some(record) = state.recycle.last.clone()
            {
                let key = state.tasks.new_op_key();
                state.recycle.restoring = Some(key);
                state.ops.winder.insert(key);
                submit(state, key, TaskKind::RecycleRestore(record), &mut fx);
            }
        }
        Command::CloseRequested => close_requested(state, &mut fx),
        #[cfg(debug_assertions)]
        Command::RunVerification(id) => {
            submit(
                state,
                TaskKey::Verify(id),
                TaskKind::Verification(id),
                &mut fx,
            );
        }
        Command::AddressSubmitted(pane, text) => address_submitted(state, pane, &text, &mut fx),
        Command::AddressEditChanged(pane, text) => {
            address_edit_changed(state, pane, &text, &mut fx);
        }
        Command::AddressEditEnded(pane) => address_edit_ended(state, pane, &mut fx),
        Command::CrumbMenuRequested(pane, index) => {
            crumb_menu_requested(state, pane, index, &mut fx);
        }
        Command::CrumbMenuClosed(pane) => {
            if let Some(p) = state.pane_mut(pane) {
                p.address.crumb_menu = None;
                cancel(state, TaskKey::CrumbMenu(pane), &mut fx);
            }
        }
        Command::GoBack(pane) => history_jump(state, pane, -1, &mut fx),
        Command::GoForward(pane) => history_jump(state, pane, 1, &mut fx),
        Command::HistoryJump(pane, n) => history_jump(state, pane, n, &mut fx),
        Command::GoUp(pane) => {
            if let Some(index) = state.pane_index(pane)
                && state.panes[index].column.is_some()
            {
                columns::go_up(state, index, &mut fx);
            } else if let Some(target) = state.pane(pane).and_then(PaneModel::up_target) {
                navigate_requested(state, pane, target, &mut fx);
            }
        }
        Command::Refresh(pane) => {
            if let Some(index) = state.pane_index(pane)
                && state.panes[index].column.is_some()
            {
                columns::refresh(state, index, &mut fx);
            } else if let Some(index) = state.pane_index(pane)
                && !state.panes[index].nav.navigating
            {
                if state.panes[index].search.names_shown().is_some() {
                    scan_names(state, index, &mut fx);
                } else {
                    fx.push(Effect::RefreshView(pane));
                }
            }
        }
        Command::StopLoading(pane) => stop_loading(state, pane, &mut fx),
        Command::SetViewMode(pane, mode) => set_view_mode(state, pane, mode, &mut fx),
        Command::SetSort(pane, sort) => {
            update_view(state, pane, &mut fx, |view| view.sort = sort);
            remember_sort(state, pane, &mut fx);
            if let Some(index) = state.pane_index(pane) {
                columns::resort(state, index);
            }
        }
        Command::SetGroup(pane, group) => {
            update_view(state, pane, &mut fx, |view| view.group = group);
        }
        Command::ViewReadBack(pane, view) => {
            let picked = state.pane_mut(pane).is_some_and(|p| {
                let before = mem::replace(&mut p.view, view);
                before.sort != p.view.sort
            });
            // 크기 · 그룹만 바뀐 되읽기에 딸려 온 정렬은 지금 고른 것이 아니다 (이슈 #17).
            if picked {
                remember_sort(state, pane, &mut fx);
            }
        }
        Command::ToggleDisplayOption(option) => {
            let value = !state.display.get(option);
            fx.push(Effect::WriteDisplayOption(option, value));
        }
        Command::DisplayOptionsChanged(display) => {
            if state.display != display {
                let hidden_changed = state.display.show_hidden != display.show_hidden;
                state.display = display;
                for index in 0..state.panes.len() {
                    let p = &state.panes[index];
                    if p.residency != Residency::Live {
                        continue;
                    }
                    let pane = p.id;
                    let names = p.search.shown().filter(|s| s.source == SearchSource::Names);
                    match names {
                        // 이름 검색은 숨긴 폴더 안을 읽지 않았으므로 다시 그려서는 빠진 항목이 나오지 않는다 (이슈 #16).
                        Some(shown) if hidden_changed => {
                            start_scan(state, index, shown.spec, &mut fx);
                        }
                        _ => fx.push(Effect::RefreshView(pane)),
                    }
                }
                if hidden_changed {
                    expire_hidden_scans(state);
                }
                if let Some(p) = state.active_pane() {
                    fx.push(Effect::SyncTree(p.tree_target()));
                }
                // BR-C-20: 숨긴 항목 표시가 바뀌면 열린 열 모두 다시 열거.
                for index in 0..state.panes.len() {
                    if state.panes[index].residency == Residency::Parked {
                        continue;
                    }
                    columns::rescan_all(state, index, Priority::Low, &mut fx);
                }
            }
        }
        Command::FilterChanged(pane, text) => filter_changed(state, pane, &text, &mut fx),
        Command::FilterSetReady(pane, set) => filter_set_ready(state, pane, set, &mut fx),
        Command::SearchSubmitted(pane, text) => search_submitted(state, pane, &text, &mut fx),
        Command::SearchClosed(pane) => search_closed(state, pane, &mut fx),
        Command::LocationVanished(pane) => location_vanished(state, pane, &mut fx),
        Command::LocationRenamed(pane, location) => {
            if let Some(index) = state.pane_index(pane)
                && !state.panes[index].location.same_place(&location)
            {
                cancel_pane_task(state, index, &mut fx);
                if !columns::follow_rename(state, index, &location, &mut fx) {
                    start_navigation(state, index, location, NavKind::ReplaceCurrent, &mut fx);
                }
            }
        }
        Command::DriveKindsChanged(drives) => state.drives = drives,
        Command::RefreshDriveKinds => {
            submit(state, TaskKey::DriveKinds, TaskKind::DriveKinds, &mut fx);
        }
        Command::NewWindowRequested => {
            let target = state
                .active_pane()
                .map(|p| p.search.shown_scope().unwrap_or_else(|| p.location.clone()));
            fx.push(Effect::LaunchNewWindow(target, state.layout));
        }
        // ---------- U3 파일 조작 (business-logic-model 1 ~ 9절) ----------
        Command::FileOpRequested(request) => file_op_requested(state, request, &mut fx),
        Command::ClipboardRequested(intent, snapshot) => {
            if !snapshot.items.is_empty() {
                fx.push(Effect::SetClipboard(intent, snapshot.items));
            }
        }
        Command::PasteRequested(pane, surface, folder) => {
            paste_requested(state, OpOrigin { pane, surface }, folder, &mut fx);
        }
        Command::JumpRequested(pane, path) => jump_requested(state, pane, path, &mut fx),
        Command::NewFolderRequested(pane, surface, folder) => {
            new_folder_requested(state, OpOrigin { pane, surface }, folder, &mut fx);
        }
        Command::RenameRequested(snapshot) => {
            if state.pane(snapshot.pane).is_some()
                && let Some(first) = snapshot.items.into_iter().next()
            {
                fx.push(Effect::BeginRename(snapshot.pane, snapshot.surface, first));
            }
        }
        Command::RenameCommitted {
            origin,
            item,
            original,
            text,
        } => rename_committed(state, origin, item, &original, &text, &mut fx),
        Command::PropertiesRequested(snapshot) => {
            let target = if snapshot.items.is_empty() {
                PropertiesTarget::Folder(snapshot.folder)
            } else {
                PropertiesTarget::Items(snapshot.items)
            };
            fx.push(Effect::ShowProperties(target));
        }
        Command::UndoRequested(action, context) => {
            undo_requested(state, action, context, &mut fx);
        }
        Command::MenuAppVerb(origin, verb) => menu_app_verb(state, origin, verb, &mut fx),
        // 확장 오류: 메뉴는 이미 닫힘, Warn 로그는 화면 계층 (BR-O-25, AC-08-4).
        Command::MenuFailed(_) => {}
        Command::ClipboardChanged(clipboard) => state.clipboard = clipboard,
        Command::ShellRefsChanged(count) => {
            let before = OpsPhase::of(&state.ops);
            state.ops.shell_refs = count;
            after_ops_change(state, before, &mut fx);
        }
        Command::CloseCheckDue(check) => close_check_due(state, check, &mut fx),
        // ---------- U4 칼럼뷰 (business-logic-model 2 · 4 · 6 · 9절) ----------
        Command::ColumnSelect {
            pane,
            column,
            item,
            mode,
        } => columns::select(state, pane, column, &item, mode, &mut fx),
        Command::ColumnClear { pane, column } => columns::clear(state, pane, column, &mut fx),
        Command::ColumnMove { pane, mv, extend } => {
            columns::move_key(state, pane, mv, extend, &mut fx);
        }
        Command::ColumnOpen { pane, column, item } => {
            columns::open(state, pane, column, &item, &mut fx);
        }
        Command::ColumnTypeAhead { pane, ch, now } => {
            columns::type_ahead_key(state, pane, ch, now, &mut fx);
        }
        Command::ColumnSelectAll(pane) => columns::select_all(state, pane, &mut fx),
        Command::ColumnSelectItems {
            pane,
            column,
            items,
        } => columns::select_marquee(state, pane, column, &items, &mut fx),
        Command::ColumnResize {
            pane,
            column,
            width,
            all,
        } => columns::resize(state, pane, column, width, all),
        Command::ColumnChanged { pane, folder } => {
            columns::changed(state, pane, &folder, &mut fx);
        }
        // ---------- U4 오른쪽 패널 · 미리보기 (business-logic-model 3 · 10절) ----------
        Command::ToggleSidePanel(panel) => {
            state.side_panel = if state.side_panel == panel {
                SidePanel::None
            } else {
                panel
            };
        }
        Command::SideWidth(width) => state.side_width = width.max(SIDE_WIDTH_MIN),
        Command::PreviewSettled(slot, item) => side::settled(state, slot, &item, &mut fx),
        Command::PreviewReported(slot, item, outcome) => {
            side::reported(state, slot, &item, outcome);
        }
        Command::PreviewTimer(slot, item, now) => side::timer(state, slot, &item, now, &mut fx),
        Command::PreviewDisabled => side::disable(state, &mut fx),
        Command::DefaultViewSelection(pane, items) => {
            if state.pane(pane).is_some() {
                state.aux.view_selection.insert(pane, items);
            }
        }
        // ---------- U4 그래픽 장치 (business-logic-model 11절) ----------
        Command::GraphicsReady(result) => {
            state.graphics = if result.is_ok() {
                GraphicsStatus::Ready
            } else {
                GraphicsStatus::Failed
            };
        }
        Command::SetLayout(kind) => split::set_layout(state, kind, &mut fx),
        Command::DragSplitter(ratios) => split::set_ratios(state, ratios, &mut fx),
        Command::ResetSplitter(splitter) => split::reset(state, splitter, &mut fx),
        Command::ActivatePane { pane, focus } => split::activate(state, pane, focus, &mut fx),
        Command::CyclePane { reverse } => split::cycle(state, reverse, &mut fx),
        Command::ReopenTab => tabs::restore(state, None, &mut fx),
        Command::DuplicateTab(i) => tabs::restore(state, Some(i), &mut fx),
        Command::TogglePin(i) => tabs::pin(state, i),
        Command::MoveTab(i, j) => tabs::reorder(state, i, j),
        Command::NewTab => tabs::new_tab(state, &mut fx),
        Command::CloseTab(index) => {
            if tabs::close(state, index, &mut fx) {
                close_requested(state, &mut fx);
            }
        }
        Command::HiddenArrived(tab, pane, name) => tabs::hidden_arrived(state, tab, pane, name),
        Command::SelectTab(index) => tabs::select(state, index, &mut fx),
        Command::CycleTab { reverse } => tabs::cycle(state, reverse, &mut fx),
        Command::OpenSettings => fx.push(Effect::ShowSettings),
        Command::SettingsSaved(settings) => settings_saved(state, *settings, &mut fx),
        Command::SettingsReloaded(settings) => {
            // 레이아웃 · 창 자리는 이 창의 값, 정렬은 다른 창에서 고른 것도 이어받는다.
            let mut last = state.settings.last.clone();
            last.sort = settings.last.sort.clone();
            state.settings = Settings { last, ..*settings };
            fx.push(Effect::UseKeymap);
        }
        Command::UpdateReady(version) => {
            let shown = state
                .notices
                .iter()
                .any(|(_, n)| matches!(n, NoticeKind::UpdateReady { version: v } if *v == version));
            if !shown {
                state.push_notice(NoticeKind::UpdateReady { version });
            }
        }
        Command::RestoreOffered(files) => {
            // U10 FR-42: 복원 방식 (묻기 · 항상 · 안 함).
            if !files.is_empty() {
                match state.settings.general.restore {
                    crate::settings::RestorePolicy::Ask => {
                        state.push_notice(NoticeKind::RestoreOffer { files });
                    }
                    crate::settings::RestorePolicy::Always => {
                        fx.push(Effect::RestoreSessions(files))
                    }
                    crate::settings::RestorePolicy::Never => {
                        fx.push(Effect::DiscardSessions(files))
                    }
                }
            }
        }
        Command::NoticeAction(id) => notice_action(state, id, &mut fx),
        Command::RestoreSession(file) => split::restore(state, &file, &mut fx),
        Command::Notify(text) => state.message(text),
    }
    // U11: 폴더 열 상한 (FR-45). U4: 모든 명령 뒤 감시 집합 · 미리보기 · 세부 정보 대상을 다시 계산 (바뀐 것만 효과).
    columns::trim_all(state, &mut fx);
    columns::sync_watch(state, &mut fx);
    side::update(state, &mut fx);
    fx
}

// ---------- U3 파일 조작 (business-logic-model 1 ~ 9절, BR-O-02 ~ 42) ----------

/// 셸 항목 식별자 → 위치 (이름은 모름: 도착 때 기본 보기가 알려 줌). 바탕 화면 = [`Location::desktop`].
pub(crate) fn item_location(id: ItemId) -> Location {
    if id.is_desktop() {
        Location::desktop()
    } else {
        Location::Item {
            id,
            name: String::new(),
        }
    }
}

/// 조작 요청이 실행할 수 있는 모양인지: 복사 · 이동 = 항목 + 대상, 삭제 = 항목, 이름 바꾸기 = 항목 1개 +
/// [`check_name`] 을 그대로 통과한 이름, 새 폴더 · 붙여넣기 = 대상. 아니면 조용히 무시 (버튼 비활성과 같음).
fn request_is_complete(request: &FileOpRequest) -> bool {
    let has_items = !request.items.is_empty();
    let has_target = request.target.is_some();
    match &request.kind {
        FileOpKind::Copy | FileOpKind::Move => has_items && has_target,
        FileOpKind::Recycle | FileOpKind::DeletePermanent => has_items,
        FileOpKind::Rename { new_name } => {
            request.items.len() == 1 && check_name(new_name) == NameCheck::Ok(new_name.clone())
        }
        FileOpKind::NewFolder | FileOpKind::Paste { .. } => has_target,
    }
}

/// Winder 조작 제출 (흐름 1 · 3, BR-O-33 · 34): 고유 `Op(n)` key, 진행 중 조작에 추가 (상태 표시줄 작업 수),
/// 완료 때 선택 판단용 출처 · 대상 폴더 기록. 휴지통 삭제는 U1 기록 (`recycle.deleting` → `recycle.last`)
/// 도 그대로.
fn file_op_requested(state: &mut WindowState, request: FileOpRequest, fx: &mut Vec<Effect>) {
    if !request_is_complete(&request) {
        return;
    }
    let key = state.tasks.new_op_key();
    if request.kind == FileOpKind::Recycle {
        state.recycle.deleting.push(key);
    }
    let folder = match &request.kind {
        FileOpKind::Rename { .. } => request
            .items
            .first()
            .and_then(ItemId::parent)
            .map(item_location),
        _ => request.target.clone(),
    };
    let record = OpRecord {
        tab: state.tabs.key,
        origin: request.origin,
        folder,
    };
    state.op_records.insert(key, record);
    // 조작이 늘기만 하므로 닫기 판정 변화 (모두 0 이 되는 순간) 는 없음.
    state.ops.winder.insert(key);
    submit(state, key, TaskKind::FileOp(request), fx);
}

/// 붙여넣기 (흐름 2, BR-O-09 · 10): 버튼 활성 규칙 ([`command_states`]) 과 같은 판정 (클립보드 파일 형식 +
/// 대상 폴더가 붙여넣기를 받음). 능력을 모르는 폴더 = 받지 않음.
fn paste_requested(
    state: &mut WindowState,
    origin: OpOrigin,
    folder: Location,
    fx: &mut Vec<Effect>,
) {
    let Some(p) = state.pane(origin.pane) else {
        return;
    };
    if !command_states(0, state.clipboard, p.caps_at(&folder)).paste {
        return;
    }
    let request = FileOpRequest {
        kind: FileOpKind::Paste {
            sequence: state.clipboard.sequence,
        },
        items: Vec::new(),
        target: Some(folder),
        origin,
    };
    file_op_requested(state, request, fx);
}

/// 새 폴더 (흐름 5, BR-O-17): 파일 시스템 폴더일 때만 (버튼 활성 규칙과 같음). 완료 때 선택 + 이름 편집.
fn new_folder_requested(
    state: &mut WindowState,
    origin: OpOrigin,
    folder: Location,
    fx: &mut Vec<Effect>,
) {
    let Some(p) = state.pane(origin.pane) else {
        return;
    };
    if !command_states(0, state.clipboard, p.caps_at(&folder)).new_folder {
        return;
    }
    let request = FileOpRequest {
        kind: FileOpKind::NewFolder,
        items: Vec::new(),
        target: Some(folder),
        origin,
    };
    file_op_requested(state, request, fx);
}

/// Winder 편집 상자 확정 (흐름 4, BR-O-15 · 16): 금지 · 제어 문자 = 안내 풍선 (`NameForbidden`) + 편집 유지
/// (`BeginRename` 같은 항목 = 편집 상자를 닫지 않음), 공백뿐 · 원래 이름과 같음 = 조작 없이 편집 종료, 그 밖 =
/// 이름 바꾸기 제출 (그 밖 무효 이름은 Windows 안내).
fn rename_committed(
    state: &mut WindowState,
    origin: OpOrigin,
    item: ItemId,
    original: &str,
    input: &str,
    fx: &mut Vec<Effect>,
) {
    if state.pane(origin.pane).is_none() {
        return;
    }
    match check_name(input) {
        NameCheck::Forbidden(ch) => {
            state.push_notice(NoticeKind::NameForbidden { ch });
            fx.push(Effect::BeginRename(origin.pane, origin.surface, item));
        }
        NameCheck::Empty => state.remove_name_forbidden_notice(),
        NameCheck::Ok(new_name) => {
            state.remove_name_forbidden_notice();
            if new_name != original {
                let request = FileOpRequest {
                    kind: FileOpKind::Rename { new_name },
                    items: vec![item],
                    target: None,
                    origin,
                };
                file_op_requested(state, request, fx);
            }
        }
    }
}

/// 기본 보기 밖 실행 취소 · 다시 실행 (흐름 6, BR-O-20 · 22): 경로 = [`undo_route`] (활성 pane 기준).
/// 기본 보기 · 입력란 맥락은 Winder 가 하지 않음 (기본 보기 가속키 · 입력란이 처리).
fn undo_requested(
    state: &mut WindowState,
    action: UndoAction,
    context: KeyContext,
    fx: &mut Vec<Effect>,
) {
    let pane = state.active;
    if state.pane(pane).is_none() {
        return;
    }
    match undo_route(context, pane) {
        UndoRoute::ForwardToView(target) => fx.push(Effect::ForwardUndo(target, action)),
        UndoRoute::NonViewSurface => fx.push(Effect::UndoNonView(pane, action)),
        UndoRoute::NativeView | UndoRoute::TextEdit => {}
    }
}

/// Winder 화면 메뉴의 앱 처리 동사 (흐름 7, BR-O-26 · 27).
fn menu_app_verb(state: &mut WindowState, origin: OpOrigin, verb: AppVerb, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(origin.pane) else {
        return;
    };
    match verb {
        AppVerb::Rename(item) => fx.push(Effect::BeginRename(origin.pane, origin.surface, item)),
        AppVerb::NewFolder(folder) => new_folder_requested(state, origin, folder, fx),
        AppVerb::OpenFolder(item) => {
            navigate_requested(state, origin.pane, item_location(item), fx);
        }
        AppVerb::OpenInNewWindow(item) => {
            fx.push(Effect::LaunchNewWindow(
                Some(item_location(item)),
                state.layout,
            ));
        }
        AppVerb::OpenFileLocation(item) => {
            // 주소창 파일 경로와 같은 처리 (BR-N-04): 상위로 이동 + 도착 뒤 선택, 이미 상위면 선택만.
            let Some(parent) = item.parent() else {
                return;
            };
            cancel_pane_task(state, index, fx);
            state.panes[index].nav.select_after = None;
            let target = ResolvedTarget::File {
                parent: item_location(parent),
                item,
            };
            resolved(state, index, target, fx);
        }
    }
}

/// 창 닫기 (흐름 9, BR-O-37): 조작 · 셸 참조가 모두 0 이면 바로 종료 (U1), 아니면 창 숨김 + 끝 대기
/// (`Closing`). 닫는 중 · 종료 뒤의 다시 닫기는 무시.
fn close_requested(state: &mut WindowState, fx: &mut Vec<Effect>) {
    if state.exit_sent || state.close == CloseState::Closing {
        return;
    }
    if state.ops.is_idle() {
        state.exit_sent = true;
        fx.push(Effect::Exit(ExitCode::Normal));
        return;
    }
    state.close = CloseState::Closing;
    fx.push(Effect::HideWindow);
    after_ops_change(state, OpsPhase::NONE, fx);
}

/// 조작 · 셸 참조 수가 바뀐 뒤 닫기 판정 (LC-26): 닫는 중에 모두 0 이 된 순간 = 500ms 확인 예약, 셸 참조만
/// 남게 된 순간 = 30분 Warn 확인 예약 (Warn 전까지). 같은 종류를 다시 예약하면 화면 계층은 타이머를 새로
/// 시작한다 (이전 예약 대체).
fn after_ops_change(state: &mut WindowState, before: OpsPhase, fx: &mut Vec<Effect>) {
    if state.close != CloseState::Closing || state.exit_sent {
        return;
    }
    let now = OpsPhase::of(&state.ops);
    if now.idle && !before.idle {
        fx.push(Effect::ScheduleCloseCheck(
            CloseCheck::ExitConfirm,
            EXIT_IDLE_CONFIRM,
        ));
    }
    if now.refs_only && !before.refs_only && !state.ref_warned {
        fx.push(Effect::ScheduleCloseCheck(
            CloseCheck::RefWarn,
            SHELL_REF_WARN_AFTER,
        ));
    }
}

/// 닫는 중 시간 확인 (LC-26): 종료 확인 = 그때도 모두 0 이면 클립보드 확정 후 종료 (정확히 1회), Warn 확인 =
/// 그때도 셸 참조만 남았으면 Warn 판정 1회 ([`WindowState::shell_ref_warned`], 종료하지 않음). 닫는 중이 아니면
/// 무시.
fn close_check_due(state: &mut WindowState, check: CloseCheck, fx: &mut Vec<Effect>) {
    if state.close != CloseState::Closing || state.exit_sent {
        return;
    }
    match check {
        CloseCheck::ExitConfirm => {
            if state.ops.is_idle() {
                state.exit_sent = true;
                fx.push(Effect::FlushClipboard);
                fx.push(Effect::ExitWhenIdle);
            }
        }
        CloseCheck::RefWarn => {
            if OpsPhase::of(&state.ops).refs_only {
                state.ref_warned = true;
            }
        }
    }
}

/// 세대를 받아 제출 효과를 낸다 (BR-F-32 · 75). 우선순위 = 작업 종류 기본값.
fn submit(state: &mut WindowState, key: TaskKey, kind: TaskKind, fx: &mut Vec<Effect>) {
    let priority = kind.default_priority();
    submit_with(state, key, kind, priority, fx);
}

/// 우선순위를 정해 제출 (U4 칼럼뷰: 대상 열 = High, 상위 열 · 감시 다시 열거 = Low, LC-34). 반환 = 새 세대.
fn submit_with(
    state: &mut WindowState,
    key: TaskKey,
    kind: TaskKind,
    priority: Priority,
    fx: &mut Vec<Effect>,
) -> Generation {
    let generation = state.tasks.submit(&key);
    fx.push(Effect::SubmitTask(TaskSpec {
        key,
        generation,
        kind,
        priority,
    }));
    generation
}

/// 진행 중이면 세대를 올리고 취소 효과를 낸다.
fn cancel(state: &mut WindowState, key: TaskKey, fx: &mut Vec<Effect>) {
    if state.tasks.cancel(&key) {
        fx.push(Effect::CancelTask(key));
    }
}

/// `Pane` key 작업 취소 (BR-N-45 · 46): 진행 상태를 비우고 검색 준비를 그만둔다 (이전 검색 결과가 보이고
/// 있었으면 그 화면으로). 진행 중이 아니면 효과 없음.
fn cancel_pane_task(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &mut state.panes[index];
    let pane = p.id;
    p.nav.resolving = None;
    p.search = p.search.without_preparation();
    cancel(state, TaskKey::Pane(pane), fx);
}

/// `Pane` key 작업 제출 (같은 key 의 이전 작업은 대체, BR-F-32).
fn begin_pane_task(
    state: &mut WindowState,
    index: usize,
    resolve: ResolveState,
    kind: TaskKind,
    fx: &mut Vec<Effect>,
) {
    let pane = state.panes[index].id;
    state.panes[index].nav.resolving = Some(resolve);
    submit(state, TaskKey::Pane(pane), kind, fx);
}

/// Winder 가 요청하는 이동 (BR-F-83): 기록 방식을 기억하고 기본 보기에 이동을 보낸다. U4 칼럼뷰 pane =
/// 기본 보기 대신 열을 바꾸고 바로 도착 처리 (BR-C-10 ~ 12).
fn start_navigation(
    state: &mut WindowState,
    index: usize,
    target: Location,
    kind: NavKind,
    fx: &mut Vec<Effect>,
) {
    if state.panes[index].column.is_some() {
        columns::navigate(state, index, target, kind, fx);
        return;
    }
    let p = &mut state.panes[index];
    p.nav.pending = Some(PendingNav {
        target: target.clone(),
        kind,
    });
    p.nav.pending_started = false;
    fx.push(Effect::Navigate(p.id, target));
}

/// 기본 보기 이동 시작 (BR-F-83). Winder 가 요청하지 않은 이동 (기본 보기 안 사용자 이동: 요청 없음, 또는
/// 요청한 이동의 시작 이벤트를 이미 받은 뒤의 시작 이벤트) 이면 진행 중인 `Pane` key 작업 취소 (BR-N-45).
fn navigation_pending(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if state.panes[index].column.is_some() {
        // 칼럼뷰 동안 숨긴 기본 보기의 이동 = pane 이동 아님.
        return;
    }
    let nav = &mut state.panes[index].nav;
    nav.navigating = true;
    let user_move = nav.pending.is_none() || nav.pending_started;
    nav.pending_started = true;
    if user_move {
        cancel_pane_task(state, index, fx);
    }
}

/// 기본 보기 도착 (business-logic-model 4절). U4: 칼럼뷰 동안 숨긴 기본 보기의 도착은 pane 위치가 아니라
/// 무시하고 (이동 표시만 정리), 칼럼뷰 모드인데 열 모델이 없는 pane (검색 결과 화면을 지나온 경우) 이 검색 밖
/// 위치에 도착하면 그 위치를 뿌리로 칼럼뷰로 돌아온다 (BR-C-52).
fn location_changed(
    state: &mut WindowState,
    pane: PaneId,
    location: Location,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if state.panes[index].column.is_some() {
        let nav = &mut state.panes[index].nav;
        nav.navigating = false;
        nav.pending_started = false;
        return;
    }
    arrive(state, index, location, fx);
    let p = &state.panes[index];
    if p.view.mode == ViewMode::Column && p.column.is_none() && !p.search.is_showing() {
        columns::enter(state, index, fx);
    }
}

/// 도착 처리 (business-logic-model 4절): 기록 (BR-N-11 ~ 13 · 16) · 필터 해제 (BR-N-29) · 검색 상태 ·
/// 파일 선택 (BR-N-04) · 위치 표시 작업 (BR-N-06) · 트리 따라가기 (BR-N-42). 기본 보기 도착과 U4 칼럼뷰 활성
/// 열 변경 (`columns::arrive`, `nav.pending` 을 정해 부름) 이 함께 쓴다.
fn arrive(state: &mut WindowState, index: usize, location: Location, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    let p = &mut state.panes[index];
    p.nav.navigating = false;
    p.nav.pending_started = false;
    let pending = p
        .nav
        .pending
        .take()
        .filter(|q| q.target.same_place(&location));
    if pending.is_none() {
        // Winder 요청의 도착이 아님 = 기본 보기 안 이동 등 → 그 결과가 아닌 이동 (BR-N-45).
        cancel_pane_task(state, index, fx);
    }
    let p = &mut state.panes[index];
    let moved = !p.location.same_place(&location);
    let search_arrival = match &p.search {
        SearchState::Preparing {
            ready: Some((target, _)),
            ..
        } => pending.is_some() && target.same_place(&location),
        _ => false,
    };
    // 기록 (BR-N-11 ~ 13 · 16): 기록 안 이동은 대상에 도착하면 같은 위치여도 목록을 옮긴다 (목록에서 고른
    // 항목이 지금과 같은 위치일 수 있음). 그 밖은 다른 위치 도착만 추가.
    let previous = p.current_entry();
    // 이름 검색 결과 화면은 검색어가 달라도 셸 위치가 같다.
    let new_search = search_arrival
        && matches!(&p.search, SearchState::Preparing { spec, .. }
            if previous != HistoryEntry::Search(spec.clone()));
    let recorded = moved || new_search;
    match pending.as_ref().map(|q| q.kind) {
        Some(NavKind::History(n)) => {
            if p.history.jump(n, previous.clone()).is_none() && recorded {
                p.history.push(previous);
            }
        }
        Some(NavKind::ReplaceCurrent) => {}
        Some(NavKind::Normal) | None => {
            if recorded {
                p.history.push(previous);
            }
        }
    }
    if moved {
        // 칼럼뷰의 필터는 열에만 적용했으므로 기본 보기에 해제를 보내지 않는다 (BR-C-53).
        if !p.filter.text.is_empty() && p.column.is_none() {
            fx.push(Effect::ApplyFilter(pane, String::new()));
        }
        p.filter = FilterState::default();
    }
    if search_arrival {
        if let SearchState::Preparing {
            spec,
            return_to,
            ready: Some((_, source)),
            ..
        } = mem::take(&mut p.search)
        {
            p.search = SearchState::Showing {
                spec,
                return_to,
                location: location.clone(),
                source,
            };
        }
    } else if moved {
        p.search = match mem::take(&mut p.search) {
            SearchState::Preparing {
                spec,
                return_to,
                ready,
                ..
            } => SearchState::Preparing {
                spec,
                return_to,
                shown: None,
                ready,
            },
            _ => SearchState::None,
        };
    }
    let location = match pending {
        // 이름 검색 결과 화면의 셸 이름은 검색어를 담지 못해 요청한 이름을 쓴다.
        Some(request) if search_arrival => request.target,
        _ if !moved && p.search.names_shown().is_some() => p.location.clone(),
        _ => location,
    };
    p.location = location.clone();
    if let Some(item) = p.nav.select_after.take()
        && location.is_parent_of(&item)
    {
        fx.push(Effect::SelectItem(pane, item));
    }
    if p.column.is_none()
        && let Some(items) = state.aux.view_select_after.remove(&pane)
        && items
            .first()
            .is_some_and(|first| location.is_parent_of(first))
    {
        fx.push(Effect::SelectItems(pane, items));
    }
    submit(
        state,
        TaskKey::Describe(pane),
        TaskKind::Describe(location),
        fx,
    );
    fx.push(Effect::SyncTree(state.panes[index].tree_target()));
    // 보기를 다시 만들어 도착한 때도 결과가 비어 있으므로 다시 찾는다.
    scan_names(state, index, fx);
}

/// 이름 검색 결과 화면이면 결과를 비우고 (다시) 찾는다. 아니면 하던 이름 검색을 그만둔다.
fn scan_names(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &mut state.panes[index];
    let pane = p.id;
    let Some(spec) = p.search.names_shown().cloned() else {
        if p.scan.take().is_some() {
            cancel(state, TaskKey::Scan(pane), fx);
        }
        return;
    };
    start_scan(state, index, spec, fx);
}

/// 결과를 비우고 처음부터 찾는다. 하던 찾기의 늦은 묶음은 작업 세대가 달라 버려진다.
fn start_scan(state: &mut WindowState, index: usize, spec: SearchSpec, fx: &mut Vec<Effect>) {
    let p = &mut state.panes[index];
    let pane = p.id;
    p.scan = Some(NameScan {
        found: 0,
        phase: ScanPhase::Running,
    });
    fx.push(Effect::Results(pane, ResultsChange::Clear(spec.clone())));
    submit(state, TaskKey::Scan(pane), TaskKind::ScanNames(spec), fx);
}

/// 숨는 pane 의 이름 검색을 끊는다 (결과가 같은 번호의 다른 탭 pane 에 닿지 않게).
fn interrupt_scan(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &mut state.panes[index];
    if let Some(scan) = p.scan.as_mut().filter(|s| s.phase == ScanPhase::Running) {
        scan.phase = ScanPhase::Interrupted;
        let pane = p.id;
        cancel(state, TaskKey::Scan(pane), fx);
    }
}

/// 숨은 탭의 이름 검색 결과를 낡은 것으로 표시한다 (돌아오면 [`resume_scan`] 이 다시 찾음).
fn expire_hidden_scans(state: &mut WindowState) {
    let hidden = state.tabs.slots.iter_mut().flatten();
    for scan in hidden.flat_map(|tab| tab.panes.iter_mut().filter_map(|p| p.scan.as_mut())) {
        scan.phase = ScanPhase::Interrupted;
    }
}

/// 탭으로 돌아온 pane: 끊긴 이름 검색을 처음부터 다시.
fn resume_scan(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    if state.panes[index]
        .scan
        .is_some_and(|scan| scan.phase == ScanPhase::Interrupted)
    {
        scan_names(state, index, fx);
    }
}

/// 이름 검색 중지: 찾은 것까지 남긴다.
fn stop_scan(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &mut state.panes[index];
    if let Some(scan) = p.scan.as_mut().filter(|s| s.phase == ScanPhase::Running) {
        scan.phase = ScanPhase::Stopped;
        let pane = p.id;
        cancel(state, TaskKey::Scan(pane), fx);
        fx.push(Effect::Results(pane, ResultsChange::Done { sort: true }));
    }
}

/// 이름 검색 묶음 도착.
fn scan_found(state: &mut WindowState, pane: PaneId, outcome: TaskOutcome, fx: &mut Vec<Effect>) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    let Some(scan) = p.scan.as_mut() else {
        return;
    };
    match outcome {
        TaskOutcome::Found { items, last, more } => {
            scan.found += items.len();
            if !items.is_empty() {
                fx.push(Effect::Results(pane, ResultsChange::Add(items)));
            }
            if !last {
                return;
            }
            scan.phase = if more {
                ScanPhase::Limited
            } else {
                ScanPhase::Complete
            };
        }
        TaskOutcome::Failed(error) if !error.is_cancelled() => {
            scan.phase = ScanPhase::Stopped;
            state.message(text_with(StrKey::SearchFailed, &[&error.summary()]));
        }
        _ => scan.phase = ScanPhase::Stopped,
    }
    let sort = state
        .pane(pane)
        .and_then(|p| p.scan)
        .is_some_and(|scan| scan.phase != ScanPhase::Limited);
    fx.push(Effect::Results(pane, ResultsChange::Done { sort }));
}

/// 기본 보기 이동 실패 (BR-N-12 · 13 · 48, BR-F-83): 기록 변화 없음. 지금 위치 다시 열기의 "없음" 오류 =
/// 사라진 위치 처리, 그 밖 = 안내.
fn navigation_failed(state: &mut WindowState, pane: PaneId, error: AppError, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    let p = &mut state.panes[index];
    p.nav.navigating = false;
    p.nav.pending_started = false;
    p.nav.select_after = None;
    let pending = p.nav.pending.take();
    if matches!(p.search, SearchState::Preparing { ready: Some(_), .. }) {
        p.search = p.search.without_preparation();
    }
    if error.is_cancelled() {
        return;
    }
    let reopening_current = pending.is_some_and(|q| q.target.same_place(&p.location));
    if error.kind == ErrorKind::NotFound && reopening_current {
        location_vanished(state, pane, fx);
    } else {
        state.message(text_with(StrKey::NavigationFailed, &[&error.summary()]));
    }
}

/// 이동 요청 (BR-F-80, BR-N-44 · 45): 진행 중인 `Pane` key 작업을 취소하고, 같은 위치면 생략 (이동 진행
/// 중이면 생략하지 않음, BR-F-83).
fn navigate_requested(
    state: &mut WindowState,
    pane: PaneId,
    location: Location,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    cancel_pane_task(state, index, fx);
    let p = &mut state.panes[index];
    p.nav.select_after = None;
    if p.already_at(&location) {
        return;
    }
    start_navigation(state, index, location, NavKind::Normal, fx);
}

/// 명령줄 경로 해석 제출 (BR-F-06 · 82). UI 스레드에서 해석하지 않는다.
fn open_path(state: &mut WindowState, pane: PaneId, text: &str, fx: &mut Vec<Effect>) {
    let text = clean(text);
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if text.is_empty() {
        return;
    }
    let p = &mut state.panes[index];
    p.search = p.search.without_preparation();
    let request = ResolveRequest {
        text: text.to_owned(),
        base: None,
    };
    let resolve = ResolveState {
        text: text.to_owned(),
        slow: false,
        purpose: ResolvePurpose::CommandLine,
    };
    begin_pane_task(state, index, resolve, TaskKind::ResolvePath(request), fx);
}

/// 주소창 Enter (business-logic-model 1절, BR-N-01 ~ 05 · 10).
fn address_submitted(state: &mut WindowState, pane: PaneId, input: &str, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    cancel(state, TaskKey::Complete(pane), fx);
    let p = &mut state.panes[index];
    let shown = p.address.edit_text(&p.location);
    p.address.completion = CompletionState::default();
    p.address.failed_text = None;
    p.address.mode = AddressMode::Display;
    if clean(input) == clean(&shown) {
        // BR-N-05: 편집 시작 때 보여 준 문자열 그대로 → 해석하지 않음. 이동 진행 중이면 마친 위치로 이동
        // (= 진행 중 이동 취소, BR-F-83).
        if p.nav.navigating {
            let here = p.location.clone();
            navigate_requested(state, pane, here, fx);
        }
        return;
    }
    let classified = classify(input);
    match classified.kind {
        InputKind::Empty => {}
        InputKind::OtherUri => {
            // 해석 · 실행 없이 거부 (설계 Q2-A).
            p.address.mode = AddressMode::Edit;
            p.address.failed_text = Some(input.to_owned());
            let text = classified.text.to_owned();
            state.push_notice(NoticeKind::PathNotFound { text });
        }
        _ => {
            p.search = p.search.without_preparation();
            let request = ResolveRequest {
                text: classified.text.to_owned(),
                base: Some(p.base_location()),
            };
            let resolve = ResolveState {
                text: classified.text.to_owned(),
                slow: false,
                purpose: ResolvePurpose::Address,
            };
            begin_pane_task(state, index, resolve, TaskKind::ResolvePath(request), fx);
        }
    }
}

/// 빠른 이동 Enter (FR-48): 고른 때의 pane 에서 경로 해석을 바로 시작한다. 같은 pane 의 뒤 요청은 이 작업을 대체하고,
/// 탭 전환 · pane 숨김은 취소하므로 늦은 결과가 다른 곳에 닿지 않는다.
fn jump_requested(state: &mut WindowState, pane: PaneId, path: String, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    cancel(state, TaskKey::Complete(pane), fx);
    let p = &mut state.panes[index];
    p.address.completion = CompletionState::default();
    p.address.failed_text = None;
    p.address.mode = AddressMode::Display;
    p.search = p.search.without_preparation();
    let request = ResolveRequest {
        text: path.clone(),
        base: None,
    };
    let resolve = ResolveState {
        text: path,
        slow: false,
        purpose: ResolvePurpose::Jump,
    };
    begin_pane_task(state, index, resolve, TaskKind::ResolvePath(request), fx);
}

/// 편집 중 입력 변경 (business-logic-model 3절, BR-N-09 · 62, LC-15): 로컬 상위만 열거, 같은 상위면 재사용.
fn address_edit_changed(state: &mut WindowState, pane: PaneId, input: &str, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    let p = &mut state.panes[index];
    p.address.mode = AddressMode::Edit;
    p.address.failed_text = None;
    let base = p.base_location();
    let base_text = p
        .address
        .description_for(&base)
        .map(|d| d.edit_text.clone());
    let scope = completion_scope(input, base_text.as_deref(), &state.drives, |name| {
        std::env::var(name).ok()
    });
    match scope {
        CompletionScope::Local { parent, tail } => {
            let completion = &mut state.panes[index].address.completion;
            completion.tail = tail;
            let same_parent = completion
                .parent_text
                .as_deref()
                .is_some_and(|known| fold_case(known) == fold_case(&parent));
            if same_parent {
                return;
            }
            completion.parent_text = Some(parent.clone());
            completion.entries.clear();
            completion.loading = true;
            let of = ListTarget::Path(ResolveRequest {
                text: parent,
                base: Some(base),
            });
            submit(
                state,
                TaskKey::Complete(pane),
                TaskKind::ListSubfolders {
                    of,
                    include_zip: true,
                },
                fx,
            );
        }
        CompletionScope::Off | CompletionScope::UnknownDrive(_) => {
            state.panes[index].address.completion = CompletionState::default();
            cancel(state, TaskKey::Complete(pane), fx);
            // 모르는 드라이브 문자: 드라이브 종류 표 갱신 (진행 중이면 묶어서 1회, LC-22).
            if matches!(scope, CompletionScope::UnknownDrive(_))
                && !state.tasks.is_running(&TaskKey::DriveKinds)
            {
                submit(state, TaskKey::DriveKinds, TaskKind::DriveKinds, fx);
            }
        }
    }
}

/// 편집 종료 (BR-N-09 · 10): 완성 작업 취소 · 목록 초기화, 표시 모드.
fn address_edit_ended(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    p.address.mode = AddressMode::Display;
    p.address.failed_text = None;
    p.address.completion = CompletionState::default();
    cancel(state, TaskKey::Complete(pane), fx);
}

/// 구간 하위 폴더 메뉴 (BR-N-08): zip 제외 열거, 결과 전 "불러오는 중...".
fn crumb_menu_requested(state: &mut WindowState, pane: PaneId, index: usize, fx: &mut Vec<Effect>) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    let Some(crumb) = p
        .address
        .description_for(&p.location)
        .and_then(|d| d.crumbs.get(index))
        .cloned()
    else {
        return;
    };
    p.address.crumb_menu = Some(CrumbMenuState {
        index,
        entries: None,
        failed: false,
    });
    submit(
        state,
        TaskKey::CrumbMenu(pane),
        TaskKind::ListSubfolders {
            of: ListTarget::Location(crumb.location()),
            include_zip: false,
        },
        fx,
    );
}

/// 기록 안 이동 (business-logic-model 5절, BR-N-13): 위치 = 저장된 셸 항목으로 바로, 검색 = 같은 검색 다시
/// 실행. 기록은 도착 때 옮긴다.
fn history_jump(state: &mut WindowState, pane: PaneId, n: i32, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    let Some(entry) = state.panes[index].history.target(n).cloned() else {
        return;
    };
    cancel_pane_task(state, index, fx);
    state.panes[index].nav.select_after = None;
    match entry {
        HistoryEntry::Place(location) => {
            start_navigation(state, index, location, NavKind::History(n), fx);
        }
        HistoryEntry::Search(spec) => {
            let kind = NavKind::History(n);
            start_search(state, index, spec.clone(), spec.scope, kind, fx);
        }
    }
}

/// 검색 결과 위치 만들기 시작 (BR-N-32): 필터 해제, `Preparing`, `Pane` key 작업.
fn start_search(
    state: &mut WindowState,
    index: usize,
    spec: SearchSpec,
    return_to: Location,
    kind: NavKind,
    fx: &mut Vec<Effect>,
) {
    let p = &mut state.panes[index];
    if !p.filter.text.is_empty() {
        fx.push(Effect::ApplyFilter(p.id, String::new()));
    }
    p.filter = FilterState::default();
    let shown = p.search.shown();
    p.search = SearchState::Preparing {
        spec: spec.clone(),
        return_to,
        shown,
        ready: None,
    };
    let resolve = ResolveState {
        text: spec.query.clone(),
        slow: false,
        purpose: ResolvePurpose::Search(kind),
    };
    begin_pane_task(state, index, resolve, TaskKind::CreateSearch(spec), fx);
}

/// 검색창 Enter (business-logic-model 9절, BR-N-31): 범위 = 지금 위치 (검색 결과 화면이면 같은 범위).
fn search_submitted(state: &mut WindowState, pane: PaneId, input: &str, fx: &mut Vec<Effect>) {
    let query = input.trim();
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if query.is_empty() {
        return;
    }
    let p = &state.panes[index];
    let (scope, return_to) = match &p.search {
        SearchState::None => (p.location.clone(), p.location.clone()),
        SearchState::Preparing {
            spec, return_to, ..
        }
        | SearchState::Showing {
            spec, return_to, ..
        } => (spec.scope.clone(), return_to.clone()),
    };
    let spec = SearchSpec {
        query: query.to_owned(),
        scope,
    };
    state.panes[index].nav.select_after = None;
    start_search(state, index, spec, return_to, NavKind::Normal, fx);
}

/// 검색 닫기 (BR-N-34, AC-11-3): 준비 중 = 작업 취소 (위치 그대로), 결과 화면 = 검색을 시작한 폴더로
/// (바로 이전 기록이면 뒤로 가기와 같게).
fn search_closed(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    match &state.panes[index].search {
        SearchState::None => {}
        SearchState::Preparing { .. } => cancel_pane_task(state, index, fx),
        SearchState::Showing { return_to, .. } => {
            let return_to = return_to.clone();
            let back_is_origin = matches!(
                state.panes[index].history.back().next_back(),
                Some(HistoryEntry::Place(last)) if last.same_place(&return_to)
            );
            if back_is_origin {
                history_jump(state, pane, -1, fx);
            } else {
                navigate_requested(state, pane, return_to, fx);
            }
        }
    }
}

/// 중지 (BR-N-46, AC-30-2): `Pane` key 작업 취소 + 기본 보기 이동 진행 중이면 마친 위치로 이동 (= 취소).
fn stop_loading(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    cancel_pane_task(state, index, fx);
    stop_scan(state, index, fx);
    let p = &mut state.panes[index];
    p.nav.select_after = None;
    if p.column.is_some() {
        columns::stop(state, index, fx);
        return;
    }
    if p.nav.navigating {
        let here = p.location.clone();
        start_navigation(state, index, here, NavKind::Normal, fx);
    }
}

/// 보기 모드 변경 (BR-N-18 · 22, U4 BR-C-16 ~ 18 · 52): 칼럼뷰로 = 열 모델 만들기 (검색 결과 화면이면 값만
/// 바꾸고 검색이 끝날 때 만듦), 칼럼뷰에서 = 열 모델 버림 + 기본 보기 보이기 · 이동 · 선택 후 보기 적용.
/// 이미 칼럼뷰면 변화 없음.
fn set_view_mode(state: &mut WindowState, pane: PaneId, mode: ViewMode, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    let p = &mut state.panes[index];
    if mode == ViewMode::Column {
        if p.view.mode == ViewMode::Column && (p.column.is_some() || p.search.is_showing()) {
            return;
        }
        p.view.mode = ViewMode::Column;
        if p.search.is_showing() {
            fx.push(Effect::ApplyView(pane, p.view.clone()));
        } else {
            columns::enter(state, index, fx);
        }
        return;
    }
    p.view.mode = mode;
    let was_column = p.column.is_some();
    if was_column {
        columns::leave(state, index, fx);
    }
    let p = &state.panes[index];
    fx.push(Effect::ApplyView(pane, p.view.clone()));
    if was_column && !p.filter.text.is_empty() {
        fx.push(Effect::ApplyFilter(pane, p.filter.text.clone()));
    }
}

/// 보기 모드 · 정렬 · 그룹 변경 (BR-N-18 · 22): pane 값 갱신 + 지금 보기에 적용.
fn update_view(
    state: &mut WindowState,
    pane: PaneId,
    fx: &mut Vec<Effect>,
    change: impl FnOnce(&mut ViewState),
) {
    if let Some(p) = state.pane_mut(pane) {
        change(&mut p.view);
        fx.push(Effect::ApplyView(pane, p.view.clone()));
    }
}

/// 고른 정렬을 새 창 · 재시작 뒤에도 쓰게 바로 저장. 검색 결과에서 고른 정렬은 그 결과에만 쓴다.
fn remember_sort(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(sort) = state
        .pane(pane)
        .filter(|p| p.search.shown().is_none())
        .map(|p| p.view.sort.clone())
    else {
        return;
    };
    if state.settings.last.sort != sort {
        state.settings.last.sort = sort;
        fx.push(Effect::WriteSettings(state.settings.to_toml()));
    }
}

/// 이름 필터 (BR-N-27 ~ 29 · 35): 검색 중이면 무시, 같은 필터면 무시.
fn filter_changed(state: &mut WindowState, pane: PaneId, input: &str, fx: &mut Vec<Effect>) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    if p.search != SearchState::None {
        return;
    }
    let text = input.trim();
    if p.filter.text == text {
        return;
    }
    p.filter = FilterState {
        text: text.to_owned(),
        set: None,
    };
    if p.column.is_some() {
        // 칼럼뷰: 활성 열 항목에만 바로 적용 (작업 없음, BR-C-53).
        cancel(state, TaskKey::Filter(pane), fx);
        if let Some(index) = state.pane_index(pane) {
            columns::filter_applied(state, index, fx);
        }
        return;
    }
    if text.is_empty() {
        cancel(state, TaskKey::Filter(pane), fx);
        fx.push(Effect::ApplyFilter(pane, String::new()));
        return;
    }
    // LC-16 (N26 실측으로 활성): 통과 집합을 작업 스레드에서 계산하고, 도착하면 적용 (그동안 이전 결과 유지).
    let location = p.location.clone();
    submit(
        state,
        TaskKey::Filter(pane),
        TaskKind::FilterNames {
            location,
            text: text.to_owned(),
        },
        fx,
    );
}

/// 필터 통과 집합 도착 (조건부 대안 LC-16): 지금 필터 것이면 보관하고 다시 적용.
fn filter_set_ready(state: &mut WindowState, pane: PaneId, set: FilterSet, fx: &mut Vec<Effect>) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    if set.text.is_empty() || set.text != p.filter.text {
        return;
    }
    let text = set.text.clone();
    p.filter.set = Some(set);
    fx.push(Effect::ApplyFilter(pane, text));
}

/// 탭으로 돌아온 pane: 통과 집합을 기다리다 떠난 필터를 다시 계산한다 (떠날 때 그 작업은 취소됨).
fn resume_filter(state: &mut WindowState, index: usize, fx: &mut Vec<Effect>) {
    let p = &state.panes[index];
    if p.filter.text.is_empty() || p.filter.set.is_some() || p.column.is_some() {
        return;
    }
    let (pane, location, text) = (p.id, p.location.clone(), p.filter.text.clone());
    let kind = TaskKind::FilterNames { location, text };
    submit(state, TaskKey::Filter(pane), kind, fx);
}

/// 사라진 위치 (business-logic-model 13절, BR-N-48): 안내 + 존재하는 가장 가까운 상위 찾기.
fn location_vanished(state: &mut WindowState, pane: PaneId, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    let p = &mut state.panes[index];
    p.search = p.search.without_preparation();
    let location = p.location.clone();
    let name = location.display_name().to_owned();
    state.push_notice(NoticeKind::LocationGone { name: name.clone() });
    let resolve = ResolveState {
        text: name,
        slow: false,
        purpose: ResolvePurpose::Ancestor,
    };
    begin_pane_task(
        state,
        index,
        resolve,
        TaskKind::FindExistingAncestor(location),
        fx,
    );
}

fn task_slow(state: &mut WindowState, key: TaskKey, generation: Generation) {
    if !state.tasks.is_slow(&key, generation) {
        return;
    }
    match key {
        TaskKey::Pane(pane) => {
            if let Some(resolve) = state.pane_mut(pane).and_then(|p| p.nav.resolving.as_mut()) {
                resolve.slow = true;
            }
        }
        TaskKey::Column(pane, id) => {
            if let Some(model) = state.pane_mut(pane).and_then(|p| p.column.as_mut())
                && let Some(column) = model.columns.iter_mut().find(|c| c.id == id)
                && column.generation == generation
                && let ColumnLoad::Loading { slow } = &mut column.load
            {
                *slow = true;
            }
        }
        _ => {}
    }
}

fn task_finished(
    state: &mut WindowState,
    key: TaskKey,
    generation: Generation,
    outcome: TaskOutcome,
    fx: &mut Vec<Effect>,
) {
    // BR-F-33: 최신 세대가 아니면 조용히 버림.
    if state.tasks.accept(&key, generation, outcome.is_final()) == Acceptance::Stale {
        return;
    }
    match key {
        TaskKey::Pane(pane) => pane_task_finished(state, pane, outcome, fx),
        TaskKey::Describe(pane) => {
            if let (Some(p), TaskOutcome::Described(description, caps)) =
                (state.pane_mut(pane), outcome)
            {
                // 같은 key 의 이전 결과는 세대 판정으로 버려지므로 이 결과 = 지금 위치 것 (BR-N-06, U3 BR-O-10).
                p.address.described = Some((p.location.clone(), description));
                p.caps = Some((p.location.clone(), caps));
            }
        }
        TaskKey::Complete(pane) => {
            if let Some(p) = state.pane_mut(pane) {
                let completion = &mut p.address.completion;
                completion.loading = false;
                if let TaskOutcome::Subfolders(items) = outcome {
                    completion.entries = items;
                }
            }
        }
        TaskKey::CrumbMenu(pane) => crumb_menu_finished(state, pane, outcome),
        TaskKey::DriveKinds => {
            if let TaskOutcome::DriveKinds(drives) = outcome {
                state.drives = drives;
            }
        }
        TaskKey::Filter(pane) => match outcome {
            TaskOutcome::FilterSet(set) => filter_set_ready(state, pane, set, fx),
            // 열거 실패 (가상 폴더 등): 집합 없이 보기 콜백이 직접 판정하게 바로 적용.
            TaskOutcome::Failed(_) => {
                if let Some(p) = state.pane(pane)
                    && !p.filter.text.is_empty()
                    && p.filter.set.is_none()
                    && p.search == SearchState::None
                {
                    fx.push(Effect::ApplyFilter(pane, p.filter.text.clone()));
                }
            }
            _ => {}
        },
        TaskKey::Scan(pane) => scan_found(state, pane, outcome, fx),
        TaskKey::Column(pane, id) => {
            if state.pane(pane).is_some_and(|p| p.column.is_some()) {
                columns::batch(state, pane, id, generation, outcome, fx);
            }
        }
        TaskKey::Icons(pane) => icons_finished(state, pane, outcome),
        TaskKey::Verify(id) => verify_finished(state, id, outcome, fx),
        TaskKey::Op(_) => file_op_finished(state, key, outcome, fx),
        TaskKey::Graphics => {
            state.graphics = if outcome == TaskOutcome::Done {
                GraphicsStatus::Ready
            } else {
                GraphicsStatus::Failed
            };
        }
        TaskKey::PreviewInfo(pane) => side::info_finished(state, pane, outcome),
        TaskKey::Details => side::details_finished(state, outcome),
        // 기본 동사 실행: 실패 안내는 Windows 가 이미 보임 (BR-C-29), 로그는 화면 계층.
        TaskKey::Open(_) => {}
    }
}

/// `Pane` key 작업 결과 (business-logic-model 1 · 9 · 13절): 목적에 맞는 결과만 반영.
fn pane_task_finished(
    state: &mut WindowState,
    pane: PaneId,
    outcome: TaskOutcome,
    fx: &mut Vec<Effect>,
) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if !outcome.is_final() {
        return;
    }
    let Some(resolve) = state.panes[index].nav.resolving.take() else {
        return;
    };
    match (resolve.purpose, outcome) {
        (ResolvePurpose::Address | ResolvePurpose::CommandLine, TaskOutcome::Resolved(target)) => {
            resolved(state, index, target, fx)
        }
        (ResolvePurpose::Jump, TaskOutcome::Resolved(target)) => match target {
            ResolvedTarget::Folder(_) => resolved(state, index, target, fx),
            // 폴더였던 자리에 파일이 있음.
            ResolvedTarget::File { .. } => fx.push(Effect::JumpFailed(resolve.text)),
        },
        (ResolvePurpose::Search(kind), TaskOutcome::SearchReady { location, source }) => {
            search_ready(state, index, location, source, kind, fx);
        }
        (ResolvePurpose::Ancestor, TaskOutcome::Ancestor(location)) => {
            navigate_requested(state, pane, location, fx);
        }
        (purpose, TaskOutcome::Failed(error)) if !error.is_cancelled() => {
            pane_task_failed(state, index, purpose, &resolve.text, &error, fx);
        }
        (ResolvePurpose::Search(_), _) => {
            let p = &mut state.panes[index];
            p.search = p.search.without_preparation();
        }
        _ => {}
    }
}

/// 경로 해석 결과 (BR-N-04): 폴더 = 이동, 파일 = 상위로 이동 + 도착 뒤 선택 (이미 그 폴더면 선택만).
fn resolved(state: &mut WindowState, index: usize, target: ResolvedTarget, fx: &mut Vec<Effect>) {
    let pane = state.panes[index].id;
    match target {
        ResolvedTarget::Folder(location) => {
            if !state.panes[index].already_at(&location) {
                start_navigation(state, index, location, NavKind::Normal, fx);
            }
        }
        ResolvedTarget::File { parent, item } => {
            if state.panes[index].column.is_some() {
                // 칼럼뷰: 상위 열로 바깥 이동 + 그 열에서 선택 (같은 폴더면 선택만, BR-C-11).
                state.panes[index].nav.select_after = Some(item);
                start_navigation(state, index, parent, NavKind::Normal, fx);
            } else if state.panes[index].already_at(&parent) {
                fx.push(Effect::SelectItem(pane, item));
            } else {
                state.panes[index].nav.select_after = Some(item);
                start_navigation(state, index, parent, NavKind::Normal, fx);
            }
        }
    }
}

/// 검색 결과 위치 준비 완료 (BR-N-32 · 33): 그 위치로 이동, 느린 검색이면 안내 (검색은 진행).
fn search_ready(
    state: &mut WindowState,
    index: usize,
    location: Location,
    source: SearchSource,
    kind: NavKind,
    fx: &mut Vec<Effect>,
) {
    let p = &mut state.panes[index];
    let SearchState::Preparing { spec, ready, .. } = &mut p.search else {
        return;
    };
    *ready = Some((location.clone(), source));
    let scope_name = spec.scope.display_name().to_owned();
    // 칼럼뷰: 검색 결과 동안 기본 보기 (자세히) 로 보임 (BR-C-52).
    columns::hide_for_search(state, index, fx);
    start_navigation(state, index, location, kind, fx);
    if source == SearchSource::Unindexed {
        state.push_notice(NoticeKind::NotIndexed { scope_name });
    }
}

/// `Pane` key 작업 실패 (취소 제외): 주소 = 경로 없음 배너 + 편집 유지 (AC-01-3), 명령줄 = U1 안내,
/// 검색 = 안내, 상위 찾기 = 내 PC 로.
fn pane_task_failed(
    state: &mut WindowState,
    index: usize,
    purpose: ResolvePurpose,
    input: &str,
    error: &AppError,
    fx: &mut Vec<Effect>,
) {
    let pane = state.panes[index].id;
    match purpose {
        ResolvePurpose::Address => {
            let address = &mut state.panes[index].address;
            address.mode = AddressMode::Edit;
            address.failed_text = Some(input.to_owned());
            state.push_notice(NoticeKind::PathNotFound {
                text: input.to_owned(),
            });
        }
        ResolvePurpose::CommandLine => {
            state.message(text_with(
                StrKey::OpenPathFailed,
                &[input, &error.kind.label()],
            ));
        }
        ResolvePurpose::Search(_) => {
            let p = &mut state.panes[index];
            p.search = p.search.without_preparation();
            state.message(text_with(StrKey::SearchFailed, &[&error.summary()]));
        }
        ResolvePurpose::Ancestor => navigate_requested(state, pane, Location::ThisPc, fx),
        ResolvePurpose::Jump => fx.push(Effect::JumpFailed(input.to_owned())),
    }
}

/// 구간 하위 폴더 메뉴 결과 (BR-N-08): 이름순 (`fold_case`), 실패 = "폴더를 열 수 없습니다".
fn crumb_menu_finished(state: &mut WindowState, pane: PaneId, outcome: TaskOutcome) {
    let Some(menu) = state
        .pane_mut(pane)
        .and_then(|p| p.address.crumb_menu.as_mut())
    else {
        return;
    };
    match outcome {
        TaskOutcome::Subfolders(mut items) => {
            items.sort_by_cached_key(|item| (fold_case(&item.name), item.name.clone()));
            menu.entries = Some(items);
        }
        TaskOutcome::Failed(error) if !error.is_cancelled() => {
            menu.entries = Some(Vec::new());
            menu.failed = true;
        }
        _ => {}
    }
}

/// 아이콘 요청 종료 (완료 · 실패 · 취소) → 대기 목록 정리 (BR-F-72, 리뷰 M4).
/// 완료 = 찾은 항목은 인덱스, 못 찾은 항목은 기본 아이콘. 실패 = 모두 기본 아이콘.
/// 취소 = 표시 없이 정리 (보이면 다음 `IconsNeeded` 에서 다시 요청).
fn icons_finished(state: &mut WindowState, pane: PaneId, outcome: TaskOutcome) {
    let Some(p) = state.pane_mut(pane) else {
        return;
    };
    let column = &mut p.icons;
    let pending = mem::take(&mut column.icons_pending);
    if column.icon_lookups.len() + pending.len() > ICON_LOOKUP_LIMIT {
        column.icon_lookups.clear();
    }
    match outcome {
        TaskOutcome::Icons(found) => {
            let found: HashMap<ItemId, i32> = found.into_iter().collect();
            for id in pending {
                let icon = found.get(&id).copied();
                column.icon_lookups.insert(id, icon);
            }
        }
        TaskOutcome::Failed(_) => {
            for id in pending {
                column.icon_lookups.insert(id, None);
            }
        }
        _ => {}
    }
}

/// 보이는 행의 아이콘 요청 (BR-F-72, 리뷰 M4). 요청 = 보이는 행 중 아이콘을 아직 모르는 항목 전체
/// (진행 중 요청에 든 항목 포함) → 새 요청이 이전 요청을 대체해도 빠지는 항목이 없다. 모두 진행 중
/// 요청에 들어 있으면 다시 제출하지 않는다. 칼럼뷰 pane 만 (기본 보기는 셸이 아이콘을 그림).
fn icons_needed(state: &mut WindowState, pane: PaneId, ids: Vec<ItemId>, fx: &mut Vec<Effect>) {
    let Some(index) = state.pane_index(pane) else {
        return;
    };
    if state.panes[index].column.is_none() {
        return;
    }
    let column = &state.panes[index].icons;
    let mut seen = HashSet::new();
    let wanted: Vec<ItemId> = ids
        .into_iter()
        .filter(|id| !column.icon_lookups.contains_key(id) && seen.insert(id.clone()))
        .collect();
    if wanted.iter().all(|id| column.icons_pending.contains(id)) {
        return;
    }
    state.panes[index].icons.icons_pending = wanted.iter().cloned().collect();
    submit(state, TaskKey::Icons(pane), TaskKind::Icons(wanted), fx);
}

/// 검증 결과 (BR-F-75, 리뷰 M5): `Verify(TvId)` 세대로 받아 버려지지 않는다.
fn verify_finished(state: &mut WindowState, id: TvId, outcome: TaskOutcome, fx: &mut Vec<Effect>) {
    match outcome {
        TaskOutcome::Verified(result) => {
            state.push_notice(NoticeKind::VerificationDone {
                id: result.id,
                outcome: result.outcome,
            });
            fx.push(Effect::WriteVerificationReport(vec![result]));
        }
        TaskOutcome::Failed(error) if !error.is_cancelled() => {
            state.message(text_with(
                StrKey::VerificationFailed,
                &[id.code(), &error.summary()],
            ));
        }
        _ => {}
    }
}

/// 파일 조작 결과 (흐름 1 · 3 · 5 · 9, BR-O-35 · 36, BR-F-50 ~ 52, 리뷰 H7): 진행 중 조작에서 빼고, 휴지통 =
/// 되돌릴 기록, 그 밖 완료 = 출처 pane 이 대상 폴더를 보고 있으면 결과 항목 선택 (새 폴더는 이름 편집까지),
/// 시작 전 실패 ([`is_not_started`]) 만 배너, 그 밖 실패 · 취소 · 일부 중단은 안내 없음 (로그는 화면 계층).
/// 닫는 중이면 닫기 판정. 휴지통 복원 (debug, BR-O-23) 은 U1 안내 그대로.
fn file_op_finished(
    state: &mut WindowState,
    key: TaskKey,
    outcome: TaskOutcome,
    fx: &mut Vec<Effect>,
) {
    let before = OpsPhase::of(&state.ops);
    state.ops.winder.remove(&key);
    let record = state.op_records.remove(&key);
    if state.recycle.restoring == Some(key) {
        state.recycle.restoring = None;
        match outcome {
            TaskOutcome::Restored(report) => {
                // 복원 중 새 삭제가 끝났으면 새 기록을 유지한다.
                if state.recycle.last.as_ref() == Some(&report.record) {
                    state.recycle.last = report.remaining();
                }
                state.message(report.message());
            }
            TaskOutcome::Failed(error) if !error.is_cancelled() => {
                state.message(text_with(StrKey::RestoreFailed, &[&error.summary()]));
            }
            _ => {}
        }
    } else {
        state.recycle.deleting.retain(|k| *k != key);
        match outcome {
            TaskOutcome::Completed(CompletedOp::Recycled(recycled)) if !recycled.is_empty() => {
                state.recycle.last = Some(recycled);
            }
            TaskOutcome::Completed(CompletedOp::Done { kind, created, .. }) => {
                if let Some(record) = record {
                    select_created(state, &record, &kind, created, fx);
                }
            }
            TaskOutcome::Failed(error) if is_not_started(&error) => {
                state.push_notice(NoticeKind::OpNotStarted {
                    summary: error.summary(),
                });
            }
            _ => {}
        }
    }
    after_ops_change(state, before, fx);
}

/// 조작 뒤 선택 (BR-O-36, 속성 P-05): 결과 항목이 있고 요청한 탭의 출처 pane 이 이동 중이 아니며 조작 대상 폴더를
/// 보고 있을 때만 결과 항목 선택 (첫 항목 보이게). 새 폴더는 이어서 이름 편집 (BR-O-17, 출처 화면 방식). 닫는 중
/// (창 숨김) 에는 하지 않음. U4 칼럼뷰 pane = 활성 열 선택에도 바로 반영 (BR-C-42, 항목이 아직 열에 없으면
/// 감시 다시 열거가 가져올 때까지 선택으로 보관).
fn select_created(
    state: &mut WindowState,
    record: &OpRecord,
    kind: &FileOpKind,
    created: Vec<ItemId>,
    fx: &mut Vec<Effect>,
) {
    let pane = record.origin.pane;
    let (Some(folder), Some(first)) = (&record.folder, created.first().cloned()) else {
        return;
    };
    if state.close == CloseState::Closing
        || state.tabs.key != record.tab
        || !state.pane(pane).is_some_and(|p| p.already_at(folder))
    {
        return;
    }
    if let Some(index) = state.pane_index(pane) {
        columns::select_items(state, index, &created, fx);
    }
    fx.push(Effect::SelectItems(pane, created));
    if *kind == FileOpKind::NewFolder {
        fx.push(Effect::BeginRename(pane, record.origin.surface, first));
    }
}

/// 실행 단축키 켜기 · 끄기 결과 → 상태 저장 + 안내 (BR-F-41 · 42 · 44).
/// 설정 창 [저장] (BR-G-52): 실행 단축키가 바뀌었으면 U1 절차 (BR-G-28).
fn settings_saved(state: &mut WindowState, settings: Settings, fx: &mut Vec<Effect>) {
    let launch_changed = settings.launch != state.settings.launch;
    let win_e_changed = settings.general.win_e != state.settings.general.win_e;
    let mut settings = settings;
    // `last` 는 설정 창에서 바꾸지 않는다 (BR-G-15): 설정 창 사본의 값 대신 지금 값을 유지.
    settings.last = state.settings.last.clone();
    state.settings = settings;
    fx.push(Effect::UseKeymap);
    fx.push(Effect::WriteSettings(state.settings.to_toml()));
    fx.push(Effect::BroadcastSettingsChanged);
    if launch_changed {
        let launch = &state.settings.launch;
        fx.push(Effect::ApplyHotkey(launch.enabled.then_some(launch.combo)));
    }
    if win_e_changed {
        fx.push(Effect::ApplyWinE(state.settings.general.win_e));
    }
}

/// 배너 동작 단추 (BR-G-34).
fn notice_action(state: &mut WindowState, id: NoticeId, fx: &mut Vec<Effect>) {
    if let Some((_, NoticeKind::UpdateReady { .. })) = state.notices.iter().find(|(n, _)| *n == id)
    {
        state.remove_notice(id);
        let target = state
            .active_pane()
            .map(|p| p.search.shown_scope().unwrap_or_else(|| p.location.clone()));
        fx.push(Effect::RestartForUpdate(target, state.layout));
        return;
    }
    if let Some((_, NoticeKind::RestoreOffer { .. })) = state.notices.iter().find(|(n, _)| *n == id)
        && let Some(NoticeKind::RestoreOffer { files }) = state.remove_notice(id)
    {
        fx.push(Effect::RestoreSessions(files));
    }
}

fn hotkey_toggled(state: &mut WindowState, result: Result<HotkeyStatus, AppError>) {
    let status = match result {
        Ok(status) => status,
        Err(error) => {
            if !error.is_cancelled() {
                state.message(text_with(StrKey::HotkeyChangeFailed, &[&error.summary()]));
            }
            return;
        }
    };
    let message = match &status {
        HotkeyStatus::Ok => {
            state.remove_path_mismatch_notice();
            text(StrKey::HotkeyEnabled).to_owned()
        }
        HotkeyStatus::Off => text(StrKey::HotkeyDisabled).to_owned(),
        HotkeyStatus::HotkeyTaken { combo } => {
            text_with(StrKey::HotkeyTakenNotice, &[&combo.to_string()])
        }
        HotkeyStatus::ChangedByOther { value } => {
            text_with(StrKey::HotkeyChangedByOtherNotice, &[value])
        }
        other => other.label(),
    };
    state.hotkey = Some(status);
    state.message(message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::ResolvedTarget;
    use crate::recycle::{ItemRestore, RecycledItem, RestoreReport};

    const P0: PaneId = PaneId(0);

    fn new_state() -> WindowState {
        WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
    }

    fn id(n: u8) -> ItemId {
        ItemId::new(vec![n])
    }

    fn submitted(fx: &[Effect]) -> Vec<&TaskSpec> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::SubmitTask(spec) => Some(spec),
                _ => None,
            })
            .collect()
    }

    fn messages(state: &WindowState) -> Vec<String> {
        state.notices.iter().map(|(_, k)| k.text()).collect()
    }

    /// 칼럼뷰 pane (열 0 열거 제출됨).
    fn column_state() -> WindowState {
        let mut state = new_state();
        reduce(
            &mut state,
            Command::SetViewMode(P0, crate::view::ViewMode::Column),
        );
        assert!(state.panes[0].column.is_some());
        state
    }

    #[test]
    fn icon_requests_never_drop_items_of_a_superseded_request() {
        let mut state = column_state();
        let fx = reduce(&mut state, Command::IconsNeeded(P0, vec![id(1), id(2)]));
        let first = submitted(&fx)[0].clone();
        assert_eq!(first.kind, TaskKind::Icons(vec![id(1), id(2)]));
        // 같은 항목이 다시 보이면 진행 중 요청이 덮으므로 새로 내지 않음.
        assert!(reduce(&mut state, Command::IconsNeeded(P0, vec![id(2), id(1)])).is_empty());
        // 스크롤: 진행 중이던 2 도 새 요청에 다시 담긴다.
        let fx = reduce(&mut state, Command::IconsNeeded(P0, vec![id(2), id(3)]));
        let second = submitted(&fx)[0].clone();
        assert_eq!(second.kind, TaskKind::Icons(vec![id(2), id(3)]));
        // 늦은 첫 요청 결과는 버림.
        let stale = TaskOutcome::Icons(vec![(id(1), 5), (id(2), 6)]);
        reduce(
            &mut state,
            Command::TaskFinished(first.key, first.generation, stale),
        );
        assert_eq!(state.panes[0].icons.pending_icon_count(), 2);
        let done = TaskOutcome::Icons(vec![(id(2), 6)]);
        reduce(
            &mut state,
            Command::TaskFinished(second.key, second.generation, done),
        );
        let column = &state.panes[0].icons;
        assert_eq!(column.pending_icon_count(), 0);
        let item = |n| Item {
            id: id(n),
            name: String::new(),
            is_folder: false,
            icon: None,
            file_name: None,
            size: None,
            modified: None,
            type_text: None,
            kind: crate::task::ItemKind::from_folder_flag(false),
        };
        assert_eq!(column.icon(&item(2)), IconState::Known(6));
        assert_eq!(column.icon(&item(3)), IconState::UseDefault);
        assert_eq!(column.icon(&item(1)), IconState::Unknown);
    }

    #[test]
    fn leaving_the_column_view_cancels_icons_and_clears_lookups() {
        let mut state = column_state();
        let fx = reduce(&mut state, Command::IconsNeeded(P0, vec![id(1)]));
        let request = submitted(&fx)[0].clone();
        reduce(
            &mut state,
            Command::TaskFinished(
                request.key,
                request.generation,
                TaskOutcome::Icons(vec![(id(1), 3)]),
            ),
        );
        reduce(&mut state, Command::IconsNeeded(P0, vec![id(2)]));
        let fx = reduce(
            &mut state,
            Command::SetViewMode(P0, crate::view::ViewMode::Details),
        );
        assert!(fx.contains(&Effect::CancelTask(TaskKey::Icons(P0))));
        assert_eq!(state.panes[0].icons, IconLookups::default());
        // 기본 보기 pane = 요청 없음.
        assert!(reduce(&mut state, Command::IconsNeeded(P0, vec![id(1)])).is_empty());
    }

    #[test]
    fn icon_lookups_are_bounded() {
        let mut state = column_state();
        let ids: Vec<ItemId> = (0..=ICON_LOOKUP_LIMIT as u32)
            .map(|n| ItemId::new(n.to_le_bytes().to_vec()))
            .collect();
        let fx = reduce(&mut state, Command::IconsNeeded(P0, ids[..10].to_vec()));
        let request = submitted(&fx)[0].clone();
        reduce(
            &mut state,
            Command::TaskFinished(request.key, request.generation, TaskOutcome::Icons(vec![])),
        );
        let fx = reduce(&mut state, Command::IconsNeeded(P0, ids.clone()));
        let request = submitted(&fx)[0].clone();
        reduce(
            &mut state,
            Command::TaskFinished(request.key, request.generation, TaskOutcome::Icons(vec![])),
        );
        let icons = &state.panes[0].icons;
        assert!(icons.lookup_count() <= ICON_LOOKUP_LIMIT);
        assert_eq!(icons.pending_icon_count(), 0);
    }

    #[test]
    fn deleting_again_while_a_delete_runs_keeps_both_results() {
        let mut state = new_state();
        let a = submitted(&reduce(&mut state, Command::RecycleRequested(vec![id(1)])))[0].clone();
        let b = submitted(&reduce(&mut state, Command::RecycleRequested(vec![id(2)])))[0].clone();
        assert_ne!(a.key, b.key);
        let record = |n: u8| RecycledRecord {
            items: vec![RecycledItem {
                original: id(n),
                original_path: format!(r"C:\t\{n}"),
                bin_item: None,
            }],
            started_at_ms: u64::from(n),
        };
        for (spec, n) in [(&a, 1), (&b, 2)] {
            let done = TaskOutcome::Completed(CompletedOp::Recycled(record(n)));
            reduce(
                &mut state,
                Command::TaskFinished(spec.key, spec.generation, done),
            );
            assert_eq!(state.recycle.last, Some(record(n)));
        }
        assert!(state.recycle.deleting.is_empty());
    }

    #[test]
    fn failed_restore_keeps_the_record_for_another_try() {
        let mut state = new_state();
        let record = RecycledRecord {
            items: vec![
                RecycledItem {
                    original: id(1),
                    original_path: r"C:\t\a".to_owned(),
                    bin_item: None,
                },
                RecycledItem {
                    original: id(2),
                    original_path: r"C:\t\b".to_owned(),
                    bin_item: None,
                },
            ],
            started_at_ms: 1,
        };
        state.recycle.last = Some(record.clone());
        let first = submitted(&reduce(&mut state, Command::UndoRecycle))[0].clone();
        assert!(reduce(&mut state, Command::UndoRecycle).is_empty());
        let failed = TaskOutcome::Failed(AppError::io("x"));
        reduce(
            &mut state,
            Command::TaskFinished(first.key, first.generation, failed),
        );
        assert_eq!(state.recycle.last, Some(record.clone()));
        let second = submitted(&reduce(&mut state, Command::UndoRecycle))[0].clone();
        let report = RestoreReport {
            record: record.clone(),
            results: vec![
                ItemRestore::Restored,
                ItemRestore::Failed("busy".to_owned()),
            ],
        };
        let outcome = TaskOutcome::Restored(report);
        reduce(
            &mut state,
            Command::TaskFinished(second.key, second.generation, outcome),
        );
        assert_eq!(state.recycle.last.as_ref().map(|r| r.items.len()), Some(1));
        assert!(messages(&state).contains(&"2개 중 1개를 복원했어요".to_owned()));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn verification_results_are_accepted() {
        let mut state = new_state();
        let spec = submitted(&reduce(&mut state, Command::RunVerification(TvId::Tv02)))[0].clone();
        assert_eq!(spec.key, TaskKey::Verify(TvId::Tv02));
        let mut result = VerificationResult::new(TvId::Tv02);
        result.outcome = Outcome::Pass;
        let outcome = TaskOutcome::Verified(result.clone());
        let fx = reduce(
            &mut state,
            Command::TaskFinished(spec.key, spec.generation, outcome),
        );
        assert_eq!(fx, vec![Effect::WriteVerificationReport(vec![result])]);
        assert!(matches!(
            state.notices[0].1,
            NoticeKind::VerificationDone {
                id: TvId::Tv02,
                outcome: Outcome::Pass
            }
        ));
    }

    #[test]
    fn path_resolution_runs_off_the_ui_thread_and_navigates_on_success() {
        let mut state = new_state();
        let fx = reduce(
            &mut state,
            Command::OpenPathRequested(P0, r" \\server\share ".to_owned()),
        );
        let spec = submitted(&fx)[0].clone();
        assert_eq!(spec.key, TaskKey::Pane(P0));
        assert_eq!(
            spec.kind,
            TaskKind::ResolvePath(ResolveRequest {
                text: r"\\server\share".to_owned(),
                base: None,
            })
        );
        reduce(&mut state, Command::TaskSlow(spec.key, spec.generation));
        assert!(
            state.panes[0]
                .nav
                .resolving
                .as_ref()
                .is_some_and(|r| r.slow)
        );
        let target = Location::Item {
            id: id(7),
            name: "share".to_owned(),
        };
        let resolved = TaskOutcome::Resolved(ResolvedTarget::Folder(target.clone()));
        let fx = reduce(
            &mut state,
            Command::TaskFinished(spec.key, spec.generation, resolved),
        );
        assert_eq!(fx, vec![Effect::Navigate(P0, target)]);
        assert!(state.panes[0].nav.resolving.is_none());

        let fx = reduce(
            &mut state,
            Command::OpenPathRequested(P0, "Z:\\x".to_owned()),
        );
        let spec = submitted(&fx)[0].clone();
        let failed = TaskOutcome::Failed(AppError::not_found("Z:\\x"));
        assert!(
            reduce(
                &mut state,
                Command::TaskFinished(spec.key, spec.generation, failed)
            )
            .is_empty()
        );
        assert_eq!(
            messages(&state),
            ["경로를 열지 못했어요: Z:\\x (찾을 수 없음)"]
        );
    }

    #[test]
    fn tree_selection_of_the_same_folder_is_skipped() {
        let mut state = new_state();
        assert!(reduce(&mut state, Command::NavigateRequested(P0, Location::ThisPc)).is_empty());
        let docs = Location::Item {
            id: id(3),
            name: "Docs".to_owned(),
        };
        let fx = reduce(&mut state, Command::NavigateRequested(P0, docs.clone()));
        assert_eq!(fx, vec![Effect::Navigate(P0, docs.clone())]);
        reduce(&mut state, Command::NavigationPending(P0));
        assert!(state.panes[0].nav.navigating);
        reduce(&mut state, Command::LocationChanged(P0, docs));
        assert!(!state.panes[0].nav.navigating);
    }

    #[test]
    fn dismissing_the_path_notice_saves_the_pair_once() {
        let mut state = new_state();
        let notice = NoticeKind::HotkeyPathMismatch {
            registered: r"D:\Old\winder.exe".to_owned(),
            current: r"C:\New\winder.exe".to_owned(),
        };
        reduce(&mut state, Command::HotkeyNotice(Some(notice.clone())));
        let old_id = state.notices[0].0;
        reduce(&mut state, Command::HotkeyNotice(Some(notice)));
        assert_eq!(state.notices.len(), 1);
        let new_id = state.notices[0].0;
        assert!(reduce(&mut state, Command::NoticeDismissed(old_id)).is_empty());
        let fx = reduce(&mut state, Command::NoticeDismissed(new_id));
        assert_eq!(
            fx,
            vec![Effect::SaveNoticeDismissal(NoticeDismissal {
                registered: r"D:\Old\winder.exe".to_owned(),
                current: r"C:\New\winder.exe".to_owned(),
            })]
        );
        assert!(state.notices.is_empty());
    }
}
