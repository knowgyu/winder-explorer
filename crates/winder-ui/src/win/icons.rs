//! 아이콘 비트맵 캐시 (LC-10 IconCache 의 UI 쪽, BR-F-72, 설계 Q9-A).
//!
//! 아이콘 인덱스 (시스템 이미지 목록) 는 작업 스레드가 열거 중에 함께 조회하고 (`winder-shell`), 여기서는 UI
//! 스레드에서 (인덱스, 픽셀 크기, DPI) 키로 Direct2D 비트맵을 LRU 512개까지 보관한다. 원하는 크기 이상인
//! 가장 작은 시스템 이미지 목록에서 아이콘을 꺼내 줄여 그린다 (DPI 에 맞는 선명도). 그래픽 장치가 바뀌면
//! (렌더 문맥의 장치 세대) 비트맵은 쓸 수 없으므로 비운다. 아직 인덱스를 모르는 항목은 기본 아이콘 (폴더 ·
//! 문서 재고 아이콘) 으로 먼저 그린다.

use std::mem::size_of;

use winder_shell::log_debug;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    SHGSI_SYSICONINDEX, SHGetImageList, SHGetStockIconInfo, SHIL_EXTRALARGE, SHIL_LARGE,
    SHIL_SMALL, SHSTOCKICONID, SHSTOCKICONINFO, SIID_DOCNOASSOC, SIID_FOLDER,
};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

use super::render::RenderContext;
use crate::lru::{ICON_CACHE_CAPACITY, LruCache};

/// 캐시 키 (logical-components: 인덱스 · 크기 · DPI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IconKey {
    /// 시스템 이미지 목록 인덱스.
    pub index: i32,
    /// 그릴 크기 (픽셀).
    pub size: u32,
    /// 창 DPI.
    pub dpi: u32,
}

/// [`IconCache::bitmap`] 결과.
#[derive(Debug, Clone)]
pub enum IconBitmap {
    /// 그릴 비트맵.
    Ready(ID2D1Bitmap),
    /// 이번 그리기의 예산을 넘어 만들지 않음 (다음 그리기에서).
    Deferred,
    /// 만들 수 없음 (목록 · 아이콘 · 변환 실패).
    Unavailable,
}

/// 아이콘 비트맵 캐시 (UI 스레드 전용).
pub struct IconCache {
    bitmaps: LruCache<IconKey, ID2D1Bitmap>,
    device: u64,
    lists: Option<Vec<(u32, IImageList)>>,
    defaults: Option<(Option<i32>, Option<i32>)>,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    /// 빈 캐시 (한도 512).
    pub fn new() -> Self {
        Self {
            bitmaps: LruCache::new(ICON_CACHE_CAPACITY),
            device: 0,
            lists: None,
            defaults: None,
        }
    }

    /// 보관 중인 비트맵 수.
    pub fn len(&self) -> usize {
        self.bitmaps.len()
    }

    /// 비었는지.
    pub fn is_empty(&self) -> bool {
        self.bitmaps.is_empty()
    }

    /// 모두 버린다.
    pub fn clear(&mut self) {
        self.bitmaps.clear();
    }

    /// 기본 아이콘 인덱스 (폴더 · 연결 없는 문서 재고 아이콘).
    pub fn default_index(&mut self, folder: bool) -> Option<i32> {
        let (folder_index, file_index) = *self
            .defaults
            .get_or_insert_with(|| (stock_index(SIID_FOLDER), stock_index(SIID_DOCNOASSOC)));
        if folder { folder_index } else { file_index }
    }

    /// `index` 아이콘을 `size` 픽셀로 그릴 비트맵. 캐시에 없으면 `may_create` 일 때만 만든다 (그리기 1회의
    /// 시간 예산, NFR-03): 만들지 않았으면 [`IconBitmap::Deferred`] → 호출 측이 기본 아이콘으로 그리고 다시
    /// 그리기를 요청한다.
    pub fn bitmap(
        &mut self,
        render: &mut RenderContext,
        index: i32,
        size: u32,
        dpi: u32,
        may_create: bool,
    ) -> IconBitmap {
        if render.device_generation() != self.device {
            self.bitmaps.clear();
            self.device = render.device_generation();
        }
        let key = IconKey { index, size, dpi };
        if let Some(bitmap) = self.bitmaps.get(&key) {
            return IconBitmap::Ready(bitmap.clone());
        }
        if !may_create {
            return IconBitmap::Deferred;
        }
        let Some(list) = self.list_for(size) else {
            return IconBitmap::Unavailable;
        };
        // SAFETY: 살아 있는 시스템 이미지 목록, 문서화된 그리기 플래그. 돌려받은 아이콘은 아래에서 없앤다.
        let Ok(icon) = (unsafe { list.GetIcon(index, ILD_TRANSPARENT.0) }) else {
            return IconBitmap::Unavailable;
        };
        let bitmap = render.bitmap_from_icon(icon);
        // SAFETY: GetIcon 이 새로 만든 아이콘, 1번만 없앤다.
        let _ = unsafe { DestroyIcon(icon) };
        match bitmap {
            Ok(bitmap) => {
                self.bitmaps.insert(key, bitmap.clone());
                IconBitmap::Ready(bitmap)
            }
            Err(error) => {
                log_debug!("아이콘 비트맵 실패 (인덱스 {index}): {error}");
                IconBitmap::Unavailable
            }
        }
    }

    /// `size` 이상인 가장 작은 시스템 이미지 목록 (없으면 가장 큰 것).
    fn list_for(&mut self, size: u32) -> Option<IImageList> {
        let lists = self.lists.get_or_insert_with(load_lists);
        lists
            .iter()
            .find(|(list_size, _)| *list_size >= size)
            .or_else(|| lists.last())
            .map(|(_, list)| list.clone())
    }
}

/// 시스템 이미지 목록 (작은 · 큰 · 아주 큰) 과 실제 아이콘 크기, 크기 순.
fn load_lists() -> Vec<(u32, IImageList)> {
    let mut lists = Vec::new();
    for kind in [SHIL_SMALL, SHIL_LARGE, SHIL_EXTRALARGE] {
        // SAFETY: 문서화된 목록 종류, 셸이 공유 목록 인터페이스를 돌려준다.
        let Ok(list) = (unsafe { SHGetImageList::<IImageList>(kind as i32) }) else {
            continue;
        };
        let (mut cx, mut cy) = (0i32, 0i32);
        // SAFETY: 살아 있는 목록, out 변수는 지역.
        if unsafe { list.GetIconSize(&mut cx, &mut cy) }.is_ok() && cx > 0 {
            lists.push((cx as u32, list));
        }
    }
    lists.sort_by_key(|(size, _)| *size);
    lists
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
