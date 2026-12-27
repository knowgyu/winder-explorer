//! 빠른 이동 (U12 C3-02 JumpIndex, FR-46 ~ 48): 방문한 폴더 기록 · 빈도 · 최근 점수 · 퍼지 일치 순위 ·
//! 기록 파일 형식 (TSV). 모두 순수 함수 (시각은 부르는 쪽이 Unix 초로 넘긴다).
//!
//! - 기록 대상 = 파일 시스템 경로 (`C:\…`, `\\서버\공유\…`) 만 ([`is_jump_path`])
//! - 같은 경로 판정 = 대소문자 무시 · 끝 `\` 무시 ([`same_path`])
//! - 파일 = 머리 줄 `# winder jump 1` + 줄마다 `마지막 방문 (Unix 초) \t 방문 수 \t 경로`. 모르는 줄은 건너뜀
//!   (제거 기록 = `- \t 제거 시각 \t 경로`, 이 줄을 모르는 이전 버전은 건너뜀)
//! - 여러 창 병합 ([`JumpIndex::merge`]) = 경로마다 방문 수 · 마지막 방문의 큰 값. 제거한 경로는 그 뒤에 다시 방문한
//!   기록만 남긴다 (합치기만 하면 파일이나 다른 창에 남은 사본이 되살아난다)

use std::collections::{HashMap, HashSet};

/// 기록 상한 (FR-47).
pub const JUMP_LIMIT: usize = 300;
/// 기록 파일 이름 (`%LOCALAPPDATA%\Winder\` 아래, FR-47).
pub const JUMP_FILE: &str = "jump.tsv";
/// 결과 목록 줄 수 (FR-46).
pub const JUMP_RESULTS: usize = 10;

const HEADER: &str = "# winder jump 1";
/// 제거 기록 줄의 첫 칸.
const REMOVED: &str = "-";
const DAY: u64 = 24 * 60 * 60;

/// 방문 기록 1개.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpEntry {
    /// 파일 시스템 경로 (처음 기록한 모양 그대로).
    pub path: String,
    /// 방문 수 (1 이상).
    pub visits: u32,
    /// 마지막 방문 (Unix 초).
    pub last: u64,
}

/// 제거한 경로 1개 (사라진 폴더, FR-48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpRemoval {
    /// 경로.
    pub path: String,
    /// 제거한 때 (Unix 초).
    pub at: u64,
}

/// 방문 기록 (경로 중복 없음, 상한 [`JUMP_LIMIT`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JumpIndex {
    /// 기록 (순서 의미 없음).
    pub entries: Vec<JumpEntry>,
    /// 제거 기록 (경로 중복 없음, 최근 [`JUMP_LIMIT`] 개).
    pub removed: Vec<JumpRemoval>,
}

/// 빠른 이동 대상 경로인지 (드라이브 경로 `X:\…` 또는 UNC `\\서버\공유…`).
pub fn is_jump_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    let unc = text.starts_with("\\\\")
        && text[2..]
            .split('\\')
            .filter(|part| !part.is_empty())
            .count()
            >= 2;
    (drive || unc) && !text.contains(['\t', '\n', '\r'])
}

/// 비교용 모양: 소문자 · 끝 `\` 제거 (드라이브 뿌리 `C:\` 는 유지).
fn key(path: &str) -> String {
    let lower = path.to_lowercase();
    let trimmed = lower.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_owned()
    }
}

/// 같은 경로인지 (대소문자 · 끝 `\` 무시).
pub fn same_path(a: &str, b: &str) -> bool {
    key(a) == key(b)
}

/// 표시 이름 = 마지막 구간 (드라이브 뿌리 = 경로 그대로, UNC 공유 뿌리 = 공유 이름).
pub fn leaf_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches('\\');
    match trimmed.rfind('\\') {
        Some(at) if at + 1 < trimmed.len() && !(trimmed.len() == 2 && trimmed.ends_with(':')) => {
            &trimmed[at + 1..]
        }
        _ => path,
    }
}

/// 빈도 · 최근 점수 (FR-48): 방문 수 × 최근 가중치 (하루 안 4, 일주일 안 2, 30일 안 1, 그 밖 0.5).
pub fn frecency(visits: u32, last: u64, now: u64) -> f64 {
    let age = now.saturating_sub(last);
    let weight = if age <= DAY {
        4.0
    } else if age <= 7 * DAY {
        2.0
    } else if age <= 30 * DAY {
        1.0
    } else {
        0.5
    };
    f64::from(visits) * weight
}

