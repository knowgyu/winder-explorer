//! 탭 줄 (U15 C3-05 TabStrip, FR-49 ~ 52, US-58).
//!
//! - 주 창 맨 위 띠 ([`HEIGHT_DIP`]): 탭 (제목 = 활성 pane 위치 이름) + 닫기 단추 + [+] 단추
//! - 활성 탭 = 내용 영역 바탕색 + 위쪽 둥근 모서리, 나머지 = 띠 바탕 (마우스 올림 = 한 단계 밝게)
//! - 클릭 = 탭 고르기, 닫기 단추 · 가운데 클릭 = 탭 닫기 (마지막 탭 = 창 닫기), [+] = 새 탭
//! - U18: 기본 제목 표시줄 자리 (탐색기처럼). 오른쪽 끝 = 최소화 · 최대화 (복원) · 닫기 단추, 탭과 단추 사이 빈 곳 =
//!   창 끌어 옮기기 (`caption`, 이 띠는 빈 곳에서 `HTTRANSPARENT` 로 주 창에 넘김)
//! - 탭 상태 = core `WindowState.tabs` (전환 · 숨김 · 다시 보임은 core 명령), 여기서는 그리기 · 입력만

use std::cell::RefCell;

use std::time::Instant;
use winder_core::theme::{Palette, Rgb};
use winder_core::{
    state::{Command, TabKey},
    strings::{StrKey, text},
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, FillRgn, HDC, HGDIOBJ, InvalidateRect,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    WINDOW_EX_STYLE, WM_ERASEBKGND, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WS_CHILD,
    WS_VISIBLE,
};

use super::{Inner, dispatch};
use crate::geometry::{Rect, scale};
use crate::win::motion::{self, Fades};
use crate::win::{GdiFont, Painter, SolidBrush, default_proc, fill, text as draw_text};
use windows::Win32::UI::WindowsAndMessaging as u;

/// 클래스 이름.
pub(crate) const CLASS: &str = "Winder.TabStrip";
/// 띠 높이 (DIP).
pub(crate) const HEIGHT_DIP: i32 = 40;
/// 캡션 단추 (최소화 · 최대화 · 닫기) 너비 (DIP, Windows 11 과 같음).
const CAPTION_DIP: i32 = 46;
/// 탭 뒤에 늘 남기는 끌기 자리 (DIP).
const DRAG_DIP: i32 = 48;
const GLYPH_MINIMIZE: char = '\u{E921}';
const GLYPH_MAXIMIZE: char = '\u{E922}';
const GLYPH_RESTORE: char = '\u{E923}';
const GLYPH_EXIT: char = '\u{E8BB}';
const TAB_MAX_DIP: i32 = 184;
const TAB_MIN_DIP: i32 = 104;
const PLUS_DIP: i32 = 36;
const CLOSE_DIP: i32 = 24;
/// `WM_MOUSELEAVE`.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// 움직임 타이머 번호.
const TIMER_MOTION: usize = 1;
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_PLUS: char = '\u{E710}';

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Tab(usize),
    Close(usize),
    Plus,
    More,
    /// 캡션 단추.
    Minimize,
    Maximize,
    Exit,
}

#[derive(Default)]
struct Strip {
    hwnd: Option<HWND>,
    titles: Vec<String>,
    keys: Vec<TabKey>,
    pinned: usize,
    drag: Option<usize>,
    slide: Slide,
    fades: Fades<Hit>,
    placement: Option<(Rect, bool)>,
    current: usize,
    hover: Option<Hit>,
    tracking: bool,
    palette: Option<Palette>,
    dpi: u32,
    font: Option<GdiFont>,
    icons: Option<GdiFont>,
}

thread_local! {
    static STRIP: RefCell<Strip> = RefCell::new(Strip::default());
}

/// 띠 만들기 (주 창 시작).
pub(crate) fn create(inner: &Inner) {
    match crate::win::create_window(
        CLASS,
        "",
        WS_CHILD | WS_VISIBLE,
        WINDOW_EX_STYLE::default(),
        Some(inner.hwnd.get()),
        0,
    ) {
        Ok(hwnd) => STRIP.with(|s| s.borrow_mut().hwnd = Some(hwnd)),
        Err(error) => winder_shell::log_warn!("탭 줄을 만들지 못했습니다: {error}"),
    }
    sync(inner);
}

