//! 설정 창 (U6 C-31 SettingsDialog → U10 settings-v2, FR-40 ~ 43, 이슈 #6).
//!
//! - 왼쪽 = 검색 상자 + 범주 목록 (일반 · 보기 · 탐색 창 · 단축키 · 실행 단축키 · 정보), 오른쪽 = 범주 제목 +
//!   그 범주 컨트롤. 창 크기 조절 가능, 마지막 범주 기억 (`[general] settings_page`)
//! - 즉시 적용 (FR-43): 값을 바꿀 때마다 지금 설정 (주 창 상태) 사본에 그 항목만 바꿔 `SettingsSaved`.
//!   사본을 따로 들고 있지 않아 창 밖에서 바뀐 값 (마지막 레이아웃 · 사이드바 너비 등) 을 덮어쓰지 않는다
//! - 키 잡기 (FR-41): 키 상자 · 조합 상자에 초점이 있을 때 누른 키를 주 메시지 루프의 [`pre_translate`]
//!   가 먼저 받아 그대로 조합으로 만든다 (Esc = 취소, Backspace = 지움, Windows 키 조합은 거절)
//! - 겹치는 키는 안내 줄에 경고 + [바꾸기] 로 확정 (확인창 없음)
//! - 주 창이 소유하는 창 + 주 창 입력 막음 (`EnableWindow(false)`), 모달 루프 없음

use std::cell::RefCell;

use winder_core::error::AppResult;
use winder_core::hotkey::HotkeyCombo;
use winder_core::keymap::{KeyAction, KeyChord, KeyCode};
use winder_core::settings::{
    GeneralSetting, LaunchSetting, RestorePolicy, Settings, StartKind, StartSetting, action_label,
    action_name, chord_text, conflicts_with, context_label, key_rows, set_override,
};
use winder_core::sidebar::{self, SidebarSetting};
use winder_core::state::Command;
use winder_core::strings::{StrKey, text, text_with};
use winder_core::theme::ThemeMode;
use winder_core::view::{ICON_EXTRA_LARGE, ICON_LARGE, ICON_MEDIUM, ICON_SMALL, ViewMode};
use winder_shell::boundary::ShellResultExt as _;
use winder_shell::{log_warn, system};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_WINDOW, FillRect, GetSysColorBrush, HDC, SetBkMode, TRANSPARENT,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LIST_VIEW_ITEM_STATE_FLAGS,
    LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW,
    LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVNI_SELECTED,
    LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, SetFocus, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON,
    BS_PUSHBUTTON, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL,
    GetClientRect, GetWindowRect, HMENU, IDCANCEL, IsDialogMessageW, MINMAXINFO, MSG, SW_HIDE,
    SW_SHOW, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_SETFONT, WM_SIZE, WM_SYSKEYDOWN, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_GROUP, WS_MAXIMIZEBOX, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{HSTRING, PWSTR};

use super::app::{self, Inner};
use super::{
    GdiFont, create_window, default_proc, get_text, guarded, instance, register_class, set_text,
};
use crate::geometry::scale;
use crate::keys::{Modifiers, chord};

/// 창 클래스.
const CLASS: &str = "Winder.SettingsDialog";

// 목록 · 콤보 · 편집 상자 메시지 · 알림 (winuser.h).
const LB_ADDSTRING: u32 = 0x0180;
const LB_RESETCONTENT: u32 = 0x0184;
const LB_SETCURSEL: u32 = 0x0186;
const LB_GETCURSEL: u32 = 0x0188;
const LB_GETCOUNT: u32 = 0x018B;
const LB_GETITEMDATA: u32 = 0x0199;
const LB_SETITEMDATA: u32 = 0x019A;
const LB_SETITEMHEIGHT: u32 = 0x01A0;
const LBS_NOTIFY: u32 = 0x0001;
const LBN_SELCHANGE: u32 = 1;
const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBN_SELCHANGE: u32 = 1;
const EM_SETCUEBANNER: u32 = 0x1501;
const EN_CHANGE: u32 = 0x0300;
const EN_KILLFOCUS: u32 = 0x0200;
const ES_NUMBER: u32 = 0x2000;
const ES_READONLY: u32 = 0x0800;
const BN_CLICKED: u32 = 0;

// 컨트롤 ID.
const ID_SEARCH: u16 = 100;
const ID_PAGES: u16 = 101;
const ID_TITLE: u16 = 102;
const ID_HINT: u16 = 103;
const ID_RESET: u16 = 104;
const ID_START_LABEL: u16 = 110;
const ID_RADIO_FIRST: u16 = 111; // 111 ~ 114 = StartKind 순서
const ID_FOLDER: u16 = 115;
const ID_BROWSE: u16 = 116;
const ID_RESTORE_LABEL: u16 = 117;
const ID_RESTORE: u16 = 118;
const ID_REMEMBER: u16 = 120;
const ID_AUTO_UPDATE: u16 = 119;
const ID_WIN_E: u16 = 125;
const ID_VIEW_LABEL: u16 = 121;
const ID_VIEW: u16 = 122;
const ID_THEME_LABEL: u16 = 123;
const ID_THEME: u16 = 124;
const ID_FOLLOW: u16 = 130;
const ID_EXPAND: u16 = 139;
const ID_HIDDEN: u16 = 131;
const ID_WIDTH_LABEL: u16 = 132;
const ID_WIDTH: u16 = 133;
const ID_PINS_LABEL: u16 = 134;
const ID_PINS: u16 = 135;
const ID_PIN_UP: u16 = 136;
const ID_PIN_DOWN: u16 = 137;
const ID_PIN_REMOVE: u16 = 138;
const ID_KEY_LABEL: u16 = 140;
const ID_KEY_CAPTURE: u16 = 141;
const ID_REPLACE: u16 = 142;
const ID_DEFAULT: u16 = 143;
const ID_ALL_DEFAULT: u16 = 144;
const ID_KEYS: u16 = 145;
const ID_LAUNCH: u16 = 150;
const ID_COMBO_LABEL: u16 = 151;
const ID_COMBO: u16 = 152;
const ID_LAUNCH_STATUS: u16 = 153;
const ID_VERSION: u16 = 160;
const ID_LICENSE: u16 = 161;
const ID_OPEN_SETTINGS: u16 = 162;
const ID_OPEN_LOGS: u16 = 163;

/// 범주 (FR-40, 순서 = 목록 순서).
const PAGES: [(StrKey, &str); 6] = [
    (StrKey::SettingsPageGeneral, "general"),
    (StrKey::SettingsPageView, "view"),
    (StrKey::SettingsPageSidebar, "sidebar"),
    (StrKey::SettingsPageKeys, "keys"),
    (StrKey::SettingsPageLaunch, "launch"),
    (StrKey::SettingsPageAbout, "about"),
];
const PAGE_KEYS: usize = 3;
const PAGE_LAUNCH: usize = 4;
const PAGE_ABOUT: usize = 5;

const KINDS: [StartKind; 4] = [
    StartKind::ThisPc,
    StartKind::Profile,
    StartKind::Desktop,
    StartKind::Folder,
];
const THEMES: [(ThemeMode, StrKey); 3] = [
    (ThemeMode::System, StrKey::ThemeSystem),
    (ThemeMode::Light, StrKey::ThemeLight),
    (ThemeMode::Dark, StrKey::ThemeDark),
];

const POLICIES: [(RestorePolicy, StrKey); 3] = [
    (RestorePolicy::Ask, StrKey::RestorePolicyAsk),
    (RestorePolicy::Always, StrKey::RestorePolicyAlways),
    (RestorePolicy::Never, StrKey::RestorePolicyNever),
];
const VIEWS: [(ViewMode, StrKey); 9] = [
    (
        ViewMode::Icons {
            size_px: ICON_EXTRA_LARGE,
        },
        StrKey::ViewExtraLargeIcons,
    ),
    (
        ViewMode::Icons {
            size_px: ICON_LARGE,
        },
        StrKey::ViewLargeIcons,
    ),
    (
        ViewMode::Icons {
            size_px: ICON_MEDIUM,
        },
        StrKey::ViewMediumIcons,
    ),
    (
        ViewMode::Icons {
            size_px: ICON_SMALL,
        },
        StrKey::ViewSmallIcons,
    ),
    (ViewMode::List, StrKey::ViewList),
    (ViewMode::Details, StrKey::ViewDetails),
    (ViewMode::Tiles, StrKey::ViewTiles),
    (ViewMode::Content, StrKey::ViewContent),
    (ViewMode::Column, StrKey::ViewColumn),
];

