//! 숨은 탭의 셸 보기 보관 (탭 전환 반응성).
//!
//! 탭을 떠나면 ([`leave`]) 보이던 셸 보기를 없애거나 다른 폴더로 다시 쓰지 않고 창만 감춰 탭 이름표
//! ([`TabKey`]) 로 보관한다. 돌아오면 ([`take`]) 같은 보기를 다시 보이므로 폴더를 다시 읽지 않고 스크롤 · 선택 ·
//! 필터가 그대로다. 숨은 동안 온 이동 결과 · 폴더 변경은 적어 두었다가 돌아왔을 때 그 탭의 명령으로 바꾼다 (다른
//! 탭의 기록에 섞이지 않음, K-C3-05).
//!
//! 보관 상한 = [`KEEP_VIEWS`] 개 (탭이 아니라 셸 보기 수, 가장 오래전에 떠난 것부터 해제). 해제한 보기는 스크롤 ·
//! 선택만 [`ViewMarks`] 로 남기고, 다시 만든 보기의 열거가 끝나면 되살린다. 해제는 메시지 1개에 1개씩
//! (`split_ui` 대기열).

use std::rc::Rc;

use winder_core::state::{Command, TabKey};
use winder_core::task::{ItemId, Location, PaneId};
use winder_shell::log_debug;

use super::super::explorer::{ExplorerHost, ViewMarks};
use super::super::{BrowserEvent, UiEvent};
use super::column_ui::{self, ColumnMarks};
use super::ops::OpsEvent;
use super::{Inner, cover, dispatch, display_name, split_ui};
use crate::nav::BrowserSerial;

/// 보관하는 셸 보기 수.
pub(crate) const KEEP_VIEWS: usize = 12;

/// 숨은 동안 그 폴더에 생긴 일.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Change {
    /// 사라짐 (삭제 · 드라이브 제거).
    Vanished,
    /// 이름 바뀜 · 옮겨짐 → 새 위치.
    Renamed(ItemId),
}

/// 숨은 탭의 pane 1개.
struct Entry {
    tab: TabKey,
    pane: PaneId,
    host: Option<(BrowserSerial, Rc<ExplorerHost>)>,
    /// 떠난 순서 (작을수록 오래됨).
    left: u64,
    marks: Option<ViewMarks>,
    columns: Option<ColumnMarks>,
    default_hidden: bool,
    /// 숨은 동안 마친 이동.
    arrived: Option<ItemId>,
    /// 숨은 동안 실패한 이동 (대상).
    failed: Option<Option<ItemId>>,
    change: Option<Change>,
    /// 돌아오면 다시 열거 (표시 옵션이 바뀜).
    stale: bool,
}

/// 되돌려받은 보기.
pub(crate) struct Kept {
    pub(crate) host: Option<(BrowserSerial, Rc<ExplorerHost>)>,
    pub(crate) marks: Option<ViewMarks>,
    pub(crate) columns: Option<ColumnMarks>,
    pub(crate) default_hidden: bool,
    pub(crate) change: Option<Change>,
    pub(crate) stale: bool,
}

/// 보관함 (`Inner::tab_cache`, UI 스레드 전용).
#[derive(Default)]
pub(crate) struct TabCache {
    current: TabKey,
    entries: Vec<Entry>,
    clock: u64,
}

impl TabCache {
    /// 이 탭 · pane 의 보기나 기록이 있는지.
    pub(crate) fn remembers(&self, tab: TabKey, pane: PaneId) -> bool {
        self.entries.iter().any(|e| e.tab == tab && e.pane == pane)
    }

