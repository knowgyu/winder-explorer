//! 썸네일 캐시 (순수 LRU, U4 LC-42 ThumbnailCache, 계획 Step C16 · C17, 설계 Q4-A).
//!
//! - 키 = ([`ItemId`], 장변 픽셀, DPI): 같은 항목도 자리 폭 · 배율이 다르면 다른 그림 (NFR-15)
//! - 상한 = 현재 1장 + 최근 4장 ([`THUMB_CACHE_COUNT`] = 5장), 합계 [`THUMB_CACHE_BYTES`] (16 MB), 장변
//!   [`THUMBNAIL_MAX_PX`] (1024 px). 넘으면 가장 오래 쓰지 않은 것부터 뺀다. 방금 넣은 1장 (현재) 은 빼지 않는다
//! - 그림 자원 (GDI DIB · Direct2D 비트맵) 은 형식 인수 `B` 로 받는다. 이 모듈은 창 · Win32 호출이 없고, 빠진
//!   자원은 돌려주므로 (값 = Drop 으로 해제) 호출 쪽이 해제 시점을 안다. 장치 손실 · 장치 교체 = [`ThumbCache::clear`]
//! - U1 [`crate::lru::LruCache`] 재사용 (장수 상한), 바이트 상한은 이 모듈이 센다
//! - 썸네일은 핸들이 아닌 픽셀 값으로 온다 (`winder_core::preview::Thumbnail`, 미리 곱한 BGRA). 늦은 결과를
//!   버려도 새는 자원이 없고, 화면 계층이 그림 자원으로 1회 변환해 이 캐시에 넣는다 (LC-42 "HBITMAP" 의 변경)

use winder_core::preview::THUMBNAIL_MAX_PX;
use winder_core::task::ItemId;

use crate::lru::LruCache;

/// 캐시 장수 (현재 1 + 최근 4, 설계 Q4-A).
pub const THUMB_CACHE_COUNT: usize = 5;
/// 캐시 합계 바이트 상한 (16 MB, 설계 Q4-A).
pub const THUMB_CACHE_BYTES: usize = 16 * 1024 * 1024;
/// 픽셀당 바이트 (32bpp BGRA).
pub const THUMB_BYTES_PER_PIXEL: usize = 4;

/// 캐시 키 (LC-42: 항목 · 크기 · DPI).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    /// 대상 항목.
    pub item: ItemId,
    /// 요청한 장변 픽셀 (`LoadPreviewInfo.thumbnail_px`, 그림의 실제 크기는 이보다 작을 수 있음).
    pub size_px: u32,
    /// 창 DPI.
    pub dpi: u32,
}

/// 넣지 않은 이유.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbReject {
    /// 폭 · 높이가 0.
    Empty,
    /// 장변이 [`THUMBNAIL_MAX_PX`] 초과.
    TooLarge,
}

/// 그림 1장의 바이트 (폭 x 높이 x 4).
pub fn thumb_bytes(width: u32, height: u32) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(THUMB_BYTES_PER_PIXEL)
}

/// 캐시에 넣을 수 있는 크기인지 (반환 = 바이트).
pub fn thumb_fits(width: u32, height: u32) -> Result<usize, ThumbReject> {
    if width == 0 || height == 0 {
        return Err(ThumbReject::Empty);
    }
    if width.max(height) > THUMBNAIL_MAX_PX {
        return Err(ThumbReject::TooLarge);
    }
    Ok(thumb_bytes(width, height))
}

/// `width` x `height` 그림을 `box_width` x `box_height` 안에 비율을 지켜 넣은 크기. 키우지 않는다 (작은
/// 썸네일은 원래 크기), 0 이 아닌 변은 최소 1 픽셀. 그림이나 상자가 비면 `(0, 0)`.
pub fn fit_within(width: u32, height: u32, box_width: u32, box_height: u32) -> (u32, u32) {
    if width == 0 || height == 0 || box_width == 0 || box_height == 0 {
        return (0, 0);
    }
    if width <= box_width && height <= box_height {
        return (width, height);
    }
    // 가로 · 세로 배율 중 작은 쪽 (정수 계산: w / bw 와 h / bh 비교 = w * bh 와 h * bw 비교).
    let (w, h) = (u64::from(width), u64::from(height));
    let (bw, bh) = (u64::from(box_width), u64::from(box_height));
    let (out_w, out_h) = if w * bh >= h * bw {
        (bw, (h * bw / w).max(1))
    } else {
        ((w * bh / h).max(1), bh)
    };
    (
        u32::try_from(out_w).unwrap_or(box_width),
        u32::try_from(out_h).unwrap_or(box_height),
    )
}

