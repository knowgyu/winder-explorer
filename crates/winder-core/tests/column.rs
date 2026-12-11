//! 칼럼뷰 열 모델 · 상태 기계 예시 테스트 (U4 계획 Step C4). 대상: AC-13-1 · AC-13-2 · AC-14-1 ~ 4 · AC-16-4,
//! BR-C-05 · 06 · 12 · 13 · 14 · 15 · 21 · 24 · 28 ~ 30 · 33 · 48 ~ 50 · 53 · 54.
//!
//! 선택 4종 결과, `plan_navigation` 3갈래 · 위로 · 첫 열 ←, 열 닫힘 = 작업 취소, 세대 폐기, 다시 열거 간격,
//! 이름 변경 · 사라짐, zip 열기, 키보드 · 입력 검색 · 기본 동사 · 너비 · 중지 · 필터.

mod common;

use std::time::{Duration, Instant};

use common::{ColumnRig, FakeShell, RIG_PANE, child_of, column_invariants, column_item, place};
use winder_core::column::{
    COLUMN_WIDTH_RANGE, Column, ColumnId, ColumnLoad, ColumnModel, ColumnMove, ColumnNav,
    ColumnRef, DEFAULT_COLUMN_WIDTH, MAX_FOLDER_COLUMNS, PREVIEW_WIDTH_RANGE, PreviewTarget,
    RESCAN_MIN, SelectMode, TypeAhead, next_rescan_at, plan_navigation, preview_target,
    rename_prefix, type_ahead,
};
use winder_core::history::HistoryEntry;
use winder_core::state::{Command, Effect};
use winder_core::task::{ItemId, ItemKind, Location, Priority, TaskKey, TaskKind, TaskOutcome};

/// 시험 나무 (뿌리 = `[A0][A1]` "C:"):
///
/// ```text
/// C:
/// ├─ Docs/          a2.txt, a10.txt, Sub/ (deep.txt)
/// ├─ Pics/          p.png
/// ├─ x.zip          inzip.txt
/// ├─ notes.txt
/// └─ 보고서.txt
/// ```
struct Tree {
    shell: FakeShell,
    top: ItemId,
    root: ItemId,
    docs: ItemId,
    a2: ItemId,
    a10: ItemId,
    sub: ItemId,
    deep: ItemId,
    pics: ItemId,
    zip: ItemId,
    notes: ItemId,
    report: ItemId,
}

fn tree() -> Tree {
    let mut shell = FakeShell::default();
    let top = shell.add(&ItemId::desktop(), &[0xA0], "PC", ItemKind::Folder);
    let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
    let docs = shell.add(&root, &[1], "Docs", ItemKind::Folder);
    let a2 = shell.add(&docs, &[11], "a2.txt", ItemKind::File);
    let a10 = shell.add(&docs, &[12], "a10.txt", ItemKind::File);
    let sub = shell.add(&docs, &[13], "Sub", ItemKind::Folder);
    let deep = shell.add(&sub, &[21], "deep.txt", ItemKind::File);
    let pics = shell.add(&root, &[2], "Pics", ItemKind::Folder);
    shell.add(&pics, &[31], "p.png", ItemKind::File);
    let zip = shell.add(&root, &[3], "x.zip", ItemKind::Zip);
    shell.add(&zip, &[41], "inzip.txt", ItemKind::File);
    let notes = shell.add(&root, &[4], "notes.txt", ItemKind::File);
    let report = shell.add(&root, &[5], "보고서.txt", ItemKind::File);
    Tree {
        shell,
        top,
        root,
        docs,
        a2,
        a10,
        sub,
        deep,
        pics,
        zip,
        notes,
        report,
    }
}

/// 뿌리 열이 열거된 칼럼뷰.
fn rig() -> (ColumnRig, Tree) {
    let t = tree();
    let mut rig = ColumnRig::new(t.shell.clone(), place(&t.root, "C:"));
    rig.settle();
    (rig, t)
}

fn cancelled(fx: &[Effect]) -> Vec<TaskKey> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::CancelTask(key) => Some(*key),
            _ => None,
        })
        .collect()
}

fn submitted(fx: &[Effect]) -> Vec<(TaskKind, Priority)> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) => Some((spec.kind.clone(), spec.priority)),
            _ => None,
        })
        .collect()
}

fn enumerated(fx: &[Effect]) -> Vec<(Option<ItemId>, Priority)> {
    submitted(fx)
        .into_iter()
        .filter_map(|(kind, priority)| match kind {
            TaskKind::EnumerateColumn { folder, .. } => Some((folder.item_id().cloned(), priority)),
            _ => None,
        })
        .collect()
}

fn ids(list: &[&ItemId]) -> Vec<Option<ItemId>> {
    list.iter().map(|id| Some((*id).clone())).collect()
}

fn history_len(rig: &ColumnRig) -> usize {
    rig.state.panes[0].history.back().len()
}

