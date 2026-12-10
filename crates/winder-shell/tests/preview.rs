//! 미리보기 호스트 · 정보 시험 (계획 Step C9, US-15 · US-28, AC-15-1 · AC-15-2 · AC-15-4, BR-C-34 · 36,
//! NFR-08, LC-39 · 41 · 46).
//!
//! - 처리기 조회 (`.txt` 는 있음, 모르는 확장자는 없음), 생성 = 프로세스 밖만 (프로세스 안 전용 클래스 = 실패)
//! - 미리보기 스레드: 명령 우편함 · 세대 전달, 처리기 없음 = `NoHandler`, `Unload` = `Unloaded`, 겹친 `Load` 는
//!   마지막 세대만 결과 보장, `Quit` 뒤 보내기 실패
//! - debug 오류 주입: `Panic` · `ComError` = `Failed`, `Hang` = [`cancel_call`] 로 풀려 `Failed`, 버린 스레드 = 결과 없음
//! - 미리보기 정보: 이름 · 크기 · 유형 · 수정 날짜 문구, 그림 파일 썸네일 (미리 곱한 BGRA, 장변 상한)
//! - 실제 처리기 표시는 창이 필요해 `#[ignore]` (계획 C25: `-- --ignored`)
//!
//! 오류 주입은 프로세스 전체 값이라 이 파일의 미리보기 스레드 시험은 차례로 실행한다 (`serial`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use winder_core::error::ErrorKind;
use winder_core::preview::{PreviewOutcome, PreviewSlot, THUMBNAIL_MAX_PX};
use winder_core::task::{ItemId, PaneId, TaskOutcome};
use winder_shell::com::ComApartment;
use winder_shell::preview::{
    PreviewCommand, PreviewReport, PreviewThread, cancel_call, create_handler, handler_clsid,
};
use winder_shell::preview_info::load_preview_info;
use winder_shell::shell_tasks::{ResolvedPath, resolve_path};
use winder_shell::task::{CancelToken, TaskContext};
use windows::Win32::Foundation::RECT;
use windows::core::GUID;

static NEXT: AtomicU32 = AtomicU32::new(0);
static SERIAL: Mutex<()> = Mutex::new(());

const WAIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(300);

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

