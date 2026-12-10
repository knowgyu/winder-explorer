//! 작업 실행 (C-16 TaskRunner, LC-01 ~ LC-03 · LC-14, BR-F-30 ~ BR-F-39, NFR-03 · NFR-06 · NFR-08).
//!
//! [`TaskRunner`] = 보기 작업 풀 + 파일 조작 스레드 ([`FileOpThreads`], 조작마다 1개) + 감시 스레드 1개.
//!
//! | 구성 | 동작 |
//! | --- | --- |
//! | 보기 작업 (`Pane` · `Column` · `Icons` · `Verify` key) | min(4, 코어 수) 개 STA 작업 스레드 (시작 1개, 나머지는 [`TaskRunner::start_remaining_workers`]), High · Low 2단 큐 (Low 512 한도), 같은 key 새 제출 = 대기 작업 제거 + 실행 중 작업 취소 토큰 설정 (BR-F-30 ~ 34) |
//! | 파일 조작 (`Op(n)` key) | 조작마다 전용 STA (OLE) 스레드 1개, 동시 실행, 대체 · 폐기 · 상한 없음, 8건 초과 Warn (U3 BR-O-33 = BR-F-38 변경) |
//! | 감시 스레드 | 300ms 안에 첫 결과가 없으면 [`TaskEvent::Slow`] 1회 (BR-F-35), 한 작업에서 10초 넘게 돌아오지 않는 작업 스레드 = 막힘 → 풀에서 빼고 새 스레드로 보충 (최대 4개, 넘으면 Warn 로그 후 대기, BR-F-39), 예기치 않게 끝난 작업 스레드 다시 생성 |
//! | 경계 | 작업마다 패닉 포착 → `Failed(Panic)` (Error 로그 1줄), 그 밖 실패 → Warn 로그 (BR-F-13 · 37) |
//!
//! 작업 스레드는 큐를 기다리는 동안 COM 메시지를 처리한다 (`MsgWaitForMultipleObjectsEx`, 리뷰 M10).
//! 결과는 [`TaskEventSink`] (UI 쪽 LC-04 ResultMailbox 가 구현) 로만 전달하고 (BR-F-36), 늦은 결과 폐기는
//! UI 스레드의 `reduce` (세대 판정, BR-F-33) 가 한다. 막힌 스레드가 늦게 낸 결과도 그대로 전달한다
//! (아직 최신 세대면 받아들여지고, 대체됐으면 세대 판정으로 버려짐).

mod file_ops;
mod pool;
mod watch;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winder_core::error::{AppResult, ErrorKind};
use winder_core::state::Command;
use winder_core::task::{
    Generation, LOW_QUEUE_LIMIT, SLOW_THRESHOLD, TaskKey, TaskOutcome, TaskSpec, WORKER_EXTRA_MAX,
    WORKER_STUCK_AFTER, worker_count,
};

pub use file_ops::FileOpThreads;

use crate::boundary;
use crate::log_error;
use pool::Pool;
use watch::SlowWatch;

/// 감시 스레드가 할 일이 없을 때도 이 간격으로 깨어 끝난 스레드를 정리한다.
const MONITOR_IDLE_TICK: Duration = Duration::from_secs(1);

/// 취소 토큰 (BR-F-34): 공유 원자 플래그. 작업은 묶음 경계 (열거 묶음 · 파일 단위) 마다 확인한다.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// 취소되지 않은 새 토큰.
    pub fn new() -> Self {
        Self::default()
    }

    /// 취소 요청.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// 취소됐는지.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// 작업 스레드 · 감시 스레드 → UI 스레드 알림 (BR-F-36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskEvent {
    /// 결과 (열거 중간 묶음 포함) → `Command::TaskFinished`.
    Finished {
        /// 대상.
        key: TaskKey,
        /// 제출 때 받은 세대.
        generation: Generation,
        /// 결과.
        outcome: TaskOutcome,
    },
    /// 제출 뒤 300ms 안에 첫 결과 없음 (1회) → `Command::TaskSlow` (BR-F-35).
    Slow {
        /// 대상.
        key: TaskKey,
        /// 제출 때 받은 세대.
        generation: Generation,
    },
}

