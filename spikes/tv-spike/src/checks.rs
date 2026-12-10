//! S1 checks: build and manifest facts, hosting state, theme context, timings, memory.
//! Each check becomes one row in results.md (통과 / 실패 / 관찰).

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{IExplorerBrowser, INameSpaceTreeControl};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetMenu, GetMenuItemCount, GetSubMenu};

use crate::record::{Section, verdict};
use crate::{host, sys};

/// FILETIME tick values; 0 = not reached.
#[derive(Clone, Copy, Default)]
pub struct Timings {
    pub created: u64,
    pub main: u64,
    pub window: u64,
    pub hosts: u64,
    pub first_frame: u64,
    pub view: u64,
    /// Last sample that saw no items before `ready` (0 = the first sample already saw items).
    pub last_not_ready: u64,
    pub ready: u64,
    /// First IExplorerBrowserEvents::OnNavigationComplete (BR-F-02's "navigation complete").
    pub nav_complete: u64,
    /// First moment after the first frame with no paint pending in this thread (all windows painted).
    pub full_frame: u64,
    /// First moment after ready with no paint pending (the items painted).
    pub content_frame: u64,
}

pub struct Snapshot {
    pub hwnd: HWND,
    pub t: Timings,
    pub eb: Option<IExplorerBrowser>,
    pub nstc: Option<INameSpaceTreeControl>,
    pub dwm_backdrop: Option<bool>,
    pub dwm_light: Option<bool>,
    pub keys_forwarded: u32,
    pub deferred: bool,
}

/// Parsing name of This PC itself (its sub-namespaces, e.g. a phone, start with the same text).
const THIS_PC_PARSING_NAME: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";

fn pass_if(ok: bool) -> &'static str {
    if ok { verdict::PASS } else { verdict::FAIL }
}

fn called(r: Option<bool>) -> &'static str {
    match r {
        Some(true) => "성공",
        Some(false) => "실패",
        None => "호출 안 함",
    }
}

/// Last two path components only (keeps user-specific folders out of results.md).
fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.rsplit('\\').take(2).collect();
    parts.into_iter().rev().collect::<Vec<_>>().join("\\")
}

