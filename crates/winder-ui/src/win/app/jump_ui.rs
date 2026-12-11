//! 빠른 이동 기록 · 후보 (U12 FR-46 ~ 48): 방문 기록 (pane 위치 표시의 경로가 바뀔 때), 알려진 폴더 ·
//! 드라이브 목록, 기록 파일 읽기 · 병합 저장 (보조 스레드), Ctrl+P 창 열기, 고른 경로 확인 · 이동.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use winder_core::jump::{JumpIndex, candidates, is_jump_path};
use winder_core::state::Command;
use winder_core::strings::{StrKey, text_with};
use winder_core::task::PaneId;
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
    /// pane 마다 마지막으로 기록한 경로 (같은 위치 반복 기록 방지).
    seen: BTreeMap<PaneId, String>,
    dirty: bool,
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
        sender.send(UiEvent::JumpData(Box::new(JumpData {
            index,
            known,
            drives,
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
    });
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
            j.dirty = true;
        }
    });
}

/// 타이머 (세션 확인과 같은 주기): 바뀐 기록을 일정 간격으로 저장.
pub(crate) fn tick() {
    save(false);
}

/// 종료: 바뀐 기록 저장 (보조 스레드를 기다린다, 짧은 파일 1개).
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
        if !j.dirty || (!wait && !due) {
            return None;
        }
        j.dirty = false;
        j.saved_at = Some(Instant::now());
        Some(j.index.clone())
    });
    let Some(index) = job else {
        return;
    };
    let stamp = now();
    let work = move || {
        if let Err(error) = winder_shell::settings::save_jump(&paths, &index, stamp) {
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
    let pins = inner.state.borrow().settings.sidebar.pins.clone();
    let list = JUMP.with(|j| {
        let j = j.borrow();
        candidates(&j.index, &pins, &j.known, &j.drives, now())
    });
    quick_jump::open(inner.hwnd.get(), inner.dpi(), inner.palette(), list);
}

/// 고른 경로: 보조 스레드에서 폴더가 있는지 확인한 뒤 [`chosen`].
pub(crate) fn choose(inner: &Inner, path: String, new_tab: bool) {
    let sender = inner.sender.clone();
    spawn_helper("winder-jump-check", move || {
        let exists = std::path::Path::new(&path).is_dir();
        sender.send(UiEvent::JumpChosen {
            path,
            exists,
            new_tab,
        });
    });
}

/// 확인 결과: 있으면 활성 pane (또는 새 탭) 으로 이동, 없으면 기록에서 빼고 알림 (FR-48).
pub(crate) fn chosen(inner: &Inner, path: String, exists: bool, new_tab: bool) {
    if !exists {
        JUMP.with(|j| {
            let mut j = j.borrow_mut();
            j.index.remove(&path);
            j.dirty = true;
        });
        dispatch(
            inner,
            Command::Notify(text_with(StrKey::QuickJumpMissing, &[&path])),
        );
        return;
    }
    if new_tab {
        log_debug!("빠른 이동: 새 탭으로 {path}");
        super::tabs_ui::open_path_in_new_tab(inner, path);
        return;
    }
    let pane = inner.active();
    dispatch(inner, Command::AddressSubmitted(pane, path));
}
