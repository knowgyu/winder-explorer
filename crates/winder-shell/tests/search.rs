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
use winder_core::search::{ResultList, SearchSource, SearchSpec};
use winder_core::task::{ItemId, Location, TaskOutcome};
use winder_shell::boundary::shell_error;
use winder_shell::com::ComApartment;
use winder_shell::pidl::{Pidl, is_well_formed};
use winder_shell::scan::{check_names, scan_names};
use winder_shell::search::{
    PreparedSearch, SearchSystem, parse_query, prepare_search, prepare_search_with,
    release_thread_parser,
};
use winder_shell::shell_tasks::{ResolvedPath, folder_caps, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};
use windows::Win32::Foundation::CO_E_SERVER_EXEC_FAILURE;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
use windows::Win32::System::Search::ISearchManager;
use windows::core::HSTRING;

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

/// 이름 검색 결과 화면 대신: 변화 알림을 넣으면 화면처럼 빼고 · 확인하고 · 더한다.
struct Results<'a> {
    fixture: &'a Fixture,
    spec: SearchSpec,
    hidden: bool,
    list: ResultList,
    shown: Vec<ItemId>,
}

impl<'a> Results<'a> {
    fn search(fixture: &'a Fixture, query: &str, hidden: bool) -> Self {
        let mut results = Self {
            fixture,
            spec: SearchSpec {
                query: query.to_owned(),
                scope: fixture.location(),
            },
            hidden,
            list: ResultList::searching(),
            shown: Vec::new(),
        };
        let found = results.scan();
        results.arrive(&found);
        results.list.finished();
        results
    }

    /// F5: 처음부터 찾은 항목.
    fn scan(&self) -> Vec<ItemId> {
        let batches = RefCell::new(Vec::new());
        let emit = |outcome: TaskOutcome| {
            if let TaskOutcome::Found { items, .. } = outcome {
                batches.borrow_mut().extend(items);
            }
        };
        let cancel = CancelToken::new();
        let ctx = TaskContext::new(&cancel, &emit);
        scan_names(&self.spec, self.hidden, &ctx).unwrap();
        batches.into_inner()
    }

    fn arrive(&mut self, items: &[ItemId]) {
        let found = items
            .iter()
            .map(|id| (full_path(id), id.clone()))
            .collect::<Vec<_>>();
        self.shown.extend(self.list.arrived(found));
    }

    /// 알림 1건 (경로 = 범위 아래 상대 경로).
    fn notify(&mut self, gone: Option<&str>, made: Option<&str>) {
        let full =
            |name: &str| format!("{}\\{name}", full_path(self.spec.scope.item_id().unwrap()));
        let (gone, made) = (gone.map(full), made.map(full));
        for id in self.list.changed(gone.as_deref(), made.as_deref()) {
            let at = self.shown.iter().position(|shown| *shown == id);
            self.shown.remove(at.expect("화면에 더한 식별자로 뺀다"));
        }
    }

    /// 확인 1번을 읽기만 한다 (결과는 아직 도착 전).
    fn check(&mut self) -> Option<Vec<ItemId>> {
        let made = self.list.next_check()?;
        let mut found = Vec::new();
        let cancel = CancelToken::new();
        check_names(&self.spec, self.hidden, &made, &cancel, |items| {
            found.extend(items);
        })
        .unwrap();
        Some(found)
    }

    fn settle(&mut self) {
        while let Some(found) = self.check() {
            self.arrive(&found);
            self.list.finished();
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        std::fs::rename(self.fixture.0.join(from), self.fixture.0.join(to)).unwrap();
        self.notify(Some(from), Some(to));
        self.settle();
    }

    /// 화면 = 기대한 항목 = F5.
    fn assert_shows(&self, expected: &[&str]) {
        let root = full_path(self.spec.scope.item_id().unwrap());
        let names = |items: &[ItemId]| {
            let mut names: Vec<String> = items
                .iter()
                .map(|id| full_path(id)[root.len() + 1..].to_owned())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(&self.shown), expected, "화면");
        assert_eq!(names(&self.scan()), expected, "F5");
    }
}

fn full_path(id: &ItemId) -> String {
    Pidl::from_item_id(id).unwrap().file_system_path().unwrap()
}

/// 이슈 #15: 이름 검색 결과를 보는 동안 이름 변경 · 삭제 · 실행 취소를 반영한 목록은 F5 로 다시 찾은 것과 같다.
#[test]
fn renames_deletes_and_undo_leave_the_same_results_as_searching_again() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let outside = Fixture::new();
    let dir = &fixture.0;
    std::fs::create_dir_all(dir.join(r"a\deep")).unwrap();
    for file in [r"a\report.txt", r"a\deep\Report 2.txt", r"a\note.txt"] {
        std::fs::write(dir.join(file), "x").unwrap();
    }
    let mut results = Results::search(&fixture, "report", false);
    results.assert_shows(&[r"a\deep\Report 2.txt", r"a\report.txt"]);

