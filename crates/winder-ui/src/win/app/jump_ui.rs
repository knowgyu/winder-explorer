//! 빠른 이동 기록 · 후보 (U12 FR-46 ~ 48): 방문 기록 (pane 위치 표시의 경로가 바뀔 때), 알려진 폴더 ·
//! 드라이브 목록, 기록 파일 읽기 · 병합 저장 (보조 스레드), Ctrl+P 창 열기, 고른 경로 확인 · 이동.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use winder_core::jump::{Candidate, CandidateKind, JumpIndex, candidates, commands, is_jump_path};
use winder_core::state::Command;
use winder_core::strings::{StrKey, text_with};
use winder_core::task::PaneId;
use winder_shell::known::FolderCheck;
use winder_shell::{log_debug, log_warn};

use super::{Inner, dispatch, session_ui, spawn_helper};
use crate::win::{UiEvent, quick_jump};

/// 기록 저장 간격 (변경이 있을 때만).
const SAVE_EVERY: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Jump {
    index: JumpIndex,
    known: Vec<(String, String)>,
    drives: Vec<String>,
    /// Windows 빠른 액세스 고정 폴더 (경로, 이름). 읽지 못했으면 None (U17 FR-57).
    pinned: Option<Vec<(String, String)>>,
    /// 빠른 액세스 다시 읽는 중 · 마지막 읽기 시작 시각.
    pins_loading: bool,
    pins_at: Option<Instant>,
    /// pane 마다 마지막으로 기록한 경로 (같은 위치 반복 기록 방지).
    seen: BTreeMap<PaneId, String>,
    /// 저장할 변경이 있음 (저장 스레드가 실패하면 다시 켠다).
    dirty: Arc<AtomicBool>,
    saved_at: Option<Instant>,
}

thread_local! {
    static JUMP: RefCell<Jump> = RefCell::new(Jump::default());
}

