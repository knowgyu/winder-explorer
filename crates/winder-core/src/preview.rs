//! 미리보기 · 세부 정보 · 오른쪽 패널 (C-25 PreviewPane · C-26 DetailsPane 순수 부분, U4 BR-C-34 ~ 41,
//! LC-40 · 44, domain-entities 3 · 6절).
//!
//! 처리기 자리 (`preview_slot`) 는 창당 1개, 처리기 시간 감시 (`preview_watch`) 는 순수 상태 기계. 처리기
//! 실행 · 자리 창 · 타이머는 `winder-shell` (`check:preview-module`) · `winder-ui` 가 맡는다.
//!
//! 상태 기계 자체 (머묾 · 로딩 · 결과 · 시간 감시 · 오른쪽 패널) 는 `state::reduce` 가 돌린다.

use std::fmt;
use std::time::{Duration, Instant};

use crate::state::WindowState;
use crate::task::{FileTime, ItemId, Location, PaneId};
use crate::view::ViewMode;

/// 처리기 로딩 전 선택 머묾 시간 (BR-C-34, 화면 계층 타이머).
pub const PREVIEW_SETTLE: Duration = Duration::from_millis(150);
/// 처리기 호출 시간 상한 → `CancelPreviewCall` (U4 NFR Q3-A).
pub const PREVIEW_TIMEOUT: Duration = Duration::from_secs(5);
/// 취소 뒤 유예 → `AbandonPreviewThread` (U4 NFR Design Q1-A).
pub const PREVIEW_CANCEL_GRACE: Duration = Duration::from_secs(1);
/// 창당 버린 미리보기 스레드 수가 이 값을 넘으면 처리기 미리보기 끔 (U4 NFR Q3-A).
pub const PREVIEW_ABANDON_LIMIT: u8 = 2;
/// 썸네일 장변 상한 (픽셀, U4 NFR Design Q4-A).
pub const THUMBNAIL_MAX_PX: u32 = 1024;
/// 오른쪽 패널 기본 폭 (DIP, BR-C-38).
pub const DEFAULT_SIDE_WIDTH: u32 = 320;
/// 오른쪽 패널 최소 폭 (DIP, 최대 = 창 폭 절반, BR-C-38).
pub const SIDE_WIDTH_MIN: u32 = 200;

/// 창 오른쪽 패널 (창 단위 1개, U4 Q6-A, BR-C-38).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SidePanel {
    /// 꺼짐.
    #[default]
    None,
    /// 미리보기 창.
    Preview,
    /// 세부 정보 창.
    Details,
}

/// 처리기 자리 (창당 1개, BR-C-40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewSlot {
    /// 오른쪽 패널 미리보기 창.
    SidePanel,
    /// 칼럼뷰 pane 의 미리보기 열.
    ColumnPreview(PaneId),
    /// 자리 없음.
    Nowhere,
}

/// 처리기 자리 (BR-C-40): 미리보기 창 켜짐 = `SidePanel`, 아니면 활성 pane 이 칼럼뷰 (열 모델이 있음, 검색 결과
/// 화면 동안은 기본 보기라 아님) = 그 pane 미리보기 열, 그 밖 = `Nowhere`. 처리기 미리보기가 꺼졌어도
/// (`preview_disabled`) 자리는 계산한다 (썸네일 · 정보 표시).
pub fn preview_slot(state: &WindowState) -> PreviewSlot {
    if state.side_panel == SidePanel::Preview {
        return PreviewSlot::SidePanel;
    }
    match state.active_pane() {
        Some(p) if p.view.mode == ViewMode::Column && p.column.is_some() => {
            PreviewSlot::ColumnPreview(p.id)
        }
        _ => PreviewSlot::Nowhere,
    }
}

/// 썸네일 픽셀 (작업 스레드가 셸 썸네일을 32bpp 로 바꾼 값, 장변 <= [`THUMBNAIL_MAX_PX`]). 화면 계층이 Direct2D ·
/// GDI 비트맵으로 1회 변환 (LC-42). 핸들이 아닌 값이라 늦은 결과를 버려도 새는 자원이 없다.
#[derive(Clone, PartialEq, Eq)]
pub struct Thumbnail {
    /// 폭 (픽셀).
    pub width: u32,
    /// 높이 (픽셀).
    pub height: u32,
    /// 미리 곱한 알파 BGRA, 위에서 아래 행 순서, 행 간격 = `width * 4`.
    pub bgra: Vec<u8>,
}

/// 크기만 보인다 (로그 줄이 길어지지 않게).
impl fmt::Debug for Thumbnail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Thumbnail({}x{}, {}B)",
            self.width,
            self.height,
            self.bgra.len()
        )
    }
}