    // 상위 폴더: 맞는 자손이 새 경로로 한 번만. 같은 알림이 한 번 더 와도 같다.
    results.rename("a", "b");
    results.assert_shows(&[r"b\deep\Report 2.txt", r"b\report.txt"]);
    results.notify(Some("a"), Some("b"));
    results.settle();
    results.assert_shows(&[r"b\deep\Report 2.txt", r"b\report.txt"]);

    // 파일: 맞지 않게 됨, 다시 맞게 됨, 맞는 다른 이름, 대소문자만.
    results.rename(r"b\report.txt", r"b\other.txt");
    results.assert_shows(&[r"b\deep\Report 2.txt"]);
    results.rename(r"b\other.txt", r"b\report.txt");
    results.rename(r"b\report.txt", r"b\report2.txt");
    results.rename(r"b\report2.txt", r"b\REPORT2.txt");
    results.assert_shows(&[r"b\REPORT2.txt", r"b\deep\Report 2.txt"]);

    // 폴더 자신이 맞게 됨 · 맞지 않게 됨.
    results.rename("b", "reports");
    let all = [
        "reports",
        r"reports\REPORT2.txt",
        r"reports\deep\Report 2.txt",
    ];
    results.assert_shows(&all);

    // 삭제 → 실행 취소: 폴더 알림만 와도 안의 항목까지 돌아온다.
    let bin = outside.0.join("bin");
    std::fs::rename(dir.join("reports"), &bin).unwrap();
    results.notify(Some("reports"), None);
    results.settle();
    results.assert_shows(&[]);
    std::fs::rename(&bin, dir.join("reports")).unwrap();
    results.notify(None, Some("reports"));
    results.settle();
    results.assert_shows(&all);

    // 지운 뒤 같은 이름의 빈 폴더: 이전 항목은 돌아오지 않는다.
    std::fs::remove_dir_all(dir.join("reports")).unwrap();
    results.notify(Some("reports"), None);
    std::fs::create_dir(dir.join("reports")).unwrap();
    results.notify(None, Some("reports"));
    results.settle();
    results.assert_shows(&["reports"]);
}

/// 이슈 #15: 확인하는 동안 또 바뀌어도 늦게 온 결과가 없어진 항목을 되살리지 않는다. 범위 밖 경로는 더하지 않는다.
#[test]
fn a_change_during_the_check_wins_over_its_late_answer() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let outside = Fixture::new();
    std::fs::create_dir(fixture.0.join("a")).unwrap();
    std::fs::write(fixture.0.join(r"a\report.txt"), "x").unwrap();
    let mut results = Results::search(&fixture, "report", false);
    std::fs::rename(fixture.0.join("a"), fixture.0.join("b")).unwrap();
    results.notify(Some("a"), Some("b"));
    let late = results.check().unwrap();
    assert_eq!(late.len(), 1);
    std::fs::rename(fixture.0.join("b"), fixture.0.join("c")).unwrap();
    results.notify(Some("b"), Some("c"));
    assert_eq!(results.check(), None, "확인은 한 번에 1개");
    results.arrive(&late);
    results.list.finished();
    results.settle();
    results.assert_shows(&[r"c\report.txt"]);

    std::fs::write(outside.0.join("report.txt"), "x").unwrap();
    let made = outside.0.join("report.txt").display().to_string();
    assert!(results.list.changed(None, Some(&made)).is_empty());
    results.settle();
    results.assert_shows(&[r"c\report.txt"]);
}

/// 이슈 #15 · #16: 숨긴 폴더로 바뀐 이름도 검색과 같은 표시 설정을 따른다.
#[test]
fn a_check_follows_the_hidden_items_option_like_the_search() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join(r"a\deep")).unwrap();
    std::fs::create_dir(fixture.0.join("hidden")).unwrap();
    for file in [
        r"a\deep\report.txt",
        r"a\report hidden.txt",
        r"hidden\report.txt",
    ] {
        std::fs::write(fixture.0.join(file), "x").unwrap();
    }
    for name in [r"a\report hidden.txt", "hidden"] {
        let path = HSTRING::from(fixture.0.join(name).as_os_str());
        // SAFETY: NUL 로 끝나는 시험 파일 경로.
        unsafe { SetFileAttributesW(&path, FILE_ATTRIBUTE_HIDDEN) }.unwrap();
    }
    for (hidden, expected) in [
        (false, &[r"b\deep\report.txt"][..]),
        (
            true,
            &[
                r"b\deep\report.txt",
                r"b\report hidden.txt",
                r"hidden\report.txt",
            ][..],
        ),
    ] {
        let mut results = Results::search(&fixture, "report", hidden);
        results.rename("a", "b");
        // 숨긴 폴더 안에서 온 알림.
        results.notify(Some(r"hidden\report.txt"), Some(r"hidden\report.txt"));
        results.settle();
        results.assert_shows(expected);
        std::fs::rename(fixture.0.join("b"), fixture.0.join("a")).unwrap();
    }
}
