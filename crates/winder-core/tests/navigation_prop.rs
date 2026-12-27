//! 이동 상태 속성 기반 테스트 (U2 N9, business-logic-model 17절 P-06 · P-09, BR-N-18 ~ 21 · 45, U1 core
//! 미결 2, PBT-03 상태 기반).
//!
//! 기본 보기는 이동 요청 (`Navigate` 효과) 을 받으면 곧바로 시작 이벤트 (`NavigationPending`) 를 보낸다고
//! 본다. 그 뒤에 오는 시작 이벤트 · 요청하지 않은 위치의 도착 = 기본 보기 안 사용자 이동.

mod common;

use common::IntentOp;
use proptest::prelude::*;
use winder_core::address::ResolvedTarget;
use winder_core::state::{Command, DEFAULT_DPI, Effect, WindowState, reduce};
use winder_core::task::{ItemId, Location, PaneId, TaskKey, TaskOutcome, TaskSpec};
use winder_core::theme::ThemeInfo;
use winder_core::view::{GroupSpec, SortKey, SortSpec, ViewMode, ViewState};

const P0: PaneId = PaneId(0);
const PLACES: u8 = 4;

fn place(n: u8) -> Location {
    let segments = [common::shitem(b"P"), common::shitem(&[n])];
    Location::Item {
        id: ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap(),
        name: format!("p{n}"),
    }
}

fn navigations(effects: &[Effect]) -> Vec<Location> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Navigate(_, location) => Some(location.clone()),
            _ => None,
        })
        .collect()
}

fn pane_submit(effects: &[Effect]) -> Option<TaskSpec> {
    effects.iter().find_map(|e| match e {
        Effect::SubmitTask(spec) if spec.key == TaskKey::Pane(P0) => Some(spec.clone()),
        _ => None,
    })
}

/// 마지막 사용자 의도.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Intent {
    /// 주소 제출 (해석 작업 세대).
    Address(u64),
    /// 트리 · breadcrumb 등으로 고른 위치.
    Place(u8),
    /// 기본 보기 안 이동.
    InView,
}

/// P-06 시험 실행기: 명령을 보내고 내보낸 `Navigate` 를 검사한다.
struct Run {
    state: WindowState,
    intent: Option<Intent>,
    /// 기본 보기가 진행 중인 Winder 요청 이동의 대상.
    pending: Option<Location>,
    /// 제출한 해석 작업 (오래된 것부터) 과 결과를 이미 보냈는지.
    specs: Vec<(TaskSpec, bool)>,
}

impl Run {
    fn new() -> Self {
        Self {
            state: WindowState::new(place(0), ThemeInfo::default(), DEFAULT_DPI),
            intent: None,
            pending: None,
            specs: Vec::new(),
        }
    }

    /// 요청 이동을 기본 보기가 시작한다 (곧바로 시작 이벤트).
    fn start(&mut self, effects: &[Effect]) -> Result<(), TestCaseError> {
        let navs = navigations(effects);
        prop_assert!(navs.len() <= 1, "{:?}", effects);
        if let Some(target) = navs.into_iter().next() {
            self.pending = Some(target);
            let started = reduce(&mut self.state, Command::NavigationPending(P0));
            prop_assert!(navigations(&started).is_empty());
        }
        Ok(())
    }

