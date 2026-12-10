//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 세부 정보 (LC-43, U4 BR-C-41): `IShellItem2::GetPropertyStore` → `PKEY_PropList_PreviewDetails` 목록 →
//! `PSFormatForDisplay` → (속성 표시 이름, 값) 행. 여러 항목 = 개수 · 파일 합계 크기, 선택 없음 = 현재 폴더,
//! 읽기 실패 = 이름 · 종류만. 읽기 전용.
//!
//! - 행 이름 = Windows 속성 표시 이름 (`IPropertyDescription::GetDisplayName`, OS 언어), 값 = 표시 문자열
//!   (`PSFormatForDisplayAlloc`, 사용자 지역 형식). 값이 비어 있는 속성은 뺀다 (탐색기 세부 정보 창과 같음)
//! - 1개 항목 · 폴더: 목록 순서 그대로. 목록을 못 읽거나 비면 이름 · 유형 2행
//! - 여러 항목: 크기 1행 (폴더 제외 파일 합계, `System.Size` 표시 이름 + `StrFormatByteSizeEx`). 개수 문구
//!   ("{0}개 항목 선택") 는 화면 계층이 `DetailsTarget::Items` 길이로 문자열 표에서 만든다
//! - 빈 선택 (`Items([])`) = 행 없음

use winder_core::error::{AppError, AppResult};
use winder_core::preview::{DetailsResult, DetailsTarget};
use winder_core::task::ItemId;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_ItemNameDisplay, PKEY_ItemTypeText, PKEY_PropList_PreviewDetails, PKEY_Size,
};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_BESTEFFORT, GPS_DEFAULT, IPropertyDescription, IPropertyDescriptionList, IPropertyStore,
    PDFF_DEFAULT, PSFormatForDisplayAlloc, PSGetPropertyDescription,
};
use windows::Win32::UI::Shell::{IShellItem2, SIGDN_NORMALDISPLAY};
use windows::core::Interface;

use crate::boundary::ShellResultExt;
use crate::com::take_co_string;
use crate::pidl::Pidl;
use crate::preview_info::{format_size, item_string, shell_item2};
use crate::task::TaskContext;

/// 세부 정보 (`TaskKind::LoadDetails`). 취소 = `Cancelled` 오류.
pub fn load_details(target: &DetailsTarget, ctx: &TaskContext<'_>) -> AppResult<DetailsResult> {
    let rows = match target {
        DetailsTarget::Items(items) => match items.as_slice() {
            [] => Vec::new(),
            [one] => item_rows(one, ctx)?,
            many => many_rows(many, ctx)?,
        },
        DetailsTarget::Folder(location) => {
            item_rows(&Pidl::from_location(location)?.to_item_id(), ctx)?
        }
    };
    Ok(DetailsResult {
        target: target.clone(),
        rows,
    })
}

/// 항목 1개의 속성 목록 행 (못 읽으면 이름 · 유형).
fn item_rows(id: &ItemId, ctx: &TaskContext<'_>) -> AppResult<Vec<(String, String)>> {
    let item = shell_item2(id)?;
    match property_rows(&item, ctx) {
        Ok(rows) if !rows.is_empty() => Ok(rows),
        Err(error) if error.kind == winder_core::error::ErrorKind::Cancelled => Err(error),
        _ => Ok(fallback_rows(&item)),
    }
}

/// 미리보기 세부 정보 목록 (`System.PropList.PreviewDetails`) 의 표시 행.
fn property_rows(item: &IShellItem2, ctx: &TaskContext<'_>) -> AppResult<Vec<(String, String)>> {
    // SAFETY: 살아 있는 셸 항목, 정적 속성 키.
    let list: IPropertyDescriptionList =
        unsafe { item.GetPropertyDescriptionList(&PKEY_PropList_PreviewDetails) }
            .or_shell("세부 정보 속성 목록 읽기")?;
    // SAFETY: 살아 있는 셸 항목, 문서화된 플래그 (기본 실패 = 가능한 만큼).
    let store: IPropertyStore = unsafe { item.GetPropertyStore(GPS_DEFAULT) }
        .or_else(|_| unsafe { item.GetPropertyStore(GPS_BESTEFFORT) })
        .or_shell("속성 저장소 열기")?;
    // SAFETY: 살아 있는 목록.
    let count = unsafe { list.GetCount() }.or_shell("세부 정보 속성 개수")?;
    let mut rows = Vec::new();
    for index in 0..count {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        // SAFETY: 살아 있는 목록, 범위 안 순번.
        let Ok(description) = (unsafe { list.GetAt::<IPropertyDescription>(index) }) else {
            continue;
        };
        if let Some(row) = property_row(&description, &store) {
            rows.push(row);
        }
    }
    Ok(rows)
}

