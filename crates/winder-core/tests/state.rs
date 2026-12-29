//! 창 상태 · 명령 · 효과 (`reduce`) 예시 테스트 (M7, U2 N8). 대상: BR-F-02 · 06 · 16, BR-F-32 ~ 35, BR-F-44,
//! BR-F-50 ~ 52, BR-F-61, BR-F-70 ~ 75, BR-F-80 ~ 83, 리뷰 회귀 (H7 삭제 중 재삭제, M4 아이콘 요청 교대,
//! M5 검증 결과 폐기), 구현 세부 9 ~ 13.
//!
//! U2 (뒤쪽 절): business-logic-model 흐름 1 ~ 15 사례, U1 core 미결 2 회귀 (BR-N-45), 네트워크 상위 입력의
//! 자동 완성 작업 제출 0건 · 로컬 1건 (NFR-06, BR-N-62).
//!
//! U3 (계획 Step O4): file-operations business-logic-model 흐름 1 ~ 9 사례, `FolderCaps` 보관,
//! `RecycleRequested` 별칭, 시작 전 실패 배너 (BR-O-35), 창 닫기 중 작업 (BR-O-37 · LC-26).
//!
//! U4 (마지막 절, 계획 Step C4): column-view 흐름 1 · 5 · 7 · 11 사례 = 보기 전환 (BR-C-16 ~ 18), 주소창 파일 ·
//! 파일 위치 열기 (BR-C-11 · 45), 검색 동안 기본 보기 (BR-C-52), 정렬 · 표시 옵션 (BR-C-20 · 21), 조작 뒤 선택 ·
//! 열 폴더 능력 (BR-C-42), 장치 준비 (BR-C-55), 감시 집합 (BR-C-48). 열 안 동작은 `column.rs`, 미리보기 · 오른쪽
//! 패널은 `preview.rs`.

mod common;

use std::time::Duration;

use winder_core::AppError;
use winder_core::address::{
    Crumb, Description, DriveKind, DriveKinds, ResolveRequest, ResolvedTarget,
};
use winder_core::column::{ColumnId, ColumnMove, GraphicsStatus};
use winder_core::error::ErrorKind;
use winder_core::fileop::{
    AppVerb, ClipIntent, ClipboardState, FileOpKind, FileOpRequest, FolderCaps, OpOrigin,
    PropertiesTarget, SelectionSnapshot, Surface, not_started,
};
use winder_core::filter::FilterSet;
use winder_core::history::HistoryEntry;
use winder_core::hotkey::{HotkeyCombo, HotkeyStatus, NoticeDismissal};
use winder_core::keymap::KeyContext;
use winder_core::layout::LayoutModel;
use winder_core::recycle::{CompletedOp, ItemRestore, RecycledItem, RecycledRecord, RestoreReport};
use winder_core::search::{ScanPhase, SearchSource, SearchSpec, SearchState};
use winder_core::settings::Settings;
use winder_core::startup::{ExitCode, StartupStage, StartupTiming};
use winder_core::state::{
    AddressMode, CloseCheck, CloseState, Command, DEFAULT_DPI, EXIT_IDLE_CONFIRM, Effect,
    IconState, NavKind, NoticeKind, PendingNav, ResolvePurpose, ResultsChange,
    SHELL_REF_WARN_AFTER, TREE_SELECTION_WINDOW, WindowState, reduce,
};
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::{
    Item, ItemId, ItemKind, ListTarget, Location, PaneId, Priority, TaskKey, TaskKind, TaskOutcome,
    TaskSpec,
};
use winder_core::theme::{Rgb, ThemeInfo};
use winder_core::undo::UndoAction;
#[cfg(debug_assertions)]
use winder_core::verify::{Outcome, TvId, VerificationResult};
use winder_core::view::{
    DisplayOption, DisplayOptions, GroupSpec, SortKey, SortSpec, ViewMode, ViewState,
};

const P0: PaneId = PaneId(0);

fn new_state() -> WindowState {
    WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
}

fn id(n: u8) -> ItemId {
    ItemId::new(vec![n])
}

fn item(n: u8) -> Item {
    Item {
        id: id(n),
        name: format!("항목 {n}"),
        is_folder: false,
        icon: None,
        file_name: None,
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(false),
    }
}

/// 폴더 경로 해석 결과.
fn resolved(location: Location) -> TaskOutcome {
    TaskOutcome::Resolved(ResolvedTarget::Folder(location))
}

/// 명령줄 경로 해석 작업 (기준 위치 없음, BR-F-06).
fn command_line_path(text: &str) -> TaskKind {
    TaskKind::ResolvePath(ResolveRequest {
        text: text.to_owned(),
        base: None,
    })
}

fn folder(n: u8, name: &str) -> Location {
    Location::Item {
        id: id(n),
        name: name.to_owned(),
    }
}

/// 효과 중 제출된 작업 1개 (정확히 1개여야 함).
fn only_submit(effects: &[Effect]) -> TaskSpec {
    let specs: Vec<&TaskSpec> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) => Some(spec),
            _ => None,
        })
        .collect();
    assert_eq!(specs.len(), 1, "{effects:?}");
    specs[0].clone()
}

fn finish(state: &mut WindowState, spec: &TaskSpec, outcome: TaskOutcome) -> Vec<Effect> {
    reduce(
        state,
        Command::TaskFinished(spec.key, spec.generation, outcome),
    )
}

/// 배너 문구 (표시 순서).
fn banners(state: &WindowState) -> Vec<String> {
    state.notices.iter().map(|(_, kind)| kind.text()).collect()
}

/// 칼럼뷰 pane 과 첫 열 열거 작업 (아이콘 요청은 칼럼뷰 pane 만, BR-F-72).
fn open_column_panel() -> (WindowState, TaskSpec) {
    let mut state = new_state();
    let effects = reduce(&mut state, Command::SetViewMode(P0, ViewMode::Column));
    let spec = submits(&effects)
        .into_iter()
        .find(|s| matches!(s.key, TaskKey::Column(..)))
        .expect("첫 열 열거");
    (state, spec)
}

fn icon_of(state: &WindowState, n: u8) -> IconState {
    state.panes[0].icons.icon(&item(n))
}

fn record(n: u8) -> RecycledRecord {
    RecycledRecord {
        items: vec![RecycledItem {
            original: id(n),
            original_path: format!(r"C:\t\{n}.txt"),
            bin_item: Some(format!(r"C:\$Recycle.Bin\S-1\$R{n}.txt")),
        }],
        started_at_ms: u64::from(n) * 1_000,
    }
}

fn two_item_record() -> RecycledRecord {
    let mut both = record(1);
    both.items.extend(record(2).items);
    both
}

// ---------- 시작 · 이동 (BR-F-02 · 06 · 80 ~ 83) ----------

/// BR-F-06 · 리뷰 M9: 새 창 = pane 0 이 시작 위치 (U1 = 내 PC) 를 기본 보기로 보여 줌, 처음부터 다중 pane 구조.
#[test]
fn a_new_window_shows_the_start_location_in_pane_zero() {
    let state = new_state();
    assert_eq!(state.panes.len(), 1);
    assert_eq!(state.active, P0);
    let pane = state.active_pane().expect("pane 0");
    assert_eq!(pane.id, P0);
    assert_eq!(pane.location, Location::ThisPc);
    assert!(!pane.nav.navigating);
    assert!(pane.nav.resolving.is_none());
    assert!(state.pane(PaneId(1)).is_none());
    assert!(state.notices.is_empty());
    assert_eq!(state.dpi, 96);
    assert_eq!(state.hotkey, None);
    assert!(state.recycle.last.is_none());
}

/// BR-F-02: 첫 프레임 뒤 시작 시간 보관 (상태 표시줄), 효과 없음.
#[test]
fn started_keeps_the_startup_timing() {
    let mut state = new_state();
    let mut timing = StartupTiming::new();
    timing.record(StartupStage::FirstFrame, Duration::from_millis(20));
    timing.total = Duration::from_millis(110);
    assert!(reduce(&mut state, Command::Started(timing.clone())).is_empty());
    assert_eq!(state.startup, Some(timing));
}

/// BR-F-83 · 구현 세부 10: 이동 시작 즉시 대기 상태 (300ms 표시는 화면 계층 타이머), 완료 · 실패에서 해제.
/// 실패하면 위치는 그대로 두고 안내.
#[test]
fn navigation_is_pending_until_it_completes_or_fails() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::NavigationPending(P0)).is_empty());
    assert!(state.panes[0].nav.navigating);
    let docs = folder(1, "Docs");
    let arrived = reduce(&mut state, Command::LocationChanged(P0, docs.clone()));
    assert_eq!(
        arrived,
        [
            Effect::SubmitTask(TaskSpec {
                key: TaskKey::Describe(P0),
                generation: 1,
                kind: TaskKind::Describe(docs.clone()),
                priority: Priority::High,
            }),
            Effect::SyncTree(Some(docs.clone())),
        ]
    );
    assert!(!state.panes[0].nav.navigating);
    assert_eq!(state.panes[0].location, docs);

    reduce(&mut state, Command::NavigationPending(P0));
    let offline = AppError::new(ErrorKind::Shell(0x8007_0035_u32 as i32), r"\\offline\share");
    assert!(reduce(&mut state, Command::NavigationFailed(P0, offline)).is_empty());
    assert!(!state.panes[0].nav.navigating);
    assert_eq!(state.panes[0].location, docs);
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::NavigationFailed,
            &[r"\\offline\share (셸 오류 0x80070035)"]
        )]
    );
}

/// BR-F-16 · 83: 다른 폴더로 이동해 취소된 이동은 안내 없음.
#[test]
fn a_cancelled_navigation_is_silent() {
    let mut state = new_state();
    reduce(&mut state, Command::NavigationPending(P0));
    reduce(
        &mut state,
        Command::NavigationFailed(P0, AppError::cancelled()),
    );
    assert!(!state.panes[0].nav.navigating);
    assert!(state.notices.is_empty());
}

/// 모르는 pane 의 명령은 무시 (U1 = pane 0 하나).
#[test]
fn commands_for_an_unknown_pane_are_ignored() {
    let other = PaneId(3);
    let mut state = new_state();
    for command in [
        Command::NavigationPending(other),
        Command::LocationChanged(other, folder(1, "x")),
        Command::NavigationFailed(other, AppError::io("x")),
        Command::NavigateRequested(other, folder(1, "x")),
        Command::OpenPathRequested(other, r"C:\".to_owned()),
        Command::IconsNeeded(other, vec![id(1)]),
    ] {
        let before = state.clone();
        assert!(
            reduce(&mut state, command.clone()).is_empty(),
            "{command:?}"
        );
        assert_eq!(state, before, "{command:?}");
    }
}

/// BR-F-80 · 구현 세부 9 · 10: 이동 요청 (트리 사용자 선택 등) → 같은 폴더면 생략 (식별자 비교), 다르면
/// `Navigate`. 2초 규칙은 화면 계층 (`TREE_SELECTION_WINDOW`).
#[test]
fn navigate_requests_skip_the_same_folder() {
    assert_eq!(TREE_SELECTION_WINDOW, Duration::from_secs(2));
    let mut state = new_state();
    assert!(reduce(&mut state, Command::NavigateRequested(P0, Location::ThisPc)).is_empty());
    let docs = folder(3, "Docs");
    assert_eq!(
        reduce(&mut state, Command::NavigateRequested(P0, docs.clone())),
        [Effect::Navigate(P0, docs.clone())]
    );
    reduce(&mut state, Command::LocationChanged(P0, docs));
    assert!(
        reduce(
            &mut state,
            Command::NavigateRequested(P0, folder(3, "문서"))
        )
        .is_empty()
    );
}

/// BR-F-83 · TV-07: 이동이 진행 중이면 마지막으로 마친 위치로 돌아가는 요청도 생략하지 않는다 (응답 없는
/// 경로로 가는 이동을 "다른 폴더로 이동" 으로 취소). 이동이 끝나면 다시 같은 폴더 생략.
#[test]
fn a_request_for_the_current_folder_cancels_a_pending_navigation() {
    let mut state = new_state();
    let docs = folder(3, "Docs");
    reduce(&mut state, Command::LocationChanged(P0, docs.clone()));
    reduce(&mut state, Command::NavigationPending(P0));
    assert!(!state.panes[0].already_at(&docs));
    assert_eq!(
        reduce(&mut state, Command::NavigateRequested(P0, docs.clone())),
        [Effect::Navigate(P0, docs.clone())]
    );
    assert!(
        state.panes[0].nav.navigating,
        "완료 이벤트 전까지 대기 상태 유지"
    );
    reduce(&mut state, Command::LocationChanged(P0, docs.clone()));
    assert!(state.panes[0].already_at(&docs));
    assert!(reduce(&mut state, Command::NavigateRequested(P0, docs)).is_empty());
}

/// BR-F-82 · 83: 이동 진행 중에 끝난 경로 해석이 마지막으로 마친 위치면 그 위치로 이동 (진행 중인 이동 취소).
#[test]
fn a_resolved_path_to_the_current_folder_cancels_a_pending_navigation() {
    let mut state = new_state();
    let docs = folder(3, "Docs");
    reduce(&mut state, Command::LocationChanged(P0, docs.clone()));
    reduce(&mut state, Command::NavigationPending(P0));
    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, r"C:\Docs".to_owned()),
    ));
    assert_eq!(
        finish(&mut state, &spec, resolved(docs.clone())),
        [Effect::Navigate(P0, docs)]
    );
}

/// 구현 세부 9: 이동 요청은 진행 중인 경로 해석을 취소하고 (새 이동이 대체), 늦게 온 해석 결과는 버린다.
#[test]
fn a_navigate_request_cancels_a_pending_path_resolution() {
    let mut state = new_state();
    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, r"\\offline\share".to_owned()),
    ));
    let docs = folder(3, "Docs");
    assert_eq!(
        reduce(&mut state, Command::NavigateRequested(P0, docs.clone())),
        [
            Effect::CancelTask(TaskKey::Pane(P0)),
            Effect::Navigate(P0, docs)
        ]
    );
    assert!(state.panes[0].nav.resolving.is_none());
    let late = resolved(folder(9, "share"));
    assert!(finish(&mut state, &spec, late).is_empty());
}

/// BR-F-82 · 06 · 구현 세부 10: 경로 문자열은 작업 스레드에서 해석 (`Pane(pane)` key, High, 앞뒤 공백 제거),
/// 300ms 넘으면 대기 표시, 성공한 위치만 `Navigate`.
#[test]
fn path_resolution_is_a_worker_task_and_only_success_navigates() {
    let mut state = new_state();
    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, "  D:\\문서  ".to_owned()),
    ));
    assert_eq!(spec.key, TaskKey::Pane(P0));
    assert_eq!(spec.kind, command_line_path(r"D:\문서"));
    assert_eq!(spec.priority, Priority::High);
    assert_eq!(
        state.panes[0]
            .nav
            .resolving
            .as_ref()
            .map(|r| r.text.as_str()),
        Some(r"D:\문서")
    );
    reduce(&mut state, Command::TaskSlow(spec.key, spec.generation));
    assert!(
        state.panes[0]
            .nav
            .resolving
            .as_ref()
            .is_some_and(|r| r.slow)
    );
    let target = folder(7, "문서");
    assert_eq!(
        finish(&mut state, &spec, resolved(target.clone())),
        [Effect::Navigate(P0, target)]
    );
    assert!(state.panes[0].nav.resolving.is_none());
}

/// BR-F-82 · 16: 해석 실패 → 안내 후 현재 위치 유지, 취소 → 안내 없음, 이미 그 위치 → 이동 생략, 빈 입력 →
/// 아무것도 안 함.
#[test]
fn failed_or_needless_path_resolutions_do_not_move() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::OpenPathRequested(P0, "   ".to_owned())).is_empty());

    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, r"Z:\없음".to_owned()),
    ));
    let failed = TaskOutcome::Failed(AppError::not_found(r"Z:\없음"));
    assert!(finish(&mut state, &spec, failed).is_empty());
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::OpenPathFailed,
            &[r"Z:\없음", text(StrKey::ErrorNotFound)]
        )]
    );
    assert_eq!(state.panes[0].location, Location::ThisPc);

    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, "x".to_owned()),
    ));
    assert!(
        finish(
            &mut state,
            &spec,
            TaskOutcome::Failed(AppError::cancelled())
        )
        .is_empty()
    );
    assert!(state.panes[0].nav.resolving.is_none());
    assert_eq!(banners(&state).len(), 1);

    let spec = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, "내 PC".to_owned()),
    ));
    assert!(finish(&mut state, &spec, resolved(Location::ThisPc)).is_empty());
}

/// BR-F-32 · 33: 새 경로 입력이 진행 중 해석을 대체 → 이전 해석 결과는 버리고 새 결과만 반영.
#[test]
fn a_newer_path_request_supersedes_the_older_one() {
    let mut state = new_state();
    let first = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, r"\\slow\share".to_owned()),
    ));
    let second = only_submit(&reduce(
        &mut state,
        Command::OpenPathRequested(P0, r"C:\Users".to_owned()),
    ));
    assert_eq!(second.key, first.key);
    assert!(second.generation > first.generation);
    assert!(finish(&mut state, &first, resolved(folder(1, "share"))).is_empty());
    let users = folder(2, "Users");
    assert_eq!(
        finish(&mut state, &second, resolved(users.clone())),
        [Effect::Navigate(P0, users)]
    );
}

// ---------- 칼럼뷰 아이콘 (BR-F-72, 리뷰 M4) ----------

/// 리뷰 M4 회귀 (아이콘 요청 교대): 스크롤로 두 화면을 오가며 요청이 서로 대체되어도 빠지는 항목이 없다.
/// 대체된 요청의 늦은 결과는 버리고, 다시 보이는 항목은 다시 요청한다.
#[test]
fn alternating_icon_requests_never_lose_items() {
    let (mut state, enumeration) = open_column_panel();
    finish(
        &mut state,
        &enumeration,
        TaskOutcome::Items((1..=4).map(item).collect(), true),
    );
    let first = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(1), id(2)]),
    ));
    let second = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(3), id(4)]),
    ));
    let third = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(1), id(2)]),
    ));
    assert_eq!(third.kind, TaskKind::Icons(vec![id(1), id(2)]));
    assert_eq!(third.priority, Priority::Low);

    finish(
        &mut state,
        &first,
        TaskOutcome::Icons(vec![(id(1), 11), (id(2), 12)]),
    );
    finish(
        &mut state,
        &second,
        TaskOutcome::Icons(vec![(id(3), 13), (id(4), 14)]),
    );
    assert!((1..=4).all(|n| icon_of(&state, n) == IconState::Unknown));
    assert_eq!(state.panes[0].icons.pending_icon_count(), 2);

    finish(
        &mut state,
        &third,
        TaskOutcome::Icons(vec![(id(1), 11), (id(2), 12)]),
    );
    let fourth = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(3), id(4)]),
    ));
    assert_eq!(fourth.kind, TaskKind::Icons(vec![id(3), id(4)]));
    finish(
        &mut state,
        &fourth,
        TaskOutcome::Icons(vec![(id(3), 13), (id(4), 14)]),
    );
    let icons: Vec<IconState> = (1..=4).map(|n| icon_of(&state, n)).collect();
    assert_eq!(
        icons,
        [
            IconState::Known(11),
            IconState::Known(12),
            IconState::Known(13),
            IconState::Known(14),
        ]
    );
    assert_eq!(state.panes[0].icons.pending_icon_count(), 0);
    assert!(
        reduce(
            &mut state,
            Command::IconsNeeded(P0, (1..=4).map(id).collect())
        )
        .is_empty()
    );
}

