//! 셸 클립보드 연동 (C-13, LC-27 ClipboardBridge, U3 BR-O-08 · 10).
//!
//! - 복사 · 잘라내기 = 선택 항목의 셸 데이터 객체 (`SHCreateDataObject`, 셸 항목 목록 · 파일 경로 목록 형식) +
//!   "Preferred DropEffect" → Windows 클립보드 (`OleSetClipboard`). UI 스레드 (OLE 초기화됨), 메모리 작업만
//! - 종료 직전 확정 (`OleFlushClipboard`), 파일 형식 존재 조회 (클립보드 변경 알림 뒤)
//!
//! 데이터 객체 (U4 K-18 수정, 계획 C7): 셸 항목 배열 (`SHCreateShellItemArrayFromIDLists`) →
//! `BindToHandler(BHID_DataObject)` 로 만든다 (같은 폴더 · 다른 폴더 공통 경로, 탐색기 검색 결과 복사와 같은
//! 방식). 만든 객체에 셸 항목 목록 형식이 없거나 (`QueryGetData` 가 `S_OK` 아님) 만들지 못하면 U3 경로
//! (`SHCreateDataObject`: 같은 폴더 = 그 폴더 기준, 아니면 바탕 화면 기준 절대 PIDL) 로 대체한다. 형식 확인은
//! 모두 `S_OK` 와 비교한다 (`S_FALSE` = 없음, U3 K-18 원인: `is_ok()` 가 `S_FALSE` 를 있음으로 봄). 파일 경로
//! 목록 (`CF_HDROP`) 은 셸 데이터 객체가 요청 때 만든다.

use std::mem::ManuallyDrop;

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::{ClipIntent, ClipboardState, DropEffect};
use winder_core::task::ItemId;
use windows::Win32::Foundation::{GlobalFree, HGLOBAL, S_OK};
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    OleFlushClipboard, OleSetClipboard, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::SFGAO_FILESYSTEM;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILFindLastID, IShellItem, SHCreateDataObject, SHCreateItemFromIDList,
    SHCreateShellItemArrayFromIDLists,
};
use windows::core::w;

use crate::boundary::ShellResultExt;
use crate::pidl::Pidl;

/// 셸 항목 목록 형식 이름 (`CFSTR_SHELLIDLIST`).
const SHELL_ID_LIST: windows::core::PCWSTR = w!("Shell IDList Array");
/// 붙여넣기 · 드롭 효과 선호 형식 이름 (`CFSTR_PREFERREDDROPEFFECT`).
const PREFERRED_DROP_EFFECT: windows::core::PCWSTR = w!("Preferred DropEffect");

/// 등록된 클립보드 형식 번호 (같은 이름은 항상 같은 번호).
fn registered_format(name: windows::core::PCWSTR) -> AppResult<u16> {
    // SAFETY: 정적 NUL 종료 문자열.
    let format = unsafe { RegisterClipboardFormatW(name) };
    u16::try_from(format)
        .ok()
        .filter(|&f| f != 0)
        .ok_or_else(|| AppError::io("클립보드 형식을 등록하지 못했습니다"))
}

