//! check:worker-module — 파일 조작 스레드 (조작마다 전용 STA 스레드, LC-24) 에서만 부른다 (AC-33-4, BR-O-33).
//! check:fileop-module — `IFileOperation` 사용 모듈 (BR-O-03, NFR Design Q6-A).
//!
//! 휴지통 삭제 · 복원 (C-13 FileOperations, LC-13 RecycleOps, BR-F-50 ~ BR-F-53, U3 BR-O-11 · 13, NFR-11, TV-06).
//!
//! - 삭제 ([`recycle_items`]): `IFileOperation` + core `flags_for(Recycle, 확인 설정)` 변환 결과 =
//!   `FOFX_RECYCLEONDELETE` · `FOF_ALLOWUNDO` · `FOFX_ADDUNDORECORD` (셸 실행 취소 기록 합류 = 기본 보기
//!   Ctrl+Z 로 되돌림, FR-03) · `FOF_WANTNUKEWARNING` (휴지통에 넣을 수 없어 영구 삭제될 항목은 Windows 경고, AC-05-3). 확인 대화상자 =
//!   Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 를 조작마다 읽어 꺼져 있을 때만 `FOF_NOCONFIRMATION`
//!   (BR-F-50 수정, BR-O-11, AC-05-1). 진행 알림은 [`crate::fileop`] 실행기와 같은 수신 개체 (LC-25):
//!   `PostDeleteItem` 이 알려 준 휴지통 안 물리 파일 (`$R...`) 의 파일 시스템 경로와 작업 시작 직전 시각을
//!   `RecycledRecord` 에 기록한다 (리뷰 H6)
//! - 복원 ([`restore`]): 휴지통 폴더 (`FOLDERID_RecycleBinFolder`) 를 열거해 `winder_core::recycle::
//!   pick_restore` 로 고른 목록 항목 (같은 `$R` 경로, 못 찾으면 원래 경로 · 삭제 시각) 에 `undelete` 동사를
//!   실행한다. `MoveItem` 으로 되돌리지 않는다 (`$I` 정보 파일이 남음, S5). 원래 위치 이름 충돌은 Windows
//!   기본 처리 (BR-F-53)

use std::mem::size_of;

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::FileOpKind;
use winder_core::path::paths_equal;
use winder_core::recycle::{
    BinEntry, CompletedOp, ItemRestore, RecycledItem, RecycledRecord, RestorePick, RestoreReport,
    pick_restore,
};
use winder_core::task::{ItemId, TaskOutcome};
use windows::Win32::Foundation::{FILETIME, HWND, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, FMTID_Displaced,
    FOLDERID_RecycleBinFolder, GCS_VERBW, IContextMenu, IEnumShellItems, IShellItem, IShellItem2,
    KF_FLAG_DEFAULT, PID_DISPLACED_DATE, PID_DISPLACED_FROM, SHGetKnownFolderItem,
};
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_SHOWNORMAL};
use windows::core::{GUID, Interface, PCSTR, PSTR, s};

use crate::boundary::{ShellResultExt, shell_error};
use crate::com::take_co_string;
use crate::fileop::{
    PreparedOp, RunOptions, delete_confirm, fs_path, is_user_cancel, operation_flags,
};
use crate::pidl::Pidl;
use crate::system::now_ms;
use crate::task::TaskContext;

/// `System.FileName` (propkey.h `PKEY_FileName`): 휴지통 목록 항목의 원래 파일 이름 (확장자 포함, 확장자
/// 숨김 설정과 무관. 표시 이름은 숨김 설정이면 확장자가 빠짐).
const PKEY_FILE_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x41cf5ae0_f75a_4806_bd87_59c7d9248eb9),
    pid: 100,
};

/// 휴지통 목록 항목의 원래 폴더 (shlguid.h `PSGUID_DISPLACED`, `PID_DISPLACED_FROM`).
const PKEY_DISPLACED_FROM: PROPERTYKEY = PROPERTYKEY {
    fmtid: FMTID_Displaced,
    pid: PID_DISPLACED_FROM,
};

/// 휴지통 목록 항목의 삭제 시각 (`PID_DISPLACED_DATE`).
const PKEY_DISPLACED_DATE: PROPERTYKEY = PROPERTYKEY {
    fmtid: FMTID_Displaced,
    pid: PID_DISPLACED_DATE,
};

/// 1601-01-01 → 1970-01-01 (100ns 단위).
const FILETIME_UNIX_EPOCH: u64 = 116_444_736_000_000_000;

/// 휴지통 삭제 (BR-F-50, BR-O-11). 결과 = `Completed(Recycled(기록))`: 기록에는 실제로 휴지통으로 간 항목만
/// 든다 (사용자가 중간에 취소 · 확인 대화상자에서 아니요 · 영구 삭제 경고에서 멈춤 · 실패한 항목은 빠짐).
/// 하나도 못 보냈고 셸이 오류를 돌려주면 `Shell` 오류, 사용자 취소면 `Cancelled`.
pub fn recycle_items(
    owner: Option<HWND>,
    ids: &[ItemId],
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    recycle_items_with(owner, ids, ctx, RunOptions::default())
}

