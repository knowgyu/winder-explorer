//! winder-core 테스트 공용 모듈 (PBT-07): proptest 설정과 도메인 생성기.
//!
//! - 생성기는 업무 규칙 (BR) 의 입력 공간을 따른다. 구현이 처리하는 범위로 좁히지 않는다 (리뷰 M7).
//!   입력 공간에서 뺀 부분은 그 이유 (BR 이 답을 정하지 않은 입력) 를 그 자리에 적는다
//! - 속성의 정답은 구현 함수로 계산하지 않고 생성할 때 정한 분류 (예: [`RunKind`]) 에서 얻는다
//! - 생성기는 `BoxedStrategy` 로 돌려준다 (중첩 전략이 debug 빌드 테스트 스레드 스택을 넘지 않게)
#![allow(dead_code)]

use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::FileFailurePersistence;
use winder_core::hotkey::{HotkeyCombo, HotkeyKey, RegType, RegValue, RunValueState};

// ---------- 설정 (PBT-08) ----------

/// proptest 설정. 사례 수 = proptest 기본 256 (`PROPTEST_CASES` 로 바꿀 수 있음), 축소 = 기본값 (켜짐),
/// 실패 seed = `regressions` 파일 (예: `proptest-regressions/hotkey_prop.txt`, 저장소에 커밋).
///
/// cargo 는 통합 테스트를 패키지 폴더 (`crates/winder-core`) 에서 실행하므로 이 상대 경로는 그 폴더
/// 기준이다. 기본값 (`SourceParallel`) 은 `tests/` 위에서 `lib.rs` 를 찾지 못해 테스트 파일 옆에
/// 기록하고 실행할 때마다 경고를 내므로 경로를 직접 정한다.
pub fn config(regressions: &'static str) -> ProptestConfig {
    ProptestConfig {
        failure_persistence: Some(Box::new(FileFailurePersistence::Direct(regressions))),
        ..ProptestConfig::default()
    }
}

// ---------- 실행 단축키 조합 (BR-F-47) ----------

/// BR-F-47 허용 키 전체 (60개): A ~ Z, 0 ~ 9, F1 ~ F24.
pub fn allowed_keys() -> Vec<HotkeyKey> {
    ('A'..='Z')
        .map(HotkeyKey::Letter)
        .chain((0..=9).map(HotkeyKey::Digit))
        .chain((1..=24).map(HotkeyKey::Function))
        .collect()
}

/// Ctrl · Alt · Shift 중 2개 이상인 4가지 (ctrl, alt, shift).
pub const TWO_OR_MORE_MODIFIERS: [(bool, bool, bool); 4] = [
    (true, true, false),
    (true, false, true),
    (false, true, true),
    (true, true, true),
];

/// BR-F-47 유효 조합: (Ctrl · Alt · Shift 중 2개 이상 + 허용 키) 또는 (Alt + 문자 · 숫자), Win 없음.
pub fn valid_combo() -> BoxedStrategy<HotkeyCombo> {
    let characters: Vec<HotkeyKey> = allowed_keys()
        .into_iter()
        .filter(|key| !matches!(key, HotkeyKey::Function(_)))
        .collect();
    let many = (select(&TWO_OR_MORE_MODIFIERS[..]), select(allowed_keys()));
    let alt = (Just((false, true, false)), select(characters));
    prop_oneof![many, alt]
        .prop_map(|((ctrl, alt, shift), key)| HotkeyCombo {
            ctrl,
            alt,
            shift,
            win: false,
            key,
        })
        .boxed()
}

/// 조합 입력 공간 전체: 수정 키 16가지 (Win 포함) x 범위 밖 키 (아무 문자 · 10 이상 숫자 · F0 · F25 이상).
pub fn any_combo() -> BoxedStrategy<HotkeyCombo> {
    let key = prop_oneof![
        any::<char>().prop_map(HotkeyKey::Letter),
        select(('A'..='Z').collect::<Vec<_>>()).prop_map(HotkeyKey::Letter),
        any::<u8>().prop_map(HotkeyKey::Digit),
        (0u8..=9).prop_map(HotkeyKey::Digit),
        any::<u8>().prop_map(HotkeyKey::Function),
        (1u8..=24).prop_map(HotkeyKey::Function),
    ];
    (any::<[bool; 4]>(), key)
        .prop_map(|([ctrl, alt, shift, win], key)| HotkeyCombo {
            ctrl,
            alt,
            shift,
            win,
            key,
        })
        .boxed()
}

// ---------- exe · 프로그램 경로 ----------

/// 폴더 이름: 공백 · 한글 · 괄호 · 점 · 중간 `.exe` 포함.
///
/// `.exe` 뒤에 공백이 오는 폴더 이름 (예: `a.exe b`) 은 만들지 않는다. 따옴표 없는 명령에서는 Windows 도
/// 파일 시스템을 찾아봐야 어디까지가 실행 파일인지 알 수 있어 BR-F-43 이 답을 정하지 않는 입력이다.
pub fn folder_name() -> BoxedStrategy<String> {
    prop_oneof![
        3 => select(vec![
            "Tools",
            "Program Files",
            "Program Files (x86)",
            "Winder",
            "winder",
            "도구",
            "새 폴더",
            "한글 경로",
            "x.exe.d",
            "winder.exe.old",
            "v1.2",
            "AppData",
            "Local",
            "Programs",
            "김 철수",
        ])
        .prop_map(str::to_owned),
        2 => "[A-Za-z0-9가-힣_()-][A-Za-z0-9가-힣 _().-]{0,10}[A-Za-z0-9가-힣_()-]"
            .prop_filter("no '.exe ' inside a folder name", |s| {
                !s.to_ascii_lowercase().contains(".exe ")
            }),
    ]
    .boxed()
}

/// Winder 실행 파일 이름 (대소문자 변형).
pub fn winder_file_name() -> BoxedStrategy<String> {
    select(vec!["winder.exe", "Winder.exe", "WINDER.EXE", "Winder.Exe"])
        .prop_map(str::to_owned)
        .boxed()
}

fn drive_letter() -> BoxedStrategy<char> {
    select(('A'..='Z').collect::<Vec<_>>()).boxed()
}

/// `<root>\<folder>...\<file>`.
pub fn join_path(root: &str, folders: &[String], file: &str) -> String {
    let mut path = root.to_owned();
    for folder in folders {
        path.push('\\');
        path.push_str(folder);
    }
    path.push('\\');
    path.push_str(file);
    path
}

/// 현재 exe 경로 (`GetModuleFileNameW` 결과 모양): 드라이브 절대 경로 + 폴더 0 ~ 3개 + winder.exe.
pub fn exe_path() -> BoxedStrategy<String> {
    (
        drive_letter(),
        prop::collection::vec(folder_name(), 0..4),
        winder_file_name(),
    )
        .prop_map(|(drive, folders, file)| join_path(&format!("{drive}:"), &folders, &file))
        .boxed()
}

fn flip_ascii_case(c: char) -> char {
    if c.is_ascii_uppercase() {
        c.to_ascii_lowercase()
    } else {
        c.to_ascii_uppercase()
    }
}

/// 현재 exe 와 같은 파일을 가리키는 다른 표기 (BR-F-43 · 45: 정규화 후 대소문자 무시 비교 대상).
/// 영문 대소문자, `/` 구분자, 연속 구분자, `.` · `<폴더>\..` 구간, `\\?\` 접두어.
pub fn same_file_spelling(exe: String) -> BoxedStrategy<String> {
    (any::<u64>(), any::<[bool; 4]>(), folder_name())
        .prop_map(
            move |(case_bits, [slash, doubled, detour, verbatim], folder)| {
                let mut path: String = exe
                    .chars()
                    .enumerate()
                    .map(|(i, c)| {
                        if (case_bits >> (i % 64)) & 1 == 1 {
                            flip_ascii_case(c)
                        } else {
                            c
                        }
                    })
                    .collect();
                if detour {
                    // `X:\` 바로 뒤에 `.\<폴더>\..\` 를 끼운다 (exe 는 항상 `X:\` 로 시작).
                    path.insert_str(3, &format!(".\\{folder}\\..\\"));
                }
                if doubled {
                    path = path.replace('\\', "\\\\");
                }
                if slash {
                    path = path.replace('\\', "/");
                }
                if verbatim {
                    path.insert_str(0, r"\\?\");
                }
                path
            },
        )
        .boxed()
}

/// 현재 exe 가 아닌 위치의 Winder (BR-F-43 PathMismatch 대상, 구현 세부 3: 환경 변수는 확장하지 않음).
pub fn other_winder_path(exe: String) -> BoxedStrategy<String> {
    let drive = exe.as_bytes()[0].to_ascii_uppercase();
    prop_oneof![
        4 => (1u8..26, prop::collection::vec(folder_name(), 0..4), winder_file_name()).prop_map(
            move |(shift, folders, file)| {
                let other = (b'A' + (drive - b'A' + shift) % 26) as char;
                join_path(&format!("{other}:"), &folders, &file)
            }
        ),
        1 => select(vec![
            r"%LOCALAPPDATA%\Programs\Winder\winder.exe",
            r"%ProgramFiles%\Winder\WINDER.EXE",
            r"%USERPROFILE%\도구\Winder.exe",
        ])
        .prop_map(str::to_owned),
        1 => winder_file_name(),
        1 => (folder_name(), folder_name(), winder_file_name())
            .prop_map(|(server, share, file)| format!(r"\\{server}\{share}\{file}")),
    ]
    .boxed()
}

// ---------- 자동 시작 (Run) 값 (BR-F-41 ~ 43, business-logic-model 7절) ----------

/// Run 값 종류 (생성할 때 정한 정답).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// 값 없음.
    Absent,
    /// 다른 프로그램 값 (Winder 를 가리키지 않음).
    OtherProgram,
    /// 현재 exe 를 가리킴 (따옴표 · 대소문자 · 구분자 · 접두어 · `..` · 인수 · 값 형식 차이 포함).
    CurrentExe,
    /// 다른 위치의 winder.exe 를 가리킴.
    OtherWinder,
}

