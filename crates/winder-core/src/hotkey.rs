//! 실행 단축키 엔진 (C-18 LaunchHotkey, LC-11, BR-F-40 ~ BR-F-47, NFR-13 · NFR-14).
//!
//! 자동 시작 대상 = `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 1개,
//! 데이터 = `"<exe 전체 경로>" --hotkey-agent`. 레지스트리는 [`RegistryPort`], 상주 프로세스는
//! [`AgentPort`] 로만 다룬다. 실제 구현 = `winder-shell` (HKCU, 이름 있는 뮤텍스 · 메시지 전용 창 ·
//! `RegisterHotKey`), 테스트 구현 = [`MemoryRegistry`] · [`MemoryAgent`] (오류 · 등록 실패 주입).
//!
//! 리뷰 M1 보정: 쓰기 · 확인 실패 시 오래된 백업이 아니라 호출 직전 상태로 되돌리고, Winder 를
//! 가리키던 값은 원래 상태를 알 수 없어 `Absent` 로 백업하며, 다른 프로그램이 바꾼 값은 끄기에서
//! 건드리지 않는다.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::error::{AppError, AppResult};
use crate::path::{file_name, fold_case, paths_equal};
use crate::state::NoticeKind;
use crate::strings::{StrKey, text, text_with};

/// 자동 시작 키 (HKCU 기준, BR-F-40).
pub const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// 자동 시작 값 이름. Winder 가 바꾸는 Run 값은 이것 하나뿐이다.
pub const RUN_VALUE_NAME: &str = "Winder";

/// 앱 전용 키 (HKCU 기준).
pub const APP_SUBKEY: &str = r"Software\Winder";

/// 켜기 직전 Run 값 백업 (`HKCU\Software\Winder\HotkeyBackup`, 설계 Q2-A). REG_BINARY 1개.
pub const BACKUP_VALUE_NAME: &str = "HotkeyBackup";

/// 닫은 경로 불일치 안내 쌍 목록 (BR-F-44). REG_MULTI_SZ (등록 경로, 현재 경로, ...).
pub const DISMISSED_VALUE_NAME: &str = "HotkeyNoticeDismissed";

/// 기억하는 닫은 안내 쌍 최대 수 (넘으면 오래된 것부터 버림).
pub const MAX_DISMISSALS: usize = 8;

/// Winder 실행 파일 이름 (다른 위치의 Winder 판정, BR-F-43).
pub const EXE_FILE_NAME: &str = "winder.exe";

/// 상주 실행 모드 인수 (BR-F-48). Run 값 데이터 = `"<exe>" --hotkey-agent`.
pub const AGENT_ARG: &str = "--hotkey-agent";

/// 복구 명령 인수: 창 없이 끄기만 실행 (BR-F-46).
pub const HOTKEY_OFF_ARG: &str = "--hotkey-off";

// ---------- 조합 (BR-F-47) ----------

/// 조합의 키: 문자 · 숫자 · F1 ~ F24.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HotkeyKey {
    /// 영문자 `'A'` ~ `'Z'` (대문자).
    Letter(char),
    /// 숫자 0 ~ 9 (위쪽 숫자 줄).
    Digit(u8),
    /// 기능 키 F1 ~ F24 (번호).
    Function(u8),
}

impl HotkeyKey {
    /// 허용 범위 안인지.
    pub fn is_valid(self) -> bool {
        match self {
            HotkeyKey::Letter(c) => c.is_ascii_uppercase(),
            HotkeyKey::Digit(d) => d <= 9,
            HotkeyKey::Function(n) => (1..=24).contains(&n),
        }
    }

    /// 가상 키 코드 (`RegisterHotKey` 용): `'A'` = 0x41, `'0'` = 0x30, F1 = 0x70.
    pub fn vk(self) -> u16 {
        match self {
            HotkeyKey::Letter(c) => c as u16,
            HotkeyKey::Digit(d) => 0x30 + u16::from(d),
            HotkeyKey::Function(n) => 0x6F + u16::from(n),
        }
    }
}

impl fmt::Display for HotkeyKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeyKey::Letter(c) => write!(f, "{c}"),
            HotkeyKey::Digit(d) => write!(f, "{d}"),
            HotkeyKey::Function(n) => write!(f, "F{n}"),
        }
    }
}

/// 실행 단축키 조합. `win` 은 입력 · 검증용 (Win 키 조합은 항상 거부, BR-F-47).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HotkeyCombo {
    /// Ctrl.
    pub ctrl: bool,
    /// Alt.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// Windows 키 (Windows 예약이라 거부).
    pub win: bool,
    /// 키.
    pub key: HotkeyKey,
}

/// 허용하지 않는 조합 · 읽을 수 없는 조합 문자열 (BR-F-47, AC-20-4 안내).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComboError {
    /// 키 (문자 · 숫자 · F1 ~ F24) 없음.
    MissingKey,
    /// 키가 2개 이상.
    MultipleKeys,
    /// 알 수 없는 이름.
    UnknownToken(String),
    /// 허용 범위 밖 키.
    InvalidKey,
    /// Windows 키 포함.
    WinKey,
    /// 수정 키가 모자람 (Ctrl · Alt · Shift 중 2개 이상도, Alt + 문자 · 숫자도 아님).
    TooFewModifiers,
}

impl fmt::Display for ComboError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComboError::MissingKey => f.write_str(text(StrKey::ComboMissingKey)),
            ComboError::MultipleKeys => f.write_str(text(StrKey::ComboMultipleKeys)),
            ComboError::UnknownToken(token) => {
                f.write_str(&text_with(StrKey::ComboUnknownToken, &[token]))
            }
            ComboError::InvalidKey => f.write_str(text(StrKey::ComboInvalidKey)),
            ComboError::WinKey => f.write_str(text(StrKey::ComboWinKey)),
            ComboError::TooFewModifiers => f.write_str(text(StrKey::ComboTooFewModifiers)),
        }
    }
}

impl std::error::Error for ComboError {}

impl HotkeyCombo {
    /// 기본 조합 Ctrl+Alt+E (BR-F-47, `HOTKEY_DEFAULT`).
    pub const DEFAULT: HotkeyCombo = HotkeyCombo {
        ctrl: true,
        alt: true,
        shift: false,
        win: false,
        key: HotkeyKey::Letter('E'),
    };

    /// Ctrl · Alt · Shift 중 눌린 수.
    pub fn modifier_count(&self) -> usize {
        usize::from(self.ctrl) + usize::from(self.alt) + usize::from(self.shift)
    }

    /// Alt + 문자 · 숫자. 모든 앱에서 그 조합을 가져오지만 (메뉴 글쇠) 사용자가 고르면 허용한다. Alt+F4 같은
    /// Windows 조합이 있는 F 키와, 글자 입력 · 앱 기본 키인 Shift · Ctrl 단독은 받지 않는다.
    fn is_alt_character(&self) -> bool {
        self.alt
            && self.modifier_count() == 1
            && matches!(self.key, HotkeyKey::Letter(_) | HotkeyKey::Digit(_))
    }

    /// 조합 검증 (BR-F-47): (Ctrl · Alt · Shift 중 2개 이상 + 문자 · 숫자 · F1 ~ F24) 또는 (Alt + 문자 · 숫자),
    /// Win 키 없음.
    pub fn validate(&self) -> Result<(), ComboError> {
        if self.win {
            Err(ComboError::WinKey)
        } else if !self.key.is_valid() {
            Err(ComboError::InvalidKey)
        } else if self.modifier_count() < 2 && !self.is_alt_character() {
            Err(ComboError::TooFewModifiers)
        } else {
            Ok(())
        }
    }
}

