//! 셸 데이터 객체 시험 (O9, US-04, AC-04-4, BR-O-08 · 09, LC-27) + U4 K-18 (계획 C9: 다른 폴더 항목 =
//! 형식 있는 객체, 형식 확인 = `S_OK` 비교, 여러 스레드 동시 생성 20회).
//!
//! 시스템 클립보드는 쓰지 않는다 (계획 7절 결정 3): 데이터 객체를 만들어 형식 (셸 항목 목록 · 파일 경로 목록)
//! 과 "Preferred DropEffect" 값만 확인한다. 실제 클립보드 왕복 (`set_clipboard` → 형식 조회 → 확정) 은
//! `#[ignore]` (사용자 클립보드 내용이 바뀜, O24 에서 알린 뒤 1회: `-- --ignored`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use winder_core::error::ErrorKind;
use winder_core::fileop::{ClipIntent, DropEffect};
use winder_core::task::{ItemId, TaskOutcome};
use winder_shell::clipboard::{create_data_object, has_file_formats, preferred_effect};
use winder_shell::com::ComApartment;
use winder_shell::shell_tasks::{ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};
use windows::Win32::Foundation::S_OK;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::CF_HDROP;
use windows::core::w;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// 셸 데이터 객체를 만드는 시험은 차례로 실행한다: 여러 스레드가 동시에 만들면 가끔 형식이 빈 객체가 나온다
/// (`QueryGetData` = `S_FALSE`, `GetData` = `DV_E_FORMATETC`, 2026-12-08 병렬 실행 20회 중 4회). 앱은 UI 스레드
/// 1개에서만 만든다.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