impl JumpIndex {
    /// 방문 기록 (대상 경로가 아니면 무시). 상한을 넘으면 점수가 낮은 것부터 버린다.
    pub fn record(&mut self, path: &str, now: u64) {
        if !is_jump_path(path) {
            return;
        }
        let k = key(path);
        // 제거와 같은 초의 재방문도 제거보다 나중이 되게 한다.
        let now = self
            .removed
            .iter()
            .find(|r| key(&r.path) == k)
            .map_or(now, |r| now.max(r.at.saturating_add(1)));
        match self.entries.iter_mut().find(|e| key(&e.path) == k) {
            Some(entry) => {
                entry.visits = entry.visits.saturating_add(1);
                entry.last = entry.last.max(now);
            }
            None => self.entries.push(JumpEntry {
                path: path.to_owned(),
                visits: 1,
                last: now,
            }),
        }
        self.prune(now);
    }

    /// 경로 기록 삭제 (없어진 폴더, FR-48).
    pub fn remove(&mut self, path: &str, now: u64) {
        let k = key(path);
        // 다른 창의 시계가 조금 앞서 있었어도 지금까지의 방문은 모두 제거보다 먼저다.
        let last = self
            .entries
            .iter()
            .find(|e| key(&e.path) == k)
            .map_or(0, |e| e.last);
        self.entries.retain(|e| key(&e.path) != k);
        self.removed.retain(|r| key(&r.path) != k);
        self.removed.push(JumpRemoval {
            path: path.to_owned(),
            at: now.max(last),
        });
        self.prune_removed();
    }

    /// 다른 창 기록 병합: 경로마다 방문 수 · 마지막 방문의 큰 값. 어느 한쪽에서 제거한 뒤 방문이 없는 경로는 뺀다.
    pub fn merge(&mut self, other: &JumpIndex, now: u64) {
        let mut removed: HashMap<String, usize> = self
            .removed
            .iter()
            .enumerate()
            .map(|(n, r)| (key(&r.path), n))
            .collect();
        for removal in &other.removed {
            match removed.get(&key(&removal.path)) {
                Some(&n) => self.removed[n].at = self.removed[n].at.max(removal.at),
                None => {
                    removed.insert(key(&removal.path), self.removed.len());
                    self.removed.push(removal.clone());
                }
            }
        }
        let alive = |k: &str, last: u64| removed.get(k).is_none_or(|&n| last > self.removed[n].at);
        self.entries.retain(|e| alive(&key(&e.path), e.last));
        let mut mine: HashMap<String, usize> = self
            .entries
            .iter()
            .enumerate()
            .map(|(n, e)| (key(&e.path), n))
            .collect();
        for entry in &other.entries {
            let k = key(&entry.path);
            if !alive(&k, entry.last) {
                continue;
            }
            match mine.get(&k) {
                Some(&n) => {
                    let mine = &mut self.entries[n];
                    mine.visits = mine.visits.max(entry.visits);
                    mine.last = mine.last.max(entry.last);
                }
                None => {
                    mine.insert(k, self.entries.len());
                    self.entries.push(entry.clone());
                }
            }
        }
        self.prune(now);
        self.prune_removed();
    }

    /// 제거 기록 상한 (최근 것부터 남김).
    fn prune_removed(&mut self) {
        if self.removed.len() > JUMP_LIMIT {
            self.removed.sort_by_key(|r| std::cmp::Reverse(r.at));
            self.removed.truncate(JUMP_LIMIT);
        }
    }

    /// 상한 유지 (점수 · 최근 순으로 남김).
    fn prune(&mut self, now: u64) {
        if self.entries.len() <= JUMP_LIMIT {
            return;
        }
        self.entries.sort_by(|a, b| {
            frecency(b.visits, b.last, now)
                .total_cmp(&frecency(a.visits, a.last, now))
                .then(b.last.cmp(&a.last))
        });
        self.entries.truncate(JUMP_LIMIT);
    }

    /// 파일 내용 해석 (모르는 줄 · 대상이 아닌 경로 · 중복은 건너뜀).
    pub fn parse(text: &str) -> Self {
        let mut index = JumpIndex::default();
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let mut parts = line.splitn(3, '\t');
            let (Some(last), Some(visits), Some(path)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if last == REMOVED {
                if let Ok(at) = visits.parse::<u64>()
                    && is_jump_path(path)
                    && !index.removed.iter().any(|r| same_path(&r.path, path))
                {
                    index.removed.push(JumpRemoval {
                        path: path.to_owned(),
                        at,
                    });
                }
                continue;
            }
            let (Ok(last), Ok(visits)) = (last.parse::<u64>(), visits.parse::<u32>()) else {
                continue;
            };
            if visits == 0 || !is_jump_path(path) {
                continue;
            }
            let k = key(path);
            if index.entries.iter().any(|e| key(&e.path) == k) {
                continue;
            }
            index.entries.push(JumpEntry {
                path: path.to_owned(),
                visits,
                last,
            });
        }
        index.entries.truncate(JUMP_LIMIT);
        index.removed.truncate(JUMP_LIMIT);
        index
    }