/// 미리보기 정보 4가지 + 썸네일 (FR-08, BR-C-34, `TaskKey::PreviewInfo(PaneId)` 결과).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewInfo {
    /// 대상 항목.
    pub item: ItemId,
    /// 표시 이름.
    pub name: String,
    /// 크기 (폴더 · 가상 항목 = `None`).
    pub size: Option<u64>,
    /// 크기 표시 문구 (Windows 사용자 지역 형식, `StrFormatByteSizeEx`).
    pub size_text: Option<String>,
    /// 유형 문구.
    pub type_text: Option<String>,
    /// 수정한 날짜.
    pub modified: Option<FileTime>,
    /// 수정한 날짜 표시 문구 (Windows 사용자 지역 형식).
    pub modified_text: Option<String>,
    /// 썸네일 (없으면 큰 아이콘).
    pub thumbnail: Option<Thumbnail>,
}

/// 미리보기 스레드 결과 (AC-15-2 · 4, BR-C-34 · 36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewOutcome {
    /// 처리기 미리보기 표시됨.
    Shown,
    /// 처리기 없음 → 썸네일 → 큰 아이콘.
    NoHandler,
    /// 오류 · 패닉 · 시간 초과 (요약).
    Failed(String),
    /// 해제 완료.
    Unloaded,
}

/// 처리기 자리 상태 (늦은 결과 = `ItemId` 비교로 버림, BR-C-35).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PreviewPhase {
    /// 대상 없음.
    #[default]
    Idle,
    /// 150 ms 머묾 대기.
    Settling(ItemId),
    /// 처리기 로딩 중.
    Loading(ItemId),
    /// 표시됨.
    Shown(ItemId),
    /// 처리기 없음.
    NoHandler(ItemId),
    /// 실패 (요약).
    Failed(ItemId, String),
}

/// 처리기 시간 감시 상태 (LC-40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewWatch {
    /// 로딩 시작 시각.
    pub started_at: Instant,
    /// 취소 요청을 보냈는지.
    pub cancel_sent: bool,
    /// 이 창에서 버린 미리보기 스레드 수.
    pub abandoned: u8,
}

/// 시간 감시 판정 (LC-40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WatchStep {
    /// 계속 기다림.
    Wait,
    /// 5 s 지남 → 처리기 호출 취소 (`CancelPreviewCall`).
    CancelCall,
    /// 취소 뒤 1 s 지남 → 스레드 버림 (`AbandonPreviewThread`).
    Abandon,
    /// 버린 수 > 2 → 처리기 미리보기 끔 (`PreviewDisabled`).
    Disable,
}

/// 처리기 시간 감시 (LC-40): 로딩 시작 뒤 [`PREVIEW_TIMEOUT`] (5 s) 가 지나면 `CancelCall`, 취소를 보냈고
/// [`PREVIEW_CANCEL_GRACE`] (1 s) 가 더 지나면 `Abandon`. 이번 버림으로 버린 수가 [`PREVIEW_ABANDON_LIMIT`] 를
/// 넘게 되면 (`abandoned + 1 > 2`) `Abandon` 대신 `Disable` (스레드도 버림). 경계 시각은 지난 것으로 본다.
pub fn preview_watch(watch: &PreviewWatch, now: Instant) -> WatchStep {
    let elapsed = now.saturating_duration_since(watch.started_at);
    if !watch.cancel_sent {
        return if elapsed >= PREVIEW_TIMEOUT {
            WatchStep::CancelCall
        } else {
            WatchStep::Wait
        };
    }
    if elapsed < PREVIEW_TIMEOUT + PREVIEW_CANCEL_GRACE {
        WatchStep::Wait
    } else if watch.abandoned >= PREVIEW_ABANDON_LIMIT {
        WatchStep::Disable
    } else {
        WatchStep::Abandon
    }
}

/// 세부 정보 대상 (BR-C-41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailsTarget {
    /// 선택 항목 (1개 = 속성 목록, 여러 개 = 개수 · 파일 합계 크기).
    Items(Vec<ItemId>),
    /// 선택 없음 = 현재 폴더.
    Folder(Location),
}

/// 세부 정보 결과 (읽기 전용, BR-C-41, `TaskKey::Details` 결과).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailsResult {
    /// 대상.
    pub target: DetailsTarget,
    /// (속성 표시 이름, 값) 목록 (Windows 미리보기 세부 정보 목록 순서).
    pub rows: Vec<(String, String)>,
}

/// 창의 미리보기 · 세부 정보 표시 상태 (처리기 자리 1개 기준, `WindowState.preview`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PreviewState {
    /// 처리기 자리 상태.
    pub phase: PreviewPhase,
    /// 지금 대상의 정보 · 썸네일 (작업 결과).
    pub info: Option<PreviewInfo>,
    /// `info` 를 받은 횟수. 같은 항목을 다시 읽으면 식별자 · 크기가 같아도 그림이 다를 수 있어 화면이 이 값으로 구분한다.
    pub info_serial: u64,
    /// 세부 정보 결과.
    pub details: Option<DetailsResult>,
    /// 처리기 시간 감시 (로딩 중만).
    pub watch: Option<PreviewWatch>,
}
