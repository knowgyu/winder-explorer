//! 칼럼뷰 열 모델 (C-04 ColumnModel, LC-34, U4 BR-C-01 ~ 33 · 48 · 50, domain-entities 1 · 4 · 6절).
//!
//! pane 이 칼럼뷰일 때만 `PaneModel.column = Some(ColumnModel)`. 열 상태 기계 자체는 `state::reduce` 가
//! 돌리고, 여기는 값 모양과 순수 판정 함수 (바깥 이동 `plan_navigation`, 입력 검색 `type_ahead`, 미리보기
//! 대상 `preview_target`, 이름 변경 반영 `rename_prefix`, 감시 집합 `column_watch_set`, 다시 열거 간격
//! `next_rescan_at`) 를 둔다.
//!
//! 너비 단위 = DIP 정수 (`u32`): 상태 · 명령 값이 `Eq` 를 유지하도록 (화면 계층이 픽셀 ↔ DIP 변환).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::fileop::FolderCaps;
use crate::path::fold_case;
use crate::state::WindowState;
use crate::task::{Generation, Item, ItemId, ItemKind, Location};
use crate::watch::renamed_location;

/// 새 열 기본 너비 (DIP, BR-C-24).
pub const DEFAULT_COLUMN_WIDTH: u32 = 220;
/// 폴더 열 상한 (미리보기 열 제외, FR-45). 넘으면 맨 왼쪽 열을 버리고 뿌리를 내린다.
pub const MAX_FOLDER_COLUMNS: usize = 4;
/// 미리보기 열 기본 너비 (DIP, BR-C-24).
pub const DEFAULT_PREVIEW_WIDTH: u32 = 320;
/// 열 너비 범위 (DIP, BR-C-24, 속성 P-09).
pub const COLUMN_WIDTH_RANGE: (u32, u32) = (120, 1200);
/// 미리보기 열 너비 범위 (DIP, BR-C-24, 속성 P-09).
pub const PREVIEW_WIDTH_RANGE: (u32, u32) = (200, 1200);
/// 입력 검색 이어 붙이기 시간 (BR-C-30).
pub const TYPE_AHEAD_WINDOW: Duration = Duration::from_secs(1);
/// 같은 열 다시 열거 최소 간격 (U4 NFR Q6-A, LC-36).
pub const RESCAN_MIN: Duration = Duration::from_millis(500);
/// 다시 열거 간격 = 직전 열거 시간 x 이 값 (U4 NFR Q6-A).
pub const RESCAN_FACTOR: u32 = 2;
/// 창당 열 감시 등록 상한 (U4 NFR Design Q5-A, LC-36).
pub const WATCH_LIMIT: usize = 64;
/// 맞춤 폭 측정 대상 = 이름 길이 상위 이 개수 (BR-C-25).
pub const FIT_WIDTH_SAMPLE: usize = 64;

/// pane 안 열 고유 번호 (열이 생길 때 증가, 재사용 없음, U4 NFR Design Q3-A). 작업 key =
/// `TaskKey::Column(PaneId, ColumnId)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnId(pub u64);

/// 열 불러오기 상태 (BR-C-23: 열 안 표시만, 배너 없음).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnLoad {
    /// 열거 중. `slow` = 300 ms 안에 첫 묶음 없음 (`TaskSlow`).
    Loading {
        /// 대기 표시 여부.
        slow: bool,
    },
    /// 열거 완료 (감시 다시 열거 중에도 `Ready` 유지 + 새 세대, LC-34).
    Ready,
    /// 열 수 없음 (오류 요약).
    Failed(String),
    /// 중지로 취소됨 (BR-C-54).
    Stopped,
}

/// 열 선택 (행 번호가 아닌 `ItemId`, 다시 열거 · 정렬 뒤에도 유지, BR-C-48).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnSelection {
    /// 선택 항목 (표시 순서).
    pub items: Vec<ItemId>,
    /// Shift 확장 기준.
    pub anchor: Option<ItemId>,
    /// 포커스 행.
    pub focus: Option<ItemId>,
}

