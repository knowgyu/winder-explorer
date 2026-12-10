//! 셸 작업 시험 (M14 보강 + U2 N14, BR-F-70 · 72 · 82, BR-N-02 ~ 04 · 06 ~ 09 · 48, LC-02, AC-01-2 ·
//! AC-01-3 · AC-30-3 · AC-33-4, TV-03 메뉴 요약).
//!
//! 임시 폴더 (끝나면 지움) 에 파일 · 하위 폴더 · 빈 zip 을 만들고 실제 셸로:
//! - 경로 해석: 폴더 = `Folder` (PIDL `ItemId`), 파일 = `File` (상위 + 항목, 폴더만 받는 호출 = `Unsupported`),
//!   없는 경로 · 빈 문자열 = 오류, 다른 스킴 거부, 환경 변수 확장, 기준 위치 상대 경로 (`..` 포함) · 전체
//!   이름 대체 해석, `file:` · `/` 구분자 · zip
//! - 위치 설명 (구간 = 앞부분 PIDL, 편집 문자열, U3 폴더 능력 `FolderCaps`), 하위 폴더 열거 (zip · 숨김 선택), 존재하는 상위 찾기
//!   (시험 폴더 삭제 후), 새 작업의 취소
//! - 열거: 적응형 묶음 (중간 묶음 + 마지막 묶음), 절대 PIDL · 이름 · 폴더 여부 · 아이콘 인덱스, 취소
//! - 아이콘 조회 (`SHGetFileInfoW`), 잘못된 `ItemId` 거부
//! - 클래식 메뉴 만들기 · 요약 (띄우지 않음, 명령 실행 없음)
//! - `ShellTaskHandler` 를 TaskRunner 에 붙여 해석 → 열거

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use winder_core::address::{ResolveRequest, ResolvedTarget};
use winder_core::column::ColumnId;
use winder_core::error::ErrorKind;
use winder_core::fileop::{AppVerb, FolderCaps};
use winder_core::task::{
    BatchPolicy, Item, ItemId, Location, PaneId, Priority, TaskKey, TaskKind, TaskOutcome, TaskSpec,
};
use winder_shell::com::ComApartment;
use winder_shell::menu::ContextMenu;
use winder_shell::pidl::{Pidl, is_well_formed};
use winder_shell::shell_tasks::{
    EnumOptions, ResolvedPath, ShellTaskHandler, describe, enumerate, find_existing_ancestor,
    folder_caps, icon_index, icons, list_subfolders, resolve_path,
};
use winder_shell::task::{CancelToken, TaskContext, TaskEvent, TaskRunner, TaskRunnerConfig};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
use windows::core::PCWSTR;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 빈 zip (끝 레코드만 있는 올바른 zip 22바이트).
const EMPTY_ZIP: [u8; 22] = [
    0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// 시험 폴더: `a.txt` · `b.txt` · `c.txt` · `sub\` (끝나면 지움).
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("winder-shell-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        Self(dir)
    }

    fn text(&self) -> String {
        self.0.display().to_string()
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

/// 취소 토큰 + 중간 결과 모으기.
fn run<T>(cancel: &CancelToken, f: impl FnOnce(&TaskContext<'_>) -> T) -> (T, Vec<TaskOutcome>) {
    let partial = Mutex::new(Vec::new());
    let emit = |outcome: TaskOutcome| partial.lock().unwrap().push(outcome);
    let ctx = TaskContext::new(cancel, &emit);
    let value = f(&ctx);
    (value, partial.into_inner().unwrap())
}

fn resolve(text: &str) -> Result<ResolvedPath, winder_core::error::AppError> {
    run(&CancelToken::new(), |ctx| resolve_path(text, None, ctx)).0
}

fn resolve_folder(text: &str) -> Result<Location, winder_core::error::AppError> {
    resolve(text).and_then(ResolvedPath::into_folder)
}

fn resolve_in(text: &str, base: &Location) -> Result<ResolvedPath, winder_core::error::AppError> {
    run(&CancelToken::new(), |ctx| {
        resolve_path(text, Some(base), ctx)
    })
    .0
}

/// 위치의 파일 시스템 경로 (가상 위치 = `None`).
fn path_of(location: &Location) -> Option<String> {
    Pidl::from_location(location).unwrap().file_system_path()
}

fn folder_path(resolved: ResolvedPath) -> String {
    let ResolvedPath::Folder(location) = resolved else {
        panic!("폴더가 아님: {resolved:?}");
    };
    path_of(&location).unwrap()
}

#[test]
fn a_folder_resolves_to_a_pidl_and_enumerates_in_batches() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let location = resolve_folder(&format!("  \"{}\"  ", fixture.text())).unwrap();
    let Location::Item { id, name } = &location else {
        panic!("{location:?}");
    };
    assert!(is_well_formed(id.as_bytes()));
    assert!(fixture.text().ends_with(name.as_str()), "{name}");

    let policy = BatchPolicy {
        first_count: 2,
        first_time: Duration::from_secs(60),
        next_count: 10,
        next_time: Duration::from_secs(60),
    };
    let (last, partial) = run(&CancelToken::new(), |ctx| {
        enumerate(&location, EnumOptions::default(), policy, ctx)
    });
    let mut items: Vec<Item> = Vec::new();
    assert_eq!(partial.len(), 1, "첫 묶음 2개는 중간 결과로");
    for outcome in partial {
        let TaskOutcome::Items(batch, false) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(batch.len(), 2);
        items.extend(batch);
    }
    let TaskOutcome::Items(batch, true) = last.unwrap() else {
        panic!("마지막 묶음");
    };
    items.extend(batch);
    let mut names: Vec<(String, bool)> = items
        .iter()
        .map(|i| (i.name.clone(), i.is_folder))
        .collect();
    names.sort();
    // 확장자 숨김 설정이면 표시 이름에 확장자가 없다.
    let shown: Vec<(String, bool)> = names
        .iter()
        .map(|(n, f)| (n.trim_end_matches(".txt").to_owned(), *f))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("a".to_owned(), false),
            ("b".to_owned(), false),
            ("c".to_owned(), false),
            ("sub".to_owned(), true)
        ]
    );
    for item in &items {
        assert!(is_well_formed(item.id.as_bytes()));
        assert!(item.id.as_bytes().len() > id.as_bytes().len(), "절대 PIDL");
    }
    // 열거 때 빠진 아이콘도 조회로 채울 수 있다.
    let ids: Vec<ItemId> = items.iter().map(|i| i.id.clone()).collect();
    let (found, _) = run(&CancelToken::new(), |ctx| icons(&ids, ctx));
    let TaskOutcome::Icons(mut found) = found else {
        panic!("{found:?}");
    };
    // 다른 시험이 같은 프로세스에서 셸을 함께 쓰는 동안 첫 조회가 가끔 빠진다 (실측: 같은 항목 바로 다시
    // 조회하면 성공). 빠진 항목 = 기본 아이콘 (BR-F-72) 이라 제품 동작은 같고, 시험은 1회 다시 조회한다.
    let missing: Vec<ItemId> = ids
        .iter()
        .filter(|id| !found.iter().any(|(f, _)| f == *id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        let (again, _) = run(&CancelToken::new(), |ctx| icons(&missing, ctx));
        let TaskOutcome::Icons(again) = again else {
            panic!("{again:?}");
        };
        found.extend(again);
    }
    assert_eq!(found.len(), ids.len());
    assert!(icon_index(&ids[0]).is_some());

    // 파일 항목의 클래식 메뉴 (띄우지 않고 요약만).
    let file = items.iter().find(|i| !i.is_folder).unwrap();
    let menu = ContextMenu::for_items(HWND::default(), std::slice::from_ref(&file.id)).unwrap();
    let summary = menu.summary();
    assert!(summary.commands > 3, "{summary:?}");
    for verb in ["delete", "properties"] {
        assert!(
            summary.verbs.iter().any(|v| v.eq_ignore_ascii_case(verb)),
            "{summary:?}"
        );
    }
    let background = ContextMenu::for_background(HWND::default(), id).unwrap();
    assert!(background.summary().commands > 0);

    // 앱 처리 동사 판별 (U3 O8, BR-O-26 · 27): 메뉴를 띄우지 않고 동사 이름만 넣어 본다.
    assert_eq!(
        menu.app_verb("RENAME"),
        Some(AppVerb::Rename(file.id.clone()))
    );
    assert_eq!(menu.app_verb("open"), None, "파일 열기 = 셸");
    assert_eq!(
        menu.app_verb("openfilelocation"),
        Some(AppVerb::OpenFileLocation(file.id.clone()))
    );
    assert_eq!(menu.app_verb("delete"), None);
    let folder = items.iter().find(|i| i.is_folder).unwrap();
    let folder_menu =
        ContextMenu::for_items(HWND::default(), std::slice::from_ref(&folder.id)).unwrap();
    assert_eq!(
        folder_menu.app_verb("open"),
        Some(AppVerb::OpenFolder(folder.id.clone()))
    );
    assert_eq!(
        folder_menu.app_verb("opennewwindow"),
        Some(AppVerb::OpenInNewWindow(folder.id.clone()))
    );
    match background.app_verb("NewFolder") {
        Some(AppVerb::NewFolder(Location::Item { id: at, .. })) => assert_eq!(&at, id),
        other => panic!("새 폴더 동사: {other:?}"),
    }
    assert_eq!(background.app_verb("rename"), None);
}

#[test]
fn files_missing_paths_and_bad_ids_are_rejected() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let file = resolve(&format!("{}\\a.txt", fixture.text())).unwrap();
    let ResolvedPath::File { parent, item } = file.clone() else {
        panic!("{file:?}");
    };
    assert_eq!(path_of(&parent).unwrap(), fixture.text());
    assert!(is_well_formed(item.as_bytes()));
    assert!(
        Pidl::from_item_id(&item)
            .unwrap()
            .file_system_path()
            .unwrap()
            .ends_with("a.txt")
    );
    let not_folder = file.into_folder().unwrap_err();
    assert_eq!(not_folder.kind, ErrorKind::Unsupported, "{not_folder}");
    let missing = resolve(&format!("{}\\없는 폴더", fixture.text())).unwrap_err();
    assert!(
        matches!(missing.kind, ErrorKind::Shell(_) | ErrorKind::Io),
        "{missing}"
    );
    assert_eq!(resolve("   ").unwrap_err().kind, ErrorKind::NotFound);
    assert!(resolve("%TEMP%").is_ok(), "환경 변수 확장");
    assert!(resolve(".").is_ok(), "기준 위치 없음 = 현재 폴더 기준 (U1)");
    for other in ["http://example.com", "ms-settings:display", "mailto:a@b.c"] {
        let error = resolve(other).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Unsupported, "{other}: {error}");
    }

    let bad = Location::Item {
        id: ItemId::new(vec![9, 0, 1]),
        name: "bad".to_owned(),
    };
    let (result, _) = run(&CancelToken::new(), |ctx| {
        enumerate(&bad, EnumOptions::default(), BatchPolicy::default(), ctx)
    });
    assert_eq!(result.unwrap_err().kind, ErrorKind::Unsupported);
    assert!(ContextMenu::for_items(HWND::default(), &[]).is_err());
}

