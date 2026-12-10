//! 명령 모음 (U1 툴바를 그 자리에서 확장, frontend-components 1 · 2절, 계획 Step N19 · O13): [새 폴더] [잘라내기]
//! [복사] [붙여넣기] [이름 바꾸기] [삭제] [속성] (U3, Windows 11 탐색기 순서, BR-O-41) + [보기] [정렬] [그룹] [표시]
//! + debug 전용 [검증 메뉴].
//!
//! 단추는 Windows 표준 단추 (Tab 이동 · Space · Enter 로 누름, NFR 5절 키보드 조작), 글자 = 문자열 표. 툴바
//! 바탕 · 구분선만 앱이 팔레트 색으로 그린다 (BR-F-63). 보기 · 정렬 · 그룹 · 표시는 단추 아래 메뉴 (현재 값
//! 표시, BR-N-23) → `SetViewMode` · `SetSort` · `SetGroup` · `ToggleDisplayOption` (활성 pane 대상, 메뉴는
//! `win::app`). 검증 = `RunVerification(TvId)`.
//!
//! 파일 조작 단추 (U3, BR-O-41 · 42, NFR-15): 자체 그리기 (`BS_OWNERDRAW`) 로 아이콘 글꼴 글자만 그린다 (이동
//! 버튼과 같은 방식). 접근성 이름 = 단추 글자 (`StrKey::Op*`), 도움말 = 도구 설명 (`StrKey::Op*Tip`, 단축키
//! 포함). 활성 상태는 `win::app::ops` 가 `command_states` 로 정해 [`Toolbar::set_file_states`] 로 넘긴다. 누름 →
//! `on_toolbar_command` → `ops::on_command_button`. 배치 = [`crate::layout::command_bar_layout`] (좁은 창에서
//! 줄이고 넘치면 뒤에서부터 감춤).

use std::cell::RefCell;
use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CreateFontIndirectW, DEFAULT_CHARSET, DT_CENTER, DrawFocusRect, HDC,
    LOGFONTW,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, ODS_DISABLED,
    ODS_FOCUS, ODS_SELECTED, ODT_BUTTON, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTS_ALWAYSTIP,
    TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BS_OWNERDRAW, BS_PUSHBUTTON, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_COMMAND, WM_CTLCOLORBTN, WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::PWSTR;

use super::app::{self, Inner};
use super::{
    GdiFont, Painter, client_rect, create_window, default_proc, fill, guarded, place, rect_to_win,
    set_visible, text_with as draw_text,
};
use crate::geometry::{Rect, scale};
use crate::ids::{
    CLASS_TOOLBAR, IDC_TOOLBAR_COPY, IDC_TOOLBAR_CUT, IDC_TOOLBAR_DELETE, IDC_TOOLBAR_FILE_OPS,
    IDC_TOOLBAR_GROUP, IDC_TOOLBAR_HOST, IDC_TOOLBAR_LAYOUT, IDC_TOOLBAR_NEW_FOLDER,
    IDC_TOOLBAR_PASTE, IDC_TOOLBAR_PROPERTIES, IDC_TOOLBAR_RENAME, IDC_TOOLBAR_SETTINGS,
    IDC_TOOLBAR_SHOW, IDC_TOOLBAR_SORT, IDC_TOOLBAR_VERIFY, IDC_TOOLBAR_VIEW,
};
use crate::layout::{FILE_BUTTON_COUNT, command_bar_layout};
use winder_core::error::AppResult;
use winder_core::fileop::CommandStates;
use winder_core::strings::{StrKey, text};

/// debug 단추 너비 (DIP).
/// U6 [설정] 단추 너비 (DIP).
const SETTINGS_BUTTON_WIDTH_DIP: i32 = 56;
const VERIFY_BUTTON_WIDTH_DIP: i32 = 72;
/// 파일 조작 단추 아이콘 글꼴 크기 (DIP).
const GLYPH_DIP: i32 = 16;
/// 아이콘 글꼴 (Windows 11 기본 포함, 이동 버튼과 같음).
const ICON_FONT: &str = "Segoe Fluent Icons";

/// 파일 조작 단추 1개 (Windows 11 탐색기 순서 = `IDC_TOOLBAR_FILE_OPS` 순서, BR-O-41).
struct FileButtonSpec {
    id: u16,
    /// 단추 글자 = 접근성 이름 (화면에는 아이콘만).
    label: StrKey,
    /// 도구 설명 (단축키 포함).
    tip: StrKey,
    /// 아이콘 글꼴 글자 (Segoe Fluent Icons 코드 포인트).
    glyph: char,
}

