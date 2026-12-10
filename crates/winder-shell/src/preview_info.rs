//! check:worker-module — 이 모듈의 함수는 작업 스레드 (STA) 에서만 부른다 (AC-33-4, BR-F-82).
//!
//! 미리보기 정보 · 썸네일 (LC-41, U4 BR-C-34): 이름 · 크기 · 유형 · 수정 날짜 (Windows 사용자 지역 형식,
//! `StrFormatByteSizeEx` · `GetDateFormatEx` · `GetTimeFormatEx`) + 썸네일 (`IShellItemImageFactory::GetImage`
//! `SIIGBF_THUMBNAILONLY`, 장변 <= `THUMBNAIL_MAX_PX`) → 32bpp 미리 곱한 BGRA 픽셀 (`preview::Thumbnail`,
//! 비트맵 핸들은 이 함수 안에서 해제). 오류 경계 = 작업 실행기.
//!
//! - 크기: 폴더 (zip 제외) · 가상 항목 = 없음. 유형 = 셸 속성 `System.ItemTypeText`
//! - 썸네일 없음 (처리기 없음 · 실패) = `None` (오류 아님, 화면 계층이 큰 아이콘)
//! - 알파: 셸 비트맵의 알파가 모두 0 (알파 없는 그림) 이면 불투명 (255) 으로, 아니면 미리 곱한 값으로 보고 색을
//!   알파 이하로 자른다 (Direct2D 미리 곱한 형식 불변식)

use std::mem::size_of;

use winder_core::error::{AppError, AppResult};
use winder_core::preview::{PreviewInfo, THUMBNAIL_MAX_PX, Thumbnail};
use winder_core::task::{FileTime, ItemId};
use windows::Win32::Foundation::{FILETIME, SIZE, SYSTEMTIME};
use windows::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::Storage::EnhancedStorage::{PKEY_DateModified, PKEY_ItemTypeText, PKEY_Size};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::{
    IShellItem2, IShellItemImageFactory, SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT,
    SHCreateItemFromIDList, SIGDN_NORMALDISPLAY, SIIGBF_THUMBNAILONLY, StrFormatByteSizeEx,
};
use windows::core::{Interface, PCWSTR};

use crate::boundary::ShellResultExt;
use crate::com::take_co_string;
use crate::pidl::Pidl;
use crate::task::TaskContext;

/// 미리보기 정보 · 썸네일 (`TaskKind::LoadPreviewInfo`). `thumbnail_px` = 썸네일 장변 (0 = 썸네일 없음,
/// [`THUMBNAIL_MAX_PX`] 로 자름). 취소 = `Cancelled` 오류.
pub fn load_preview_info(
    item: &ItemId,
    thumbnail_px: u32,
    ctx: &TaskContext<'_>,
) -> AppResult<PreviewInfo> {
    let shell_item = shell_item2(item)?;
    // SAFETY: 살아 있는 셸 항목, 반환 문자열은 CoTaskMemAlloc (take_co_string 이 해제).
    let name = unsafe { shell_item.GetDisplayName(SIGDN_NORMALDISPLAY) }
        .map(|text| unsafe { take_co_string(text) })
        .or_shell("항목 이름 읽기")?;
    // SAFETY: 살아 있는 셸 항목, 속성 마스크만 넘긴다 (S_FALSE = 일부만 참, 값은 그대로 받음).
    let attributes =
        unsafe { shell_item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }.map_or(0, |found| found.0);
    let plain_folder = attributes & SFGAO_FOLDER.0 != 0 && attributes & SFGAO_STREAM.0 == 0;
    let size = if plain_folder {
        None
    } else {
        // SAFETY: 살아 있는 셸 항목, 정적 속성 키.
        unsafe { shell_item.GetUInt64(&PKEY_Size) }.ok()
    };
    let type_text = item_string(&shell_item, &PKEY_ItemTypeText);
    // SAFETY: 살아 있는 셸 항목, 정적 속성 키.
    let modified = unsafe { shell_item.GetFileTime(&PKEY_DateModified) }
        .ok()
        .map(file_time)
        .filter(|t| t.0 != 0);
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    let thumbnail = if thumbnail_px == 0 {
        None
    } else {
        thumbnail(&shell_item, thumbnail_px.min(THUMBNAIL_MAX_PX))
    };
    if ctx.is_cancelled() {
        return Err(AppError::cancelled());
    }
    Ok(PreviewInfo {
        item: item.clone(),
        name,
        size,
        size_text: size.and_then(format_size),
        type_text,
        modified,
        modified_text: modified.and_then(format_file_time),
        thumbnail,
    })
}

