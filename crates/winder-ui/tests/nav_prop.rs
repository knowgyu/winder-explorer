//! 교체된 기본 보기 해제 계획 속성 기반 시험 (U2 N22, business-logic-model 17절 P-10, BR-N-47, LC-17, PBT-03).
//!
//! 생성기: 교체된 보기 목록 (보기 번호 고유, 교체 시각 = 기준 + 0 ~ 50 ms 로 같은 시각도 나옴, 0 ~ 12개, 순서
//! 섞임) 과 상한 (0 ~ 6). 속성은 업무 규칙에서 도출 (구현의 정렬 방식에 맞춰 좁히지 않음).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use winder_ui::nav::{BrowserSerial, BrowserSlot, RetiredBrowser, retire_plan};

/// (보기 번호, 교체 시각 ms) 목록: 번호는 고유, 시각은 겹칠 수 있음, 순서는 임의.
fn retired_list() -> impl Strategy<Value = Vec<(u64, u64)>> {
    prop::collection::vec(0u64..=50, 0..=12)
        .prop_flat_map(|times| {
            let n = times.len();
            (
                Just(times),
                Just((1..=n as u64).collect::<Vec<_>>()).prop_shuffle(),
            )
        })
        .prop_map(|(times, serials)| serials.into_iter().zip(times).collect())
}

fn to_retired(base: Instant, list: &[(u64, u64)]) -> Vec<RetiredBrowser> {
    list.iter()
        .map(|&(serial, ms)| RetiredBrowser {
            serial: BrowserSerial(serial),
            since: base + Duration::from_millis(ms),
        })
        .collect()
}

proptest! {
    /// P-10: 계획을 적용하면 남은 수 ≤ 상한, 해제 대상 = 가장 오래된 것들 (해제 대상 어느 것도 남은 것보다 늦게
    /// 교체되지 않음), 상한 이하면 빈 계획, 대상은 입력에 있는 서로 다른 보기, 넘친 만큼만 해제.
    #[test]
    fn retire_plan_releases_only_the_oldest_excess(list in retired_list(), cap in 0usize..=6) {
        let base = Instant::now();
        let retired = to_retired(base, &list);
        let plan = retire_plan(&retired, cap);

        let unique: HashSet<BrowserSerial> = plan.iter().copied().collect();
        prop_assert_eq!(unique.len(), plan.len(), "같은 보기를 두 번 해제하지 않음");
        let known: HashSet<BrowserSerial> = retired.iter().map(|r| r.serial).collect();
        prop_assert!(unique.is_subset(&known));

        let remaining: Vec<&RetiredBrowser> =
            retired.iter().filter(|r| !unique.contains(&r.serial)).collect();
        prop_assert!(remaining.len() <= cap);
        if retired.len() <= cap {
            prop_assert!(plan.is_empty());
        } else {
            prop_assert_eq!(plan.len(), retired.len() - cap, "넘친 만큼만");
        }
        for released in retired.iter().filter(|r| unique.contains(&r.serial)) {
            for kept in &remaining {
                prop_assert!(released.since <= kept.since, "해제 대상 = 가장 오래된 것들");
            }
        }
    }

    /// P-10 (슬롯 경로): 임의 횟수 교체 뒤 계획대로 해제하면 교체된 보기 ≤ 상한, 지금 보기는 그대로이고 해제한
    /// 보기는 늦은 이벤트에서 `Gone`.
    #[test]
    fn a_slot_stays_within_the_cap_after_the_plan(replacements in 0usize..=10, cap in 0usize..=4) {
        let mut slot: BrowserSlot<usize> = BrowserSlot::default();
        let base = Instant::now();
        let mut current = None;
        for n in 0..=replacements {
            let serial = slot.reserve();
            slot.install_at(serial, n, base + Duration::from_millis(n as u64));
            current = Some(serial);
        }
        let plan = slot.retire_plan(cap);
        for serial in &plan {
            prop_assert!(slot.release(*serial).is_some());
        }
        prop_assert!(slot.retired_len() <= cap);
        prop_assert_eq!(slot.current(), Some(&replacements));
        if let Some(current) = current {
            prop_assert_eq!(slot.role(current), winder_ui::nav::BrowserRole::Current);
        }
        for serial in &plan {
            prop_assert_eq!(slot.role(*serial), winder_ui::nav::BrowserRole::Gone);
        }
    }
}
