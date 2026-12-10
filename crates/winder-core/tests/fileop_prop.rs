//! 파일 조작 순수 판정 속성 기반 테스트 (U3 계획 Step O5, business-logic-model 11절 P-01 · P-02 · P-04,
//! AC-04-5 · AC-06-2, PBT-02 · 03 · 07 · 08).
//!
//! - P-01 `flags_for` (BR-O-05 ~ 07): 임의 조작 종류 (이름 바꾸기 새 이름 포함) x 임의 확인 설정의 불변 조건
//! - P-02 `check_name` (BR-O-16): 임의 문자열의 불변 조건 (멱등 · 결정적) + 생성 때 정한 정답 ([`common::NameCase`])
//! - P-04 `command_states` (BR-O-42): 규칙 표를 그대로 옮긴 단순 모델과 같음

mod common;

use proptest::prelude::*;
use winder_core::fileop::{
    CommandStates, FORBIDDEN_NAME_CHARS, FileOpKind, NameCheck, check_name, command_states,
    flags_for,
};

proptest! {
    #![proptest_config(common::config("proptest-regressions/fileop_prop.txt"))]

    /// P-01: 실행 취소 합류 ⇔ 영구 삭제가 아님, 휴지통 ⇔ 휴지통 삭제, 확인 생략 ⇔ 휴지통 삭제 ∧ 확인 설정 꺼짐
    /// (영구 삭제는 확인 생략 없음), 영구 삭제 경고 ⇔ 휴지통 삭제, 충돌 시 이름 변경 ⇔ 새 폴더. 진행률 숨김 ·
    /// 오류 UI 숨김은 플래그 자체가 없다 (`OpFlags` 필드 없음).
    #[test]
    fn flags_keep_the_table_invariants(kind in common::file_op_kind(), confirm in common::delete_confirm()) {
        let flags = flags_for(&kind, confirm);
        let recycle = kind == FileOpKind::Recycle;
        let permanent = kind == FileOpKind::DeletePermanent;
        prop_assert_eq!(flags.allow_undo, !permanent);
        prop_assert_eq!(flags.add_undo_record, !permanent);
        prop_assert_eq!(flags.recycle, recycle);
        prop_assert_eq!(flags.no_confirmation, recycle && !confirm.confirm_recycle);
        prop_assert!(!(permanent && flags.no_confirmation));
        prop_assert_eq!(flags.want_nuke_warning, recycle);
        prop_assert_eq!(flags.rename_on_collision, kind == FileOpKind::NewFolder);
        // 이름 바꾸기의 새 이름은 플래그에 영향 없음.
        if let FileOpKind::Rename { .. } = kind {
            let other = FileOpKind::Rename { new_name: String::new() };
            prop_assert_eq!(flags, flags_for(&other, confirm));
        }
    }

    /// P-02 (불변 조건): `Ok(n)` ⇒ n 은 앞뒤 공백 없음 · 비어 있지 않음 · 금지 · 제어 문자 없음 · 다시 검사해도
    /// `Ok(n)` (멱등). `Forbidden(c)` ⇒ c 는 금지 · 제어 문자이고 입력에 있음. `Empty` ⇒ 입력이 공백뿐. 같은 입력 =
    /// 같은 결과.
    #[test]
    fn check_name_results_keep_their_invariants(text in common::name_text()) {
        let result = check_name(&text);
        prop_assert_eq!(&result, &check_name(&text));
        let bad = |c: char| c.is_control() || FORBIDDEN_NAME_CHARS.contains(&c);
        match &result {
            NameCheck::Ok(name) => {
                prop_assert!(!name.is_empty());
                prop_assert_eq!(name.as_str(), name.trim());
                prop_assert!(!name.chars().any(bad), "{:?}", name);
                prop_assert!(text.contains(name.as_str()));
                prop_assert_eq!(check_name(name), result.clone());
            }
            NameCheck::Forbidden(c) => {
                prop_assert!(bad(*c));
                prop_assert!(text.contains(*c));
            }
            NameCheck::Empty => prop_assert!(text.trim().is_empty(), "{:?}", text),
        }
    }

    /// P-02 (오라클): 공백 + 이름 + 공백 = `Ok(이름)`, 공백뿐 = `Empty`, 금지 · 제어 문자가 있으면
    /// `Forbidden(처음 나온 것)` (앞뒤 공백 제거보다 먼저).
    #[test]
    fn check_name_matches_the_generated_answer(case in common::name_case()) {
        prop_assert_eq!(check_name(&case.text), case.expected);
    }

    /// P-04: 버튼 활성 = 규칙 표 (붙여넣기 ⇔ 파일 형식 ∧ 붙여넣기 받음, 잘라내기 · 복사 · 삭제 · 이름 바꾸기 ⇔
    /// 선택 ≥ 1, 새 폴더 ⇔ 파일 시스템 폴더, 속성 = 항상).
    #[test]
    fn command_states_match_the_rule_table(
        count in common::selection_count(),
        clipboard in common::clipboard_state(),
        caps in common::folder_caps(),
    ) {
        let selected = count >= 1;
        let model = CommandStates {
            new_folder: caps.file_system,
            cut: selected,
            copy: selected,
            paste: clipboard.has_files && caps.accepts_paste,
            rename: selected,
            delete: selected,
            properties: true,
        };
        prop_assert_eq!(command_states(count, clipboard, caps), model);
    }
}
