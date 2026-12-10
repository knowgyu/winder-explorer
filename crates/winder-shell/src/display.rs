//! 표시 옵션 (LC-23 DisplayOptionsSync 의 셸 API 부분, BR-N-25 · 26, AC-03-4, NFR-07 · NFR-13).
//!
//! 숨긴 항목 · 파일 확장명 · 보호된 운영 체제 파일 = Windows 전역 설정 (탐색기 · 다른 Winder 창 · 파일
//! 대화상자와 공유). 읽기 · 쓰기 모두 `SHGetSetSettings` 만 쓴다 (Winder 의 레지스트리 직접 쓰기 없음,
//! Windows 가 자기 위치에 저장하고 변경 알림을 방송). UI 스레드의 짧은 호출.
//!
//! 쓰기 ([`write_display_option`]) 는 전역 설정을 바꾼다: 자동 시험은 읽기만 하고, 쓰기 왕복은 검증 단계
//! (계획 N30) 에서 사용자에게 알린 뒤 1회, [`DisplayRestore`] 로 원래 값을 복원한다. 결과 타입은 shell 지역
//! 타입이고 Phase C 에서 core `DisplayOptions` · `DisplayOption` 으로 연결한다.

use windows::Win32::UI::Shell::{
    SHELLSTATEA, SHGetSetSettings, SSF_MASK, SSF_SHOWALLOBJECTS, SSF_SHOWEXTENSIONS,
    SSF_SHOWSUPERHIDDEN,
};

/// `SHELLSTATE` 첫 비트 필드의 위치 (shlobj.h 선언 순서: `fShowAllObjects` = 0, `fShowExtensions` = 1,
/// `fShowSuperHidden` = 15).
const SHOW_ALL_OBJECTS_BIT: i32 = 1 << 0;
const SHOW_EXTENSIONS_BIT: i32 = 1 << 1;
const SHOW_SUPER_HIDDEN_BIT: i32 = 1 << 15;

/// 표시 옵션 사본 (shell 지역 타입 → Phase C 에서 core `DisplayOptions`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShellDisplayOptions {
    /// 숨긴 항목 표시.
    pub show_hidden: bool,
    /// 파일 확장명 표시.
    pub show_extensions: bool,
    /// 보호된 운영 체제 파일 표시 (읽기만, BR-N-26).
    pub show_protected_os: bool,
}

impl ShellDisplayOptions {
    /// `SHELLSTATE` 첫 비트 필드 → 표시 옵션.
    pub fn from_bits(bits: i32) -> Self {
        Self {
            show_hidden: bits & SHOW_ALL_OBJECTS_BIT != 0,
            show_extensions: bits & SHOW_EXTENSIONS_BIT != 0,
            show_protected_os: bits & SHOW_SUPER_HIDDEN_BIT != 0,
        }
    }

    /// 토글 대상 1개의 값.
    pub fn get(&self, toggle: DisplayToggle) -> bool {
        match toggle {
            DisplayToggle::Hidden => self.show_hidden,
            DisplayToggle::Extensions => self.show_extensions,
        }
    }
}

/// 토글할 수 있는 표시 옵션 (shell 지역 타입 → Phase C 에서 core `DisplayOption`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayToggle {
    /// 숨긴 항목.
    Hidden,
    /// 파일 확장명.
    Extensions,
}

impl DisplayToggle {
    /// 토글 대상 전체.
    pub const ALL: [DisplayToggle; 2] = [DisplayToggle::Hidden, DisplayToggle::Extensions];

    fn mask(self) -> SSF_MASK {
        match self {
            Self::Hidden => SSF_SHOWALLOBJECTS,
            Self::Extensions => SSF_SHOWEXTENSIONS,
        }
    }

    fn bit(self) -> i32 {
        match self {
            Self::Hidden => SHOW_ALL_OBJECTS_BIT,
            Self::Extensions => SHOW_EXTENSIONS_BIT,
        }
    }
}

/// 표시 옵션 읽기 (첫 프레임 뒤 1회 + `WM_SETTINGCHANGE` 묶음마다, BR-N-26).
pub fn read_display_options() -> ShellDisplayOptions {
    let mut state = SHELLSTATEA::default();
    let mask = SSF_MASK(SSF_SHOWALLOBJECTS.0 | SSF_SHOWEXTENSIONS.0 | SSF_SHOWSUPERHIDDEN.0);
    // SAFETY: 지역 SHELLSTATEA (읽기 결과를 받음), 읽기 (bSet = false).
    unsafe { SHGetSetSettings(Some(&raw mut state), mask, false) };
    ShellDisplayOptions::from_bits(state._bitfield1)
}

/// 표시 옵션 1개 쓰기 (BR-N-25, `Effect::WriteDisplayOption`). Windows 전역 설정을 바꾼다 (모듈 설명 참고).
/// 마스크로 그 필드만 쓰고, 레지스트리는 직접 건드리지 않는다.
pub fn write_display_option(toggle: DisplayToggle, value: bool) {
    let mut state = SHELLSTATEA::default();
    if value {
        state._bitfield1 = toggle.bit();
    }
    // SAFETY: 지역 SHELLSTATEA (마스크로 고른 필드 1개만 읽힘), 쓰기 (bSet = true).
    unsafe { SHGetSetSettings(Some(&raw mut state), toggle.mask(), true) };
}

/// 쓰기 왕복용 복원 guard (N30): 만들 때 현재 값을 읽어 두고, 버릴 때 (패닉 unwind 포함) 바뀐 토글만 원래
/// 값으로 되돌린다.
#[derive(Debug)]
pub struct DisplayRestore {
    original: ShellDisplayOptions,
}

impl DisplayRestore {
    /// 현재 값을 읽어 둔다.
    pub fn capture() -> Self {
        Self {
            original: read_display_options(),
        }
    }

    /// 읽어 둔 원래 값.
    pub fn original(&self) -> ShellDisplayOptions {
        self.original
    }
}

impl Drop for DisplayRestore {
    fn drop(&mut self) {
        let now = read_display_options();
        for toggle in DisplayToggle::ALL {
            let original = self.original.get(toggle);
            if now.get(toggle) != original {
                write_display_option(toggle, original);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_follow_the_shellstate_field_order() {
        assert_eq!(
            ShellDisplayOptions::from_bits(0),
            ShellDisplayOptions::default()
        );
        let all = ShellDisplayOptions::from_bits(0b1000_0000_0000_0011);
        assert!(all.show_hidden && all.show_extensions && all.show_protected_os);
        let hidden_only = ShellDisplayOptions::from_bits(0b1);
        assert!(hidden_only.get(DisplayToggle::Hidden));
        assert!(!hidden_only.get(DisplayToggle::Extensions));
        // 다른 필드 (fNoConfirmRecycle = 2, fShowSysFiles = 3) 는 무시.
        assert_eq!(
            ShellDisplayOptions::from_bits(0b1100),
            ShellDisplayOptions::default()
        );
        assert_eq!(DisplayToggle::Hidden.mask(), SSF_SHOWALLOBJECTS);
        assert_eq!(DisplayToggle::Extensions.bit(), SHOW_EXTENSIONS_BIT);
    }
}
