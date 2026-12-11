//! 테마 · 팔레트 속성 기반 테스트 (M8, PBT-02 · 03, BR-F-60 ~ 63).
//!
//! 색 변환 (`COLORREF` · ARGB ↔ `Rgb`) 왕복과 팔레트 선택 규칙 (고대비 = 시스템 색, 그 밖 = 라이트).

mod common;

use proptest::prelude::*;
use winder_core::theme::{Palette, Rgb, SystemColors, ThemeInfo, palette};

fn rgb() -> BoxedStrategy<Rgb> {
    any::<[u8; 3]>()
        .prop_map(|[r, g, b]| Rgb::new(r, g, b))
        .boxed()
}

fn system_colors() -> BoxedStrategy<SystemColors> {
    prop::collection::vec(rgb(), 7)
        .prop_map(|c| SystemColors {
            window: c[0],
            window_text: c[1],
            highlight: c[2],
            highlight_text: c[3],
            gray_text: c[4],
            button_face: c[5],
            button_text: c[6],
        })
        .boxed()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/theme_prop.txt"))]

    /// PBT-02: `Rgb` ↔ Win32 `COLORREF` (0x00BBGGRR, 상위 바이트 무시) · DWM ARGB (0xAARRGGBB, 알파 무시) 왕복,
    /// 밝기는 0 ~ 1.
    #[test]
    fn color_conversions_round_trip(color in rgb(), high in any::<u8>(), alpha in any::<u8>()) {
        let colorref = color.to_colorref();
        prop_assert_eq!(colorref >> 24, 0);
        prop_assert_eq!(Rgb::from_colorref(colorref), color);
        prop_assert_eq!(Rgb::from_colorref(colorref | (u32::from(high) << 24)), color);
        let argb = (u32::from(alpha) << 24)
            | (u32::from(color.r) << 16)
            | (u32::from(color.g) << 8)
            | u32::from(color.b);
        prop_assert_eq!(Rgb::from_argb(argb), color);
        prop_assert!((0.0..=1.0).contains(&color.luminance()));
    }

    /// BR-F-60 · 62 · 63: 고대비이고 시스템 색이 있으면 시스템 색 팔레트, 그 밖은 강조색을 선택 색으로 쓰는
    /// 라이트 팔레트 (제목 표시줄 설정은 팔레트를 바꾸지 않음). 선택 글자는 흰색 · 거의 검정 중 강조색 밝기에
    /// 맞는 쪽 (구현 세부 14).
    #[test]
    fn the_palette_follows_the_theme(
        accent in rgb(),
        high_contrast in any::<bool>(),
        accent_on_title_bar in any::<bool>(),
        system in proptest::option::of(system_colors()),
    ) {
        let theme = ThemeInfo { dark: false, accent, high_contrast, accent_on_title_bar };
        let chosen = palette(&theme, system.as_ref());
        match system {
            Some(colors) if high_contrast => prop_assert_eq!(chosen, Palette::high_contrast(&colors)),
            _ => {
                prop_assert_eq!(chosen, Palette::light(accent));
                prop_assert_eq!(chosen.selection, accent);
                let white = Rgb::new(0xFF, 0xFF, 0xFF);
                let expected_text = if accent.luminance() > 0.5 { chosen.text } else { white };
                prop_assert_eq!(chosen.selection_text, expected_text);
            }
        }
    }
}
