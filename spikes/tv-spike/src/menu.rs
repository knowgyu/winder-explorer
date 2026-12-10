//! Classic shell context menu (S3, FR-04): build it for an item the way Explorer does, dump the
//! whole tree (lazily filled submenus included) with canonical verbs, record which modules the
//! handlers loaded, and show it on screen once for a capture.
//!
//! Signatures follow the context-menu API scout (windows 0.101.0, compile-verified).

use std::cell::RefCell;
use std::collections::HashSet;
use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, CMF_CANRENAME, CMF_EXPLORE, CMF_ITEMMENU, CMF_NORMAL, GCS_VERBW, IContextMenu, IContextMenu2,
    IContextMenu3, IShellItem,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, EndMenu, EnumThreadWindows, GetClassNameW, GetMenuItemCount, GetMenuItemInfoW,
    GetSubMenu, GetWindowRect, HMENU, IsWindowVisible, KillTimer, MENUITEMINFOW, MFS_DEFAULT, MFS_DISABLED,
    MFT_OWNERDRAW, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIIM_SUBMENU, SetTimer, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{BOOL, Interface, PSTR, PWSTR, Result};

use crate::sys;

const ID_FIRST: u32 = 1;
const ID_LAST: u32 = 0x7FFF;
/// Explorer's flags for a right-click on an item in the view (classic full menu, no Shift).
pub const FLAGS: u32 = CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME | CMF_ITEMMENU;
/// Timer id used while the menu is open (window procedure forwards it to on_capture_timer).
pub const TIMER_MENU_CAPTURE: usize = 4;

#[derive(Default)]
pub struct MenuReport {
    pub lines: Vec<String>,
    pub commands: usize,
    pub submenus: usize,
    pub separators: usize,
    pub verbs: Vec<String>,
    /// Modules that appeared in the process while the menu was built (path, outside SystemRoot?).
    pub new_modules: Vec<(String, bool)>,
}

pub fn context_menu(item: &IShellItem) -> Result<IContextMenu> {
    unsafe { item.BindToHandler(None, &BHID_SFUIObject) }
}

fn build(cm: &IContextMenu) -> Result<HMENU> {
    unsafe {
        let hmenu = CreatePopupMenu()?;
        // Raw HRESULT: the success code carries the id count.
        let hr = cm.QueryContextMenu(hmenu, 0, ID_FIRST, ID_LAST, FLAGS);
        if hr.is_err() {
            let _ = DestroyMenu(hmenu);
            return Err(hr.into());
        }
        Ok(hmenu)
    }
}

/// "Send to", "Open with" and similar submenus are filled only when their owner forwards
/// WM_INITMENUPOPUP; do it by hand before dumping.
fn populate(cm: &IContextMenu, hmenu: HMENU) {
    let cm3 = cm.cast::<IContextMenu3>().ok();
    let cm2 = cm.cast::<IContextMenu2>().ok();
    let count = unsafe { GetMenuItemCount(Some(hmenu)) };
    for pos in 0..count.max(0) {
        let sub = unsafe { GetSubMenu(hmenu, pos) };
        if sub.is_invalid() {
            continue;
        }
        let (w, l) = (WPARAM(sub.0 as usize), LPARAM(pos as isize));
        unsafe {
            if let Some(cm3) = &cm3 {
                let mut lres = LRESULT(0);
                let _ = cm3.HandleMenuMsg2(WM_INITMENUPOPUP, w, l, Some(&mut lres));
            } else if let Some(cm2) = &cm2 {
                let _ = cm2.HandleMenuMsg(WM_INITMENUPOPUP, w, l);
            }
        }
        populate(cm, sub);
    }
}

fn item_text(hmenu: HMENU, pos: u32) -> String {
    let mut mii = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STRING, ..Default::default() };
    if unsafe { GetMenuItemInfoW(hmenu, pos, true, &mut mii) }.is_err() || mii.cch == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; mii.cch as usize + 1];
    mii.dwTypeData = PWSTR(buf.as_mut_ptr());
    mii.cch = buf.len() as u32;
    if unsafe { GetMenuItemInfoW(hmenu, pos, true, &mut mii) }.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..mii.cch as usize])
}

