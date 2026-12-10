//! 크기 제한 LRU 캐시 (LC-10 IconCache 의 비트맵 보관, 설계 Q9-A: 512개, 순수 자료 구조).
//!
//! 꺼내거나 넣을 때마다 그 항목이 가장 최근이 되고, 한도를 넘으면 가장 오래 쓰지 않은 항목부터 뺀다.
//! 찾기 · 넣기 = O(log n) (사용 순번 `BTreeMap`).

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// 아이콘 비트맵 캐시 한도 (`ICON_CACHE_CAPACITY`, logical-components 4절).
pub const ICON_CACHE_CAPACITY: usize = 512;

/// LRU 캐시.
#[derive(Debug, Clone)]
pub struct LruCache<K, V> {
    capacity: usize,
    entries: HashMap<K, (V, u64)>,
    order: BTreeMap<u64, K>,
    tick: u64,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    /// 한도 `capacity` (최소 1).
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: BTreeMap::new(),
            tick: 0,
        }
    }

    /// 한도.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// 항목 수.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 비었는지.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 있는지 (사용 순서는 바꾸지 않음).
    pub fn contains_key(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    /// 꺼내기 (가장 최근 항목이 된다).
    pub fn get(&mut self, key: &K) -> Option<&V> {
        let tick = self.next_tick();
        let (_, stamp) = self.entries.get_mut(key)?;
        let old = std::mem::replace(stamp, tick);
        if let Some(k) = self.order.remove(&old) {
            self.order.insert(tick, k);
        }
        self.entries.get(key).map(|(value, _)| value)
    }

    /// 보기만 (사용 순서는 바꾸지 않음).
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries.get(key).map(|(value, _)| value)
    }

    /// 넣기 (같은 키면 값을 바꾼다). 반환 = 한도를 넘어 빠진 가장 오래된 항목.
    pub fn insert(&mut self, key: K, value: V) -> Option<(K, V)> {
        let tick = self.next_tick();
        if let Some((_, old)) = self.entries.insert(key.clone(), (value, tick)) {
            self.order.remove(&old);
        }
        self.order.insert(tick, key);
        if self.entries.len() <= self.capacity {
            return None;
        }
        let (_, oldest) = self.order.pop_first()?;
        self.entries
            .remove(&oldest)
            .map(|(value, _)| (oldest, value))
    }

    /// 빼기.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let (value, stamp) = self.entries.remove(key)?;
        self.order.remove(&stamp);
        Some(value)
    }

    /// 모두 비우기 (그래픽 장치 손실 · DPI 변경 등).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    /// 키를 오래된 것부터 (시험 · 진단용).
    pub fn keys_oldest_first(&self) -> Vec<K> {
        self.order.values().cloned().collect()
    }

    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }
}
