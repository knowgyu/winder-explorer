//! 테마 감지 (C-30 ThemeManager 의 시스템 조회 부분, BR-F-60 ~ BR-F-62, AC-25-1 · AC-25-3).
//!
//! - 강조색 = `DwmGetColorizationColor` (0xAARRGGBB, 알파 무시). 읽지 못하면 Windows 기본 강조색
//! - "제목 표시줄 및 창 테두리에 강조색 표시" = `HKCU\Software\Microsoft\Windows\DWM` 의 `ColorPrevalence`
//!   (읽기만, 판정 = `winder_core::theme::accent_on_title_bar`)
//! - 고대비 = `SystemParametersInfoW(SPI_GETHIGHCONTRAST)` 의 `HCF_HIGHCONTRASTON`
//! - 고대비용 시스템 색 = `GetSysColor` (팔레트는 `winder_core::theme::palette`, 색 상수는 core 에만)
//!
//! 시스템 색 변경 알림 (`WM_SETTINGCHANGE` · `WM_SYSCOLORCHANGE` · `WM_DWMCOLORIZATIONCOLORCHANGED`) 을 받은
//! 화면 계층이 [`current_theme`] 을 다시 읽어 `Command::ThemeChanged` 로 넘긴다 (BR-F-61).

use std::ffi::c_void;
use std::mem::size_of;

use winder_core::theme::{
    DEFAULT_ACCENT, Rgb, SystemColors, ThemeInfo, ThemeMode,
    accent_on_title_bar as title_bar_setting,
};
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

use crate::registry::read_dword;

/// DWM 설정 키 (HKCU 기준, 읽기 전용).
pub const DWM_SUBKEY: &str = r"Software\Microsoft\Windows\DWM";

/// 제목 표시줄 강조색 설정 값 이름.
pub const COLOR_PREVALENCE_VALUE: &str = "ColorPrevalence";

/// 개인 설정 키 (HKCU 기준, 읽기 전용, U13 FR-53).
pub const PERSONALIZE_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// 앱 모드 값 이름 (0 = 다크, 1 · 없음 = 라이트).
pub const APPS_LIGHT_VALUE: &str = "AppsUseLightTheme";

/// Windows 앱 모드가 다크인지 (U13 FR-53).
pub fn system_dark() -> bool {
    read_dword(PERSONALIZE_SUBKEY, APPS_LIGHT_VALUE) == Some(0)
}

/// 지금 테마 (BR-F-60 ~ 62). `dark` = 테마 선택 (`mode`) + 앱 모드, 고대비면 끈다.
pub fn current_theme_for(mode: ThemeMode) -> ThemeInfo {
    let high_contrast = is_high_contrast();
    ThemeInfo {
        dark: !high_contrast && mode.is_dark(system_dark()),
        ..current_theme()
    }
}

/// 지금 테마 (BR-F-60 ~ 62, 라이트).
pub fn current_theme() -> ThemeInfo {
    ThemeInfo {
        dark: false,
        accent: accent_color().unwrap_or(DEFAULT_ACCENT),
        high_contrast: is_high_contrast(),
        accent_on_title_bar: accent_on_title_bar(),
    }
}

/// 시스템 강조색 (`DwmGetColorizationColor`).
pub fn accent_color() -> Option<Rgb> {
    let mut color = 0u32;
    let mut opaque = BOOL::default();
    // SAFETY: out 변수 2개는 지역.
    unsafe { DwmGetColorizationColor(&mut color, &mut opaque) }.ok()?;
    Some(Rgb::from_argb(color))
}

/// "제목 표시줄 및 창 테두리에 강조색 표시" 켜짐 (BR-F-60).
pub fn accent_on_title_bar() -> bool {
    title_bar_setting(read_dword(DWM_SUBKEY, COLOR_PREVALENCE_VALUE))
}

/// 고대비 테마 사용 중 (BR-F-62, NFR 5절 접근성).
pub fn is_high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: 크기를 채운 HIGHCONTRASTW 의 주소와 크기를 넘긴다 (설정 변경 없음).
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size_of::<HIGHCONTRASTW>() as u32,
            Some((&mut info as *mut HIGHCONTRASTW).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

fn sys_color(index: SYS_COLOR_INDEX) -> Rgb {
    // SAFETY: 문서화된 시스템 색 번호.
    Rgb::from_colorref(unsafe { GetSysColor(index) })
}

/// 고대비 팔레트용 시스템 색 (`winder_core::theme::palette` 입력).
pub fn system_colors() -> SystemColors {
    SystemColors {
        window: sys_color(COLOR_WINDOW),
        window_text: sys_color(COLOR_WINDOWTEXT),
        highlight: sys_color(COLOR_HIGHLIGHT),
        highlight_text: sys_color(COLOR_HIGHLIGHTTEXT),
        gray_text: sys_color(COLOR_GRAYTEXT),
        button_face: sys_color(COLOR_BTNFACE),
        button_text: sys_color(COLOR_BTNTEXT),
    }
}
