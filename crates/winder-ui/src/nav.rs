//! 폴더 트리 → 기본 보기 연결 판정 (C-27 NavTree, BR-F-80, TV-03, 순수 계산).
//!
//! 트리 선택 변경 (`OnSelectionChanged`) 은 트리에 클릭 · 키 입력 (`OnItemClick` · `OnKeyboardInput`) 이
//! 들어온 뒤 2초 ([`TREE_SELECTION_WINDOW`]) 안의 것만 사용자 선택으로 본다. 트리가 시작 직후 스스로 루트를
//! 고르는 선택 (약 0.5 s 뒤 알림, S3 · S4 실측) 은 입력이 없어 무시된다. 같은 폴더면 이동하지 않는 판단은
//! `reduce` (`NavigateRequested`) 가 한다.
//!
//! 기본 보기 교체 (C-23, BR-F-83, TV-07): 응답 없는 경로로 가는 이동이 진행 중이면 기본 보기
//! (`IExplorerBrowser`) 가 새 이동을 `ERROR_BUSY` 로 거절한다 (TV-07 실측, 150 s 넘게 끝나지 않음). 그때는 새 보기를
//! 만들어 이동하고, 거절한 보기는 감춘 채 남겨 두었다가 그 이동이 끝나면 (완료 · 실패 이벤트) 없앤다
//! ([`BrowserSlot`], [`needs_new_browser`]). 이벤트는 보기 번호로 지금 보기 · 교체된 보기를 구분한다.
//!
//! 교체된 보기 상한 (U2 BR-N-47, LC-17 BrowserRetirer): pane 당 교체된 보기는 최대 [`RETIRED_BROWSER_CAP`]
//! 개. 넘으면 가장 오래된 것부터 강제 해제한다 ([`retire_plan`], 순수 계산, 속성 P-10). 해제 자체 (이벤트
//! 수신 해제 → 파괴 → 참조 해제, 메시지 1회에 1개) 는 화면 계층이 한다.

use std::time::{Duration, Instant};

use winder_core::error::{AppError, ErrorKind};
use winder_core::path::fold_case;
pub use winder_core::state::TREE_SELECTION_WINDOW;
use winder_core::view::ViewState;

/// `HRESULT_FROM_WIN32(ERROR_BUSY)` ("요청한 리소스가 사용 중입니다"): 진행 중인 이동이 있는 기본 보기가 새
/// `BrowseToIDList` 를 거절할 때의 값 (TV-07 실측 0x800700AA).
pub const NAVIGATION_BUSY_HR: i32 = 0x8007_00AA_u32 as i32;

/// 이동 요청 실패가 "진행 중인 이동 때문에 거절" 인지 (새 보기로 바꿔 이동해야 하는지).
pub fn needs_new_browser(error: &AppError) -> bool {
    error.kind == ErrorKind::Shell(NAVIGATION_BUSY_HR)
}

/// 기본 보기 번호 (pane 안에서 만들 때마다 +1). 이벤트 수신기가 이 번호를 붙여 보낸다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BrowserSerial(pub u64);

/// 이벤트를 보낸 보기의 역할.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserRole {
    /// 지금 보이는 보기: 이벤트를 상태에 반영.
    Current,
    /// 교체된 보기 (감춤, 이전 이동 진행 중): 완료 · 실패 이벤트에서 없앤다.
    Retired,
    /// 이미 없앤 보기 (늦게 온 이벤트): 무시.
    Gone,
}

/// pane 당 교체된 보기 최대 수 (BR-N-47, 설계 Q12-A).
pub const RETIRED_BROWSER_CAP: usize = 3;

/// 교체된 보기 1개의 계획용 요약 (번호 · 교체된 시각).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetiredBrowser {
    /// 보기 번호.
    pub serial: BrowserSerial,
    /// 교체된 (감춘) 시각.
    pub since: Instant,
}