/// `Ctrl+Alt+E` 형식 (Ctrl, Alt, Shift, Win 순).
impl fmt::Display for HotkeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.alt, "Alt+"),
            (self.shift, "Shift+"),
            (self.win, "Win+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        write!(f, "{}", self.key)
    }
}

/// `ctrl+alt+e`, `Ctrl + Shift + F5` 등 (대소문자 · 공백 무시). 결과는 [`HotkeyCombo::validate`] 를
/// 통과한 조합만.
impl FromStr for HotkeyCombo {
    type Err = ComboError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
        let mut key = None;
        for raw in text.split('+') {
            let token = raw.trim().to_ascii_lowercase();
            let parsed = match token.as_str() {
                "ctrl" | "control" => {
                    ctrl = true;
                    None
                }
                "alt" => {
                    alt = true;
                    None
                }
                "shift" => {
                    shift = true;
                    None
                }
                "win" | "windows" => {
                    win = true;
                    None
                }
                t => Some(
                    parse_key(t).ok_or_else(|| ComboError::UnknownToken(raw.trim().to_owned()))?,
                ),
            };
            if let Some(k) = parsed {
                if key.is_some() {
                    return Err(ComboError::MultipleKeys);
                }
                key = Some(k);
            }
        }
        let combo = HotkeyCombo {
            ctrl,
            alt,
            shift,
            win,
            key: key.ok_or(ComboError::MissingKey)?,
        };
        combo.validate()?;
        Ok(combo)
    }
}

fn parse_key(token: &str) -> Option<HotkeyKey> {
    let bytes = token.as_bytes();
    match bytes {
        [c] if c.is_ascii_alphabetic() => Some(HotkeyKey::Letter(c.to_ascii_uppercase() as char)),
        [d] if d.is_ascii_digit() => Some(HotkeyKey::Digit(d - b'0')),
        [b'f', rest @ ..] if !rest.is_empty() && rest.iter().all(u8::is_ascii_digit) => {
            let n: u8 = token[1..].parse().ok()?;
            let key = HotkeyKey::Function(n);
            key.is_valid().then_some(key)
        }
        _ => None,
    }
}

// ---------- 레지스트리 값 ----------

/// 레지스트리 값 형식 번호 (`REG_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegType(pub u32);

impl RegType {
    /// `REG_NONE`.
    pub const NONE: RegType = RegType(0);
    /// `REG_SZ`.
    pub const SZ: RegType = RegType(1);
    /// `REG_EXPAND_SZ`.
    pub const EXPAND_SZ: RegType = RegType(2);
    /// `REG_BINARY`.
    pub const BINARY: RegType = RegType(3);
    /// `REG_DWORD`.
    pub const DWORD: RegType = RegType(4);
    /// `REG_MULTI_SZ`.
    pub const MULTI_SZ: RegType = RegType(7);
    /// `REG_QWORD`.
    pub const QWORD: RegType = RegType(11);

    /// 표시 이름.
    pub fn name(self) -> String {
        match self {
            RegType::NONE => "REG_NONE".to_owned(),
            RegType::SZ => "REG_SZ".to_owned(),
            RegType::EXPAND_SZ => "REG_EXPAND_SZ".to_owned(),
            RegType::BINARY => "REG_BINARY".to_owned(),
            RegType::DWORD => "REG_DWORD".to_owned(),
            RegType::MULTI_SZ => "REG_MULTI_SZ".to_owned(),
            RegType::QWORD => "REG_QWORD".to_owned(),
            RegType(other) => format!("REG_TYPE_{other}"),
        }
    }
}

/// 레지스트리 값 (형식 + 원본 바이트). 원복할 때 형식 · 바이트를 그대로 되쓴다 (NFR-14).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RegValue {
    /// 형식.
    pub value_type: RegType,
    /// 원본 바이트 (문자열 형식은 UTF-16LE).
    pub data: Vec<u8>,
}

impl RegValue {
    /// `REG_SZ` (UTF-16LE + 끝 NUL, `RegSetValueExW` 가 기대하는 모양).
    pub fn sz(text: &str) -> Self {
        Self {
            value_type: RegType::SZ,
            data: utf16le_with_nul(text),
        }
    }

    /// `REG_EXPAND_SZ`.
    pub fn expand_sz(text: &str) -> Self {
        Self {
            value_type: RegType::EXPAND_SZ,
            data: utf16le_with_nul(text),
        }
    }

    /// `REG_BINARY`.
    pub fn binary(data: Vec<u8>) -> Self {
        Self {
            value_type: RegType::BINARY,
            data,
        }
    }

    /// `REG_DWORD`.
    pub fn dword(value: u32) -> Self {
        Self {
            value_type: RegType::DWORD,
            data: value.to_le_bytes().to_vec(),
        }
    }

    /// `REG_MULTI_SZ` (문자열마다 NUL, 끝에 NUL 하나 더).
    pub fn multi_sz<S: AsRef<str>>(items: &[S]) -> Self {
        let mut data = Vec::new();
        for item in items {
            data.extend(utf16le_with_nul(item.as_ref()));
        }
        data.extend([0, 0]);
        Self {
            value_type: RegType::MULTI_SZ,
            data,
        }
    }

    /// `REG_SZ` · `REG_EXPAND_SZ` 의 문자열 (첫 NUL 앞까지). 다른 형식은 `None`.
    pub fn text(&self) -> Option<String> {
        if self.value_type != RegType::SZ && self.value_type != RegType::EXPAND_SZ {
            return None;
        }
        let units: Vec<u16> = utf16_units(&self.data).take_while(|&u| u != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// `REG_MULTI_SZ` 의 문자열 목록 (빈 문자열 = 목록 끝). 다른 형식은 `None`.
    pub fn strings(&self) -> Option<Vec<String>> {
        if self.value_type != RegType::MULTI_SZ {
            return None;
        }
        let units: Vec<u16> = utf16_units(&self.data).collect();
        Some(
            units
                .split(|&u| u == 0)
                .take_while(|s| !s.is_empty())
                .map(String::from_utf16_lossy)
                .collect(),
        )
    }

    /// 안내용 표기: 문자열 형식은 문자열, 그 밖은 `[형식] n바이트`.
    pub fn describe(&self) -> String {
        self.text().unwrap_or_else(|| {
            text_with(
                StrKey::RegValueBytes,
                &[&self.value_type.name(), &self.data.len().to_string()],
            )
        })
    }
}

fn utf16le_with_nul(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn utf16_units(data: &[u8]) -> impl Iterator<Item = u16> + '_ {
    data.chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
}

/// 자동 시작 값 상태 (값 없음 / 값 있음 = 형식 · 바이트 그대로).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RunValueState {
    /// 값 없음.
    Absent,
    /// 값 있음.
    Present(RegValue),
}

impl From<Option<RegValue>> for RunValueState {
    fn from(value: Option<RegValue>) -> Self {
        value.map_or(RunValueState::Absent, RunValueState::Present)
    }
}

impl RunValueState {
    /// 값 (없으면 `None`).
    pub fn value(&self) -> Option<&RegValue> {
        match self {
            RunValueState::Absent => None,
            RunValueState::Present(value) => Some(value),
        }
    }
}

/// 켜기 직전 Run 값 사본 + 백업 시각 (설계 Q2-A). [`BACKUP_VALUE_NAME`] 에 REG_BINARY 1개로 저장
/// (한 번의 쓰기라 일부만 저장되는 일이 없음).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBackup {
    /// 켜기 직전 상태 (Winder 를 가리키던 값이면 `Absent`).
    pub state: RunValueState,
    /// 백업 시각 (UNIX epoch 밀리초).
    pub saved_at_ms: u64,
}

