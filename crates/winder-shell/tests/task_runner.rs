//! TaskRunner · 파일 조작 스레드 시험 (M14 · O9, BR-F-30 ~ BR-F-39, U3 BR-O-33, LC-01 ~ LC-03 · LC-24, NFR-06 ·
//! NFR-08 · NFR-11).
//!
//! 실제 셸 작업 대신 시험 명령을 실행하는 실행기를 쓴다 (`TaskKind::ResolvePath` 의 입력 문자열 = 명령):
//! `ok` · `panic` · `fail` · `sleep:<ms>` · `block` (문이 열릴 때까지) · `wait-cancel` (취소될 때까지) ·
//! `partial:<ms>` (중간 결과 뒤 대기) · `record:<n>` (실행 순서 기록).
//!
//! - 패닉 작업 = 그 작업만 `Failed(Panic)`, 작업 스레드는 계속 사용 (BR-F-13)
//! - 같은 key 대체: 대기 작업 제거 · 실행 중 작업 취소 토큰 (BR-F-32)
//! - 막힌 작업 스레드 교체 · 보충 한도 · 끝나면 스스로 종료 (BR-F-39)
//! - 300ms 대기 표시 신호 1회 (BR-F-35), Low 한도 초과 = `Cancelled`, High 먼저 (BR-F-31)
//! - 파일 조작: 조작마다 전용 스레드 (동시 실행, 하나가 막혀도 다른 조작 진행) · 폐기 없음 · 보기 작업
//!   스레드가 막혀도 진행 · 취소 안 됨 · 끝나면 스레드 0개 (U3 BR-O-33 = BR-F-38 변경)

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use winder_core::address::ResolveRequest;
use winder_core::column::ColumnId;
use winder_core::error::{AppError, ErrorKind};
use winder_core::task::{Item, PaneId, Priority, TaskKey, TaskKind, TaskOutcome, TaskSpec};
use winder_shell::task::{
    FileOpThreads, TaskContext, TaskEvent, TaskEventSink, TaskHandler, TaskRunner, TaskRunnerConfig,
};

const WAIT: Duration = Duration::from_secs(10);

type Log = Arc<(Mutex<Vec<(Instant, TaskEvent)>>, Condvar)>;
type Started = Arc<(Mutex<Vec<(TaskKey, u64)>>, Condvar)>;

/// 결과 수집 + 시작 기록 + 문 (막힌 작업 풀기).
#[derive(Clone, Default)]
struct Harness {
    events: Log,
    started: Started,
    gate: Arc<(Mutex<bool>, Condvar)>,
    recorded: Arc<Mutex<Vec<u32>>>,
}

impl Harness {
    fn sink(&self) -> Arc<dyn TaskEventSink> {
        let events = Arc::clone(&self.events);
        Arc::new(move |event: TaskEvent| {
            let (list, ready) = &*events;
            list.lock().unwrap().push((Instant::now(), event));
            ready.notify_all();
        })
    }

