//! 진행 중 조작 · 창 닫기 · 조작 뒤 선택 속성 기반 테스트 (U3 계획 Step O5, business-logic-model 11절 P-03 ·
//! P-05, BR-O-36 · 37 · 38, LC-26, PBT-03 상태 기반 · 07 · 08).
//!
//! - P-03: 임의 순서의 조작 시작 · 끝 (모르는 key · 같은 결과 두 번 포함) · 셸 참조 수 변화 · 닫기 요청 · 닫기
//!   확인 시각 (500ms 확인 · 30분 Warn) 을 단순 모델 (진행 중 key 집합 · 참조 수 · 닫는 중 · 종료함) 과 비교
//! - P-05: 임의 순서의 조작 제출 · 이동 요청 · 도착 · 조작 완료 (늦은 완료 포함) 에서 `SelectItems` 는 완료 시점에
//!   그 pane 이 (이동 중이 아니고) 조작 대상 폴더를 보고 있을 때만, 항목 = 그 조작의 결과 항목
//!
//! 기본 보기는 이동 요청 (`Navigate`) 을 받으면 곧바로 시작 이벤트 (`NavigationPending`) 를 보낸다고 본다.

mod common;

use std::collections::BTreeSet;

use common::{CloseOp, SelectOp};
use proptest::prelude::*;
use winder_core::fileop::{FileOpKind, FileOpRequest, FolderCaps, OpOrigin, Surface};
use winder_core::recycle::CompletedOp;
use winder_core::state::{
    CloseCheck, CloseState, Command, DEFAULT_DPI, EXIT_IDLE_CONFIRM, Effect, SHELL_REF_WARN_AFTER,
    WindowState, reduce,
};
use winder_core::task::{ItemId, Location, PaneId, TaskKey, TaskOutcome, TaskSpec};
use winder_core::theme::ThemeInfo;

const P0: PaneId = PaneId(0);
const PLACES: u8 = 3;

fn new_state() -> WindowState {
    WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI)
}

fn pidl(names: &[&[u8]]) -> ItemId {
    let segments: Vec<Vec<u8>> = names.iter().map(|n| common::shitem(n)).collect();
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap()
}

fn place(n: u8) -> Location {
    Location::Item {
        id: pidl(&[b"P", &[n]]),
        name: format!("p{n}"),
    }
}

/// 위치 `n` 안의 `k` 번째 항목.
fn child(n: u8, k: u8) -> ItemId {
    pidl(&[b"P", &[n], &[b'c', k]])
}

fn op_specs(effects: &[Effect]) -> Vec<TaskSpec> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) if spec.key.is_file_op() => Some(spec.clone()),
            _ => None,
        })
        .collect()
}

fn is_exit(effect: &Effect) -> bool {
    matches!(effect, Effect::Exit(_) | Effect::ExitWhenIdle)
}

// ---------- P-03 ----------

/// P-03 모델.
#[derive(Debug, Default)]
struct CloseModel {
    running: BTreeSet<TaskKey>,
    refs: u32,
    closing: bool,
    exited: bool,
    warned: bool,
}

impl CloseModel {
    fn idle(&self) -> bool {
        self.running.is_empty() && self.refs == 0
    }

    fn refs_only(&self) -> bool {
        self.running.is_empty() && self.refs > 0
    }
}

/// P-03 시험 실행기.
struct CloseRun {
    state: WindowState,
    model: CloseModel,
    started: Vec<TaskSpec>,
    exits: usize,
}

impl CloseRun {
    fn new() -> Self {
        Self {
            state: new_state(),
            model: CloseModel::default(),
            started: Vec::new(),
            exits: 0,
        }
    }