    fn find(&mut self, tab: TabKey, pane: PaneId) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|e| e.tab == tab && e.pane == pane)
    }

    /// 상한을 넘는 보관 보기 (오래된 것부터) 를 꺼낸다. 이동 중인 보기 (`busy`) 는 결과를 잃지 않게 남기고, 곧
    /// 꺼낼 `entering` 탭의 보기는 세지 않는다.
    fn overflow(
        &mut self,
        cap: usize,
        busy: &[(TabKey, PaneId)],
        entering: TabKey,
    ) -> Vec<Rc<ExplorerHost>> {
        let held: Vec<Held> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.host.is_some())
            .map(|(at, e)| Held {
                at,
                tab: e.tab,
                left: e.left,
                busy: busy.contains(&(e.tab, e.pane)),
            })
            .collect();
        victims(held, cap, entering)
            .into_iter()
            .filter_map(|i| {
                let entry = &mut self.entries[i];
                let (_, host) = entry.host.take()?;
                entry.marks = host.marks();
                Some(host)
            })
            .collect()
    }
}

/// 보관한 셸 보기 1개.
#[derive(Clone)]
struct Held {
    at: usize,
    tab: TabKey,
    left: u64,
    busy: bool,
}

/// 해제할 보기의 번호. `cap` 0 = 모두.
fn victims(mut held: Vec<Held>, cap: usize, entering: TabKey) -> Vec<usize> {
    if cap > 0 {
        held.retain(|h| h.tab != entering);
    }
    let excess = held.len().saturating_sub(cap);
    held.retain(|h| cap == 0 || !h.busy);
    held.sort_by_key(|h| h.left);
    held.into_iter().take(excess).map(|h| h.at).collect()
}

/// 숨은 탭 가운데 이동이 끝나지 않은 pane.
fn busy(inner: &Inner) -> Vec<(TabKey, PaneId)> {
    let state = inner.state.borrow();
    state
        .tabs
        .slots
        .iter()
        .flatten()
        .flat_map(|t| t.panes.iter().map(move |p| (t.key, p)))
        .filter(|(_, p)| p.nav.navigating)
        .map(|(key, p)| (key, p.id))
        .collect()
}

/// `Effect::LeaveTab`: 보이던 셸 보기를 감춰 보관한다.
pub(crate) fn leave(inner: &Inner, tab: TabKey, drop: &[PaneId]) {
    cover::lift(inner);
    let panes: Vec<PaneId> = inner.panes.borrow().iter().map(|p| p.id).collect();
    for pane in panes {
        // 해제를 기다리던 보기 (레이아웃에서 숨긴 pane) · 아직 첫 이동을 하지 않은 빈 보기는 보관하지 않는다.
        let unfinished = split_ui::cancel_jobs(inner, pane);
        let columns = column_ui::take_marks(inner, pane);
        let (host, default_hidden) = {
            let mut panes = inner.panes.borrow_mut();
            let Some(p) = panes.iter_mut().find(|p| p.id == pane) else {
                continue;
            };
            p.strip_visible = false;
            (
                p.browsers.take_current(),
                std::mem::take(&mut p.default_hidden),
            )
        };
        if host.is_none() && columns.is_none() {
            continue;
        }
        let mut host = host;
        if let Some((_, h)) = &host {
            if !default_hidden && !unfinished {
                cover::on_leave(inner, tab, pane, h);
            }
            h.set_shown(false);
        }
        let mut marks = None;
        if (unfinished || drop.contains(&pane))
            && let Some((_, h)) = host.take()
        {
            marks = (!unfinished).then(|| h.marks()).flatten();
            split_ui::doom(inner, h);
        }
        let mut cache = inner.tab_cache.borrow_mut();
        cache.clock += 1;
        let left = cache.clock;
        cache.entries.retain(|e| !(e.tab == tab && e.pane == pane));
        cache.entries.push(Entry {
            tab,
            pane,
            host,
            left,
            marks,
            columns,
            default_hidden,
            arrived: None,
            failed: None,
            change: None,
            stale: false,
        });
    }
    trim(inner, KEEP_VIEWS);
}

/// `Effect::EnterTab`.
pub(crate) fn enter(inner: &Inner, tab: TabKey) {
    inner.tab_cache.borrow_mut().current = tab;
}