impl RunKind {
    /// 어느 경로든 Winder 를 가리키는지 (BR-F-41 (4), BR-F-42).
    pub fn points_to_winder(self) -> bool {
        matches!(self, RunKind::CurrentExe | RunKind::OtherWinder)
    }
}

/// 현재 exe 와 그때의 Run 값.
#[derive(Debug, Clone)]
pub struct RunCase {
    /// 현재 exe 전체 경로.
    pub exe: String,
    /// 값 종류 (정답).
    pub kind: RunKind,
    /// Run 값.
    pub state: RunValueState,
}

/// 명령 문자열의 따옴표 처리 (BR-F-43 "따옴표 처리 후 추출").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    /// `"<경로>"<인수>`.
    Quoted,
    /// `<경로><인수>` (경로에 공백이 있어도 그대로).
    Unquoted,
    /// `"<경로>` (닫는 따옴표 없음). 인수는 붙이지 않는다: 닫지 않은 따옴표 뒤의 인수는 Windows 도
    /// 경로의 일부로 읽는다.
    Unclosed,
}

const QUOTINGS: [Quoting; 3] = [Quoting::Quoted, Quoting::Unquoted, Quoting::Unclosed];

/// 명령 문자열 (`lead` = 앞 공백, `args` = 비어 있거나 공백으로 시작).
pub fn render_command(lead: &str, path: &str, quoting: Quoting, args: &str) -> String {
    match quoting {
        Quoting::Quoted => format!("{lead}\"{path}\"{args}"),
        Quoting::Unquoted => format!("{lead}{path}{args}"),
        Quoting::Unclosed => format!("{lead}\"{path}"),
    }
}

fn leading_space() -> BoxedStrategy<&'static str> {
    select(vec!["", "", "", "", " ", "\t "]).boxed()
}

/// Winder 명령의 인수 (상주 실행 인수 · 조합 · 그 밖 인수 · 끝 공백).
fn winder_args() -> BoxedStrategy<String> {
    select(vec![
        "",
        " --hotkey-agent",
        " --hotkey-agent Ctrl+Alt+E",
        "\t--hotkey-agent",
        " --hotkey-agent  ",
        " /x",
        "  ",
    ])
    .prop_map(str::to_owned)
    .boxed()
}

/// 문자열 형식 값 (REG_SZ · REG_EXPAND_SZ) 과 저장 모양 차이: 끝 NUL (보통) / 끝 NUL 없음 /
/// NUL 뒤에 남은 문자 / 홀수 길이.
pub fn string_value(text: String) -> BoxedStrategy<RegValue> {
    (
        select(vec![RegType::SZ, RegType::SZ, RegType::EXPAND_SZ]),
        0u8..8,
        any::<u8>(),
    )
        .prop_map(move |(value_type, shape, odd)| {
            let mut data: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            match shape {
                5 => {}
                6 => data.extend([0, 0, b'x', 0, 0, 0]),
                7 => {
                    data.extend([0, 0]);
                    data.push(odd);
                }
                _ => data.extend([0, 0]),
            }
            RegValue { value_type, data }
        })
        .boxed()
}

/// 현재 exe 를 가리키는 Run 값.
pub fn current_exe_value(exe: String) -> BoxedStrategy<RegValue> {
    (
        leading_space(),
        same_file_spelling(exe),
        select(&QUOTINGS[..]),
        winder_args(),
    )
        .prop_flat_map(|(lead, path, quoting, args)| {
            string_value(render_command(lead, &path, quoting, &args))
        })
        .boxed()
}

/// 다른 위치의 Winder 를 가리키는 Run 값.
pub fn other_winder_value(exe: String) -> BoxedStrategy<RegValue> {
    (
        leading_space(),
        other_winder_path(exe),
        select(&QUOTINGS[..]),
        winder_args(),
    )
        .prop_flat_map(|(lead, path, quoting, args)| {
            string_value(render_command(lead, &path, quoting, &args))
        })
        .boxed()
}

fn program_path(names: Vec<&'static str>) -> BoxedStrategy<String> {
    (
        drive_letter(),
        prop::collection::vec(folder_name(), 0..3),
        select(names),
    )
        .prop_map(|(drive, folders, file)| join_path(&format!("{drive}:"), &folders, file))
        .boxed()
}

/// 다른 프로그램의 실행 파일 이름 (.exe). winder.exe 와 비슷하지만 다른 이름 포함.
const OTHER_EXE_NAMES: [&str; 9] = [
    "tool.exe",
    "OneDrive.exe",
    "설정 도우미.exe",
    "Discord.exe",
    "app.EXE",
    "winder-helper.exe",
    "winderx.exe",
    "notwinder.exe",
    "winder.exe.exe",
];

/// .exe 가 아닌 프로그램 (스크립트 · 확장자 없는 이름).
const SCRIPT_NAMES: [&str; 6] = [
    "launch.cmd",
    "run.bat",
    "start.com",
    "rundll32",
    "wscript",
    "winder.exe.bak",
];

/// 다른 프로그램 명령의 인수 (현재 exe · 다른 Winder 경로를 인수로 넘기는 경우 포함).
fn any_args(exe: &str) -> Vec<String> {
    let mut args: Vec<String> = plain_args().into_iter().map(str::to_owned).collect();
    args.extend([
        format!(" \"{exe}\""),
        format!(" {exe}"),
        r" D:\Apps\winder.exe".to_owned(),
        r#" "C:\Tools\Winder\winder.exe" --hotkey-agent"#.to_owned(),
        r" --target=C:\x\winder.exe".to_owned(),
    ]);
    args
}

/// `.exe` 로 끝나는 낱말이 없는 인수.
fn plain_args() -> Vec<&'static str> {
    vec![
        "",
        " --tray",
        " /background",
        " -a b c",
        "\t--minimized",
        r#" "C:\Program Files\x\y.txt""#,
        "  ",
        r" --config=C:\x\cfg.ini",
    ]
}

/// 다른 프로그램의 명령 문자열.
fn other_program_command(exe: String) -> BoxedStrategy<String> {
    let exe_programs = || program_path(OTHER_EXE_NAMES.to_vec());
    let scripts = || program_path(SCRIPT_NAMES.to_vec());
    prop_oneof![
        // .exe 프로그램 (따옴표 있음 · 없음): 인수에 winder.exe 경로가 있어도 앞의 프로그램이 대상
        4 => (
            leading_space(),
            exe_programs(),
            select(vec![Quoting::Quoted, Quoting::Unquoted]),
            select(any_args(&exe)),
        )
            .prop_map(|(lead, path, quoting, args)| render_command(lead, &path, quoting, &args)),
        // .exe 가 아닌 프로그램, 따옴표 있음: 인수는 무엇이든
        2 => (leading_space(), scripts(), select(any_args(&exe)))
            .prop_map(|(lead, path, args)| render_command(lead, &path, Quoting::Quoted, &args)),
        // .exe 가 아닌 프로그램, 따옴표 없음: 인수에 `.exe` 로 끝나는 낱말을 넣지 않는다.
        // 이 경우 무엇을 "앞의 exe 경로" 로 볼지 BR-F-43 이 정하지 않음 (tests/hotkey.rs 의
        // #[ignore] 예시와 M7 보고의 미결 사항 참조)
        2 => (leading_space(), scripts(), select(plain_args()))
            .prop_map(|(lead, path, args)| render_command(lead, &path, Quoting::Unquoted, args)),
        // 닫지 않은 따옴표
        1 => (leading_space(), exe_programs())
            .prop_map(|(lead, path)| render_command(lead, &path, Quoting::Unclosed, "")),
        // 환경 변수 경로 · 명령 모양이 아닌 문자열
        1 => select(vec![
            r"%ProgramFiles%\Tool\tool.exe --x",
            r#""%LOCALAPPDATA%\Discord\Update.exe" --processStart Discord.exe"#,
            "",
            "   ",
            "hello world",
            "rundll32 shell32.dll,Control_RunDLL desk.cpl",
        ])
        .prop_map(str::to_owned),
    ]
    .boxed()
}

