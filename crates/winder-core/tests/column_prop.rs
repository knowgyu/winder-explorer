//! 칼럼뷰 속성 기반 테스트 (U4 계획 Step C5, PBT-02 · 03 · 07 · 08). 대상: P-01 · P-02 · P-03 · P-04 · P-05 ·
//! P-07 · P-08, AC-13-2 · AC-14-3, BR-C-03 · 05 · 06 · 12 · 15 · 30 · 50.
//!
//! 상태 기반 속성은 가상 셸 ([`common::FakeShell`]) 과 진행기 ([`common::ColumnRig`]) 로 `reduce` 를 돌린다.
//! 정답은 생성 때 정한 분류 ([`common::NavPick`]) · 생성 값에서 얻고, 구현 함수로 계산하지 않는다 (PBT-07).

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use common::{
    ColumnOp, ColumnRig, NavPick, RIG_PANE, apply_column_op, chain_model, child_of,
    column_invariants, column_item, column_op, column_tree, nav_case, pidl_of, place,
    type_ahead_names, typed_keys,
};
use proptest::prelude::*;
use winder_core::column::{
    Column, ColumnId, ColumnModel, ColumnNav, DEFAULT_COLUMN_WIDTH, MAX_FOLDER_COLUMNS, SelectMode,
    TypeAhead, plan_navigation, rename_prefix, type_ahead,
};
use winder_core::history::HISTORY_LIMIT;
use winder_core::path::fold_case;
use winder_core::state::{Command, DEFAULT_DPI, WindowState};
use winder_core::task::{ItemId, ItemKind, Location};
use winder_core::theme::ThemeInfo;
use winder_core::view::ViewMode;
use winder_core::watch::renamed_location;

fn config() -> ProptestConfig {
    common::config("proptest-regressions/column_prop.txt")
}

/// 활성 열을 바꾸지 않는 명령인지 (P-04): ↑ ↓ Home End PgUp PgDn · 입력 검색 · 활성 열 안 클릭.
fn keeps_active(command: &Command, active: usize) -> bool {
    match command {
        Command::ColumnMove { mv, .. } => !matches!(
            mv,
            winder_core::column::ColumnMove::Left | winder_core::column::ColumnMove::Right
        ),
        Command::ColumnTypeAhead { .. } | Command::ColumnSelectAll(_) => true,
        Command::ColumnSelect { column, .. } => *column == active,
        _ => false,
    }
}

