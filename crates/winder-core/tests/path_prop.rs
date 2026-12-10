//! 경로 정규화 속성 기반 테스트 (M8, BR-F-45, 리뷰 M7 · Low).
//!
//! 멱등 (계획 M8 지정, PBT-04 권고) 과 BR-F-45 규칙에서 나온 불변 조건 (PBT-03): 결과 모양, 접두어는 한 번만
//! 제거, `..` 은 루트 위로 올라가지 않음, 비교는 대소문자 (단순 대문자) · 구분자 표기를 무시.

mod common;

use common::{any_path, drive_root, path_body, separator, tricky_path_text, unc_name};
use proptest::prelude::*;
use winder_core::path::{fold_case, normalize, paths_equal};

/// `C:` 처럼 ASCII 영문자 + `:` 로 시작하는 구간.
fn is_drive_like(segment: &str) -> bool {
    let b = segment.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// 정규화 결과의 루트 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    Unc,
    Drive,
    Rooted,
    Relative,
}

/// BR-F-45 결과 모양 (구현 세부 7 의 표기 포함):
/// `/` 없음, 빈 구간 없음 (연속 · 끝 구분자 없음), 드라이브 문자 대문자, `.` 구간은 드라이브 모양 상대
/// 경로 앞의 `.\` 뿐, `..` 구간은 상대 경로 맨 앞에만, 서버 이름이 `?` 인 UNC 는 `\\?\UNC\?` 표기.
fn check_shape(n: &str) -> Result<(), TestCaseError> {
    prop_assert!(!n.contains('/'), "slash in {:?}", n);
    let bytes = n.as_bytes();
    let (root, rest) = if let Some(rest) = n.strip_prefix(r"\\?\UNC\") {
        prop_assert!(rest == "?" || rest.starts_with("?\\"), "{:?}", n);
        (Root::Unc, rest)
    } else if let Some(rest) = n.strip_prefix(r"\\") {
        prop_assert!(rest != "?" && !rest.starts_with("?\\"), "{:?}", n);
        (Root::Unc, rest)
    } else if bytes.len() >= 3 && is_drive_like(n) && bytes[2] == b'\\' {
        prop_assert!(bytes[0].is_ascii_uppercase(), "lowercase drive in {:?}", n);
        (Root::Drive, &n[3..])
    } else if let Some(rest) = n.strip_prefix('\\') {
        (Root::Rooted, rest)
    } else {
        (Root::Relative, n)
    };
    let segments: Vec<&str> = if rest.is_empty() {
        Vec::new()
    } else {
        rest.split('\\').collect()
    };
    for (i, segment) in segments.iter().enumerate() {
        prop_assert!(!segment.is_empty(), "empty segment in {:?}", n);
        if *segment == "." {
            let escape = root == Root::Relative
                && i == 0
                && segments.get(1).is_some_and(|s| is_drive_like(s));
            prop_assert!(escape, "'.' segment in {:?}", n);
        }
        if *segment == ".." {
            let leading = root == Root::Relative && segments[..i].iter().all(|s| *s == "..");
            prop_assert!(leading, "'..' segment in {:?}", n);
        }
    }
    if root == Root::Relative {
        prop_assert!(
            !segments.first().is_some_and(|s| is_drive_like(s)),
            "drive-like relative path not escaped: {:?}",
            n
        );
    }
    Ok(())
}

/// 글자마다 대문자가 한 글자일 때만 바꾸는 단순 대문자 변환 (BR-F-45 비교 규칙의 시험용 구현).
fn simple_uppercase(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

fn flip_ascii_case(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect()
}

/// 경로 입력 공간 전체: 구조를 갖춘 경로 + 구조 문자만 섞은 경계 문자열 + 임의 유니코드 문자열.
fn path_input() -> BoxedStrategy<String> {
    prop_oneof![
        4 => any_path(),
        2 => tricky_path_text(),
        1 => any::<String>(),
    ]
    .boxed()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/path_prop.txt"))]

    /// 멱등 (BR-F-45, 리뷰 M7 · Low): `normalize(normalize(p)) == normalize(p)`.
    #[test]
    fn normalize_is_idempotent(path in path_input()) {
        let once = normalize(&path);
        prop_assert_eq!(normalize(&once), once.clone(), "input {:?}", path);
    }

    /// BR-F-45 결과 모양 (구분자 통일 · 빈 구간 · `.` · `..` 해석 · 끝 구분자 · 드라이브 문자 대문자).
    #[test]
    fn normalized_paths_have_the_rule_shape(path in path_input()) {
        check_shape(&normalize(&path))?;
    }

    /// BR-F-45 비교: 정규화 후 대소문자 무시. ASCII 대소문자 · 구분자 표기 · 정규화 여부가 달라도 같은 경로,
    /// 한 글자가 여러 글자로 바뀌는 변환 (ß → SS 등) 은 하지 않으므로 단순 대문자 표기와도 같다.
    #[test]
    fn comparison_ignores_case_and_separator_style(path in any_path()) {
        prop_assert!(paths_equal(&path, &flip_ascii_case(&path)));
        prop_assert!(paths_equal(&path, &path.replace('\\', "/")));
        prop_assert!(paths_equal(&path, &normalize(&path)));
        prop_assert!(paths_equal(&path, &simple_uppercase(&path)));
    }

    /// BR-F-45: `\\?\` · `\\?\UNC\` 접두어는 한 번만 제거 → 접두어를 붙인 경로와 같은 결과. `..` 은 루트
    /// (드라이브 `X:\`, UNC `\\서버\공유`) 위로 올라가지 않는다.
    #[test]
    fn prefixes_are_removed_once_and_dot_dot_stops_at_the_root(
        drive in drive_root(),
        server in unc_name(),
        share in unc_name(),
        sep in separator(),
        body in path_body(),
    ) {
        let drive_path = format!("{drive}{sep}{body}");
        let normalized = normalize(&drive_path);
        prop_assert_eq!(normalize(&format!(r"\\?\{drive_path}")), normalized.clone());
        let letter = drive.chars().next().unwrap_or('?').to_ascii_uppercase();
        prop_assert!(normalized.starts_with(&format!("{letter}:\\")), "{:?} -> {:?}", drive_path, normalized);

        let unc_path = format!(r"\\{server}\{share}{sep}{body}");
        let normalized = normalize(&unc_path);
        let verbatim = format!(r"\\?\UNC\{server}\{share}{sep}{body}");
        prop_assert_eq!(normalize(&verbatim), normalized.clone());
        let root = format!(r"\\{server}\{share}");
        prop_assert!(
            normalized == root || normalized.starts_with(&format!("{root}\\")),
            "{:?} -> {:?}",
            unc_path,
            normalized
        );
    }

    /// BR-F-45 단순 대문자 변환: 글자 수가 그대로 (한 글자 → 한 글자) 이고 두 번 해도 같다.
    #[test]
    fn case_folding_keeps_one_char_per_char(text in any::<String>()) {
        let folded = fold_case(&text);
        prop_assert_eq!(folded.chars().count(), text.chars().count());
        prop_assert_eq!(fold_case(&folded), folded.clone());
        prop_assert_eq!(folded, simple_uppercase(&text));
    }
}