const FILE_BUTTONS: [FileButtonSpec; FILE_BUTTON_COUNT] = [
    FileButtonSpec {
        id: IDC_TOOLBAR_NEW_FOLDER,
        label: StrKey::OpNewFolder,
        tip: StrKey::OpNewFolderTip,
        glyph: '\u{E8F4}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_CUT,
        label: StrKey::OpCut,
        tip: StrKey::OpCutTip,
        glyph: '\u{E8C6}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_COPY,
        label: StrKey::OpCopy,
        tip: StrKey::OpCopyTip,
        glyph: '\u{E8C8}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_PASTE,
        label: StrKey::OpPaste,
        tip: StrKey::OpPasteTip,
        glyph: '\u{E77F}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_RENAME,
        label: StrKey::OpRename,
        tip: StrKey::OpRenameTip,
        glyph: '\u{E8AC}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_DELETE,
        label: StrKey::OpDelete,
        tip: StrKey::OpDeleteTip,
        glyph: '\u{E74D}',
    },
    FileButtonSpec {
        id: IDC_TOOLBAR_PROPERTIES,
        label: StrKey::OpProperties,
        tip: StrKey::OpPropertiesTip,
        glyph: '\u{E946}',
    },
];

// 표 순서 = ID 순서 (`IDC_TOOLBAR_FILE_OPS`, 자동화 · 배치 순서가 같아야 함).
const _: () = {
    let mut i = 0;
    while i < FILE_BUTTON_COUNT {
        assert!(FILE_BUTTONS[i].id == IDC_TOOLBAR_FILE_OPS[i]);
        i += 1;
    }
};

thread_local! {
    /// 파일 조작 단추 아이콘 글꼴 (DPI 별, 처음 그릴 때 만듦, UI 스레드 전용).
    static ICON: RefCell<Option<(u32, GdiFont)>> = const { RefCell::new(None) };
}

/// 툴바 창 · 단추.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Toolbar {
    /// 툴바 창.
    pub(crate) host: HWND,
    /// 파일 조작 단추 7개 (U3, `IDC_TOOLBAR_FILE_OPS` 순서).
    pub(crate) file: [HWND; FILE_BUTTON_COUNT],
    /// 보기 메뉴 단추.
    pub(crate) view: HWND,
    /// 정렬 메뉴 단추.
    pub(crate) sort: HWND,
    /// 그룹 메뉴 단추.
    pub(crate) group: HWND,
    /// 표시 메뉴 단추.
    pub(crate) show: HWND,
    /// 레이아웃 메뉴 단추 (U5, BR-S-19).
    pub(crate) layout: HWND,
    /// 설정 단추 (U6, frontend-components 4절).
    pub(crate) settings: HWND,
    /// 검증 메뉴 단추 (debug 전용, release 는 무효 핸들).
    pub(crate) verify: HWND,
}

impl Toolbar {
    pub(crate) fn create(parent: HWND) -> AppResult<Self> {
        let host = create_window(
            CLASS_TOOLBAR,
            "",
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            WINDOW_EX_STYLE::default(),
            Some(parent),
            IDC_TOOLBAR_HOST,
        )?;
        let push = |label: StrKey, id: u16| {
            create_window(
                "Button",
                text(label),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                WINDOW_EX_STYLE::default(),
                Some(host),
                id,
            )
        };
        let mut file = [HWND::default(); FILE_BUTTON_COUNT];
        for (slot, spec) in file.iter_mut().zip(&FILE_BUTTONS) {
            *slot = create_window(
                "Button",
                text(spec.label),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                WINDOW_EX_STYLE::default(),
                Some(host),
                spec.id,
            )?;
        }
        // 도구 설명 창은 툴바 창이 소유해 주 창과 함께 없어진다 (보관할 필요 없음).
        create_tips(host, &file);
        let view = push(StrKey::CommandView, IDC_TOOLBAR_VIEW)?;
        let sort = push(StrKey::CommandSort, IDC_TOOLBAR_SORT)?;
        let group = push(StrKey::CommandGroup, IDC_TOOLBAR_GROUP)?;
        let show = push(StrKey::CommandShow, IDC_TOOLBAR_SHOW)?;
        let layout = push(StrKey::LayoutMenu, IDC_TOOLBAR_LAYOUT)?;
        let settings = push(StrKey::Settings, IDC_TOOLBAR_SETTINGS)?;
        // 검증 메뉴는 debug 빌드에만 (frontend-components 1절).
        let verify = if cfg!(debug_assertions) {
            push(StrKey::CommandVerify, IDC_TOOLBAR_VERIFY)?
        } else {
            HWND::default()
        };
        Ok(Self {
            host,
            file,
            view,
            sort,
            group,
            show,
            layout,
            settings,
            verify,
        })
    }