const BACKUP_MAGIC: &[u8; 4] = b"WHB1";

impl HotkeyBackup {
    /// 저장 형식: `WHB1` + 있음 (u8) + 시각 (u64 LE) [+ 형식 (u32 LE) + 길이 (u32 LE) + 바이트].
    pub fn encode(&self) -> RegValue {
        let mut data = BACKUP_MAGIC.to_vec();
        match &self.state {
            RunValueState::Absent => {
                data.push(0);
                data.extend(self.saved_at_ms.to_le_bytes());
            }
            RunValueState::Present(value) => {
                data.push(1);
                data.extend(self.saved_at_ms.to_le_bytes());
                data.extend(value.value_type.0.to_le_bytes());
                data.extend((value.data.len() as u32).to_le_bytes());
                data.extend(&value.data);
            }
        }
        RegValue::binary(data)
    }

    /// [`HotkeyBackup::encode`] 의 역. 형식이 맞지 않으면 `None` (손상된 백업 = 백업 없음으로 취급).
    pub fn decode(value: &RegValue) -> Option<Self> {
        if value.value_type != RegType::BINARY {
            return None;
        }
        let rest = value.data.strip_prefix(BACKUP_MAGIC)?;
        let (&present, rest) = rest.split_first()?;
        let (saved_at, rest) = rest.split_first_chunk::<8>()?;
        let saved_at_ms = u64::from_le_bytes(*saved_at);
        let state = match present {
            0 if rest.is_empty() => RunValueState::Absent,
            1 => {
                let (value_type, rest) = rest.split_first_chunk::<4>()?;
                let (len, data) = rest.split_first_chunk::<4>()?;
                if u32::from_le_bytes(*len) as usize != data.len() {
                    return None;
                }
                RunValueState::Present(RegValue {
                    value_type: RegType(u32::from_le_bytes(*value_type)),
                    data: data.to_vec(),
                })
            }
            _ => return None,
        };
        Some(Self { state, saved_at_ms })
    }
}

// ---------- 상태 (BR-F-43) ----------

/// 실행 단축키 상태 (BR-F-43, AC-20-4 표시).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyStatus {
    /// Run 값 없음 = 꺼짐.
    Off,
    /// Run 값이 현재 exe 를 가리키고 상주 프로세스가 조합을 등록함.
    Ok,
    /// Run 값이 다른 위치의 `winder.exe` 를 가리킴 (자동 수정 안 함, BR-F-44).
    PathMismatch {
        /// Run 값의 exe 경로 (원문).
        registered: String,
        /// 현재 exe 경로.
        current: String,
    },
    /// Run 값을 다른 프로그램이 바꿈 (끄기에서도 건드리지 않음).
    ChangedByOther {
        /// 지금 값 (안내용 표기).
        value: String,
    },
    /// 다른 프로그램이 이 조합을 이미 등록함 (`ERROR_HOTKEY_ALREADY_REGISTERED`).
    HotkeyTaken {
        /// 등록하려던 조합.
        combo: HotkeyCombo,
    },
    /// Run 값은 정상이지만 상주 프로세스가 없음 (Windows 설정에서 자동 시작이 꺼졌을 수 있음).
    AgentNotRunning,
}

impl HotkeyStatus {
    /// 상태 표시 문구 (AC-20-4).
    pub fn label(&self) -> String {
        match self {
            HotkeyStatus::Off => text(StrKey::HotkeyStatusOff).to_owned(),
            HotkeyStatus::Ok => text(StrKey::HotkeyStatusOk).to_owned(),
            HotkeyStatus::PathMismatch { registered, .. } => {
                text_with(StrKey::HotkeyStatusPathMismatch, &[registered])
            }
            HotkeyStatus::ChangedByOther { value } => {
                text_with(StrKey::HotkeyStatusChangedByOther, &[value])
            }
            HotkeyStatus::HotkeyTaken { combo } => {
                text_with(StrKey::HotkeyStatusTaken, &[&combo.to_string()])
            }
            HotkeyStatus::AgentNotRunning => text(StrKey::HotkeyStatusAgentNotRunning).to_owned(),
        }
    }
}

/// 닫은 경로 불일치 안내 쌍 (BR-F-44). 같은 쌍은 다시 안내하지 않는다.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoticeDismissal {
    /// Run 값의 exe 경로.
    pub registered: String,
    /// 그때의 현재 exe 경로.
    pub current: String,
}

impl NoticeDismissal {
    /// 같은 쌍인지 (정규화 후 대소문자 무시 비교).
    pub fn matches(&self, registered: &str, current: &str) -> bool {
        paths_equal(&self.registered, registered) && paths_equal(&self.current, current)
    }
}

// ---------- 포트 ----------

/// HKCU 레지스트리 값 단위 읽기 · 쓰기 · 삭제 (BR-F-40). `subkey` = HKCU 기준 하위 키 경로.
/// 실제 구현은 키 자체 (특히 `Run` 키) 를 지우지 않는다.
pub trait RegistryPort {
    /// 값 읽기 (없으면 `None`).
    fn read_value(&self, subkey: &str, name: &str) -> AppResult<Option<RegValue>>;
    /// 값 쓰기 (키가 없으면 만듦).
    fn write_value(&mut self, subkey: &str, name: &str, value: &RegValue) -> AppResult<()>;
    /// 값 삭제 (없으면 성공).
    fn delete_value(&mut self, subkey: &str, name: &str) -> AppResult<()>;
}

/// 조합 등록 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    /// 등록됨.
    Registered,
    /// 다른 프로그램이 이미 등록 (`ERROR_HOTKEY_ALREADY_REGISTERED`).
    Taken,
}

/// [`AgentPort::start_or_reregister`] 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentStart {
    /// 이번 호출에서 상주 프로세스를 새로 시작했는지.
    pub started: bool,
    /// 조합 등록 결과.
    pub registration: Registration,
}

/// 상주 프로세스 상태 (BR-F-43 판정 입력).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    /// 상주 프로세스 없음.
    NotRunning,
    /// 실행 중, 조합 등록됨.
    Registered(HotkeyCombo),
    /// 실행 중, 조합 등록 실패 (다른 프로그램이 사용 중).
    Taken(HotkeyCombo),
}

/// 상주 프로세스 제어 (BR-F-48). 사용자 세션당 1개.
pub trait AgentPort {
    /// 상주 프로세스가 없으면 시작해 `combo` 를 등록하고, 실행 중이면 `combo` 로 다시 등록한다.
    /// 다시 등록이 `Taken` 이면 실행 중이던 상주 프로세스는 이전 조합을 유지한다.
    /// 오류를 돌려줄 때는 이번 호출에서 시작한 상주 프로세스를 남기지 않는다.
    fn start_or_reregister(&mut self, combo: HotkeyCombo) -> AppResult<AgentStart>;
    /// 상주 프로세스 종료 (단축키 해제). 실행 중이 아니면 아무것도 하지 않음.
    fn stop(&mut self) -> AppResult<()>;
    /// 현재 상태.
    fn state(&self) -> AppResult<AgentState>;
}

// ---------- 순수 판정 ----------

