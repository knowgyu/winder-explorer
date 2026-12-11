//! 창 외형 적용 (C-30 ThemeManager 의 적용 부분, BR-F-60 ~ BR-F-63, AC-25-1 · AC-25-3).
//!
//! - 제목 표시줄 · 창 테두리 (BR-F-60): 다크 모드 제목 표시줄을 명시적으로 끄고 (`DWMWA_USE_IMMERSIVE_DARK_MODE`
//!   = FALSE) 색은 지정하지 않는다 → Windows 의 "제목 표시줄 및 창 테두리에 강조색 표시" 설정대로 켜면
//!   강조색, 끄면 라이트 (탐색기와 같음, TV-01 실측)
//! - 창 배경 (BR-F-62): Mica (`DWMSBT_MAINWINDOW`). 고대비면 끈다 (`DWMSBT_NONE`, 시스템 색). 투명 효과가
//!   꺼져 있으면 Windows 가 단색으로 그린다. 클라이언트 영역은 불투명하게 팔레트로 칠하므로 Mica 는 제목
//!   표시줄에서만 보인다 (GDI 컨트롤의 글자 알파가 깨지지 않게, 스파이크와 같은 방식)
//! - 앱이 그리는 색 (BR-F-63): 테마 + 고대비 시스템 색 → `winder_core::theme::palette` 한 곳에서만

use std::ffi::c_void;
use std::mem::size_of;

use winder_core::theme::{Palette, ThemeInfo, ThemeMode, palette};
use winder_shell::theme;
use windows::Win32::Foundation::{FARPROC, HWND};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::core::BOOL;
use windows::core::{PCSTR, w};

/// 지금 테마 (테마 선택 `mode` + 앱 모드 · 강조색 · 고대비 · 제목 표시줄 설정).
pub(crate) fn current_theme(mode: ThemeMode) -> ThemeInfo {
    theme::current_theme_for(mode)
}

/// uxtheme 의 문서화되지 않은 서수 함수 (Windows 10 1903 이상, 탐색기 · 메모장 등이 쓰는 방식).
/// 없으면 `None` (다크 컨트롤만 빠지고 나머지는 그대로).
fn uxtheme_ordinal(ordinal: u16) -> FARPROC {
    // SAFETY: 시스템 DLL 이름 상수. 이미 올라온 uxtheme 의 참조 수만 늘린다.
    let module = unsafe { LoadLibraryW(w!("uxtheme.dll")) }.ok()?;
    // SAFETY: 서수 조회 (하위 16비트 = 서수인 문자열 포인터 규약).
    unsafe { GetProcAddress(module, PCSTR(usize::from(ordinal) as *const u8)) }
}

/// 앱 다크 모드 (U13 FR-53): 메뉴 · 스크롤 막대 · 셸 컨트롤이 다크 테마를 쓰게 한다
/// (`SetPreferredAppMode` 서수 135: 2 = 다크 강제, 3 = 라이트 강제, `FlushMenuThemes` 서수 136).
pub(crate) fn apply_app_mode(dark: bool) {
    if let Some(set_mode) = uxtheme_ordinal(135) {
        // SAFETY: 서수 135 의 원형 = `int SetPreferredAppMode(int)`.
        let set_mode: unsafe extern "system" fn(i32) -> i32 =
            unsafe { std::mem::transmute(set_mode) };
        // SAFETY: 위 원형대로 정수 1개.
        unsafe { set_mode(if dark { 2 } else { 3 }) };
    }
    if let Some(flush) = uxtheme_ordinal(136) {
        // SAFETY: 서수 136 의 원형 = `void FlushMenuThemes(void)`.
        let flush: unsafe extern "system" fn() = unsafe { std::mem::transmute(flush) };
        // SAFETY: 인수 없음.
        unsafe { flush() };
    }
}

/// 창과 그 자식 창 모두에 [`apply_one`] (셸 트리 = 바깥 창 + 안쪽 `SysTreeView32`).
pub(crate) fn apply_control(hwnd: HWND, dark: bool) {
    use windows::Win32::Foundation::{LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, SendMessageW, WM_THEMECHANGED,
    };
    unsafe extern "system" fn each(child: HWND, lparam: LPARAM) -> BOOL {
        apply_one(child, lparam.0 != 0);
        TRUE
    }
    apply_one(hwnd, dark);
    // SAFETY: 우리 트리 창의 자식 열거, 콜백은 위 함수 (인수 = 다크 여부).
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(each), LPARAM(isize::from(dark)));
        SendMessageW(hwnd, WM_THEMECHANGED, None, None);
    }
}