    /// 배치 (주 창 클라이언트 좌표). 단추 배치 = [`command_bar_layout`] (툴바 창 좌표), 자리가 없는 단추는 감춤.
    pub(crate) fn layout(&self, rect: Rect, dpi: u32) {
        place(self.host, rect);
        let local = Rect::new(0, 0, rect.width(), rect.height());
        let extras: Vec<(HWND, i32)> = [
            (self.settings, SETTINGS_BUTTON_WIDTH_DIP),
            (self.verify, VERIFY_BUTTON_WIDTH_DIP),
        ]
        .into_iter()
        .filter(|(button, _)| !button.is_invalid())
        .collect();
        let widths: Vec<i32> = extras.iter().map(|(_, width)| *width).collect();
        let computed = command_bar_layout(local, dpi, &widths);
        let menus = [self.view, self.sort, self.group, self.show, self.layout];
        let placed = self
            .file
            .iter()
            .zip(computed.file)
            .chain(menus.iter().zip(computed.menus))
            .chain(extras.iter().map(|(button, _)| button).zip(computed.extras));
        for (button, slot) in placed {
            match slot {
                Some(slot) => {
                    place(*button, slot);
                    set_visible(*button, true);
                }
                None => set_visible(*button, false),
            }
        }
    }

    /// 파일 조작 단추 활성 상태 (BR-O-42, `ops::render` 가 바뀔 때만 부름).
    pub(crate) fn set_file_states(&self, states: &CommandStates) {
        let enabled = [
            states.new_folder,
            states.cut,
            states.copy,
            states.paste,
            states.rename,
            states.delete,
            states.properties,
        ];
        for (button, enabled) in self.file.iter().zip(enabled) {
            // SAFETY: 우리 단추 창 (활성 상태만 바꿈, 자체 그리기 단추라 다시 그려짐).
            let _ = unsafe { EnableWindow(*button, enabled) };
        }
    }

    /// [그룹] 메뉴 단추 활성 상태 (U4 BR-C-16: 칼럼뷰 중 비활성, `app/preview_ui.rs` `render` 가 바뀔 때만 부름).
    pub(crate) fn set_group_enabled(&self, enabled: bool) {
        // SAFETY: 우리 단추 창 (활성 상태만 바꿈).
        let _ = unsafe { EnableWindow(self.group, enabled) };
    }

    /// 단추 글꼴.
    pub(crate) fn set_font(&self, font: &GdiFont) {
        for button in self.buttons() {
            // SAFETY: 우리 단추 창, 살아 있는 글꼴 핸들 (단추보다 오래 보관), 다시 그림.
            unsafe { SendMessageW(button, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
        }
    }

    /// 단추들 (Tab 순서 = 화면 순서: 파일 조작 → 메뉴 → debug).
    pub(crate) fn buttons(&self) -> Vec<HWND> {
        self.file
            .iter()
            .copied()
            .chain([
                self.view,
                self.sort,
                self.group,
                self.show,
                self.layout,
                self.settings,
                self.verify,
            ])
            .filter(|b| !b.is_invalid())
            .collect()
    }
}

/// 파일 조작 단추 ID 이면 그 아이콘 글자.
fn glyph(id: u32) -> Option<char> {
    FILE_BUTTONS
        .iter()
        .find(|spec| u32::from(spec.id) == id)
        .map(|spec| spec.glyph)
}

/// 파일 조작 단추 도구 설명 (도움말, 단축키 포함). 실패 = 도움말 없이 계속 (Debug 로그). 비활성 단추는 마우스
/// 메시지를 받지 않아 도움말이 뜨지 않는다 (Windows 단추 동작).
fn create_tips(host: HWND, buttons: &[HWND; FILE_BUTTON_COUNT]) {
    let init = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_WIN95_CLASSES,
    };
    // SAFETY: 지역 구조체 (크기 채움). 도구 설명 창 클래스 등록 (이미 등록됐으면 그대로).
    let _ = unsafe { InitCommonControlsEx(&init) };
    let tips = match create_window(
        "tooltips_class32",
        "",
        WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
        WS_EX_TOPMOST,
        Some(host),
        0,
    ) {
        Ok(tips) => tips,
        Err(error) => {
            winder_shell::log_debug!("명령 모음 도구 설명을 만들지 못했습니다: {error}");
            return;
        }
    };
    for (button, spec) in buttons.iter().zip(&FILE_BUTTONS) {
        let mut wide: Vec<u16> = text(spec.tip).encode_utf16().chain([0]).collect();
        let info = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: host,
            uId: button.0 as usize,
            lpszText: PWSTR(wide.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: 우리 도구 설명 창, 지역 구조체 · 문자열 (도구 설명이 호출 안에서 복사함).
        unsafe {
            SendMessageW(
                tips,
                TTM_ADDTOOLW,
                None,
                Some(LPARAM(&info as *const TTTOOLINFOW as isize)),
            )
        };
    }
}

/// 아이콘 글꼴 (`Segoe Fluent Icons`, `dpi` 크기).
fn icon_font(dpi: u32) -> Option<GdiFont> {
    let mut logfont = LOGFONTW {
        lfHeight: -scale(GLYPH_DIP, dpi),
        lfCharSet: DEFAULT_CHARSET,
        lfQuality: CLEARTYPE_QUALITY,
        ..Default::default()
    };
    for (slot, unit) in logfont.lfFaceName.iter_mut().zip(ICON_FONT.encode_utf16()) {
        *slot = unit;
    }
    // SAFETY: 위에서 채운 LOGFONTW (이름은 NUL 로 끝남: 32칸 중 앞부분만 채움), 결과는 GdiFont 가 지운다.
    let font = unsafe { CreateFontIndirectW(&logfont) };
    (!font.is_invalid()).then_some(GdiFont(font))
}

/// 아이콘 글꼴로 `f` 를 부른다 (DPI 가 바뀌면 다시 만듦, 만들지 못하면 `None`).
fn with_icon_font<R>(dpi: u32, f: impl FnOnce(Option<&GdiFont>) -> R) -> R {
    ICON.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|(d, _)| *d != dpi) {
            *slot = icon_font(dpi).map(|font| (dpi, font));
        }
        f(slot.as_ref().map(|(_, font)| font))
    })
}