/// AC-13-1 · BR-C-05 · 06 · 19: 폴더 선택 = 오른쪽 열 교체 (새 열 번호 · High 열거), 같은 폴더 다시 클릭 = 변화
/// 없음 (다시 열거 안 함), 첫 열거 결과는 이름 순서 (`logical_cmp`, 폴더 먼저).
#[test]
fn selecting_a_folder_opens_the_next_column() {
    let (mut rig, t) = rig();
    let names: Vec<&str> = rig.model().columns[0]
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["Docs", "Pics", "notes.txt", "x.zip", "보고서.txt"]);
    assert_eq!(rig.model().columns[0].load, ColumnLoad::Ready);
    let fx = rig.click(0, &t.docs);
    assert_eq!(enumerated(&fx), [(Some(t.docs.clone()), Priority::High)]);
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs]));
    assert_eq!(rig.model().columns[1].id, ColumnId(1));
    assert_eq!(
        rig.model().columns[1].load,
        ColumnLoad::Loading { slow: false }
    );
    // 활성 열 = 0 그대로 (폴더를 훑는 동안 현재 폴더 · 기록 불변, BR-C-02).
    assert_eq!(rig.model().active, 0);
    assert_eq!(history_len(&rig), 0);
    let again = rig.click(0, &t.docs);
    assert!(enumerated(&again).is_empty());
    assert!(cancelled(&again).is_empty());
    rig.settle();
    let names: Vec<&str> = rig.model().columns[1]
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["Sub", "a2.txt", "a10.txt"]);
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// AC-13-2 · BR-C-05 · 06: 상위 열에서 다른 선택 = 그 오른쪽 열 모두 닫힘 (닫힌 열 작업 취소) + 교체.
/// 파일 · zip 1개 = 오른쪽 닫고 미리보기 대상, 여러 항목 = 요약, 선택 없음 = 오른쪽 닫음.
#[test]
fn the_four_selection_results_replace_the_columns_to_the_right() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    let sub_column = rig.model().columns[2].id;
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs, &t.sub]));
    // 다른 폴더 = 열 1 교체, 열 2 (진행 중) 작업 취소.
    let fx = rig.click(0, &t.pics);
    assert!(cancelled(&fx).contains(&TaskKey::Column(RIG_PANE, sub_column)));
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.pics]));
    // 파일 1개.
    rig.click(0, &t.notes);
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    assert_eq!(
        preview_target(rig.model()),
        PreviewTarget::File(t.notes.clone())
    );
    // zip 1개 = 파일처럼 (열 없음).
    rig.click(0, &t.zip);
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    assert_eq!(
        preview_target(rig.model()),
        PreviewTarget::File(t.zip.clone())
    );
    // 여러 항목 (Ctrl+클릭) = 오른쪽 닫힘 + 요약 (파일 합계 크기, 폴더 제외).
    rig.click(0, &t.docs);
    rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: t.notes.clone(),
        mode: SelectMode::Toggle,
    });
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    assert_eq!(
        preview_target(rig.model()),
        PreviewTarget::Many {
            count: 2,
            file_bytes: Some("notes.txt".len() as u64 * 10),
        }
    );
    // 선택 없음.
    rig.click(0, &t.docs);
    rig.run(Command::ColumnClear {
        pane: RIG_PANE,
        column: 0,
    });
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    assert_eq!(preview_target(rig.model()), PreviewTarget::None);
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-07: Shift = 기준 항목부터 범위 (표시 순서), Ctrl = 토글, 다른 열 클릭 = 그 열의 새 선택.
#[test]
fn toggle_and_extend_stay_inside_one_column() {
    let (mut rig, t) = rig();
    rig.click(0, &t.pics);
    rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: t.zip.clone(),
        mode: SelectMode::Extend,
    });
    let selection = &rig.model().columns[0].selection;
    assert_eq!(
        selection.items,
        [t.pics.clone(), t.notes.clone(), t.zip.clone()]
    );
    assert_eq!(selection.anchor, Some(t.pics.clone()));
    assert_eq!(selection.focus, Some(t.zip.clone()));
    rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: t.notes.clone(),
        mode: SelectMode::Toggle,
    });
    assert_eq!(
        rig.model().columns[0].selection.items,
        [t.pics.clone(), t.zip.clone()]
    );
    // 선택 = 폴더 1개만 남으면 그 열이 열린다 (BR-C-03 (3)).
    rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: t.zip.clone(),
        mode: SelectMode::Toggle,
    });
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.pics]));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-12 · P-05: `plan_navigation` 3갈래 (열에 있음 = Activate, 뿌리 아래 = Rebuild (공통 앞부분 유지), 뿌리 밖
/// = Reroot). 뿌리가 내 PC (식별자 없음) 면 앞부분을 알 수 없어 Reroot.
#[test]
fn outside_navigation_activates_rebuilds_or_reroots() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    rig.settle();
    let model = rig.model().clone();
    assert_eq!(
        plan_navigation(&model, &place(&t.docs, "")),
        ColumnNav::Activate(1)
    );
    assert_eq!(
        plan_navigation(&model, &place(&t.root, "C:")),
        ColumnNav::Activate(0)
    );
    // 뿌리 아래, 열 [C:, Docs] 공통 → Pics 경로.
    let target = child_of(&t.pics, &[99]);
    assert_eq!(
        plan_navigation(&model, &place(&target, "New")),
        ColumnNav::Rebuild {
            keep: 1,
            path: vec![place(&t.pics, "Pics"), place(&target, "New")],
        }
    );
    // 열 [C:, Docs, Sub] 공통 → Docs 아래 다른 폴더: Docs 까지 유지.
    let other = child_of(&t.docs, &[98]);
    assert_eq!(
        plan_navigation(&model, &place(&other, "Other")),
        ColumnNav::Rebuild {
            keep: 2,
            path: vec![place(&other, "Other")],
        }
    );
    // 뿌리 밖 (상위 · 다른 드라이브 · 내 PC).
    for outside in [
        place(&t.top, "PC"),
        place(&child_of(&t.top, &[0xA2]), "D:"),
        Location::ThisPc,
    ] {
        assert_eq!(
            plan_navigation(&model, &outside),
            ColumnNav::Reroot(outside.clone())
        );
    }
    let this_pc = ColumnModel::new(Location::ThisPc);
    assert_eq!(
        plan_navigation(&this_pc, &place(&t.docs, "Docs")),
        ColumnNav::Reroot(place(&t.docs, "Docs"))
    );
    assert_eq!(
        plan_navigation(&this_pc, &Location::ThisPc),
        ColumnNav::Activate(0)
    );
}

