//! U12 빠른 이동 시험 (FR-46 ~ 48, AC-54-1 ~ 4): 기록 · 병합 · 파일 형식 · 퍼지 순위 예시와 속성
//! (PBT-02 왕복, PBT-03 불변 조건).

use proptest::prelude::*;
use winder_core::jump::{
    Candidate, CandidateKind, JUMP_LIMIT, JumpIndex, MatchTier, candidates, frecency, is_jump_path,
    leaf_name, match_tier, rank, same_path,
};

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn recent(path: &str, frecency: f64) -> Candidate {
    Candidate {
        path: path.to_owned(),
        name: leaf_name(path).to_owned(),
        kind: CandidateKind::Recent,
        frecency,
    }
}

#[test]
fn only_drive_and_unc_paths_are_recorded() {
    assert!(is_jump_path("C:\\"));
    assert!(is_jump_path("D:\\work\\src"));
    assert!(is_jump_path("\\\\server\\share"));
    assert!(!is_jump_path("\\\\server"));
    assert!(!is_jump_path("내 PC"));
    assert!(!is_jump_path("C:"));
    assert!(!is_jump_path("C:\\a\tb"));
    let mut index = JumpIndex::default();
    index.record("내 PC", NOW);
    index.record("C:\\Work", NOW);
    index.record("c:\\work\\", NOW + 5);
    assert_eq!(index.entries.len(), 1);
    assert_eq!(index.entries[0].visits, 2);
    assert_eq!(index.entries[0].last, NOW + 5);
    assert!(same_path("C:\\Work", "c:\\WORK\\"));
    assert!(same_path("C:\\", "c:"));
    assert_eq!(leaf_name("C:\\Users\\me\\Downloads"), "Downloads");
    assert_eq!(leaf_name("C:\\"), "C:\\");
    assert_eq!(leaf_name("\\\\srv\\share"), "share");
}

#[test]
fn frecency_prefers_recent_and_frequent() {
    assert!(frecency(3, NOW, NOW) > frecency(3, NOW - 3 * DAY, NOW));
    assert!(frecency(3, NOW - 3 * DAY, NOW) > frecency(3, NOW - 20 * DAY, NOW));
    assert!(frecency(3, NOW - 20 * DAY, NOW) > frecency(3, NOW - 90 * DAY, NOW));
    assert!(frecency(5, NOW, NOW) > frecency(2, NOW, NOW));
}

#[test]
fn the_index_keeps_the_best_entries_up_to_the_limit() {
    let mut index = JumpIndex::default();
    for n in 0..JUMP_LIMIT + 20 {
        index.record(&format!("C:\\d{n}"), NOW - 60 * DAY + n as u64);
    }
    index.record("C:\\hot", NOW);
    assert_eq!(index.entries.len(), JUMP_LIMIT);
    assert!(index.entries.iter().any(|e| e.path == "C:\\hot"));
    assert!(!index.entries.iter().any(|e| e.path == "C:\\d0"));
}

#[test]
fn merging_takes_the_larger_counts_and_times() {
    let mut a = JumpIndex::default();
    a.record("C:\\A", NOW);
    a.record("C:\\A", NOW);
    let mut b = JumpIndex::default();
    b.record("c:\\a", NOW + 10);
    b.record("D:\\B", NOW);
    a.merge(&b, NOW);
    assert_eq!(a.entries.len(), 2);
    let entry = a
        .entries
        .iter()
        .find(|e| same_path(&e.path, "C:\\A"))
        .unwrap();
    assert_eq!((entry.visits, entry.last), (2, NOW + 10));
    a.remove("C:\\a\\", NOW);
    assert_eq!(a.entries.len(), 1);
}

#[test]
fn the_file_skips_unknown_lines() {
    let text = "# winder jump 1\n10\t2\tC:\\A\nbad line\n5\t0\tC:\\zero\n7\t1\tnot a path\n9\t3\tc:\\a\n8\t1\t\\\\srv\\share\n";
    let index = JumpIndex::parse(text);
    let paths: Vec<&str> = index.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["C:\\A", "\\\\srv\\share"]);
    assert_eq!(JumpIndex::parse(&index.to_text()), index);
}

