//! Winder 화면 드롭 대상 시험 (O9, US-09, AC-09-2 · 09-3, BR-O-31 · 32, LC-28, NFR-08).
//!
//! 드롭 대상 COM 객체를 창에 등록하지 않고 직접 불러 (OLE 드래그 루프 대신) 판별 함수 → 위임을 확인한다.
//! 시험 폴더 (`%TEMP%\winder-test\drop-<pid>`, 끝나면 지움) 의 파일 데이터 객체를 쓴다. 놓기 (`Drop`) 는 판별기가
//! Winder 조작으로 받는 경우만 보낸다 (결함 D-2: 셸 드롭 처리에는 떠남만, 실제 이동 · 복사 없음).
//!
//! - 제외 위치 (`Blocked`) · 대상 없음 = 효과 없음, 셸 드롭 처리 얻기 0건
//! - 허용 폴더 = 셸 드롭 처리 1회 얻어 위임 (효과 = Windows), 같은 자리 이동 = 다시 얻지 않음
//! - 떠남 = 판별기에 끝 알림, 들어옴 패닉 주입 (debug) = 그 들어옴만 효과 없음, 다음 드래그 정상
//! - 놓기 (D-2) = Windows 가 정한 효과 (Ctrl = 복사, Shift = 이동) 와 항목을 판별기에 넘기고 바로 돌아감, 이동은
//!   원본에 효과 없음

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use winder_core::fileop::{DropEffect, DropSite};
use winder_core::task::{ItemId, Location, TaskOutcome};
use winder_shell::clipboard::create_data_object;
use winder_shell::com::ComApartment;
use winder_shell::dragdrop::{DropDecision, DropResolver, drop_target, shell_target_lookups};
use winder_shell::pidl::Pidl;
use winder_shell::shell_tasks::{ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};
use windows::Win32::Foundation::{POINT, POINTL};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget,
};
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS,
};

/// 시험끼리 셸 드롭 처리 얻기 횟수 (프로세스 전역) 가 섞이지 않게 차례로 실행한다.
static SERIAL: Mutex<()> = Mutex::new(());

/// 고정 판별 + 끝 알림 기록 (+ 놓기를 Winder 조작으로 받을지, 받은 놓기).
struct Fixed {
    decision: Mutex<DropDecision>,
    finished: Mutex<Vec<Option<DropEffect>>>,
    accept: bool,
    submitted: Mutex<Vec<(ItemId, Vec<ItemId>, DropEffect)>>,
}

impl Fixed {
    fn new(decision: DropDecision) -> Arc<Self> {
        Self::with(decision, false)
    }

    fn with(decision: DropDecision, accept: bool) -> Arc<Self> {
        Arc::new(Self {
            decision: Mutex::new(decision),
            finished: Mutex::new(Vec::new()),
            accept,
            submitted: Mutex::new(Vec::new()),
        })
    }
}

impl DropResolver for Fixed {
    fn resolve(&self, _point: POINT) -> DropDecision {
        self.decision.lock().unwrap().clone()
    }

    fn finished(&self, dropped: Option<DropEffect>) {
        self.finished.lock().unwrap().push(dropped);
    }

    fn submit_drop(&self, folder: &ItemId, items: Vec<ItemId>, effect: DropEffect) -> bool {
        if self.accept {
            let mut submitted = self.submitted.lock().unwrap();
            submitted.push((folder.clone(), items, effect));
        }
        self.accept
    }
}

