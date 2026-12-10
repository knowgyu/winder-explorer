//! 진입점 · 검증 보조 (winder-app 이 쓰는 창 계층 도구, Step M20 · M21).
//!
//! - [`show_alert`]: 시작 실패 · 지원하지 않는 OS 안내창 (BR-F-04 · 05)
//! - [`UiSnapshot`] ([`crate::UiHandle::snapshot`]): 검증 실행기 (작업 스레드) 가 UI 상태를 읽는 요약. UI
//!   스레드가 화면 반영 뒤 (상태) 와 메시지 1건 처리 뒤 (처리 시간 감시 값) 갱신한다
//! - [`arm_callback_panic`] (debug): 다음 기본 보기 이동 완료 콜백 안에서 의도적 패닉 1회 (TV-03, NFR-08)
//! - [`fire_callback_panic`] (debug): 화면 계층 COM 콜백 · 알림 경계 안의 주입 지점 (U2 N25, NFR-08). 거는 쪽은
//!   `winder_shell::probe::arm_panic` (검증 실행기), 지점 목록은 `winder_shell::probe::PanicSite`
//! - [`arm_fault`] · [`fire_fault`] (debug): U3 화면 계층 오류 경계 안 주입 지점 ([`OpsFault`]: 클립보드 변경
//!   알림 · Winder 화면 메뉴, 계획 Step O20, NFR-08). 셸 쪽 U3 지점 (진행 알림 · 드롭 대상) 은
//!   `winder_shell::probe::OpPanicSite`. 거는 쪽 = 검증 실행기 (`winder_ui::ops_measure::arm_fault`)
//! - U4 (계획 Step C19): [`UiSnapshot::column_view`] = 활성 pane 칼럼뷰 열 · 미리보기 단계 요약 (TV-03 · 05 · 07
//!   이 실제 칼럼뷰를 대상으로 기다림, `column_measure::fill_snapshot` 이 채움). 미리보기 오류 주입 (LC-46) 의 거는
//!   쪽은 셸 `winder_shell::probe::arm_preview_fault` (주입 지점 = 미리보기 스레드, 화면 계층 지점 없음)

#[cfg(debug_assertions)]
use std::sync::atomic::{AtomicU8, Ordering};

#[cfg(debug_assertions)]
use winder_shell::probe::{PANIC_MARKER, PanicSite};

use winder_core::recycle::RecycledRecord;
use winder_core::task::{Location, PaneId};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::{HSTRING, w};

use super::app::column_measure::ColumnSnapshot;
#[cfg(debug_assertions)]
use super::app::ops_measure::OpsFault;
use crate::watchdog::WatchdogStats;

/// UI 상태 요약 (활성 pane 기준). 값은 마지막 화면 반영 시점의 것.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UiSnapshot {
    /// 주 창 핸들 값 (응답 확인 · DWM 속성 조회용, 0 = 없음).
    pub hwnd: isize,
    /// 갱신 횟수 (화면 반영마다 +1).
    pub updates: u64,
    /// 활성 pane.
    pub pane: Option<PaneId>,
    /// 마지막으로 이동을 마친 위치.
    pub location: Option<Location>,
    /// 기본 보기 이동 진행 중 (BR-F-83).
    pub navigating: bool,
    /// 경로 해석 진행 중 (입력 문자열, 대기 표시 중인지, BR-F-82).
    pub resolving: Option<(String, bool)>,
    /// 되돌릴 수 있는 마지막 휴지통 삭제 (BR-F-50).
    pub recycle_last: Option<RecycledRecord>,
    /// 휴지통 삭제 · 복원 진행 중.
    pub recycle_busy: bool,
    /// 배너 문구 (표시 순서).
    pub notices: Vec<String>,
    /// 메시지 처리 시간 감시 누적 값 (LC-06, NFR-03).
    pub watchdog: WatchdogStats,
    /// debug 시험용 팔레트 사용 중 (TV-05).
    pub test_palette: bool,
    /// 교체돼 이전 이동 (응답 없는 경로 등) 이 끝나기를 기다리는 기본 보기 수 (BR-F-83, TV-07).
    pub retired_browsers: usize,
    /// pane 대기 표시 띠가 보임 (이동 · 경로 해석이 300ms 넘게 이어짐, BR-F-35 · 83).
    pub wait_strip: bool,
    /// 기본 보기 폴더 보기 열거 끝 (`EnumDone`) 수 (U2 LC-20, 시작부터 누적).
    pub enum_done: u64,
    /// 마지막 `EnumDone` 시각.
    pub enum_done_at: Option<std::time::Instant>,
    /// 지금 기본 보기에 건 이름 필터 (U2 BR-N-28).
    pub view_filter: String,
    /// 폴더 트리가 위치를 따라가는 중 (노드 펼침 대기, U2 BR-N-42).
    pub tree_following: bool,
    /// 진행 중 Winder 조작 수 (U3 `ActiveOps::winder`, BR-O-34).
    pub ops_running: usize,
    /// 셸 프로세스 참조 수 (U3 `ActiveOps::shell_refs`, BR-O-38).
    pub shell_refs: u32,
    /// 닫는 중 (창 숨김 · 작업 끝 대기, U3 BR-O-37).
    pub closing: bool,
    /// 클립보드에 파일 형식이 있음 (U3 BR-O-10).
    pub clipboard_has_files: bool,
    /// 조작 스레드 수 (`RunnerStats::file_ops_running`, U3 BR-O-33).
    pub op_threads: usize,
    /// U4 활성 pane 칼럼뷰 (열 · 칼럼뷰 창) · 창 미리보기 단계 요약 (C19).
    pub column_view: ColumnSnapshot,
    /// U5 레이아웃 (S16, TV-08).
    pub split: winder_core::layout::LayoutKind,
    /// U5 보이는 pane 별 기본 보기 항목 수 (셸 보기가 아직 없으면 `None`, TV-08).
    pub pane_items: Vec<(PaneId, Option<i32>)>,
}