/// 선택 방식 (BR-C-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectMode {
    /// 클릭 · 방향키.
    Replace,
    /// Ctrl+클릭.
    Toggle,
    /// Shift+클릭 · Shift+방향키.
    Extend,
}

/// 열 안 이동 키 (BR-C-28). 범위 확장 (Shift) 은 `Command::ColumnMove` 의 `extend`. 한 화면 행 수는 화면
/// 계층이 넘긴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnMove {
    /// 위.
    Up,
    /// 아래.
    Down,
    /// 처음.
    Home,
    /// 끝.
    End,
    /// 한 화면 위 (행 수).
    PageUp(usize),
    /// 한 화면 아래 (행 수).
    PageDown(usize),
    /// 왼쪽 (상위 열 · 첫 열이면 위로, BR-C-13).
    Left,
    /// 오른쪽 (선택한 폴더 · zip 열로 들어감).
    Right,
}

/// 너비 조절 대상 (BR-C-24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnRef {
    /// 열 번호 (0 = 뿌리).
    Index(usize),
    /// 미리보기 열.
    Preview,
}

/// 감시 다시 열거 상태 (열별, U4 NFR Q6-A, LC-36).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RescanState {
    /// 변경 알림을 받았지만 아직 다시 열거하지 않음 ("다시 열거 필요" 1개로 합침).
    pub pending: bool,
    /// 직전 열거가 끝난 시각.
    pub last_end: Option<Instant>,
    /// 직전 열거에 걸린 시간.
    pub last_duration: Duration,
}

/// 열 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// 열 고유 번호.
    pub id: ColumnId,
    /// 열 폴더.
    pub folder: Location,
    /// 항목 (BR-C-21 순서).
    pub items: Vec<Item>,
    /// 불러오기 상태.
    pub load: ColumnLoad,
    /// 선택.
    pub selection: ColumnSelection,
    /// 열 폴더 능력 (열거 마지막 묶음과 함께, BR-C-42). 모름 = `None`.
    pub caps: Option<FolderCaps>,
    /// 너비 (DIP).
    pub width: u32,
    /// 지금 열거 세대 (이 세대 묶음만 반영, BR-C-06).
    pub generation: Generation,
    /// 감시 등록이 풀린 열 (상한 초과, LC-36): 다시 보이면 1회 다시 열거 + 등록.
    pub stale: bool,
    /// 감시 다시 열거 상태.
    pub rescan: RescanState,
}

impl Column {
    /// 새 열 (`Loading`, 선택 없음, 세대 0 = 제출 전).
    pub fn new(id: ColumnId, folder: Location, width: u32) -> Self {
        Self {
            id,
            folder,
            items: Vec::new(),
            load: ColumnLoad::Loading { slow: false },
            selection: ColumnSelection::default(),
            caps: None,
            width,
            generation: 0,
            stale: false,
            rescan: RescanState::default(),
        }
    }
}

/// 입력 검색 상태 (BR-C-30).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeAhead {
    /// 누적 입력.
    pub text: String,
    /// 마지막 입력 시각.
    pub last_at: Option<Instant>,
}

/// 칼럼뷰 열 모델 (불변 조건 = BR-C-03, 속성 P-01). 직렬화 가능한 순수 값 (세션 저장은 U6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnModel {
    /// 뿌리 (`columns[0].folder`).
    pub root: Location,
    /// 열 (1개 이상).
    pub columns: Vec<Column>,
    /// 활성 열 (`0 <= active < columns.len()`, 현재 폴더 = 활성 열 폴더, BR-C-01).
    pub active: usize,
    /// 다음에 발급할 열 고유 번호.
    pub next_id: u64,
    /// 새 열 너비 (DIP, Shift+드래그로 바뀜).
    pub default_width: u32,
    /// 미리보기 열 너비 (DIP).
    pub preview_width: u32,
    /// 입력 검색 상태.
    pub type_ahead: TypeAhead,
}

