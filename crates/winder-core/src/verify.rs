//! 기술 검증 (TV-01 ~ TV-07) 결과 모델 · 보고서 형식 (debug 검증 메뉴, BR-F-75).
//!
//! 실행 (`Verify(TvId)` 작업, 측정) 은 `winder-app` · `winder-shell` 이 맡고, 여기는 결과 값과
//! markdown 한 절 만들기, 중앙값 계산만 둔다.

use std::fmt::Write as _;

use crate::log::format_utc_millis;

/// 검증 결과 파일 (`%LOCALAPPDATA%` 기준 상대 경로).
pub const VERIFICATION_LOG: &str = r"Winder\verify\verification-log.md";

/// 검증 항목.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TvId {
    /// TV-01 다크 모드에서 라이트 일관 · 제목 표시줄.
    Tv01,
    /// TV-02 실행 단축키 실행 · 원복.
    Tv02,
    /// TV-03 기본 보기 · 폴더 트리 · 메뉴 · 가속키 · 콜백 패닉 격리.
    Tv03,
    /// TV-04 콜드 스타트 첫 프레임 · 메모리.
    Tv04,
    /// TV-05 칼럼뷰 대용량 열 · 팔레트 교체 · 한글 입력 (U4 에서 U1 시험 패널 대체).
    Tv05,
    /// TV-06 휴지통 삭제 · 복원 · 실행 취소.
    Tv06,
    /// TV-07 응답 없는 경로의 UI 스레드 차단.
    Tv07,
    /// TV-08 분할 보기 레이아웃 · 활성 pane · pane 격리 (U5).
    Tv08,
}

impl TvId {
    /// 전체 항목.
    pub const ALL: [TvId; 8] = [
        TvId::Tv01,
        TvId::Tv02,
        TvId::Tv03,
        TvId::Tv04,
        TvId::Tv05,
        TvId::Tv06,
        TvId::Tv07,
        TvId::Tv08,
    ];

    /// `TV-01` 형식 번호.
    pub fn code(self) -> &'static str {
        match self {
            TvId::Tv01 => "TV-01",
            TvId::Tv02 => "TV-02",
            TvId::Tv03 => "TV-03",
            TvId::Tv04 => "TV-04",
            TvId::Tv05 => "TV-05",
            TvId::Tv06 => "TV-06",
            TvId::Tv07 => "TV-07",
            TvId::Tv08 => "TV-08",
        }
    }

    /// 제목.
    pub fn title(self) -> &'static str {
        match self {
            TvId::Tv01 => "다크 모드에서 라이트 일관 · 제목 표시줄",
            TvId::Tv02 => "실행 단축키 실행 · 원복",
            TvId::Tv03 => "기본 보기 · 폴더 트리 · 메뉴 · 가속키 · 콜백 패닉 격리",
            TvId::Tv04 => "콜드 스타트 첫 프레임 · 메모리",
            TvId::Tv05 => "칼럼뷰 대용량 열 · 팔레트 교체 · 한글 입력",
            TvId::Tv06 => "휴지통 삭제 · 복원 · 실행 취소",
            TvId::Tv07 => "응답 없는 경로의 UI 스레드 차단",
            TvId::Tv08 => "분할 보기 레이아웃 · 활성 pane · pane 격리",
        }
    }
}

/// 판정.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// 통과.
    Pass,
    /// 일부 통과.
    Partial,
    /// 실패.
    Fail,
    /// 자동 판정 불가 (눈으로 볼 항목, 사람 확인 필요).
    NeedsReview,
}

impl Outcome {
    /// 표기.
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Pass => "Pass",
            Outcome::Partial => "Partial",
            Outcome::Fail => "Fail",
            Outcome::NeedsReview => "확인 필요",
        }
    }
}

/// 검증 1회 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationResult {
    /// 항목.
    pub id: TvId,
    /// 판정.
    pub outcome: Outcome,
    /// 측정 (이름, 값).
    pub measurements: Vec<(String, String)>,
    /// 관찰 · 확인 목록.
    pub notes: Vec<String>,
}

impl VerificationResult {
    /// 빈 결과 (판정 = 확인 필요).
    pub fn new(id: TvId) -> Self {
        Self {
            id,
            outcome: Outcome::NeedsReview,
            measurements: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// 측정 추가.
    pub fn measure(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.measurements.push((name.into(), value.into()));
    }

    /// 관찰 추가.
    pub fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }
}

/// 보고서에 덧붙일 markdown 절 (실행 시각 포함, 표 칸의 `|` · 줄바꿈은 이스케이프).
pub fn render_section(result: &VerificationResult, at_ms: u64) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "\n## {} {} - {}\n\n- 실행 시각 (UTC): {}\n- 판정: {}\n",
        result.id.code(),
        result.id.title(),
        result.outcome.as_str(),
        format_utc_millis(at_ms),
        result.outcome.as_str()
    );
    if !result.measurements.is_empty() {
        out.push_str("\n| 측정 | 값 |\n| --- | --- |\n");
        for (name, value) in &result.measurements {
            let _ = writeln!(out, "| {} | {} |", escape_cell(name), escape_cell(value));
        }
    }
    if !result.notes.is_empty() {
        out.push('\n');
        for note in &result.notes {
            let _ = writeln!(out, "- {}", one_line(note));
        }
    }
    out
}

fn one_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn escape_cell(text: &str) -> String {
    one_line(text).replace('|', "\\|")
}

/// 중앙값 (빈 입력 = `None`). TV-04 첫 프레임 10회 판정용.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    Some(if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_escapes_cells_and_notes() {
        let mut result = VerificationResult::new(TvId::Tv04);
        result.outcome = Outcome::Pass;
        result.measure("first frame | median", "110.6 ms");
        result.note("line1\nline2");
        let text = render_section(&result, 0);
        assert!(text.contains("## TV-04 콜드 스타트 첫 프레임 · 메모리 - Pass"));
        assert!(text.contains("| first frame \\| median | 110.6 ms |"));
        assert!(text.contains("- line1 line2\n"));
    }

    #[test]
    fn median_of_odd_and_even_counts() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    }
}
