//! S6 / TV-07: how long an unresponsive network path blocks the UI thread when its item is parsed,
//! the default view navigates to it, the tree expands it, or its context menu is built; whether the
//! window stays usable meanwhile; and whether a reachability check on a worker thread avoids it.
//!
//! Uses TEST-NET-1 addresses (RFC 5737, never routed), a different one per step so a cached failure
//! of one step does not shorten the next: \\192.0.2.N\winder-tv-spike.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{IShellItem, NSTCRS_EXPANDED, SHCONTF_FOLDERS, SHCreateItemFromIDList, SHSimpleIDListFromPath};
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL};
use windows::core::HSTRING;

use crate::record::{Section, verdict};
use crate::win::{self, Handles};
use crate::{host, menu};

/// NFR-03: one UI-thread task <= 50 ms.
const UI_TASK_LIMIT_MS: u64 = 50;
const PROBE_TIMEOUT_MS: u32 = 250;

fn unc(n: u8) -> String {
    format!(r"\\192.0.2.{n}\winder-tv-spike")
}

/// Another thread keeps sending WM_NULL to the window: a probe that times out means the UI thread
/// is not processing messages. Records the longest such stretch and whether Windows flagged the
/// window as not responding (IsHungAppWindow, about 5 s without message processing).
struct Watchdog {
    stop: Arc<AtomicBool>,
    longest_ms: Arc<AtomicU64>,
    hung_seen: Arc<AtomicBool>,
    probes: Arc<AtomicU32>,
    thread: Option<JoinHandle<()>>,
}