/// 시험 폴더 (`%TEMP%\winder-test\preview-<pid>-<n>`, 끝나면 지움): `note.txt` · `data.winderzz` (처리기 없음) ·
/// `pic.bmp` (32 x 32 그림).
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir()
            .join("winder-test")
            .join(format!("preview-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("note.txt"), "winder preview test\r\n").unwrap();
        std::fs::write(dir.join("data.winderzz"), [1u8, 2, 3, 4]).unwrap();
        std::fs::write(dir.join("pic.bmp"), bmp(32, 32)).unwrap();
        Self(dir)
    }

    fn item(&self, relative: &str) -> ItemId {
        let cancel = CancelToken::new();
        let emit = |_: TaskOutcome| {};
        let ctx = TaskContext::new(&cancel, &emit);
        let path = self.0.join(relative).display().to_string();
        match resolve_path(&path, None, &ctx).unwrap() {
            ResolvedPath::File { item, .. } => item,
            ResolvedPath::Folder(location) => match location {
                winder_core::task::Location::Item { id, .. } => id,
                other => panic!("항목 아님: {other:?}"),
            },
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for _ in 0..40 {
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

/// 24bpp BMP (아래에서 위 행, 행 간격 4바이트 정렬).
fn bmp(width: u32, height: u32) -> Vec<u8> {
    let stride = (width * 3).div_ceil(4) * 4;
    let image = stride * height;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&(54 + image).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(width as i32).to_le_bytes());
    bytes.extend_from_slice(&(height as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in 0..height {
        for x in 0..width {
            bytes.extend_from_slice(&[(x * 8) as u8, (y * 8) as u8, 200]);
        }
        bytes.extend(std::iter::repeat_n(0, (stride - width * 3) as usize));
    }
    bytes
}

/// 결과를 채널로 받는 미리보기 스레드.
fn start() -> (PreviewThread, Receiver<PreviewReport>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let thread = PreviewThread::start(Arc::new(move |report: PreviewReport| {
        let _ = tx.lock().unwrap().send(report);
    }))
    .unwrap();
    (thread, rx)
}

fn load(item: &ItemId, generation: u64) -> PreviewCommand {
    PreviewCommand::Load {
        slot: PreviewSlot::ColumnPreview(PaneId(0)),
        item: item.clone(),
        parent: 0,
        rect: RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 200,
        },
        generation,
    }
}

#[test]
fn handlers_are_looked_up_by_extension() {
    let _apartment = ComApartment::sta().unwrap();
    assert!(handler_clsid(".txt").is_some(), "Windows 텍스트 미리보기");
    assert!(handler_clsid(".TXT").is_some(), "대소문자 무시");
    assert_eq!(handler_clsid(".winderzz"), None);
    assert_eq!(handler_clsid("txt"), None, "점 없는 확장자");
    assert_eq!(handler_clsid(""), None);
}

/// BR-C-36 (U4 NFR Q2-A): 생성은 프로세스 밖만. 프로세스 안에만 등록된 클래스 (대리 프로세스 AppID 없는 끌기
/// 도우미 `CLSID_DragDropHelper`) = 실패 (`NoHandler`).
#[test]
fn creation_is_out_of_process_only() {
    let _apartment = ComApartment::sta().unwrap();
    let drag_drop_helper = GUID::from_u128(0x4657278a_411b_11d2_839a_00c04fd918d0);
    let error = create_handler(&drag_drop_helper).unwrap_err();
    assert!(matches!(error.kind, ErrorKind::Shell(_)), "{error}");
    let missing = GUID::from_u128(0x5d1f3c1e_0000_4000_8000_000077696e64);
    assert!(create_handler(&missing).is_err());
}

/// 명령 우편함 · 세대: 처리기 없는 파일 = `NoHandler` (세대 그대로), `Unload` = `Unloaded` 1번, 대상 없는
/// `Unload` = 결과 없음.
#[test]
fn the_preview_thread_reports_per_generation() {
    let _serial = serial();
    let fixture = Fixture::new();
    let item = fixture.item("data.winderzz");
    let (thread, rx) = start();
    assert_ne!(thread.thread_id(), 0);
    thread.send(load(&item, 7)).unwrap();
    let report = rx.recv_timeout(WAIT).unwrap();
    assert_eq!(report.generation, 7);
    assert_eq!(report.item, item);
    assert_eq!(report.slot, PreviewSlot::ColumnPreview(PaneId(0)));
    assert_eq!(report.outcome, PreviewOutcome::NoHandler);
    thread.send(PreviewCommand::Unload).unwrap();
    let report = rx.recv_timeout(WAIT).unwrap();
    assert_eq!(
        (report.generation, report.outcome),
        (7, PreviewOutcome::Unloaded)
    );
    thread.send(PreviewCommand::Unload).unwrap();
    assert!(rx.recv_timeout(QUIET).is_err(), "대상 없는 Unload");
    assert_eq!(thread.slot_window(), 0, "처리기 없음 = 자리 창 안 만듦");
}

/// 겹쳐 보낸 `Load` 는 마지막 세대의 결과가 반드시 오고, 결과는 보낸 세대 중 하나뿐.
#[test]
fn overlapping_loads_end_with_the_last_generation() {
    let _serial = serial();
    let fixture = Fixture::new();
    let item = fixture.item("data.winderzz");
    let (thread, rx) = start();
    for generation in 10..15 {
        thread.send(load(&item, generation)).unwrap();
    }
    let mut seen = Vec::new();
    loop {
        let report = rx.recv_timeout(WAIT).unwrap();
        assert!((10..15).contains(&report.generation));
        seen.push(report.generation);
        if report.generation == 14 {
            break;
        }
    }
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
}

/// `Quit` 뒤 스레드가 끝나면 보내기 = 오류. 진행 중 호출이 없을 때 `cancel_call` = 성공 (할 일 없음).
#[test]
fn quit_ends_the_thread() {
    let _serial = serial();
    let _apartment = ComApartment::sta().unwrap();
    let (thread, _rx) = start();
    let id = thread.thread_id();
    assert!(cancel_call(id).is_ok(), "진행 중 호출 없음 = 성공");
    thread.send(PreviewCommand::Quit).unwrap();
    let ended = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        thread.send(PreviewCommand::Unload).is_err()
    });
    assert!(ended, "Quit 뒤 스레드 종료");
}

#[cfg(debug_assertions)]
mod faults {
    use super::*;
    use winder_shell::preview::PreviewFault;
    use winder_shell::probe::arm_preview_fault;

    /// 주입을 끝에 반드시 끈다.
    struct Armed;

    impl Armed {
        fn new(fault: PreviewFault) -> Self {
            arm_preview_fault(Some(fault));
            Self
        }
    }

    impl Drop for Armed {
        fn drop(&mut self) {
            arm_preview_fault(None);
        }
    }

    fn failed(report: &PreviewReport) -> bool {
        matches!(report.outcome, PreviewOutcome::Failed(_))
    }

    /// NFR-08 (AC-15-4): 패닉 · COM 오류 = `Failed`, 스레드는 계속 일한다.
    #[test]
    fn panics_and_com_errors_become_failed() {
        let _serial = serial();
        let fixture = Fixture::new();
        let item = fixture.item("data.winderzz");
        let (thread, rx) = start();
        {
            let _armed = Armed::new(PreviewFault::Panic);
            thread.send(load(&item, 1)).unwrap();
            let report = rx.recv_timeout(WAIT).unwrap();
            assert!(failed(&report) && report.generation == 1, "{report:?}");
        }
        {
            let _armed = Armed::new(PreviewFault::ComError);
            thread.send(load(&item, 2)).unwrap();
            let report = rx.recv_timeout(WAIT).unwrap();
            assert!(failed(&report) && report.generation == 2, "{report:?}");
        }
        thread.send(load(&item, 3)).unwrap();
        let report = rx.recv_timeout(WAIT).unwrap();
        assert_eq!(
            (report.generation, report.outcome),
            (3, PreviewOutcome::NoHandler)
        );
    }

    /// 멈춤 = 결과 없음 → `cancel_call` → `Failed`.
    #[test]
    fn a_hang_is_released_by_cancel_call() {
        let _serial = serial();
        let fixture = Fixture::new();
        let item = fixture.item("data.winderzz");
        let (thread, rx) = start();
        let _armed = Armed::new(PreviewFault::Hang);
        thread.send(load(&item, 4)).unwrap();
        assert!(rx.recv_timeout(QUIET).is_err(), "멈춤 동안 결과 없음");
        cancel_call(thread.thread_id()).unwrap();
        let report = rx.recv_timeout(WAIT).unwrap();
        assert!(failed(&report) && report.generation == 4, "{report:?}");
    }

    /// 버린 스레드는 풀려도 결과를 보내지 않는다 (LC-40).
    #[test]
    fn an_abandoned_thread_sends_nothing() {
        let _serial = serial();
        let fixture = Fixture::new();
        let item = fixture.item("data.winderzz");
        let (thread, rx) = start();
        let id = thread.thread_id();
        let _armed = Armed::new(PreviewFault::Hang);
        thread.send(load(&item, 5)).unwrap();
        assert!(rx.recv_timeout(QUIET).is_err());
        thread.abandon();
        cancel_call(id).unwrap();
        assert!(rx.recv_timeout(QUIET * 2).is_err(), "버린 뒤 결과 없음");
    }
}

/// 미리보기 정보 (BR-C-34): 이름 · 크기 · 유형 · 수정 날짜 문구, 썸네일 요청 0 = 없음.
#[test]
fn preview_info_has_the_four_values() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let item = fixture.item("note.txt");
    let cancel = CancelToken::new();
    let emit = |_: TaskOutcome| {};
    let ctx = TaskContext::new(&cancel, &emit);
    let info = load_preview_info(&item, 0, &ctx).unwrap();
    assert_eq!(info.item, item);
    assert!(info.name.starts_with("note"), "{}", info.name);
    assert_eq!(info.size, Some(21));
    assert!(info.size_text.is_some());
    assert!(info.type_text.is_some());
    assert!(info.modified.is_some());
    assert!(info.modified_text.is_some());
    assert!(info.thumbnail.is_none());

    // 폴더 = 크기 없음.
    let folder = load_preview_info(&fixture.item("sub"), 0, &ctx).unwrap();
    assert_eq!(folder.size, None);
    assert_eq!(folder.size_text, None);

    cancel.cancel();
    assert_eq!(
        load_preview_info(&item, 0, &ctx).unwrap_err().kind,
        ErrorKind::Cancelled
    );
}

/// 그림 파일 썸네일 (AC-15-2): 미리 곱한 BGRA (행 간격 = 폭 x 4), 장변 <= 요청 · 상한, 알파 >= 색.
#[test]
fn image_thumbnails_come_back_as_premultiplied_pixels() {
    let _apartment = ComApartment::sta().unwrap();
    let fixture = Fixture::new();
    let cancel = CancelToken::new();
    let emit = |_: TaskOutcome| {};
    let ctx = TaskContext::new(&cancel, &emit);
    let info = load_preview_info(&fixture.item("pic.bmp"), 64, &ctx).unwrap();
    let thumbnail = info.thumbnail.expect("그림 썸네일");
    assert!(thumbnail.width > 0 && thumbnail.height > 0);
    assert!(thumbnail.width.max(thumbnail.height) <= 64.min(THUMBNAIL_MAX_PX));
    assert_eq!(
        thumbnail.bgra.len(),
        (thumbnail.width * thumbnail.height * 4) as usize
    );
    assert!(
        thumbnail
            .bgra
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3])
    );
    // 썸네일 처리기가 없는 파일 = 없음 (오류 아님).
    let none = load_preview_info(&fixture.item("data.winderzz"), 64, &ctx).unwrap();
    assert!(none.thumbnail.is_none());
}