impl ColumnModel {
    /// 뿌리 열 1개 (`ColumnId(0)`, `Loading`, 활성 0).
    pub fn new(root: Location) -> Self {
        Self {
            columns: vec![Column::new(ColumnId(0), root.clone(), DEFAULT_COLUMN_WIDTH)],
            root,
            active: 0,
            next_id: 1,
            default_width: DEFAULT_COLUMN_WIDTH,
            preview_width: DEFAULT_PREVIEW_WIDTH,
            type_ahead: TypeAhead::default(),
        }
    }

    /// 새 열 고유 번호 발급 (재사용 없음).
    pub fn issue_id(&mut self) -> ColumnId {
        let id = ColumnId(self.next_id);
        self.next_id += 1;
        id
    }

    /// 활성 열 (불변 조건이 깨졌으면 `None`).
    pub fn active_column(&self) -> Option<&Column> {
        self.columns.get(self.active)
    }

    /// 고유 번호로 열 찾기 (열 번호 · 열).
    pub fn find(&self, id: ColumnId) -> Option<(usize, &Column)> {
        self.columns.iter().enumerate().find(|(_, c)| c.id == id)
    }
}

/// 바깥 이동 판정 결과 (BR-C-12, 속성 P-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnNav {
    /// 보이는 열 j 를 활성으로 (열 그대로).
    Activate(usize),
    /// 뿌리 아래: 앞 `keep` 개 열 재사용 + 나머지 경로 폴더마다 열 (마지막 = 목적지).
    Rebuild {
        /// 유지할 열 수.
        keep: usize,
        /// 새로 만들 열 폴더 (순서대로).
        path: Vec<Location>,
    },
    /// 뿌리 밖: 목적지를 뿌리로 열 1개.
    Reroot(Location),
}

/// 바깥 이동 판정 (BR-C-12, 속성 P-05).
///
/// 1. `target` 이 지금 열 폴더 중 하나 (열 j) = `Activate(j)` (열 그대로)
/// 2. 뿌리가 `target` 의 앞부분 (구간 단위, `ItemId::prefixes`) = `Rebuild`: 뿌리 → `target` 경로 중 지금
///    열과 같은 앞부분 열은 유지 (`keep`), 나머지 경로 폴더마다 열 (`path`, 마지막 = `target`)
/// 3. 그 밖 = `Reroot(target)`
///
/// 앞부분 판정은 식별자 (PIDL) 로만 한다: `Location::ThisPc` · 모양이 틀린 식별자는 앞부분 관계를 알 수
/// 없어 `Reroot`. 새 경로 폴더의 이름 = 지금 열 항목에서 찾은 표시 이름 (모르면 빈 문자열), `target` 은
/// 받은 값 그대로.
pub fn plan_navigation(model: &ColumnModel, target: &Location) -> ColumnNav {
    if let Some(j) = model
        .columns
        .iter()
        .position(|c| c.folder.same_place(target))
    {
        return ColumnNav::Activate(j);
    }
    let (Some(root), Some(goal)) = (model.root.item_id(), target.item_id()) else {
        return ColumnNav::Reroot(target.clone());
    };
    let (Some(root_depth), Some(prefixes)) = (root.depth(), goal.prefixes()) else {
        return ColumnNav::Reroot(target.clone());
    };
    if !goal.starts_with(root) || prefixes.len() <= root_depth {
        return ColumnNav::Reroot(target.clone());
    }
    // 뿌리 아래 경로 (뿌리 제외, 마지막 = target).
    let below: Vec<ItemId> = prefixes.into_iter().skip(root_depth).collect();
    let matched = model
        .columns
        .iter()
        .skip(1)
        .zip(&below)
        .take_while(|(column, id)| column.folder.item_id() == Some(*id))
        .count();
    let keep = 1 + matched;
    let last = below.len() - 1;
    let path = below
        .iter()
        .enumerate()
        .skip(matched)
        .map(|(i, id)| {
            if i == last {
                target.clone()
            } else {
                Location::Item {
                    id: id.clone(),
                    name: known_name(model, id),
                }
            }
        })
        .collect();
    ColumnNav::Rebuild { keep, path }
}

