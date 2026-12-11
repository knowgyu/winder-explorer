//! 테마 · 팔레트 예시 테스트 (M7). 대상: BR-F-60 ~ 63, AC-25-1 ~ 3 (모델), 구현 세부 14.
//! business-logic-model 7절: 테마 판정은 입력 3가지 (0 / 1 / 없음) 라 예시 기반 전수 테스트.

use winder_core::theme::{
    DEFAULT_ACCENT, Palette, Rgb, SystemColors, ThemeInfo, accent_on_title_bar, palette,
};

fn system_colors() -> SystemColors {
    SystemColors {
        window: Rgb::new(0, 0, 0),
        window_text: Rgb::new(0xFF, 0xFF, 0),
        highlight: Rgb::new(0, 0xFF, 0xFF),
        highlight_text: Rgb::new(0, 0, 0x10),
        gray_text: Rgb::new(0x80, 0x80, 0x80),
        button_face: Rgb::new(0x20, 0x20, 0x20),
        button_text: Rgb::new(0xFF, 0xFF, 0xFF),
    }
}

/// BR-F-60 · 구현 세부 14: `ColorPrevalence` 0 · 없음 = 꺼짐 (라이트 제목 표시줄), 0 이 아닌 값 = 켜짐 (강조색).
#[test]
fn the_title_bar_setting_has_three_inputs() {
    assert!(!accent_on_title_bar(None));
    assert!(!accent_on_title_bar(Some(0)));
    assert!(accent_on_title_bar(Some(1)));
    assert!(accent_on_title_bar(Some(2)));
    let theme = ThemeInfo::default();
    assert_eq!(theme.accent, DEFAULT_ACCENT);
    assert!(!theme.high_contrast);
    assert!(!theme.accent_on_title_bar);
}

/// BR-F-60 · 62 · 구현 세부 14: 1차 = 라이트 팔레트 (선택 = 강조색, 선택 글자 = 강조색 밝기에 맞춘 흰색 ·
/// 거의 검정). 제목 표시줄 설정은 팔레트를 바꾸지 않는다.
#[test]
fn the_light_palette_uses_the_accent() {
    let dark_accent = palette(&ThemeInfo::default(), None);
    assert_eq!(dark_accent, Palette::light(DEFAULT_ACCENT));
    assert_eq!(dark_accent.selection, DEFAULT_ACCENT);
    assert_eq!(dark_accent.selection_text, Rgb::new(0xFF, 0xFF, 0xFF));
    let pale = Palette::light(Rgb::new(0xFF, 0xD7, 0x00));
    assert_eq!(pale.selection_text, pale.text);
    let with_title_bar = ThemeInfo {
        accent_on_title_bar: true,
        ..ThemeInfo::default()
    };
    assert_eq!(palette(&with_title_bar, None), dark_accent);
    assert_eq!(dark_accent.background, Rgb::new(0xFF, 0xFF, 0xFF));
}

/// BR-F-62 · NFR 접근성: 고대비면 시스템 색 (8가지 모두 시스템 색에서), 고대비가 아니면 시스템 색을 줘도
/// 라이트, 고대비인데 시스템 색이 없으면 라이트.
#[test]
fn high_contrast_uses_system_colors_only() {
    let system = system_colors();
    let high = ThemeInfo {
        high_contrast: true,
        ..ThemeInfo::default()
    };
    let p = palette(&high, Some(&system));
    assert_eq!(
        p.colors(),
        [
            system.window,
            system.window_text,
            system.gray_text,
            system.highlight,
            system.highlight_text,
            system.window_text,
            system.button_face,
            system.button_text,
            system.window,
            system.button_face,
            system.highlight,
            system.highlight,
        ]
    );
    assert_eq!(
        palette(&ThemeInfo::default(), Some(&system)),
        Palette::light(DEFAULT_ACCENT)
    );
    assert_eq!(palette(&high, None), Palette::light(DEFAULT_ACCENT));
}

/// BR-F-63 · AC-25-2 · 구현 세부 14: 앱이 그리는 색 12가지 (배경 · 글자 · 보조 글자 · 선택 · 선택 글자 ·
/// 구분선 · 배너 배경 · 배너 글자 · 바탕 단계 · 올림 · 누름 · 강조, U8 FR-33) 가 팔레트 한 곳에서 나오고, 검증용 팔레트 (TV-05) 로 바꾸면 모두 달라진다.
#[test]
fn the_palette_is_the_single_source_and_can_be_swapped() {
    let light = Palette::light(DEFAULT_ACCENT);
    assert_eq!(
        light.colors(),
        [
            light.background,
            light.text,
            light.secondary_text,
            light.selection,
            light.selection_text,
            light.separator,
            light.banner_background,
            light.banner_text,
            light.surface,
            light.hover,
            light.pressed,
            light.accent,
        ]
    );
    let swapped = Palette::verification().colors();
    for (i, (a, b)) in light.colors().iter().zip(swapped.iter()).enumerate() {
        assert_ne!(a, b, "color {i}");
    }
}

/// Win32 `COLORREF` (0x00BBGGRR) · DWM ARGB (0xAARRGGBB) 변환, 밝기.
#[test]
fn color_conversions() {
    let c = Rgb::new(0x12, 0x34, 0x56);
    assert_eq!(c.to_colorref(), 0x0056_3412);
    assert_eq!(Rgb::from_colorref(0xFF56_3412), c);
    assert_eq!(Rgb::from_argb(0x8012_3456), c);
    assert!(Rgb::new(0, 0, 0).luminance().abs() < f32::EPSILON);
    assert!((Rgb::new(0xFF, 0xFF, 0xFF).luminance() - 1.0).abs() < 1e-6);
}

/// U13 (FR-53): 테마 선택 · 다크 팔레트 · 고대비 우선.
#[test]
fn theme_mode_picks_dark_and_high_contrast_wins() {
    use winder_core::theme::{DEFAULT_ACCENT, Palette, SystemColors, ThemeMode};
    for mode in ThemeMode::ALL {
        assert_eq!(ThemeMode::from_name(mode.name()), Some(mode));
    }
    assert!(ThemeMode::System.is_dark(true) && !ThemeMode::System.is_dark(false));
    assert!(ThemeMode::Dark.is_dark(false) && !ThemeMode::Light.is_dark(true));
    let dark = ThemeInfo {
        dark: true,
        ..ThemeInfo::default()
    };
    let p = palette(&dark, None);
    assert_eq!(p, Palette::dark(DEFAULT_ACCENT));
    assert!(p.background.luminance() < 0.1 && p.text.luminance() > 0.8);
    let system = SystemColors {
        window: Rgb::new(0, 0, 0),
        ..SystemColors::default()
    };
    let high = ThemeInfo {
        dark: true,
        high_contrast: true,
        ..ThemeInfo::default()
    };
    assert_eq!(palette(&high, Some(&system)).background, system.window);
}
