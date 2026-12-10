//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 칼럼뷰 열 열거 · 기본 동사 실행 (LC-35, U4 BR-C-19 ~ 21 · 29 · 42):
//!
//! - 열 열거 ([`enumerate_column`]): 열 폴더 열거 (U1 [`crate::shell_tasks::enumerate`] 와 같은 적응형 묶음
//!   열거기) + 항목마다 크기 · 수정 날짜 (`SHGetDataFromIDListW` 찾기 자료, 파일 시스템 항목만) · 유형
//!   (확장자별 캐시 [`TYPE_TEXT_CACHE_LIMIT`], `SHGetFileInfoW` `SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES`) ·
//!   종류 (zip = 폴더 겸 스트림, BR-N-37 판정) · 아이콘 인덱스 → core `sort::sort_items` 로 정렬한 조각. 첫
//!   묶음 즉시, 마지막 묶음에 폴더 능력 (`FolderCaps`, U3 `Describe` 와 같은 조회). 중간 묶음 =
//!   `ctx.emit(ColumnItems { last: false, caps: None })`, 마지막 = 반환 (`last: true`, `caps: Some`). 항목마다
//!   취소 확인 (취소 = `Cancelled` 오류)
//! - 아이콘: 폴더가 빠른 아이콘 (`IShellIcon`) 을 주면 그 값만 (모름 = `None`, 화면 계층이 U1 `Icons` 작업으로
//!   채움: 실행 파일 · 바로 가기처럼 항목마다 다른 아이콘은 파일을 읽어 느림), 주지 않는 가상 폴더 (내 PC 등,
//!   항목이 적음) 는 항목마다 `SHGetFileInfoW` 조회
//! - 기본 동사 실행 ([`open_items`]): 항목마다 `ShellExecuteExW` (`SEE_MASK_INVOKEIDLIST`, 부모 = 주 창, 오류
//!   안내 = Windows). 결과 = `Done`

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::{Mutex, MutexGuard, PoisonError};

