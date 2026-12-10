//! 작업 모델 속성 기반 테스트 (M8, business-logic-model 7절 "최신 세대만 수용", PBT-03, PBT-06 권고).
//!
//! 상태 기반 (stateful): 임의 순서의 명령을 실제 구현과 단순 모델에 함께 적용하고 명령마다 관찰 결과를
//! 비교한다 (빈 순서 포함).

mod common;

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use proptest::prelude::*;
use winder_core::column::ColumnId;
use winder_core::task::{
    Acceptance, DualQueue, Generation, ItemId, PaneId, Priority, Queued, TaskKey, TaskTable,
    WORKER_EXTRA_MAX, WORKER_STUCK_AFTER, WorkerStatus, plan_supervision,
};
use winder_core::verify::TvId;

/// 보기 작업 key (도메인: pane 0 · 1, 칼럼 열 0 · 1, 아이콘, 검증 항목).
const VIEW_KEYS: [TaskKey; 9] = [
    TaskKey::Pane(PaneId(0)),
    TaskKey::Pane(PaneId(1)),
    TaskKey::Column(PaneId(0), ColumnId(0)),
    TaskKey::Column(PaneId(0), ColumnId(1)),
    TaskKey::Column(PaneId(1), ColumnId(0)),
    TaskKey::Icons(PaneId(0)),
    TaskKey::Icons(PaneId(1)),
    TaskKey::Verify(TvId::Tv01),
    TaskKey::Verify(TvId::Tv07),
];

/// 결과에 붙은 세대 고르기 (최신 · 이전 · 아직 없는 세대).
#[derive(Debug, Clone, Copy)]
enum Pick {
    Latest,
    Older(u64),
    Newer(u64),
}

impl Pick {
    fn resolve(self, latest: Generation) -> Generation {
        match self {
            Pick::Latest => latest,
            Pick::Older(k) => latest.saturating_sub(k + 1),
            Pick::Newer(k) => latest + 1 + k,
        }
    }
}

fn pick() -> BoxedStrategy<Pick> {
    prop_oneof![
        4 => Just(Pick::Latest),
        2 => (0u64..3).prop_map(Pick::Older),
        1 => (0u64..3).prop_map(Pick::Newer),
    ]
    .boxed()
}

/// 작업 표 명령.
#[derive(Debug, Clone)]
enum TableOp {
    /// 보기 작업 제출 (`VIEW_KEYS` 순번).
    Submit(usize),
    /// 취소.
    Cancel(usize),
    /// 결과 도착 (세대 고르기, 마지막 결과인지).
    Result(usize, Pick, bool),
    /// 300ms 경과 알림.
    Slow(usize, Pick),
    /// 새 파일 조작 제출.
    NewFileOp,
    /// 파일 조작 결과 (만든 파일 조작 중 순번).
    FileOpResult(usize, Pick, bool),
}

fn table_op() -> BoxedStrategy<TableOp> {
    let key = 0..VIEW_KEYS.len();
    prop_oneof![
        3 => key.clone().prop_map(TableOp::Submit),
        1 => key.clone().prop_map(TableOp::Cancel),
        5 => (key.clone(), pick(), any::<bool>()).prop_map(|(k, p, f)| TableOp::Result(k, p, f)),
        2 => (key, pick()).prop_map(|(k, p)| TableOp::Slow(k, p)),
        1 => Just(TableOp::NewFileOp),
        2 => (any::<usize>(), pick(), any::<bool>())
            .prop_map(|(i, p, f)| TableOp::FileOpResult(i, p, f)),
    ]
    .boxed()
}

/// 모델의 key 1개.
#[derive(Debug, Clone, Copy, Default)]
struct Entry {
    current: Generation,
    running: bool,
    first_seen: bool,
}

/// 결과 1개를 실제 표와 모델에 적용하고 비교. 수용된 결과는 항상 그 key 의 최신 세대 (BR-F-33).
fn deliver(
    table: &mut TaskTable,
    model: &mut HashMap<TaskKey, Entry>,
    key: TaskKey,
    pick: Pick,
    last: bool,
) -> Result<(), TestCaseError> {
    let latest = model.get(&key).map_or(0, |e| e.current);
    let generation = pick.resolve(latest);
    let got = table.accept(&key, generation, last);
    let expected = match model.get_mut(&key) {
        Some(entry) if entry.current == generation && entry.running => {
            let first = !entry.first_seen;
            entry.first_seen = true;
            entry.running = !last;
            Acceptance::Accepted { first }
        }
        _ => Acceptance::Stale,
    };
    prop_assert_eq!(got, expected);
    if let Acceptance::Accepted { .. } = got {
        prop_assert_eq!(
            generation,
            latest,
            "accepted a result of an older generation"
        );
        // 파일 조작은 마지막 결과를 받으면 표에서 빠진다.
        if last && key.is_file_op() {
            model.remove(&key);
        }
    }
    Ok(())
}

