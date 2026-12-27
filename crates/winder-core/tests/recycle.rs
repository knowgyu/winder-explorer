//! 휴지통 복원 대상 선택 · 결과 예시 테스트 (M7). 대상: BR-F-50 ~ 52, 리뷰 H6 · H7, 구현 세부 8
//! (`RecycledRecord.started_at_ms`), 구현 세부 12 (찾지 못한 항목은 기록에서 빠지고 실패 항목은 남음).

use winder_core::recycle::{
    BinEntry, ItemRestore, RESTORE_NOT_FOUND_MESSAGE, RESTORE_TOLERANCE_MS, RecycledItem,
    RecycledRecord, RestorePick, RestoreReport, pick_restore,
};
use winder_core::strings::{StrKey, text, text_with};
use winder_core::task::ItemId;

fn item(path: &str, bin: Option<&str>) -> RecycledItem {
    RecycledItem {
        original: ItemId::new(path.as_bytes().to_vec()),
        original_path: path.to_owned(),
        bin_item: bin.map(str::to_owned),
    }
}

fn entry(fs_path: Option<&str>, original: &str, deleted_at_ms: u64) -> BinEntry {
    BinEntry {
        fs_path: fs_path.map(str::to_owned),
        original_path: original.to_owned(),
        deleted_at_ms,
    }
}

fn record(items: Vec<RecycledItem>, started_at_ms: u64) -> RecycledRecord {
    RecycledRecord {
        items,
        started_at_ms,
    }
}

/// BR-F-51 · 리뷰 H6: 기록된 `$R` 경로와 같은 휴지통 항목을 고른다 (경로 비교 = 정규화 후 대소문자 무시).
/// 나중에 같은 경로를 다시 지운 항목이 있어도 기록된 항목.
#[test]
fn the_recorded_recycle_bin_file_wins() {
    let deleted = record(
        vec![item(r"C:\t\a.txt", Some(r"C:\$Recycle.Bin\S-1\$RAAA.txt"))],
        10_000,
    );
    let entries = [
        entry(
            Some(r"C:\$Recycle.Bin\S-1\$RBBB.txt"),
            r"C:\t\a.txt",
            10_050,
        ),
        entry(
            Some(r"c:\$recycle.bin\s-1\$raaa.txt"),
            r"C:\t\a.txt",
            10_100,
        ),
    ];
    assert_eq!(
        pick_restore(&deleted, &entries),
        vec![RestorePick::Found(1)]
    );
}

/// BR-F-51: `$R` 경로로 못 찾을 때만 원래 경로가 같고 삭제 시각 >= 시작 - 2초 인 항목 중 가장 이른 것
/// (나중에 같은 경로를 다시 지운 항목을 고르지 않음). 경계: 시작 - 2000ms 는 포함, 그보다 이르면 제외.
#[test]
fn the_fallback_picks_the_earliest_deletion_after_the_tolerance() {
    assert_eq!(RESTORE_TOLERANCE_MS, 2_000);
    let deleted = record(vec![item(r"C:\t\a.txt", None)], 10_000);
    let entries = [
        entry(Some(r"C:\$R1"), r"C:\t\a.txt", 7_999),
        entry(Some(r"C:\$R2"), r"C:\t\a.txt", 30_000),
        entry(None, r"c:\T\A.TXT", 8_000),
        entry(Some(r"C:\$R4"), r"C:\t\b.txt", 9_000),
    ];
    assert_eq!(
        pick_restore(&deleted, &entries),
        vec![RestorePick::Found(2)]
    );
    let only_late = [entry(Some(r"C:\$R2"), r"C:\t\a.txt", 30_000)];
    assert_eq!(
        pick_restore(&deleted, &only_late),
        vec![RestorePick::Found(0)]
    );
    let only_early = [entry(Some(r"C:\$R1"), r"C:\t\a.txt", 7_999)];
    assert_eq!(
        pick_restore(&deleted, &only_early),
        vec![RestorePick::NotFound]
    );
}

/// BR-F-51: 휴지통 항목 하나는 한 번만 고르고, `$R` 경로가 맞는 항목을 먼저 배정한 뒤 나머지를 대체 규칙으로.
#[test]
fn each_recycle_bin_entry_is_picked_once() {
    let deleted = record(
        vec![
            item(r"C:\t\a.txt", None),
            item(r"C:\t\a.txt", Some(r"C:\$R1")),
            item(r"C:\t\a.txt", None),
        ],
        10_000,
    );
    let entries = [
        entry(Some(r"C:\$R1"), r"C:\t\a.txt", 9_000),
        entry(Some(r"C:\$R2"), r"C:\t\a.txt", 9_500),
        entry(Some(r"C:\$R3"), r"C:\t\a.txt", 9_700),
    ];
    assert_eq!(
        pick_restore(&deleted, &entries),
        vec![
            RestorePick::Found(1),
            RestorePick::Found(0),
            RestorePick::Found(2),
        ]
    );
}

