//! 파일 조작 실행기 시험 (O9, US-04 ~ US-06, AC-04-1 · AC-04-3 · AC-06-3, BR-O-03 · 05 · 09 · 11 · 35 · 36,
//! LC-24 · LC-25, NFR-08 · NFR-11).
//!
//! `%TEMP%\winder-test\` 아래에 이 시험이 만든 폴더 (끝나면 지움) 에서 실제 셸 파일 조작 (`IFileOperation`) 을
//! 실행한다. 모든 조작은 시험 전용 옵션 [`RunOptions::TEST_NO_UNDO`] 로 실행해 사용자 세션의 셸 실행 취소
//! 기록에 남기지 않는다 (계획 7절 결정 2). 영구 삭제 (항상 Windows 확인 대화상자) · 휴지통 삭제 · 붙여넣기
//! (시스템 클립보드) 는 자동 시험에서 실행하지 않는다 (O24 수동).
//!
//! - 복사 · 이동 · 이름 바꾸기 · 새 폴더 ("새 폴더", 두 번째 = "새 폴더 (2)") 의 결과 `created` · 취소 없음
//! - 시작 전 실패 (원본 사라짐 · 대상 폴더 없음 · 항목 없음) = `is_not_started`
//! - 진행 알림 패닉 주입 (debug): 조작은 끝까지 진행, 그 보고 1건만 빠짐
//! - 조작 스레드 실행기에서 끝난 뒤 조작 스레드 0개

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use winder_core::error::AppError;
use winder_core::fileop::{FileOpKind, FileOpRequest, OpOrigin, Surface, is_not_started};
use winder_core::recycle::CompletedOp;
use winder_core::strings::{StrKey, text};
use winder_core::task::{ItemId, Location, PaneId, TaskKey, TaskKind, TaskOutcome, TaskSpec};
use winder_shell::com::ComApartment;
use winder_shell::fileop::{RunOptions, run_with};
use winder_shell::pidl::Pidl;
use winder_shell::shell_tasks::{ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, FileOpThreads, TaskContext, TaskEvent, TaskHandler};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 시험끼리 진행 알림 패닉 주입 (프로세스 전역) 이 섞이지 않게 차례로 실행한다.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