/// `Effect::DropTab`: 닫은 탭의 보기 해제. 다시 열 수 없게 된 탭의 기록은 버린다.
pub(crate) fn drop_tab(inner: &Inner, tab: TabKey) {
    let mut doomed = Vec::new();
    {
        let state = inner.state.borrow();
        let mut cache = inner.tab_cache.borrow_mut();
        for entry in cache.entries.iter_mut().filter(|e| e.tab == tab) {
            if let Some((_, host)) = entry.host.take() {
                entry.marks = host.marks();
                doomed.push(host);
            }
        }
        cache.entries.retain(|e| {
            let keep = state.tabs.knows(e.tab);
            debug_assert!(keep || e.host.is_none());
            keep
        });
    }
    for host in doomed {
        split_ui::doom(inner, host);
    }
}

/// 보관한 보기를 `cap` 개까지 줄인다 (0 = 모두: 테마 · 배율이 바뀌어 다시 만들어야 할 때).
pub(crate) fn trim(inner: &Inner, cap: usize) {
    let busy = busy(inner);
    // 떠나는 중이면 상태는 이미 들어갈 탭이다. 그 보기를 버리면 탭을 차례로 돌 때 매번 다시 만들게 된다.
    let entering = inner.state.borrow().tabs.key;
    let doomed = inner.tab_cache.borrow_mut().overflow(cap, &busy, entering);
    if !doomed.is_empty() {
        log_debug!("탭 보기 보관함: {}개 해제 (상한 {cap})", doomed.len());
    }
    for host in doomed {
        split_ui::doom(inner, host);
    }
}

/// `Effect::ShowPane`: 지금 탭의 `pane` 기록을 꺼낸다. 숨은 동안의 이동 결과는 바로 명령으로 넣는다.
pub(crate) fn take(inner: &Inner, pane: PaneId) -> Option<Kept> {
    let entry = {
        let mut cache = inner.tab_cache.borrow_mut();
        let tab = cache.current;
        let at = cache
            .entries
            .iter()
            .position(|e| e.tab == tab && e.pane == pane)?;
        cache.entries.remove(at)
    };
    if let Some(id) = entry.arrived {
        let name = display_name(&id);
        let command = Command::LocationChanged(pane, Location::Item { id, name });
        inner.queue.borrow_mut().push_back(command);
    } else if let Some(id) = entry.failed {
        let name = id.as_ref().map(display_name).unwrap_or_default();
        let error = winder_core::error::AppError::io(name);
        let command = Command::NavigationFailed(pane, error);
        inner.queue.borrow_mut().push_back(command);
    }
    if entry.host.is_some() {
        // 명령 모음 · 미리보기가 이 보기의 선택을 다시 읽게 한다.
        inner
            .sender
            .send(UiEvent::Ops(OpsEvent::SelectionChanged(pane)));
    }
    Some(Kept {
        host: entry.host,
        marks: entry.marks,
        columns: entry.columns,
        default_hidden: entry.default_hidden,
        change: entry.change,
        stale: entry.stale,
    })
}

/// 숨은 보기의 이벤트. `true` = 이 보관함의 보기였음.
pub(crate) fn on_event(
    inner: &Inner,
    pane: PaneId,
    serial: BrowserSerial,
    event: &BrowserEvent,
) -> bool {
    let mut arrived = None;
    let host = {
        let mut cache = inner.tab_cache.borrow_mut();
        let entry = cache.entries.iter_mut().find(|e| {
            e.pane == pane && e.host.as_ref().is_some_and(|(number, _)| *number == serial)
        });
        let Some(entry) = entry else {
            return false;
        };
        match event {
            BrowserEvent::Complete { id, .. } => {
                entry.arrived.clone_from(id);
                entry.failed = None;
                arrived = id.as_ref().map(|id| (entry.tab, display_name(id)));
            }
            BrowserEvent::Failed { id } => entry.failed = Some(id.clone()),
            _ => {}
        }
        entry.host.as_ref().map(|(_, h)| Rc::clone(h))
    };
    if let Some((tab, name)) = arrived {
        dispatch(inner, Command::HiddenArrived(tab, pane, name));
    }
    if let (BrowserEvent::EnumDone { .. }, Some(host)) = (event, host) {
        host.enum_done();
    }
    true
}