/// 열 항목에서 찾은 표시 이름 (없으면 빈 문자열).
fn known_name(model: &ColumnModel, id: &ItemId) -> String {
    model
        .columns
        .iter()
        .flat_map(|c| c.items.iter())
        .find(|item| item.id == *id)
        .map(|item| item.name.clone())
        .unwrap_or_default()
}

/// 입력 검색 (BR-C-30, 속성 P-07): 활성 열 `column` 에서 입력 `ch` 를 반영한 결과 항목과 새 상태.
///
/// - 이전 입력 뒤 [`TYPE_AHEAD_WINDOW`] 안 (같으면 안) = 이어 붙임, 지나면 새로 시작
/// - 누적 입력이 같은 글자 n 개 (n >= 2) = 그 글자로 시작하는 항목 중 ((n - 1) mod 개수) 번째 (순환)
/// - 그 밖 = 표시 이름 (`fold_case`) 이 누적 입력으로 시작하는 첫 항목 (열 순서)
/// - 없으면 `None` (선택 변화 없음, 누적 입력은 유지). 제어 문자는 무시 (상태 그대로)
pub fn type_ahead(
    column: &Column,
    state: &TypeAhead,
    ch: char,
    now: Instant,
) -> (Option<ItemId>, TypeAhead) {
    if ch.is_control() {
        return (None, state.clone());
    }
    let continues = state
        .last_at
        .is_some_and(|at| now.saturating_duration_since(at) <= TYPE_AHEAD_WINDOW)
        && !state.text.is_empty();
    let mut text = if continues {
        state.text.clone()
    } else {
        String::new()
    };
    text.push(ch);
    let next = TypeAhead {
        text,
        last_at: Some(now),
    };
    let folded = fold_case(&next.text);
    let mut chars = folded.chars();
    let first = chars.next();
    let repeats = chars.clone().count();
    let found = match first {
        Some(c) if repeats > 0 && chars.all(|x| x == c) => {
            let single = c.to_string();
            let candidates: Vec<&Item> = column
                .items
                .iter()
                .filter(|item| fold_case(&item.name).starts_with(&single))
                .collect();
            (!candidates.is_empty()).then(|| candidates[repeats % candidates.len()].id.clone())
        }
        _ => column
            .items
            .iter()
            .find(|item| fold_case(&item.name).starts_with(&folded))
            .map(|item| item.id.clone()),
    };
    (found, next)
}

/// 미리보기 대상 (BR-C-33 · 37).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewTarget {
    /// 대상 없음 (미리보기 열 없음).
    None,
    /// 파일 · zip 1개.
    File(ItemId),
    /// 2개 이상: 개수 + 파일 합계 크기 (폴더 제외, 모르면 `None`).
    Many {
        /// 선택 개수.
        count: usize,
        /// 파일 합계 크기.
        file_bytes: Option<u64>,
    },
}

/// 마지막 열 선택의 미리보기 대상 (BR-C-33 · 37). 활성 열이 마지막이 아니어도 마지막 열 기준 (Finder).
///
/// - 선택 1개 = 그 항목이 열 항목에 있고 폴더가 아니면 (`File` · `Zip`) `File`, 폴더 · 아직 모르는 항목 = `None`
/// - 2개 이상 = `Many` (개수 + 폴더가 아닌 항목의 크기 합, 크기를 모르는 항목이 있으면 `None`)
/// - 선택 없음 = `None`
pub fn preview_target(model: &ColumnModel) -> PreviewTarget {
    let Some(last) = model.columns.last() else {
        return PreviewTarget::None;
    };
    match last.selection.items.as_slice() {
        [] => PreviewTarget::None,
        [only] => match last.items.iter().find(|item| item.id == *only) {
            Some(item) if item.kind != ItemKind::Folder => PreviewTarget::File(only.clone()),
            _ => PreviewTarget::None,
        },
        many => {
            // 항목을 한 번만 훑는다 (1만 항목 열 전체 선택도 UI 스레드 50 ms 안, BR-C-25 와 같은 기준).
            let chosen: HashSet<&ItemId> = many.iter().collect();
            let mut found = 0usize;
            let mut total = Some(0u64);
            for item in last.items.iter().filter(|item| chosen.contains(&item.id)) {
                found += 1;
                if item.kind != ItemKind::Folder {
                    total = total.zip(item.size).map(|(t, size)| t.saturating_add(size));
                }
            }
            PreviewTarget::Many {
                count: many.len(),
                file_bytes: total.filter(|_| found == chosen.len()),
            }
        }
    }
}

