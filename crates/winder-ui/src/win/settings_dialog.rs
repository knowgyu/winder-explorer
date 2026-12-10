//! 설정 창 (U6 C-31 SettingsDialog, frontend-components 1절, BR-G-10 ~ 25).
//!
//! - 주 창이 소유하는 모달리스 창 + 주 창 입력 막음 (`EnableWindow(false)`). 모달 루프를 따로 돌리지 않아
//!   명령 처리 · 화면 응답 감시가 그대로 돈다. Tab · Enter · Esc 는 주 메시지 루프의 [`pre_translate`]
//!   (`IsDialogMessageW`) 가 처리
//! - 편집은 `Settings` 사본에만. [저장] = 검증 (폴더 지정인데 경로 없음 · 실행 단축키 조합) 뒤
//!   `SettingsSaved`, [취소] · 닫기 = 버림
//! - 키 상자는 조합 글자 (`Ctrl+R`, `Ctrl+Alt+E`) 를 받는다. 충돌 경고 = 예 · 아니요 확인창 (BR-G-21)
//! - [찾아보기] = 셸 폴더 선택 대화 (모달 구간은 화면 응답 판정 예외로 표시)

use std::cell::RefCell;

use winder_core::error::AppResult;
use winder_core::hotkey::HotkeyCombo;
use winder_core::keymap::KeyAction;
use winder_core::settings::{
    Settings, StartKind, action_label, action_name, chord_text, conflicts_with, context_label,
    key_rows, parse_chord, set_override,
};
use winder_core::state::Command;
use winder_core::strings::{StrKey, text, text_with};
use winder_shell::boundary::ShellResultExt as _;
use winder_shell::log_warn;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LIST_VIEW_ITEM_STATE_FLAGS,
    LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW,
    LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVNI_SELECTED,
    LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON,
    BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON, CS_HREDRAW, CS_VREDRAW, CreateWindowExW,
    DestroyWindow, ES_AUTOHSCROLL, GetWindowRect, HMENU, IDCANCEL, IDOK, IDYES, IsDialogMessageW,
    MB_ICONWARNING, MB_YESNO, MSG, MessageBoxW, SW_SHOW, SWP_NOZORDER, SendMessageW,
    SetForegroundWindow, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
    WM_COMMAND, WM_SETFONT, WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE,
    WS_EX_DLGMODALFRAME, WS_GROUP, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{HSTRING, PWSTR};

use super::app::{self, Inner};
use super::{
    GdiFont, create_window, default_proc, get_text, guarded, instance, register_class, set_text,
};
use crate::geometry::scale;

/// 창 클래스.
const CLASS: &str = "Winder.SettingsDialog";

// 컨트롤 ID.
const ID_RADIO_FIRST: u16 = 10; // 10 ~ 13 = StartKind 순서
const ID_FOLDER: u16 = 20;
const ID_BROWSE: u16 = 21;
const ID_LAUNCH: u16 = 30;
const ID_COMBO: u16 = 31;
const ID_KEYS: u16 = 40;
const ID_NEW_KEY: u16 = 41;
const ID_REPLACE: u16 = 42;
const ID_DEFAULT: u16 = 43;
const ID_ALL_DEFAULT: u16 = 44;
const ID_HINT: u16 = 45;

const KINDS: [StartKind; 4] = [
    StartKind::ThisPc,
    StartKind::Profile,
    StartKind::Desktop,
    StartKind::Folder,
];

/// 클라이언트 크기 (DIP).
const WIDTH_DIP: i32 = 560;
const HEIGHT_DIP: i32 = 560;

struct Dialog {
    hwnd: HWND,
    owner: HWND,
    draft: Settings,
    /// 단축키 목록 행 (동작, 순번).
    rows: Vec<(KeyAction, u8)>,
    _font: Option<GdiFont>,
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
    let draft = inner.state.borrow().settings.clone();
    if let Err(error) = create(inner.hwnd.get(), inner.dpi(), draft) {
        log_warn!("설정 창을 열지 못했습니다: {error}");
    }
}