/// 배치 (DIP): 왼쪽 열 너비 · 오른쪽 시작 · 여백 · 기본 · 최소 크기.
const LEFT_W: i32 = 200;
const RIGHT_X: i32 = LEFT_W + 24;
const MARGIN: i32 = 16;
const WIDTH_DIP: i32 = 780;
const HEIGHT_DIP: i32 = 560;
const MIN_W_DIP: i32 = 700;
const MIN_H_DIP: i32 = 440;

/// 컨트롤 1개 배치 규칙. `page = None` = 늘 보임. `right` = `x` 가 [`RIGHT_X`] 기준.
/// `grow_w` · `grow_h` = 창 크기에 맞춰 오른쪽 · 아래 여백까지 늘림.
#[derive(Clone, Copy)]
struct Place {
    id: u16,
    page: Option<usize>,
    right: bool,
    rect: (i32, i32, i32, i32),
    grow_w: bool,
    grow_h: bool,
}

/// 겹침 확인 대기 (FR-41): 이 동작 · 순번에 이 키를 주면 다른 동작들에서 뺀다.
struct Pending {
    action: KeyAction,
    slot: u8,
    chord: KeyChord,
    others: Vec<(KeyAction, u8)>,
}

struct Dialog {
    hwnd: HWND,
    owner: HWND,
    dpi: u32,
    page: usize,
    places: Vec<Place>,
    /// 범주마다 검색 대상 글자 (제목 · 컨트롤 이름표 · 단축키 동작 이름, 소문자).
    keywords: Vec<String>,
    /// 단축키 목록 행 (동작, 순번).
    rows: Vec<(KeyAction, u8)>,
    pending: Option<Pending>,
    _font: Option<GdiFont>,
    _title_font: Option<GdiFont>,
    /// U16: 주 창과 같은 색 (다크 · 라이트 · 고대비).
    colors: Colors,
}

/// U16 설정 창 색 (붓은 창이 끝까지 보관).
struct Colors {
    palette: winder_core::theme::Palette,
    /// 왼쪽 범주 열 바탕.
    left: crate::win::SolidBrush,
    /// 오른쪽 바탕.
    right: crate::win::SolidBrush,
    /// 입력 상자 · 목록 바탕.
    field: crate::win::SolidBrush,
}

impl Colors {
    fn new(palette: winder_core::theme::Palette) -> Self {
        Self {
            palette,
            left: crate::win::SolidBrush::new(palette.surface),
            right: crate::win::SolidBrush::new(palette.background),
            field: crate::win::SolidBrush::new(palette.surface),
        }
    }
}

thread_local! {
    static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) };
}

/// 설정 창 열기 (이미 열려 있으면 앞으로).
pub(crate) fn show(inner: &Inner) {
    let open = DIALOG.with(|d| d.borrow().as_ref().map(|d| d.hwnd));
    if let Some(hwnd) = open {
        // SAFETY: 우리 설정 창.
        let _ = unsafe { SetForegroundWindow(hwnd) };
        return;
    }
    if let Err(error) = create(inner.hwnd.get(), inner.dpi(), &inner.theme_info()) {
        log_warn!("설정 창을 열지 못했습니다: {error}");
    }
}

/// 주 메시지 루프: 키 잡기 (키 상자 · 조합 상자) 와 대화 키 (Tab · Enter · Esc). 처리했으면 `true`.
pub(crate) fn pre_translate(msg: &MSG) -> bool {
    let Some(hwnd) = DIALOG.with(|d| d.borrow().as_ref().map(|d| d.hwnd)) else {
        return false;
    };
    if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
        && (msg.hwnd == item(hwnd, ID_KEY_CAPTURE) || msg.hwnd == item(hwnd, ID_COMBO))
        && capture_key(hwnd, msg.hwnd, msg.wParam.0 as u16)
    {
        return true;
    }
    // SAFETY: 살아 있는 우리 설정 창, 지역 메시지.
    unsafe { IsDialogMessageW(hwnd, msg) }.as_bool()
}

/// 지금 설정 (주 창 상태) 사본.
fn current() -> Option<Settings> {
    app::current().map(|inner| inner.state.borrow().settings.clone())
}

/// 즉시 적용 (FR-43): 지금 설정에 바꿀 항목만 반영해 저장.
fn apply(change: impl FnOnce(&mut Settings)) {
    let Some(inner) = app::current() else {
        return;
    };
    let mut settings = inner.state.borrow().settings.clone();
    let before = settings.clone();
    change(&mut settings);
    if settings != before {
        app::dispatch(&inner, Command::SettingsSaved(Box::new(settings)));
    }
}

fn create(owner: HWND, dpi: u32, info: &winder_core::theme::ThemeInfo) -> AppResult<()> {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    // SAFETY: 크기를 채운 지역 구조체.
    let _ = unsafe { InitCommonControlsEx(&icc) };
    register_class(CLASS, Some(dialog_proc), CS_HREDRAW | CS_VREDRAW)?;
    let style =
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MAXIMIZEBOX | WS_CLIPCHILDREN;
    let ex = WINDOW_EX_STYLE::default();
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: scale(WIDTH_DIP, dpi),
        bottom: scale(HEIGHT_DIP, dpi),
    };
    // SAFETY: 지역 사각형, 메뉴 없음.
    let _ = unsafe { AdjustWindowRectEx(&mut frame, style, false, ex) };
    let mut owner_rect = RECT::default();
    // SAFETY: 우리 주 창, 지역 사각형.
    let _ = unsafe { GetWindowRect(owner, &mut owner_rect) };
    let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
    let x = owner_rect.left + ((owner_rect.right - owner_rect.left - w) / 2).max(0);
    let y = owner_rect.top + ((owner_rect.bottom - owner_rect.top - h) / 2).max(0);
    let class = HSTRING::from(CLASS);
    let title = HSTRING::from(text(StrKey::Settings));
    // SAFETY: 등록한 클래스, 지역 문자열, 소유 창 = 우리 주 창 (팝업이라 hMenu = 없음).
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            &class,
            &title,
            style,
            x,
            y,
            w,
            h,
            Some(owner),
            None::<HMENU>,
            Some(instance()?),
            None,
        )
    }
    .or_shell("설정 창 만들기")?;
    let font = GdiFont::message(dpi);
    let title_font = GdiFont::message_sized(dpi, 150, 600);
    let (places, keywords) = build(hwnd, dpi, font.as_ref())?;
    if let Some(title_font) = title_font.as_ref() {
        // SAFETY: 우리 제목 창, 설정 창이 끝까지 보관하는 글꼴.
        unsafe {
            SendMessageW(
                item(hwnd, ID_TITLE),
                WM_SETFONT,
                Some(title_font.wparam()),
                Some(LPARAM(1)),
            )
        };
    }
    let settings = current().unwrap_or_default();
    let rows = key_rows(&settings.keys)
        .into_iter()
        .map(|(a, s, _, _)| (a, s))
        .collect();
    let page = PAGES
        .iter()
        .position(|(_, name)| *name == settings.general.settings_page)
        .unwrap_or(0);
    DIALOG.with(|d| {
        *d.borrow_mut() = Some(Dialog {
            hwnd,
            owner,
            dpi,
            page,
            places,
            keywords,
            rows,
            pending: None,
            _font: font,
            _title_font: title_font,
            colors: Colors::new(crate::win::theme::palette_for(info)),
        });
    });
    // U16: 제목 표시줄 · 컨트롤을 주 창 테마에 맞춤. 다크에서 확인란 · 단추 글자는 클래식 그리기 (글자 색 적용).
    let dark = info.dark && !info.high_contrast;
    let _ = crate::win::theme::apply_frame(hwnd, info);
    crate::win::theme::apply_control(hwnd, dark);
    if dark {
        for id in check_ids(hwnd) {
            let empty = windows::core::w!("");
            // SAFETY: 우리 설정 창의 확인란 · 라디오 단추, 정적 빈 문자열.
            let _ = unsafe {
                windows::Win32::UI::Controls::SetWindowTheme(item(hwnd, id), empty, empty)
            };
        }
    }
    fill(hwnd);
    filter_pages(hwnd);
    show_page(hwnd, page, false);
    // SAFETY: 우리 주 창 입력 막기 (모달), 설정 창 보이기 · 범주 목록에 초점.
    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(item(hwnd, ID_PAGES)));
    }
    Ok(())
}