/// 열 폴더 · 항목 `ItemId` 의 앞부분 `from` 을 `to` 로 교체 (BR-C-50, 속성 P-08): 뿌리 · 열 폴더 · 열 항목 ·
/// 선택 (항목 · 기준 · 포커스) 중 `from` 으로 시작하는 식별자 (구간 단위, 자신 포함) 만 바꾸고 뒷부분은
/// 보존한다 (`watch::renamed_location`). 이름 · 그 밖 값은 그대로. `to` 로 이미 시작하는 식별자가 없으면
/// `to → from` 다시 적용 = 원래 값.
pub fn rename_prefix(model: &mut ColumnModel, from: &ItemId, to: &ItemId) {
    let swap = |id: &mut ItemId| {
        if let Some(renamed) = renamed_location(id, from, to) {
            *id = renamed;
        }
    };
    let swap_location = |location: &mut Location| {
        if let Location::Item { id, .. } = location {
            swap(id);
        }
    };
    swap_location(&mut model.root);
    for column in &mut model.columns {
        swap_location(&mut column.folder);
        column.items.iter_mut().for_each(|item| swap(&mut item.id));
        let selection = &mut column.selection;
        selection.items.iter_mut().for_each(swap);
        selection.anchor.iter_mut().for_each(swap);
        selection.focus.iter_mut().for_each(swap);
    }
}

/// 칼럼뷰 pane 들의 열 폴더 집합 (중복 제거, 처음 나온 순서, BR-C-48). 바뀌면 화면 계층이 감시 등록을
/// 맞춘다 (`Effect::WatchFolders`).
pub fn column_watch_set(state: &WindowState) -> Vec<Location> {
    let mut set: Vec<Location> = Vec::new();
    for column in state
        .panes
        .iter()
        .filter(|p| p.residency == crate::state::Residency::Live)
        .filter_map(|p| p.column.as_ref())
        .flat_map(|m| m.columns.iter())
    {
        if !set.iter().any(|f| f.same_place(&column.folder)) {
            set.push(column.folder.clone());
        }
    }
    set
}

/// 같은 열을 다시 열거할 수 있는 가장 이른 시각 (U4 NFR Q6-A): 직전 열거 끝 + max(500 ms, 직전 열거 x 2).
/// 직전 열거가 없거나 그 시각이 이미 지났으면 `now`.
pub fn next_rescan_at(last_end: Option<Instant>, last_duration: Duration, now: Instant) -> Instant {
    let Some(end) = last_end else {
        return now;
    };
    let gap = RESCAN_MIN.max(last_duration.saturating_mul(RESCAN_FACTOR));
    (end + gap).max(now)
}

/// 그래픽 장치 준비 상태 (창당 1개, BR-C-55, LC-37). 화면 계층의 실제 경로 (`GraphicsPath`) 는 ui 가 따로 둔다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GraphicsStatus {
    /// 아직 칼럼뷰가 필요하지 않음.
    #[default]
    NotStarted,
    /// 작업 스레드 준비 중 (`PrepareGraphics` 뒤).
    Preparing,
    /// 준비 완료 (`GraphicsReady(Ok)`).
    Ready,
    /// 준비 실패 (`GraphicsReady(Err)`) → 화면 계층 대체 경로.
    Failed,
}
