//! 사이드바 (폴더 트리) 화면 연결 (U9, FR-36 ~ 39, 이슈 #4).
//!
//! - 너비 끌기 (FR-37): 트리 오른쪽 경계에서 끌면 반투명 선만 움직이고 (U5 경계와 같은 방식, 끄는 동안 다시
//!   배치하지 않음), 놓을 때 너비를 설정에 저장하고 한 번 배치한다. 두 번 클릭 = 기본 너비
//! - 숨기기 (FR-37): Ctrl+B → 설정 `hidden` 뒤집기 → 배치 (트리 창도 숨김)
//! - 고정 (FR-39): 머리 줄 고정 단추 → 활성 pane 폴더를 고정 · 해제. 설정이 바뀌면 (다른 창 포함) [`sync`] 가
//!   트리 루트 · 따라가기 · 배치를 맞춘다
//!
//! 설정 변경은 모두 core `Command::SettingsSaved` 로 (저장 · 다른 창 알림은 U6 경로 그대로).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use winder_core::settings::Settings;
use winder_core::sidebar::{SidebarSetting, WIDTH_DEFAULT_DIP, dragged_width};
use winder_core::state::Command;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, ReleaseCapture, SetCapture,
};
use windows::Win32::UI::WindowsAndMessaging::{IDC_SIZEWE, LoadCursorW, SetCursor};

use super::split_ui::{create_ghost, destroy_ghost, place_ghost};
use super::{Inner, computed_layout, dispatch, layout};
use crate::geometry::Rect;

/// 끄는 중.
#[derive(Clone, Copy)]
struct Drag {
    /// 누른 x (클라이언트).
    start_x: i32,
    /// 시작 너비 (DIP).
    start_width: i32,
    /// 경계 띠 (시작 위치).
    band: Rect,
    ghost: Option<HWND>,
}

#[derive(Default)]
struct SidebarUi {
    drag: Option<Drag>,
    last_press: Option<Instant>,
    /// 마지막으로 화면에 맞춘 설정 (바뀌면 [`sync`] 가 반영).
    applied: Option<SidebarSetting>,
    /// 고정 영역 창 (U14).
    top: Option<HWND>,
}

thread_local! {
    static UI: RefCell<SidebarUi> = RefCell::new(SidebarUi::default());
}

fn sidebar(inner: &Inner) -> SidebarSetting {
    inner.state.borrow().settings.sidebar.clone()
}

/// 배치에 쓸 너비 (DIP, 숨김 = 0).
pub(crate) fn width_dip(inner: &Inner) -> i32 {
    let s = &inner.state.borrow().settings.sidebar;
    if s.hidden { 0 } else { s.width_dip }
}

/// 설정의 사이드바 부분을 바꿔 저장한다 (core `SettingsSaved`).
fn save(inner: &Inner, change: impl FnOnce(&mut SidebarSetting) -> bool) {
    let mut settings: Settings = inner.state.borrow().settings.clone();
    if !change(&mut settings.sidebar) {
        return;
    }
    dispatch(inner, Command::SettingsSaved(Box::new(settings)));
}

/// Ctrl+B: 숨기기 · 보이기.
pub(crate) fn toggle(inner: &Inner) {
    save(inner, |s| {
        s.hidden = !s.hidden;
        true
    });
}

/// 활성 pane 폴더 고정 · 해제 (머리 줄 고정 단추). 로컬 경로가 없는 위치 = 아무 일 없음.
pub(crate) fn toggle_pin(inner: &Inner, path: Option<String>) {
    let Some(path) = path else {
        return;
    };
    // 고정 여부 = Winder 목록 또는 빠른 액세스. 바꿀 때는 양쪽을 함께 바꾼다 (U17 FR-58).
    // 빠른 액세스를 읽을 수 있으면 그쪽이 기준 (탐색기에서 해제하면 Winder 에서도 사라지게): 고정은 빠른
    // 액세스에만, 해제는 양쪽에서. 읽지 못하면 Winder 목록만 쓴다.
    let pinned = super::jump_ui::is_pinned(&sidebar(inner), &path);
    let quick = super::jump_ui::quick_access_pins().is_some();
    save(inner, |s| match (pinned, quick) {
        (true, _) => s.unpin(&path),
        (false, false) => s.pin(&path),
        (false, true) => false,
    });
    if quick {
        super::jump_ui::set_quick_access_pin(inner, path, !pinned);
        refresh_top(inner);
        super::render(inner);
    }
}