fn hglobal_format(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// 항목의 상위 폴더 기준 상대 PIDL 바이트 길이 (상위 부분 길이).
fn parent_len(pidl: &Pidl) -> usize {
    // SAFETY: 소유한 올바른 PIDL, 마지막 항목 위치는 같은 블록 안.
    let last = unsafe { ILFindLastID(pidl.as_ptr()) };
    (last as usize).saturating_sub(pidl.as_ptr() as usize)
}

/// 항목들의 셸 데이터 객체. `intent` 가 있으면 "Preferred DropEffect" (복사 / 이동) 를 넣는다 (드래그 시작 =
/// `None`). 시스템 클립보드는 건드리지 않는다 (시험 · 드래그용).
pub fn create_data_object(items: &[ItemId], intent: Option<ClipIntent>) -> AppResult<IDataObject> {
    if items.is_empty() {
        return Err(AppError::not_found("데이터 객체로 만들 항목이 없습니다"));
    }
    let pidls = items
        .iter()
        .map(Pidl::from_item_id)
        .collect::<AppResult<Vec<Pidl>>>()?;
    let data = match item_array_data_object(&pidls) {
        Ok(data) if has_format(&data, registered_format(SHELL_ID_LIST)?) => data,
        _ => legacy_data_object(&pidls)?,
    };
    if let Some(intent) = intent {
        let effect = match intent {
            ClipIntent::Copy => DROPEFFECT_COPY,
            ClipIntent::Cut => DROPEFFECT_MOVE,
        };
        set_preferred_effect(&data, effect)?;
    }
    Ok(data)
}

/// 셸 항목 배열의 데이터 객체 (K-18 수정 경로, 같은 폴더 · 다른 폴더 공통).
fn item_array_data_object(pidls: &[Pidl]) -> AppResult<IDataObject> {
    let absolute: Vec<*const ITEMIDLIST> = pidls.iter().map(Pidl::as_ptr).collect();
    // SAFETY: 소유한 절대 PIDL 목록 (호출 동안 유효). 배열은 PIDL 을 복사해 가진다.
    let array =
        unsafe { SHCreateShellItemArrayFromIDLists(&absolute) }.or_shell("셸 항목 배열 만들기")?;
    // SAFETY: 살아 있는 셸 항목 배열, 바인드 문맥 없음, 정적 처리기 GUID.
    unsafe { array.BindToHandler(None, &BHID_DataObject) }.or_shell("셸 데이터 객체 만들기")
}

/// U3 경로 (대체): 같은 폴더 = 그 폴더 기준 상대 PIDL, 아니면 바탕 화면 기준 절대 PIDL.
fn legacy_data_object(pidls: &[Pidl]) -> AppResult<IDataObject> {
    let first_parent = pidls[0].to_bytes()[..parent_len(&pidls[0])].to_vec();
    let same_parent = !pidls[0].is_desktop()
        && pidls
            .iter()
            .all(|p| !p.is_desktop() && p.to_bytes()[..parent_len(p)] == first_parent[..]);
    let data: IDataObject = if same_parent {
        // 상위 폴더 PIDL (끝 표시 2바이트를 붙여 새 블록으로).
        let mut parent_bytes = first_parent;
        parent_bytes.extend_from_slice(&[0, 0]);
        let parent = Pidl::from_bytes(&parent_bytes)?;
        let children: Vec<*const ITEMIDLIST> = pidls
            .iter()
            // SAFETY: 소유한 올바른 PIDL, 마지막 항목 = 같은 상위 기준 상대 PIDL (pidls 가 살아 있는 동안).
            .map(|p| unsafe { ILFindLastID(p.as_ptr()) }.cast_const())
            .collect();
        // SAFETY: 상위 절대 PIDL + 그 기준 상대 PIDL 목록 (호출 동안 유효), 내부 객체 없음.
        unsafe { SHCreateDataObject(Some(parent.as_ptr()), Some(&children), None) }
            .or_shell("셸 데이터 객체 만들기")?
    } else {
        let absolute: Vec<*const ITEMIDLIST> = pidls.iter().map(Pidl::as_ptr).collect();
        // SAFETY: 바탕 화면 기준 (폴더 = null) 절대 PIDL 목록 (호출 동안 유효), 내부 객체 없음.
        unsafe { SHCreateDataObject(None, Some(&absolute), None) }
            .or_shell("셸 데이터 객체 만들기")?
    };
    Ok(data)
}

/// 데이터 객체에 형식이 있는지 (`QueryGetData` = `S_OK` 일 때만, `S_FALSE` = 없음).
pub fn has_format(data: &IDataObject, format: u16) -> bool {
    // SAFETY: 형식 구조체 (지역), 형식 지원 여부만 묻는다.
    let hr = unsafe { data.QueryGetData(&hglobal_format(format)) };
    hr == S_OK
}

/// "Preferred DropEffect" 값 (DWORD) 을 데이터 객체에 넣는다 (메모리 소유권은 데이터 객체로).
fn set_preferred_effect(data: &IDataObject, effect: DROPEFFECT) -> AppResult<()> {
    let format = hglobal_format(registered_format(PREFERRED_DROP_EFFECT)?);
    // SAFETY: 이동 가능 전역 메모리 4바이트 할당.
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of::<u32>()) }
        .or_shell("Preferred DropEffect 메모리 할당")?;
    // SAFETY: 방금 할당한 핸들. 잠금 결과 (null = 실패) 는 아래에서 확인한다.
    let locked = unsafe { GlobalLock(memory) }.cast::<u32>();
    if locked.is_null() {
        free_global(memory);
        return Err(AppError::io(
            "Preferred DropEffect 메모리를 잠그지 못했습니다",
        ));
    }
    // SAFETY: 잠근 4바이트 블록 (정렬 = 전역 메모리 8바이트 정렬).
    unsafe { locked.write(effect.0) };
    // SAFETY: 위에서 잠근 핸들 (마지막 잠금을 풀면 Err(NO_ERROR) 를 돌려주므로 결과는 보지 않음).
    let _ = unsafe { GlobalUnlock(memory) };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: memory },
        pUnkForRelease: ManuallyDrop::new(None),
    };
    // SAFETY: 형식 · 매체 구조체 (지역), fRelease = true: 성공하면 데이터 객체가 메모리를 소유.
    if let Err(error) = unsafe { data.SetData(&format, &medium, true) } {
        free_global(memory);
        return Err(error).or_shell("Preferred DropEffect 넣기");
    }
    Ok(())
}

