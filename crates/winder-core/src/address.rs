//! 주소창 입력 분류 · 해석 요청 · 자동 완성 판정 (C-28 AddressBar 순수 부분, LC-15 · LC-22 표 타입,
//! BR-N-01 ~ 09 · 62).
//!
//! 셸에 묻지 않는 문자열 판정만 한다. 환경 변수 확장 · 셸 이름 해석 · 하위 폴더 열거 · 드라이브 종류
//! 조회는 `winder-shell` 작업 스레드가 맡는다 (BR-F-82).
//!
//! - 자동 완성은 로컬 상위에서만 (NFR Design Q1-X): UNC · 원격 드라이브 · 종류를 모르는 드라이브 ·
//!   그런 위치를 기준으로 한 상대 경로는 완성 작업을 내지 않는다 ([`completion_scope`], BR-N-62)
//! - 판정 자체는 막히지 않는다: 미리 채운 드라이브 종류 표 ([`DriveKinds`]) 와 환경 변수 조회 함수만 쓴다

use crate::path::fold_case;
use crate::task::{Item, ItemId, Location};

/// 자동 완성 후보 최대 수 (BR-N-09).
pub const COMPLETION_MAX: usize = 50;

/// 주소 입력 분류 (BR-N-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputKind {
    /// 빈 문자열 (무시, 편집 종료).
    Empty,
    /// `shell:` 로 시작 (대소문자 무시).
    ShellName,
    /// `\\` 또는 `//` 로 시작.
    Unc,
    /// 드라이브 문자 + `:` (`C:x` 포함).
    Absolute,
    /// `file:` 로 시작.
    FileUri,
    /// 그 밖의 `<scheme>:` (거부, 실행 안 함, 설계 Q2-A).
    OtherUri,
    /// 그 밖 전부 (pane 위치 기준 상대 경로, BR-N-03).
    Relative,
}

/// 분류 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classified<'a> {
    /// 분류.
    pub kind: InputKind,
    /// 정리한 입력 ([`clean`]).
    pub text: &'a str,
    /// 환경 변수 (`%NAME%`) 포함 여부 (확장은 shell).
    pub has_env: bool,
}

/// 입력 정리 (BR-N-01): 앞뒤 공백 제거 → 전체를 감싼 큰따옴표 1쌍 제거 → 다시 앞뒤 공백 제거.
///
/// Windows 경로에는 큰따옴표가 들어갈 수 없어 따옴표 1쌍까지 감싼 입력에서 멱등이다 (P-07).
pub fn clean(text: &str) -> &str {
    let trimmed = text.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted.trim()
}

/// 주소 입력 분류 (BR-N-01, 순수). 순서: 빈 문자열 → `shell:` → `file:` → 다른 스킴 → UNC → 드라이브 →
/// 상대.
///
/// 다른 스킴 = 영문자로 시작하고 영문자 · 숫자 · `+` `-` `.` 로 이어지는 2자 이상 + `:` (URI 스킴 문법,
/// `ms-settings:` 같은 이름도 거부). Windows 파일 이름에는 `:` 가 없어 상대 경로와 겹치지 않는다.
pub fn classify(text: &str) -> Classified<'_> {
    let text = clean(text);
    let kind = if text.is_empty() {
        InputKind::Empty
    } else if starts_with_ignore_case(text, "shell:") {
        InputKind::ShellName
    } else if starts_with_ignore_case(text, "file:") {
        InputKind::FileUri
    } else if scheme_len(text).is_some_and(|len| len >= 2) {
        InputKind::OtherUri
    } else if text.starts_with(r"\\") || text.starts_with("//") {
        InputKind::Unc
    } else if drive_letter(text).is_some() {
        InputKind::Absolute
    } else {
        InputKind::Relative
    };
    Classified {
        kind,
        text,
        has_env: has_env(text),
    }
}

fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// `<scheme>:` 의 스킴 길이 (`:` 앞까지). 스킴 모양이 아니면 `None`.
fn scheme_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if !bytes.first()?.is_ascii_alphabetic() {
        return None;
    }
    let len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        .count();
    (bytes.get(len) == Some(&b':')).then_some(len)
}

/// `C:` 처럼 영문자 1자 + `:` 로 시작하면 그 드라이브 문자 (대문자).
pub fn drive_letter(text: &str) -> Option<char> {
    let bytes = text.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| bytes[0].to_ascii_uppercase() as char)
}

/// `%NAME%` (이름 1자 이상, `%` 없음) 이 있는지.
pub fn has_env(text: &str) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(0) => rest = after,
            Some(_) => return true,
            None => return false,
        }
    }
    false
}