/// BR-F-52: 찾지 못하면 (휴지통 비움 등) `NotFound`. 기록된 `$R` 가 없고 원래 경로도 없으면 찾지 못함, 시작
/// 시각이 2초보다 작아도 넘치지 않음.
#[test]
fn nothing_matching_is_not_found() {
    let deleted = record(
        vec![
            item(r"C:\t\a.txt", Some(r"C:\$Gone")),
            item(r"C:\t\b.txt", None),
        ],
        500,
    );
    assert_eq!(
        pick_restore(&deleted, &[]),
        vec![RestorePick::NotFound, RestorePick::NotFound]
    );
    let entries = [entry(Some(r"C:\$R9"), r"C:\t\b.txt", 0)];
    assert_eq!(
        pick_restore(&deleted, &entries),
        vec![RestorePick::NotFound, RestorePick::Found(0)]
    );
}

/// BR-F-51 · 52 · 리뷰 H7: 결과 안내 = 모두 복원 / 모두 찾지 못함 (BR-F-52 문구) / `n개 중 m개 복원`.
#[test]
fn restore_messages() {
    let deleted = record(vec![item("a", None), item("b", None), item("c", None)], 1);
    let report = |results: Vec<ItemRestore>| RestoreReport {
        record: deleted.clone(),
        results,
    };
    let all = report(vec![ItemRestore::Restored; 3]);
    assert_eq!((all.total(), all.restored()), (3, 3));
    assert_eq!(all.message(), text_with(StrKey::RestoredAll, &["3"]));
    assert_eq!(
        report(vec![ItemRestore::NotFound; 3]).message(),
        RESTORE_NOT_FOUND_MESSAGE
    );
    assert_eq!(RESTORE_NOT_FOUND_MESSAGE, text(StrKey::RestoreNotFound));
    let partial = report(vec![
        ItemRestore::Restored,
        ItemRestore::Failed("사용 중".to_owned()),
        ItemRestore::NotFound,
    ]);
    assert_eq!(
        partial.message(),
        text_with(StrKey::RestoredSome, &["3", "1"])
    );
    let failed = report(vec![ItemRestore::Failed("x".to_owned()); 3]);
    assert_eq!(
        failed.message(),
        text_with(StrKey::RestoredSome, &["3", "0"])
    );
}

/// BR-F-51 · 구현 세부 12: 다시 시도할 기록 = 실패한 항목 (결과가 모자라면 실패로 봄) 만, 찾지 못한 항목 ·
/// 복원된 항목은 빠짐, 시작 시각 유지. 다시 시도할 것이 없으면 `None`.
#[test]
fn the_retry_record_keeps_only_failed_items() {
    let deleted = record(
        vec![item("a", None), item("b", Some("$Rb")), item("c", None)],
        42,
    );
    let partial = RestoreReport {
        record: deleted.clone(),
        results: vec![
            ItemRestore::Restored,
            ItemRestore::Failed("x".to_owned()),
            ItemRestore::NotFound,
        ],
    };
    assert_eq!(
        partial.remaining(),
        Some(record(vec![item("b", Some("$Rb"))], 42))
    );
    let short = RestoreReport {
        record: deleted.clone(),
        results: vec![ItemRestore::Restored],
    };
    assert_eq!(
        short.remaining(),
        Some(record(vec![item("b", Some("$Rb")), item("c", None)], 42))
    );
    assert_eq!(short.restored(), 1);
    for results in [
        vec![ItemRestore::Restored; 3],
        vec![ItemRestore::NotFound; 3],
        vec![
            ItemRestore::Restored,
            ItemRestore::NotFound,
            ItemRestore::Restored,
        ],
    ] {
        let report = RestoreReport {
            record: deleted.clone(),
            results,
        };
        assert_eq!(report.remaining(), None);
    }
    assert!(record(Vec::new(), 1).is_empty());
}

/// U3 (계획 Step O4, BR-O-35 · 36): 휴지통 삭제 밖 조작의 결과 = `CompletedOp::Done` (종류 · 새로 생긴 항목 ·
/// 중단 여부). 셸 위임 붙여넣기는 결과 항목을 모름 (빈 목록), 휴지통 결과 (`Recycled`) 와 다른 값.
#[test]
fn other_operations_finish_as_done() {
    use winder_core::fileop::FileOpKind;
    use winder_core::recycle::CompletedOp;

    let made = ItemId::new(vec![4, 0, 1, 2, 0, 0]);
    let done = CompletedOp::Done {
        kind: FileOpKind::NewFolder,
        created: vec![made.clone()],
        aborted: false,
    };
    let CompletedOp::Done {
        kind,
        created,
        aborted,
    } = done.clone()
    else {
        panic!("{done:?}");
    };
    assert_eq!(
        (kind.name(), created, aborted),
        ("new-folder", vec![made], false)
    );
    let paste = CompletedOp::Done {
        kind: FileOpKind::Paste { sequence: 0 },
        created: Vec::new(),
        aborted: true,
    };
    assert_ne!(paste, done);
    assert_ne!(
        CompletedOp::Recycled(record(Vec::new(), 0)),
        CompletedOp::Done {
            kind: FileOpKind::Recycle,
            created: Vec::new(),
            aborted: false,
        }
    );
}