/// 쓰기를 허용하는 레지스트리 대상인지 (BR-F-40, 쓰기 대상 고정): Run 의 `Winder` 값 1개와
/// `HKCU\Software\Winder` 아래만. 대소문자 무시.
pub fn is_allowed_registry_target(subkey: &str, name: &str) -> bool {
    let key = fold_case(subkey.trim_end_matches('\\'));
    let app = fold_case(APP_SUBKEY);
    (key == fold_case(RUN_SUBKEY) && fold_case(name) == fold_case(RUN_VALUE_NAME))
        || key == app
        || key.starts_with(&format!("{app}\\"))
}

/// 따옴표 없는 명령에서 앞 프로그램의 끝으로 보는 확장자 (BR-F-43 경로 추출).
const PROGRAM_EXTENSIONS: [&str; 4] = [".exe", ".com", ".bat", ".cmd"];

/// 명령 문자열 앞의 실행 프로그램 경로 (BR-F-43, 경로 추출 보정).
///
/// - `"C:\a b\winder.exe" --x` → 따옴표 안 (닫는 따옴표가 없으면 끝까지)
/// - 따옴표 없고 첫 낱말에 경로 구분자가 없음 → PATH 로 찾는 명령 이름 (`cmd /c ...` → `cmd`)
/// - 따옴표 없고 경로 → 바로 뒤에 공백이나 끝이 오는 가장 앞의 실행 파일 확장자 (`.exe` · `.com` ·
///   `.bat` · `.cmd`) 까지. `C:\Program Files\x.exe.d\winder.exe` 처럼 이름 중간의 `.exe` 에서는
///   자르지 않고, `C:\Tools\launch.cmd D:\Apps\winder.exe` 는 앞 프로그램 `launch.cmd` 로 본다
///   (인수의 winder.exe 를 Winder 로 오인해 다른 프로그램 값을 지우지 않게, BR-F-42). 확장자가
///   없으면 첫 공백 앞까지
/// - 앞뒤 공백 제거
pub fn command_exe_path(command: &str) -> String {
    let text = command.trim_start();
    if let Some(rest) = text.strip_prefix('"') {
        let inner = rest.split('"').next().unwrap_or(rest);
        return inner.trim().to_owned();
    }
    let first = text.split_whitespace().next().unwrap_or("");
    if !first.contains(['\\', '/']) {
        return first.to_owned();
    }
    // to_ascii_lowercase 는 바이트 길이를 바꾸지 않으므로 위치를 원문에 그대로 쓴다.
    let lower = text.to_ascii_lowercase();
    let mut earliest: Option<usize> = None;
    for ext in PROGRAM_EXTENSIONS {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(ext) {
            let end = from + pos + ext.len();
            if text[end..].chars().next().is_none_or(char::is_whitespace) {
                earliest = Some(earliest.map_or(end, |e| e.min(end)));
                break;
            }
            from += pos + 1;
        }
    }
    match earliest {
        Some(end) => text[..end].trim().to_owned(),
        None => first.to_owned(),
    }
}

/// 켜기 때 쓰는 Run 값: REG_SZ `"<exe>" --hotkey-agent`.
pub fn run_value_for(exe: &str) -> RegValue {
    RegValue::sz(&format!("\"{exe}\" {AGENT_ARG}"))
}

/// Run 값이 가리키는 대상.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunTarget {
    /// 값 없음.
    Absent,
    /// 현재 exe (정규화 후 대소문자 무시 비교).
    CurrentExe,
    /// 다른 위치의 `winder.exe`.
    OtherWinder {
        /// 값의 exe 경로 (원문).
        registered: String,
    },
    /// 그 밖 (다른 프로그램, 문자열이 아닌 형식).
    Other {
        /// 안내용 표기.
        value: String,
    },
}

/// Run 값 분류. 환경 변수 (`%LOCALAPPDATA%` 등) 는 확장하지 않고 글자 그대로 비교한다.
pub fn classify_run_value(run: &RunValueState, exe: &str) -> RunTarget {
    let RunValueState::Present(value) = run else {
        return RunTarget::Absent;
    };
    let Some(text) = value.text() else {
        return RunTarget::Other {
            value: value.describe(),
        };
    };
    let registered = command_exe_path(&text);
    if !registered.is_empty() && paths_equal(&registered, exe) {
        RunTarget::CurrentExe
    } else if fold_case(file_name(&registered)) == fold_case(EXE_FILE_NAME) {
        RunTarget::OtherWinder { registered }
    } else {
        RunTarget::Other { value: text }
    }
}

/// Run 값이 (어느 경로든) Winder 를 가리키는지 (BR-F-41 (4), BR-F-42).
pub fn points_to_winder(run: &RunValueState, exe: &str) -> bool {
    matches!(
        classify_run_value(run, exe),
        RunTarget::CurrentExe | RunTarget::OtherWinder { .. }
    )
}

/// 상태 판정 (BR-F-43, 순수 함수).
pub fn status_from(run: &RunValueState, agent: &AgentState, exe: &str) -> HotkeyStatus {
    match classify_run_value(run, exe) {
        RunTarget::Absent => HotkeyStatus::Off,
        RunTarget::CurrentExe => match *agent {
            AgentState::NotRunning => HotkeyStatus::AgentNotRunning,
            AgentState::Taken(combo) => HotkeyStatus::HotkeyTaken { combo },
            AgentState::Registered(_) => HotkeyStatus::Ok,
        },
        RunTarget::OtherWinder { registered } => HotkeyStatus::PathMismatch {
            registered,
            current: exe.to_owned(),
        },
        RunTarget::Other { value } => HotkeyStatus::ChangedByOther { value },
    }
}

// ---------- 엔진 (BR-F-41 · 42 · 43) ----------

/// Run 값 읽기.
pub fn read_run_value(registry: &dyn RegistryPort) -> AppResult<RunValueState> {
    Ok(registry.read_value(RUN_SUBKEY, RUN_VALUE_NAME)?.into())
}

/// Run 값을 `state` 로 맞춤 (`Absent` = 값 삭제).
fn write_run_value(registry: &mut dyn RegistryPort, state: &RunValueState) -> AppResult<()> {
    match state {
        RunValueState::Absent => registry.delete_value(RUN_SUBKEY, RUN_VALUE_NAME),
        RunValueState::Present(value) => registry.write_value(RUN_SUBKEY, RUN_VALUE_NAME, value),
    }
}

/// 백업 읽기. 손상된 백업은 없음으로 본다.
pub fn load_backup(registry: &dyn RegistryPort) -> AppResult<Option<HotkeyBackup>> {
    Ok(registry
        .read_value(APP_SUBKEY, BACKUP_VALUE_NAME)?
        .as_ref()
        .and_then(HotkeyBackup::decode))
}

fn delete_backup(registry: &mut dyn RegistryPort) -> AppResult<()> {
    registry.delete_value(APP_SUBKEY, BACKUP_VALUE_NAME)
}

/// 상태 진단 (BR-F-43).
pub fn status(
    registry: &dyn RegistryPort,
    agent: &dyn AgentPort,
    exe: &str,
) -> AppResult<HotkeyStatus> {
    let run = read_run_value(registry)?;
    Ok(status_from(&run, &agent.state()?, exe))
}

