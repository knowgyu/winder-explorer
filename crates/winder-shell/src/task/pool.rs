//! 보기 작업 풀 (LC-01 TaskQueue · LC-02 WorkerPool · LC-03 WorkerSupervisor, BR-F-30 ~ BR-F-34 · 39).
//!
//! - 큐 = `winder_core::task::DualQueue` (High 먼저, Low 한도, 같은 보기 key 대기 작업 대체)
//! - 작업 스레드 = STA, 큐가 비면 세마포어 · 종료 이벤트를 메시지를 처리하며 기다린다
//! - 감시 ([`Pool::supervise`], 감시 스레드가 부름) = `winder_core::task::plan_supervision` 판정대로 막힌
//!   스레드를 풀에서 빼고 (`abandoned` 표시: 작업이 끝나면 스스로 종료) 새 스레드로 보충, 예기치 않게 끝난
//!   스레드는 다시 만든다

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use winder_core::error::AppResult;
use winder_core::task::{
    DualQueue, Generation, Queued, TaskKey, TaskSpec, WorkerStatus, plan_supervision,
};

use super::{
    CancelToken, Delivery, Job, MonitorSignal, RunnerStats, TaskHandler, TaskRunnerConfig,
};
use crate::com::ComApartment;
use crate::sync::{OwnedHandle, WaitOutcome, wait_pumping};
use crate::{log_error, log_warn};

struct Worker {
    id: u64,
    /// 실행 중인 작업 (시작 시각, key, 세대).
    busy: Option<(Instant, TaskKey, Generation)>,
    abandoned: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn is_finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn join(&mut self) {
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            log_error!("작업 스레드 {} 가 패닉으로 끝났습니다", self.id);
        }
    }
}

#[derive(Default)]
struct Counters {
    spawned: u64,
    replaced_stuck: u64,
    respawned: u64,
}

struct PoolState {
    queue: DualQueue<Job>,
    /// 실행 중인 보기 작업 (key → 최신으로 시작한 세대 · 취소 토큰).
    running: HashMap<TaskKey, (Generation, CancelToken)>,
    workers: Vec<Worker>,
    abandoned: Vec<Worker>,
    next_id: u64,
    counters: Counters,
    over_limit: usize,
    stopping: bool,
}

impl PoolState {
    fn worker_mut(&mut self, id: u64) -> Option<&mut Worker> {
        self.workers
            .iter_mut()
            .chain(self.abandoned.iter_mut())
            .find(|w| w.id == id)
    }
}

pub(super) struct Pool {
    handler: Arc<dyn TaskHandler>,
    delivery: Arc<Delivery>,
    signal: Arc<MonitorSignal>,
    stuck_after: Duration,
    extra_max: usize,
    state: Mutex<PoolState>,
    /// 작업 도착 수 (작업 스레드가 하나씩 가져감).
    jobs: OwnedHandle,
    /// 종료 (수동 재설정 이벤트).
    stop: OwnedHandle,
}