fn free_global(memory: HGLOBAL) {
    // SAFETY: 이 모듈이 할당했고 아직 넘기지 않은 핸들.
    let _ = unsafe { GlobalFree(Some(memory)) };
}

/// 데이터 객체의 "Preferred DropEffect" 값 (없으면 `None`, 시험 · 붙여넣기 확인용).
pub fn preferred_effect(data: &IDataObject) -> AppResult<Option<DropEffect>> {
    let format = hglobal_format(registered_format(PREFERRED_DROP_EFFECT)?);
    // SAFETY: 형식 구조체 (지역). 없는 형식이면 오류 (= 값 없음).
    let Ok(mut medium) = (unsafe { data.GetData(&format) }) else {
        return Ok(None);
    };
    let value = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        // SAFETY: HGLOBAL 매체 (tymed 확인), 공용체의 hGlobal 필드.
        let memory = unsafe { medium.u.hGlobal };
        // SAFETY: 데이터 객체가 준 전역 메모리 (null = 실패).
        let locked = unsafe { GlobalLock(memory) }.cast::<u32>().cast_const();
        if locked.is_null() {
            None
        } else {
            // SAFETY: 잠근 블록의 첫 4바이트 (형식 규약 = DWORD).
            let raw = unsafe { locked.read_unaligned() };
            // SAFETY: 위에서 잠근 핸들.
            let _ = unsafe { GlobalUnlock(memory) };
            Some(drop_effect(DROPEFFECT(raw)))
        }
    } else {
        None
    };
    // SAFETY: GetData 가 돌려준 매체 (1번만 해제).
    unsafe { ReleaseStgMedium(&mut medium) };
    Ok(value)
}

/// Windows 효과 값 → core 효과 (여러 비트면 이동 · 복사 · 바로 가기 순).
pub(crate) fn drop_effect(effect: DROPEFFECT) -> DropEffect {
    if effect.0 & DROPEFFECT_MOVE.0 != 0 {
        DropEffect::Move
    } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
        DropEffect::Copy
    } else if effect.0 & DROPEFFECT_LINK.0 != 0 {
        DropEffect::Link
    } else {
        DropEffect::None
    }
}

/// core 효과 → Windows 효과 값.
pub(crate) fn win_effect(effect: DropEffect) -> DROPEFFECT {
    match effect {
        DropEffect::None => DROPEFFECT_NONE,
        DropEffect::Copy => DROPEFFECT_COPY,
        DropEffect::Move => DROPEFFECT_MOVE,
        DropEffect::Link => DROPEFFECT_LINK,
    }
}

/// 데이터 객체에 파일 형식 (셸 항목 목록 · 파일 경로 목록) 이 있는지 (붙여넣기 시작 전 확인).
pub fn has_file_formats(data: &IDataObject) -> bool {
    let Ok(shell_list) = registered_format(SHELL_ID_LIST) else {
        return false;
    };
    [shell_list, CF_HDROP.0]
        .into_iter()
        .any(|format| has_format(data, format))
}

