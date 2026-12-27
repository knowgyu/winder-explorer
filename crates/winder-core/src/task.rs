//! 작업 모델 · 세대 판정 · 보기 작업 큐 · 묶음 정책 · 막힘 판정 (C-16, LC-01 ~ LC-03,
//! BR-F-30 ~ BR-F-39, BR-F-75).
//!
//! 스레드 · COM · 취소 토큰은 `winder-shell` 의 TaskRunner 가 맡고, 여기는 판정 규칙만 둔다.
//!
//! - 보기 작업 (`Pane` · `Describe` · `Complete` · `CrumbMenu` · `DriveKinds` · `Filter` · `Column` ·
//!   `Icons` · `Verify` key): 같은 key 에 새로 제출하면 세대가 올라가고 이전 작업 결과는 버려진다
//!   (BR-F-32 · 33)
//! - 파일 조작 (`Op(n)` key): 제출마다 고유 key, 대체 · 폐기 없음 (BR-F-32, 리뷰 H7). U3 부터 조작마다
//!   전용 STA 스레드에서 동시 실행 (BR-F-38 변경 = U3 BR-O-33, LC-24)
//! - U4 (계획 Step C1 · C2): 칼럼뷰 열 key = `Column(PaneId, ColumnId)` (열 고유 번호, 왼쪽 열 추가에도
//!   진행 중 열거 유지, LC-34), 장치 준비 `Graphics`, 미리보기 정보 `PreviewInfo(PaneId)`, 세부 정보
//!   `Details` (보기 작업), 기본 동사 실행 `Open(n)` (제출마다 고유 key, 대체 없음, 작업 스레드 풀, BR-C-29)

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::time::Duration;

use crate::address::{Description, DriveKinds, ResolveRequest, ResolvedTarget};
use crate::column::ColumnId;
use crate::error::AppError;
use crate::fileop::{FileOpRequest, FolderCaps};
use crate::filter::FilterSet;
use crate::preview::{DetailsResult, DetailsTarget, PreviewInfo};
use crate::recycle::{CompletedOp, RecycledRecord, RestoreReport};
use crate::search::{SearchSource, SearchSpec};
use crate::strings::{StrKey, text};
use crate::verify::{TvId, VerificationResult};
use crate::view::SortSpec;

/// 첫 결과가 이 시간 안에 없으면 `TaskSlow` → 대기 표시 (NFR-06, BR-F-35 · 82 · 83).
pub const SLOW_THRESHOLD: Duration = Duration::from_millis(300);

/// `Low` 큐 한도 (LC-01, 설계 Q5-A). 넘으면 가장 오래된 것부터 버리고 결과 = `Cancelled`.
pub const LOW_QUEUE_LIMIT: usize = 512;

/// 한 작업에서 이 시간 넘게 돌아오지 않는 작업 스레드는 막힘 (BR-F-39, 리뷰 H3).
pub const WORKER_STUCK_AFTER: Duration = Duration::from_secs(10);

/// 막힌 스레드 대신 보충하는 스레드의 최대 수 (BR-F-39).
pub const WORKER_EXTRA_MAX: usize = 4;

/// pane 식별자 (0 ~ 3, U1 = pane 0 하나).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub u8);

/// 셸 항목의 불투명 식별자 = 절대 PIDL 바이트 (리뷰 M6). 가상 항목도 재파싱 없이 왕복한다.
///
/// PIDL 바이트 구조 (셸 호출 없이 해석, BR-N-07 · 15 · 42): `SHITEMID` 가 이어지고 끝 표시 (`cb` = 0,
/// 2바이트) 로 끝난다. `SHITEMID` 1개 = `cb` (u16 LE, 자기 자신 2바이트 포함, 2 이상) + 내용. 바탕 화면
/// (셸 최상위) = 구간 0개 = `[0, 0]`. 모양이 틀린 바이트 (잘린 길이 · 끝 표시 없음 · 끝 표시 뒤 남는
/// 바이트) 는 구간 해석 함수가 패닉 없이 거부한다 (`None`).
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(Vec<u8>);

/// PIDL 끝 표시 (`cb` = 0).
const PIDL_TERMINATOR: [u8; 2] = [0, 0];

impl ItemId {
    /// PIDL 바이트로 만든다.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// 바탕 화면 (셸 최상위, 구간 0개).
    pub fn desktop() -> Self {
        Self(PIDL_TERMINATOR.to_vec())
    }

