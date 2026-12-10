//! 오류 경계 시험 (M14, AC-31-1 · AC-31-2, BR-F-10 ~ BR-F-16, NFR-08).
//!
//! - 실제 COM 오류 (등록되지 않은 클래스) → `ErrorKind::Shell(hr)`
//! - 경계 안 패닉 → `ErrorKind::Panic` (패닉 위치), 프로세스 유지, Error 로그 정확히 1줄
//! - 앱이 구현한 COM 콜백 (`#[implement]`) 안 패닉 → COM 호출자는 `E_FAIL` 을 받고 프로세스 유지
//! - 취소는 로그를 남기지 않음 (BR-F-16), 그 밖 오류는 Warn 1줄
//! - COM 아파트 RAII (중첩 STA, MTA 로 초기화된 스레드 = 오류)

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use winder_core::error::{AppError, ErrorKind};
use winder_shell::boundary::{
    ShellResultExt, catch_panic, guard, guard_callback, guard_callback_hr, install_panic_hook,
};
use winder_shell::com::ComApartment;
use winder_shell::log::{self, LogConfig};
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, RPC_E_CHANGED_MODE, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{IExplorerBrowserEvents, IExplorerBrowserEvents_Impl, IShellView};
use windows::core::{GUID, IUnknown, Ref, implement};

/// 어디에도 등록되지 않은 CLSID (시험 전용 임의 값).
const UNREGISTERED: GUID = GUID::from_u128(0x6f1a_2b3c_4d5e_4f60_8a9b_0c1d_2e3f_4a5b);

#[test]
fn a_real_com_error_becomes_a_shell_error() {
    let _apartment = ComApartment::sta().unwrap();
    let result = guard("등록 안 된 클래스", || {
        // SAFETY: 임의 CLSID 로 생성 시도 (실패가 기대값), 외부 집계 없음.
        unsafe { CoCreateInstance::<_, IUnknown>(&UNREGISTERED, None, CLSCTX_INPROC_SERVER) }
            .or_shell("시험 COM 생성")
    });
    let error = result.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Shell(0x8004_0154_u32 as i32)); // REGDB_E_CLASSNOTREG
    assert!(
        error.context.starts_with("시험 COM 생성"),
        "{}",
        error.context
    );
    assert!(error.site.file.ends_with("boundary.rs"), "{}", error.site);
}

#[test]
fn a_panic_inside_guard_fails_only_that_call() {
    let result: Result<u32, AppError> = guard("패닉 시험", || panic!("guard-panic-marker"));
    let error = result.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Panic);
    assert!(error.context.contains("guard-panic-marker"));
    assert!(error.site.file.ends_with("boundary.rs"), "{}", error.site);
    // 같은 스레드에서 다음 호출은 정상.
    assert_eq!(guard("다음 호출", || Ok(7)), Ok(7));
    assert_eq!(catch_panic("값", || 3), Ok(3));
}

/// 기본 보기 이벤트 수신기 (시험용): 탐색 완료 콜백이 패닉한다.
#[implement(IExplorerBrowserEvents)]
struct PanickingEvents {
    calls: AtomicU32,
}

impl IExplorerBrowserEvents_Impl for PanickingEvents_Impl {
    fn OnNavigationPending(&self, _pidl: *const ITEMIDLIST) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnViewCreated(&self, _view: Ref<IShellView>) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn OnNavigationComplete(&self, _pidl: *const ITEMIDLIST) -> windows::core::Result<()> {
        guard_callback("OnNavigationComplete", || {
            self.calls.fetch_add(1, Ordering::SeqCst);
            panic!("callback-panic-marker");
        })
    }

    fn OnNavigationFailed(&self, _pidl: *const ITEMIDLIST) -> windows::core::Result<()> {
        guard_callback("OnNavigationFailed", || Ok(()))
    }
}

