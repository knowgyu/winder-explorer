//! 세션 모델 (U6 C-07 SessionModel, LC-56, BR-G-30 ~ 38).
//!
//! - 창 (프로세스) 마다 세션 파일 1개 `<pid>-<시작 ms>.toml` ([`session_file_name`]). 정상 종료 = 삭제,
//!   남은 파일 중 주인 프로세스가 없는 것 = 비정상 종료 세션 ([`is_orphan`])
//! - pane 위치 = PIDL 바이트 (16진) + 표시 이름. 복원 때 그대로 이동하고, 이동 실패 = 시작 위치 (BR-G-36)
//! - 지연 저장 판단 = [`SessionClock`] (첫 변경 뒤 2초, BR-G-31)

use std::time::{Duration, Instant};

use crate::layout::{LayoutKind, LayoutModel, MAX_PANES, Ratios};
use crate::settings::{view_from_name, view_name};
use crate::state::{Residency, WindowState};
use crate::task::{ItemId, Location, PaneId};
use crate::toml_lite::{Table, Value, Writer, parse};
use crate::view::ViewMode;

/// 세션 파일 판.
pub const SESSION_VERSION: i64 = 1;
/// 변경 뒤 저장까지 (NFR-09).
pub const SAVE_DELAY: Duration = Duration::from_secs(2);
/// 이보다 오래된 주인 없는 세션 = 제안 없이 삭제 (BR-G-37).
pub const STALE_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// 창 위치 (물리 px).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowPlacement {
    /// 왼쪽.
    pub left: i32,
    /// 위.
    pub top: i32,
    /// 너비.
    pub width: i32,
    /// 높이.
    pub height: i32,
    /// 최대화.
    pub maximized: bool,
}

/// pane 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPane {
    /// pane 번호 (0부터).
    pub id: PaneId,
    /// 위치.
    pub location: Location,
    /// 보기 모드.
    pub view: ViewMode,
    /// 숨김 (레이아웃 밖).
    pub parked: bool,
}

/// 세션 파일 내용.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFile {
    /// 주인 프로세스 ID.
    pub pid: u32,
    /// 주인 프로세스 시작 시각 (Unix ms).
    pub started_ms: u64,
    /// 창 위치.
    pub window: WindowPlacement,
    /// 레이아웃 · 비율.
    pub layout: LayoutModel,
    /// 활성 pane.
    pub active: PaneId,
    /// pane (번호 순).
    pub panes: Vec<SessionPane>,
}

impl SessionFile {
    /// 창 상태에서 만든다 (BR-G-31 대상 값만).
    pub fn from_window_state(
        state: &WindowState,
        pid: u32,
        started_ms: u64,
        window: WindowPlacement,
    ) -> Self {
        let panes = state
            .panes
            .iter()
            .map(|p| SessionPane {
                id: p.id,
                location: p.location.clone(),
                view: p.view.mode,
                parked: p.residency != Residency::Live || !state.layout.kind.shows(p.id),
            })
            .collect();
        Self {
            pid,
            started_ms,
            window,
            layout: state.layout,
            active: state.active,
            panes,
        }
    }