    fn step(&mut self, op: IntentOp) -> Result<(), TestCaseError> {
        match op {
            IntentOp::Address(n) => {
                let text = format!(r"D:\주소{n}");
                let effects = reduce(&mut self.state, Command::AddressSubmitted(P0, text));
                prop_assert!(navigations(&effects).is_empty());
                let spec = pane_submit(&effects).expect("address task");
                self.intent = Some(Intent::Address(spec.generation));
                self.specs.push((spec, false));
            }
            IntentOp::Request(n) => {
                let effects = reduce(&mut self.state, Command::NavigateRequested(P0, place(n)));
                for target in navigations(&effects) {
                    prop_assert_eq!(&target, &place(n));
                }
                self.intent = Some(Intent::Place(n));
                self.start(&effects)?;
            }
            IntentOp::ViewPending => {
                let effects = reduce(&mut self.state, Command::NavigationPending(P0));
                prop_assert!(navigations(&effects).is_empty());
                self.intent = Some(Intent::InView);
            }
            IntentOp::ViewArrive(n) => {
                let arrived = place(n);
                let requested = self
                    .pending
                    .take()
                    .is_some_and(|target| target.same_place(&arrived));
                let effects = reduce(&mut self.state, Command::LocationChanged(P0, arrived));
                prop_assert!(navigations(&effects).is_empty());
                if !requested {
                    self.intent = Some(Intent::InView);
                }
            }
            IntentOp::ArriveRequested => {
                if let Some(target) = self.pending.take() {
                    let effects = reduce(&mut self.state, Command::LocationChanged(P0, target));
                    prop_assert!(navigations(&effects).is_empty());
                }
            }
            IntentOp::FinishLatest(n) => {
                let Some((spec, done)) = self.specs.last().cloned() else {
                    return Ok(());
                };
                let pane = &self.state.panes[0];
                let already_there = pane.already_at(&place(n));
                let outcome = TaskOutcome::Resolved(ResolvedTarget::Folder(place(n)));
                let effects = reduce(
                    &mut self.state,
                    Command::TaskFinished(spec.key, spec.generation, outcome),
                );
                let navs = navigations(&effects);
                if !navs.is_empty() {
                    // 해석 결과의 이동 = 그 해석이 마지막 의도일 때만, 대상 = 해석 결과.
                    prop_assert_eq!(&self.intent, &Some(Intent::Address(spec.generation)));
                    prop_assert_eq!(&navs, &[place(n)]);
                }
                let latest_intent = self.intent == Some(Intent::Address(spec.generation));
                if latest_intent && !done && !already_there {
                    prop_assert_eq!(&navs, &[place(n)], "마지막 의도는 이동해야 함");
                }
                if let Some(last) = self.specs.last_mut() {
                    last.1 = true;
                }
                self.start(&effects)?;
            }
            IntentOp::FinishStale(k, n) => {
                let index = self.specs.len().checked_sub(1 + usize::from(k));
                if let Some((spec, _)) = index.and_then(|i| self.specs.get(i)).cloned() {
                    let outcome = TaskOutcome::Resolved(ResolvedTarget::Folder(place(n)));
                    let effects = reduce(
                        &mut self.state,
                        Command::TaskFinished(spec.key, spec.generation, outcome),
                    );
                    prop_assert!(effects.is_empty(), "늦은 결과: {:?}", effects);
                }
            }
        }
        Ok(())
    }
}

/// 보기 상태 명령 (P-09).
#[derive(Debug, Clone)]
enum ViewOp {
    Mode(ViewMode),
    Sort(SortSpec),
    Group(Option<GroupSpec>),
    ReadBack(ViewState),
    Arrive(u8),
    Refresh,
}

fn view_mode() -> BoxedStrategy<ViewMode> {
    prop_oneof![
        3 => (1u8..=8).prop_map(|n| ViewMode::standard(n).unwrap()),
        1 => (1u16..=512).prop_map(|size_px| ViewMode::Icons { size_px }),
    ]
    .boxed()
}

fn sort_key() -> BoxedStrategy<SortKey> {
    prop_oneof![
        4 => proptest::sample::select(SortKey::MENU.to_vec()).prop_map(SortKey::new),
        1 => Just(SortKey::new("System.Author")),
    ]
    .boxed()
}

fn view_state() -> BoxedStrategy<ViewState> {
    (
        view_mode(),
        sort_key(),
        any::<bool>(),
        prop::option::of((sort_key(), any::<bool>())),
    )
        .prop_map(|(mode, key, descending, group)| ViewState {
            mode,
            sort: SortSpec { key, descending },
            group: group.map(|(key, descending)| GroupSpec { key, descending }),
        })
        .boxed()
}