impl TaskEvent {
    /// 대상 key.
    pub fn key(&self) -> TaskKey {
        match self {
            TaskEvent::Finished { key, .. } | TaskEvent::Slow { key, .. } => *key,
        }
    }

    /// 세대.
    pub fn generation(&self) -> Generation {
        match self {
            TaskEvent::Finished { generation, .. } | TaskEvent::Slow { generation, .. } => {
                *generation
            }
        }
    }

    /// `reduce` 에 넣을 명령.
    pub fn into_command(self) -> Command {
        match self {
            TaskEvent::Finished {
                key,
                generation,
                outcome,
            } => Command::TaskFinished(key, generation, outcome),
            TaskEvent::Slow { key, generation } => Command::TaskSlow(key, generation),
        }
    }
}

/// 결과 전달 통로 (LC-04: UI 쪽은 공유 큐에 넣고 `PostMessage` 1회). 작업 스레드 · 파일 조작 스레드 ·
/// 감시 스레드에서 불린다. 여기서 난 패닉은 잡아서 기록하고 버린다.
pub trait TaskEventSink: Send + Sync + 'static {
    /// 알림 1건 전달.
    fn deliver(&self, event: TaskEvent);
}

impl<F> TaskEventSink for F
where
    F: Fn(TaskEvent) + Send + Sync + 'static,
{
    fn deliver(&self, event: TaskEvent) {
        self(event);
    }
}

/// 작업 내용 실행기 (셸 작업 = [`crate::shell_tasks::ShellTaskHandler`], 시험 = 클로저).
///
/// 보기 작업은 작업 스레드, 파일 조작은 파일 조작 스레드에서 불린다 (둘 다 STA). 중간 결과 (열거 묶음 =
/// `Items(_, false)`) 는 [`TaskContext::emit`] 으로 보내고, 마지막 결과를 돌려준다.
pub trait TaskHandler: Send + Sync + 'static {
    /// 작업 1개 실행.
    fn run(&self, task: &TaskSpec, ctx: &TaskContext<'_>) -> TaskOutcome;
}

impl<F> TaskHandler for F
where
    F: Fn(&TaskSpec, &TaskContext<'_>) -> TaskOutcome + Send + Sync + 'static,
{
    fn run(&self, task: &TaskSpec, ctx: &TaskContext<'_>) -> TaskOutcome {
        self(task, ctx)
    }
}

/// 실행 중인 작업이 쓰는 취소 확인 · 중간 결과 보내기.
pub struct TaskContext<'a> {
    cancel: &'a CancelToken,
    emit: &'a dyn Fn(TaskOutcome),
}

impl<'a> TaskContext<'a> {
    /// 실행기 밖 (직접 실행 · 시험) 에서 쓸 문맥.
    pub fn new(cancel: &'a CancelToken, emit: &'a dyn Fn(TaskOutcome)) -> Self {
        Self { cancel, emit }
    }

    /// 취소됐는지 (BR-F-34: 묶음 경계마다 확인).
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// 취소 토큰.
    pub fn cancel_token(&self) -> &CancelToken {
        self.cancel
    }

    /// 중간 결과 보내기 (열거 묶음 `Items(_, false)` 등). 첫 결과면 대기 표시 신호를 끈다.
    pub fn emit(&self, outcome: TaskOutcome) {
        (self.emit)(outcome);
    }
}

/// 큐에 든 작업 1개.
pub(crate) struct Job {
    pub(crate) spec: TaskSpec,
    pub(crate) cancel: CancelToken,
}

impl Job {
    fn new(spec: TaskSpec) -> Self {
        Self {
            spec,
            cancel: CancelToken::new(),
        }
    }
}

