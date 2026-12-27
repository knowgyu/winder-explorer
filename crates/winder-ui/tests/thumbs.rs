//! 썸네일 캐시 순수 시험 (계획 Step C17). 대상: LC-42 ThumbnailCache (현재 1장 + 최근 4장, 16 MB, 장변 1024 px,
//! 키 = 항목 · 크기 · DPI), 설계 Q4-A, NFR-04 (캐시 상한으로 메모리 상한), NFR-15 (DPI 가 키에 들어감),
//! AC-15-3 (대상을 빠르게 바꿔도 캐시가 늘지 않음).

use winder_core::preview::THUMBNAIL_MAX_PX;
use winder_core::task::ItemId;
use winder_ui::thumbs::{
    THUMB_CACHE_BYTES, THUMB_CACHE_COUNT, ThumbCache, ThumbKey, ThumbReject, fit_within,
    thumb_bytes, thumb_fits,
};

fn key(n: u8, size_px: u32, dpi: u32) -> ThumbKey {
    ThumbKey {
        item: ItemId::new(vec![4, 0, n, 0, 0, 0]),
        size_px,
        dpi,
    }
}

/// 그림 자원 대신 (몇 번째 그림인지만).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fake(u32);

/// 설계 Q4-A: 5장 · 16 MB · 장변 1024 px.
#[test]
fn the_limits_match_the_design() {
    assert_eq!(THUMB_CACHE_COUNT, 5);
    assert_eq!(THUMB_CACHE_BYTES, 16 * 1024 * 1024);
    assert_eq!(THUMBNAIL_MAX_PX, 1024);
    assert_eq!(thumb_bytes(256, 128), 256 * 128 * 4);
}

/// 장수 상한: 6장째를 넣으면 가장 오래 쓰지 않은 1장이 빠져 돌아온다.
#[test]
fn the_cache_keeps_five_pictures() {
    let mut cache = ThumbCache::new();
    for n in 0..5u8 {
        let evicted = cache.insert(key(n, 256, 96), 256, 256, Fake(u32::from(n)));
        assert_eq!(evicted.map(|v| v.len()), Ok(0));
    }
    assert_eq!(cache.len(), 5);
    let evicted = cache
        .insert(key(5, 256, 96), 256, 256, Fake(5))
        .expect("크기 맞음");
    assert_eq!(evicted, vec![(key(0, 256, 96), Fake(0))]);
    assert_eq!(cache.len(), 5);
    assert_eq!(cache.bytes(), 5 * thumb_bytes(256, 256));
}

/// 꺼낸 그림은 최근이 되어 남는다 (현재 + 최근 4).
#[test]
fn a_used_picture_stays() {
    let mut cache = ThumbCache::new();
    for n in 0..5u8 {
        let _ = cache.insert(key(n, 64, 96), 64, 64, Fake(u32::from(n)));
    }
    assert_eq!(cache.get(&key(0, 64, 96)), Some(&Fake(0)));
    let evicted = cache
        .insert(key(9, 64, 96), 64, 64, Fake(9))
        .expect("크기 맞음");
    assert_eq!(evicted, vec![(key(1, 64, 96), Fake(1))]);
    assert!(cache.contains(&key(0, 64, 96)));
}

/// 바이트 상한: 1024 x 1024 (4 MB) 는 4장까지 (5장 = 20 MB > 16 MB), 방금 넣은 것은 남는다.
#[test]
fn the_byte_limit_evicts_old_pictures() {
    let mut cache = ThumbCache::new();
    let mut evicted_total = 0;
    for n in 0..5u8 {
        let evicted = cache
            .insert(key(n, 1024, 96), 1024, 1024, Fake(u32::from(n)))
            .expect("크기 맞음");
        evicted_total += evicted.len();
        assert!(cache.bytes() <= THUMB_CACHE_BYTES);
        assert!(cache.contains(&key(n, 1024, 96)), "방금 넣은 {n} 이 빠짐");
    }
    assert_eq!(evicted_total, 1);
    assert_eq!(cache.len(), 4);
    assert!(!cache.contains(&key(0, 1024, 96)));
    assert_eq!(cache.bytes(), 4 * thumb_bytes(1024, 1024));
}

/// 장변 상한 · 빈 그림은 넣지 않고 그림을 돌려준다.
#[test]
fn oversized_or_empty_pictures_are_rejected() {
    let mut cache = ThumbCache::new();
    assert_eq!(
        cache.insert(key(1, 2048, 96), THUMBNAIL_MAX_PX + 1, 10, Fake(1)),
        Err((ThumbReject::TooLarge, Fake(1)))
    );
    assert_eq!(
        cache.insert(key(2, 10, 96), 10, THUMBNAIL_MAX_PX + 1, Fake(2)),
        Err((ThumbReject::TooLarge, Fake(2)))
    );
    assert_eq!(
        cache.insert(key(3, 0, 96), 0, 10, Fake(3)),
        Err((ThumbReject::Empty, Fake(3)))
    );
    assert!(cache.is_empty());
    assert_eq!(cache.bytes(), 0);
    assert_eq!(
        thumb_fits(THUMBNAIL_MAX_PX, THUMBNAIL_MAX_PX),
        Ok(thumb_bytes(1024, 1024))
    );
}

