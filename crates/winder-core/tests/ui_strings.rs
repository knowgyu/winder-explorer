//! 한글 리터럴 검사 (계획 Step N21, US-27 · AC-27-4 · AC-27-5, BR-N-57 ~ 60, LC-21).
//!
//! 사용자에게 보이는 문구는 문자열 표 (`winder-core/src/strings/`) 에서만 와야 한다. 이 시험은 4 crate
//! (`winder-core` · `winder-shell` · `winder-ui` · `winder-app`) 의 `src` 를 토큰 단위로 읽어 (일반 · raw ·
//! 바이트 문자열, 문자 리터럴, 줄 · 블록 주석 구분) 한글이 든 문자열 · 문자 리터럴을 찾는다.
//!
//! 검사 제외 (계획 승인 기록 결정 2 = 7절 추천안):
//!
//! | 제외 | 판정 방법 |
//! | --- | --- |
//! | 문자열 표 파일 | 경로 `winder-core/src/strings/` |
//! | `tests/` · `#[cfg(test)]` 항목 | `src` 만 읽음, `#[cfg(test)]` 뒤 항목 1개 (모듈 · 함수 · `use`) 건너뜀 |
//! | 주석 | 토큰 분석에서 버림 |
//! | 로그 매크로 인수 | 둘러싼 매크로 이름: `log_error!` · `log_warn!` · `log_info!` · `log_debug!` · `log_at!` |
//! | 오류 진단 문맥 (`AppError` context · 패닉 문구) | 둘러싼 호출 이름: [`DIAGNOSTIC_CALLS`] (`AppError::*`, `or_shell`, `guard`, `catch_panic` 등), 패닉 · 단언 매크로 |
//! | debug 전용 개발 도구 | 경로: `winder-app/src/verify/`, `winder-shell/src/probe.rs`, `winder-ui/src/win/probe.rs`, `winder-core/src/verify.rs` |
//! | 진단 문맥을 지역 변수로 만든 뒤 오류 · 로그에 넣는 줄 | 주석 `check:diagnostic-context` 가 있는 줄과 그 아래 2줄 (호출 형태로 구분되지 않는 경우만, 이유 주석과 함께) |
//!
//! 판정은 "리터럴을 감싼 호출 · 매크로 중 하나라도 허용 목록이면 통과" 이므로 `AppError::io(format!("..."))`
//! 처럼 안쪽 `format!` 도 통과한다. 단 허용 호출 안에서 클로저 (`|`) 가 시작되면 그 뒤는 허용하지 않는다
//! (`guard("이름", || 본문)` 의 본문은 검사). 문자열 안의 `\u{..}` 이스케이프로 쓴 한글은 보지 않는다 (소스에 없음).

use std::path::{Path, PathBuf};

/// 둘러싸면 진단 문맥으로 보는 호출 (경로 마지막 이름 또는 `타입::이름`).
const DIAGNOSTIC_CALLS: &[&str] = &[
    // AppError 생성 (context = 로그 · 오류 요약용 진단 문맥).
    "AppError::new",
    "AppError::at",
    "AppError::io",
    "AppError::not_found",
    "AppError::unsupported",
    // 파일 조작 시작 전 실패 (core `fileop::not_started` = `AppError::not_found`, 배너 요약 · 로그).
    "not_started",
    // winder-shell 경계 (`name` · `context` = 진단 문맥, 패닉 · 오류 로그에 들어감).
    "or_shell",
    "shell_error",
    "win32_error",
    "guard",
    "guard_callback",
    "guard_callback_hr",
    "catch_panic",
    "guarded",
    // 패닉 문구 (`catch_panic` 이 `AppError` 문맥으로 바꿈).
    "expect",
    // 로그 직접 쓰기 (매크로를 거치지 않는 로그 줄 · 로그 초기화 실패의 디버거 출력).
    "write_at",
    "write_forced",
    "debug_output",
];

/// 둘러싸면 진단으로 보는 매크로.
const DIAGNOSTIC_MACROS: &[&str] = &[
    "log_error",
    "log_warn",
    "log_info",
    "log_debug",
    "log_at",
    "panic",
    "unreachable",
    "todo",
    "unimplemented",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
];

