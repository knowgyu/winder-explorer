//! IFileOperation for S5 / TV-06: recycle with or without FOFX_ADDUNDORECORD, catch the Recycle Bin
//! item from IFileOperationProgressSink::PostDeleteItem, restore it ("undelete" verb or a move back),
//! permanently delete leftovers. Signatures follow the file-op API scout (windows 0.101.0).
//!
//! The sink must be Send + Sync (windows-core 0.101): it keeps the Recycle Bin item as absolute PIDL
//! bytes under a Mutex, and the item is recreated with SHCreateItemFromIDList when needed.

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Mutex;

use windows::Win32::Foundation::{E_ABORT, HWND};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, FILEOPERATION_FLAGS, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_SILENT, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE,
    FOLDERID_RecycleBinFolder, FileOperation, GCS_VERBW, IContextMenu, IEnumShellItems, IFileOperation,
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, ILGetSize, IShellItem, KF_FLAG_DEFAULT,
    SHCreateItemFromIDList, SHGetIDListFromObject, SHGetKnownFolderItem, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL};
use windows::core::{ComObject, HRESULT, HSTRING, PCSTR, PCWSTR, PSTR, Ref, Result, implement, s};

/// What PostDeleteItem reported for one item.
#[derive(Clone, Debug)]
pub struct Deleted {
    pub hr: HRESULT,
    /// Absolute PIDL bytes of the Recycle Bin item; None = deleted permanently (nothing to restore).
    pub bin_pidl: Option<Vec<u8>>,
}

fn pidl_bytes(item: &IShellItem) -> Option<Vec<u8>> {
    unsafe {
        let pidl = SHGetIDListFromObject(item).ok()?;
        let size = ILGetSize(Some(pidl as *const ITEMIDLIST)) as usize;
        let bytes = std::slice::from_raw_parts(pidl as *const u8, size).to_vec();
        CoTaskMemFree(Some(pidl as *const c_void));
        Some(bytes)
    }
}

/// Recreates the item from absolute PIDL bytes (the bytes include the terminating zero cb).
pub fn item_from_pidl(bytes: &[u8]) -> Result<IShellItem> {
    unsafe { SHCreateItemFromIDList(bytes.as_ptr() as *const ITEMIDLIST) }
}

#[implement(IFileOperationProgressSink)]
#[derive(Default)]
struct DeleteSink {
    deleted: Mutex<Vec<Deleted>>,
}

impl IFileOperationProgressSink_Impl for DeleteSink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hrresult: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>, _psznewname: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        _hrrename: HRESULT,
        _psinewlycreated: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>, _psidestinationfolder: Ref<IShellItem>, _psznewname: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        _hrmove: HRESULT,
        _psinewlycreated: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>, _psidestinationfolder: Ref<IShellItem>, _psznewname: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<IShellItem>,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        _hrcopy: HRESULT,
        _psinewlycreated: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _dwflags: u32, _psiitem: Ref<IShellItem>, hrdelete: HRESULT, psinewlycreated: Ref<IShellItem>) -> Result<()> {
        // Borrowed for this call only: keep the PIDL bytes, not the interface.
        let bin_pidl = psinewlycreated.as_ref().and_then(pidl_bytes);
        if let Ok(mut d) = self.deleted.lock() {
            d.push(Deleted { hr: hrdelete, bin_pidl });
        }
        Ok(())
    }
    fn PreNewItem(&self, _dwflags: u32, _psidestinationfolder: Ref<IShellItem>, _psznewname: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: Ref<IShellItem>,
        _psznewname: &PCWSTR,
        _psztemplatename: &PCWSTR,
        _dwfileattributes: u32,
        _hrnew: HRESULT,
        _psinewitem: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _iworktotal: u32, _iworksofar: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// Undo-related flags of one recycle call (S5 compares them).
#[derive(Clone, Copy, Debug)]
pub struct UndoFlags {
    /// FOF_ALLOWUNDO: keep undo information.
    pub allow_undo: bool,
    /// FOFX_ADDUNDORECORD: add the operation to the undo stack as a user action.
    pub add_record: bool,
}

/// Sends `items` to the Recycle Bin without UI (FOFX_RECYCLEONDELETE). Returns what PostDeleteItem
/// reported, in order.
pub fn recycle(owner: HWND, items: &[IShellItem], undo: UndoFlags) -> Result<Vec<Deleted>> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        let mut flags: FILEOPERATION_FLAGS = FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOFX_RECYCLEONDELETE;
        if undo.allow_undo {
            flags |= FOF_ALLOWUNDO;
        }
        if undo.add_record {
            flags |= FOFX_ADDUNDORECORD;
        }
        op.SetOperationFlags(flags)?;
        let sink = ComObject::new(DeleteSink::default());
        let cookie = op.Advise(sink.as_interface::<IFileOperationProgressSink>())?;
        let performed = items.iter().try_for_each(|i| op.DeleteItem(i, None)).and_then(|()| op.PerformOperations());
        let aborted = op.GetAnyOperationsAborted().map(|b| b.as_bool()).unwrap_or(false);
        let _ = op.Unadvise(cookie); // always, before propagating the error
        performed?;
        if aborted {
            return Err(E_ABORT.into());
        }
        Ok(sink.deleted.lock().map(|d| d.clone()).unwrap_or_default())
    }
}