    fn apply(&mut self, op: CloseOp) -> Result<(), TestCaseError> {
        let before_idle = self.model.idle();
        let before_refs_only = self.model.refs_only();
        let effects = match op {
            CloseOp::Start => {
                let request = FileOpRequest {
                    kind: FileOpKind::DeletePermanent,
                    items: vec![child(0, 0)],
                    target: None,
                    origin: OpOrigin {
                        pane: P0,
                        surface: Surface::Column,
                    },
                };
                let effects = reduce(&mut self.state, Command::FileOpRequested(request));
                let specs = op_specs(&effects);
                prop_assert_eq!(specs.len(), 1);
                prop_assert!(self.model.running.insert(specs[0].key), "key reused");
                self.started.push(specs[0].clone());
                effects
            }
            CloseOp::Finish(k) => {
                if self.started.is_empty() {
                    return Ok(());
                }
                let spec = self.started[k % self.started.len()].clone();
                self.model.running.remove(&spec.key);
                reduce(
                    &mut self.state,
                    Command::TaskFinished(spec.key, spec.generation, TaskOutcome::Cancelled),
                )
            }
            CloseOp::FinishUnknown(n) => reduce(
                &mut self.state,
                Command::TaskFinished(TaskKey::Op(n), 1, TaskOutcome::Cancelled),
            ),
            CloseOp::Refs(n) => {
                self.model.refs = n;
                reduce(&mut self.state, Command::ShellRefsChanged(n))
            }
            CloseOp::Close => reduce(&mut self.state, Command::CloseRequested),
            CloseOp::ExitConfirmDue => reduce(
                &mut self.state,
                Command::CloseCheckDue(CloseCheck::ExitConfirm),
            ),
            CloseOp::RefWarnDue => {
                reduce(&mut self.state, Command::CloseCheckDue(CloseCheck::RefWarn))
            }
        };
        // 작업 수 · 셸 참조 = 모델 (음수 없음, 모르는 key · 두 번째 결과는 변화 없음).
        prop_assert_eq!(&self.state.ops.winder, &self.model.running);
        prop_assert_eq!(self.state.ops.shell_refs, self.model.refs);

        // 종료 효과: 닫기 요청 때 바로 (모두 0) · 닫는 중 종료 확인 때 모두 0 일 때만, 전체 1회.
        let exits = effects.iter().filter(|e| is_exit(e)).count();
        let live = !self.model.exited;
        let expected_exit = match op {
            CloseOp::Close => live && !self.model.closing && self.model.idle(),
            CloseOp::ExitConfirmDue => live && self.model.closing && self.model.idle(),
            _ => false,
        };
        prop_assert_eq!(exits, usize::from(expected_exit), "{:?} {:?}", op, effects);
        if expected_exit {
            self.model.exited = true;
            self.exits += 1;
            if matches!(op, CloseOp::ExitConfirmDue) {
                prop_assert_eq!(&effects[..], [Effect::FlushClipboard, Effect::ExitWhenIdle]);
            }
        }
        prop_assert!(self.exits <= 1);

        // 창 숨김 = 조작 · 참조가 남은 상태의 첫 닫기 요청.
        let hides = effects.iter().filter(|e| **e == Effect::HideWindow).count();
        let expected_hide =
            matches!(op, CloseOp::Close) && live && !self.model.closing && !self.model.idle();
        prop_assert_eq!(hides, usize::from(expected_hide));
        if expected_hide {
            self.model.closing = true;
        }
        prop_assert_eq!(self.state.close == CloseState::Closing, self.model.closing);

        // 닫는 중 (종료 전) 모두 0 이 된 순간 = 500ms 확인 예약, 셸 참조만 남게 된 순간 = 30분 Warn 예약 (Warn 전).
        let closing_live = self.model.closing && !self.model.exited;
        let entered = |was: bool, now: bool| closing_live && now && (!was || expected_hide);
        let confirm = Effect::ScheduleCloseCheck(CloseCheck::ExitConfirm, EXIT_IDLE_CONFIRM);
        let warn = Effect::ScheduleCloseCheck(CloseCheck::RefWarn, SHELL_REF_WARN_AFTER);
        prop_assert_eq!(
            effects.contains(&confirm),
            entered(before_idle, self.model.idle()),
            "{:?} {:?}",
            op,
            effects
        );
        prop_assert_eq!(
            effects.contains(&warn),
            entered(before_refs_only, self.model.refs_only()) && !self.model.warned,
            "{:?} {:?}",
            op,
            effects
        );

        // Warn 판정: 닫는 중 Warn 시각에 셸 참조만 남았을 때 1회 (끈적임).
        if matches!(op, CloseOp::RefWarnDue) && closing_live && self.model.refs_only() {
            self.model.warned = true;
        }
        prop_assert_eq!(self.state.shell_ref_warned(), self.model.warned);

        // 그 밖 효과 없음 (선택 · 작업 제출 외).
        for effect in &effects {
            prop_assert!(
                matches!(
                    effect,
                    Effect::SubmitTask(_)
                        | Effect::HideWindow
                        | Effect::ScheduleCloseCheck(..)
                        | Effect::FlushClipboard
                        | Effect::ExitWhenIdle
                        | Effect::Exit(_)
                ),
                "{:?}",
                effect
            );
        }
        Ok(())
    }