/// [`recycle_items`] 의 옵션 판 ([`crate::fileop::run_with`] 가 부름).
pub fn recycle_items_with(
    owner: Option<HWND>,
    ids: &[ItemId],
    ctx: &TaskContext<'_>,
    options: RunOptions,
) -> AppResult<TaskOutcome> {
    if ids.is_empty() {
        return Ok(TaskOutcome::Completed(CompletedOp::Recycled(
            RecycledRecord {
                items: Vec::new(),
                started_at_ms: now_ms(),
            },
        )));
    }
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    // 확인 설정은 조작마다 읽는다 (사용자가 휴지통 속성을 바꾸면 다음 삭제부터 반영, BR-O-11).
    let flags = operation_flags(&FileOpKind::Recycle, delete_confirm()?, options);
    let prepared = PreparedOp::new(owner, flags)?;
    let mut originals: Vec<(ItemId, String)> = Vec::with_capacity(ids.len());
    for id in ids {
        let item = Pidl::from_item_id(id)?.shell_item()?;
        let path = fs_path(&item).unwrap_or_default();
        // SAFETY: 살아 있는 셸 항목, 항목별 알림 수신 없음.
        unsafe { prepared.operation().DeleteItem(&item, None) }
            .or_shell("휴지통으로 보낼 항목 추가")?;
        originals.push((id.clone(), path));
    }
    let started_at_ms = now_ms();
    let performed = prepared.perform()?;
    let items: Vec<RecycledItem> = originals
        .into_iter()
        .filter_map(|(original, original_path)| {
            let report = performed.reports.iter().find(|r| {
                r.hr.is_ok()
                    && r.source
                        .as_deref()
                        .is_some_and(|source| paths_equal(source, &original_path))
            })?;
            // 휴지통 안 새 항목이 없으면 영구 삭제된 것 (휴지통에 넣을 수 없는 항목): 되돌릴 기록 없음.
            let bin_item = Some(report.created_path.clone()?);
            Some(RecycledItem {
                original,
                original_path,
                bin_item,
            })
        })
        .collect();
    if items.is_empty() {
        if let Err(error) = &performed.result {
            if is_user_cancel(error.code()) {
                return Err(AppError::cancelled());
            }
            return Err(shell_error(error.code(), "휴지통으로 보내지 못했습니다"));
        }
        if performed.aborted {
            return Err(AppError::cancelled());
        }
    }
    Ok(TaskOutcome::Completed(CompletedOp::Recycled(
        RecycledRecord {
            items,
            started_at_ms,
        },
    )))
}

/// 휴지통 목록 항목 1개 (셸 항목 + 복원 판정 값).
struct BinListing {
    item: IShellItem,
    entry: BinEntry,
}

/// 휴지통 목록 읽기 (읽기 전용: 항목마다 `$R` 경로 · 원래 경로 · 삭제 시각). 복원 판정 입력이며 검증
/// 보고서 (TV-06) 에서도 쓴다.
pub fn recycle_bin_entries(ctx: &TaskContext<'_>) -> AppResult<Vec<BinEntry>> {
    Ok(list_recycle_bin(ctx)?
        .into_iter()
        .map(|listing| listing.entry)
        .collect())
}

/// 휴지통 폴더 열거 (BR-F-51).
fn list_recycle_bin(ctx: &TaskContext<'_>) -> AppResult<Vec<BinListing>> {
    // SAFETY: 알려진 폴더 GUID 상수, 기본 플래그, 현재 사용자.
    let bin: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None) }
            .or_shell("휴지통 폴더 열기")?;
    // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음.
    let items: IEnumShellItems =
        unsafe { bin.BindToHandler(None, &BHID_EnumItems) }.or_shell("휴지통 항목 열거 시작")?;
    let mut listings = Vec::new();
    loop {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let mut slot = [None];
        let mut fetched = 0u32;
        // SAFETY: 1칸 배열과 받은 개수 변수 (지역).
        unsafe { items.Next(&mut slot, Some(&mut fetched)) }.or_shell("휴지통 항목 열거")?;
        if fetched == 0 {
            break;
        }
        if let Some(item) = slot[0].take() {
            let entry = describe_bin_item(&item);
            listings.push(BinListing { item, entry });
        }
    }
    Ok(listings)
}

