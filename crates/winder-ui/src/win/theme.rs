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

use winder_core::theme::{Palette, ThemeInfo, palette};
use winder_shell::theme;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows::core::BOOL;

/// 지금 테마 (강조색 · 고대비 · 제목 표시줄 설정).
pub(crate) fn current_theme() -> ThemeInfo {
    theme::current_theme()
}

/// 테마에 맞는 팔레트 (고대비면 시스템 색).
pub(crate) fn palette_for(info: &ThemeInfo) -> Palette {
    let system = info.high_contrast.then(theme::system_colors);
    palette(info, system.as_ref())
}

/// 제목 표시줄 · Mica 적용 (BR-F-60 · 62). 실패는 외형만의 문제라 무시한다 (Windows 버전 차이 등).
pub(crate) fn apply_frame(hwnd: HWND, info: &ThemeInfo) -> (bool, bool) {
    let dark = BOOL(0);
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