/// 환경 변수 확장 (`%NAME%` → 값, 정의 안 된 변수는 그대로, BR-N-01 · 62). `lookup` = 이름 → 값
/// (프로세스 환경 블록 등). 셸 해석 전 판정용이고 실제 해석의 확장은 shell 이 한다.
pub fn expand_env(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match lookup(&after[..end]) {
                Some(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                None => {
                    // 정의 안 된 변수: `%NAME` 을 그대로 두고 닫는 `%` 부터 다시 본다.
                    out.push('%');
                    out.push_str(&after[..end]);
                    rest = &after[end..];
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 경로 해석 요청 (BR-N-02 · 03). `base` = 상대 경로 기준 = 그 pane 의 마지막으로 이동을 마친 위치 (검색
/// 결과 화면이면 검색 범위). 명령줄 경로는 `None` (BR-F-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveRequest {
    /// 정리한 입력 (환경 변수 확장 전).
    pub text: String,
    /// 상대 경로 기준 위치.
    pub base: Option<Location>,
}

/// 경로 해석 결과 (BR-N-04). 실패는 `TaskOutcome::Failed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedTarget {
    /// 폴더처럼 열리는 항목 (zip 포함) → 이동.
    Folder(Location),
    /// 파일 → 상위 폴더로 이동 + 도착 뒤 그 파일 선택 (실행하지 않음).
    File {
        /// 상위 폴더.
        parent: Location,
        /// 파일 항목.
        item: ItemId,
    },
}

/// 주소창 구간 1개 (BR-N-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    /// 그 구간까지의 절대 PIDL (위치 `ItemId` 의 앞부분).
    pub id: ItemId,
    /// 표시 이름.
    pub name: String,
}

impl Crumb {
    /// 이 구간 위치 (구간 클릭 = 이 위치로 `NavigateRequested`).
    pub fn location(&self) -> Location {
        Location::Item {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }
}

/// 위치 표시 (BR-N-06): 구간 목록 + 편집 문자열. 작업 스레드가 위치로부터 만든다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// 구간 (바탕 화면 루트 제외, 위치가 바탕 화면 자체면 1구간).
    pub crumbs: Vec<Crumb>,
    /// 편집 문자열 (드라이브 · UNC 경로 모양 파싱 이름, 아니면 표시 이름).
    pub edit_text: String,
}

/// 드라이브 종류 (LC-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DriveKind {
    /// 고정 · RAM 디스크.
    Local,
    /// 이동식 · 광학.
    Removable,
    /// 네트워크 드라이브.
    Remote,
    /// 없음 · 모름.
    Unknown,
}

impl DriveKind {
    /// 자동 완성 열거를 해도 되는 로컬 종류인지 (BR-N-62).
    pub fn is_local(self) -> bool {
        matches!(self, DriveKind::Local | DriveKind::Removable)
    }
}

/// 드라이브 문자 26개 종류 표 (LC-22, BR-N-62). 작업 스레드가 채우고 UI 스레드 상태가 보관만 한다.
/// `None` = 아직 조회하지 않음 (시작 직후 등).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DriveKinds {
    kinds: [Option<DriveKind>; 26],
}

impl DriveKinds {
    /// 빈 표 (모두 모름).
    pub fn new() -> Self {
        Self::default()
    }

    fn index(letter: char) -> Option<usize> {
        letter
            .is_ascii_alphabetic()
            .then(|| usize::from(letter.to_ascii_uppercase() as u8 - b'A'))
    }

    /// 드라이브 문자 (대소문자 무시) 의 종류. 조회 전 · 영문자 아님 = `None`.
    pub fn get(&self, letter: char) -> Option<DriveKind> {
        Self::index(letter).and_then(|i| self.kinds[i])
    }

    /// 종류 기록 (영문자가 아니면 무시).
    pub fn set(&mut self, letter: char, kind: DriveKind) {
        if let Some(i) = Self::index(letter) {
            self.kinds[i] = Some(kind);
        }
    }

    /// 조회한 문자인지.
    pub fn is_known(&self, letter: char) -> bool {
        self.get(letter).is_some()
    }
}

/// 자동 완성 범위 판정 결과 (LC-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionScope {
    /// 완성 없음 (작업 제출 없음, 목록 없음): 상위 부분 없음 · `shell:` · URI · 네트워크 경로.
    Off,
    /// 드라이브 종류를 아직 모름 → 완성 없음 + 드라이브 종류 표 갱신 요청 (묶어서 1회).
    UnknownDrive(char),
    /// 로컬 상위: 이 상위 부분의 하위 폴더를 열거해 끝부분으로 후보를 고른다.
    Local {
        /// 상위 부분 (마지막 구분자 포함, 환경 변수 확장 전 = 입력 그대로).
        parent: String,
        /// 끝부분 (마지막 구분자 뒤).
        tail: String,
    },
}

