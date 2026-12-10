//! IExplorerBrowser (default view) and INameSpaceTreeControl (folder tree) hosting.
//!
//! Event sinks (events.rs) are advised before the first navigation / root insertion: the first
//! BrowseToIDList of IExplorerBrowser completes synchronously, inside the call.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT, S_OK};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::UI::Shell::{
    EBO_NOBORDER, ExplorerBrowser, FOLDERID_ComputerFolder, FOLDERSETTINGS, FVM_DETAILS, IExplorerBrowser,
    IExplorerBrowserEvents, IFolderView, IFolderView2, IInputObject, INameSpaceTreeControl,
    INameSpaceTreeControlEvents, IShellItem, IShellView, KF_FLAG_DEFAULT, NSTCGNI_CHILD, NSTCGNI_NEXT,
    NSTCIS_SELECTED, NSTCRS_EXPANDED, NSTCS_AUTOHSCROLL, NSTCS_FADEINOUTEXPANDOS, NSTCS_HASEXPANDOS,
    NSTCS_SHOWSELECTIONALWAYS, NSTCS_SINGLECLICKEXPAND, NSTCS_TABSTOP, NamespaceTreeControl, SBSP_ABSOLUTE,
    SHCONTF_FOLDERS, SHCreateItemFromParsingName, SHGetKnownFolderIDList, SHGetKnownFolderItem, SHParseDisplayName, SIGDN,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SVGIO_ALLVIEW,
    SVSI_DESELECTOTHERS, SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT, SVUIA_ACTIVATE_FOCUS,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::WindowsAndMessaging::MSG;
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result};

// ---------- default view ----------

/// Creates the browser as a child of `parent`, advises `sink`, then navigates to This PC.
/// Returns the browser and the Advise cookie.
pub fn create_browser(parent: HWND, rc: RECT, sink: &IExplorerBrowserEvents) -> Result<(IExplorerBrowser, u32)> {
    create_browser_at(parent, rc, sink, &FOLDERID_ComputerFolder)
}

/// Same as create_browser, navigating to the known folder `folder`.
pub fn create_browser_at(
    parent: HWND,
    rc: RECT,
    sink: &IExplorerBrowserEvents,
    folder: &GUID,
) -> Result<(IExplorerBrowser, u32)> {
    create_browser_with(parent, rc, sink, || unsafe { SHGetKnownFolderIDList(folder, KF_FLAG_DEFAULT.0 as u32, None) })
}

/// Same as create_browser, navigating to a file-system path (S4: NFR-04's 1,000-item folder).
pub fn create_browser_path(parent: HWND, rc: RECT, sink: &IExplorerBrowserEvents, path: &str) -> Result<(IExplorerBrowser, u32)> {
    create_browser_with(parent, rc, sink, || unsafe {
        let mut pidl = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path), None, &mut pidl, 0, None)?;
        Ok(pidl)
    })
}

/// The first navigation (to the PIDL `first`) completes inside this call.
fn create_browser_with(
    parent: HWND,
    rc: RECT,
    sink: &IExplorerBrowserEvents,
    first: impl FnOnce() -> Result<*mut ITEMIDLIST>,
) -> Result<(IExplorerBrowser, u32)> {
    unsafe {
        let eb: IExplorerBrowser = CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
        eb.SetOptions(EBO_NOBORDER)?;
        // FOLDERSETTINGS fields are plain u32 in 0.101.
        let fs = FOLDERSETTINGS { ViewMode: FVM_DETAILS.0 as u32, fFlags: 0 };
        eb.Initialize(parent, &rc, Some(&fs))?;
        let cookie = match eb.Advise(sink) {
            Ok(c) => c,
            Err(e) => {
                let _ = eb.Destroy();
                return Err(e);
            }
        };
        let pidl = match first() {
            Ok(p) => p,
            Err(e) => {
                let _ = eb.Unadvise(cookie);
                let _ = eb.Destroy();
                return Err(e);
            }
        };
        let nav = eb.BrowseToIDList(pidl, SBSP_ABSOLUTE);
        CoTaskMemFree(Some(pidl as *const c_void));
        if let Err(e) = nav {
            let _ = eb.Unadvise(cookie);
            let _ = eb.Destroy();
            return Err(e);
        }
        Ok((eb, cookie))
    }
}