#[test]
fn this_pc_enumerates_and_cancellation_stops_early() {
    let _apartment = ComApartment::sta().unwrap();
    let (result, partial) = run(&CancelToken::new(), |ctx| {
        enumerate(
            &Location::ThisPc,
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    let TaskOutcome::Items(last, true) = result.unwrap() else {
        panic!("마지막 묶음");
    };
    assert!(
        partial.len() + last.len() > 0,
        "내 PC 에 드라이브가 있어야 함"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    let (cancelled, _) = run(&cancel, |ctx| {
        enumerate(
            &Location::ThisPc,
            EnumOptions::default(),
            BatchPolicy::default(),
            ctx,
        )
    });
    assert_eq!(cancelled.unwrap_err().kind, ErrorKind::Cancelled);
}

#[test]
fn the_shell_handler_resolves_and_enumerates_on_worker_threads() {
    let fixture = Fixture::new();
    let events = Arc::new(Mutex::new(Vec::<TaskEvent>::new()));
    let sink = {
        let events = Arc::clone(&events);
        Arc::new(move |event: TaskEvent| events.lock().unwrap().push(event))
    };
    let runner = TaskRunner::new(
        TaskRunnerConfig {
            workers: 1,
            ..TaskRunnerConfig::default()
        },
        Arc::new(ShellTaskHandler::new()),
        sink,
    )
    .unwrap();
    let key = TaskKey::Pane(PaneId(0));
    runner.submit(TaskSpec {
        key,
        generation: 1,
        kind: TaskKind::ResolvePath(ResolveRequest {
            text: fixture.text(),
            base: None,
        }),
        priority: Priority::High,
    });
    let wait = |key: TaskKey, generation: u64| -> TaskOutcome {
        for _ in 0..500 {
            let found = events.lock().unwrap().iter().find_map(|e| match e {
                TaskEvent::Finished {
                    key: k,
                    generation: g,
                    outcome,
                } if *k == key && *g == generation && outcome.is_final() => Some(outcome.clone()),
                _ => None,
            });
            if let Some(outcome) = found {
                return outcome;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("끝나지 않음 {key:?}");
    };
    let TaskOutcome::Resolved(ResolvedTarget::Folder(location)) = wait(key, 1) else {
        panic!("해석 실패");
    };
    let column = TaskKey::Column(PaneId(0), ColumnId(0));
    runner.submit(TaskSpec {
        key: column,
        generation: 1,
        kind: TaskKind::Enumerate(location),
        priority: Priority::High,
    });
    let TaskOutcome::Items(items, true) = wait(column, 1) else {
        panic!("열거 실패");
    };
    assert_eq!(items.len(), 4);
    runner.submit(TaskSpec {
        key: TaskKey::Verify(winder_core::verify::TvId::Tv01),
        generation: 1,
        kind: TaskKind::Verification(winder_core::verify::TvId::Tv01),
        priority: Priority::High,
    });
    let TaskOutcome::Failed(error) = wait(TaskKey::Verify(winder_core::verify::TvId::Tv01), 1)
    else {
        panic!("검증 실행기 없음 = 실패");
    };
    assert_eq!(error.kind, ErrorKind::Unsupported);
}

#[test]
fn relative_paths_resolve_against_the_base_location() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join("sub").join("deeper")).unwrap();
    std::fs::write(fixture.0.join("z.zip"), EMPTY_ZIP).unwrap();
    let base = resolve_folder(&fixture.text()).unwrap();
    let sub = fixture.0.join("sub").display().to_string();
    let deeper = fixture.0.join("sub").join("deeper").display().to_string();
    let fixture_name = fixture.0.file_name().unwrap().to_str().unwrap().to_owned();

    assert_eq!(folder_path(resolve_in("sub", &base).unwrap()), sub);
    assert_eq!(
        folder_path(resolve_in("sub/deeper", &base).unwrap()),
        deeper
    );
    assert_eq!(folder_path(resolve_in(".", &base).unwrap()), fixture.text());
    assert_eq!(
        folder_path(resolve_in("..", &base).unwrap()),
        fixture.0.parent().unwrap().display().to_string()
    );
    assert_eq!(
        folder_path(resolve_in(&format!(r"..\{fixture_name}\sub"), &base).unwrap()),
        sub
    );
    let ResolvedPath::File { parent, .. } = resolve_in("a.txt", &base).unwrap() else {
        panic!("파일 = 상위 + 항목");
    };
    assert_eq!(path_of(&parent).unwrap(), fixture.text());
    let sub_location = resolve_folder(&sub).unwrap();
    let ResolvedPath::File { parent, .. } = resolve_in(r"..\b.txt", &sub_location).unwrap() else {
        panic!("상위의 파일");
    };
    assert_eq!(path_of(&parent).unwrap(), fixture.text());
    assert!(resolve_in("없는 이름", &base).is_err());

    // 기준 폴더에서 못 찾으면 입력 전체를 셸 이름으로 1회 더 (내 PC 의 셸 이름).
    let this_pc = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
    let ResolvedPath::Folder(pc) = resolve_in(this_pc, &base).unwrap() else {
        panic!("내 PC = 폴더");
    };
    let pc_name = Pidl::from_location(&pc).unwrap().parsing_name().unwrap();
    assert!(pc_name.eq_ignore_ascii_case(this_pc), "{pc_name}");

    // 다른 형식: file: URL, '/' 구분자, zip (파일 겸 폴더 = 폴더).
    let url = format!("file:///{}", fixture.text().replace('\\', "/"));
    assert_eq!(folder_path(resolve(&url).unwrap()), fixture.text());
    assert_eq!(
        folder_path(resolve(&fixture.text().replace('\\', "/")).unwrap()),
        fixture.text()
    );
    let zip = resolve_in("z.zip", &base).unwrap();
    assert!(matches!(zip, ResolvedPath::Folder(_)), "{zip:?}");
}

#[test]
fn descriptions_and_subfolders_come_from_the_shell() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("z.zip"), EMPTY_ZIP).unwrap();
    let hidden = fixture.0.join("hidden");
    std::fs::create_dir(&hidden).unwrap();
    let wide: Vec<u16> = hidden.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: NUL 로 끝나는 시험 폴더 경로 (지역 버퍼).
    unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_HIDDEN) }.unwrap();
    let location = resolve_folder(&fixture.text()).unwrap();

    let (description, _) = run(&CancelToken::new(), |ctx| describe(&location, ctx));
    let description = description.unwrap();
    assert_eq!(description.edit_text, fixture.text());
    assert!(description.crumbs.len() >= 3, "{description:?}");
    let Location::Item { id, .. } = &location else {
        panic!("{location:?}");
    };
    assert_eq!(&description.crumbs.last().unwrap().id, id);
    let full = &id.as_bytes()[..id.as_bytes().len() - 2];
    for crumb in &description.crumbs {
        let bytes = crumb.id.as_bytes();
        assert!(full.starts_with(&bytes[..bytes.len() - 2]), "구간 = 앞부분");
        assert!(!crumb.name.is_empty());
    }
    let fixture_name = fixture.0.file_name().unwrap().to_str().unwrap();
    assert_eq!(description.crumbs.last().unwrap().name, fixture_name);
    let (pc, _) = run(&CancelToken::new(), |ctx| describe(&Location::ThisPc, ctx));
    let pc = pc.unwrap();
    assert_eq!(pc.crumbs.len(), 1, "{pc:?}");
    assert_eq!(pc.edit_text, pc.crumbs[0].name, "가상 위치 = 표시 이름");

    let names = |include_zip: bool, include_hidden: bool| -> Vec<String> {
        let (items, _) = run(&CancelToken::new(), |ctx| {
            list_subfolders(&location, include_zip, EnumOptions { include_hidden }, ctx)
        });
        let items = items.unwrap();
        assert!(items.iter().all(|i| i.is_folder));
        let mut names: Vec<String> = items.into_iter().map(|i| i.name).collect();
        names.sort();
        names
    };
    assert_eq!(names(false, false), vec!["sub".to_owned()]);
    assert_eq!(
        names(false, true),
        vec!["hidden".to_owned(), "sub".to_owned()]
    );
    let with_zip = names(true, false);
    assert_eq!(with_zip.len(), 2, "{with_zip:?}");
    assert!(with_zip.iter().any(|n| n.starts_with('z')), "{with_zip:?}");
}

