//! 창 오른쪽 패널 · 경계 (LC-44 SidePanelHost 의 창 부분, BR-C-38 ~ 41, 계획 Step C12 골격 → 트랙 UP Step C16).
//!
//! 창 2종 (클래스 등록 = `win::register_u4_classes`, 만들기 · 배치 · 상태 = `app/preview_ui.rs`):
//!
//! | 창 | 내용 |
//! | --- | --- |
//! | 오른쪽 패널 `Winder.SidePanel` (`IDC_SIDE_PANEL`) | 미리보기 창 = 위 처리기 자리 (미리보기 스레드 소유 자식 창, `WS_CLIPCHILDREN`) · 썸네일 · 큰 아이콘 + 아래 정보 4가지, 세부 정보 창 = `win::details` (세로 스크롤) |
//! | 경계 `Winder.SideDivider` (`IDC_SIDE_DIVIDER`) | 끌기 = 이 창만 따라 움직이고 놓을 때 `Command::SideWidth(DIP)` 1회 (200 DIP ~ 창 폭 절반) |
//!
//! 이 파일 = 창 프로시저 (경계 [`guarded`] 안에서 `app/preview_ui.rs` 로 넘김) + 그리기 도구 (GDI): 썸네일
//! DIB ([`Dib`], 미리 곱한 BGRA → 32bpp 위에서 아래 DIB → `GdiAlphaBlend`), 큰 아이콘 ([`BigIcons`], 시스템 이미지
//! 목록 아주 큰 크기), 미리보기 창 그리기 ([`paint_preview`]). 색 = 팔레트만 (고대비 포함, BR-F-63).
//!
//! 설계 변경 (계획 C16 "썸네일 → Direct2D 비트맵 (UC 장치 사용, 없으면 GDI 비트맵)"): 오른쪽 패널은 GDI 경로만
//! 쓴다. 장치는 트랙 UC 의 칼럼뷰 창 전용이고, 오른쪽 패널은 그림 1장 · 글자 몇 줄이라 GDI 로 충분 (장치 손실
//! 처리 없음). 칼럼뷰 미리보기 열은 UC 가 같은 픽셀로 자기 장치 비트맵을 만든다 (`thumbs::ThumbCache<B>`).
//! 처리기 자리 창에는 동기 호출을 하지 않는다 (`WS_CLIPCHILDREN` 으로 그 위에 그리지 않기만).

use std::ffi::c_void;
use std::mem::size_of;

use winder_core::strings::{StrKey, text as label};
use winder_core::task::ItemId;
use winder_core::theme::Palette;
use winder_shell::log_debug;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DT_CENTER, DeleteDC, DeleteObject,
    GdiAlphaBlend, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    SHGSI_SYSICONINDEX, SHGetImageList, SHGetStockIconInfo, SHIL_EXTRALARGE, SHIL_JUMBO,
    SHSTOCKICONID, SHSTOCKICONINFO, SIID_DOCNOASSOC, SIID_FOLDER,
};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON};

use super::app::{self, preview_ui};
use super::{GdiFont, default_proc, guarded, text, text_with};
use crate::geometry::{Rect, scale};
use crate::thumbs::{fit_within, thumb_bytes};

/// 바깥 여백 (DIP).
pub(crate) const PANEL_PADDING_DIP: i32 = 12;
/// 정보 1줄 높이 (DIP).
pub(crate) const INFO_ROW_DIP: i32 = 22;
/// 정보 줄 수 (이름 · 유형 · 크기 · 수정한 날짜, BR-C-34).
pub(crate) const INFO_ROWS: i32 = 4;
/// 큰 아이콘 크기 (DIP).
pub(crate) const BIG_ICON_DIP: i32 = 96;
/// 큰 아이콘 핸들 보관 수.
const BIG_ICON_KEEP: usize = 8;

/// 오른쪽 패널 창 프로시저: 경계 ([`guarded`]) 안에서 `app/preview_ui.rs` 가 처리 (그리기 · 크기 · 스크롤).
pub(crate) extern "system" fn side_panel_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("오른쪽 패널", hwnd, msg, wparam, lparam, || {
        app::current()
            .and_then(|inner| preview_ui::panel_message(&inner, hwnd, msg, wparam, lparam))
            .unwrap_or_else(|| default_proc(hwnd, msg, wparam, lparam))
    })
}

