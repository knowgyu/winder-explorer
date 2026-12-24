//! 테마 · 팔레트 (C-30, BR-F-60 ~ BR-F-63, AC-25-1 ~ AC-25-3).
//!
//! 앱이 그리는 모든 색의 단일 출처 (BR-F-63, AC-25-2): 색 상수는 이 파일에만 둔다
//! (`tools/check.ps1` 소스 검사). 1차 = 라이트 1종 (FR-18 재합의), 다크 · 사용자 테마 (FR-29) 는
//! 팔레트를 더해 교체한다. 고대비 테마면 시스템 색을 그대로 쓴다.

/// RGB 색.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    /// 빨강.
    pub r: u8,
    /// 초록.
    pub g: u8,
    /// 파랑.
    pub b: u8,
}

impl Rgb {
    /// 성분으로 만든다.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Win32 `COLORREF` (0x00BBGGRR) 에서 변환 (`GetSysColor` 결과 등).
    pub const fn from_colorref(c: u32) -> Self {
        Self {
            r: (c & 0xFF) as u8,
            g: ((c >> 8) & 0xFF) as u8,
            b: ((c >> 16) & 0xFF) as u8,
        }
    }

    /// Win32 `COLORREF` (0x00BBGGRR) 로 변환.
    pub const fn to_colorref(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }

    /// 0xAARRGGBB (DWM `ColorizationColor` · `AccentColor` 등) 에서 변환 (알파 무시).
    pub const fn from_argb(c: u32) -> Self {
        Self {
            r: ((c >> 16) & 0xFF) as u8,
            g: ((c >> 8) & 0xFF) as u8,
            b: (c & 0xFF) as u8,
        }
    }

    /// `other` 쪽으로 `t` (0 ~ 1) 만큼 섞은 색 (마우스 올림 번짐).
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let part = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self {
            r: part(self.r, other.r),
            g: part(self.g, other.g),
            b: part(self.b, other.b),
        }
    }

    /// 상대 밝기 근사 (0.0 ~ 1.0, Rec.709 가중치, 감마 보정 없음).
    pub fn luminance(self) -> f32 {
        (0.2126 * f32::from(self.r) + 0.7152 * f32::from(self.g) + 0.0722 * f32::from(self.b))
            / 255.0
    }
}

/// Windows 기본 강조색 (강조색을 읽지 못할 때).
pub const DEFAULT_ACCENT: Rgb = Rgb::new(0x00, 0x67, 0xC0);

/// 제목 표시줄 닫기 단추 마우스 올림 바탕 · 글자 (Windows 11 캡션 단추와 같은 색, 테마 무관, U18).
pub const CAPTION_CLOSE_HOVER: Rgb = Rgb::new(0xC4, 0x2B, 0x1C);
/// 닫기 단추 마우스 올림 글자.
pub const CAPTION_CLOSE_TEXT: Rgb = Rgb::new(0xFF, 0xFF, 0xFF);

/// 테마 선택 (U13 FR-53, 설정 `[general] theme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    /// Windows "앱 모드" 설정 따르기.
    #[default]
    System,
    /// 라이트.
    Light,
    /// 다크.
    Dark,
}

impl ThemeMode {
    /// 모든 값 (설정 창 목록 순서).
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    /// 파일 이름.
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// 이름 → 값.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }

    /// 다크로 그리는지 (`system_dark` = Windows 앱 모드가 다크).
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// 테마 판정 입력 (BR-F-60 ~ 62, U13 FR-53).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeInfo {
    /// 다크로 그림 (테마 선택 + Windows 앱 모드로 정함, 고대비면 무시).
    pub dark: bool,
    /// 시스템 강조색.
    pub accent: Rgb,
    /// 고대비 테마 사용 중 (시스템 색 사용, Mica 끔, BR-F-62).
    pub high_contrast: bool,
    /// "제목 표시줄 및 창 테두리에 강조색 표시" 켜짐 (BR-F-60: 켜면 강조색, 끄면 라이트).
    pub accent_on_title_bar: bool,
}

impl Default for ThemeInfo {
    fn default() -> Self {
        Self {
            dark: false,
            accent: DEFAULT_ACCENT,
            high_contrast: false,
            accent_on_title_bar: false,
        }
    }
}

/// `HKCU\Software\Microsoft\Windows\DWM` 의 `ColorPrevalence` 값 → 제목 표시줄 강조색 여부
/// (BR-F-60). 1 (0 이 아닌 값) = 켜짐, 0 · 값 없음 = 꺼짐.
pub fn accent_on_title_bar(color_prevalence: Option<u32>) -> bool {
    color_prevalence.is_some_and(|v| v != 0)
}

