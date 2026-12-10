//! 칼럼뷰 정렬 속성 기반 테스트 (U4 계획 Step C5, PBT-02 · 03). 대상: P-06, BR-C-21.
//!
//! 정렬 결과 = 원소 · 개수 보존 (순열), 폴더가 모두 앞, 인접 쌍이 기준 · 방향 → 이름 → `ItemId` 순서 (기준 비교는
//! 시험 안에서 따로 계산), `logical_cmp` 전순서 (반사 · 반대칭 · 추이), 숫자 구간 = 수 값 순서, 같은 입력 = 같은
//! 결과 (입력 순서와 무관).

mod common;

use std::cmp::Ordering;

use common::{column_name, sort_items_case, sort_spec};
use proptest::prelude::*;
use winder_core::sort::{logical_cmp, sort_items};
use winder_core::task::{Item, ItemId, ItemKind};
use winder_core::view::{SortKey, SortSpec};

fn config() -> ProptestConfig {
    common::config("proptest-regressions/sort_prop.txt")
}

/// 기준 비교 (방향 전, 시험용 독립 계산): 값 없음 = 앞.
fn key_order(a: &Item, b: &Item, spec: &SortSpec) -> Option<Ordering> {
    let ordering = match spec.key.as_str() {
        SortKey::NAME => logical_cmp(&a.name, &b.name),
        SortKey::DATE_MODIFIED => a.modified.cmp(&b.modified),
        SortKey::SIZE => a.size.cmp(&b.size),
        SortKey::TYPE => match (&a.type_text, &b.type_text) {
            (Some(x), Some(y)) => logical_cmp(x, y),
            (x, y) => x.is_some().cmp(&y.is_some()),
        },
        _ => return None,
    };
    Some(if spec.descending {
        ordering.reverse()
    } else {
        ordering
    })
}

proptest! {
    #![proptest_config(config())]

    /// P-06: 순열 · 폴더 먼저 · 인접 쌍 순서 · 같은 입력 = 같은 결과.
    #[test]
    fn sorting_is_a_folders_first_ordered_permutation(
        items in sort_items_case(),
        spec in sort_spec(),
        rotate in any::<usize>(),
    ) {
        let mut sorted = items.clone();
        sort_items(&mut sorted, &spec);
        let mut before: Vec<ItemId> = items.iter().map(|i| i.id.clone()).collect();
        let mut after: Vec<ItemId> = sorted.iter().map(|i| i.id.clone()).collect();
        before.sort();
        after.sort();
        prop_assert_eq!(before, after);
        let first_non_folder = sorted.iter().position(|i| i.kind != ItemKind::Folder).unwrap_or(sorted.len());
        prop_assert!(sorted[first_non_folder..].iter().all(|i| i.kind != ItemKind::Folder));
        for pair in sorted.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if (a.kind == ItemKind::Folder) != (b.kind == ItemKind::Folder) {
                continue;
            }
            let order = key_order(a, b, &spec)
                .unwrap_or_else(|| logical_cmp(&a.name, &b.name))
                .then_with(|| logical_cmp(&a.name, &b.name))
                .then_with(|| a.id.cmp(&b.id));
            prop_assert_ne!(order, Ordering::Greater, "{:?} {:?}", a.name, b.name);
        }
        let mut shuffled = items;
        if !shuffled.is_empty() {
            let n = rotate % shuffled.len();
            shuffled.rotate_left(n);
            shuffled.reverse();
        }
        sort_items(&mut shuffled, &spec);
        prop_assert_eq!(shuffled, sorted);
    }

    /// P-06: `logical_cmp` 전순서 = 반사 (같으면 같은 문자열) · 반대칭 · 추이.
    #[test]
    fn logical_cmp_is_a_total_order(a in column_name(), b in column_name(), c in column_name()) {
        prop_assert_eq!(logical_cmp(&a, &a), Ordering::Equal);
        prop_assert_eq!(logical_cmp(&a, &b), logical_cmp(&b, &a).reverse());
        prop_assert_eq!(logical_cmp(&a, &b) == Ordering::Equal, a == b);
        let mut three = [a, b, c];
        three.sort_by(|x, y| logical_cmp(x, y));
        prop_assert_ne!(logical_cmp(&three[0], &three[2]), Ordering::Greater);
        prop_assert_ne!(logical_cmp(&three[0], &three[1]), Ordering::Greater);
        prop_assert_ne!(logical_cmp(&three[1], &three[2]), Ordering::Greater);
    }

    /// P-06: 숫자 구간 = 수 값 순서 (`a2 < a10`), 앞뒤 글자가 같으면 숫자만으로 정해짐. 대소문자만 다른 앞부분은
    /// 숫자 비교에 영향 없음.
    #[test]
    fn digit_runs_compare_by_value(
        prefix in "[a-zA-Z가-힣 _]{0,4}",
        suffix in "[a-z]{0,3}",
        n in any::<u64>(),
        m in any::<u64>(),
    ) {
        let x = format!("{prefix}{n}{suffix}");
        let y = format!("{prefix}{m}{suffix}");
        prop_assert_eq!(logical_cmp(&x, &y), n.cmp(&m));
        let upper = format!("{}{m}{suffix}", prefix.to_uppercase());
        if n != m {
            prop_assert_eq!(logical_cmp(&x, &upper), n.cmp(&m));
        }
    }
}