/// 결과 전달 (첫 결과 → 대기 표시 신호 해제) 공용 부분.
pub(crate) struct Delivery {
    sink: Arc<dyn TaskEventSink>,
    watch: Option<Arc<SlowWatch>>,
}

impl Delivery {
    fn new(sink: Arc<dyn TaskEventSink>, watch: Option<Arc<SlowWatch>>) -> Self {
        Self { sink, watch }
    }

    /// 결과 1건 (중간 · 마지막).
    pub(crate) fn result(&self, key: TaskKey, generation: Generation, outcome: TaskOutcome) {
        if let Some(watch) = &self.watch {
            watch.first_result(&key, generation);
        }
        self.send(TaskEvent::Finished {
            key,
            generation,
            outcome,
        });
    }

    fn slow(&self, key: TaskKey, generation: Generation) {
        self.send(TaskEvent::Slow { key, generation });
    }

    fn send(&self, event: TaskEvent) {
        let sink = &self.sink;
        let _ = boundary::catch_panic("작업 결과 전달", || sink.deliver(event));
    }
}

/// 작업 1개 실행 (작업 스레드 · 파일 조작 스레드 공용, BR-F-13 · 37).
pub(crate) fn execute(handler: &dyn TaskHandler, delivery: &Delivery, job: Job) {
    let Job { spec, cancel } = job;
    let (key, generation) = (spec.key, spec.generation);
    let emit = |outcome: TaskOutcome| delivery.result(key, generation, outcome);
    let ctx = TaskContext::new(&cancel, &emit);
    // check:diagnostic-context: 패닉 경계 이름 (`catch_panic` 진단 문맥).
    let name = format!("작업 {key:?} 세대 {generation}");
    let outcome = match boundary::catch_panic(&name, || handler.run(&spec, &ctx)) {
        // 마지막 결과는 항상 작업을 끝낸다 (실행기가 중간 묶음 표시로 돌려줘도).
        Ok(TaskOutcome::Items(items, false)) => TaskOutcome::Items(items, true),
        Ok(outcome) => outcome,
        // 패닉은 경계가 이미 Error 로 기록했다.
        Err(panic) => TaskOutcome::Failed(panic),
    };
    if let TaskOutcome::Failed(error) = &outcome
        && error.kind != ErrorKind::Panic
    {
        boundary::log_error(&name, error);
    }
    delivery.result(key, generation, outcome);
}

/// TaskRunner 설정 (기본값 = logical-components 4절 상수).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskRunnerConfig {
    /// 작업 스레드 수 (기본 min(4, 논리 코어 수), BR-F-30).
    pub workers: usize,
    /// 처음 만들 작업 스레드 수 (기본 1, 나머지는 첫 프레임 뒤, LC-08 지연 초기화).
    pub initial_workers: usize,
    /// 대기 표시 신호 시간 (기본 300ms, BR-F-35).
    pub slow_after: Duration,
    /// 막힘 판정 시간 (기본 10초, BR-F-39).
    pub stuck_after: Duration,
    /// 막힌 스레드 대신 보충하는 최대 수 (기본 4).
    pub extra_max: usize,
    /// Low 큐 한도 (기본 512, 넘으면 가장 오래된 것 = `Cancelled`).
    pub low_queue_limit: usize,
    /// 종료 때 작업 스레드 · 파일 조작 스레드를 기다리는 최대 시간 (넘으면 두고 나감).
    pub shutdown_wait: Duration,
}

impl Default for TaskRunnerConfig {
    fn default() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            workers: worker_count(cores),
            initial_workers: 1,
            slow_after: SLOW_THRESHOLD,
            stuck_after: WORKER_STUCK_AFTER,
            extra_max: WORKER_EXTRA_MAX,
            low_queue_limit: LOW_QUEUE_LIMIT,
            shutdown_wait: Duration::from_secs(2),
        }
    }
}