/// BR-F-72 · 리뷰 M4: 요청 = 보이는 행 중 아이콘 없는 항목 전체 (진행 중 요청에 든 항목도 다시 담음, 중복
/// 제거). 진행 중 요청이 모두 덮으면 새로 내지 않음.
#[test]
fn icon_requests_cover_every_visible_item_without_an_icon() {
    let (mut state, _) = open_column_panel();
    reduce(&mut state, Command::IconsNeeded(P0, vec![id(1), id(2)]));
    assert!(
        reduce(
            &mut state,
            Command::IconsNeeded(P0, vec![id(2), id(1), id(2)])
        )
        .is_empty()
    );
    assert!(reduce(&mut state, Command::IconsNeeded(P0, vec![id(1)])).is_empty());
    let next = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(2), id(3), id(3)]),
    ));
    assert_eq!(next.kind, TaskKind::Icons(vec![id(2), id(3)]));
    let column = &state.panes[0].icons;
    assert!(column.is_icon_pending(&id(2)) && column.is_icon_pending(&id(3)));
    assert!(!column.is_icon_pending(&id(1)));
    assert!(reduce(&mut state, Command::IconsNeeded(P0, Vec::new())).is_empty());
}

/// BR-F-72 · 구현 세부 11: 요청이 끝나면 (완료 · 실패 · 취소) 대기 목록을 비운다. 못 찾은 항목 · 실패 = 기본
/// 아이콘 (다시 요청하지 않음), 취소 = 아직 모름 (다시 보이면 다시 요청).
#[test]
fn ending_an_icon_request_clears_the_pending_list() {
    let (mut state, _) = open_column_panel();
    let found = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(1), id(2)]),
    ));
    finish(&mut state, &found, TaskOutcome::Icons(vec![(id(1), 3)]));
    assert_eq!(icon_of(&state, 1), IconState::Known(3));
    assert_eq!(icon_of(&state, 2), IconState::UseDefault);

    let failed = only_submit(&reduce(&mut state, Command::IconsNeeded(P0, vec![id(3)])));
    finish(
        &mut state,
        &failed,
        TaskOutcome::Failed(AppError::io("아이콘")),
    );
    assert_eq!(icon_of(&state, 3), IconState::UseDefault);

    let cancelled = only_submit(&reduce(&mut state, Command::IconsNeeded(P0, vec![id(4)])));
    finish(&mut state, &cancelled, TaskOutcome::Cancelled);
    assert_eq!(icon_of(&state, 4), IconState::Unknown);
    assert_eq!(state.panes[0].icons.pending_icon_count(), 0);

    let again = only_submit(&reduce(
        &mut state,
        Command::IconsNeeded(P0, vec![id(1), id(2), id(3), id(4)]),
    ));
    assert_eq!(again.kind, TaskKind::Icons(vec![id(4)]));
}

/// BR-F-72: 열거 중 얻은 아이콘 인덱스가 먼저. 아이콘 요청은 칼럼뷰 pane 에서만 (기본 보기는 셸이 그림).
#[test]
fn enumeration_icons_win_and_requests_need_the_column_panel() {
    let (state, _) = open_column_panel();
    let with_icon = Item {
        icon: Some(7),
        ..item(1)
    };
    assert_eq!(state.panes[0].icons.icon(&with_icon), IconState::Known(7));

    let mut explorer = new_state();
    assert!(reduce(&mut explorer, Command::IconsNeeded(P0, vec![id(1)])).is_empty());
    assert_eq!(explorer.panes[0].icons.pending_icon_count(), 0);
}

// ---------- 기술 검증 (BR-F-75, 리뷰 M5, debug 전용) ----------

/// BR-F-75 · 리뷰 M5 회귀 (검증 결과 폐기): 검증도 `Verify(TvId)` 세대를 받아 결과가 수용된다 → 완료 배너 +
/// 보고서 효과. 제출하지 않은 검증의 결과는 버림.
#[cfg(debug_assertions)]
#[test]
fn verification_results_are_accepted_not_discarded() {
    let mut state = new_state();
    let spec = only_submit(&reduce(&mut state, Command::RunVerification(TvId::Tv03)));
    assert_eq!(spec.key, TaskKey::Verify(TvId::Tv03));
    assert_eq!(spec.kind, TaskKind::Verification(TvId::Tv03));
    assert_eq!(spec.priority, Priority::High);
    let mut result = VerificationResult::new(TvId::Tv03);
    result.outcome = Outcome::Pass;
    assert_eq!(
        finish(&mut state, &spec, TaskOutcome::Verified(result.clone())),
        [Effect::WriteVerificationReport(vec![result.clone()])]
    );
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::VerificationDone,
            &["TV-03", TvId::Tv03.title(), "Pass"]
        )]
    );
    let stray = TaskOutcome::Verified(VerificationResult::new(TvId::Tv05));
    assert!(
        reduce(
            &mut state,
            Command::TaskFinished(TaskKey::Verify(TvId::Tv05), 1, stray)
        )
        .is_empty()
    );
}

/// BR-F-75: 같은 TV 를 다시 실행하면 이전 실행 결과는 버리고, 다른 TV 와는 서로 대체하지 않는다. 실행
/// 실패는 안내, 취소는 안내 없음.
#[cfg(debug_assertions)]
#[test]
fn rerunning_a_verification_supersedes_only_that_tv() {
    let mut state = new_state();
    let old = only_submit(&reduce(&mut state, Command::RunVerification(TvId::Tv04)));
    let other = only_submit(&reduce(&mut state, Command::RunVerification(TvId::Tv07)));
    let new = only_submit(&reduce(&mut state, Command::RunVerification(TvId::Tv04)));
    let result = |id| TaskOutcome::Verified(VerificationResult::new(id));
    assert!(finish(&mut state, &old, result(TvId::Tv04)).is_empty());
    assert_eq!(finish(&mut state, &other, result(TvId::Tv07)).len(), 1);
    assert_eq!(finish(&mut state, &new, result(TvId::Tv04)).len(), 1);

    let failing = only_submit(&reduce(&mut state, Command::RunVerification(TvId::Tv01)));
    finish(
        &mut state,
        &failing,
        TaskOutcome::Failed(AppError::io("측정")),
    );
    assert!(
        banners(&state)
            .contains(&"TV-01 검증을 실행하지 못했습니다: 측정 (입출력 오류)".to_owned())
    );
}

// ---------- 휴지통 (BR-F-50 ~ 52, 리뷰 H7) ----------

/// BR-F-50 · 리뷰 H7 회귀 (삭제 중 재삭제): 삭제마다 고유 `Op` key (High) 로 제출해 두 결과를 모두 받고, 되돌릴
/// 기록 = 나중에 끝난 삭제. 빈 삭제 요청은 아무것도 안 함.
#[test]
fn deleting_again_while_a_delete_runs_keeps_both_results() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::RecycleRequested(Vec::new())).is_empty());
    let a = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(1)])));
    let b = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(2)])));
    assert!(a.key.is_file_op() && b.key.is_file_op());
    assert_ne!(a.key, b.key);
    // U3: `RecycleRequested` = `FileOpRequested(Recycle)` 별칭 (출처 = 활성 pane · 명령 모음).
    assert_eq!(
        a.kind,
        TaskKind::FileOp(FileOpRequest {
            kind: FileOpKind::Recycle,
            items: vec![id(1)],
            target: None,
            origin: OpOrigin {
                pane: PaneId(0),
                surface: Surface::CommandBar,
            },
        })
    );
    assert_eq!(a.priority, Priority::High);
    assert_eq!(state.recycle.deleting, [a.key, b.key]);
    assert_eq!(state.ops.winder.len(), 2);

    let done = |n| TaskOutcome::Completed(CompletedOp::Recycled(record(n)));
    finish(&mut state, &a, done(1));
    assert_eq!(state.recycle.last, Some(record(1)));
    finish(&mut state, &b, done(2));
    assert_eq!(state.recycle.last, Some(record(2)));
    assert!(state.recycle.deleting.is_empty());
    assert!(state.ops.winder.is_empty());
    // U3 BR-O-35: 완료는 안내 없음 (U1 의 "n개 항목을 휴지통으로 보냈습니다" 배너 대체).
    assert!(banners(&state).is_empty());
}

/// BR-F-37 · U3 BR-O-35: 삭제 실패는 이전 기록을 그대로 두고, 시작 전 실패 (원본 사라짐) 만 배너
/// `OpNotStarted` (그 밖 실패는 Windows 대화상자가 이미 알려 로그만). 지워진 항목이 없으면 기록하지 않음.
#[test]
fn a_failed_or_empty_delete_keeps_the_previous_record() {
    let mut state = new_state();
    state.recycle.last = Some(record(1));
    let failed = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(2)])));
    finish(
        &mut state,
        &failed,
        TaskOutcome::Failed(AppError::io("잠긴 파일")),
    );
    assert_eq!(state.recycle.last, Some(record(1)));
    assert!(banners(&state).is_empty());
    let gone = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(2)])));
    finish(
        &mut state,
        &gone,
        TaskOutcome::Failed(winder_core::fileop::not_started("원본 없음")),
    );
    assert_eq!(state.recycle.last, Some(record(1)));
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::OpNotStarted,
            &["원본 없음 (찾을 수 없음)"]
        )]
    );
    let empty = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(3)])));
    let nothing = RecycledRecord {
        items: Vec::new(),
        started_at_ms: 1,
    };
    finish(
        &mut state,
        &empty,
        TaskOutcome::Completed(CompletedOp::Recycled(nothing)),
    );
    assert_eq!(state.recycle.last, Some(record(1)));
}

/// BR-F-51 · 구현 세부 12: 되돌리기 = 마지막 기록으로 복원 작업 (`Op` key) 제출, 복원 중 되돌리기는 무시,
/// 기록이 없으면 아무것도 안 함.
#[test]
fn undo_submits_one_restore_at_a_time() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::UndoRecycle).is_empty());
    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    assert!(restore.key.is_file_op());
    assert_eq!(restore.kind, TaskKind::RecycleRestore(record(1)));
    assert_eq!(state.recycle.restoring, Some(restore.key));
    assert!(reduce(&mut state, Command::UndoRecycle).is_empty());
}

/// BR-F-51 · 52 · 구현 세부 12: 복원 결과 - 찾지 못한 항목은 기록에서 빠지고 실패한 항목은 남아 다시 시도,
/// 일부만 복원되면 "n개 중 m개를 복원했어요".
#[test]
fn not_found_items_leave_the_record_and_failed_items_stay() {
    let mut state = new_state();
    state.recycle.last = Some(two_item_record());
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    let report = RestoreReport {
        record: two_item_record(),
        results: vec![
            ItemRestore::NotFound,
            ItemRestore::Failed("사용 중".to_owned()),
        ],
    };
    finish(&mut state, &restore, TaskOutcome::Restored(report));
    assert_eq!(state.recycle.restoring, None);
    let mut retry = record(2);
    retry.started_at_ms = two_item_record().started_at_ms;
    assert_eq!(state.recycle.last, Some(retry.clone()));
    assert_eq!(banners(&state), ["2개 중 0개를 복원했어요"]);

    let again = only_submit(&reduce(&mut state, Command::UndoRecycle));
    let report = RestoreReport {
        record: retry,
        results: vec![ItemRestore::Restored],
    };
    finish(&mut state, &again, TaskOutcome::Restored(report));
    assert_eq!(state.recycle.last, None);
    assert_eq!(banners(&state), ["1개 항목을 복원했어요"]);
}

/// BR-F-52: 모두 찾지 못하면 안내 ("휴지통에서 찾을 수 없어 복원하지 못했어요"), 기록 없음.
#[test]
fn nothing_found_in_the_recycle_bin_is_reported() {
    let mut state = new_state();
    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    let report = RestoreReport {
        record: record(1),
        results: vec![ItemRestore::NotFound],
    };
    finish(&mut state, &restore, TaskOutcome::Restored(report));
    assert_eq!(state.recycle.last, None);
    assert_eq!(banners(&state), [text(StrKey::RestoreNotFound)]);
}

/// 구현 세부 12: 복원 결과는 기록이 그대로일 때만 반영 (복원 중 새 삭제가 끝나면 새 기록 유지).
#[test]
fn a_restore_result_applies_only_to_the_same_record() {
    let mut state = new_state();
    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    let delete = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(2)])));
    finish(
        &mut state,
        &delete,
        TaskOutcome::Completed(CompletedOp::Recycled(record(2))),
    );
    let report = RestoreReport {
        record: record(1),
        results: vec![ItemRestore::Restored],
    };
    finish(&mut state, &restore, TaskOutcome::Restored(report));
    assert_eq!(state.recycle.last, Some(record(2)));
    assert_eq!(state.recycle.restoring, None);
}

/// BR-F-51: 복원 작업 자체가 실패하면 기록을 남겨 다시 시도할 수 있다 (취소도 기록 유지).
#[test]
fn a_failed_restore_keeps_the_record() {
    let mut state = new_state();
    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    finish(
        &mut state,
        &restore,
        TaskOutcome::Failed(AppError::io("휴지통 열거")),
    );
    assert_eq!(state.recycle.last, Some(record(1)));
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::RestoreFailed,
            &["휴지통 열거 (입출력 오류)"]
        )]
    );
    let again = only_submit(&reduce(&mut state, Command::UndoRecycle));
    finish(&mut state, &again, TaskOutcome::Cancelled);
    assert_eq!(state.recycle.last, Some(record(1)));
    assert_eq!(state.recycle.restoring, None);
}

// ---------- 배너 · 실행 단축키 (BR-F-41 · 42 · 44, 구현 세부 9 · 13) ----------

/// 구현 세부 13: 배너는 종류마다 최신 1개, 바꿔 끼우면 새 `NoticeId`. 종류가 다르면 함께 표시.
#[test]
fn one_banner_per_kind_with_a_new_id_when_replaced() {
    let mut state = new_state();
    let mismatch = NoticeKind::HotkeyPathMismatch {
        registered: r"D:\Old\winder.exe".to_owned(),
        current: r"C:\New\winder.exe".to_owned(),
    };
    reduce(&mut state, Command::HotkeyNotice(Some(mismatch.clone())));
    let first_id = state.notices[0].0;
    reduce(&mut state, Command::HotkeyNotice(Some(mismatch)));
    assert_eq!(state.notices.len(), 1);
    assert_ne!(state.notices[0].0, first_id);

    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    let report = RestoreReport {
        record: record(1),
        results: vec![ItemRestore::Restored],
    };
    finish(&mut state, &restore, TaskOutcome::Restored(report));
    reduce(&mut state, Command::NavigationFailed(P0, AppError::io("x")));
    assert_eq!(
        banners(&state),
        [
            text_with(StrKey::HotkeyPathMismatch, &[r"D:\Old\winder.exe"]),
            text_with(StrKey::NavigationFailed, &["x (입출력 오류)"]),
        ]
    );
}

/// BR-F-44 · 구현 세부 9: 경로 불일치 배너를 닫으면 그 쌍을 저장 (다시 안내 안 함), 다른 배너는 저장 없음,
/// 바뀌어 사라진 번호는 무시. `HotkeyNotice(None)` 은 경로 불일치 배너를 내린다.
#[test]
fn dismissing_the_path_mismatch_banner_saves_the_pair() {
    let mut state = new_state();
    let mismatch = NoticeKind::HotkeyPathMismatch {
        registered: r"D:\Old\winder.exe".to_owned(),
        current: r"C:\New\winder.exe".to_owned(),
    };
    reduce(&mut state, Command::HotkeyNotice(Some(mismatch.clone())));
    let stale_id = state.notices[0].0;
    reduce(&mut state, Command::HotkeyNotice(Some(mismatch.clone())));
    assert!(reduce(&mut state, Command::NoticeDismissed(stale_id)).is_empty());
    let current_id = state.notices[0].0;
    assert_eq!(
        reduce(&mut state, Command::NoticeDismissed(current_id)),
        [Effect::SaveNoticeDismissal(NoticeDismissal {
            registered: r"D:\Old\winder.exe".to_owned(),
            current: r"C:\New\winder.exe".to_owned(),
        })]
    );
    assert!(state.notices.is_empty());

    reduce(&mut state, Command::NavigationFailed(P0, AppError::io("x")));
    let message_id = state.notices[0].0;
    assert!(reduce(&mut state, Command::NoticeDismissed(message_id)).is_empty());
    assert!(state.notices.is_empty());

    reduce(&mut state, Command::HotkeyNotice(Some(mismatch)));
    assert!(reduce(&mut state, Command::HotkeyNotice(None)).is_empty());
    assert!(state.notices.is_empty());
}

/// 구현 세부 9: 켜기 · 조합 변경 · 끄기 요청 → `ApplyHotkey` 효과 (실행은 서비스), 결과 → 상태 저장 + 안내.
/// 켜기 성공은 경로 불일치 배너를 내린다.
#[test]
fn hotkey_toggles_go_to_the_service_and_results_are_shown() {
    let mut state = new_state();
    let combo: HotkeyCombo = "Ctrl+Shift+F5".parse().unwrap();
    assert_eq!(
        reduce(&mut state, Command::HotkeyToggle(Some(combo))),
        [Effect::ApplyHotkey(Some(combo))]
    );
    assert_eq!(
        reduce(&mut state, Command::HotkeyToggle(None)),
        [Effect::ApplyHotkey(None)]
    );

    reduce(
        &mut state,
        Command::HotkeyNotice(Some(NoticeKind::HotkeyPathMismatch {
            registered: r"D:\Old\winder.exe".to_owned(),
            current: r"C:\New\winder.exe".to_owned(),
        })),
    );
    for (status, text) in [
        (HotkeyStatus::Ok, text(StrKey::HotkeyEnabled).to_owned()),
        (HotkeyStatus::Off, text(StrKey::HotkeyDisabled).to_owned()),
        (
            HotkeyStatus::HotkeyTaken { combo },
            text_with(StrKey::HotkeyTakenNotice, &["Ctrl+Shift+F5"]),
        ),
        (
            HotkeyStatus::ChangedByOther {
                value: r"C:\Tools\tray.exe".to_owned(),
            },
            text_with(StrKey::HotkeyChangedByOtherNotice, &[r"C:\Tools\tray.exe"]),
        ),
        (
            HotkeyStatus::AgentNotRunning,
            text(StrKey::HotkeyStatusAgentNotRunning).to_owned(),
        ),
    ] {
        assert!(reduce(&mut state, Command::HotkeyToggled(Ok(status.clone()))).is_empty());
        assert_eq!(state.hotkey, Some(status));
        assert_eq!(banners(&state), [text]);
    }
}

