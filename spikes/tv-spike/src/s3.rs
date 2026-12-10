//! S3: TV-01 (light consistency under Windows dark mode, Mica) and TV-03 (tree -> view, classic
//! context menu, accelerators through TranslateAcceleratorIO, callback panic), run inside the
//! spike window by `--auto s3` (or the test menu).
//!
//! Keys are NOT sent with SendInput: if focus moved to another app they would land there (Del in
//! another Explorer window, text in an editor). They are posted to the focused window of this
//! thread, with the modifier state set through SetKeyboardState (thread-local), so they take the
//! same path as real keys: our message loop -> IInputObject::TranslateAcceleratorIO -> the view.

use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, S_OK, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_BUTTON_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{CF_HDROP, OleGetClipboard};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, MAPVK_VK_TO_VSC, MapVirtualKeyW, SetFocus, SetKeyboardState, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_F2, VK_LCONTROL, VK_RETURN,
};
use windows::Win32::UI::Shell::{INameSpaceTreeControl, IShellItem, SICHINT_CANONICAL};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, FindWindowExW, GetClassNameW, GetForegroundWindow, GetWindowRect, IsWindowVisible, PostMessageW,
    WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
};
use windows::core::{BOOL, w};

use crate::record::{self, Section, verdict};
use crate::win::{self, Handles};
use crate::{host, menu, sys};

const TEST_FILE_A: &str = "a.txt";
const TEST_FILE_B: &str = "b.txt";
const RENAMED_A: &str = "a-renamed";

fn pass_if(ok: bool) -> &'static str {
    if ok { verdict::PASS } else { verdict::FAIL }
}

pub(crate) fn ms_since(t: Instant) -> String {
    format!("{:.0} ms", t.elapsed().as_secs_f64() * 1000.0)
}

/// "%TEMP%\..." instead of the user-specific temp path.
pub(crate) fn shown(dir: &Path) -> String {
    let temp = std::env::temp_dir();
    match dir.strip_prefix(&temp) {
        Ok(rest) => format!("%TEMP%\\{}", rest.display()),
        Err(_) => dir.display().to_string(),
    }
}

pub fn run(hwnd: HWND) -> Section {
    let mut sec = Section::new("S3 TV-01 · TV-03");
    let h = win::handles();
    tv01(hwnd, &h, &mut sec);
    tree_to_view(&h, &mut sec);
    let dir = make_test_folder(&mut sec);
    if let Some(dir) = &dir
        && open_folder(&h, dir, &mut sec)
    {
        menus(hwnd, &h, dir, &mut sec);
        accelerators(&h, dir, &mut sec);
    }
    panic_test(&h, &mut sec);
    cleanup(&h, dir.as_deref(), &mut sec);
    sec.row("가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체)", win::keys_forwarded(), verdict::OBSERVED);
    sec
}

// ---------- TV-01: light consistency under dark mode ----------

fn to_image(rc: RECT, origin: RECT) -> RECT {
    RECT { left: rc.left - origin.left, top: rc.top - origin.top, right: rc.right - origin.left, bottom: rc.bottom - origin.top }
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rc = RECT::default();
    (!hwnd.is_invalid() && unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok()).then_some(rc)
}

fn tone(l: f64) -> &'static str {
    if l >= 0.6 {
        "라이트"
    } else if l <= 0.4 {
        "어두움"
    } else {
        "중간"
    }
}