    /// 파일 내용 (머리 줄 + 마지막 방문 최근 순 + 제거 기록 최근 순).
    pub fn to_text(&self) -> String {
        let mut entries: Vec<&JumpEntry> = self.entries.iter().collect();
        entries.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.path.cmp(&b.path)));
        let mut text = String::from(HEADER);
        text.push('\n');
        for e in entries {
            text.push_str(&format!("{}\t{}\t{}\n", e.last, e.visits, e.path));
        }
        let mut removed: Vec<&JumpRemoval> = self.removed.iter().collect();
        removed.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
        for r in removed {
            text.push_str(&format!("{REMOVED}\t{}\t{}\n", r.at, r.path));
        }
        text
    }
}

/// 후보 출처 (FR-47).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    /// 방문 기록.
    Recent,
    /// 사이드바 고정 폴더.
    Pinned,
    /// 알려진 폴더 (바탕 화면 · 다운로드 · 문서 · 사진 · 음악 · 동영상).
    Known,
    /// 드라이브 뿌리.
    Drive,
    Tab(usize),
    Command(crate::keymap::KeyAction),
}

/// 빠른 이동 후보.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// 경로.
    pub path: String,
    /// 표시 이름 (알려진 폴더 = 셸 표시 이름, 그 밖 = 마지막 구간).
    pub name: String,
    /// 출처 (같은 경로가 여러 출처면 앞선 것: 고정 > 알려진 > 드라이브 > 기록).
    pub kind: CandidateKind,
    /// 빈도 · 최근 점수 (기록에 없으면 0).
    pub frecency: f64,
}

/// 후보 목록: 고정 · 알려진 폴더 (`(경로, 표시 이름)`) · 드라이브 · 기록을 합치고 같은 경로는 1개.
pub fn candidates(
    index: &JumpIndex,
    pinned: &[String],
    known: &[(String, String)],
    drives: &[String],
    now: u64,
) -> Vec<Candidate> {
    // 비교용 모양은 경로마다 1번만 만든다 (Ctrl+P 를 누를 때마다 UI 스레드에서 도는 일).
    let mut scores: HashMap<String, f64> = HashMap::with_capacity(index.entries.len());
    for entry in &index.entries {
        scores
            .entry(key(&entry.path))
            .or_insert_with(|| frecency(entry.visits, entry.last, now));
    }
    let mut names: HashMap<String, &str> = HashMap::with_capacity(known.len());
    for (path, name) in known {
        names.entry(key(path)).or_insert(name);
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(index.entries.len());
    let mut list: Vec<Candidate> = Vec::new();
    let mut push = |path: &str, name: String, kind: CandidateKind| {
        if !is_jump_path(path) {
            return;
        }
        let k = key(path);
        let frecency = scores.get(&k).copied().unwrap_or(0.0);
        if seen.insert(k) {
            list.push(Candidate {
                path: path.to_owned(),
                name,
                kind,
                frecency,
            });
        }
    };
    for path in pinned {
        let label = (*names.get(&key(path)).unwrap_or(&leaf_name(path))).to_owned();
        push(path, label, CandidateKind::Pinned);
    }
    for (path, name) in known {
        push(path, name.clone(), CandidateKind::Known);
    }
    for path in drives {
        push(path, path.clone(), CandidateKind::Drive);
    }
    for entry in &index.entries {
        push(
            &entry.path,
            leaf_name(&entry.path).to_owned(),
            CandidateKind::Recent,
        );
    }
    list
}

/// 일치 단계 (작을수록 앞, FR-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchTier {
    Exact,
    /// 이름 앞부분.
    NamePrefix,
    /// 이름에 연속 포함.
    NameContains,
    InitialPrefix,
    InitialContains,
    /// 이름에 글자 순서대로.
    NameFuzzy,
    /// 경로에 글자 순서대로.
    PathFuzzy,
}

// Unicode 한글 초성 순서에 대응하는 호환 자모. 초성 하나에 중성 21 × 종성 28개.
const SYLLABLES_PER_INITIAL: usize = 21 * 28;
const INITIALS: [char; 19] = [
    '\u{3131}', '\u{3132}', '\u{3134}', '\u{3137}', '\u{3138}', '\u{3139}', '\u{3141}', '\u{3142}',
    '\u{3143}', '\u{3145}', '\u{3146}', '\u{3147}', '\u{3148}', '\u{3149}', '\u{314a}', '\u{314b}',
    '\u{314c}', '\u{314d}', '\u{314e}',
];

