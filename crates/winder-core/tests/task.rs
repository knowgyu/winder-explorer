//! 작업 모델 예시 테스트 (M7, U2 N8). 대상: BR-F-30 ~ 39, BR-F-75, LC-01 · 02, 리뷰 H7 (파일 조작 고유 key),
//! 구현 세부 8 (`Location` · `TaskOutcome` 확장), U2: 새 작업 key · 종류 · 결과 (BR-N-02 · 06 · 08 · 09 ·
//! 32 · 45 · 48 · 62, LC-16 · 22), PIDL 구간 · 앞부분 · 상위 (BR-N-07 · 15 · 42), 비교 이름 (BR-N-27).
//! U4 (계획 Step C4): 열 key = `ColumnId`, 새 key (`Graphics` · `PreviewInfo` · `Details` · `Open`) 와 작업 종류
//! 우선순위, 열 묶음 결과의 마지막 판정 (LC-34 · 35 · 41 · 43, BR-C-06 · 29).

use std::time::Duration;

use winder_core::address::{Description, DriveKinds, ResolveRequest, ResolvedTarget};
use winder_core::column::ColumnId;
use winder_core::fileop::{FileOpKind, FileOpRequest, FolderCaps, OpOrigin, Surface};
use winder_core::filter::FilterSet;
use winder_core::preview::DetailsTarget;
use winder_core::search::{SearchSource, SearchSpec};
use winder_core::task::{
    Acceptance, BatchPolicy, DualQueue, Item, ItemId, ItemKind, LOW_QUEUE_LIMIT, ListTarget,
    Location, PaneId, Priority, Queued, SLOW_THRESHOLD, TaskKey, TaskKind, TaskOutcome, TaskTable,
    WORKER_EXTRA_MAX, WORKER_STUCK_AFTER, WorkerStatus, plan_supervision, worker_count,
};
use winder_core::verify::TvId;
use winder_core::view::SortSpec;

const P0: PaneId = PaneId(0);

fn queued(key: TaskKey, priority: Priority, payload: u32) -> Queued<u32> {
    Queued {
        key,
        generation: 1,
        priority,
        payload,
    }
}

fn payloads(items: Vec<Queued<u32>>) -> Vec<u32> {
    items.into_iter().map(|q| q.payload).collect()
}

/// BR-F-30: 작업 스레드 수 = min(4, 논리 코어 수), 최소 1.
#[test]
fn worker_count_is_the_smaller_of_four_and_the_cores() {
    for (cores, workers) in [
        (0, 1),
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (5, 4),
        (16, 4),
        (usize::MAX, 4),
    ] {
        assert_eq!(worker_count(cores), workers, "{cores}");
    }
}

/// BR-F-32: 보기 작업 key (Pane · Column · Icons · Verify) 와 파일 조작 key (Op), 속한 pane.
#[test]
fn view_task_keys_and_file_operation_keys() {
    for key in [
        TaskKey::Pane(P0),
        TaskKey::Describe(P0),
        TaskKey::Complete(P0),
        TaskKey::CrumbMenu(P0),
        TaskKey::DriveKinds,
        TaskKey::Filter(P0),
        TaskKey::Column(P0, ColumnId(0)),
        TaskKey::Icons(P0),
        TaskKey::Verify(TvId::Tv01),
    ] {
        assert!(key.is_view_task(), "{key:?}");
        assert!(!key.is_file_op(), "{key:?}");
    }
    assert!(TaskKey::Op(1).is_file_op());
    assert!(!TaskKey::Op(1).is_view_task());
    assert_eq!(
        TaskKey::Column(PaneId(2), ColumnId(1)).pane(),
        Some(PaneId(2))
    );
    assert_eq!(TaskKey::Icons(PaneId(1)).pane(), Some(PaneId(1)));
    for key in [
        TaskKey::Pane(PaneId(3)),
        TaskKey::Describe(PaneId(3)),
        TaskKey::Complete(PaneId(3)),
        TaskKey::CrumbMenu(PaneId(3)),
        TaskKey::Filter(PaneId(3)),
    ] {
        assert_eq!(key.pane(), Some(PaneId(3)), "{key:?}");
    }
    assert_eq!(TaskKey::DriveKinds.pane(), None);
    assert_eq!(TaskKey::Verify(TvId::Tv01).pane(), None);
    assert_eq!(TaskKey::Op(3).pane(), None);
}