/// 오른쪽 패널 경계 창 프로시저: 끌기 중 폭 = 이 창 위치, 놓을 때 `Command::SideWidth(DIP)` 1회
/// (`app/preview_ui.rs`).
pub(crate) extern "system" fn divider_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    guarded("오른쪽 패널 경계", hwnd, msg, wparam, lparam, || {
        app::current()
            .and_then(|inner| preview_ui::divider_message(&inner, hwnd, msg, wparam, lparam))
            .unwrap_or_else(|| default_proc(hwnd, msg, wparam, lparam))
    })
}

// ---------- 미리보기 창 내용 ----------

/// 처리기 자리 상태 (그리기용).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandlerView {
    /// 머묾 · 로딩 중 · 처리기 없음 · 미리보기 끔 (썸네일 · 아이콘을 그림).
    Waiting,
    /// 처리기 미리보기 표시 중 (자리 창이 덮음).
    Shown,
    /// 실패 · 시간 초과 ("미리 볼 수 없습니다" + 썸네일 · 아이콘).
    Failed,
}

/// 정보 4가지 (BR-C-34, 사용자 지역 형식 문구는 작업 스레드가 만듦).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InfoView {
    /// 표시 이름.
    pub(crate) name: String,
    /// 유형.
    pub(crate) type_text: Option<String>,
    /// 크기 (폴더 · 가상 항목 = 없음).
    pub(crate) size_text: Option<String>,
    /// 수정한 날짜.
    pub(crate) modified_text: Option<String>,
    /// 크기가 없음 (폴더 · 가상 항목 → 폴더 아이콘).
    pub(crate) folder: bool,
    /// 썸네일 크기 (있으면).
    pub(crate) thumb: Option<(u32, u32)>,
    /// 정보를 받은 번호 (`PreviewState::info_serial`): 나머지가 모두 같아도 새 그림이면 다시 그린다.
    pub(crate) serial: u64,
}

/// 미리보기 창에 그릴 내용 (화면 반영 비교 · 그리기 공통).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreviewView {
    /// 대상 (파일 1개, 없음 = "미리 볼 파일을 선택하세요").
    pub(crate) target: Option<ItemId>,
    /// 정보 (작업 결과가 오기 전 = 없음).
    pub(crate) info: Option<InfoView>,
    /// 처리기 자리 상태.
    pub(crate) handler: HandlerView,
    /// 시스템 이미지 목록 아이콘 인덱스 (칼럼뷰 열 항목에서, 모르면 재고 아이콘).
    pub(crate) icon: Option<i32>,
}

/// 미리보기 창 영역 나누기 (`client` = 패널 클라이언트): (처리기 자리 · 그림, 정보 4줄). 작으면 자리가 빈다.
pub(crate) fn preview_regions(client: Rect, dpi: u32) -> (Rect, Rect) {
    let pad = scale(PANEL_PADDING_DIP, dpi);
    let info_height = scale(INFO_ROW_DIP, dpi) * INFO_ROWS;
    let left = client.left + pad;
    let right = (client.right - pad).max(left);
    let bottom = (client.bottom - pad).max(client.top);
    let info_top = (bottom - info_height).max(client.top);
    let info = Rect::new(left, info_top, right, bottom);
    let slot_top = client.top + pad;
    let slot_bottom = (info_top - pad).max(slot_top);
    (Rect::new(left, slot_top, right, slot_bottom), info)
}

