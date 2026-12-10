//! COM event sinks (S3): IExplorerBrowserEvents (navigation timing, callback panic test) and
//! INameSpaceTreeControlEvents (tree selection -> view navigation).
//!
//! windows-core 0.101 requires #[implement] types to be Send + Sync, so the sinks hold only atomics
//! and the window handle as an integer, and talk to the window by posting messages. Every callback
//! body runs under catch_unwind: a panic unwinding out of the extern "system" shim would abort the
//! process (NFR-08: log it, return E_FAIL, keep running).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};

use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, HWND, LPARAM, S_FALSE, WPARAM};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IContextMenu, IExplorerBrowserEvents_Impl, INameSpaceTreeControlEvents_Impl, IShellItem, IShellItemArray,
    IShellView,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{BOOL, Error, GUID, PWSTR, Ref, Result, implement};

use crate::{record, sys};

/// Posted after every completed navigation (lParam unused).
pub const WM_APP_NAV_COMPLETE: u32 = WM_APP + 2;
/// Posted when the tree selection changes; the window reads the selection itself.
/// wParam = 1 when the change follows user input (click / key), 0 for the tree's own selection
/// (it selects its root by itself after start-up).
pub const WM_APP_TREE_SELECTED: u32 = WM_APP + 3;

fn post(hwnd: isize, msg: u32, wparam: usize) {
    if hwnd != 0 {
        let hwnd = HWND(hwnd as *mut c_void);
        let _ = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wparam), LPARAM(0)) };
    }
}

/// A selection change counts as the user's when a click or key reached the tree this recently
/// (the tree reports keyboard selection changes about 0.5 s late, S3).
const USER_INPUT_WINDOW_TICKS: u64 = 20_000_000; // 2 s in 100 ns FILETIME ticks

/// Runs a callback body; a panic is logged and becomes E_FAIL instead of unwinding into the shell.
fn guarded(name: &str, panics: &AtomicU32, body: impl FnOnce() -> Result<()>) -> Result<()> {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(result) => result,
        Err(_) => {
            panics.fetch_add(1, Ordering::SeqCst);
            record::log(format_args!("ERROR callback panic caught in {name}: returned E_FAIL, process continues"));
            Err(E_FAIL.into())
        }
    }
}

// ---------- IExplorerBrowserEvents ----------

#[implement(windows::Win32::UI::Shell::IExplorerBrowserEvents)]
#[derive(Default)]
pub struct BrowserEvents {
    pub hwnd: AtomicIsize,
    pub completed: AtomicU32,
    pub failed: AtomicU32,
    /// FILETIME ticks of the first / latest OnNavigationComplete.
    pub first_complete: AtomicU64,
    pub last_complete: AtomicU64,
    /// Next OnNavigationComplete panics on purpose (S3 callback panic test).
    pub panic_armed: AtomicBool,
    pub panics: AtomicU32,
}

impl IExplorerBrowserEvents_Impl for BrowserEvents_Impl {
    fn OnNavigationPending(&self, _pidlfolder: *const ITEMIDLIST) -> Result<()> {
        Ok(()) // let the navigation proceed
    }

    fn OnViewCreated(&self, _psv: Ref<IShellView>) -> Result<()> {
        Ok(())
    }

    fn OnNavigationComplete(&self, _pidlfolder: *const ITEMIDLIST) -> Result<()> {
        guarded("OnNavigationComplete", &self.panics, || {
            let now = sys::now_filetime();
            let _ = self.first_complete.compare_exchange(0, now, Ordering::SeqCst, Ordering::SeqCst);
            self.last_complete.store(now, Ordering::SeqCst);
            self.completed.fetch_add(1, Ordering::SeqCst);
            if self.panic_armed.swap(false, Ordering::SeqCst) {
                panic!("intentional panic in OnNavigationComplete (S3, NFR-08 test)");
            }
            post(self.hwnd.load(Ordering::SeqCst), WM_APP_NAV_COMPLETE, 0);
            Ok(())
        })
    }