    /// 남은 조작 · 참조를 모두 끝내고 종료 확인 시각을 보냄: 닫기 요청이 있었으면 종료 효과가 정확히 1회.
    fn drain(&mut self) -> Result<(), TestCaseError> {
        for k in 0..self.started.len() {
            self.apply(CloseOp::Finish(k))?;
        }
        self.apply(CloseOp::Refs(0))?;
        self.apply(CloseOp::ExitConfirmDue)?;
        let close_requested = self.model.closing || self.model.exited;
        prop_assert_eq!(self.exits, usize::from(close_requested));
        Ok(())
    }
}

// ---------- P-05 ----------

/// P-05 시험 실행기.
struct SelectRun {
    state: WindowState,
    /// 기본 보기가 보여 주는 (마지막으로 도착한) 위치 번호. 처음 = 내 PC (`None`).
    at: Option<u8>,
    /// 진행 중인 Winder 요청 이동의 대상 (시작 이벤트까지 받음).
    navigating: Option<u8>,
    /// 제출한 조작 (key 세대 · 대상 위치 · 새 폴더 여부 · 끝남).
    ops: Vec<(TaskSpec, u8, bool, bool)>,
}

impl SelectRun {
    fn new() -> Self {
        Self {
            state: new_state(),
            at: None,
            navigating: None,
            ops: Vec::new(),
        }
    }

    fn arrive(&mut self, n: u8) -> Vec<Effect> {
        self.at = Some(n);
        self.navigating = None;
        let effects = reduce(&mut self.state, Command::LocationChanged(P0, place(n)));
        // 위치 표시 결과 = 보통 폴더 (새 폴더 · 붙여넣기 가능).
        if let Some(Effect::SubmitTask(spec)) = effects
            .iter()
            .find(|e| matches!(e, Effect::SubmitTask(s) if s.key == TaskKey::Describe(P0)))
        {
            let caps = FolderCaps {
                file_system: true,
                accepts_paste: true,
            };
            let described = TaskOutcome::Described(
                winder_core::address::Description {
                    crumbs: Vec::new(),
                    edit_text: String::new(),
                },
                caps,
            );
            reduce(
                &mut self.state,
                Command::TaskFinished(spec.key, spec.generation, described),
            );
        }
        effects
    }

