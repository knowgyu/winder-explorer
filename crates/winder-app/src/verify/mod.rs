//! debug 검증 메뉴 · TV 실행기 (계획 Step M21, BR-F-75, TV-01 ~ 07, AC-33-1 · AC-33-3).
//!
//! 흐름: 툴바 "검증" 메뉴 → `Command::RunVerification(TvId)` → `reduce` 가 `Verify(TvId)` 작업을 제출 (세대를
//! 받아 결과가 버려지지 않음, BR-F-75) → 작업 스레드에서 이 모듈의 실행 함수 ([`ShellTaskHandler::with_verifier`])
//! → `TaskOutcome::Verified` → 주 창이 배너로 알리고 `%LOCALAPPDATA%\Winder\verify\verification-log.md` 에 절을
//! 덧붙인다 (`render_section`). 실행 함수는 주 창을 우편함 명령으로만 움직이고 (`UiHandle::send`), 결과는 UI
//! 상태 요약 (`UiHandle::snapshot`) 으로 기다린다.
//!
//! 자동 실행 · 요청 실행 (사용자 환경을 바꾸는 시험은 메뉴에서 사용자가 직접 시작할 때만):
//!
//! | TV | 자동 실행 (`--verify`) | 메뉴에서 직접 시작할 때만 |
//! | --- | --- | --- |
//! | TV-01 | 설정 읽기 · 주 창 DWM 속성 | - |
//! | TV-02 | U2 Ctrl+N 부분 (새 창 명령 3회 → 새 프로세스 3개 · 위치 · 1개 강제 종료 뒤 나머지 유지 → 시험 창 닫기, NFR-07) | 실행 단축키 부분 (실제 Run 값 켜기 · 끄기, 전역 단축키 등록, `SendInput` 합성 키 입력 3회, 새 창 3개) |
//! | TV-03 | 이동 · 메뉴 만들기 (화면에 띄우지 않음) · 콜백 의도적 패닉, U2 새 COM 콜백 · 연동 경계 11곳 패닉 주입 (기본 보기에 키 메시지 게시 · 키보드식 메뉴 열고 닫기 · 폴더 삭제 알림 포함, NFR-08), U3 경계 주입 (`SurfaceMenu` = 칼럼뷰 창), U4 미리보기 오류 주입 `Panic` · `ComError` · `Hang` 3회 (LC-46) | - (가속키 · 트리 클릭은 확인 목록) |
//! | TV-04 | 새 프로세스 `--measure-startup` 10회 (창이 잠깐 보임) · 1분 유휴 메모리 | - |
//! | TV-05 | 임시 폴더 1천 · 1만 파일, U4 칼럼뷰 열 1개로 열기 · 열 이동 명령으로 스크롤 (시스템 입력 아님, U1 시험 패널 대체) | - |
//! | TV-06 | 건너뜀 | 전부 (실제 휴지통 삭제 · 복원, 셸 실행 취소 기록) |
//! | TV-08 | U5 레이아웃 5종 전환 · pane 별 첫 항목 · 활성 pane 바꾸기 · 순환 · pane 4 열거 멈춤 주입 중 다른 pane 조작 (NFR-06) | - (활성 테두리 · 경계 끌기 · pane 간 끌어 놓기 · 붙여넣기는 확인 목록) |
//! | TV-07 | 건너뜀 | 전부 (응답 없는 네트워크 경로 TEST-NET 192.0.2.x 해석 · 이동 · 메뉴, U2 확장: 해석 중 기본 보기 안 이동 · 다른 폴더 이동 4회 강제 해제, U4 확장: 응답 없는 폴더를 칼럼뷰 열로 → 다른 열 · 동작 · 중지 (NFR-06): 수 분 동안 SMB 연결 시도, PC 가 버벅일 수 있음) |
//!
//! `--verify safe` = TV-01 · 03 · 04 · 05 · 08, `--verify all` = 전체 (TV-02 · 06 · 07 은 건너뜀 기록), 또는
//! `TV-01,TV-05` 처럼 목록. 첫 프레임 뒤 차례로 실행하고 창을 닫는다.

