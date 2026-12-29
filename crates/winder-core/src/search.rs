//! 색인 검색 상태 (C-29 · C-11 순수 부분, BR-N-31 ~ 35).
//!
//! 검색 결과 위치 만들기 (검색어 해석 · 색인 범위 확인) 는 `winder-shell` 작업 스레드 (LC-18), 결과 채우기는
//! 기본 보기가 한다. 여기는 pane 의 검색 단계만 표현한다.

use std::collections::{HashMap, HashSet};

use crate::path::fold_case;
use crate::task::{ItemId, Location};

/// 검색 1건 (기록 · 다시 실행 단위).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchSpec {
    /// 검색어 (앞뒤 공백 제거, 비어 있지 않음).
    pub query: String,
    /// 범위 (이 위치 + 모든 하위 폴더, BR-N-31).
    pub scope: Location,
}

/// 결과를 찾는 방법 (BR-N-33).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchSource {
    /// Windows 색인.
    Indexed,
    /// 색인이 없는데 이름만으로 판정할 수 없는 검색어 ([`NameQuery::parse`] = `None`): Windows 가 직접 훑음 (느림 안내).
    Unindexed,
    /// 색인이 없는 폴더의 이름 검색: Winder 가 폴더 목록만 읽는다 (파일은 열지 않음).
    Names,
}

/// 이름 검색어: 띄어쓴 낱말을 모두 만족하는 이름. `"..."` = 띄어쓰기 포함 한 낱말, `*` `?` 가 있는 낱말 = 이름
/// 전체와 맞춤, 그 밖 = 포함.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameQuery {
    words: Vec<String>,
}

impl NameQuery {
    /// 이름만으로 판정할 수 없는 검색어 (`kind:`, `size:>1MB` 처럼 파일 이름에 쓸 수 없는 글자가 있음) · 빈 검색어 =
    /// `None`.
    pub fn parse(query: &str) -> Option<Self> {
        if query.contains([':', '<', '>', '|', '/', '\\']) {
            return None;
        }
        let mut words = Vec::new();
        // 따옴표로 나누면 홀수 번째 조각이 따옴표 안이다.
        for (n, part) in query.split('"').enumerate() {
            if n % 2 == 1 {
                words.push(fold_case(part.trim()));
            } else {
                words.extend(part.split_whitespace().map(fold_case));
            }
        }
        words.retain(|word| !word.is_empty());
        (!words.is_empty()).then_some(Self { words })
    }

    /// `name` = 확장자 포함 파일 이름.
    pub fn matches(&self, name: &str) -> bool {
        let name = fold_case(name);
        self.words.iter().all(|word| {
            if word.contains(['*', '?']) {
                glob(word, &name)
            } else {
                name.contains(word.as_str())
            }
        })
    }
}

fn glob(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), name.chars().collect());
    let (mut p, mut n) = (0, 0);
    // 마지막 `*` 자리와 그것이 삼킨 글자의 끝.
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => {
                let Some((at, eaten)) = star else {
                    return false;
                };
                star = Some((at, eaten + 1));
                p = at + 1;
                n = eaten + 1;
            }
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// 이름 검색 진행 (결과 화면의 pane).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameScan {
    /// 지금까지 찾은 수.
    pub found: usize,
    /// 단계.
    pub phase: ScanPhase,
}

/// 이름 검색 단계.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPhase {
    /// 찾는 중.
    Running,
    /// 끝까지 훑음.
    Complete,
    /// 결과가 [`SCAN_LIMIT`] 개라 그만둠.
    Limited,
    /// 사용자가 중지했거나 실패.
    Stopped,
    /// 화면을 떠나 끊김 (돌아오면 다시 찾음).
    Interrupted,
}

/// 이름 검색 결과 상한.
pub const SCAN_LIMIT: usize = 10_000;

/// 이름 검색 결과 화면의 항목과 그 뒤에 생긴 변화. 없어진 항목은 바로 빼고, 생긴 경로는 모아 두었다가 디스크에서
/// 검색 조건으로 다시 확인한 것만 더한다 (폴더면 그 아래까지). 그래서 다시 찾은 결과와 같아진다. 경로는 대소문자를 보지
/// 않는다.
#[derive(Debug, Default)]
pub struct ResultList {
    items: HashMap<String, ItemId>,
    /// 찾기 · 확인의 답을 기다리는 동안 없어진 경로: 그 전에 읽은 항목이 늦게 올 수 있어 거른다.
    gone: HashSet<String>,
    /// 다음에 확인할 경로.
    made: Vec<String>,
    waiting: bool,
}

impl ResultList {
    /// 처음부터 찾기 시작한 빈 목록.
    pub fn searching() -> Self {
        Self {
            waiting: true,
            ..Self::default()
        }
    }

    /// 찾거나 확인한 항목 (경로, 식별자) 도착. 반환 = 화면에 더할 것 (이미 있거나 그사이 없어진 것은 빠짐).
    pub fn arrived(&mut self, found: Vec<(String, ItemId)>) -> Vec<ItemId> {
        let mut add = Vec::new();
        for (path, id) in found {
            let key = fold_case(&path);
            if self.items.len() >= SCAN_LIMIT
                || self.items.contains_key(&key)
                || within(&self.gone, &key)
            {
                continue;
            }
            self.items.insert(key, id.clone());
            add.push(id);
        }
        add
    }