    /// 구간 (`SHITEMID` 전체 바이트, `cb` 포함) 을 이어 붙여 만든다. 구간 모양이 틀리면 (`cb` 가 실제
    /// 길이와 다름 · 2 미만) `None`.
    pub fn from_segments<'a>(segments: impl IntoIterator<Item = &'a [u8]>) -> Option<Self> {
        let mut bytes = Vec::new();
        for segment in segments {
            if segment_len(segment, 0)? != segment.len() {
                return None;
            }
            bytes.extend_from_slice(segment);
        }
        bytes.extend_from_slice(&PIDL_TERMINATOR);
        Some(Self(bytes))
    }

    /// PIDL 바이트.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// PIDL 바이트로 돌려준다.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// 바이트 모양이 올바른지 (구간 해석이 성공하는지).
    pub fn is_well_formed(&self) -> bool {
        self.segments().is_some()
    }

    /// 바탕 화면 (구간 0개) 인지. 모양이 틀린 바이트면 `false`.
    pub fn is_desktop(&self) -> bool {
        self.0 == PIDL_TERMINATOR
    }

    /// 구간 (`SHITEMID` 단위, `cb` 포함 바이트) 목록. 바탕 화면 = 빈 목록. 모양이 틀리면 `None` (P-05).
    pub fn segments(&self) -> Option<Vec<&[u8]>> {
        let bytes = &self.0;
        let mut found = Vec::new();
        let mut offset = 0usize;
        loop {
            let len = segment_len(bytes, offset)?;
            if len == 0 {
                return (offset + PIDL_TERMINATOR.len() == bytes.len()).then_some(found);
            }
            found.push(&bytes[offset..offset + len]);
            offset += len;
        }
    }

    /// 구간 수 (= breadcrumb 구간 수, 바탕 화면 = 0). 모양이 틀리면 `None`.
    pub fn depth(&self) -> Option<usize> {
        self.segments().map(|s| s.len())
    }

    /// 앞부분 PIDL 목록: 구간 1개 ~ 전체 (바탕 화면 루트 제외, 마지막 = 자신, BR-N-07 · 42). 바탕 화면 =
    /// 빈 목록. 모양이 틀리면 `None`.
    pub fn prefixes(&self) -> Option<Vec<ItemId>> {
        let segments = self.segments()?;
        let mut body = Vec::with_capacity(self.0.len());
        let mut found = Vec::with_capacity(segments.len());
        for segment in segments {
            body.extend_from_slice(segment);
            let mut bytes = body.clone();
            bytes.extend_from_slice(&PIDL_TERMINATOR);
            found.push(ItemId(bytes));
        }
        Some(found)
    }

    /// 상위 (마지막 구간 제거, BR-N-15). 구간 1개 → 바탕 화면, 바탕 화면 · 모양이 틀린 바이트 → `None`.
    pub fn parent(&self) -> Option<ItemId> {
        let segments = self.segments()?;
        let (_, front) = segments.split_last()?;
        ItemId::from_segments(front.iter().copied())
    }

    /// 마지막 구간 바이트 (`cb` 포함). 바탕 화면 · 모양이 틀린 바이트 → `None`.
    pub fn last_segment(&self) -> Option<&[u8]> {
        self.segments()?.last().copied()
    }

    /// `prefix` 가 구간 단위로 이 PIDL 의 앞부분 (같으면 포함) 인지 (LC-19 알림 영향 판정). 둘 중 하나라도
    /// 모양이 틀리면 `false`.
    pub fn starts_with(&self, prefix: &ItemId) -> bool {
        // 둘 다 올바른 모양이면 끝 표시를 뺀 바이트의 앞부분 비교 = 구간 단위 비교 (앞에서부터 같은 `cb`
        // 를 따라가므로 경계가 어긋나지 않음).
        let (Some(body), Some(prefix_body)) = (self.body(), prefix.body()) else {
            return false;
        };
        body.starts_with(prefix_body)
    }

    /// 끝 표시를 뺀 바이트 (올바른 모양일 때만).
    fn body(&self) -> Option<&[u8]> {
        self.is_well_formed()
            .then(|| &self.0[..self.0.len() - PIDL_TERMINATOR.len()])
    }
}

/// `offset` 의 `SHITEMID` 길이 (`cb`). 0 = 끝 표시. 길이가 2 미만 (0 제외) 이거나 바이트 밖이면 `None`.
fn segment_len(bytes: &[u8], offset: usize) -> Option<usize> {
    let head = bytes.get(offset..offset.checked_add(2)?)?;
    let cb = usize::from(u16::from_le_bytes([head[0], head[1]]));
    if cb == 0 {
        return Some(0);
    }
    if cb < 2 || offset.checked_add(cb)? > bytes.len() {
        return None;
    }
    Some(cb)
}

impl From<Vec<u8>> for ItemId {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

/// 길이와 앞 16바이트만 보인다 (로그 줄이 길어지지 않게).
impl fmt::Debug for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ItemId({}B ", self.0.len())?;
        for byte in self.0.iter().take(16) {
            write!(f, "{byte:02X}")?;
        }
        if self.0.len() > 16 {
            f.write_str("..")?;
        }
        f.write_str(")")
    }
}

/// 파일 시각 = 1601-01-01 UTC 부터 100 ns 단위 (Windows `FILETIME` 값 그대로, U4 정렬 · 미리보기 정보).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileTime(pub u64);

/// 항목 종류 (U4 BR-C-20 · 31). `Item::is_folder` (`SFGAO_FOLDER`) 는 zip 도 참이라 칼럼뷰는 이 값으로 구분한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// 폴더로 열림 (열에 화살표 표시).
    Folder,
    /// zip (파일 겸 폴더, BR-N-37 판정): 파일처럼 선택, → · Enter 로 열기.
    Zip,
    /// 파일 · 그 밖.
    File,
}