impl Watchdog {
    fn start(hwnd: HWND) -> Self {
        let raw = hwnd.0 as isize; // HWND is not Send
        let (stop, longest_ms, hung_seen, probes) =
            (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let (s, l, h, p) = (stop.clone(), longest_ms.clone(), hung_seen.clone(), probes.clone());
        let thread = std::thread::spawn(move || {
            let hwnd = HWND(raw as *mut c_void);
            let mut stalled_since: Option<Instant> = None;
            while !s.load(Ordering::SeqCst) {
                let mut result = 0usize;
                let answered = unsafe {
                    SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, PROBE_TIMEOUT_MS, Some(&mut result))
                }
                .0 != 0;
                p.fetch_add(1, Ordering::SeqCst);
                if unsafe { IsHungAppWindow(hwnd) }.as_bool() {
                    h.store(true, Ordering::SeqCst);
                }
                match (answered, stalled_since) {
                    (false, None) => stalled_since = Some(Instant::now() - Duration::from_millis(PROBE_TIMEOUT_MS as u64)),
                    (true, Some(since)) => {
                        l.fetch_max(since.elapsed().as_millis() as u64, Ordering::SeqCst);
                        stalled_since = None;
                    }
                    _ => {}
                }
                if let Some(since) = stalled_since {
                    l.fetch_max(since.elapsed().as_millis() as u64, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Watchdog { stop, longest_ms, hung_seen, probes, thread: Some(thread) }
    }

    fn reset(&self) {
        self.longest_ms.store(0, Ordering::SeqCst);
        self.hung_seen.store(false, Ordering::SeqCst);
    }

    fn read(&self) -> (u64, bool) {
        (self.longest_ms.load(Ordering::SeqCst), self.hung_seen.load(Ordering::SeqCst))
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The thread may be inside SendMessageTimeout to this (UI) thread: keep pumping while joining.
        if let Some(t) = self.thread.take() {
            while !t.is_finished() {
                win::pump_for(20);
            }
            let _ = t.join();
        }
    }
}

/// A shell item for `path` built without touching the network (simple PIDL, not validated).
fn simple_item(path: &str) -> Option<IShellItem> {
    unsafe {
        let pidl = SHSimpleIDListFromPath(&HSTRING::from(path));
        if pidl.is_null() {
            return None;
        }
        let item = SHCreateItemFromIDList(pidl).ok();
        CoTaskMemFree(Some(pidl as *const c_void));
        item
    }
}

fn record_step(sec: &mut Section, step: &str, call_ms: u128, outcome: String, wd: &Watchdog) {
    let (stall, hung) = wd.read();
    sec.row(format!("TV-07 {step}: UI 스레드 호출 시간 · 결과"), format!("{call_ms} ms, {outcome}"), verdict::OBSERVED);
    sec.row(
        format!("TV-07 {step}: 최대 응답 없음 구간 (감시 스레드) · 응답 없음 표시"),
        format!("{stall} ms, IsHungAppWindow {hung}"),
        verdict::OBSERVED,
    );
    let worst = stall.max(call_ms as u64);
    sec.row(format!("TV-07 {step}: NFR-03 (UI 작업 50 ms 이하)"), format!("{worst} ms"), if worst <= UI_TASK_LIMIT_MS { verdict::PASS } else { verdict::FAIL });
}

pub fn run(hwnd: HWND) -> Section {
    let mut sec = Section::new("S6 TV-07 응답 없는 네트워크 경로");
    let h: Handles = win::handles();
    let wd = Watchdog::start(hwnd);
    win::pump_for(600); // let the watchdog settle with a responsive window
    sec.row("감시 스레드 시작 (WM_NULL 확인 250 ms 제한)", format!("확인 {}회", wd.probes.load(Ordering::SeqCst)), verdict::OBSERVED);

    // 1. Reachability check on a worker thread (the mitigation the design proposes).
    wd.reset();
    let target = unc(1);
    let done = Arc::new(AtomicBool::new(false));
    let worker_ms = Arc::new(AtomicU64::new(0));
    let (d, w, path) = (done.clone(), worker_ms.clone(), target.clone());
    let t0 = Instant::now();
    let worker = std::thread::spawn(move || {
        let t = Instant::now();
        let result = std::fs::metadata(&path).map(|_| ()).map_err(|e| e.kind().to_string());
        w.store(t.elapsed().as_millis() as u64, Ordering::SeqCst);
        d.store(true, Ordering::SeqCst);
        result
    });
    let finished = win::pump_until(120_000, || done.load(Ordering::SeqCst));
    let result = if finished { worker.join().ok() } else { None };
    let (stall, hung) = wd.read();
    sec.row(
        "TV-07 작업 스레드 도달성 검사 (파일 속성 읽기, \\\\192.0.2.1)",
        format!("{} ms, 결과 {result:?}, 그동안 UI 최대 응답 없음 {stall} ms (IsHungAppWindow {hung})", worker_ms.load(Ordering::SeqCst)),
        verdict::OBSERVED,
    );
    sec.row("TV-07 작업 스레드 검사 중 UI 응답 유지 (NFR-03)", format!("{stall} ms"), if stall <= UI_TASK_LIMIT_MS { verdict::PASS } else { verdict::FAIL });
    let _ = t0;

    // 2. Parsing the UNC path into an item (what an address bar entry does).
    wd.reset();
    let t = Instant::now();
    let parsed = host::item_from_path(&unc(2));
    let call = t.elapsed().as_millis();
    win::pump_for(300);
    record_step(&mut sec, "경로 해석 (SHCreateItemFromParsingName, \\\\192.0.2.2)", call, format!("{:?}", parsed.as_ref().map(|_| "항목").map_err(|e| e.code())), &wd);

    // 3. Default view navigation to an unvalidated item of an unreachable server.
    if let (Some(eb), Some(bev), Some(item)) = (&h.eb, &h.browser_events, simple_item(&unc(3))) {
        wd.reset();
        let (c0, f0) = (bev.completed.load(Ordering::SeqCst), bev.failed.load(Ordering::SeqCst));
        let t = Instant::now();
        let called = host::browse_to(eb, &item);
        let call = t.elapsed().as_millis();
        let ended = win::pump_until(120_000, || {
            bev.completed.load(Ordering::SeqCst) > c0 || bev.failed.load(Ordering::SeqCst) > f0
        });
        let total = t.elapsed().as_millis();
        let outcome = format!(
            "BrowseToObject {:?}, 끝 {} ms ({})",
            called.as_ref().map_err(|e| e.code()),
            total,
            if !ended {
                "120초 안에 안 끝남".to_string()
            } else if bev.failed.load(Ordering::SeqCst) > f0 {
                "탐색 실패 이벤트".to_string()
            } else {
                "탐색 완료 이벤트".to_string()
            }
        );
        record_step(&mut sec, "기본 보기 이동 (\\\\192.0.2.3)", call, outcome, &wd);
        if let Ok(pc) = host::this_pc() {
            let _ = host::browse_to(eb, &pc);
            win::pump_for(800);
        }
    } else {
        sec.row("TV-07 기본 보기 이동", "보기 · 이벤트 · 항목 없음", verdict::FAIL);
    }

    // 4. The tree expanding a root on the unreachable server.
    if let (Some(nstc), Some(item)) = (&h.nstc, simple_item(&unc(4))) {
        wd.reset();
        let t = Instant::now();
        let added = unsafe { nstc.AppendRoot(&item, SHCONTF_FOLDERS.0 as u32, NSTCRS_EXPANDED.0 as u32, None) };
        let call = t.elapsed().as_millis();
        win::pump_for(3_000); // expansion may continue after the call
        record_step(&mut sec, "트리 루트 추가 + 펼치기 (\\\\192.0.2.4)", call, format!("{:?}", added.as_ref().map_err(|e| e.code())), &wd);
        let _ = unsafe { nstc.RemoveRoot(&item) };
        win::pump_for(300);
    } else {
        sec.row("TV-07 트리 펼치기", "트리 · 항목 없음", verdict::FAIL);
    }

    // 5. Building the classic context menu of an item on the unreachable server.
    if let Some(item) = simple_item(&unc(5)) {
        wd.reset();
        let t = Instant::now();
        let built = menu::inspect(&item);
        let call = t.elapsed().as_millis();
        win::pump_for(300);
        record_step(
            &mut sec,
            "우클릭 메뉴 만들기 (\\\\192.0.2.5)",
            call,
            match &built {
                Ok(r) => format!("명령 {}", r.commands),
                Err(e) => format!("오류 {:?}", e.code()),
            },
            &wd,
        );
    }
    drop(wd);
    sec.note("끊긴 매핑 드라이브: 이 PC 에 매핑 드라이브가 없어 (net use 목록 없음) 시험 생략");
    sec.note("응답 없는 구간은 감시 스레드의 WM_NULL 확인 (250 ms 제한, 50 ms 간격) 으로 잰 근사값. 호출 시간은 UI 스레드에서 직접 잰 값");
    sec
}
