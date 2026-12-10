//! 주소 입력 분류 속성 기반 테스트 (U2 N9, business-logic-model 17절 P-07, BR-N-01, PBT-03 오라클, PBT-04
//! 권고).

mod common;

use proptest::prelude::*;
use winder_core::address::{
    CompletionScope, DriveKind, DriveKinds, InputKind, classify, clean, completion_scope,
};

proptest! {
    #![proptest_config(common::config("proptest-regressions/address_prop.txt"))]

    /// P-07: 분류별 생성기 (공백 · 따옴표 감싸기 포함) 의 생성 분류 = 결과 분류, 환경 변수 표시 = 생성 정답,
    /// 정리는 멱등이고 정리한 입력의 분류도 같다.
    #[test]
    fn classification_matches_the_generated_kind(case in common::address_case()) {
        let classified = classify(&case.input);
        prop_assert_eq!(classified.kind, case.kind, "{:?}", case.input);
        prop_assert_eq!(classified.has_env, case.has_env, "{:?}", case.input);
        let once = clean(&case.input);
        prop_assert_eq!(clean(once), once);
        prop_assert_eq!(classified.text, once);
        prop_assert_eq!(classify(once).kind, case.kind);
    }

    /// BR-N-09 (P-07 연계): `shell:` · `file:` · 다른 스킴 · 빈 입력은 어떤 드라이브 표 · 기준에서도 완성 없음,
    /// UNC 는 항상 완성 없음 (네트워크).
    #[test]
    fn non_path_inputs_never_complete(
        case in common::address_case(),
        local in any::<bool>(),
    ) {
        let mut drives = DriveKinds::new();
        for letter in 'A'..='Z' {
            drives.set(letter, if local { DriveKind::Local } else { DriveKind::Remote });
        }
        let scope = completion_scope(&case.input, Some(r"C:\base"), &drives, |_| None);
        match case.kind {
            InputKind::Empty
            | InputKind::ShellName
            | InputKind::FileUri
            | InputKind::OtherUri
            | InputKind::Unc => prop_assert_eq!(scope, CompletionScope::Off),
            InputKind::Absolute | InputKind::Relative => {
                if !local {
                    prop_assert_eq!(scope, CompletionScope::Off);
                }
            }
        }
    }
}