/// Canonical verb of a command offset (GCS_VERBW: the PSTR buffer really holds UTF-16).
fn verb_of(cm: &IContextMenu, offset: u32) -> Option<String> {
    let mut buf = [0u16; 256];
    unsafe { cm.GetCommandString(offset as usize, GCS_VERBW, None, PSTR(buf.as_mut_ptr().cast::<u8>()), buf.len() as u32) }
        .ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len]))
}

fn dump(cm: &IContextMenu, hmenu: HMENU, depth: usize, report: &mut MenuReport) {
    let count = unsafe { GetMenuItemCount(Some(hmenu)) };
    let indent = "  ".repeat(depth);
    for pos in 0..count.max(0) as u32 {
        let mut mii = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_SUBMENU,
            ..Default::default()
        };
        if unsafe { GetMenuItemInfoW(hmenu, pos, true, &mut mii) }.is_err() {
            continue;
        }
        if mii.fType.contains(MFT_SEPARATOR) {
            report.separators += 1;
            continue;
        }
        let text = item_text(hmenu, pos).replace('&', "");
        let mut flags = String::new();
        if mii.fType.contains(MFT_OWNERDRAW) {
            flags.push_str(" [ownerdraw]");
        }
        if mii.fState.contains(MFS_DISABLED) {
            flags.push_str(" [disabled]");
        }
        if mii.fState.contains(MFS_DEFAULT) {
            flags.push_str(" [default]");
        }
        let sub = unsafe { GetSubMenu(hmenu, pos as i32) };
        if !sub.is_invalid() {
            report.submenus += 1;
            report.lines.push(format!("{indent}{text} >{flags}"));
            dump(cm, sub, depth + 1, report);
        } else {
            report.commands += 1;
            let verb = (ID_FIRST..=ID_LAST).contains(&mii.wID).then(|| verb_of(cm, mii.wID - ID_FIRST)).flatten();
            if let Some(v) = &verb {
                report.verbs.push(v.clone());
            }
            report.lines.push(format!("{indent}{text}{}{flags}", verb.map(|v| format!(" ({v})")).unwrap_or_default()));
        }
    }
}

/// Builds the menu without showing it and describes everything in it.
pub fn inspect(item: &IShellItem) -> Result<MenuReport> {
    let before: HashSet<String> = sys::loaded_modules().iter().map(|m| m.to_lowercase()).collect();
    let cm = context_menu(item)?;
    let hmenu = build(&cm)?;
    populate(&cm, hmenu);
    let mut report = MenuReport::default();
    dump(&cm, hmenu, 0, &mut report);
    let _ = unsafe { DestroyMenu(hmenu) };
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase() + "\\";
    report.new_modules = sys::loaded_modules()
        .into_iter()
        .filter(|m| !before.contains(&m.to_lowercase()))
        .map(|m| {
            let outside = !m.to_lowercase().starts_with(&windir);
            (m, outside)
        })
        .collect();
    Ok(report)
}

// ---------- showing the menu (owner window forwards menu messages while it is open) ----------

struct Active {
    cm3: Option<IContextMenu3>,
    cm2: Option<IContextMenu2>,
    capture: Option<PathBuf>,
    captured: Option<std::io::Result<()>>,
}