    fn OnNavigationFailed(&self, _pidlfolder: *const ITEMIDLIST) -> Result<()> {
        self.failed.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

// ---------- INameSpaceTreeControlEvents ----------

#[implement(windows::Win32::UI::Shell::INameSpaceTreeControlEvents)]
#[derive(Default)]
pub struct TreeEvents {
    pub hwnd: AtomicIsize,
    pub selections: AtomicU32,
    pub panics: AtomicU32,
    /// FILETIME ticks of the last click or key the tree reported (OnItemClick / OnKeyboardInput).
    pub last_input: AtomicU64,
}

/// "Not handled, do the default processing" (SDK sample return value for click / keyboard events).
fn s_false() -> Error {
    Error::from_hresult(S_FALSE)
}

fn not_impl() -> Error {
    Error::from_hresult(E_NOTIMPL)
}

impl INameSpaceTreeControlEvents_Impl for TreeEvents_Impl {
    fn OnItemClick(&self, _psi: Ref<IShellItem>, _nstcehittest: u32, _nstceclicktype: u32) -> Result<()> {
        self.last_input.store(sys::now_filetime(), Ordering::SeqCst);
        Err(s_false())
    }
    fn OnPropertyItemCommit(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Err(s_false())
    }
    fn OnItemStateChanging(&self, _psi: Ref<IShellItem>, _nstcismask: u32, _nstcisstate: u32) -> Result<()> {
        Ok(())
    }
    fn OnItemStateChanged(&self, _psi: Ref<IShellItem>, _nstcismask: u32, _nstcisstate: u32) -> Result<()> {
        Ok(())
    }
    fn OnSelectionChanged(&self, _psiaselection: Ref<IShellItemArray>) -> Result<()> {
        guarded("OnSelectionChanged", &self.panics, || {
            self.selections.fetch_add(1, Ordering::SeqCst);
            let input = self.last_input.load(Ordering::SeqCst);
            let user = input != 0 && sys::now_filetime().saturating_sub(input) <= USER_INPUT_WINDOW_TICKS;
            post(self.hwnd.load(Ordering::SeqCst), WM_APP_TREE_SELECTED, user as usize);
            Ok(())
        })
    }
    fn OnKeyboardInput(&self, _umsg: u32, _wparam: WPARAM, _lparam: LPARAM) -> Result<()> {
        self.last_input.store(sys::now_filetime(), Ordering::SeqCst);
        Err(s_false())
    }
    fn OnBeforeExpand(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnAfterExpand(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnBeginLabelEdit(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnEndLabelEdit(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnGetToolTip(&self, _psi: Ref<IShellItem>, _psztip: PWSTR, _cchtip: i32) -> Result<()> {
        Err(not_impl())
    }
    fn OnBeforeItemDelete(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Err(not_impl())
    }
    fn OnItemAdded(&self, _psi: Ref<IShellItem>, _fisroot: BOOL) -> Result<()> {
        Err(not_impl())
    }
    fn OnItemDeleted(&self, _psi: Ref<IShellItem>, _fisroot: BOOL) -> Result<()> {
        Err(not_impl())
    }
    fn OnBeforeContextMenu(&self, _psi: Ref<IShellItem>, _riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        if !ppv.is_null() {
            // SAFETY: the control passes a valid out pointer or null.
            unsafe { *ppv = std::ptr::null_mut() };
        }
        Err(not_impl())
    }
    fn OnAfterContextMenu(
        &self,
        _psi: Ref<IShellItem>,
        _pcmin: Ref<IContextMenu>,
        _riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        if !ppv.is_null() {
            // SAFETY: as above.
            unsafe { *ppv = std::ptr::null_mut() };
        }
        Err(not_impl())
    }
    fn OnBeforeStateImageChange(&self, _psi: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnGetDefaultIconIndex(&self, _psi: Ref<IShellItem>, _pidefaulticon: *mut i32, _piopenicon: *mut i32) -> Result<()> {
        Err(not_impl())
    }
}