/// BR-C-10 ~ 15: 바깥 이동 = 기본 보기 이동 없이 열 재구성 · 대상 열 먼저 열거 (High, 상위 새 열 = Low) · 바로
/// 도착 (기록 추가 · 위치 표시 · 트리 따라가기). 열에 있는 폴더 = 활성만. 뒤로 = 기록 위치로 같은 판정.
#[test]
fn outside_navigation_rebuilds_columns_and_arrives_at_once() {
    let (mut rig, t) = rig();
    let fx = rig.run(Command::NavigateRequested(RIG_PANE, place(&t.sub, "Sub")));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Navigate(..))));
    assert_eq!(
        enumerated(&fx),
        [
            (Some(t.sub.clone()), Priority::High),
            (Some(t.docs.clone()), Priority::Low),
        ]
    );
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs, &t.sub]));
    assert_eq!(rig.model().active, 2);
    assert!(rig.state.panes[0].location.same_place(&place(&t.sub, "")));
    assert_eq!(rig.state.panes[0].location.display_name(), "Sub");
    assert!(fx.contains(&Effect::SyncTree(Some(place(&t.sub, "Sub")))));
    assert!(
        submitted(&fx)
            .iter()
            .any(|(kind, _)| matches!(kind, TaskKind::Describe(_)))
    );
    assert_eq!(history_len(&rig), 1);
    // 재구성 경로의 선택은 열거 전에도 불변 조건을 지킨다 (BR-C-03).
    assert_eq!(column_invariants(&rig.state), Ok(()));
    rig.settle();
    assert_eq!(rig.model().columns[1].folder.display_name(), "Docs");
    assert_eq!(column_invariants(&rig.state), Ok(()));
    // 열에 있는 폴더로 = 활성만 (열 그대로).
    let fx = rig.run(Command::NavigateRequested(RIG_PANE, place(&t.docs, "")));
    assert!(enumerated(&fx).is_empty());
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs, &t.sub]));
    assert_eq!(rig.model().active, 1);
    assert_eq!(history_len(&rig), 2);
    // 뒤로 = 기록 위치 (Sub) 로 Activate, 기록 목록 이동.
    rig.run(Command::GoBack(RIG_PANE));
    assert_eq!(rig.model().active, 2);
    assert_eq!(history_len(&rig), 1);
    assert_eq!(rig.state.panes[0].history.forward().len(), 1);
    // 뿌리 밖 = 열 1개.
    let d = child_of(&t.top, &[0xA2]);
    rig.run(Command::NavigateRequested(RIG_PANE, place(&d, "D:")));
    assert_eq!(rig.folder_ids(), ids(&[&d]));
    assert!(rig.model().root.same_place(&place(&d, "")));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-13 · AC-14-2: 위로 · ← = 활성 열 > 0 이면 상위 열 활성 (오른쪽 열 유지), 열 0 이면 뿌리의 상위가 새 열 0