/// BR-F-32 · BR-N-45: `Pane` key 하나를 경로 해석 · 검색 준비 · 상위 찾기가 함께 써서 새 의도가 이전 것을
/// 대체한다 (2단 큐의 대기 항목도 빠짐). 다른 작업 key 는 서로 대체하지 않는다.
#[test]
fn pane_tasks_share_one_key_and_supersede_each_other() {
    let mut queue = DualQueue::new(8);
    queue.push(queued(TaskKey::Pane(P0), Priority::High, 1));
    let dropped = queue.push(queued(TaskKey::Pane(P0), Priority::High, 2));
    assert_eq!(payloads(dropped), [1]);
    queue.push(queued(TaskKey::Describe(P0), Priority::High, 3));
    queue.push(queued(TaskKey::Complete(P0), Priority::High, 4));
    queue.push(queued(TaskKey::CrumbMenu(P0), Priority::High, 5));
    queue.push(queued(TaskKey::DriveKinds, Priority::High, 6));
    let dropped = queue.push(queued(TaskKey::DriveKinds, Priority::High, 7));
    assert_eq!(payloads(dropped), [6]);
    let order: Vec<u32> = std::iter::from_fn(|| queue.pop().map(|q| q.payload)).collect();
    assert_eq!(order, [2, 3, 4, 5, 7]);
}

fn shitem(payload: &[u8]) -> Vec<u8> {
    let cb = u16::try_from(payload.len() + 2).unwrap();
    let mut bytes = cb.to_le_bytes().to_vec();
    bytes.extend_from_slice(payload);
    bytes
}

fn pidl(items: &[&[u8]]) -> ItemId {
    let segments: Vec<Vec<u8>> = items.iter().map(|p| shitem(p)).collect();
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap()
}

/// BR-N-07 · 15 · 42 (P-05 예시): 구간 = SHITEMID 단위, 앞부분 = 구간 1개 ~ 전체 (마지막 = 자신), 상위 =
/// 마지막 구간 제거 (구간 1개 → 바탕 화면, 바탕 화면 → 없음).
#[test]
fn pidl_segments_prefixes_and_parent() {
    let desktop = ItemId::desktop();
    assert_eq!(desktop.as_bytes(), [0, 0]);
    assert!(desktop.is_desktop());
    assert_eq!(desktop.segments(), Some(Vec::new()));
    assert_eq!(desktop.prefixes(), Some(Vec::new()));
    assert_eq!(desktop.parent(), None);
    assert_eq!(desktop.depth(), Some(0));

    let this_pc = pidl(&[b"PC"]);
    let drive = pidl(&[b"PC", b"C:"]);
    let folder = pidl(&[b"PC", b"C:", b"Users"]);
    let expected: Vec<u8> = [
        &shitem(b"PC")[..],
        &shitem(b"C:"),
        &shitem(b"Users"),
        &[0, 0],
    ]
    .concat();
    assert_eq!(folder.as_bytes(), expected);
    assert_eq!(folder.depth(), Some(3));
    assert_eq!(
        folder.segments().unwrap(),
        [
            &shitem(b"PC")[..],
            &shitem(b"C:")[..],
            &shitem(b"Users")[..]
        ]
    );
    assert_eq!(
        folder.prefixes().unwrap(),
        [this_pc.clone(), drive.clone(), folder.clone()]
    );
    assert_eq!(folder.parent(), Some(drive.clone()));
    assert_eq!(drive.parent(), Some(this_pc.clone()));
    assert_eq!(this_pc.parent(), Some(desktop.clone()));
    assert_eq!(folder.last_segment(), Some(&shitem(b"Users")[..]));
    assert!(folder.starts_with(&drive) && folder.starts_with(&folder));
    assert!(folder.starts_with(&desktop));
    assert!(!drive.starts_with(&folder));
    assert!(!pidl(&[b"PC", b"C:x"]).starts_with(&drive));
}

