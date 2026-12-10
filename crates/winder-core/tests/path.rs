//! 경로 정규화 · 비교 예시 테스트 (M7). 대상: BR-F-45 (BR-F-43 비교), 리뷰 M7 · Low 회귀 (정규화 비멱등),
//! 구현 세부 7 (멱등을 위한 표기, 장치 경로는 범위 밖).

use winder_core::path::{file_name, fold_case, has_forbidden_name_chars, normalize, paths_equal};

/// BR-F-45 규칙별: 접두어 한 번만 제거, 구분자 통일, `.` · `..` 해석 (루트 위로 안 올라감), 끝 구분자 제거
/// (루트는 유지), 드라이브 문자 대문자. 나머지 글자 (한글 · 공백 · 대소문자) 는 그대로.
#[test]
fn normalization_rules() {
    for (input, expected) in [
        (r"\\?\C:\Windows\", r"C:\Windows"),
        (r"\\?\UNC\nas\share\docs", r"\\nas\share\docs"),
        (r"\\?\unc\nas\share", r"\\nas\share"),
        (r"C:/Users//kim///Desktop/", r"C:\Users\kim\Desktop"),
        (r"C:\a\.\b\..\c", r"C:\a\c"),
        (r"C:\..\..\x", r"C:\x"),
        (r"\\nas\share\..\..\x", r"\\nas\share\x"),
        (r"\\nas\share\", r"\\nas\share"),
        (r"\x\..\..", r"\"),
        (r"..\a\..\..\b", r"..\..\b"),
        (r"a\b\..\..", ""),
        (r"C:\", r"C:\"),
        ("c:", r"C:\"),
        (r"D:\Docs\\", r"D:\Docs"),
        (r"z:\Ab\cD", r"Z:\Ab\cD"),
        (r"C:\사용자\새 폴더\", r"C:\사용자\새 폴더"),
        ("", ""),
        (".", ""),
    ] {
        assert_eq!(normalize(input), expected, "{input}");
    }
}

/// 구현 세부 7: 결과가 다시 접두어 · 드라이브로 읽히지 않게 서버 이름이 `?` 인 UNC 는 `\\?\UNC\?\...`,
/// 드라이브 모양 상대 경로는 `.\C:...` 로 쓴다. `C:x` 는 `C:\x`.
#[test]
fn escapes_that_keep_normalization_idempotent() {
    for (input, expected) in [
        (r"\\?\\\?\C:\x", r"\\?\UNC\?\C:\x"),
        (r"\\?\UNC\?\share", r"\\?\UNC\?\share"),
        (r"\\?", r"\\?\UNC\?"),
        (r"a\..\C:\x", r".\C:\x"),
        (r".\c:", r".\c:"),
        ("C:x", r"C:\x"),
        (r"c:x\..\y", r"C:\y"),
    ] {
        assert_eq!(normalize(input), expected, "{input}");
    }
}

/// 리뷰 M7 · Low 회귀 (정규화 비멱등): 두 번 정규화해도 결과가 같다 (접두어 중첩 · 드라이브 모양 구간 ·
/// 루트 위 `..` · `/` 표기 접두어 · 빈 서버 이름).
#[test]
fn normalizing_twice_changes_nothing() {
    for input in [
        r"\\?\\\?\C:\x",
        r"\\.\?\C:",
        r"a\..\C:x",
        r"\\?\UNC\?\x",
        "C:x",
        r".\C:",
        r"\\?\unc\a\..\..",
        r"\\?\C:\..",
        r"\\?\\\server\share",
        r"//?/c:/x/",
        r"\\?\UNC\\x",
        r"\\?\UNC",
        r"?\UNC\",
        r"\\\x",
        r"\\?x\share",
        r"\\?\UN가\x",
    ] {
        let once = normalize(input);
        assert_eq!(normalize(&once), once, "{input:?} -> {once:?}");
    }
}

/// 구현 세부 7: `\\.\` 장치 경로는 범위 밖 (결과 모양은 정하지 않음), 멱등만 보장.
#[test]
fn device_paths_are_out_of_scope_but_stable() {
    for input in [r"\\.\C:\x", r"\\.\PhysicalDrive0", r"\\.\pipe\name\..\x"] {
        let once = normalize(input);
        assert_eq!(normalize(&once), once, "{input}");
    }
}

/// BR-F-43 · 45: 비교 = 정규화 후 대소문자 무시. 단순 대문자 변환만 (한 글자가 여러 글자로 바뀌는 `ß` → `SS`,
/// `ﬁ` → `FI` 는 하지 않음).
#[test]
fn comparison_is_case_insensitive_with_simple_uppercase() {
    assert!(paths_equal(
        r"C:\Program Files\WINDER\winder.exe",
        r"c:\program files\winder\WINDER.EXE"
    ));
    assert!(paths_equal(r"\\?\C:\Ä\x", r"c:/ä/X/"));
    assert!(paths_equal(r"\\NAS\Share\Ünï", r"\\?\UNC\nas\SHARE\üNÏ"));
    assert!(paths_equal(r"C:\a\..\b", r"c:\B"));
    assert!(!paths_equal(r"C:\straße", r"C:\STRASSE"));
    assert!(!paths_equal(r"C:\ﬁle", r"C:\FILE"));
    assert!(!paths_equal(r"C:\a", r"D:\a"));
    assert!(!paths_equal(r"C:\a\b", r"C:\a"));
    assert_eq!(fold_case("straße"), "STRAßE");
    assert_eq!(fold_case("ǆ ä k"), "Ǆ Ä K");
}

/// 마지막 구간 (끝 구분자 무시).
#[test]
fn file_name_is_the_last_segment() {
    for (path, name) in [
        (r"C:\a\winder.exe", "winder.exe"),
        ("C:/a/b/", "b"),
        (r"\\nas\share\x.exe\\", "x.exe"),
        ("winder.exe", "winder.exe"),
        ("", ""),
    ] {
        assert_eq!(file_name(path), name, "{path}");
    }
}

/// 칼럼뷰 시험 F2 입력 안내 (frontend-components 4절): Windows 파일 이름 금지 문자 · 제어 문자.
#[test]
fn forbidden_file_name_characters() {
    for c in [
        '<', '>', ':', '"', '/', '\\', '|', '?', '*', '\u{1}', '\u{1F}',
    ] {
        assert!(has_forbidden_name_chars(&format!("a{c}b")), "{c:?}");
    }
    assert!(!has_forbidden_name_chars("새 폴더 (2).txt"));
}