/// 켜기 · 끄기 오류는 안내하고 상태는 그대로 (취소는 안내 없음, BR-F-16).
#[test]
fn hotkey_errors_are_reported_without_changing_the_status() {
    let mut state = new_state();
    reduce(&mut state, Command::HotkeyToggled(Ok(HotkeyStatus::Ok)));
    reduce(
        &mut state,
        Command::HotkeyToggled(Err(AppError::io("자동 시작 값 확인 실패"))),
    );
    assert_eq!(state.hotkey, Some(HotkeyStatus::Ok));
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::HotkeyChangeFailed,
            &["자동 시작 값 확인 실패 (입출력 오류)"]
        )]
    );
    reduce(
        &mut state,
        Command::HotkeyToggled(Err(AppError::cancelled())),
    );
    assert_eq!(banners(&state).len(), 1);
}

// ---------- 테마 · DPI · 종료 ----------

/// BR-F-61: 시스템 색 변경 알림 → 바뀌었을 때만 `ApplyTheme`.
#[test]
fn theme_changes_apply_only_when_different() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::ThemeChanged(ThemeInfo::default())).is_empty());
    let changed = ThemeInfo {
        dark: false,
        accent: Rgb::new(0x88, 0x17, 0x98),
        high_contrast: true,
        accent_on_title_bar: true,
    };
    assert_eq!(
        reduce(&mut state, Command::ThemeChanged(changed)),
        [Effect::ApplyTheme(changed)]
    );
    assert_eq!(state.theme, changed);
    assert!(reduce(&mut state, Command::ThemeChanged(changed)).is_empty());
}

/// NFR-15: 창 DPI 보관 (0 은 무시), 닫기 = 정상 종료 (종료 코드 0).
#[test]
fn dpi_changes_and_closing() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::DpiChanged(144)).is_empty());
    assert_eq!(state.dpi, 144);
    reduce(&mut state, Command::DpiChanged(0));
    assert_eq!(state.dpi, 144);
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [Effect::Exit(ExitCode::Normal)]
    );
}

// ========== U2 navigation (N8): 흐름 1 ~ 15, U1 미결 2 회귀, NFR-06 자동 완성 ==========

fn shitem(name: &str) -> Vec<u8> {
    let mut bytes = u16::try_from(name.len() + 2)
        .unwrap()
        .to_le_bytes()
        .to_vec();
    bytes.extend_from_slice(name.as_bytes());
    bytes
}

/// 구간 이름으로 만든 절대 PIDL (첫 구간 "PC" = 내 PC 역할).
fn pidl(names: &[&str]) -> ItemId {
    let segments: Vec<Vec<u8>> = names.iter().map(|n| shitem(n)).collect();
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap()
}

fn at(names: &[&str]) -> Location {
    Location::Item {
        id: pidl(names),
        name: names.last().copied().unwrap_or("").to_owned(),
    }
}

fn submits(effects: &[Effect]) -> Vec<TaskSpec> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) => Some(spec.clone()),
            _ => None,
        })
        .collect()
}

/// 효과 중 `key` 제출 (정확히 1개).
fn submit_of(effects: &[Effect], key: TaskKey) -> TaskSpec {
    let found: Vec<TaskSpec> = submits(effects)
        .into_iter()
        .filter(|s| s.key == key)
        .collect();
    assert_eq!(found.len(), 1, "{key:?} in {effects:?}");
    found[0].clone()
}

fn count_submits(effects: &[Effect], key: TaskKey) -> usize {
    submits(effects).iter().filter(|s| s.key == key).count()
}

fn navigations(effects: &[Effect]) -> Vec<Location> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Navigate(_, location) => Some(location.clone()),
            _ => None,
        })
        .collect()
}

/// 기본 보기 이동 완료까지 (`NavigationPending` → `LocationChanged`).
fn complete(state: &mut WindowState, location: &Location) -> Vec<Effect> {
    let mut effects = reduce(state, Command::NavigationPending(P0));
    effects.extend(reduce(
        state,
        Command::LocationChanged(P0, location.clone()),
    ));
    effects
}

/// Winder 요청 이동 + 완료.
fn go(state: &mut WindowState, location: &Location) {
    let effects = reduce(state, Command::NavigateRequested(P0, location.clone()));
    assert_eq!(navigations(&effects), std::slice::from_ref(location));
    complete(state, location);
}

/// 지금 위치의 위치 표시 작업 결과 (구간 = 위치 앞부분, 편집 문자열).
fn describe(state: &mut WindowState, effects: &[Effect], edit_text: &str) {
    let spec = submit_of(effects, TaskKey::Describe(P0));
    let TaskKind::Describe(Location::Item { id, .. }) = &spec.kind else {
        panic!("{spec:?}");
    };
    let crumbs = id
        .prefixes()
        .unwrap()
        .into_iter()
        .enumerate()
        .map(|(i, id)| Crumb {
            id,
            name: format!("구간 {i}"),
        })
        .collect();
    let described = TaskOutcome::Described(
        Description {
            crumbs,
            edit_text: edit_text.to_owned(),
        },
        FolderCaps::default(),
    );
    assert!(finish(state, &spec, described).is_empty());
}

fn back_titles(state: &WindowState) -> Vec<String> {
    state.panes[0].history.back().map(|e| e.title()).collect()
}

fn forward_titles(state: &WindowState) -> Vec<String> {
    state.panes[0]
        .history
        .forward()
        .map(|e| e.title())
        .collect()
}

/// 로컬 C · 이동식 D · 원격 N 드라이브 표.
fn known_drives(state: &mut WindowState) {
    let mut drives = DriveKinds::new();
    drives.set('C', DriveKind::Local);
    drives.set('D', DriveKind::Removable);
    drives.set('N', DriveKind::Remote);
    reduce(state, Command::DriveKindsChanged(drives));
}

/// `C:\work` 에 도착하고 위치 표시까지 받은 상태.
fn at_work() -> (WindowState, Location) {
    let mut state = new_state();
    let work = at(&["PC", "C:", "work"]);
    let effects = reduce(&mut state, Command::NavigateRequested(P0, work.clone()));
    assert_eq!(navigations(&effects), std::slice::from_ref(&work));
    let arrived = complete(&mut state, &work);
    describe(&mut state, &arrived, r"C:\work");
    (state, work)
}

// ---------- 흐름 1: 주소 입력 → 해석 → 이동 (BR-N-01 ~ 05, AC-01-2 · AC-01-3) ----------

/// BR-N-02 · 03 · AC-01-2: 주소 제출 = `Pane` key 해석 작업 (기준 = pane 위치), 폴더 결과 = 이동 + 기록 추가.
#[test]
fn a_submitted_address_is_resolved_against_the_pane_location() {
    let (mut state, work) = at_work();
    let effects = reduce(
        &mut state,
        Command::AddressSubmitted(P0, r#"  "..\docs"  "#.to_owned()),
    );
    let spec = submit_of(&effects, TaskKey::Pane(P0));
    assert_eq!(
        spec.kind,
        TaskKind::ResolvePath(ResolveRequest {
            text: r"..\docs".to_owned(),
            base: Some(work.clone()),
        })
    );
    assert_eq!(spec.priority, Priority::High);
    let resolve = state.panes[0].nav.resolving.clone().unwrap();
    assert_eq!(resolve.purpose, ResolvePurpose::Address);
    assert_eq!(state.panes[0].address.mode, AddressMode::Display);

    let docs = at(&["PC", "C:", "docs"]);
    let effects = finish(&mut state, &spec, resolved(docs.clone()));
    assert_eq!(effects, [Effect::Navigate(P0, docs.clone())]);
    assert_eq!(
        state.panes[0].nav.pending,
        Some(PendingNav {
            target: docs.clone(),
            kind: NavKind::Normal,
        })
    );
    complete(&mut state, &docs);
    assert_eq!(state.panes[0].location, docs);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "work"]);
}

/// BR-N-04: 파일 = 상위 폴더로 이동 + 도착 뒤 선택 (실행 안 함), 이미 그 폴더면 이동 없이 선택만.
#[test]
fn a_file_path_opens_its_folder_and_selects_the_file() {
    let (mut state, work) = at_work();
    let report = pidl(&["PC", "C:", "work", "report.docx"]);
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\work\report.docx".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    let file = TaskOutcome::Resolved(ResolvedTarget::File {
        parent: work.clone(),
        item: report.clone(),
    });
    assert_eq!(
        finish(&mut state, &spec, file),
        [Effect::SelectItem(P0, report.clone())]
    );

    let other = pidl(&["PC", "C:", "docs", "a.txt"]);
    let docs = at(&["PC", "C:", "docs"]);
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\docs\a.txt".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    let file = TaskOutcome::Resolved(ResolvedTarget::File {
        parent: docs.clone(),
        item: other.clone(),
    });
    assert_eq!(
        finish(&mut state, &spec, file),
        [Effect::Navigate(P0, docs.clone())]
    );
    assert_eq!(state.panes[0].nav.select_after, Some(other.clone()));
    let arrived = complete(&mut state, &docs);
    assert!(arrived.contains(&Effect::SelectItem(P0, other)));
    assert_eq!(state.panes[0].nav.select_after, None);
}

/// BR-N-04 · AC-01-3: 해석 실패 = 위치 유지 + 경로 없음 배너 + 편집 유지 (입력 보관), 취소 = 아무것도 안 함.
/// 다른 스킴 = 해석 없이 거부, 빈 입력 = 편집 종료만.
#[test]
fn a_failed_address_keeps_the_location_and_the_edit() {
    let (mut state, work) = at_work();
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\없는 폴더".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    let failed = TaskOutcome::Failed(AppError::not_found(r"C:\없는 폴더"));
    assert!(finish(&mut state, &spec, failed).is_empty());
    assert_eq!(state.panes[0].location, work);
    assert_eq!(
        banners(&state),
        [text_with(StrKey::PathNotFound, &[r"C:\없는 폴더"])]
    );
    assert_eq!(state.panes[0].address.mode, AddressMode::Edit);
    assert_eq!(
        state.panes[0].address.failed_text.as_deref(),
        Some(r"C:\없는 폴더")
    );

    let spec = submit_of(
        &reduce(&mut state, Command::AddressSubmitted(P0, "x".to_owned())),
        TaskKey::Pane(P0),
    );
    assert_eq!(state.panes[0].address.failed_text, None);
    assert!(finish(&mut state, &spec, TaskOutcome::Cancelled).is_empty());
    assert_eq!(state.panes[0].address.mode, AddressMode::Display);

    let effects = reduce(
        &mut state,
        Command::AddressSubmitted(P0, "https://example.com".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::Pane(P0)), 0);
    assert_eq!(
        banners(&state),
        [text_with(StrKey::PathNotFound, &["https://example.com"])]
    );
    assert_eq!(state.panes[0].address.mode, AddressMode::Edit);

    assert!(reduce(&mut state, Command::AddressSubmitted(P0, "  ".to_owned())).is_empty());
    assert_eq!(state.panes[0].address.mode, AddressMode::Display);
}

/// BR-N-05: 편집 시작 때 보여 준 문자열 그대로 제출 = 해석 안 함 (이동 진행 중이면 마친 위치로 이동 = 취소).
#[test]
fn submitting_the_shown_text_does_not_resolve() {
    let (mut state, work) = at_work();
    assert_eq!(state.panes[0].address.edit_text(&work), r"C:\work");
    assert!(
        reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\work".to_owned())
        )
        .is_empty()
    );
    reduce(&mut state, Command::NavigationPending(P0));
    let effects = reduce(
        &mut state,
        Command::AddressSubmitted(P0, r" C:\work ".to_owned()),
    );
    assert_eq!(effects, [Effect::Navigate(P0, work)]);
}

// ---------- 흐름 2: breadcrumb · 구간 하위 폴더 메뉴 (BR-N-06 ~ 08) ----------

/// BR-N-06 · 07: 도착마다 위치 표시 작업 (`Describe` key), 결과는 그 위치의 표시로 보관. 결과 전 = 표시 이름.
#[test]
fn every_arrival_describes_the_location() {
    let mut state = new_state();
    let work = at(&["PC", "C:", "work"]);
    let arrived = complete(&mut state, &work);
    let spec = submit_of(&arrived, TaskKey::Describe(P0));
    assert_eq!(spec.kind, TaskKind::Describe(work.clone()));
    assert_eq!(state.panes[0].address.edit_text(&work), "work");
    describe(&mut state, &arrived, r"C:\work");
    let description = state.panes[0].address.description_for(&work).unwrap();
    assert_eq!(description.crumbs.len(), 3);
    assert_eq!(description.crumbs[2].id, pidl(&["PC", "C:", "work"]));
    let docs = at(&["PC", "C:", "docs"]);
    assert_eq!(state.panes[0].address.description_for(&docs), None);
    let again = complete(&mut state, &work);
    assert_eq!(count_submits(&again, TaskKey::Describe(P0)), 1);
}

/// BR-N-08: 구간 `>` = 그 구간 하위 폴더 열거 (zip 제외), 결과 이름순, 실패 = 안내 1줄, 닫기 = 취소.
#[test]
fn the_crumb_menu_lists_subfolders_by_name() {
    let (mut state, _) = at_work();
    assert!(reduce(&mut state, Command::CrumbMenuRequested(P0, 9)).is_empty());
    let effects = reduce(&mut state, Command::CrumbMenuRequested(P0, 1));
    let spec = submit_of(&effects, TaskKey::CrumbMenu(P0));
    let TaskKind::ListSubfolders { of, include_zip } = &spec.kind else {
        panic!("{spec:?}");
    };
    assert!(!include_zip);
    assert!(
        matches!(of, ListTarget::Location(Location::Item { id, .. }) if *id == pidl(&["PC", "C:"]))
    );
    let menu = state.panes[0].address.crumb_menu.clone().unwrap();
    assert_eq!((menu.index, menu.entries, menu.failed), (1, None, false));

    let folder = |name: &str| Item {
        id: pidl(&["PC", "C:", name]),
        name: name.to_owned(),
        is_folder: true,
        icon: None,
        file_name: Some(name.to_owned()),
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(true),
    };
    let found = TaskOutcome::Subfolders(vec![folder("windows"), folder("Users"), folder("apps")]);
    finish(&mut state, &spec, found);
    let names: Vec<String> = state.panes[0]
        .address
        .crumb_menu
        .as_ref()
        .and_then(|m| m.entries.clone())
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert_eq!(names, ["apps", "Users", "windows"]);

    let spec = submit_of(
        &reduce(&mut state, Command::CrumbMenuRequested(P0, 0)),
        TaskKey::CrumbMenu(P0),
    );
    finish(&mut state, &spec, TaskOutcome::Failed(AppError::io("x")));
    assert!(state.panes[0].address.crumb_menu.as_ref().unwrap().failed);

    reduce(&mut state, Command::CrumbMenuRequested(P0, 2));
    assert_eq!(
        reduce(&mut state, Command::CrumbMenuClosed(P0)),
        [Effect::CancelTask(TaskKey::CrumbMenu(P0))]
    );
    assert_eq!(state.panes[0].address.crumb_menu, None);
}

// ---------- 흐름 3: 자동 완성 (BR-N-09 · 62, NFR-06 로컬만) ----------

/// BR-N-09: 로컬 상위 = 하위 폴더 열거 1회 (zip 포함, 상위 부분 해석 = 기준 위치), 같은 상위 (대소문자 무시) 면
/// 작업 없이 재사용, 후보 = 끝부분으로 시작하는 이름순. 편집 종료 = 취소 · 초기화.
#[test]
fn completion_lists_local_subfolders_once_per_parent() {
    let (mut state, work) = at_work();
    known_drives(&mut state);
    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"C:\Us".to_owned()),
    );
    let spec = submit_of(&effects, TaskKey::Complete(P0));
    assert_eq!(
        spec.kind,
        TaskKind::ListSubfolders {
            of: ListTarget::Path(ResolveRequest {
                text: r"C:\".to_owned(),
                base: Some(work.clone()),
            }),
            include_zip: true,
        }
    );
    assert_eq!(state.panes[0].address.mode, AddressMode::Edit);
    assert!(state.panes[0].address.completion.loading);

    let folder = |name: &str| Item {
        id: pidl(&["PC", "C:", name]),
        name: name.to_owned(),
        is_folder: true,
        icon: None,
        file_name: Some(name.to_owned()),
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(true),
    };
    let found = TaskOutcome::Subfolders(vec![folder("Windows"), folder("users"), folder("Utils")]);
    finish(&mut state, &spec, found);
    let completion = &state.panes[0].address.completion;
    assert!(!completion.loading);
    let names: Vec<&str> = completion
        .candidates()
        .iter()
        .map(|i| i.match_name())
        .collect();
    assert_eq!(names, ["users"]);

    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"c:\U".to_owned()),
    );
    assert!(effects.is_empty(), "같은 상위 = 재사용: {effects:?}");
    let names: Vec<String> = state.panes[0]
        .address
        .completion
        .candidates()
        .iter()
        .map(|i| i.match_name().to_owned())
        .collect();
    assert_eq!(names, ["users", "Utils"]);

    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"C:\Users\a".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::Complete(P0)), 1);
    assert_eq!(
        reduce(&mut state, Command::AddressEditEnded(P0)),
        [Effect::CancelTask(TaskKey::Complete(P0))]
    );
    assert_eq!(state.panes[0].address.completion.parent_text, None);
    assert_eq!(state.panes[0].address.mode, AddressMode::Display);
}

/// NFR-06 · BR-N-62: 네트워크 상위 입력 사례별 자동 완성 작업 제출 0건, 로컬 1건.
#[test]
fn completion_never_lists_network_parents() {
    let cases: [(&str, usize); 10] = [
        (r"\\server\share\x", 0),
        ("//server/share/x", 0),
        (r"N:\공유\x", 0),
        (r"shell:Downloads\x", 0),
        (r"file:///C:/x/y", 0),
        (r"https://example.com/x", 0),
        ("work", 0),
        (r"C:\work\x", 1),
        (r"D:\사진\x", 1),
        (r"sub\x", 1),
    ];
    for (input, expected) in cases {
        let (mut state, _) = at_work();
        known_drives(&mut state);
        let effects = reduce(
            &mut state,
            Command::AddressEditChanged(P0, input.to_owned()),
        );
        assert_eq!(
            count_submits(&effects, TaskKey::Complete(P0)),
            expected,
            "{input}"
        );
    }

    // 기준 위치가 네트워크 경로면 상대 경로도 완성 없음.
    let mut state = new_state();
    known_drives(&mut state);
    let share = at(&["Net", "nas", "share"]);
    let arrived = complete(&mut state, &share);
    describe(&mut state, &arrived, r"\\nas\share");
    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"sub\x".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::Complete(P0)), 0);
}

