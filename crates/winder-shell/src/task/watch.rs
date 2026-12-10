//! 대기 표시 신호 기한 (BR-F-35, NFR-06): 제출 시각 + 300ms 안에 첫 결과가 없으면 `Slow` 1회.
//!
//! key 마다 최신 세대 1개만 본다 (같은 key 새 제출 = 기한 교체). 첫 결과 (중간 묶음 포함) · 취소가 오면
//! 지우고, 감시 스레드가 기한이 지난 것을 꺼내 1번만 알린다.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use winder_core::task::{Generation, TaskKey};

pub(crate) struct SlowWatch {
    after: Duration,
    entries: Mutex<HashMap<TaskKey, (Generation, Instant)>>,
}

impl SlowWatch {
    pub(crate) fn new(after: Duration) -> Self {
        Self {
            after,
            entries: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<TaskKey, (Generation, Instant)>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 제출: `now + after` 에 기한을 건다 (같은 key 의 이전 세대 기한은 교체).
    pub(crate) fn arm(&self, key: TaskKey, generation: Generation, now: Instant) {
        self.lock().insert(key, (generation, now + self.after));
    }

    /// 첫 결과 (그 세대의 기한만 지운다).
    pub(crate) fn first_result(&self, key: &TaskKey, generation: Generation) {
        let mut entries = self.lock();
        if entries.get(key).is_some_and(|(g, _)| *g == generation) {
            entries.remove(key);
        }
    }

    /// 취소 (세대 무관).
    pub(crate) fn disarm(&self, key: &TaskKey) {
        self.lock().remove(key);
    }

    /// 기한이 지난 것을 꺼낸다 (각각 1번만).
    pub(crate) fn expire(&self, now: Instant) -> Vec<(TaskKey, Generation)> {
        let mut entries = self.lock();
        let due: Vec<(TaskKey, Generation)> = entries
            .iter()
            .filter(|(_, (_, deadline))| *deadline <= now)
            .map(|(key, (generation, _))| (*key, *generation))
            .collect();
        for (key, _) in &due {
            entries.remove(key);
        }
        due
    }

    /// 가장 이른 기한.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.lock().values().map(|(_, deadline)| *deadline).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winder_core::task::PaneId;

    #[test]
    fn only_the_latest_generation_without_a_result_expires_once() {
        let watch = SlowWatch::new(Duration::from_millis(300));
        let start = Instant::now();
        let key = TaskKey::Pane(PaneId(0));
        watch.arm(key, 1, start);
        watch.arm(key, 2, start);
        watch.first_result(&key, 1);
        assert!(watch.expire(start + Duration::from_millis(299)).is_empty());
        assert_eq!(
            watch.expire(start + Duration::from_millis(300)),
            vec![(key, 2)]
        );
        assert!(watch.expire(start + Duration::from_secs(1)).is_empty());
        watch.arm(key, 3, start);
        watch.first_result(&key, 3);
        assert_eq!(watch.next_deadline(), None);
    }
}