/// 고대비용 시스템 색 (`GetSysColor`, 호출 측이 채움).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SystemColors {
    /// `COLOR_WINDOW`.
    pub window: Rgb,
    /// `COLOR_WINDOWTEXT`.
    pub window_text: Rgb,
    /// `COLOR_HIGHLIGHT`.
    pub highlight: Rgb,
    /// `COLOR_HIGHLIGHTTEXT`.
    pub highlight_text: Rgb,
    /// `COLOR_GRAYTEXT`.
    pub gray_text: Rgb,
    /// `COLOR_BTNFACE`.
    pub button_face: Rgb,
    /// `COLOR_BTNTEXT`.
    pub button_text: Rgb,
}

/// 앱이 그리는 색 묶음 (칼럼뷰 · 배너 · 상태 표시줄 · 툴바, AC-25-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Palette {
    /// 배경.
    pub background: Rgb,
    /// 글자.
    pub text: Rgb,
    /// 보조 글자 (크기 · 날짜 · 상태 표시줄).
    pub secondary_text: Rgb,
    /// 선택 배경.
    pub selection: Rgb,
    /// 선택 글자.
    pub selection_text: Rgb,
    /// 구분선.
    pub separator: Rgb,
    /// 배너 배경.
    pub banner_background: Rgb,
    /// 배너 글자.
    pub banner_text: Rgb,
    /// 바탕 단계 1 (명령 모음 · 머리 줄 · 상태 표시줄, FR-33: 영역 구분 = 선보다 바탕 단계).
    pub surface: Rgb,
    /// 단추 마우스 올림 바탕 (FR-34).
    pub hover: Rgb,
    /// 단추 누름 바탕 (FR-34).
    pub pressed: Rgb,
    /// 강조색 (키보드 포커스 테두리 · 활성 표시, FR-33).
    pub accent: Rgb,
}

/// 디자인 기준 값 (FR-33, DIP). 간격은 [`tokens::SPACE`] 의 배수.
pub mod tokens {
    /// 간격 단위.
    pub const SPACE: i32 = 4;
    /// 컨트롤 (단추 · 입력 상자) 모서리 반지름.
    pub const RADIUS_CONTROL: i32 = 4;
    /// 카드 · 창 안 영역 모서리 반지름.
    pub const RADIUS_CARD: i32 = 8;
    /// 키보드 포커스 테두리 두께.
    pub const FOCUS_STROKE: i32 = 2;
}

const WHITE: Rgb = Rgb::new(0xFF, 0xFF, 0xFF);
const NEAR_BLACK: Rgb = Rgb::new(0x1A, 0x1A, 0x1A);

impl Palette {
    /// 활성 행의 바탕. 고대비에서는 시스템 단추 색을 유지한다.
    pub fn active_row(&self) -> Rgb {
        if self.surface == self.background {
            return self.hover;
        }
        let weight: u32 = if self.background.luminance() > 0.5 {
            12
        } else {
            25
        };
        let mix =
            |b: u8, a: u8| ((u32::from(b) * (100 - weight) + u32::from(a) * weight) / 100) as u8;
        Rgb::new(
            mix(self.background.r, self.accent.r),
            mix(self.background.g, self.accent.g),
            mix(self.background.b, self.accent.b),
        )
    }

    /// 1차 라이트 팔레트 (BR-F-60). 선택 = 강조색, 선택 글자 = 강조색 밝기에 맞춘 흰색 · 검정.
    pub fn light(accent: Rgb) -> Self {
        Self {
            background: WHITE,
            text: NEAR_BLACK,
            secondary_text: Rgb::new(0x5D, 0x5D, 0x5D),
            selection: accent,
            selection_text: if accent.luminance() > 0.5 {
                NEAR_BLACK
            } else {
                WHITE
            },
            separator: Rgb::new(0xE5, 0xE5, 0xE5),
            banner_background: Rgb::new(0xFF, 0xF4, 0xCE),
            banner_text: NEAR_BLACK,
            surface: Rgb::new(0xF7, 0xF7, 0xF7),
            hover: Rgb::new(0xEA, 0xEA, 0xEA),
            pressed: Rgb::new(0xDD, 0xDD, 0xDD),
            accent,
        }
    }

    /// 다크 팔레트 (U13 FR-53, Windows 11 탐색기 다크 색 기준).
    pub fn dark(accent: Rgb) -> Self {
        Self {
            background: Rgb::new(0x19, 0x19, 0x19),
            text: Rgb::new(0xF2, 0xF2, 0xF2),
            secondary_text: Rgb::new(0xA8, 0xA8, 0xA8),
            selection: accent,
            selection_text: if accent.luminance() > 0.5 {
                NEAR_BLACK
            } else {
                WHITE
            },
            separator: Rgb::new(0x33, 0x33, 0x33),
            banner_background: Rgb::new(0x43, 0x35, 0x19),
            banner_text: Rgb::new(0xF2, 0xF2, 0xF2),
            surface: Rgb::new(0x20, 0x20, 0x20),
            hover: Rgb::new(0x2D, 0x2D, 0x2D),
            pressed: Rgb::new(0x38, 0x38, 0x38),
            accent,
        }
    }