/// 시험 폴더 (`%TEMP%\winder-test\clip-<pid>-<n>`, 끝나면 지움): `a.txt` · `b.txt` · `sub\c.txt`.
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("clip-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["a.txt", "b.txt", "sub/c.txt"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        Self(dir)
    }

    fn item(&self, relative: &str) -> ItemId {
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        let path = self.0.join(relative).display().to_string();
        match resolve_path(&path, None, &ctx).unwrap() {
            ResolvedPath::File { item, .. } => item,
            other => panic!("파일이 아님: {other:?}"),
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

fn has_format(data: &IDataObject, format: u16) -> bool {
    let etc = FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: 지역 형식 구조체, 존재만 묻는다. `S_FALSE` (형식 없음) 도 성공 코드라 `S_OK` 와 비교한다 (K-18).
    let hr = unsafe { data.QueryGetData(&etc) };
    hr == S_OK
}

fn shell_id_list() -> u16 {
    // SAFETY: 정적 NUL 종료 문자열.
    u16::try_from(unsafe { RegisterClipboardFormatW(w!("Shell IDList Array")) }).unwrap()
}

#[test]
fn the_data_object_has_the_shell_list_and_file_drop_formats() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let items = vec![fixture.item("a.txt"), fixture.item("b.txt")];
    let data = create_data_object(&items, None).unwrap();
    assert!(has_format(&data, shell_id_list()), "셸 항목 목록");
    assert!(has_format(&data, CF_HDROP.0), "파일 경로 목록");
    assert!(has_file_formats(&data));
    assert_eq!(
        preferred_effect(&data).unwrap(),
        None,
        "드래그용 = 효과 없음"
    );

    // 다른 폴더의 항목이 섞여도 만들어진다.
    let mixed = vec![fixture.item("a.txt"), fixture.item("sub/c.txt")];
    let data = create_data_object(&mixed, Some(ClipIntent::Copy)).unwrap();
    assert!(has_format(&data, shell_id_list()));
    assert!(has_file_formats(&data));
}

/// K-18 (U3 verification-report, 계획 C7 · C9): 다른 폴더 항목 2개의 데이터 객체 = 셸 항목 목록 · 파일 경로
/// 목록 형식이 `S_OK`, 항목 순서 그대로 돌려받음.
#[test]
fn items_from_different_folders_make_a_data_object_with_formats() {
    use winder_shell::clipboard::file_system_items;
    use winder_shell::pidl::Pidl;

    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let items = vec![fixture.item("sub/c.txt"), fixture.item("a.txt")];
    let data = create_data_object(&items, Some(ClipIntent::Cut)).unwrap();
    assert!(has_format(&data, shell_id_list()), "셸 항목 목록 S_OK");
    assert!(has_format(&data, CF_HDROP.0), "파일 경로 목록 S_OK");
    assert!(has_file_formats(&data));
    assert_eq!(preferred_effect(&data).unwrap(), Some(DropEffect::Move));
    let path = |id: &ItemId| Pidl::from_item_id(id).unwrap().file_system_path();
    let found = file_system_items(&data).expect("파일 시스템 항목");
    assert_eq!(
        found.iter().map(path).collect::<Vec<_>>(),
        items.iter().map(path).collect::<Vec<_>>()
    );
}

/// K-18: 여러 스레드가 동시에 만들어도 (같은 폴더 · 다른 폴더, 20회) 모두 형식이 있다. 시험 자체는 다른
/// 데이터 객체 시험과 차례로 실행한다 (`serial`).
#[test]
fn concurrent_creation_always_has_formats() {
    let _serial = serial();
    let fixture = Fixture::new();
    let same = vec![fixture.item("a.txt"), fixture.item("b.txt")];
    let mixed = vec![fixture.item("a.txt"), fixture.item("sub/c.txt")];
    let shell_list = shell_id_list();
    let failures: usize = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..20)
            .map(|i| {
                let items = if i % 2 == 0 { &same } else { &mixed };
                scope.spawn(move || {
                    let _apartment = ComApartment::ole().unwrap();
                    let data = create_data_object(items, Some(ClipIntent::Copy)).unwrap();
                    usize::from(!(has_format(&data, shell_list) && has_format(&data, CF_HDROP.0)))
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert_eq!(failures, 0, "형식 없는 객체 수 / 20");
}

#[test]
fn copy_and_cut_set_the_preferred_drop_effect() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let items = vec![fixture.item("a.txt")];
    let copy = create_data_object(&items, Some(ClipIntent::Copy)).unwrap();
    assert_eq!(preferred_effect(&copy).unwrap(), Some(DropEffect::Copy));
    let cut = create_data_object(&items, Some(ClipIntent::Cut)).unwrap();
    assert_eq!(preferred_effect(&cut).unwrap(), Some(DropEffect::Move));
}

#[test]
fn no_items_or_a_bad_item_id_is_rejected() {
    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let error = create_data_object(&[], Some(ClipIntent::Copy)).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
    let error = create_data_object(&[ItemId::new(vec![9, 9, 9])], None).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Unsupported);
}

/// 결함 D-2: 드롭 데이터 객체의 항목 = 셸 항목 목록의 파일 시스템 항목 (데이터 객체 순서).
#[test]
fn a_data_object_gives_back_its_file_system_items() {
    use winder_shell::clipboard::file_system_items;
    use winder_shell::pidl::Pidl;

    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    let path = |id: &ItemId| Pidl::from_item_id(id).unwrap().file_system_path();
    for names in [vec!["a.txt"], vec!["b.txt", "a.txt"]] {
        let items: Vec<ItemId> = names.iter().map(|n| fixture.item(n)).collect();
        let data = create_data_object(&items, None).unwrap();
        let found = file_system_items(&data).expect("파일 시스템 항목");
        assert_eq!(
            found.iter().map(path).collect::<Vec<_>>(),
            items.iter().map(path).collect::<Vec<_>>(),
            "{names:?}"
        );
    }
}

/// 실제 클립보드 왕복 (사용자 클립보드 내용이 바뀜): 복사 → 파일 형식 있음 → 확정.
#[test]
#[ignore = "시스템 클립보드를 바꾼다 (수동: -- --ignored, 계획 O24)"]
fn clipboard_round_trip() {
    use winder_shell::clipboard::{clipboard_state, flush_clipboard, set_clipboard};

    let _serial = serial();
    let _apartment = ComApartment::ole().unwrap();
    let fixture = Fixture::new();
    set_clipboard(&[fixture.item("a.txt")], ClipIntent::Copy).unwrap();
    assert!(clipboard_state().has_files);
    flush_clipboard().unwrap();
    assert!(clipboard_state().has_files, "확정 뒤에도 남음");
}
