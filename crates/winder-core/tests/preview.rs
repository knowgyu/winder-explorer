//! 미리보기 · 세부 정보 · 오른쪽 패널 예시 테스트 (U4 계획 Step C4). 대상: AC-15-1 · AC-15-2 · AC-28-1 · AC-29-1,
//! BR-C-33 ~ 41, LC-40 · 44.
//!
//! `preview_slot` = 패널 3 × 활성 pane 보기 (기본 보기 · 칼럼뷰 · 검색 결과 중 칼럼뷰 모드) × 선택 종류 전수
//! (business-logic-model 13절: PBT 대신 예시 전수), `preview_watch` 시간표, `preview_target`, 머묾 · 로딩 · 결과 ·
//! 시간 감시 · 끔 · 자리 이동 흐름.

mod common;

use std::time::{Duration, Instant};

use common::{ColumnRig, FakeShell, RIG_PANE, place};
use winder_core::column::{
    ColumnModel, ColumnSelection, PreviewTarget, SelectMode, preview_target,
};
use winder_core::preview::{
    DetailsResult, DetailsTarget, PREVIEW_ABANDON_LIMIT, PREVIEW_CANCEL_GRACE, PREVIEW_TIMEOUT,
    PreviewInfo, PreviewOutcome, PreviewPhase, PreviewSlot, PreviewWatch, SidePanel, WatchStep,
    preview_slot, preview_watch,
};
use winder_core::search::{SearchSource, SearchSpec, SearchState};
use winder_core::state::{Command, DEFAULT_DPI, Effect, WindowState};
use winder_core::task::{ItemId, ItemKind, Location, Priority, TaskKey, TaskKind, TaskOutcome};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;

const SLOT: PreviewSlot = PreviewSlot::ColumnPreview(RIG_PANE);

struct Files {
    root: ItemId,
    folder: ItemId,
    a: ItemId,
    b: ItemId,
    zip: ItemId,
}

fn rig() -> (ColumnRig, Files) {
    let mut shell = FakeShell::default();
    let top = shell.add(&ItemId::desktop(), &[0xA0], "PC", ItemKind::Folder);
    let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
    let folder = shell.add(&root, &[1], "Docs", ItemKind::Folder);
    let a = shell.add(&root, &[2], "a.pdf", ItemKind::File);
    let b = shell.add(&root, &[3], "bb.png", ItemKind::File);
    let zip = shell.add(&root, &[4], "c.zip", ItemKind::Zip);
    let mut rig = ColumnRig::new(shell, place(&root, "C:"));
    rig.settle();
    (
        rig,
        Files {
            root,
            folder,
            a,
            b,
            zip,
        },
    )
}

fn info_requests(fx: &[Effect]) -> Vec<(TaskKey, TaskKind, Priority)> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) if matches!(spec.kind, TaskKind::LoadPreviewInfo { .. }) => {
                Some((spec.key, spec.kind.clone(), spec.priority))
            }
            _ => None,
        })
        .collect()
}

fn info_kind(item: &ItemId, px: u32) -> TaskKind {
    TaskKind::LoadPreviewInfo {
        item: item.clone(),
        thumbnail_px: px,
    }
}

