//! 칼럼뷰 열 열거 시험 (계획 Step C9, US-13, AC-13-1, BR-C-19 ~ 21, LC-35).
//!
//! `%TEMP%\winder-test\cols-<pid>-<n>` (끝나면 지움) 에 폴더 · 파일 · zip 을 섞어 만들고 실제 셸로:
//! - 종류 (`Folder` · `Zip` · `File`), 크기 (파일 · zip 만), 수정 날짜, 유형 문구 (같은 확장자 = 같은 문구)
//! - 묶음: 중간 묶음 = `last: false` · `caps: None`, 묶음마다 core `sort_items` 순서, 마지막 묶음에 폴더 능력
//! - 취소 = `Cancelled`, 유형 캐시 상한 (`TYPE_TEXT_CACHE_LIMIT`)

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use winder_core::error::ErrorKind;
use winder_core::fileop::FolderCaps;
use winder_core::sort::sort_items;
use winder_core::task::{BatchPolicy, Item, ItemKind, Location, TaskOutcome};
use winder_core::view::SortSpec;
use winder_shell::column_enum::{
    TYPE_TEXT_CACHE_LIMIT, enumerate_column, file_type_text, type_text_cache_len,
};
use winder_shell::com::ComApartment;
use winder_shell::shell_tasks::{EnumOptions, ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 빈 zip (끝 레코드만 있는 올바른 zip 22바이트).
const EMPTY_ZIP: [u8; 22] = [
    0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// 시험 폴더: `alpha\` · `Beta\` · `file2.txt` (5) · `file10.txt` (6) · `notes.md` (3) · `README` (1) ·
/// `pack.zip` (빈 zip).
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("cols-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("alpha")).unwrap();
        std::fs::create_dir_all(dir.join("Beta")).unwrap();
        for (name, body) in [
            ("file2.txt", "22222"),
            ("file10.txt", "101010"),
            ("notes.md", "abc"),
            ("README", "r"),
        ] {
            std::fs::write(dir.join(name), body).unwrap();
        }
        std::fs::write(dir.join("pack.zip"), EMPTY_ZIP).unwrap();
        Self(dir)
    }

    fn location(&self) -> Location {
        let path = self.0.display().to_string();
        match run(&CancelToken::new(), |ctx| resolve_path(&path, None, ctx))
            .0
            .unwrap()
        {
            ResolvedPath::Folder(location) => location,
            other => panic!("폴더가 아님: {other:?}"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

/// 취소 토큰 + 중간 결과 모으기.
fn run<T>(cancel: &CancelToken, f: impl FnOnce(&TaskContext<'_>) -> T) -> (T, Vec<TaskOutcome>) {
    let partial = Mutex::new(Vec::new());
    let emit = |outcome: TaskOutcome| partial.lock().unwrap().push(outcome);
    let ctx = TaskContext::new(cancel, &emit);
    let value = f(&ctx);
    (value, partial.into_inner().unwrap())
}

fn is_sorted(items: &[Item], spec: &SortSpec) -> bool {
    let mut sorted = items.to_vec();
    sort_items(&mut sorted, spec);
    sorted == items
}

/// 작은 묶음 (2개씩) 으로 열거하면 중간 묶음 · 마지막 묶음이 나뉘고, 값이 모두 채워진다 (AC-13-1, BR-C-19 · 20).
#[test]
fn a_column_folder_enumerates_in_sorted_batches_with_values() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let spec = SortSpec::default();
    let policy = BatchPolicy {
        first_count: 2,
        first_time: Duration::from_secs(3600),
        next_count: 2,
        next_time: Duration::from_secs(3600),
    };
    let (result, partial) = run(&CancelToken::new(), |ctx| {
        enumerate_column(
            &fixture.location(),
            &spec,
            EnumOptions::default(),
            policy,
            ctx,
        )
    });
    let TaskOutcome::ColumnItems {
        items: last_items,
        last: true,
        caps: Some(caps),
    } = result.unwrap()
    else {
        panic!("마지막 묶음 아님");
    };
    assert_eq!(
        caps,
        FolderCaps {
            file_system: true,
            accepts_paste: true,
        }
    );
    assert!(partial.len() >= 2, "중간 묶음 {}개", partial.len());
    let mut all = Vec::new();
    for outcome in partial {
        let TaskOutcome::ColumnItems { items, last, caps } = outcome else {
            panic!("ColumnItems 아님");
        };
        assert!(!last && caps.is_none(), "중간 묶음 표시");
        assert!(is_sorted(&items, &spec), "묶음 안 정렬");
        all.extend(items);
    }
    assert!(is_sorted(&last_items, &spec), "마지막 묶음 정렬");
    all.extend(last_items);
    let by_name: BTreeMap<String, Item> = all
        .into_iter()
        .map(|item| (item.file_name.clone().unwrap(), item))
        .collect();
    assert_eq!(
        by_name.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "Beta",
            "README",
            "alpha",
            "file10.txt",
            "file2.txt",
            "notes.md",
            "pack.zip"
        ]
    );
    for (name, kind, size) in [
        ("alpha", ItemKind::Folder, None),
        ("Beta", ItemKind::Folder, None),
        ("pack.zip", ItemKind::Zip, Some(22)),
        ("file2.txt", ItemKind::File, Some(5)),
        ("file10.txt", ItemKind::File, Some(6)),
        ("notes.md", ItemKind::File, Some(3)),
        ("README", ItemKind::File, Some(1)),
    ] {
        let item = &by_name[name];
        assert_eq!(item.kind, kind, "{name}");
        assert_eq!(
            item.is_folder,
            kind != ItemKind::File,
            "{name}: zip 도 폴더"
        );
        assert_eq!(item.size, size, "{name}");
        assert!(item.modified.is_some_and(|t| t.0 > 0), "{name}: 수정 날짜");
        assert!(item.type_text.is_some(), "{name}: 유형");
    }
    assert_eq!(by_name["alpha"].type_text, by_name["Beta"].type_text);
    assert_eq!(
        by_name["file2.txt"].type_text,
        by_name["file10.txt"].type_text
    );
    assert_ne!(
        by_name["file2.txt"].type_text,
        by_name["notes.md"].type_text
    );
}

/// 빈 폴더 = 마지막 묶음 1개 (항목 없음 + 폴더 능력), 취소 = `Cancelled` 오류.
#[test]
fn empty_folders_and_cancellation() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let empty = {
        let path = fixture.0.join("alpha").display().to_string();
        match run(&CancelToken::new(), |ctx| resolve_path(&path, None, ctx))
            .0
            .unwrap()
        {
            ResolvedPath::Folder(location) => location,
            other => panic!("폴더가 아님: {other:?}"),
        }
    };
    let spec = SortSpec::default();
    let (result, partial) = run(&CancelToken::new(), |ctx| {
        enumerate_column(
            &empty,
            &spec,
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    assert!(partial.is_empty());
    assert!(matches!(
        result.unwrap(),
        TaskOutcome::ColumnItems { items, last: true, caps: Some(_) } if items.is_empty()
    ));

    let cancel = CancelToken::new();
    cancel.cancel();
    let (result, _) = run(&cancel, |ctx| {
        enumerate_column(
            &fixture.location(),
            &spec,
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
}

/// 가상 폴더 (내 PC): 파일 시스템이 아니라 새 폴더 불가, 항목은 아이콘 인덱스를 받는다.
#[test]
fn this_pc_enumerates_as_a_column() {
    let _apartment = ComApartment::sta().unwrap();
    let (result, partial) = run(&CancelToken::new(), |ctx| {
        enumerate_column(
            &Location::ThisPc,
            &SortSpec::default(),
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    let TaskOutcome::ColumnItems {
        items,
        last: true,
        caps: Some(caps),
    } = result.unwrap()
    else {
        panic!("마지막 묶음 아님");
    };
    assert!(!caps.file_system);
    let mut all: Vec<Item> = partial
        .into_iter()
        .flat_map(|outcome| match outcome {
            TaskOutcome::ColumnItems { items, .. } => items,
            other => panic!("ColumnItems 아님: {other:?}"),
        })
        .collect();
    all.extend(items);
    assert!(!all.is_empty(), "드라이브 1개 이상");
    assert!(all.iter().any(|item| item.icon.is_some()), "아이콘 인덱스");
}

/// 유형 문구 캐시: 같은 확장자 = 같은 문구 (대소문자 무시), 상한을 넘겨 넣어도 항목 수 <= 1024.
#[test]
fn the_type_text_cache_is_bounded() {
    let _apartment = ComApartment::sta().unwrap();
    let txt = file_type_text("a.txt");
    assert!(txt.is_some());
    assert_eq!(file_type_text("B.TXT"), txt);
    for i in 0..(TYPE_TEXT_CACHE_LIMIT + 80) {
        let _ = file_type_text(&format!("x.winder{i}"));
        assert!(type_text_cache_len() <= TYPE_TEXT_CACHE_LIMIT);
    }
    assert!(type_text_cache_len() > 0);
    assert_eq!(file_type_text("c.txt"), txt, "비운 뒤 다시 조회");
}