impl ItemKind {
    /// U1 ~ U3 열거 결과 (폴더 여부만 앎) 의 종류: 폴더 = `Folder`, 아니면 `File`.
    pub fn from_folder_flag(is_folder: bool) -> Self {
        if is_folder {
            ItemKind::Folder
        } else {
            ItemKind::File
        }
    }
}

/// 열거 결과 항목.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// 셸 항목 식별자.
    pub id: ItemId,
    /// 표시 이름.
    pub name: String,
    /// 폴더 여부.
    pub is_folder: bool,
    /// 시스템 이미지 목록 아이콘 인덱스 (열거 중 조회되면 채움, BR-F-72).
    pub icon: Option<i32>,
    /// 확장자를 포함한 파일 이름 (폴더 안 파싱 이름). 가상 항목은 `None` (BR-N-27).
    pub file_name: Option<String>,
    /// 크기 (바이트, 파일만, U4 칼럼뷰 열거가 채움). 폴더 · 가상 항목 · 모름 = `None`.
    pub size: Option<u64>,
    /// 수정한 날짜 (U4 칼럼뷰 열거가 채움). 모름 = `None`.
    pub modified: Option<FileTime>,
    /// 유형 문구 (확장자별 캐시로 작업 스레드 조회, U4 칼럼뷰 열거가 채움). 모름 = `None`.
    pub type_text: Option<String>,
    /// 종류 (U4 칼럼뷰 열거 = zip 구분, 그 밖 열거 = [`ItemKind::from_folder_flag`]).
    pub kind: ItemKind,
}

impl Item {
    /// 이름 비교용 이름 (BR-N-09 · 27): 파일 이름이 있으면 그것 (확장자 포함, 확장명 표시 설정과 무관),
    /// 없으면 표시 이름.
    pub fn match_name(&self) -> &str {
        self.file_name.as_deref().unwrap_or(&self.name)
    }
}

/// pane 이 보여 주는 위치.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    /// 내 PC (U1 시작 위치, BR-F-06). 실제 PIDL 은 화면 계층이 알려진 폴더로 구한다.
    ThisPc,
    /// 셸 항목 (PIDL) 과 표시 이름.
    Item {
        /// 셸 항목 식별자.
        id: ItemId,
        /// 표시 이름.
        name: String,
    },
}

impl Location {
    /// 같은 위치인지 (이름은 보지 않고 식별자만 비교, BR-F-80 "같은 폴더면 이동 생략").
    pub fn same_place(&self, other: &Location) -> bool {
        match (self, other) {
            (Location::ThisPc, Location::ThisPc) => true,
            (Location::Item { id: a, .. }, Location::Item { id: b, .. }) => a == b,
            _ => false,
        }
    }

    /// 표시 이름 (제목 표시줄 · 상태 표시줄).
    pub fn display_name(&self) -> &str {
        match self {
            Location::ThisPc => text(StrKey::ThisPc),
            Location::Item { name, .. } => name,
        }
    }

    /// 셸 항목 식별자 (`ThisPc` = 화면 계층이 알려진 폴더로 구하므로 `None`).
    pub fn item_id(&self) -> Option<&ItemId> {
        match self {
            Location::ThisPc => None,
            Location::Item { id, .. } => Some(id),
        }
    }

    /// 바탕 화면 (셸 최상위) 위치.
    pub fn desktop() -> Self {
        Location::Item {
            id: ItemId::desktop(),
            name: text(StrKey::Desktop).to_owned(),
        }
    }

    /// 바탕 화면인지 (셸 최상위, 위로 이동 불가, BR-N-15).
    pub fn is_desktop(&self) -> bool {
        self.item_id().is_some_and(ItemId::is_desktop)
    }

    /// 이 위치가 `item` 의 상위 폴더인지 (BR-N-04 도착 뒤 선택).
    pub fn is_parent_of(&self, item: &ItemId) -> bool {
        match (self.item_id(), item.parent()) {
            (Some(id), Some(parent)) => *id == parent,
            _ => false,
        }
    }
}