fn utf16_text_until_nul(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// 문자열이 아닌 형식 값. REG_MULTI_SZ 에 Winder 명령이 들어 있어도 Windows 는 이 형식을 실행하지
/// 않으므로 Winder 를 가리키지 않는다.
fn non_string_value(exe: String) -> BoxedStrategy<RegValue> {
    let command = format!("\"{exe}\" --hotkey-agent");
    prop_oneof![
        any::<u32>().prop_map(RegValue::dword),
        any::<u64>().prop_map(|v| RegValue {
            value_type: RegType::QWORD,
            data: v.to_le_bytes().to_vec(),
        }),
        prop::collection::vec(any::<u8>(), 0..32).prop_map(RegValue::binary),
        prop::collection::vec(any::<u8>(), 0..16).prop_map(|data| RegValue {
            value_type: RegType::NONE,
            data,
        }),
        (12u32..0x1_0000, prop::collection::vec(any::<u8>(), 0..16)).prop_map(|(t, data)| {
            RegValue {
                value_type: RegType(t),
                data,
            }
        }),
        Just(RegValue::multi_sz(&[command.as_str(), "x"])),
    ]
    .boxed()
}

/// 문자열 형식이지만 내용이 임의 바이트 (잘못된 UTF-16 · 홀수 길이 포함).
fn garbage_string_value() -> BoxedStrategy<RegValue> {
    (
        select(vec![RegType::SZ, RegType::EXPAND_SZ]),
        prop::collection::vec(any::<u8>(), 0..64),
    )
        .prop_map(|(value_type, data)| RegValue { value_type, data })
        .prop_filter("garbage that happens to name winder.exe", |v| {
            let text = utf16_text_until_nul(&v.data);
            !(text.to_lowercase().contains("winder.exe")
                || text.to_uppercase().contains("WINDER.EXE"))
        })
        .boxed()
}

/// 다른 프로그램 값 (따옴표 · 공백 · 한글 경로 · 인수 유무 · 값 형식 차이).
pub fn other_program_value(exe: String) -> BoxedStrategy<RegValue> {
    prop_oneof![
        6 => other_program_command(exe.clone()).prop_flat_map(string_value),
        2 => non_string_value(exe),
        1 => garbage_string_value(),
    ]
    .boxed()
}

/// 현재 exe 와 임의 Run 값 (값 없음 / 다른 프로그램 / 현재 exe / 다른 위치 Winder).
pub fn run_case() -> BoxedStrategy<RunCase> {
    exe_path()
        .prop_flat_map(|exe| {
            let state = prop_oneof![
                1 => Just((RunKind::Absent, RunValueState::Absent)),
                3 => other_program_value(exe.clone())
                    .prop_map(|v| (RunKind::OtherProgram, RunValueState::Present(v))),
                2 => current_exe_value(exe.clone())
                    .prop_map(|v| (RunKind::CurrentExe, RunValueState::Present(v))),
                2 => other_winder_value(exe.clone())
                    .prop_map(|v| (RunKind::OtherWinder, RunValueState::Present(v))),
            ];
            (Just(exe), state).prop_map(|(exe, (kind, state))| RunCase { exe, kind, state })
        })
        .boxed()
}

/// 임의 레지스트리 값 (형식 번호 · 바이트 모두 임의).
pub fn any_reg_value() -> BoxedStrategy<RegValue> {
    (any::<u32>(), prop::collection::vec(any::<u8>(), 0..48))
        .prop_map(|(t, data)| RegValue {
            value_type: RegType(t),
            data,
        })
        .boxed()
}

/// 임의 Run 값 상태 (백업 내용 등).
pub fn any_run_state() -> BoxedStrategy<RunValueState> {
    prop_oneof![
        1 => Just(RunValueState::Absent),
        3 => run_case().prop_map(|case| case.state),
        2 => any_reg_value().prop_map(RunValueState::Present),
    ]
    .boxed()
}

// ---------- 경로 (BR-F-45) ----------

/// 구간 이름: 보통 이름 · 공백 · 한글 · 대소문자 · ß · 합자 · 드라이브 모양 (`C:`) · `?` · `UNC` · `...`.
pub fn segment_name() -> BoxedStrategy<String> {
    prop_oneof![
        3 => select(vec![
            "Users", "users", "Program Files", "a", "B", "x.exe.d", "...", "C:", "c:x", "?", "UNC",
            "unc", "한글", "새 폴더", "straße", "STRASSE", "Ä", "ä", "ﬁle", "😀",
        ])
        .prop_map(str::to_owned),
        2 => "[A-Za-z0-9가-힣ßäÄ _.-]{1,8}"
            .prop_filter("not a dot segment", |s| s != "." && s != ".."),
    ]
    .boxed()
}

/// 구간: 이름 · `.` · `..` · 빈 구간 (연속 구분자).
pub fn segment() -> BoxedStrategy<String> {
    prop_oneof![
        5 => segment_name(),
        1 => Just(".".to_owned()),
        2 => Just("..".to_owned()),
        1 => Just(String::new()),
    ]
    .boxed()
}

/// 구분자 (`\` 가 많게).
pub fn separator() -> BoxedStrategy<&'static str> {
    select(vec!["\\", "\\", "/"]).boxed()
}

/// 루트 뒤의 경로 (구간 0 ~ 7개, 끝 구분자 있음 · 없음).
pub fn path_body() -> BoxedStrategy<String> {
    (
        prop::collection::vec((segment(), separator()), 0..8),
        any::<bool>(),
        separator(),
    )
        .prop_map(|(parts, trailing, last)| {
            let mut body = String::new();
            for (i, (seg, sep)) in parts.iter().enumerate() {
                if i > 0 {
                    body.push_str(sep);
                }
                body.push_str(seg);
            }
            if trailing && !parts.is_empty() {
                body.push_str(last);
            }
            body
        })
        .boxed()
}

/// UNC 의 서버 · 공유 이름 (실제 이름: `?` · `.` · `..` · 빈 이름 아님).
pub fn unc_name() -> BoxedStrategy<String> {
    prop_oneof![
        select(vec![
            "nas", "NAS", "server01", "공유", "share", "Share$", "a b"
        ])
        .prop_map(str::to_owned),
        "[A-Za-z0-9가-힣_$-]{1,8}",
    ]
    .boxed()
}

/// 드라이브 루트 (`c:` · `C:\` · `z:/`).
pub fn drive_root() -> BoxedStrategy<String> {
    (
        select(('A'..='Z').chain('a'..='z').collect::<Vec<_>>()),
        prop_oneof![Just(""), separator()],
    )
        .prop_map(|(letter, sep)| format!("{letter}:{sep}"))
        .boxed()
}