/// 미리보기 창 그리기 (바탕은 부르는 쪽이 칠함).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_preview(
    hdc: HDC,
    client: Rect,
    view: &PreviewView,
    thumb: Option<&Dib>,
    icons: &mut BigIcons,
    palette: &Palette,
    font: Option<&GdiFont>,
    dpi: u32,
) {
    if view.target.is_none() {
        text_with(
            hdc,
            label(StrKey::PreviewSelectFile),
            client,
            palette.secondary_text,
            font,
            DT_CENTER,
        );
        return;
    }
    let (slot, info_area) = preview_regions(client, dpi);
    let row = scale(INFO_ROW_DIP, dpi);
    if view.handler != HandlerView::Shown && !slot.is_empty() {
        // 실패 문구 1줄을 그림 아래에 남긴다.
        let picture = if view.handler == HandlerView::Failed {
            Rect::new(
                slot.left,
                slot.top,
                slot.right,
                (slot.bottom - row).max(slot.top),
            )
        } else {
            slot
        };
        let drawn = match (thumb, view.info.as_ref().and_then(|i| i.thumb)) {
            (Some(dib), Some(_)) => {
                let (w, h) = fit_within(
                    dib.width,
                    dib.height,
                    picture.width().unsigned_abs(),
                    picture.height().unsigned_abs(),
                );
                dib.draw(hdc, centered(picture, w as i32, h as i32));
                true
            }
            _ => false,
        };
        if !drawn {
            let size = scale(BIG_ICON_DIP, dpi)
                .min(picture.width())
                .min(picture.height());
            let folder = view.info.as_ref().is_some_and(|i| i.folder);
            icons.draw(hdc, view.icon, folder, centered(picture, size, size));
        }
        if view.handler == HandlerView::Failed {
            text_with(
                hdc,
                label(StrKey::PreviewUnavailable),
                Rect::new(slot.left, picture.bottom, slot.right, slot.bottom),
                palette.secondary_text,
                font,
                DT_CENTER,
            );
        }
    }
    let Some(info) = &view.info else {
        return;
    };
    let split = info_area.left + info_area.width() * 2 / 5;
    let mut top = info_area.top;
    text(
        hdc,
        &info.name,
        Rect::new(info_area.left, top, info_area.right, top + row),
        palette.text,
        font,
    );
    for (key, value) in [
        (StrKey::SortType, &info.type_text),
        (StrKey::SortSize, &info.size_text),
        (StrKey::SortDateModified, &info.modified_text),
    ] {
        top += row;
        let Some(value) = value else {
            continue;
        };
        text(
            hdc,
            label(key),
            Rect::new(info_area.left, top, split, top + row),
            palette.secondary_text,
            font,
        );
        text(
            hdc,
            value,
            Rect::new(split, top, info_area.right, top + row),
            palette.text,
            font,
        );
    }
}

/// `area` 가운데에 `width` x `height`.
fn centered(area: Rect, width: i32, height: i32) -> Rect {
    let left = area.left + (area.width() - width).max(0) / 2;
    let top = area.top + (area.height() - height).max(0) / 2;
    Rect::new(left, top, left + width.max(0), top + height.max(0))
}

// ---------- 썸네일 DIB ----------

/// 썸네일 그림 (32bpp 위에서 아래 DIB section, 미리 곱한 BGRA). Drop 에서 지움.
#[derive(Debug)]
pub(crate) struct Dib {
    bitmap: HBITMAP,
    /// 폭 (픽셀).
    pub(crate) width: u32,
    /// 높이 (픽셀).
    pub(crate) height: u32,
}

impl Dib {
    /// 픽셀 (행 간격 = 폭 x 4) 을 복사해 만든다. 크기가 맞지 않거나 만들 수 없으면 `None`.
    pub(crate) fn from_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<Self> {
        let bytes = thumb_bytes(width, height);
        if width == 0 || height == 0 || bgra.len() < bytes {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: i32::try_from(width).ok()?,
                // 음수 높이 = 위에서 아래 행 순서.
                biHeight: -i32::try_from(height).ok()?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: 크기를 채운 구조체, out 포인터는 지역. 화면 DC 없이 DIB section 을 만든다 (Drop 에서 지움).
        let bitmap =
            unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
        if bits.is_null() {
            // SAFETY: 방금 만든 비트맵, 1번만 지운다.
            let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
            return None;
        }
        // SAFETY: DIB section 은 폭 x 높이 x 4 바이트 (32bpp 행은 4바이트 정렬), 원본은 위에서 길이를 확인했다.
        unsafe { std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bytes) };
        Some(Self {
            bitmap,
            width,
            height,
        })
    }