/// BR-C-40: 처리기 자리 = 미리보기 창 켜짐 → 오른쪽 패널, 아니면 활성 pane 이 칼럼뷰 (열 모델 있음) → 그 pane
/// 미리보기 열, 그 밖 (기본 보기 · 검색 결과 중 칼럼뷰 모드) → 없음. 선택 종류와 무관. BR-C-33: 미리보기 대상 =
/// 마지막 열 선택 (파일 · zip 1개 = File, 폴더 1개 · 없음 = None, 여럿 = Many).
#[test]
fn the_slot_and_target_tables_are_exhaustive() {
    let (rig, f) = rig();
    let selections: [(&str, Vec<ItemId>); 5] = [
        ("none", vec![]),
        ("file", vec![f.a.clone()]),
        ("zip", vec![f.zip.clone()]),
        ("folder", vec![f.folder.clone()]),
        ("many", vec![f.a.clone(), f.folder.clone(), f.b.clone()]),
    ];
    let column_model = |items: &[ItemId]| {
        let mut model = rig.model().clone();
        model.columns[0].selection = ColumnSelection {
            items: items.to_vec(),
            anchor: None,
            focus: None,
        };
        model
    };
    for panel in [SidePanel::None, SidePanel::Preview, SidePanel::Details] {
        for view in ["default", "column", "column-search"] {
            for (kind, items) in &selections {
                let mut state =
                    WindowState::new(place(&f.root, "C:"), ThemeInfo::default(), DEFAULT_DPI);
                state.side_panel = panel;
                let p = &mut state.panes[0];
                match view {
                    "default" => {}
                    "column" => {
                        p.view.mode = ViewMode::Column;
                        p.column = Some(column_model(items));
                    }
                    _ => {
                        p.view.mode = ViewMode::Column;
                        p.search = SearchState::Showing {
                            spec: SearchSpec {
                                query: "x".to_owned(),
                                scope: place(&f.root, "C:"),
                            },
                            return_to: place(&f.root, "C:"),
                            location: Location::ThisPc,
                            source: SearchSource::Indexed,
                        };
                    }
                }
                let expected = match (panel, view) {
                    (SidePanel::Preview, _) => PreviewSlot::SidePanel,
                    (_, "column") => SLOT,
                    _ => PreviewSlot::Nowhere,
                };
                assert_eq!(preview_slot(&state), expected, "{panel:?} {view} {kind}");
                state.preview_disabled = true;
                assert_eq!(
                    preview_slot(&state),
                    expected,
                    "disabled {panel:?} {view} {kind}"
                );
            }
        }
    }
    let expected = [
        PreviewTarget::None,
        PreviewTarget::File(f.a.clone()),
        PreviewTarget::File(f.zip.clone()),
        PreviewTarget::None,
        PreviewTarget::Many {
            count: 3,
            file_bytes: Some(("a.pdf".len() + "bb.png".len()) as u64 * 10),
        },
    ];
    for ((kind, items), target) in selections.iter().zip(expected) {
        assert_eq!(preview_target(&column_model(items)), target, "{kind}");
    }
    // 크기를 모르는 파일이 있으면 합계 없음, 열에 아직 없는 항목 1개 = 대상 없음.
    let mut model = column_model(&[f.a.clone(), f.b.clone()]);
    model.columns[0]
        .items
        .iter_mut()
        .for_each(|i| i.size = None);
    assert_eq!(
        preview_target(&model),
        PreviewTarget::Many {
            count: 2,
            file_bytes: None
        }
    );
    let unknown = column_model(&[ItemId::new(vec![9])]);
    assert_eq!(preview_target(&unknown), PreviewTarget::None);
    assert_eq!(
        preview_target(&ColumnModel::new(Location::ThisPc)),
        PreviewTarget::None
    );
}

/// LC-40: 5 s = 취소 요청, 취소 뒤 1 s 더 (로딩 시작 + 6 s) = 버림, 이번 버림으로 버린 수 > 2 = 끔. 경계 시각은
/// 지난 것으로 본다.
#[test]
fn the_watchdog_timetable() {
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let watch = |cancel_sent, abandoned| PreviewWatch {
        started_at: t0,
        cancel_sent,
        abandoned,
    };
    assert_eq!(PREVIEW_TIMEOUT, Duration::from_secs(5));
    assert_eq!(PREVIEW_CANCEL_GRACE, Duration::from_secs(1));
    assert_eq!(PREVIEW_ABANDON_LIMIT, 2);
    for (ms, step) in [
        (0, WatchStep::Wait),
        (4999, WatchStep::Wait),
        (5000, WatchStep::CancelCall),
        (9000, WatchStep::CancelCall),
    ] {
        assert_eq!(preview_watch(&watch(false, 0), at(ms)), step, "{ms}");
    }
    for (ms, abandoned, step) in [
        (5000, 0, WatchStep::Wait),
        (5999, 2, WatchStep::Wait),
        (6000, 0, WatchStep::Abandon),
        (6000, 1, WatchStep::Abandon),
        (6000, 2, WatchStep::Disable),
        (60_000, 5, WatchStep::Disable),
    ] {
        assert_eq!(
            preview_watch(&watch(true, abandoned), at(ms)),
            step,
            "{ms} {abandoned}"
        );
    }
    // 시계가 거꾸로 가도 (시작 전 시각) 기다림.
    let late = PreviewWatch {
        started_at: at(1000),
        cancel_sent: false,
        abandoned: 0,
    };
    assert_eq!(preview_watch(&late, t0), WatchStep::Wait);
}