/// BR-N-07 · P-05: 잘린 길이 · 끝 표시 없음 · 끝 표시 뒤 남는 바이트 · 2 미만 길이 = 패닉 없이 거부.
#[test]
fn malformed_pidl_bytes_are_rejected_without_panicking() {
    for bytes in [
        vec![],
        vec![0],
        vec![5, 0, 1, 2],
        vec![4, 0, 1, 2],
        vec![4, 0, 1, 2, 0],
        vec![1, 0, 0, 0],
        vec![0, 0, 0],
        vec![0, 0, 9, 9],
        vec![0xFF, 0xFF, 0, 0],
    ] {
        let id = ItemId::new(bytes.clone());
        assert!(!id.is_well_formed(), "{bytes:?}");
        assert_eq!(id.segments(), None, "{bytes:?}");
        assert_eq!(id.prefixes(), None, "{bytes:?}");
        assert_eq!(id.parent(), None, "{bytes:?}");
        assert!(!id.starts_with(&ItemId::desktop()), "{bytes:?}");
    }
    assert_eq!(ItemId::from_segments([&[9u8, 0, 1][..]]), None);
    assert_eq!(ItemId::from_segments([&[1u8, 0][..]]), None);
}

/// BR-N-27 · 09: 비교 이름 = 파일 이름 (확장자 포함), 가상 항목은 표시 이름.
#[test]
fn the_match_name_prefers_the_file_name() {
    let file = Item {
        id: ItemId::new(vec![1]),
        name: "보고서".to_owned(),
        is_folder: false,
        icon: None,
        file_name: Some("보고서.docx".to_owned()),
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(false),
    };
    assert_eq!(file.match_name(), "보고서.docx");
    let virtual_item = Item {
        file_name: None,
        name: "제어판".to_owned(),
        ..file
    };
    assert_eq!(virtual_item.match_name(), "제어판");
}

/// BR-N-04 · 15: 바탕 화면 위치 · 상위 관계 (`ThisPc` 는 식별자를 화면 계층이 구함).
#[test]
fn location_helpers() {
    let desktop = Location::desktop();
    assert!(desktop.is_desktop());
    assert_eq!(desktop.display_name(), "바탕 화면");
    assert!(!Location::ThisPc.is_desktop());
    assert_eq!(Location::ThisPc.item_id(), None);
    let drive = pidl(&[b"PC", b"C:"]);
    let docs = Location::Item {
        id: drive.clone(),
        name: "C:".to_owned(),
    };
    assert!(docs.is_parent_of(&pidl(&[b"PC", b"C:", b"a.txt"])));
    assert!(!docs.is_parent_of(&pidl(&[b"PC", b"C:", b"x", b"a.txt"])));
    assert!(!Location::ThisPc.is_parent_of(&drive));
}