/// 작업이 속한 대상.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaskKey {
    /// 그 pane 이 다음에 갈 곳을 정하는 작업 (경로 해석 · 검색 결과 위치 만들기 · 존재하는 상위 찾기,
    /// BR-F-82 · BR-N-45). 같은 key 라 새 의도가 이전 것을 대체한다. 보기 작업.
    Pane(PaneId),
    /// 주소창 구간 · 편집 문자열 만들기 (BR-N-06). 보기 작업.
    Describe(PaneId),
    /// 주소 자동 완성용 하위 폴더 열거 (BR-N-09, 로컬 상위만). 보기 작업.
    Complete(PaneId),
    /// 주소창 구간 하위 폴더 메뉴 열거 (BR-N-08). 보기 작업.
    CrumbMenu(PaneId),
    /// 드라이브 종류 표 조회 (창당 1개, BR-N-62, LC-22). 보기 작업.
    DriveKinds,
    /// 이름 필터 통과 집합 계산 (조건부 대안, LC-16). 보기 작업.
    Filter(PaneId),
    /// 이름 검색 (결과 화면이 보이는 동안, BR-N-33). 보기 작업.
    Scan(PaneId),
    /// 칼럼뷰 열 열거 (열 고유 번호, U4 LC-34. U1 칼럼뷰 시험 패널 = `ColumnId(0)`). 보기 작업.
    Column(PaneId, ColumnId),
    /// pane 의 보이는 행 아이콘 조회 (BR-F-72). 보기 작업.
    Icons(PaneId),
    /// 기술 검증 실행 (BR-F-75, 리뷰 M5). 보기 작업 규칙 (같은 TV 재실행 = 대체).
    Verify(TvId),
    /// 파일 조작: 제출마다 고유 번호, 대체 · 폐기 없음 (BR-F-32 · 38, 리뷰 H7).
    Op(u64),
    /// 그래픽 장치 준비 (창당 1회, U4 LC-37). 보기 작업.
    Graphics,
    /// 미리보기 정보 · 썸네일 (pane 별, U4 LC-41). 보기 작업.
    PreviewInfo(PaneId),
    /// 세부 정보 (창당 1개, U4 LC-43). 보기 작업.
    Details,
    /// 기본 동사 실행 (U4 BR-C-29): 제출마다 고유 번호, 대체 없음. 작업 스레드 풀에서 실행.
    Open(u64),
}

impl TaskKey {
    /// 파일 조작 key 인지 (전용 직렬 큐로 보냄, BR-F-38).
    pub fn is_file_op(&self) -> bool {
        matches!(self, TaskKey::Op(_))
    }

    /// 보기 작업 key 인지 (같은 key 새 제출 = 대체, BR-F-32). 고유 key (`Op` · `Open`) 는 아님.
    pub fn is_view_task(&self) -> bool {
        !self.is_unique()
    }

    /// 제출마다 고유 번호를 받는 key 인지 (`Op` · `Open`, 대체 없음). 마지막 결과를 받으면 표에서 지운다.
    pub fn is_unique(&self) -> bool {
        matches!(self, TaskKey::Op(_) | TaskKey::Open(_))
    }

    /// 이 작업이 속한 pane.
    pub fn pane(&self) -> Option<PaneId> {
        match *self {
            TaskKey::Pane(p)
            | TaskKey::Describe(p)
            | TaskKey::Complete(p)
            | TaskKey::CrumbMenu(p)
            | TaskKey::Filter(p)
            | TaskKey::Scan(p)
            | TaskKey::Column(p, _)
            | TaskKey::Icons(p)
            | TaskKey::PreviewInfo(p) => Some(p),
            TaskKey::DriveKinds
            | TaskKey::Verify(_)
            | TaskKey::Op(_)
            | TaskKey::Graphics
            | TaskKey::Details
            | TaskKey::Open(_) => None,
        }
    }
}

/// 세대 번호. 같은 key 에 제출 · 취소할 때마다 +1 (1 부터).
pub type Generation = u64;

/// 우선순위 (BR-F-31).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Priority {
    /// 열거 · 경로 해석 · 파일 조작 · 검증.
    High,
    /// 아이콘 · 썸네일 · 미리보기 준비 (`High` 가 없을 때만 꺼냄).
    Low,
}

/// 하위 폴더 열거 대상 (BR-N-08 · 09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListTarget {
    /// 이미 아는 위치 (주소창 구간).
    Location(Location),
    /// 해석할 경로 (자동 완성 상위 부분, 해석 = BR-N-02 · 03).
    Path(ResolveRequest),
}