/// 설정 ↔ 화면 맞추기 (명령 처리 뒤 매번, 바뀐 것만).
pub(crate) fn sync(inner: &Inner) {
    refresh_top(inner);
    let now = sidebar(inner);
    let before = UI.with(|ui| ui.borrow().applied.clone());
    if before.as_ref() == Some(&now) {
        return;
    }
    UI.with(|ui| ui.borrow_mut().applied = Some(now.clone()));
    if let Some(tree) = inner.tree() {
        tree.set_follow_enabled(now.follow);
        tree.set_expand(now.expand);
        if before.as_ref().is_some_and(|b| !b.follow && now.follow) {
            super::follow_active_in_tree(inner);
        }
    }
    let resized = before
        .as_ref()
        .is_none_or(|b| b.hidden != now.hidden || b.width_dip != now.width_dip);
    if resized {
        if now.hidden && inner.tree().is_some_and(|t| t.has_focus()) {
            super::focus_active_content(inner);
        }
        layout(inner);
    }
}

fn divider_at(inner: &Inner, x: i32, y: i32) -> Option<Rect> {
    computed_layout(inner)
        .tree_divider
        .filter(|r| r.contains(x, y))
}

fn cursor_point(inner: &Inner) -> Option<POINT> {
    let mut point = POINT::default();
    // SAFETY: 커서 위치 → 클라이언트 좌표.
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point).ok()?;
        ScreenToClient(inner.hwnd.get(), &mut point)
            .as_bool()
            .then_some(point)
    }
}

/// `WM_SETCURSOR`: 경계 위 · 끄는 중이면 좌우 크기 조절 커서. `true` = 처리함.
pub(crate) fn set_cursor(inner: &Inner) -> bool {
    let dragging = UI.with(|ui| ui.borrow().drag.is_some());
    let over =
        dragging || cursor_point(inner).is_some_and(|p| divider_at(inner, p.x, p.y).is_some());
    if !over {
        return false;
    }
    // SAFETY: 시스템 커서.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, IDC_SIZEWE) {
            SetCursor(Some(cursor));
        }
    }
    true
}

/// `WM_LBUTTONDOWN`: 경계 위면 끌기 시작 (두 번 클릭 = 기본 너비). `true` = 처리함.
pub(crate) fn button_down(inner: &Inner, x: i32, y: i32) -> bool {
    let Some(band) = divider_at(inner, x, y) else {
        return false;
    };
    // SAFETY: 두 번 클릭 간격 조회.
    let double = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
    let repeated = UI.with(|ui| {
        let mut ui = ui.borrow_mut();
        let repeated = ui.last_press.is_some_and(|at| at.elapsed() <= double);
        ui.last_press = (!repeated).then(Instant::now);
        repeated
    });
    if repeated {
        save(inner, |s| {
            let changed = s.width_dip != WIDTH_DEFAULT_DIP;
            s.width_dip = WIDTH_DEFAULT_DIP;
            changed
        });
        return true;
    }
    let ghost = create_ghost(inner, band);
    let start_width = sidebar(inner).width_dip;
    UI.with(|ui| {
        ui.borrow_mut().drag = Some(Drag {
            start_x: x,
            start_width,
            band,
            ghost,
        });
    });
    // SAFETY: 우리 주 창이 마우스를 잡음 (놓을 때 풂).
    unsafe { SetCapture(inner.hwnd.get()) };
    true
}

fn width_for(inner: &Inner, drag: &Drag, x: i32) -> i32 {
    let dpi = inner.dpi().max(1) as i32;
    dragged_width(drag.start_width, (x - drag.start_x) * 96 / dpi)
}

/// `WM_MOUSEMOVE`: 끄는 중이면 선만 옮긴다 (범위 안으로). `true` = 처리함.
pub(crate) fn mouse_move(inner: &Inner, x: i32) -> bool {
    let Some(drag) = UI.with(|ui| ui.borrow().drag) else {
        return false;
    };
    if let Some(ghost) = drag.ghost {
        let dpi = inner.dpi().max(1) as i32;
        let shift = (width_for(inner, &drag, x) - drag.start_width) * dpi / 96;
        let band = drag.band;
        place_ghost(
            inner.hwnd.get(),
            ghost,
            Rect::new(band.left + shift, band.top, band.right + shift, band.bottom),
        );
    }
    true
}