/// 캡션 단추 사각형 (최소화, 최대화, 닫기).
fn caption_rects(client: Rect, dpi: u32) -> [Rect; 3] {
    let w = scale(CAPTION_DIP, dpi);
    let r = client.right;
    [
        Rect::new(r - 3 * w, client.top, r - 2 * w, client.bottom),
        Rect::new(r - 2 * w, client.top, r - w, client.bottom),
        Rect::new(r - w, client.top, r, client.bottom),
    ]
}

/// 띠 높이 (px, 띠가 없으면 0).
pub(crate) fn height(dpi: u32) -> i32 {
    if STRIP.with(|s| s.borrow().hwnd.is_some()) {
        scale(HEIGHT_DIP, dpi)
    } else {
        0
    }
}

/// 배치.
pub(crate) fn place(rect: Rect) {
    let zoomed = super::current().is_some_and(|i| super::caption::is_zoomed(i.hwnd.get()));
    let hwnd = STRIP.with(|s| {
        let mut s = s.borrow_mut();
        if s.placement.replace((rect, zoomed)) == Some((rect, zoomed)) {
            return None;
        }
        // 창 크기를 따라가는 동안에는 미끄러지지 않는다.
        s.slide = Slide::default();
        s.hwnd
    });
    if let Some(hwnd) = hwnd {
        crate::win::place(hwnd, rect);
        // 최대화 · 복원 단추 모양이 바뀔 수 있음.
        // SAFETY: 우리 띠 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// 명령 처리 뒤: 제목 · 활성 탭 · 색이 바뀌었으면 다시 그림.
pub(crate) fn sync(inner: &Inner) {
    let (titles, keys, current, pinned) = {
        let state = inner.state.borrow();
        (
            state.tab_titles(),
            state.tab_keys(),
            state.tab_index(),
            state.tabs.pinned,
        )
    };
    let palette = inner.palette();
    let dpi = inner.dpi();
    let redraw = STRIP.with(|s| {
        let mut s = s.borrow_mut();
        let changed = s.pinned != pinned
            || s.titles != titles
            || s.keys != keys
            || s.current != current
            || s.palette != Some(palette)
            || s.dpi != dpi;
        if s.dpi != dpi || s.font.is_none() {
            s.font = GdiFont::message(dpi);
            s.icons = crate::win::icon_button::icon_font(dpi, 10);
        }
        let moved = s.current != current || s.keys != keys;
        let animate = moved && s.palette == Some(palette) && s.hwnd.is_some() && motion::enabled();
        s.slide = match s.hwnd {
            Some(hwnd) if animate => s.snapshot(crate::win::client_rect(hwnd), Instant::now()),
            _ if moved => Slide::default(),
            _ => std::mem::take(&mut s.slide),
        };
        if s.keys != keys {
            // 번호가 다른 탭을 가리키게 됐다.
            s.fades.clear();
            s.hover = None;
        }
        s.pinned = pinned;
        s.titles = titles;
        s.keys = keys;
        s.current = current;
        s.palette = Some(palette);
        s.dpi = dpi;
        changed.then_some(s.hwnd).flatten().map(|h| (h, animate))
    });
    if let Some((hwnd, animate)) = redraw {
        if animate {
            motion::start_timer(hwnd, TIMER_MOTION);
        }
        // SAFETY: 우리 띠 다시 그림.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

/// 경로를 새 탭으로 (U12 빠른 이동 Ctrl+Enter).
pub(crate) fn open_path_in_new_tab(inner: &Inner, path: String) {
    dispatch(inner, Command::NewTab);
    let pane = inner.active();
    dispatch(inner, Command::AddressSubmitted(pane, path));
}

/// 탭 줄의 움직임: 여닫기 · 순서 바꾸기는 탭이 제자리로 미끄러지고, 탭 전환은 강조선이 옮겨 간다. 입력 판정은 늘
/// 마지막 배치 ([`TabLayout`]) 로 한다.
#[derive(Default)]
struct Slide {
    since: Option<Instant>,
    /// 움직이기 전 탭별 (왼쪽, 너비).
    from: Vec<(TabKey, i32, i32)>,
    /// 움직이기 전 [+] 왼쪽.
    plus: Option<i32>,
    /// 움직이기 전 강조선 가운데.
    line: Option<i32>,
}

impl Slide {
    fn progress(&self, now: Instant) -> f32 {
        self.since
            .map_or(1.0, |since| motion::progress(since, now, motion::MOVE))
    }

    /// 지금 보일 탭 사각형. 새 탭은 제 왼쪽 끝에서 자라난다.
    fn tab(&self, key: Option<TabKey>, target: Rect, now: Instant) -> Rect {
        let t = self.progress(now);
        if t >= 1.0 {
            return target;
        }
        let (left, width) = self
            .from
            .iter()
            .find(|(k, _, _)| Some(*k) == key)
            .map_or((target.left, 0), |(_, left, width)| (*left, *width));
        let left = motion::between(left, target.left, t);
        let right = left + motion::between(width, target.width(), t);
        Rect::new(left, target.top, right, target.bottom)
    }
}

impl Strip {
    fn layout(&self, client: Rect) -> TabLayout {
        TabLayout::new(client, self.dpi, self.titles.len(), self.current)
    }

    /// 지금 화면에 보이는 모습 (다음 움직임의 출발점).
    fn snapshot(&self, client: Rect, now: Instant) -> Slide {
        let layout = self.layout(client);
        let mut line = None;
        let from = layout
            .tabs()
            .filter_map(|(i, target)| {
                let key = *self.keys.get(i)?;
                let rect = self.slide.tab(Some(key), target, now);
                if i == self.current {
                    line = Some(self.line_center(rect, now));
                }
                Some((key, rect.left, rect.width()))
            })
            .collect();
        Slide {
            since: Some(now),
            from,
            plus: Some(self.plus_left(&layout, now)),
            line,
        }
    }

    fn plus_left(&self, layout: &TabLayout, now: Instant) -> i32 {
        let to = layout.plus.left;
        motion::between(self.slide.plus.unwrap_or(to), to, self.slide.progress(now))
    }

    /// 강조선 가운데 (`active` = 활성 탭의 지금 사각형).
    fn line_center(&self, active: Rect, now: Instant) -> i32 {
        let to = (active.left + active.right) / 2;
        motion::between(self.slide.line.unwrap_or(to), to, self.slide.progress(now))
    }
}

/// 마우스 올림이 바뀐 뒤: 번짐을 시작하고 다시 그린다. 닫기 단추 위에서도 그 탭은 올라간 상태다.
fn hover_changed(hwnd: HWND) {
    let animate = motion::enabled();
    STRIP.with(|s| {
        let mut s = s.borrow_mut();
        let on: Vec<Hit> = match s.hover {
            Some(Hit::Close(i)) => vec![Hit::Tab(i), Hit::Close(i)],
            other => other.into_iter().collect(),
        };
        s.fades.set(&on, Instant::now(), animate);
    });
    if animate {
        motion::start_timer(hwnd, TIMER_MOTION);
    }
    // SAFETY: 우리 띠 다시 그림.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// 보이는 탭만 배치한다. 폭은 제목 변경과 무관하며 그리기와 입력 판정이 같은 좌표를 사용한다.
struct TabLayout {
    first: usize,
    count: usize,
    left: i32,
    width: i32,
    top: i32,
    bottom: i32,
    plus: Rect,
    more: Option<Rect>,
}
impl TabLayout {
    fn new(client: Rect, dpi: u32, len: usize, current: usize) -> Self {
        let left = client.left + scale(8, dpi);
        let top = client.top + scale(6, dpi);
        let bottom = client.bottom;
        let button = scale(PLUS_DIP, dpi);
        let room =
            (client.right - left - 3 * scale(CAPTION_DIP, dpi) - scale(DRAG_DIP + 8, dpi) - button)
                .max(0);
        let min = scale(TAB_MIN_DIP, dpi).max(1);
        let overflow = room < min * len as i32;
        let available = (room - if overflow { button } else { 0 }).max(0);
        let count = len.min((available / min).max(1) as usize);
        let width = (available / count.max(1) as i32).min(scale(TAB_MAX_DIP, dpi));
        let first = current.saturating_sub(count / 2).min(len - count);
        let x = left + count as i32 * width + scale(4, dpi);
        let plus = Rect::new(x, top, x + button, bottom - scale(2, dpi));
        let more = overflow.then(|| Rect::new(plus.right, top, plus.right + button, plus.bottom));
        Self {
            first,
            count,
            left,
            width,
            top,
            bottom,
            plus,
            more,
        }
    }
    fn tabs(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        (0..self.count).map(|n| {
            let x = self.left + n as i32 * self.width;
            (
                self.first + n,
                Rect::new(x, self.top, x + self.width, self.bottom),
            )
        })
    }
}

fn close_rect(tab: Rect, dpi: u32) -> Rect {
    let size = scale(CLOSE_DIP, dpi);
    let right = tab.right - scale(6, dpi);
    let mid = (tab.top + tab.bottom) / 2;
    Rect::new(right - size, mid - size / 2, right, mid + size / 2)
}

fn round_top(hdc: HDC, rect: Rect, radius: i32, color: Rgb) {
    let brush = SolidBrush::new(color);
    // SAFETY: 지역 영역 (그린 뒤 지움), 살아 있는 붓 · 그리는 중인 DC. 아래 모서리는 띠 밖으로 내려 감춘다.
    unsafe {
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right + 1,
            rect.bottom + radius + 1,
            radius,
            radius,
        );
        let _ = FillRgn(hdc, region, brush.handle());
        let _ = DeleteObject(HGDIOBJ(region.0));
    }
}

fn hit_test(hwnd: HWND, x: i32, y: i32) -> Option<Hit> {
    STRIP.with(|s| {
        let s = s.borrow();
        let client = crate::win::client_rect(hwnd);
        let layout = TabLayout::new(client, s.dpi, s.titles.len(), s.current);
        let plus = layout.plus;
        if layout.more.is_some_and(|r| r.contains(x, y)) {
            return Some(Hit::More);
        }
        let [min, max, exit] = caption_rects(client, s.dpi);
        for (rect, hit) in [
            (min, Hit::Minimize),
            (max, Hit::Maximize),
            (exit, Hit::Exit),
        ] {
            if rect.contains(x, y) {
                return Some(hit);
            }
        }
        if plus.contains(x, y) {
            return Some(Hit::Plus);
        }
        layout
            .tabs()
            .find(|(_, r)| r.contains(x, y))
            .map(|(i, rect)| {
                if i >= s.pinned && close_rect(rect, s.dpi).contains(x, y) {
                    Hit::Close(i)
                } else {
                    Hit::Tab(i)
                }
            })
    })
}

fn paint(hwnd: HWND) {
    let now = Instant::now();
    let painter = Painter::begin(hwnd);
    let hdc = painter.hdc();
    STRIP.with(|s| {
        let s = s.borrow();
        let Some(palette) = s.palette else {
            return;
        };
        let client = crate::win::client_rect(hwnd);
        fill(hdc, client, palette.surface);
        let layout = s.layout(client);
        let shift = s.plus_left(&layout, now) - layout.plus.left;
        let beside = |r: Rect| Rect::new(r.left + shift, r.top, r.right + shift, r.bottom);
        let plus = beside(layout.plus);
        let radius = scale(8, s.dpi);
        let mut line = None;
        for (i, target) in layout.tabs() {
            let rect = s.slide.tab(s.keys.get(i).copied(), target, now);
            let active = i == s.current;
            let heat = s.fades.value(Hit::Tab(i), now);
            let back = if active {
                palette.background
            } else {
                palette.surface.mix(palette.hover, heat)
            };
            if active || heat > 0.0 {
                round_top(hdc, rect, radius, back);
            } else if i + 1 != s.current && i + 1 < layout.first + layout.count {
                // 탭 사이 구분선 (활성 탭 옆은 생략).
                let x = rect.right - 1;
                fill(
                    hdc,
                    Rect::new(
                        x,
                        rect.top + scale(8, s.dpi),
                        x + 1,
                        rect.bottom - scale(8, s.dpi),
                    ),
                    palette.separator,
                );
            }
            if active {
                line = Some(s.line_center(rect, now));
            }
            if rect.width() < scale(2 * CLOSE_DIP, s.dpi) {
                // 자라나는 중인 새 탭: 글자 · 단추가 들어갈 만큼 넓어진 뒤에 그린다.
                continue;
            }
            let close = close_rect(rect, s.dpi);
            let title = s.titles.get(i).map_or("", String::as_str);
            draw_text(
                hdc,
                title,
                Rect::new(
                    rect.left + scale(12, s.dpi),
                    rect.top,
                    close.left - scale(4, s.dpi),
                    rect.bottom,
                ),
                if active {
                    palette.text
                } else {
                    palette.secondary_text
                },
                s.font.as_ref(),
            );
            if i < s.pinned {
                crate::win::text_with(
                    hdc,
                    "\u{E718}",
                    close,
                    palette.accent,
                    s.icons.as_ref(),
                    windows::Win32::Graphics::Gdi::DT_CENTER,
                );
            } else if active || heat > 0.0 {
                let over = s.fades.value(Hit::Close(i), now);
                if over > 0.0 {
                    round_top(
                        hdc,
                        Rect::new(close.left, close.top, close.right, close.bottom - radius),
                        scale(4, s.dpi),
                        back.mix(palette.pressed, over),
                    );
                }
                crate::win::text_with(
                    hdc,
                    &GLYPH_CLOSE.to_string(),
                    close,
                    if active {
                        palette.text
                    } else {
                        back.mix(palette.text, heat)
                    },
                    s.icons.as_ref(),
                    windows::Win32::Graphics::Gdi::DT_CENTER,
                );
            }
        }
        // 강조선은 옮겨 가는 동안 다른 탭 위를 지나므로 탭을 다 그린 뒤에.
        if let Some(mid) = line {
            let half = scale(22, s.dpi);
            fill(
                hdc,
                Rect::new(
                    mid - half,
                    client.bottom - scale(2, s.dpi),
                    mid + half,
                    client.bottom,
                ),
                palette.accent,
            );
        }
        if let Some(area) = layout.more.map(beside) {
            let heat = s.fades.value(Hit::More, now);
            if heat > 0.0 {
                fill(hdc, area, palette.surface.mix(palette.hover, heat));
            }
            crate::win::text_with(
                hdc,
                "\u{E70D}",
                area,
                palette.text,
                s.icons.as_ref(),
                windows::Win32::Graphics::Gdi::DT_CENTER,
            );
        }
        let heat = s.fades.value(Hit::Plus, now);
        if heat > 0.0 {
            round_top(
                hdc,
                Rect::new(plus.left, plus.top, plus.right, plus.bottom - radius),
                scale(4, s.dpi),
                palette.surface.mix(palette.hover, heat),
            );
        }
        crate::win::text_with(
            hdc,
            &GLYPH_PLUS.to_string(),
            plus,
            palette.text,
            s.icons.as_ref(),
            windows::Win32::Graphics::Gdi::DT_CENTER,
        );
        let zoomed = super::current().is_some_and(|i| super::caption::is_zoomed(i.hwnd.get()));
        let [min, max, exit] = caption_rects(client, s.dpi);
        let buttons = [
            (min, Hit::Minimize, GLYPH_MINIMIZE),
            (
                max,
                Hit::Maximize,
                if zoomed {
                    GLYPH_RESTORE
                } else {
                    GLYPH_MAXIMIZE
                },
            ),
            (exit, Hit::Exit, GLYPH_EXIT),
        ];
        for (rect, hit, glyph) in buttons {
            let heat = s.fades.value(hit, now);
            let (back, mut color) = if hit == Hit::Exit {
                let text = winder_core::theme::CAPTION_CLOSE_TEXT;
                (
                    winder_core::theme::CAPTION_CLOSE_HOVER,
                    palette.text.mix(text, heat),
                )
            } else {
                (palette.hover, palette.text)
            };
            if heat > 0.0 {
                fill(hdc, rect, palette.surface.mix(back, heat));
            } else {
                color = palette.text;
            }
            crate::win::text_with(
                hdc,
                &glyph.to_string(),
                rect,
                color,
                s.icons.as_ref(),
                windows::Win32::Graphics::Gdi::DT_CENTER,
            );
        }
    });
}

/// 탭 줄 위 판정: 탭 · 단추 위 = 띠가 받음, 빈 곳 · 위 가장자리 = 주 창으로 넘김 (끌기 · 크기 조절).
fn nc_hit_test(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let mut point = windows::Win32::Foundation::POINT {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    };
    // SAFETY: 우리 띠 기준 좌표로 바꾼다.
    let _ = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) };
    let parent = super::current().map(|i| i.hwnd.get());
    let on_edge = parent
        .is_some_and(|p| !super::caption::is_zoomed(p) && point.y < super::caption::frame_y(p));
    if !on_edge && hit_test(hwnd, point.x, point.y).is_some() {
        LRESULT(windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize)
    } else {
        // HTTRANSPARENT (-1): 같은 스레드의 아래 창 (주 창) 이 판정.
        LRESULT(-1)
    }
}

fn act(hit: Hit, middle: bool) {
    let Some(inner) = super::current() else {
        return;
    };
    let system = match hit {
        Hit::Minimize => Some(u::SC_MINIMIZE),
        Hit::Maximize if super::caption::is_zoomed(inner.hwnd.get()) => Some(u::SC_RESTORE),
        Hit::Maximize => Some(u::SC_MAXIMIZE),
        Hit::Exit => Some(u::SC_CLOSE),
        _ => None,
    };
    if let Some(command) = system {
        if !middle {
            // SAFETY: 우리 주 창에 창 명령 (최소화 · 최대화 · 복원 · 닫기) 을 보낸다.
            let _ = unsafe {
                u::PostMessageW(
                    Some(inner.hwnd.get()),
                    u::WM_SYSCOMMAND,
                    WPARAM(command as usize),
                    LPARAM(0),
                )
            };
        }
        return;
    }
    let command = match (hit, middle) {
        (Hit::Plus, false) => Command::NewTab,
        (Hit::Tab(i) | Hit::Close(i), true) | (Hit::Close(i), false) => Command::CloseTab(Some(i)),
        (Hit::Tab(i), false) => Command::SelectTab(i),
        (Hit::More, false) => {
            let entries: Vec<_> = {
                let state = inner.state.borrow();
                state
                    .tab_titles()
                    .iter()
                    .enumerate()
                    .map(|(i, name)| {
                        super::menu_item(
                            i as u16 + 1,
                            format!("{}   {}", i + 1, name.replace('&', "&&")),
                            state.tab_index() == i,
                        )
                    })
                    .collect()
            };
            let mut point = windows::Win32::Foundation::POINT::default();
            // SAFETY: 현재 화면 좌표를 지역 변수에 받는다.
            let _ = unsafe { u::GetCursorPos(&mut point) };
            let Some(id) = super::popup_at(&inner, point.x, point.y, &entries) else {
                return;
            };
            Command::SelectTab(usize::from(id) - 1)
        }
        (Hit::Plus | Hit::More, true) => return,
        (Hit::Minimize | Hit::Maximize | Hit::Exit, _) => return,
    };
    dispatch(&inner, command);
}

/// 창 프로시저.
pub(crate) unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        u::WM_TIMER if wparam.0 == TIMER_MOTION => {
            let done = STRIP.with(|s| {
                let mut s = s.borrow_mut();
                let now = Instant::now();
                let sliding = s.slide.progress(now) < 1.0;
                if !sliding {
                    s.slide = Slide::default();
                }
                !s.fades.tick(now) && !sliding
            });
            // SAFETY: 이 창에서만 설치한 타이머와 다시 그리기.
            unsafe {
                if done {
                    let _ = u::KillTimer(Some(hwnd), TIMER_MOTION);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        u::WM_NCHITTEST => nc_hit_test(hwnd, lparam),
        u::WM_RBUTTONUP => {
            if let Some(Hit::Tab(i) | Hit::Close(i)) = hit_test(hwnd, x, y)
                && let Some(inner) = super::current()
            {
                let pinned = i < inner.state.borrow().tabs.pinned;
                let mut entries = vec![
                    super::menu_item(
                        1,
                        if pinned {
                            text(StrKey::UnpinTab)
                        } else {
                            text(StrKey::PinTab)
                        },
                        false,
                    ),
                    super::menu_item(2, text(StrKey::DuplicateTab), false),
                    super::menu_item(3, text(StrKey::ActionReopenTab), false),
                ];
                if !pinned {
                    entries.push(super::menu_item(4, text(StrKey::ActionCloseTab), false));
                }
                let mut pt = windows::Win32::Foundation::POINT { x, y };
                // SAFETY: 지역 좌표를 화면 좌표로 변환한다.
                let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt) };
                let cmd = match super::popup_at(&inner, pt.x, pt.y, &entries) {
                    Some(1) => Command::TogglePin(i),
                    Some(2) => Command::DuplicateTab(i),
                    Some(3) => Command::ReopenTab,
                    Some(4) => Command::CloseTab(Some(i)),
                    _ => return LRESULT(0),
                };
                dispatch(&inner, cmd);
            }
            LRESULT(0)
        }
        u::WM_LBUTTONDOWN => {
            if let Some(Hit::Tab(i)) = hit_test(hwnd, x, y) {
                STRIP.with(|s| s.borrow_mut().drag = Some(i));
                // SAFETY: 우리 탭 줄에서 시작한 끌기.
                unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd) };
            }
            LRESULT(0)
        }
        u::WM_CAPTURECHANGED => {
            STRIP.with(|s| s.borrow_mut().drag = None);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let hit = hit_test(hwnd, x, y);
            let (changed, track) = STRIP.with(|s| {
                let mut s = s.borrow_mut();
                let changed = s.hover != hit;
                s.hover = hit;
                let track = !s.tracking;
                s.tracking = true;
                (changed, track)
            });
            if track {
                let mut event = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: 크기를 채운 지역 구조체, 우리 창.
                let _ = unsafe { TrackMouseEvent(&mut event) };
            }
            if changed {
                hover_changed(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STRIP.with(|s| {
                let mut s = s.borrow_mut();
                s.hover = None;
                s.tracking = false;
            });
            hover_changed(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            if msg == WM_LBUTTONUP
                && let Some(i) = STRIP.with(|s| s.borrow_mut().drag.take())
            {
                // SAFETY: 끌기를 시작한 창의 캡처 해제.
                let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture() };
                if let Some(Hit::Tab(j) | Hit::Close(j)) = hit_test(hwnd, x, y)
                    && let Some(inner) = super::current()
                {
                    dispatch(
                        &inner,
                        if i == j {
                            Command::SelectTab(i)
                        } else {
                            Command::MoveTab(i, j)
                        },
                    );
                }
                return LRESULT(0);
            }
            if let Some(hit) = hit_test(hwnd, x, y) {
                act(hit, msg == WM_MBUTTONUP);
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 닫기 · 새 탭 · 전환 뒤 첫 그림은 직전 모습에서 이어지고, 끝나면 배치와 같다.
    #[test]
    fn the_strip_slides_from_what_was_visible_to_the_layout() {
        let client = Rect::new(0, 0, 1600, 40);
        let now = Instant::now();
        let end = now + motion::MOVE;
        let mut s = Strip {
            dpi: 96,
            keys: [1, 2, 3].map(TabKey).to_vec(),
            titles: vec![String::new(); 3],
            ..Strip::default()
        };
        let before: Vec<Rect> = s.layout(client).tabs().map(|(_, r)| r).collect();
        // 첫 탭을 닫고 새 탭을 끝에 연다.
        s.slide = s.snapshot(client, now);
        s.keys = [2, 3, 4].map(TabKey).to_vec();
        let target: Vec<Rect> = s.layout(client).tabs().map(|(_, r)| r).collect();
        let at = |i: usize, t| s.slide.tab(Some(s.keys[i]), target[i], t);
        assert_eq!(at(0, now), before[1]);
        assert_eq!(at(1, now), before[2]);
        assert_eq!(at(2, now).width(), 0, "새 탭은 자라난다");
        for (i, rect) in target.iter().enumerate() {
            assert_eq!(at(i, end), *rect);
        }
        assert_eq!(
            s.line_center(target[0], end),
            (target[0].left + target[0].right) / 2
        );
    }

    #[test]
    fn tabs_never_cover_caption_and_active_is_visible() {
        for dpi in [96, 120, 144, 192] {
            for width in [400, 640, 800, 1024, 1600, 2560] {
                let client = Rect::new(0, 0, scale(width, dpi), scale(HEIGHT_DIP, dpi));
                for len in 1..=winder_core::state::TAB_LIMIT {
                    for current in 0..len {
                        let l = TabLayout::new(client, dpi, len, current);
                        assert!(l.tabs().any(|(i, r)| i == current && r.width() > 0));
                        assert_eq!(l.more.is_some(), l.count < len);
                        assert!(
                            l.more.unwrap_or(l.plus).right <= caption_rects(client, dpi)[0].left
                        );
                        assert!(l.tabs().all(|(_, r)| r.right <= l.plus.left));
                    }
                }
            }
        }
    }
}