/// 교체된 보기 강제 해제 계획 (BR-N-47, LC-17, 속성 P-10): `cap` 을 넘는 만큼 가장 오래된 것부터 (교체 시각,
/// 같으면 보기 번호 순) 해제 대상 번호를 돌려준다. `cap` 이하면 빈 계획. 입력 순서와 무관하다.
pub fn retire_plan(retired: &[RetiredBrowser], cap: usize) -> Vec<BrowserSerial> {
    let excess = retired.len().saturating_sub(cap);
    if excess == 0 {
        return Vec::new();
    }
    let mut ordered: Vec<RetiredBrowser> = retired.to_vec();
    ordered.sort_by_key(|r| (r.since, r.serial));
    ordered.into_iter().take(excess).map(|r| r.serial).collect()
}

/// pane 1개의 기본 보기: 지금 보기 1개 + 교체돼 이전 이동이 끝나기를 기다리는 보기들.
#[derive(Debug)]
pub struct BrowserSlot<T> {
    current: Option<(BrowserSerial, T)>,
    retired: Vec<(BrowserSerial, Instant, T)>,
    next: u64,
}

impl<T> Default for BrowserSlot<T> {
    fn default() -> Self {
        Self {
            current: None,
            retired: Vec::new(),
            next: 1,
        }
    }
}

impl<T> BrowserSlot<T> {
    /// 새로 만들 보기의 번호 (만들기 전에 받아 이벤트 수신기에 넘긴다).
    pub fn reserve(&mut self) -> BrowserSerial {
        let serial = BrowserSerial(self.next);
        self.next += 1;
        serial
    }

    /// 만든 보기를 지금 보기로. 이전 지금 보기는 교체된 보기로 옮기고 (교체 시각 = 지금) 그 참조를 돌려준다
    /// (감추기용).
    pub fn install(&mut self, serial: BrowserSerial, host: T) -> Option<&T> {
        self.install_at(serial, host, Instant::now())
    }

    /// [`BrowserSlot::install`] 의 교체 시각 지정판 (시험용).
    pub fn install_at(&mut self, serial: BrowserSerial, host: T, now: Instant) -> Option<&T> {
        let (old, previous) = self.current.replace((serial, host))?;
        self.retired.push((old, now, previous));
        self.retired.last().map(|(_, _, host)| host)
    }

    /// 지금 보기를 번호와 함께 꺼낸다 (탭 보관함으로 옮김, 교체된 보기로 치지 않음).
    pub fn take_current(&mut self) -> Option<(BrowserSerial, T)> {
        self.current.take()
    }

    /// [`Self::take_current`] 로 꺼낸 보기를 같은 번호로 되돌린다. 그사이 다른 지금 보기가 있으면 돌려준다
    /// (호출자가 없앤다).
    pub fn put_current(&mut self, serial: BrowserSerial, host: T) -> Option<T> {
        self.current.replace((serial, host)).map(|(_, old)| old)
    }

    /// 지금 보기.
    pub fn current(&self) -> Option<&T> {
        self.current.as_ref().map(|(_, host)| host)
    }

    /// `serial` 보기의 역할.
    pub fn role(&self, serial: BrowserSerial) -> BrowserRole {
        if self.current.as_ref().is_some_and(|(s, _)| *s == serial) {
            BrowserRole::Current
        } else if self.retired.iter().any(|(s, _, _)| *s == serial) {
            BrowserRole::Retired
        } else {
            BrowserRole::Gone
        }
    }

    /// 교체된 보기 `serial` 을 목록에서 빼서 돌려준다 (호출자가 없앤다). 지금 보기는 빼지 않는다.
    pub fn release(&mut self, serial: BrowserSerial) -> Option<T> {
        let index = self.retired.iter().position(|(s, _, _)| *s == serial)?;
        Some(self.retired.remove(index).2)
    }

    /// 교체돼 이전 이동을 기다리는 보기 수.
    pub fn retired_len(&self) -> usize {
        self.retired.len()
    }

    /// 교체된 보기 요약 (교체된 순서).
    pub fn retired(&self) -> Vec<RetiredBrowser> {
        self.retired
            .iter()
            .map(|(serial, since, _)| RetiredBrowser {
                serial: *serial,
                since: *since,
            })
            .collect()
    }