/// 시험 폴더 `%TEMP%\winder-test\fileop-<pid>-<n>`: `src\a.txt` · `src\b.txt` · `dst\` (끝나면 지움).
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("fileop-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("dst")).unwrap();
        for name in ["a.txt", "b.txt"] {
            std::fs::write(dir.join("src").join(name), format!("content {name}")).unwrap();
        }
        Self(dir)
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }

    fn item(&self, relative: &str) -> ItemId {
        match resolve(&self.path(relative)) {
            ResolvedPath::File { item, .. } => item,
            ResolvedPath::Folder(Location::Item { id, .. }) => id,
            other => panic!("{relative}: {other:?}"),
        }
    }

    fn folder(&self, relative: &str) -> Location {
        resolve(&self.path(relative)).into_folder().unwrap()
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
        // 다른 시험 폴더가 없으면 상위 `winder-test` 도 지운다 (비어 있을 때만 지워짐).
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

fn with_ctx<T>(f: impl FnOnce(&TaskContext<'_>) -> T) -> T {
    let cancel = CancelToken::new();
    let emit = |_: TaskOutcome| {};
    f(&TaskContext::new(&cancel, &emit))
}

fn resolve(path: &Path) -> ResolvedPath {
    with_ctx(|ctx| resolve_path(&path.display().to_string(), None, ctx)).unwrap()
}

fn request(kind: FileOpKind, items: Vec<ItemId>, target: Option<Location>) -> FileOpRequest {
    FileOpRequest {
        kind,
        items,
        target,
        origin: OpOrigin {
            pane: PaneId(0),
            surface: Surface::Column,
        },
    }
}

/// 시험 전용 옵션 (실행 취소 기록 없음) 으로 실행.
fn perform(request: &FileOpRequest) -> Result<TaskOutcome, AppError> {
    with_ctx(|ctx| run_with(None, request, ctx, RunOptions::TEST_NO_UNDO))
}

/// `Completed(Done)` 의 (결과 항목 경로, 중단 여부).
fn done(outcome: TaskOutcome) -> (Vec<String>, bool) {
    let TaskOutcome::Completed(CompletedOp::Done {
        created, aborted, ..
    }) = outcome
    else {
        panic!("완료가 아님: {outcome:?}");
    };
    let mut paths: Vec<String> = created
        .iter()
        .map(|id| Pidl::from_item_id(id).unwrap().file_system_path().unwrap())
        .collect();
    paths.sort();
    (paths, aborted)
}

/// 같은 경로인지 (구분자 `/` · `\` 와 대소문자 무시).
fn same_path(a: &str, b: &Path) -> bool {
    let lower = |text: String| PathBuf::from(text.to_lowercase());
    lower(a.to_owned()) == lower(b.display().to_string())
}

/// 조작별 Windows 플래그 (BR-O-05 ~ 07 표 변환, AC-04-5): 진행률 · 오류 UI 숨김은 어느 조작에도 없고, 시험
/// 전용 옵션은 실행 취소 플래그만 뺀다.
#[test]
fn windows_flags_follow_the_core_table() {
    use winder_core::fileop::DeleteConfirm;
    use winder_shell::fileop::operation_flags;
    use windows::Win32::UI::Shell::{
        FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
        FOF_RENAMEONCOLLISION, FOF_SILENT, FOFX_ADDUNDORECORD,
    };

    let undo = FOF_ALLOWUNDO | FOFX_ADDUNDORECORD;
    let confirm = DeleteConfirm::default();
    let flags = |kind: &FileOpKind, options| operation_flags(kind, confirm, options);
    let rename = FileOpKind::Rename {
        new_name: "x".to_owned(),
    };
    for kind in [
        FileOpKind::Copy,
        FileOpKind::Move,
        rename,
        FileOpKind::Paste { sequence: 0 },
    ] {
        assert_eq!(flags(&kind, RunOptions::default()), undo, "{kind:?}");
        assert_eq!(
            flags(&kind, RunOptions::TEST_NO_UNDO),
            FILEOPERATION_FLAGS(0),
            "{kind:?}"
        );
    }
    assert_eq!(
        flags(&FileOpKind::NewFolder, RunOptions::default()),
        undo | FOF_RENAMEONCOLLISION
    );
    assert_eq!(
        flags(&FileOpKind::DeletePermanent, RunOptions::default()),
        FILEOPERATION_FLAGS(0),
        "영구 삭제 = 항상 확인, 실행 취소 기록 없음 (BR-O-12)"
    );
    let forbidden = FOF_SILENT | FOF_NOERRORUI;
    for kind in [
        FileOpKind::Copy,
        FileOpKind::Recycle,
        FileOpKind::DeletePermanent,
    ] {
        assert_eq!(
            flags(&kind, RunOptions::default()) & forbidden,
            FILEOPERATION_FLAGS(0)
        );
    }
    assert_eq!(
        flags(&FileOpKind::DeletePermanent, RunOptions::default()) & FOF_NOCONFIRMATION,
        FILEOPERATION_FLAGS(0)
    );
}

#[test]
fn copy_keeps_the_sources_and_reports_the_new_items() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::Copy,
        vec![fixture.item("src/a.txt"), fixture.item("src/b.txt")],
        Some(fixture.folder("dst")),
    );
    let (created, aborted) = done(perform(&op).unwrap());
    assert!(!aborted);
    assert_eq!(created.len(), 2, "{created:?}");
    assert!(
        same_path(&created[0], &fixture.path("dst/a.txt")),
        "{created:?}"
    );
    assert!(
        same_path(&created[1], &fixture.path("dst/b.txt")),
        "{created:?}"
    );
    for name in ["a.txt", "b.txt"] {
        let copied = std::fs::read_to_string(fixture.path(&format!("dst/{name}"))).unwrap();
        assert_eq!(copied, format!("content {name}"));
        assert!(fixture.path(&format!("src/{name}")).exists(), "원본 유지");
    }
}

#[test]
fn move_removes_the_source_and_reports_the_moved_item() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::Move,
        vec![fixture.item("src/a.txt")],
        Some(fixture.folder("dst")),
    );
    let (created, aborted) = done(perform(&op).unwrap());
    assert!(!aborted);
    assert_eq!(created.len(), 1, "{created:?}");
    assert!(same_path(&created[0], &fixture.path("dst/a.txt")));
    assert!(!fixture.path("src/a.txt").exists());
    assert!(fixture.path("dst/a.txt").exists());
}

#[test]
fn rename_reports_the_renamed_item() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::Rename {
            new_name: "새 이름.txt".to_owned(),
        },
        vec![fixture.item("src/a.txt")],
        None,
    );
    let (created, _) = done(perform(&op).unwrap());
    assert_eq!(created.len(), 1, "{created:?}");
    assert!(same_path(&created[0], &fixture.path("src/새 이름.txt")));
    assert!(!fixture.path("src/a.txt").exists());
}