/// LC-22: 모르는 드라이브 문자 = 완성 없음 + 드라이브 종류 표 갱신 (진행 중이면 묶어서 1회), 결과로 표 갱신.
#[test]
fn unknown_drive_letters_refresh_the_drive_table_once() {
    let (mut state, _) = at_work();
    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"C:\x".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::Complete(P0)), 0);
    let spec = submit_of(&effects, TaskKey::DriveKinds);
    assert_eq!(spec.kind, TaskKind::DriveKinds);
    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"Q:\y".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::DriveKinds), 0);

    let mut table = DriveKinds::new();
    table.set('C', DriveKind::Local);
    finish(&mut state, &spec, TaskOutcome::DriveKinds(table));
    assert_eq!(state.drives, table);
    let effects = reduce(
        &mut state,
        Command::AddressEditChanged(P0, r"C:\x".to_owned()),
    );
    assert_eq!(count_submits(&effects, TaskKey::Complete(P0)), 1);

    let refresh = reduce(&mut state, Command::RefreshDriveKinds);
    assert_eq!(
        submit_of(&refresh, TaskKey::DriveKinds).kind,
        TaskKind::DriveKinds
    );
}

// ---------- 흐름 4 · 5: 기록 · 뒤로 · 앞으로 · 위로 (BR-N-11 ~ 15, AC-01-4 · AC-01-5) ----------

/// BR-N-11 · 12: 다른 위치 도착 = 기록 추가 (기본 보기 안 이동 포함), 같은 위치 도착 · 실패 · 취소 = 변화 없음.
#[test]
fn history_changes_only_on_arrival_elsewhere() {
    let mut state = new_state();
    let a = at(&["PC", "C:", "a"]);
    let b = at(&["PC", "C:", "b"]);
    go(&mut state, &a);
    go(&mut state, &b);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a"]);
    complete(&mut state, &b);
    reduce(&mut state, Command::NavigateRequested(P0, a.clone()));
    reduce(&mut state, Command::NavigationPending(P0));
    reduce(&mut state, Command::NavigationFailed(P0, AppError::io("x")));
    reduce(&mut state, Command::NavigationPending(P0));
    reduce(
        &mut state,
        Command::NavigationFailed(P0, AppError::cancelled()),
    );
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a"]);
    assert_eq!(state.panes[0].nav.pending, None);
    // 기본 보기 안 더블클릭 (Winder 요청 없음) 도 다른 위치면 기록 추가.
    let c = at(&["PC", "C:", "b", "c"]);
    complete(&mut state, &c);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a", "b"]);
}

/// BR-N-13 · AC-01-5: 뒤로 · 앞으로 · 목록 이동 = 저장된 위치로 바로 이동 (`History(n)`), 도착 때 목록 이동.
/// 대상 없음 = 무시, 도착 전 다른 이동 = 목록 그대로.
#[test]
fn back_and_forward_move_through_the_history() {
    let mut state = new_state();
    let a = at(&["PC", "C:", "a"]);
    let b = at(&["PC", "C:", "b"]);
    let c = at(&["PC", "C:", "c"]);
    for place in [&a, &b, &c] {
        go(&mut state, place);
    }
    assert!(reduce(&mut state, Command::GoForward(P0)).is_empty());
    let effects = reduce(&mut state, Command::HistoryJump(P0, -2));
    assert_eq!(navigations(&effects), std::slice::from_ref(&a));
    assert_eq!(
        state.panes[0].nav.pending.as_ref().map(|p| p.kind),
        Some(NavKind::History(-2))
    );
    assert_eq!(back_titles(&state).len(), 3, "요청만으로는 바뀌지 않음");
    complete(&mut state, &a);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc)]);
    assert_eq!(forward_titles(&state), ["c", "b"]);

    let effects = reduce(&mut state, Command::GoForward(P0));
    assert_eq!(navigations(&effects), std::slice::from_ref(&b));
    complete(&mut state, &b);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a"]);
    assert_eq!(forward_titles(&state), ["c"]);

    // 도착 전에 다른 이동 → pending 만 대체, 목록 그대로.
    reduce(&mut state, Command::GoBack(P0));
    let d = at(&["PC", "C:", "d"]);
    reduce(&mut state, Command::NavigateRequested(P0, d.clone()));
    complete(&mut state, &d);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a", "b"]);
    assert!(forward_titles(&state).is_empty());
}

/// BR-N-15 · AC-01-4: 위로 = 마지막 구간 제거 (드라이브 루트 → 내 PC, 내 PC → 바탕 화면), 바탕 화면 = 무시.
/// 일반 이동이라 기록 추가.
#[test]
fn up_goes_to_the_parent_until_the_desktop() {
    let mut state = new_state();
    assert_eq!(
        navigations(&reduce(&mut state, Command::GoUp(P0))),
        [Location::desktop()]
    );
    let drive = at(&["PC", "C:"]);
    go(&mut state, &drive);
    let effects = reduce(&mut state, Command::GoUp(P0));
    let this_pc = pidl(&["PC"]);
    assert!(matches!(&navigations(&effects)[..], [Location::Item { id, .. }] if *id == this_pc));
    complete(&mut state, &at(&["PC"]));
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "C:"]);
    let effects = reduce(&mut state, Command::GoUp(P0));
    assert_eq!(navigations(&effects), [Location::desktop()]);
    complete(&mut state, &Location::desktop());
    assert!(reduce(&mut state, Command::GoUp(P0)).is_empty());

    // 위치 표시가 있으면 상위 이름은 그 구간 이름.
    let (mut state, _) = at_work();
    let effects = reduce(&mut state, Command::GoUp(P0));
    assert_eq!(
        navigations(&effects),
        [Location::Item {
            id: pidl(&["PC", "C:"]),
            name: "구간 1".to_owned(),
        }]
    );
}

/// BR-N-38 · 15 (흐름 10): zip 안 = 일반 폴더처럼 이동 · 기록, 위로 = zip 이 든 폴더.
#[test]
fn zip_folders_navigate_like_folders() {
    let (mut state, work) = at_work();
    let zip = at(&["PC", "C:", "work", "a.zip"]);
    go(&mut state, &zip);
    let inner = at(&["PC", "C:", "work", "a.zip", "sub"]);
    go(&mut state, &inner);
    assert_eq!(
        back_titles(&state).last().map(String::as_str),
        Some("a.zip")
    );
    let up = reduce(&mut state, Command::GoUp(P0));
    assert!(
        matches!(&navigations(&up)[..], [Location::Item { id, .. }] if *id == pidl(&["PC", "C:", "work", "a.zip"]))
    );
    complete(&mut state, &zip);
    let up = reduce(&mut state, Command::GoUp(P0));
    assert!(
        matches!(&navigations(&up)[..], [Location::Item { id, .. }] if Some(id) == work.item_id())
    );
}

// ---------- 흐름 6 · 7: 보기 · 표시 옵션 (BR-N-18 ~ 26, AC-03-1 ~ 4) ----------

/// BR-N-18 · 21 · 22: 보기 변경 = pane 값 + 지금 보기에 적용, 되읽기 = pane 값만 갱신 (효과 없음), 다른 폴더로
/// 가도 pane 값 유지.
#[test]
fn view_settings_belong_to_the_pane() {
    let (mut state, _) = at_work();
    let tiles = ViewMode::standard(7).unwrap();
    let effects = reduce(&mut state, Command::SetViewMode(P0, tiles));
    let mut expected = ViewState {
        mode: tiles,
        ..ViewState::default()
    };
    assert_eq!(effects, [Effect::ApplyView(P0, expected.clone())]);
    let by_size = SortSpec {
        key: SortKey::new(SortKey::SIZE),
        descending: true,
    };
    reduce(&mut state, Command::SetSort(P0, by_size.clone()));
    let group = Some(GroupSpec {
        key: SortKey::new(SortKey::TYPE),
        descending: false,
    });
    let effects = reduce(&mut state, Command::SetGroup(P0, group.clone()));
    expected.sort = by_size;
    expected.group = group;
    assert_eq!(effects, [Effect::ApplyView(P0, expected.clone())]);

    let read = ViewState {
        mode: ViewMode::Icons { size_px: 72 },
        ..expected.clone()
    };
    assert!(reduce(&mut state, Command::ViewReadBack(P0, read.clone())).is_empty());
    go(&mut state, &at(&["PC", "D:"]));
    assert_eq!(state.panes[0].view, read);
}

/// 되읽기로 저장된 정렬 (저장이 없으면 `None`).
fn saved_sort(effects: &[Effect]) -> Option<SortSpec> {
    let mut saved = effects.iter().filter_map(|e| match e {
        Effect::WriteSettings(text) => Some(Settings::from_toml(text).settings.last.sort),
        _ => None,
    });
    let sort = saved.next();
    assert_eq!(saved.next(), None, "저장은 많아야 1번");
    sort
}

fn sorted(key: &str, descending: bool) -> SortSpec {
    SortSpec {
        key: SortKey::new(key),
        descending,
    }
}

/// 셸에서 아이콘 크기만, 이어서 그룹만 바꾼 되읽기. 둘 다 정렬을 저장하면 안 된다.
fn assert_view_changes_keep_the_saved_sort(state: &mut WindowState, kept: &SortSpec) {
    for size_px in [72, 96] {
        let mut view = state.panes[0].view.clone();
        view.mode = ViewMode::Icons { size_px };
        let effects = reduce(state, Command::ViewReadBack(P0, view));
        assert_eq!(saved_sort(&effects), None, "아이콘 크기");
    }
    let mut view = state.panes[0].view.clone();
    view.group = Some(GroupSpec {
        key: SortKey::new(SortKey::TYPE),
        descending: false,
    });
    let effects = reduce(state, Command::ViewReadBack(P0, view));
    assert_eq!(saved_sort(&effects), None, "그룹");
    let restarted = Settings::from_toml(&state.settings.to_toml());
    assert_eq!(&restarted.settings.last.sort, kept);
}

/// 이슈 #17: 다른 탭 · 다른 창에서 고른 정렬은 이 pane 의 크기 · 그룹만 바꿔서 덮이지 않는다. 직접 고른 정렬은 저장된다.
#[test]
fn a_size_or_group_change_does_not_save_an_older_sort() {
    let newest = sorted(SortKey::DATE_MODIFIED, true);
    let (mut state, _) = at_work();
    reduce(&mut state, Command::NewTab);
    let picked = reduce(&mut state, Command::SetSort(P0, newest.clone()));
    assert_eq!(saved_sort(&picked), Some(newest.clone()));
    reduce(&mut state, Command::SelectTab(0));
    assert_eq!(state.panes[0].view.sort, SortSpec::default());
    assert_view_changes_keep_the_saved_sort(&mut state, &newest);

    // 다른 창에서 고른 정렬.
    let by_type = sorted(SortKey::TYPE, false);
    let mut other = state.settings.clone();
    other.last.sort = by_type.clone();
    reduce(&mut state, Command::SettingsReloaded(Box::new(other)));
    assert_view_changes_keep_the_saved_sort(&mut state, &by_type);

    // 열 머리글 · 명령 모음으로 고른 정렬.
    let by_size = sorted(SortKey::SIZE, true);
    let mut view = state.panes[0].view.clone();
    view.sort = by_size.clone();
    let effects = reduce(&mut state, Command::ViewReadBack(P0, view));
    assert_eq!(saved_sort(&effects), Some(by_size.clone()));
    let effects = reduce(&mut state, Command::SetSort(P0, SortSpec::default()));
    assert_eq!(saved_sort(&effects), Some(SortSpec::default()));
}

/// 이슈 #17 · BR-N-18: 검색 결과에서만 쓴 정렬은 검색을 닫은 뒤 보기를 바꿔도 저장되지 않는다. 다음 검색을 준비하는
/// 동안 남아 있는 결과에서 고른 정렬도 같다.
#[test]
fn a_sort_used_in_search_results_is_never_saved() {
    let newest = sorted(SortKey::DATE_MODIFIED, true);
    for source in [SearchSource::Indexed, SearchSource::Names] {
        let (mut state, work) = at_work();
        reduce(&mut state, Command::SetSort(P0, newest.clone()));
        let submitted = reduce(&mut state, Command::SearchSubmitted(P0, "a".to_owned()));
        let results = folder(200, "검색 결과: a");
        let ready = TaskOutcome::SearchReady {
            location: results.clone(),
            source,
        };
        finish(&mut state, &submit_of(&submitted, TaskKey::Pane(P0)), ready);
        complete(&mut state, &results);
        assert!(state.panes[0].search.is_showing());
        let mut view = state.panes[0].view.clone();
        view.sort = SortSpec::default();
        let effects = reduce(&mut state, Command::ViewReadBack(P0, view.clone()));
        assert_eq!(saved_sort(&effects), None, "{source:?}");

        reduce(&mut state, Command::SearchSubmitted(P0, "b".to_owned()));
        assert!(state.panes[0].search.is_preparing());
        view.sort = sorted(SortKey::SIZE, true);
        let effects = reduce(&mut state, Command::ViewReadBack(P0, view));
        assert_eq!(saved_sort(&effects), None, "{source:?} 준비 중");
        reduce(&mut state, Command::StopLoading(P0));

        reduce(&mut state, Command::SearchClosed(P0));
        complete(&mut state, &work);
        assert!(!state.panes[0].search.is_showing());
        assert_view_changes_keep_the_saved_sort(&mut state, &newest);
    }
}

/// BR-N-25 · 26: 토글 = Windows 전역 설정 쓰기 효과 (반대 값), 읽은 값이 바뀌면 모든 pane 다시 표시 + 트리 다시
/// 따라가기, 같으면 아무것도 안 함.
#[test]
fn display_options_are_written_and_read_back() {
    let (mut state, work) = at_work();
    assert_eq!(
        reduce(
            &mut state,
            Command::ToggleDisplayOption(DisplayOption::Hidden)
        ),
        [Effect::WriteDisplayOption(DisplayOption::Hidden, true)]
    );
    let shown = DisplayOptions {
        show_hidden: true,
        ..DisplayOptions::default()
    };
    assert_eq!(
        reduce(&mut state, Command::DisplayOptionsChanged(shown)),
        [Effect::RefreshView(P0), Effect::SyncTree(Some(work))]
    );
    assert_eq!(state.display, shown);
    assert!(reduce(&mut state, Command::DisplayOptionsChanged(shown)).is_empty());
    assert_eq!(
        reduce(
            &mut state,
            Command::ToggleDisplayOption(DisplayOption::Hidden)
        ),
        [Effect::WriteDisplayOption(DisplayOption::Hidden, false)]
    );
}

// ---------- 흐름 8: 이름 필터 (BR-N-27 ~ 29, AC-10-1 · AC-10-4) ----------

/// BR-N-28 · 29: 필터 변경 = 앞뒤 공백 제거 후 적용 (같으면 무시), 비움 = 해제, 새로 고침 · 같은 위치 = 유지,
/// 다른 폴더 도착 = 해제.
#[test]
fn the_filter_applies_until_another_folder_opens() {
    let (mut state, work) = at_work();
    // LC-16 활성 (N26): 통과 집합을 작업 스레드에서 계산한 뒤 적용.
    let effects = reduce(&mut state, Command::FilterChanged(P0, " 보고 ".to_owned()));
    let spec = submit_of(&effects, TaskKey::Filter(P0));
    assert_eq!(
        spec.kind,
        TaskKind::FilterNames {
            location: work.clone(),
            text: "보고".to_owned(),
        }
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::ApplyFilter(..))));
    let set = FilterSet::compute(&[], "보고");
    assert_eq!(
        finish(&mut state, &spec, TaskOutcome::FilterSet(set)),
        [Effect::ApplyFilter(P0, "보고".to_owned())]
    );
    assert!(reduce(&mut state, Command::FilterChanged(P0, "보고".to_owned())).is_empty());
    assert_eq!(
        reduce(&mut state, Command::Refresh(P0)),
        [Effect::RefreshView(P0)]
    );
    let same = complete(&mut state, &work);
    assert!(!same.contains(&Effect::ApplyFilter(P0, String::new())));
    assert_eq!(state.panes[0].filter.text, "보고");
    let moved = complete(&mut state, &at(&["PC", "C:", "docs"]));
    assert!(moved.contains(&Effect::ApplyFilter(P0, String::new())));
    assert_eq!(state.panes[0].filter.text, "");
    reduce(&mut state, Command::FilterChanged(P0, "x".to_owned()));
    assert_eq!(
        reduce(&mut state, Command::FilterChanged(P0, String::new())),
        [
            Effect::CancelTask(TaskKey::Filter(P0)),
            Effect::ApplyFilter(P0, String::new())
        ]
    );
}

/// LC-16 (N26 활성): 계산 중 필터를 지우면 작업 취소 + 바로 해제, 열거 실패면 집합 없이 바로 적용 (보기
/// 콜백이 직접 판정), 취소 · 늦은 결과는 적용하지 않음.
#[test]
fn filter_set_tasks_fall_back_or_cancel() {
    let (mut state, _) = at_work();
    let effects = reduce(&mut state, Command::FilterChanged(P0, "re".to_owned()));
    let first = submit_of(&effects, TaskKey::Filter(P0));
    assert_eq!(
        reduce(&mut state, Command::FilterChanged(P0, " ".to_owned())),
        [
            Effect::CancelTask(TaskKey::Filter(P0)),
            Effect::ApplyFilter(P0, String::new())
        ]
    );
    let late = FilterSet::compute(&[], "re");
    assert!(finish(&mut state, &first, TaskOutcome::FilterSet(late)).is_empty());

    let effects = reduce(&mut state, Command::FilterChanged(P0, "x".to_owned()));
    let failing = submit_of(&effects, TaskKey::Filter(P0));
    assert_eq!(
        finish(
            &mut state,
            &failing,
            TaskOutcome::Failed(AppError::io("열거 실패"))
        ),
        [Effect::ApplyFilter(P0, "x".to_owned())]
    );
    let effects = reduce(&mut state, Command::FilterChanged(P0, "y".to_owned()));
    let cancelled = submit_of(&effects, TaskKey::Filter(P0));
    assert!(finish(&mut state, &cancelled, TaskOutcome::Cancelled).is_empty());
}