proptest! {
    #![proptest_config(config())]

    /// P-01 · P-04: 임의 순서의 선택 (모드 포함) · 이동 키 · 열기 · 입력 검색 · 열거 결과 (늦은 세대 포함) · 바깥
    /// 이동 · 위로 · 기록 · 감시 변경 · 이름 변경 · 너비 명령 뒤 항상 열 경로 불변 조건 (열 0 = 뿌리, 열 i+1 = 열 i
    /// 의 유일한 선택, 마지막 열 선택 ≠ 폴더 1개, `active < len`) 과 위치 = 활성 열 폴더. 활성 열을 바꾸지 않는
    /// 명령은 활성 열 · 기록을 바꾸지 않고, 뒤로 기록은 100 개 이하.
    #[test]
    fn column_paths_stay_continuous(
        (shell, root, folders) in column_tree(),
        ops in prop::collection::vec(column_op(), 0..40),
    ) {
        let mut rig = ColumnRig::new(shell, root);
        prop_assert_eq!(column_invariants(&rig.state), Ok(()));
        let mut renames = 0u8;
        for op in &ops {
            let active = rig.model().active;
            let active_folder = rig.model().columns[active].folder.clone();
            let history = rig.state.panes[0].history.clone();
            let command = apply_column_op(&mut rig, &folders, op, &mut renames);
            prop_assert_eq!(column_invariants(&rig.state), Ok(()), "{:?}", op);
            prop_assert_eq!(rig.state.panes[0].view.mode, ViewMode::Column);
            prop_assert!(rig.state.panes[0].history.back().len() <= HISTORY_LIMIT);
            if let Some(command) = command
                && keeps_active(&command, active)
            {
                // FR-45: 열 상한으로 왼쪽 열이 잘리면 번호는 줄지만 활성 열 폴더는 같다.
                prop_assert!(rig.model().active <= active, "{:?}", op);
                let now = &rig.model().columns[rig.model().active].folder;
                prop_assert!(now.same_place(&active_folder), "{:?}", op);
                prop_assert_eq!(&rig.state.panes[0].history, &history, "{:?}", op);
            }
        }
        rig.settle();
        prop_assert_eq!(column_invariants(&rig.state), Ok(()));
    }

    /// P-02: 열 k 에서 폴더 D 선택 (Replace) 뒤 열 수 = k+2, 열 k+1 폴더 = D, 열 0 ~ k 폴더 = 선택 전과 같음. 단 D 가
    /// 이미 열 k 의 유일한 선택 (= 열 k+1) 이면 BR-C-05 "변화 없음" (오른쪽 열 유지) 이 우선한다.
    #[test]
    fn selecting_a_folder_replaces_only_the_right_side(
        (shell, root, folders) in column_tree(),
        ops in prop::collection::vec(column_op(), 0..25),
        pick in (any::<usize>(), any::<usize>()),
    ) {
        let mut rig = ColumnRig::new(shell, root);
        let mut renames = 0u8;
        for op in &ops {
            apply_column_op(&mut rig, &folders, op, &mut renames);
        }
        rig.settle();
        let model = rig.model().clone();
        let k = pick.0 % model.columns.len();
        let candidates: Vec<&ItemId> = model.columns[k]
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Folder)
            .map(|i| &i.id)
            .collect();
        prop_assume!(!candidates.is_empty());
        let folder = candidates[pick.1 % candidates.len()].clone();
        let already_open = model.columns[k].selection.items == std::slice::from_ref(&folder);
        rig.click(k, &folder);
        let after = rig.model();
        let untrimmed = if already_open { model.columns.len() } else { k + 2 };
        // FR-45: 상한 (4) 을 넘은 만큼만 왼쪽 열이 잘린다.
        let shift = untrimmed.saturating_sub(after.columns.len());
        prop_assert!(shift <= untrimmed.saturating_sub(MAX_FOLDER_COLUMNS));
        prop_assert_eq!(after.columns.len(), untrimmed - shift);
        prop_assert_eq!(after.columns[k + 1 - shift].folder.item_id(), Some(&folder));
        for i in shift..=k {
            prop_assert!(after.columns[i - shift].folder.same_place(&model.columns[i].folder));
        }
        prop_assert_eq!(column_invariants(&rig.state), Ok(()));
    }

    /// P-03: 열 교체 · 닫기 · 다시 열거 뒤 도착한 이전 세대 묶음은 상태를 바꾸지 않고, 모두 끝나면 각 열 항목 =
    /// 그 폴더의 마지막 열거 결과 (가상 셸 내용) 다. 이름 변경은 셸 내용과 식별자를 어긋나게 하므로 뺀다.
    #[test]
    fn only_the_latest_generation_reaches_a_column(
        (shell, root, folders) in column_tree(),
        ops in prop::collection::vec(column_op(), 0..40),
    ) {
        let mut rig = ColumnRig::new(shell, root);
        let mut renames = 0u8;
        for op in ops.iter().filter(|op| !matches!(op, ColumnOp::Rename(_))) {
            if let ColumnOp::DeliverStale(_) = op {
                let before = rig.state.clone();
                apply_column_op(&mut rig, &folders, op, &mut renames);
                prop_assert_eq!(&rig.state, &before);
            } else {
                apply_column_op(&mut rig, &folders, op, &mut renames);
            }
        }
        rig.settle();
        for stale in rig.stale_columns() {
            let before = rig.state.clone();
            rig.deliver(&stale, true);
            prop_assert_eq!(&rig.state, &before);
        }
        for column in &rig.model().columns {
            let shown: BTreeSet<ItemId> = column.items.iter().map(|i| i.id.clone()).collect();
            let listed: BTreeSet<ItemId> = rig
                .shell
                .list(&column.folder)
                .into_iter()
                .map(|i| i.id)
                .collect();
            prop_assert_eq!(shown, listed);
            prop_assert_eq!(&column.load, &winder_core::column::ColumnLoad::Ready);
        }
    }

    /// P-05: `plan_navigation` 오라클 + 적용 결과. 목적지가 열에 있으면 `Activate` (열 불변), 뿌리 아래면 뿌리 불변 ·
    /// 유지 열 = 공통 앞부분 (`keep` = 1 + 공통 구간 수, 새 경로 = 나머지 구간), 그 밖 = 열 1개 = 목적지. 적용 뒤
    /// 활성 열 폴더 = 목적지, 불변 조건 성립.
    #[test]
    fn outside_navigation_matches_the_oracle((root, chain, pick) in nav_case()) {
        let model = chain_model(&root, &chain, 2);
        let root_id = model.root.item_id().cloned().unwrap();
        let path_ids: Vec<ItemId> = model
            .columns
            .iter()
            .map(|c| c.folder.item_id().cloned().unwrap())
            .collect();
        let (target, expected) = match pick {
            NavPick::Column(j) => {
                let j = j % model.columns.len();
                (model.columns[j].folder.clone(), Some(ColumnNav::Activate(j)))
            }
            NavPick::Below(m, extra) => {
                let m = m % (chain.len() + 1);
                let mut id = path_ids[m].clone();
                for e in 0..extra {
                    id = child_of(&id, &[0xF0 + e]);
                }
                (place(&id, "target"), None)
            }
            NavPick::Outside(this_pc) => {
                if this_pc || root.is_empty() {
                    (Location::ThisPc, None)
                } else {
                    let other = pidl_of(&[&[0xE0], &[0x01]]);
                    (place(&other, "other"), None)
                }
            }
        };
        let plan = plan_navigation(&model, &target);
        match (&pick, &expected) {
            (NavPick::Column(_), Some(expected)) => prop_assert_eq!(&plan, expected),
            (NavPick::Below(m, extra), _) => {
                let m = m % (chain.len() + 1);
                let ColumnNav::Rebuild { keep, path } = &plan else {
                    return Err(TestCaseError::fail(format!("{plan:?}")));
                };
                prop_assert_eq!(*keep, 1 + m);
                prop_assert_eq!(path.len(), usize::from(*extra));
                prop_assert_eq!(path.last(), Some(&target));
            }
            _ => prop_assert_eq!(&plan, &ColumnNav::Reroot(target.clone())),
        }
        // 적용 (reduce): 칼럼뷰 pane 에 모델을 두고 바깥 이동.
        let mut state = WindowState::new(model.columns[model.active].folder.clone(), ThemeInfo::default(), DEFAULT_DPI);
        state.panes[0].view.mode = ViewMode::Column;
        state.panes[0].column = Some(model.clone());
        prop_assert_eq!(column_invariants(&state), Ok(()));
        winder_core::state::reduce(&mut state, Command::NavigateRequested(RIG_PANE, target.clone()));
        let after = state.panes[0].column.as_ref().unwrap();
        prop_assert!(after.columns[after.active].folder.same_place(&target));
        prop_assert_eq!(column_invariants(&state), Ok(()));
        match plan {
            ColumnNav::Activate(_) => {
                let before: Vec<&Location> = model.columns.iter().map(|c| &c.folder).collect();
                let now: Vec<&Location> = after.columns.iter().map(|c| &c.folder).collect();
                prop_assert_eq!(before, now);
            }
            ColumnNav::Rebuild { keep, path } => {
                // FR-45: 상한을 넘으면 왼쪽 열이 잘리고 뿌리가 내려간다.
                let shift = (keep + path.len()).saturating_sub(after.columns.len());
                prop_assert!(shift <= (keep + path.len()).saturating_sub(MAX_FOLDER_COLUMNS));
                if shift == 0 {
                    prop_assert!(after.root.same_place(&place(&root_id, "")));
                }
                prop_assert!(after.root.same_place(&after.columns[0].folder));
                for i in shift..keep {
                    prop_assert_eq!(after.columns[i - shift].id, model.columns[i].id);
                }
            }
            ColumnNav::Reroot(_) => prop_assert_eq!(after.columns.len(), 1),
        }
    }

    /// P-07: 입력 검색. 결과가 있으면 표시 이름 (`fold_case`) 이 누적 입력으로 시작 (같은 글자 반복 = 그 글자로
    /// 시작), 없으면 그런 항목이 없음. 1초 넘은 입력 = 새 접두어, 1초 안 = 이어 붙임. 같은 글자 n 회 = 그 글자로
    /// 시작하는 항목을 순서대로 순환 (항목 수 주기). 같은 입력 · 시각 = 같은 결과.
    #[test]
    fn type_ahead_follows_prefixes_and_cycles(names in type_ahead_names(), keys in typed_keys()) {
        let mut column = Column::new(ColumnId(0), Location::ThisPc, DEFAULT_COLUMN_WIDTH);
        column.items = names
            .iter()
            .enumerate()
            .map(|(n, name)| column_item(&ItemId::new(vec![u8::try_from(n).unwrap()]), name, ItemKind::File))
            .collect();
        let start = Instant::now();
        let mut now = start;
        let mut state = TypeAhead::default();
        for (n, (ch, gap)) in keys.iter().enumerate() {
            now += Duration::from_millis(*gap);
            let continues = n > 0 && *gap <= 1000;
            let (found, next) = type_ahead(&column, &state, *ch, now);
            prop_assert_eq!(type_ahead(&column, &state, *ch, now), (found.clone(), next.clone()));
            let expected_text = if continues {
                format!("{}{}", state.text, ch)
            } else {
                ch.to_string()
            };
            prop_assert_eq!(&next.text, &expected_text);
            prop_assert_eq!(next.last_at, Some(now));
            let folded = fold_case(&expected_text);
            let first = folded.chars().next().unwrap();
            let presses = folded.chars().count();
            if folded.chars().all(|c| c == first) {
                // 같은 글자 n 회 (1 회 포함) = 그 글자로 시작하는 항목 중 (n - 1) mod 개수 번째.
                let single = first.to_string();
                let candidates: Vec<&ItemId> = column
                    .items
                    .iter()
                    .filter(|i| fold_case(&i.name).starts_with(&single))
                    .map(|i| &i.id)
                    .collect();
                let expected = (!candidates.is_empty()).then(|| candidates[(presses - 1) % candidates.len()]);
                prop_assert_eq!(found.as_ref(), expected);
            } else {
                let matching = column.items.iter().find(|i| fold_case(&i.name).starts_with(&folded));
                prop_assert_eq!(found.as_ref(), matching.map(|i| &i.id));
            }
            state = next;
        }
    }

    /// P-08: `rename_prefix` = `from` 으로 시작하는 식별자 (뿌리 · 열 폴더 · 항목 · 선택) 만 `to` + 뒷부분 보존으로
    /// 바뀌고 나머지 불변, 적용 뒤 불변 조건 성립, `to → from` 다시 적용 = 원래 값 (`to` 로 시작하는 식별자가 원래
    /// 없을 때: 이름 변경 대상은 이미 있는 이름이 아님).
    #[test]
    fn rename_prefix_rewrites_only_the_renamed_subtree(
        (root, chain, _) in nav_case(),
        files in 0u8..3,
        depth in any::<usize>(),
    ) {
        let model = chain_model(&root, &chain, files);
        let deepest = model.columns.last().unwrap().folder.item_id().cloned().unwrap();
        let prefixes = deepest.prefixes().unwrap();
        prop_assume!(!prefixes.is_empty());
        let from = prefixes[depth % prefixes.len()].clone();
        let to = child_of(&from.parent().unwrap(), &[0xEE]);
        let mut renamed = model.clone();
        rename_prefix(&mut renamed, &from, &to);
        let check = |old: &ItemId, new: &ItemId| -> Result<(), TestCaseError> {
            if old.starts_with(&from) {
                prop_assert!(new.starts_with(&to));
                prop_assert_eq!(Some(new.clone()), renamed_location(old, &from, &to));
                prop_assert_eq!(
                    &old.segments().unwrap()[from.depth().unwrap()..],
                    &new.segments().unwrap()[to.depth().unwrap()..]
                );
            } else {
                prop_assert_eq!(old, new);
            }
            Ok(())
        };
        check(model.root.item_id().unwrap(), renamed.root.item_id().unwrap())?;
        for (a, b) in model.columns.iter().zip(&renamed.columns) {
            check(a.folder.item_id().unwrap(), b.folder.item_id().unwrap())?;
            for (x, y) in a.items.iter().zip(&b.items) {
                check(&x.id, &y.id)?;
                prop_assert_eq!(&x.name, &y.name);
            }
            for (x, y) in a.selection.items.iter().zip(&b.selection.items) {
                check(x, y)?;
            }
            prop_assert_eq!(a.id, b.id);
        }
        let mut state = WindowState::new(renamed.columns[renamed.active].folder.clone(), ThemeInfo::default(), DEFAULT_DPI);
        state.panes[0].view.mode = ViewMode::Column;
        state.panes[0].column = Some(renamed.clone());
        prop_assert_eq!(column_invariants(&state), Ok(()));
        let mut back = renamed;
        rename_prefix(&mut back, &to, &from);
        prop_assert_eq!(back, model);
    }
}