/// 주 메시지 루프: 설정 창 대화 키 (Tab · Enter · Esc) 처리했으면 `true`.
pub(crate) fn pre_translate(msg: &MSG) -> bool {
    let Some(hwnd) = DIALOG.with(|d| d.borrow().as_ref().map(|d| d.hwnd)) else {
        return false;
    };
    // SAFETY: 살아 있는 우리 설정 창, 지역 메시지.
    unsafe { IsDialogMessageW(hwnd, msg) }.as_bool()
}

fn create(owner: HWND, dpi: u32, draft: Settings) -> AppResult<()> {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    // SAFETY: 크기를 채운 지역 구조체.
    let _ = unsafe { InitCommonControlsEx(&icc) };
    register_class(CLASS, Some(dialog_proc), CS_HREDRAW | CS_VREDRAW)?;
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let ex = WS_EX_DLGMODALFRAME;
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
    build(hwnd, dpi, font.as_ref())?;
    let rows = key_rows(&draft.keys)
        .into_iter()
        .map(|(a, s, _, _)| (a, s))
        .collect();
    DIALOG.with(|d| {
        *d.borrow_mut() = Some(Dialog {
            hwnd,
            owner,
            draft,
            rows,
            _font: font,
        });
    });
    fill(hwnd);
    // SAFETY: 우리 주 창 입력 막기 (모달), 설정 창 보이기 · 첫 컨트롤에 초점.
    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(item(hwnd, ID_RADIO_FIRST)));
    }
    Ok(())
}