fn describe_bin_item(item: &IShellItem) -> BinEntry {
    let properties = item.cast::<IShellItem2>().ok();
    let text = |key: &PROPERTYKEY| -> Option<String> {
        let store = properties.as_ref()?;
        // SAFETY: 살아 있는 IShellItem2, 키는 상수 주소.
        let raw = unsafe { store.GetString(key) }.ok()?;
        // SAFETY: GetString 이 돌려준 CoTaskMemAlloc 문자열.
        Some(unsafe { take_co_string(raw) })
    };
    let original_path = match (text(&PKEY_DISPLACED_FROM), text(&PKEY_FILE_NAME)) {
        (Some(folder), Some(name)) => format!("{}\\{name}", folder.trim_end_matches('\\')),
        _ => String::new(),
    };
    let deleted_at_ms = properties
        .as_ref()
        // SAFETY: 살아 있는 IShellItem2, 키는 상수 주소.
        .and_then(|store| unsafe { store.GetFileTime(&PKEY_DISPLACED_DATE) }.ok())
        .map_or(0, filetime_to_unix_ms);
    BinEntry {
        fs_path: fs_path(item),
        original_path,
        deleted_at_ms,
    }
}

fn filetime_to_unix_ms(time: FILETIME) -> u64 {
    let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    ticks.saturating_sub(FILETIME_UNIX_EPOCH) / 10_000
}

/// 휴지통 복원 (BR-F-51 · 52). 결과 = `Restored(보고서)` (항목별 복원 · 찾지 못함 · 실패).
pub fn restore(
    owner: Option<HWND>,
    record: &RecycledRecord,
    ctx: &TaskContext<'_>,
) -> AppResult<TaskOutcome> {
    let listings = list_recycle_bin(ctx)?;
    let entries: Vec<BinEntry> = listings.iter().map(|l| l.entry.clone()).collect();
    let picks = pick_restore(record, &entries);
    let mut results = Vec::with_capacity(picks.len());
    for pick in picks {
        let result = match pick {
            RestorePick::NotFound => ItemRestore::NotFound,
            RestorePick::Found(index) => match undelete(owner, &listings[index].item) {
                Ok(()) => ItemRestore::Restored,
                Err(error) => ItemRestore::Failed(error.summary()),
            },
        };
        results.push(result);
    }
    Ok(TaskOutcome::Restored(RestoreReport {
        record: record.clone(),
        results,
    }))
}

/// 휴지통 목록 항목의 "복원" (`undelete` 동사). 문자열 동사가 안 되면 같은 동사의 명령 위치로 실행한다.
fn undelete(owner: Option<HWND>, item: &IShellItem) -> AppResult<()> {
    // SAFETY: 살아 있는 셸 항목, 바인드 문맥 없음.
    let menu: IContextMenu =
        unsafe { item.BindToHandler(None, &BHID_SFUIObject) }.or_shell("휴지통 항목 메뉴 열기")?;
    // SAFETY: 인수 없는 생성, 아래에서 DestroyMenu.
    let hmenu = unsafe { CreatePopupMenu() }.or_shell("메뉴 만들기")?;
    let invoked = (|| -> AppResult<()> {
        // 많은 처리기가 QueryContextMenu 뒤에만 동사를 받는다. 성공 코드 = 명령 수.
        // SAFETY: 방금 만든 메뉴, 명령 ID 범위 1 ~ 0x7FFF.
        let hr = unsafe { menu.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_NORMAL) };
        if hr.is_err() {
            return Err(shell_error(hr, "휴지통 항목 메뉴 준비"));
        }
        let count = (hr.0 as u32) & 0xFFFF;
        let by_verb = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: owner.unwrap_or_default(),
            lpVerb: s!("undelete"),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 구조체, 동사 문자열은 정적 상수.
        let first = unsafe { menu.InvokeCommand(&by_verb) };
        if first.is_ok() {
            return Ok(());
        }
        let offset = (0..count.max(1))
            .find(|&offset| {
                verb_of(&menu, offset).is_some_and(|v| v.eq_ignore_ascii_case("undelete"))
            })
            .ok_or_else(|| {
                AppError::not_found(format!(
                    "휴지통 항목에 복원 명령이 없습니다 (명령 {count}개, 문자열 동사 {:?})",
                    first.as_ref().err().map(windows::core::Error::code)
                ))
            })?;
        let by_offset = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: owner.unwrap_or_default(),
            // MAKEINTRESOURCEA(offset): 명령 위치를 포인터 자리에 넣는 문서화된 방식.
            lpVerb: PCSTR(offset as usize as *const u8),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: 크기를 채운 구조체, 명령 위치는 QueryContextMenu 범위 안.
        unsafe { menu.InvokeCommand(&by_offset) }.or_shell("휴지통 항목 복원")
    })();
    // SAFETY: 위에서 만든 메뉴, 1번만 없앤다.
    let _ = unsafe { DestroyMenu(hmenu) };
    invoked
}

/// 명령 위치의 정식 동사 (`GCS_VERBW`: PSTR 버퍼에 UTF-16 이 들어옴).
fn verb_of(menu: &IContextMenu, offset: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    // SAFETY: 버퍼 길이 (UTF-16 글자 수) 를 함께 넘긴다.
    unsafe {
        menu.GetCommandString(
            offset as usize,
            GCS_VERBW,
            None,
            PSTR(buffer.as_mut_ptr().cast::<u8>()),
            buffer.len() as u32,
        )
    }
    .ok()?;
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    (len > 0).then(|| String::from_utf16_lossy(&buffer[..len]))
}
