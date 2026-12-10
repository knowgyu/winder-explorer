//! 지원 OS 판정 (NFR-12, BR-F-04, AC-34-2).

/// 지원하는 가장 낮은 빌드 = Windows 11 22H2.
pub const MIN_SUPPORTED_BUILD: u32 = 22621;

use crate::strings::{StrKey, text};

/// 지원하지 않는 OS 안내 문구 (BR-F-04). 안내 후 종료 코드 2 ([`crate::startup::ExitCode::UnsupportedOs`]).
/// 문구 = 문자열 표 [`StrKey::UnsupportedOs`] (BR-N-60).
pub const UNSUPPORTED_OS_MESSAGE: &str = text(StrKey::UnsupportedOs);

/// OS 빌드 번호 (`RtlGetVersion`) 지원 여부.
pub fn is_supported_build(build: u32) -> bool {
    build >= MIN_SUPPORTED_BUILD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_boundary() {
        assert!(!is_supported_build(22620));
        assert!(is_supported_build(22621));
        assert!(is_supported_build(26300));
    }
}
