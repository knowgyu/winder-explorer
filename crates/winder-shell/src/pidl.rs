//! PIDL (`ItemId`) 소유 · 변환 (리뷰 M6: 셸 항목 = 절대 PIDL 바이트, 가상 항목도 재파싱 없이 왕복).
//!
//! [`Pidl`] = `CoTaskMemAlloc` 블록을 소유한 절대 (또는 상대) PIDL. `ItemId` 바이트는 셸에 넘기기 전에
//! 모양을 검사한다 ([`is_well_formed`]: `cb` 연결이 길이 안에서 끝 표시 0 으로 끝나는지). 항목 이름 ·
//! 경로 조회는 응답 없는 네트워크 항목에서 오래 걸릴 수 있으므로 작업 스레드에서 부른다 (BR-F-82).
//!
//! U2 추가 (BR-N-06 · 07 · 48): 구간 (SHITEMID) 끝 위치 [`segment_ends`], 앞부분 · 상위 PIDL
//! ([`Pidl::prefixes`] · [`Pidl::parent`], 바이트만 해석), 표시 이름 · 위치 만들기 ([`Pidl::display_name`] ·
//! [`Pidl::to_location`], 작업 스레드 권장).

use std::ffi::c_void;
use std::ptr::NonNull;

use winder_core::error::{AppError, AppResult};
use winder_core::task::{ItemId, Location};
use windows::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    FOLDERID_ComputerFolder, GPFIDL_DEFAULT, ILCombine, ILGetSize, IShellItem,
    SHCreateItemFromIDList, SHGetKnownFolderIDList, SHGetNameFromIDList, SHGetPathFromIDListEx,
    SIGDN, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};
use windows::core::GUID;

use crate::boundary::ShellResultExt;
use crate::com::take_co_string;

/// PIDL 바이트 모양 검사: `cb` (u16 LE, 2 이상) 로 이어지는 항목들이 길이 안에 있고, 끝 표시 (`cb` = 0)
/// 가 마지막 2바이트에 있어야 한다. 빈 PIDL (바탕 화면) = `[0, 0]`.
pub fn is_well_formed(bytes: &[u8]) -> bool {
    let mut offset = 0usize;
    loop {
        let Some(head) = bytes.get(offset..offset + 2) else {
            return false;
        };
        let cb = usize::from(u16::from_le_bytes([head[0], head[1]]));
        if cb == 0 {
            return offset + 2 == bytes.len();
        }
        if cb < 2 || offset + cb > bytes.len() {
            return false;
        }
        offset += cb;
    }
}

/// 구간 (SHITEMID) 마다 끝 위치 (끝 표시 제외, 앞에서부터). 모양이 틀리면 `None`, 빈 PIDL (바탕 화면) =
/// 빈 목록. 예: `[4, 0, a, b, 3, 0, c, 0, 0]` → `[4, 7]`.
pub fn segment_ends(bytes: &[u8]) -> Option<Vec<usize>> {
    if !is_well_formed(bytes) {
        return None;
    }
    let mut ends = Vec::new();
    let mut offset = 0usize;
    loop {
        let cb = usize::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]));
        if cb == 0 {
            return Some(ends);
        }
        offset += cb;
        ends.push(offset);
    }
}

/// 앞부분 PIDL 바이트: `bytes[..end]` 뒤에 끝 표시 (`[0, 0]`). `end` 는 [`segment_ends`] 값 또는 0 (바탕 화면).
fn prefix_bytes(bytes: &[u8], end: usize) -> Vec<u8> {
    let mut prefix = Vec::with_capacity(end + 2);
    prefix.extend_from_slice(&bytes[..end]);
    prefix.extend_from_slice(&[0, 0]);
    prefix
}

/// `CoTaskMemAlloc` 블록을 소유한 PIDL. Drop 에서 해제한다.
#[derive(Debug)]
pub struct Pidl(NonNull<ITEMIDLIST>);

impl Pidl {
    /// 셸이 돌려준 PIDL 의 소유권을 받는다 (null = `None`).
    ///
    /// # Safety
    ///
    /// `raw` 는 null 이거나 `CoTaskMemAlloc` 으로 할당된 올바른 PIDL 이어야 하고, 이 뒤로 다른 곳에서
    /// 해제하지 않아야 한다.
    pub unsafe fn from_raw(raw: *mut ITEMIDLIST) -> Option<Self> {
        NonNull::new(raw).map(Self)
    }

    /// `ItemId` 바이트를 새 블록에 복사한다. 모양이 틀리면 `Unsupported` 오류 (셸에 넘기지 않음).
    pub fn from_item_id(id: &ItemId) -> AppResult<Self> {
        Self::from_bytes(id.as_bytes())
    }