/// 데이터 객체의 항목 (드롭 놓기 → Winder 복사 · 이동, 결함 D-2). 셸 항목 목록 형식 (`CIDA` = 상위 폴더 PIDL +
/// 상대 PIDL 목록) 을 읽어, 항목이 모두 파일 시스템 항목 (`SFGAO_FILESYSTEM`, 상위 폴더에 1번 묻기) 일 때만 절대
/// PIDL 목록 (데이터 객체 순서). 셸 항목 목록이 없음 (파일 경로 목록 · 파일 내용 형식만 주는 앱) · 가상 항목이
/// 섞임 · 읽기 실패 = `None` (호출자는 예전처럼 셸 드롭 처리에 맡긴다). 파일은 열지 않는다.
pub fn file_system_items(data: &IDataObject) -> Option<Vec<ItemId>> {
    let (parent, children) = read_shell_id_list(data)?;
    if children.is_empty() {
        return None;
    }
    let prefix = &parent[..parent.len().saturating_sub(2)];
    let items: Vec<ItemId> = children
        .iter()
        .map(|child| {
            let mut bytes = prefix.to_vec();
            bytes.extend_from_slice(child);
            ItemId::new(bytes)
        })
        .collect();
    // 항목마다 절대 PIDL 로 속성을 묻는다: 다른 폴더의 항목이 섞이면 상대 PIDL 이 여러 단계라
    // 상위 폴더의 GetAttributesOf 가 실패할 수 있다 (폴더 구현마다 다름).
    for item in &items {
        let pidl = Pidl::from_item_id(item).ok()?;
        // SAFETY: 소유한 올바른 절대 PIDL (pidl 이 살아 있는 동안).
        let shell_item: IShellItem = unsafe { SHCreateItemFromIDList(pidl.as_ptr()) }.ok()?;
        // SAFETY: 셸 항목 (지역).
        let attributes = unsafe { shell_item.GetAttributes(SFGAO_FILESYSTEM) }.ok()?;
        if attributes.0 & SFGAO_FILESYSTEM.0 == 0 {
            return None;
        }
    }
    Some(items)
}

/// 셸 항목 목록 형식 (`CFSTR_SHELLIDLIST`, `CIDA`) → (상위 폴더 PIDL 바이트, 상대 PIDL 바이트 목록). 모두 끝 표시
/// (0 2바이트) 포함. 형식이 없거나 모양이 맞지 않으면 `None`.
fn read_shell_id_list(data: &IDataObject) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
    parse_cida(&format_bytes(data, registered_format(SHELL_ID_LIST).ok()?)?)
}

/// 데이터 객체가 가리키는 파일 목록의 원본 바이트 (셸 항목 목록, 없으면 파일 경로 목록). 같은 객체의 내용이 그사이
/// 바뀌었는지 비교하는 데 쓴다.
pub(crate) fn file_list_bytes(data: &IDataObject) -> Option<Vec<u8>> {
    registered_format(SHELL_ID_LIST)
        .ok()
        .and_then(|format| format_bytes(data, format))
        .or_else(|| format_bytes(data, CF_HDROP.0))
}

/// 전역 메모리 형식 1개의 내용 복사. 형식이 없으면 `None`.
fn format_bytes(data: &IDataObject, format: u16) -> Option<Vec<u8>> {
    let format = hglobal_format(format);
    // SAFETY: 형식 구조체 (지역). 없는 형식이면 오류.
    let mut medium = unsafe { data.GetData(&format) }.ok()?;
    let copied = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        // SAFETY: HGLOBAL 매체 (tymed 확인), 공용체의 hGlobal 필드.
        let memory = unsafe { medium.u.hGlobal };
        // SAFETY: 데이터 객체가 준 전역 메모리의 크기.
        let size = unsafe { GlobalSize(memory) };
        // SAFETY: 데이터 객체가 준 전역 메모리 (null = 실패).
        let locked = unsafe { GlobalLock(memory) }.cast::<u8>().cast_const();
        if locked.is_null() {
            None
        } else {
            // SAFETY: 잠근 블록 전체 (`GlobalSize` 바이트), 잠금을 풀기 전에 복사한다.
            let bytes = unsafe { std::slice::from_raw_parts(locked, size) }.to_vec();
            // SAFETY: 위에서 잠근 핸들.
            let _ = unsafe { GlobalUnlock(memory) };
            Some(bytes)
        }
    } else {
        None
    };
    // SAFETY: GetData 가 돌려준 매체 (1번만 해제).
    unsafe { ReleaseStgMedium(&mut medium) };
    copied
}

