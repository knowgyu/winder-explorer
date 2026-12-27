//! 실행 단축키 조합 검증 예시 테스트 (M7). 대상: BR-F-47, AC-20-4, 구현 세부 6 (`win` 필드로 Win 조합 표현 ·
//! 거부). business-logic-model 7절: 입력 공간이 작아 PBT 대신 전수 테스트.

use winder_core::hotkey::{ComboError, HotkeyCombo, HotkeyKey};

/// 허용 키 전체 (60개): A ~ Z, 0 ~ 9, F1 ~ F24.
fn allowed_keys() -> Vec<HotkeyKey> {
    ('A'..='Z')
        .map(HotkeyKey::Letter)
        .chain((0..=9).map(HotkeyKey::Digit))
        .chain((1..=24).map(HotkeyKey::Function))
        .collect()
}

/// 전수: 수정 키 4종 (Ctrl · Alt · Shift · Win) 의 16가지 x 허용 키 60개. 허용 = Ctrl · Alt · Shift 중 2개 이상
/// (240개) 또는 Alt + 문자 · 숫자 (36개), Win 없음. Win 포함 = `WinKey`, 그 밖 = `TooFewModifiers`. 허용 조합만 표기 → 해석 왕복.
#[test]
fn every_modifier_combination_with_every_allowed_key() {
    let keys = allowed_keys();
    assert_eq!(keys.len(), 60);
    let mut allowed = 0;
    for mask in 0u8..16 {
        let (ctrl, alt, shift, win) = (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0, mask & 8 != 0);
        let modifiers = [ctrl, alt, shift].into_iter().filter(|&on| on).count();
        for &key in &keys {
            let combo = HotkeyCombo {
                ctrl,
                alt,
                shift,
                win,
                key,
            };
            let expected = if win {
                Err(ComboError::WinKey)
            } else if modifiers < 2 && (!alt || matches!(key, HotkeyKey::Function(_))) {
                Err(ComboError::TooFewModifiers)
            } else {
                Ok(())
            };
            assert_eq!(combo.validate(), expected, "{combo}");
            assert_eq!(
                combo.to_string().parse::<HotkeyCombo>(),
                expected.clone().map(|()| combo),
                "{combo}"
            );
            if expected.is_ok() {
                allowed += 1;
            }
        }
    }
    assert_eq!(allowed, 4 * 60 + 36);
}

/// BR-F-47: 기본 = Ctrl+Alt+E. 수정 키 없음 · 단일 수정 키 (모든 앱에서 그 조합을 빼앗음) · Win 조합 (Windows
/// 예약) 은 거부.
#[test]
fn the_default_is_ctrl_alt_e_and_the_named_rejections() {
    assert_eq!(
        HotkeyCombo::DEFAULT,
        HotkeyCombo {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            key: HotkeyKey::Letter('E'),
        }
    );
    assert_eq!(HotkeyCombo::DEFAULT.to_string(), "Ctrl+Alt+E");
    assert_eq!(HotkeyCombo::DEFAULT.validate(), Ok(()));
    for (text, error) in [
        ("E", ComboError::TooFewModifiers),
        ("Ctrl+E", ComboError::TooFewModifiers),
        ("Alt+F4", ComboError::TooFewModifiers),
        ("Shift+1", ComboError::TooFewModifiers),
        ("Ctrl+Ctrl+E", ComboError::TooFewModifiers),
        ("Win+E", ComboError::WinKey),
        ("Win+Ctrl+Alt+E", ComboError::WinKey),
        ("Windows+Shift+Alt+F1", ComboError::WinKey),
    ] {
        assert_eq!(text.parse::<HotkeyCombo>(), Err(error), "{text}");
    }
    for text in [
        "Ctrl+Alt+E",
        "Ctrl+Shift+F5",
        "Alt+Shift+0",
        "Ctrl+Alt+Shift+F24",
        "Ctrl+Alt+Z",
    ] {
        assert_eq!(
            text.parse::<HotkeyCombo>().map(|c| c.to_string()),
            Ok(text.to_owned())
        );
    }
}