/// `ItemId` → `IShellItem2`.
pub(crate) fn shell_item2(item: &ItemId) -> AppResult<IShellItem2> {
    let pidl = Pidl::from_item_id(item)?;
    // SAFETY: 소유한 올바른 절대 PIDL (호출 동안 유효).
    unsafe { SHCreateItemFromIDList(pidl.as_ptr()) }.or_shell("셸 항목 만들기")
}

/// 문자열 속성 (없음 · 빈 문자열 = `None`).
pub(crate) fn item_string(
    item: &IShellItem2,
    key: &windows::Win32::Foundation::PROPERTYKEY,
) -> Option<String> {
    // SAFETY: 살아 있는 셸 항목, 속성 키 참조 (호출 동안 유효).
    let text = unsafe { item.GetString(key) }.ok()?;
    // SAFETY: GetString 이 CoTaskMemAlloc 으로 돌려준 문자열.
    let text = unsafe { take_co_string(text) };
    (!text.is_empty()).then_some(text)
}

fn file_time(time: FILETIME) -> FileTime {
    FileTime((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime))
}

/// 크기 표시 문구 (Windows 사용자 지역 형식, `StrFormatByteSizeEx`, 예: "1.20KB").
pub fn format_size(bytes: u64) -> Option<String> {
    let mut buffer = [0u16; 64];
    // SAFETY: 지역 버퍼 (길이를 함께 넘김).
    unsafe {
        StrFormatByteSizeEx(
            bytes,
            SFBS_FLAGS_ROUND_TO_NEAREST_DISPLAYED_DIGIT,
            &mut buffer,
        )
    }
    .ok()?;
    wide_text(&buffer)
}

/// 파일 시각 (UTC) → 사용자 지역 날짜 · 시각 문구 (짧은 날짜 + 초 없는 시각, 탐색기와 같은 모양).
pub fn format_file_time(time: FileTime) -> Option<String> {
    let utc_file = FILETIME {
        dwLowDateTime: time.0 as u32,
        dwHighDateTime: (time.0 >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    // SAFETY: 지역 입력 · 출력 구조체.
    unsafe { FileTimeToSystemTime(&utc_file, &mut utc) }.ok()?;
    let mut local = SYSTEMTIME::default();
    // SAFETY: 지금 시간대 (None), 지역 입력 · 출력 구조체.
    unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.ok()?;
    let mut date = [0u16; 128];
    // SAFETY: 사용자 기본 지역 (null 이름), 지역 시각 · 버퍼 (길이를 함께 넘김), 기본 달력.
    let written = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            DATE_SHORTDATE,
            Some(&local),
            PCWSTR::null(),
            Some(&mut date),
            PCWSTR::null(),
        )
    };
    if written == 0 {
        return None;
    }
    let mut clock = [0u16; 128];
    // SAFETY: 위와 같음 (시각 형식).
    let written = unsafe {
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            Some(&local),
            PCWSTR::null(),
            Some(&mut clock),
        )
    };
    let date = wide_text(&date)?;
    if written == 0 {
        return Some(date);
    }
    match wide_text(&clock) {
        Some(clock) => Some(format!("{date} {clock}")),
        None => Some(date),
    }
}

