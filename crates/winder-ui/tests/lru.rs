//! LRU 캐시 순수 자료 구조 시험 (M19). 대상: LC-10 IconCache (아이콘 비트맵 LRU 512, 설계 Q9-A), BR-F-72
//! (비트맵 캐시), NFR-04 (캐시 한도로 메모리 상한).

use winder_ui::lru::{ICON_CACHE_CAPACITY, LruCache};

/// 설계 Q9-A: 한도 512.
#[test]
fn the_icon_cache_holds_512() {
    assert_eq!(ICON_CACHE_CAPACITY, 512);
    let mut cache = LruCache::new(ICON_CACHE_CAPACITY);
    for key in 0..2000u32 {
        cache.insert(key, key * 10);
        assert!(cache.len() <= ICON_CACHE_CAPACITY);
    }
    assert_eq!(cache.len(), 512);
    assert!(cache.contains_key(&1999));
    assert!(cache.contains_key(&(2000 - 512)));
    assert!(!cache.contains_key(&(2000 - 513)));
}

/// 한도를 넘으면 가장 오래 쓰지 않은 항목이 빠지고, 빠진 항목을 돌려준다.
#[test]
fn the_least_recently_used_entry_is_evicted() {
    let mut cache = LruCache::new(3);
    assert_eq!(cache.insert("a", 1), None);
    assert_eq!(cache.insert("b", 2), None);
    assert_eq!(cache.insert("c", 3), None);
    assert_eq!(cache.insert("d", 4), Some(("a", 1)));
    assert_eq!(cache.keys_oldest_first(), vec!["b", "c", "d"]);
}

/// 꺼내면 가장 최근이 된다 (보이는 행 아이콘은 스크롤해도 남음).
#[test]
fn get_refreshes_an_entry() {
    let mut cache = LruCache::new(3);
    cache.insert(1, "one");
    cache.insert(2, "two");
    cache.insert(3, "three");
    assert_eq!(cache.get(&1), Some(&"one"));
    assert_eq!(cache.insert(4, "four"), Some((2, "two")));
    assert_eq!(cache.keys_oldest_first(), vec![3, 1, 4]);
    assert_eq!(cache.get(&2), None);
}

/// 보기만 (`peek`) 는 순서를 바꾸지 않는다.
#[test]
fn peek_does_not_refresh() {
    let mut cache = LruCache::new(2);
    cache.insert(1, 'a');
    cache.insert(2, 'b');
    assert_eq!(cache.peek(&1), Some(&'a'));
    assert_eq!(cache.insert(3, 'c'), Some((1, 'a')));
}

/// 같은 키를 다시 넣으면 값만 바뀌고 수는 그대로, 가장 최근이 된다.
#[test]
fn inserting_an_existing_key_replaces_the_value() {
    let mut cache = LruCache::new(2);
    cache.insert("x", 1);
    cache.insert("y", 2);
    assert_eq!(cache.insert("x", 10), None);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.peek(&"x"), Some(&10));
    assert_eq!(cache.insert("z", 3), Some(("y", 2)));
}

/// 빼기 · 비우기 (장치 손실 · DPI 변경 때 비트맵 버림).
#[test]
fn remove_and_clear() {
    let mut cache = LruCache::new(4);
    for key in 0..4 {
        cache.insert(key, key);
    }
    assert_eq!(cache.remove(&2), Some(2));
    assert_eq!(cache.remove(&2), None);
    assert_eq!(cache.len(), 3);
    assert_eq!(cache.keys_oldest_first(), vec![0, 1, 3]);
    cache.clear();
    assert!(cache.is_empty());
    assert!(cache.keys_oldest_first().is_empty());
    cache.insert(9, 9);
    assert_eq!(cache.len(), 1);
}

/// 한도 0 은 1 로 본다.
#[test]
fn capacity_is_at_least_one() {
    let mut cache = LruCache::new(0);
    assert_eq!(cache.capacity(), 1);
    cache.insert(1, ());
    assert_eq!(cache.insert(2, ()), Some((1, ())));
    assert_eq!(cache.len(), 1);
}

/// 섞인 사용 순서에서도 수 · 순서 · 내용이 일관된다 (단순 참조 구현과 비교).
#[test]
fn matches_a_reference_model() {
    let capacity = 8;
    let mut cache = LruCache::new(capacity);
    let mut model: Vec<(u32, u32)> = Vec::new(); // 오래된 것부터
    let mut seed = 0x2545_F491_u32;
    for step in 0..5000u32 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let key = seed % 20;
        if seed.is_multiple_of(3) {
            let got = cache.get(&key).copied();
            let expected = model.iter().position(|(k, _)| *k == key).map(|i| {
                let entry = model.remove(i);
                model.push(entry);
                entry.1
            });
            assert_eq!(got, expected, "step {step}");
        } else {
            let evicted = cache.insert(key, step);
            let mut expected = None;
            if let Some(i) = model.iter().position(|(k, _)| *k == key) {
                model.remove(i);
            }
            model.push((key, step));
            if model.len() > capacity {
                expected = Some(model.remove(0));
            }
            assert_eq!(evicted, expected, "step {step}");
        }
        assert_eq!(
            cache.keys_oldest_first(),
            model.iter().map(|(k, _)| *k).collect::<Vec<_>>()
        );
    }
}