fn tv01(hwnd: HWND, h: &Handles, sec: &mut Section) {
    let active = unsafe { GetForegroundWindow() } == hwnd;
    sec.row("TV-01 창 활성 상태 (캡처 시점)", active, verdict::OBSERVED);
    let img = match sys::capture_window(hwnd) {
        Ok(img) => img,
        Err(e) => {
            sec.row("TV-01 창 캡처", e, verdict::FAIL);
            return;
        }
    };
    let path = record::artifacts_dir().join(format!("s3-window-{}.bmp", record::profile()));
    match img.write_bmp(&path) {
        Ok(()) => sec.row("TV-01 창 캡처 (results/, git 제외)", path.file_name().unwrap_or_default().to_string_lossy(), verdict::OBSERVED),
        Err(e) => sec.row("TV-01 창 캡처 저장", e, verdict::FAIL),
    }
    let Some(origin) = window_rect(hwnd) else {
        return;
    };
    // Title bar: the band left of the caption buttons (DWM bounds are relative to the window rect).
    let mut buttons = RECT::default();
    let title = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CAPTION_BUTTON_BOUNDS, &mut buttons as *mut RECT as *mut c_void, size_of::<RECT>() as u32)
    }
    .ok()
    .map(|()| RECT { left: 12, top: buttons.top + 4, right: buttons.left - 12, bottom: buttons.bottom - 4 });
    let regions = [
        ("제목 표시줄 (버튼 왼쪽 띠)", title, false),
        ("폴더 트리", window_rect(h.tree_hwnd).map(|r| to_image(r, origin)), true),
        ("기본 보기", h.eb.as_ref().and_then(host::view_window).and_then(window_rect).map(|r| to_image(r, origin)), true),
        ("상태 표시줄", window_rect(h.status).map(|r| to_image(r, origin)), false),
    ];
    for (label, rc, must_be_light) in regions {
        let name = format!("TV-01 평균 밝기: {label}");
        match rc.and_then(|rc| img.mean_luminance(rc)) {
            Some(l) => {
                let v = if must_be_light { pass_if(l >= 0.6) } else { verdict::OBSERVED };
                sec.row(name, format!("{l:.2} ({})", tone(l)), v);
            }
            None => sec.row(name, "영역 없음", if must_be_light { verdict::FAIL } else { verdict::OBSERVED }),
        }
    }
    sec.note("TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만");
    tv01_scrollbar(hwnd, h, sec);
}

/// TV-01 also covers the view's scroll bar: show a folder with thousands of items, measure the
/// right-hand strip of the view (the vertical scroll bar), come back to This PC.
fn tv01_scrollbar(hwnd: HWND, h: &Handles, sec: &mut Section) {
    let Some(eb) = &h.eb else {
        return;
    };
    let folder = std::env::var("SystemRoot").map(|r| format!("{r}\\System32")).unwrap_or_else(|_| r"C:\Windows\System32".into());
    let shown = host::item_from_path(&folder).and_then(|i| host::browse_to(eb, &i)).is_ok()
        && win::pump_until(10_000, || host::item_count(eb).is_some_and(|n| n > 500));
    win::pump_for(800); // let the scroll bar and the first rows paint
    let (Some(origin), Some(view)) = (window_rect(hwnd), host::view_window(eb).and_then(window_rect)) else {
        return;
    };
    match (shown, sys::capture_window(hwnd)) {
        (true, Ok(img)) => {
            let path = record::artifacts_dir().join(format!("s3-window-scroll-{}.bmp", record::profile()));
            let _ = img.write_bmp(&path);
            let v = to_image(view, origin);
            // A vertical scroll bar is about 17 px at 100 % and scales with DPI.
            let width = (17 * unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) } as i32 + 48) / 96;
            let strip = RECT { left: v.right - width, top: v.top + 40, right: v.right, bottom: v.bottom - 4 };
            match img.mean_luminance(strip) {
                Some(l) => sec.row("TV-01 평균 밝기: 기본 보기 세로 스크롤 막대 (System32, 항목 많음)", format!("{l:.2} ({})", tone(l)), pass_if(l >= 0.6)),
                None => sec.row("TV-01 스크롤 막대 영역", "영역 없음", verdict::FAIL),
            }
            sec.row("TV-01 스크롤 막대 캡처 (results/, git 제외)", path.file_name().unwrap_or_default().to_string_lossy(), verdict::OBSERVED);
        }
        (shown, capture) => sec.row("TV-01 스크롤 막대 확인", format!("폴더 표시 {shown}, 캡처 {:?}", capture.err()), verdict::FAIL),
    }
    if let Ok(pc) = host::this_pc() {
        let _ = host::browse_to(eb, &pc);
        win::pump_until(5_000, || host::view_state(eb).is_some_and(|(_, f)| f.starts_with("::")));
    }
}