/// AC-15-1 · BR-C-34 · 35: 파일 선택 = 정보 작업 (Low, 썸네일 = 미리보기 열 폭 x 배율) + 150 ms 머묾 → 처리기
/// 로딩 → 결과. 대상이 바뀌면 이전 처리기 해제 + 정보 작업 대체, 늦은 머묾 · 결과 · 정보는 버림.
#[test]
fn a_selected_file_settles_loads_and_reports() {
    let (mut rig, f) = rig();
    let fx = rig.click(0, &f.a);
    assert_eq!(
        info_requests(&fx),
        [(
            TaskKey::PreviewInfo(RIG_PANE),
            info_kind(&f.a, 320),
            Priority::Low
        )]
    );
    assert!(fx.contains(&Effect::SchedulePreview(SLOT, f.a.clone())));
    assert_eq!(rig.state.preview.phase, PreviewPhase::Settling(f.a.clone()));
    let info_spec = rig.submitted.last().cloned().unwrap();
    assert!(
        rig.run(Command::PreviewSettled(SLOT, f.b.clone()))
            .is_empty()
    );
    assert!(
        rig.run(Command::PreviewSettled(PreviewSlot::SidePanel, f.a.clone()))
            .is_empty()
    );
    let fx = rig.run(Command::PreviewSettled(SLOT, f.a.clone()));
    assert_eq!(fx, [Effect::LoadPreview(SLOT, f.a.clone())]);
    assert_eq!(rig.state.preview.phase, PreviewPhase::Loading(f.a.clone()));
    rig.run(Command::PreviewReported(
        SLOT,
        f.a.clone(),
        PreviewOutcome::Shown,
    ));
    assert_eq!(rig.state.preview.phase, PreviewPhase::Shown(f.a.clone()));
    // 다른 파일 = 이전 해제 + 대체.
    let fx = rig.click(0, &f.b);
    assert!(fx.contains(&Effect::UnloadPreview(SLOT)));
    assert_eq!(
        info_requests(&fx),
        [(
            TaskKey::PreviewInfo(RIG_PANE),
            info_kind(&f.b, 320),
            Priority::Low
        )]
    );
    assert!(fx.contains(&Effect::SchedulePreview(SLOT, f.b.clone())));
    // 늦은 결과 · 정보는 버림.
    rig.run(Command::PreviewReported(
        SLOT,
        f.a.clone(),
        PreviewOutcome::NoHandler,
    ));
    assert_eq!(rig.state.preview.phase, PreviewPhase::Settling(f.b.clone()));
    let info = |item: &ItemId| PreviewInfo {
        item: item.clone(),
        name: String::new(),
        size: Some(1),
        size_text: None,
        type_text: None,
        modified: None,
        modified_text: None,
        thumbnail: None,
    };
    rig.run(Command::TaskFinished(
        info_spec.key,
        info_spec.generation,
        TaskOutcome::PreviewInfo(Box::new(info(&f.a))),
    ));
    assert_eq!(rig.state.preview.info, None);
    let spec = rig.submitted.last().cloned().unwrap();
    rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::PreviewInfo(Box::new(info(&f.b))),
    ));
    assert_eq!(rig.state.preview.info, Some(info(&f.b)));
    // 이슈 #9: 버린 결과는 세지 않고, 받은 정보마다 번호가 오른다.
    assert_eq!(rig.state.preview.info_serial, 1);
    // AC-15-2: 처리기 없음 · 실패.
    rig.run(Command::PreviewSettled(SLOT, f.b.clone()));
    rig.run(Command::PreviewReported(
        SLOT,
        f.b.clone(),
        PreviewOutcome::NoHandler,
    ));
    assert_eq!(
        rig.state.preview.phase,
        PreviewPhase::NoHandler(f.b.clone())
    );
    // 여러 항목 = 처리기 해제, 정보 비움 (정보 작업은 이미 끝나 취소할 것 없음).
    let fx = rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: f.a.clone(),
        mode: SelectMode::Toggle,
    });
    assert!(fx.contains(&Effect::UnloadPreview(SLOT)));
    assert!(info_requests(&fx).is_empty());
    assert_eq!(rig.state.preview.phase, PreviewPhase::Idle);
    assert_eq!(rig.state.preview.info, None);
    // 폴더 1개 = 대상 없음 (다음 열이 열림).
    rig.click(0, &f.folder);
    assert_eq!(rig.state.preview.phase, PreviewPhase::Idle);
}