/// LC-16 (조건부 대안): 지금 필터의 통과 집합만 보관하고 다시 적용, 다른 필터 것은 버림.
#[test]
fn filter_sets_are_kept_only_for_the_current_filter() {
    let (mut state, _) = at_work();
    reduce(&mut state, Command::FilterChanged(P0, "re".to_owned()));
    let stale = FilterSet::compute(&[], "old");
    assert!(reduce(&mut state, Command::FilterSetReady(P0, stale)).is_empty());
    let set = FilterSet::compute(&[], "re");
    assert_eq!(
        reduce(&mut state, Command::FilterSetReady(P0, set.clone())),
        [Effect::ApplyFilter(P0, "re".to_owned())]
    );
    assert_eq!(state.panes[0].filter.set, Some(set));
}

// ---------- 흐름 9: 색인 검색 (BR-N-31 ~ 36, AC-11-1 ~ 3) ----------

/// BR-N-31 ~ 34: 검색 = 필터 해제 + 검색 결과 위치 만들기 (`Pane` key, 범위 = 지금 위치) → 그 위치로 이동, 색인
/// 없음 = 안내 (검색 진행). 도착 = 결과 화면 (기록 = 이전 위치), Esc = 시작 폴더로 (뒤로 가기와 같게).
#[test]
fn searching_shows_results_and_escape_returns() {
    let (mut state, work) = at_work();
    reduce(&mut state, Command::FilterChanged(P0, "x".to_owned()));
    assert!(reduce(&mut state, Command::SearchSubmitted(P0, "  ".to_owned())).is_empty());
    let effects = reduce(
        &mut state,
        Command::SearchSubmitted(P0, " 보고서 ".to_owned()),
    );
    assert_eq!(effects[0], Effect::ApplyFilter(P0, String::new()));
    let spec = submit_of(&effects, TaskKey::Pane(P0));
    let search = SearchSpec {
        query: "보고서".to_owned(),
        scope: work.clone(),
    };
    assert_eq!(spec.kind, TaskKind::CreateSearch(search.clone()));
    assert!(state.panes[0].search.is_preparing());
    assert!(state.panes[0].is_loading());
    assert!(reduce(&mut state, Command::FilterChanged(P0, "보".to_owned())).is_empty());

    let results = at(&["Search", "보고서"]);
    let ready = TaskOutcome::SearchReady {
        location: results.clone(),
        source: SearchSource::Unindexed,
    };
    assert_eq!(
        finish(&mut state, &spec, ready),
        [Effect::Navigate(P0, results.clone())]
    );
    assert_eq!(
        state.notices.last().map(|(_, k)| k.clone()),
        Some(NoticeKind::NotIndexed {
            scope_name: "work".to_owned(),
        })
    );
    let arrived = complete(&mut state, &results);
    assert!(arrived.contains(&Effect::SyncTree(None)));
    assert!(state.panes[0].search.is_showing());
    assert_eq!(back_titles(&state).last().map(String::as_str), Some("work"));
    assert_eq!(state.panes[0].base_location(), work);
    assert_eq!(
        state.panes[0].current_entry(),
        HistoryEntry::Search(search.clone())
    );
    assert!(reduce(&mut state, Command::FilterChanged(P0, "y".to_owned())).is_empty());

    let effects = reduce(&mut state, Command::SearchClosed(P0));
    assert_eq!(navigations(&effects), std::slice::from_ref(&work));
    assert_eq!(
        state.panes[0].nav.pending.as_ref().map(|p| p.kind),
        Some(NavKind::History(-1))
    );
    complete(&mut state, &work);
    assert_eq!(state.panes[0].search, SearchState::None);
    assert_eq!(
        forward_titles(&state),
        [text_with(StrKey::SearchResultsTitle, &["보고서"])]
    );

    // 앞으로 = 같은 검색을 다시 실행.
    let effects = reduce(&mut state, Command::GoForward(P0));
    let again = submit_of(&effects, TaskKey::Pane(P0));
    assert_eq!(again.kind, TaskKind::CreateSearch(search));
}

/// BR-N-34 · 46: 준비 중 Esc = 작업 취소 (위치 그대로), 결과 화면에서 다시 검색 = 같은 범위 · 같은 시작 폴더,
/// 준비 실패 = 안내 후 이전 결과 화면 유지.
#[test]
fn preparing_searches_can_be_closed_or_replaced() {
    let (mut state, work) = at_work();
    reduce(&mut state, Command::SearchSubmitted(P0, "a".to_owned()));
    assert_eq!(
        reduce(&mut state, Command::SearchClosed(P0)),
        [Effect::CancelTask(TaskKey::Pane(P0))]
    );
    assert_eq!(state.panes[0].search, SearchState::None);
    assert!(!state.panes[0].is_loading());

    let spec = submit_of(
        &reduce(&mut state, Command::SearchSubmitted(P0, "a".to_owned())),
        TaskKey::Pane(P0),
    );
    let results = at(&["Search", "a"]);
    finish(
        &mut state,
        &spec,
        TaskOutcome::SearchReady {
            location: results.clone(),
            source: SearchSource::Indexed,
        },
    );
    complete(&mut state, &results);
    let spec = submit_of(
        &reduce(&mut state, Command::SearchSubmitted(P0, "b".to_owned())),
        TaskKey::Pane(P0),
    );
    assert_eq!(
        spec.kind,
        TaskKind::CreateSearch(SearchSpec {
            query: "b".to_owned(),
            scope: work.clone(),
        })
    );
    assert_eq!(state.panes[0].search.return_to(), Some(&work));
    finish(&mut state, &spec, TaskOutcome::Failed(AppError::io("색인")));
    assert!(state.panes[0].search.is_showing());
    assert_eq!(
        banners(&state).last().cloned(),
        Some(text_with(StrKey::SearchFailed, &["색인 (입출력 오류)"]))
    );
}

/// 색인 없는 폴더의 이름 검색 결과 화면. 검색어가 달라도 셸 위치는 같다.
fn shown_names(state: &mut WindowState, query: &str) -> (TaskSpec, Vec<Effect>) {
    let spec = submit_of(
        &reduce(state, Command::SearchSubmitted(P0, query.to_owned())),
        TaskKey::Pane(P0),
    );
    let results = Location::Item {
        id: id(200),
        name: format!("검색 결과: {query}"),
    };
    let ready = TaskOutcome::SearchReady {
        location: results.clone(),
        source: SearchSource::Names,
    };
    finish(state, &spec, ready);
    let shell = Location::Item {
        id: id(200),
        name: "셸 이름".to_owned(),
    };
    let effects = complete(state, &shell);
    (submit_of(&effects, TaskKey::Scan(P0)), effects)
}

fn found(n: u8, last: bool, more: bool) -> TaskOutcome {
    TaskOutcome::Found {
        items: vec![id(n)],
        last,
        more,
    }
}

fn phase(state: &WindowState) -> Option<ScanPhase> {
    state.panes[0].scan.map(|scan| scan.phase)
}

/// 도착하면 비우고 찾기 시작, 묶음마다 바로 보임, 느림 안내 없음. 첫 Esc = 중지 (찾은 것은 남음).
#[test]
fn a_name_search_fills_the_results_and_can_be_stopped() {
    let (mut state, work) = at_work();
    let (scan, effects) = shown_names(&mut state, "보고서");
    let search = SearchSpec {
        query: "보고서".to_owned(),
        scope: work.clone(),
    };
    assert_eq!(scan.kind, TaskKind::ScanNames(search));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Results(P0, ResultsChange::Clear(_))))
    );
    assert_eq!(state.tab_titles(), ["검색 결과: 보고서"]);
    assert!(state.notices.is_empty());
    assert_eq!(
        finish(&mut state, &scan, found(1, false, false)),
        [Effect::Results(P0, ResultsChange::Add(vec![id(1)]))]
    );
    assert!(state.panes[0].is_loading());
    let stopped = reduce(&mut state, Command::StopLoading(P0));
    assert!(stopped.contains(&Effect::CancelTask(TaskKey::Scan(P0))));
    assert_eq!(phase(&state), Some(ScanPhase::Stopped));
    assert!(!state.panes[0].is_loading());
    assert!(state.panes[0].search.is_showing());
    assert!(finish(&mut state, &scan, found(2, false, false)).is_empty());

    // 새로 고침 = 처음부터 다시, 끝까지 찾음 · 상한.
    let again = submit_of(&reduce(&mut state, Command::Refresh(P0)), TaskKey::Scan(P0));
    finish(&mut state, &again, found(3, true, false));
    assert_eq!(phase(&state), Some(ScanPhase::Complete));
    let again = submit_of(&reduce(&mut state, Command::Refresh(P0)), TaskKey::Scan(P0));
    finish(&mut state, &again, found(3, true, true));
    assert_eq!(phase(&state), Some(ScanPhase::Limited));

    let effects = reduce(&mut state, Command::SearchClosed(P0));
    assert_eq!(navigations(&effects), std::slice::from_ref(&work));
    complete(&mut state, &work);
    assert_eq!(state.panes[0].scan, None);
}

/// 결과 화면에서 다시 검색: 셸 위치가 같아도 기록에 남고, 늦은 이전 결과는 섞이지 않는다. 떠나면 찾기를 그만둔다.
#[test]
fn a_second_name_search_replaces_the_first() {
    let (mut state, work) = at_work();
    let (first, _) = shown_names(&mut state, "a");
    let before = back_titles(&state).len();
    let (second, _) = shown_names(&mut state, "b");
    assert_eq!(back_titles(&state).len(), before + 1);
    assert_eq!(state.tab_titles(), ["검색 결과: b"]);
    assert!(finish(&mut state, &first, found(1, false, false)).is_empty());
    shown_names(&mut state, "b");
    assert_eq!(back_titles(&state).len(), before + 1, "같은 검색은 한 번만");
    assert!(finish(&mut state, &second, found(1, false, false)).is_empty());

    go(&mut state, &work);
    assert_eq!(state.panes[0].scan, None);
    assert_eq!(state.panes[0].search, SearchState::None);
}

/// 새 탭은 비어 있는 결과 화면 대신 검색 범위로 열리고, 찾던 탭은 돌아오면 다시 찾는다. 중지한 검색은 그대로 둔다.
#[test]
fn a_name_search_restarts_when_its_tab_returns() {
    let (mut state, work) = at_work();
    shown_names(&mut state, "a");
    let left = reduce(&mut state, Command::NewTab);
    assert!(left.contains(&Effect::CancelTask(TaskKey::Scan(P0))));
    assert_eq!(state.panes[0].location, work);
    let back = reduce(&mut state, Command::SelectTab(0));
    assert_eq!(count_submits(&back, TaskKey::Scan(P0)), 1);
    reduce(&mut state, Command::StopLoading(P0));
    reduce(&mut state, Command::SelectTab(1));
    let back = reduce(&mut state, Command::SelectTab(0));
    assert_eq!(count_submits(&back, TaskKey::Scan(P0)), 0);
    assert_eq!(phase(&state), Some(ScanPhase::Stopped));
}

/// 이슈 #16: 숨긴 항목 표시를 바꾸면 이름 검색을 F5 처럼 처음부터 다시 한다. 찾는 중이면 이전 표시로 찾은 묶음은 버린다.
#[test]
fn showing_hidden_items_searches_names_again() {
    let shown = |show_hidden, show_extensions| {
        Command::DisplayOptionsChanged(DisplayOptions {
            show_hidden,
            show_extensions,
            ..DisplayOptions::default()
        })
    };
    let rescans = |effects: &[Effect]| {
        assert!(!effects.contains(&Effect::RefreshView(P0)));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::Results(P0, ResultsChange::Clear(_))))
        );
        submit_of(effects, TaskKey::Scan(P0))
    };
    let (mut state, _) = at_work();
    let extensions = state.display.show_extensions;
    let (first, _) = shown_names(&mut state, "보고서");
    finish(&mut state, &first, found(1, false, false));

    // 찾는 중에 켬.
    let second = rescans(&reduce(&mut state, shown(true, extensions)));
    assert_eq!(second.kind, first.kind);
    assert!(finish(&mut state, &first, found(2, true, false)).is_empty());
    assert_eq!(phase(&state), Some(ScanPhase::Running));
    finish(&mut state, &second, found(3, true, false));
    assert_eq!(phase(&state), Some(ScanPhase::Complete));

    // 다 찾은 뒤에 끔.
    let third = rescans(&reduce(&mut state, shown(false, extensions)));
    finish(&mut state, &third, found(1, true, false));

    // 확장명 표시만 바뀌면 찾을 항목은 그대로라 화면만 다시 그린다.
    let effects = reduce(&mut state, shown(false, !extensions));
    assert!(effects.contains(&Effect::RefreshView(P0)));
    assert_eq!(count_submits(&effects, TaskKey::Scan(P0)), 0);

    // 다음 검색을 준비하는 동안 남아 있는 결과도 다시 찾는다 (준비를 그만두면 그 결과로 돌아감).
    reduce(&mut state, Command::SearchSubmitted(P0, "b".to_owned()));
    assert!(state.panes[0].search.is_preparing());
    let kept = rescans(&reduce(&mut state, shown(true, !extensions)));
    assert_eq!(kept.kind, first.kind);
}

/// 이슈 #16: 다 찾은 결과를 둔 채 다른 탭에서 표시를 바꾸면 돌아왔을 때 다시 찾는다.
#[test]
fn a_hidden_tabs_name_search_follows_the_hidden_items_option() {
    let (mut state, _) = at_work();
    let (scan, _) = shown_names(&mut state, "a");
    finish(&mut state, &scan, found(1, true, false));
    reduce(&mut state, Command::NewTab);
    let back = reduce(&mut state, Command::SelectTab(0));
    assert_eq!(count_submits(&back, TaskKey::Scan(P0)), 0);
    reduce(&mut state, Command::SelectTab(1));
    let shown = DisplayOptions {
        show_hidden: !state.display.show_hidden,
        ..state.display
    };
    let effects = reduce(&mut state, Command::DisplayOptionsChanged(shown));
    assert_eq!(count_submits(&effects, TaskKey::Scan(P0)), 0);
    let back = reduce(&mut state, Command::SelectTab(0));
    assert_eq!(count_submits(&back, TaskKey::Scan(P0)), 1);
}

/// 이슈 #16 대조군: 색인 검색 결과는 셸이 다시 열거하는 것으로 충분하다.
#[test]
fn indexed_results_are_only_refreshed_when_hidden_items_change() {
    let (mut state, _) = at_work();
    let submitted = reduce(&mut state, Command::SearchSubmitted(P0, "a".to_owned()));
    let results = folder(200, "검색 결과: a");
    let ready = TaskOutcome::SearchReady {
        location: results.clone(),
        source: SearchSource::Indexed,
    };
    finish(&mut state, &submit_of(&submitted, TaskKey::Pane(P0)), ready);
    complete(&mut state, &results);
    let shown = DisplayOptions {
        show_hidden: true,
        ..DisplayOptions::default()
    };
    let effects = reduce(&mut state, Command::DisplayOptionsChanged(shown));
    assert!(effects.contains(&Effect::RefreshView(P0)));
    assert_eq!(count_submits(&effects, TaskKey::Scan(P0)), 0);
}

// ---------- 흐름 12: 느린 경로 · 중지 · 새로 고침 (BR-N-45 ~ 50, AC-30-1 · AC-30-2) ----------

/// BR-N-46 · AC-30-2: 중지 = `Pane` key 작업 취소 + 이동 진행 중이면 마친 위치로 이동 (같은 위치 도착 = 기록
/// 변화 없음). 새로 고침 = 같은 위치 다시 열거 (이동 진행 중이면 무시).
#[test]
fn stop_cancels_pending_work_and_returns_to_the_finished_location() {
    let (mut state, work) = at_work();
    let slow = at(&["Net", "slow"]);
    reduce(
        &mut state,
        Command::AddressSubmitted(P0, r"\\slow\x".to_owned()),
    );
    reduce(&mut state, Command::NavigateRequested(P0, slow.clone()));
    reduce(&mut state, Command::NavigationPending(P0));
    assert!(state.panes[0].is_loading());
    assert!(reduce(&mut state, Command::Refresh(P0)).is_empty());
    let effects = reduce(&mut state, Command::StopLoading(P0));
    assert_eq!(effects, [Effect::Navigate(P0, work.clone())]);
    let before = back_titles(&state);
    complete(&mut state, &work);
    assert_eq!(back_titles(&state), before);
    assert!(!state.panes[0].is_loading());

    reduce(
        &mut state,
        Command::AddressSubmitted(P0, r"\\slow\y".to_owned()),
    );
    assert_eq!(
        reduce(&mut state, Command::StopLoading(P0)),
        [Effect::CancelTask(TaskKey::Pane(P0))]
    );
    assert_eq!(state.panes[0].nav.resolving, None);
}

/// U1 core 미결 2 회귀 (BR-N-45, P-06 예시): 해석 중 기본 보기 안 이동이 시작 · 도착하면 해석 취소, 늦은 결과는
/// 이동을 내지 않는다.
#[test]
fn a_user_move_inside_the_view_cancels_the_resolution() {
    let (mut state, _) = at_work();
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"\\slow\x".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    assert_eq!(
        reduce(&mut state, Command::NavigationPending(P0)),
        [Effect::CancelTask(TaskKey::Pane(P0))]
    );
    let inside = at(&["PC", "C:", "work", "sub"]);
    reduce(&mut state, Command::LocationChanged(P0, inside.clone()));
    let late = resolved(at(&["Net", "slow", "x"]));
    assert!(finish(&mut state, &spec, late).is_empty());
    assert_eq!(state.panes[0].location, inside);

    // 이동 시작 이벤트 없이 도착만 와도 취소 (Winder 요청이 아닌 도착).
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"\\slow\y".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    let other = at(&["PC", "C:", "other"]);
    let arrived = reduce(&mut state, Command::LocationChanged(P0, other));
    assert!(arrived.contains(&Effect::CancelTask(TaskKey::Pane(P0))));
    assert!(finish(&mut state, &spec, resolved(at(&["Net", "y"]))).is_empty());
}

/// BR-N-45: 요청한 이동의 시작 이벤트를 받은 뒤 또 오는 시작 이벤트 = 기본 보기 안 사용자 이동 → 해석 취소.
#[test]
fn a_second_start_event_is_a_user_move() {
    let (mut state, _) = at_work();
    reduce(
        &mut state,
        Command::NavigateRequested(P0, at(&["PC", "D:"])),
    );
    let started = reduce(&mut state, Command::NavigationPending(P0));
    assert!(started.is_empty());
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\docs".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    assert_eq!(
        reduce(&mut state, Command::NavigationPending(P0)),
        [Effect::CancelTask(TaskKey::Pane(P0))]
    );
    assert!(finish(&mut state, &spec, resolved(at(&["PC", "C:", "docs"]))).is_empty());
}