/// BR-F-32 · 33: 같은 보기 작업 key 에 새로 제출하면 세대 +1, 이전 세대 · 끝난 작업 · 모르는 key 의 결과는
/// 조용히 버림. 첫 결과 표시 (대기 표시 해제용).
#[test]
fn a_new_submission_makes_earlier_results_stale() {
    let mut table = TaskTable::new();
    let key = TaskKey::Column(P0, ColumnId(0));
    assert_eq!(table.current(&key), None);
    let g1 = table.submit(&key);
    let g2 = table.submit(&key);
    assert_eq!((g1, g2), (1, 2));
    assert!(table.is_running(&key));
    assert_eq!(table.accept(&key, g1, false), Acceptance::Stale);
    assert_eq!(table.accept(&key, g1, true), Acceptance::Stale);
    assert_eq!(
        table.accept(&key, g2, false),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(
        table.accept(&key, g2, false),
        Acceptance::Accepted { first: false }
    );
    assert_eq!(
        table.accept(&key, g2, true),
        Acceptance::Accepted { first: false }
    );
    assert!(!table.is_running(&key));
    assert_eq!(table.accept(&key, g2, false), Acceptance::Stale);
    assert_eq!(table.accept(&key, g2 + 1, false), Acceptance::Stale);
    assert_eq!(table.accept(&TaskKey::Pane(P0), 1, true), Acceptance::Stale);
}

/// 리뷰 H7 회귀: 파일 조작은 제출마다 고유 key → 서로 대체하지 않고 결과를 모두 받는다. 끝난 파일 조작은
/// 표에서 빠진다.
#[test]
fn file_operations_never_supersede_each_other() {
    let mut table = TaskTable::new();
    let a = table.new_op_key();
    let b = table.new_op_key();
    assert_ne!(a, b);
    assert_eq!((a, b), (TaskKey::Op(1), TaskKey::Op(2)));
    let ga = table.submit(&a);
    let gb = table.submit(&b);
    assert_eq!(
        table.accept(&b, gb, true),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(
        table.accept(&a, ga, true),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(table.current(&a), None);
    assert_eq!(table.current(&b), None);
    assert_eq!(table.accept(&a, ga, true), Acceptance::Stale);
    assert_eq!(table.new_op_key(), TaskKey::Op(3));
}

/// BR-F-34 · 16: 취소 = 세대를 올려 진행 중 결과를 모두 버림, 진행 중이었는지 돌려줌 (CancelTask 효과 판단).
#[test]
fn cancelling_discards_running_results() {
    let mut table = TaskTable::new();
    let key = TaskKey::Icons(P0);
    assert!(!table.cancel(&key));
    let generation = table.submit(&key);
    assert!(table.cancel(&key));
    assert_eq!(table.accept(&key, generation, true), Acceptance::Stale);
    assert!(!table.is_running(&key));
    assert!(!table.cancel(&key));
    assert_eq!(table.submit(&key), generation + 3);
}

/// BR-F-35 · NFR-06: 300ms 안에 첫 결과가 없을 때만 대기 표시 (최신 세대 · 진행 중 · 첫 결과 전).
#[test]
fn the_slow_notice_comes_only_before_the_first_result() {
    assert_eq!(SLOW_THRESHOLD, Duration::from_millis(300));
    let mut table = TaskTable::new();
    let key = TaskKey::Pane(P0);
    let old = table.submit(&key);
    let new = table.submit(&key);
    assert!(!table.is_slow(&key, old));
    assert!(table.is_slow(&key, new));
    table.accept(&key, new, false);
    assert!(!table.is_slow(&key, new));
    let cancelled = table.submit(&key);
    table.cancel(&key);
    assert!(!table.is_slow(&key, cancelled));
    assert!(!table.is_slow(&TaskKey::Icons(P0), 1));
}

/// BR-F-75 · 리뷰 M5: 검증 key 는 보기 작업 규칙 (같은 TV 재실행 = 대체), 다른 TV 와는 독립.
#[test]
fn verification_keys_supersede_only_the_same_tv() {
    let mut table = TaskTable::new();
    let tv2 = TaskKey::Verify(TvId::Tv02);
    let tv7 = TaskKey::Verify(TvId::Tv07);
    let first = table.submit(&tv2);
    let other = table.submit(&tv7);
    let again = table.submit(&tv2);
    assert_eq!(table.accept(&tv2, first, true), Acceptance::Stale);
    assert_eq!(
        table.accept(&tv2, again, true),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(
        table.accept(&tv7, other, true),
        Acceptance::Accepted { first: true }
    );
}

/// 결과 종류 (구현 세부 8): 열거 중간 묶음만 마지막 결과가 아님.
#[test]
fn only_intermediate_batches_are_not_final() {
    assert!(!TaskOutcome::Items(Vec::new(), false).is_final());
    for outcome in [
        TaskOutcome::Items(Vec::new(), true),
        TaskOutcome::Resolved(ResolvedTarget::Folder(Location::ThisPc)),
        TaskOutcome::Resolved(ResolvedTarget::File {
            parent: Location::ThisPc,
            item: ItemId::new(vec![1]),
        }),
        TaskOutcome::Described(
            Description {
                crumbs: Vec::new(),
                edit_text: String::new(),
            },
            FolderCaps::default(),
        ),
        TaskOutcome::Subfolders(Vec::new()),
        TaskOutcome::SearchReady {
            location: Location::ThisPc,
            source: SearchSource::Unindexed,
        },
        TaskOutcome::Ancestor(Location::ThisPc),
        TaskOutcome::DriveKinds(DriveKinds::new()),
        TaskOutcome::FilterSet(FilterSet::compute(&[], "x")),
        TaskOutcome::Icons(Vec::new()),
        // U3: 파일 조작 결과 (`FileOp` 작업, BR-O-35 · 36).
        TaskOutcome::Completed(winder_core::recycle::CompletedOp::Done {
            kind: FileOpKind::Copy,
            created: Vec::new(),
            aborted: true,
        }),
        TaskOutcome::Done,
        TaskOutcome::Failed(winder_core::AppError::io("x")),
        TaskOutcome::Cancelled,
    ] {
        assert!(outcome.is_final(), "{outcome:?}");
    }
}

/// BR-F-31: 아이콘 = Low, 그 밖 (열거 · 경로 해석 · 파일 조작 · 검증) = High.
#[test]
fn icons_are_low_priority_and_everything_else_high() {
    assert_eq!(
        TaskKind::Icons(vec![ItemId::new(vec![1])]).default_priority(),
        Priority::Low
    );
    for kind in [
        TaskKind::Enumerate(Location::ThisPc),
        TaskKind::ResolvePath(ResolveRequest {
            text: r"C:\".to_owned(),
            base: None,
        }),
        TaskKind::Describe(Location::ThisPc),
        TaskKind::ListSubfolders {
            of: ListTarget::Location(Location::ThisPc),
            include_zip: false,
        },
        TaskKind::CreateSearch(SearchSpec {
            query: "x".to_owned(),
            scope: Location::ThisPc,
        }),
        TaskKind::FindExistingAncestor(Location::ThisPc),
        TaskKind::DriveKinds,
        TaskKind::FilterNames {
            location: Location::ThisPc,
            text: "x".to_owned(),
        },
        TaskKind::FileOp(FileOpRequest {
            kind: FileOpKind::Recycle,
            items: vec![ItemId::new(vec![1])],
            target: None,
            origin: OpOrigin {
                pane: PaneId(0),
                surface: Surface::CommandBar,
            },
        }),
        TaskKind::Verification(TvId::Tv04),
    ] {
        assert_eq!(kind.default_priority(), Priority::High, "{kind:?}");
    }
}

/// U4 LC-34 · 41 · 43 · BR-C-29: 열 key 는 열 고유 번호로 구분 (번호가 다르면 서로 대체하지 않음), `Open(n)` 은
/// 제출마다 고유 (대체 없음, 마지막 결과 뒤 표에서 지움), 미리보기 정보 · 세부 정보 = Low, 열 열거 · 장치 준비 ·
/// 기본 동사 = High (상위 열 · 감시 다시 열거의 Low 는 `reduce` 가 정함).
#[test]
fn column_view_task_keys_and_priorities() {
    let mut table = TaskTable::new();
    let a = TaskKey::Column(P0, ColumnId(1));
    let b = TaskKey::Column(P0, ColumnId(2));
    let ga = table.submit(&a);
    let gb = table.submit(&b);
    assert_eq!(
        table.accept(&a, ga, true),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(
        table.accept(&b, gb, true),
        Acceptance::Accepted { first: true }
    );
    for key in [
        TaskKey::Graphics,
        TaskKey::PreviewInfo(P0),
        TaskKey::Details,
        TaskKey::Column(P0, ColumnId(7)),
    ] {
        assert!(key.is_view_task() && !key.is_unique(), "{key:?}");
    }
    assert_eq!(TaskKey::PreviewInfo(PaneId(1)).pane(), Some(PaneId(1)));
    for key in [TaskKey::Graphics, TaskKey::Details, TaskKey::Open(1)] {
        assert_eq!(key.pane(), None, "{key:?}");
    }
    let first = table.new_open_key();
    let second = table.new_open_key();
    assert_ne!(first, second);
    assert!(first.is_unique() && !first.is_view_task() && !first.is_file_op());
    let g = table.submit(&first);
    assert_eq!(
        table.accept(&first, g, true),
        Acceptance::Accepted { first: true }
    );
    assert_eq!(table.current(&first), None);

    let item = ItemId::new(vec![1]);
    for kind in [
        TaskKind::LoadPreviewInfo {
            item: item.clone(),
            thumbnail_px: 320,
        },
        TaskKind::LoadDetails(DetailsTarget::Items(vec![item.clone()])),
    ] {
        assert_eq!(kind.default_priority(), Priority::Low, "{kind:?}");
    }
    for kind in [
        TaskKind::EnumerateColumn {
            folder: Location::ThisPc,
            sort: SortSpec::default(),
        },
        TaskKind::PrepareGraphics,
        TaskKind::OpenItems(vec![item]),
    ] {
        assert_eq!(kind.default_priority(), Priority::High, "{kind:?}");
    }
    let batch = |last| TaskOutcome::ColumnItems {
        items: Vec::new(),
        last,
        caps: None,
    };
    assert!(!batch(false).is_final());
    assert!(batch(true).is_final());
}

/// BR-F-31 · LC-01: High 를 먼저 꺼내고 Low 는 High 가 없을 때만, 각 단은 넣은 순서.
#[test]
fn the_queue_pops_high_before_low_in_submission_order() {
    let mut queue = DualQueue::new(8);
    queue.push(queued(TaskKey::Icons(P0), Priority::Low, 1));
    queue.push(queued(TaskKey::Column(P0, ColumnId(0)), Priority::High, 2));
    queue.push(queued(TaskKey::Icons(PaneId(1)), Priority::Low, 3));
    queue.push(queued(TaskKey::Pane(P0), Priority::High, 4));
    let order: Vec<u32> = std::iter::from_fn(|| queue.pop().map(|q| q.payload)).collect();
    assert_eq!(order, [2, 4, 1, 3]);
    assert!(queue.is_empty());
}

/// BR-F-32: 같은 보기 작업 key 를 다시 넣으면 대기 중인 이전 항목은 바로 빠진다 (우선순위가 달라도).
#[test]
fn the_queue_replaces_a_waiting_view_task_of_the_same_key() {
    let mut queue = DualQueue::new(8);
    assert!(
        queue
            .push(queued(TaskKey::Column(P0, ColumnId(0)), Priority::High, 1))
            .is_empty()
    );
    let dropped = queue.push(queued(TaskKey::Column(P0, ColumnId(0)), Priority::Low, 2));
    assert_eq!(payloads(dropped), [1]);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.pop().map(|q| q.payload), Some(2));
}

/// BR-F-32 · 38 · 리뷰 H7: 파일 조작 항목은 같은 key 라도 대체 · 폐기하지 않는다.
#[test]
fn the_queue_never_replaces_file_operations() {
    let mut queue = DualQueue::new(8);
    assert!(
        queue
            .push(queued(TaskKey::Op(1), Priority::High, 1))
            .is_empty()
    );
    assert!(
        queue
            .push(queued(TaskKey::Op(1), Priority::High, 2))
            .is_empty()
    );
    assert_eq!(queue.len(), 2);
}

/// LC-01 (설계 Q5-A): Low 한도 512, 넘으면 가장 오래된 것부터 빠짐 (결과 = Cancelled). 한도는 최소 1.
#[test]
fn the_low_queue_drops_the_oldest_above_its_limit() {
    assert_eq!(LOW_QUEUE_LIMIT, 512);
    let mut queue: DualQueue<u32> = DualQueue::default();
    for i in 0..512u32 {
        let dropped = queue.push(queued(
            TaskKey::Column(P0, ColumnId(u64::from(i))),
            Priority::Low,
            i,
        ));
        assert!(dropped.is_empty());
    }
    let dropped = queue.push(queued(
        TaskKey::Column(P0, ColumnId(512)),
        Priority::Low,
        512,
    ));
    assert_eq!(payloads(dropped), [0]);
    assert_eq!(queue.len(), 512);

    let mut tiny = DualQueue::new(0);
    assert!(
        tiny.push(queued(TaskKey::Icons(P0), Priority::Low, 1))
            .is_empty()
    );
    let dropped = tiny.push(queued(TaskKey::Icons(PaneId(1)), Priority::Low, 2));
    assert_eq!(payloads(dropped), [1]);
}

/// 취소: 특정 key 의 대기 항목을 모두 뺀다.
#[test]
fn removing_a_key_takes_out_its_waiting_entries() {
    let mut queue = DualQueue::new(8);
    queue.push(queued(TaskKey::Op(1), Priority::High, 1));
    queue.push(queued(TaskKey::Icons(P0), Priority::Low, 2));
    queue.push(queued(TaskKey::Op(1), Priority::Low, 3));
    assert_eq!(payloads(queue.remove_key(&TaskKey::Op(1))), [1, 3]);
    assert!(queue.remove_key(&TaskKey::Op(1)).is_empty());
    assert_eq!(queue.len(), 1);
}

/// LC-02 (설계 Q6-A): 첫 묶음 = 100개 또는 50ms, 이후 = 1,000개 또는 100ms 중 먼저, 빈 묶음은 안 냄.
#[test]
fn batches_flush_by_count_or_time() {
    let policy = BatchPolicy::default();
    assert_eq!((policy.first_count, policy.next_count), (100, 1000));
    assert_eq!(
        (policy.first_time, policy.next_time),
        (Duration::from_millis(50), Duration::from_millis(100))
    );
    let ms = Duration::from_millis;
    assert!(!policy.should_flush(true, 99, ms(49)));
    assert!(policy.should_flush(true, 100, ms(0)));
    assert!(policy.should_flush(true, 1, ms(50)));
    assert!(!policy.should_flush(false, 999, ms(99)));
    assert!(policy.should_flush(false, 1000, ms(0)));
    assert!(policy.should_flush(false, 1, ms(100)));
    assert!(!policy.should_flush(true, 0, ms(1_000)));
}

/// BR-F-39 · 리뷰 H3: 10초 이상 돌아오지 않는 스레드 = 막힘 → 보충 (최대 4개), 넘으면 Warn 후 대기.
#[test]
fn stuck_workers_are_replaced_up_to_the_extra_limit() {
    assert_eq!(WORKER_STUCK_AFTER, Duration::from_secs(10));
    assert_eq!(WORKER_EXTRA_MAX, 4);
    let busy = |secs| WorkerStatus {
        busy_for: Some(Duration::from_secs(secs)),
    };
    let idle = WorkerStatus { busy_for: None };
    let workers = [busy(10), idle, busy(9), busy(60)];
    let plan = plan_supervision(&workers, 0, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
    assert_eq!((plan.replace, plan.over_limit), (vec![0, 3], 0));
    let plan = plan_supervision(&workers, 3, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
    assert_eq!((plan.replace, plan.over_limit), (vec![0], 1));
    let plan = plan_supervision(&workers, 4, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
    assert_eq!((plan.replace, plan.over_limit), (vec![], 2));
    let plan = plan_supervision(&[idle, busy(3)], 0, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
    assert_eq!(plan, Default::default());
}

/// BR-F-80 (같은 폴더 생략) · 구현 세부 8: 위치 비교는 식별자만 (이름은 안 봄), 표시 이름.
#[test]
fn locations_compare_by_identity_only() {
    let docs = Location::Item {
        id: ItemId::new(vec![1, 2]),
        name: "Docs".to_owned(),
    };
    let renamed = Location::Item {
        id: ItemId::new(vec![1, 2]),
        name: "문서".to_owned(),
    };
    let other = Location::Item {
        id: ItemId::new(vec![9]),
        name: "Docs".to_owned(),
    };
    assert!(docs.same_place(&renamed));
    assert!(!docs.same_place(&other));
    assert!(!docs.same_place(&Location::ThisPc));
    assert!(Location::ThisPc.same_place(&Location::ThisPc));
    assert_eq!(Location::ThisPc.display_name(), "내 PC");
    assert_eq!(renamed.display_name(), "문서");
}

/// `ItemId` (PIDL 바이트, 리뷰 M6): 로그 표기는 길이와 앞 16바이트만.
#[test]
fn item_id_debug_output_is_short() {
    let long = ItemId::new((0..40).collect());
    assert_eq!(
        format!("{long:?}"),
        "ItemId(40B 000102030405060708090A0B0C0D0E0F..)"
    );
    assert_eq!(format!("{:?}", ItemId::new(vec![0xAB])), "ItemId(1B AB)");
    assert_eq!(ItemId::from(vec![7, 8]).into_bytes(), vec![7, 8]);
}