/// 작업 종류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    /// 폴더 열거 (적응형 묶음, 아이콘 인덱스 동시 조회).
    Enumerate(Location),
    /// 경로 해석 · 도달성 확인 (UI 스레드 금지, BR-F-82 · BR-N-02 · 03). 결과 = `Resolved`.
    ResolvePath(ResolveRequest),
    /// 위치의 주소창 구간 · 편집 문자열 (BR-N-06). 결과 = `Described`.
    Describe(Location),
    /// 하위 폴더 열거 (이름순 정렬은 받는 쪽). `include_zip` = 파일 겸 폴더 (zip) 포함 (자동 완성 = 포함,
    /// 구간 메뉴 = 제외). 결과 = `Subfolders`.
    ListSubfolders {
        /// 대상.
        of: ListTarget,
        /// zip 포함 여부.
        include_zip: bool,
    },
    /// 색인 검색 결과 위치 만들기 (BR-N-32, LC-18). 결과 = `SearchReady`.
    CreateSearch(SearchSpec),
    /// 색인 없는 폴더의 이름 검색 (BR-N-33): 폴더 목록만 읽음. 결과 = `Found`.
    ScanNames(SearchSpec),
    /// 존재하는 가장 가까운 상위 찾기 (가까운 상위부터 도달성 확인, 없으면 내 PC, BR-N-48). 결과 = `Ancestor`.
    FindExistingAncestor(Location),
    /// 드라이브 문자 26개 종류 조회 (BR-N-62, LC-22). 결과 = `DriveKinds`.
    DriveKinds,
    /// 이름 필터 통과 집합 (조건부 대안, LC-16): 위치를 열거해 `filter_items` 로 계산. 결과 = `FilterSet`.
    FilterNames {
        /// 열거할 위치.
        location: Location,
        /// 필터 문자열.
        text: String,
    },
    /// 아이콘 인덱스 조회 (BR-F-72). 결과 = `Icons`.
    Icons(Vec<ItemId>),
    /// Winder 파일 조작 (U3, U1 `RecycleDelete` = `FileOp(Recycle)`). 결과 = `Completed(Recycled)` (휴지통
    /// 삭제) · `Completed(Done)` (그 밖) · `Cancelled` · `Failed` (시작 전 실패 = `fileop::is_not_started`).
    FileOp(FileOpRequest),
    /// 휴지통 복원 (BR-F-51). 결과 = `Restored`.
    RecycleRestore(RecycledRecord),
    /// 기술 검증 (debug, BR-F-75). 결과 = `Verified`.
    Verification(TvId),
    /// 칼럼뷰 열 폴더 열거 (U4 LC-35): 묶음마다 크기 · 수정 날짜 · 유형 · 종류 · 아이콘 인덱스를 채우고
    /// `sort` 로 정렬한 조각. 결과 = `ColumnItems` (중간 묶음 `last = false`, 마지막 묶음에 `caps`).
    EnumerateColumn {
        /// 열 폴더.
        folder: Location,
        /// 조각 정렬 기준 (pane `ViewState.sort`, BR-C-21).
        sort: SortSpec,
    },
    /// 그래픽 장치 준비 (U4 LC-37): 화면 계층이 작업 실행기에 넣은 준비 함수를 실행. 결과 = `Done` · `Failed`.
    PrepareGraphics,
    /// 미리보기 정보 · 썸네일 (U4 LC-41). `thumbnail_px` = 썸네일 장변 픽셀 (0 = 썸네일 없음, 최대 1024).
    /// 결과 = `PreviewInfo`.
    LoadPreviewInfo {
        /// 대상 항목.
        item: ItemId,
        /// 썸네일 장변 픽셀.
        thumbnail_px: u32,
    },
    /// 세부 정보 (U4 LC-43). 결과 = `Details`.
    LoadDetails(DetailsTarget),
    /// 기본 동사 실행 (U4 BR-C-29, 부모 = 주 창). 결과 = `Done` · `Failed`.
    OpenItems(Vec<ItemId>),
}

impl TaskKind {
    /// 기본 우선순위: 아이콘 · 미리보기 정보 · 세부 정보 = `Low`, 그 밖 = `High`. 칼럼뷰 상위 열 · 감시 다시
    /// 열거의 `Low` 는 `reduce` 가 정한다 (U4 LC-34).
    pub fn default_priority(&self) -> Priority {
        match self {
            TaskKind::Icons(_) | TaskKind::LoadPreviewInfo { .. } | TaskKind::LoadDetails(_) => {
                Priority::Low
            }
            _ => Priority::High,
        }
    }
}

/// 제출할 작업 (`Effect::SubmitTask`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSpec {
    /// 대상.
    pub key: TaskKey,
    /// 제출 시 받은 세대 (결과에 그대로 붙여 돌려줌).
    pub generation: Generation,
    /// 할 일.
    pub kind: TaskKind,
    /// 우선순위.
    pub priority: Priority,
}

/// 작업 결과 (부분 결과 포함). 작업 스레드 → UI 스레드 메시지 (BR-F-36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskOutcome {
    /// 열거 묶음. `bool` = 마지막 묶음 여부.
    Items(Vec<Item>, bool),
    /// 경로 해석 결과 (폴더 · 파일, BR-F-82 · BR-N-04).
    Resolved(ResolvedTarget),
    /// 주소창 구간 · 편집 문자열 (BR-N-06) + 그 위치의 폴더 능력 (U3 BR-O-10 · 17).
    Described(Description, FolderCaps),
    /// 하위 폴더 (정렬 전).
    Subfolders(Vec<Item>),
    /// 검색 결과 위치 (BR-N-32 · 33). `Unindexed` = 색인 없음 안내.
    SearchReady {
        /// 검색 결과 위치.
        location: Location,
        /// 찾는 방법.
        source: SearchSource,
    },
    /// 이름 검색 묶음 (BR-N-33).
    Found {
        /// 찾은 항목.
        items: Vec<ItemId>,
        /// 마지막 묶음인지.
        last: bool,
        /// 상한 때문에 그만둠 (마지막 묶음만).
        more: bool,
    },
    /// 존재하는 가장 가까운 상위 (BR-N-48).
    Ancestor(Location),
    /// 드라이브 종류 표 (BR-N-62).
    DriveKinds(DriveKinds),
    /// 이름 필터 통과 집합 (LC-16).
    FilterSet(FilterSet),
    /// 아이콘 인덱스 (찾은 항목만). 요청에 있었지만 빠진 항목 = 아이콘 없음 (기본 아이콘).
    Icons(Vec<(ItemId, i32)>),
    /// 끝난 파일 조작 (휴지통 삭제 기록 등).
    Completed(CompletedOp),
    /// 휴지통 복원 결과 (항목별).
    Restored(RestoreReport),
    /// 기술 검증 결과.
    Verified(VerificationResult),
    /// 칼럼뷰 열 묶음 (U4 LC-35, 묶음 안은 정렬됨). `last` = 마지막 묶음, `caps` = 마지막 묶음에서 열 폴더
    /// 능력 (조회 실패 = 기본값).
    ColumnItems {
        /// 묶음 항목.
        items: Vec<Item>,
        /// 마지막 묶음인지.
        last: bool,
        /// 열 폴더 능력 (마지막 묶음만 `Some`).
        caps: Option<FolderCaps>,
    },
    /// 미리보기 정보 · 썸네일 (U4 LC-41). 상자에 담음 (명령 · 결과 값 크기를 작게, clippy `large_enum_variant`).
    PreviewInfo(Box<PreviewInfo>),
    /// 세부 정보 (U4 LC-43).
    Details(DetailsResult),
    /// 결과 값 없는 완료.
    Done,
    /// 실패 (BR-F-37). 패닉이면 `kind = Panic`.
    Failed(AppError),
    /// 취소됨 (BR-F-16 · 34).
    Cancelled,
}