    /// 상한 `cap` 을 넘는 교체된 보기의 강제 해제 계획 ([`retire_plan`]).
    pub fn retire_plan(&self, cap: usize) -> Vec<BrowserSerial> {
        retire_plan(&self.retired(), cap)
    }

    /// 창을 닫을 때: 지금 보기와 교체된 보기 모두 (지금 보기 먼저).
    pub fn take_all(&mut self) -> Vec<T> {
        let mut all: Vec<T> = self
            .current
            .take()
            .map(|(_, host)| host)
            .into_iter()
            .collect();
        all.extend(self.retired.drain(..).map(|(_, _, host)| host));
        all
    }
}

/// 기본 보기 자체 조작 뒤 되읽기 (BR-N-20 · 21): `read` = 지금 보기에서 읽은 값, `applied` = 이 폴더에 Winder
/// 가 마지막으로 적용한 값 (열이 없어 대체한 값 포함), `wanted` = pane 값. `applied` 와 달라진 항목 (보기 모드 ·
/// 정렬 · 그룹) 만 사용자 조작으로 보고 pane 값에 반영한다 (대체로 바뀐 항목은 pane 값을 덮지 않음).
/// 반환 = 새 pane 값 (바뀐 것이 없으면 `None`).
pub fn merge_read_back(
    wanted: &ViewState,
    applied: &ViewState,
    read: &ViewState,
) -> Option<ViewState> {
    let mut merged = wanted.clone();
    if read.mode != applied.mode {
        merged.mode = read.mode;
    }
    if read.sort != applied.sort {
        merged.sort = read.sort.clone();
    }
    if read.group != applied.group {
        merged.group = read.group.clone();
    }
    (merged != *wanted).then_some(merged)
}

/// 트리 노드 경로와 따라갈 경로의 관계 (BR-N-42 따라가기, 대소문자 무시, 끝 `\\` 무시).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRelation {
    /// 같은 폴더.
    Same,
    /// 노드가 대상의 상위 폴더 (그 아래로 내려감).
    Ancestor,
    /// 관계 없음.
    Unrelated,
}

/// `node` 경로가 `target` 경로와 같은지 · 상위인지 (예: `C:\` 는 `C:\Users` 의 상위, `C:\Us` 는 아님).
pub fn path_relation(node: &str, target: &str) -> PathRelation {
    let node = fold_case(node.trim_end_matches('\\'));
    let target = fold_case(target.trim_end_matches('\\'));
    if node.is_empty() || target.is_empty() {
        PathRelation::Unrelated
    } else if node == target {
        PathRelation::Same
    } else if target.starts_with(&node) && target[node.len()..].starts_with('\\') {
        PathRelation::Ancestor
    } else {
        PathRelation::Unrelated
    }
}

/// 사용자 입력 시각 기록 · 판정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionGate {
    last_input: Option<Instant>,
    window: Duration,
}

impl Default for SelectionGate {
    fn default() -> Self {
        Self::new(TREE_SELECTION_WINDOW)
    }
}

impl SelectionGate {
    /// 입력 뒤 `window` 안의 선택만 받는 판정기.
    pub fn new(window: Duration) -> Self {
        Self {
            last_input: None,
            window,
        }
    }

    /// 트리에 클릭 · 키 입력이 들어옴.
    pub fn note_input(&mut self, now: Instant) {
        self.last_input = Some(now);
    }

    /// 지금까지의 입력을 잊는다. 트리는 루트를 뺄 때도 `OnItemClick` 을 보내므로 (실측, 이슈 #16), 다시 구성한 뒤
    /// 트리가 스스로 고르는 선택이 사용자 선택으로 보이지 않게 한다.
    pub fn forget_input(&mut self) {
        self.last_input = None;
    }

    /// `now` 의 선택 변경이 사용자 선택인지 (입력 뒤 `window` 안).
    pub fn accepts(&self, now: Instant) -> bool {
        self.last_input
            .is_some_and(|input| now >= input && now.duration_since(input) <= self.window)
    }
}