/// 실제 처리기 표시 (`.txt`, Windows 미리보기 대리 프로세스): 창이 필요하다 (계획 C25, `-- --ignored`).
#[test]
#[ignore = "실제 미리보기 처리기 · 창 (계획 C25 수동 실행)"]
fn a_text_file_is_shown_by_the_out_of_process_handler() {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    let _serial = serial();
    let fixture = Fixture::new();
    // SAFETY: 시스템 클래스 STATIC 의 숨긴 최상위 창 (이 시험 스레드 소유, 끝에 파괴).
    let parent = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            400,
            400,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let (thread, rx) = start();
    thread
        .send(PreviewCommand::Load {
            slot: PreviewSlot::SidePanel,
            item: fixture.item("note.txt"),
            parent: parent.0 as isize,
            rect: RECT {
                left: 0,
                top: 0,
                right: 300,
                bottom: 300,
            },
            generation: 1,
        })
        .unwrap();
    let mut shown = None;
    for _ in 0..200 {
        winder_shell::sync::pump_messages();
        if let Ok(report) = rx.recv_timeout(Duration::from_millis(50)) {
            shown = Some(report);
            break;
        }
    }
    let report = shown.expect("결과");
    assert_eq!(report.outcome, PreviewOutcome::Shown, "{report:?}");
    assert_ne!(thread.slot_window(), 0);
    thread.send(PreviewCommand::Unload).unwrap();
    let mut unloaded = false;
    for _ in 0..200 {
        winder_shell::sync::pump_messages();
        if let Ok(report) = rx.recv_timeout(Duration::from_millis(50)) {
            unloaded = report.outcome == PreviewOutcome::Unloaded;
            break;
        }
    }
    assert!(unloaded);
    drop(thread);
    // SAFETY: 이 시험 스레드가 만든 창.
    let _ = unsafe { DestroyWindow(parent) };
}