/// 다음 기본 보기 이동 완료 콜백 (`OnNavigationComplete`) 에서 의도적 패닉 1회 (debug, TV-03). 콜백 경계
/// (`guard_callback`, BR-F-11) 가 잡아 Error 로그 1줄 + `E_FAIL` 로 끝나고 프로세스는 유지돼야 한다.
#[cfg(debug_assertions)]
pub fn arm_callback_panic() {
    winder_shell::probe::arm_panic(PanicSite::NavigationComplete);
}

/// `site` 에 의도적 패닉이 걸려 있으면 1회 패닉 (콜백 · 알림 경계 안에서 부름, debug).
#[cfg(debug_assertions)]
#[track_caller]
pub(crate) fn fire_callback_panic(site: PanicSite) {
    winder_shell::probe::fire_panic(site);
}

/// 걸어 둔 U3 화면 계층 지점 (0 = 없음, n = `OpsFault` 슬롯). 셸 쪽 슬롯과 따로다.
#[cfg(debug_assertions)]
static ARMED_FAULT: AtomicU8 = AtomicU8::new(0);

/// `site` 에 의도적 패닉 1회를 건다 (debug, 이전에 걸어 둔 U3 화면 지점은 풀림).
#[cfg(debug_assertions)]
pub(crate) fn arm_fault(site: OpsFault) {
    ARMED_FAULT.store(site.slot(), Ordering::SeqCst);
}

/// 걸어 둔 U3 화면 지점을 푼다. 아직 걸려 있었으면 (= 그 지점이 불리지 않음) `true`.
#[cfg(debug_assertions)]
pub(crate) fn disarm_fault() -> bool {
    ARMED_FAULT.swap(0, Ordering::SeqCst) != 0
}

/// `site` 에 패닉이 걸려 있으면 풀고 패닉 (오류 경계 안에서 부름, debug). 다른 지점에 걸린 패닉은 그대로
/// 둔다. 로그의 패닉 위치 = 부른 곳 (`track_caller`).
#[cfg(debug_assertions)]
#[track_caller]
pub(crate) fn fire_fault(site: OpsFault) {
    if ARMED_FAULT
        .compare_exchange(site.slot(), 0, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        panic!("{PANIC_MARKER} ({}, NFR-08)", site.name());
    }
}

/// 안내창 (소유 창 없음) 을 띄우고 닫힐 때까지 기다린다 (BR-F-04 OS 안내, BR-F-05 시작 실패 안내).
///
/// 새 스레드 (빈 메시지 큐) 에서 띄운다: 주 창을 만들다 실패해 정리한 뒤에는 이 스레드 큐에 종료 요청
/// (`WM_QUIT`) 이 남아 있을 수 있어, 같은 스레드에서 띄우면 안내창이 보이자마자 닫힌다 (BR-F-14 안내창과 같은
/// 이유). 스레드를 만들지 못하면 이 스레드에서 띄운다.
pub fn show_alert(text: &str) {
    let owned = text.to_owned();
    let spawned = std::thread::Builder::new()
        .name("winder-alert".to_owned())
        .spawn(move || message_box(&owned));
    match spawned {
        Ok(dialog) => {
            let _ = dialog.join();
        }
        Err(_) => message_box(text),
    }
}

fn message_box(text: &str) {
    let text = HSTRING::from(text);
    // SAFETY: 소유 창 없는 안내창, 문자열은 호출 동안 유효.
    unsafe {
        MessageBoxW(
            None,
            &text,
            w!("Winder"),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        )
    };
}