    fn handler(&self) -> Arc<dyn TaskHandler> {
        let me = self.clone();
        Arc::new(move |task: &TaskSpec, ctx: &TaskContext<'_>| me.run(task, ctx))
    }

    fn run(&self, task: &TaskSpec, ctx: &TaskContext<'_>) -> TaskOutcome {
        {
            let (list, ready) = &*self.started;
            list.lock().unwrap().push((task.key, task.generation));
            ready.notify_all();
        }
        let TaskKind::ResolvePath(ResolveRequest { text: command, .. }) = &task.kind else {
            return TaskOutcome::Done;
        };
        let (name, arg) = command.split_once(':').unwrap_or((command, ""));
        let millis = || Duration::from_millis(arg.parse().unwrap_or(0));
        match name {
            "ok" => TaskOutcome::Done,
            "panic" => panic!("시험 작업 패닉 {:?}", task.key),
            "fail" => TaskOutcome::Failed(AppError::io("시험 실패")),
            "sleep" => {
                std::thread::sleep(millis());
                TaskOutcome::Done
            }
            "block" => {
                self.wait_gate();
                TaskOutcome::Done
            }
            "wait-cancel" => {
                let start = Instant::now();
                while !ctx.is_cancelled() && start.elapsed() < WAIT {
                    std::thread::sleep(Duration::from_millis(5));
                }
                TaskOutcome::Cancelled
            }
            "partial" => {
                ctx.emit(TaskOutcome::Items(Vec::<Item>::new(), false));
                std::thread::sleep(millis());
                TaskOutcome::Items(Vec::new(), true)
            }
            "record" => {
                self.recorded.lock().unwrap().push(arg.parse().unwrap());
                std::thread::sleep(Duration::from_millis(2));
                TaskOutcome::Done
            }
            other => TaskOutcome::Failed(AppError::unsupported(other.to_owned())),
        }
    }

    fn wait_gate(&self) {
        let (open, changed) = &*self.gate;
        let mut guard = open.lock().unwrap();
        let start = Instant::now();
        while !*guard && start.elapsed() < Duration::from_secs(20) {
            guard = changed
                .wait_timeout(guard, Duration::from_millis(50))
                .unwrap()
                .0;
        }
    }

    fn open_gate(&self) {
        let (open, changed) = &*self.gate;
        *open.lock().unwrap() = true;
        changed.notify_all();
    }

    fn wait_started(&self, key: TaskKey, generation: u64) {
        let (list, ready) = &*self.started;
        let mut guard = list.lock().unwrap();
        let start = Instant::now();
        while !guard.contains(&(key, generation)) {
            assert!(
                start.elapsed() < WAIT,
                "시작되지 않음: {key:?} {generation}"
            );
            guard = ready
                .wait_timeout(guard, Duration::from_millis(20))
                .unwrap()
                .0;
        }
    }

    fn wait_for(&self, limit: Duration, done: impl Fn(&[(Instant, TaskEvent)]) -> bool) -> bool {
        let (list, ready) = &*self.events;
        let mut guard = list.lock().unwrap();
        let start = Instant::now();
        while !done(&guard) {
            if start.elapsed() >= limit {
                return false;
            }
            guard = ready
                .wait_timeout(guard, Duration::from_millis(20))
                .unwrap()
                .0;
        }
        true
    }

    fn snapshot(&self) -> Vec<(Instant, TaskEvent)> {
        self.events.0.lock().unwrap().clone()
    }

    fn finished(&self, key: TaskKey, generation: u64) -> Option<TaskOutcome> {
        finished_in(&self.snapshot(), key, generation)
    }

    fn wait_finished(&self, key: TaskKey, generation: u64) -> TaskOutcome {
        assert!(
            self.wait_for(WAIT, |events| finished_in(events, key, generation)
                .is_some()),
            "끝나지 않음: {key:?} {generation}"
        );
        self.finished(key, generation).unwrap()
    }

    fn slow_count(&self, key: TaskKey, generation: u64) -> usize {
        self.snapshot()
            .iter()
            .filter(|(_, e)| *e == TaskEvent::Slow { key, generation })
            .count()
    }
}

fn finished_in(
    events: &[(Instant, TaskEvent)],
    key: TaskKey,
    generation: u64,
) -> Option<TaskOutcome> {
    events.iter().find_map(|(_, event)| match event {
        TaskEvent::Finished {
            key: k,
            generation: g,
            outcome,
        } if *k == key && *g == generation && outcome.is_final() => Some(outcome.clone()),
        _ => None,
    })
}

fn spec(key: TaskKey, generation: u64, command: &str) -> TaskSpec {
    TaskSpec {
        key,
        generation,
        kind: TaskKind::ResolvePath(ResolveRequest {
            text: command.to_owned(),
            base: None,
        }),
        priority: Priority::High,
    }
}

fn low(key: TaskKey, generation: u64, command: &str) -> TaskSpec {
    TaskSpec {
        priority: Priority::Low,
        ..spec(key, generation, command)
    }
}

fn config(workers: usize) -> TaskRunnerConfig {
    TaskRunnerConfig {
        workers,
        initial_workers: workers,
        shutdown_wait: Duration::from_millis(500),
        ..TaskRunnerConfig::default()
    }
}

fn pane(n: u8) -> TaskKey {
    TaskKey::Pane(PaneId(n))
}

#[test]
fn a_panicking_task_fails_alone_and_the_worker_keeps_running() {
    let h = Harness::default();
    let runner = TaskRunner::new(config(1), h.handler(), h.sink()).unwrap();
    runner.submit(spec(pane(0), 1, "panic"));
    runner.submit(spec(pane(1), 1, "fail"));
    runner.submit(spec(pane(2), 1, "ok"));
    match h.wait_finished(pane(0), 1) {
        TaskOutcome::Failed(error) => {
            assert_eq!(error.kind, ErrorKind::Panic);
            assert!(
                error.context.contains("시험 작업 패닉"),
                "{}",
                error.context
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(h.wait_finished(pane(1), 1), TaskOutcome::Failed(e) if e.kind == ErrorKind::Io)
    );
    assert_eq!(h.wait_finished(pane(2), 1), TaskOutcome::Done);
    let stats = runner.stats();
    assert_eq!((stats.workers, stats.spawned, stats.respawned), (1, 1, 0));
}

#[test]
fn the_same_key_supersedes_queued_and_cancels_running_tasks() {
    let h = Harness::default();
    let runner = TaskRunner::new(config(1), h.handler(), h.sink()).unwrap();
    let column = TaskKey::Column(PaneId(0), ColumnId(0));
    runner.submit(spec(pane(9), 1, "block"));
    h.wait_started(pane(9), 1);
    runner.submit(spec(column, 1, "ok"));
    runner.submit(spec(column, 2, "ok"));
    assert_eq!(
        runner.stats().queued,
        1,
        "같은 key 의 이전 대기 작업은 빠짐"
    );
    h.open_gate();
    assert_eq!(h.wait_finished(column, 2), TaskOutcome::Done);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        h.finished(column, 1),
        None,
        "대체된 작업은 실행 · 알림 없음"
    );

    runner.submit(spec(column, 3, "wait-cancel"));
    h.wait_started(column, 3);
    runner.submit(spec(column, 4, "ok"));
    assert_eq!(h.wait_finished(column, 3), TaskOutcome::Cancelled);
    assert_eq!(h.wait_finished(column, 4), TaskOutcome::Done);
}

#[test]
fn slow_signal_fires_once_300ms_after_submit_without_a_first_result() {
    let h = Harness::default();
    let runner = TaskRunner::new(config(2), h.handler(), h.sink()).unwrap();
    let submitted = Instant::now();
    runner.submit(spec(pane(0), 1, "sleep:800"));
    assert!(h.wait_for(WAIT, |events| events.iter().any(|(_, e)| *e
        == TaskEvent::Slow {
            key: pane(0),
            generation: 1
        })));
    let at = h
        .snapshot()
        .iter()
        .find(|(_, e)| {
            *e == TaskEvent::Slow {
                key: pane(0),
                generation: 1,
            }
        })
        .map(|(t, _)| t.duration_since(submitted))
        .unwrap();
    assert!(
        (Duration::from_millis(250)..=Duration::from_millis(650)).contains(&at),
        "대기 표시 신호 시각 {at:?}"
    );
    assert_eq!(h.wait_finished(pane(0), 1), TaskOutcome::Done);
    assert_eq!(h.slow_count(pane(0), 1), 1);

    runner.submit(spec(pane(1), 1, "ok"));
    runner.submit(spec(pane(2), 1, "partial:700"));
    std::thread::sleep(Duration::from_millis(550));
    assert_eq!(h.slow_count(pane(1), 1), 0, "빨리 끝난 작업");
    assert_eq!(h.slow_count(pane(2), 1), 0, "중간 결과가 온 작업");
    assert_eq!(
        h.wait_finished(pane(2), 1),
        TaskOutcome::Items(Vec::new(), true)
    );
}

#[test]
fn a_stuck_worker_is_replaced_up_to_the_limit_and_exits_after_its_task() {
    let h = Harness::default();
    let runner = TaskRunner::new(
        TaskRunnerConfig {
            stuck_after: Duration::from_millis(300),
            extra_max: 1,
            ..config(1)
        },
        h.handler(),
        h.sink(),
    )
    .unwrap();
    runner.submit(spec(pane(0), 1, "block"));
    h.wait_started(pane(0), 1);
    runner.submit(spec(pane(1), 1, "ok"));
    assert_eq!(
        h.wait_finished(pane(1), 1),
        TaskOutcome::Done,
        "보충 스레드가 실행"
    );
    let stats = runner.stats();
    assert_eq!(
        (stats.workers, stats.replaced_stuck, stats.abandoned_alive),
        (1, 1, 1)
    );

    // 보충 스레드도 막히면 한도 (1개) 때문에 더 교체하지 않고 기다린다.
    runner.submit(spec(pane(2), 1, "block"));
    h.wait_started(pane(2), 1);
    std::thread::sleep(Duration::from_millis(800));
    runner.submit(spec(pane(3), 1, "ok"));
    std::thread::sleep(Duration::from_millis(300));
    let stats = runner.stats();
    assert_eq!((stats.replaced_stuck, stats.stuck_over_limit), (1, 1));
    assert_eq!(h.finished(pane(3), 1), None);

    h.open_gate();
    assert_eq!(
        h.wait_finished(pane(0), 1),
        TaskOutcome::Done,
        "막혔던 작업의 결과도 전달"
    );
    assert_eq!(h.wait_finished(pane(2), 1), TaskOutcome::Done);
    assert_eq!(h.wait_finished(pane(3), 1), TaskOutcome::Done);
    let start = Instant::now();
    while runner.stats().abandoned_alive > 0 {
        assert!(start.elapsed() < WAIT, "빠진 스레드가 끝나지 않음");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn low_queue_overflow_cancels_the_oldest_and_high_runs_first() {
    let h = Harness::default();
    let runner = TaskRunner::new(
        TaskRunnerConfig {
            low_queue_limit: 2,
            ..config(1)
        },
        h.handler(),
        h.sink(),
    )
    .unwrap();
    runner.submit(spec(pane(9), 1, "block"));
    h.wait_started(pane(9), 1);
    let icons = |n| TaskKey::Icons(PaneId(n));
    runner.submit(low(icons(1), 1, "ok"));
    runner.submit(low(icons(2), 1, "ok"));
    runner.submit(low(icons(3), 1, "ok"));
    assert_eq!(
        h.wait_finished(icons(1), 1),
        TaskOutcome::Cancelled,
        "Low 한도 초과"
    );
    runner.submit(spec(pane(1), 1, "ok"));
    h.open_gate();
    for key in [icons(2), icons(3), pane(1)] {
        assert_eq!(h.wait_finished(key, 1), TaskOutcome::Done);
    }
    let order: Vec<TaskKey> = h
        .snapshot()
        .iter()
        .filter_map(|(_, e)| match e {
            TaskEvent::Finished {
                key,
                outcome: TaskOutcome::Done,
                ..
            } if *key != pane(9) => Some(*key),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![pane(1), icons(2), icons(3)], "High 먼저");
}

#[test]
fn file_ops_run_on_their_own_threads_none_dropped_even_while_view_workers_are_blocked() {
    let h = Harness::default();
    let runner = TaskRunner::new(config(1), h.handler(), h.sink()).unwrap();
    runner.submit(spec(pane(9), 1, "block"));
    h.wait_started(pane(9), 1);
    for n in 1..=20u64 {
        let command = if n == 10 {
            "panic".to_owned()
        } else {
            format!("record:{n}")
        };
        runner.submit(spec(TaskKey::Op(n), 1, &command));
    }
    runner.submit(spec(TaskKey::Op(21), 1, "record:21"));
    runner.cancel(&TaskKey::Op(21)); // 파일 조작은 취소되지 않는다
    for n in 1..=21u64 {
        let outcome = h.wait_finished(TaskKey::Op(n), 1);
        if n == 10 {
            assert!(matches!(outcome, TaskOutcome::Failed(e) if e.kind == ErrorKind::Panic));
        } else {
            assert_eq!(outcome, TaskOutcome::Done, "Op({n})");
        }
    }
    // 동시 실행이라 순서는 정해지지 않는다. 빠짐 · 중복만 없으면 된다.
    let mut recorded = h.recorded.lock().unwrap().clone();
    recorded.sort_unstable();
    let expected: Vec<u32> = (1..=21).filter(|&n| n != 10).collect();
    assert_eq!(recorded, expected);
    assert_eq!(
        h.finished(pane(9), 1),
        None,
        "보기 작업 스레드는 아직 막혀 있음"
    );
    h.open_gate();
    assert_eq!(h.wait_finished(pane(9), 1), TaskOutcome::Done);
    assert!(
        wait_until(|| runner.stats().file_ops_running == 0),
        "조작 스레드가 끝나지 않음: {:?}",
        runner.stats()
    );
}

#[test]
fn a_blocked_file_op_does_not_delay_the_next_one() {
    let h = Harness::default();
    let threads = FileOpThreads::new(h.handler(), h.sink()).unwrap();
    threads.submit(spec(TaskKey::Op(1), 1, "block"));
    h.wait_started(TaskKey::Op(1), 1);
    threads.submit(spec(TaskKey::Op(2), 1, "record:2"));
    assert_eq!(h.wait_finished(TaskKey::Op(2), 1), TaskOutcome::Done);
    assert_eq!(
        h.finished(TaskKey::Op(1), 1),
        None,
        "첫 조작은 아직 실행 중"
    );
    // 결과 전달 직후 스레드가 끝나며 수를 줄이므로 잠시 기다린다.
    assert!(wait_until(|| threads.running() == 1), "실행 중 조작 1개");
    h.open_gate();
    assert_eq!(h.wait_finished(TaskKey::Op(1), 1), TaskOutcome::Done);
    assert!(wait_until(|| threads.running() == 0), "스레드가 남음");
    threads.shutdown();
    threads.submit(spec(TaskKey::Op(3), 1, "record:3"));
    assert_eq!(h.wait_finished(TaskKey::Op(3), 1), TaskOutcome::Cancelled);
}

/// `done` 이 참이 될 때까지 (최대 [`WAIT`]) 기다린다.
fn wait_until(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > WAIT {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

#[test]
fn cancel_removes_a_queued_view_task_and_remaining_workers_start_later() {
    let h = Harness::default();
    let runner = TaskRunner::new(
        TaskRunnerConfig {
            initial_workers: 1,
            ..config(3)
        },
        h.handler(),
        h.sink(),
    )
    .unwrap();
    assert_eq!(runner.stats().workers, 1);
    let column = TaskKey::Column(PaneId(0), ColumnId(0));
    runner.submit(spec(pane(9), 1, "block"));
    h.wait_started(pane(9), 1);
    runner.submit(spec(column, 1, "record:99"));
    runner.cancel(&column);
    assert_eq!(runner.stats().queued, 0);
    runner.start_remaining_workers();
    assert_eq!(runner.stats().workers, 3);
    h.open_gate();
    assert_eq!(h.wait_finished(pane(9), 1), TaskOutcome::Done);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(h.finished(column, 1), None);
    assert!(h.recorded.lock().unwrap().is_empty());
    assert_eq!(
        h.slow_count(column, 1),
        0,
        "취소한 작업은 대기 표시 신호도 없음"
    );
}

#[test]
fn shutdown_does_not_wait_forever_and_cancels_file_ops_submitted_after_it() {
    let h = Harness::default();
    let runner = TaskRunner::new(config(1), h.handler(), h.sink()).unwrap();
    runner.submit(spec(TaskKey::Op(1), 1, "block"));
    h.wait_started(TaskKey::Op(1), 1);
    let start = Instant::now();
    runner.shutdown();
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    runner.submit(spec(TaskKey::Op(2), 1, "record:2"));
    assert_eq!(h.wait_finished(TaskKey::Op(2), 1), TaskOutcome::Cancelled);
    h.open_gate();
    assert_eq!(h.wait_finished(TaskKey::Op(1), 1), TaskOutcome::Done);
}
