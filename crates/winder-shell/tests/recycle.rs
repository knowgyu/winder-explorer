//! 휴지통 시험 (M14 보강, BR-F-50 ~ BR-F-52, LC-13, TV-06).
//!
//! 자동 실행 시험은 읽기 전용이다: 휴지통 목록 읽기 (`$R` 경로 · 원래 경로 · 삭제 시각), 일치 항목이 없는
//! 기록의 복원 = `NotFound` (아무것도 되돌리지 않음), Windows 휴지통 확인 설정 읽기와 그에 따른 플래그 (U3
//! BR-F-50 수정, BR-O-11: `FOF_NOCONFIRMATION` 은 설정이 꺼졌을 때만, `FOF_WANTNUKEWARNING` 항상).
//!
//! 실제 삭제 → 복원 왕복은 `#[ignore]` (사용자 휴지통에 잠시 항목이 생기고, 셸 실행 취소 기록에 삭제 기록이
//! 남는다). 수동 실행: `cargo test -p winder-shell --test recycle -- --ignored` (검증 TV-06 때 사용자 확인 후).

use std::path::PathBuf;
use std::sync::Mutex;

use winder_core::fileop::{DeleteConfirm, FileOpKind};
use winder_core::recycle::{
    CompletedOp, ItemRestore, RESTORE_NOT_FOUND_MESSAGE, RecycledItem, RecycledRecord,
};
use winder_core::task::{BatchPolicy, ItemId, TaskOutcome};
use winder_shell::com::ComApartment;
use winder_shell::fileop::{RunOptions, delete_confirm, operation_flags};
use winder_shell::recycle::{recycle_bin_entries, recycle_items, restore};
use winder_shell::shell_tasks::{EnumOptions, ResolvedPath, enumerate, resolve_path};
use winder_shell::system::now_ms;
use winder_shell::task::{CancelToken, TaskContext};

fn run<T>(f: impl FnOnce(&TaskContext<'_>) -> T) -> T {
    let cancel = CancelToken::new();
    let partial = Mutex::new(Vec::new());
    let emit = |outcome: TaskOutcome| partial.lock().unwrap().push(outcome);
    f(&TaskContext::new(&cancel, &emit))
}

#[test]
fn listing_the_recycle_bin_reads_paths_and_times() {
    let _apartment = ComApartment::sta().unwrap();
    let entries = run(recycle_bin_entries).unwrap();
    // 빈 휴지통 (CI 등) 이면 확인할 항목이 없다.
    for entry in &entries {
        if let Some(path) = &entry.fs_path {
            assert!(
                path.to_ascii_lowercase().contains("$recycle.bin"),
                "{entry:?}"
            );
        }
        if !entry.original_path.is_empty() {
            assert!(entry.original_path.contains('\\'), "{entry:?}");
            assert!(entry.deleted_at_ms > 1_000_000_000_000, "{entry:?}");
        }
    }
    println!("휴지통 항목 {}개", entries.len());
}

#[test]
fn restoring_a_record_without_a_match_reports_not_found() {
    let _apartment = ComApartment::sta().unwrap();
    let record = RecycledRecord {
        items: vec![RecycledItem {
            original: ItemId::new(vec![0, 0]),
            original_path: r"C:\winder-test-없는-폴더\x.txt".to_owned(),
            bin_item: Some(r"C:\$Recycle.Bin\S-0-0\$RWINDERTEST.txt".to_owned()),
        }],
        started_at_ms: now_ms(),
    };
    let outcome = run(|ctx| restore(None, &record, ctx)).unwrap();
    let TaskOutcome::Restored(report) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(report.results, vec![ItemRestore::NotFound]);
    assert_eq!(report.message(), RESTORE_NOT_FOUND_MESSAGE);
    assert_eq!(report.remaining(), None);
}

/// BR-F-50 수정 (U3 BR-O-11, AC-05-1 · 05-3): 휴지통 삭제 플래그는 Windows 확인 설정을 따른다.
#[test]
fn recycle_flags_follow_the_windows_confirmation_setting() {
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD,
        FOFX_RECYCLEONDELETE,
    };

    let _apartment = ComApartment::sta().unwrap();
    // 읽기만 한다 (설정을 바꾸지 않음). 값은 이 PC 설정에 따라 다름.
    let current = delete_confirm().unwrap();
    println!("휴지통 삭제 확인 = {}", current.confirm_recycle);

    let base = FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOFX_ADDUNDORECORD | FOF_WANTNUKEWARNING;
    let asks = operation_flags(
        &FileOpKind::Recycle,
        DeleteConfirm {
            confirm_recycle: true,
        },
        RunOptions::default(),
    );
    assert_eq!(asks, base, "확인 켜짐 = Windows 확인 대화상자");
    assert_eq!(asks & FOF_NOCONFIRMATION, Default::default());
    let silent = operation_flags(
        &FileOpKind::Recycle,
        DeleteConfirm {
            confirm_recycle: false,
        },
        RunOptions::default(),
    );
    assert_eq!(
        silent,
        base | FOF_NOCONFIRMATION,
        "확인 꺼짐 (Windows 11 기본)"
    );
}

/// 시험 폴더 (끝나면 영구 삭제).
struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "사용자 휴지통 · 셸 실행 취소 기록을 바꾼다 (수동: -- --ignored)"]
fn recycle_then_restore_round_trip() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture =
        Fixture(std::env::temp_dir().join(format!("winder-recycle-{}", std::process::id())));
    std::fs::create_dir_all(&fixture.0).unwrap();
    for name in ["r1.txt", "r2.txt", "r3.txt"] {
        std::fs::write(fixture.0.join(name), format!("content {name}")).unwrap();
    }
    let folder = run(|ctx| resolve_path(&fixture.0.display().to_string(), None, ctx))
        .and_then(ResolvedPath::into_folder)
        .unwrap();
    let TaskOutcome::Items(items, true) =
        run(|ctx| enumerate(&folder, EnumOptions::default(), BatchPolicy::default(), ctx)).unwrap()
    else {
        panic!("열거 실패");
    };
    let ids: Vec<ItemId> = items.into_iter().map(|i| i.id).collect();
    assert_eq!(ids.len(), 3);

    let TaskOutcome::Completed(CompletedOp::Recycled(record)) =
        run(|ctx| recycle_items(None, &ids, ctx)).unwrap()
    else {
        panic!("삭제 결과");
    };
    assert_eq!(record.items.len(), 3, "{record:?}");
    for item in &record.items {
        let bin = item.bin_item.as_deref().unwrap();
        assert!(bin.to_ascii_lowercase().contains("$recycle.bin"), "{bin}");
        assert!(!std::path::Path::new(&item.original_path).exists());
    }

    let TaskOutcome::Restored(report) = run(|ctx| restore(None, &record, ctx)).unwrap() else {
        panic!("복원 결과");
    };
    assert_eq!(report.restored(), 3, "{report:?}");
    for name in ["r1.txt", "r2.txt", "r3.txt"] {
        let text = std::fs::read_to_string(fixture.0.join(name)).unwrap();
        assert_eq!(text, format!("content {name}"));
    }
    // 복원된 항목은 휴지통 목록에 남지 않는다 ($I 정보 파일 잔류 없음).
    let entries = run(recycle_bin_entries).unwrap();
    for item in &record.items {
        assert!(
            !entries
                .iter()
                .any(|e| e.fs_path.as_deref() == item.bin_item.as_deref()),
            "{item:?}"
        );
    }
}