thread_local! {
    // Interface pointers are !Send: the menu being tracked lives on the UI thread only.
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Call first in the window procedure. Some(lres) = handled by the menu's handler.
pub fn wndproc_hook(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    // Clone the interfaces out first: the handler may pump messages and re-enter here.
    let (cm3, cm2) = ACTIVE.with(|a| a.try_borrow().ok()?.as_ref().map(|a| (a.cm3.clone(), a.cm2.clone())))?;
    unsafe {
        if let Some(cm3) = cm3 {
            let mut lres = LRESULT(0);
            cm3.HandleMenuMsg2(msg, wparam, lparam, Some(&mut lres)).ok()?;
            return Some(lres);
        }
        if let Some(cm2) = cm2 {
            if msg == WM_MENUCHAR {
                return None;
            }
            cm2.HandleMenuMsg(msg, wparam, lparam).ok()?;
            return Some(LRESULT(if msg == WM_INITMENUPOPUP { 0 } else { 1 }));
        }
    }
    None
}

unsafe extern "system" fn collect_menu_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut Vec<RECT> passed by on_capture_timer, alive for the whole call.
    let rects = unsafe { &mut *(lparam.0 as *mut Vec<RECT>) };
    let mut class = [0u16; 16];
    let n = unsafe { GetClassNameW(hwnd, &mut class) };
    if n > 0 && String::from_utf16_lossy(&class[..n as usize]) == "#32768" && unsafe { IsWindowVisible(hwnd) }.as_bool() {
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
            rects.push(rc);
        }
    }
    BOOL(1)
}

/// TIMER_MENU_CAPTURE fired inside the menu's modal loop: capture the open menu windows of this
/// thread (union rect, shadows included), then close the menu.
pub fn on_capture_timer(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_MENU_CAPTURE);
    }
    let path = ACTIVE.with(|a| a.borrow().as_ref().and_then(|a| a.capture.clone()));
    let mut rects: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(collect_menu_window), LPARAM(&mut rects as *mut Vec<RECT> as isize));
    }
    let result = match (path, rects.is_empty()) {
        (Some(path), false) => {
            let union = rects.iter().fold(rects[0], |u, r| RECT {
                left: u.left.min(r.left),
                top: u.top.min(r.top),
                right: u.right.max(r.right),
                bottom: u.bottom.max(r.bottom),
            });
            let padded = RECT { left: union.left - 8, top: union.top - 8, right: union.right + 12, bottom: union.bottom + 12 };
            sys::capture_screen_rect(padded).and_then(|img| img.write_bmp(&path))
        }
        (None, _) => Err(std::io::Error::other("no capture path")),
        (_, true) => Err(std::io::Error::other("menu window (#32768) not found")),
    };
    ACTIVE.with(|a| {
        if let Some(a) = a.borrow_mut().as_mut() {
            a.captured = Some(result);
        }
    });
    unsafe {
        let _ = EndMenu();
    }
}

/// Shows the classic menu of `item` at `pt` (screen), captures it after `delay_ms` into `path`,
/// closes it without running any command. Returns the capture result.
pub fn show_and_capture(hwnd: HWND, item: &IShellItem, pt: POINT, delay_ms: u32, path: PathBuf) -> std::io::Result<()> {
    let cm = context_menu(item).map_err(std::io::Error::other)?;
    let hmenu = build(&cm).map_err(std::io::Error::other)?;
    ACTIVE.with(|a| {
        *a.borrow_mut() = Some(Active {
            cm3: cm.cast::<IContextMenu3>().ok(),
            cm2: cm.cast::<IContextMenu2>().ok(),
            capture: Some(path),
            captured: None,
        })
    });
    let picked = unsafe {
        SetTimer(Some(hwnd), TIMER_MENU_CAPTURE, delay_ms, None);
        TrackPopupMenuEx(hmenu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, pt.x, pt.y, hwnd, None)
    };
    let captured = ACTIVE.with(|a| a.borrow_mut().take().and_then(|a| a.captured));
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_MENU_CAPTURE);
        let _ = DestroyMenu(hmenu);
    }
    if picked.0 != 0 {
        // Never expected: EndMenu cancels. Do not invoke anything.
        return Err(std::io::Error::other(format!("menu returned command {} (not invoked)", picked.0)));
    }
    captured.unwrap_or_else(|| Err(std::io::Error::other("menu closed before the capture timer")))
}