mod column;
mod runner;
mod screen;
mod split;
mod system;

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use winder_core::error::AppError;
use winder_core::startup::StartupTiming;
use winder_core::state::Command;
use winder_core::task::TaskOutcome;
use winder_core::verify::{TvId, VerificationResult};
use winder_shell::shell_tasks::ShellTaskHandler;
use winder_shell::task::TaskContext;
use winder_shell::{log_info, log_warn};
use winder_ui::{StartupObserver, UiHandle};

use runner::Runner;

/// 자동 실행 항목 1개를 기다리는 한도 (TV-07 은 수 분).
const AUTO_ITEM_LIMIT: Duration = Duration::from_secs(20 * 60);

/// 실행 함수 · 자동 실행 관찰자가 나누는 상태.
struct Shared {
    ui: OnceLock<UiHandle>,
    auto: bool,
    finished: Mutex<Option<Sender<TvId>>>,
}

/// 검증 구성 (debug 빌드).
pub struct Verification {
    shared: Arc<Shared>,
    plan: Option<Vec<TvId>>,
}

impl Verification {
    /// `plan` = `--verify` 값 (없으면 메뉴 실행만).
    pub fn new(plan: Option<&str>) -> Self {
        let plan = plan.map(|text| {
            let (ids, unknown) = parse_plan(text);
            if !unknown.is_empty() {
                log_warn!("--verify 에서 알 수 없는 항목 무시: {}", unknown.join(", "));
            }
            ids
        });
        Self {
            shared: Arc::new(Shared {
                ui: OnceLock::new(),
                auto: plan.is_some(),
                finished: Mutex::new(None),
            }),
            plan,
        }
    }

    /// 작업 실행기에 검증 실행 함수를 넣는다.
    pub fn install(&self, handler: ShellTaskHandler) -> ShellTaskHandler {
        let shared = Arc::clone(&self.shared);
        handler.with_verifier(Arc::new(move |id, ctx| verify(&shared, id, ctx)))
    }

    /// 자동 실행 관찰자 (`--verify` 가 있을 때만).
    pub fn observer(&self) -> Option<Box<dyn StartupObserver>> {
        let plan = self.plan.clone()?;
        Some(Box::new(AutoRun {
            shared: Arc::clone(&self.shared),
            plan: Some(plan),
        }))
    }

    /// 주 창 손잡이 연결 (주 창을 만든 뒤).
    pub fn attach(&self, ui: UiHandle) {
        let _ = self.shared.ui.set(ui);
    }
}