/// 진단 값 (시험 · 검증 보고서).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunnerStats {
    /// 풀에 있는 작업 스레드 수 (막힘으로 빠진 스레드 제외).
    pub workers: usize,
    /// 그중 작업을 실행 중인 수.
    pub busy: usize,
    /// 막힘으로 빠졌지만 아직 끝나지 않은 스레드 수.
    pub abandoned_alive: usize,
    /// 막혔지만 보충 한도 때문에 풀에 남겨 둔 스레드 수 (BR-F-39 Warn).
    pub stuck_over_limit: usize,
    /// 지금까지 만든 작업 스레드 수.
    pub spawned: u64,
    /// 막힘으로 교체한 수.
    pub replaced_stuck: u64,
    /// 예기치 않게 끝나 다시 만든 수.
    pub respawned: u64,
    /// 대기 중인 보기 작업 수.
    pub queued: usize,
    /// 실행 중인 파일 조작 수 (= 조작 스레드 수, BR-O-33).
    pub file_ops_running: usize,
}

/// 감시 스레드 깨우기 (새 대기 표시 기한 · 작업 시작 · 종료).
pub(crate) struct MonitorSignal {
    state: Mutex<MonitorState>,
    wake: Condvar,
}

#[derive(Default)]
struct MonitorState {
    dirty: bool,
    stop: bool,
}