/// 켜기 · 조합 변경 (BR-F-41). `exe` = 현재 exe 전체 경로, `now_ms` = 백업 시각.
///
/// 1. 조합 검증 (BR-F-47) → 거부 = `Unsupported` 오류
/// 2. 상주 프로세스 시작 또는 다시 등록. `Taken` 이면 이번에 시작한 상주 프로세스를 끄고
///    `Ok(HotkeyTaken)` (Run 값은 쓰지 않음)
/// 3. Run 값 `before` 읽기. 이미 현재 exe 를 가리키면 `Ok(Ok)`
/// 4. 백업이 없을 때만 백업 저장 (최초 원래 상태 보존). `before` 가 어느 경로든 Winder 면 `Absent`
/// 5. Run 값 쓰기 → 6. 다시 읽어 확인. 실패 · 불일치면 `before` 로 되돌리고, 다시 읽어 `before` 와
///    같으면 이번에 만든 백업 삭제, 이번에 시작한 상주 프로세스 종료 후 오류
pub fn enable(
    registry: &mut dyn RegistryPort,
    agent: &mut dyn AgentPort,
    combo: HotkeyCombo,
    exe: &str,
    now_ms: u64,
) -> AppResult<HotkeyStatus> {
    combo
        .validate()
        .map_err(|e| AppError::unsupported(format!("실행 단축키 조합 {combo}: {e}")))?;
    let start = agent.start_or_reregister(combo)?;
    if start.registration == Registration::Taken {
        if start.started {
            agent.stop()?;
        }
        return Ok(HotkeyStatus::HotkeyTaken { combo });
    }
    apply_run_value(registry, exe, now_ms).inspect_err(|_| {
        if start.started {
            let _ = agent.stop();
        }
    })
}

/// [`enable`] 3 ~ 6 단계.
fn apply_run_value(
    registry: &mut dyn RegistryPort,
    exe: &str,
    now_ms: u64,
) -> AppResult<HotkeyStatus> {
    let before = read_run_value(registry)?;
    if classify_run_value(&before, exe) == RunTarget::CurrentExe {
        return Ok(HotkeyStatus::Ok);
    }
    let created_backup = if load_backup(registry)?.is_none() {
        let original = if points_to_winder(&before, exe) {
            RunValueState::Absent
        } else {
            before.clone()
        };
        let backup = HotkeyBackup {
            state: original,
            saved_at_ms: now_ms,
        };
        registry.write_value(APP_SUBKEY, BACKUP_VALUE_NAME, &backup.encode())?;
        true
    } else {
        false
    };
    let expected = RunValueState::Present(run_value_for(exe));
    let Err(error) = write_and_verify(registry, &expected) else {
        return Ok(HotkeyStatus::Ok);
    };
    // 리뷰 M1: 오래된 백업이 아니라 호출 직전 상태로 되돌린다. 되돌린 결과는 다시 읽어 판단한다
    // (쓰기가 처음부터 실패했으면 되돌리기 쓰기가 실패해도 값은 이미 `before`).
    let rollback = write_run_value(registry, &before);
    let restored = read_run_value(registry).is_ok_and(|now| now == before);
    if restored {
        if created_backup {
            let _ = delete_backup(registry);
        }
        return Err(error);
    }
    // 되돌리지 못하면 원래 상태를 담은 백업은 남겨 둔다 (끄기 · `--hotkey-off` 로 복구).
    let reason = match rollback {
        // check:diagnostic-context: 되돌리기 결과를 오류 문맥 (`AppError::at`) 에 덧붙이는 진단 문구.
        Err(rollback) => format!("되돌리기도 실패: {}", rollback.summary()),
        Ok(()) => "되돌린 값 확인 실패".to_owned(),
    };
    Err(AppError::at(
        error.kind,
        format!("{} ({reason})", error.context),
        error.site,
    ))
}

fn write_and_verify(registry: &mut dyn RegistryPort, expected: &RunValueState) -> AppResult<()> {
    write_run_value(registry, expected)?;
    let actual = read_run_value(registry)?;
    if actual == *expected {
        Ok(())
    } else {
        Err(AppError::io(format!(
            "자동 시작 값 확인 실패: 쓴 값과 읽은 값이 다름 ({})",
            actual
                .value()
                .map_or_else(|| "값 없음".to_owned(), RegValue::describe)
        )))
    }
}

/// 끄기 (BR-F-42, `--hotkey-off` BR-F-46). 반환 = `Off` (복원 · 삭제 · 이미 꺼짐), 다른 프로그램이
/// 바꾼 값을 건드리지 않고 둔 경우만 `ChangedByOther` (호출 측이 안내).
///
/// - 상주 프로세스 종료 (실패해도 Run 값 처리는 계속하고, 그 뒤 종료 오류를 돌려줌)
/// - Run 값이 Winder 를 가리키지 않으면 (꺼짐 · 다른 프로그램이 바꿈) 값은 건드리지 않고 백업만 삭제
/// - Winder 를 가리키면: 백업 상태로 복원 (백업 없음 = 값 삭제) → 다시 읽어 확인 → 백업 삭제.
///   확인에 실패하면 백업을 남겨 다시 시도할 수 있게 한다
pub fn disable(
    registry: &mut dyn RegistryPort,
    agent: &mut dyn AgentPort,
    exe: &str,
) -> AppResult<HotkeyStatus> {
    let stopped = agent.stop();
    let status = restore_run_value(registry, exe)?;
    stopped.map(|()| status)
}

fn restore_run_value(registry: &mut dyn RegistryPort, exe: &str) -> AppResult<HotkeyStatus> {
    let current = read_run_value(registry)?;
    if !points_to_winder(&current, exe) {
        delete_backup(registry)?;
        return Ok(status_from(&current, &AgentState::NotRunning, exe));
    }
    let target = load_backup(registry)?.map_or(RunValueState::Absent, |b| b.state);
    write_run_value(registry, &target)?;
    let actual = read_run_value(registry)?;
    if actual != target {
        return Err(AppError::io(
            "자동 시작 값 복원 확인 실패: 백업을 남겨 두었습니다 (다시 끄기로 재시도)",
        ));
    }
    delete_backup(registry)?;
    Ok(HotkeyStatus::Off)
}

// ---------- 경로 불일치 안내 (BR-F-44) ----------

/// 경로 불일치 안내 문구 (BR-F-44).
pub fn path_mismatch_message(registered: &str) -> String {
    text_with(StrKey::HotkeyPathMismatch, &[registered])
}

/// 시작 시 안내 (BR-F-44): `PathMismatch` 이고 닫은 적 없는 쌍이면 배너. 자동 수정은 하지 않음.
pub fn startup_notice(status: &HotkeyStatus, dismissed: &[NoticeDismissal]) -> Option<NoticeKind> {
    let HotkeyStatus::PathMismatch {
        registered,
        current,
    } = status
    else {
        return None;
    };
    if dismissed.iter().any(|d| d.matches(registered, current)) {
        return None;
    }
    Some(NoticeKind::HotkeyPathMismatch {
        registered: registered.clone(),
        current: current.clone(),
    })
}

/// 닫은 안내 쌍 목록 읽기 (형식이 다르면 빈 목록).
pub fn load_dismissals(registry: &dyn RegistryPort) -> AppResult<Vec<NoticeDismissal>> {
    let strings = registry
        .read_value(APP_SUBKEY, DISMISSED_VALUE_NAME)?
        .and_then(|v| v.strings())
        .unwrap_or_default();
    Ok(strings
        .chunks_exact(2)
        .map(|pair| NoticeDismissal {
            registered: pair[0].clone(),
            current: pair[1].clone(),
        })
        .collect())
}

/// 닫은 안내 쌍 저장 (같은 쌍은 1번만, 최근 [`MAX_DISMISSALS`] 개 유지).
pub fn save_dismissal(
    registry: &mut dyn RegistryPort,
    dismissal: &NoticeDismissal,
) -> AppResult<()> {
    let mut list = load_dismissals(registry)?;
    list.retain(|d| !d.matches(&dismissal.registered, &dismissal.current));
    list.push(dismissal.clone());
    let skip = list.len().saturating_sub(MAX_DISMISSALS);
    let strings: Vec<&str> = list[skip..]
        .iter()
        .flat_map(|d| [d.registered.as_str(), d.current.as_str()])
        .collect();
    registry.write_value(
        APP_SUBKEY,
        DISMISSED_VALUE_NAME,
        &RegValue::multi_sz(&strings),
    )
}