impl TaskOutcome {
    /// 이 결과로 작업이 끝나는지 (`Items` 의 중간 묶음만 아님).
    pub fn is_final(&self) -> bool {
        match self {
            TaskOutcome::Items(_, last)
            | TaskOutcome::ColumnItems { last, .. }
            | TaskOutcome::Found { last, .. } => *last,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TaskEntry {
    current: Generation,
    first_result_seen: bool,
    finished: bool,
}

/// 결과 수용 판정 (BR-F-33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptance {
    /// 수용. `first` = 이 세대의 첫 결과 (대기 표시 해제, BR-F-35).
    Accepted {
        /// 첫 결과인지.
        first: bool,
    },
    /// 늦은 결과 · 끝난 작업의 결과 · 모르는 key → 조용히 버림.
    Stale,
}

/// key 별 현재 세대 · 첫 결과 여부 (BR-F-32 ~ 35, PBT-06).
///
/// 수용된 결과는 항상 그 key 의 최신 세대 것이다. 파일 조작 key 는 마지막 결과를 받으면 지운다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskTable {
    entries: HashMap<TaskKey, TaskEntry>,
    last_op: u64,
    last_open: u64,
}

impl TaskTable {
    /// 빈 표.
    pub fn new() -> Self {
        Self::default()
    }

    /// 새 파일 조작 key (`Op(1)`, `Op(2)`, ...). 제출마다 고유 (BR-F-32).
    pub fn new_op_key(&mut self) -> TaskKey {
        self.last_op += 1;
        TaskKey::Op(self.last_op)
    }

    /// 새 기본 동사 실행 key (`Open(1)`, `Open(2)`, ..., U4 BR-C-29). 제출마다 고유.
    pub fn new_open_key(&mut self) -> TaskKey {
        self.last_open += 1;
        TaskKey::Open(self.last_open)
    }

    /// 제출: 세대 +1 후 새 세대. 진행 중이던 같은 key 작업은 이 시점부터 늦은 결과가 된다.
    pub fn submit(&mut self, key: &TaskKey) -> Generation {
        let entry = self.entries.entry(*key).or_insert(TaskEntry {
            current: 0,
            first_result_seen: false,
            finished: true,
        });
        entry.current += 1;
        entry.first_result_seen = false;
        entry.finished = false;
        entry.current
    }

    /// 취소: 세대를 올려 진행 중 작업의 결과를 모두 버리게 한다.
    /// 반환 = 진행 중이었는지 (호출 측이 `CancelTask` 효과를 낼지 판단).
    pub fn cancel(&mut self, key: &TaskKey) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        let was_running = !entry.finished;
        entry.current += 1;
        entry.finished = true;
        was_running
    }

    /// 현재 세대.
    pub fn current(&self, key: &TaskKey) -> Option<Generation> {
        self.entries.get(key).map(|e| e.current)
    }

    /// 마지막 결과를 아직 받지 않은 작업이 있는지.
    pub fn is_running(&self, key: &TaskKey) -> bool {
        self.entries.get(key).is_some_and(|e| !e.finished)
    }

    /// 결과 도착 처리 (BR-F-33). `is_final` = [`TaskOutcome::is_final`].
    pub fn accept(&mut self, key: &TaskKey, generation: Generation, is_final: bool) -> Acceptance {
        let Some(entry) = self.entries.get_mut(key) else {
            return Acceptance::Stale;
        };
        if entry.current != generation || entry.finished {
            return Acceptance::Stale;
        }
        let first = !entry.first_result_seen;
        entry.first_result_seen = true;
        if is_final {
            entry.finished = true;
            if key.is_unique() {
                self.entries.remove(key);
            }
        }
        Acceptance::Accepted { first }
    }

