//! 세부 정보 시험 (계획 Step C9, US-29, AC-29-1, BR-C-41, LC-43).
//!
//! `%TEMP%\winder-test\details-<pid>-<n>` (끝나면 지움) 의 시험 파일로:
//! - 파일 1개 = Windows 미리보기 세부 정보 목록 행 (이름 · 값 모두 비어 있지 않음)
//! - 여러 항목 = 파일 합계 크기 1행 (폴더 제외), 빈 선택 = 행 없음, 현재 폴더 = 행 있음
//! - 잘못된 항목 = 오류, 취소 = `Cancelled`

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use winder_core::error::ErrorKind;
use winder_core::preview::DetailsTarget;
use winder_core::task::{ItemId, Location, TaskOutcome};
use winder_shell::com::ComApartment;
use winder_shell::details::load_details;
use winder_shell::preview_info::format_size;
use winder_shell::shell_tasks::{ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 시험 폴더: `a.txt` (1000 바이트) · `b.txt` (234 바이트) · `sub\`.
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("details-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), vec![b'a'; 1000]).unwrap();
        std::fs::write(dir.join("b.txt"), vec![b'b'; 234]).unwrap();
        Self(dir)
    }

    fn resolve(&self, relative: &str) -> ResolvedPath {
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        let path = self.0.join(relative).display().to_string();
        resolve_path(&path, None, &ctx).unwrap()
    }

    fn item(&self, relative: &str) -> ItemId {
        match self.resolve(relative) {
            ResolvedPath::File { item, .. } => item,
            ResolvedPath::Folder(Location::Item { id, .. }) => id,
            other => panic!("항목 아님: {other:?}"),
        }
    }

    fn folder(&self) -> Location {
        match self.resolve(".") {
            ResolvedPath::Folder(location) => location,
            other => panic!("폴더 아님: {other:?}"),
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

fn details(target: &DetailsTarget) -> Result<Vec<(String, String)>, winder_core::error::AppError> {
    let cancel = CancelToken::new();
    let emit = |_: TaskOutcome| {};
    let ctx = TaskContext::new(&cancel, &emit);
    load_details(target, &ctx).map(|result| {
        assert_eq!(&result.target, target);
        result.rows
    })
}

#[test]
fn one_file_shows_its_preview_details_list() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let rows = details(&DetailsTarget::Items(vec![fixture.item("a.txt")])).unwrap();
    assert!(!rows.is_empty());
    assert!(
        rows.iter()
            .all(|(label, value)| !label.is_empty() && !value.is_empty()),
        "{rows:?}"
    );
    // 크기 행 값 = Windows 크기 표시 (1000 바이트, 지역 형식에 따라 자릿수 구분 문자가 다를 수 있음).
    let size = format_size(1000).unwrap();
    assert!(
        rows.iter().any(|(_, value)| *value == size
            || ["1000", "1,000", "1.000"].iter().any(|n| value.contains(n))),
        "{rows:?}"
    );
}

#[test]
fn many_items_show_the_total_file_size() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let rows = details(&DetailsTarget::Items(vec![
        fixture.item("a.txt"),
        fixture.item("b.txt"),
        fixture.item("sub"),
    ]))
    .unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].1, format_size(1234).unwrap(), "폴더 제외 합계");
    assert!(!rows[0].0.is_empty());
    assert!(
        details(&DetailsTarget::Items(Vec::new()))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_current_folder_has_details_and_bad_items_fail() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let rows = details(&DetailsTarget::Folder(fixture.folder())).unwrap();
    assert!(!rows.is_empty(), "폴더 속성 또는 이름 · 유형");
    let bad = DetailsTarget::Items(vec![ItemId::new(vec![9, 9, 9])]);
    assert!(details(&bad).is_err());

    let cancel = CancelToken::new();
    cancel.cancel();
    let emit = |_: TaskOutcome| {};
    let ctx = TaskContext::new(&cancel, &emit);
    let many = DetailsTarget::Items(vec![fixture.item("a.txt"), fixture.item("b.txt")]);
    assert_eq!(
        load_details(&many, &ctx).unwrap_err().kind,
        ErrorKind::Cancelled
    );
}
