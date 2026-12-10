//! PIDL 구간 · 앞부분 · 상위 속성 기반 테스트 (U2 N9, business-logic-model 17절 P-05, BR-N-07 · 15,
//! PBT-02 왕복 · PBT-03 불변 조건).

mod common;

use common::BadPidl;
use proptest::prelude::*;
use winder_core::task::ItemId;

proptest! {
    #![proptest_config(common::config("proptest-regressions/pidl_prop.txt"))]

    /// P-05: 구간을 이어 붙이면 원래 바이트 (+ 끝 표시), 구간 수 = breadcrumb 구간 수, `prefixes` 마지막 =
    /// 자신, 각 앞부분은 다음 앞부분의 앞쪽, `parent` = 끝에서 두 번째 앞부분 (구간 1개 → 바탕 화면, 0개 →
    /// 없음).
    #[test]
    fn segments_prefixes_and_parent_round_trip(segments in common::pidl_segments()) {
        let id = ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap();
        let mut bytes = segments.concat();
        bytes.extend_from_slice(&[0, 0]);
        prop_assert_eq!(id.as_bytes(), &bytes[..]);
        prop_assert!(id.is_well_formed());
        let parsed: Vec<Vec<u8>> = id.segments().unwrap().iter().map(|s| s.to_vec()).collect();
        prop_assert_eq!(&parsed, &segments);
        prop_assert_eq!(id.depth(), Some(segments.len()));
        prop_assert_eq!(ItemId::new(bytes.clone()), id.clone());

        let prefixes = id.prefixes().unwrap();
        prop_assert_eq!(prefixes.len(), segments.len());
        prop_assert_eq!(prefixes.last(), (!segments.is_empty()).then_some(&id));
        for (i, prefix) in prefixes.iter().enumerate() {
            let expected = ItemId::from_segments(segments[..=i].iter().map(Vec::as_slice)).unwrap();
            prop_assert_eq!(prefix, &expected);
            prop_assert!(id.starts_with(prefix));
            if let Some(next) = prefixes.get(i + 1) {
                prop_assert!(next.starts_with(prefix));
                prop_assert!(!prefix.starts_with(next));
                let body = &prefix.as_bytes()[..prefix.as_bytes().len() - 2];
                prop_assert!(next.as_bytes().starts_with(body));
            }
        }
        match segments.len() {
            0 => {
                prop_assert!(id.is_desktop());
                prop_assert_eq!(id.parent(), None);
                prop_assert_eq!(id.last_segment(), None);
            }
            1 => prop_assert_eq!(id.parent(), Some(ItemId::desktop())),
            n => prop_assert_eq!(id.parent(), Some(prefixes[n - 2].clone())),
        }
        if let Some(last) = segments.last() {
            prop_assert_eq!(id.last_segment(), Some(&last[..]));
        }
        prop_assert!(id.starts_with(&ItemId::desktop()));
    }

    /// P-05: 잘린 바이트 · 끝 표시 없음 · 끝 표시 뒤 남는 바이트 · 2 미만 길이 = 패닉 없이 거부.
    #[test]
    fn malformed_bytes_are_rejected(bad in common::bad_pidl()) {
        let bytes = match bad {
            BadPidl::Truncated(b) | BadPidl::TrailingBytes(b) | BadPidl::TooShortItem(b) => b,
        };
        let id = ItemId::new(bytes);
        prop_assert!(!id.is_well_formed());
        prop_assert_eq!(id.segments(), None);
        prop_assert_eq!(id.prefixes(), None);
        prop_assert_eq!(id.parent(), None);
        prop_assert_eq!(id.depth(), None);
        prop_assert_eq!(id.last_segment(), None);
        prop_assert!(!id.is_desktop());
        prop_assert!(!id.starts_with(&ItemId::desktop()));
    }

    /// P-05: 임의 바이트도 패닉 없음. 구간 해석이 되면 그 구간으로 다시 만든 PIDL 이 원래 바이트.
    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let id = ItemId::new(bytes.clone());
        let _ = (id.prefixes(), id.parent(), id.last_segment(), id.depth(), id.is_desktop());
        if let Some(segments) = id.segments() {
            let rebuilt = ItemId::from_segments(segments).unwrap();
            prop_assert_eq!(rebuilt.as_bytes(), &bytes[..]);
        }
    }
}