/// 컨트롤 만들기 · 배치 (DIP 고정 배치).
fn build(hwnd: HWND, dpi: u32, font: Option<&GdiFont>) -> AppResult<()> {
    let s = |v: i32| scale(v, dpi);
    let button = |style: i32| WINDOW_STYLE(style as u32);
    let mut made: Vec<HWND> = Vec::new();
    let mut add = |class: &str,
                   label: &str,
                   style: WINDOW_STYLE,
                   ex: WINDOW_EX_STYLE,
                   id: u16,
                   (x, y, w, h): (i32, i32, i32, i32)|
     -> AppResult<HWND> {
        let child = create_window(
            class,
            label,
            WS_CHILD | WS_VISIBLE | style,
            ex,
            Some(hwnd),
            id,
        )?;
        // SAFETY: 방금 만든 우리 자식 창.
        let _ = unsafe { SetWindowPos(child, None, s(x), s(y), s(w), s(h), SWP_NOZORDER) };
        made.push(child);
        Ok(child)
    };
    let none = WINDOW_EX_STYLE::default();
    // 시작 위치.
    add(
        "Button",
        text(StrKey::SettingsStartGroup),
        button(BS_GROUPBOX),
        none,
        0,
        (12, 8, 536, 92),
    )?;
    let labels = [
        StrKey::StartThisPc,
        StrKey::StartProfile,
        StrKey::StartDesktop,
        StrKey::StartFolder,
    ];
    for (index, label) in labels.iter().enumerate() {
        let mut style = WS_TABSTOP | button(BS_AUTORADIOBUTTON);
        if index == 0 {
            style |= WS_GROUP;
        }
        let x = 24 + 128 * index as i32;
        add(
            "Button",
            text(*label),
            style,
            none,
            ID_RADIO_FIRST + index as u16,
            (x, 30, 124, 22),
        )?;
    }
    add(
        "Edit",
        "",
        WS_TABSTOP | WS_GROUP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        WS_EX_CLIENTEDGE,
        ID_FOLDER,
        (24, 62, 408, 24),
    )?;
    add(
        "Button",
        text(StrKey::SettingsBrowse),
        WS_TABSTOP | button(BS_PUSHBUTTON),
        none,
        ID_BROWSE,
        (440, 62, 96, 24),
    )?;
    // 실행 단축키.
    add(
        "Button",
        text(StrKey::LaunchGroup),
        button(BS_GROUPBOX),
        none,
        0,
        (12, 108, 536, 60),
    )?;
    add(
        "Button",
        text(StrKey::LaunchEnable),
        WS_TABSTOP | WS_GROUP | button(BS_AUTOCHECKBOX),
        none,
        ID_LAUNCH,
        (24, 132, 200, 24),
    )?;
    add(
        "Static",
        text(StrKey::LaunchCombo),
        WINDOW_STYLE::default(),
        none,
        0,
        (240, 135, 48, 20),
    )?;
    add(
        "Edit",
        "",
        WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        WS_EX_CLIENTEDGE,
        ID_COMBO,
        (292, 132, 160, 24),
    )?;
    // 단축키.
    add(
        "Button",
        text(StrKey::KeysGroup),
        button(BS_GROUPBOX),
        none,
        0,
        (12, 176, 536, 330),
    )?;
    let list = add(
        "SysListView32",
        "",
        WS_TABSTOP
            | WS_GROUP
            | WS_BORDER
            | WINDOW_STYLE(LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS),
        none,
        ID_KEYS,
        (24, 198, 512, 220),
    )?;
    add(
        "Static",
        text(StrKey::KeysNew),
        WINDOW_STYLE::default(),
        none,
        0,
        (24, 431, 48, 20),
    )?;
    add(
        "Edit",
        "",
        WS_TABSTOP | WS_GROUP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        WS_EX_CLIENTEDGE,
        ID_NEW_KEY,
        (76, 428, 140, 24),
    )?;
    add(
        "Button",
        text(StrKey::KeysReplace),
        WS_TABSTOP | button(BS_PUSHBUTTON),
        none,
        ID_REPLACE,
        (224, 428, 88, 24),
    )?;
    add(
        "Button",
        text(StrKey::KeysDefault),
        WS_TABSTOP | button(BS_PUSHBUTTON),
        none,
        ID_DEFAULT,
        (320, 428, 104, 24),
    )?;
    add(
        "Button",
        text(StrKey::KeysAllDefault),
        WS_TABSTOP | button(BS_PUSHBUTTON),
        none,
        ID_ALL_DEFAULT,
        (432, 428, 104, 24),
    )?;
    add(
        "Static",
        "",
        WINDOW_STYLE::default(),
        none,
        ID_HINT,
        (24, 460, 512, 40),
    )?;
    // 저장 · 취소.
    add(
        "Button",
        text(StrKey::SettingsSave),
        WS_TABSTOP | WS_GROUP | button(BS_DEFPUSHBUTTON),
        none,
        IDOK.0 as u16,
        (364, 520, 88, 28),
    )?;
    add(
        "Button",
        text(StrKey::SettingsCancel),
        WS_TABSTOP | button(BS_PUSHBUTTON),
        none,
        IDCANCEL.0 as u16,
        (460, 520, 88, 28),
    )?;

    if let Some(font) = font {
        for child in &made {
            // SAFETY: 우리 자식 창, 설정 창이 끝까지 보관하는 글꼴.
            unsafe { SendMessageW(*child, WM_SETFONT, Some(font.wparam()), Some(LPARAM(1))) };
        }
    }
    // 목록: 행 전체 선택 · 열 3개.
    // SAFETY: 우리 목록 창, 문서화된 메시지 · 지역 구조체.
    unsafe {
        let full = LVS_EX_FULLROWSELECT as isize;
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            Some(WPARAM(full as usize)),
            Some(LPARAM(full)),
        );
    }
    let columns = [
        (StrKey::KeysColumnAction, 220),
        (StrKey::KeysColumnContext, 130),
        (StrKey::KeysColumnKey, 140),
    ];
    for (index, (label, width)) in columns.iter().enumerate() {
        let mut label: Vec<u16> = text(*label).encode_utf16().chain([0]).collect();
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: s(*width),
            pszText: PWSTR(label.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: 우리 목록 창, 호출 동안 유효한 지역 구조체 · 문자열.
        unsafe {
            SendMessageW(
                list,
                LVM_INSERTCOLUMNW,
                Some(WPARAM(index)),
                Some(LPARAM(&column as *const _ as isize)),
            );
        }
    }
    Ok(())
}

fn item(hwnd: HWND, id: u16) -> HWND {
    // SAFETY: 우리 설정 창의 자식 ID.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), i32::from(id)) }
        .unwrap_or_default()
}

