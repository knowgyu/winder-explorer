//! 큰 선택 이어 읽기 대기열 (순수, U4 NFR-03). pane 마다 읽기 1개를 두고 차례로 조금씩 진행한다: 다른 pane 의 선택은
//! 서로의 읽기를 없애지 않고, 같은 pane 의 새 선택만 이전 읽기를 대체한다.

use std::collections::VecDeque;

use winder_core::task::PaneId;

/// pane 별 읽기 `J` 의 대기열.
#[derive(Debug)]
pub struct ReadQueue<J> {
    jobs: VecDeque<(PaneId, J)>,
}

impl<J> Default for ReadQueue<J> {
    fn default() -> Self {
        Self {
            jobs: VecDeque::new(),
        }
    }
}

impl<J> ReadQueue<J> {
    /// 남은 읽기가 없는지.
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// 이 pane 의 읽기를 그만둔다 (새 선택이 대체할 때).
    pub fn cancel(&mut self, pane: PaneId) {
        self.jobs.retain(|(p, _)| *p != pane);
    }

    /// 다음 차례를 꺼낸다.
    pub fn take_next(&mut self) -> Option<(PaneId, J)> {
        self.jobs.pop_front()
    }

    /// 덜 읽은 것을 맨 뒤에 넣는다. 꺼내 읽는 동안 (셸 호출이 메시지를 처리할 수 있음) 같은 pane 의 새 읽기가
    /// 들어왔으면 이전 것인 `job` 을 버린다.
    pub fn put_back(&mut self, pane: PaneId, job: J) {
        if !self.has(pane) {
            self.jobs.push_back((pane, job));
        }
    }

    /// 이 pane 의 읽기가 기다리는지.
    pub fn has(&self, pane: PaneId) -> bool {
        self.jobs.iter().any(|(p, _)| *p == pane)
    }

    /// 모두 그만둔다 (창 정리).
    pub fn clear(&mut self) {
        self.jobs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PaneId = PaneId(0);
    const B: PaneId = PaneId(1);

    /// 한 번에 `slice` 개씩 읽어 끝난 순서대로 (pane, 읽은 수) 를 돌려준다.
    fn drain(queue: &mut ReadQueue<(u32, u32)>, slice: u32) -> Vec<(PaneId, u32)> {
        let mut done = Vec::new();
        while let Some((pane, (read, total))) = queue.take_next() {
            let read = (read + slice).min(total);
            if read == total {
                done.push((pane, total));
            } else {
                queue.put_back(pane, (read, total));
            }
        }
        done
    }

    /// 이슈 #8: A 의 1만 개를 읽는 중 B 에서 고르면 둘 다 끝까지 읽는다.
    #[test]
    fn another_pane_does_not_stop_a_large_read() {
        let mut queue = ReadQueue::default();
        queue.put_back(A, (1_000, 10_000));
        queue.cancel(B);
        queue.put_back(B, (0, 2_000));
        assert_eq!(drain(&mut queue, 1_000), [(B, 2_000), (A, 10_000)]);
        assert!(queue.is_empty());
    }

    #[test]
    fn a_new_selection_in_the_same_pane_replaces_the_read() {
        let mut queue = ReadQueue::default();
        queue.put_back(A, (1_000, 10_000));
        queue.cancel(A);
        queue.put_back(A, (0, 3));
        assert_eq!(drain(&mut queue, 10), [(A, 3)]);

        // 꺼내 읽는 동안 새 읽기가 들어옴.
        queue.put_back(A, (0, 10_000));
        let (pane, old) = queue.take_next().unwrap();
        queue.cancel(A);
        queue.put_back(A, (0, 5));
        queue.put_back(pane, old);
        assert_eq!(drain(&mut queue, 10), [(A, 5)]);
    }
}