/// P-01 보조: 같은 열 안 선택 방식 (Toggle · Extend) 만 섞어도 선택은 그 열 항목의 부분 집합 (표시 순서) 이다.
#[test]
fn selections_stay_inside_one_column_in_display_order() {
    let mut shell = common::FakeShell::default();
    let top = shell.add(&ItemId::desktop(), &[0xA0], "PC", ItemKind::Folder);
    let root = shell.add(&top, &[0xA1], "C:", ItemKind::Folder);
    let ids: Vec<ItemId> = (0..6u8)
        .map(|n| shell.add(&root, &[n + 1], &format!("f{n}"), ItemKind::File))
        .collect();
    let mut rig = ColumnRig::new(shell, place(&root, "C:"));
    rig.settle();
    for (n, mode) in [
        (4, SelectMode::Replace),
        (1, SelectMode::Extend),
        (2, SelectMode::Toggle),
        (5, SelectMode::Toggle),
        (0, SelectMode::Extend),
    ] {
        rig.run(Command::ColumnSelect {
            pane: RIG_PANE,
            column: 0,
            item: ids[n].clone(),
            mode,
        });
        let selection = &rig.model().columns[0].selection.items;
        let positions: Vec<usize> = selection
            .iter()
            .map(|id| ids.iter().position(|x| x == id).unwrap())
            .collect();
        assert!(positions.windows(2).all(|w| w[0] < w[1]), "{positions:?}");
    }
    assert_eq!(rig.model().columns[0].selection.items, ids[0..=5].to_vec());
    let model: &ColumnModel = rig.model();
    assert_eq!(model.columns.len(), 1);
}