fn checked(hwnd: HWND, id: u16) -> bool {
    // SAFETY: 우리 단추 창.
    unsafe { SendMessageW(item(hwnd, id), BM_GETCHECK, None, None) }.0 == 1
}

fn set_checked(hwnd: HWND, id: u16, on: bool) {
    // SAFETY: 우리 단추 창.
    unsafe {
        SendMessageW(
            item(hwnd, id),
            BM_SETCHECK,
            Some(WPARAM(usize::from(on))),
            None,
        )
    };
}

/// 사본 → 컨트롤.
fn fill(hwnd: HWND) {
    let Some(draft) = DIALOG.with(|d| d.borrow().as_ref().map(|d| d.draft.clone())) else {
        return;
    };
    for (index, kind) in KINDS.iter().enumerate() {
        set_checked(
            hwnd,
            ID_RADIO_FIRST + index as u16,
            draft.start.kind == *kind,
        );
    }
    set_text(item(hwnd, ID_FOLDER), &draft.start.folder);
    set_checked(hwnd, ID_LAUNCH, draft.launch.enabled);
    set_text(item(hwnd, ID_COMBO), &draft.launch.combo.to_string());
    fill_keys(hwnd, &draft);
}

fn fill_keys(hwnd: HWND, draft: &Settings) {
    let list = item(hwnd, ID_KEYS);
    let selected = selected_row(hwnd);
    // SAFETY: 우리 목록 창.
    unsafe { SendMessageW(list, LVM_DELETEALLITEMS, None, None) };
    for (index, (action, _, contexts, key)) in key_rows(&draft.keys).into_iter().enumerate() {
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
            // SAFETY: 우리 목록 창, 호출 동안 유효한 지역 구조체 · 문자열.
            unsafe {
                SendMessageW(
                    list,
                    message,
                    Some(WPARAM(index)),
                    Some(LPARAM(&lv as *const _ as isize)),
                );
            }
        }
    }
    if let Some(row) = selected {
        let state = LVITEMW {
            stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0),
            ..Default::default()
        };
        // SAFETY: 우리 목록 창, 지역 구조체.
        unsafe {
            SendMessageW(
                list,
                LVM_SETITEMSTATE,
                Some(WPARAM(row)),
                Some(LPARAM(&state as *const _ as isize)),
            );
        }
    }
}

fn selected_row(hwnd: HWND) -> Option<usize> {
    // SAFETY: 우리 목록 창 (-1 부터 선택 항목 찾기).
    let index = unsafe {
        SendMessageW(
            item(hwnd, ID_KEYS),
            LVM_GETNEXTITEM,
            Some(WPARAM(usize::MAX)),
            Some(LPARAM(LVNI_SELECTED as isize)),
        )
    }
    .0;
    usize::try_from(index).ok()
}

fn hint(hwnd: HWND, message: &str) {
    set_text(item(hwnd, ID_HINT), message);
}

extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    guarded("설정 창", hwnd, msg, wparam, lparam, || match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if code == BN_CLICKED || lparam.0 == 0 {
                on_command(hwnd, id);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            close(None);
            LRESULT(0)
        }
        _ => default_proc(hwnd, msg, wparam, lparam),
    })
}

fn on_command(hwnd: HWND, id: u16) {
    match id {
        ID_BROWSE => browse(hwnd),
        ID_REPLACE => replace_key(hwnd),
        ID_DEFAULT => {
            let row = selected_row(hwnd)
                .and_then(|r| with_draft(|_, rows| rows.get(r).copied()).flatten());
            if let Some((action, slot)) = row {
                let name = action_name(action);
                with_draft(|d, _| d.keys.retain(|o| !(o.action == name && o.slot == slot)));
                refresh_keys(hwnd);
            }
        }
        ID_ALL_DEFAULT => {
            with_draft(|d, _| d.keys.clear());
            refresh_keys(hwnd);
        }
        id if id == IDOK.0 as u16 => save(hwnd),
        id if id == IDCANCEL.0 as u16 => close(None),
        _ => {}
    }
}

fn with_draft<R>(f: impl FnOnce(&mut Settings, &[(KeyAction, u8)]) -> R) -> Option<R> {
    DIALOG.with(|d| {
        let mut dialog = d.borrow_mut();
        let dialog = dialog.as_mut()?;
        Some(f(&mut dialog.draft, &dialog.rows))
    })
}

