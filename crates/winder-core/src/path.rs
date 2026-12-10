//! Windows 경로 정규화 · 비교 (BR-F-45, 리뷰 M7 · Low).
//!
//! 파일 시스템에 묻지 않는 문자열 처리만 한다. 상대 경로의 절대 경로화 · 환경 변수 확장은 호출 측
//! (`winder-shell`) 이 먼저 한다.

/// 경로 정규화 (BR-F-45). 모든 입력에서 멱등: `normalize(&normalize(p)) == normalize(p)`.
///
/// - 구분자 `/` → `\`, 빈 구간 (연속 구분자) · `.` 구간 제거, `..` 해석 (루트 위로 올라가지 않음)
/// - 맨 앞의 `\\?\UNC\` · `\\?\` 접두어는 한 번만 제거 (`UNC` 는 대소문자 무시)
/// - 드라이브 문자 대문자, 끝 구분자 제거 (루트 `C:\` 는 유지), 드라이브 뒤에 구분자가 없으면 붙임
/// - UNC 는 `\\server\share` 까지를 루트로 보고 `..` 로 지우지 않음
///
/// 멱등을 위한 표기 규칙: 결과가 다시 접두어나 드라이브로 읽히지 않게, 서버 이름이 `?` 인 UNC 는
/// `\\?\UNC\?\...` 로, 첫 구간이 드라이브 모양 (`C:`) 인 상대 경로는 `.\C:...` 로 쓴다.
pub fn normalize(path: &str) -> String {
    let unified = path.replace('/', "\\");
    let (root, rest) = split_root(&unified);
    let (prefix_len, keep_dots_above_root) = match root {
        Root::Unc => (2, false),
        Root::Drive(_) | Root::Rooted => (0, false),
        Root::Relative => (0, true),
    };
    let mut segments: Vec<&str> = Vec::new();
    for segment in rest.split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                let can_pop = segments.len() > prefix_len && segments.last() != Some(&"..");
                if can_pop {
                    segments.pop();
                } else if keep_dots_above_root {
                    segments.push("..");
                }
            }
            other => segments.push(other),
        }
    }
    let joined = segments.join("\\");
    match root {
        Root::Unc if segments.first() == Some(&"?") => format!(r"\\?\UNC\{joined}"),
        Root::Unc => format!(r"\\{joined}"),
        Root::Drive(letter) => format!("{letter}:\\{joined}"),
        Root::Rooted => format!("\\{joined}"),
        Root::Relative if segments.first().is_some_and(|s| is_drive_prefix(s)) => {
            format!(".\\{joined}")
        }
        Root::Relative => joined,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    /// `\\server\share...`
    Unc,
    /// `C:\...` (대문자 드라이브 문자)
    Drive(char),
    /// `\...` (현재 드라이브 루트)
    Rooted,
    /// 상대 경로
    Relative,
}

/// 접두어를 한 번만 떼고 루트 종류와 나머지를 나눈다. `\\?\UNC\` 뒤는 다시 분류하지 않고 UNC 로 본다.
fn split_root(path: &str) -> (Root, &str) {
    const VERBATIM: &str = r"\\?\";
    if let Some(rest) = path.strip_prefix(VERBATIM) {
        if let Some(head) = rest.get(..4)
            && head.eq_ignore_ascii_case(r"UNC\")
        {
            return (Root::Unc, &rest[4..]);
        }
        return classify(rest);
    }
    classify(path)
}

fn classify(path: &str) -> (Root, &str) {
    if let Some(rest) = path.strip_prefix(r"\\") {
        (Root::Unc, rest)
    } else if is_drive_prefix(path) {
        let letter = path.as_bytes()[0].to_ascii_uppercase() as char;
        (Root::Drive(letter), &path[2..])
    } else if let Some(rest) = path.strip_prefix('\\') {
        (Root::Rooted, rest)
    } else {
        (Root::Relative, path)
    }
}

/// `C:` 처럼 ASCII 영문자 + `:` 로 시작하는지.
fn is_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// 정규화 후 대소문자 무시 비교 (BR-F-43 · 45).
pub fn paths_equal(a: &str, b: &str) -> bool {
    fold_case(&normalize(a)) == fold_case(&normalize(b))
}

/// 대소문자 무시 비교용 단순 대문자 변환 (BR-F-45).
///
/// 글자마다 대문자가 한 글자일 때만 바꾸고, 여러 글자로 늘어나는 변환 (`ß` → `SS` 등) 은 하지 않는다
/// (파일 시스템의 글자 단위 비교와 맞춤). 글자 수가 그대로라 위치 대응이 유지된다.
pub fn fold_case(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// 마지막 구간 (파일 이름). 끝 구분자는 무시한다.
pub fn file_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed)
}

