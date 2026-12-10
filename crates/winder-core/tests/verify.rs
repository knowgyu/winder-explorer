//! 기술 검증 결과 모델 · 보고서 형식 예시 테스트 (M7). 대상: BR-F-75 (결과 모델), TV-01 ~ 07 (구현 세부 15:
//! `TvId` 에 Tv07 포함), TV-04 중앙값 판정.

use winder_core::verify::{
    Outcome, TvId, VERIFICATION_LOG, VerificationResult, median, render_section,
};

/// 구현 세부 15: 검증 항목 7개 (TV-01 ~ TV-07, TV-07 = 응답 없는 경로).
#[test]
fn there_are_seven_verification_items() {
    let codes: Vec<&str> = TvId::ALL.iter().map(|id| id.code()).collect();
    assert_eq!(
        codes,
        [
            "TV-01", "TV-02", "TV-03", "TV-04", "TV-05", "TV-06", "TV-07", "TV-08"
        ]
    );
    assert!(TvId::ALL.iter().all(|id| !id.title().is_empty()));
    assert_eq!(TvId::Tv07.title(), "응답 없는 경로의 UI 스레드 차단");
    assert_eq!(VERIFICATION_LOG, r"Winder\verify\verification-log.md");
}

/// 새 결과 = 확인 필요 (눈으로 볼 항목), 측정 · 관찰 추가, 판정 표기.
#[test]
fn a_new_result_needs_review() {
    let mut result = VerificationResult::new(TvId::Tv02);
    assert_eq!(result.outcome, Outcome::NeedsReview);
    result.measure("입력 → 첫 프레임 중앙값", "108.8 ms");
    result.note("새 프로세스 3개");
    assert_eq!(
        result.measurements,
        vec![("입력 → 첫 프레임 중앙값".to_owned(), "108.8 ms".to_owned())]
    );
    assert_eq!(result.notes, vec!["새 프로세스 3개".to_owned()]);
    let names: Vec<&str> = [
        Outcome::Pass,
        Outcome::Partial,
        Outcome::Fail,
        Outcome::NeedsReview,
    ]
    .iter()
    .map(|o| o.as_str())
    .collect();
    assert_eq!(names, ["Pass", "Partial", "Fail", "확인 필요"]);
}

/// 보고서 절: 제목 · 실행 시각 (UTC) · 판정 · 측정 표 (`|` · 줄바꿈 이스케이프) · 관찰 목록 (한 줄).
#[test]
fn a_report_section_is_markdown_with_escaped_cells() {
    let mut result = VerificationResult::new(TvId::Tv04);
    result.outcome = Outcome::Pass;
    result.measure("첫 프레임 | 중앙값", "110.6 ms");
    result.measure("메모리", "45 MB\n(1 pane)");
    result.note("1줄\r\n2줄");
    assert_eq!(
        render_section(&result, 1_796_601_600_123),
        "\n## TV-04 콜드 스타트 첫 프레임 · 메모리 - Pass\n\n\
         - 실행 시각 (UTC): 2026-12-07T00:00:00.123Z\n\
         - 판정: Pass\n\
         \n| 측정 | 값 |\n| --- | --- |\n\
         | 첫 프레임 \\| 중앙값 | 110.6 ms |\n\
         | 메모리 | 45 MB (1 pane) |\n\
         \n- 1줄 2줄\n"
    );
    let empty = render_section(&VerificationResult::new(TvId::Tv01), 0);
    assert!(!empty.contains("| 측정 |"));
    assert!(empty.ends_with("- 판정: 확인 필요\n"));
}

/// TV-04 판정: 10회 중앙값 (짝수 = 가운데 두 값 평균, 빈 입력 = 없음).
#[test]
fn median_of_measurements() {
    assert_eq!(median(&[]), None);
    assert_eq!(median(&[5.0]), Some(5.0));
    assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    let ten = [
        120.0, 110.6, 98.0, 101.0, 130.0, 105.0, 99.0, 115.0, 108.0, 112.0,
    ];
    assert_eq!(median(&ten), Some((108.0 + 110.6) / 2.0));
}