use winder_core::error::{AppError, AppResult};
use winder_core::sort::sort_items;
use winder_core::task::{BatchPolicy, FileTime, Item, ItemId, ItemKind, Location, TaskOutcome};
use winder_core::view::SortSpec;
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES, WIN32_FIND_DATAW,
};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::{
    SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHFILEINFOW, SHGDFIL_FINDDATA,
    SHGFI_FLAGS, SHGFI_PIDL, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetDataFromIDListW,
    SHGetFileInfoW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

use crate::boundary::ShellResultExt;
use crate::pidl::Pidl;
use crate::shell_tasks::{ChildContext, EnumOptions, enumerate_with, folder_caps, icon_index};
use crate::task::TaskContext;

/// 유형 문구 캐시 상한 (확장자별, 작업 스레드 공유, U4 NFR Design Q4-A). 넘으면 비우고 다시 채운다.
pub const TYPE_TEXT_CACHE_LIMIT: usize = 1024;

/// 폴더 유형 문구의 캐시 키 (확장자 키는 `.` 으로 시작하거나 빈 문자열이라 겹치지 않음).
const FOLDER_KEY: &str = "/";

/// 확장자 (소문자) → 유형 문구. 조회 실패도 `None` 으로 기억한다 (같은 실패를 되풀이하지 않음).
type TypeTextMap = HashMap<String, Option<String>>;

static TYPE_TEXT: Mutex<Option<TypeTextMap>> = Mutex::new(None);

fn type_cache() -> MutexGuard<'static, Option<TypeTextMap>> {
    TYPE_TEXT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 유형 문구 캐시의 지금 항목 수 (시험 · 진단용, 항상 [`TYPE_TEXT_CACHE_LIMIT`] 이하).
pub fn type_text_cache_len() -> usize {
    type_cache().as_ref().map_or(0, HashMap::len)
}

/// 파일 이름의 유형 문구 (확장자별 캐시, 예: `.txt` 의 Windows 유형 이름). 확장자가 없으면 빈 확장자 키.
pub fn file_type_text(file_name: &str) -> Option<String> {
    cached_type_text(&extension_key(file_name), || {
        shell_type_text(file_name, FILE_ATTRIBUTE_NORMAL)
    })
}

/// 폴더의 유형 문구 (캐시 키 1개).
fn folder_type_text(file_name: &str) -> Option<String> {
    cached_type_text(FOLDER_KEY, || {
        shell_type_text(file_name, FILE_ATTRIBUTE_DIRECTORY)
    })
}

/// 확장자 키 (`.` 포함 소문자, 없으면 빈 문자열).
fn extension_key(file_name: &str) -> String {
    match file_name.rfind('.') {
        Some(at) if at > 0 => file_name[at..].to_lowercase(),
        _ => String::new(),
    }
}

fn cached_type_text(key: &str, lookup: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(found) = type_cache().as_ref().and_then(|map| map.get(key)) {
        return found.clone();
    }
    // 조회는 잠금 밖에서 (셸 호출 동안 다른 작업 스레드를 막지 않음). 같은 키를 두 스레드가 함께 조회할 수
    // 있지만 결과가 같아 문제없다.
    let text = lookup();
    let mut cache = type_cache();
    let map = cache.get_or_insert_with(HashMap::new);
    if map.len() >= TYPE_TEXT_CACHE_LIMIT && !map.contains_key(key) {
        map.clear();
    }
    map.insert(key.to_owned(), text.clone());
    text
}

/// 파일 이름 + 속성만으로 유형 문구 (`SHGFI_USEFILEATTRIBUTES`: 파일을 열지 않음).
fn shell_type_text(file_name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Option<String> {
    let name = HSTRING::from(file_name);
    type_text_query(
        PCWSTR(name.as_ptr()),
        attributes,
        SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
    )
}

/// 가상 항목 (파일 이름 없음) 의 유형 문구 (캐시 안 함, PIDL 로 조회).
fn pidl_type_text(id: &ItemId) -> Option<String> {
    let pidl = Pidl::from_item_id(id).ok()?;
    type_text_query(
        PCWSTR(pidl.as_ptr().cast::<u16>()),
        FILE_FLAGS_AND_ATTRIBUTES(0),
        SHGFI_PIDL | SHGFI_TYPENAME,
    )
}

fn type_text_query(
    path: PCWSTR,
    attributes: FILE_FLAGS_AND_ATTRIBUTES,
    flags: SHGFI_FLAGS,
) -> Option<String> {
    let mut info = SHFILEINFOW::default();
    // SAFETY: `path` = 호출 동안 살아 있는 NUL 종료 문자열 또는 (`SHGFI_PIDL`) 소유한 절대 PIDL, 정보 구조체는
    // 지역 변수.
    let ok = unsafe {
        SHGetFileInfoW(
            path,
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = info
        .szTypeName
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szTypeName.len());
    let text = String::from_utf16_lossy(&info.szTypeName[..len]);
    (!text.is_empty()).then_some(text)
}

/// 항목 값 채우기 (열거기 콜백): 종류 · 크기 · 수정 날짜 · 유형 · 아이콘.
fn fill_item(item: &mut Item, child: &ChildContext<'_>) {
    let is_stream = child.attributes & SFGAO_STREAM.0 != 0;
    item.kind = match (item.is_folder, is_stream) {
        (true, true) => ItemKind::Zip,
        (true, false) => ItemKind::Folder,
        (false, _) => ItemKind::File,
    };
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: 열거 중인 폴더와 그 폴더의 상대 PIDL, 찾기 자료 구조체는 지역 변수 (크기 = 그 구조체).
    let found = unsafe {
        SHGetDataFromIDListW(
            child.folder,
            child.child.as_ptr(),
            SHGDFIL_FINDDATA,
            (&raw mut data).cast(),
            size_of::<WIN32_FIND_DATAW>() as i32,
        )
    }
    .is_ok();
    if found {
        let ticks = (u64::from(data.ftLastWriteTime.dwHighDateTime) << 32)
            | u64::from(data.ftLastWriteTime.dwLowDateTime);
        item.modified = (ticks != 0).then_some(FileTime(ticks));
        if item.kind != ItemKind::Folder {
            item.size = Some((u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow));
        }
    }
    item.type_text = match (&item.file_name, item.kind) {
        (Some(name), ItemKind::Folder) => folder_type_text(name),
        (Some(name), _) => file_type_text(name),
        (None, _) => pidl_type_text(&item.id),
    };
    if item.icon.is_none() && !child.has_quick_icons {
        item.icon = icon_index(&item.id);
    }
}

/// 열 폴더 열거 (LC-35). 반환 = 마지막 묶음 `TaskOutcome::ColumnItems { last: true, caps: Some(_) }`.
pub fn enumerate_column(
    folder: &Location,
    sort: &SortSpec,
    options: EnumOptions,
    policy: BatchPolicy,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    let mut last = enumerate_with(
        folder,
        options,
        policy,
        ctx,
        SFGAO_FOLDER.0 | SFGAO_STREAM.0,
        &mut fill_item,
        &mut |mut batch| {
            sort_items(&mut batch, sort);
            ctx.emit(TaskOutcome::ColumnItems {
                items: batch,
                last: false,
                caps: None,
            });
        },
    )?;
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    sort_items(&mut last, sort);
    Ok(TaskOutcome::ColumnItems {
        items: last,
        last: true,
        caps: Some(folder_caps(folder)),
    })
}

/// 선택 항목 기본 동사 실행 (BR-C-29). `owner` = 주 창 (`ShellTaskHandler` 소유 창, 없으면 `None`).
/// 반환 = `TaskOutcome::Done`. 항목마다 취소 확인, 첫 실패에서 멈춘다 (오류 안내는 Windows 가 이미 보임).
pub fn open_items(
    owner: Option<HWND>,
    items: &[ItemId],
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    for id in items {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let pidl = Pidl::from_item_id(id)?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC,
            hwnd: owner.unwrap_or_default(),
            lpIDList: pidl.as_ptr().cast_mut().cast(),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 실행 정보 (PIDL = 호출 동안 살아 있는 소유 절대 PIDL, 문자열 없음).
        unsafe { ShellExecuteExW(&mut info) }.or_shell("기본 동사 실행")?;
    }
    Ok(TaskOutcome::Done)
}

#[cfg(test)]
mod tests {
    use super::extension_key;

    #[test]
    fn extension_keys_are_lowercase_with_the_dot() {
        assert_eq!(extension_key("a.TXT"), ".txt");
        assert_eq!(extension_key("archive.tar.GZ"), ".gz");
        assert_eq!(extension_key("README"), "");
        assert_eq!(extension_key(".gitignore"), "");
    }
}