pub fn resize_browser(eb: &IExplorerBrowser, rc: RECT) {
    let _ = unsafe { eb.SetRect(None, rc) };
}

/// Unadvise first (the browser holds a reference to the sink), then Destroy.
pub fn destroy_browser(eb: &IExplorerBrowser, cookie: u32) {
    unsafe {
        let _ = eb.Unadvise(cookie);
        let _ = eb.Destroy();
    }
}

pub fn browse_to(eb: &IExplorerBrowser, item: &IShellItem) -> Result<()> {
    unsafe { eb.BrowseToObject(item, SBSP_ABSOLUTE) }
}

pub fn item_from_path(path: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

pub fn this_pc() -> Result<IShellItem> {
    unsafe { SHGetKnownFolderItem(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) }
}

/// Item count of the current view; None while there is no view. Cheap enough to call after every
/// message until the first items appear.
pub fn item_count(eb: &IExplorerBrowser) -> Option<i32> {
    unsafe {
        let fv: IFolderView = eb.GetCurrentView().ok()?;
        fv.ItemCount(SVGIO_ALLVIEW).ok()
    }
}

/// (item count, current folder parsing name) once the view exists.
pub fn view_state(eb: &IExplorerBrowser) -> Option<(i32, String)> {
    unsafe {
        let fv: IFolderView = eb.GetCurrentView().ok()?;
        let count = fv.ItemCount(SVGIO_ALLVIEW).ok()?;
        let folder: IShellItem = fv.GetFolder().ok()?;
        Some((count, display_name(&folder, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default()))
    }
}

/// Parent-relative names of the items in the current view (e.g. "a.txt").
pub fn view_item_names(eb: &IExplorerBrowser) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let Ok(fv) = eb.GetCurrentView::<IFolderView2>() else {
            return names;
        };
        let count = fv.ItemCount(SVGIO_ALLVIEW).unwrap_or(0);
        for i in 0..count {
            if let Ok(item) = fv.GetItem::<IShellItem>(i) {
                names.push(display_name(&item, SIGDN_PARENTRELATIVEPARSING).unwrap_or_default());
            }
        }
    }
    names
}

/// Selects exactly the item named `name` (parent-relative parsing name), focused and visible.
pub fn select_view_item(eb: &IExplorerBrowser, name: &str) -> bool {
    let Some(index) = view_item_names(eb).iter().position(|n| n.eq_ignore_ascii_case(name)) else {
        return false;
    };
    // _SVSIF has no BitOr: combine the inner values, the method takes u32.
    let flags = (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0) as u32;
    unsafe { eb.GetCurrentView::<IFolderView>().and_then(|fv| fv.SelectItem(index as i32, flags)) }.is_ok()
}

/// UI-activates the view with keyboard focus. Returns the view window.
pub fn focus_view(eb: &IExplorerBrowser) -> Option<HWND> {
    unsafe {
        let sv: IShellView = eb.GetCurrentView().ok()?;
        let _ = sv.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32);
        sv.GetWindow().ok()
    }
}

/// Window of the current shell view (the DefView), for focus handling.
pub fn view_window(eb: &IExplorerBrowser) -> Option<HWND> {
    unsafe {
        let sv: IShellView = eb.GetCurrentView().ok()?;
        sv.GetWindow().ok()
    }
}

/// Keyboard accelerators (F2, Del, Ctrl+C ...) must reach the hosted view through
/// IInputObject::TranslateAcceleratorIO. The Result wrappers fold S_FALSE into Ok, so the raw
/// vtable is used to tell "has focus / translated" (S_OK) from "no" (S_FALSE).
pub fn forward_accelerator(eb: &IExplorerBrowser, msg: &MSG) -> bool {
    let Ok(io) = eb.cast::<IInputObject>() else {
        return false;
    };
    unsafe {
        let vt = io.vtable();
        if (vt.HasFocusIO)(io.as_raw()) != S_OK {
            return false;
        }
        (vt.TranslateAcceleratorIO)(io.as_raw(), msg) == S_OK
    }
}