/// 파일 조작 단추 그리기 (`WM_DRAWITEM`): 바탕 · 아이콘 글자 = 팔레트 색, 키보드 포커스 표시.
fn draw_file_button(inner: &Inner, item: &DRAWITEMSTRUCT) {
    if item.CtlType != ODT_BUTTON {
        return;
    }
    let Some(glyph) = glyph(item.CtlID) else {
        return;
    };
    let palette = inner.palette();
    let rc = item.rcItem;
    let rect = Rect::new(rc.left, rc.top, rc.right, rc.bottom);
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    let disabled = item.itemState.0 & ODS_DISABLED.0 != 0;
    fill(
        item.hDC,
        rect,
        if pressed {
            palette.selection
        } else {
            palette.background
        },
    );
    let color = if disabled {
        palette.secondary_text
    } else if pressed {
        palette.selection_text
    } else {
        palette.text
    };
    let dpi = inner.dpi();
    with_icon_font(dpi, |font| {
        draw_text(item.hDC, &glyph.to_string(), rect, color, font, DT_CENTER);
    });
    if item.itemState.0 & ODS_FOCUS.0 != 0 {
        let inset = scale(3, dpi);
        let focus = rect_to_win(Rect::new(
            rect.left + inset,
            rect.top + inset,
            rect.right - inset,
            rect.bottom - inset,
        ));
        // SAFETY: 그리는 중인 단추 DC 에 키보드 포커스 표시 (시스템 표시 방식).
        let _ = unsafe { DrawFocusRect(item.hDC, &focus) };
    }
}

/// 툴바 창 프로시저.
pub(crate) extern "system" fn toolbar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("툴바", hwnd, msg, wparam, lparam, || {
        let Some(inner) = app::current() else {
            return default_proc(hwnd, msg, wparam, lparam);
        };
        handle(&inner, hwnd, msg, wparam, lparam)
    })
}

fn handle(inner: &Inner, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let palette = inner.palette();
            fill(
                HDC(wparam.0 as *mut _),
                client_rect(hwnd),
                palette.background,
            );
            LRESULT(1)
        }
        WM_PAINT => {
            let painter = Painter::begin(hwnd);
            let client = client_rect(hwnd);
            let line = scale(1, inner.dpi()).max(1);
            fill(
                painter.hdc(),
                Rect::new(
                    client.left,
                    client.bottom - line,
                    client.right,
                    client.bottom,
                ),
                inner.palette().separator,
            );
            LRESULT(0)
        }
        WM_CTLCOLORBTN => LRESULT(inner.background_brush().0 as isize),
        WM_DRAWITEM => {
            // SAFETY: WM_DRAWITEM 의 lparam 은 호출 동안 유효한 DRAWITEMSTRUCT 포인터.
            let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            draw_file_button(inner, item);
            LRESULT(1)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == BN_CLICKED {
                app::on_toolbar_command(inner, id, HWND(lparam.0 as *mut _));
            }
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    }
}