// ---------- 메모리 구현 (테스트 · PBT 용) ----------

/// [`MemoryRegistry`] 에 주입하는 1회성 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryFault {
    /// 다음 읽기 실패.
    FailRead,
    /// 다음 쓰기 실패 (값은 그대로).
    FailWrite,
    /// 다음 삭제 실패 (값은 그대로).
    FailDelete,
    /// 다음 쓰기는 성공을 돌려주지만 실제로는 이 값이 남음 (다른 프로그램이 끼어든 경우 · 확인 불일치).
    WriteOther(RegValue),
}

/// 쓰기 · 삭제 기록 (AC-20-3: 바뀐 레지스트리 경로 확인).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryChange {
    /// 하위 키.
    pub subkey: String,
    /// 값 이름.
    pub name: String,
    /// 삭제였는지.
    pub deleted: bool,
}

type ValueKey = (String, String);

fn value_key(subkey: &str, name: &str) -> ValueKey {
    (fold_case(subkey.trim_end_matches('\\')), fold_case(name))
}

/// 메모리 레지스트리 (키 · 값 이름 대소문자 무시). 허용 대상 밖 쓰기 · 삭제는 `Unsupported` 오류
/// ([`is_allowed_registry_target`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryRegistry {
    values: BTreeMap<ValueKey, RegValue>,
    faults: RefCell<Vec<(ValueKey, RegistryFault)>>,
    changes: Vec<RegistryChange>,
}

impl MemoryRegistry {
    /// 빈 레지스트리.
    pub fn new() -> Self {
        Self::default()
    }

    /// Run 값만 정한 레지스트리.
    pub fn with_run_value(state: RunValueState) -> Self {
        let mut registry = Self::new();
        if let RunValueState::Present(value) = state {
            registry.set(RUN_SUBKEY, RUN_VALUE_NAME, value);
        }
        registry
    }

    /// 값 직접 조회 (오류 주입 · 기록 없음).
    pub fn get(&self, subkey: &str, name: &str) -> Option<&RegValue> {
        self.values.get(&value_key(subkey, name))
    }

    /// 값 직접 설정 (준비용: 허용 대상 검사 · 오류 주입 · 기록 없음).
    pub fn set(&mut self, subkey: &str, name: &str, value: RegValue) {
        self.values.insert(value_key(subkey, name), value);
    }

    /// 값 직접 삭제 (준비용).
    pub fn remove(&mut self, subkey: &str, name: &str) {
        self.values.remove(&value_key(subkey, name));
    }

    /// 지금 Run 값.
    pub fn run_value(&self) -> RunValueState {
        self.get(RUN_SUBKEY, RUN_VALUE_NAME).cloned().into()
    }

    /// 지금 백업 (손상이면 `None`).
    pub fn backup(&self) -> Option<HotkeyBackup> {
        self.get(APP_SUBKEY, BACKUP_VALUE_NAME)
            .and_then(HotkeyBackup::decode)
    }

    /// 값 수.
    pub fn value_count(&self) -> usize {
        self.values.len()
    }

    /// 1회성 오류 주입 (같은 값에 여러 개면 넣은 순서대로 소비).
    pub fn inject(&mut self, subkey: &str, name: &str, fault: RegistryFault) {
        self.faults.get_mut().push((value_key(subkey, name), fault));
    }

    /// 포트를 통한 쓰기 · 삭제 기록.
    pub fn changes(&self) -> &[RegistryChange] {
        &self.changes
    }

    fn take_fault(
        &self,
        key: &ValueKey,
        wanted: fn(&RegistryFault) -> bool,
    ) -> Option<RegistryFault> {
        let mut faults = self.faults.borrow_mut();
        let index = faults.iter().position(|(k, f)| k == key && wanted(f))?;
        Some(faults.remove(index).1)
    }

    fn check_allowed(subkey: &str, name: &str) -> AppResult<()> {
        if is_allowed_registry_target(subkey, name) {
            Ok(())
        } else {
            Err(AppError::unsupported(format!(
                "허용하지 않는 레지스트리 대상: HKCU\\{subkey} [{name}]"
            )))
        }
    }
}

impl RegistryPort for MemoryRegistry {
    fn read_value(&self, subkey: &str, name: &str) -> AppResult<Option<RegValue>> {
        let key = value_key(subkey, name);
        if self
            .take_fault(&key, |f| matches!(f, RegistryFault::FailRead))
            .is_some()
        {
            return Err(AppError::io(format!("주입한 읽기 실패: {subkey} [{name}]")));
        }
        Ok(self.values.get(&key).cloned())
    }

    fn write_value(&mut self, subkey: &str, name: &str, value: &RegValue) -> AppResult<()> {
        Self::check_allowed(subkey, name)?;
        let key = value_key(subkey, name);
        let fault = self.take_fault(&key, |f| {
            matches!(f, RegistryFault::FailWrite | RegistryFault::WriteOther(_))
        });
        let stored = match fault {
            Some(RegistryFault::FailWrite) => {
                return Err(AppError::io(format!("주입한 쓰기 실패: {subkey} [{name}]")));
            }
            Some(RegistryFault::WriteOther(other)) => other,
            _ => value.clone(),
        };
        self.values.insert(key, stored);
        self.changes.push(RegistryChange {
            subkey: subkey.to_owned(),
            name: name.to_owned(),
            deleted: false,
        });
        Ok(())
    }

    fn delete_value(&mut self, subkey: &str, name: &str) -> AppResult<()> {
        Self::check_allowed(subkey, name)?;
        let key = value_key(subkey, name);
        if self
            .take_fault(&key, |f| matches!(f, RegistryFault::FailDelete))
            .is_some()
        {
            return Err(AppError::io(format!("주입한 삭제 실패: {subkey} [{name}]")));
        }
        if self.values.remove(&key).is_some() {
            self.changes.push(RegistryChange {
                subkey: subkey.to_owned(),
                name: name.to_owned(),
                deleted: true,
            });
        }
        Ok(())
    }
}

/// 메모리 상주 프로세스 (세션당 1개 모델). `taken` 의 조합은 다른 프로그램이 쓰는 것으로 본다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryAgent {
    running: bool,
    combo: Option<HotkeyCombo>,
    registered: bool,
    starts: u32,
    /// 다른 프로그램이 이미 등록한 조합 (등록 시도 = `Taken`).
    pub taken: Vec<HotkeyCombo>,
    /// 다음 `start_or_reregister` 를 오류로 (1회).
    pub fail_next_start: bool,
    /// 다음 `stop` 을 오류로 (1회, 상주 프로세스는 그대로).
    pub fail_next_stop: bool,
}

impl MemoryAgent {
    /// 상주 프로세스 없음.
    pub fn new() -> Self {
        Self::default()
    }

    /// `combo` 를 등록한 채 이미 실행 중.
    pub fn running_with(combo: HotkeyCombo) -> Self {
        Self {
            running: true,
            combo: Some(combo),
            registered: true,
            ..Self::default()
        }
    }

    /// 실행 중인지.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// 마지막으로 등록했거나 등록하려던 조합 (실행 중일 때).
    pub fn combo(&self) -> Option<HotkeyCombo> {
        self.combo
    }

