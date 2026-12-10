//! 색인 검색 상태 (C-29 · C-11 순수 부분, BR-N-31 ~ 35).
//!
//! 검색 결과 위치 만들기 (검색어 해석 · 색인 범위 확인) 는 `winder-shell` 작업 스레드 (LC-18), 결과 채우기는
//! 기본 보기가 한다. 여기는 pane 의 검색 단계만 표현한다.

use crate::task::Location;

/// 검색 1건 (기록 · 다시 실행 단위).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchSpec {
    /// 검색어 (앞뒤 공백 제거, 비어 있지 않음).
    pub query: String,
    /// 범위 (이 위치 + 모든 하위 폴더, BR-N-31).
    pub scope: Location,
}

/// 화면에 보이는 검색 결과 (새 검색을 준비하는 동안 유지, 준비를 취소하면 다시 `Showing`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownSearch {
    /// 보이는 검색.
    pub spec: SearchSpec,
    /// 검색 결과 위치.
    pub location: Location,
    /// 색인 사용 여부.
    pub indexed: bool,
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
        /// 결과 위치 · 색인 여부 (`SearchReady` 를 받은 뒤 도착 전).
        ready: Option<(Location, bool)>,
    },
    /// 검색 결과 화면.
    Showing {
        /// 보이는 검색.
        spec: SearchSpec,
        /// 검색을 시작한 폴더 (Esc 복귀).
        return_to: Location,
        /// 검색 결과 위치.
        location: Location,
        /// 색인 사용 여부 (`false` = 색인 없음 안내, BR-N-33).
        indexed: bool,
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

    /// 화면에 보이는 검색 결과 (`Showing`, 또는 준비 중에 남아 있는 이전 결과).
    pub fn shown(&self) -> Option<ShownSearch> {
        match self {
            SearchState::None => None,
            SearchState::Preparing { shown, .. } => shown.clone(),
            SearchState::Showing {
                spec,
                location,
                indexed,
                ..
            } => Some(ShownSearch {
                spec: spec.clone(),
                location: location.clone(),
                indexed: *indexed,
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
                    indexed: shown.indexed,
                },
                None => SearchState::None,
            },
            other => other.clone(),
        }
    }
}