#[test]
fn the_nearest_existing_ancestor_is_found_after_deletion() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join("sub").join("deeper")).unwrap();
    let deeper =
        resolve_folder(&fixture.0.join("sub").join("deeper").display().to_string()).unwrap();
    std::fs::remove_dir_all(fixture.0.join("sub")).unwrap();
    let (found, _) = run(&CancelToken::new(), |ctx| {
        find_existing_ancestor(&deeper, ctx)
    });
    assert_eq!(path_of(&found.unwrap()).unwrap(), fixture.text());

    let (pc, _) = run(&CancelToken::new(), |ctx| {
        find_existing_ancestor(&Location::ThisPc, ctx)
    });
    assert_eq!(pc.unwrap(), Location::ThisPc);
}

#[test]
fn new_worker_tasks_stop_when_cancelled() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let location = resolve_folder(&fixture.text()).unwrap();
    let cancel = CancelToken::new();
    cancel.cancel();
    let kinds = [
        run(&cancel, |ctx| {
            resolve_path("sub", Some(&location), ctx).map(|_| ())
        })
        .0,
        run(&cancel, |ctx| describe(&location, ctx).map(|_| ())).0,
        run(&cancel, |ctx| {
            list_subfolders(&location, true, EnumOptions::default(), ctx).map(|_| ())
        })
        .0,
        run(&cancel, |ctx| {
            find_existing_ancestor(&location, ctx).map(|_| ())
        })
        .0,
    ];
    for result in kinds {
        assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    }
}