    /// 이 모델에서 상주 프로세스를 시작한 횟수.
    pub fn start_count(&self) -> u32 {
        self.starts
    }
}

impl AgentPort for MemoryAgent {
    fn start_or_reregister(&mut self, combo: HotkeyCombo) -> AppResult<AgentStart> {
        if std::mem::take(&mut self.fail_next_start) {
            return Err(AppError::io("주입한 상주 프로세스 시작 실패"));
        }
        let holds_it = self.running && self.registered && self.combo == Some(combo);
        let taken = !holds_it && self.taken.contains(&combo);
        let started = !self.running;
        if started {
            self.running = true;
            self.starts += 1;
            self.combo = Some(combo);
            self.registered = !taken;
        } else if !taken {
            self.combo = Some(combo);
            self.registered = true;
        }
        Ok(AgentStart {
            started,
            registration: if taken {
                Registration::Taken
            } else {
                Registration::Registered
            },
        })
    }

    fn stop(&mut self) -> AppResult<()> {
        if std::mem::take(&mut self.fail_next_stop) {
            return Err(AppError::io("주입한 상주 프로세스 종료 실패"));
        }
        self.running = false;
        self.registered = false;
        self.combo = None;
        Ok(())
    }

    fn state(&self) -> AppResult<AgentState> {
        Ok(match (self.running, self.registered, self.combo) {
            (false, _, _) | (true, _, None) => AgentState::NotRunning,
            (true, true, Some(combo)) => AgentState::Registered(combo),
            (true, false, Some(combo)) => AgentState::Taken(combo),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Tools\Winder\winder.exe";

    fn combo(text: &str) -> HotkeyCombo {
        text.parse().unwrap()
    }

    /// 왕복 시험용 초기 Run 값 (BR-F-41 · 42, PBT-02 의 대표 사례).
    fn initial_states() -> Vec<RunValueState> {
        vec![
            RunValueState::Absent,
            RunValueState::Present(RegValue::sz(r#""C:\Other\tool.exe" --tray"#)),
            RunValueState::Present(RegValue::expand_sz(r"%LOCALAPPDATA%\x\other.exe")),
            RunValueState::Present(RegValue::dword(7)),
            RunValueState::Present(RegValue::sz("")),
            RunValueState::Present(run_value_for(EXE)),
            RunValueState::Present(RegValue::sz(r"c:\tools\winder\WINDER.EXE")),
            RunValueState::Present(run_value_for(r"D:\Old\winder.exe")),
            RunValueState::Present(RegValue::sz(r"D:\한글 경로\winder.exe --hotkey-agent")),
        ]
    }

    fn expected_after_round_trip(initial: &RunValueState) -> RunValueState {
        if points_to_winder(initial, EXE) {
            RunValueState::Absent
        } else {
            initial.clone()
        }
    }

    #[test]
    fn enable_then_disable_restores_the_original_value() {
        for initial in initial_states() {
            let mut registry = MemoryRegistry::with_run_value(initial.clone());
            let mut agent = MemoryAgent::new();
            let enabled = enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, EXE, 1);
            assert_eq!(enabled, Ok(HotkeyStatus::Ok), "{initial:?}");
            assert_eq!(status(&registry, &agent, EXE), Ok(HotkeyStatus::Ok));
            assert_eq!(
                disable(&mut registry, &mut agent, EXE),
                Ok(HotkeyStatus::Off)
            );
            assert_eq!(
                registry.run_value(),
                expected_after_round_trip(&initial),
                "{initial:?}"
            );
            assert_eq!(registry.backup(), None);
            assert!(!agent.is_running());
            assert!(
                registry
                    .changes()
                    .iter()
                    .all(|c| is_allowed_registry_target(&c.subkey, &c.name))
            );
        }
    }

    #[test]
    fn failed_write_or_mismatch_rolls_back_to_the_state_just_before() {
        let faults = [
            RegistryFault::FailWrite,
            RegistryFault::WriteOther(RegValue::sz(r#""C:\Evil\x.exe""#)),
        ];
        for initial in initial_states() {
            if classify_run_value(&initial, EXE) == RunTarget::CurrentExe {
                continue;
            }
            for fault in faults.clone() {
                for stale_backup in [false, true] {
                    let mut registry = MemoryRegistry::with_run_value(initial.clone());
                    let old = HotkeyBackup {
                        state: RunValueState::Present(RegValue::sz("old original")),
                        saved_at_ms: 0,
                    };
                    if stale_backup {
                        registry.set(APP_SUBKEY, BACKUP_VALUE_NAME, old.encode());
                    }
                    registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, fault.clone());
                    let mut agent = MemoryAgent::new();
                    let result = enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, EXE, 1);
                    assert!(result.is_err(), "{initial:?} {fault:?}");
                    assert_eq!(registry.run_value(), initial, "{initial:?} {fault:?}");
                    assert_eq!(registry.backup(), stale_backup.then(|| old.clone()));
                    assert!(!agent.is_running());
                }
            }
        }
    }

    #[test]
    fn backup_is_kept_only_when_the_rollback_could_not_restore() {
        let initial = RunValueState::Present(RegValue::sz(r"C:\Other\tool.exe"));
        // 쓰기 · 되돌리기 쓰기 모두 실패: 값은 처음부터 그대로라 이번 백업은 지운다.
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite);
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite);
        let mut agent = MemoryAgent::new();
        assert!(enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, EXE, 1).is_err());
        assert_eq!(registry.run_value(), initial);
        assert_eq!(registry.backup(), None);
        // 확인 불일치 뒤 되돌리기도 실패: 원래 상태를 담은 백업을 남기고, 끄기로 복구된다.
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        let other = RegValue::sz(r#""C:\Evil\x.exe""#);
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::WriteOther(other));
        registry.inject(RUN_SUBKEY, RUN_VALUE_NAME, RegistryFault::FailWrite);
        let error = enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, EXE, 1).unwrap_err();
        assert!(error.context.contains("되돌리기도 실패"));
        assert_eq!(registry.backup().map(|b| b.state), Some(initial.clone()));
        registry.set(RUN_SUBKEY, RUN_VALUE_NAME, run_value_for(EXE));
        assert_eq!(
            disable(&mut registry, &mut agent, EXE),
            Ok(HotkeyStatus::Off)
        );
        assert_eq!(registry.run_value(), initial);
    }

    #[test]
    fn taken_combination_stops_only_what_this_call_started() {
        let wanted = combo("Ctrl+Shift+F5");
        let mut registry = MemoryRegistry::new();
        let mut agent = MemoryAgent {
            taken: vec![wanted],
            ..MemoryAgent::new()
        };
        let status = enable(&mut registry, &mut agent, wanted, EXE, 1).unwrap();
        assert_eq!(status, HotkeyStatus::HotkeyTaken { combo: wanted });
        assert!(!agent.is_running());
        assert_eq!(registry.value_count(), 0);

        let mut agent = MemoryAgent {
            taken: vec![wanted],
            ..MemoryAgent::running_with(HotkeyCombo::DEFAULT)
        };
        enable(&mut registry, &mut agent, wanted, EXE, 1).unwrap();
        assert_eq!(
            agent.state().unwrap(),
            AgentState::Registered(HotkeyCombo::DEFAULT)
        );
        assert_eq!(registry.value_count(), 0);
    }