fn refresh_keys(hwnd: HWND) {
    if let Some(draft) = with_draft(|d, _| d.clone()) {
        fill_keys(hwnd, &draft);
    }
}

/// [바꾸기] (BR-G-20 ~ 22).
fn replace_key(hwnd: HWND) {
    let Some((action, slot)) =
        selected_row(hwnd).and_then(|r| with_draft(|_, rows| rows.get(r).copied()).flatten())
    else {
        return;
    };
    let typed = get_text(item(hwnd, ID_NEW_KEY));
    let Some(chord) = parse_chord(typed.trim()) else {
        hint(hwnd, text(StrKey::KeysRejected));
        return;
    };
    let conflicts =
        with_draft(|d, _| conflicts_with(&d.keys, action, slot, chord)).unwrap_or_default();
    if let Some((other, _)) = conflicts.first() {
        let message = text_with(
            StrKey::KeysConflict,
            &[&chord_text(chord), &action_label(*other)],
        );
        if !confirm(hwnd, &message) {
            return;
        }
    }
    with_draft(|d, _| {
        for (other, other_slot) in &conflicts {
            set_override(&mut d.keys, *other, *other_slot, None);
        }
        set_override(&mut d.keys, action, slot, Some(chord));
    });
    hint(hwnd, "");
    refresh_keys(hwnd);
}

fn confirm(hwnd: HWND, message: &str) -> bool {
    let body = HSTRING::from(message);
    let title = HSTRING::from(text(StrKey::Settings));
    // SAFETY: 우리 설정 창 소유 확인창, 지역 문자열.
    let answer = unsafe { MessageBoxW(Some(hwnd), &body, &title, MB_YESNO | MB_ICONWARNING) };
    answer == IDYES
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
        let folder = ID_RADIO_FIRST + 3;
        for index in 0..4u16 {
            set_checked(
                hwnd,
                ID_RADIO_FIRST + index,
                ID_RADIO_FIRST + index == folder,
            );
        }
    }
}

/// [저장]: 컨트롤 → 사본 검증 → `SettingsSaved`.
fn save(hwnd: HWND) {
    let kind = (0..4u16)
        .find(|i| checked(hwnd, ID_RADIO_FIRST + i))
        .map_or(StartKind::ThisPc, |i| KINDS[usize::from(i)]);
    let folder = get_text(item(hwnd, ID_FOLDER)).trim().to_owned();
    if kind == StartKind::Folder && folder.is_empty() {
        hint(hwnd, text(StrKey::StartFolderEmpty));
        return;
    }
    let enabled = checked(hwnd, ID_LAUNCH);
    let combo_text = get_text(item(hwnd, ID_COMBO));
    let combo = match combo_text.trim().parse::<HotkeyCombo>() {
        Ok(combo) => match combo.validate() {
            Ok(()) => combo,
            Err(error) => {
                hint(hwnd, &error.to_string());
                return;
            }
        },
        Err(error) => {
            hint(hwnd, &error.to_string());
            return;
        }
    };
    let saved = with_draft(|d, _| {
        d.start.kind = kind;
        d.start.folder = folder;
        d.launch.enabled = enabled;
        d.launch.combo = combo;
        d.clone()
    });
    close(saved);
}

/// 닫기: 주 창 입력 되살림 → 창 없앰 → (저장이면) `SettingsSaved`.
fn close(saved: Option<Settings>) {
    let Some(dialog) = DIALOG.with(|d| d.borrow_mut().take()) else {
        return;
    };
    // SAFETY: 우리 주 창 입력 되살림 (설정 창을 없애기 전, 초점이 주 창으로 돌아가게), 우리 설정 창 없앰.
    unsafe {
        let _ = EnableWindow(dialog.owner, true);
        let _ = SetForegroundWindow(dialog.owner);
        let _ = DestroyWindow(dialog.hwnd);
    }
    if let (Some(settings), Some(inner)) = (saved, app::current()) {
        app::dispatch(&inner, Command::SettingsSaved(Box::new(settings)));
    }
}