/// (이전 뿌리 선택, 기존 열은 오른쪽으로, 진행 중 작업 유지). 바탕 화면 뿌리 = 변화 없음.
#[test]
fn going_up_activates_the_parent_column_then_adds_the_root_parent() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    assert_eq!(rig.model().active, 1);
    let docs_column = rig.model().columns[1].id;
    rig.run(Command::GoUp(RIG_PANE));
    assert_eq!(rig.model().active, 0);
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs]));
    assert_eq!(history_len(&rig), 2);
    // 열 0 에서 ← = 뿌리의 상위. Docs 열 작업 (진행 중) 은 취소되지 않음 (key = 열 번호).
    let fx = rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Left,
        extend: false,
    });
    assert!(!cancelled(&fx).contains(&TaskKey::Column(RIG_PANE, docs_column)));
    assert_eq!(enumerated(&fx), [(Some(t.top.clone()), Priority::High)]);
    assert_eq!(rig.folder_ids(), ids(&[&t.top, &t.root, &t.docs]));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&t.root)
    );
    assert_eq!(rig.model().active, 0);
    assert!(rig.model().root.same_place(&place(&t.top, "")));
    assert!(rig.state.panes[0].location.same_place(&place(&t.top, "")));
    assert_eq!(column_invariants(&rig.state), Ok(()));
    rig.settle();
    assert_eq!(rig.folder_ids(), ids(&[&t.top, &t.root, &t.docs]));
    // 위로 2번 더 = 바탕 화면 뿌리, 그 위는 없음.
    rig.run(Command::GoUp(RIG_PANE));
    assert!(rig.model().root.is_desktop());
    let before = rig.model().clone();
    rig.run(Command::GoUp(RIG_PANE));
    assert_eq!(*rig.model(), before);
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// P-03 · BR-C-06: 열 교체 뒤 도착한 이전 세대 묶음은 어떤 열도 바꾸지 않는다. 같은 열의 새 세대만 반영.
#[test]
fn late_batches_of_a_replaced_column_are_dropped() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    let docs_spec = rig.pending_columns()[0].clone();
    rig.click(0, &t.pics);
    let before = rig.state.clone();
    let fx = rig.deliver(&docs_spec, true);
    assert!(fx.is_empty());
    assert_eq!(rig.state, before);
    // 같은 열 다시 열거 (감시 변경) 뒤 이전 세대 결과도 버림.
    rig.settle();
    rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.pics, ""),
    });
    let old = rig.stale_columns().last().cloned().unwrap();
    assert!(
        matches!(&old.kind, TaskKind::EnumerateColumn { folder, .. } if folder.same_place(&place(&t.pics, "")))
    );
    let before = rig.state.clone();
    rig.deliver(&old, false);
    assert_eq!(rig.state, before);
}

/// AC-16-4 · BR-C-48 · 49: 감시 변경 = 그 열만 Low 다시 열거 (`Ready` 유지, 묶음을 모아 마지막에 교체), 선택 ·
/// 포커스는 `ItemId` 로 유지, 사라진 선택 폴더 = 오른쪽 열 닫힘 + 활성 열이 닫히면 남은 가장 오른쪽 열 활성 (기록
/// 교체, 추가 없음). 다시 열거 최소 간격 = max(500 ms, 직전 열거 x 2).
#[test]
fn watched_changes_rescan_one_column_and_follow_deletions() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    rig.settle();
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    assert_eq!(rig.model().active, 2);
    assert_eq!(
        rig.model().columns[2].selection.items,
        std::slice::from_ref(&t.deep)
    );
    let back = history_len(&rig);
    // 새 파일 추가: 그 열만 Low 다시 열거, 선택 유지.
    let new_file = rig.shell.add(&t.docs, &[19], "a3.txt", ItemKind::File);
    let fx = rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.docs, ""),
    });
    assert_eq!(enumerated(&fx), [(Some(t.docs.clone()), Priority::Low)]);
    assert_eq!(rig.model().columns[1].load, ColumnLoad::Ready);
    assert!(rig.model().columns[1].rescan.pending);
    let spec = rig.pending_columns()[0].clone();
    rig.deliver(&spec, true);
    let docs = &rig.model().columns[1];
    assert!(!docs.rescan.pending);
    let names: Vec<&str> = docs.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["Sub", "a2.txt", "a3.txt", "a10.txt"]);
    assert!(docs.items.iter().any(|i| i.id == new_file));
    assert_eq!(docs.selection.items, std::slice::from_ref(&t.sub));
    // 선택한 폴더 (Sub) 삭제 → 오른쪽 열 닫힘, 활성 = Docs 열, 기록 교체.
    rig.shell.remove(&t.docs, &t.sub);
    rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.docs, ""),
    });
    rig.settle();
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs]));
    assert_eq!(rig.model().active, 1);
    assert!(rig.model().columns[1].selection.items.is_empty());
    // 포커스 = 사라진 항목 다음 항목 (선택 없음, BR-C-43).
    assert_eq!(rig.model().columns[1].selection.focus, Some(t.a2.clone()));
    assert!(rig.state.panes[0].location.same_place(&place(&t.docs, "")));
    assert_eq!(history_len(&rig), back);
    assert_eq!(column_invariants(&rig.state), Ok(()));
    // 다시 열거 간격 (U4 NFR Q6-A).
    let now = Instant::now();
    assert_eq!(next_rescan_at(None, Duration::ZERO, now), now);
    let end = now;
    let later = now + Duration::from_millis(100);
    assert_eq!(
        next_rescan_at(Some(end), Duration::from_millis(10), later),
        end + RESCAN_MIN
    );
    assert_eq!(
        next_rescan_at(Some(end), Duration::from_millis(400), later),
        end + Duration::from_millis(800)
    );
    let much_later = now + Duration::from_secs(5);
    assert_eq!(
        next_rescan_at(Some(end), Duration::from_millis(400), much_later),
        much_later
    );
}