/// 줄 단위 허용 표시 (진단 문맥을 지역 변수로 만드는 줄, 이유 주석과 함께 쓴다). 표시 줄과 그 아래
/// [`MARKER_REACH`] 줄까지.
const LINE_MARKER: &str = "check:diagnostic-context";
const MARKER_REACH: usize = 2;

/// 검사하는 crate.
const CRATES: [&str; 4] = ["winder-core", "winder-shell", "winder-ui", "winder-app"];

/// 검사하지 않는 경로 (crates 기준, `/` 구분, 앞부분 일치).
const EXCLUDED_PATHS: [&str; 5] = [
    "winder-core/src/strings/",
    "winder-core/src/verify.rs",
    "winder-shell/src/probe.rs",
    "winder-ui/src/win/probe.rs",
    "winder-app/src/verify/",
];

/// 토큰.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Punct(char),
    Open(char),
    Close(char),
    /// 문자열 · 문자 리터럴 (내용, 시작 줄).
    Lit(String, usize),
}

fn is_hangul(c: char) -> bool {
    matches!(c,
        '\u{1100}'..='\u{11FF}'
        | '\u{3130}'..='\u{318F}'
        | '\u{A960}'..='\u{A97F}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{D7B0}'..='\u{D7FF}')
}

/// 소스를 토큰으로 (주석은 버림). 패닉 없이 끝까지 읽는다 (닫히지 않은 리터럴 = 파일 끝까지).
fn tokenize(source: &str) -> Vec<Tok> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let at = |i: usize| chars.get(i).copied();
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if at(i + 1) == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == Some('*') => {
                let mut depth = 0usize;
                while i < chars.len() {
                    if chars[i] == '/' && at(i + 1) == Some('*') {
                        depth += 1;
                        i += 2;
                    } else if chars[i] == '*' && at(i + 1) == Some('/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if chars[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            '"' => {
                let start = line;
                let (text, next, lines) = quoted(&chars, i + 1);
                tokens.push(Tok::Lit(text, start));
                line += lines;
                i = next;
            }
            'r' | 'b' if raw_or_byte_start(&chars, i).is_some() => {
                let (hashes, quote) = raw_or_byte_start(&chars, i).unwrap_or((None, i));
                let start = line;
                let (text, next, lines) = match hashes {
                    Some(hashes) => raw(&chars, quote + 1, hashes),
                    None => quoted(&chars, quote + 1),
                };
                tokens.push(Tok::Lit(text, start));
                line += lines;
                i = next;
            }
            '\'' => {
                // 문자 리터럴 ('x', '\n', '\u{..}') 또는 수명 · 이름표 ('a).
                if at(i + 1) == Some('\\') {
                    let mut j = i + 2;
                    while j < chars.len() && chars[j] != '\'' && chars[j] != '\n' {
                        j += 1;
                    }
                    tokens.push(Tok::Lit(chars[i + 1..j].iter().collect(), line));
                    i = j + 1;
                } else if at(i + 2) == Some('\'') {
                    tokens.push(Tok::Lit(chars[i + 1].to_string(), line));
                    i += 3;
                } else {
                    i += 1;
                }
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                tokens.push(Tok::Ident(chars[start..i].iter().collect()));
            }
            '(' | '[' | '{' => {
                tokens.push(Tok::Open(c));
                i += 1;
            }
            ')' | ']' | '}' => {
                tokens.push(Tok::Close(c));
                i += 1;
            }
            c if c.is_whitespace() || c.is_ascii_digit() => i += 1,
            c => {
                tokens.push(Tok::Punct(c));
                i += 1;
            }
        }
    }
    tokens
}

/// `r"`, `r#"`, `b"`, `br"`, `br#"` 의 시작이면 (`#` 수 (raw 만), 여는 따옴표 위치). 식별자 중간이면 `None`.
fn raw_or_byte_start(chars: &[char], i: usize) -> Option<(Option<usize>, usize)> {
    if i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') {
        return None;
    }
    let mut j = i;
    if chars.get(j) == Some(&'b') {
        j += 1;
    }
    let raw = chars.get(j) == Some(&'r');
    if raw {
        j += 1;
        let mut hashes = 0;
        while chars.get(j) == Some(&'#') {
            hashes += 1;
            j += 1;
        }
        return (chars.get(j) == Some(&'"')).then_some((Some(hashes), j));
    }
    (j > i && chars.get(j) == Some(&'"')).then_some((None, j))
}