/// Windows 파일 이름 금지 문자 포함 여부 (칼럼뷰 시험 F2 입력 안내용, frontend-components 4절).
pub fn has_forbidden_name_chars(name: &str) -> bool {
    name.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples() {
        let cases = [
            (r"c:\Users\.\a\..\B\", r"C:\Users\B"),
            (r"C:/x//y/", r"C:\x\y"),
            (r"C:\..\..", r"C:\"),
            ("c:", r"C:\"),
            (r"\\?\C:\x\", r"C:\x"),
            (r"\\?\unc\server\share\..\..\x", r"\\server\share\x"),
            (r"\\server\share\a\..", r"\\server\share"),
            (r"\x\..\..\y", r"\y"),
            (r"..\a\..\..\b", r"..\..\b"),
            (r".\C:", r".\C:"),
            (r"a\..\C:x", r".\C:x"),
            (r"\\?\\\?\C:\x", r"\\?\UNC\?\C:\x"),
            (r"\\.\?\C:", r"\\?\UNC\?\C:"),
            ("", ""),
            (".", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize(input), expected, "{input}");
        }
    }

    /// 접두어 · 구분자 · 점 · 드라이브 문자를 섞은 길이 5 이하 모든 문자열에서 멱등.
    #[test]
    fn idempotent_on_every_short_string() {
        let alphabet = ['\\', '/', '?', '.', 'C', 'c', ':', 'U', 'N', 'a'];
        let mut current = vec![String::new()];
        for _ in 0..5 {
            let mut next = Vec::with_capacity(current.len() * alphabet.len());
            for prefix in &current {
                for ch in alphabet {
                    let mut s = prefix.clone();
                    s.push(ch);
                    let once = normalize(&s);
                    assert_eq!(normalize(&once), once, "input {s:?}");
                    next.push(s);
                }
            }
            current = next;
        }
        for tail in [
            "UNC\\?\\x",
            "unc\\a\\..\\..",
            "\\\\?\\C:\\..",
            "?\\UNC\\",
            "C:a\\..",
            "가나",
        ] {
            let s = format!(r"\\?\{tail}");
            let once = normalize(&s);
            assert_eq!(normalize(&once), once, "input {s:?}");
        }
    }

    #[test]
    fn comparison_is_case_insensitive_without_expanding_letters() {
        assert!(paths_equal(
            r"c:\program files\WINDER.exe",
            r"C:\Program Files\winder.EXE\"
        ));
        assert!(paths_equal(r"\\?\C:\Ä\x", r"c:\ä\X"));
        assert!(!paths_equal(r"C:\straße", r"C:\STRASSE"));
        assert_eq!(fold_case("straße"), "STRAßE");
    }

    #[test]
    fn file_name_ignores_trailing_separators() {
        assert_eq!(file_name(r"C:\a\winder.exe"), "winder.exe");
        assert_eq!(file_name(r"C:\a\dir\"), "dir");
        assert_eq!(file_name("winder.exe"), "winder.exe");
    }
}