#[test]
fn a_panic_inside_a_com_callback_returns_e_fail_to_the_caller() {
    let events: IExplorerBrowserEvents = PanickingEvents {
        calls: AtomicU32::new(0),
    }
    .into();
    // COM 인터페이스 (vtable) 를 거쳐 부른다: 패닉이 extern "system" 경계를 넘으면 프로세스가 끝난다.
    for _ in 0..2 {
        // SAFETY: 살아 있는 인터페이스, PIDL 은 쓰지 않는 null.
        let result = unsafe { events.OnNavigationComplete(std::ptr::null()) };
        assert_eq!(result.unwrap_err().code(), E_FAIL);
    }
    // SAFETY: 위와 같음.
    assert!(unsafe { events.OnNavigationFailed(std::ptr::null()) }.is_ok());
    // SAFETY: 위와 같음 (패닉 아닌 오류는 그대로 전달).
    let not_impl = unsafe { events.OnViewCreated(None) };
    assert_eq!(not_impl.unwrap_err().code(), E_NOTIMPL);
    assert_eq!(guard_callback_hr("hr", || panic!("hr-panic")), E_FAIL);
    assert_eq!(guard_callback_hr("hr", || S_OK), S_OK);
}

#[test]
fn com_apartment_balances_nested_init_and_rejects_a_changed_mode() {
    std::thread::spawn(|| {
        let outer = ComApartment::sta().unwrap();
        let inner = ComApartment::sta().unwrap(); // S_FALSE: 이미 STA, 짝 맞춰 해제
        drop(inner);
        drop(outer);
        let ole = ComApartment::ole().unwrap();
        drop(ole);
    })
    .join()
    .unwrap();
    std::thread::spawn(|| {
        // SAFETY: 이 스레드를 MTA 로 먼저 초기화 (아래에서 짝 맞춰 해제).
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(hr.is_ok());
        let error = ComApartment::sta().unwrap_err();
        assert_eq!(error.kind, ErrorKind::Shell(RPC_E_CHANGED_MODE.0));
        // SAFETY: 위 CoInitializeEx 성공 1회에 대한 해제.
        unsafe { CoUninitialize() };
    })
    .join()
    .unwrap();
}

/// 시험 로그 폴더 (프로세스별) 와 끝난 뒤 정리.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

fn lines_with(path: &Path, marker: &str) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains(marker))
        .map(str::to_owned)
        .collect()
}

/// 전역 Logger 를 쓰는 시험은 이것 하나 (다른 시험의 로그는 표식으로 거른다).
#[test]
fn one_caught_panic_is_one_error_line_and_cancel_is_not_logged() {
    let dir = TempDir(std::env::temp_dir().join(format!("winder-boundary-{}", std::process::id())));
    let mut config = LogConfig::new(Some(dir.0.clone()));
    config.release = false;
    config.rotate_mutex = format!(r"Local\Winder.Test.LogRotate.{}", std::process::id());
    let logger = log::init(config);
    let path = logger.path().unwrap().to_path_buf();
    install_panic_hook();
    install_panic_hook(); // 두 번 불러도 1번만 설치

    let line = line!() + 1;
    let panicked: Result<(), AppError> = guard("표식 경계", || panic!("panic-line-marker-1"));
    assert_eq!(panicked.unwrap_err().kind, ErrorKind::Panic);
    let cancelled: Result<(), AppError> = guard("취소 경계", || {
        Err(AppError::new(ErrorKind::Cancelled, "cancel-marker-2"))
    });
    assert!(cancelled.unwrap_err().is_cancelled());
    let failed: Result<(), AppError> = guard("실패 경계", || Err(AppError::io("io-marker-3")));
    assert_eq!(failed.unwrap_err().kind, ErrorKind::Io);

    let panic_lines = lines_with(&path, "panic-line-marker-1");
    assert_eq!(panic_lines.len(), 1, "{panic_lines:?}");
    assert!(panic_lines[0].contains(" ERROR "), "{}", panic_lines[0]);
    assert!(panic_lines[0].contains("표식 경계"), "{}", panic_lines[0]);
    assert!(
        panic_lines[0].contains(&format!("boundary.rs:{line}]")),
        "{} (line {line})",
        panic_lines[0]
    );
    assert!(lines_with(&path, "cancel-marker-2").is_empty());
    let warn_lines = lines_with(&path, "io-marker-3");
    assert_eq!(warn_lines.len(), 1, "{warn_lines:?}");
    assert!(warn_lines[0].contains(" WARN "), "{}", warn_lines[0]);
}