/// `CIDA` 바이트: `cidl` (u32) + 위치 `cidl + 1` 개 (u32, 블록 시작 기준, 0 = 상위 폴더) + PIDL 들.
fn parse_cida(bytes: &[u8]) -> Option<(Vec<u8>, Vec<Vec<u8>>)> {
    let read_u32 = |at: usize| -> Option<u32> {
        let raw = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    };
    let count = usize::try_from(read_u32(0)?).ok()?;
    let offsets = (0..=count)
        .map(|i| read_u32(4 + 4 * i).and_then(|o| usize::try_from(o).ok()))
        .collect::<Option<Vec<usize>>>()?;
    let pidls = offsets
        .iter()
        .map(|&offset| pidl_at(bytes, offset))
        .collect::<Option<Vec<Vec<u8>>>>()?;
    let (parent, children) = pidls.split_first()?;
    Some((parent.clone(), children.to_vec()))
}

/// `offset` 에서 시작하는 PIDL (항목마다 길이 u16 + 내용, 길이 0 = 끝) 의 바이트 (끝 표시 포함).
fn pidl_at(bytes: &[u8], offset: usize) -> Option<Vec<u8>> {
    let mut at = offset;
    loop {
        let raw = bytes.get(at..at.checked_add(2)?)?;
        let cb = usize::from(u16::from_le_bytes([raw[0], raw[1]]));
        if cb == 0 {
            return Some(bytes.get(offset..at + 2)?.to_vec());
        }
        if cb < 2 {
            return None;
        }
        at = at.checked_add(cb)?;
    }
}

/// 복사 · 잘라내기: 데이터 객체를 Windows 클립보드에 둔다 (UI 스레드, BR-O-08).
pub fn set_clipboard(items: &[ItemId], intent: ClipIntent) -> AppResult<()> {
    let data = create_data_object(items, Some(intent))?;
    // SAFETY: 살아 있는 데이터 객체. OLE 가 참조를 잡고 클립보드 주인이 된다 (이 스레드 = OLE 초기화).
    unsafe { OleSetClipboard(&data) }.or_shell("클립보드에 두기")
}

/// 클립보드 내용 확정: Winder 가 둔 데이터를 종료 뒤에도 붙여넣을 수 있게 한다 (LC-26 · 27). Winder 가
/// 둔 데이터가 아니면 아무것도 하지 않는다 (OLE 규약).
pub fn flush_clipboard() -> AppResult<()> {
    // SAFETY: 인수 없음 (이 스레드가 넣은 데이터 객체만 확정).
    unsafe { OleFlushClipboard() }.or_shell("클립보드 확정")
}

/// 클립보드 순번: 내용이 바뀔 때마다 오른다. 다른 앱이 지연 형식을 읽는 것만으로는 오르지 않음 (실측).
pub fn clipboard_sequence() -> u32 {
    // SAFETY: 인수 없는 조회 (클립보드를 열지 않음).
    unsafe { GetClipboardSequenceNumber() }
}

/// 클립보드에 파일 형식 (셸 항목 목록 · 파일 경로 목록) 이 있는지와 순번 (형식만 조회, BR-O-10). 조회 실패 =
/// 없음.
pub fn clipboard_state() -> ClipboardState {
    let shell_list = registered_format(SHELL_ID_LIST).ok().map(u32::from);
    let has_files = [Some(u32::from(CF_HDROP.0)), shell_list]
        .into_iter()
        .flatten()
        // SAFETY: 형식 번호로 존재만 조회 (클립보드를 열지 않음).
        .any(|format| unsafe { IsClipboardFormatAvailable(format) }.is_ok());
    ClipboardState {
        has_files,
        sequence: clipboard_sequence(),
    }
}