/// AC-54-2: "dwn" = 다운로드가 위. 이름 앞부분 > 포함 > 이름 순서 > 경로 순서, 같은 단계는 점수.
#[test]
fn fuzzy_ranking_orders_by_tier_then_score() {
    let list = vec![
        recent("C:\\Users\\me\\Downloads", 1.0),
        recent("C:\\Users\\me\\Documents", 9.0),
        recent("D:\\down\\stuff", 0.5),
        recent("D:\\work\\dwn-old\\x", 2.0),
        recent("E:\\Photos", 3.0),
    ];
    let order: Vec<&str> = rank("dwn", &list, 10)
        .into_iter()
        .map(|i| list[i].path.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "C:\\Users\\me\\Downloads",
            "D:\\work\\dwn-old\\x",
            "D:\\down\\stuff"
        ]
    );
    assert_eq!(match_tier("DOWN", &list[0]), Some(MatchTier::NamePrefix));
    assert_eq!(match_tier("loads", &list[0]), Some(MatchTier::NameContains));
    assert_eq!(match_tier("me dl", &list[0]), Some(MatchTier::PathFuzzy));
    assert_eq!(match_tier("zz", &list[0]), None);
    // 빈 입력 = 점수 순.
    let empty: Vec<usize> = rank("", &list, 2);
    assert_eq!(empty, [1, 4]);
}

#[test]
fn candidates_merge_sources_without_duplicates() {
    let mut index = JumpIndex::default();
    index.record("C:\\Users\\me\\Downloads", NOW);
    index.record("D:\\proj", NOW);
    let list = candidates(
        &index,
        &["D:\\proj".to_owned()],
        &[("C:\\Users\\me\\Downloads".to_owned(), "다운로드".to_owned())],
        &["C:\\".to_owned(), "D:\\".to_owned()],
        NOW,
    );
    let kinds: Vec<(&str, CandidateKind)> =
        list.iter().map(|c| (c.path.as_str(), c.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("D:\\proj", CandidateKind::Pinned),
            ("C:\\Users\\me\\Downloads", CandidateKind::Known),
            ("C:\\", CandidateKind::Drive),
            ("D:\\", CandidateKind::Drive),
        ]
    );
    assert_eq!(list[1].name, "다운로드");
    assert!(list[0].frecency > 0.0 && list[1].frecency > 0.0 && list[2].frecency == 0.0);
}

fn path() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec!["C:", "D:", "\\\\srv\\share"]),
        prop::collection::vec("[A-Za-z가-힣 _.-]{1,8}", 0..4),
    )
        .prop_map(|(root, parts)| {
            let mut p = format!("{root}\\");
            p.push_str(&parts.join("\\"));
            p
        })
}

proptest! {
    /// PBT-02: 파일 형식 왕복 = 같은 기록 (해석 결과는 다시 써도 같다).
    #[test]
    fn the_file_format_round_trips(visits in prop::collection::vec((path(), 0u64..NOW, 1u32..50), 0..40)) {
        let mut index = JumpIndex::default();
        for (p, last, count) in &visits {
            for _ in 0..*count % 3 + 1 {
                index.record(p, *last);
            }
        }
        let parsed = JumpIndex::parse(&index.to_text());
        let mut a = index.entries.clone();
        let mut b = parsed.entries.clone();
        a.sort_by(|x, y| x.path.cmp(&y.path));
        b.sort_by(|x, y| x.path.cmp(&y.path));
        prop_assert_eq!(a, b);
        prop_assert_eq!(JumpIndex::parse(&parsed.to_text()), parsed);
    }

    /// PBT-03: 순위 결과는 모두 일치하고 (단계 오름차순), 중복 없음, 상한 이하. 기록은 경로 중복 없음 · 상한 이하.
    #[test]
    fn ranking_returns_matching_candidates_in_tier_order(
        paths in prop::collection::vec(path(), 0..60),
        query in "[a-z가-힣\\\\ ]{0,4}",
    ) {
        let mut index = JumpIndex::default();
        for (n, p) in paths.iter().enumerate() {
            index.record(p, NOW - n as u64 * 3600);
        }
        for (i, a) in index.entries.iter().enumerate() {
            for b in &index.entries[i + 1..] {
                prop_assert!(!same_path(&a.path, &b.path));
            }
        }
        prop_assert!(index.entries.len() <= JUMP_LIMIT);
        let list = candidates(&index, &[], &[], &[], NOW);
        let order = rank(&query, &list, 10);
        prop_assert!(order.len() <= 10);
        let mut seen = std::collections::HashSet::new();
        let mut last = None;
        for i in order {
            prop_assert!(seen.insert(i));
            let tier = match_tier(&query, &list[i]);
            prop_assert!(tier.is_some());
            prop_assert!(last <= tier);
            last = tier;
        }
    }
}