/// U2 Phase C 연결 (shell-summary.md 4절 표): `ShellTaskHandler` 가 새 작업을 shell 함수로 실행하고 core 결과
/// 타입으로 돌려준다 (`Described` · `Subfolders` · `Ancestor` · `DriveKinds` · `FilterSet` · `SearchReady`).
#[test]
fn the_handler_maps_new_tasks_to_core_outcomes() {
    use winder_core::address::DriveKind;
    use winder_core::search::SearchSpec;
    use winder_core::task::ListTarget;
    use winder_shell::task::TaskHandler;

    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("z.zip"), EMPTY_ZIP).unwrap();
    let location = resolve_folder(&fixture.text()).unwrap();
    let handler = ShellTaskHandler::new();
    let outcome = |kind: TaskKind| {
        let spec = TaskSpec {
            key: TaskKey::Pane(PaneId(0)),
            generation: 1,
            kind,
            priority: Priority::High,
        };
        run(&CancelToken::new(), |ctx| handler.run(&spec, ctx)).0
    };

    let TaskOutcome::Described(description, caps) = outcome(TaskKind::Describe(location.clone()))
    else {
        panic!("Described 아님");
    };
    // 폴더 능력 (U3 O8, BR-O-10 · 17): 파일 시스템 폴더 = 새 폴더 · 붙여넣기 가능.
    assert_eq!(
        caps,
        FolderCaps {
            file_system: true,
            accepts_paste: true,
        }
    );
    assert_eq!(description.edit_text, fixture.text());
    assert_eq!(
        description.crumbs.last().unwrap().location(),
        Location::Item {
            id: match &location {
                Location::Item { id, .. } => id.clone(),
                Location::ThisPc => unreachable!(),
            },
            name: description.crumbs.last().unwrap().name.clone(),
        }
    );

    let names = |kind: TaskKind| -> Vec<String> {
        let TaskOutcome::Subfolders(items) = outcome(kind) else {
            panic!("Subfolders 아님");
        };
        let mut names: Vec<String> = items.into_iter().map(|i| i.name).collect();
        names.sort();
        names
    };
    assert_eq!(
        names(TaskKind::ListSubfolders {
            of: ListTarget::Location(location.clone()),
            include_zip: false,
        }),
        vec!["sub".to_owned()]
    );
    assert_eq!(
        names(TaskKind::ListSubfolders {
            of: ListTarget::Location(location.clone()),
            include_zip: true,
        })
        .len(),
        2
    );
    // 자동 완성 상위 부분 = 기준 위치 상대 경로 (BR-N-03 · 09): `.` = 기준 폴더 자체.
    assert_eq!(
        names(TaskKind::ListSubfolders {
            of: ListTarget::Path(ResolveRequest {
                text: ".".to_owned(),
                base: Some(location.clone()),
            }),
            include_zip: false,
        }),
        vec!["sub".to_owned()]
    );

    std::fs::create_dir(fixture.0.join("sub").join("deeper")).unwrap();
    let deeper =
        resolve_folder(&fixture.0.join("sub").join("deeper").display().to_string()).unwrap();
    std::fs::remove_dir_all(fixture.0.join("sub")).unwrap();
    let TaskOutcome::Ancestor(found) = outcome(TaskKind::FindExistingAncestor(deeper)) else {
        panic!("Ancestor 아님");
    };
    assert_eq!(path_of(&found).unwrap(), fixture.text());

    let TaskOutcome::DriveKinds(kinds) = outcome(TaskKind::DriveKinds) else {
        panic!("DriveKinds 아님");
    };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
    let letter = system.chars().next().unwrap();
    assert_eq!(kinds.get(letter), Some(DriveKind::Local));
    assert!(
        (b'A'..=b'Z').all(|l| kinds.is_known(char::from(l))),
        "26칸 모두 채움"
    );

    let TaskOutcome::FilterSet(set) = outcome(TaskKind::FilterNames {
        location: location.clone(),
        text: " B.T ".to_owned(),
    }) else {
        panic!("FilterSet 아님");
    };
    assert_eq!(set.text, "B.T");
    assert_eq!(set.keys.len(), 1, "b.txt 만 통과 (대소문자 무시)");

    match outcome(TaskKind::CreateSearch(SearchSpec {
        query: "a".to_owned(),
        scope: location.clone(),
    })) {
        TaskOutcome::SearchReady { location, .. } => {
            assert!(matches!(location, Location::Item { .. }));
        }
        other => panic!("SearchReady 아님: {other:?}"),
    }
}