    /// 항목 변화 1건 (이름 변경 = 둘 다). 반환 = 화면에서 뺄 것 (`gone` 과 그 아래, 더할 때 준 식별자).
    pub fn changed(&mut self, gone: Option<&str>, made: Option<&str>) -> Vec<ItemId> {
        let mut removed = Vec::new();
        if let Some(gone) = gone.map(fold_case) {
            let inside = format!("{gone}\\");
            self.items.retain(|key, id| {
                let hit = *key == gone || key.starts_with(&inside);
                if hit {
                    removed.push(id.clone());
                }
                !hit
            });
            if self.waiting {
                self.gone.insert(gone);
            }
        }
        self.made.extend(made.map(str::to_owned));
        removed
    }

    /// 하던 찾기 · 확인이 끝남.
    pub fn finished(&mut self) {
        self.waiting = false;
    }

    /// 확인을 시작할 경로 (다른 경로 아래의 것은 빠짐). 하던 것이 있거나 확인할 것이 없으면 `None`.
    pub fn next_check(&mut self) -> Option<Vec<String>> {
        if self.waiting || self.made.is_empty() {
            return None;
        }
        self.waiting = true;
        self.gone.clear();
        let mut made: Vec<(String, String)> = std::mem::take(&mut self.made)
            .into_iter()
            .map(|path| (format!("{}\\", fold_case(&path)), path))
            .collect();
        made.sort();
        made.dedup_by(|later, kept| later.0.starts_with(&kept.0));
        Some(made.into_iter().map(|(_, path)| path).collect())
    }
}

/// `key` 나 그 상위 경로가 `set` 에 있는지.
fn within(set: &HashSet<String>, key: &str) -> bool {
    !set.is_empty()
        && (set.contains(key)
            || key
                .match_indices('\\')
                .any(|(at, _)| set.contains(&key[..at])))
}

/// 화면에 보이는 검색 결과 (새 검색을 준비하는 동안 유지, 준비를 취소하면 다시 `Showing`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownSearch {
    /// 보이는 검색.
    pub spec: SearchSpec,
    /// 검색 결과 위치.
    pub location: Location,
    /// 찾는 방법.
    pub source: SearchSource,
}

/// pane 검색 단계 (BR-N-32 · 34).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SearchState {
    /// 검색 아님.
    #[default]
    None,
    /// 검색 결과 위치를 만드는 중 (작업 key `Pane`), 또는 만들어서 그 위치로 가는 중 (`ready`).
    Preparing {
        /// 준비 중인 검색.
        spec: SearchSpec,
        /// 검색을 시작한 폴더 (Esc 복귀, BR-N-34).
        return_to: Location,
        /// 준비하는 동안 화면에 남아 있는 이전 검색 결과 (검색 결과 화면에서 다시 검색한 경우).
        shown: Option<ShownSearch>,
        /// 결과 위치 · 찾는 방법 (`SearchReady` 를 받은 뒤 도착 전).
        ready: Option<(Location, SearchSource)>,
    },
    /// 검색 결과 화면.
    Showing {
        /// 보이는 검색.
        spec: SearchSpec,
        /// 검색을 시작한 폴더 (Esc 복귀).
        return_to: Location,
        /// 검색 결과 위치.
        location: Location,
        /// 찾는 방법 (BR-N-33).
        source: SearchSource,
    },
}

impl SearchState {
    /// 검색 결과 화면인지 (필터 없음 · 위로 = 범위 등, BR-N-15 · 35).
    pub fn is_showing(&self) -> bool {
        matches!(self, SearchState::Showing { .. })
    }

    /// 검색 결과 위치를 만드는 중인지.
    pub fn is_preparing(&self) -> bool {
        matches!(self, SearchState::Preparing { .. })
    }

    /// 결과 화면이 이름 검색이면 그 검색.
    pub fn names_shown(&self) -> Option<&SearchSpec> {
        match self {
            SearchState::Showing {
                spec,
                source: SearchSource::Names,
                ..
            } => Some(spec),
            _ => None,
        }
    }

    /// 화면에 보이는 검색 결과 (`Showing`, 또는 준비 중에 남아 있는 이전 결과).
    pub fn shown(&self) -> Option<ShownSearch> {
        match self {
            SearchState::None => None,
            SearchState::Preparing { shown, .. } => shown.clone(),
            SearchState::Showing {
                spec,
                location,
                source,
                ..
            } => Some(ShownSearch {
                spec: spec.clone(),
                location: location.clone(),
                source: *source,
            }),
        }
    }

    /// 화면에 보이는 검색의 범위 (상대 경로 기준 · 위로 · 새 창 인수, BR-N-03 · 15 · 54).
    pub fn shown_scope(&self) -> Option<Location> {
        self.shown().map(|s| s.spec.scope)
    }

    /// 검색을 시작한 폴더.
    pub fn return_to(&self) -> Option<&Location> {
        match self {
            SearchState::None => None,
            SearchState::Preparing { return_to, .. } | SearchState::Showing { return_to, .. } => {
                Some(return_to)
            }
        }
    }

    /// 준비를 그만둘 때의 상태: 이전 결과가 보이고 있었으면 그 결과 화면, 아니면 검색 아님.
    pub fn without_preparation(&self) -> SearchState {
        match self {
            SearchState::Preparing {
                return_to, shown, ..
            } => match shown {
                Some(shown) => SearchState::Showing {
                    spec: shown.spec.clone(),
                    return_to: return_to.clone(),
                    location: shown.location.clone(),
                    source: shown.source,
                },
                None => SearchState::None,
            },
            other => other.clone(),
        }
    }
}