/// BR-C-50 · P-08: 이름 변경 = 앞부분 `from` 을 `to` 로 (열 · 항목 · 선택), 뒷부분 보존, 왕복 = 원래 값. 현재 폴더
/// (또는 상위) 이름 변경 (`LocationRenamed`) = 열 유지 + 기록 교체.
#[test]
fn renames_rewrite_column_ids_and_keep_the_columns() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    rig.settle();
    rig.run(Command::NavigateRequested(RIG_PANE, place(&t.sub, "Sub")));
    let before = rig.model().clone();
    let renamed = child_of(&t.root, &[77]);
    let mut model = before.clone();
    rename_prefix(&mut model, &t.docs, &renamed);
    let new_sub = child_of(&renamed, &[13]);
    assert_eq!(
        model
            .columns
            .iter()
            .map(|c| c.folder.item_id().cloned())
            .collect::<Vec<_>>(),
        ids(&[&t.root, &renamed, &new_sub])
    );
    assert_eq!(
        model.columns[0].selection.items,
        std::slice::from_ref(&renamed)
    );
    assert!(model.columns[0].items.iter().any(|i| i.id == renamed));
    assert!(
        model.columns[2]
            .items
            .iter()
            .all(|i| i.id.starts_with(&new_sub))
    );
    rename_prefix(&mut model, &renamed, &t.docs);
    assert_eq!(model, before);
    // 현재 폴더 상위 이름 변경 → 열 유지, 위치 = 새 위치, 기록 추가 없음.
    let back = history_len(&rig);
    let fx = rig.run(Command::LocationRenamed(RIG_PANE, place(&new_sub, "Sub")));
    assert!(enumerated(&fx).is_empty());
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &renamed, &new_sub]));
    assert!(rig.state.panes[0].location.same_place(&place(&new_sub, "")));
    assert_eq!(history_len(&rig), back);
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-51 · BR-N-48: 현재 폴더가 사라짐 = 안내 + 존재하는 상위 찾기 → 그 위치로 바깥 이동 (열에 있으면 활성).
#[test]
fn a_vanished_location_moves_to_the_nearest_existing_column() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    let fx = rig.run(Command::LocationVanished(RIG_PANE));
    let spec = fx
        .iter()
        .find_map(|e| match e {
            Effect::SubmitTask(spec) if spec.key == TaskKey::Pane(RIG_PANE) => Some(spec.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(rig.state.notices.len(), 1);
    rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::Ancestor(place(&t.root, "C:")),
    ));
    assert_eq!(rig.model().active, 0);
    assert!(rig.state.panes[0].location.same_place(&place(&t.root, "")));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-20 · 28 · 29: zip = 클릭하면 파일 (미리보기), → · Enter 로 열 만들기 (zip 폴더 열거), 열린 zip 은 선택이
/// 그대로면 유지.
#[test]
fn a_zip_opens_as_a_column_only_on_right_or_enter() {
    let (mut rig, t) = rig();
    rig.click(0, &t.zip);
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    let fx = rig.run(Command::ColumnOpen {
        pane: RIG_PANE,
        column: 0,
        item: t.zip.clone(),
    });
    assert_eq!(enumerated(&fx), [(Some(t.zip.clone()), Priority::High)]);
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.zip]));
    assert_eq!(rig.model().active, 1);
    rig.settle();
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Left,
        extend: false,
    });
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.zip]));
    // 다른 키 이동으로 선택이 바뀌면 zip 열 닫힘.
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Up,
        extend: false,
    });
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// AC-14-1 · 2 · BR-C-28: ↑ ↓ = 활성 열 선택 이동 (폴더면 오른쪽 열 교체, 활성 · 기록 불변), Shift = 범위,
/// → = 들어가서 첫 항목 선택, ← = 상위 열 (선택 · 오른쪽 열 유지), 다시 → = 그 열 선택 그대로.
#[test]
fn arrow_keys_move_inside_and_across_columns() {
    let (mut rig, t) = rig();
    let key = |mv, extend| Command::ColumnMove {
        pane: RIG_PANE,
        mv,
        extend,
    };
    rig.run(key(ColumnMove::Down, false));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&t.docs)
    );
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs]));
    rig.run(key(ColumnMove::Down, false));
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.pics]));
    rig.run(key(ColumnMove::Down, true));
    assert_eq!(
        rig.model().columns[0].selection.items,
        [t.pics.clone(), t.notes.clone()]
    );
    rig.run(key(ColumnMove::End, false));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&t.report)
    );
    rig.run(key(ColumnMove::PageUp(3), false));
    assert_eq!(
        rig.model().columns[0].selection.items,
        std::slice::from_ref(&t.pics)
    );
    rig.run(key(ColumnMove::Home, false));
    assert_eq!(history_len(&rig), 0);
    assert_eq!(rig.model().active, 0);
    rig.settle();
    rig.run(key(ColumnMove::Right, false));
    assert_eq!(rig.model().active, 1);
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&t.sub)
    );
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs, &t.sub]));
    assert_eq!(history_len(&rig), 1);
    rig.run(key(ColumnMove::Down, false));
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&t.a2)
    );
    rig.run(key(ColumnMove::Left, false));
    assert_eq!(rig.model().active, 0);
    assert_eq!(rig.folder_ids(), ids(&[&t.root, &t.docs]));
    rig.run(key(ColumnMove::Right, false));
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&t.a2)
    );
    // 파일에서 → = 변화 없음.
    let before = rig.model().clone();
    rig.run(key(ColumnMove::Right, false));
    assert_eq!(*rig.model(), before);
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// AC-14-4 · BR-C-29: Enter · 두 번 클릭 = 파일은 기본 동사 실행 (선택에 들면 선택 전체, 제출마다 고유 `Open(n)`),
/// 폴더 = → 와 같음.
#[test]
fn enter_runs_the_default_verb_for_files() {
    let (mut rig, t) = rig();
    rig.click(0, &t.notes);
    rig.run(Command::ColumnSelect {
        pane: RIG_PANE,
        column: 0,
        item: t.report.clone(),
        mode: SelectMode::Toggle,
    });
    let open = |rig: &mut ColumnRig, item: &ItemId| {
        rig.run(Command::ColumnOpen {
            pane: RIG_PANE,
            column: 0,
            item: item.clone(),
        })
    };
    let fx = open(&mut rig, &t.report);
    let specs: Vec<_> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::SubmitTask(spec) => Some(spec.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].key, TaskKey::Open(1));
    assert_eq!(
        specs[0].kind,
        TaskKind::OpenItems(vec![t.notes.clone(), t.report.clone()])
    );
    let fx = open(&mut rig, &t.zip);
    assert_eq!(enumerated(&fx), [(Some(t.zip.clone()), Priority::High)]);
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Left,
        extend: false,
    });
    let fx = rig.run(Command::ColumnOpen {
        pane: RIG_PANE,
        column: 0,
        item: t.notes.clone(),
    });
    assert!(fx.iter().any(|e| matches!(e, Effect::SubmitTask(spec)
        if spec.key == TaskKey::Open(2) && spec.kind == TaskKind::OpenItems(vec![t.notes.clone()]))));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// AC-14-3 · BR-C-30 · P-07: 입력 검색 = 표시 이름 접두어 (대소문자 무시), 1초 안 = 이어 붙임, 넘으면 새로 시작,