    /// `TaskSlow` 처리: 대기 표시를 해야 하면 `true` (최신 세대 · 진행 중 · 첫 결과 없음, BR-F-35).
    pub fn is_slow(&self, key: &TaskKey, generation: Generation) -> bool {
        self.entries
            .get(key)
            .is_some_and(|e| e.current == generation && !e.finished && !e.first_result_seen)
    }
}

/// 큐에 든 작업.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued<T> {
    /// 대상.
    pub key: TaskKey,
    /// 세대.
    pub generation: Generation,
    /// 우선순위.
    pub priority: Priority,
    /// 실행할 내용 (작업 스레드 쪽 표현).
    pub payload: T,
}

/// 보기 작업 우선순위 2단 큐 (LC-01, BR-F-31 · 32). 파일 조작은 별도 직렬 큐 (LC-14).
///
/// - `High` 를 먼저 꺼내고 `Low` 는 `High` 가 없을 때만
/// - 같은 보기 작업 key 를 다시 넣으면 대기 중인 이전 항목은 즉시 빠짐
/// - `Low` 는 한도를 넘으면 가장 오래된 것부터 빠짐 (빠진 항목의 결과 = `Cancelled`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualQueue<T> {
    high: VecDeque<Queued<T>>,
    low: VecDeque<Queued<T>>,
    low_limit: usize,
}

impl<T> Default for DualQueue<T> {
    fn default() -> Self {
        Self::new(LOW_QUEUE_LIMIT)
    }
}

impl<T> DualQueue<T> {
    /// `Low` 한도를 정해 만든다 (최소 1).
    pub fn new(low_limit: usize) -> Self {
        Self {
            high: VecDeque::new(),
            low: VecDeque::new(),
            low_limit: low_limit.max(1),
        }
    }

    /// 넣기. 반환 = 이번에 큐에서 빠진 항목 (같은 key 대체 · 한도 초과).
    pub fn push(&mut self, item: Queued<T>) -> Vec<Queued<T>> {
        let mut dropped = if item.key.is_view_task() {
            self.remove_key(&item.key)
        } else {
            Vec::new()
        };
        match item.priority {
            Priority::High => self.high.push_back(item),
            Priority::Low => {
                self.low.push_back(item);
                while self.low.len() > self.low_limit {
                    dropped.extend(self.low.pop_front());
                }
            }
        }
        dropped
    }

    /// 꺼내기: `High` 먼저.
    pub fn pop(&mut self) -> Option<Queued<T>> {
        self.high.pop_front().or_else(|| self.low.pop_front())
    }

    /// 특정 key 의 대기 항목을 빼낸다 (취소).
    pub fn remove_key(&mut self, key: &TaskKey) -> Vec<Queued<T>> {
        let mut removed = Vec::new();
        for queue in [&mut self.high, &mut self.low] {
            let mut kept = VecDeque::with_capacity(queue.len());
            for queued in queue.drain(..) {
                if queued.key == *key {
                    removed.push(queued);
                } else {
                    kept.push_back(queued);
                }
            }
            *queue = kept;
        }
        removed
    }

    /// 대기 항목 수.
    pub fn len(&self) -> usize {
        self.high.len() + self.low.len()
    }

    /// 비었는지.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 열거 적응형 묶음 (LC-02, 설계 Q6-A): 첫 묶음 = 100개 또는 50ms, 이후 = 1,000개 또는 100ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchPolicy {
    /// 첫 묶음 개수.
    pub first_count: usize,
    /// 첫 묶음 시간.
    pub first_time: Duration,
    /// 이후 묶음 개수.
    pub next_count: usize,
    /// 이후 묶음 시간.
    pub next_time: Duration,
}

impl Default for BatchPolicy {
    fn default() -> Self {
        Self {
            first_count: 100,
            first_time: Duration::from_millis(50),
            next_count: 1000,
            next_time: Duration::from_millis(100),
        }
    }
}

impl BatchPolicy {
    /// 지금 묶음을 내보낼지. `pending` = 쌓인 개수, `elapsed` = 묶음 시작 후 시간.
    pub fn should_flush(&self, first_batch: bool, pending: usize, elapsed: Duration) -> bool {
        if pending == 0 {
            return false;
        }
        let (count, time) = if first_batch {
            (self.first_count, self.first_time)
        } else {
            (self.next_count, self.next_time)
        };
        pending >= count || elapsed >= time
    }
}

/// 작업 스레드 수 = min(4, 논리 코어 수), 최소 1 (BR-F-30).
pub fn worker_count(logical_cores: usize) -> usize {
    logical_cores.clamp(1, 4)
}

/// 감시 시점의 작업 스레드 상태 (LC-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerStatus {
    /// 지금 작업을 실행한 시간 (쉬는 중이면 `None`).
    pub busy_for: Option<Duration>,
}