/// 만들 컨트롤 1개.
struct Spec<'a> {
    class: &'a str,
    label: &'a str,
    style: WINDOW_STYLE,
    ex: WINDOW_EX_STYLE,
    id: u16,
    page: Option<usize>,
    rect: (i32, i32, i32, i32),
}

fn spec<'a>(
    class: &'a str,
    label: &'a str,
    style: WINDOW_STYLE,
    id: u16,
    page: Option<usize>,
    rect: (i32, i32, i32, i32),
) -> Spec<'a> {
    Spec {
        class,
        label,
        style,
        ex: WINDOW_EX_STYLE::default(),
        id,
        page,
        rect,
    }
}

fn boxed(spec: Spec<'_>) -> Spec<'_> {
    Spec {
        ex: WS_EX_CLIENTEDGE,
        ..spec
    }
}

/// 컨트롤 만들기 (위치는 [`layout`]). 결과 = 배치 규칙 · 범주별 검색 글자.
fn build(hwnd: HWND, dpi: u32, font: Option<&GdiFont>) -> AppResult<(Vec<Place>, Vec<String>)> {
    let button = |style: i32| WINDOW_STYLE(style as u32);
    let edit = |extra: u32| {
        WS_TABSTOP | WS_GROUP | WS_BORDER | WINDOW_STYLE(extra | ES_AUTOHSCROLL as u32)
    };
    let combo = WS_TABSTOP | WS_GROUP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST);
    let label = |key: StrKey| text(key);
    let plain = WINDOW_STYLE::default();
    let check = |group: bool| {
        let style = WS_TABSTOP | button(BS_AUTOCHECKBOX);
        if group { style | WS_GROUP } else { style }
    };
    let push = WS_TABSTOP | button(BS_PUSHBUTTON);
    let kinds = [
        StrKey::StartThisPc,
        StrKey::StartProfile,
        StrKey::StartDesktop,
        StrKey::StartFolder,
    ];
    let version = text_with(StrKey::AboutVersion, &[env!("CARGO_PKG_VERSION")]);

    let mut specs: Vec<(Spec<'_>, (bool, bool))> = Vec::new();
    let fixed = (false, false);
    // 왼쪽 열 · 오른쪽 공통 (늘 보임).
    specs.push((
        boxed(spec(
            "Edit",
            "",
            WS_VISIBLE | edit(0),
            ID_SEARCH,
            None,
            (MARGIN, MARGIN, LEFT_W - MARGIN, 28),
        )),
        fixed,
    ));
    specs.push((
        spec(
            "ListBox",
            "",
            WS_VISIBLE
                | WS_TABSTOP
                | WS_GROUP
                | WS_VSCROLL
                | WINDOW_STYLE(
                    LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
                ),
            ID_PAGES,
            None,
            (MARGIN, MARGIN + 40, LEFT_W - MARGIN, 0),
        ),
        (false, true),
    ));
    specs.push((
        spec("Static", "", WS_VISIBLE, ID_TITLE, None, (0, 12, 0, 40)),
        (true, false),
    ));
    specs.push((
        spec("Static", "", WS_VISIBLE, ID_HINT, None, (0, 56, 0, 44)),
        (true, false),
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SettingsResetPage),
            WS_VISIBLE | push | WS_GROUP,
            ID_RESET,
            None,
            (0, 0, 160, 28),
        ),
        fixed,
    ));
    // 0 일반.
    let p = Some(0);
    specs.push((
        spec(
            "Static",
            label(StrKey::SettingsStartGroup),
            plain,
            ID_START_LABEL,
            p,
            (0, 60, 400, 20),
        ),
        fixed,
    ));
    for (index, key) in kinds.iter().enumerate() {
        let mut style = WS_TABSTOP | button(BS_AUTORADIOBUTTON);
        if index == 0 {
            style |= WS_GROUP;
        }
        specs.push((
            spec(
                "Button",
                label(*key),
                style,
                ID_RADIO_FIRST + index as u16,
                p,
                (130 * index as i32, 84, 124, 24),
            ),
            fixed,
        ));
    }
    specs.push((
        boxed(spec("Edit", "", edit(0), ID_FOLDER, p, (0, 116, 380, 26))),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SettingsBrowse),
            push,
            ID_BROWSE,
            p,
            (388, 116, 100, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::SettingsRestoreLabel),
            plain,
            ID_RESTORE_LABEL,
            p,
            (0, 164, 400, 20),
        ),
        fixed,
    ));
    specs.push((
        spec("ComboBox", "", combo, ID_RESTORE, p, (0, 188, 240, 200)),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SettingsAutoUpdate),
            check(true),
            ID_AUTO_UPDATE,
            p,
            (0, 236, 480, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SettingsWinE),
            check(true),
            ID_WIN_E,
            p,
            (0, 268, 480, 24),
        ),
        fixed,
    ));
    // 1 보기.
    let p = Some(1);
    specs.push((
        spec(
            "Button",
            label(StrKey::SettingsRememberLayout),
            check(true),
            ID_REMEMBER,
            p,
            (0, 60, 480, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::SettingsDefaultView),
            plain,
            ID_VIEW_LABEL,
            p,
            (0, 100, 480, 20),
        ),
        fixed,
    ));
    specs.push((
        spec("ComboBox", "", combo, ID_VIEW, p, (0, 124, 240, 300)),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::ThemeLabel),
            plain,
            ID_THEME_LABEL,
            p,
            (0, 172, 480, 20),
        ),
        fixed,
    ));
    specs.push((
        spec("ComboBox", "", combo, ID_THEME, p, (0, 196, 240, 200)),
        fixed,
    ));
    // 2 탐색 창.
    let p = Some(2);
    specs.push((
        spec(
            "Button",
            label(StrKey::SidebarFollowLabel),
            check(true),
            ID_FOLLOW,
            p,
            (0, 60, 480, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SidebarExpandLabel),
            check(false),
            ID_EXPAND,
            p,
            (20, 88, 460, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::SidebarHiddenLabel),
            check(false),
            ID_HIDDEN,
            p,
            (0, 116, 480, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::SidebarWidthLabel),
            plain,
            ID_WIDTH_LABEL,
            p,
            (0, 154, 180, 20),
        ),
        fixed,
    ));
    specs.push((
        boxed(spec(
            "Edit",
            "",
            edit(ES_NUMBER),
            ID_WIDTH,
            p,
            (188, 150, 80, 26),
        )),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::SidebarPinsLabel),
            plain,
            ID_PINS_LABEL,
            p,
            (0, 192, 480, 20),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "ListBox",
            "",
            WS_TABSTOP | WS_GROUP | WS_BORDER | WS_VSCROLL | WINDOW_STYLE(LBS_NOTIFY),
            ID_PINS,
            p,
            (0, 216, 380, 0),
        ),
        (false, true),
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::PinMoveUp),
            push,
            ID_PIN_UP,
            p,
            (388, 216, 100, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::PinMoveDown),
            push,
            ID_PIN_DOWN,
            p,
            (388, 248, 100, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::PinRemove),
            push,
            ID_PIN_REMOVE,
            p,
            (388, 280, 100, 26),
        ),
        fixed,
    ));
    // 3 단축키.
    let p = Some(PAGE_KEYS);
    specs.push((
        spec(
            "Static",
            label(StrKey::KeysNew),
            plain,
            ID_KEY_LABEL,
            p,
            (0, 108, 56, 20),
        ),
        fixed,
    ));
    specs.push((
        boxed(spec(
            "Edit",
            "",
            edit(ES_READONLY),
            ID_KEY_CAPTURE,
            p,
            (60, 104, 160, 26),
        )),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::KeysReplace),
            push,
            ID_REPLACE,
            p,
            (228, 104, 88, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::KeysDefault),
            push,
            ID_DEFAULT,
            p,
            (324, 104, 104, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::KeysAllDefault),
            push,
            ID_ALL_DEFAULT,
            p,
            (436, 104, 104, 26),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "SysListView32",
            "",
            WS_TABSTOP
                | WS_GROUP
                | WS_BORDER
                | WINDOW_STYLE(LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS),
            ID_KEYS,
            p,
            (0, 140, 0, 0),
        ),
        (true, true),
    ));
    // 4 실행 단축키.
    let p = Some(PAGE_LAUNCH);
    specs.push((
        spec(
            "Button",
            label(StrKey::LaunchEnable),
            check(true),
            ID_LAUNCH,
            p,
            (0, 108, 300, 24),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::LaunchCombo),
            plain,
            ID_COMBO_LABEL,
            p,
            (0, 148, 56, 20),
        ),
        fixed,
    ));
    specs.push((
        boxed(spec(
            "Edit",
            "",
            edit(ES_READONLY),
            ID_COMBO,
            p,
            (60, 144, 180, 26),
        )),
        fixed,
    ));
    specs.push((
        spec("Static", "", plain, ID_LAUNCH_STATUS, p, (0, 184, 0, 40)),
        (true, false),
    ));
    // 5 정보.
    let p = Some(PAGE_ABOUT);
    specs.push((
        spec("Static", &version, plain, ID_VERSION, p, (0, 60, 480, 22)),
        fixed,
    ));
    specs.push((
        spec(
            "Static",
            label(StrKey::AboutLicense),
            plain,
            ID_LICENSE,
            p,
            (0, 88, 480, 22),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::AboutOpenSettings),
            push | WS_GROUP,
            ID_OPEN_SETTINGS,
            p,
            (0, 128, 180, 28),
        ),
        fixed,
    ));
    specs.push((
        spec(
            "Button",
            label(StrKey::AboutOpenLogs),
            push,
            ID_OPEN_LOGS,
            p,
            (0, 164, 180, 28),
        ),
        fixed,
    ));

    let mut places = Vec::with_capacity(specs.len());
    let mut keywords: Vec<String> = PAGES.iter().map(|(k, _)| text(*k).to_owned()).collect();
    for (spec, (grow_w, grow_h)) in &specs {
        let child = create_window(
            spec.class,
            spec.label,
            WS_CHILD | spec.style,
            spec.ex,
            Some(hwnd),
            spec.id,
        )?;
        if let Some(font) = font {
            // SAFETY: 우리 자식 창, 설정 창이 끝까지 보관하는 글꼴.
            unsafe { SendMessageW(child, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
        }
        places.push(Place {
            id: spec.id,
            page: spec.page,
            right: !matches!(spec.id, ID_SEARCH | ID_PAGES),
            rect: spec.rect,
            grow_w: *grow_w,
            grow_h: *grow_h,
        });
        if let Some(page) = spec.page
            && !spec.label.is_empty()
        {
            keywords[page].push(' ');
            keywords[page].push_str(spec.label);
        }
    }
    for (_, key) in POLICIES {
        combo_add(item(hwnd, ID_RESTORE), text(key));
        keywords[0].push(' ');
        keywords[0].push_str(text(key));
    }
    for (_, key) in VIEWS {
        combo_add(item(hwnd, ID_VIEW), text(key));
    }
    for (_, key) in THEMES {
        combo_add(item(hwnd, ID_THEME), text(key));
        keywords[1].push(' ');
        keywords[1].push_str(text(key));
    }
    for (action, _, _, _) in key_rows(&[]) {
        keywords[PAGE_KEYS].push(' ');
        keywords[PAGE_KEYS].push_str(&action_label(action));
    }
    for keyword in &mut keywords {
        *keyword = keyword.to_lowercase();
    }
    let cue: Vec<u16> = text(StrKey::SettingsSearch)
        .encode_utf16()
        .chain([0])
        .collect();
    send(hwnd, ID_SEARCH, EM_SETCUEBANNER, 1, cue.as_ptr() as isize);
    // 범주 목록 줄 높이 (터치 · 클릭 여유, U16 = 36 DIP).
    send(hwnd, ID_PAGES, LB_SETITEMHEIGHT, 0, scale(36, dpi) as isize);
    // 단축키 목록: 행 전체 선택 · 열 3개.
    let full = LVS_EX_FULLROWSELECT as isize;
    send(
        hwnd,
        ID_KEYS,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        full as usize,
        full,
    );
    let columns = [
        (StrKey::KeysColumnAction, 240),
        (StrKey::KeysColumnContext, 130),
        (StrKey::KeysColumnKey, 140),
    ];
    for (index, (key, width)) in columns.iter().enumerate() {
        let mut name: Vec<u16> = text(*key).encode_utf16().chain([0]).collect();
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: scale(*width, dpi),
            pszText: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        send(
            hwnd,
            ID_KEYS,
            LVM_INSERTCOLUMNW,
            index,
            &column as *const _ as isize,
        );
    }
    Ok((places, keywords))
}

fn combo_add(combo: HWND, label: &str) {
    let wide: Vec<u16> = label.encode_utf16().chain([0]).collect();
    // SAFETY: 우리 콤보 상자, 호출 동안 유효한 지역 문자열 (상자가 복사).
    unsafe {
        SendMessageW(
            combo,
            CB_ADDSTRING,
            None,
            Some(LPARAM(wide.as_ptr() as isize)),
        )
    };
}

/// 자식 컨트롤에 메시지. 포인터 인수는 호출 동안 유효한 지역 값만 넘긴다.
fn send(hwnd: HWND, id: u16, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: 우리 설정 창의 자식, 문서화된 메시지 · 호출 동안 유효한 인수.
    unsafe {
        SendMessageW(
            item(hwnd, id),
            msg,
            Some(WPARAM(wparam)),
            Some(LPARAM(lparam)),
        )
    }
    .0
}

fn item(hwnd: HWND, id: u16) -> HWND {
    // SAFETY: 우리 설정 창의 자식 ID.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), i32::from(id)) }
        .unwrap_or_default()
}

fn checked(hwnd: HWND, id: u16) -> bool {
    send(hwnd, id, BM_GETCHECK, 0, 0) == 1
}

fn set_checked(hwnd: HWND, id: u16, on: bool) {
    send(hwnd, id, BM_SETCHECK, usize::from(on), 0);
}

fn enable(hwnd: HWND, id: u16, on: bool) {
    // SAFETY: 우리 자식 창.
    let _ = unsafe { EnableWindow(item(hwnd, id), on) };
}

fn hint(hwnd: HWND, message: &str) {
    set_text(item(hwnd, ID_HINT), message);
}

/// 창 크기에 맞춰 배치 (WM_SIZE · 범주 바꿈).
fn layout(hwnd: HWND) {
    let Some((places, dpi, page)) = DIALOG.with(|d| {
        d.borrow()
            .as_ref()
            .map(|d| (d.places.clone(), d.dpi, d.page))
    }) else {
        return;
    };
    let mut client = RECT::default();
    // SAFETY: 우리 설정 창, 지역 사각형.
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let s = |v: i32| scale(v, dpi);
    let ch = client.bottom;
    let right_x = s(RIGHT_X);
    let right_w = (client.right - right_x - s(MARGIN)).max(0);
    let bottom_button = ch - s(MARGIN) - s(28);
    for place in places {
        let (x, y, w, h) = place.rect;
        let origin = if place.right { right_x } else { 0 };
        let mut px = origin + s(x);
        let mut py = s(y);
        let mut pw = if place.grow_w { right_w - s(x) } else { s(w) };
        let mut ph = if place.grow_h {
            ch - s(y) - s(MARGIN)
        } else {
            s(h)
        };
        match place.id {
            // 안내 줄: 단축키 · 실행 단축키 = 위쪽 (잡기 안내), 그 밖 = 아래쪽 (오류 안내).
            ID_HINT => {
                if page != PAGE_KEYS && page != PAGE_LAUNCH {
                    py = bottom_button - s(52);
                }
                pw = right_w;
            }
            ID_RESET => {
                px = right_x;
                py = bottom_button;
            }
            ID_KEYS => ph = bottom_button - s(12) - py,
            ID_PINS => ph = (bottom_button - s(64) - py).max(s(60)),
            _ => {}
        }
        // SAFETY: 우리 자식 창.
        let _ = unsafe {
            SetWindowPos(
                item(hwnd, place.id),
                None,
                px,
                py,
                pw.max(0),
                ph.max(0),
                SWP_NOZORDER,
            )
        };
    }
}

/// 범주 보이기 (`remember` = 마지막 범주 저장).
fn show_page(hwnd: HWND, page: usize, remember: bool) {
    let places = DIALOG.with(|d| {
        let mut dialog = d.borrow_mut();
        let dialog = dialog.as_mut()?;
        dialog.page = page;
        dialog.pending = None;
        Some(dialog.places.clone())
    });
    let Some(places) = places else {
        return;
    };
    for place in places {
        if let Some(owner) = place.page {
            let cmd = if owner == page { SW_SHOW } else { SW_HIDE };
            // SAFETY: 우리 자식 창.
            let _ = unsafe { ShowWindow(item(hwnd, place.id), cmd) };
        }
    }
    let reset = if page == PAGE_ABOUT { SW_HIDE } else { SW_SHOW };
    // SAFETY: 우리 자식 창.
    let _ = unsafe { ShowWindow(item(hwnd, ID_RESET), reset) };
    set_text(item(hwnd, ID_TITLE), text(PAGES[page].0));
    let note = match page {
        PAGE_KEYS => text(StrKey::KeysCaptureHint),
        PAGE_LAUNCH => text(StrKey::LaunchCaptureHint),
        _ => "",
    };
    hint(hwnd, note);
    enable(hwnd, ID_REPLACE, false);
    layout(hwnd);
    if page == PAGE_LAUNCH {
        launch_status(hwnd);
    }
    if remember {
        apply(|s| s.general.settings_page = PAGES[page].1.to_owned());
    }
}

/// 검색 (FR-40): 검색 글자가 들어 있는 범주만 목록에 남긴다.
fn filter_pages(hwnd: HWND) {
    let query = get_text(item(hwnd, ID_SEARCH)).trim().to_lowercase();
    let Some((keywords, page)) =
        DIALOG.with(|d| d.borrow().as_ref().map(|d| (d.keywords.clone(), d.page)))
    else {
        return;
    };
    send(hwnd, ID_PAGES, LB_RESETCONTENT, 0, 0);
    let mut selected = None;
    for (index, (key, _)) in PAGES.iter().enumerate() {
        if !query.is_empty() && !keywords[index].contains(&query) {
            continue;
        }
        let wide: Vec<u16> = text(*key).encode_utf16().chain([0]).collect();
        let row = send(hwnd, ID_PAGES, LB_ADDSTRING, 0, wide.as_ptr() as isize);
        if row >= 0 {
            send(hwnd, ID_PAGES, LB_SETITEMDATA, row as usize, index as isize);
            if index == page {
                selected = Some(row);
            }
        }
    }
    let count = send(hwnd, ID_PAGES, LB_GETCOUNT, 0, 0);
    match selected {
        Some(row) => {
            send(hwnd, ID_PAGES, LB_SETCURSEL, row as usize, 0);
        }
        None if count > 0 => {
            send(hwnd, ID_PAGES, LB_SETCURSEL, 0, 0);
            let first = send(hwnd, ID_PAGES, LB_GETITEMDATA, 0, 0) as usize;
            show_page(hwnd, first.min(PAGES.len() - 1), false);
        }
        None => {}
    }
}

/// 지금 설정 → 컨트롤.
fn fill(hwnd: HWND) {
    let Some(settings) = current() else {
        return;
    };
    for (index, kind) in KINDS.iter().enumerate() {
        set_checked(
            hwnd,
            ID_RADIO_FIRST + index as u16,
            settings.start.kind == *kind,
        );
    }
    set_text(item(hwnd, ID_FOLDER), &settings.start.folder);
    let policy = POLICIES
        .iter()
        .position(|(p, _)| *p == settings.general.restore)
        .unwrap_or(0);
    send(hwnd, ID_RESTORE, CB_SETCURSEL, policy, 0);
    set_checked(hwnd, ID_REMEMBER, settings.general.remember_layout);
    set_checked(hwnd, ID_AUTO_UPDATE, settings.general.auto_update);
    set_checked(hwnd, ID_WIN_E, settings.general.win_e);
    let view = VIEWS
        .iter()
        .position(|(v, _)| *v == settings.general.default_view)
        .unwrap_or(5);
    send(hwnd, ID_VIEW, CB_SETCURSEL, view, 0);
    enable(hwnd, ID_VIEW, !settings.general.remember_layout);
    let theme = THEMES
        .iter()
        .position(|(m, _)| *m == settings.general.theme)
        .unwrap_or(0);
    send(hwnd, ID_THEME, CB_SETCURSEL, theme, 0);
    set_checked(hwnd, ID_FOLLOW, settings.sidebar.follow);
    set_checked(hwnd, ID_EXPAND, settings.sidebar.expand);
    enable(hwnd, ID_EXPAND, settings.sidebar.follow);
    set_checked(hwnd, ID_HIDDEN, settings.sidebar.hidden);
    set_text(
        item(hwnd, ID_WIDTH),
        &settings.sidebar.width_dip.to_string(),
    );
    fill_pins(hwnd, &settings.sidebar.pins, None);
    set_checked(hwnd, ID_LAUNCH, settings.launch.enabled);
    set_text(item(hwnd, ID_COMBO), &settings.launch.combo.to_string());
    fill_keys(hwnd, &settings);
}

fn fill_pins(hwnd: HWND, pins: &[String], select: Option<usize>) {
    send(hwnd, ID_PINS, LB_RESETCONTENT, 0, 0);
    for pin in pins {
        let wide: Vec<u16> = pin.encode_utf16().chain([0]).collect();
        send(hwnd, ID_PINS, LB_ADDSTRING, 0, wide.as_ptr() as isize);
    }
    if let Some(row) = select {
        send(hwnd, ID_PINS, LB_SETCURSEL, row, 0);
    }
}

fn fill_keys(hwnd: HWND, settings: &Settings) {
    let selected = selected_row(hwnd);
    send(hwnd, ID_KEYS, LVM_DELETEALLITEMS, 0, 0);
    for (index, (action, _, contexts, key)) in key_rows(&settings.keys).into_iter().enumerate() {
        let key = key.map_or_else(|| text(StrKey::KeysNone).to_owned(), chord_text);
        let cells = [action_label(action), context_label(&contexts), key];
        for (column, cell) in cells.iter().enumerate() {
            let mut wide: Vec<u16> = cell.encode_utf16().chain([0]).collect();
            let lv = LVITEMW {
                mask: LVIF_TEXT,
                iItem: index as i32,
                iSubItem: column as i32,
                pszText: PWSTR(wide.as_mut_ptr()),
                ..Default::default()
            };
            let message = if column == 0 {
                LVM_INSERTITEMW
            } else {
                LVM_SETITEMTEXTW
            };
            send(hwnd, ID_KEYS, message, index, &lv as *const _ as isize);
        }
    }
    if let Some(row) = selected {
        let state = LVITEMW {
            stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            ..Default::default()
        };
        send(
            hwnd,
            ID_KEYS,
            LVM_SETITEMSTATE,
            row,
            &state as *const _ as isize,
        );
    }
}

fn selected_row(hwnd: HWND) -> Option<usize> {
    let index = send(
        hwnd,
        ID_KEYS,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_SELECTED as isize,
    );
    usize::try_from(index).ok()
}

fn selected_action(hwnd: HWND) -> Option<(KeyAction, u8)> {
    let row = selected_row(hwnd)?;
    DIALOG.with(|d| d.borrow().as_ref().and_then(|d| d.rows.get(row).copied()))
}

/// 실행 단축키 등록 상태 (FR-42, AC-20-4 문구).
fn launch_status(hwnd: HWND) {
    let status = app::current()
        .and_then(|inner| inner.state.borrow().hotkey.as_ref().map(|s| s.label()))
        .unwrap_or_default();
    set_text(item(hwnd, ID_LAUNCH_STATUS), &status);
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: 가상 키 번호로 이 스레드 키 상태 조회.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// 키 잡기 (FR-41). `true` = 이 키를 썼음 (상자에 글자로 들어가지 않음).
fn capture_key(hwnd: HWND, target: HWND, vk: u16) -> bool {
    let modifiers = Modifiers {
        ctrl: key_down(VK_CONTROL),
        alt: key_down(VK_MENU),
        shift: key_down(VK_SHIFT),
    };
    if vk == VK_TAB.0 && !modifiers.ctrl && !modifiers.alt {
        return false; // 대화 키 (다음 컨트롤).
    }
    // 새 키 입력 = 앞서 잡은 겹침 교체 대기를 버린다 (Esc 취소 뒤 [바꾸기] 로 적용되지 않게).
    drop_pending(hwnd);
    let plain = !modifiers.ctrl && !modifiers.alt && !modifiers.shift;
    let launch = target == item(hwnd, ID_COMBO);
    if plain && vk == VK_ESCAPE.0 {
        fill(hwnd);
        set_text(item(hwnd, ID_KEY_CAPTURE), "");
        hint(hwnd, "");
        return true;
    }
    if key_down(VK_LWIN) || key_down(VK_RWIN) {
        hint(hwnd, text(StrKey::KeysWinRejected));
        return true;
    }
    if plain && vk == VK_BACK.0 {
        if !launch && let Some((action, slot)) = selected_action(hwnd) {
            apply(|s| set_override(&mut s.keys, action, slot, None));
            refresh(hwnd);
        }
        return true;
    }
    let Some(pressed) = chord(vk, modifiers) else {
        return true; // 수정 키만 누름: 다음 키를 기다린다.
    };
    if launch {
        capture_launch(hwnd, pressed);
    } else {
        capture_app_key(hwnd, pressed);
    }
    true
}

fn capture_launch(hwnd: HWND, pressed: KeyChord) {
    let parsed = chord_text(pressed)
        .parse::<HotkeyCombo>()
        .map_err(|e| e.to_string())
        .and_then(|combo| combo.validate().map(|()| combo).map_err(|e| e.to_string()));
    match parsed {
        Ok(combo) => {
            set_text(item(hwnd, ID_COMBO), &combo.to_string());
            hint(hwnd, text(StrKey::LaunchCaptureHint));
            apply(|s| s.launch.combo = combo);
            launch_status(hwnd);
        }
        Err(error) => hint(hwnd, &error),
    }
}

fn capture_app_key(hwnd: HWND, pressed: KeyChord) {
    let Some((action, slot)) = selected_action(hwnd) else {
        hint(hwnd, text(StrKey::KeysPickRow));
        return;
    };
    if matches!(pressed.key, KeyCode::Other(_)) && !pressed.ctrl && !pressed.alt {
        // 이름 없는 키 단독 (IME 등) 은 잡지 않는다.
        hint(hwnd, text(StrKey::KeysRejected));
        return;
    }
    set_text(item(hwnd, ID_KEY_CAPTURE), &chord_text(pressed));
    let Some(settings) = current() else {
        return;
    };
    let others = conflicts_with(&settings.keys, action, slot, pressed);
    if let Some((other, _)) = others.first() {
        let message = text_with(
            StrKey::KeysConflict,
            &[&chord_text(pressed), &action_label(*other)],
        );
        hint(hwnd, &message);
        enable(hwnd, ID_REPLACE, true);
        DIALOG.with(|d| {
            if let Some(dialog) = d.borrow_mut().as_mut() {
                dialog.pending = Some(Pending {
                    action,
                    slot,
                    chord: pressed,
                    others,
                });
            }
        });
        return;
    }
    apply(|s| set_override(&mut s.keys, action, slot, Some(pressed)));
    hint(hwnd, text(StrKey::KeysCaptureHint));
    refresh(hwnd);
}

fn drop_pending(hwnd: HWND) {
    DIALOG.with(|d| {
        if let Some(dialog) = d.borrow_mut().as_mut() {
            dialog.pending = None;
        }
    });
    enable(hwnd, ID_REPLACE, false);
}

/// [바꾸기]: 겹치는 다른 동작에서 빼고 이 동작에 준다.
fn replace_pending(hwnd: HWND) {
    let pending = DIALOG.with(|d| d.borrow_mut().as_mut().and_then(|d| d.pending.take()));
    enable(hwnd, ID_REPLACE, false);
    // 잡은 뒤 다른 줄을 골랐으면 교체하지 않는다 (잡은 줄에만 적용).
    let Some(p) = pending.filter(|p| selected_action(hwnd) == Some((p.action, p.slot))) else {
        hint(hwnd, text(StrKey::KeysCaptureHint));
        return;
    };
    apply(|s| {
        for (other, other_slot) in &p.others {
            set_override(&mut s.keys, *other, *other_slot, None);
        }
        set_override(&mut s.keys, p.action, p.slot, Some(p.chord));
    });
    enable(hwnd, ID_REPLACE, false);
    hint(hwnd, text(StrKey::KeysCaptureHint));
    refresh(hwnd);
}

fn refresh(hwnd: HWND) {
    if let Some(settings) = current() {
        fill_keys(hwnd, &settings);
        set_text(item(hwnd, ID_KEY_CAPTURE), "");
    }
}

extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("설정 창", hwnd, msg, wparam, lparam, || match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            on_command(hwnd, id, code);
            LRESULT(0)
        }
        WM_SIZE => {
            layout(hwnd);
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let dpi = DIALOG
                .with(|d| d.borrow().as_ref().map(|d| d.dpi))
                .unwrap_or(96);
            // SAFETY: 시스템이 넘긴 MINMAXINFO 포인터 (이 메시지 동안 유효).
            if let Some(info) = unsafe { (lparam.0 as *mut MINMAXINFO).as_mut() } {
                info.ptMinTrackSize.x = scale(MIN_W_DIP, dpi);
                info.ptMinTrackSize.y = scale(MIN_H_DIP, dpi);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            paint_background(hwnd, HDC(wparam.0 as *mut _));
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT_U16 | WM_CTLCOLORLISTBOX_U16 => {
            let hdc = HDC(wparam.0 as *mut _);
            let field = matches!(msg, WM_CTLCOLOREDIT_U16 | WM_CTLCOLORLISTBOX_U16);
            DIALOG.with(|d| match d.borrow().as_ref() {
                Some(d) => {
                    let c = &d.colors;
                    let back = if field {
                        c.palette.surface
                    } else {
                        c.palette.background
                    };
                    // SAFETY: 시스템이 넘긴 그리기 DC, 창이 보관하는 붓 (지우지 않음).
                    unsafe {
                        SetBkMode(hdc, TRANSPARENT);
                        let _ = windows::Win32::Graphics::Gdi::SetTextColor(
                            hdc,
                            windows::Win32::Foundation::COLORREF(c.palette.text.to_colorref()),
                        );
                        let _ = windows::Win32::Graphics::Gdi::SetBkColor(
                            hdc,
                            windows::Win32::Foundation::COLORREF(back.to_colorref()),
                        );
                    }
                    let brush = if field { &c.field } else { &c.right };
                    LRESULT(brush.handle().0 as isize)
                }
                // SAFETY: 시스템이 넘긴 그리기 DC, 시스템 색 붓 (지우지 않음).
                None => unsafe {
                    SetBkMode(hdc, TRANSPARENT);
                    LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
                },
            })
        }
        WM_MEASUREITEM_U16 => {
            // SAFETY: 시스템이 넘긴 MEASUREITEMSTRUCT 포인터 (이 메시지 동안 유효).
            if let Some(m) = unsafe {
                (lparam.0 as *mut windows::Win32::UI::Controls::MEASUREITEMSTRUCT).as_mut()
            } && m.CtlID == u32::from(ID_PAGES)
            {
                let dpi = DIALOG
                    .with(|d| d.borrow().as_ref().map(|d| d.dpi))
                    .unwrap_or(96);
                m.itemHeight = scale(36, dpi) as u32;
            }
            LRESULT(1)
        }
        WM_DRAWITEM_U16 => {
            // SAFETY: 시스템이 넘긴 DRAWITEMSTRUCT 포인터 (이 메시지 동안 유효).
            if let Some(di) = unsafe {
                (lparam.0 as *const windows::Win32::UI::Controls::DRAWITEMSTRUCT).as_ref()
            } && di.CtlID == u32::from(ID_PAGES)
            {
                draw_page_row(di);
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            close();
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    })
}

/// 왼쪽 범주 열 = 버튼 면 색, 오른쪽 = 창 색 (고대비에서도 시스템 색 그대로).
fn paint_background(hwnd: HWND, hdc: HDC) {
    let dpi = DIALOG
        .with(|d| d.borrow().as_ref().map(|d| d.dpi))
        .unwrap_or(96);
    let mut client = RECT::default();
    // SAFETY: 우리 설정 창, 시스템 DC, 시스템 색 붓 (지우지 않음).
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
        let split = scale(LEFT_W + 8, dpi);
        let left = RECT {
            right: split,
            ..client
        };
        let right = RECT {
            left: split,
            ..client
        };
        DIALOG.with(|d| match d.borrow().as_ref() {
            Some(d) => {
                FillRect(hdc, &left, d.colors.left.handle());
                FillRect(hdc, &right, d.colors.right.handle());
            }
            None => {
                FillRect(hdc, &left, GetSysColorBrush(COLOR_BTNFACE));
                FillRect(hdc, &right, GetSysColorBrush(COLOR_WINDOW));
            }
        });
    }
}

/// U16 `WM_CTLCOLOREDIT` · `WM_CTLCOLORLISTBOX` · `WM_MEASUREITEM` · `WM_DRAWITEM`.
const WM_CTLCOLOREDIT_U16: u32 = 0x0133;
const WM_CTLCOLORLISTBOX_U16: u32 = 0x0134;
const WM_MEASUREITEM_U16: u32 = 0x002C;
const WM_DRAWITEM_U16: u32 = 0x002B;
/// `LBS_OWNERDRAWFIXED` · `LBS_HASSTRINGS` · `LBS_NOINTEGRALHEIGHT`.
const LBS_OWNERDRAWFIXED: u32 = 0x0010;
const LBS_HASSTRINGS: u32 = 0x0040;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
/// `LB_GETTEXT` · `LB_GETTEXTLEN`.
const LB_GETTEXT_U16: u32 = 0x0189;
const LB_GETTEXTLEN_U16: u32 = 0x018A;

/// 확인란 · 라디오 단추 ID (다크에서 글자 색을 적용하려고 클래식 그리기로 바꿀 대상).
fn check_ids(hwnd: HWND) -> Vec<u16> {
    use windows::Win32::Foundation::TRUE;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GWL_STYLE, GetClassNameW, GetDlgCtrlID, GetWindowLongW,
    };
    unsafe extern "system" fn each(child: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let mut name = [0u16; 16];
        // SAFETY: 열거로 받은 창, 지역 버퍼.
        let len = unsafe { GetClassNameW(child, &mut name) }.max(0) as usize;
        // SAFETY: 열거로 받은 창.
        let style = unsafe { GetWindowLongW(child, GWL_STYLE) } as u32 & 0x0F;
        if String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case("Button")
            && matches!(style, 0x02 | 0x03 | 0x04 | 0x05 | 0x09)
        {
            // SAFETY: lparam = 아래 지역 Vec 의 주소 (열거 동안 유효, 이 스레드만 씀).
            let ids = unsafe { &mut *(lparam.0 as *mut Vec<u16>) };
            // SAFETY: 열거로 받은 창.
            ids.push(unsafe { GetDlgCtrlID(child) } as u16);
        }
        TRUE
    }
    let mut ids: Vec<u16> = Vec::new();
    // SAFETY: 우리 설정 창의 자식 열거, Vec 은 이 호출 동안 유효한 지역 변수.
    let _ = unsafe {
        EnumChildWindows(
            Some(hwnd),
            Some(each),
            LPARAM(&mut ids as *mut Vec<u16> as isize),
        )
    };
    ids
}
/// 범주 목록 한 줄 (U16): 선택 = 둥근 바탕 + 강조 막대 (Windows 11 설정 앱 모양), 나머지 = 열 바탕.
fn draw_page_row(di: &windows::Win32::UI::Controls::DRAWITEMSTRUCT) {
    use windows::Win32::Graphics::Gdi::{
        CreateRoundRectRgn, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DeleteObject,
        DrawTextW, FillRgn, HGDIOBJ, SetTextColor,
    };
    use windows::Win32::UI::Controls::ODS_SELECTED;
    if di.itemID == u32::MAX {
        return;
    }
    DIALOG.with(|d| {
        let d = d.borrow();
        let Some(d) = d.as_ref() else {
            return;
        };
        let c = &d.colors;
        let hdc = di.hDC;
        let r = di.rcItem;
        let selected = (di.itemState.0 & ODS_SELECTED.0) != 0;
        let pad = scale(4, d.dpi);
        // SAFETY: 목록이 넘긴 그리기 DC · 사각형, 창이 보관하는 붓, 지역 영역 (그린 뒤 지움).
        unsafe {
            FillRect(hdc, &r, c.left.handle());
            if selected {
                let hover = crate::win::SolidBrush::new(c.palette.hover);
                let radius = scale(8, d.dpi);
                let region = CreateRoundRectRgn(
                    r.left + pad,
                    r.top + pad / 2,
                    r.right - pad,
                    r.bottom - pad / 2,
                    radius,
                    radius,
                );
                let _ = FillRgn(hdc, region, hover.handle());
                let _ = DeleteObject(HGDIOBJ(region.0));
                let accent = crate::win::SolidBrush::new(c.palette.accent);
                let bar_h = (r.bottom - r.top) / 2;
                let bar = RECT {
                    left: r.left + pad,
                    top: r.top + (r.bottom - r.top - bar_h) / 2,
                    right: r.left + pad + scale(3, d.dpi),
                    bottom: r.top + (r.bottom - r.top + bar_h) / 2,
                };
                FillRect(hdc, &bar, accent.handle());
            }
            let len = SendMessageW(
                di.hwndItem,
                LB_GETTEXTLEN_U16,
                Some(WPARAM(di.itemID as usize)),
                None,
            )
            .0
            .max(0) as usize;
            let mut buf = vec![0u16; len + 1];
            let _ = SendMessageW(
                di.hwndItem,
                LB_GETTEXT_U16,
                Some(WPARAM(di.itemID as usize)),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            );
            buf.truncate(len);
            SetBkMode(hdc, TRANSPARENT);
            let _ = SetTextColor(
                hdc,
                windows::Win32::Foundation::COLORREF(c.palette.text.to_colorref()),
            );
            let mut text_rect = RECT {
                left: r.left + scale(16, d.dpi),
                ..r
            };
            let _ = DrawTextW(
                hdc,
                &mut buf,
                &mut text_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    });
}

fn on_command(hwnd: HWND, id: u16, code: u32) {
    match (id, code) {
        (ID_SEARCH, EN_CHANGE) => filter_pages(hwnd),
        (ID_PAGES, LBN_SELCHANGE) => {
            let row = send(hwnd, ID_PAGES, LB_GETCURSEL, 0, 0);
            if row >= 0 {
                let page = send(hwnd, ID_PAGES, LB_GETITEMDATA, row as usize, 0) as usize;
                show_page(hwnd, page.min(PAGES.len() - 1), true);
            }
        }
        (id, BN_CLICKED) if (ID_RADIO_FIRST..ID_RADIO_FIRST + 4).contains(&id) => {
            apply_start(hwnd, Some(KINDS[usize::from(id - ID_RADIO_FIRST)]));
        }
        (ID_FOLDER, EN_KILLFOCUS) => apply_start(hwnd, None),
        (ID_BROWSE, BN_CLICKED) => browse(hwnd),
        (ID_RESTORE, CBN_SELCHANGE) => {
            let index = send(hwnd, ID_RESTORE, CB_GETCURSEL, 0, 0);
            if let Some(&(policy, _)) = usize::try_from(index).ok().and_then(|i| POLICIES.get(i)) {
                apply(|s| s.general.restore = policy);
            }
        }
        (ID_AUTO_UPDATE, BN_CLICKED) => {
            let on = checked(hwnd, ID_AUTO_UPDATE);
            apply(|s| s.general.auto_update = on);
        }
        (ID_WIN_E, BN_CLICKED) => {
            let on = checked(hwnd, ID_WIN_E);
            apply(|s| s.general.win_e = on);
        }
        (ID_REMEMBER, BN_CLICKED) => {
            let on = checked(hwnd, ID_REMEMBER);
            enable(hwnd, ID_VIEW, !on);
            apply(|s| s.general.remember_layout = on);
        }
        (ID_VIEW, CBN_SELCHANGE) => {
            let index = send(hwnd, ID_VIEW, CB_GETCURSEL, 0, 0);
            if let Some(&(view, _)) = usize::try_from(index).ok().and_then(|i| VIEWS.get(i)) {
                apply(|s| s.general.default_view = view);
            }
        }
        (ID_THEME, CBN_SELCHANGE) => {
            let index = send(hwnd, ID_THEME, CB_GETCURSEL, 0, 0);
            if let Some(&(mode, _)) = usize::try_from(index).ok().and_then(|i| THEMES.get(i)) {
                apply(|s| s.general.theme = mode);
            }
        }
        (ID_FOLLOW, BN_CLICKED) => {
            let on = checked(hwnd, ID_FOLLOW);
            enable(hwnd, ID_EXPAND, on);
            apply(|s| s.sidebar.follow = on);
        }
        (ID_EXPAND, BN_CLICKED) => {
            let on = checked(hwnd, ID_EXPAND);
            apply(|s| s.sidebar.expand = on);
        }
        (ID_HIDDEN, BN_CLICKED) => {
            let on = checked(hwnd, ID_HIDDEN);
            apply(|s| s.sidebar.hidden = on);
        }
        (ID_WIDTH, EN_KILLFOCUS) => apply_width(hwnd),
        (ID_PIN_UP, BN_CLICKED) => move_pin(hwnd, -1),
        (ID_PIN_DOWN, BN_CLICKED) => move_pin(hwnd, 1),
        (ID_PIN_REMOVE, BN_CLICKED) => remove_pin(hwnd),
        (ID_REPLACE, BN_CLICKED) => replace_pending(hwnd),
        (ID_DEFAULT, BN_CLICKED) => {
            if let Some((action, slot)) = selected_action(hwnd) {
                let name = action_name(action);
                apply(|s| s.keys.retain(|o| !(o.action == name && o.slot == slot)));
                refresh(hwnd);
            }
        }
        (ID_ALL_DEFAULT, BN_CLICKED) => {
            apply(|s| s.keys.clear());
            refresh(hwnd);
        }
        (ID_LAUNCH, BN_CLICKED) => {
            let on = checked(hwnd, ID_LAUNCH);
            apply(|s| s.launch.enabled = on);
            launch_status(hwnd);
        }
        (ID_OPEN_SETTINGS, BN_CLICKED) => {
            if let Some(dir) = app::session_ui::settings_dir() {
                open_folder(&dir.display().to_string());
            }
        }
        (ID_OPEN_LOGS, BN_CLICKED) => {
            let dir = winder_shell::log::global()
                .and_then(|l| l.path())
                .and_then(|p| p.parent())
                .map(|p| p.display().to_string());
            if let Some(dir) = dir {
                open_folder(&dir);
            }
        }
        (ID_RESET, BN_CLICKED) => reset_page(hwnd),
        (id, _) if id == IDCANCEL.0 as u16 => close(),
        _ => {}
    }
}

/// 시작 위치 (라디오 또는 폴더 상자). 폴더 지정인데 비어 있으면 저장하지 않고 안내.
fn apply_start(hwnd: HWND, kind: Option<StartKind>) {
    let kind = kind.unwrap_or_else(|| {
        (0..4u16)
            .find(|i| checked(hwnd, ID_RADIO_FIRST + i))
            .map_or(StartKind::ThisPc, |i| KINDS[usize::from(i)])
    });
    let folder = get_text(item(hwnd, ID_FOLDER)).trim().to_owned();
    if kind == StartKind::Folder && folder.is_empty() {
        hint(hwnd, text(StrKey::StartFolderEmpty));
        return;
    }
    hint(hwnd, "");
    apply(|s| {
        s.start.kind = kind;
        s.start.folder = folder;
    });
}

fn apply_width(hwnd: HWND) {
    let typed = get_text(item(hwnd, ID_WIDTH));
    match typed.trim().parse::<i32>() {
        Ok(width) if (sidebar::WIDTH_MIN_DIP..=sidebar::WIDTH_MAX_DIP).contains(&width) => {
            hint(hwnd, "");
            apply(|s| s.sidebar.width_dip = width);
        }
        _ => hint(hwnd, text(StrKey::SidebarWidthInvalid)),
    }
}

fn move_pin(hwnd: HWND, delta: isize) {
    let row = send(hwnd, ID_PINS, LB_GETCURSEL, 0, 0);
    let Some(to) = usize::try_from(row)
        .ok()
        .and_then(|r| r.checked_add_signed(delta).map(|t| (r, t)))
    else {
        return;
    };
    let (from, to) = to;
    apply(|s| {
        s.sidebar.move_pin(from, to);
    });
    if let Some(settings) = current() {
        let at = to.min(settings.sidebar.pins.len().saturating_sub(1));
        fill_pins(hwnd, &settings.sidebar.pins, Some(at));
    }
}

fn remove_pin(hwnd: HWND) {
    let row = send(hwnd, ID_PINS, LB_GETCURSEL, 0, 0);
    let Ok(row) = usize::try_from(row) else {
        return;
    };
    apply(|s| {
        if row < s.sidebar.pins.len() {
            s.sidebar.pins.remove(row);
        }
    });
    if let Some(settings) = current() {
        let next = row.min(settings.sidebar.pins.len().saturating_sub(1));
        fill_pins(hwnd, &settings.sidebar.pins, Some(next));
    }
}

/// [이 범주 기본값으로] (FR-43). 고정 폴더 목록은 사용자 자료라 두고, 나머지만 되돌린다.
fn reset_page(hwnd: HWND) {
    let page = DIALOG
        .with(|d| d.borrow().as_ref().map(|d| d.page))
        .unwrap_or(0);
    apply(|s| match page {
        0 => {
            s.start = StartSetting::default();
            s.general.restore = GeneralSetting::default().restore;
            s.general.auto_update = GeneralSetting::default().auto_update;
            s.general.win_e = GeneralSetting::default().win_e;
        }
        1 => {
            let base = GeneralSetting::default();
            s.general.remember_layout = base.remember_layout;
            s.general.default_view = base.default_view;
            s.general.theme = base.theme;
        }
        2 => {
            let pins = std::mem::take(&mut s.sidebar.pins);
            s.sidebar = SidebarSetting {
                pins,
                ..SidebarSetting::default()
            };
        }
        PAGE_KEYS => s.keys.clear(),
        PAGE_LAUNCH => s.launch = LaunchSetting::default(),
        _ => {}
    });
    fill(hwnd);
    hint(hwnd, "");
    if page == PAGE_LAUNCH {
        launch_status(hwnd);
    }
}

/// 폴더를 Winder 새 창으로 연다 (정보 범주).
fn open_folder(path: &str) {
    if let Err(error) = system::launch_new_window(Some(path), &[]) {
        log_warn!("폴더를 열지 못했습니다 ({path}): {error}");
    }
}

/// [찾아보기]: 셸 폴더 선택 (모달 구간 = 화면 응답 판정 예외).
fn browse(hwnd: HWND) {
    if let Some(inner) = app::current() {
        inner.mark_menu();
    }
    let picked = (|| -> windows::core::Result<String> {
        // SAFETY: 셸 폴더 선택 대화 COM 객체 (UI 스레드 STA), 소유 창 = 설정 창.
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.SetTitle(&HSTRING::from(text(StrKey::StartFolderPick)))?;
            dialog.Show(Some(hwnd))?;
            let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = raw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(raw.0 as *const _));
            Ok(path)
        }
    })();
    if let Ok(path) = picked {
        set_text(item(hwnd, ID_FOLDER), &path);
        for index in 0..4u16 {
            set_checked(hwnd, ID_RADIO_FIRST + index, index == 3);
        }
        apply_start(hwnd, Some(StartKind::Folder));
    }
}

/// 닫기: 고치던 편집 상자 값 반영 → 주 창 입력 되살림 → 창 없앰.
fn close() {
    let Some(hwnd) = DIALOG.with(|d| d.borrow().as_ref().map(|d| d.hwnd)) else {
        return;
    };
    // SAFETY: 이 스레드의 키보드 초점 조회.
    let focus = unsafe { GetFocus() };
    if focus == item(hwnd, ID_FOLDER) {
        apply_start(hwnd, None);
    } else if focus == item(hwnd, ID_WIDTH) {
        apply_width(hwnd);
    }
    let Some(dialog) = DIALOG.with(|d| d.borrow_mut().take()) else {
        return;
    };
    // SAFETY: 우리 주 창 입력 되살림 (설정 창을 없애기 전, 초점이 주 창으로 돌아가게), 우리 설정 창 없앰.
    unsafe {
        let _ = EnableWindow(dialog.owner, true);
        let _ = SetForegroundWindow(dialog.owner);
        let _ = DestroyWindow(dialog.hwnd);
    }
}