// ---------- folder tree ----------

/// Creates the tree as a child of `parent`, advises `sink`, adds This PC as an expanded root.
/// Returns the tree, the TreeAdvise cookie and the tree window.
pub fn create_tree(
    parent: HWND,
    rc: RECT,
    sink: &INameSpaceTreeControlEvents,
) -> Result<(INameSpaceTreeControl, u32, HWND)> {
    unsafe {
        let nstc: INameSpaceTreeControl = CoCreateInstance(&NamespaceTreeControl, None, CLSCTX_INPROC_SERVER)?;
        // _NSTCSTYLE has no BitOr: combine the inner values, the method takes u32.
        let style = (NSTCS_HASEXPANDOS.0
            | NSTCS_FADEINOUTEXPANDOS.0
            | NSTCS_AUTOHSCROLL.0
            | NSTCS_SHOWSELECTIONALWAYS.0
            | NSTCS_SINGLECLICKEXPAND.0
            | NSTCS_TABSTOP.0) as u32;
        nstc.Initialize(parent, &rc, style)?;
        let cookie = nstc.TreeAdvise(sink)?;
        let root = this_pc()?;
        nstc.AppendRoot(&root, SHCONTF_FOLDERS.0 as u32, NSTCRS_EXPANDED.0 as u32, None)?;
        let hwnd = nstc.cast::<IOleWindow>()?.GetWindow()?;
        Ok((nstc, cookie, hwnd))
    }
}

/// TreeUnadvise before the tree is released (the control holds a reference to the sink).
pub fn release_tree(nstc: &INameSpaceTreeControl, cookie: u32) {
    let _ = unsafe { nstc.TreeUnadvise(cookie) };
}

/// First selected tree item, if any.
pub fn tree_selection(nstc: &INameSpaceTreeControl) -> Option<IShellItem> {
    unsafe {
        let items = nstc.GetSelectedItems().ok()?;
        if items.GetCount().ok()? == 0 {
            return None;
        }
        items.GetItemAt(0).ok()
    }
}

/// Selects `item` in the tree as a click would (fires OnSelectionChanged).
pub fn select_in_tree(nstc: &INameSpaceTreeControl, item: &IShellItem) -> Result<()> {
    unsafe {
        nstc.SetItemState(item, NSTCIS_SELECTED.0 as u32, NSTCIS_SELECTED.0 as u32)?;
        nstc.EnsureItemVisible(item)
    }
}

/// Loaded children of the first root (This PC), in tree order.
pub fn root_children(nstc: &INameSpaceTreeControl) -> Vec<IShellItem> {
    let mut out = Vec::new();
    unsafe {
        let Ok(roots) = nstc.GetRootItems() else {
            return out;
        };
        let Ok(root) = roots.GetItemAt(0) else {
            return out;
        };
        // GetNextItem walks only the items the tree has loaded; Err = no more items.
        let mut next = nstc.GetNextItem(&root, NSTCGNI_CHILD);
        while let Ok(item) = next {
            next = nstc.GetNextItem(&item, NSTCGNI_NEXT);
            out.push(item);
        }
    }
    out
}

/// (root count, first root name, child count of the first root, first child names).
pub fn tree_state(nstc: &INameSpaceTreeControl) -> Option<(u32, String, usize, Vec<String>)> {
    unsafe {
        let roots = nstc.GetRootItems().ok()?;
        let count = roots.GetCount().ok()?;
        let root = roots.GetItemAt(0).ok()?;
        let root_name = display_name(&root, SIGDN_NORMALDISPLAY).unwrap_or_default();
        let children = root_children(nstc);
        let names = children.iter().take(8).map(|i| display_name(i, SIGDN_NORMALDISPLAY).unwrap_or_default());
        Some((count, root_name, children.len(), names.collect()))
    }
}

// ---------- shell item helpers ----------

pub fn display_name(item: &IShellItem, kind: SIGDN) -> Result<String> {
    unsafe {
        let p: PWSTR = item.GetDisplayName(kind)?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.0 as *const c_void)); // callee-allocated: caller frees
        Ok(text?)
    }
}

pub fn parsing_name(item: &IShellItem) -> String {
    display_name(item, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default()
}