// ---------- TV-03: tree selection -> view ----------

fn tree_selection_name(nstc: &INameSpaceTreeControl) -> String {
    host::tree_selection(nstc).map(|i| host::parsing_name(&i)).unwrap_or_default()
}

/// Waits until the tree selection differs from `before` and the view shows that same folder.
fn wait_view_follows_tree(h: &Handles, before: &str, nav0: u32) -> Option<String> {
    let (Some(nstc), Some(eb), Some(bev)) = (&h.nstc, &h.eb, &h.browser_events) else {
        return None;
    };
    let mut arrived = String::new();
    win::pump_until(5_000, || {
        let now = tree_selection_name(nstc);
        let ok = !now.is_empty()
            && !now.eq_ignore_ascii_case(before)
            && bev.completed.load(Ordering::SeqCst) > nav0
            && host::view_state(eb).is_some_and(|(_, f)| f.eq_ignore_ascii_case(&now));
        if ok {
            arrived = now;
        }
        ok
    })
    .then_some(arrived)
}

fn tree_to_view(h: &Handles, sec: &mut Section) {
    let (Some(nstc), Some(bev), Some(tev)) = (&h.nstc, &h.browser_events, &h.tree_events) else {
        sec.row("TV-03 트리 → 보기", "트리 · 보기 · 이벤트 없음", verdict::FAIL);
        return;
    };
    // SetItemState(NSTCIS_SELECTED) only changes the look (no selection event), so the test uses
    // what a user does: the Down arrow in the tree, then a click on an item.
    let tree_view = unsafe { FindWindowExW(Some(h.tree_hwnd), None, w!("SysTreeView32"), None) }.unwrap_or(h.tree_hwnd);
    unsafe {
        let _ = SetFocus(Some(tree_view));
    }
    win::pump_for(100);

    // 1. Keyboard: Down moves the selection to the next item.
    let before = tree_selection_name(nstc);
    let (sel0, nav0) = (tev.selections.load(Ordering::SeqCst), bev.completed.load(Ordering::SeqCst));
    let t0 = Instant::now();
    let arrived = (press(VK_DOWN.0, false)).then(|| wait_view_follows_tree(h, &before, nav0)).flatten();
    let selections = tev.selections.load(Ordering::SeqCst) - sel0;
    sec.row("TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged)", format!("{selections}회"), pass_if(selections > 0));
    sec.row(
        "TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동",
        match &arrived {
            Some(p) => format!("{} → {}, {}", short(&before), short(p), ms_since(t0)),
            None => format!("5초 안에 이동 안 함 (선택: {})", short(&tree_selection_name(nstc))),
        },
        pass_if(arrived.is_some()),
    );

    // 2. Mouse: click the root item (posted button messages, so no real input leaves this app).
    let Ok(root) = (unsafe { nstc.GetRootItems().and_then(|r| r.GetItemAt(0)) }) else {
        return;
    };
    let before = tree_selection_name(nstc);
    let Some(pt) = click_point(nstc, &root, tree_view) else {
        sec.row("TV-03 트리 클릭 → 보기 이동", "루트 항목 위치를 찾지 못함", verdict::FAIL);
        return;
    };
    let (sel0, nav0) = (tev.selections.load(Ordering::SeqCst), bev.completed.load(Ordering::SeqCst));
    let t0 = Instant::now();
    let lparam = LPARAM(((pt.y as u16 as isize) << 16) | (pt.x as u16 as isize));
    unsafe {
        let _ = PostMessageW(Some(tree_view), WM_LBUTTONDOWN, WPARAM(1), lparam); // MK_LBUTTON
        let _ = PostMessageW(Some(tree_view), WM_LBUTTONUP, WPARAM(0), lparam);
    }
    let arrived = wait_view_follows_tree(h, &before, nav0);
    let selections = tev.selections.load(Ordering::SeqCst) - sel0;
    sec.row(
        "TV-03 트리 클릭을 게시 메시지로 흉내 (WM_LBUTTONDOWN/UP) → 선택 변경",
        match &arrived {
            Some(p) => format!("이벤트 {selections}회, {} → {}, {}", short(&before), short(p), ms_since(t0)),
            None => format!("이벤트 {selections}회: 게시한 마우스 메시지로는 선택이 바뀌지 않음 (실제 커서 위치를 쓰는 것으로 보임)"),
        },
        verdict::OBSERVED,
    );

    // 3. Programmatic selection (what a tree-sync feature would call): does it raise the event?
    let target = host::root_children(nstc).into_iter().next();
    if let Some(target) = target {
        let sel0 = tev.selections.load(Ordering::SeqCst);
        let set = host::select_in_tree(nstc, &target).is_ok();
        win::pump_for(800);
        let events = tev.selections.load(Ordering::SeqCst) - sel0;
        let shown = tree_selection_name(nstc);
        sec.row(
            "TV-03 SetItemState(NSTCIS_SELECTED) 로 선택 → 선택 변경 이벤트",
            format!("호출 {}, 이벤트 {events}회, GetSelectedItems = {}", if set { "성공" } else { "실패" }, short(&shown)),
            verdict::OBSERVED,
        );
    }
    sec.note("트리 → 보기 판정은 ↓ 키 (사용자 입력과 같은 선택 변경 이벤트 경로). 클릭 자동화는 실제 마우스 입력이 필요해 제외");
}