    /// 파일 내용.
    pub fn to_toml(&self) -> String {
        let mut w = Writer::new();
        w.comment("Winder session (written automatically).")
            .value("version", &Value::Int(SESSION_VERSION))
            .value("pid", &Value::Int(i64::from(self.pid)))
            .value("started_ms", &Value::Int(clamp_i64(self.started_ms)));
        w.table("window")
            .value("left", &Value::Int(i64::from(self.window.left)))
            .value("top", &Value::Int(i64::from(self.window.top)))
            .value("width", &Value::Int(i64::from(self.window.width)))
            .value("height", &Value::Int(i64::from(self.window.height)))
            .value("maximized", &Value::Bool(self.window.maximized));
        w.table("layout")
            .value("kind", &Value::Str(self.layout.kind.name().to_owned()))
            .value(
                "ratios",
                &Value::Array(vec![
                    Value::Float(f64::from(self.layout.ratios.x)),
                    Value::Float(f64::from(self.layout.ratios.y)),
                ]),
            )
            .value("active", &Value::Int(i64::from(self.active.0)));
        for pane in &self.panes {
            w.array_item("panes")
                .value("id", &Value::Int(i64::from(pane.id.0)))
                .value("view", &Value::Str(view_name(pane.view)))
                .value("parked", &Value::Bool(pane.parked));
            match &pane.location {
                Location::ThisPc => {
                    w.value("place", &Value::Str("this_pc".to_owned()));
                }
                Location::Item { id, name } => {
                    w.value("place", &Value::Str("item".to_owned()))
                        .value("pidl", &Value::Str(hex(id.as_bytes())))
                        .value("name", &Value::Str(name.clone()));
                }
            }
        }
        w.finish()
    }

    /// 파일 내용 읽기 (형식이 틀리면 `None`: 세션은 사람이 고치는 파일이 아님).
    pub fn from_toml(text: &str) -> Option<Self> {
        let doc = parse(text);
        if !doc.errors.is_empty() {
            return None;
        }
        let root = &doc.root;
        if root.get("version")?.as_int()? != SESSION_VERSION {
            return None;
        }
        let window = doc.table("window")?;
        let int = |t: &Table, k: &str| t.get(k).and_then(Value::as_int);
        let i32_of = |t: &Table, k: &str| int(t, k).and_then(|v| i32::try_from(v).ok());
        let layout = doc.table("layout")?;
        let ratios = layout.get("ratios")?.as_array()?;
        let [x, y] = ratios else { return None };
        #[allow(clippy::cast_possible_truncation)]
        let ratios = Ratios {
            x: x.as_f64()? as f32,
            y: y.as_f64()? as f32,
        };
        let ok = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        if !ok(ratios.x) || !ok(ratios.y) {
            return None;
        }
        let active = PaneId(u8::try_from(int(layout, "active")?).ok()?);
        if usize::from(active.0) >= MAX_PANES {
            return None;
        }
        let mut panes = Vec::new();
        for table in doc.array("panes") {
            let id = PaneId(u8::try_from(int(table, "id")?).ok()?);
            if usize::from(id.0) >= MAX_PANES || panes.iter().any(|p: &SessionPane| p.id == id) {
                return None;
            }
            let location = match table.get("place")?.as_str()? {
                "this_pc" => Location::ThisPc,
                "item" => {
                    let id = ItemId::new(unhex(table.get("pidl")?.as_str()?)?);
                    if !id.is_well_formed() {
                        return None;
                    }
                    Location::Item {
                        id,
                        name: table.get("name")?.as_str()?.to_owned(),
                    }
                }
                _ => return None,
            };
            panes.push(SessionPane {
                id,
                location,
                view: view_from_name(table.get("view")?.as_str()?)?,
                parked: table.get("parked")?.as_bool()?,
            });
        }
        Some(Self {
            pid: u32::try_from(int(root, "pid")?).ok()?,
            started_ms: u64::try_from(int(root, "started_ms")?).ok()?,
            window: WindowPlacement {
                left: i32_of(window, "left")?,
                top: i32_of(window, "top")?,
                width: i32_of(window, "width")?,
                height: i32_of(window, "height")?,
                maximized: window.get("maximized")?.as_bool()?,
            },
            layout: LayoutModel {
                kind: LayoutKind::from_name(layout.get("kind")?.as_str()?)?,
                ratios,
            },
            active,
            panes,
        })
    }

    /// pane 번호의 저장 값.
    pub fn pane(&self, id: PaneId) -> Option<&SessionPane> {
        self.panes.iter().find(|p| p.id == id)
    }
}

fn clamp_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

// ---------- 파일 이름 · 주인 판정 ----------