/// 창 1개에 다크 · 라이트 테마 허용 (`AllowDarkModeForWindow` 서수 133) + 탐색기 시각 스타일.
fn apply_one(hwnd: HWND, dark: bool) {
    if let Some(allow) = uxtheme_ordinal(133) {
        // SAFETY: 서수 133 의 원형 = `bool AllowDarkModeForWindow(HWND, bool)`.
        let allow: unsafe extern "system" fn(HWND, bool) -> bool =
            unsafe { std::mem::transmute(allow) };
        // SAFETY: 살아 있는 우리 창.
        unsafe { allow(hwnd, dark) };
    }
    let style = if dark {
        w!("DarkMode_Explorer")
    } else {
        w!("Explorer")
    };
    // SAFETY: 살아 있는 우리 창, 상수 테마 이름.
    let _ = unsafe { SetWindowTheme(hwnd, style, None) };
}

/// 테마에 맞는 팔레트 (고대비면 시스템 색).
pub(crate) fn palette_for(info: &ThemeInfo) -> Palette {
    let system = info.high_contrast.then(theme::system_colors);
    palette(info, system.as_ref())
}

/// 제목 표시줄 · Mica 적용 (BR-F-60 · 62). 실패는 외형만의 문제라 무시한다 (Windows 버전 차이 등).
pub(crate) fn apply_frame(hwnd: HWND, info: &ThemeInfo) -> (bool, bool) {
    let dark = BOOL(i32::from(info.dark && !info.high_contrast));
    // SAFETY: 살아 있는 최상위 창, 4바이트 BOOL 값의 주소와 크기.
    let light_ok = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const BOOL).cast::<c_void>(),
            size_of::<BOOL>() as u32,
        )
    }
    .is_ok();
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = if info.high_contrast {
        DWMSBT_NONE
    } else {
        DWMSBT_MAINWINDOW
    };
    // SAFETY: 같은 창, DWM_SYSTEMBACKDROP_TYPE (4바이트) 값의 주소와 크기.
    let backdrop_ok = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const DWM_SYSTEMBACKDROP_TYPE).cast::<c_void>(),
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    }
    .is_ok();
    (light_ok, backdrop_ok)
}

/// 셸 트리 안쪽 `SysTreeView32` 의 바탕 · 글자 색 (U14: 다크 테마 이름만으로는 바탕이 바뀌지 않음).
pub(crate) fn apply_tree_colors(hwnd: HWND, palette: &Palette) {
    use windows::Win32::Foundation::{LPARAM, TRUE, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW, SendMessageW};
    /// `TVM_SETBKCOLOR` · `TVM_SETTEXTCOLOR`.
    const TVM_SETBKCOLOR: u32 = 0x111D;
    const TVM_SETTEXTCOLOR: u32 = 0x111E;
    unsafe extern "system" fn each(child: HWND, lparam: LPARAM) -> BOOL {
        let mut name = [0u16; 32];
        // SAFETY: 열거로 받은 창, 지역 버퍼.
        let len = unsafe { GetClassNameW(child, &mut name) };
        if String::from_utf16_lossy(&name[..len.max(0) as usize]) == "SysTreeView32" {
            // SAFETY: lparam = 아래에서 넘긴 지역 색 쌍의 주소 (열거 동안 유효).
            let (back, fore) = unsafe { *(lparam.0 as *const (u32, u32)) };
            // SAFETY: 셸 트리의 트리 컨트롤, 문서화된 색 메시지.
            unsafe {
                SendMessageW(child, TVM_SETBKCOLOR, None, Some(LPARAM(back as isize)));
                SendMessageW(child, TVM_SETTEXTCOLOR, None, Some(LPARAM(fore as isize)));
            }
        }
        TRUE
    }
    let colors = (palette.background.to_colorref(), palette.text.to_colorref());
    let _ = WPARAM(0);
    // SAFETY: 우리 트리 창의 자식 열거, 색 쌍은 이 호출 동안 유효한 지역 변수.
    let _ = unsafe {
        EnumChildWindows(
            Some(hwnd),
            Some(each),
            LPARAM(&colors as *const (u32, u32) as isize),
        )
    };
}