/// 일반 (바이트) 문자열 본문: (내용, 닫는 따옴표 다음 위치, 지난 줄 수).
fn quoted(chars: &[char], mut i: usize) -> (String, usize, usize) {
    let mut text = String::new();
    let mut lines = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                if let Some(&next) = chars.get(i + 1) {
                    if next == '\n' {
                        lines += 1;
                    }
                    text.push('\\');
                    text.push(next);
                }
                i += 2;
            }
            '"' => return (text, i + 1, lines),
            c => {
                if c == '\n' {
                    lines += 1;
                }
                text.push(c);
                i += 1;
            }
        }
    }
    (text, i, lines)
}

/// raw 문자열 본문 (`"` + `#` x `hashes` 로 끝남).
fn raw(chars: &[char], mut i: usize, hashes: usize) -> (String, usize, usize) {
    let mut text = String::new();
    let mut lines = 0;
    while i < chars.len() {
        if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
            return (text, i + 1 + hashes, lines);
        }
        if chars[i] == '\n' {
            lines += 1;
        }
        text.push(chars[i]);
        i += 1;
    }
    (text, i, lines)
}

/// 여는 괄호 앞의 호출 이름: 매크로 (`name!`) = (이름, true), 함수 · 메서드 = (`타입::이름` 또는 이름, false).
fn callee(tokens: &[Tok], open: usize) -> Option<(String, bool)> {
    let before = open.checked_sub(1)?;
    if tokens[before] == Tok::Punct('!') {
        let Tok::Ident(name) = &tokens[before.checked_sub(1)?] else {
            return None;
        };
        return Some((name.clone(), true));
    }
    let Tok::Ident(name) = &tokens[before] else {
        return None;
    };
    // `Type::name` (콜론 2개 + 식별자).
    if before >= 3
        && tokens[before - 1] == Tok::Punct(':')
        && tokens[before - 2] == Tok::Punct(':')
        && let Tok::Ident(owner) = &tokens[before - 3]
    {
        return Some((format!("{owner}::{name}"), false));
    }
    Some((name.clone(), false))
}

fn is_diagnostic(name: &str, is_macro: bool) -> bool {
    if is_macro {
        return DIAGNOSTIC_MACROS.contains(&name);
    }
    let last = name.rsplit("::").next().unwrap_or(name);
    DIAGNOSTIC_CALLS.contains(&name) || DIAGNOSTIC_CALLS.contains(&last)
}

/// `#[cfg(test)]` 속성이 `i` 에서 시작하면 그 속성 다음 위치.
fn cfg_test_attribute(tokens: &[Tok], i: usize) -> Option<usize> {
    let expected = [
        Tok::Punct('#'),
        Tok::Open('['),
        Tok::Ident("cfg".to_owned()),
        Tok::Open('('),
        Tok::Ident("test".to_owned()),
        Tok::Close(')'),
        Tok::Close(']'),
    ];
    let window = tokens.get(i..i + expected.len())?;
    (window == expected).then_some(i + expected.len())
}