/// Class of the window with keyboard focus on this thread (view = DirectUIHWND / SysListView32,
/// tree = SysTreeView32, frame = Winder.TvSpike). Null while the app is not active.
fn focus_class() -> String {
    let focus = unsafe { GetFocus() };
    if focus.is_invalid() {
        return "(없음: 창이 비활성)".into();
    }
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(focus, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn test_menu_item_count(hwnd: HWND) -> i32 {
    unsafe {
        let bar = GetMenu(hwnd);
        if bar.is_invalid() {
            return 0;
        }
        let sub = GetSubMenu(bar, 0);
        if sub.is_invalid() { 0 } else { GetMenuItemCount(Some(sub)).max(0) }
    }
}

pub fn s1(snap: &Snapshot) -> Section {
    let mut sec = Section::new("S1 골격");

    // 1. Build: manifest and DLL search flag
    match sys::manifest_text() {
        Some(text) => {
            sec.row("매니페스트 포함 (RT_MANIFEST #1)", format!("{} bytes", text.len()), verdict::PASS);
            let checks = [
                ("매니페스트: asInvoker", text.contains("level=\"asInvoker\"")),
                ("매니페스트: PerMonitorV2", text.contains("PerMonitorV2")),
                (
                    "매니페스트: Common Controls 6.0",
                    text.contains("Microsoft.Windows.Common-Controls") && text.contains("6.0.0.0"),
                ),
                ("매니페스트: supportedOS Windows 10/11", text.contains("8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a")),
                ("매니페스트: activeCodePage 없음", !text.contains("activeCodePage")),
            ];
            for (label, ok) in checks {
                sec.row(label, ok, pass_if(ok));
            }
        }
        None => sec.row("매니페스트 포함 (RT_MANIFEST #1)", "없음", verdict::FAIL),
    }
    let pmv2 = sys::dpi_is_pmv2();
    sec.row("DPI 인식 = PerMonitorV2 (스레드 컨텍스트)", pmv2, pass_if(pmv2));
    sec.row("창 DPI", unsafe { GetDpiForWindow(snap.hwnd) }, verdict::OBSERVED);
    let comctl = sys::module_path("comctl32.dll").unwrap_or_else(|| "(로드 안 됨)".into());
    sec.row("comctl32 v6 로드 (경로에 _6.0.)", short_path(&comctl), pass_if(comctl.contains("_6.0.")));
    match sys::own_dependent_load_flags() {
        Some(f) => sec.row("DependentLoadFlags (exe load config)", format!("0x{f:04X}"), pass_if(f == 0x0800)),
        None => sec.row("DependentLoadFlags (exe load config)", "읽기 실패", verdict::FAIL),
    }

    // 2. Modules loaded into this process (shell extensions arrive in-process)
    let modules = sys::loaded_modules();
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let exe = sys::exe_path().to_lowercase();
    let vcrt = modules.iter().any(|m| m.to_lowercase().ends_with("\\vcruntime140.dll"));
    sec.row("로드된 모듈 수", modules.len(), verdict::OBSERVED);
    sec.row("VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin)", vcrt, verdict::OBSERVED);
    let foreign: Vec<&String> = modules
        .iter()
        .filter(|m| {
            let l = m.to_lowercase();
            !l.starts_with(&windir) && l != exe
        })
        .collect();
    sec.row("Windows 폴더 밖 모듈 (타사 셸 확장 등)", foreign.len(), verdict::OBSERVED);
    for m in &foreign {
        sec.note(format!("Windows 폴더 밖 모듈: {}", short_path(m)));
    }

    // 3. Window and theme context (TV-01 is judged in S3 with the user's eyes)
    let apps_light = sys::read_hkcu_dword(sys::PERSONALIZE_KEY, "AppsUseLightTheme");
    let mode = match apps_light {
        Some(0) => "다크",
        Some(_) => "라이트",
        None => "값 없음 (라이트)",
    };
    sec.row("Windows 앱 모드 (AppsUseLightTheme)", mode, verdict::OBSERVED);
    let transparency = match sys::read_hkcu_dword(sys::PERSONALIZE_KEY, "EnableTransparency") {
        Some(0) => "꺼짐",
        Some(_) => "켜짐",
        None => "값 없음",
    };
    sec.row("투명 효과 (EnableTransparency)", transparency, verdict::OBSERVED);
    // The title bar follows this user setting (like Explorer), whatever the dark-mode attribute says.
    let accent_caption = match sys::read_hkcu_dword(DWM_KEY, "ColorPrevalence") {
        Some(0) => "꺼짐",
        Some(_) => "켜짐 (활성 제목 표시줄 = 강조색)",
        None => "값 없음",
    };
    sec.row("제목 표시줄 강조색 (DWM ColorPrevalence)", accent_caption, verdict::OBSERVED);
    sec.row("고대비", sys::high_contrast(), verdict::OBSERVED);
    sec.row("Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW)", called(snap.dwm_backdrop), pass_if(snap.dwm_backdrop == Some(true)));
    sec.row("라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE)", called(snap.dwm_light), pass_if(snap.dwm_light == Some(true)));
    let menu_items = test_menu_item_count(snap.hwnd);
    sec.row("시험 메뉴 항목 수", menu_items, pass_if(menu_items > 0));

    // 4. Hosted controls
    match &snap.eb {
        Some(eb) => match host::view_state(eb) {
            Some((count, folder)) => {
                let is_this_pc = folder.eq_ignore_ascii_case(THIS_PC_PARSING_NAME);
                sec.row("기본 보기 (IExplorerBrowser) 이동 위치", folder, pass_if(is_this_pc));
                sec.row("기본 보기 항목 수 (내 PC)", count, pass_if(count > 0));
            }
            None => sec.row("기본 보기 (IExplorerBrowser)", "보기 없음", verdict::FAIL),
        },
        None => sec.row("기본 보기 (IExplorerBrowser)", "생성 실패", verdict::FAIL),
    }
    match snap.nstc.as_ref().and_then(host::tree_state) {
        Some((roots, root_name, children, names)) => {
            sec.row("폴더 트리 (INameSpaceTreeControl) 루트", format!("{roots}개 ({root_name})"), pass_if(roots == 1));
            sec.row("폴더 트리 루트 하위 항목 수 (펼침)", children, pass_if(children > 0));
            sec.note(format!("트리 하위 항목 (앞 8개): {}", names.join(", ")));
        }
        None => sec.row("폴더 트리 (INameSpaceTreeControl)", "생성 실패 또는 루트 없음", verdict::FAIL),
    }
    sec.row("가속키 전달 (TranslateAcceleratorIO 처리 횟수)", snap.keys_forwarded, verdict::OBSERVED);
    sec.row("키보드 포커스 창 클래스 (기록 시점)", focus_class(), verdict::OBSERVED);
    sec.note("트리 선택 → 보기 이동 연결과 COM 이벤트는 S3");

    // 5. Timings from process creation (one run, reference only; S4 measures 10 runs in release)
    let t = snap.t;
    let order = if snap.deferred {
        "지연 (첫 프레임 후 보기 · 트리 생성)"
    } else {
        "설계 순서 (보기 · 트리 생성 후 첫 프레임)"
    };
    sec.row("생성 순서", order, verdict::OBSERVED);
    let since_created = |at: u64| {
        if at == 0 { "도달 안 함".to_string() } else { format!("{:.1} ms", sys::ms_between(t.created, at)) }
    };
    let steps = [
        ("프로세스 생성 → main", t.main),
        ("프로세스 생성 → 창 생성", t.window),
        ("프로세스 생성 → 보기 · 트리 생성 완료", t.hosts),
        ("프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의)", t.first_frame),
        ("프로세스 생성 → 창 전체 첫 그리기 (그릴 창 없음 첫 시점, 참고)", t.full_frame),
        ("프로세스 생성 → 탐색 완료 이벤트 (OnNavigationComplete, 첫 탐색)", t.nav_complete),
        ("프로세스 생성 → 보기 생성 확인", t.view),
        ("프로세스 생성 → 항목 0개 마지막 확인", t.last_not_ready),
        ("프로세스 생성 → 항목 처음 확인 (ready, 모델 기준)", t.ready),
        ("프로세스 생성 → 항목 그리기 끝 (ready 뒤 그릴 창 없음 첫 시점)", t.content_frame),
    ];
    for (label, at) in steps {
        sec.row(label, since_created(at), verdict::OBSERVED);
    }
    let window = match (t.last_not_ready, t.ready) {
        (_, 0) => "도달 안 함".to_string(),
        (0, _) => "첫 확인에서 이미 항목 있음 (구간 = 보기 · 트리 생성 중)".to_string(),
        (before, ready) => format!("{:.2} ms", sys::ms_between(before, ready)),
    };
    sec.row("ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인)", window, verdict::OBSERVED);
    let shown = if t.ready == 0 || t.first_frame == 0 { 0 } else { t.ready.max(t.first_frame) };
    sec.row("프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임))", since_created(shown), verdict::OBSERVED);
    sec.note("시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)");
    sec.note(
        "ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 는 첫 탐색이 BrowseToIDList 안에서 동기로 끝나 항목 표시보다 먼저 올 수 있음",
    );
    sec.note("첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)");

    // 6. Memory
    let (pws, private) = sys::private_memory();
    sec.row("PrivateWorkingSetSize", format!("{:.1} MB", sys::mb(pws)), verdict::OBSERVED);
    sec.row("PrivateUsage (커밋)", format!("{:.1} MB", sys::mb(private)), verdict::OBSERVED);
    sec
}