impl Pool {
    pub(super) fn new(
        config: &TaskRunnerConfig,
        handler: Arc<dyn TaskHandler>,
        delivery: Arc<Delivery>,
        signal: Arc<MonitorSignal>,
    ) -> AppResult<Arc<Self>> {
        Ok(Arc::new(Self {
            handler,
            delivery,
            signal,
            stuck_after: config.stuck_after,
            extra_max: config.extra_max,
            state: Mutex::new(PoolState {
                queue: DualQueue::new(config.low_queue_limit),
                running: HashMap::new(),
                workers: Vec::new(),
                abandoned: Vec::new(),
                next_id: 1,
                counters: Counters::default(),
                over_limit: 0,
                stopping: false,
            }),
            jobs: OwnedHandle::semaphore()?,
            stop: OwnedHandle::event(true)?,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, PoolState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// 풀의 작업 스레드를 `count` 개까지 늘린다.
    pub(super) fn spawn_up_to(self: &Arc<Self>, count: usize) {
        let mut state = self.lock();
        while !state.stopping && state.workers.len() < count {
            if !self.spawn(&mut state) {
                break;
            }
        }
    }

    fn spawn(self: &Arc<Self>, state: &mut PoolState) -> bool {
        let id = state.next_id;
        state.next_id += 1;
        let abandoned = Arc::new(AtomicBool::new(false));
        let (pool, flag) = (Arc::clone(self), Arc::clone(&abandoned));
        match std::thread::Builder::new()
            .name(format!("winder-worker-{id}"))
            .spawn(move || worker_main(&pool, id, &flag))
        {
            Ok(handle) => {
                state.workers.push(Worker {
                    id,
                    busy: None,
                    abandoned,
                    handle: Some(handle),
                });
                state.counters.spawned += 1;
                true
            }
            Err(error) => {
                log_error!("작업 스레드를 만들지 못했습니다: {error}");
                false
            }
        }
    }

    /// 보기 작업 넣기. 반환 = 큐에서 빠진 작업 (같은 key 대체 · Low 한도 초과).
    pub(super) fn submit(&self, spec: TaskSpec) -> Vec<Queued<Job>> {
        let (key, generation, priority) = (spec.key, spec.generation, spec.priority);
        let mut state = self.lock();
        if state.stopping {
            return Vec::new();
        }
        // BR-F-32: 같은 key 의 실행 중 (이전 세대) 작업은 취소 토큰을 설정한다.
        if let Some((running, token)) = state.running.get(&key)
            && *running != generation
        {
            token.cancel();
        }
        let dropped = state.queue.push(Queued {
            key,
            generation,
            priority,
            payload: Job::new(spec),
        });
        drop(state);
        self.jobs.release_one();
        dropped
    }

    /// 취소: 대기 작업 제거 (알림 없음) + 실행 중 작업 취소 토큰.
    pub(super) fn cancel(&self, key: &TaskKey) {
        let mut state = self.lock();
        drop(state.queue.remove_key(key));
        if let Some((_, token)) = state.running.get(key) {
            token.cancel();
        }
    }

    /// 다음 작업을 꺼내 이 스레드를 실행 중으로 표시한다. 종료 중이면 `Err(())`.
    fn next_job(&self, id: u64) -> Result<Option<Job>, ()> {
        let mut state = self.lock();
        if state.stopping {
            return Err(());
        }
        let Some(queued) = state.queue.pop() else {
            return Ok(None);
        };
        let job = queued.payload;
        let (key, generation) = (job.spec.key, job.spec.generation);
        if let Some(worker) = state.worker_mut(id) {
            worker.busy = Some((Instant::now(), key, generation));
        }
        state.running.insert(key, (generation, job.cancel.clone()));
        Ok(Some(job))
    }

    fn finish_job(&self, id: u64, key: TaskKey, generation: Generation) {
        let mut state = self.lock();
        if let Some(worker) = state.worker_mut(id) {
            worker.busy = None;
        }
        if state
            .running
            .get(&key)
            .is_some_and(|(running, _)| *running == generation)
        {
            state.running.remove(&key);
        }
    }

    /// 감시 1회 (감시 스레드). 반환 = 다음 막힘 판정 시각 (실행 중 작업이 없으면 `None`).
    pub(super) fn supervise(self: &Arc<Self>, now: Instant) -> Option<Instant> {
        let mut state = self.lock();
        if state.stopping {
            return None;
        }
        // 막힘으로 빠진 스레드 중 끝난 것 정리 (BR-F-39: 작업이 끝나면 스스로 종료).
        let mut index = 0;
        while index < state.abandoned.len() {
            if state.abandoned[index].is_finished() {
                let mut worker = state.abandoned.swap_remove(index);
                worker.join();
            } else {
                index += 1;
            }
        }
        // 예기치 않게 끝난 작업 스레드 다시 만들기.
        let mut index = 0;
        while index < state.workers.len() {
            if state.workers[index].is_finished() {
                let mut worker = state.workers.remove(index);
                worker.join();
                log_error!(
                    "작업 스레드 {} 가 예기치 않게 끝나 다시 만듭니다",
                    worker.id
                );
                state.counters.respawned += 1;
                self.spawn(&mut state);
            } else {
                index += 1;
            }
        }
        // 막힘 판정 (BR-F-39).
        let statuses: Vec<WorkerStatus> = state
            .workers
            .iter()
            .map(|w| WorkerStatus {
                busy_for: w
                    .busy
                    .map(|(since, ..)| now.saturating_duration_since(since)),
            })
            .collect();
        let plan = plan_supervision(
            &statuses,
            state.abandoned.len(),
            self.stuck_after,
            self.extra_max,
        );
        for &index in plan.replace.iter().rev() {
            let worker = state.workers.remove(index);
            worker.abandoned.store(true, Ordering::SeqCst);
            if let Some((since, key, generation)) = worker.busy {
                log_warn!(
                    "작업 스레드 {} 막힘: {key:?} 세대 {generation} 를 {:.1}초째 실행 중, 풀에서 빼고 새 스레드로 보충",
                    worker.id,
                    now.saturating_duration_since(since).as_secs_f64()
                );
            }
            state.abandoned.push(worker);
            state.counters.replaced_stuck += 1;
            self.spawn(&mut state);
        }
        if plan.over_limit > 0 && plan.over_limit != state.over_limit {
            log_warn!(
                "막힌 작업 스레드 {}개를 보충 한도 ({}개) 때문에 교체하지 못하고 기다립니다",
                plan.over_limit,
                self.extra_max
            );
        }
        state.over_limit = plan.over_limit;
        state
            .workers
            .iter()
            .filter_map(|w| w.busy.map(|(since, ..)| since + self.stuck_after))
            .filter(|at| *at > now)
            .min()
    }

    pub(super) fn stats(&self) -> RunnerStats {
        let state = self.lock();
        RunnerStats {
            workers: state.workers.len(),
            busy: state.workers.iter().filter(|w| w.busy.is_some()).count(),
            abandoned_alive: state.abandoned.iter().filter(|w| !w.is_finished()).count(),
            stuck_over_limit: state.over_limit,
            spawned: state.counters.spawned,
            replaced_stuck: state.counters.replaced_stuck,
            respawned: state.counters.respawned,
            queued: state.queue.len(),
            file_ops_running: 0,
        }
    }

    /// 종료: 대기 작업 버림, 실행 중 작업 취소 토큰, 종료 이벤트, `deadline` 까지 스레드를 기다린다.
    pub(super) fn shutdown(&self, deadline: Instant) {
        let mut workers = {
            let mut state = self.lock();
            if state.stopping {
                return;
            }
            state.stopping = true;
            while state.queue.pop().is_some() {}
            for (_, token) in state.running.values() {
                token.cancel();
            }
            let mut workers = std::mem::take(&mut state.workers);
            workers.append(&mut state.abandoned);
            workers
        };
        self.stop.set();
        for worker in &mut workers {
            while !worker.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if worker.is_finished() {
                worker.join();
            }
            // 기한 안에 끝나지 않은 스레드는 두고 나간다 (JoinHandle 을 버리면 분리됨).
        }
    }
}

/// 작업 스레드 (STA, BR-F-30). 막힘으로 빠지면 지금 작업을 마친 뒤 끝난다.
fn worker_main(pool: &Arc<Pool>, id: u64, abandoned: &AtomicBool) {
    let _apartment = match ComApartment::sta() {
        Ok(apartment) => Some(apartment),
        Err(error) => {
            log_error!("작업 스레드 {id} COM 초기화 실패 (셸 작업은 실패로 끝남): {error}");
            None
        }
    };
    let handles = [pool.jobs.raw(), pool.stop.raw()];
    loop {
        if abandoned.load(Ordering::SeqCst) {
            break;
        }
        match pool.next_job(id) {
            Err(()) => break,
            Ok(Some(job)) => {
                pool.signal.notify();
                let (key, generation) = (job.spec.key, job.spec.generation);
                super::execute(pool.handler.as_ref(), &pool.delivery, job);
                pool.finish_job(id, key, generation);
            }
            Ok(None) => match wait_pumping(&handles, None) {
                WaitOutcome::Signaled(0) => {}
                WaitOutcome::Signaled(_) | WaitOutcome::Quit => break,
                WaitOutcome::TimedOut => {}
                WaitOutcome::Failed => std::thread::sleep(Duration::from_millis(10)),
            },
        }
    }
    // 스레드별로 보관한 COM 개체 (검색어 해석기, LC-18) 는 COM 해제 (`_apartment`) 전에 놓는다.
    crate::search::release_thread_parser();
}