/// BR-N-13: 목록에서 고른 기록 항목이 지금과 같은 위치여도 도착하면 목록을 옮긴다.
#[test]
fn a_history_jump_to_the_same_place_still_moves_the_lists() {
    let mut state = new_state();
    let a = at(&["PC", "C:", "a"]);
    let b = at(&["PC", "C:", "b"]);
    go(&mut state, &a);
    go(&mut state, &b);
    go(&mut state, &a);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc), "a", "b"]);
    let effects = reduce(&mut state, Command::HistoryJump(P0, -2));
    assert_eq!(navigations(&effects), std::slice::from_ref(&a));
    complete(&mut state, &a);
    assert_eq!(back_titles(&state), [text(StrKey::ThisPc)]);
    assert_eq!(forward_titles(&state), ["a", "b"]);
}

/// BR-N-45 · P-06 예시: 주소 제출 전에 요청한 이동이 도착해도 새 주소 해석은 계속된다 (마지막 의도 = 주소).
#[test]
fn an_earlier_requested_move_does_not_cancel_a_newer_address() {
    let (mut state, _) = at_work();
    let tree_target = at(&["PC", "D:"]);
    reduce(
        &mut state,
        Command::NavigateRequested(P0, tree_target.clone()),
    );
    reduce(&mut state, Command::NavigationPending(P0));
    let spec = submit_of(
        &reduce(
            &mut state,
            Command::AddressSubmitted(P0, r"C:\docs".to_owned()),
        ),
        TaskKey::Pane(P0),
    );
    let arrived = reduce(&mut state, Command::LocationChanged(P0, tree_target));
    assert!(!arrived.contains(&Effect::CancelTask(TaskKey::Pane(P0))));
    let docs = at(&["PC", "C:", "docs"]);
    assert_eq!(
        finish(&mut state, &spec, resolved(docs.clone())),
        [Effect::Navigate(P0, docs)]
    );
}

// ---------- 흐름 13: 사라진 위치 · 이름 변경 (BR-N-16 · 48, AC-30-3) ----------

/// BR-N-48 · AC-30-3: 사라진 위치 = 안내 + 존재하는 상위 찾기 (`Pane` key) → 그 위치로 이동 (기록 추가).
#[test]
fn a_vanished_location_moves_to_the_nearest_existing_parent() {
    let mut state = new_state();
    let usb = at(&["PC", "E:", "photos"]);
    go(&mut state, &usb);
    let effects = reduce(&mut state, Command::LocationVanished(P0));
    let spec = submit_of(&effects, TaskKey::Pane(P0));
    assert_eq!(spec.kind, TaskKind::FindExistingAncestor(usb.clone()));
    assert_eq!(
        banners(&state),
        [text_with(StrKey::LocationGone, &["photos"])]
    );
    assert_eq!(
        state.panes[0].nav.resolving.as_ref().map(|r| r.purpose),
        Some(ResolvePurpose::Ancestor)
    );
    let effects = finish(&mut state, &spec, TaskOutcome::Ancestor(Location::ThisPc));
    assert_eq!(navigations(&effects), [Location::ThisPc]);
    complete(&mut state, &at(&["PC"]));
    assert_eq!(
        back_titles(&state).last().map(String::as_str),
        Some("photos")
    );

    // 지금 위치 다시 열기의 "없음" 오류도 같은 처리.
    let gone = at(&["PC", "C:", "gone"]);
    go(&mut state, &gone);
    reduce(&mut state, Command::NavigationPending(P0));
    let effects = reduce(&mut state, Command::StopLoading(P0));
    assert_eq!(navigations(&effects), std::slice::from_ref(&gone));
    let failed = reduce(
        &mut state,
        Command::NavigationFailed(P0, AppError::not_found("gone")),
    );
    assert_eq!(
        submit_of(&failed, TaskKey::Pane(P0)).kind,
        TaskKind::FindExistingAncestor(gone)
    );
}

/// BR-N-16: 현재 폴더 이름 변경 = 새 위치로 이동하되 기록 추가 없이 현재 항목만 교체.
#[test]
fn a_renamed_location_replaces_the_current_entry() {
    let (mut state, _) = at_work();
    let before = back_titles(&state);
    let renamed = at(&["PC", "C:", "작업"]);
    let effects = reduce(&mut state, Command::LocationRenamed(P0, renamed.clone()));
    assert_eq!(navigations(&effects), std::slice::from_ref(&renamed));
    complete(&mut state, &renamed);
    assert_eq!(back_titles(&state), before);
    assert_eq!(state.panes[0].location, renamed);
    assert!(reduce(&mut state, Command::LocationRenamed(P0, renamed)).is_empty());
}

// ---------- 흐름 15: 새 창 · 창 닫기 (BR-N-54 · 55) ----------

/// BR-N-54: 새 창 = 활성 pane 위치 (검색 결과 화면이면 범위) 로 새 프로세스. Ctrl+W = 닫기 (종료 코드 0).
#[test]
fn a_new_window_opens_at_the_active_location() {
    let (mut state, work) = at_work();
    assert_eq!(
        reduce(&mut state, Command::NewWindowRequested),
        [Effect::LaunchNewWindow(
            Some(work.clone()),
            LayoutModel::default()
        )]
    );
    let spec = submit_of(
        &reduce(&mut state, Command::SearchSubmitted(P0, "q".to_owned())),
        TaskKey::Pane(P0),
    );
    let results = at(&["Search", "q"]);
    finish(
        &mut state,
        &spec,
        TaskOutcome::SearchReady {
            location: results.clone(),
            source: SearchSource::Indexed,
        },
    );
    complete(&mut state, &results);
    assert_eq!(
        reduce(&mut state, Command::NewWindowRequested),
        [Effect::LaunchNewWindow(Some(work), LayoutModel::default())]
    );
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [Effect::Exit(ExitCode::Normal)]
    );
}

// ========== U3 file-operations (O4): 흐름 1 ~ 9, BR-O-35 · 36 · 37, LC-26 ==========

/// 파일 시스템 폴더 + 붙여넣기 받음 (보통 폴더).
const PLAIN_FOLDER: FolderCaps = FolderCaps {
    file_system: true,
    accepts_paste: true,
};

fn origin(surface: Surface) -> OpOrigin {
    OpOrigin { pane: P0, surface }
}

fn snapshot(surface: Surface, folder: &Location, items: Vec<ItemId>) -> SelectionSnapshot {
    SelectionSnapshot {
        pane: P0,
        surface,
        folder: folder.clone(),
        items,
    }
}

/// 효과 중 제출된 파일 조작 1개와 그 요청.
fn op_submit(effects: &[Effect]) -> (TaskSpec, FileOpRequest) {
    let spec = only_submit(effects);
    assert!(spec.key.is_file_op(), "{spec:?}");
    assert_eq!(spec.priority, Priority::High);
    let TaskKind::FileOp(request) = spec.kind.clone() else {
        panic!("{spec:?}");
    };
    (spec, request)
}

fn done(kind: FileOpKind, created: Vec<ItemId>) -> TaskOutcome {
    TaskOutcome::Completed(CompletedOp::Done {
        kind,
        created,
        aborted: false,
    })
}

/// 지금 위치의 위치 표시 결과 (폴더 능력 포함).
fn describe_with(state: &mut WindowState, effects: &[Effect], caps: FolderCaps) {
    let spec = submit_of(effects, TaskKey::Describe(P0));
    let described = TaskOutcome::Described(
        Description {
            crumbs: Vec::new(),
            edit_text: String::new(),
        },
        caps,
    );
    assert!(finish(state, &spec, described).is_empty());
}

/// `C:\work` 에 도착하고 그 폴더 능력까지 받은 상태.
fn work_with(caps: FolderCaps) -> (WindowState, Location) {
    let mut state = new_state();
    let work = at(&["PC", "C:", "work"]);
    reduce(&mut state, Command::NavigateRequested(P0, work.clone()));
    let arrived = complete(&mut state, &work);
    describe_with(&mut state, &arrived, caps);
    (state, work)
}

/// `C:\work` 안 항목.
fn in_work(name: &str) -> ItemId {
    pidl(&["PC", "C:", "work", name])
}

// ---------- 흐름 1: 조작 제출 · 결과 (BR-O-33 ~ 35) ----------

/// BR-O-33 · 34: 조작마다 고유 `Op` key (High) 로 제출하고 진행 중 조작 (상태 표시줄 작업 수) 에 넣음, 결과가
/// 오면 뺌. 같은 결과 두 번 · 모르는 key 의 결과는 무시 (작업 수가 음수가 되지 않음).
#[test]
fn every_winder_op_gets_its_own_key_and_counts_while_running() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let copy = FileOpRequest {
        kind: FileOpKind::Copy,
        items: vec![in_work("a.txt")],
        target: Some(work.clone()),
        origin: origin(Surface::Column),
    };
    let (first, request) = op_submit(&reduce(&mut state, Command::FileOpRequested(copy.clone())));
    assert_eq!(request, copy);
    let (second, _) = op_submit(&reduce(&mut state, Command::FileOpRequested(copy)));
    assert_ne!(first.key, second.key);
    assert_eq!(
        state.ops.winder.iter().copied().collect::<Vec<_>>(),
        [first.key, second.key]
    );
    finish(&mut state, &first, done(FileOpKind::Copy, Vec::new()));
    assert_eq!(state.ops.winder.len(), 1);
    assert!(finish(&mut state, &first, TaskOutcome::Cancelled).is_empty());
    let unknown = TaskSpec {
        key: TaskKey::Op(999),
        ..second.clone()
    };
    assert!(finish(&mut state, &unknown, TaskOutcome::Cancelled).is_empty());
    assert_eq!(state.ops.winder.len(), 1);
    finish(&mut state, &second, TaskOutcome::Cancelled);
    assert!(state.ops.winder.is_empty());
    assert!(banners(&state).is_empty());
}

/// 실행할 수 없는 모양의 요청 (항목 · 대상 없음, 이름 바꾸기 항목 2개 · 검사를 그대로 통과하지 못한 이름) 은
/// 조용히 무시, 완전한 요청은 모두 제출.
#[test]
fn incomplete_op_requests_are_ignored() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let a = in_work("a.txt");
    let request = |kind: FileOpKind, items: Vec<ItemId>, target: Option<Location>| FileOpRequest {
        kind,
        items,
        target,
        origin: origin(Surface::Column),
    };
    let rename = |name: &str| FileOpKind::Rename {
        new_name: name.to_owned(),
    };
    for ignored in [
        request(FileOpKind::Copy, vec![a.clone()], None),
        request(FileOpKind::Move, Vec::new(), Some(work.clone())),
        request(FileOpKind::Recycle, Vec::new(), None),
        request(FileOpKind::DeletePermanent, Vec::new(), None),
        request(rename("b.txt"), Vec::new(), None),
        request(rename("b.txt"), vec![a.clone(), in_work("c.txt")], None),
        request(rename("b?.txt"), vec![a.clone()], None),
        request(rename(" b.txt"), vec![a.clone()], None),
        request(rename(""), vec![a.clone()], None),
        request(FileOpKind::NewFolder, Vec::new(), None),
        request(FileOpKind::Paste { sequence: 0 }, Vec::new(), None),
    ] {
        assert!(
            reduce(&mut state, Command::FileOpRequested(ignored.clone())).is_empty(),
            "{ignored:?}"
        );
    }
    assert!(state.ops.winder.is_empty());
    for accepted in [
        request(FileOpKind::DeletePermanent, vec![a.clone()], None),
        request(FileOpKind::Move, vec![a.clone()], Some(work.clone())),
        request(rename("b.txt"), vec![a.clone()], None),
        request(
            FileOpKind::Paste { sequence: 0 },
            Vec::new(),
            Some(work.clone()),
        ),
    ] {
        let (_, submitted) = op_submit(&reduce(
            &mut state,
            Command::FileOpRequested(accepted.clone()),
        ));
        assert_eq!(submitted, accepted);
    }
    assert_eq!(state.ops.winder.len(), 4);
    // 휴지통 삭제가 아닌 조작은 U1 휴지통 기록과 무관.
    assert!(state.recycle.deleting.is_empty());
}

/// BR-O-36 · AC-04-1: 결과 항목은 완료 시점에 출처 pane 이 (이동 중이 아니고) 대상 폴더를 보고 있을 때만 선택.
/// 다른 폴더가 대상 · 결과 항목 없음 · 이동 중 · 다른 곳 도착 뒤 늦은 완료 = 선택 없음.
#[test]
fn results_are_selected_only_while_the_pane_shows_the_target() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let other = at(&["PC", "C:", "other"]);
    let copied = in_work("a - 복사본.txt");
    let copy_to = |target: &Location| {
        Command::FileOpRequested(FileOpRequest {
            kind: FileOpKind::Copy,
            items: vec![in_work("a.txt")],
            target: Some(target.clone()),
            origin: origin(Surface::DefaultView),
        })
    };
    let copy_done = || done(FileOpKind::Copy, vec![copied.clone()]);

    let (spec, _) = op_submit(&reduce(&mut state, copy_to(&work)));
    assert_eq!(
        finish(&mut state, &spec, copy_done()),
        [Effect::SelectItems(P0, vec![copied.clone()])]
    );
    let (spec, _) = op_submit(&reduce(&mut state, copy_to(&other)));
    assert!(finish(&mut state, &spec, copy_done()).is_empty());
    let (spec, _) = op_submit(&reduce(&mut state, copy_to(&work)));
    assert!(finish(&mut state, &spec, done(FileOpKind::Copy, Vec::new())).is_empty());

    let (moving, _) = op_submit(&reduce(&mut state, copy_to(&work)));
    reduce(&mut state, Command::NavigateRequested(P0, other.clone()));
    reduce(&mut state, Command::NavigationPending(P0));
    assert!(finish(&mut state, &moving, copy_done()).is_empty());
    let (late, _) = op_submit(&reduce(&mut state, copy_to(&work)));
    reduce(&mut state, Command::LocationChanged(P0, other.clone()));
    assert!(finish(&mut state, &late, copy_done()).is_empty());

    let (back, _) = op_submit(&reduce(&mut state, copy_to(&work)));
    go(&mut state, &work);
    assert_eq!(
        finish(&mut state, &back, copy_done()),
        [Effect::SelectItems(P0, vec![copied])]
    );
}

/// BR-O-35: 실패 중 시작 전 실패 (`fileop::not_started`) 만 배너 `OpNotStarted`. 항목별 실패 · 취소 · 일부 중단
/// 완료 = 안내 없음 (Windows 대화상자가 이미 알림, 로그는 화면 계층).
#[test]
fn only_not_started_failures_show_a_banner() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let new_folder = || Command::NewFolderRequested(P0, Surface::DefaultView, work.clone());
    for outcome in [
        TaskOutcome::Failed(AppError::io("사용 중")),
        TaskOutcome::Failed(AppError::cancelled()),
        TaskOutcome::Cancelled,
        TaskOutcome::Completed(CompletedOp::Done {
            kind: FileOpKind::NewFolder,
            created: Vec::new(),
            aborted: true,
        }),
    ] {
        let (spec, _) = op_submit(&reduce(&mut state, new_folder()));
        assert!(finish(&mut state, &spec, outcome).is_empty());
    }
    assert!(banners(&state).is_empty());
    let (spec, _) = op_submit(&reduce(&mut state, new_folder()));
    let failed = TaskOutcome::Failed(not_started("대상 폴더 없음"));
    assert!(finish(&mut state, &spec, failed).is_empty());
    assert!(matches!(
        state.notices[..],
        [(_, NoticeKind::OpNotStarted { .. })]
    ));
    assert_eq!(
        banners(&state),
        [text_with(
            StrKey::OpNotStarted,
            &["대상 폴더 없음 (찾을 수 없음)"]
        )]
    );
}

/// BR-O-10 · 17 · domain-entities 9절: 폴더 능력은 위치 표시 결과 (`Described`) 와 함께 와서 pane 에 보관,
/// 지금 위치 것만 쓰고 (다른 곳 도착 = 모름) 늦은 결과는 버림.
#[test]
fn folder_caps_arrive_with_the_location_description() {
    let state = new_state();
    assert_eq!(state.panes[0].folder_caps(), FolderCaps::default());
    let (mut state, work) = work_with(PLAIN_FOLDER);
    assert_eq!(state.panes[0].caps, Some((work.clone(), PLAIN_FOLDER)));
    assert_eq!(state.panes[0].folder_caps(), PLAIN_FOLDER);

    let other = at(&["PC", "C:", "other"]);
    reduce(&mut state, Command::NavigateRequested(P0, other.clone()));
    let stale = complete(&mut state, &other);
    assert_eq!(state.panes[0].folder_caps(), FolderCaps::default());
    assert_eq!(state.panes[0].caps_at(&work), PLAIN_FOLDER);
    let back = at(&["PC", "C:", "back"]);
    reduce(&mut state, Command::NavigateRequested(P0, back.clone()));
    let fresh = complete(&mut state, &back);
    describe_with(&mut state, &stale, FolderCaps::default());
    assert_eq!(state.panes[0].caps, Some((work, PLAIN_FOLDER)));
    let zip = FolderCaps {
        file_system: false,
        accepts_paste: true,
    };
    describe_with(&mut state, &fresh, zip);
    assert_eq!(state.panes[0].folder_caps(), zip);
}

// ---------- 흐름 2: 클립보드 · 붙여넣기 (BR-O-08 ~ 10) ----------

/// BR-O-08 · 10: 복사 · 잘라내기 = 선택 항목을 클립보드에 (조작 아님, 선택 없으면 무시), 클립보드 변경 알림 =
/// 파일 형식 여부 보관.
#[test]
fn copy_and_cut_put_the_selection_on_the_clipboard() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let a = in_work("a.txt");
    for intent in [ClipIntent::Copy, ClipIntent::Cut] {
        let command = Command::ClipboardRequested(
            intent,
            snapshot(Surface::DefaultView, &work, vec![a.clone()]),
        );
        assert_eq!(
            reduce(&mut state, command),
            [Effect::SetClipboard(intent, vec![a.clone()])]
        );
        let empty =
            Command::ClipboardRequested(intent, snapshot(Surface::Column, &work, Vec::new()));
        assert!(reduce(&mut state, empty).is_empty());
    }
    assert!(state.ops.winder.is_empty());
    assert_eq!(state.clipboard, ClipboardState::default());
    let files = ClipboardState {
        has_files: true,
        sequence: 0,
    };
    assert!(reduce(&mut state, Command::ClipboardChanged(files)).is_empty());
    assert_eq!(state.clipboard, files);
    reduce(
        &mut state,
        Command::ClipboardChanged(ClipboardState::default()),
    );
    assert!(!state.clipboard.has_files);
}