/// 썸네일 그림 캐시 (UI 스레드 전용, 창당 1개).
#[derive(Debug)]
pub struct ThumbCache<B> {
    entries: LruCache<ThumbKey, (B, usize)>,
    bytes: usize,
    /// 마지막으로 그림을 만든 정보 번호 ([`Self::renew`]).
    serial: Option<u64>,
}

impl<B> Default for ThumbCache<B> {
    fn default() -> Self {
        Self::new()
    }
}

impl<B> ThumbCache<B> {
    /// 빈 캐시 (5장 · 16 MB).
    pub fn new() -> Self {
        Self {
            entries: LruCache::new(THUMB_CACHE_COUNT),
            bytes: 0,
            serial: None,
        }
    }

    /// 장수.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 비었는지.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 지금 합계 바이트.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// 있는지 (사용 순서는 바꾸지 않음).
    pub fn contains(&self, key: &ThumbKey) -> bool {
        self.entries.contains_key(key)
    }

    /// 꺼내기 (가장 최근 = 현재가 된다).
    pub fn get(&mut self, key: &ThumbKey) -> Option<&B> {
        self.entries.get(key).map(|(bitmap, _)| bitmap)
    }

    /// 보기만 (사용 순서는 바꾸지 않음, 그리기 중).
    pub fn peek(&self, key: &ThumbKey) -> Option<&B> {
        self.entries.peek(key).map(|(bitmap, _)| bitmap)
    }

    /// 넣기 (같은 키면 바꾼다, 넣은 것 = 가장 최근 = 현재). 반환 = 바꾼 그림과 상한 (장수 · 바이트) 을 넘어 뺀
    /// 그림들 (오래된 것부터). 크기가 맞지 않으면 넣지 않고 이유와 그림을 그대로 돌려준다.
    pub fn insert(
        &mut self,
        key: ThumbKey,
        width: u32,
        height: u32,
        bitmap: B,
    ) -> Result<Vec<(ThumbKey, B)>, (ThumbReject, B)> {
        let size = match thumb_fits(width, height) {
            Ok(size) => size,
            Err(reason) => return Err((reason, bitmap)),
        };
        let mut evicted = Vec::new();
        if let Some(old) = self.remove(&key) {
            evicted.push((key.clone(), old));
        }
        if let Some((old_key, (old, old_size))) = self.entries.insert(key.clone(), (bitmap, size)) {
            self.bytes = self.bytes.saturating_sub(old_size);
            evicted.push((old_key, old));
        }
        self.bytes = self.bytes.saturating_add(size);
        while self.bytes > THUMB_CACHE_BYTES {
            let Some(oldest) = self
                .entries
                .keys_oldest_first()
                .into_iter()
                .find(|k| *k != key)
            else {
                break;
            };
            match self.remove(&oldest) {
                Some(old) => evicted.push((oldest, old)),
                None => break,
            }
        }
        Ok(evicted)
    }

    /// 정보 `serial` 의 그림을 둔다. 파일 내용만 바뀌면 키가 같으므로 키가 있어도 새 정보면 `make` 로 다시 만들고,
    /// 같은 정보면 그대로 쓴다. 만들지 못하면 이전 그림도 남기지 않는다.
    pub fn renew(
        &mut self,
        key: ThumbKey,
        serial: u64,
        make: impl FnOnce() -> Option<(u32, u32, B)>,
    ) {
        if self.serial.replace(serial) == Some(serial) && self.get(&key).is_some() {
            return;
        }
        self.remove(&key);
        if let Some((width, height, bitmap)) = make() {
            // 빠진 그림 · 크기가 맞지 않는 그림은 여기서 Drop.
            let _ = self.insert(key, width, height, bitmap);
        }
    }

    /// 빼기.
    pub fn remove(&mut self, key: &ThumbKey) -> Option<B> {
        let (bitmap, size) = self.entries.remove(key)?;
        self.bytes = self.bytes.saturating_sub(size);
        Some(bitmap)
    }

    /// 모두 비우기 (장치 손실 · 장치 교체 · 창 닫기).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    /// 키를 오래된 것부터 (시험 · 진단용).
    pub fn keys_oldest_first(&self) -> Vec<ThumbKey> {
        self.entries.keys_oldest_first()
    }
}