/// A point (tree view client coordinates) on the label of `item`: the rightmost point of its row
/// that still hit-tests to the item, so the click is not on the expand button.
/// GetItemRect answers in screen coordinates (observed), HitTest and the posted mouse messages use
/// the tree view's client coordinates.
fn click_point(nstc: &INameSpaceTreeControl, item: &IShellItem, tree_view: HWND) -> Option<POINT> {
    let rc = unsafe { nstc.GetItemRect(item) }.ok()?;
    let mut corners = [POINT { x: rc.left, y: rc.top }, POINT { x: rc.right, y: rc.bottom }];
    unsafe { MapWindowPoints(None, Some(tree_view), &mut corners) };
    let [tl, br] = corners;
    let y = (tl.y + br.y) / 2;
    let mut x = br.x - 2;
    while x > tl.x {
        let pt = POINT { x, y };
        if let Ok(hit) = unsafe { nstc.HitTest(&pt) }
            && unsafe { hit.Compare(item, SICHINT_CANONICAL.0 as u32) }.is_ok_and(|order| order == 0)
        {
            return Some(pt);
        }
        x -= 6;
    }
    None
}

// ---------- test folder ----------

fn make_test_folder(sec: &mut Section) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!("winder-tv-spike-s3-{}", std::process::id()));
    let made = (|| -> std::io::Result<()> {
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(TEST_FILE_A), "a")?;
        fs::write(dir.join(TEST_FILE_B), "b")
    })();
    match made {
        Ok(()) => {
            sec.row("시험 폴더 (파일 2개)", shown(&dir), verdict::OBSERVED);
            Some(dir)
        }
        Err(e) => {
            sec.row("시험 폴더 만들기", e, verdict::FAIL);
            None
        }
    }
}

fn open_folder(h: &Handles, dir: &Path, sec: &mut Section) -> bool {
    let Some(eb) = &h.eb else {
        return false;
    };
    let want = dir.display().to_string();
    let opened = host::item_from_path(&want).and_then(|item| host::browse_to(eb, &item)).is_ok()
        && win::pump_until(5_000, || {
            host::view_state(eb).is_some_and(|(n, f)| n == 2 && f.eq_ignore_ascii_case(&want))
        });
    sec.row("시험 폴더로 보기 이동 (항목 2개 표시)", opened, pass_if(opened));
    opened
}