/// BR-O-09 · 10 · AC-04-4: 붙여넣기 = 클립보드에 파일 형식이 있고 대상이 붙여넣기를 받을 때만 (버튼 활성과 같은
/// 판정) 셸 위임 조작 제출. 결과 항목을 모르므로 선택 없음 (BR-O-36).
#[test]
fn paste_needs_files_and_a_folder_that_accepts_them() {
    let zip = FolderCaps {
        file_system: false,
        accepts_paste: true,
    };
    let (mut state, work) = work_with(zip);
    let paste =
        |folder: &Location| Command::PasteRequested(P0, Surface::DefaultView, folder.clone());
    assert!(reduce(&mut state, paste(&work)).is_empty());
    reduce(
        &mut state,
        Command::ClipboardChanged(ClipboardState {
            has_files: true,
            sequence: 0,
        }),
    );
    let (spec, request) = op_submit(&reduce(&mut state, paste(&work)));
    assert_eq!(
        request,
        FileOpRequest {
            kind: FileOpKind::Paste { sequence: 0 },
            items: Vec::new(),
            target: Some(work.clone()),
            origin: origin(Surface::DefaultView),
        }
    );
    assert!(
        finish(
            &mut state,
            &spec,
            done(FileOpKind::Paste { sequence: 0 }, Vec::new())
        )
        .is_empty()
    );
    // 능력을 모르는 폴더.
    assert!(reduce(&mut state, paste(&at(&["PC", "C:", "other"]))).is_empty());

    let refuses = FolderCaps {
        file_system: true,
        accepts_paste: false,
    };
    let (mut state, work) = work_with(refuses);
    reduce(
        &mut state,
        Command::ClipboardChanged(ClipboardState {
            has_files: true,
            sequence: 0,
        }),
    );
    assert!(reduce(&mut state, paste(&work)).is_empty());
}

// ---------- 흐름 4 · 5: 이름 바꾸기 · 새 폴더 (BR-O-14 ~ 17, AC-06-1 ~ 3) ----------

/// BR-O-14 · 15 · AC-06-1: 이름 바꾸기 = 선택 첫 항목 편집 시작 (출처 화면 방식, 기본 보기 여러 항목은 Windows
/// 여러 항목 이름 바꾸기). 선택이 없으면 무시.
#[test]
fn rename_starts_editing_the_first_selected_item() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let (a, b) = (in_work("a.txt"), in_work("b.txt"));
    for surface in [Surface::DefaultView, Surface::Column] {
        let command =
            Command::RenameRequested(snapshot(surface, &work, vec![a.clone(), b.clone()]));
        assert_eq!(
            reduce(&mut state, command),
            [Effect::BeginRename(P0, surface, a.clone())]
        );
    }
    let empty = Command::RenameRequested(snapshot(Surface::Column, &work, Vec::new()));
    assert!(reduce(&mut state, empty).is_empty());
}

/// BR-O-15 · 16 · AC-06-2: 편집 상자 확정 = `check_name`. 금지 문자 = 안내 풍선 (`NameForbidden`) + 편집 유지,
/// 공백뿐 · 원래 이름 = 조작 없음 (안내 지움), 새 이름 = 앞뒤 공백을 뗀 이름으로 이름 바꾸기 (대소문자만
/// 바꿔도). 완료 = 지금 폴더의 바뀐 항목 선택.
#[test]
fn a_committed_name_is_checked_before_renaming() {
    let (mut state, _) = work_with(PLAIN_FOLDER);
    let a = in_work("a.txt");
    let commit = |text: &str| Command::RenameCommitted {
        origin: origin(Surface::Column),
        item: a.clone(),
        original: "a.txt".to_owned(),
        text: text.to_owned(),
    };
    assert_eq!(
        reduce(&mut state, commit("a?.txt")),
        [Effect::BeginRename(P0, Surface::Column, a.clone())]
    );
    assert!(matches!(
        state.notices[..],
        [(_, NoticeKind::NameForbidden { ch: '?' })]
    ));
    assert_eq!(
        banners(&state),
        [text_with(StrKey::NameForbidden, &[r#"\ / : * ? " < > |"#])]
    );
    assert!(state.ops.winder.is_empty());
    assert!(reduce(&mut state, commit("   ")).is_empty());
    assert!(state.notices.is_empty());
    assert!(reduce(&mut state, commit("  a.txt ")).is_empty());

    let (spec, request) = op_submit(&reduce(&mut state, commit("  b.txt ")));
    let renamed = FileOpKind::Rename {
        new_name: "b.txt".to_owned(),
    };
    assert_eq!(
        request,
        FileOpRequest {
            kind: renamed.clone(),
            items: vec![a.clone()],
            target: None,
            origin: origin(Surface::Column),
        }
    );
    let (_, case_only) = op_submit(&reduce(&mut state, commit("A.txt")));
    assert_eq!(
        case_only.kind,
        FileOpKind::Rename {
            new_name: "A.txt".to_owned()
        }
    );
    let b = in_work("b.txt");
    assert_eq!(
        finish(&mut state, &spec, done(renamed, vec![b.clone()])),
        [Effect::SelectItems(P0, vec![b])]
    );
}

/// BR-O-17 · AC-06-3: 새 폴더 = 파일 시스템 폴더에서만 (능력 모름 · 가상 폴더 = 무시), 완료 = 만든 폴더 선택 +
/// 출처 화면 방식의 이름 편집.
#[test]
fn a_new_folder_is_selected_and_renamed_where_it_was_made() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let made = in_work("새 폴더 (2)");
    for surface in [Surface::DefaultView, Surface::Column] {
        let command = Command::NewFolderRequested(P0, surface, work.clone());
        let (spec, request) = op_submit(&reduce(&mut state, command));
        assert_eq!(
            request,
            FileOpRequest {
                kind: FileOpKind::NewFolder,
                items: Vec::new(),
                target: Some(work.clone()),
                origin: origin(surface),
            }
        );
        assert_eq!(
            finish(
                &mut state,
                &spec,
                done(FileOpKind::NewFolder, vec![made.clone()])
            ),
            [
                Effect::SelectItems(P0, vec![made.clone()]),
                Effect::BeginRename(P0, surface, made.clone()),
            ]
        );
    }
    let unknown = Command::NewFolderRequested(P0, Surface::DefaultView, Location::ThisPc);
    assert!(reduce(&mut state, unknown).is_empty());
    let virtual_folder = FolderCaps {
        file_system: false,
        accepts_paste: true,
    };
    let (mut state, folder) = work_with(virtual_folder);
    let command = Command::NewFolderRequested(P0, Surface::DefaultView, folder);
    assert!(reduce(&mut state, command).is_empty());
}

// ---------- 흐름 6 · 7: 실행 취소 · 속성 · 메뉴 (BR-O-20 · 26 ~ 28, AC-07-2 · AC-08-3) ----------

/// BR-O-28: 명령 모음 속성 = 선택 항목 (여러 개 = 합친 속성 창), 선택 없음 = 현재 폴더.
#[test]
fn properties_show_the_selection_or_the_current_folder() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let items = vec![in_work("a.txt"), in_work("b.txt")];
    let command =
        Command::PropertiesRequested(snapshot(Surface::DefaultView, &work, items.clone()));
    assert_eq!(
        reduce(&mut state, command),
        [Effect::ShowProperties(PropertiesTarget::Items(items))]
    );
    let command = Command::PropertiesRequested(snapshot(Surface::DefaultView, &work, Vec::new()));
    assert_eq!(
        reduce(&mut state, command),
        [Effect::ShowProperties(PropertiesTarget::Folder(work))]
    );
}

/// BR-O-20 · AC-07-2: 기본 보기 밖 실행 취소 · 다시 실행 = 트리 · 주소창 표시 · 그 밖 → 활성 pane 기본 보기에
/// 전달, 칼럼뷰 → 기본 보기가 아닌 화면 경로, 기본 보기 · 입력란 = Winder 개입 없음. 작업 제출 없음 (셸 기록).
#[test]
fn undo_outside_the_default_view_goes_to_the_shell_record() {
    let mut state = new_state();
    for action in [UndoAction::Undo, UndoAction::Redo] {
        for context in KeyContext::ALL {
            let expected = match context {
                KeyContext::Tree | KeyContext::AddressBar | KeyContext::Other => {
                    vec![Effect::ForwardUndo(P0, action)]
                }
                KeyContext::Column => vec![Effect::UndoNonView(P0, action)],
                KeyContext::View
                | KeyContext::AddressEdit
                | KeyContext::SearchBox
                | KeyContext::NameEdit => Vec::new(),
            };
            assert_eq!(
                reduce(&mut state, Command::UndoRequested(action, context)),
                expected,
                "{action:?} {context:?}"
            );
        }
    }
    assert!(state.ops.winder.is_empty());
}

/// BR-O-26 · 27 · AC-08-3: 앱 처리 동사 - 이름 바꾸기 = 출처 화면 편집, 새 폴더 = 새 폴더 조작, 열기 = 같은
/// pane 이동, 새 창에서 열기 = 새 프로세스, 파일 위치 열기 = 상위로 이동 후 선택 (이미 상위면 선택만). 확장
/// 오류 = 상태 · 효과 없음.
#[test]
fn app_menu_verbs_are_handled_by_winder() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let sub = at(&["PC", "C:", "work", "sub"]);
    let sub_id = sub.item_id().unwrap().clone();
    let file = pidl(&["PC", "C:", "work", "sub", "f.txt"]);
    let verb = |state: &mut WindowState, verb: AppVerb| {
        reduce(state, Command::MenuAppVerb(origin(Surface::Column), verb))
    };

    assert_eq!(
        verb(&mut state, AppVerb::Rename(file.clone())),
        [Effect::BeginRename(P0, Surface::Column, file.clone())]
    );
    let (spec, request) = op_submit(&verb(&mut state, AppVerb::NewFolder(work.clone())));
    assert_eq!(
        (request.kind, request.target, request.origin),
        (
            FileOpKind::NewFolder,
            Some(work.clone()),
            origin(Surface::Column)
        )
    );
    finish(&mut state, &spec, TaskOutcome::Cancelled);

    let launched = verb(&mut state, AppVerb::OpenInNewWindow(sub_id.clone()));
    assert!(
        matches!(&launched[..], [Effect::LaunchNewWindow(Some(target), _)] if target.same_place(&sub)),
        "{launched:?}"
    );
    let opened = navigations(&verb(&mut state, AppVerb::OpenFolder(sub_id)));
    assert!(
        opened.len() == 1 && opened[0].same_place(&sub),
        "{opened:?}"
    );
    complete(&mut state, &sub);
    assert_eq!(
        verb(&mut state, AppVerb::OpenFileLocation(file.clone())),
        [Effect::SelectItem(P0, file.clone())]
    );
    go(&mut state, &work);
    let moved = navigations(&verb(&mut state, AppVerb::OpenFileLocation(file.clone())));
    assert!(moved.len() == 1 && moved[0].same_place(&sub), "{moved:?}");
    let arrived = complete(&mut state, &sub);
    assert!(
        arrived.contains(&Effect::SelectItem(P0, file)),
        "{arrived:?}"
    );

    let before = state.clone();
    assert!(reduce(&mut state, Command::MenuFailed("ext".to_owned())).is_empty());
    assert_eq!(state, before);
}

/// 모르는 pane 의 U3 명령은 무시 (작업 제출 · 효과 없음).
#[test]
fn file_commands_for_an_unknown_pane_are_ignored() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    reduce(
        &mut state,
        Command::ClipboardChanged(ClipboardState {
            has_files: true,
            sequence: 0,
        }),
    );
    let ghost = PaneId(9);
    let a = in_work("a.txt");
    let ghost_origin = OpOrigin {
        pane: ghost,
        surface: Surface::Column,
    };
    for command in [
        Command::PasteRequested(ghost, Surface::DefaultView, work.clone()),
        Command::NewFolderRequested(ghost, Surface::DefaultView, work.clone()),
        Command::RenameRequested(SelectionSnapshot {
            pane: ghost,
            surface: Surface::Column,
            folder: work.clone(),
            items: vec![a.clone()],
        }),
        Command::RenameCommitted {
            origin: ghost_origin,
            item: a.clone(),
            original: "a.txt".to_owned(),
            text: "b.txt".to_owned(),
        },
        Command::MenuAppVerb(ghost_origin, AppVerb::Rename(a.clone())),
        Command::MenuAppVerb(ghost_origin, AppVerb::OpenFolder(a.clone())),
    ] {
        assert!(
            reduce(&mut state, command.clone()).is_empty(),
            "{command:?}"
        );
    }
    assert!(state.ops.winder.is_empty());
}

// ---------- 흐름 9: 창 닫기 중 작업 (BR-O-37 · 38, LC-26) ----------

/// BR-O-37 (U1 그대로): 조작 · 셸 참조가 없으면 바로 종료, 종료 뒤 · 열린 창의 닫기 확인은 무시.
#[test]
fn closing_while_idle_exits_at_once() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)).is_empty());
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::RefWarn)).is_empty());
    assert!(!state.shell_ref_warned());
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [Effect::Exit(ExitCode::Normal)]
    );
    assert_eq!(state.close, CloseState::Open);
    assert!(reduce(&mut state, Command::CloseRequested).is_empty());
}

/// BR-O-37 · LC-26 · AC-04-1 (데이터 안전): 조작 중 닫기 = 창 숨김 (`Closing`), 다시 닫기 무시, 마지막 조작이
/// 끝나면 500ms 확인 예약 (숨긴 창이라 선택 · 편집 없음), 확인 때 그대로 0 이면 클립보드 확정 + 종료 1회.
#[test]
fn closing_with_a_running_op_hides_the_window_until_it_ends() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let command = Command::NewFolderRequested(P0, Surface::DefaultView, work);
    let (spec, _) = op_submit(&reduce(&mut state, command));
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [Effect::HideWindow]
    );
    assert_eq!(state.close, CloseState::Closing);
    assert!(reduce(&mut state, Command::CloseRequested).is_empty());
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)).is_empty());
    assert_eq!(
        finish(
            &mut state,
            &spec,
            done(FileOpKind::NewFolder, vec![in_work("새 폴더")])
        ),
        [Effect::ScheduleCloseCheck(
            CloseCheck::ExitConfirm,
            EXIT_IDLE_CONFIRM
        )]
    );
    assert_eq!(EXIT_IDLE_CONFIRM, Duration::from_millis(500));
    assert_eq!(
        reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)),
        [Effect::FlushClipboard, Effect::ExitWhenIdle]
    );
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)).is_empty());
    assert!(reduce(&mut state, Command::ShellRefsChanged(0)).is_empty());
}

/// BR-O-38 · LC-26: 셸 참조도 프로세스를 유지. 셸 참조만 남으면 30분 Warn 확인 예약 → 그때도 참조만 남았으면
/// Warn 판정 1회 (종료 안 함, 다시 예약 안 함). 모두 0 → 500ms 확인, 그 사이 참조가 다시 생기면 종료 안 함.
#[test]
fn shell_references_keep_the_process_and_warn_once() {
    let mut state = new_state();
    assert!(reduce(&mut state, Command::ShellRefsChanged(2)).is_empty());
    assert_eq!(state.ops.shell_refs, 2);
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [
            Effect::HideWindow,
            Effect::ScheduleCloseCheck(CloseCheck::RefWarn, SHELL_REF_WARN_AFTER)
        ]
    );
    assert_eq!(SHELL_REF_WARN_AFTER, Duration::from_secs(30 * 60));
    assert!(reduce(&mut state, Command::ShellRefsChanged(1)).is_empty());
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::RefWarn)).is_empty());
    assert!(state.shell_ref_warned());

    let delete = only_submit(&reduce(&mut state, Command::RecycleRequested(vec![id(1)])));
    assert!(finish(&mut state, &delete, TaskOutcome::Cancelled).is_empty());
    assert_eq!(
        reduce(&mut state, Command::ShellRefsChanged(0)),
        [Effect::ScheduleCloseCheck(
            CloseCheck::ExitConfirm,
            EXIT_IDLE_CONFIRM
        )]
    );
    assert!(reduce(&mut state, Command::ShellRefsChanged(1)).is_empty());
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)).is_empty());
    assert_eq!(
        reduce(&mut state, Command::ShellRefsChanged(0)),
        [Effect::ScheduleCloseCheck(
            CloseCheck::ExitConfirm,
            EXIT_IDLE_CONFIRM
        )]
    );
    assert_eq!(
        reduce(&mut state, Command::CloseCheckDue(CloseCheck::ExitConfirm)),
        [Effect::FlushClipboard, Effect::ExitWhenIdle]
    );
}

/// LC-26: Warn 확인은 그때 Winder 조작이 있거나 참조가 없으면 판정하지 않음. 휴지통 복원 (debug) 도 진행 중
/// 조작이라 닫기를 미룸.
#[test]
fn the_reference_warning_needs_references_only_and_restores_count_as_ops() {
    let mut state = new_state();
    state.recycle.last = Some(record(1));
    let restore = only_submit(&reduce(&mut state, Command::UndoRecycle));
    assert!(state.ops.winder.contains(&restore.key));
    reduce(&mut state, Command::ShellRefsChanged(1));
    assert_eq!(
        reduce(&mut state, Command::CloseRequested),
        [Effect::HideWindow]
    );
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::RefWarn)).is_empty());
    assert!(!state.shell_ref_warned());
    reduce(&mut state, Command::ShellRefsChanged(0));
    let report = RestoreReport {
        record: record(1),
        results: vec![ItemRestore::Restored],
    };
    assert_eq!(
        finish(&mut state, &restore, TaskOutcome::Restored(report)),
        [Effect::ScheduleCloseCheck(
            CloseCheck::ExitConfirm,
            EXIT_IDLE_CONFIRM
        )]
    );
    assert!(reduce(&mut state, Command::CloseCheckDue(CloseCheck::RefWarn)).is_empty());
    assert!(!state.shell_ref_warned());
}

// ---------- U4 칼럼뷰 (계획 Step C4) ----------

/// U4 시험 나무: 뿌리 `[A0][A1]` "C:" 아래 Docs/ (a.txt), b.txt.
fn u4_rig() -> (common::ColumnRig, ItemId, ItemId, ItemId, ItemId) {
    let mut shell = common::FakeShell::default();
    let top = shell.add(&ItemId::desktop(), &[0xA0], "PC", ItemKind::Folder);
    let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
    let docs = shell.add(&root, &[1], "Docs", ItemKind::Folder);
    let a = shell.add(&docs, &[11], "a.txt", ItemKind::File);
    let b = shell.add(&root, &[2], "b.txt", ItemKind::File);
    let mut rig = common::ColumnRig::new(shell, common::place(&root, "C:"));
    rig.settle();
    (rig, root, docs, a, b)
}