#[test]
fn mixed_initials_match_pinned_known_folders_and_paths() {
    let path = r"C:\Users\me\Downloads".to_owned();
    let list = candidates(
        &JumpIndex::default(),
        std::slice::from_ref(&path),
        &[(path.clone(), "다운로드".into())],
        &[],
        NOW,
    );
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, CandidateKind::Pinned);
    for q in ["ㄷㅇㄹㄷ", "다ㅇ 로ㄷ", "ᄃᄋ", "dwn"] {
        assert_eq!(rank(q, &list, 10), [0], "{q}");
    }
    assert!(rank("ㄸㅇ", &list, 10).is_empty());
    assert_eq!(
        match_tier("ㄲㅊ", &recent(r"D:\꽃차", 0.0)),
        Some(MatchTier::InitialPrefix)
    );
    assert_eq!(
        match_tier("ㅈㄹ", &recent(r"D:\자료\test", 0.0)),
        Some(MatchTier::PathFuzzy)
    );
    assert_eq!(
        match_tier("wspwin", &recent(r"D:\workspace_window", 0.0)),
        Some(MatchTier::NameFuzzy)
    );
}

#[test]
fn tab_and_command_modes_keep_selectable_targets_separate() {
    use winder_core::keymap::KeyAction;
    let mut tab = recent(r"C:\문서", 0.0);
    tab.kind = CandidateKind::Tab(3);
    let cmd = Candidate {
        kind: CandidateKind::Command(KeyAction::Refresh),
        name: "새로 고침".into(),
        path: "F5".into(),
        frecency: 0.0,
    };
    let list = [
        recent(r"D:\문서함", 99.0),
        recent(r"D:\문서", 1.0),
        tab,
        cmd,
    ];
    assert_eq!(rank("", &list, 10), [0, 1]);
    assert_eq!(rank("문서", &list, 10), [2, 1, 0]);
    assert_eq!(rank(" @ ㅁㅅ", &list, 10), [2]);
    assert_eq!(rank(">", &list, 10), [3]);
    assert_eq!(rank(">ㅅㄹㄱㅊ", &list, 10), [3]);
    assert!(rank("새로", &list, 10).is_empty());
    assert!(rank("@문서", &list, 0).is_empty());
}

#[test]
fn command_catalog_uses_live_shortcuts_and_excludes_file_operations() {
    use winder_core::{
        jump::commands,
        keymap::{KeyAction, KeyBinding, KeyChord, KeyCode, KeyContext, Keymap},
    };
    let map = Keymap::new(vec![KeyBinding {
        chord: KeyChord::ctrl(KeyCode::Letter('G')),
        contexts: vec![KeyContext::View],
        action: KeyAction::Refresh,
    }]);
    let list = commands(&map);
    let hits = rank(">새로고침", &list, 10);
    assert_eq!(list[hits[0]].path, "Ctrl+G");
    assert!(list.len() > 10);
    assert!(!list.iter().any(|c| matches!(
        c.kind,
        CandidateKind::Command(
            KeyAction::FileKey(_) | KeyAction::MovePane | KeyAction::CloseWindow
        )
    )));
}

/// 이슈 #5: 제거는 저장 파일 · 다른 창에 남은 사본을 이기고, 제거 뒤의 실제 방문만 다시 남는다.
#[test]
fn a_removed_folder_stays_removed_until_it_is_visited_again() {
    let mut file = JumpIndex::default();
    file.record("C:\\gone", NOW - 10);
    file.record("C:\\kept", NOW - 10);
    let mut other_window = file.clone();
    other_window.record("C:\\other", NOW - 5);

    let mut mine = file.clone();
    mine.remove("c:\\GONE\\", NOW);
    let paths = |index: &JumpIndex| {
        let mut paths: Vec<String> = index.entries.iter().map(|e| e.path.clone()).collect();
        paths.sort();
        paths
    };

    // 저장 = 파일을 읽어 합친 뒤 다시 씀. 뒤이은 다른 창의 저장도 되살리지 못한다.
    let save = |file: &JumpIndex, index: &JumpIndex| {
        let mut merged = JumpIndex::parse(&file.to_text());
        merged.merge(index, NOW);
        JumpIndex::parse(&merged.to_text())
    };
    let file = save(&file, &mine);
    assert_eq!(paths(&file), ["C:\\kept"]);
    let file = save(&file, &other_window);
    assert_eq!(paths(&file), ["C:\\kept", "C:\\other"]);

    // 같은 초에 다시 만들어 방문해도 남고, 방문 수는 새로 센다.
    mine.record("C:\\gone", NOW);
    let file = save(&file, &mine);
    assert_eq!(paths(&file), ["C:\\gone", "C:\\kept", "C:\\other"]);
    let back = file.entries.iter().find(|e| e.path == "C:\\gone").unwrap();
    assert_eq!(back.visits, 1);

    // 제거를 모르던 창이 실제로 다시 방문.
    let mut fresh = JumpIndex::default();
    fresh.remove("C:\\kept", NOW + 1);
    other_window.record("C:\\kept", NOW + 2);
    let file = save(&save(&file, &fresh), &other_window);
    assert!(paths(&file).contains(&"C:\\kept".to_owned()));
}