pub(crate) fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

// ---------- TV-03: classic context menu ----------

fn menus(hwnd: HWND, h: &Handles, dir: &Path, sec: &mut Section) {
    let file = host::item_from_path(&dir.join(TEST_FILE_B).display().to_string());
    let drive = host::item_from_path("C:\\");
    for (label, item, dump_name) in [("파일 (b.txt)", &file, "s3-menu-file.txt"), ("드라이브 (C:)", &drive, "s3-menu-drive.txt")] {
        let Ok(item) = item else {
            sec.row(format!("TV-03 클래식 메뉴: {label}"), "항목 만들기 실패", verdict::FAIL);
            continue;
        };
        match menu::inspect(item) {
            Ok(r) => {
                let ok = r.commands > 0 && r.submenus > 0;
                sec.row(
                    format!("TV-03 클래식 메뉴: {label} 명령 · 하위 메뉴 · 구분선"),
                    format!("{} · {} · {}", r.commands, r.submenus, r.separators),
                    pass_if(ok),
                );
                let third: Vec<String> = r.new_modules.iter().filter(|(_, outside)| *outside).map(|(m, _)| short(m)).collect();
                sec.row(
                    format!("TV-03 클래식 메뉴: {label} 만들 때 새로 올라온 Windows 폴더 밖 모듈"),
                    if third.is_empty() { "없음".to_string() } else { third.join(", ") },
                    verdict::OBSERVED,
                );
                sec.note(format!("{label} 동사 (앞 20개): {}", r.verbs.iter().take(20).cloned().collect::<Vec<_>>().join(", ")));
                let path = record::artifacts_dir().join(dump_name);
                let _ = fs::write(&path, r.lines.join("\n"));
                sec.note(format!("{label} 메뉴 전체 트리: results/{dump_name} ({}줄)", r.lines.len()));
            }
            Err(e) => sec.row(format!("TV-03 클래식 메뉴: {label}"), e, verdict::FAIL),
        }
    }
    // Shown once on screen (handlers draw owner-drawn items and fill submenus), captured, closed.
    if let (Ok(item), Some(view)) = (&file, h.eb.as_ref().and_then(host::view_window).and_then(window_rect)) {
        let pt = POINT { x: view.left + 160, y: view.top + 80 };
        let path = record::artifacts_dir().join(format!("s3-menu-{}.bmp", record::profile()));
        match menu::show_and_capture(hwnd, item, pt, 1_200, path.clone()) {
            Ok(()) => sec.row("TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음)", path.file_name().unwrap_or_default().to_string_lossy(), verdict::PASS),
            Err(e) => sec.row("TV-03 클래식 메뉴 화면 표시 + 캡처", e, verdict::FAIL),
        }
    }
}

fn short(path: &str) -> String {
    let parts: Vec<&str> = path.rsplit('\\').take(3).collect();
    parts.into_iter().rev().collect::<Vec<_>>().join("\\")
}

// ---------- TV-03: accelerators ----------

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Posts a key to the focused window of this thread with Ctrl reported as down or up while it is
/// processed (SetKeyboardState is per thread). Returns false when nothing has focus.
pub(crate) fn press(vk: u16, ctrl: bool) -> bool {
    let target = unsafe { GetFocus() };
    if target.is_invalid() {
        return false;
    }
    let mut saved = [0u8; 256];
    unsafe {
        let _ = GetKeyboardState(&mut saved);
    }
    let mut state = saved;
    if ctrl {
        state[VK_CONTROL.0 as usize] |= 0x80;
        state[VK_LCONTROL.0 as usize] |= 0x80;
    } else {
        state[VK_CONTROL.0 as usize] &= !0x80;
        state[VK_LCONTROL.0 as usize] &= !0x80;
    }
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as isize;
    let extended: isize = if vk == VK_DELETE.0 { 1 << 24 } else { 0 };
    let down = 1 | (scan << 16) | extended;
    let up = down | (1 << 30) | (1 << 31);
    unsafe {
        let _ = SetKeyboardState(&state);
        let _ = PostMessageW(Some(target), WM_KEYDOWN, WPARAM(vk as usize), LPARAM(down));
    }
    win::pump_for(150); // processed by the loop (accelerator forwarding) while Ctrl reads as set
    unsafe {
        let _ = SetKeyboardState(&saved);
        let _ = PostMessageW(Some(target), WM_KEYUP, WPARAM(vk as usize), LPARAM(up));
    }
    win::pump_for(50);
    true
}

