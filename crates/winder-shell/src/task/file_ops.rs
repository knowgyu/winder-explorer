//! 파일 조작 스레드 (LC-24 FileOpRunner 의 스레드 부분, U3 BR-O-33 = BR-F-38 변경, NFR-11).
//!
//! Winder 조작마다 전용 STA (OLE) 스레드 1개를 만들어 실행하고, 끝나면 스레드도 끝난다 (U1 직렬 큐 대체,
//! 설계 Q8-B). 조작끼리 동시에 실행되고 보기 작업 풀과 분리되어 열거 지연에 막히지 않는다. 같은 key 대체 ·
//! 한도 폐기 · 상한이 없고 (제출마다 고유 `Op(n)` key), 동시 조작이 [`OP_CONCURRENCY_WARN`] 건을 넘으면 Warn
//! 로그만 남긴다. 작업 패닉은 그 조작만 `Failed(Panic)` 으로 끝낸다. 조작 스레드는 막힘 감시 대상이 아니다
//! (LC-03).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use winder_core::error::{AppError, AppResult};
use winder_core::fileop::OP_CONCURRENCY_WARN;
use winder_core::task::{TaskOutcome, TaskSpec};

use super::{Delivery, Job, TaskEventSink, TaskHandler};
use crate::com::ComApartment;
use crate::{log_error, log_warn};

#[derive(Default)]
struct Running {
    /// 실행 중인 조작 스레드 수.
    count: usize,
    stopping: bool,
}

struct Inner {
    handler: Arc<dyn TaskHandler>,
    delivery: Arc<Delivery>,
    running: Mutex<Running>,
    /// 조작 스레드가 끝날 때 알림 (종료 대기).
    finished: Condvar,
    /// 지금까지 만든 조작 스레드 수 (스레드 이름 번호).
    spawned: AtomicU64,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn thread_ended(&self) {
        let mut running = self.lock();
        running.count = running.count.saturating_sub(1);
        drop(running);
        self.finished.notify_all();
    }
}

/// 조작별 스레드 실행기. 버리면 [`FileOpThreads::shutdown`] (2초 대기) 과 같다.
pub struct FileOpThreads {
    inner: Arc<Inner>,
}

impl FileOpThreads {
    /// 단독 실행기 (대기 표시 신호 없음). 보통은 [`super::TaskRunner`] 가 만든 것을 쓴다.
    pub fn new(handler: Arc<dyn TaskHandler>, sink: Arc<dyn TaskEventSink>) -> AppResult<Self> {
        Ok(Self::with_delivery(
            handler,
            Arc::new(Delivery::new(sink, None)),
        ))
    }

    pub(super) fn with_delivery(handler: Arc<dyn TaskHandler>, delivery: Arc<Delivery>) -> Self {
        Self {
            inner: Arc::new(Inner {
                handler,
                delivery,
                running: Mutex::new(Running::default()),
                finished: Condvar::new(),
                spawned: AtomicU64::new(0),
            }),
        }
    }

    /// 파일 조작 제출: 새 STA 스레드에서 바로 시작 (대체 · 폐기 없음). 종료 뒤 제출은 `Cancelled`, 스레드를
    /// 만들지 못하면 `Failed(Io)` 로 끝난다.
    pub fn submit(&self, spec: TaskSpec) {
        let running = {
            let mut running = self.inner.lock();
            if running.stopping {
                drop(running);
                self.inner
                    .delivery
                    .result(spec.key, spec.generation, TaskOutcome::Cancelled);
                return;
            }
            running.count += 1;
            running.count
        };
        if running > OP_CONCURRENCY_WARN {
            log_warn!(
                "동시 파일 조작 {running}건 (기준 {OP_CONCURRENCY_WARN}건 초과, 제한 없음, BR-O-33)"
            );
        }
        let n = self.inner.spawned.fetch_add(1, Ordering::SeqCst) + 1;
        let (key, generation) = (spec.key, spec.generation);
        let worker = Arc::clone(&self.inner);
        let spawned = std::thread::Builder::new()
            .name(format!("winder-fileop-{n}"))
            .spawn(move || {
                file_op_main(&worker, Job::new(spec));
                worker.thread_ended();
            });
        if let Err(error) = spawned {
            self.inner.thread_ended();
            let error = AppError::io(format!("파일 조작 스레드를 만들지 못했습니다: {error}"));
            log_error!("{error}");
            self.inner
                .delivery
                .result(key, generation, TaskOutcome::Failed(error));
        }
    }

    /// 실행 중인 조작 수 (스레드 수와 같음).
    pub fn running(&self) -> usize {
        self.inner.lock().count
    }

    /// 종료 (2초 대기): 이후 제출은 `Cancelled`. 실행 중 조작은 기한까지 끝나기를 기다리고, 넘으면 두고
    /// 나간다 (창 닫기 중 작업은 조작 수가 0 이 된 뒤에야 종료하므로 보통 실행 중 조작이 없다, BR-O-37).
    pub fn shutdown(&self) {
        self.shutdown_until(Instant::now() + Duration::from_secs(2));
    }

    pub(super) fn shutdown_until(&self, deadline: Instant) {
        let mut running = self.inner.lock();
        running.stopping = true;
        while running.count > 0 {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            running = match self.inner.finished.wait_timeout(running, deadline - now) {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
    }
}

impl Drop for FileOpThreads {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 조작 스레드 본체 (STA + OLE: 붙여넣기 클립보드 · 셸 드롭 처리).
fn file_op_main(inner: &Inner, job: Job) {
    let _apartment = match ComApartment::ole() {
        Ok(apartment) => Some(apartment),
        Err(error) => {
            log_error!("파일 조작 스레드 OLE 초기화 실패 (이 조작은 실패로 끝남): {error}");
            None
        }
    };
    super::execute(inner.handler.as_ref(), &inner.delivery, job);
}