#[test]
fn removals_are_bounded() {
    let mut index = JumpIndex::default();
    for n in 0..JUMP_LIMIT as u64 + 20 {
        index.remove(&format!("C:\\d{n}"), NOW + n);
    }
    assert_eq!(index.removed.len(), JUMP_LIMIT);
    assert_eq!(index.removed.iter().map(|r| r.at).min(), Some(NOW + 20));
}

/// 이슈 #10: 비교용 색인을 써도 모든 쌍을 비교하던 때와 후보 · 순서 · 이름 · 점수가 같다.
#[test]
fn candidates_match_the_pairwise_definition() {
    fn pairwise(
        index: &JumpIndex,
        pinned: &[String],
        known: &[(String, String)],
        drives: &[String],
    ) -> Vec<Candidate> {
        let mut list: Vec<Candidate> = Vec::new();
        let sources = pinned
            .iter()
            .map(|p| {
                let name = known
                    .iter()
                    .find(|(k, _)| same_path(k, p))
                    .map_or(leaf_name(p), |(_, n)| n);
                (p.as_str(), name, CandidateKind::Pinned)
            })
            .chain(
                known
                    .iter()
                    .map(|(p, n)| (p.as_str(), n.as_str(), CandidateKind::Known)),
            )
            .chain(
                drives
                    .iter()
                    .map(|p| (p.as_str(), p.as_str(), CandidateKind::Drive)),
            )
            .chain(
                index
                    .entries
                    .iter()
                    .map(|e| (e.path.as_str(), leaf_name(&e.path), CandidateKind::Recent)),
            );
        for (path, name, kind) in sources {
            if is_jump_path(path) && !list.iter().any(|c| same_path(&c.path, path)) {
                let score = index
                    .entries
                    .iter()
                    .find(|e| same_path(&e.path, path))
                    .map_or(0.0, |e| frecency(e.visits, e.last, NOW));
                list.push(Candidate {
                    path: path.to_owned(),
                    name: name.to_owned(),
                    kind,
                    frecency: score,
                });
            }
        }
        list
    }
    let text = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut index = JumpIndex::default();
    for (n, path) in [
        "C:\\",
        "D:\\작업\\보고서",
        "\\\\srv\\share",
        "C:\\Users\\me\\Downloads",
        "E:\\Work",
    ]
    .into_iter()
    .enumerate()
    {
        for _ in 0..=n {
            index.record(path, NOW - n as u64 * 3 * DAY);
        }
    }
    let pinned = text(&[
        "d:\\작업\\보고서\\",
        "c:\\users\\ME\\downloads",
        "내 PC",
        "\\\\SRV\\Share\\",
        "D:\\작업\\보고서",
    ]);
    let known = vec![
        ("C:\\Users\\me\\Downloads".to_owned(), "다운로드".to_owned()),
        ("C:\\Users\\me\\Music\\".to_owned(), "음악".to_owned()),
    ];
    let drives = text(&["C:\\", "D:\\"]);
    let found = candidates(&index, &pinned, &known, &drives, NOW);
    assert_eq!(found, pairwise(&index, &pinned, &known, &drives));
    assert_eq!(found[1].name, "다운로드");
    assert!(found.iter().all(|c| c.path != "내 PC"));
}

/// 함수 시간 기록용 (판정 없음): `cargo test --release -p winder-core --test jump -- --ignored --nocapture`.
#[test]
#[ignore = "시간 측정"]
fn candidate_timing() {
    for count in [30, 100, 300] {
        let mut index = JumpIndex::default();
        for n in 0..count {
            index.record(&format!("D:\\작업 폴더\\프로젝트 {n}\\보고서 자료"), NOW);
        }
        let mut times: Vec<_> = (0..31)
            .map(|_| {
                let started = std::time::Instant::now();
                std::hint::black_box(candidates(&index, &[], &[], &[], NOW));
                started.elapsed()
            })
            .skip(1)
            .collect();
        times.sort();
        println!("{count}: 중앙값 {:?}, p95 {:?}", times[15], times[28]);
    }
}