/// `--verify` 값 해석: `safe` · `all` · `TV-01,TV-05` (`tv01` · `1` 도 받음). 반환 = (항목, 모르는 값).
fn parse_plan(text: &str) -> (Vec<TvId>, Vec<String>) {
    let mut ids = Vec::new();
    let mut unknown = Vec::new();
    for word in text
        .split([',', ' ', ';'])
        .map(str::trim)
        .filter(|w| !w.is_empty())
    {
        let lower = word.to_ascii_lowercase();
        let found: Vec<TvId> = match lower.as_str() {
            "safe" => vec![TvId::Tv01, TvId::Tv03, TvId::Tv04, TvId::Tv05, TvId::Tv08],
            "all" => TvId::ALL.to_vec(),
            _ => {
                let digits = lower.trim_start_matches("tv").trim_start_matches('-');
                match digits.parse::<usize>() {
                    Ok(n) if (1..=TvId::ALL.len()).contains(&n) => vec![TvId::ALL[n - 1]],
                    _ => {
                        unknown.push(word.to_owned());
                        Vec::new()
                    }
                }
            }
        };
        for id in found {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    (ids, unknown)
}

/// 검증 작업 실행 함수 (작업 스레드).
fn verify(shared: &Shared, id: TvId, ctx: &TaskContext<'_>) -> TaskOutcome {
    let Some(ui) = shared.ui.get() else {
        return TaskOutcome::Failed(AppError::unsupported("주 창이 아직 없습니다"));
    };
    log_info!("검증 시작: {} {}", id.code(), id.title());
    let runner = Runner::new(ui.clone(), shared.auto, ctx);
    let mut result: VerificationResult = match id {
        TvId::Tv01 => screen::tv01(&runner),
        TvId::Tv02 => system::tv02(&runner),
        TvId::Tv03 => screen::tv03(&runner),
        TvId::Tv04 => system::tv04(&runner),
        TvId::Tv05 => screen::tv05(&runner),
        TvId::Tv06 => system::tv06(&runner),
        TvId::Tv07 => screen::tv07(&runner),
        TvId::Tv08 => split::tv08(&runner),
    };
    if runner.cancelled() {
        result.note("검증 도중 취소됨 (같은 항목 다시 실행 또는 창 닫기)");
    }
    result.note(format!(
        "실행: {} (빌드 {}, PID {})",
        if shared.auto {
            "자동 (--verify)"
        } else {
            "검증 메뉴"
        },
        crate::measure::profile(),
        std::process::id()
    ));
    log_info!("검증 끝: {} {}", id.code(), result.outcome.as_str());
    if let Ok(slot) = shared.finished.lock()
        && let Some(sender) = slot.as_ref()
    {
        let _ = sender.send(id);
    }
    TaskOutcome::Verified(result)
}

/// `--verify` 자동 실행: 첫 프레임 뒤 항목을 차례로 실행하고 창을 닫는다.
struct AutoRun {
    shared: Arc<Shared>,
    plan: Option<Vec<TvId>>,
}

impl StartupObserver for AutoRun {
    fn first_frame(&mut self, _timing: &StartupTiming, ui: &UiHandle) {
        let Some(plan) = self.plan.take() else {
            return;
        };
        let shared = Arc::clone(&self.shared);
        let ui = ui.clone();
        let spawned = std::thread::Builder::new()
            .name("winder-verify-auto".to_owned())
            .spawn(move || run_plan(&shared, &ui, &plan));
        if let Err(error) = spawned {
            log_warn!("자동 검증 스레드를 만들지 못했습니다: {error}");
        }
    }
}

fn run_plan(shared: &Shared, ui: &UiHandle, plan: &[TvId]) {
    // 첫 폴더 표시 · 지연 단계가 끝날 시간을 준다.
    std::thread::sleep(Duration::from_secs(2));
    for &id in plan {
        let (sender, receiver) = mpsc::channel();
        if let Ok(mut slot) = shared.finished.lock() {
            *slot = Some(sender);
        }
        ui.send(Command::RunVerification(id));
        if receiver.recv_timeout(AUTO_ITEM_LIMIT).is_err() {
            log_warn!("자동 검증 {} 가 끝나지 않아 다음으로 넘어갑니다", id.code());
            continue;
        }
        // 결과가 주 창에 반영 (배너 · 보고서 쓰기) 될 때까지.
        for _ in 0..100 {
            if ui
                .snapshot()
                .notices
                .iter()
                .any(|n| n.starts_with(id.code()))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    log_info!("자동 검증 끝: {}개", plan.len());
    ui.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_accept_groups_codes_and_numbers() {
        let (ids, unknown) = parse_plan("safe");
        assert_eq!(
            ids,
            vec![TvId::Tv01, TvId::Tv03, TvId::Tv04, TvId::Tv05, TvId::Tv08]
        );
        assert!(unknown.is_empty());
        let (ids, unknown) = parse_plan("TV-05, tv01;3 TV-05 x TV-09");
        assert_eq!(ids, vec![TvId::Tv05, TvId::Tv01, TvId::Tv03]);
        assert_eq!(unknown, vec!["x".to_owned(), "TV-09".to_owned()]);
        assert_eq!(parse_plan("all").0, TvId::ALL.to_vec());
    }
}