/// 입력을 마지막 구분자 (`\` 또는 `/`) 에서 (상위 부분 (구분자 포함), 끝부분) 으로 나눈다 (BR-N-09).
/// 구분자가 없으면 `None` (상위 부분 없음).
pub fn split_parent(text: &str) -> Option<(&str, &str)> {
    let at = text.rfind(['\\', '/'])?;
    Some((&text[..=at], &text[at + 1..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Local,
    Network,
    UnknownDrive(char),
}

/// 경로 위치 판정 (BR-N-62). `path` = 환경 변수를 확장한 경로, `base` = 상대 경로 기준 위치의 경로
/// 문자열 (편집 문자열, 모르면 `None`).
fn reach(path: &str, base: Option<&str>, drives: &DriveKinds) -> Reach {
    if path.starts_with(r"\\") || path.starts_with("//") {
        return Reach::Network;
    }
    if let Some(letter) = drive_letter(path) {
        return match drives.get(letter) {
            None => Reach::UnknownDrive(letter),
            Some(kind) if kind.is_local() => Reach::Local,
            Some(_) => Reach::Network,
        };
    }
    // 상대 경로: 기준 위치가 드라이브 · UNC 경로일 때만 그 판정을 따르고, 기준을 모르거나 경로 모양이
    // 아닌 위치 (가상 폴더) 기준이면 안전 쪽 (네트워크) 으로 본다.
    match base {
        Some(base) if base.starts_with(r"\\") || base.starts_with("//") => Reach::Network,
        Some(base) if drive_letter(base).is_some() => reach(base, None, drives),
        _ => Reach::Network,
    }
}

/// 자동 완성용 네트워크 경로 판정 (BR-N-62, 순수 · 차단 없음): (1) UNC 접두어, (2) 원격 드라이브,
/// (3) 표에 없거나 종류를 모르는 드라이브, (4) 그런 기준 위치의 상대 경로 → `true`.
///
/// `parent` = 환경 변수를 확장한 상위 부분, `base` = 기준 위치의 경로 문자열 (모르면 `None`, 경로 모양이
/// 아닌 가상 위치 기준이면 안전 쪽으로 `true`).
pub fn is_network(parent: &str, base: Option<&str>, drives: &DriveKinds) -> bool {
    reach(parent, base, drives) != Reach::Local
}

/// 자동 완성 범위 (LC-15 `completion_scope`, BR-N-09 · 62). `env` = 환경 변수 조회 (프로세스 환경 블록).
///
/// 판정 대상 = 정리한 입력 ([`clean`]), 입력 중이라 닫는 따옴표가 아직 없는 여는 따옴표 1개도 뗀다.
/// 상위 부분 · 끝부분도 이 정리한 입력에서 나눈다.
pub fn completion_scope(
    text: &str,
    base: Option<&str>,
    drives: &DriveKinds,
    env: impl Fn(&str) -> Option<String>,
) -> CompletionScope {
    let cleaned = clean(text);
    let path = cleaned.strip_prefix('"').unwrap_or(cleaned);
    match classify(path).kind {
        InputKind::Empty | InputKind::ShellName | InputKind::FileUri | InputKind::OtherUri => {
            return CompletionScope::Off;
        }
        InputKind::Unc | InputKind::Absolute | InputKind::Relative => {}
    }
    let Some((parent, tail)) = split_parent(path) else {
        return CompletionScope::Off;
    };
    match reach(&expand_env(parent, env), base, drives) {
        Reach::Local => CompletionScope::Local {
            parent: parent.to_owned(),
            tail: tail.to_owned(),
        },
        Reach::Network => CompletionScope::Off,
        Reach::UnknownDrive(letter) => CompletionScope::UnknownDrive(letter),
    }
}

/// 자동 완성 후보 (BR-N-09, P-08): 비교 이름 ([`Item::match_name`]) 이 끝부분으로 시작 (`fold_case`),
/// 이름순, 최대 [`COMPLETION_MAX`] 개.
pub fn completion_candidates<'a>(entries: &'a [Item], tail: &str) -> Vec<&'a Item> {
    let wanted = fold_case(tail);
    let mut found: Vec<(String, &Item)> = entries
        .iter()
        .filter_map(|item| {
            let folded = fold_case(item.match_name());
            folded.starts_with(&wanted).then_some((folded, item))
        })
        .collect();
    found.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| x.match_name().cmp(y.match_name())));
    found
        .into_iter()
        .take(COMPLETION_MAX)
        .map(|(_, item)| item)
        .collect()
}