/// 같은 글자 반복 = 순환, 없으면 선택 그대로.
#[test]
fn type_ahead_finds_prefixes_and_cycles_repeated_letters() {
    let (mut rig, t) = rig();
    let start = Instant::now();
    let typed = |rig: &mut ColumnRig, ch: char, ms: u64| {
        rig.run(Command::ColumnTypeAhead {
            pane: RIG_PANE,
            ch,
            now: start + Duration::from_millis(ms),
        });
        rig.model().columns[rig.model().active]
            .selection
            .items
            .clone()
    };
    assert_eq!(typed(&mut rig, 'p', 0), std::slice::from_ref(&t.pics));
    assert_eq!(typed(&mut rig, 'N', 500), std::slice::from_ref(&t.pics));
    assert_eq!(rig.model().type_ahead.text, "pN");
    assert_eq!(typed(&mut rig, 'n', 2000), std::slice::from_ref(&t.notes));
    assert_eq!(typed(&mut rig, '보', 3500), std::slice::from_ref(&t.report));
    assert_eq!(typed(&mut rig, 'x', 3600), std::slice::from_ref(&t.report));

    let column = |names: &[&str]| {
        let mut column = Column::new(ColumnId(9), Location::ThisPc, DEFAULT_COLUMN_WIDTH);
        column.items = names
            .iter()
            .enumerate()
            .map(|(n, name)| {
                column_item(
                    &ItemId::new(vec![u8::try_from(n).unwrap()]),
                    name,
                    ItemKind::File,
                )
            })
            .collect();
        column
    };
    let c = column(&["apple", "Banana", "berry", "bob", "cherry"]);
    let mut state = TypeAhead::default();
    let mut picks = Vec::new();
    for (n, ms) in [0u64, 200, 400, 600, 800].iter().enumerate() {
        let (found, next) = type_ahead(&c, &state, 'b', start + Duration::from_millis(*ms));
        picks.push(found.unwrap());
        state = next;
        assert_eq!(state.text, "b".repeat(n + 1));
    }
    let id = |n: u8| ItemId::new(vec![n]);
    assert_eq!(picks, [id(1), id(2), id(3), id(1), id(2)]);
    let (found, state) = type_ahead(&c, &state, 'e', start + Duration::from_millis(900));
    assert_eq!((found, state.text.as_str()), (None, "bbbbbe"));
    let (found, _) = type_ahead(&c, &state, 'c', start + Duration::from_millis(1901));
    assert_eq!(found, Some(id(4)));
    let (found, unchanged) = type_ahead(&c, &state, '\u{8}', start);
    assert_eq!((found, unchanged), (None, state));
}