/// 속성 1개 → (표시 이름, 값). 값이 없거나 빈 문자열 = `None`.
fn property_row(
    description: &IPropertyDescription,
    store: &IPropertyStore,
) -> Option<(String, String)> {
    let mut key = PROPERTYKEY::default();
    // SAFETY: 살아 있는 속성 설명, 출력 = 지역 키.
    unsafe { description.GetPropertyKey(&mut key) }.ok()?;
    // SAFETY: 살아 있는 저장소, 지역 키. 값은 PROPVARIANT (버리면 해제).
    let value = unsafe { store.GetValue(&key) }.ok()?;
    if value.is_empty() {
        return None;
    }
    // SAFETY: 지역 키 · 값 (호출 동안 유효), 반환 문자열은 CoTaskMemAlloc.
    let text = unsafe { PSFormatForDisplayAlloc(&key, &value, PDFF_DEFAULT) }.ok()?;
    // SAFETY: 위 호출이 돌려준 CoTaskMemAlloc 문자열.
    let text = unsafe { take_co_string(text) };
    let label = display_name(description)?;
    (!text.is_empty()).then_some((label, text))
}

/// 속성 표시 이름 (OS 언어).
fn display_name(description: &IPropertyDescription) -> Option<String> {
    // SAFETY: 살아 있는 속성 설명, 반환 문자열은 CoTaskMemAlloc.
    let name = unsafe { description.GetDisplayName() }.ok()?;
    // SAFETY: 위 호출이 돌려준 CoTaskMemAlloc 문자열.
    let name = unsafe { take_co_string(name) };
    (!name.is_empty()).then_some(name)
}

/// 속성 키의 표시 이름 (속성 설명 조회).
fn key_display_name(key: &PROPERTYKEY) -> Option<String> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: 정적 속성 키, 요청 인터페이스 ID, 출력 = 지역 포인터.
    unsafe { PSGetPropertyDescription(key, &IPropertyDescription::IID, &mut raw) }.ok()?;
    // SAFETY: 성공하면 참조 1개를 가진 IPropertyDescription 포인터 (소유권을 받음).
    let description = unsafe { IPropertyDescription::from_raw(raw) };
    display_name(&description)
}

/// 읽기 실패 대체 행: 이름 · 유형.
fn fallback_rows(item: &IShellItem2) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    // SAFETY: 살아 있는 셸 항목, 반환 문자열은 CoTaskMemAlloc.
    if let Ok(name) = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) } {
        // SAFETY: 위 호출이 돌려준 CoTaskMemAlloc 문자열.
        let name = unsafe { take_co_string(name) };
        if let Some(label) = key_display_name(&PKEY_ItemNameDisplay) {
            rows.push((label, name));
        }
    }
    if let (Some(label), Some(text)) = (
        key_display_name(&PKEY_ItemTypeText),
        item_string(item, &PKEY_ItemTypeText),
    ) {
        rows.push((label, text));
    }
    rows
}

/// 여러 항목: 파일 합계 크기 1행 (폴더 · 크기 모름 제외).
fn many_rows(items: &[ItemId], ctx: &TaskContext<'_>) -> AppResult<Vec<(String, String)>> {
    let mut total = 0u64;
    for id in items {
        if ctx.is_cancelled() {
            return Err(AppError::cancelled());
        }
        let Ok(item) = shell_item2(id) else {
            continue;
        };
        // SAFETY: 살아 있는 셸 항목, 속성 마스크만 넘긴다.
        let attributes =
            unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.map_or(0, |found| found.0);
        if attributes & SFGAO_FOLDER.0 != 0 && attributes & SFGAO_STREAM.0 == 0 {
            continue;
        }
        // SAFETY: 살아 있는 셸 항목, 정적 속성 키.
        if let Ok(size) = unsafe { item.GetUInt64(&PKEY_Size) } {
            total = total.saturating_add(size);
        }
    }
    Ok(match (key_display_name(&PKEY_Size), format_size(total)) {
        (Some(label), Some(text)) => vec![(label, text)],
        _ => Vec::new(),
    })
}