/// 세션 파일 이름 (`<pid>-<시작 ms>.toml`).
pub fn session_file_name(pid: u32, started_ms: u64) -> String {
    format!("{pid}-{started_ms}.toml")
}

/// [`session_file_name`] 의 반대 (모양이 다르면 `None`).
pub fn parse_session_file_name(name: &str) -> Option<(u32, u64)> {
    let stem = name.strip_suffix(".toml")?;
    let (pid, ms) = stem.split_once('-')?;
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(pid) || !all_digits(ms) {
        return None;
    }
    Some((pid.parse().ok()?, ms.parse().ok()?))
}

/// 주인 프로세스 조회 결과 (shell 이 채움).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// 그 pid 프로세스 없음 (또는 열 수 없음).
    Gone,
    /// 그 pid 프로세스가 있고 시작 시각 (Unix ms) 이 이 값.
    Running {
        /// 시작 시각.
        started_ms: u64,
    },
}

/// 시작 시각 비교 허용 오차 (파일 이름 = 프로세스가 스스로 잰 값, 조회 = OS 생성 시각).
pub const START_TOLERANCE_MS: u64 = 2_000;

/// 주인 없는 세션인가 (pid 재사용 = 시작 시각이 다르면 주인 없음, NFR Design Q3-A).
pub fn is_orphan(file_started_ms: u64, owner: Owner) -> bool {
    match owner {
        Owner::Gone => true,
        Owner::Running { started_ms } => started_ms.abs_diff(file_started_ms) > START_TOLERANCE_MS,
    }
}

/// 주인 없는 세션 중 제안할 것과 지울 것 (BR-G-33 · 37). 입력 = (파일 이름, 수정 시각 경과), 결과 = (제안
/// 목록 최근 순, 삭제 목록).
pub fn classify_orphans(files: &[(String, Duration)]) -> (Vec<String>, Vec<String>) {
    let mut offer: Vec<(String, Duration)> = Vec::new();
    let mut stale = Vec::new();
    for (name, age) in files {
        if *age > STALE_AFTER {
            stale.push(name.clone());
        } else {
            offer.push((name.clone(), *age));
        }
    }
    offer.sort_by_key(|(_, age)| *age);
    (offer.into_iter().map(|(n, _)| n).collect(), stale)
}

// ---------- 지연 저장 (BR-G-31) ----------

/// 세션 지연 저장 판단 (UI 스레드).
#[derive(Debug, Clone, Default)]
pub struct SessionClock {
    dirty_since: Option<Instant>,
    last_saved: Option<String>,
}

impl SessionClock {
    /// 세션 대상 변경 (첫 변경 시각만 남김). 반환 = 타이머를 새로 걸어야 함.
    pub fn changed(&mut self, now: Instant) -> bool {
        if self.dirty_since.is_some() {
            return false;
        }
        self.dirty_since = Some(now);
        true
    }

    /// 저장할 때인가 (첫 변경 + [`SAVE_DELAY`] 지남).
    pub fn due(&self, now: Instant) -> bool {
        self.dirty_since
            .is_some_and(|at| now.saturating_duration_since(at) >= SAVE_DELAY)
    }

    /// 다음 판단까지 남은 시간 (변경 없음 = `None`).
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.dirty_since
            .map(|at| SAVE_DELAY.saturating_sub(now.saturating_duration_since(at)))
    }

    /// 저장 판단: 내용이 마지막 저장과 다르면 그 내용 (쓰기 요청), 같으면 `None`. 변경 표시는 지움.
    pub fn take(&mut self, content: String) -> Option<String> {
        self.dirty_since = None;
        if self.last_saved.as_deref() == Some(content.as_str()) {
            return None;
        }
        self.last_saved = Some(content.clone());
        Some(content)
    }

    /// 쓰기 실패 (다음 변경 때 같은 내용도 다시 씀).
    pub fn write_failed(&mut self) {
        self.last_saved = None;
    }
}