/// BR-C-24 · P-09: 너비 = 열 120 ~ 1200, 미리보기 열 200 ~ 1200 DIP. Shift = 모든 열 + 새 열 기본 너비.
#[test]
fn widths_are_clamped_and_shift_resizes_every_column() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    let resize = |column, width, all| Command::ColumnResize {
        pane: RIG_PANE,
        column,
        width,
        all,
    };
    rig.run(resize(ColumnRef::Index(1), 10, false));
    assert_eq!(rig.model().columns[1].width, COLUMN_WIDTH_RANGE.0);
    assert_eq!(rig.model().columns[0].width, DEFAULT_COLUMN_WIDTH);
    rig.run(resize(ColumnRef::Index(0), 5000, true));
    assert!(
        rig.model()
            .columns
            .iter()
            .all(|c| c.width == COLUMN_WIDTH_RANGE.1)
    );
    assert_eq!(rig.model().default_width, COLUMN_WIDTH_RANGE.1);
    rig.run(resize(ColumnRef::Preview, 0, true));
    assert_eq!(rig.model().preview_width, PREVIEW_WIDTH_RANGE.0);
    rig.click(0, &t.pics);
    assert_eq!(rig.model().columns[1].width, COLUMN_WIDTH_RANGE.1);
}

/// BR-C-54 · 23: 중지 = 불러오는 중인 열 모두 `Stopped` (빈 열, 작업 취소), 다시 선택 = 다시 열거. 300 ms 안 첫
/// 묶음 없음 = `slow`.
#[test]
fn stop_cancels_loading_columns_and_reselecting_restarts() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    let spec = rig.pending_columns()[0].clone();
    rig.run(Command::TaskSlow(spec.key, spec.generation));
    assert_eq!(
        rig.model().columns[1].load,
        ColumnLoad::Loading { slow: true }
    );
    assert!(rig.state.panes[0].is_loading());
    let fx = rig.run(Command::StopLoading(RIG_PANE));
    assert_eq!(cancelled(&fx), [spec.key]);
    assert_eq!(rig.model().columns[1].load, ColumnLoad::Stopped);
    assert!(!rig.state.panes[0].is_loading());
    let fx = rig.click(0, &t.docs);
    assert_eq!(enumerated(&fx), [(Some(t.docs.clone()), Priority::High)]);
    rig.settle();
    assert_eq!(rig.model().columns[1].load, ColumnLoad::Ready);
    // 열거 실패 = 열 안 표시만, 현재 폴더 유지.
    rig.click(1, &t.sub);
    let spec = rig.pending_columns()[0].clone();
    rig.run(Command::TaskFinished(
        spec.key,
        spec.generation,
        TaskOutcome::Failed(winder_core::AppError::io("denied")),
    ));
    assert!(matches!(rig.model().columns[2].load, ColumnLoad::Failed(_)));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// BR-C-53: 이름 필터 = 활성 열에만, 숨은 선택 항목은 선택 해제 (오른쪽 열 맞춤), 입력 검색 · 범위 선택도 보이는
/// 항목만. 활성 열이 바뀌면 (도착) 필터 해제.
#[test]
fn the_name_filter_applies_to_the_active_column_only() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    let fx = rig.run(Command::FilterChanged(RIG_PANE, "txt".to_owned()));
    assert!(submitted(&fx).is_empty());
    assert!(!fx.iter().any(|e| matches!(e, Effect::ApplyFilter(..))));
    assert!(rig.model().columns[0].selection.items.is_empty());
    assert_eq!(rig.folder_ids(), ids(&[&t.root]));
    rig.run(Command::ColumnSelectAll(RIG_PANE));
    assert_eq!(
        rig.model().columns[0].selection.items,
        [t.notes.clone(), t.report.clone()]
    );
    rig.run(Command::ColumnTypeAhead {
        pane: RIG_PANE,
        ch: 'd',
        now: Instant::now(),
    });
    assert_eq!(
        rig.model().columns[0].selection.items,
        [t.notes.clone(), t.report.clone()]
    );
    rig.click(0, &t.docs);
    rig.settle();
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    assert_eq!(rig.state.panes[0].filter.text, "");
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// AC-14-1 · BR-C-14 · 15 · P-04: 도착 = 활성 열이 바뀌는 순간 (열거 완료를 기다리지 않음) 기록 추가 · 위치 표시 ·
/// 트리 따라가기. 같은 열 안 선택 · 상위 열 폴더 선택만으로는 기록 불변. 기록 = 위치 단위.
#[test]
fn arrival_happens_when_the_active_column_changes() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    let fx = rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Right,
        extend: false,
    });
    assert!(fx.contains(&Effect::SyncTree(Some(place(&t.docs, "Docs")))));
    assert_eq!(
        rig.state.panes[0].history.back().last(),
        Some(&HistoryEntry::Place(place(&t.root, "C:")))
    );
    rig.settle();
    rig.click(1, &t.a10);
    rig.click(1, &t.a2);
    assert_eq!(history_len(&rig), 1);
    rig.click(0, &t.pics);
    assert_eq!(history_len(&rig), 2);
    assert!(rig.state.panes[0].location.same_place(&place(&t.root, "")));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// D-U4-01 · AC-16-4: 감시 다시 열거에서 식별자만 바뀐 선택 폴더 (파일 시스템 PIDL 의 수정 시각이 바뀜) = 같은