/// NUL 종료 UTF-16 버퍼 → 문자열 (빈 문자열 = `None`).
fn wide_text(buffer: &[u16]) -> Option<String> {
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    (!text.is_empty()).then_some(text)
}

/// 셸 썸네일 (`SIIGBF_THUMBNAILONLY`, 장변 `px`) → 픽셀. 실패 · 없음 = `None`.
fn thumbnail(item: &IShellItem2, px: u32) -> Option<Thumbnail> {
    let factory = item.cast::<IShellItemImageFactory>().ok()?;
    let side = i32::try_from(px).ok()?;
    // SAFETY: 살아 있는 이미지 공장, 크기 · 플래그 값. 성공하면 비트맵 소유권을 받는다 (OwnedBitmap 이 해제).
    let bitmap =
        unsafe { factory.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY) }.ok()?;
    let bitmap = OwnedBitmap(bitmap);
    let pixels = bitmap.pixels()?;
    (pixels.width <= THUMBNAIL_MAX_PX && pixels.height <= THUMBNAIL_MAX_PX).then_some(pixels)
}

/// 이 작업 스레드가 받은 비트맵 핸들 (버리면 해제, 핸들은 스레드 밖으로 나가지 않음).
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: GetImage 가 넘긴 비트맵 (소유), 여기서 1번만 해제.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

impl OwnedBitmap {
    /// 32bpp 위에서 아래 행 순서 BGRA 로 읽는다.
    fn pixels(&self) -> Option<Thumbnail> {
        let mut info = BITMAP::default();
        // SAFETY: 소유한 비트맵, 출력 = 지역 BITMAP (크기를 함께 넘김).
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(self.0.0),
                size_of::<BITMAP>() as i32,
                Some((&raw mut info).cast()),
            )
        };
        if got == 0 {
            return None;
        }
        let width = u32::try_from(info.bmWidth).ok().filter(|&w| w > 0)?;
        let height = info.bmHeight.unsigned_abs();
        if height == 0 {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: info.bmWidth,
                // 음수 높이 = 위에서 아래 행 순서.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: 화면 호환 메모리 DC (기본 화면), 아래에서 해제.
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return None;
        }
        // SAFETY: 소유한 비트맵 (DC 에 선택하지 않음), 출력 버퍼 = 폭 x 높이 x 4 바이트 (32bpp, 행 간격 = 폭 x 4),
        // 지역 BITMAPINFO.
        let lines = unsafe {
            GetDIBits(
                dc,
                self.0,
                0,
                height,
                Some(bgra.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            )
        };
        // SAFETY: 위에서 만든 DC, 1번만 해제.
        let _ = unsafe { DeleteDC(dc) };
        if u32::try_from(lines).ok()? != height {
            return None;
        }
        premultiply_fix(&mut bgra);
        Some(Thumbnail {
            width,
            height,
            bgra,
        })
    }
}

/// 알파가 모두 0 = 불투명으로, 아니면 색을 알파 이하로 (미리 곱한 형식 불변식).
fn premultiply_fix(bgra: &mut [u8]) {
    let has_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
    for pixel in bgra.chunks_exact_mut(4) {
        if has_alpha {
            let alpha = pixel[3];
            for channel in &mut pixel[..3] {
                *channel = (*channel).min(alpha);
            }
        } else {
            pixel[3] = u8::MAX;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::premultiply_fix;

    #[test]
    fn alpha_is_fixed_for_premultiplied_pixels() {
        let mut opaque = vec![10, 20, 30, 0, 40, 50, 60, 0];
        premultiply_fix(&mut opaque);
        assert_eq!(opaque, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        let mut alpha = vec![200, 20, 30, 100, 0, 0, 0, 0];
        premultiply_fix(&mut alpha);
        assert_eq!(alpha, vec![100, 20, 30, 100, 0, 0, 0, 0]);
    }
}
