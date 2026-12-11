//! 빠른 이동 (U12 C3-02 JumpIndex, FR-46 ~ 48): 방문한 폴더 기록 · 빈도 · 최근 점수 · 퍼지 일치 순위 ·
//! 기록 파일 형식 (TSV). 모두 순수 함수 (시각은 부르는 쪽이 Unix 초로 넘긴다).
//!
//! - 기록 대상 = 파일 시스템 경로 (`C:\…`, `\\서버\공유\…`) 만 ([`is_jump_path`])
//! - 같은 경로 판정 = 대소문자 무시 · 끝 `\` 무시 ([`same_path`])
//! - 파일 = 머리 줄 `# winder jump 1` + 줄마다 `마지막 방문 (Unix 초) \t 방문 수 \t 경로`. 모르는 줄은 건너뜀
//! - 여러 창 병합 ([`JumpIndex::merge`]) = 경로마다 방문 수 · 마지막 방문의 큰 값

/// 기록 상한 (FR-47).
pub const JUMP_LIMIT: usize = 300;
/// 기록 파일 이름 (`%LOCALAPPDATA%\Winder\` 아래, FR-47).
pub const JUMP_FILE: &str = "jump.tsv";
/// 결과 목록 줄 수 (FR-46).
pub const JUMP_RESULTS: usize = 10;

const HEADER: &str = "# winder jump 1";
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

/// 방문 기록 (경로 중복 없음, 상한 [`JUMP_LIMIT`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JumpIndex {
    /// 기록 (순서 의미 없음).
    pub entries: Vec<JumpEntry>,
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
    pub fn remove(&mut self, path: &str) {
        let k = key(path);
        self.entries.retain(|e| key(&e.path) != k);
    }

    /// 다른 창 기록 병합: 경로마다 방문 수 · 마지막 방문의 큰 값.
    pub fn merge(&mut self, other: &JumpIndex, now: u64) {
        for entry in &other.entries {
            let k = key(&entry.path);
            match self.entries.iter_mut().find(|e| key(&e.path) == k) {
                Some(mine) => {
                    mine.visits = mine.visits.max(entry.visits);
                    mine.last = mine.last.max(entry.last);
                }
                None => self.entries.push(entry.clone()),
            }
        }
        self.prune(now);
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
        index
    }

    /// 파일 내용 (머리 줄 + 마지막 방문 최근 순).
    pub fn to_text(&self) -> String {
        let mut entries: Vec<&JumpEntry> = self.entries.iter().collect();
        entries.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.path.cmp(&b.path)));
        let mut text = String::from(HEADER);
        text.push('\n');
        for e in entries {
            text.push_str(&format!("{}\t{}\t{}\n", e.last, e.visits, e.path));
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
    let mut list: Vec<Candidate> = Vec::new();
    let mut push = |path: &str, name: String, kind: CandidateKind| {
        if !is_jump_path(path) || list.iter().any(|c| same_path(&c.path, path)) {
            return;
        }
        list.push(Candidate {
            path: path.to_owned(),
            name,
            kind,
            frecency: 0.0,
        });
    };
    for path in pinned {
        push(path, leaf_name(path).to_owned(), CandidateKind::Pinned);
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
    for candidate in &mut list {
        if let Some(entry) = index
            .entries
            .iter()
            .find(|e| same_path(&e.path, &candidate.path))
        {
            candidate.frecency = frecency(entry.visits, entry.last, now);
        }
    }
    list
}

/// 일치 단계 (작을수록 앞, FR-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchTier {
    /// 이름 앞부분.
    NamePrefix,
    /// 이름에 연속 포함.
    NameContains,
    /// 이름에 글자 순서대로.
    NameFuzzy,
    /// 경로에 글자 순서대로.
    PathFuzzy,
}

/// `needle` 글자가 `hay` 에 순서대로 나타나는지 (둘 다 소문자로 넘긴다).
fn subsequence(needle: &str, hay: &str) -> bool {
    let mut chars = hay.chars();
    needle.chars().all(|n| chars.any(|h| h == n))
}

/// 입력 `query` 와 후보의 일치 단계 (대소문자 무시, 공백 무시). 빈 입력 = 모두 [`MatchTier::NamePrefix`].
pub fn match_tier(query: &str, candidate: &Candidate) -> Option<MatchTier> {
    let q: String = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if q.is_empty() {
        return Some(MatchTier::NamePrefix);
    }
    let name = candidate.name.to_lowercase();
    if name.starts_with(&q) {
        Some(MatchTier::NamePrefix)
    } else if name.contains(&q) {
        Some(MatchTier::NameContains)
    } else if subsequence(&q, &name) {
        Some(MatchTier::NameFuzzy)
    } else if subsequence(&q, &candidate.path.to_lowercase()) {
        Some(MatchTier::PathFuzzy)
    } else {
        None
    }
}

/// 순위 (FR-48): 일치하는 후보 번호를 단계 → 점수 (높은 순) → 경로 길이 → 경로 순으로 최대 `limit` 개.
/// 빈 입력 = 점수가 있는 후보 (최근 순) 다음 고정 · 알려진 폴더 · 드라이브 (목록 순).
pub fn rank(query: &str, list: &[Candidate], limit: usize) -> Vec<usize> {
    let mut hits: Vec<(MatchTier, usize)> = list
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match_tier(query, c).map(|tier| (tier, i)))
        .collect();
    hits.sort_by(|(ta, a), (tb, b)| {
        let (ca, cb) = (&list[*a], &list[*b]);
        ta.cmp(tb)
            .then(cb.frecency.total_cmp(&ca.frecency))
            .then(if query.trim().is_empty() {
                a.cmp(b)
            } else {
                ca.path.len().cmp(&cb.path.len())
            })
            .then(ca.path.cmp(&cb.path))
    });
    hits.into_iter().take(limit).map(|(_, i)| i).collect()
}