/// 경로 입력 공간 (BR-F-45): 상대 · 루트 (`\`) · 드라이브 · UNC · `\\?\` · `\\?\UNC\` · `\\.\` (장치 경로,
/// 범위 밖이지만 멱등은 보장) 루트 + 구분자 `\` `/` · 연속 구분자 · `.` · `..` · 끝 구분자 · 대소문자 ·
/// 비 ASCII.
pub fn any_path() -> BoxedStrategy<String> {
    let unc =
        || (unc_name(), unc_name()).prop_map(|(server, share)| format!(r"\\{server}\{share}"));
    let root = prop_oneof![
        2 => Just(String::new()),
        1 => separator().prop_map(str::to_owned),
        3 => drive_root(),
        2 => unc(),
        1 => drive_root().prop_map(|d| format!(r"\\?\{d}")),
        1 => (select(vec!["UNC", "unc", "Unc"]), unc())
            .prop_map(|(u, root)| format!(r"\\?\{u}\{}", &root[2..])),
        1 => Just(r"\\.\".to_owned()),
    ];
    (root, any::<bool>(), separator(), path_body())
        .prop_map(|(root, glue, sep, body)| {
            if glue || root.is_empty() || root.ends_with(['\\', '/']) || body.is_empty() {
                format!("{root}{body}")
            } else {
                format!("{root}{sep}{body}")
            }
        })
        .boxed()
}

/// 구조 문자 (`\` `/` `?` `.` `:` 와 `C` `U` `N` 대소문자) 만 섞은 짧은 문자열 (접두어 · 루트 판정의 경계 사례).
pub fn tricky_path_text() -> BoxedStrategy<String> {
    "[\\\\/?.:CcUuNna가 ]{0,20}".boxed()
}

// ---------- 로그 (BR-F-21) ----------

/// 로그 메시지: 줄바꿈 · CR · 탭 · NUL 등 제어 문자 · U+0085 · U+2028 · U+2029 · 서로게이트 쌍
/// (BMP 밖 문자) · 한글 · 역슬래시 · 대괄호 · 콜론.
pub fn log_message() -> BoxedStrategy<String> {
    let special = select(vec![
        '\n',
        '\r',
        '\t',
        '\0',
        '\u{7}',
        '\u{b}',
        '\u{c}',
        '\u{1b}',
        '\u{7f}',
        '\u{85}',
        '\u{9f}',
        '\u{2028}',
        '\u{2029}',
        '\\',
        '[',
        ']',
        ':',
        ' ',
        '가',
        'ß',
        '😀',
        '\u{10FFFF}',
        'a',
        '0',
    ]);
    prop_oneof![
        3 => prop::collection::vec(prop_oneof![3 => special, 1 => any::<char>()], 0..48)
            .prop_map(|chars| chars.into_iter().collect::<String>()),
        1 => any::<String>(),
    ]
    .boxed()
}

// ---------- U2: 항목 목록 (BR-N-09 · 27, P-01 · P-08) ----------

/// 이름 조각: 한글 · 대소문자 혼합 · 확장자 · `*` `?` · 공백 · ß · 합자 · 이모지.
fn name_piece() -> BoxedStrategy<String> {
    prop_oneof![
        3 => select(vec![
            "보고서", "Report", "REPORT", "report", "사진", "새 폴더", "a*b", "what?", "Straße",
            "STRASSE", "ﬁle", "😀", "ÄÖ", "äö", "x.TXT", ".docx", "Program Files", "가", "A",
        ])
        .prop_map(str::to_owned),
        2 => "[A-Za-z0-9가-힣ßäÄ*?. _-]{0,8}",
    ]
    .boxed()
}

/// 항목 1개 (번호 = 식별자). 파일 이름 없는 가상 항목, 표시 이름과 다른 파일 이름 (확장자 숨김 · 지역화
/// 이름) 포함.
pub fn any_item(index: usize) -> BoxedStrategy<winder_core::task::Item> {
    (
        name_piece(),
        prop_oneof![
            2 => Just(None),
            3 => Just(Some(String::new())),
            3 => name_piece().prop_map(Some),
        ],
        prop_oneof![Just(""), Just(".txt"), Just(".DOCX"), Just(".zip")],
        any::<bool>(),
    )
        .prop_map(move |(name, file_name, ext, is_folder)| {
            let file_name = file_name.map(|f| {
                if f.is_empty() {
                    format!("{name}{ext}")
                } else {
                    format!("{f}{ext}")
                }
            });
            winder_core::task::Item {
                id: winder_core::task::ItemId::new(index.to_le_bytes().to_vec()),
                name,
                is_folder,
                icon: None,
                file_name,
                size: None,
                modified: None,
                type_text: None,
                kind: winder_core::task::ItemKind::from_folder_flag(is_folder),
            }
        })
        .boxed()
}

/// 항목 목록 (0 ~ 40개).
pub fn item_list() -> BoxedStrategy<Vec<winder_core::task::Item>> {
    (0usize..40)
        .prop_flat_map(|len| (0..len).map(any_item).collect::<Vec<_>>())
        .boxed()
}

/// 필터 · 끝부분 문자열: 빈 문자열 · 공백 · 이름 조각 · 앞뒤 공백.
pub fn filter_text() -> BoxedStrategy<String> {
    prop_oneof![
        1 => Just(String::new()),
        1 => Just("  ".to_owned()),
        4 => name_piece(),
        2 => (select(vec!["", " ", "\t"]), name_piece(), select(vec!["", " "]))
            .prop_map(|(a, b, c)| format!("{a}{b}{c}")),
    ]
    .boxed()
}

// ---------- U2: SHITEMID 기반 PIDL (BR-N-07 · 15, P-05) ----------

/// SHITEMID 내용 (길이 0 · 짧음 · 0 바이트 포함 · 최대 (`cb` = 0xFFFF) 포함).
pub fn shitem_payload() -> BoxedStrategy<Vec<u8>> {
    prop_oneof![
        2 => Just(Vec::new()),
        8 => prop::collection::vec(any::<u8>(), 0..24),
        1 => Just(vec![0u8; 4]),
        1 => Just(vec![0xAB; usize::from(u16::MAX) - 2]),
    ]
    .boxed()
}

/// SHITEMID 1개 바이트 (`cb` 포함).
pub fn shitem(payload: &[u8]) -> Vec<u8> {
    let cb = u16::try_from(payload.len() + 2).expect("SHITEMID length");
    let mut bytes = cb.to_le_bytes().to_vec();
    bytes.extend_from_slice(payload);
    bytes
}

/// 올바른 PIDL 의 구간 목록 (0 ~ 7개, 바탕 화면 = 0개).
pub fn pidl_segments() -> BoxedStrategy<Vec<Vec<u8>>> {
    prop::collection::vec(shitem_payload().prop_map(|p| shitem(&p)), 0..8).boxed()
}

/// 잘못된 PIDL 바이트: 올바른 PIDL 을 자름 (끝 표시 없음 · 길이 잘림), 끝 표시 뒤 남는 바이트, 2 미만
/// 길이 (`cb` = 1), 임의 바이트. 정답 = 모두 거부 (임의 바이트는 우연히 올바를 수 있어 따로 판정).
#[derive(Debug, Clone)]
pub enum BadPidl {
    /// 올바른 PIDL 의 앞 `cut` 바이트 (`cut` < 전체 길이).
    Truncated(Vec<u8>),
    /// 끝 표시 뒤에 바이트가 더 있음.
    TrailingBytes(Vec<u8>),
    /// 중간에 `cb` = 1 인 구간.
    TooShortItem(Vec<u8>),
}

/// [`BadPidl`] 생성기.
pub fn bad_pidl() -> BoxedStrategy<BadPidl> {
    let valid = || {
        pidl_segments().prop_map(|segments| {
            let mut bytes = segments.concat();
            bytes.extend_from_slice(&[0, 0]);
            bytes
        })
    };
    prop_oneof![
        valid()
            .prop_flat_map(|bytes| {
                let len = bytes.len();
                (Just(bytes), 0..len)
            })
            .prop_map(|(bytes, cut)| BadPidl::Truncated(bytes[..cut].to_vec())),
        (valid(), prop::collection::vec(any::<u8>(), 1..6)).prop_map(|(mut bytes, extra)| {
            bytes.extend(extra);
            BadPidl::TrailingBytes(bytes)
        }),
        (pidl_segments(), any::<u8>()).prop_map(|(segments, x)| {
            let mut bytes = segments.concat();
            bytes.extend_from_slice(&[1, 0, x]);
            bytes.extend_from_slice(&[0, 0]);
            BadPidl::TooShortItem(bytes)
        }),
    ]
    .boxed()
}

// ---------- U2: 주소 입력 분류별 (BR-N-01, P-07) ----------

/// 주소 입력 + 생성할 때 정한 분류 (정답) + 환경 변수 포함 여부.
#[derive(Debug, Clone)]
pub struct AddressCase {
    /// 입력 (앞뒤 공백 · 큰따옴표 1쌍 감싸기 포함).
    pub input: String,
    /// 정답 분류.
    pub kind: winder_core::address::InputKind,
    /// `%NAME%` 포함 (정답).
    pub has_env: bool,
}

/// 경로 구간 문자 (Windows 파일 이름 금지 문자 `\ / : * ? " < > |` · `%` 제외, 공백 · 한글 포함).
fn path_word() -> BoxedStrategy<String> {
    prop_oneof![
        select(vec![
            "Users",
            "문서",
            "새 폴더",
            "a.zip",
            "..",
            ".",
            "x y",
            "Program Files"
        ])
        .prop_map(str::to_owned),
        "[A-Za-z0-9가-힣._ -]{1,8}".prop_filter("not blank", |s| !s.trim().is_empty()),
    ]
    .boxed()
}

/// 구분자로 이은 경로 꼬리 (0 ~ 3 구간, 구분자 `\` · `/`).
fn path_tail() -> BoxedStrategy<String> {
    prop::collection::vec((select(vec!["\\", "/"]), path_word()), 0..4)
        .prop_map(|parts| parts.into_iter().map(|(s, w)| format!("{s}{w}")).collect())
        .boxed()
}

fn random_case(word: &'static str) -> BoxedStrategy<String> {
    any::<u16>()
        .prop_map(move |bits| {
            word.chars()
                .enumerate()
                .map(|(i, c)| {
                    if bits >> (i % 16) & 1 == 1 {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect()
        })
        .boxed()
}

/// 분류별 본문 (정리 전, 앞뒤 공백 없음) 과 정답.
fn address_body() -> BoxedStrategy<(String, winder_core::address::InputKind, bool)> {
    use winder_core::address::InputKind;
    let letter = || select(('A'..='Z').chain('a'..='z').collect::<Vec<_>>());
    prop_oneof![
        1 => Just((String::new(), InputKind::Empty, false)),
        2 => (random_case("shell:"), select(vec!["Downloads", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "Personal\\a", ""]))
            .prop_map(|(s, rest)| (format!("{s}{rest}"), InputKind::ShellName, false)),
        2 => (random_case("file:"), select(vec!["///C:/Users", "//server/share", "C:\\x", ""]))
            .prop_map(|(s, rest)| (format!("{s}{rest}"), InputKind::FileUri, false)),
        2 => ("[A-Za-z][A-Za-z0-9+.-]{1,8}", select(vec!["//example.com/a", "display", "x:y", ""]))
            .prop_filter("shell · file 은 별도 분류", |(scheme, _)| {
                let s = scheme.to_ascii_lowercase();
                s != "shell" && s != "file"
            })
            .prop_map(|(scheme, rest)| (format!("{scheme}:{rest}"), InputKind::OtherUri, false)),
        2 => (select(vec!["\\\\", "//"]), path_word(), path_tail())
            .prop_map(|(lead, server, tail)| (format!("{lead}{server}{tail}"), InputKind::Unc, false)),
        3 => (letter(), select(vec!["", "\\", "/", "x"]), path_tail())
            .prop_map(|(l, sep, tail)| (format!("{l}:{sep}{tail}"), InputKind::Absolute, false)),
        // 상대 경로: `:` 없음 (Windows 파일 이름 금지 문자), `\\` · `//` 로 시작하지 않음.
        4 => (
            prop_oneof![Just(String::new()), Just("\\".to_owned()), Just("..\\".to_owned())],
            path_word(),
            path_tail(),
            any::<bool>(),
        )
            .prop_map(|(lead, word, tail, env)| {
                let head = if env { "%USERPROFILE%\\" } else { "" };
                (format!("{head}{lead}{word}{tail}"), InputKind::Relative, env)
            }),
    ]
    .boxed()
}

/// 주소 입력 (분류별 본문 + 앞뒤 공백 · 큰따옴표 1쌍 감싸기).
pub fn address_case() -> BoxedStrategy<AddressCase> {
    (
        address_body(),
        select(vec!["", "", " ", "\t", "  "]),
        select(vec!["", "", " ", "\n"]),
        any::<bool>(),
        select(vec!["", " "]),
    )
        .prop_map(|((body, kind, has_env), lead, trail, quoted, inner)| {
            let wrapped = if quoted {
                format!("\"{inner}{body}{inner}\"")
            } else {
                body
            };
            AddressCase {
                input: format!("{lead}{wrapped}{trail}"),
                kind,
                has_env,
            }
        })
        .boxed()
}

// ---------- U2: 이동 명령 순서 (BR-N-11 ~ 13 · 45, P-03 · P-04 · P-06) ----------

/// 위치 번호 (0 ~ `places`-1, 작은 수라 같은 위치가 자주 나옴).
pub fn place_index(places: u8) -> BoxedStrategy<u8> {
    (0..places).boxed()
}

/// 기록 모델 명령 (P-03 · P-04).
#[derive(Debug, Clone, Copy)]
pub enum HistoryOp {
    /// Winder 요청 이동 후 도착 (같은 위치 포함).
    RequestArrive(u8),
    /// 기본 보기 안 사용자 이동 도착 (요청 없음).
    ViewArrive(u8),
    /// 요청 후 실패.
    RequestFail(u8),
    /// 요청 후 취소 (다른 폴더로 이동해 취소됨).
    RequestCancel(u8),
    /// 기록 안 이동 (음수 = 뒤로) 후 도착.
    Jump(i32),
    /// 기록 안 이동 후 도착 전에 다른 위치 요청 · 도착.
    JumpInterrupted(i32, u8),
    /// 지금 위치에 다시 도착 (새로 고침).
    SameArrive,
}

/// 기록 모델 명령 생성기.
pub fn history_op(places: u8) -> BoxedStrategy<HistoryOp> {
    let jump = || prop_oneof![(-4i32..=-1), (1i32..=4)];
    prop_oneof![
        5 => place_index(places).prop_map(HistoryOp::RequestArrive),
        2 => place_index(places).prop_map(HistoryOp::ViewArrive),
        1 => place_index(places).prop_map(HistoryOp::RequestFail),
        1 => place_index(places).prop_map(HistoryOp::RequestCancel),
        4 => jump().prop_map(HistoryOp::Jump),
        1 => (jump(), place_index(places)).prop_map(|(n, p)| HistoryOp::JumpInterrupted(n, p)),
        1 => Just(HistoryOp::SameArrive),
    ]
    .boxed()
}

/// 해석 중 사용자 이동 명령 (P-06).
#[derive(Debug, Clone, Copy)]
pub enum IntentOp {
    /// 주소 제출 (새 `Pane` key 해석 작업).
    Address(u8),
    /// 트리 · breadcrumb 요청 (`NavigateRequested`) + 기본 보기 시작 이벤트.
    Request(u8),
    /// 기본 보기 안 사용자 이동 시작 (`NavigationPending`).
    ViewPending,
    /// 기본 보기 안 사용자 이동 도착 (요청 없음, 같은 위치 포함).
    ViewArrive(u8),
    /// 요청한 이동의 도착.
    ArriveRequested,
    /// 최신 해석 작업 결과 (해석 대상 = 위치 번호).
    FinishLatest(u8),
    /// 이전 해석 작업의 늦은 결과 (`k` 번째 전).
    FinishStale(u8, u8),
}

/// 해석 중 사용자 이동 명령 생성기.
pub fn intent_op(places: u8) -> BoxedStrategy<IntentOp> {
    prop_oneof![
        3 => place_index(places).prop_map(IntentOp::Address),
        2 => place_index(places).prop_map(IntentOp::Request),
        2 => Just(IntentOp::ViewPending),
        2 => place_index(places).prop_map(IntentOp::ViewArrive),
        2 => Just(IntentOp::ArriveRequested),
        3 => place_index(places).prop_map(IntentOp::FinishLatest),
        1 => (1u8..4, place_index(places)).prop_map(|(k, p)| IntentOp::FinishStale(k, p)),
    ]
    .boxed()
}

// ---------- U3: 파일 조작 (P-01 ~ P-05, 계획 Step O5) ----------

/// 조작 종류 전체 (이름 바꾸기 = 임의 새 이름 포함, P-01).
pub fn file_op_kind() -> BoxedStrategy<winder_core::fileop::FileOpKind> {
    use winder_core::fileop::FileOpKind;
    prop_oneof![
        Just(FileOpKind::Copy),
        Just(FileOpKind::Move),
        Just(FileOpKind::Recycle),
        Just(FileOpKind::DeletePermanent),
        name_text().prop_map(|new_name| FileOpKind::Rename { new_name }),
        Just(FileOpKind::NewFolder),
        Just(FileOpKind::Paste { sequence: 0 }),
    ]
    .boxed()
}

/// 휴지통 확인 설정 (켜짐 · 꺼짐, BR-O-11).
pub fn delete_confirm() -> BoxedStrategy<winder_core::fileop::DeleteConfirm> {
    any::<bool>()
        .prop_map(|confirm_recycle| winder_core::fileop::DeleteConfirm { confirm_recycle })
        .boxed()
}

/// 제어 문자가 아닌 공백 (`str::trim` 이 떼는 문자: 반각 · 전각 · 줄바꿈 없는 공백 · em 공백).
pub const PLAIN_SPACES: [char; 4] = [' ', '\u{3000}', '\u{a0}', '\u{2003}'];

/// 이름에 쓸 수 있는 공백 아닌 문자 (영문 · 숫자 · 한글 · 마침표 · 괄호 · 하이픈 · 밑줄 · 그 밖 기호).
pub fn name_body_char() -> BoxedStrategy<char> {
    prop_oneof![
        4 => select(('a'..='z').chain('A'..='Z').chain('0'..='9').collect::<Vec<_>>()),
        4 => proptest::char::range('\u{AC00}', '\u{D7A3}'),
        2 => select(vec!['.', '(', ')', '-', '_', '~', '#', '%', '\'', '[', ']']),
        1 => select(vec!['é', 'ß', '中', '日', 'Ω', '\u{1F600}']),
    ]
    .boxed()
}

/// 금지 문자 · 제어 문자 1개 (BR-O-16): 금지 9자, C0 · DEL · C1 제어 문자 (탭 · 줄바꿈 포함).
pub fn bad_name_char() -> BoxedStrategy<char> {
    prop_oneof![
        select(winder_core::fileop::FORBIDDEN_NAME_CHARS.to_vec()),
        (0u32..0x20).prop_map(|c| char::from_u32(c).unwrap()),
        (0x7fu32..0xa0).prop_map(|c| char::from_u32(c).unwrap()),
    ]
    .boxed()
}

/// 이름 입력 문자열 (P-02 입력 공간): 한글 · 영문 · 공백 · 마침표 · 금지 문자 · 제어 문자 · 임의 문자 혼합.
pub fn name_text() -> BoxedStrategy<String> {
    let ch = prop_oneof![
        6 => name_body_char(),
        2 => select(PLAIN_SPACES.to_vec()),
        1 => bad_name_char(),
        1 => any::<char>(),
    ];
    prop::collection::vec(ch, 0..20)
        .prop_map(|chars| chars.into_iter().collect())
        .boxed()
}

/// 정답을 생성 때 정한 이름 사례 (P-02 오라클).
#[derive(Debug, Clone)]
pub struct NameCase {
    /// 입력.
    pub text: String,
    /// 정답.
    pub expected: winder_core::fileop::NameCheck,
}

/// 공백 (제어 문자 아님) 0 ~ 3개.
fn plain_spaces() -> BoxedStrategy<String> {
    prop::collection::vec(select(PLAIN_SPACES.to_vec()), 0..4)
        .prop_map(|chars| chars.into_iter().collect())
        .boxed()
}

/// 앞뒤가 공백이 아닌 쓸 수 있는 이름 (안쪽 공백 포함).
fn clean_name() -> BoxedStrategy<String> {
    let inner = prop_oneof![4 => name_body_char(), 1 => select(PLAIN_SPACES.to_vec())];
    (
        name_body_char(),
        prop::collection::vec(inner, 0..12),
        name_body_char(),
        any::<bool>(),
    )
        .prop_map(|(first, middle, last, single)| {
            if single {
                return first.to_string();
            }
            std::iter::once(first)
                .chain(middle)
                .chain(std::iter::once(last))
                .collect()
        })
        .boxed()
}

/// [`NameCase`] 생성기: 공백 + 이름 + 공백 = `Ok(이름)`, 공백뿐 = `Empty`, 깨끗한 앞부분 + 금지 · 제어 문자 + 아무
/// 뒷부분 = `Forbidden(그 문자)`.
pub fn name_case() -> BoxedStrategy<NameCase> {
    use winder_core::fileop::NameCheck;
    prop_oneof![
        3 => (plain_spaces(), clean_name(), plain_spaces()).prop_map(|(lead, name, trail)| NameCase {
            text: format!("{lead}{name}{trail}"),
            expected: NameCheck::Ok(name),
        }),
        1 => plain_spaces().prop_map(|text| NameCase {
            text,
            expected: NameCheck::Empty,
        }),
        3 => (plain_spaces(), prop::option::of(clean_name()), bad_name_char(), name_text()).prop_map(
            |(lead, head, bad, tail)| NameCase {
                text: format!("{lead}{}{bad}{tail}", head.unwrap_or_default()),
                expected: NameCheck::Forbidden(bad),
            }
        ),
    ]
    .boxed()
}

/// 선택 수 (0 · 1 · 여러 개).
pub fn selection_count() -> BoxedStrategy<usize> {
    prop_oneof![Just(0usize), Just(1usize), 2usize..1000].boxed()
}

/// 클립보드 상태.
pub fn clipboard_state() -> BoxedStrategy<winder_core::fileop::ClipboardState> {
    any::<bool>()
        .prop_map(|has_files| winder_core::fileop::ClipboardState {
            has_files,
            sequence: 0,
        })
        .boxed()
}

/// 폴더 능력 4가지.
pub fn folder_caps() -> BoxedStrategy<winder_core::fileop::FolderCaps> {
    any::<(bool, bool)>()
        .prop_map(
            |(file_system, accepts_paste)| winder_core::fileop::FolderCaps {
                file_system,
                accepts_paste,
            },
        )
        .boxed()
}

/// 진행 중 조작 · 창 닫기 명령 (P-03). 시각은 닫기 확인 명령 (`CloseCheckDue`) 으로 들어온다.
#[derive(Debug, Clone, Copy)]
pub enum CloseOp {
    /// Winder 조작 시작.
    Start,
    /// 시작한 조작 중 `k` 번째 (나머지 연산) 의 끝 (이미 끝난 것이면 같은 결과 두 번).
    Finish(usize),
    /// 모르는 `Op` key 의 끝.
    FinishUnknown(u64),
    /// 셸 프로세스 참조 수 변화.
    Refs(u32),
    /// 창 닫기 요청.
    Close,
    /// 종료 확인 시각 (500ms 뒤).
    ExitConfirmDue,
    /// 셸 참조 Warn 시각 (30분 뒤).
    RefWarnDue,
}

/// [`CloseOp`] 생성기.
pub fn close_op() -> BoxedStrategy<CloseOp> {
    prop_oneof![
        4 => Just(CloseOp::Start),
        4 => any::<usize>().prop_map(CloseOp::Finish),
        1 => (500u64..600).prop_map(CloseOp::FinishUnknown),
        3 => (0u32..3).prop_map(CloseOp::Refs),
        2 => Just(CloseOp::Close),
        3 => Just(CloseOp::ExitConfirmDue),
        1 => Just(CloseOp::RefWarnDue),
    ]
    .boxed()
}

/// 조작 · 이동 명령 (P-05).
#[derive(Debug, Clone, Copy)]
pub enum SelectOp {
    /// 위치 번호 폴더를 대상으로 조작 제출 (`true` = 새 폴더, `false` = 복사).
    Submit(u8, bool),
    /// Winder 이동 요청 (+ 기본 보기 시작 이벤트).
    Request(u8),
    /// 요청한 이동의 도착.
    ArriveRequested,
    /// 기본 보기 안 사용자 이동 (시작 + 도착).
    ViewArrive(u8),
    /// 제출한 조작 중 `k` 번째 (나머지 연산) 의 완료, 결과 항목 수.
    Finish(usize, u8),
}

/// [`SelectOp`] 생성기.
pub fn select_op(places: u8) -> BoxedStrategy<SelectOp> {
    prop_oneof![
        4 => (place_index(places), any::<bool>()).prop_map(|(p, new)| SelectOp::Submit(p, new)),
        2 => place_index(places).prop_map(SelectOp::Request),
        2 => Just(SelectOp::ArriveRequested),
        1 => place_index(places).prop_map(SelectOp::ViewArrive),
        4 => (any::<usize>(), 0u8..4).prop_map(|(k, n)| SelectOp::Finish(k, n)),
    ]
    .boxed()
}

// ---------- U4: 칼럼뷰 가상 셸 · 진행기 · 생성기 (BR-C-03 ~ 54, P-01 ~ P-08) ----------

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use winder_core::column::{ColumnModel, ColumnMove, SelectMode};
use winder_core::fileop::FolderCaps;
use winder_core::state::{Command, DEFAULT_DPI, Effect, WindowState, reduce};
use winder_core::task::{
    Item, ItemId, ItemKind, Location, PaneId, TaskKind, TaskOutcome, TaskSpec,
};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;

/// 시험 pane.
pub const RIG_PANE: PaneId = PaneId(0);

/// 구간 내용 목록으로 만든 PIDL (구간마다 [`shitem`]).
pub fn pidl_of(payloads: &[&[u8]]) -> ItemId {
    let segments: Vec<Vec<u8>> = payloads.iter().map(|p| shitem(p)).collect();
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).expect("well-formed PIDL")
}

/// `parent` 아래 구간 1개를 더한 PIDL.
pub fn child_of(parent: &ItemId, payload: &[u8]) -> ItemId {
    let mut segments: Vec<Vec<u8>> = parent
        .segments()
        .expect("well-formed parent")
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect();
    segments.push(shitem(payload));
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).expect("well-formed PIDL")
}

/// 셸 항목 위치.
pub fn place(id: &ItemId, name: &str) -> Location {
    Location::Item {
        id: id.clone(),
        name: name.to_owned(),
    }
}

/// 칼럼뷰 열거 항목 (폴더 · zip = `is_folder`, 크기 = 폴더가 아니면 이름 길이 x 10).
pub fn column_item(id: &ItemId, name: &str, kind: ItemKind) -> Item {
    Item {
        id: id.clone(),
        name: name.to_owned(),
        is_folder: kind != ItemKind::File,
        icon: None,
        file_name: Some(name.to_owned()),
        size: (kind != ItemKind::Folder).then(|| name.len() as u64 * 10),
        modified: None,
        type_text: None,
        kind,
    }
}

/// 가상 셸: 폴더 (식별자) → 항목 목록. 모르는 폴더 = 빈 목록.
#[derive(Debug, Clone, Default)]
pub struct FakeShell {
    /// 폴더별 항목 (넣은 순서, 정렬은 core 가 함).
    pub folders: BTreeMap<ItemId, Vec<Item>>,
}

impl FakeShell {
    /// `parent` 에 항목 추가 (폴더 · zip 은 빈 폴더로도 등록).
    pub fn add(&mut self, parent: &ItemId, payload: &[u8], name: &str, kind: ItemKind) -> ItemId {
        let id = child_of(parent, payload);
        self.folders
            .entry(parent.clone())
            .or_default()
            .push(column_item(&id, name, kind));
        if kind != ItemKind::File {
            self.folders.entry(id.clone()).or_default();
        }
        id
    }

    /// `parent` 에서 항목 빼기 (삭제 흉내).
    pub fn remove(&mut self, parent: &ItemId, id: &ItemId) {
        if let Some(items) = self.folders.get_mut(parent) {
            items.retain(|item| item.id != *id);
        }
    }

    /// 폴더 열거 결과.
    pub fn list(&self, folder: &Location) -> Vec<Item> {
        folder
            .item_id()
            .and_then(|id| self.folders.get(id))
            .cloned()
            .unwrap_or_default()
    }

    /// 항목 찾기 (모든 폴더).
    pub fn item(&self, id: &ItemId) -> Option<&Item> {
        self.folders.values().flatten().find(|item| item.id == *id)
    }
}

/// 칼럼뷰 시험 진행기: 창 상태 + 가상 셸 + 제출된 작업 (모든 세대) + 입력 시각.
#[derive(Debug, Clone)]
pub struct ColumnRig {
    /// 창 상태.
    pub state: WindowState,
    /// 가상 셸.
    pub shell: FakeShell,
    /// 제출된 작업 (순서대로, 대체된 것 포함).
    pub submitted: Vec<TaskSpec>,
    /// 입력 검색 시각.
    pub now: Instant,
}

impl ColumnRig {
    /// `root` 를 보여 주는 pane 0 을 칼럼뷰로 바꾼다 (열거 결과는 아직 보내지 않음).
    pub fn new(shell: FakeShell, root: Location) -> Self {
        let mut rig = Self {
            state: WindowState::new(root, ThemeInfo::default(), DEFAULT_DPI),
            shell,
            submitted: Vec::new(),
            now: Instant::now(),
        };
        rig.run(Command::SetViewMode(RIG_PANE, ViewMode::Column));
        rig
    }

    /// 명령 처리 (제출 작업 기록).
    pub fn run(&mut self, command: Command) -> Vec<Effect> {
        let fx = reduce(&mut self.state, command);
        for effect in &fx {
            if let Effect::SubmitTask(spec) = effect {
                self.submitted.push(spec.clone());
            }
        }
        fx
    }

    /// 진행 중 (최신 세대) 열 열거 작업.
    pub fn pending_columns(&self) -> Vec<TaskSpec> {
        self.submitted
            .iter()
            .filter(|s| {
                matches!(s.kind, TaskKind::EnumerateColumn { .. })
                    && self.state.tasks.is_running(&s.key)
                    && self.state.tasks.current(&s.key) == Some(s.generation)
            })
            .cloned()
            .collect()
    }

    /// 대체 · 취소된 (늦은) 열 열거 작업.
    pub fn stale_columns(&self) -> Vec<TaskSpec> {
        self.submitted
            .iter()
            .filter(|s| {
                matches!(s.kind, TaskKind::EnumerateColumn { .. })
                    && self.state.tasks.current(&s.key) != Some(s.generation)
            })
            .cloned()
            .collect()
    }

    /// 열거 결과 보내기 (`split` = 두 묶음, 마지막 묶음에 폴더 능력).
    pub fn deliver(&mut self, spec: &TaskSpec, split: bool) -> Vec<Effect> {
        let TaskKind::EnumerateColumn { folder, .. } = &spec.kind else {
            return Vec::new();
        };
        let items = self.shell.list(folder);
        let caps = Some(FolderCaps {
            file_system: true,
            accepts_paste: true,
        });
        let batch = |items: Vec<Item>, last: bool, caps: Option<FolderCaps>| {
            Command::TaskFinished(
                spec.key,
                spec.generation,
                TaskOutcome::ColumnItems { items, last, caps },
            )
        };
        if split && items.len() > 1 {
            let (a, b) = items.split_at(items.len() / 2);
            let mut fx = self.run(batch(a.to_vec(), false, None));
            fx.extend(self.run(batch(b.to_vec(), true, caps)));
            fx
        } else {
            self.run(batch(items, true, caps))
        }
    }

    /// 열 열거를 모두 끝낸다 (그 사이 새로 생기는 열 포함, 최대 64 회).
    pub fn settle(&mut self) {
        for _ in 0..64 {
            let pending = self.pending_columns();
            if pending.is_empty() {
                return;
            }
            for spec in pending {
                self.deliver(&spec, false);
            }
        }
    }

    /// 열 모델 (칼럼뷰가 아니면 패닉).
    pub fn model(&self) -> &ColumnModel {
        self.state.panes[0].column.as_ref().expect("column view")
    }

    /// 열 폴더 식별자 목록.
    pub fn folder_ids(&self) -> Vec<Option<ItemId>> {
        self.model()
            .columns
            .iter()
            .map(|c| c.folder.item_id().cloned())
            .collect()
    }

    /// 열 `k` 의 항목 `id` 를 선택 (Replace).
    pub fn click(&mut self, k: usize, id: &ItemId) -> Vec<Effect> {
        self.run(Command::ColumnSelect {
            pane: RIG_PANE,
            column: k,
            item: id.clone(),
            mode: SelectMode::Replace,
        })
    }
}

/// 칼럼뷰 불변 조건 (BR-C-03 · 01, 속성 P-01 · P-04): 열 1개 이상, 열 0 = 뿌리, 마지막이 아닌 열 i 의 선택 = 열
/// i+1 폴더 1개, 마지막 열 선택 ≠ (알려진) 폴더 1개, `active < 열 수`, pane 위치 = 활성 열 폴더.
pub fn column_invariants(state: &WindowState) -> Result<(), String> {
    for p in &state.panes {
        let Some(model) = &p.column else {
            continue;
        };
        let columns = &model.columns;
        let Some(last) = columns.last() else {
            return Err("no column".to_owned());
        };
        if !columns[0].folder.same_place(&model.root) {
            return Err("column 0 is not the root".to_owned());
        }
        for (i, pair) in columns.windows(2).enumerate() {
            let next = pair[1].folder.item_id();
            if pair[0].selection.items.len() != 1 || next != pair[0].selection.items.first() {
                return Err(format!(
                    "column {i} selection does not open column {}",
                    i + 1
                ));
            }
        }
        if let [only] = last.selection.items.as_slice()
            && last
                .items
                .iter()
                .any(|item| item.id == *only && item.kind == ItemKind::Folder)
        {
            return Err("the last column selects one folder".to_owned());
        }
        if model.active >= columns.len() {
            return Err(format!("active {} of {}", model.active, columns.len()));
        }
        if !p.location.same_place(&columns[model.active].folder) {
            return Err("location is not the active column folder".to_owned());
        }
    }
    Ok(())
}

/// 칼럼뷰 시험 이름: 숫자 섞인 한글 · 영문 · 대소문자 · 구두점.
pub fn column_name() -> BoxedStrategy<String> {
    prop_oneof![
        3 => select(vec![
            "보고서 2", "보고서 10", "보고서 02", "a2", "a10", "A1", "사진", "Zeta", "zeta", "_tmp",
            "가나", "item 3", "Item 03", "x.zip", "노트", "b", "B", "10", "9",
        ])
        .prop_map(str::to_owned),
        2 => "[ab가나0-9 _]{1,4}",
    ]
    .boxed()
}

/// 항목 종류 (폴더 · zip · 파일).
pub fn item_kind() -> BoxedStrategy<ItemKind> {
    prop_oneof![
        3 => Just(ItemKind::Folder),
        1 => Just(ItemKind::Zip),
        3 => Just(ItemKind::File),
    ]
    .boxed()
}

/// 폴더 나무 (P-01 · P-02 · P-03 · P-04): 뿌리 = 바탕 화면 아래 깊이 2 (`[A0][A1]`, 위로 가기 가능), 뿌리 아래
/// 항목 0 ~ 30 개 (앞서 만든 폴더 · zip 중 하나의 자식 → 깊이 · 폭 임의), 이름 = [`column_name`].
/// 반환 = (셸, 뿌리, 모든 폴더 · zip 식별자 (조상 · 뿌리 포함)).
pub fn column_tree() -> BoxedStrategy<(FakeShell, Location, Vec<ItemId>)> {
    prop::collection::vec(
        (any::<prop::sample::Index>(), column_name(), item_kind()),
        0..30,
    )
    .prop_map(|entries| {
        let mut shell = FakeShell::default();
        let desktop = ItemId::desktop();
        let top = shell.add(&desktop, &[0xA0], "PC", ItemKind::Folder);
        let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
        let mut folders = vec![desktop, top, root.clone()];
        for (n, (parent, name, kind)) in entries.into_iter().enumerate() {
            // 뿌리와 그 아래 폴더만 부모 후보 (조상 폴더 내용은 고정).
            let parent = folders[2 + parent.index(folders.len() - 2)].clone();
            let payload = [0x10, u8::try_from(n).expect("< 256")];
            let id = shell.add(&parent, &payload, &name, kind);
            if kind != ItemKind::File {
                folders.push(id);
            }
        }
        (shell, place(&root, "C:"), folders)
    })
    .boxed()
}

/// 칼럼뷰 명령 (P-01 · P-03 · P-04). 번호는 실행 때 그 순간의 열 · 항목 수로 나눈 나머지로 고른다.
#[derive(Debug, Clone)]
pub enum ColumnOp {
    /// 열 `col` 항목 `item` 선택.
    Select(usize, usize, SelectMode),
    /// 열 빈 공간 클릭.
    Clear(usize),
    /// 이동 키.
    Move(ColumnMove, bool),
    /// Enter · 두 번 클릭.
    Open(usize, usize),
    /// 입력 검색 (글자, 직전 입력 뒤 ms).
    TypeAhead(char, u64),
    /// Ctrl+A.
    SelectAll,
    /// 진행 중 열거 결과 1개 (`split` = 두 묶음).
    Deliver(usize, bool),
    /// 진행 중 열거 결과 모두.
    DeliverAll,
    /// 늦은 (대체 · 취소된) 열거 결과.
    DeliverStale(usize),
    /// 바깥 이동 (폴더 번호).
    Navigate(usize),
    /// 위로.
    Up,
    /// 뒤로.
    Back,
    /// 앞으로.
    Forward,
    /// 열 폴더 변경 알림.
    Changed(usize),
    /// 활성 열 (또는 그 상위) 폴더 이름 변경 (열 번호 >= 1).
    Rename(usize),
    /// 너비 조절 (`None` = 미리보기 열).
    Resize(Option<usize>, u32, bool),
}

/// [`ColumnOp`] 생성기.
pub fn column_op() -> BoxedStrategy<ColumnOp> {
    let mode = prop_oneof![
        3 => Just(SelectMode::Replace),
        1 => Just(SelectMode::Toggle),
        1 => Just(SelectMode::Extend),
    ];
    let mv = prop_oneof![
        Just(ColumnMove::Up),
        Just(ColumnMove::Down),
        Just(ColumnMove::Home),
        Just(ColumnMove::End),
        (0usize..5).prop_map(ColumnMove::PageUp),
        (0usize..5).prop_map(ColumnMove::PageDown),
        Just(ColumnMove::Left),
        Just(ColumnMove::Right),
    ];
    prop_oneof![
        6 => (any::<usize>(), any::<usize>(), mode).prop_map(|(c, i, m)| ColumnOp::Select(c, i, m)),
        1 => any::<usize>().prop_map(ColumnOp::Clear),
        4 => (mv, any::<bool>()).prop_map(|(m, e)| ColumnOp::Move(m, e)),
        2 => (any::<usize>(), any::<usize>()).prop_map(|(c, i)| ColumnOp::Open(c, i)),
        2 => (select(vec!['a', 'b', '가', '보', '1', 'z', 'A']), select(vec![0u64, 300, 1000, 1001, 5000]))
            .prop_map(|(c, gap)| ColumnOp::TypeAhead(c, gap)),
        1 => Just(ColumnOp::SelectAll),
        5 => (any::<usize>(), any::<bool>()).prop_map(|(t, s)| ColumnOp::Deliver(t, s)),
        3 => Just(ColumnOp::DeliverAll),
        2 => any::<usize>().prop_map(ColumnOp::DeliverStale),
        3 => any::<usize>().prop_map(ColumnOp::Navigate),
        1 => Just(ColumnOp::Up),
        1 => Just(ColumnOp::Back),
        1 => Just(ColumnOp::Forward),
        2 => any::<usize>().prop_map(ColumnOp::Changed),
        1 => any::<usize>().prop_map(ColumnOp::Rename),
        1 => (prop::option::of(any::<usize>()), 0u32..2000, any::<bool>())
            .prop_map(|(c, w, all)| ColumnOp::Resize(c, w, all)),
    ]
    .boxed()
}

/// [`ColumnOp`] 실행. `folders` = 바깥 이동 후보. 반환 = 실행한 명령 (없으면 `None`).
pub fn apply_column_op(
    rig: &mut ColumnRig,
    folders: &[ItemId],
    op: &ColumnOp,
    renames: &mut u8,
) -> Option<Command> {
    let model = rig.model().clone();
    let pick_col = |c: usize| c % model.columns.len();
    let command = match *op {
        ColumnOp::Select(c, i, mode) => {
            let column = &model.columns[pick_col(c)];
            let item = column.items.get(i % column.items.len().max(1))?;
            Command::ColumnSelect {
                pane: RIG_PANE,
                column: pick_col(c),
                item: item.id.clone(),
                mode,
            }
        }
        ColumnOp::Clear(c) => Command::ColumnClear {
            pane: RIG_PANE,
            column: pick_col(c),
        },
        ColumnOp::Move(mv, extend) => Command::ColumnMove {
            pane: RIG_PANE,
            mv,
            extend,
        },
        ColumnOp::Open(c, i) => {
            let column = &model.columns[pick_col(c)];
            let item = column.items.get(i % column.items.len().max(1))?;
            Command::ColumnOpen {
                pane: RIG_PANE,
                column: pick_col(c),
                item: item.id.clone(),
            }
        }
        ColumnOp::TypeAhead(ch, gap) => {
            rig.now += Duration::from_millis(gap);
            Command::ColumnTypeAhead {
                pane: RIG_PANE,
                ch,
                now: rig.now,
            }
        }
        ColumnOp::SelectAll => Command::ColumnSelectAll(RIG_PANE),
        ColumnOp::Deliver(t, split) => {
            let pending = rig.pending_columns();
            let spec = pending.get(t % pending.len().max(1))?.clone();
            rig.deliver(&spec, split);
            return None;
        }
        ColumnOp::DeliverAll => {
            for spec in rig.pending_columns() {
                rig.deliver(&spec, false);
            }
            return None;
        }
        ColumnOp::DeliverStale(t) => {
            let stale = rig.stale_columns();
            let spec = stale.get(t % stale.len().max(1))?.clone();
            rig.deliver(&spec, false);
            return None;
        }
        ColumnOp::Navigate(f) => {
            let id = &folders[f % folders.len()];
            let name = rig.shell.item(id).map_or("", |item| item.name.as_str());
            Command::NavigateRequested(RIG_PANE, place(id, name))
        }
        ColumnOp::Up => Command::GoUp(RIG_PANE),
        ColumnOp::Back => Command::GoBack(RIG_PANE),
        ColumnOp::Forward => Command::GoForward(RIG_PANE),
        ColumnOp::Changed(c) => Command::ColumnChanged {
            pane: RIG_PANE,
            folder: model.columns[pick_col(c)].folder.clone(),
        },
        ColumnOp::Rename(c) => {
            // 활성 열까지의 열 중 1개 (뿌리 제외) 의 폴더 이름을 바꾼 새 위치 (같은 상위, 새 구간).
            if model.active == 0 {
                return None;
            }
            let k = 1 + c % model.active;
            let from = model.columns[k].folder.item_id()?.clone();
            let to = child_of(&from.parent()?, &[0xEE, *renames]);
            *renames = renames.wrapping_add(1);
            let here = rig.state.panes[0].location.item_id()?.clone();
            let moved = winder_core::watch::renamed_location(&here, &from, &to)?;
            Command::LocationRenamed(RIG_PANE, place(&moved, "renamed"))
        }
        ColumnOp::Resize(c, width, all) => Command::ColumnResize {
            pane: RIG_PANE,
            column: c.map_or(winder_core::column::ColumnRef::Preview, |c| {
                winder_core::column::ColumnRef::Index(pick_col(c))
            }),
            width,
            all,
        },
    };
    rig.run(command.clone());
    Some(command)
}

/// 열 경로 모델 (P-05 · P-08): 뿌리 = 구간 `root` (내용 0x01 ~), 열 = 뿌리 + 경로 앞부분 (구간 내용 0x10 ~),
/// 열 i 의 선택 = 열 i+1 폴더, 열마다 항목 = 다음 열 폴더 (폴더) + 파일 `files` 개 (구간 내용 0x30 ~).
pub fn chain_model(root: &[u8], chain: &[u8], files: u8) -> ColumnModel {
    let root_payloads: Vec<Vec<u8>> = root.iter().map(|b| vec![*b]).collect();
    let refs: Vec<&[u8]> = root_payloads.iter().map(Vec::as_slice).collect();
    let root_id = pidl_of(&refs);
    let mut model = ColumnModel::new(place(&root_id, "root"));
    let mut folder = root_id;
    for (n, payload) in chain.iter().enumerate() {
        let next = child_of(&folder, &[*payload]);
        let id = model.issue_id();
        model.columns.push(winder_core::column::Column::new(
            id,
            place(&next, &format!("c{n}")),
            winder_core::column::DEFAULT_COLUMN_WIDTH,
        ));
        folder = next;
    }
    for k in 0..model.columns.len() {
        let here = model.columns[k].folder.item_id().cloned().expect("item");
        let next = model
            .columns
            .get(k + 1)
            .and_then(|c| c.folder.item_id().cloned());
        let column = &mut model.columns[k];
        if let Some(next) = next {
            column
                .items
                .push(column_item(&next, "next", ItemKind::Folder));
            column.selection = winder_core::column::ColumnSelection {
                items: vec![next.clone()],
                anchor: Some(next.clone()),
                focus: Some(next),
            };
        }
        for f in 0..files {
            let id = child_of(&here, &[0x30 + f]);
            column
                .items
                .push(column_item(&id, &format!("f{f}"), ItemKind::File));
        }
        column.load = winder_core::column::ColumnLoad::Ready;
    }
    model.active = model.columns.len() - 1;
    model
}

/// 바깥 이동 목적지 종류 (P-05). 정답은 이 분류에서 얻는다.
#[derive(Debug, Clone)]
pub enum NavPick {
    /// 열 j 폴더 (나머지 연산).
    Column(usize),
    /// 뿌리 + 열 경로 앞 `m` 구간 (나머지 연산, <= 경로 길이) + 새 구간 `extra` 개 (내용 0xF0 ~).
    Below(usize, u8),
    /// 뿌리 밖: `true` = 내 PC (`ThisPc`), `false` = 첫 구간이 다른 PIDL (내용 0xE0).
    Outside(bool),
}

/// (뿌리 구간, 열 경로 구간, 목적지 종류) 생성기. 뿌리 구간 0 개 = 바탕 화면 (모든 PIDL 이 그 아래).
pub fn nav_case() -> BoxedStrategy<(Vec<u8>, Vec<u8>, NavPick)> {
    (
        prop::collection::vec(1u8..0x0F, 0..3),
        prop::collection::vec(0x10u8..0x2F, 0..4),
        prop_oneof![
            any::<usize>().prop_map(NavPick::Column),
            (any::<usize>(), 1u8..4).prop_map(|(m, e)| NavPick::Below(m, e)),
            any::<bool>().prop_map(NavPick::Outside),
        ],
    )
        .boxed()
}

/// 입력 검색 시험 열 (P-07): 이름 = [`column_name`] (빈 열 포함).
pub fn type_ahead_names() -> BoxedStrategy<Vec<String>> {
    prop::collection::vec(column_name(), 0..12).boxed()
}

/// 입력 검색 키 순서 (P-07): (글자, 직전 입력 뒤 ms). 같은 글자 반복이 잦게 글자 종류를 좁힘, 간격 = 1초 경계
/// 앞뒤 포함. 제어 문자는 화면 계층이 보내지 않으므로 뺀다 (`type_ahead` 는 무시).
pub fn typed_keys() -> BoxedStrategy<Vec<(char, u64)>> {
    prop::collection::vec(
        (
            select(vec!['a', 'b', 'A', '보', '가', '1', ' ', '_', 'z']),
            select(vec![0u64, 10, 999, 1000, 1001, 3000]),
        ),
        1..16,
    )
    .boxed()
}

/// 정렬 시험 항목 (P-06): 이름 = [`column_name`] + 숫자 구간 섞음, 종류 · 크기 · 날짜 · 유형 임의 (없음 포함),
/// 식별자 = 순번 (고유).
pub fn sort_items_case() -> BoxedStrategy<Vec<Item>> {
    prop::collection::vec(
        (
            prop_oneof![
                3 => column_name(),
                2 => (column_name(), 0u64..2000).prop_map(|(n, d)| format!("{n}{d}")),
            ],
            item_kind(),
            prop::option::of(0u64..5),
            prop::option::of(0u64..5),
            prop::option::of(select(vec!["텍스트 문서", "PNG 파일", "폴더", "a2", "a10"])),
        ),
        0..30,
    )
    .prop_map(|rows| {
        rows.into_iter()
            .enumerate()
            .map(|(n, (name, kind, size, modified, type_text))| {
                let mut item = column_item(
                    &ItemId::new(u32::try_from(n).expect("small").to_be_bytes().to_vec()),
                    &name,
                    kind,
                );
                item.size = size;
                item.modified = modified.map(winder_core::task::FileTime);
                item.type_text = type_text.map(str::to_owned);
                item
            })
            .collect()
    })
    .boxed()
}

/// 정렬 기준 (P-06): 4종 + 4종 밖 1개, 방향.
pub fn sort_spec() -> BoxedStrategy<winder_core::view::SortSpec> {
    (
        select(vec![
            winder_core::view::SortKey::NAME,
            winder_core::view::SortKey::DATE_MODIFIED,
            winder_core::view::SortKey::TYPE,
            winder_core::view::SortKey::SIZE,
            "System.Author",
        ]),
        any::<bool>(),
    )
        .prop_map(|(key, descending)| winder_core::view::SortSpec {
            key: winder_core::view::SortKey::new(key),
            descending,
        })
        .boxed()
}