    fn apply(&mut self, op: SelectOp) -> Result<(), TestCaseError> {
        let effects = match op {
            SelectOp::Submit(n, new_folder) => {
                let kind = if new_folder {
                    FileOpKind::NewFolder
                } else {
                    FileOpKind::Copy
                };
                let items = if new_folder {
                    Vec::new()
                } else {
                    vec![child(9, 0)]
                };
                let request = FileOpRequest {
                    kind,
                    items,
                    target: Some(place(n)),
                    origin: OpOrigin {
                        pane: P0,
                        surface: Surface::DefaultView,
                    },
                };
                let effects = reduce(&mut self.state, Command::FileOpRequested(request));
                let specs = op_specs(&effects);
                prop_assert_eq!(specs.len(), 1);
                self.ops.push((specs[0].clone(), n, new_folder, false));
                effects
            }
            SelectOp::Request(n) => {
                let effects = reduce(&mut self.state, Command::NavigateRequested(P0, place(n)));
                let navigates = effects.iter().any(|e| matches!(e, Effect::Navigate(..)));
                if navigates {
                    reduce(&mut self.state, Command::NavigationPending(P0));
                    self.navigating = Some(n);
                }
                effects
            }
            SelectOp::ArriveRequested => match self.navigating {
                Some(n) => self.arrive(n),
                None => Vec::new(),
            },
            SelectOp::ViewArrive(n) => {
                reduce(&mut self.state, Command::NavigationPending(P0));
                self.arrive(n)
            }
            SelectOp::Finish(k, count) => {
                if self.ops.is_empty() {
                    return Ok(());
                }
                let index = k % self.ops.len();
                let (spec, target, new_folder, finished) = self.ops[index].clone();
                self.ops[index].3 = true;
                let created: Vec<ItemId> = (0..count).map(|c| child(target, c)).collect();
                let kind = if new_folder {
                    FileOpKind::NewFolder
                } else {
                    FileOpKind::Copy
                };
                let outcome = TaskOutcome::Completed(CompletedOp::Done {
                    kind,
                    created: created.clone(),
                    aborted: false,
                });
                let effects = reduce(
                    &mut self.state,
                    Command::TaskFinished(spec.key, spec.generation, outcome),
                );
                // 선택 = 처음 끝날 때 · 대상 폴더를 보고 있고 이동 중이 아님 · 결과 항목 있음.
                let shows_target = self.at == Some(target) && self.navigating.is_none();
                let expect_select = !finished && shows_target && !created.is_empty();
                let selected: Vec<&Vec<ItemId>> = effects
                    .iter()
                    .filter_map(|e| match e {
                        Effect::SelectItems(pane, items) => {
                            assert_eq!(*pane, P0);
                            Some(items)
                        }
                        _ => None,
                    })
                    .collect();
                if expect_select {
                    prop_assert_eq!(selected, [&created]);
                    let renames = effects
                        .iter()
                        .filter(|e| matches!(e, Effect::BeginRename(..)))
                        .count();
                    prop_assert_eq!(renames, usize::from(new_folder));
                } else {
                    prop_assert!(selected.is_empty(), "{:?} {:?}", op, effects);
                }
                return Ok(());
            }
        };
        // 완료가 아닌 명령은 조작 결과 선택을 내지 않음.
        prop_assert!(
            !effects.iter().any(|e| matches!(e, Effect::SelectItems(..))),
            "{:?} {:?}",
            op,
            effects
        );
        Ok(())
    }
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/ops_prop.txt"))]

    /// P-03: 작업 수는 모델과 같고 (음수 없음), 조작이 있거나 셸 참조 > 0 이면 종료 효과 없음, 닫기 요청이 없으면
    /// 종료 효과 없음, 종료 효과는 닫는 중 모두 0 인 확인 시각 (또는 모두 0 일 때의 닫기 요청) 에 정확히 1회.
    #[test]
    fn closing_waits_for_ops_and_references_and_exits_once(
        ops in prop::collection::vec(common::close_op(), 0..40),
    ) {
        let mut run = CloseRun::new();
        for op in ops {
            run.apply(op)?;
        }
        run.drain()?;
    }

    /// P-05: `SelectItems` 는 완료 시점에 pane 위치 == 조작 대상 폴더 (이동 중 아님) 일 때만, 항목 ⊆ 결과 항목
    /// (여기서는 = 결과 항목 전체), 새 폴더는 이름 편집 1회 추가.
    #[test]
    fn results_are_selected_only_in_the_target_folder(
        ops in prop::collection::vec(common::select_op(PLACES), 0..40),
    ) {
        let mut run = SelectRun::new();
        for op in ops {
            run.apply(op)?;
        }
    }
}