    /// 고대비 팔레트 = 시스템 색 (NFR 5절 접근성, BR-F-62).
    pub fn high_contrast(system: &SystemColors) -> Self {
        Self {
            background: system.window,
            text: system.window_text,
            secondary_text: system.gray_text,
            selection: system.highlight,
            selection_text: system.highlight_text,
            separator: system.window_text,
            banner_background: system.button_face,
            banner_text: system.button_text,
            surface: system.window,
            hover: system.button_face,
            pressed: system.highlight,
            accent: system.highlight,
        }
    }

    /// 팔레트 교체 확인용 (TV-05, debug 검증 메뉴): 모든 색이 라이트 팔레트와 다르다.
    pub fn verification() -> Self {
        Self {
            background: Rgb::new(0xFF, 0xF0, 0xF5),
            text: Rgb::new(0x00, 0x33, 0x66),
            secondary_text: Rgb::new(0x66, 0x33, 0x99),
            selection: Rgb::new(0x2E, 0x8B, 0x57),
            selection_text: Rgb::new(0xFF, 0xFF, 0xE0),
            separator: Rgb::new(0xFF, 0x8C, 0x00),
            banner_background: Rgb::new(0xE0, 0xFF, 0xFF),
            banner_text: Rgb::new(0x8B, 0x00, 0x00),
            surface: Rgb::new(0xF0, 0xFF, 0xF0),
            hover: Rgb::new(0xFF, 0xE4, 0xB5),
            pressed: Rgb::new(0xDA, 0x70, 0xD6),
            accent: Rgb::new(0x80, 0x00, 0x80),
        }
    }

    /// 모든 색 (교체 확인 · 시험용, 필드 순서).
    pub fn colors(&self) -> [Rgb; 12] {
        [
            self.background,
            self.text,
            self.secondary_text,
            self.selection,
            self.selection_text,
            self.separator,
            self.banner_background,
            self.banner_text,
            self.surface,
            self.hover,
            self.pressed,
            self.accent,
        ]
    }
}

/// 테마 → 팔레트 (BR-F-60 · 62 · 63, U13 FR-53). 고대비이고 시스템 색이 있으면 시스템 색, 다크면 다크,
/// 아니면 라이트.
pub fn palette(theme: &ThemeInfo, system: Option<&SystemColors>) -> Palette {
    match system {
        Some(colors) if theme.high_contrast => Palette::high_contrast(colors),
        _ if theme.dark => Palette::dark(theme.accent),
        _ => Palette::light(theme.accent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_setting_has_three_inputs() {
        assert!(!accent_on_title_bar(None));
        assert!(!accent_on_title_bar(Some(0)));
        assert!(accent_on_title_bar(Some(1)));
    }

    #[test]
    fn light_palette_uses_the_accent_and_readable_selection_text() {
        let dark_accent = palette(&ThemeInfo::default(), None);
        assert_eq!(dark_accent.selection, DEFAULT_ACCENT);
        assert_eq!(dark_accent.selection_text, WHITE);
        let pale = Palette::light(Rgb::new(0xFF, 0xD7, 0x00));
        assert_eq!(pale.selection_text, NEAR_BLACK);
    }

    #[test]
    fn high_contrast_uses_system_colors_only() {
        let system = SystemColors {
            window: Rgb::new(0, 0, 0),
            window_text: Rgb::new(0xFF, 0xFF, 0),
            highlight: Rgb::new(0, 0xFF, 0xFF),
            highlight_text: Rgb::new(0, 0, 0),
            gray_text: Rgb::new(0x80, 0x80, 0x80),
            button_face: Rgb::new(0, 0, 0),
            button_text: Rgb::new(0xFF, 0xFF, 0xFF),
        };
        let theme = ThemeInfo {
            high_contrast: true,
            ..ThemeInfo::default()
        };
        let p = palette(&theme, Some(&system));
        assert_eq!(p.background, system.window);
        assert_eq!(p.selection, system.highlight);
        assert_eq!(
            palette(&ThemeInfo::default(), Some(&system)),
            Palette::light(DEFAULT_ACCENT)
        );
    }

    #[test]
    fn verification_palette_differs_everywhere() {
        let light = Palette::light(DEFAULT_ACCENT).colors();
        let swapped = Palette::verification().colors();
        assert!(light.iter().zip(swapped.iter()).all(|(a, b)| a != b));
    }

    #[test]
    fn colorref_round_trip() {
        let c = Rgb::new(0x12, 0x34, 0x56);
        assert_eq!(c.to_colorref(), 0x0056_3412);
        assert_eq!(Rgb::from_colorref(c.to_colorref()), c);
        assert_eq!(Rgb::from_argb(0xFF12_3456), c);
    }
}