/// 보관한 셸 보기 모두.
pub(crate) fn hosts(inner: &Inner) -> Vec<Rc<ExplorerHost>> {
    let cache = inner.tab_cache.borrow();
    let held = cache.entries.iter().filter_map(|e| e.host.as_ref());
    held.map(|(_, host)| Rc::clone(host)).collect()
}

/// 숨은 탭들의 pane 위치 (숨은 동안 이름이 바뀌었으면 새 위치): 위치 감시 판정용.
pub(crate) fn hidden_locations(inner: &Inner) -> Vec<(TabKey, PaneId, ItemId)> {
    let state = inner.state.borrow();
    let mut cache = inner.tab_cache.borrow_mut();
    let mut out = Vec::new();
    for tab in state.tabs.slots.iter().flatten() {
        for p in &tab.panes {
            let known = cache.find(tab.key, p.id).and_then(|e| match &e.change {
                Some(Change::Renamed(id)) => Some(id.clone()),
                _ => e.arrived.clone(),
            });
            if let Some(id) = known.or_else(|| p.location.item_id().cloned()) {
                out.push((tab.key, p.id, id));
            }
        }
    }
    out
}

/// 숨은 탭 폴더의 변화를 적는다 (돌아왔을 때 처리). 사라짐은 나중에 온 이름 변경으로 덮지 않는다.
pub(crate) fn note_change(inner: &Inner, tab: TabKey, pane: PaneId, change: Change) {
    let mut cache = inner.tab_cache.borrow_mut();
    if cache.find(tab, pane).is_none() {
        cache.clock += 1;
        let left = cache.clock;
        cache.entries.push(Entry {
            tab,
            pane,
            host: None,
            left,
            marks: None,
            columns: None,
            default_hidden: false,
            arrived: None,
            failed: None,
            change: None,
            stale: false,
        });
    }
    if let Some(entry) = cache.find(tab, pane)
        && entry.change != Some(Change::Vanished)
    {
        entry.change = Some(change);
    }
}

/// 숨은 보기를 돌아왔을 때 다시 열거하게 표시한다 (숨긴 항목 · 확장명 표시가 바뀜).
pub(crate) fn mark_stale(inner: &Inner) {
    for entry in &mut inner.tab_cache.borrow_mut().entries {
        entry.stale = true;
    }
}

/// 창을 닫는 정리: 보관한 보기를 모두 꺼낸다 (호출자가 없앤다).
pub(crate) fn teardown(inner: &Inner) -> Vec<Rc<ExplorerHost>> {
    std::mem::take(&mut inner.tab_cache.borrow_mut().entries)
        .into_iter()
        .filter_map(|e| e.host.map(|(_, host)| host))
        .collect()
}

#[cfg(test)]
mod tests {
    use winder_core::state::TabKey;

    use super::{Held, victims};

    const OTHER: TabKey = TabKey(99);

    fn held(rows: &[(u64, bool)]) -> Vec<Held> {
        rows.iter()
            .enumerate()
            .map(|(at, &(left, busy))| Held {
                at,
                tab: TabKey(at as u64),
                left,
                busy,
            })
            .collect()
    }

    #[test]
    fn the_longest_hidden_views_go_first_and_moving_ones_stay() {
        let held = held(&[(5, false), (1, true), (3, false), (4, false)]);
        assert_eq!(victims(held.clone(), 4, OTHER), Vec::<usize>::new());
        assert_eq!(victims(held.clone(), 3, OTHER), [2]);
        assert_eq!(victims(held.clone(), 1, OTHER), [2, 3, 0]);
        assert_eq!(
            victims(held, 0, TabKey(2)),
            [1, 2, 3, 0],
            "테마가 바뀌면 모두"
        );
    }

    #[test]
    fn the_tab_being_entered_keeps_its_view() {
        // 상한보다 하나 많은 탭을 차례로 돌면 들어갈 탭이 늘 가장 오래된 것이다.
        let held = held(&[(1, false), (2, false), (3, false)]);
        assert_eq!(victims(held.clone(), 2, TabKey(0)), Vec::<usize>::new());
        assert_eq!(victims(held, 1, TabKey(0)), [1]);
    }
}