/// 폴더 능력 (U3 O8, BR-O-10 · 17, AC-06-3): 내 PC = 새 폴더 불가 (파일 시스템 아님), zip = 붙여넣기 받음,
/// 없는 위치 · 잘못된 식별자 = 모두 아님.
#[test]
fn folder_caps_follow_the_shell_attributes() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("z.zip"), EMPTY_ZIP).unwrap();
    let this_pc = folder_caps(&Location::ThisPc);
    assert!(!this_pc.file_system, "{this_pc:?}");
    let zip = folder_caps(&resolve_folder(&fixture.0.join("z.zip").display().to_string()).unwrap());
    assert!(zip.accepts_paste, "{zip:?}");
    let bad = Location::Item {
        id: ItemId::new(vec![1, 2, 3]),
        name: String::new(),
    };
    assert_eq!(folder_caps(&bad), FolderCaps::default());
}

/// 즐겨찾기 트리 루트 (U2 N18): 파일 시스템 속성이 있지만 경로가 `::{CLSID}` 인 셸 폴더 (Frequent Places) 도
/// 해석된다 (도달성 확인은 드라이브 · UNC 경로일 때만).
#[test]
fn the_frequent_places_folder_resolves() {
    let _apartment = ComApartment::sta().unwrap();
    let location = resolve_folder("shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}").unwrap();
    assert!(matches!(location, Location::Item { .. }), "{location:?}");
}