/// 시험 폴더: `a.txt` · `dst\`.
struct Fixture(PathBuf);

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("drop-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dst")).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        Self(dir)
    }

    fn resolve(&self, relative: &str) -> ResolvedPath {
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        resolve_path(&self.0.join(relative).display().to_string(), None, &ctx).unwrap()
    }

    fn data(&self) -> IDataObject {
        let ResolvedPath::File { item, .. } = self.resolve("a.txt") else {
            panic!("파일 아님");
        };
        create_data_object(&[item], None).unwrap()
    }

    fn folder(&self) -> ItemId {
        match self.resolve("dst") {
            ResolvedPath::Folder(Location::Item { id, .. }) => id,
            other => panic!("{other:?}"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
}

const ALL: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);

fn enter(target: &IDropTarget, data: &IDataObject) -> (windows::core::Result<()>, DROPEFFECT) {
    let mut effect = ALL;
    // SAFETY: 살아 있는 드롭 대상 · 데이터 객체, 효과 변수는 지역.
    let result = unsafe { target.DragEnter(data, MK_LBUTTON, POINTL { x: 5, y: 5 }, &mut effect) };
    (result, effect)
}

fn over(target: &IDropTarget) -> DROPEFFECT {
    let mut effect = ALL;
    // SAFETY: 살아 있는 드롭 대상, 효과 변수는 지역.
    unsafe { target.DragOver(MK_LBUTTON, POINTL { x: 6, y: 6 }, &mut effect) }.unwrap();
    effect
}

fn leave(target: &IDropTarget) {
    // SAFETY: 살아 있는 드롭 대상.
    unsafe { target.DragLeave() }.unwrap();
}

#[test]
fn blocked_or_empty_places_show_no_effect_without_shell_calls() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new("blocked");
    let data = fixture.data();
    for decision in [DropDecision::Blocked, DropDecision::Nothing] {
        let resolver = Fixed::new(decision.clone());
        let target = drop_target(None, resolver.clone());
        let before = shell_target_lookups();
        let (result, effect) = enter(&target, &data);
        result.unwrap();
        assert_eq!(effect, DROPEFFECT_NONE, "{decision:?}");
        assert_eq!(over(&target), DROPEFFECT_NONE, "{decision:?}");
        leave(&target);
        assert_eq!(shell_target_lookups(), before, "셸 호출 0건: {decision:?}");
        assert_eq!(*resolver.finished.lock().unwrap(), vec![None]);
    }
}

#[test]
fn an_allowed_folder_delegates_to_its_shell_drop_target_once() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new("allowed");
    let data = fixture.data();
    let folder = fixture.folder();
    let resolver = Fixed::new(DropDecision::Folder {
        site: DropSite::Crumb(folder.clone()),
        folder,
    });
    let target = drop_target(None, resolver.clone());
    let before = shell_target_lookups();
    let (result, effect) = enter(&target, &data);
    result.unwrap();
    assert_ne!(effect, DROPEFFECT_NONE, "셸 드롭 처리가 효과를 정함");
    assert_ne!(over(&target), DROPEFFECT_NONE);
    assert_eq!(shell_target_lookups(), before + 1, "같은 자리 = 1회만 얻음");
    // 제외 위치로 옮기면 효과 없음 (셸 드롭 처리는 떠남을 받고 놓임).
    *resolver.decision.lock().unwrap() = DropDecision::Blocked;
    assert_eq!(over(&target), DROPEFFECT_NONE);
    leave(&target);
    assert_eq!(shell_target_lookups(), before + 1);
    assert_eq!(*resolver.finished.lock().unwrap(), vec![None]);
    assert!(fixture.0.join("a.txt").exists(), "놓기 없음 = 파일 그대로");
}

/// 드래그 1회: 들어옴 · 이동 (`keys` + 왼쪽 단추) 뒤 놓기 (단추를 뗀 `keys`). 반환 = (놓기 결과 효과).
fn drag_and_drop(target: &IDropTarget, data: &IDataObject, keys: MODIFIERKEYS_FLAGS) -> DROPEFFECT {
    let held = MK_LBUTTON | keys;
    let mut effect = ALL;
    let pt = POINTL { x: 5, y: 5 };
    // SAFETY: 살아 있는 드롭 대상 · 데이터 객체, 효과 변수는 지역.
    unsafe { target.DragEnter(data, held, pt, &mut effect) }.unwrap();
    effect = ALL;
    // SAFETY: 위와 같음.
    unsafe { target.DragOver(held, pt, &mut effect) }.unwrap();
    effect = ALL;
    // SAFETY: 위와 같음.
    unsafe { target.Drop(data, keys, pt, &mut effect) }.unwrap();
    effect
}