/// AC-15-3 · BR-C-36 · LC-40: 로딩 중 첫 타이머 = 시작 시각, 5 s = 처리기 호출 취소 + 실패 표시, 6 s = 스레드 버림,
/// 버린 수 > 2 = 창 처리기 미리보기 끔 (이후 머묾 · 로딩 없음, 정보 작업은 계속).
#[test]
fn hung_handlers_are_cancelled_abandoned_and_finally_disabled() {
    let (mut rig, f) = rig();
    let t0 = Instant::now();
    let hang = |rig: &mut ColumnRig, item: &ItemId, base: Duration| {
        rig.click(0, item);
        rig.run(Command::PreviewSettled(SLOT, item.clone()));
        let tick = |ms: u64| {
            Command::PreviewTimer(SLOT, item.clone(), t0 + base + Duration::from_millis(ms))
        };
        assert!(rig.run(tick(0)).is_empty());
        assert!(rig.run(tick(4000)).is_empty());
        assert_eq!(rig.run(tick(5000)), [Effect::CancelPreviewCall]);
        // D-U4-03: 취소와 함께 시간 초과 실패 표시 (5 s), 버림 판정은 6 s.
        assert!(matches!(
            &rig.state.preview.phase,
            PreviewPhase::Failed(x, _) if x == item
        ));
        assert!(rig.run(tick(5500)).is_empty());
        let fx = rig.run(tick(6000));
        assert_eq!(fx, [Effect::AbandonPreviewThread]);
        assert!(matches!(
            &rig.state.preview.phase,
            PreviewPhase::Failed(x, _) if x == item
        ));
        assert!(rig.state.preview.watch.is_none());
    };
    hang(&mut rig, &f.a, Duration::ZERO);
    assert!(!rig.state.preview_disabled);
    hang(&mut rig, &f.b, Duration::from_secs(10));
    assert!(!rig.state.preview_disabled);
    hang(&mut rig, &f.zip, Duration::from_secs(20));
    assert!(rig.state.preview_disabled);
    let fx = rig.click(0, &f.a);
    assert!(!fx.iter().any(|e| matches!(e, Effect::SchedulePreview(..))));
    assert_eq!(info_requests(&fx).len(), 1);
    assert!(
        rig.run(Command::PreviewSettled(SLOT, f.a.clone()))
            .is_empty()
    );
}

/// LC-40: 화면 계층이 끄는 경우 (`PreviewDisabled`) = 진행 중 처리기 해제.
#[test]
fn disabling_previews_unloads_the_running_handler() {
    let (mut rig, f) = rig();
    rig.click(0, &f.a);
    rig.run(Command::PreviewSettled(SLOT, f.a.clone()));
    let fx = rig.run(Command::PreviewDisabled);
    assert_eq!(fx, [Effect::UnloadPreview(SLOT)]);
    assert!(rig.state.preview_disabled);
    assert_eq!(rig.state.preview.phase, PreviewPhase::Idle);
}

/// AC-28-1 · BR-C-38 ~ 40: Alt+P = 미리보기 창 (처리기 자리가 오른쪽 패널로 이동: 이전 자리 해제 + 새 자리 머묾,
/// 정보 작업은 같은 대상이라 그대로), 다시 = 끔, Alt+Shift+P = 세부 정보 창 (미리보기와 바꿈). 폭 최소 200 DIP.
#[test]
fn the_side_panel_moves_the_handler_slot() {
    let (mut rig, f) = rig();
    rig.click(0, &f.a);
    rig.run(Command::PreviewSettled(SLOT, f.a.clone()));
    let fx = rig.run(Command::ToggleSidePanel(SidePanel::Preview));
    assert_eq!(
        fx,
        [
            Effect::UnloadPreview(SLOT),
            Effect::SchedulePreview(PreviewSlot::SidePanel, f.a.clone()),
        ]
    );
    assert_eq!(rig.state.side_panel, SidePanel::Preview);
    let fx = rig.run(Command::ToggleSidePanel(SidePanel::Details));
    assert_eq!(rig.state.side_panel, SidePanel::Details);
    assert!(fx.contains(&Effect::SchedulePreview(SLOT, f.a.clone())));
    let details: Vec<_> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) if spec.key == TaskKey::Details => Some(spec.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(details.len(), 1);
    assert_eq!(
        details[0].kind,
        TaskKind::LoadDetails(DetailsTarget::Items(vec![f.a.clone()]))
    );
    assert_eq!(details[0].priority, Priority::Low);
    let result = DetailsResult {
        target: DetailsTarget::Items(vec![f.a.clone()]),
        rows: vec![("Name".to_owned(), "a.pdf".to_owned())],
    };
    rig.run(Command::TaskFinished(
        details[0].key,
        details[0].generation,
        TaskOutcome::Details(result.clone()),
    ));
    assert_eq!(rig.state.preview.details, Some(result));
    // AC-29-1: 선택 없음 = 현재 폴더.
    let fx = rig.run(Command::ColumnClear {
        pane: RIG_PANE,
        column: 0,
    });
    assert!(fx.iter().any(|e| matches!(e, Effect::SubmitTask(spec)
        if spec.kind == TaskKind::LoadDetails(DetailsTarget::Folder(place(&f.root, "C:"))))));
    assert_eq!(rig.state.preview.details, None);
    let fx = rig.run(Command::ToggleSidePanel(SidePanel::Details));
    assert_eq!(rig.state.side_panel, SidePanel::None);
    assert_eq!(fx, [Effect::CancelTask(TaskKey::Details)]);
    rig.run(Command::SideWidth(50));
    assert_eq!(rig.state.side_width, 200);
    rig.run(Command::SideWidth(480));
    assert_eq!(rig.state.side_width, 480);
}