/// Permanently deletes `item` (no FOF_ALLOWUNDO, no recycle): used to purge test leftovers from the
/// Recycle Bin.
pub fn delete_permanently(owner: HWND, item: &IShellItem) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        op.SetOperationFlags(FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI)?;
        op.DeleteItem(item, None)?;
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
}

/// File-system path of an item (for a recycled file: C:\$Recycle.Bin\<SID>\$Rxxxxxx.ext).
pub fn fs_path(item: &IShellItem) -> Option<String> {
    crate::host::display_name(item, SIGDN_FILESYSPATH).ok()
}

/// The Recycle Bin namespace entry (the one whose menu has "Restore") whose data file is `r_path`.
/// PostDeleteItem hands out the physical $R file in $Recycle.Bin, not this entry (observed in S5).
pub fn find_bin_entry(r_path: &str) -> Option<IShellItem> {
    unsafe {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None).ok()?;
        let items: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems).ok()?;
        loop {
            let mut slot = [None];
            let mut fetched = 0u32;
            items.Next(&mut slot, Some(&mut fetched)).ok()?;
            if fetched == 0 {
                return None;
            }
            if let Some(entry) = slot[0].take()
                && fs_path(&entry).is_some_and(|p| p.eq_ignore_ascii_case(r_path))
            {
                return Some(entry);
            }
        }
    }
}

/// $I (deletion info: original path, date) file that pairs with a $R data file.
pub fn info_file_for(r_path: &str) -> Option<String> {
    let (dir, name) = r_path.rsplit_once('\\')?;
    let rest = name.strip_prefix("$R")?;
    Some(format!("{dir}\\$I{rest}"))
}

/// Command offset whose canonical verb is `verb` (ids 1..=count after QueryContextMenu).
fn find_verb_offset(cm: &IContextMenu, max_id: u32, verb: &str) -> Option<u32> {
    (0..max_id).find(|&offset| {
        let mut buf = [0u16; 128];
        let ok = unsafe {
            cm.GetCommandString(offset as usize, GCS_VERBW, None, PSTR(buf.as_mut_ptr().cast::<u8>()), buf.len() as u32)
        }
        .is_ok();
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        ok && String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case(verb)
    })
}

/// Recycle Bin "Restore": the item's context menu command whose canonical verb is "undelete" (puts the
/// file back at its original path). Tries the string verb, then the command offset of that verb.
/// Returns how it was invoked.
pub fn restore_by_verb(owner: HWND, bin_item: &IShellItem) -> Result<&'static str> {
    unsafe {
        let cm: IContextMenu = bin_item.BindToHandler(None, &BHID_SFUIObject)?;
        let hmenu = CreatePopupMenu()?;
        let invoked = (|| -> Result<&'static str> {
            // Many handlers only accept a verb after QueryContextMenu; the success code is the id count.
            let hr = cm.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL);
            hr.ok()?;
            let ids = (hr.0 as u32) & 0xFFFF;
            let by_string = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: owner,
                lpVerb: s!("undelete"),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let first = cm.InvokeCommand(&by_string);
            if first.is_ok() {
                return Ok("문자열 동사");
            }
            let offset = find_verb_offset(&cm, ids.max(1), "undelete").ok_or_else(|| {
                windows::core::Error::new(first.clone().unwrap_err().code(), format!("문자열 동사 실패 ({first:?}), undelete 명령 없음 (id {ids}개)"))
            })?;
            let by_offset = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: owner,
                lpVerb: PCSTR(offset as usize as *const u8), // MAKEINTRESOURCEA(offset)
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            cm.InvokeCommand(&by_offset)?;
            Ok("명령 위치 (문자열 동사 실패)")
        })();
        let _ = DestroyMenu(hmenu);
        invoked
    }
}

/// Restore by moving the Recycle Bin item into `dest_folder` under its original `name`
/// (IFileOperation, so a product could show progress / add undo the same way as other operations).
pub fn restore_by_move(owner: HWND, bin_item: &IShellItem, dest_folder: &IShellItem, name: &str) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOF_SILENT | FOF_NOERRORUI | FOF_NOCONFIRMATION)?;
        op.MoveItem(bin_item, dest_folder, &HSTRING::from(name), None)?;
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
}