/// `WM_LBUTTONUP`: 끌기 끝 → 너비 저장 · 배치. `true` = 처리함.
pub(crate) fn button_up(inner: &Inner, x: i32) -> bool {
    let Some(drag) = UI.with(|ui| ui.borrow_mut().drag.take()) else {
        return false;
    };
    destroy_ghost(drag.ghost);
    // SAFETY: 우리가 잡은 마우스만 풂.
    unsafe {
        if GetCapture() == inner.hwnd.get() {
            let _ = ReleaseCapture();
        }
    }
    let width = width_for(inner, &drag, x);
    save(inner, |s| {
        let changed = s.width_dip != width;
        s.width_dip = width;
        changed
    });
    true
}

/// `WM_CAPTURECHANGED`: 끌기 취소 (너비 그대로).
pub(crate) fn capture_lost() {
    if let Some(drag) = UI.with(|ui| ui.borrow_mut().drag.take()) {
        destroy_ghost(drag.ghost);
    }
}

// ---------- 고정 영역 (U14 FR-55) ----------

/// 고정 영역 창 만들기 (주 창 시작, 트리 다음).
pub(crate) fn create_top(inner: &Inner) {
    use crate::win::sidebar_top::{self, Action};
    use windows::Win32::UI::WindowsAndMessaging::{WINDOW_EX_STYLE, WS_CHILD, WS_VISIBLE};
    match crate::win::create_window(
        sidebar_top::CLASS,
        "",
        WS_CHILD | WS_VISIBLE,
        WINDOW_EX_STYLE::default(),
        Some(inner.hwnd.get()),
        0,
    ) {
        Ok(hwnd) => UI.with(|ui| ui.borrow_mut().top = Some(hwnd)),
        Err(error) => {
            winder_shell::log_warn!("사이드바 고정 영역을 만들지 못했습니다: {error}");
            return;
        }
    }
    sidebar_top::set_handler(|action| {
        let Some(inner) = super::current() else {
            return;
        };
        match action {
            Action::Open(path) => {
                let pane = inner.active();
                dispatch(&inner, Command::AddressSubmitted(pane, path));
            }
            Action::Unpin(path) => toggle_pin(&inner, Some(path)),
        }
    });
    refresh_top(inner);
}

/// 고정 영역 줄: 알려진 폴더 (고정이면 핀 표시) + 나머지 고정 폴더.
fn top_rows(inner: &Inner) -> Vec<crate::win::sidebar_top::Row> {
    use crate::win::sidebar_top::{Row, glyph_for};
    use winder_core::jump::{leaf_name, same_path};
    let pins = sidebar(inner).pins;
    // 빠른 액세스를 읽었으면 탐색기와 같은 고정 목록 (U17 FR-57), 아니면 알려진 폴더 6개.
    let quick = super::jump_ui::quick_access_pins();
    let base = quick.clone().unwrap_or_else(super::jump_ui::known);
    let mut rows: Vec<Row> = base
        .into_iter()
        .map(|(path, name)| Row {
            pinned: quick.is_some() || pins.iter().any(|p| same_path(p, &path)),
            glyph: glyph_for(&path),
            path,
            name,
        })
        .collect();
    for pin in pins {
        if rows.iter().any(|r| same_path(&r.path, &pin)) {
            continue;
        }
        rows.push(Row {
            name: leaf_name(&pin).to_owned(),
            glyph: '\u{E8B7}',
            pinned: true,
            path: pin,
        });
    }
    rows
}

/// 고정 영역 내용 맞추기 (줄 수가 바뀌면 다시 배치).
pub(crate) fn refresh_top(inner: &Inner) {
    let Some(hwnd) = UI.with(|ui| ui.borrow().top) else {
        return;
    };
    let rows = top_rows(inner);
    let current = super::jump_ui::active_path(inner);
    if crate::win::sidebar_top::update(hwnd, rows, current, inner.palette(), inner.dpi()) {
        layout(inner);
    }
}

/// 배치: 사이드바 영역 위쪽 = 고정 영역, 나머지 = 트리 (반환).
pub(crate) fn place_top(inner: &Inner, area: Rect, dpi: u32) -> Rect {
    let Some(hwnd) = UI.with(|ui| ui.borrow().top) else {
        return area;
    };
    let rows = top_rows(inner).len();
    let height = crate::win::sidebar_top::height(rows, dpi).min(area.bottom - area.top);
    if area.is_empty() || height <= 0 {
        crate::win::set_visible(hwnd, false);
        return area;
    }
    let top = Rect::new(area.left, area.top, area.right, area.top + height);
    crate::win::place(hwnd, top);
    crate::win::set_visible(hwnd, true);
    Rect::new(area.left, area.top + height, area.right, area.bottom)
}