#[test]
fn new_folder_uses_the_string_table_name_and_windows_numbers_a_collision() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::NewFolder,
        Vec::new(),
        Some(fixture.folder("dst")),
    );
    let name = text(StrKey::NewFolderName);
    let (first, _) = done(perform(&op).unwrap());
    let (second, _) = done(perform(&op).unwrap());
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert!(same_path(&first[0], &fixture.path(&format!("dst/{name}"))));
    assert!(
        same_path(&second[0], &fixture.path(&format!("dst/{name} (2)"))),
        "{second:?}"
    );
    assert!(fixture.path(&format!("dst/{name} (2)")).is_dir());
}

#[test]
fn missing_sources_targets_or_items_fail_before_starting() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let gone = fixture.item("src/b.txt");
    std::fs::remove_file(fixture.path("src/b.txt")).unwrap();
    let missing_source = request(FileOpKind::Copy, vec![gone], Some(fixture.folder("dst")));
    let error = perform(&missing_source).unwrap_err();
    assert!(is_not_started(&error), "{error:?}");

    let target = fixture.folder("dst");
    std::fs::remove_dir(fixture.path("dst")).unwrap();
    let missing_target = request(
        FileOpKind::Move,
        vec![fixture.item("src/a.txt")],
        Some(target),
    );
    let error = perform(&missing_target).unwrap_err();
    assert!(is_not_started(&error), "{error:?}");
    assert!(fixture.path("src/a.txt").exists(), "조작하지 않음");

    let no_items = request(FileOpKind::Copy, Vec::new(), Some(fixture.folder("src")));
    assert!(is_not_started(&perform(&no_items).unwrap_err()));
    let no_target = request(FileOpKind::NewFolder, Vec::new(), None);
    assert!(is_not_started(&perform(&no_target).unwrap_err()));
}

#[cfg(debug_assertions)]
#[test]
fn a_panicking_progress_sink_does_not_stop_the_operation() {
    use winder_shell::probe::{OpPanicSite, arm_op_panic, disarm_panic};

    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::Copy,
        vec![fixture.item("src/a.txt"), fixture.item("src/b.txt")],
        Some(fixture.folder("dst")),
    );
    arm_op_panic(OpPanicSite::ProgressSink);
    let outcome = perform(&op);
    let still_armed = disarm_panic();
    assert!(!still_armed, "진행 알림 안에서 패닉이 나야 함");
    let (created, aborted) = done(outcome.unwrap());
    assert!(!aborted, "조작은 끝까지 진행");
    assert_eq!(created.len(), 1, "패닉 난 보고 1건만 빠짐: {created:?}");
    assert!(fixture.path("dst/a.txt").exists());
    assert!(fixture.path("dst/b.txt").exists());
}

#[test]
fn operations_run_on_their_own_threads_and_leave_none_behind() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let op = request(
        FileOpKind::Copy,
        vec![fixture.item("src/a.txt")],
        Some(fixture.folder("dst")),
    );
    let events: Arc<(Mutex<Vec<TaskEvent>>, Condvar)> = Arc::default();
    let sink = {
        let events = Arc::clone(&events);
        Arc::new(move |event: TaskEvent| {
            events.0.lock().unwrap().push(event);
            events.1.notify_all();
        })
    };
    let handler: Arc<dyn TaskHandler> = Arc::new(|task: &TaskSpec, ctx: &TaskContext<'_>| {
        let TaskKind::FileOp(request) = &task.kind else {
            return TaskOutcome::Done;
        };
        run_with(None, request, ctx, RunOptions::TEST_NO_UNDO).unwrap_or_else(TaskOutcome::Failed)
    });
    let threads = FileOpThreads::new(handler, sink).unwrap();
    let spec = TaskSpec {
        key: TaskKey::Op(1),
        generation: 1,
        kind: TaskKind::FileOp(op),
        priority: winder_core::task::Priority::High,
    };
    threads.submit(spec);
    let start = Instant::now();
    let mut list = events.0.lock().unwrap();
    while list.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30), "결과 없음");
        list = events
            .1
            .wait_timeout(list, Duration::from_millis(50))
            .unwrap()
            .0;
    }
    let TaskEvent::Finished { outcome, .. } = list[0].clone() else {
        panic!("{:?}", list[0]);
    };
    drop(list);
    assert_eq!(done(outcome).0.len(), 1);
    while threads.running() > 0 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "조작 스레드가 남음"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fixture.path("dst/a.txt").exists());
}