    /// `dest` 에 맞춰 그린다 (알파 섞기).
    pub(crate) fn draw(&self, hdc: HDC, dest: Rect) {
        if hdc.is_invalid() || dest.is_empty() {
            return;
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: 그리는 중인 DC 와 호환 DC 에 우리 비트맵을 골라 섞어 그리고, 이전 비트맵을 돌려놓은 뒤 지운다.
        unsafe {
            let memory = CreateCompatibleDC(Some(hdc));
            if memory.is_invalid() {
                return;
            }
            let previous = SelectObject(memory, HGDIOBJ(self.bitmap.0));
            let _ = GdiAlphaBlend(
                hdc,
                dest.left,
                dest.top,
                dest.width(),
                dest.height(),
                memory,
                0,
                0,
                self.width as i32,
                self.height as i32,
                blend,
            );
            SelectObject(memory, previous);
            let _ = DeleteDC(memory);
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: CreateDIBSection 으로 만든 비트맵, 1번만 지운다 (DC 에서 골라 둔 채 두지 않음).
        let _ = unsafe { DeleteObject(HGDIOBJ(self.bitmap.0)) };
    }
}

// ---------- 큰 아이콘 ----------

/// 아이콘 핸들 (Drop 에서 없앰).
#[derive(Debug)]
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: GetIcon 이 새로 만든 아이콘, 1번만 없앤다.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// 큰 아이콘 (시스템 이미지 목록 아주 큰 크기 → 줄여 그림, UI 스레드 전용, 최근 [`BIG_ICON_KEEP`] 개 보관).
#[derive(Debug, Default)]
pub(crate) struct BigIcons {
    list: Option<Option<IImageList>>,
    stock: Option<(Option<i32>, Option<i32>)>,
    icons: Vec<(i32, OwnedIcon)>,
}

impl BigIcons {
    /// `index` 아이콘 (없으면 폴더 · 문서 재고 아이콘) 을 `dest` 크기로 그린다.
    pub(crate) fn draw(&mut self, hdc: HDC, index: Option<i32>, folder: bool, dest: Rect) {
        if hdc.is_invalid() || dest.is_empty() {
            return;
        }
        let index = index.or_else(|| {
            let (folder_index, file_index) = *self
                .stock
                .get_or_insert_with(|| (stock_index(SIID_FOLDER), stock_index(SIID_DOCNOASSOC)));
            if folder { folder_index } else { file_index }
        });
        let Some(icon) = index.and_then(|index| self.icon(index)) else {
            return;
        };
        // SAFETY: 그리는 중인 DC, 보관 중인 아이콘 핸들, 문서화된 그리기 플래그.
        let _ = unsafe {
            DrawIconEx(
                hdc,
                dest.left,
                dest.top,
                icon,
                dest.width(),
                dest.height(),
                0,
                None,
                DI_NORMAL,
            )
        };
    }

    /// 보관한 아이콘 (없으면 목록에서 꺼냄).
    fn icon(&mut self, index: i32) -> Option<HICON> {
        if let Some((_, icon)) = self.icons.iter().find(|(i, _)| *i == index) {
            return Some(icon.0);
        }
        let list = self.list.get_or_insert_with(load_big_list).clone()?;
        // SAFETY: 살아 있는 시스템 이미지 목록, 문서화된 그리기 플래그. 돌려받은 아이콘은 Drop 에서 없앤다.
        let icon = match unsafe { list.GetIcon(index, ILD_TRANSPARENT.0) } {
            Ok(icon) => icon,
            Err(error) => {
                log_debug!("큰 아이콘을 꺼내지 못함 (인덱스 {index}): {error}");
                return None;
            }
        };
        if self.icons.len() >= BIG_ICON_KEEP {
            self.icons.remove(0);
        }
        self.icons.push((index, OwnedIcon(icon)));
        Some(icon)
    }

    /// 보관한 아이콘 모두 없앰 (DPI · 테마 변경 · 창 닫기).
    pub(crate) fn clear(&mut self) {
        self.icons.clear();
    }
}

/// 가장 큰 시스템 이미지 목록 (256 → 48 px).
fn load_big_list() -> Option<IImageList> {
    [SHIL_JUMBO, SHIL_EXTRALARGE].into_iter().find_map(|kind| {
        // SAFETY: 문서화된 목록 종류, 셸이 공유 목록 인터페이스를 돌려준다.
        unsafe { SHGetImageList::<IImageList>(kind as i32) }.ok()
    })
}

/// 재고 아이콘의 시스템 이미지 목록 인덱스.
fn stock_index(id: SHSTOCKICONID) -> Option<i32> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: 크기를 채운 구조체, 인덱스만 요청 (아이콘 핸들 없음).
    unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX, &mut info) }.ok()?;
    Some(info.iSysImageIndex)
}