fn type_text(text: &str) {
    let target = unsafe { GetFocus() };
    for unit in text.encode_utf16() {
        unsafe {
            let _ = PostMessageW(Some(target), WM_CHAR, WPARAM(unit as usize), LPARAM(1));
        }
    }
    win::pump_for(100);
}

fn clipboard_has_files() -> bool {
    let Ok(data) = (unsafe { OleGetClipboard() }) else {
        return false;
    };
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let hr = unsafe { data.QueryGetData(&format) };
    hr == S_OK
}

unsafe extern "system" fn collect_dialog(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut Vec<HWND> passed by thread_dialogs, alive for the whole call.
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if unsafe { IsWindowVisible(hwnd) }.as_bool() && class_of(hwnd) == "#32770" {
        found.push(hwnd);
    }
    BOOL(1)
}

/// Visible dialogs of this thread (a delete confirmation would be one).
fn thread_dialogs() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(collect_dialog), LPARAM(&mut found as *mut Vec<HWND> as isize));
    }
    found
}

fn accelerators(h: &Handles, dir: &Path, sec: &mut Section) {
    let Some(eb) = &h.eb else {
        return;
    };
    let focus_view = || {
        host::focus_view(eb);
        win::pump_for(100);
    };
    let exists = |name: &str| dir.join(name).exists();

    // F2: rename a.txt in place.
    focus_view();
    let selected = host::select_view_item(eb, TEST_FILE_A);
    win::pump_for(150);
    let t0 = Instant::now();
    let pressed = selected && press(VK_F2.0, false);
    let editing = pressed && win::pump_until(3_000, || class_of(unsafe { GetFocus() }).eq_ignore_ascii_case("Edit"));
    let renamed_name = format!("{RENAMED_A}.txt");
    let renamed = editing && {
        type_text(RENAMED_A);
        press(VK_RETURN.0, false) && win::pump_until(5_000, || exists(&renamed_name) && !exists(TEST_FILE_A))
    };
    let detail = if !selected {
        "a.txt 선택 실패".to_string()
    } else if !editing {
        "이름 편집 상자가 열리지 않음".to_string()
    } else if renamed {
        format!("a.txt → {renamed_name}, {}", ms_since(t0))
    } else {
        format!("편집 후 확정 안 됨 (파일: {})", files_in(dir).join(", "))
    };
    sec.row("TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter)", detail, pass_if(renamed));

    // Ctrl+Z: undo the rename.
    focus_view();
    let t0 = Instant::now();
    let undone = renamed && press(b'Z' as u16, true) && win::pump_until(5_000, || exists(TEST_FILE_A) && !exists(&renamed_name));
    sec.row(
        "TV-03 Ctrl+Z 실행 취소 (이름 바꾸기)",
        if undone { ms_since(t0) } else { format!("되돌아오지 않음 (파일: {})", files_in(dir).join(", ")) },
        pass_if(undone),
    );

    // Ctrl+C on b.txt, then Ctrl+V in the same folder.
    focus_view();
    let copied = host::select_view_item(eb, TEST_FILE_B) && {
        win::pump_for(150);
        press(b'C' as u16, true) && win::pump_until(3_000, clipboard_has_files)
    };
    sec.row("TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP)", copied, pass_if(copied));
    let before: Vec<String> = files_in(dir);
    let t0 = Instant::now();
    let pasted = copied
        && press(b'V' as u16, true)
        && win::pump_until(8_000, || files_in(dir).len() == before.len() + 1);
    let copy_name = files_in(dir).into_iter().find(|n| !before.contains(n));
    sec.row(
        "TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본)",
        match (&copy_name, pasted) {
            (Some(n), true) => format!("{n}, {}", ms_since(t0)),
            _ => format!("사본 없음 (파일: {})", files_in(dir).join(", ")),
        },
        pass_if(pasted),
    );

    // Del on the copy (recycle bin), then Ctrl+Z (restore).
    let Some(copy_name) = copy_name else {
        return;
    };
    focus_view();
    let t0 = Instant::now();
    let deleted = host::select_view_item(eb, &copy_name) && {
        win::pump_for(150);
        press(VK_DELETE.0, false) && win::pump_until(8_000, || !exists(&copy_name) || !thread_dialogs().is_empty())
    } && !exists(&copy_name);
    let dialogs = thread_dialogs();
    for d in &dialogs {
        unsafe {
            let _ = PostMessageW(Some(*d), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    sec.row(
        "TV-03 Del 삭제 (휴지통)",
        if deleted {
            ms_since(t0)
        } else if !dialogs.is_empty() {
            "확인 대화 상자가 열림 (닫음, 삭제 안 함)".to_string()
        } else {
            "삭제 안 됨".to_string()
        },
        pass_if(deleted),
    );
    focus_view();
    let t0 = Instant::now();
    let restored = deleted && press(b'Z' as u16, true) && win::pump_until(8_000, || exists(&copy_name));
    sec.row(
        "TV-03 Ctrl+Z 실행 취소 (삭제 → 복원)",
        if restored { ms_since(t0) } else { "복원 안 됨 (휴지통에 남았을 수 있음)".to_string() },
        pass_if(restored),
    );
}

// ---------- NFR-08: panic inside a COM callback ----------

fn navigate_and_wait(h: &Handles, item: &IShellItem) -> bool {
    let (Some(eb), Some(bev)) = (&h.eb, &h.browser_events) else {
        return false;
    };
    let before = bev.completed.load(Ordering::SeqCst);
    host::browse_to(eb, item).is_ok() && win::pump_until(5_000, || bev.completed.load(Ordering::SeqCst) > before)
}

fn panic_test(h: &Handles, sec: &mut Section) {
    let Some(bev) = &h.browser_events else {
        sec.row("NFR-08 콜백 패닉 시험", "이벤트 없음", verdict::FAIL);
        return;
    };
    let Ok(target) = host::item_from_path("C:\\") else {
        sec.row("NFR-08 콜백 패닉 시험", "C:\\ 항목 없음", verdict::FAIL);
        return;
    };
    let panics0 = bev.panics.load(Ordering::SeqCst);
    bev.panic_armed.store(true, Ordering::SeqCst);
    let completed = navigate_and_wait(h, &target);
    let caught = bev.panics.load(Ordering::SeqCst) - panics0;
    bev.panic_armed.store(false, Ordering::SeqCst);
    sec.row("NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환", format!("{caught}건"), pass_if(completed && caught == 1));
    let Ok(this_pc) = host::this_pc() else {
        return;
    };
    let after = navigate_and_wait(h, &this_pc);
    sec.row("NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지)", after, pass_if(after));
}

// ---------- cleanup ----------

fn cleanup(h: &Handles, dir: Option<&Path>, sec: &mut Section) {
    // Leave the test folder first so the view releases it.
    if let (Some(eb), Ok(this_pc)) = (&h.eb, host::this_pc()) {
        let here = host::view_state(eb).map(|(_, f)| f).unwrap_or_default();
        if !here.eq_ignore_ascii_case(&host::parsing_name(&this_pc)) {
            navigate_and_wait(h, &this_pc);
        }
    }
    if let Some(dir) = dir {
        win::pump_for(300);
        let removed = fs::remove_dir_all(dir).is_ok() || !dir.exists();
        sec.row("시험 폴더 삭제", removed, pass_if(removed));
    }
    sec.note("시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜");
}
