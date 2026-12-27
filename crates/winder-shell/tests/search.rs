//! 색인 검색 준비 시험 (N14, LC-18, BR-N-31 ~ 33, AC-11-1 · AC-11-2, NFR-06).
//!
//! 임시 폴더 (끝나면 지움) 를 범위로 실제 셸 검색 결과 위치를 만든다 (검색 실행 · 결과 열거는 하지 않음).
//! Windows Search 서비스 상태에 기대지 않는다: 실제 색인 확인 결과 (`source`) 는 값을 따지지 않고,
//! 서비스 꺼짐 = 색인 관리자 생성 실패를 주입해 이름 검색으로 진행하는지 확인한다. 검색어 해석기 생성
//! 실패도 주입해 이름 조건으로 진행하는지 확인한다.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use winder_core::error::{AppError, AppResult, ErrorKind};
use winder_core::fileop::FolderCaps;
use winder_core::search::{SearchSource, SearchSpec};
use winder_core::task::{Location, TaskOutcome};
use winder_shell::boundary::shell_error;
use winder_shell::com::ComApartment;
use winder_shell::pidl::{Pidl, is_well_formed};
use winder_shell::scan::scan_names;
use winder_shell::search::{
    PreparedSearch, SearchSystem, parse_query, prepare_search, prepare_search_with,
    release_thread_parser,
};
use winder_shell::shell_tasks::{ResolvedPath, folder_caps, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};
use windows::Win32::Foundation::CO_E_SERVER_EXEC_FAILURE;
use windows::Win32::System::Search::ISearchManager;

static NEXT: AtomicU32 = AtomicU32::new(0);

const DISPLAY: &str = "검색 결과: winder";

/// 시험 폴더: `winder-search-target.txt` (끝나면 지움).
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("winder-search-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("winder-search-target.txt"), "winder").unwrap();
        Self(dir)
    }

    fn location(&self) -> Location {
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        resolve_path(&self.0.display().to_string(), None, &ctx)
            .and_then(ResolvedPath::into_folder)
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn with_ctx<T>(cancel: &CancelToken, f: impl FnOnce(&TaskContext<'_>) -> T) -> T {
    let emit = |_: TaskOutcome| {};
    let ctx = TaskContext::new(cancel, &emit);
    f(&ctx)
}

/// 서비스 꺼짐 흉내: `CSearchManager` 생성 실패와 같은 오류.
fn service_off() -> AppResult<ISearchManager> {
    Err(shell_error(
        CO_E_SERVER_EXEC_FAILURE,
        "Windows Search 연결 (주입)",
    ))
}

fn assert_search_location(prepared: &PreparedSearch) {
    let Location::Item { id, name } = &prepared.location else {
        panic!("{prepared:?}");
    };
    assert!(is_well_formed(id.as_bytes()));
    assert_eq!(name, DISPLAY);
    let pidl = Pidl::from_item_id(id).unwrap();
    assert_eq!(pidl.file_system_path(), None, "검색 결과 = 가상 폴더");
    let caps = folder_caps(&prepared.location);
    assert_eq!(caps, FolderCaps::default(), "검색 결과에는 붙여넣지 않음");
}

#[test]
fn a_search_location_is_created_for_a_test_folder() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let scope = fixture.location();
    let prepared = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search("  winder  ", &scope, DISPLAY, ctx)
    })
    .unwrap();
    assert_search_location(&prepared);
    // 같은 스레드의 두 번째 검색은 보관한 해석기를 다시 쓴다.
    let again = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search("kind:document winder", &scope, DISPLAY, ctx)
    })
    .unwrap();
    assert_search_location(&again);
    // 내 PC 범위 = 색인 확인 생략 (Windows 가 범위를 정함).
    let pc = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search("winder", &Location::ThisPc, DISPLAY, ctx)
    })
    .unwrap();
    assert_eq!(pc.source, SearchSource::Indexed);
    let empty = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search("   ", &scope, DISPLAY, ctx)
    });
    assert_eq!(empty.unwrap_err().kind, ErrorKind::NotFound);
    release_thread_parser();
}

