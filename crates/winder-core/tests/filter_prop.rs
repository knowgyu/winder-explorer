//! 이름 필터 · 자동 완성 후보 속성 기반 테스트 (U2 N9, business-logic-model 17절 P-01 · P-08, AC-10-2,
//! PBT-03).

mod common;

use proptest::prelude::*;
use winder_core::address::{COMPLETION_MAX, DriveKind, DriveKinds, completion_candidates};
use winder_core::filter::{filter_items, name_matches};
use winder_core::path::fold_case;
use winder_core::state::{Command, DEFAULT_DPI, Effect, WindowState, reduce};
use winder_core::task::{Item, Location, PaneId, TaskKey};
use winder_core::theme::ThemeInfo;

/// 단순 모델의 비교 이름 (BR-N-27: 파일 이름, 없으면 표시 이름).
fn model_name(item: &Item) -> String {
    item.file_name.clone().unwrap_or_else(|| item.name.clone())
}

fn complete_submits(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(
            |e| matches!(e, Effect::SubmitTask(spec) if spec.key == TaskKey::Complete(PaneId(0))),
        )
        .count()
}

fn flip_case(text: &str, bits: u64) -> String {
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            if bits >> (i % 64) & 1 == 1 {
                c.to_uppercase().next().unwrap_or(c)
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(common::config("proptest-regressions/filter_prop.txt"))]

    /// P-01 (AC-10-2): 결과 ⊆ 원래 목록 (인덱스 오름차순 · 중복 없음), 통과 = 비교 이름이 필터를 포함
    /// (`fold_case`, 앞뒤 공백 제거), 제외 = 포함하지 않음 (단순 모델과 일치), 빈 필터 = 전체.
    #[test]
    fn the_filter_matches_the_simple_model(
        items in common::item_list(),
        filter in common::filter_text(),
    ) {
        let result = filter_items(&items, &filter);
        prop_assert!(result.windows(2).all(|w| w[0] < w[1]));
        prop_assert!(result.iter().all(|&i| i < items.len()));
        let needle = fold_case(filter.trim());
        let model: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| fold_case(&model_name(item)).contains(&needle))
            .map(|(i, _)| i)
            .collect();
        prop_assert_eq!(&result, &model);
        for (i, item) in items.iter().enumerate() {
            prop_assert_eq!(name_matches(item, &filter), model.contains(&i));
        }
        if filter.trim().is_empty() {
            prop_assert_eq!(result.len(), items.len());
        }
    }

    /// P-08 (BR-N-09): 후보 ⊆ 목록, 모두 끝부분으로 시작 (`fold_case`), 최대 50, 이름순, 시작하는 항목 중
    /// 이름순 앞쪽부터 빠짐없이.
    #[test]
    fn completion_candidates_are_a_sorted_prefix_of_the_matches(
        entries in common::item_list(),
        tail in common::filter_text(),
    ) {
        let picked = completion_candidates(&entries, &tail);
        let wanted = fold_case(&tail);
        prop_assert!(picked.len() <= COMPLETION_MAX);
        prop_assert!(picked.iter().all(|p| entries.iter().any(|e| std::ptr::eq(*p, e))));
        let keys: Vec<String> = picked.iter().map(|p| fold_case(&model_name(p))).collect();
        prop_assert!(keys.iter().all(|k| k.starts_with(&wanted)));
        prop_assert!(keys.windows(2).all(|w| w[0] <= w[1]));
        let mut matching: Vec<String> = entries
            .iter()
            .map(|e| fold_case(&model_name(e)))
            .filter(|k| k.starts_with(&wanted))
            .collect();
        matching.sort();
        matching.truncate(COMPLETION_MAX);
        prop_assert_eq!(keys, matching);
    }

    /// P-08 (BR-N-09, NFR-03): 같은 상위 부분 (대소문자만 다름) 이면 작업 제출 없이 기존 목록 재사용.
    #[test]
    fn the_same_parent_is_listed_only_once(
        words in prop::collection::vec("[A-Za-z가-힣 ]{1,6}", 0..3),
        bits in any::<u64>(),
        tails in prop::collection::vec("[A-Za-z가-힣]{0,4}", 1..4),
    ) {
        let mut state = WindowState::new(Location::ThisPc, ThemeInfo::default(), DEFAULT_DPI);
        let mut drives = DriveKinds::new();
        drives.set('C', DriveKind::Local);
        reduce(&mut state, Command::DriveKindsChanged(drives));
        let parent: String = words.iter().map(|w| format!("{w}\\")).collect();
        let first = reduce(
            &mut state,
            Command::AddressEditChanged(PaneId(0), format!("C:\\{parent}x")),
        );
        prop_assert_eq!(complete_submits(&first), 1);
        for tail in tails {
            let same = flip_case(&format!("c:\\{parent}"), bits);
            let again = reduce(
                &mut state,
                Command::AddressEditChanged(PaneId(0), format!("{same}{tail}")),
            );
            prop_assert_eq!(complete_submits(&again), 0, "{} {}", same, tail);
        }
    }
}