/// 2단 큐 명령.
#[derive(Debug, Clone)]
enum QueueOp {
    /// 보기 작업 넣기 (`VIEW_KEYS` 순번, High 인지).
    Push(usize, bool),
    /// 파일 조작 넣기 (High 인지).
    PushFileOp(bool),
    /// 꺼내기.
    Pop,
    /// key 의 대기 항목 빼기.
    Remove(usize),
}

fn queue_op() -> BoxedStrategy<QueueOp> {
    let key = 0..VIEW_KEYS.len();
    prop_oneof![
        5 => (key.clone(), any::<bool>()).prop_map(|(k, high)| QueueOp::Push(k, high)),
        2 => any::<bool>().prop_map(QueueOp::PushFileOp),
        3 => Just(QueueOp::Pop),
        1 => key.prop_map(QueueOp::Remove),
    ]
    .boxed()
}

/// 2단 큐 모델 (LC-01 규칙 그대로): High 먼저 · 각 단 FIFO, 보기 작업은 같은 key 대기 항목을 빼고 넣음,
/// Low 는 한도를 넘으면 가장 오래된 것부터 뺌. 값 = (key, 넣은 순번).
#[derive(Debug, Default)]
struct QueueModel {
    high: VecDeque<(TaskKey, u64)>,
    low: VecDeque<(TaskKey, u64)>,
}

impl QueueModel {
    fn remove_key(&mut self, key: TaskKey) -> Vec<u64> {
        let mut removed = Vec::new();
        for queue in [&mut self.high, &mut self.low] {
            queue.retain(|&(k, id)| {
                if k == key {
                    removed.push(id);
                    false
                } else {
                    true
                }
            });
        }
        removed
    }

    fn push(&mut self, key: TaskKey, id: u64, high: bool, low_limit: usize) -> Vec<u64> {
        let mut dropped = if key.is_view_task() {
            self.remove_key(key)
        } else {
            Vec::new()
        };
        if high {
            self.high.push_back((key, id));
        } else {
            self.low.push_back((key, id));
            while self.low.len() > low_limit {
                dropped.extend(self.low.pop_front().map(|(_, id)| id));
            }
        }
        dropped
    }

    fn pop(&mut self) -> Option<u64> {
        self.high
            .pop_front()
            .or_else(|| self.low.pop_front())
            .map(|(_, id)| id)
    }
}