/// 키에 DPI · 크기가 들어감: 같은 항목도 배율이 다르면 다른 그림 (NFR-15).
#[test]
fn dpi_and_size_are_part_of_the_key() {
    let mut cache = ThumbCache::new();
    let _ = cache.insert(key(1, 320, 96), 320, 240, Fake(1));
    let _ = cache.insert(key(1, 480, 144), 480, 360, Fake(2));
    let _ = cache.insert(key(1, 320, 144), 320, 240, Fake(3));
    assert_eq!(cache.len(), 3);
    assert_eq!(cache.peek(&key(1, 320, 96)), Some(&Fake(1)));
    assert_eq!(cache.peek(&key(1, 480, 144)), Some(&Fake(2)));
    assert_eq!(cache.peek(&key(1, 320, 144)), Some(&Fake(3)));
    assert_eq!(cache.peek(&key(1, 480, 96)), None);
}

/// 같은 키를 다시 넣으면 바꾸고 옛 그림을 돌려준다 (바이트는 두 번 세지 않음).
#[test]
fn reinserting_a_key_replaces_it() {
    let mut cache = ThumbCache::new();
    let _ = cache.insert(key(1, 100, 96), 100, 100, Fake(1));
    let evicted = cache
        .insert(key(1, 100, 96), 100, 50, Fake(2))
        .expect("크기 맞음");
    assert_eq!(evicted, vec![(key(1, 100, 96), Fake(1))]);
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.bytes(), thumb_bytes(100, 50));
}

/// AC-15-3: 대상을 빠르게 여러 번 바꿔도 상한을 넘지 않는다. 장치 손실 = 비우기.
#[test]
fn many_changes_stay_bounded_and_clear_empties() {
    let mut cache = ThumbCache::new();
    for n in 0..200u32 {
        let side = 64 + (n * 37) % 960;
        let _ = cache.insert(key((n % 250) as u8, side, 96), side, side / 2 + 1, Fake(n));
        assert!(cache.len() <= THUMB_CACHE_COUNT);
        assert!(cache.bytes() <= THUMB_CACHE_BYTES);
    }
    cache.clear();
    assert!(cache.is_empty());
    assert_eq!(cache.bytes(), 0);
    assert!(cache.keys_oldest_first().is_empty());
}

/// 그리기 크기: 비율 유지 · 키우지 않음 · 상자 안.
#[test]
fn fit_within_keeps_the_ratio_inside_the_box() {
    assert_eq!(fit_within(100, 50, 400, 400), (100, 50));
    assert_eq!(fit_within(1000, 500, 400, 400), (400, 200));
    assert_eq!(fit_within(500, 1000, 400, 400), (200, 400));
    assert_eq!(fit_within(1024, 768, 300, 100), (133, 100));
    assert_eq!(fit_within(1000, 1, 10, 10), (10, 1));
    assert_eq!(fit_within(0, 10, 10, 10), (0, 0));
    assert_eq!(fit_within(10, 10, 0, 10), (0, 0));
    for (w, h, bw, bh) in [
        (1024, 1024, 37, 91),
        (3, 1000, 500, 20),
        (777, 333, 640, 480),
    ] {
        let (fw, fh) = fit_within(w, h, bw, bh);
        assert!(fw <= bw && fh <= bh, "{w}x{h} in {bw}x{bh} = {fw}x{fh}");
        assert!(fw >= 1 && fh >= 1);
    }
}

/// 이슈 #9: 같은 파일 식별자로 새 정보가 오면 새 그림을 쓰고, 같은 정보를 다시 그릴 때는 만들지 않는다.
#[test]
fn new_information_replaces_the_picture_under_the_same_key() {
    let key = ThumbKey {
        item: winder_core::task::ItemId::new(vec![1]),
        size_px: 1,
        dpi: 96,
    };
    let mut cache: ThumbCache<&str> = ThumbCache::new();
    cache.renew(key.clone(), 1, || Some((1, 1, "빨강")));
    cache.renew(key.clone(), 1, || panic!("같은 정보"));
    assert_eq!(cache.peek(&key), Some(&"빨강"));
    cache.renew(key.clone(), 2, || Some((1, 1, "파랑")));
    assert_eq!(cache.peek(&key), Some(&"파랑"));
    assert_eq!((cache.len(), cache.bytes()), (1, 4));
    // 만들지 못하면 이전 그림을 보이지 않는다.
    cache.renew(key.clone(), 3, || None);
    assert!(cache.is_empty());
    assert_eq!(cache.bytes(), 0);
}