/// `i` 부터 항목 1개 (다른 속성 포함) 를 건너뛴 다음 위치: 바깥 깊이의 `;` 또는 `{..}` 블록 끝.
fn skip_item(tokens: &[Tok], mut i: usize) -> usize {
    let mut depth = 0usize;
    while i < tokens.len() {
        match &tokens[i] {
            Tok::Open('{') if depth == 0 => {
                let mut inner = 0usize;
                while i < tokens.len() {
                    match tokens[i] {
                        Tok::Open(_) => inner += 1,
                        Tok::Close(_) => {
                            inner = inner.saturating_sub(1);
                            if inner == 0 {
                                return i + 1;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                return i;
            }
            Tok::Open(_) => depth += 1,
            Tok::Close(_) => depth = depth.saturating_sub(1),
            Tok::Punct(';') if depth == 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i
}

/// 한글 리터럴 중 허용되지 않은 것: (줄, 내용).
fn violations(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let marked = |line: usize| {
        (line.saturating_sub(MARKER_REACH).max(1)..=line)
            .any(|n| lines.get(n - 1).is_some_and(|l| l.contains(LINE_MARKER)))
    };
    let tokens = tokenize(source);
    let mut found = Vec::new();
    // 열린 괄호마다 (진단 문맥인지).
    let mut frames: Vec<bool> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if let Some(next) = cfg_test_attribute(&tokens, i) {
            i = skip_item(&tokens, next);
            continue;
        }
        match &tokens[i] {
            Tok::Open(_) => {
                let diagnostic =
                    callee(&tokens, i).is_some_and(|(name, m)| is_diagnostic(&name, m));
                frames.push(diagnostic);
            }
            Tok::Close(_) => {
                frames.pop();
            }
            // 클로저 시작: `guard("문맥", || ..)` 처럼 진단 이름 뒤 본문은 허용하지 않는다.
            Tok::Punct('|') => {
                if let Some(top) = frames.last_mut() {
                    *top = false;
                }
            }
            Tok::Lit(text, line) => {
                let allowed = frames.iter().any(|d| *d) || marked(*line);
                if !allowed && text.chars().any(is_hangul) {
                    found.push((*line, text.clone()));
                }
            }
            _ => {}
        }
        i += 1;
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// AC-27-4 · AC-27-5: 4 crate `src` 의 사용자 문구는 모두 문자열 표에서 온다.
#[test]
fn ui_strings_come_only_from_the_string_table() {
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates 폴더")
        .to_path_buf();
    let mut report = Vec::new();
    let mut scanned = 0;
    for name in CRATES {
        let mut files = Vec::new();
        rust_files(&crates_dir.join(name).join("src"), &mut files);
        for file in files {
            let relative = file
                .strip_prefix(&crates_dir)
                .expect("crates 아래")
                .to_string_lossy()
                .replace('\\', "/");
            if EXCLUDED_PATHS.iter().any(|p| relative.starts_with(p)) {
                continue;
            }
            let source = std::fs::read_to_string(&file).expect("소스 읽기");
            scanned += 1;
            for (line, text) in violations(&source) {
                report.push(format!("{relative}:{line}: \"{text}\""));
            }
        }
    }
    assert!(scanned > 50, "검사한 파일이 너무 적음 ({scanned})");
    assert!(
        report.is_empty(),
        "문자열 표 (winder_core::strings) 밖의 한글 리터럴 {}건:\n{}",
        report.len(),
        report.join("\n")
    );
}

/// 검사기 자체: 주석 · raw 문자열 · 문자 리터럴 · 수명 · 시험 모듈 · 로그 · 진단 문맥 구분.
#[test]
fn the_scanner_separates_comments_literals_and_allowed_contexts() {
    let source = r####"
// 주석 "한글" 은 보지 않음
/* 블록 /* 중첩 "한글" */ 끝 */
fn a<'x>(v: &'x str) -> char {
    let c = '가';
    let ok = 'q';
    let s = "보임";
    let r = r#"raw "한글""#;
    let b = b"bytes";
    log_warn!("로그 {}", v);
    let e = AppError::io(format!("진단 {v}"));
    let e = x.or_shell("셸 문맥");
    guard("경계 이름", || { let s = "본문"; log_info!("로그"); });
    let t = text_with(StrKey::A, &["값"]);
    // check:diagnostic-context (지역 변수 문맥)
    let context = format!("표시한 문맥 {v}");
    let other = "표시 아래 둘째 줄";
    let third = "표시 범위 밖";
    'outer: loop { break 'outer; }
    '가'
}
#[cfg(test)]
mod tests {
    fn t() { let s = "시험 문구"; }
}
#[cfg(test)]
use something::{"없음"};
fn after() { let s = "다시 보임"; }
"####;
    let found: Vec<String> = violations(source).into_iter().map(|(_, t)| t).collect();
    assert_eq!(
        found,
        vec![
            "가",
            "보임",
            "raw \"한글\"",
            "본문",
            "값",
            "표시 범위 밖",
            "가",
            "다시 보임"
        ],
        "{found:?}"
    );
    let lines: Vec<usize> = violations(source).into_iter().map(|(l, _)| l).collect();
    assert_eq!(lines[0], 5);
}