/// BR-C-39: 기본 보기 pane = 미리보기 창이 켜졌을 때 기본 보기 선택 1개가 대상 (자리 = 오른쪽 패널, 썸네일 = 패널
/// 폭 x 배율), 그 밖 선택 = 대상 없음. 미리보기 창이 꺼져 있으면 정보 작업도 없음.
#[test]
fn the_default_view_selection_feeds_the_preview_pane() {
    let mut state = WindowState::new(Location::ThisPc, ThemeInfo::default(), 192);
    let a = ItemId::new(vec![1]);
    let b = ItemId::new(vec![2]);
    let fx = winder_core::state::reduce(
        &mut state,
        Command::DefaultViewSelection(RIG_PANE, vec![a.clone()]),
    );
    assert!(fx.is_empty());
    let fx = winder_core::state::reduce(&mut state, Command::ToggleSidePanel(SidePanel::Preview));
    assert_eq!(
        info_requests(&fx),
        [(
            TaskKey::PreviewInfo(RIG_PANE),
            info_kind(&a, 640),
            Priority::Low
        )]
    );
    assert!(fx.contains(&Effect::SchedulePreview(PreviewSlot::SidePanel, a.clone())));
    let fx = winder_core::state::reduce(
        &mut state,
        Command::DefaultViewSelection(RIG_PANE, vec![a, b]),
    );
    assert!(fx.contains(&Effect::UnloadPreview(PreviewSlot::SidePanel)));
    assert!(fx.contains(&Effect::CancelTask(TaskKey::PreviewInfo(RIG_PANE))));
}

/// BR-C-35 · 18: 칼럼뷰를 나가면 처리기 해제 · 정보 작업 취소 (대상 없음).
#[test]
fn leaving_the_column_view_releases_the_preview() {
    let (mut rig, f) = rig();
    rig.click(0, &f.a);
    let fx = rig.run(Command::SetViewMode(RIG_PANE, ViewMode::Details));
    assert!(fx.contains(&Effect::UnloadPreview(SLOT)));
    assert!(fx.contains(&Effect::CancelTask(TaskKey::PreviewInfo(RIG_PANE))));
    assert_eq!(rig.state.preview.phase, PreviewPhase::Idle);
    assert_eq!(preview_slot(&rig.state), PreviewSlot::Nowhere);
}

/// D-U4-03: 시간 초과로 취소한 호출이 1 s 안에 돌아오면 스레드를 버리지 않는다 (버린 수 그대로, 실패 표시 유지).
#[test]
fn a_cancelled_call_that_returns_is_not_abandoned() {
    let (mut rig, f) = rig();
    let t0 = Instant::now();
    rig.click(0, &f.a);
    rig.run(Command::PreviewSettled(SLOT, f.a.clone()));
    let tick = |ms: u64| Command::PreviewTimer(SLOT, f.a.clone(), t0 + Duration::from_millis(ms));
    rig.run(tick(0));
    assert_eq!(rig.run(tick(5000)), [Effect::CancelPreviewCall]);
    rig.run(Command::PreviewReported(
        SLOT,
        f.a.clone(),
        PreviewOutcome::Failed("cancelled".to_owned()),
    ));
    assert!(rig.state.preview.watch.is_none());
    assert!(rig.run(tick(6000)).is_empty());
    assert!(matches!(&rig.state.preview.phase, PreviewPhase::Failed(x, _) if *x == f.a));
}