impl MonitorSignal {
    fn new() -> Self {
        Self {
            state: Mutex::new(MonitorState::default()),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, MonitorState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 다시 계산하라고 알림.
    pub(crate) fn notify(&self) {
        self.lock().dirty = true;
        self.wake.notify_all();
    }

    fn stop(&self) {
        self.lock().stop = true;
        self.wake.notify_all();
    }

    /// `until` 까지 (또는 알림 · 종료까지) 기다린다. 반환 = 종료 요청 여부.
    fn wait_until(&self, until: Instant) -> bool {
        let mut state = self.lock();
        while !state.dirty && !state.stop {
            let now = Instant::now();
            if now >= until {
                break;
            }
            state = match self.wake.wait_timeout(state, until - now) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        state.dirty = false;
        state.stop
    }
}

/// 작업 실행기 (C-16). 만들면 작업 스레드 `initial_workers` 개 · 파일 조작 스레드 · 감시 스레드가 시작된다.
/// 버리면 [`TaskRunner::shutdown`] 과 같다.
pub struct TaskRunner {
    pool: Arc<Pool>,
    file_ops: FileOpThreads,
    watch: Arc<SlowWatch>,
    delivery: Arc<Delivery>,
    signal: Arc<MonitorSignal>,
    monitor: Mutex<Option<JoinHandle<()>>>,
    config: TaskRunnerConfig,
}

impl TaskRunner {
    /// 시작. `handler` = 작업 내용, `sink` = 결과 전달 통로.
    pub fn new(
        config: TaskRunnerConfig,
        handler: Arc<dyn TaskHandler>,
        sink: Arc<dyn TaskEventSink>,
    ) -> AppResult<Self> {
        let config = TaskRunnerConfig {
            workers: config.workers.max(1),
            initial_workers: config.initial_workers.clamp(1, config.workers.max(1)),
            ..config
        };
        let signal = Arc::new(MonitorSignal::new());
        let watch = Arc::new(SlowWatch::new(config.slow_after));
        let delivery = Arc::new(Delivery::new(sink, Some(Arc::clone(&watch))));
        let pool = Pool::new(
            &config,
            Arc::clone(&handler),
            Arc::clone(&delivery),
            Arc::clone(&signal),
        )?;
        pool.spawn_up_to(config.initial_workers);
        let file_ops = FileOpThreads::with_delivery(handler, Arc::clone(&delivery));
        let monitor = {
            let (pool, watch, delivery, signal) = (
                Arc::clone(&pool),
                Arc::clone(&watch),
                Arc::clone(&delivery),
                Arc::clone(&signal),
            );
            std::thread::Builder::new()
                .name("winder-task-monitor".to_owned())
                .spawn(move || monitor_main(&pool, &watch, &delivery, &signal))
                .map_err(|e| {
                    winder_core::error::AppError::io(format!(
                        "감시 스레드를 만들지 못했습니다: {e}"
                    ))
                })?
        };
        Ok(Self {
            pool,
            file_ops,
            watch,
            delivery,
            signal,
            monitor: Mutex::new(Some(monitor)),
            config,
        })
    }

    /// 작업 제출 (`Effect::SubmitTask`). `Op` key = 파일 조작 스레드 (조작마다 새 스레드), 그 밖 = 보기 작업 큐. 같은 보기 작업
    /// key 의 대기 작업은 빠지고 실행 중 작업은 취소 토큰이 설정된다 (BR-F-32).
    pub fn submit(&self, spec: TaskSpec) {
        // 첫 결과가 대기 표시 신호보다 먼저 와도 신호가 남지 않게, 큐에 넣기 전에 기한을 건다.
        self.watch.arm(spec.key, spec.generation, Instant::now());
        self.signal.notify();
        if spec.key.is_file_op() {
            self.file_ops.submit(spec);
            return;
        }
        let key = spec.key;
        for dropped in self.pool.submit(spec) {
            // 같은 key 대체로 빠진 작업은 이미 늦은 세대라 알리지 않는다. Low 한도 초과로 빠진 작업은
            // 아직 최신 세대이므로 `Cancelled` 로 끝을 알린다 (LC-01).
            if dropped.key != key {
                self.delivery
                    .result(dropped.key, dropped.generation, TaskOutcome::Cancelled);
            }
        }
    }

    /// 취소 (`Effect::CancelTask`): 대기 작업 제거 + 실행 중 작업 취소 토큰. 파일 조작은 취소하지 않는다
    /// (대체 · 폐기 없음, BR-F-32 · 38).
    pub fn cancel(&self, key: &TaskKey) {
        if key.is_file_op() {
            return;
        }
        self.watch.disarm(key);
        self.pool.cancel(key);
    }

    /// 남은 작업 스레드 만들기 (첫 프레임 뒤, LC-08 지연 초기화).
    pub fn start_remaining_workers(&self) {
        self.pool.spawn_up_to(self.config.workers);
    }

    /// 진단 값.
    pub fn stats(&self) -> RunnerStats {
        let mut stats = self.pool.stats();
        stats.file_ops_running = self.file_ops.running();
        stats
    }

    /// 종료: 대기 보기 작업을 버리고 (알림 없음), 실행 중 보기 작업은 취소 토큰을 설정한 뒤 스레드를
    /// `shutdown_wait` 까지 기다린다 (실행 중 파일 조작도 같은 기한까지 기다림, 이후 제출 = `Cancelled`).
    /// 넘으면 두고 나간다 (프로세스 종료 시 정리). 여러 번 불러도 된다.
    pub fn shutdown(&self) {
        self.signal.stop();
        let monitor = self
            .monitor
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(handle) = monitor
            && handle.join().is_err()
        {
            log_error!("작업 감시 스레드가 패닉으로 끝났습니다");
        }
        let deadline = Instant::now() + self.config.shutdown_wait;
        self.pool.shutdown(deadline);
        self.file_ops.shutdown_until(deadline);
    }
}

impl Drop for TaskRunner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 감시 스레드: 대기 표시 신호 (BR-F-35) + 작업 스레드 감시 (BR-F-39).
fn monitor_main(pool: &Arc<Pool>, watch: &SlowWatch, delivery: &Delivery, signal: &MonitorSignal) {
    loop {
        let now = Instant::now();
        for (key, generation) in watch.expire(now) {
            delivery.slow(key, generation);
        }
        let next_supervision: Option<Instant> =
            boundary::catch_panic("작업 스레드 감시", || pool.supervise(now)).unwrap_or_default();
        let mut until = now + MONITOR_IDLE_TICK;
        for candidate in [watch.next_deadline(), next_supervision]
            .into_iter()
            .flatten()
        {
            until = until.min(candidate);
        }
        if signal.wait_until(until) {
            break;
        }
    }
}