/// 막힘 판정 결과 (BR-F-39).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SupervisionPlan {
    /// 막힘으로 표시해 풀에서 빼고 새 스레드로 보충할 스레드 (입력 순번).
    pub replace: Vec<usize>,
    /// 막혔지만 보충 한도 때문에 풀에 남겨 두는 스레드 수 (> 0 이면 Warn 로그 후 대기).
    pub over_limit: usize,
}

/// 막힘 판정 (BR-F-39, 순수 함수).
///
/// - 막힘 = 한 작업을 `stuck_after` 이상 실행 중
/// - `abandoned_alive` = 이미 막힘으로 빠졌지만 아직 끝나지 않은 스레드 수. 이 수가 `extra_max` 에
///   닿으면 더 빼지 않는다 (보충 스레드 최대 `extra_max` 개)
/// - 빠진 스레드는 작업이 끝나면 스스로 종료하고, 그 결과는 세대 판정으로 버려진다
pub fn plan_supervision(
    workers: &[WorkerStatus],
    abandoned_alive: usize,
    stuck_after: Duration,
    extra_max: usize,
) -> SupervisionPlan {
    let stuck: Vec<usize> = workers
        .iter()
        .enumerate()
        .filter(|(_, w)| w.busy_for.is_some_and(|busy| busy >= stuck_after))
        .map(|(i, _)| i)
        .collect();
    let capacity = extra_max.saturating_sub(abandoned_alive);
    let replace: Vec<usize> = stuck.iter().copied().take(capacity).collect();
    SupervisionPlan {
        over_limit: stuck.len() - replace.len(),
        replace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_generation_is_accepted() {
        let mut table = TaskTable::new();
        let key = TaskKey::Column(PaneId(0), ColumnId(0));
        let g1 = table.submit(&key);
        let g2 = table.submit(&key);
        assert_eq!(table.accept(&key, g1, true), Acceptance::Stale);
        assert_eq!(
            table.accept(&key, g2, false),
            Acceptance::Accepted { first: true }
        );
        assert_eq!(
            table.accept(&key, g2, true),
            Acceptance::Accepted { first: false }
        );
        assert_eq!(table.accept(&key, g2, true), Acceptance::Stale);
    }

    #[test]
    fn slow_only_before_the_first_result() {
        let mut table = TaskTable::new();
        let key = TaskKey::Pane(PaneId(0));
        let generation = table.submit(&key);
        assert!(table.is_slow(&key, generation));
        table.accept(&key, generation, false);
        assert!(!table.is_slow(&key, generation));
        assert!(table.cancel(&key));
        assert!(!table.is_running(&key));
        assert!(!table.cancel(&key));
    }

    #[test]
    fn file_ops_get_unique_keys_and_are_never_superseded() {
        let mut table = TaskTable::new();
        let first = table.new_op_key();
        let second = table.new_op_key();
        assert_ne!(first, second);
        let g1 = table.submit(&first);
        let g2 = table.submit(&second);
        assert_eq!(
            table.accept(&first, g1, true),
            Acceptance::Accepted { first: true }
        );
        assert_eq!(
            table.accept(&second, g2, true),
            Acceptance::Accepted { first: true }
        );
        assert_eq!(table.current(&first), None);
    }

    #[test]
    fn queue_supersedes_view_tasks_and_drops_the_oldest_low() {
        let item = |key, generation, priority| Queued {
            key,
            generation,
            priority,
            payload: (),
        };
        let mut queue = DualQueue::new(2);
        let icons = TaskKey::Icons(PaneId(0));
        assert!(queue.push(item(icons, 1, Priority::Low)).is_empty());
        let dropped = queue.push(item(icons, 2, Priority::Low));
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].generation, 1);
        queue.push(item(TaskKey::Icons(PaneId(1)), 1, Priority::Low));
        let dropped = queue.push(item(TaskKey::Icons(PaneId(2)), 1, Priority::Low));
        assert_eq!(dropped[0].key, icons);
        queue.push(item(TaskKey::Op(1), 1, Priority::High));
        queue.push(item(TaskKey::Op(1), 1, Priority::High));
        assert_eq!(queue.pop().map(|q| q.key), Some(TaskKey::Op(1)));
        assert_eq!(queue.pop().map(|q| q.key), Some(TaskKey::Op(1)));
        assert_eq!(queue.pop().map(|q| q.key), Some(TaskKey::Icons(PaneId(1))));
    }

    #[test]
    fn supervision_respects_the_extra_limit() {
        let busy = |s| WorkerStatus {
            busy_for: Some(Duration::from_secs(s)),
        };
        let idle = WorkerStatus { busy_for: None };
        let workers = [busy(11), idle, busy(3), busy(10)];
        let plan = plan_supervision(&workers, 3, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
        assert_eq!(plan.replace, vec![0]);
        assert_eq!(plan.over_limit, 1);
        let plan = plan_supervision(&workers, 0, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
        assert_eq!(plan.replace, vec![0, 3]);
        assert_eq!(plan.over_limit, 0);
    }

    #[test]
    fn worker_count_is_between_one_and_four() {
        assert_eq!(worker_count(0), 1);
        assert_eq!(worker_count(2), 2);
        assert_eq!(worker_count(16), 4);
    }
}