/// BR-C-16 · 17 · 55 · 흐름 1: 칼럼뷰로 = 기본 보기 숨김, 장치 준비 (창당 1회: 알림 효과 + `Graphics` 작업),
/// 뿌리 = pane 위치 열 0 열거 (High), 기본 보기 선택을 열 0 에서 선택, 감시 집합. 이미 칼럼뷰 = 변화 없음.
#[test]
fn switching_to_the_column_view_hides_the_default_view() {
    let mut state = new_state();
    let docs = folder(3, "Docs");
    reduce(&mut state, Command::LocationChanged(P0, docs.clone()));
    reduce(
        &mut state,
        Command::DefaultViewSelection(P0, vec![ItemId::new(vec![9])]),
    );
    let fx = reduce(&mut state, Command::SetViewMode(P0, ViewMode::Column));
    assert_eq!(fx[0], Effect::ShowDefaultView(P0, false));
    assert_eq!(fx[1], Effect::PrepareGraphics);
    let specs: Vec<&TaskSpec> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) => Some(spec),
            _ => None,
        })
        .collect();
    assert_eq!(specs[0].key, TaskKey::Graphics);
    assert_eq!(specs[0].kind, TaskKind::PrepareGraphics);
    assert_eq!(specs[1].key, TaskKey::Column(P0, ColumnId(0)));
    assert_eq!(
        specs[1].kind,
        TaskKind::EnumerateColumn {
            folder: docs.clone(),
            sort: SortSpec::default(),
        }
    );
    assert_eq!(specs[1].priority, Priority::High);
    assert_eq!(fx.last(), Some(&Effect::WatchFolders(vec![docs.clone()])));
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyView(..))));
    let p = &state.panes[0];
    assert_eq!(p.view.mode, ViewMode::Column);
    let model = p.column.as_ref().unwrap();
    assert_eq!(model.root, docs);
    assert_eq!(model.columns.len(), 1);
    assert_eq!(state.graphics, GraphicsStatus::Preparing);
    // 기본 보기 선택은 뿌리 자식만 (모양이 틀린 식별자는 상위를 몰라 버림).
    assert!(model.columns[0].selection.items.is_empty());
    assert!(reduce(&mut state, Command::SetViewMode(P0, ViewMode::Column)).is_empty());
    // 장치 준비 결과 (작업 결과 · 화면 계층 명령 모두).
    let spec = specs[0].clone();
    finish(&mut state, &spec, TaskOutcome::Done);
    assert_eq!(state.graphics, GraphicsStatus::Ready);
    reduce(
        &mut state,
        Command::GraphicsReady(Err(AppError::unsupported("no device"))),
    );
    assert_eq!(state.graphics, GraphicsStatus::Failed);
    // 다시 칼럼뷰로 와도 장치 준비는 1회.
    reduce(&mut state, Command::SetViewMode(P0, ViewMode::List));
    let fx = reduce(&mut state, Command::SetViewMode(P0, ViewMode::Column));
    assert!(!fx.contains(&Effect::PrepareGraphics));
}

/// BR-C-17: 칼럼뷰로 바꿀 때의 기본 보기 선택 = 열 0 선택 (열거가 끝나면 BR-C-05: 폴더 1개 = 다음 열).
#[test]
fn the_default_view_selection_carries_into_column_zero() {
    let (rig, root, docs, _, _) = u4_rig();
    let mut state = WindowState::new(
        common::place(&root, "C:"),
        ThemeInfo::default(),
        DEFAULT_DPI,
    );
    reduce(
        &mut state,
        Command::DefaultViewSelection(P0, vec![docs.clone()]),
    );
    let mut rig = common::ColumnRig {
        state,
        shell: rig.shell,
        submitted: Vec::new(),
        now: rig.now,
    };
    rig.run(Command::SetViewMode(P0, ViewMode::Column));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&docs)
    );
    rig.settle();
    assert_eq!(rig.folder_ids(), [Some(root.clone()), Some(docs.clone())]);
    assert_eq!(common::column_invariants(&rig.state), Ok(()));
}

/// BR-C-18: 칼럼뷰에서 다른 보기 = 열 작업 취소, 기본 보기 보이기, 기본 보기가 다른 위치면 pane 위치로 이동
/// (기록 변화 없음) 하고 도착 때 활성 열 선택을 선택, 보기 적용. 같은 위치면 바로 선택.
#[test]
fn leaving_the_column_view_moves_and_selects_in_the_default_view() {
    let (mut rig, root, docs, a, _) = u4_rig();
    rig.click(0, &docs);
    rig.run(Command::ColumnMove {
        pane: P0,
        mv: ColumnMove::Right,
        extend: false,
    });
    rig.settle();
    rig.click(1, &a);
    let back = rig.state.panes[0].history.back().len();
    let fx = rig.run(Command::SetViewMode(P0, ViewMode::List));
    let docs_place = common::place(&docs, "Docs");
    assert!(fx.contains(&Effect::ShowDefaultView(P0, true)));
    assert!(fx.contains(&Effect::Navigate(P0, docs_place.clone())));
    assert!(fx.contains(&Effect::WatchFolders(Vec::new())));
    let view = ViewState {
        mode: ViewMode::List,
        ..ViewState::default()
    };
    assert!(fx.contains(&Effect::ApplyView(P0, view)));
    assert!(rig.state.panes[0].column.is_none());
    let fx = rig.run(Command::LocationChanged(P0, docs_place.clone()));
    assert!(fx.contains(&Effect::SelectItems(P0, vec![a.clone()])));
    assert_eq!(rig.state.panes[0].history.back().len(), back);
    // 같은 위치 (뿌리) 에서 나가면 이동 없이 선택만.
    let (mut rig, root2, _, _, b) = u4_rig();
    assert_eq!(root2, root);
    rig.click(0, &b);
    let fx = rig.run(Command::SetViewMode(P0, ViewMode::Details));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Navigate(..))));
    assert!(fx.contains(&Effect::SelectItems(P0, vec![b])));
}

/// BR-C-11 · 45: 주소창 파일 경로 · 파일 위치 열기 = 상위 열로 바깥 이동 + 그 열에서 선택 (기본 보기 이동 없음).
#[test]
fn file_targets_select_inside_the_column() {
    let (mut rig, _, docs, a, b) = u4_rig();
    let fx = rig.run(Command::AddressSubmitted(P0, r"C:\Docs\a.txt".to_owned()));
    let spec = only_submit(&fx);
    let fx = rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::Resolved(ResolvedTarget::File {
            parent: common::place(&docs, "Docs"),
            item: a.clone(),
        }),
    ));
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::Navigate(..) | Effect::SelectItem(..)))
    );
    assert_eq!(rig.model().active, 1);
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&a)
    );
    rig.settle();
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&a)
    );
    // 파일 위치 열기 (메뉴) = 같은 판정.
    rig.run(Command::MenuAppVerb(
        OpOrigin {
            pane: P0,
            surface: Surface::Column,
        },
        AppVerb::OpenFileLocation(b.clone()),
    ));
    assert_eq!(rig.model().active, 0);
    assert_eq!(rig.model().columns[0].selection.items, [b]);
    assert_eq!(rig.model().columns.len(), 1);
    assert_eq!(common::column_invariants(&rig.state), Ok(()));
}

/// BR-C-52: 칼럼뷰 pane 의 검색 = 결과 동안 기본 보기 (자세히, 모드 값은 `Column` 유지), 검색 닫기 = 칼럼뷰로
/// 복귀 (뿌리 = 도착 위치).
#[test]
fn search_results_show_in_the_default_view_and_closing_returns() {
    let (mut rig, root, _, _, _) = u4_rig();
    let fx = rig.run(Command::SearchSubmitted(P0, "report".to_owned()));
    let spec = only_submit(&fx);
    assert!(rig.state.panes[0].column.is_some());
    let results = Location::Item {
        id: ItemId::new(vec![0x55]),
        name: "검색".to_owned(),
    };
    let fx = rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::SearchReady {
            location: results.clone(),
            source: SearchSource::Indexed,
        },
    ));
    assert!(fx.contains(&Effect::ShowDefaultView(P0, true)));
    assert!(fx.contains(&Effect::Navigate(P0, results.clone())));
    assert!(rig.state.panes[0].column.is_none());
    assert_eq!(rig.state.panes[0].view.mode, ViewMode::Column);
    rig.run(Command::LocationChanged(P0, results));
    assert!(rig.state.panes[0].search.is_showing());
    assert!(rig.state.panes[0].column.is_none());
    // 검색 중 칼럼뷰 단추 = 값만 그대로.
    assert!(
        rig.run(Command::SetViewMode(P0, ViewMode::Column))
            .is_empty()
    );
    let fx = rig.run(Command::SearchClosed(P0));
    assert!(fx.iter().any(|e| matches!(e, Effect::Navigate(..))));
    let fx = rig.run(Command::LocationChanged(P0, common::place(&root, "C:")));
    assert!(fx.contains(&Effect::ShowDefaultView(P0, false)));
    let model = rig.model();
    assert!(model.root.same_place(&common::place(&root, "")));
    assert_eq!(common::column_invariants(&rig.state), Ok(()));
}

/// 칼럼뷰 동안 숨긴 기본 보기의 이동 이벤트 = pane 위치 아님 (무시, 이동 표시만 정리).
#[test]
fn hidden_default_view_events_are_ignored() {
    let (mut rig, root, _, _, _) = u4_rig();
    rig.run(Command::NavigationPending(P0));
    assert!(!rig.state.panes[0].nav.navigating);
    let fx = rig.run(Command::LocationChanged(P0, folder(9, "elsewhere")));
    assert!(fx.is_empty());
    assert!(
        rig.state.panes[0]
            .location
            .same_place(&common::place(&root, ""))
    );
}

/// BR-C-21 · 20: 정렬 변경 = 열린 열 모두 다시 정렬 (다시 열거 없음), 표시 옵션 변경 = 열린 열 모두 다시 열거 (Low).
/// 새로 고침 = 다시 열거 (High), 기본 보기 새로 고침 없음.
#[test]
fn sort_display_options_and_refresh_in_the_column_view() {
    let (mut rig, _, docs, _, _) = u4_rig();
    let descending = SortSpec {
        key: SortKey::name(),
        descending: true,
    };
    let fx = rig.run(Command::SetSort(P0, descending));
    assert!(!fx.iter().any(|e| matches!(e, Effect::SubmitTask(_))));
    let names: Vec<&str> = rig.model().columns[0]
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["Docs", "b.txt"]);
    rig.click(0, &docs);
    rig.settle();
    let options = DisplayOptions {
        show_hidden: true,
        ..DisplayOptions::default()
    };
    let fx = rig.run(Command::DisplayOptionsChanged(options));
    let rescans: Vec<Priority> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) if matches!(spec.kind, TaskKind::EnumerateColumn { .. }) => {
                Some(spec.priority)
            }
            _ => None,
        })
        .collect();
    assert_eq!(rescans, [Priority::Low, Priority::Low]);
    rig.settle();
    let fx = rig.run(Command::Refresh(P0));
    assert!(!fx.contains(&Effect::RefreshView(P0)));
    assert_eq!(
        fx.iter()
            .filter(|e| matches!(e, Effect::SubmitTask(spec) if spec.priority == Priority::High))
            .count(),
        2
    );
}

/// BR-C-42 · BR-O-36: 조작 뒤 결과 항목 = 활성 열 선택 (열에 아직 없으면 보관), 폴더 능력 = 그 폴더 열의 능력.
#[test]
fn created_items_are_selected_in_the_active_column() {
    let (mut rig, root, _, _, _) = u4_rig();
    let caps = rig.state.panes[0].caps_at(&common::place(&root, ""));
    assert!(caps.file_system && caps.accepts_paste);
    let fx = rig.run(Command::NewFolderRequested(
        P0,
        Surface::Column,
        common::place(&root, "C:"),
    ));
    let spec = only_submit(&fx);
    let created = common::child_of(&root, &[50]);
    let fx = rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::Completed(CompletedOp::Done {
            kind: FileOpKind::NewFolder,
            created: vec![created.clone()],
            aborted: false,
        }),
    ));
    assert!(fx.contains(&Effect::SelectItems(P0, vec![created.clone()])));
    assert!(fx.contains(&Effect::BeginRename(P0, Surface::Column, created.clone())));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&created)
    );
    // 감시 다시 열거가 새 폴더를 가져오면 그 열이 열린다 (선택 = 폴더 1개).
    rig.shell.add(&root, &[50], "새 폴더", ItemKind::Folder);
    rig.run(Command::ColumnChanged {
        pane: P0,
        folder: common::place(&root, ""),
    });
    rig.settle();
    assert_eq!(rig.folder_ids(), [Some(root), Some(created)]);
    assert_eq!(common::column_invariants(&rig.state), Ok(()));
}

// ---------- 1.0.3 감사 (이슈 #1 ~ #3): 늦은 결과가 다른 대상에 닿지 않음 ----------

/// 이슈 #1: 붙여넣기 요청은 요청할 때의 클립보드 순번을 가진다.
#[test]
fn a_paste_request_names_the_clipboard_content_it_saw() {
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let clipboard = |sequence| {
        Command::ClipboardChanged(ClipboardState {
            has_files: true,
            sequence,
        })
    };
    reduce(&mut state, clipboard(41));
    let paste = Command::PasteRequested(P0, Surface::CommandBar, work);
    let (_, request) = op_submit(&reduce(&mut state, paste));
    reduce(&mut state, clipboard(42));
    assert_eq!(request.kind, FileOpKind::Paste { sequence: 41 });
}

/// 이슈 #2: 같은 폴더를 보는 다른 탭은 새 폴더 완료의 선택 · 이름 편집을 받지 않는다. 원래 탭에 있으면 1번 받는다.
#[test]
fn a_late_new_folder_only_reaches_the_tab_that_asked() {
    let made = in_work("새 폴더");
    let created = || done(FileOpKind::NewFolder, vec![in_work("새 폴더")]);
    let ask = |state: &mut WindowState, work: &Location| {
        let command = Command::NewFolderRequested(P0, Surface::DefaultView, work.clone());
        op_submit(&reduce(state, command)).0
    };
    let selects = |fx: &[Effect]| {
        fx.iter()
            .filter(|e| matches!(e, Effect::SelectItems(..) | Effect::BeginRename(..)))
            .count()
    };

    // 복제한 탭 (같은 폴더) 이 활성 · 원래 탭을 닫음 · 새 탭이 다른 폴더.
    for (close, elsewhere) in [(false, false), (true, false), (false, true)] {
        let (mut state, work) = work_with(PLAIN_FOLDER);
        let spec = ask(&mut state, &work);
        reduce(&mut state, Command::DuplicateTab(0));
        assert_eq!(state.tabs.current, 1);
        assert!(state.panes[0].already_at(&work));
        if close {
            reduce(&mut state, Command::CloseTab(Some(0)));
        }
        if elsewhere {
            let other = at(&["PC", "C:", "other"]);
            reduce(&mut state, Command::LocationChanged(P0, other));
        }
        let fx = finish(&mut state, &spec, created());
        assert_eq!(selects(&fx), 0, "{fx:?}");
        assert!(state.ops.winder.is_empty());
    }

    // 다른 탭에 다녀온 원래 탭.
    let (mut state, work) = work_with(PLAIN_FOLDER);
    let spec = ask(&mut state, &work);
    reduce(&mut state, Command::DuplicateTab(0));
    reduce(&mut state, Command::SelectTab(0));
    assert_eq!(
        finish(&mut state, &spec, created()),
        [
            Effect::SelectItems(P0, vec![made.clone()]),
            Effect::BeginRename(P0, Surface::DefaultView, made),
        ]
    );
    assert!(finish(&mut state, &spec, created()).is_empty());
}

fn jump(state: &mut WindowState, pane: PaneId, path: &str) -> TaskSpec {
    let fx = reduce(state, Command::JumpRequested(pane, path.to_owned()));
    submit_of(&fx, TaskKey::Pane(pane))
}

/// 이슈 #3: A 다음 B 를 고르면 어느 쪽 확인이 먼저 끝나도 B 로만 간다.
#[test]
fn the_last_quick_jump_wins_in_either_order() {
    let (a, b) = (at(&["PC", "C:", "a"]), at(&["PC", "C:", "b"]));
    for a_first in [true, false] {
        let (mut state, _) = at_work();
        let first = jump(&mut state, P0, r"C:\a");
        let second = jump(&mut state, P0, r"C:\b");
        let mut order = [(&first, &a), (&second, &b)];
        if !a_first {
            order.reverse();
        }
        let mut moves = Vec::new();
        for (spec, target) in order {
            moves.extend(navigations(&finish(
                &mut state,
                spec,
                resolved(target.clone()),
            )));
        }
        assert_eq!(moves, std::slice::from_ref(&b));
    }
}

/// 이슈 #3: 확인하는 동안 탭을 바꾸거나 닫으면 이동하지 않고, 분할을 바꾸면 고른 pane 이 이동한다. 뒤이어 한 다른
/// 이동도 유지된다.
#[test]
fn a_slow_quick_jump_never_moves_another_tab_or_pane() {
    let target = at(&["PC", "C:", "a"]);
    for close in [false, true] {
        let (mut state, work) = at_work();
        let spec = jump(&mut state, P0, r"C:\a");
        reduce(&mut state, Command::NewTab);
        if close {
            reduce(&mut state, Command::CloseTab(Some(0)));
        }
        assert!(finish(&mut state, &spec, resolved(target.clone())).is_empty());
        assert!(state.panes[0].already_at(&work));
    }

    let (mut state, _) = at_work();
    reduce(
        &mut state,
        Command::SetLayout(winder_core::layout::LayoutKind::TwoColumns),
    );
    let spec = jump(&mut state, P0, r"C:\a");
    let other = PaneId(1);
    reduce(
        &mut state,
        Command::ActivatePane {
            pane: other,
            focus: true,
        },
    );
    assert_eq!(
        finish(&mut state, &spec, resolved(target.clone())),
        [Effect::Navigate(P0, target.clone())]
    );
    assert_eq!(state.active, other);

    let (mut state, _) = at_work();
    let spec = jump(&mut state, P0, r"C:\a");
    reduce(
        &mut state,
        Command::NavigateRequested(P0, at(&["PC", "C:", "later"])),
    );
    assert!(finish(&mut state, &spec, resolved(target)).is_empty());
}

/// FR-48: 열지 못한 폴더 · 파일로 바뀐 경로는 기록 확인으로 넘긴다 (주소창 편집으로 바꾸지 않음).
#[test]
fn a_failed_quick_jump_asks_to_check_the_history() {
    let file = TaskOutcome::Resolved(ResolvedTarget::File {
        parent: at(&["PC", "C:", "work"]),
        item: in_work("a"),
    });
    for outcome in [
        TaskOutcome::Failed(AppError::io("경로에 접근할 수 없습니다")),
        file,
    ] {
        let (mut state, _) = at_work();
        let spec = jump(&mut state, P0, r"C:\a");
        assert_eq!(
            finish(&mut state, &spec, outcome),
            [Effect::JumpFailed(r"C:\a".to_owned())]
        );
        assert_eq!(state.panes[0].address.mode, AddressMode::Display);
        assert!(banners(&state).is_empty());
    }
}