/// 작업 스레드가 읽은 기록 · 알려진 폴더 · 드라이브.
#[derive(Debug)]
pub(crate) struct JumpData {
    index: JumpIndex,
    known: Vec<(String, String)>,
    drives: Vec<String>,
    pinned: Option<Vec<(String, String)>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 시작: 기록 파일 · 알려진 폴더 · 드라이브를 보조 스레드에서 읽는다.
pub(crate) fn startup(inner: &Inner) {
    let paths = session_ui::config_paths();
    let sender = inner.sender.clone();
    spawn_helper("winder-jump-load", move || {
        let index = paths
            .as_ref()
            .map(winder_shell::settings::load_jump)
            .unwrap_or_default();
        let known = winder_shell::known::known_folders()
            .into_iter()
            .map(|k| (k.path, k.name))
            .collect();
        let drives = winder_shell::known::drive_roots();
        let pinned = read_pins();
        sender.send(UiEvent::JumpData(Box::new(JumpData {
            index,
            known,
            drives,
            pinned,
        })));
    });
}

/// 읽기 결과 반영 (이 창에서 이미 기록한 방문과 병합).
pub(crate) fn loaded(data: JumpData) {
    JUMP.with(|j| {
        let mut j = j.borrow_mut();
        let mut index = data.index;
        index.merge(&j.index, now());
        j.index = index;
        j.known = data.known;
        j.drives = data.drives;
        j.pinned = data.pinned;
    });
}

/// 보조 스레드: 빠른 액세스 고정 폴더 읽기 (실패 = None, 기존 표시로 대체).
fn read_pins() -> Option<Vec<(String, String)>> {
    match winder_shell::quick_access::pinned_folders() {
        Ok(list) => Some(list.into_iter().map(|p| (p.path, p.name)).collect()),
        Err(error) => {
            log_warn!(
                "빠른 액세스 고정 목록을 읽지 못했습니다: {}",
                error.summary()
            );
            None
        }
    }
}

/// 빠른 액세스 다시 읽기 간격 (창 활성화가 잦아도 이 간격 안에서는 1번).
const PINS_EVERY: Duration = Duration::from_secs(2);

/// 창 활성화: 탐색기에서 바꾼 고정을 반영하려고 빠른 액세스를 다시 읽는다 (FR-58).
pub(crate) fn refresh_pins(inner: &Inner) {
    let start = JUMP.with(|j| {
        let mut j = j.borrow_mut();
        let due = j.pins_at.is_none_or(|at| at.elapsed() >= PINS_EVERY);
        if j.pins_loading || !due {
            return false;
        }
        j.pins_loading = true;
        j.pins_at = Some(Instant::now());
        true
    });
    if start {
        let sender = inner.sender.clone();
        spawn_helper("winder-pins-load", move || {
            sender.send(UiEvent::PinnedFolders(read_pins()));
        });
    }
}

/// 탐색기에서 바꾼 고정을 바로 반영: 빠른 액세스 고정 파일이 바뀌면 다시 읽는다 (창 활성화 없이).
pub(crate) fn watch_pins(inner: &Inner) {
    let sender = inner.sender.clone();
    let started = winder_shell::quick_access::watch_pins(move || {
        sender.send(UiEvent::PinnedFolders(read_pins()));
    });
    if let Err(error) = started {
        log_warn!(
            "빠른 액세스 변경 감시를 시작하지 못했습니다: {}",
            error.summary()
        );
    }
}

/// 빠른 액세스에 고정 · 해제한 뒤 다시 읽는다 (FR-58). 화면은 결과를 기다리지 않고 바로 바꾼다.
pub(crate) fn set_quick_access_pin(inner: &Inner, path: String, pin: bool) {
    JUMP.with(|j| {
        let mut j = j.borrow_mut();
        j.pins_loading = true;
        if let Some(list) = j.pinned.as_mut() {
            if pin {
                if !list
                    .iter()
                    .any(|(p, _)| winder_core::jump::same_path(p, &path))
                {
                    let name = winder_core::jump::leaf_name(&path).to_owned();
                    list.push((path.clone(), name));
                }
            } else {
                list.retain(|(p, _)| !winder_core::jump::same_path(p, &path));
            }
        }
    });
    let sender = inner.sender.clone();
    spawn_helper("winder-pins-set", move || {
        if let Err(error) = winder_shell::quick_access::set_pinned(&path, pin) {
            log_warn!("빠른 액세스 고정 바꾸기 실패 ({path}): {}", error.summary());
        }
        sender.send(UiEvent::PinnedFolders(read_pins()));
    });
}

/// 빠른 액세스 읽기 결과 반영.
pub(crate) fn pins_loaded(pinned: Option<Vec<(String, String)>>) {
    JUMP.with(|j| {
        let mut j = j.borrow_mut();
        j.pins_loading = false;
        if pinned.is_some() {
            j.pinned = pinned;
        }
    });
}

/// 빠른 액세스 고정 폴더 (경로, 이름). 읽지 못했으면 None.
pub(crate) fn quick_access_pins() -> Option<Vec<(String, String)>> {
    JUMP.with(|j| j.borrow().pinned.clone())
}

/// 고정 여부 = Winder 고정 목록 또는 빠른 액세스 고정 (FR-57).
pub(crate) fn is_pinned(sidebar: &winder_core::sidebar::SidebarSetting, path: &str) -> bool {
    sidebar.is_pinned(path)
        || JUMP.with(|j| {
            j.borrow().pinned.as_ref().is_some_and(|list| {
                list.iter()
                    .any(|(p, _)| winder_core::jump::same_path(p, path))
            })
        })
}

/// 알려진 폴더 (경로, 표시 이름). 아직 읽지 못했으면 빈 목록 (U14 사이드바 고정 영역).
pub(crate) fn known() -> Vec<(String, String)> {
    JUMP.with(|j| j.borrow().known.clone())
}

/// 활성 pane 의 위치 경로 (파일 시스템 경로일 때만).
pub(crate) fn active_path(inner: &Inner) -> Option<String> {
    let state = inner.state.borrow();
    let pane = state.pane(state.active)?;
    let described = pane.address.description_for(&pane.location)?;
    is_jump_path(&described.edit_text).then(|| described.edit_text.clone())
}

/// 명령 처리 뒤: 보이는 pane 의 위치 표시 경로가 바뀌었으면 방문 기록.
pub(crate) fn observe(inner: &Inner) {
    let visits: Vec<(PaneId, String)> = {
        let state = inner.state.borrow();
        state
            .panes
            .iter()
            .filter_map(|p| {
                let described = p.address.description_for(&p.location)?;
                is_jump_path(&described.edit_text).then(|| (p.id, described.edit_text.clone()))
            })
            .collect()
    };
    if visits.is_empty() {
        return;
    }
    let stamp = now();
    JUMP.with(|j| {
        let mut j = j.borrow_mut();
        for (pane, path) in visits {
            if j.seen.get(&pane) == Some(&path) {
                continue;
            }
            j.index.record(&path, stamp);
            j.seen.insert(pane, path);
            j.dirty.store(true, Ordering::SeqCst);
        }
    });
}

/// 타이머 (세션 확인과 같은 주기): 바뀐 기록을 일정 간격으로 저장.
pub(crate) fn tick() {
    save(false);
}

/// 종료: 바뀐 기록 저장 (보조 스레드를 기다린다, 짧은 파일 1개). 저장 위치를 세션 쪽에 물으므로 세션 정리보다 먼저
/// 부른다.
pub(crate) fn shutdown() {
    save(true);
}

fn save(wait: bool) {
    let Some(paths) = session_ui::config_paths() else {
        return;
    };
    let job = JUMP.with(|j| {
        let mut j = j.borrow_mut();
        let due = j.saved_at.is_none_or(|at| at.elapsed() >= SAVE_EVERY);
        if (!wait && !due) || !j.dirty.swap(false, Ordering::SeqCst) {
            return None;
        }
        j.saved_at = Some(Instant::now());
        Some((j.index.clone(), Arc::clone(&j.dirty)))
    });
    let Some((index, dirty)) = job else {
        return;
    };
    let stamp = now();
    let work = move || {
        if let Err(error) = winder_shell::settings::save_jump(&paths, &index, stamp) {
            dirty.store(true, Ordering::SeqCst);
            log_warn!("빠른 이동 기록 저장 실패: {error}");
        }
    };
    if wait {
        let handle = std::thread::Builder::new()
            .name("winder-jump-save".to_owned())
            .spawn(work);
        if let Ok(handle) = handle {
            let _ = handle.join();
        }
    } else {
        spawn_helper("winder-jump-save", work);
    }
}

/// Ctrl+P: 후보를 모아 창을 연다.
pub(crate) fn open(inner: &Inner) {
    let mut pins = inner.state.borrow().settings.sidebar.pins.clone();
    let mut list = JUMP.with(|j| {
        let j = j.borrow();
        // 빠른 액세스 고정 폴더도 고정 후보 (FR-59).
        for (path, _) in j.pinned.iter().flatten() {
            if !pins.iter().any(|p| winder_core::jump::same_path(p, path)) {
                pins.push(path.clone());
            }
        }
        candidates(&j.index, &pins, &j.known, &j.drives, now())
    });
    {
        let state = inner.state.borrow();
        for (index, name) in state.tab_titles().into_iter().enumerate() {
            let pane = match state.tabs.slots.get(index).and_then(Option::as_ref) {
                Some(tab) => tab.panes.iter().find(|p| p.id == tab.active),
                None => state.active_pane(),
            };
            let path = pane
                .and_then(|p| p.address.description_for(&p.location))
                .map_or_else(|| name.clone(), |d| d.edit_text.clone());
            list.push(Candidate {
                kind: CandidateKind::Tab(index),
                name,
                path,
                frecency: 0.0,
            });
        }
    }
    list.extend(commands(&inner.input.borrow().keymap));
    quick_jump::open(inner.hwnd.get(), inner.dpi(), inner.palette(), list);
}

/// 고른 경로: 지금 pane 이면 바로 이동을 요청하고 (주소창 이동과 같은 대체 · 취소 규칙), 새 탭이면 보조 스레드에서
/// 폴더가 있는지 먼저 확인한다 ([`checked`], 없는 폴더로 빈 탭을 만들지 않게).
pub(crate) fn choose(inner: &Inner, candidate: Candidate, new_tab: bool) {
    use winder_core::keymap::KeyAction;
    let needs_tab = match candidate.kind {
        CandidateKind::Command(action) => {
            matches!(action, KeyAction::NewTab | KeyAction::ReopenTab)
        }
        _ => new_tab,
    };
    if needs_tab && inner.state.borrow().tabs.len() >= winder_core::state::TAB_LIMIT {
        dispatch(
            inner,
            Command::Notify(winder_core::strings::text(StrKey::JumpFull).to_owned()),
        );
        return;
    }
    match candidate.kind {
        CandidateKind::Tab(index) => {
            dispatch(
                inner,
                if new_tab {
                    Command::DuplicateTab(index)
                } else {
                    Command::SelectTab(index)
                },
            );
            return;
        }
        CandidateKind::Command(action) => {
            super::run_key_action(inner, action, super::focus_area(inner));
            return;
        }
        _ => {}
    }
    if new_tab {
        check(inner, candidate.path, true);
    } else {
        let pane = inner.active();
        dispatch(inner, Command::JumpRequested(pane, candidate.path));
    }
}

/// `Effect::JumpFailed`: 열지 못한 폴더가 사라졌는지 확인한다.
pub(crate) fn failed(inner: &Inner, path: String) {
    check(inner, path, false);
}

fn check(inner: &Inner, path: String, new_tab: bool) {
    let sender = inner.sender.clone();
    spawn_helper("winder-jump-check", move || {
        let check = winder_shell::known::check_folder(&path);
        sender.send(UiEvent::JumpChosen {
            path,
            check,
            new_tab,
        });
    });
}

/// 확인 결과: 새 탭이면 열고, 사라진 폴더는 기록에서 빼고 알린다 (FR-48). 지금 연결할 수 없는 폴더는 알리기만 한다.
pub(crate) fn checked(inner: &Inner, path: String, check: FolderCheck, new_tab: bool) {
    if new_tab && check == FolderCheck::Exists {
        if inner.state.borrow().tabs.len() >= winder_core::state::TAB_LIMIT {
            dispatch(
                inner,
                Command::Notify(winder_core::strings::text(StrKey::JumpFull).to_owned()),
            );
            return;
        }
        log_debug!("빠른 이동: 새 탭으로 {path}");
        super::tabs_ui::open_path_in_new_tab(inner, path);
        return;
    }
    let notice = if check == FolderCheck::Gone {
        JUMP.with(|j| {
            let mut j = j.borrow_mut();
            j.index.remove(&path, now());
            j.dirty.store(true, Ordering::SeqCst);
        });
        StrKey::QuickJumpMissing
    } else {
        StrKey::QuickJumpUnreachable
    };
    dispatch(inner, Command::Notify(text_with(notice, &[&path])));
}