fn view_op() -> BoxedStrategy<ViewOp> {
    prop_oneof![
        3 => view_mode().prop_map(ViewOp::Mode),
        2 => (sort_key(), any::<bool>()).prop_map(|(key, descending)| ViewOp::Sort(SortSpec { key, descending })),
        2 => prop::option::of((sort_key(), any::<bool>()))
            .prop_map(|g| ViewOp::Group(g.map(|(key, descending)| GroupSpec { key, descending }))),
        2 => view_state().prop_map(ViewOp::ReadBack),
        3 => (0u8..PLACES).prop_map(ViewOp::Arrive),
        1 => Just(ViewOp::Refresh),
    ]
    .boxed()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/navigation_prop.txt"))]

    /// P-06 (BR-N-45, U1 미결 2): 임의 순서의 주소 제출 · 기본 보기 안 이동 (시작 · 도착) · 트리 이동 · 해석
    /// 결과 (늦은 세대 포함) 에서, 사용자 이동이 시작된 뒤 도착한 해석 결과는 `Navigate` 를 내지 않고, 내보낸
    /// `Navigate` 는 항상 마지막 사용자 의도의 대상이다.
    #[test]
    fn navigation_always_follows_the_latest_intent(
        ops in prop::collection::vec(common::intent_op(PLACES), 0..60),
    ) {
        let mut run = Run::new();
        for op in ops {
            run.step(op)?;
        }
    }

    /// P-09 (BR-N-18 · 20 · 21): 임의 순서의 보기 모드 · 정렬 · 그룹 · 되읽기 · 도착에서 pane 보기 상태 = 마지막
    /// 사용자 설정 (도착 · 새로 고침이 바꾸지 않음), 설정 명령은 그 값을 지금 보기에 적용.
    #[test]
    fn the_pane_view_is_the_last_user_setting(
        ops in prop::collection::vec(view_op(), 0..40),
    ) {
        let mut state = WindowState::new(place(0), ThemeInfo::default(), DEFAULT_DPI);
        let mut model = ViewState::default();
        for op in ops {
            let effects = match op.clone() {
                ViewOp::Mode(mode) => {
                    model.mode = mode;
                    reduce(&mut state, Command::SetViewMode(P0, mode))
                }
                ViewOp::Sort(sort) => {
                    model.sort = sort.clone();
                    reduce(&mut state, Command::SetSort(P0, sort))
                }
                ViewOp::Group(group) => {
                    model.group = group.clone();
                    reduce(&mut state, Command::SetGroup(P0, group))
                }
                ViewOp::ReadBack(view) => {
                    model = view.clone();
                    let effects = reduce(&mut state, Command::ViewReadBack(P0, view));
                    prop_assert!(effects.iter().all(|e| matches!(e, Effect::WriteSettings(_))));
                    effects
                }
                ViewOp::Arrive(n) => {
                    reduce(&mut state, Command::NavigationPending(P0));
                    let effects = reduce(&mut state, Command::LocationChanged(P0, place(n)));
                    prop_assert!(!effects.iter().any(|e| matches!(e, Effect::ApplyView(..))));
                    effects
                }
                ViewOp::Refresh => reduce(&mut state, Command::Refresh(P0)),
            };
            if matches!(op, ViewOp::Mode(_) | ViewOp::Sort(_) | ViewOp::Group(_)) {
                // 정렬은 새 창에서도 쓰게 저장까지 한다.
                let mut shown = effects.clone();
                shown.retain(|e| !matches!(e, Effect::WriteSettings(_)));
                prop_assert_eq!(&shown, &vec![Effect::ApplyView(P0, model.clone())]);
            }
            prop_assert_eq!(&state.panes[0].view, &model, "{:?}", op);
        }
    }
}