fn ids(items: Vec<Queued<u64>>) -> Vec<u64> {
    items.into_iter().map(|q| q.payload).collect()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/task_prop.txt"))]

    /// 최신 세대만 수용 (BR-F-32 ~ 35, 리뷰 H7): 임의 순서의 제출 · 취소 · 결과 · 300ms 알림 · 파일 조작에서
    /// 표가 모델과 같고, 수용된 결과는 항상 그 key 의 최신 세대 것. 파일 조작 key 는 서로 다르고 대체되지
    /// 않으며, 마지막 결과를 받으면 표에서 빠진다.
    #[test]
    fn the_task_table_accepts_only_the_latest_generation(
        ops in prop::collection::vec(table_op(), 0..60),
    ) {
        let mut table = TaskTable::new();
        let mut model: HashMap<TaskKey, Entry> = HashMap::new();
        let mut file_ops: Vec<TaskKey> = Vec::new();
        for op in ops {
            match op {
                TableOp::Submit(i) => {
                    let key = VIEW_KEYS[i];
                    let generation = table.submit(&key);
                    let entry = model.entry(key).or_default();
                    *entry = Entry { current: entry.current + 1, running: true, first_seen: false };
                    prop_assert_eq!(generation, entry.current);
                }
                TableOp::Cancel(i) => {
                    let key = VIEW_KEYS[i];
                    let was_running = match model.get_mut(&key) {
                        Some(entry) => {
                            let running = entry.running;
                            entry.current += 1;
                            entry.running = false;
                            running
                        }
                        None => false,
                    };
                    prop_assert_eq!(table.cancel(&key), was_running);
                }
                TableOp::Result(i, pick, last) => {
                    deliver(&mut table, &mut model, VIEW_KEYS[i], pick, last)?;
                }
                TableOp::Slow(i, pick) => {
                    let key = VIEW_KEYS[i];
                    let generation = pick.resolve(model.get(&key).map_or(0, |e| e.current));
                    let expected = model.get(&key).is_some_and(|e| {
                        e.current == generation && e.running && !e.first_seen
                    });
                    prop_assert_eq!(table.is_slow(&key, generation), expected);
                }
                TableOp::NewFileOp => {
                    let key = table.new_op_key();
                    prop_assert!(key.is_file_op());
                    prop_assert!(!file_ops.contains(&key), "file operation key reused: {:?}", key);
                    file_ops.push(key);
                    prop_assert_eq!(table.submit(&key), 1);
                    model.insert(key, Entry { current: 1, running: true, first_seen: false });
                }
                TableOp::FileOpResult(i, pick, last) => {
                    if !file_ops.is_empty() {
                        let key = file_ops[i % file_ops.len()];
                        deliver(&mut table, &mut model, key, pick, last)?;
                    }
                }
            }
            for key in VIEW_KEYS.iter().chain(file_ops.iter()) {
                let entry = model.get(key);
                prop_assert_eq!(table.current(key), entry.map(|e| e.current));
                prop_assert_eq!(table.is_running(key), entry.is_some_and(|e| e.running));
            }
        }
    }

    /// 2단 큐 (BR-F-31 · 32, LC-01): 모델과 같은 순서로 꺼내고 같은 항목을 뺀다 → High 먼저, 같은 보기 작업
    /// key 는 대기 항목 1개, 파일 조작은 대체되지 않음, Low 는 한도 안 (넘으면 가장 오래된 것부터 뺌).
    #[test]
    fn the_dual_queue_follows_the_two_level_rules(
        low_limit in 1usize..6,
        ops in prop::collection::vec(queue_op(), 0..60),
    ) {
        let mut queue: DualQueue<u64> = DualQueue::new(low_limit);
        let mut model = QueueModel::default();
        let mut next_id = 0u64;
        let mut next_op = 0u64;
        for op in ops {
            match op {
                QueueOp::Push(i, high) => {
                    next_id += 1;
                    let key = VIEW_KEYS[i];
                    let priority = if high { Priority::High } else { Priority::Low };
                    let dropped = queue.push(Queued { key, generation: next_id, priority, payload: next_id });
                    prop_assert_eq!(ids(dropped), model.push(key, next_id, high, low_limit));
                }
                QueueOp::PushFileOp(high) => {
                    next_id += 1;
                    next_op += 1;
                    let key = TaskKey::Op(next_op);
                    let priority = if high { Priority::High } else { Priority::Low };
                    let dropped = queue.push(Queued { key, generation: 1, priority, payload: next_id });
                    prop_assert_eq!(ids(dropped), model.push(key, next_id, high, low_limit));
                }
                QueueOp::Pop => {
                    prop_assert_eq!(queue.pop().map(|q| q.payload), model.pop());
                }
                QueueOp::Remove(i) => {
                    let key = VIEW_KEYS[i];
                    prop_assert_eq!(ids(queue.remove_key(&key)), model.remove_key(key));
                }
            }
            prop_assert_eq!(queue.len(), model.high.len() + model.low.len());
            prop_assert_eq!(queue.is_empty(), model.high.is_empty() && model.low.is_empty());
            prop_assert!(model.low.len() <= low_limit);
        }
    }

    /// 막힘 판정 (BR-F-39): 10초 이상 한 작업을 실행 중인 스레드만 교체 대상, 교체 수 <= 보충 여유
    /// (최대 4 - 이미 빠진 수), 여유가 있으면 막힌 스레드는 모두 교체, 나머지는 한도 초과로 센다.
    #[test]
    fn supervision_never_exceeds_the_extra_limit(
        busy in prop::collection::vec(proptest::option::of(0u64..30_000), 0..10),
        abandoned in 0usize..8,
    ) {
        let workers: Vec<WorkerStatus> = busy
            .iter()
            .map(|b| WorkerStatus { busy_for: b.map(Duration::from_millis) })
            .collect();
        let stuck: Vec<usize> = busy
            .iter()
            .enumerate()
            .filter(|(_, b)| b.is_some_and(|ms| ms >= 10_000))
            .map(|(i, _)| i)
            .collect();
        let plan = plan_supervision(&workers, abandoned, WORKER_STUCK_AFTER, WORKER_EXTRA_MAX);
        let room = WORKER_EXTRA_MAX.saturating_sub(abandoned);
        prop_assert!(plan.replace.iter().all(|i| stuck.contains(i)));
        prop_assert_eq!(plan.replace.len(), stuck.len().min(room));
        prop_assert_eq!(plan.replace.len() + plan.over_limit, stuck.len());
    }

    /// PBT-02: `ItemId` (PIDL 바이트) 는 바이트를 그대로 왕복한다 (리뷰 M6: 재파싱 없음).
    #[test]
    fn item_ids_keep_their_bytes(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assert_eq!(ItemId::new(bytes.clone()).into_bytes(), bytes.clone());
        let id = ItemId::from(bytes.clone());
        prop_assert_eq!(id.as_bytes(), bytes.as_slice());
    }
}