/// D-2: Ctrl 드래그 놓기 = 판별기에 (대상 폴더, 항목, 복사) 를 넘기고 바로 돌아감. 셸은 복사하지 않음 (Winder
/// 조작이 할 일), 원본에는 복사 효과.
#[test]
fn a_copy_drop_is_handed_to_winder_and_returns_at_once() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new("copy");
    let data = fixture.data();
    let folder = fixture.folder();
    let resolver = Fixed::with(
        DropDecision::Folder {
            site: DropSite::Crumb(folder.clone()),
            folder: folder.clone(),
        },
        true,
    );
    let target = drop_target(None, resolver.clone());
    let effect = drag_and_drop(&target, &data, MK_CONTROL);
    assert_eq!(effect, DROPEFFECT_COPY);
    let submitted = resolver.submitted.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    let (to, items, kind) = &submitted[0];
    assert_eq!(*to, folder);
    assert_eq!(*kind, DropEffect::Copy);
    let paths: Vec<Option<String>> = items
        .iter()
        .map(|id| Pidl::from_item_id(id).unwrap().file_system_path())
        .collect();
    // TEMP may be an 8.3 short path (CI runner: RUNNER~1) while the shell reports the long path.
    let expected = std::fs::canonicalize(fixture.0.join("a.txt")).unwrap();
    assert_eq!(paths.len(), 1);
    assert!(
        paths[0]
            .as_deref()
            .is_some_and(|p| std::fs::canonicalize(p).is_ok_and(|p| p == expected)),
        "{paths:?}"
    );
    assert!(
        !fixture.0.join("dst").join("a.txt").exists(),
        "셸이 복사하지 않음"
    );
    assert_eq!(
        *resolver.finished.lock().unwrap(),
        vec![Some(DropEffect::Copy)]
    );
}

/// D-2: Shift 드래그 놓기 = 이동으로 넘기고, 원본에는 "효과 없음" (원본이 지우지 않게, 이동은 Winder 조작).
#[test]
fn a_move_drop_is_handed_to_winder_and_the_source_keeps_its_files() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new("move");
    let data = fixture.data();
    let folder = fixture.folder();
    let resolver = Fixed::with(
        DropDecision::Folder {
            site: DropSite::Crumb(folder.clone()),
            folder,
        },
        true,
    );
    let target = drop_target(None, resolver.clone());
    let effect = drag_and_drop(&target, &data, MK_SHIFT);
    assert_eq!(effect, DROPEFFECT_NONE);
    let submitted = resolver.submitted.lock().unwrap();
    assert_eq!(submitted.len(), 1);
    assert_eq!(submitted[0].2, DropEffect::Move);
    assert!(fixture.0.join("a.txt").exists(), "원본 그대로");
    assert!(!fixture.0.join("dst").join("a.txt").exists());
}

#[cfg(debug_assertions)]
#[test]
fn a_panic_in_drag_enter_only_fails_that_drag() {
    use winder_shell::probe::{OpPanicSite, arm_op_panic, disarm_panic};

    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new("panic");
    let data = fixture.data();
    let folder = fixture.folder();
    let resolver = Fixed::new(DropDecision::Folder {
        site: DropSite::Crumb(folder.clone()),
        folder,
    });
    let target = drop_target(None, resolver);
    arm_op_panic(OpPanicSite::DropTarget);
    let (result, effect) = enter(&target, &data);
    assert!(!disarm_panic(), "들어옴 안에서 패닉이 나야 함");
    assert!(result.is_err(), "패닉 = E_FAIL");
    assert_eq!(effect, DROPEFFECT_NONE);
    leave(&target);
    let (result, effect) = enter(&target, &data);
    result.unwrap();
    assert_ne!(effect, DROPEFFECT_NONE, "다음 드래그는 정상");
    leave(&target);
}