/// 항목. 오른쪽 열 · 선택 유지, 오른쪽 열 폴더 식별자는 새 값으로 (감시가 계속 따라감).
#[test]
fn a_renumbered_selected_folder_keeps_its_column() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    rig.settle();
    let columns = rig.model().columns.len();
    rig.shell.remove(&t.docs, &t.sub);
    let renumbered = rig.shell.add(&t.docs, &[77], "Sub", ItemKind::Folder);
    rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.docs, ""),
    });
    let spec = rig.pending_columns()[0].clone();
    rig.deliver(&spec, true);
    assert_eq!(rig.model().columns.len(), columns);
    assert_eq!(
        rig.model().columns[1].selection.items,
        std::slice::from_ref(&renumbered)
    );
    assert_eq!(rig.model().columns[2].folder.item_id(), Some(&renumbered));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}

/// D-U4-01: 알림 뒤 보내기 전에 폴더 식별자가 바뀐 `ColumnChanged` (이전 식별자) 도 그 열을 다시 열거한다.
#[test]
fn a_change_for_the_previous_id_of_a_renumbered_folder_still_rescans() {
    let (mut rig, t) = rig();
    rig.click(0, &t.docs);
    rig.settle();
    rig.click(1, &t.sub);
    rig.settle();
    rig.shell.remove(&t.docs, &t.sub);
    let renumbered = rig.shell.add(&t.docs, &[77], "Sub", ItemKind::Folder);
    rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.docs, ""),
    });
    rig.settle();
    assert_eq!(rig.model().columns[2].folder.item_id(), Some(&renumbered));
    let fx = rig.run(Command::ColumnChanged {
        pane: RIG_PANE,
        folder: place(&t.sub, "Sub"),
    });
    assert_eq!(enumerated(&fx), [(Some(renumbered.clone()), Priority::Low)]);
}

/// FR-45 · AC-53-1 ~ 3 (U11): 폴더 열은 최대 4개. 더 깊이 들어가면 맨 왼쪽 열을 버리고 뿌리를 내리며, 활성 열 ·
/// 위치 · 선택은 그대로. 첫 열에서 ← = 상위 열이 왼쪽에 다시 붙음.
#[test]
fn deep_columns_keep_at_most_four_folder_columns() {
    let mut shell = FakeShell::default();
    let top = shell.add(&ItemId::desktop(), &[0xA0], "PC", ItemKind::Folder);
    let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
    let mut chain = vec![root.clone()];
    for n in 1..=5u8 {
        let parent = chain.last().cloned().unwrap();
        chain.push(shell.add(&parent, &[n], &format!("L{n}"), ItemKind::Folder));
    }
    let mut rig = ColumnRig::new(shell, place(&root, "C:"));
    rig.settle();
    for k in 0..5 {
        rig.click(rig.model().active, &chain[k + 1]);
        rig.settle();
        rig.run(Command::ColumnMove {
            pane: RIG_PANE,
            mv: ColumnMove::Right,
            extend: false,
        });
        rig.settle();
        assert!(rig.model().columns.len() <= MAX_FOLDER_COLUMNS, "depth {k}");
        assert_eq!(column_invariants(&rig.state), Ok(()));
    }
    // 마지막 = L5 활성, 열 = L2 L3 L4 L5, 뿌리 = L2.
    let expect: Vec<Option<ItemId>> = chain[2..].iter().map(|id| Some(id.clone())).collect();
    assert_eq!(rig.folder_ids(), expect);
    assert_eq!(rig.model().active, 3);
    assert!(rig.model().root.same_place(&place(&chain[2], "")));
    assert!(
        rig.state.panes[0]
            .location
            .same_place(&place(&chain[5], ""))
    );
    // 첫 열로 가서 ← = L1 이 왼쪽에 붙음 (활성 = 0 이므로 잘라내지 않음).
    for _ in 0..3 {
        rig.run(Command::ColumnMove {
            pane: RIG_PANE,
            mv: ColumnMove::Left,
            extend: false,
        });
    }
    assert_eq!(rig.model().active, 0);
    rig.run(Command::ColumnMove {
        pane: RIG_PANE,
        mv: ColumnMove::Left,
        extend: false,
    });
    assert!(rig.model().root.same_place(&place(&chain[1], "")));
    assert_eq!(rig.model().columns[0].folder.item_id(), Some(&chain[1]));
    assert_eq!(column_invariants(&rig.state), Ok(()));
}
