//! 빠른 액세스 아래 항목에서 시작한 칼럼뷰 열거 (FR-30, US-41, 이슈 #1).
//!
//! 빠른 액세스 항목은 대리 (delegate) PIDL 이라 그 뒤에 자식 PIDL 을 붙이면 셸이 자식을 무시하고 대리 항목
//! 자신으로 해석했다 (열 a 다음 열이 계속 a 를 보임). 수정 뒤에는 열거한 자식 식별자가 실제 자식 경로를
//! 가리켜야 한다. 시험 PC 의 빠른 액세스 내용은 다르므로 (바탕 화면 · 다운로드 등) 파일 시스템 경로가 있고
//! 하위 폴더가 있는 첫 항목으로 확인하며, 쓰기는 하지 않는다.

use std::sync::Mutex;

use winder_core::task::{BatchPolicy, Item, ItemKind, Location, TaskOutcome};
use winder_core::view::SortSpec;
use winder_shell::column_enum::enumerate_column;
use winder_shell::com::ComApartment;
use winder_shell::pidl::Pidl;
use winder_shell::shell_tasks::{EnumOptions, ResolvedPath, is_delegate_root, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};

const QUICK_ACCESS: &str = "shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}";

fn run<T>(f: impl FnOnce(&TaskContext<'_>) -> T) -> (T, Vec<TaskOutcome>) {
    let cancel = CancelToken::new();
    let partial = Mutex::new(Vec::new());
    let emit = |outcome: TaskOutcome| partial.lock().unwrap().push(outcome);
    let ctx = TaskContext::new(&cancel, &emit);
    let value = f(&ctx);
    (value, partial.into_inner().unwrap())
}

fn items(location: &Location) -> Vec<Item> {
    let (result, partial) = run(|ctx| {
        enumerate_column(
            location,
            &SortSpec::default(),
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    let Ok(last) = result else {
        return Vec::new();
    };
    partial
        .into_iter()
        .chain(std::iter::once(last))
        .flat_map(|outcome| match outcome {
            TaskOutcome::ColumnItems { items, .. } => items,
            _ => Vec::new(),
        })
        .collect()
}

fn path_of(item: &Item) -> Option<String> {
    Pidl::from_item_id(&item.id).ok()?.file_system_path()
}

fn location_of(item: &Item) -> Location {
    Location::Item {
        id: item.id.clone(),
        name: item.name.clone(),
    }
}

/// 빠른 액세스 항목 → 자식 폴더 → 손자: 각 단계 식별자의 경로 = 부모 경로 + 이름 (AC-41-1 · 2).
#[test]
fn folders_below_a_quick_access_item_resolve_to_their_own_paths() {
    let _apartment = ComApartment::sta().unwrap();
    let root = match run(|ctx| resolve_path(QUICK_ACCESS, None, ctx)).0 {
        Ok(ResolvedPath::Folder(location)) => location,
        other => {
            println!("빠른 액세스 없음 (건너뜀): {other:?}");
            return;
        }
    };
    let pinned = items(&root);
    let mut checked = 0;
    for entry in pinned.iter().filter(|i| i.kind == ItemKind::Folder) {
        assert!(is_delegate_root(entry.id.as_bytes()), "{}", entry.name);
        let Some(base) = path_of(entry) else {
            continue;
        };
        let children = items(&location_of(entry));
        let Some(child) = children.iter().find(|i| i.kind == ItemKind::Folder) else {
            continue;
        };
        let child_path = path_of(child).expect("자식 경로");
        let expected = format!(r"{}\{}", base.trim_end_matches('\\'), child.match_name());
        assert!(
            child_path.eq_ignore_ascii_case(&expected),
            "{} 의 자식 {} = {child_path} (기대 {expected})",
            entry.name,
            child.name
        );
        // 한 단계 더: 손자 경로도 자식 경로 아래 (같은 열 반복 없음).
        for grandchild in items(&location_of(child)).iter().take(3) {
            let path = path_of(grandchild).expect("손자 경로");
            assert!(
                path.to_lowercase()
                    .starts_with(&format!("{}\\", child_path.to_lowercase())),
                "{path} 가 {child_path} 아래가 아님"
            );
        }
        checked += 1;
        if checked == 2 {
            break;
        }
    }
    println!("확인한 빠른 액세스 항목 {checked}개");
}

/// 대리 루트 판정: 빠른 액세스 · 홈 아래 = 참, 루트 자신 · 내 PC 아래 · 짧은 바이트 = 거짓.
#[test]
fn delegate_root_detection_needs_the_clsid_and_a_child_segment() {
    let mut qa = vec![0x14, 0x00, 0x1F, 0x00];
    qa.extend_from_slice(&[
        0xE4, 0xE9, 0x36, 0x39, 0x2C, 0xD9, 0xEE, 0x4E, 0xA8, 0x5A, 0xBC, 0x16, 0xD5, 0xEA, 0x08,
        0x19,
    ]);
    let mut root_only = qa.clone();
    root_only.extend_from_slice(&[0, 0]);
    let mut below = qa.clone();
    below.extend_from_slice(&[0x04, 0x00, 0xAA, 0xBB, 0, 0]);
    assert!(!is_delegate_root(&root_only));
    assert!(is_delegate_root(&below));
    let mut other = below.clone();
    other[4] = 0xE0; // 다른 CLSID
    assert!(!is_delegate_root(&other));
    assert!(!is_delegate_root(&[0, 0]));
    assert!(!is_delegate_root(&[0x05]));
}
