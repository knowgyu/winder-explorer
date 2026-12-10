//! 셸 프로세스 참조 시험 (O9, BR-O-37 · 38, LC-26).
//!
//! 이 시험 프로세스에 프로세스 참조를 실제로 등록하고 (`SHSetInstanceExplorer`), 셸 작업처럼
//! `SHGetInstanceExplorer` 로 참조를 잡았다 놓아 참조 수 · 콜백 · 전역 값을 확인한다. 프로세스 전역 등록이라
//! 시험 함수 1개로 둔다.

use std::sync::{Arc, Mutex};

use winder_shell::com::ComApartment;
use winder_shell::keepalive::{ProcessRef, shell_refs};
use windows::Win32::UI::Shell::SHGetInstanceExplorer;

#[test]
fn shell_references_are_counted_and_reported() {
    let _apartment = ComApartment::ole().unwrap();
    let seen: Arc<Mutex<Vec<u32>>> = Arc::default();
    let process = {
        let seen = Arc::clone(&seen);
        ProcessRef::register(Arc::new(move |n| seen.lock().unwrap().push(n))).unwrap()
    };
    assert_eq!(process.count(), 0, "등록 자체의 참조는 세지 않음");
    assert_eq!(shell_refs(), 0);

    // SAFETY: 인수 없음 (등록된 프로세스 참조를 AddRef 해 돌려줌).
    let first = unsafe { SHGetInstanceExplorer() }.unwrap();
    assert_eq!(process.count(), 1);
    assert_eq!(shell_refs(), 1);
    // 다른 스레드에서 잡고 놓아도 된다 (자유 스레드 객체).
    std::thread::spawn(|| {
        // SAFETY: 인수 없음.
        let second = unsafe { SHGetInstanceExplorer() }.unwrap();
        assert_eq!(shell_refs(), 2);
        drop(second);
    })
    .join()
    .unwrap();
    assert_eq!(process.count(), 1);
    drop(first);
    assert_eq!(process.count(), 0);
    assert_eq!(shell_refs(), 0);

    let history = seen.lock().unwrap().clone();
    assert_eq!(history.first(), Some(&0), "등록 직후 0 알림: {history:?}");
    assert_eq!(history.last(), Some(&0), "{history:?}");
    assert_eq!(history.iter().max(), Some(&2), "{history:?}");

    drop(process);
    // SAFETY: 인수 없음 (등록 해제 뒤 = 실패).
    assert!(unsafe { SHGetInstanceExplorer() }.is_err(), "등록 해제됨");
    let notified = seen.lock().unwrap().len();
    assert_eq!(notified, history.len(), "해제 뒤 알림 없음");
}