    /// PIDL 바이트를 새 블록에 복사한다 ([`is_well_formed`] 검사).
    pub fn from_bytes(bytes: &[u8]) -> AppResult<Self> {
        if !is_well_formed(bytes) {
            return Err(AppError::unsupported(format!(
                "올바르지 않은 항목 식별자 ({}바이트)",
                bytes.len()
            )));
        }
        // SAFETY: 크기만 받는 할당. 결과는 아래에서 null 검사 후 사용한다.
        let block = unsafe { CoTaskMemAlloc(bytes.len()) }.cast::<u8>();
        let Some(block) = NonNull::new(block) else {
            return Err(AppError::io("항목 식별자 메모리를 할당하지 못했습니다"));
        };
        // SAFETY: block 은 bytes.len() 바이트를 새로 할당한 블록이고 bytes 와 겹치지 않는다.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), block.as_ptr(), bytes.len()) };
        Ok(Self(block.cast()))
    }

    /// 알려진 폴더의 PIDL (`FOLDERID_ComputerFolder` = 내 PC 등).
    pub fn known_folder(folder: &GUID) -> AppResult<Self> {
        // SAFETY: GUID 주소는 호출 동안 유효, 기본 플래그, 현재 사용자.
        let raw =
            unsafe { SHGetKnownFolderIDList(folder, 0, None) }.or_shell("알려진 폴더 찾기")?;
        // SAFETY: SHGetKnownFolderIDList 가 돌려준 CoTaskMemAlloc PIDL.
        unsafe { Self::from_raw(raw) }.ok_or_else(|| AppError::not_found("알려진 폴더 PIDL 없음"))
    }

    /// 위치의 PIDL (내 PC = 알려진 폴더 `FOLDERID_ComputerFolder`, 그 밖 = 모양을 검사한 `ItemId` 복사).
    pub fn from_location(location: &Location) -> AppResult<Self> {
        match location {
            Location::ThisPc => Self::known_folder(&FOLDERID_ComputerFolder),
            Location::Item { id, .. } => Self::from_item_id(id),
        }
    }

    /// 바탕 화면 기준 파싱 이름 (내 PC = `::{20D04FE0-...}`, 파일 시스템 폴더 = 경로). 바이트가 다른 두 PIDL 이
    /// 같은 항목인지 볼 때 쓴다 (네트워크 항목은 오래 걸릴 수 있어 작업 스레드에서).
    pub fn parsing_name(&self) -> AppResult<String> {
        self.name(SIGDN_DESKTOPABSOLUTEPARSING)
    }

    /// 셸 API 에 넘길 포인터 (소유권은 그대로).
    pub fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0.as_ptr()
    }

    /// 끝 표시를 포함한 바이트 길이 (`ILGetSize`).
    pub fn byte_len(&self) -> usize {
        // SAFETY: 소유한 올바른 PIDL.
        unsafe { ILGetSize(Some(self.as_ptr())) as usize }
    }

    /// PIDL 바이트 (끝 표시 포함) 복사.
    pub fn to_bytes(&self) -> Vec<u8> {
        let len = self.byte_len();
        // SAFETY: ILGetSize 가 알려 준 길이만큼이 이 블록 안의 PIDL 이다.
        unsafe { std::slice::from_raw_parts(self.as_ptr().cast::<u8>(), len) }.to_vec()
    }

    /// `ItemId` (절대 PIDL 바이트).
    pub fn to_item_id(&self) -> ItemId {
        ItemId::new(self.to_bytes())
    }

    /// 이 (부모 절대) PIDL 뒤에 상대 PIDL 을 이어 붙인 새 절대 PIDL.
    pub fn join(&self, child: *const ITEMIDLIST) -> AppResult<Self> {
        // SAFETY: 둘 다 올바른 PIDL (child 는 호출 측이 보장, 열거 결과의 상대 PIDL).
        let raw = unsafe { ILCombine(Some(self.as_ptr()), Some(child)) };
        // SAFETY: ILCombine 이 새로 할당한 PIDL (실패 = null).
        unsafe { Self::from_raw(raw) }
            .ok_or_else(|| AppError::io("항목 식별자를 이어 붙이지 못했습니다"))
    }

    /// 셸 이름 (`SIGDN_NORMALDISPLAY` 표시 이름 등).
    pub fn name(&self, kind: SIGDN) -> AppResult<String> {
        // SAFETY: 소유한 올바른 절대 PIDL.
        let raw = unsafe { SHGetNameFromIDList(self.as_ptr(), kind) }.or_shell("항목 이름 읽기")?;
        // SAFETY: SHGetNameFromIDList 가 돌려준 CoTaskMemAlloc 문자열.
        Ok(unsafe { take_co_string(raw) })
    }

    /// 파일 시스템 경로 (가상 항목이면 `None`).
    pub fn file_system_path(&self) -> Option<String> {
        let mut buffer = vec![0u16; 32_768];
        // SAFETY: 소유한 올바른 절대 PIDL, 버퍼 길이는 슬라이스가 알려 준다.
        let ok = unsafe { SHGetPathFromIDListEx(self.as_ptr(), &mut buffer, GPFIDL_DEFAULT) };
        if !ok.as_bool() {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        // 결과 폴더 같은 가상 폴더는 경로 대신 `::{GUID}` 를 줄 때가 있다.
        (len > 0)
            .then(|| String::from_utf16_lossy(&buffer[..len]))
            .filter(|path| !path.starts_with("::"))
    }

    /// 셸 항목 (`IShellItem`).
    pub fn shell_item(&self) -> AppResult<IShellItem> {
        // SAFETY: 소유한 올바른 절대 PIDL.
        unsafe { SHCreateItemFromIDList(self.as_ptr()) }.or_shell("셸 항목 만들기")
    }

    /// 표시 이름 (`SIGDN_NORMALDISPLAY`, 예: "내 PC", "로컬 디스크 (C:)"). 네트워크 항목은 오래 걸릴 수 있어
    /// 작업 스레드에서 부른다.
    pub fn display_name(&self) -> AppResult<String> {
        self.name(SIGDN_NORMALDISPLAY)
    }

    /// 바탕 화면 루트 (빈 PIDL) 인지.
    pub fn is_desktop(&self) -> bool {
        self.byte_len() <= 2
    }

    /// 바탕 화면 루트를 뺀 앞부분 PIDL 목록 (짧은 것부터, 마지막 = 자신의 복사본). 바탕 화면 자체면 빈 목록.
    /// 바이트만 해석한다 (셸 호출 없음, BR-N-07).
    pub fn prefixes(&self) -> AppResult<Vec<Pidl>> {
        let bytes = self.to_bytes();
        let ends = segment_ends(&bytes)
            .ok_or_else(|| AppError::unsupported("올바르지 않은 항목 식별자 (구간)"))?;
        ends.into_iter()
            .map(|end| Self::from_bytes(&prefix_bytes(&bytes, end)))
            .collect()
    }

    /// 마지막 구간을 뺀 상위 PIDL (바탕 화면 루트면 `None`). 바이트만 해석한다.
    pub fn parent(&self) -> Option<Pidl> {
        let bytes = self.to_bytes();
        let ends = segment_ends(&bytes)?;
        let last = ends.len().checked_sub(1)?;
        let end = if last == 0 { 0 } else { ends[last - 1] };
        Self::from_bytes(&prefix_bytes(&bytes, end)).ok()
    }

    /// `Location::Item` (이름 = 표시 이름, 실패하면 파싱 이름, 그것도 실패하면 빈 문자열). 이름 조회 때문에
    /// 작업 스레드에서 부른다.
    pub fn to_location(&self) -> Location {
        let name = self
            .display_name()
            .or_else(|_| self.parsing_name())
            .unwrap_or_default();
        Location::Item {
            id: self.to_item_id(),
            name,
        }
    }
}

impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: 생성 시 소유권을 받은 CoTaskMemAlloc 블록, 1번만 해제한다.
        unsafe { CoTaskMemFree(Some(self.0.as_ptr() as *const c_void)) };
    }
}

// SAFETY: PIDL 은 스레드에 묶이지 않는 일반 메모리 블록 (COM 개체 아님) 이고 소유자만 해제한다.
unsafe impl Send for Pidl {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_check_accepts_only_terminated_chains() {
        assert!(is_well_formed(&[0, 0]));
        assert!(is_well_formed(&[4, 0, 9, 9, 0, 0]));
        assert!(is_well_formed(&[3, 0, 1, 2, 0, 0, 0]));
        for bad in [
            &[][..],
            &[0][..],
            &[0, 0, 0][..],
            &[1, 0, 0, 0][..],
            &[4, 0, 9, 9][..],
            &[9, 0, 1, 0, 0][..],
            &[4, 0, 9, 9, 0, 0, 7][..],
        ] {
            assert!(!is_well_formed(bad), "{bad:?}");
        }
    }

    #[test]
    fn bytes_round_trip_through_a_block() {
        let bytes = vec![4, 0, 0xAB, 0xCD, 0, 0];
        let pidl = Pidl::from_bytes(&bytes).unwrap();
        assert_eq!(pidl.byte_len(), bytes.len());
        assert_eq!(pidl.to_bytes(), bytes);
        assert!(Pidl::from_bytes(&[4, 0, 1]).is_err());
    }

    #[test]
    fn segments_prefixes_and_parent_follow_the_cb_chain() {
        let bytes = vec![4, 0, 0xA1, 0xA2, 3, 0, 0xB1, 0, 0];
        assert_eq!(segment_ends(&bytes), Some(vec![4, 7]));
        assert_eq!(segment_ends(&[0, 0]), Some(Vec::new()));
        assert_eq!(segment_ends(&[4, 0, 1]), None);

        let pidl = Pidl::from_bytes(&bytes).unwrap();
        assert!(!pidl.is_desktop());
        let prefixes: Vec<Vec<u8>> = pidl
            .prefixes()
            .unwrap()
            .iter()
            .map(Pidl::to_bytes)
            .collect();
        assert_eq!(prefixes, vec![vec![4, 0, 0xA1, 0xA2, 0, 0], bytes.clone()]);
        let parent = pidl.parent().unwrap();
        assert_eq!(parent.to_bytes(), vec![4, 0, 0xA1, 0xA2, 0, 0]);
        let root = parent.parent().unwrap();
        assert!(root.is_desktop());
        assert!(root.parent().is_none(), "바탕 화면 위는 없음");
        assert!(root.prefixes().unwrap().is_empty());
    }
}