fn initial(c: char) -> char {
    match c {
        '\u{ac00}'..='\u{d7a3}' => {
            INITIALS[(c as usize - '\u{ac00}' as usize) / SYLLABLES_PER_INITIAL]
        }
        '\u{1100}'..='\u{1112}' => INITIALS[c as usize - '\u{1100}' as usize],
        _ => c,
    }
}

fn matches_char(q: char, c: char) -> bool {
    q == c || (INITIALS.contains(&q) && q == initial(c))
}

fn subsequence(q: &[char], hay: &str) -> bool {
    let mut chars = hay.chars().flat_map(char::to_lowercase);
    q.iter().all(|&n| chars.any(|h| matches_char(n, h)))
}

fn normalized(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .map(|c| {
            if ('\u{1100}'..='\u{1112}').contains(&c) {
                initial(c)
            } else {
                c
            }
        })
        .collect()
}

fn tier(q: &[char], candidate: &Candidate) -> Option<MatchTier> {
    use MatchTier::*;
    if q.is_empty() {
        return Some(NamePrefix);
    }
    let name = normalized(&candidate.name);
    if name == q {
        return Some(Exact);
    }
    if name.starts_with(q) {
        return Some(NamePrefix);
    }
    if name.windows(q.len()).any(|w| w == q) {
        return Some(NameContains);
    }
    if q.iter().any(|c| INITIALS.contains(c))
        && let Some(pos) = name
            .windows(q.len())
            .position(|w| q.iter().zip(w).all(|(&a, &b)| matches_char(a, b)))
    {
        return Some(if pos == 0 {
            InitialPrefix
        } else {
            InitialContains
        });
    }
    if subsequence(q, &candidate.name) {
        Some(NameFuzzy)
    } else if subsequence(q, &candidate.path) {
        Some(PathFuzzy)
    } else {
        None
    }
}

pub fn match_tier(query: &str, candidate: &Candidate) -> Option<MatchTier> {
    tier(&normalized(query), candidate)
}

/// 빈 입력은 기존 폴더 순서 유지. @는 탭, >는 명령, 나머지는 폴더와 탭.
pub fn rank(query: &str, list: &[Candidate], limit: usize) -> Vec<usize> {
    use CandidateKind::*;
    let raw = query.trim();
    let prefix = raw.chars().next().filter(|c| matches!(c, '@' | '>'));
    let q = normalized(if prefix.is_some() { &raw[1..] } else { raw });
    let mut hits: Vec<_> = list
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let include = match prefix {
                Some('>') => matches!(c.kind, Command(_)),
                Some('@') => matches!(c.kind, Tab(_)),
                _ => !matches!(c.kind, Command(_)) && (!q.is_empty() || !matches!(c.kind, Tab(_))),
            };
            if !include {
                return None;
            }
            tier(&q, c).map(|t| (t, i))
        })
        .collect();
    hits.sort_by(|(ta, a), (tb, b)| {
        let (ca, cb) = (&list[*a], &list[*b]);
        ta.cmp(tb)
            .then_with(|| matches!(cb.kind, Tab(_)).cmp(&matches!(ca.kind, Tab(_))))
            .then_with(|| cb.frecency.total_cmp(&ca.frecency))
            .then_with(|| {
                if q.is_empty() {
                    a.cmp(b)
                } else {
                    ca.path
                        .len()
                        .cmp(&cb.path.len())
                        .then(ca.path.cmp(&cb.path))
                }
            })
    });
    hits.into_iter().take(limit).map(|(_, i)| i).collect()
}

/// 팔레트에는 보기와 탐색 명령만 표시한다.
pub fn commands(map: &crate::keymap::Keymap) -> Vec<Candidate> {
    use crate::keymap::KeyAction::*;
    use crate::settings::{action_label, chord_text};
    let mut list = Vec::new();
    for action in crate::settings::default_actions() {
        if !matches!(
            action,
            OpenSettings
                | NewTab
                | ReopenTab
                | NewWindow
                | Refresh
                | ToggleSidebar
                | TogglePreviewPane
                | ToggleDetailsPane
                | SetLayout(_)
                | SetViewMode(_)
                | ViewColumn
                | Back
                | Forward
                | Up
                | FocusAddress
                | FocusSearch
                | CycleTab { .. }
                | CyclePane { .. }
        ) {
            continue;
        }
        let path = map
            .bindings()
            .iter()
            .filter(|b| b.action == action)
            .map(|b| chord_text(b.chord))
            .collect::<Vec<_>>()
            .join(" · ");
        list.push(Candidate {
            name: action_label(action),
            path,
            kind: CandidateKind::Command(action),
            frecency: 0.0,
        });
    }
    list
}