#[test]
fn a_failed_index_service_or_parser_still_prepares_the_search() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let scope = fixture.location();
    let no_service = SearchSystem {
        parse: &parse_query,
        connect_index: &service_off,
    };
    let prepared = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search_with("winder", &scope, DISPLAY, &no_service, ctx)
    })
    .unwrap();
    assert_eq!(
        prepared.source,
        SearchSource::Names,
        "서비스 연결 실패 = 이름 검색"
    );

    let no_parser = SearchSystem {
        parse: &|_: &str| Err(AppError::io("검색어 해석기 생성 실패 (주입)")),
        connect_index: &service_off,
    };
    let fallback = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search_with("winder", &scope, DISPLAY, &no_parser, ctx)
    })
    .unwrap();
    assert_eq!(fallback.source, SearchSource::Names);
    // 이름만으로 판정할 수 없는 검색어는 색인이 없어도 Windows 가 찾는다.
    let syntax = with_ctx(&CancelToken::new(), |ctx| {
        prepare_search_with("kind:document", &scope, DISPLAY, &no_service, ctx)
    })
    .unwrap();
    assert_eq!(syntax.source, SearchSource::Unindexed);
    assert_search_location(&syntax);
    release_thread_parser();
}

#[test]
fn cancellation_is_checked_between_steps() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let scope = fixture.location();

    // 시작 전에 취소 = 아무것도 만들지 않음.
    let cancel = CancelToken::new();
    cancel.cancel();
    let parsed = Cell::new(false);
    let parse = |query: &str| {
        parsed.set(true);
        parse_query(query)
    };
    let system = SearchSystem {
        parse: &parse,
        connect_index: &service_off,
    };
    let result = with_ctx(&cancel, |ctx| {
        prepare_search_with("winder", &scope, DISPLAY, &system, ctx)
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(!parsed.get());

    // 해석 단계 중 취소 = 색인 확인까지 가지 않음.
    let cancel = CancelToken::new();
    let connected = Cell::new(false);
    let parse = |query: &str| {
        cancel.cancel();
        parse_query(query)
    };
    let connect = || {
        connected.set(true);
        service_off()
    };
    let system = SearchSystem {
        parse: &parse,
        connect_index: &connect,
    };
    let result = with_ctx(&cancel, |ctx| {
        prepare_search_with("winder", &scope, DISPLAY, &system, ctx)
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(!connected.get());

    // 색인 확인 단계 중 취소 = 결과를 내지 않음.
    let cancel = CancelToken::new();
    let connect = || {
        cancel.cancel();
        service_off()
    };
    let system = SearchSystem {
        parse: &parse_query,
        connect_index: &connect,
    };
    let result = with_ctx(&cancel, |ctx| {
        prepare_search_with("winder", &scope, DISPLAY, &system, ctx)
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    release_thread_parser();
}

/// 이름 검색: 하위 폴더의 같은 이름 파일을 각각 찾고, 파일을 열 수 없어도 (다른 곳에서 독점) 찾는다.
#[test]
fn a_name_search_lists_folders_without_opening_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let deep = fixture.0.join("sub").join("target-folder");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("target.txt"), "12345").unwrap();
    std::fs::write(fixture.0.join("sub").join("target.txt"), "x").unwrap();
    std::fs::write(deep.join("other.txt"), "target").unwrap();
    let _locked = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(deep.join("target.txt"))
        .unwrap();
    let paths = |query: &str| {
        let batches = RefCell::new(Vec::new());
        let emit = |outcome: TaskOutcome| batches.borrow_mut().push(outcome);
        let cancel = CancelToken::new();
        let spec = SearchSpec {
            query: query.to_owned(),
            scope: fixture.location(),
        };
        let last = scan_names(&spec, false, &TaskContext::new(&cancel, &emit)).unwrap();
        emit(last);
        let mut found: Vec<_> = batches
            .into_inner()
            .into_iter()
            .flat_map(|outcome| match outcome {
                TaskOutcome::Found { items, more, .. } => {
                    assert!(!more);
                    items
                }
                other => panic!("{other:?}"),
            })
            .map(|id| Pidl::from_item_id(&id).unwrap().file_system_path().unwrap())
            .map(|path| {
                let root = fixture.location();
                let root = Pidl::from_location(&root)
                    .unwrap()
                    .file_system_path()
                    .unwrap();
                path[root.len() + 1..].to_owned()
            })
            .collect();
        found.sort();
        found
    };
    assert_eq!(
        paths("target"),
        [
            r"sub\target-folder",
            r"sub\target-folder\target.txt",
            r"sub\target.txt",
            "winder-search-target.txt",
        ]
    );
    assert_eq!(paths("other*"), [r"sub\target-folder\other.txt"]);
    assert!(paths("없는 이름").is_empty());

    let cancelled = CancelToken::new();
    cancelled.cancel();
    let spec = SearchSpec {
        query: "target".to_owned(),
        scope: fixture.location(),
    };
    let result = with_ctx(&cancelled, |ctx| scan_names(&spec, false, ctx));
    assert!(result.unwrap_err().is_cancelled());
}