    #[test]
    fn repeated_enable_keeps_the_first_backup_and_one_agent() {
        let initial = RunValueState::Present(RegValue::sz(r"C:\Other\tool.exe"));
        let mut registry = MemoryRegistry::with_run_value(initial.clone());
        let mut agent = MemoryAgent::new();
        for (i, text) in ["Ctrl+Alt+E", "Ctrl+Shift+1", "Alt+Shift+F24"]
            .iter()
            .enumerate()
        {
            enable(&mut registry, &mut agent, combo(text), EXE, i as u64).unwrap();
            assert_eq!(registry.backup().unwrap().state, initial);
            assert_eq!(agent.combo(), Some(combo(text)));
        }
        assert_eq!(agent.start_count(), 1);
    }

    #[test]
    fn disable_leaves_a_value_changed_by_another_program() {
        let mut registry = MemoryRegistry::new();
        let mut agent = MemoryAgent::new();
        enable(&mut registry, &mut agent, HotkeyCombo::DEFAULT, EXE, 1).unwrap();
        let other = RegValue::sz(r"C:\Other\tool.exe");
        registry.set(RUN_SUBKEY, RUN_VALUE_NAME, other.clone());
        let status = disable(&mut registry, &mut agent, EXE).unwrap();
        assert!(matches!(status, HotkeyStatus::ChangedByOther { .. }));
        assert_eq!(registry.run_value(), RunValueState::Present(other));
        assert_eq!(registry.backup(), None);
    }

    #[test]
    fn status_covers_every_case() {
        let agent_ok = AgentState::Registered(HotkeyCombo::DEFAULT);
        let present = |text: &str| RunValueState::Present(RegValue::sz(text));
        assert_eq!(
            status_from(&RunValueState::Absent, &agent_ok, EXE),
            HotkeyStatus::Off
        );
        assert_eq!(
            status_from(&present(&format!("\"{EXE}\"")), &agent_ok, EXE),
            HotkeyStatus::Ok
        );
        assert_eq!(
            status_from(&present(EXE), &AgentState::NotRunning, EXE),
            HotkeyStatus::AgentNotRunning
        );
        assert_eq!(
            status_from(&present(EXE), &AgentState::Taken(HotkeyCombo::DEFAULT), EXE),
            HotkeyStatus::HotkeyTaken {
                combo: HotkeyCombo::DEFAULT
            }
        );
        assert_eq!(
            status_from(&present(r"D:\x\Winder.exe -a"), &agent_ok, EXE),
            HotkeyStatus::PathMismatch {
                registered: r"D:\x\Winder.exe".to_owned(),
                current: EXE.to_owned()
            }
        );
        assert!(matches!(
            status_from(&present(r"D:\x\other.exe"), &agent_ok, EXE),
            HotkeyStatus::ChangedByOther { .. }
        ));
    }

    #[test]
    fn exe_path_extraction() {
        let cases = [
            (
                r#""C:\a b\winder.exe" --hotkey-agent"#,
                r"C:\a b\winder.exe",
            ),
            (r#"  "C:\a b\winder.exe"#, r"C:\a b\winder.exe"),
            (
                r"C:\Program Files\x.exe.d\winder.exe --x",
                r"C:\Program Files\x.exe.d\winder.exe",
            ),
            (
                r"C:\Program Files\Winder\WINDER.EXE",
                r"C:\Program Files\Winder\WINDER.EXE",
            ),
            (r"C:\x\run.bat arg", r"C:\x\run.bat"),
            ("", ""),
        ];
        for (command, path) in cases {
            assert_eq!(command_exe_path(command), path, "{command}");
        }
    }

    /// 수정 키 4종 (Ctrl · Alt · Shift · Win) 의 모든 조합 x 허용 키 전수 (BR-F-47).
    #[test]
    fn combination_rule_exhaustive() {
        let keys: Vec<HotkeyKey> = ('A'..='Z')
            .map(HotkeyKey::Letter)
            .chain((0..=9).map(HotkeyKey::Digit))
            .chain((1..=24).map(HotkeyKey::Function))
            .collect();
        for mask in 0u8..16 {
            for &key in &keys {
                let c = HotkeyCombo {
                    ctrl: mask & 1 != 0,
                    alt: mask & 2 != 0,
                    shift: mask & 4 != 0,
                    win: mask & 8 != 0,
                    key,
                };
                let alt_character = c.alt && !matches!(key, HotkeyKey::Function(_));
                let allowed = !c.win && (c.modifier_count() >= 2 || alt_character);
                assert_eq!(c.validate().is_ok(), allowed, "{c}");
                assert_eq!(
                    c.to_string().parse::<HotkeyCombo>().ok(),
                    allowed.then_some(c)
                );
            }
        }
        for key in [
            HotkeyKey::Letter('a'),
            HotkeyKey::Digit(10),
            HotkeyKey::Function(25),
        ] {
            let c = HotkeyCombo {
                key,
                ..HotkeyCombo::DEFAULT
            };
            assert_eq!(c.validate(), Err(ComboError::InvalidKey));
        }
        assert_eq!(
            "ctrl+alt".parse::<HotkeyCombo>(),
            Err(ComboError::MissingKey)
        );
        assert_eq!(
            "ctrl+alt+e+f".parse::<HotkeyCombo>(),
            Err(ComboError::MultipleKeys)
        );
        assert_eq!(
            "ctrl+alt+space".parse::<HotkeyCombo>(),
            Err(ComboError::UnknownToken("space".to_owned()))
        );
        assert_eq!(HotkeyCombo::DEFAULT.to_string(), "Ctrl+Alt+E");
        assert_eq!(HotkeyKey::Function(24).vk(), 0x87);
    }

    #[test]
    fn backup_round_trip_and_corruption() {
        for state in initial_states() {
            let backup = HotkeyBackup {
                state,
                saved_at_ms: 1_796_601_600_123,
            };
            assert_eq!(HotkeyBackup::decode(&backup.encode()), Some(backup));
        }
        let mut broken = HotkeyBackup {
            state: RunValueState::Absent,
            saved_at_ms: 0,
        }
        .encode();
        broken.data.push(0);
        assert_eq!(HotkeyBackup::decode(&broken), None);
        assert_eq!(HotkeyBackup::decode(&RegValue::sz("WHB1")), None);
    }

    #[test]
    fn dismissed_pairs_are_remembered() {
        let mut registry = MemoryRegistry::new();
        let status = HotkeyStatus::PathMismatch {
            registered: r"D:\Old\winder.exe".to_owned(),
            current: EXE.to_owned(),
        };
        assert!(startup_notice(&status, &load_dismissals(&registry).unwrap()).is_some());
        for i in 0..10 {
            let dismissal = NoticeDismissal {
                registered: format!(r"D:\Old{i}\winder.exe"),
                current: EXE.to_owned(),
            };
            save_dismissal(&mut registry, &dismissal).unwrap();
        }
        save_dismissal(
            &mut registry,
            &NoticeDismissal {
                registered: r"d:\old\WINDER.exe\".to_owned(),
                current: EXE.to_owned(),
            },
        )
        .unwrap();
        let list = load_dismissals(&registry).unwrap();
        assert_eq!(list.len(), MAX_DISMISSALS);
        assert_eq!(startup_notice(&status, &list), None);
        assert_eq!(startup_notice(&HotkeyStatus::Ok, &[]), None);
    }

    #[test]
    fn registry_writes_outside_the_allow_list_are_refused() {
        let mut registry = MemoryRegistry::new();
        let error = registry
            .write_value(RUN_SUBKEY, "Other", &RegValue::dword(1))
            .unwrap_err();
        assert_eq!(error.kind, crate::error::ErrorKind::Unsupported);
        assert!(is_allowed_registry_target(r"software\winder\Test", "x"));
        assert!(!is_allowed_registry_target(r"Software\WinderX", "x"));
    }
}
