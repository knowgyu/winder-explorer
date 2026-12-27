//! 문자열 표 예시 테스트 (U2 N8). 대상: BR-N-57 · 58 · 60, AC-27-4 · AC-27-5 (표 전수). 표가 데이터라 PBT
//! 없이 모든 키를 확인한다 (business-logic-model 17절).

use std::collections::BTreeSet;

use winder_core::strings::{StrKey, placeholders, text, text_with};

/// BR-N-57 · AC-27-5: 모든 키의 문구가 비어 있지 않고 앞뒤 공백 없음.
#[test]
fn every_key_has_a_non_empty_text() {
    assert!(StrKey::ALL.len() > 50);
    for &key in StrKey::ALL {
        let value = text(key);
        assert!(!value.trim().is_empty(), "{key:?}");
        assert_eq!(value, value.trim(), "{key:?}");
    }
    let unique: BTreeSet<StrKey> = StrKey::ALL.iter().copied().collect();
    assert_eq!(unique.len(), StrKey::ALL.len());
}

/// BR-N-58: 자리 표시 = `{0}` ~ `{n-1}` 를 빠짐없이 (n = 매개변수 수), 그 밖의 중괄호 없음.
#[test]
fn placeholders_match_the_argument_count() {
    for &key in StrKey::ALL {
        let value = text(key);
        let found: BTreeSet<usize> = placeholders(value).into_iter().collect();
        let expected: BTreeSet<usize> = (0..key.args()).collect();
        assert_eq!(found, expected, "{key:?}: {value}");
        let braces = value.matches(['{', '}']).count();
        assert_eq!(braces, placeholders(value).len() * 2, "{key:?}: {value}");
    }
}

/// BR-N-58: `text_with` 는 자리 표시를 순서와 상관없이 번호대로 채운다.
#[test]
fn text_with_fills_placeholders_by_number() {
    assert_eq!(
        text_with(StrKey::StatusFiltered, &["3", "120"]),
        "전체 120개 중 3개 표시"
    );
    assert_eq!(
        text_with(StrKey::PathNotFound, &[r"C:\없음"]),
        r"'C:\없음' 경로를 찾을 수 없어요. 철자를 확인하고 다시 시도하세요."
    );
    assert_eq!(
        text_with(StrKey::LocationGone, &["USB (E:)"]),
        "'USB (E:)' 위치를 찾을 수 없어 상위 폴더로 이동했어요"
    );
    assert_eq!(text_with(StrKey::ThisPc, &[]), text(StrKey::ThisPc));
}

/// BR-N-04 · 08 · 33 · 61: 설계 문서에 적힌 문구 그대로 (AC-27-4 한국어 표).
#[test]
fn design_texts_are_in_the_table() {
    for (key, expected) in [
        (StrKey::ThisPc, "내 PC"),
        (StrKey::Desktop, "바탕 화면"),
        (StrKey::NavigationFailed, "폴더를 열지 못했어요: {0}"),
        (
            StrKey::NotIndexed,
            "Windows가 미리 정리해 두지 않은 폴더라 검색이 느릴 수 있어요",
        ),
        (StrKey::SearchResultsTitle, "검색 결과: {0}"),
        (StrKey::CrumbMenuLoading, "불러오는 중..."),
        (StrKey::CrumbMenuFailed, "폴더를 열 수 없음"),
        (StrKey::StatusItems, "{0}개 항목"),
        (StrKey::StatusSelected, "{0}개 선택"),
        (StrKey::StatusSearchResults, "검색 결과 {0}개"),
    ] {
        assert_eq!(text(key), expected, "{key:?}");
    }
}

/// U3 BR-O-40 · 41 (계획 Step O4): 명령 모음 버튼 7개 이름 · 도움말 (Windows 11 탐색기 순서), 새 폴더 이름,
/// 금지 문자 안내, 작업 시작 실패, 상태 표시줄 작업 수 = 문자열 표 전수.
#[test]
fn file_operation_texts_are_in_the_table() {
    for (key, expected) in [
        (StrKey::OpNewFolder, "새 폴더"),
        (StrKey::OpNewFolderTip, "새 폴더 만들기 (Ctrl+Shift+N)"),
        (StrKey::OpCut, "잘라내기"),
        (StrKey::OpCutTip, "잘라내기 (Ctrl+X)"),
        (StrKey::OpCopy, "복사"),
        (StrKey::OpCopyTip, "복사 (Ctrl+C)"),
        (StrKey::OpPaste, "붙여넣기"),
        (StrKey::OpPasteTip, "붙여넣기 (Ctrl+V)"),
        (StrKey::OpRename, "이름 바꾸기"),
        (StrKey::OpRenameTip, "이름 바꾸기 (F2)"),
        (StrKey::OpDelete, "삭제"),
        (StrKey::OpDeleteTip, "휴지통으로 삭제 (Delete)"),
        (StrKey::OpProperties, "속성"),
        (StrKey::OpPropertiesTip, "속성 (Alt+Enter)"),
        (StrKey::NewFolderName, "새 폴더"),
        (
            StrKey::NameForbidden,
            "파일 이름에 쓸 수 없는 문자예요: {0}",
        ),
        (StrKey::OpNotStarted, "파일 작업을 시작하지 못했어요: {0}"),
        (StrKey::StatusFileOps, "파일 작업 {0}건 진행 중"),
    ] {
        assert_eq!(text(key), expected, "{key:?}");
    }
    // 버튼 순서 = 표 정의 순서 (BR-O-41: 새 폴더 · 잘라내기 · 복사 · 붙여넣기 · 이름 바꾸기 · 삭제 · 속성).
    let buttons = [
        StrKey::OpNewFolder,
        StrKey::OpCut,
        StrKey::OpCopy,
        StrKey::OpPaste,
        StrKey::OpRename,
        StrKey::OpDelete,
        StrKey::OpProperties,
    ];
    assert!(buttons.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        text_with(StrKey::StatusFileOps, &["3"]),
        "파일 작업 3건 진행 중"
    );
}

/// U4 BR-C-59 (domain-entities 5절 `StrKey`): 칼럼뷰 · 미리보기 · 세부 정보 문구 = 문자열 표 전수.
#[test]
fn column_view_texts_are_in_the_table() {
    for (key, expected) in [
        (StrKey::ViewColumn, "칼럼"),
        (StrKey::ShowPreviewPane, "미리보기 창"),
        (StrKey::ShowDetailsPane, "세부 정보 창"),
        (StrKey::ColumnStateLoading, "불러오는 중..."),
        (StrKey::ColumnStateEmpty, "비어 있음"),
        (StrKey::ColumnStateFailed, "폴더를 열 수 없음"),
        (StrKey::PreviewUnavailable, "미리 볼 수 없어요"),
        (StrKey::PreviewManyItems, "{0}개 항목"),
        (
            StrKey::PreviewSelectFile,
            "파일을 선택하면 미리보기가 나와요",
        ),
        (StrKey::DetailsManySelected, "{0}개 항목 선택"),
    ] {
        assert_eq!(text(key), expected, "{key:?}");
    }
    assert_eq!(text_with(StrKey::PreviewManyItems, &["3"]), "3개 항목");
    assert_eq!(
        text_with(StrKey::DetailsManySelected, &["12"]),
        "12개 항목 선택"
    );
}
