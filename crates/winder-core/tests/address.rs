//! 주소 입력 분류 · 자동 완성 판정 예시 테스트 (U2 N8). 대상: BR-N-01 · 03 · 09 · 62, AC-01-2 · AC-01-3,
//! NFR-06 자동 완성 행 (네트워크 경로 판정 표 사례), LC-15 · LC-22.

use winder_core::address::{
    COMPLETION_MAX, CompletionScope, DriveKind, DriveKinds, InputKind, classify, clean,
    completion_candidates, completion_scope, drive_letter, expand_env, has_env, is_network,
    split_parent,
};
use winder_core::task::{Item, ItemId, ItemKind};

fn kind(text: &str) -> InputKind {
    classify(text).kind
}

/// C = 로컬, D = 이동식, N = 원격, U = 종류 모름. 그 밖 문자는 조회 전.
fn drives() -> DriveKinds {
    let mut table = DriveKinds::new();
    table.set('C', DriveKind::Local);
    table.set('d', DriveKind::Removable);
    table.set('N', DriveKind::Remote);
    table.set('U', DriveKind::Unknown);
    table
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn folder(name: &str, file_name: Option<&str>) -> Item {
    Item {
        id: ItemId::new(name.as_bytes().to_vec()),
        name: name.to_owned(),
        is_folder: true,
        icon: None,
        file_name: file_name.map(str::to_owned),
        size: None,
        modified: None,
        type_text: None,
        kind: ItemKind::from_folder_flag(true),
    }
}

/// BR-N-01: 분류 순서 = 빈 문자열 → `shell:` → `file:` → 다른 스킴 → UNC → 드라이브 → 상대.
#[test]
fn inputs_are_classified_in_the_br_n_01_order() {
    let cases = [
        ("", InputKind::Empty),
        ("   ", InputKind::Empty),
        ("\"\"", InputKind::Empty),
        ("shell:Downloads", InputKind::ShellName),
        (
            "SHELL:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            InputKind::ShellName,
        ),
        ("file:///C:/Users", InputKind::FileUri),
        ("FILE://server/share", InputKind::FileUri),
        ("https://example.com", InputKind::OtherUri),
        ("ms-settings:display", InputKind::OtherUri),
        ("mailto:a@b", InputKind::OtherUri),
        (r"\\server\share", InputKind::Unc),
        ("//server/share", InputKind::Unc),
        (r"C:\Users", InputKind::Absolute),
        ("c:", InputKind::Absolute),
        ("C:x", InputKind::Absolute),
        ("z:/temp", InputKind::Absolute),
        ("Documents", InputKind::Relative),
        (r"..\상위", InputKind::Relative),
        ("새 폴더", InputKind::Relative),
        (r"\Windows", InputKind::Relative),
        (r"%USERPROFILE%\Desktop", InputKind::Relative),
        ("notepad.exe", InputKind::Relative),
    ];
    for (input, expected) in cases {
        assert_eq!(kind(input), expected, "{input:?}");
    }
}

/// BR-N-01: 앞뒤 공백 · 전체를 감싼 큰따옴표 1쌍 제거, 정리는 멱등 (P-07 예시).
#[test]
fn cleaning_trims_and_removes_one_pair_of_quotes() {
    assert_eq!(clean(r#"  "C:\Program Files"  "#), r"C:\Program Files");
    assert_eq!(clean(r#"" C:\x ""#), r"C:\x");
    assert_eq!(clean(r#""C:\x"#), r#""C:\x"#);
    assert_eq!(classify(r#" "\\srv\s" "#).text, r"\\srv\s");
    for input in [r#"  " a "  "#, "x", "", r#""""#, "  \t한글 \n"] {
        assert_eq!(clean(clean(input)), clean(input), "{input:?}");
    }
}

/// BR-N-01: 환경 변수 표시 (`%NAME%`) 는 따로 알리고, 확장은 정의된 이름만 (정의 안 된 변수는 그대로).
#[test]
fn environment_variables_are_flagged_and_expanded_when_defined() {
    assert!(classify(r"%USERPROFILE%\x").has_env);
    assert!(!classify(r"C:\100% done").has_env);
    assert!(!has_env("%%"));
    assert!(has_env("a%%b%c%"));
    let env = |name: &str| match name {
        "USERPROFILE" => Some(r"C:\Users\u".to_owned()),
        "A" => Some("1".to_owned()),
        _ => None,
    };
    assert_eq!(expand_env(r"%USERPROFILE%\문서", env), r"C:\Users\u\문서");
    assert_eq!(expand_env(r"%NOPE%\x", env), r"%NOPE%\x");
    assert_eq!(expand_env("%A%%A%", env), "11");
    assert_eq!(expand_env("%NOPE%A%", env), "%NOPE1");
    assert_eq!(expand_env("50%", env), "50%");
    assert_eq!(expand_env("%%A%", env), "%1");
}

/// BR-N-09: 마지막 구분자 (`\` · `/`) 에서 나눔, 상위 부분은 구분자 포함, 구분자가 없으면 상위 없음.
#[test]
fn input_is_split_at_the_last_separator() {
    assert_eq!(split_parent(r"C:\Us"), Some((r"C:\", "Us")));
    assert_eq!(split_parent(r"C:\"), Some((r"C:\", "")));
    assert_eq!(split_parent(r"C:\a/b"), Some((r"C:\a/", "b")));
    assert_eq!(
        split_parent(r"\\srv\share\프로"),
        Some((r"\\srv\share\", "프로"))
    );
    assert_eq!(split_parent("Documents"), None);
    assert_eq!(split_parent(""), None);
}

/// BR-N-62 · NFR-06: 네트워크 경로 판정 표 (UNC · 원격 · 모르는 드라이브 · 그런 기준의 상대 경로).
#[test]
fn network_paths_are_detected_without_touching_them() {
    let table = drives();
    let cases: [(&str, Option<&str>, bool); 16] = [
        (r"\\server\share\", None, true),
        ("//server/share/", None, true),
        (r"N:\", None, true),
        (r"U:\", None, true),
        (r"Q:\", None, true),
        (r"C:\Users\", None, false),
        (r"c:\", None, false),
        (r"D:\사진\", None, false),
        (r"..\", Some(r"C:\Users\u"), false),
        (r"하위\", Some(r"D:\x"), false),
        (r"..\", Some(r"\\server\share\x"), true),
        (r"하위\", Some(r"N:\x"), true),
        (r"하위\", Some(r"Q:\x"), true),
        (r"하위\", None, true),
        (r"하위\", Some("내 PC"), true),
        (r"\Windows\", Some(r"C:\x"), false),
    ];
    for (parent, base, network) in cases {
        assert_eq!(
            is_network(parent, base, &table),
            network,
            "{parent:?} {base:?}"
        );
    }
    assert!(
        is_network(r"C:\", None, &DriveKinds::new()),
        "빈 표 = 네트워크"
    );
}

/// BR-N-09 · 62, LC-15: 완성 범위 = 로컬 상위만. `shell:` · URI · 상위 없음 · 네트워크 = 없음, 조회 전 드라이브 =
/// 없음 + 표 갱신 요청.
#[test]
fn completion_scope_is_local_only() {
    let table = drives();
    let local = |parent: &str, tail: &str| CompletionScope::Local {
        parent: parent.to_owned(),
        tail: tail.to_owned(),
    };
    let cases = [
        (r"C:\Us", None, local(r"C:\", "Us")),
        (r"C:\Users\", None, local(r"C:\Users\", "")),
        (r"d:\사진\여", None, local(r"d:\사진\", "여")),
        (r"하위\a", Some(r"C:\x"), local(r"하위\", "a")),
        (r"\\server\share\x", None, CompletionScope::Off),
        (r"N:\x", None, CompletionScope::Off),
        (r"U:\x", None, CompletionScope::Off),
        (r"Q:\x", None, CompletionScope::UnknownDrive('Q')),
        (r"하위\a", Some(r"q:\x"), CompletionScope::UnknownDrive('Q')),
        (r"shell:Downloads\a", None, CompletionScope::Off),
        (r"file:///C:/x/", None, CompletionScope::Off),
        (r"https://x/y", None, CompletionScope::Off),
        ("Documents", Some(r"C:\x"), CompletionScope::Off),
        ("", None, CompletionScope::Off),
        // 따옴표로 감싼 입력 · 입력 중인 여는 따옴표도 정리한 경로로 판정 (address_prop 회귀).
        (r#""\\Users""#, None, CompletionScope::Off),
        (r#""C:\Us"#, None, local(r"C:\", "Us")),
        (
            r#" "C:\Program Files\x" "#,
            None,
            local(r"C:\Program Files\", "x"),
        ),
    ];
    for (input, base, expected) in cases {
        assert_eq!(
            completion_scope(input, base, &table, no_env),
            expected,
            "{input:?} {base:?}"
        );
    }
    let env = |name: &str| (name == "SHARE").then(|| r"\\nas\d".to_owned());
    assert_eq!(
        completion_scope(r"%SHARE%\x", Some(r"C:\x"), &table, env),
        CompletionScope::Off,
        "환경 변수를 확장한 뒤 판정"
    );
    assert_eq!(
        completion_scope(r"%NOPE%\x", Some(r"C:\x"), &table, env),
        local(r"%NOPE%\", "x"),
        "정의 안 된 변수 = 기준 위치의 상대 경로"
    );
}

/// BR-N-09 · P-08 예시: 후보 = 비교 이름이 끝부분으로 시작 (대소문자 무시), 이름순, 최대 50.
#[test]
fn completion_candidates_are_sorted_and_capped() {
    let entries = vec![
        folder("Program Files (x86)", Some("Program Files (x86)")),
        folder("사용자", Some("Users")),
        folder("program files", Some("program files")),
        folder("ProgramData", Some("ProgramData")),
        folder("Windows", Some("Windows")),
        folder("제어판", None),
    ];
    let names = |tail: &str| -> Vec<String> {
        completion_candidates(&entries, tail)
            .iter()
            .map(|item| item.match_name().to_owned())
            .collect()
    };
    assert_eq!(
        names("prog"),
        ["program files", "Program Files (x86)", "ProgramData"]
    );
    assert_eq!(names("us"), ["Users"]);
    assert!(
        names("사용").is_empty(),
        "표시 이름이 아닌 파일 이름으로 비교"
    );
    assert_eq!(names("제"), ["제어판"]);
    assert_eq!(names("").len(), entries.len());
    assert!(names("zzz").is_empty());

    let many: Vec<Item> = (0..120)
        .rev()
        .map(|n| folder(&format!("dir{n:03}"), Some(&format!("dir{n:03}"))))
        .collect();
    let picked = completion_candidates(&many, "DIR");
    assert_eq!(picked.len(), COMPLETION_MAX);
    assert_eq!(picked[0].match_name(), "dir000");
    assert_eq!(picked[49].match_name(), "dir049");
}

/// LC-22: 드라이브 종류 표 = 26칸, 대소문자 무시, 조회 전 = 모름, 영문자가 아니면 무시.
#[test]
fn the_drive_kind_table_has_26_letters() {
    let mut table = DriveKinds::new();
    assert!(!table.is_known('C'));
    table.set('c', DriveKind::Local);
    table.set('1', DriveKind::Remote);
    assert_eq!(table.get('C'), Some(DriveKind::Local));
    assert_eq!(table.get('c'), Some(DriveKind::Local));
    assert_eq!(table.get('1'), None);
    assert!(DriveKind::Local.is_local() && DriveKind::Removable.is_local());
    assert!(!DriveKind::Remote.is_local() && !DriveKind::Unknown.is_local());
    assert_eq!(drive_letter(r"e:\x"), Some('E'));
    assert_eq!(drive_letter(r"\\x"), None);
    assert_eq!(drive_letter("가:"), None);
}