/// U4 새 작업 (계획 C7 · C8 · C9): 열 열거 = `ColumnItems` (마지막 묶음 + 폴더 능력), 기본 동사 빈 목록 = `Done`,
/// 미리보기 정보 = `PreviewInfo`, 세부 정보 = `Details`, 장치 준비 = 화면 계층 함수 결과 (없음 = 미지원 실패).
#[test]
fn the_handler_runs_the_column_view_tasks() {
    use winder_core::preview::DetailsTarget;
    use winder_core::view::SortSpec;
    use winder_shell::task::TaskHandler;

    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let location = resolve_folder(&fixture.text()).unwrap();
    let ResolvedPath::File { item, .. } =
        resolve(&fixture.0.join("a.txt").display().to_string()).unwrap()
    else {
        panic!("파일 아님");
    };
    let handler = ShellTaskHandler::new();
    let outcome = |kind: TaskKind| {
        let spec = TaskSpec {
            key: TaskKey::Column(PaneId(0), ColumnId(1)),
            generation: 1,
            priority: kind.default_priority(),
            kind,
        };
        run(&CancelToken::new(), |ctx| handler.run(&spec, ctx)).0
    };

    // 묶음 시간 (첫 50 ms) 에 따라 중간 묶음이 나올 수 있어 중간 + 마지막 묶음을 합쳐 센다.
    let spec = TaskSpec {
        key: TaskKey::Column(PaneId(0), ColumnId(1)),
        generation: 1,
        priority: Priority::High,
        kind: TaskKind::EnumerateColumn {
            folder: location.clone(),
            sort: SortSpec::default(),
        },
    };
    let (last, partial) = run(&CancelToken::new(), |ctx| handler.run(&spec, ctx));
    let partial_count: usize = partial
        .iter()
        .map(|outcome| match outcome {
            TaskOutcome::ColumnItems {
                items,
                last: false,
                caps: None,
            } => items.len(),
            other => panic!("중간 묶음 아님: {other:?}"),
        })
        .sum();
    match last {
        TaskOutcome::ColumnItems {
            items,
            last: true,
            caps: Some(caps),
        } => {
            assert_eq!(items.len() + partial_count, 4, "a · b · c.txt + sub");
            assert!(caps.file_system);
        }
        other => panic!("ColumnItems 아님: {other:?}"),
    }
    assert_eq!(outcome(TaskKind::OpenItems(Vec::new())), TaskOutcome::Done);
    match outcome(TaskKind::LoadPreviewInfo {
        item: item.clone(),
        thumbnail_px: 0,
    }) {
        TaskOutcome::PreviewInfo(info) => assert_eq!(info.item, item),
        other => panic!("PreviewInfo 아님: {other:?}"),
    }
    match outcome(TaskKind::LoadDetails(DetailsTarget::Items(vec![item]))) {
        TaskOutcome::Details(details) => assert!(!details.rows.is_empty()),
        other => panic!("Details 아님: {other:?}"),
    }
    match outcome(TaskKind::PrepareGraphics) {
        TaskOutcome::Failed(error) => assert_eq!(error.kind, ErrorKind::Unsupported),
        other => panic!("Failed 아님: {other:?}"),
    }
    let calls = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&calls);
    handler.set_graphics_preparer(Some(Arc::new(move |_ctx: &TaskContext<'_>| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })));
    assert_eq!(outcome(TaskKind::PrepareGraphics), TaskOutcome::Done);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // 잘못된 항목의 기본 동사 = 실패 (셸 실행 전 PIDL 검사).
    match outcome(TaskKind::OpenItems(vec![ItemId::new(vec![9, 9, 9])])) {
        TaskOutcome::Failed(_) => {}
        other => panic!("Failed 아님: {other:?}"),
    }
}

/// U5 LC-53 (NFR-06): `PaneFault::HangEnumerate` = 그 pane 의 열거만 취소 신호까지 멈춤, 다른 pane 열거는
/// 그대로 끝남, 취소 즉시 `Cancelled`. (다른 시험과 겹치지 않게 pane 4 사용)
#[cfg(debug_assertions)]
#[test]
fn a_pane_fault_holds_only_that_panes_enumeration_until_cancelled() {
    use winder_shell::probe::{PaneFault, arm_pane_fault};
    use winder_shell::task::TaskHandler;
    let _apartment = ComApartment::sta().unwrap();
    let handler = ShellTaskHandler::new();
    let spec = |pane: u8| TaskSpec {
        key: TaskKey::Pane(PaneId(pane)),
        generation: 1,
        kind: TaskKind::Enumerate(Location::ThisPc),
        priority: Priority::High,
    };
    arm_pane_fault(Some(PaneFault::HangEnumerate(PaneId(3))));
    let (other, _) = run(&CancelToken::new(), |ctx| handler.run(&spec(2), ctx));
    assert!(matches!(other, TaskOutcome::Items(_, true)), "{other:?}");
    let cancel = Arc::new(CancelToken::new());
    let started = std::time::Instant::now();
    let canceller = {
        let cancel = Arc::clone(&cancel);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            cancel.cancel();
        })
    };
    let (held, _) = run(&cancel, |ctx| handler.run(&spec(3), ctx));
    canceller.join().unwrap();
    arm_pane_fault(None);
    assert_eq!(held, TaskOutcome::Cancelled);
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(140), "{waited:?}");
    assert!(
        waited < Duration::from_millis(1000),
        "취소 뒤 바로 끝남: {waited:?}"
    );
}