/// BR-F-47: 키는 문자 (A ~ Z) · 숫자 (0 ~ 9) · F1 ~ F24 만. 범위 밖 = `InvalidKey`.
#[test]
fn keys_outside_letters_digits_and_f1_to_f24_are_invalid() {
    for key in [
        HotkeyKey::Letter('a'),
        HotkeyKey::Letter('1'),
        HotkeyKey::Letter('가'),
        HotkeyKey::Letter(' '),
        HotkeyKey::Digit(10),
        HotkeyKey::Function(0),
        HotkeyKey::Function(25),
    ] {
        assert!(!key.is_valid(), "{key:?}");
        let combo = HotkeyCombo {
            key,
            ..HotkeyCombo::DEFAULT
        };
        assert_eq!(combo.validate(), Err(ComboError::InvalidKey), "{key:?}");
    }
}

/// 조합 문자열 읽기 (설정 · 상주 실행 인수): 대소문자 · 공백 · 순서 무시, `control` · `windows` 이름, 오류 종류.
#[test]
fn combination_text_parsing() {
    for text in [" control + ALT + e ", "alt+ctrl+e", "E+Alt+Ctrl"] {
        assert_eq!(
            text.parse::<HotkeyCombo>(),
            Ok(HotkeyCombo::DEFAULT),
            "{text}"
        );
    }
    assert_eq!(
        "shift+ctrl+f12"
            .parse::<HotkeyCombo>()
            .map(|c| c.to_string()),
        Ok("Ctrl+Shift+F12".to_owned())
    );
    assert_eq!(
        "Ctrl+Alt".parse::<HotkeyCombo>(),
        Err(ComboError::MissingKey)
    );
    assert_eq!(
        "Ctrl+Alt+E+F".parse::<HotkeyCombo>(),
        Err(ComboError::MultipleKeys)
    );
    for (text, token) in [
        ("Ctrl+Alt+Space", "Space"),
        ("Ctrl+Alt+F25", "F25"),
        ("Ctrl+Alt+F0", "F0"),
        ("Ctrl+Alt+가", "가"),
        ("Ctrl++E", ""),
        ("", ""),
    ] {
        assert_eq!(
            text.parse::<HotkeyCombo>(),
            Err(ComboError::UnknownToken(token.to_owned())),
            "{text}"
        );
    }
}

/// AC-20-4: 거부 이유 안내 문구.
#[test]
fn rejection_messages_explain_the_rule() {
    assert_eq!(
        ComboError::TooFewModifiers.to_string(),
        "Alt+문자처럼 누르거나 Ctrl, Alt, Shift 중 두 개 이상을 함께 누르세요"
    );
    assert_eq!(
        ComboError::WinKey.to_string(),
        "Windows 키가 들어간 조합은 쓸 수 없어요"
    );
    assert_eq!(
        ComboError::InvalidKey.to_string(),
        "문자, 숫자, F1~F24 키만 쓸 수 있어요"
    );
    assert_eq!(
        ComboError::UnknownToken("Space".to_owned()).to_string(),
        "알 수 없는 키 이름이에요: Space"
    );
}

/// `RegisterHotKey` 가상 키 코드: 문자 = 0x41 ~ 0x5A, 숫자 = 0x30 ~ 0x39, F1 ~ F24 = 0x70 ~ 0x87.
#[test]
fn virtual_key_codes() {
    for (key, vk) in [
        (HotkeyKey::Letter('A'), 0x41),
        (HotkeyKey::Letter('Z'), 0x5A),
        (HotkeyKey::Digit(0), 0x30),
        (HotkeyKey::Digit(9), 0x39),
        (HotkeyKey::Function(1), 0x70),
        (HotkeyKey::Function(12), 0x7B),
        (HotkeyKey::Function(24), 0x87),
    ] {
        assert_eq!(key.vk(), vk, "{key:?}");
    }
}
