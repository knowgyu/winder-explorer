//! 위치 감시 판정 예시 테스트 (U2 N8). 대상: BR-N-16 · 48, LC-19 (앞부분 판정 · 이름 변경 새 위치 · 휴지통),
//! AC-30-3. U4 (계획 Step C4): `ChangeEvent::ContentsChanged` (BR-C-48, AC-16-4).

use winder_core::task::ItemId;
use winder_core::watch::{
    ChangeEvent, LocationChange, affects, is_recycle_bin_path, location_change, renamed_location,
};

fn pidl(names: &[&str]) -> ItemId {
    let segments: Vec<Vec<u8>> = names
        .iter()
        .map(|name| {
            let mut bytes = u16::try_from(name.len() + 2)
                .unwrap()
                .to_le_bytes()
                .to_vec();
            bytes.extend_from_slice(name.as_bytes());
            bytes
        })
        .collect();
    ItemId::from_segments(segments.iter().map(Vec::as_slice)).unwrap()
}

fn never(_: &ItemId) -> bool {
    false
}

/// LC-19: 알림 위치가 pane 위치 자신이거나 상위 (구간 단위) 일 때만 닿는다.
#[test]
fn events_affect_the_location_and_its_descendants_only() {
    let here = pidl(&["PC", "C:", "work", "docs"]);
    let deleted = |names: &[&str]| ChangeEvent::FolderDeleted(pidl(names));
    assert!(affects(&here, &deleted(&["PC", "C:", "work", "docs"])));
    assert!(affects(&here, &deleted(&["PC", "C:", "work"])));
    assert!(affects(
        &here,
        &ChangeEvent::DriveRemoved(pidl(&["PC", "C:"]))
    ));
    assert!(!affects(
        &here,
        &deleted(&["PC", "C:", "work", "docs", "sub"])
    ));
    assert!(!affects(&here, &deleted(&["PC", "C:", "wor"])));
    assert!(!affects(&here, &deleted(&["PC", "D:"])));
    assert!(!affects(&ItemId::new(vec![1]), &deleted(&["PC"])));
}

/// BR-N-16: 이름 변경 = 옛 앞부분을 새 앞부분으로 바꾼 위치 (자신 · 상위 변경 모두).
#[test]
fn renaming_a_folder_moves_the_location_below_it() {
    let here = pidl(&["PC", "C:", "work", "docs"]);
    assert_eq!(
        renamed_location(
            &here,
            &pidl(&["PC", "C:", "work", "docs"]),
            &pidl(&["PC", "C:", "work", "문서"])
        ),
        Some(pidl(&["PC", "C:", "work", "문서"]))
    );
    assert_eq!(
        renamed_location(
            &here,
            &pidl(&["PC", "C:", "work"]),
            &pidl(&["PC", "D:", "archive", "work-2026"])
        ),
        Some(pidl(&["PC", "D:", "archive", "work-2026", "docs"]))
    );
    assert_eq!(
        renamed_location(&here, &pidl(&["PC", "C:", "other"]), &pidl(&["PC", "x"])),
        None
    );
}

/// BR-N-16 · 48: 삭제 · 제거 계열 = 사라졌을 수 있음 (확인 작업), 이름 변경 = 새 위치, 새 위치가 휴지통
/// 안이면 삭제로 본다, 닿지 않으면 없음.
#[test]
fn location_changes_are_classified_per_pane() {
    let here = pidl(&["PC", "C:", "work"]);
    for event in [
        ChangeEvent::FolderDeleted(here.clone()),
        ChangeEvent::DriveRemoved(pidl(&["PC", "C:"])),
        ChangeEvent::MediaRemoved(pidl(&["PC", "C:"])),
        ChangeEvent::ServerDisconnected(pidl(&["PC"])),
    ] {
        assert_eq!(
            location_change(&here, &event, never),
            Some(LocationChange::Vanished),
            "{event:?}"
        );
    }
    let renamed = ChangeEvent::FolderRenamed {
        from: here.clone(),
        to: pidl(&["PC", "C:", "작업"]),
    };
    assert_eq!(
        location_change(&here, &renamed, never),
        Some(LocationChange::Renamed(pidl(&["PC", "C:", "작업"])))
    );
    let bin = pidl(&["PC", "C:", "$Recycle.Bin", "S-1", "$R1"]);
    let recycled = ChangeEvent::FolderRenamed {
        from: here.clone(),
        to: bin.clone(),
    };
    assert_eq!(
        location_change(&here, &recycled, |id| *id == bin),
        Some(LocationChange::Vanished)
    );
    let elsewhere = ChangeEvent::FolderDeleted(pidl(&["PC", "D:"]));
    assert_eq!(location_change(&here, &elsewhere, never), None);
}

/// U4 BR-C-48: 폴더 내용 변경 = 열 다시 열거 대상일 뿐 위치 사라짐 · 이름 변경이 아님 (자신 · 상위 폴더 알림도
/// `None`). 알림 항목 = 내용이 바뀐 폴더.
#[test]
fn contents_changes_never_move_the_location() {
    let here = pidl(&["PC", "C:", "work"]);
    for folder in [here.clone(), pidl(&["PC", "C:"]), pidl(&["PC", "D:"])] {
        let event = ChangeEvent::ContentsChanged(folder.clone());
        assert_eq!(event.item(), &folder);
        assert_eq!(location_change(&here, &event, never), None, "{event:?}");
    }
    assert!(affects(
        &here,
        &ChangeEvent::ContentsChanged(pidl(&["PC", "C:"]))
    ));
}

/// LC-19: 휴지통 판정 = 휴지통 가상 폴더 파싱 이름 또는 드라이브 루트의 `$Recycle.Bin` 아래 (대소문자 무시).
#[test]
fn recycle_bin_paths_are_recognised() {
    for path in [
        r"C:\$Recycle.Bin\S-1-5-21\$R1A2B3C",
        r"d:\$RECYCLE.BIN",
        "::{645FF040-5081-101B-9F08-00AA002F954E}",
        r"::{645ff040-5081-101b-9f08-00aa002f954e}\x",
    ] {
        assert!(is_recycle_bin_path(path), "{path}");
    }
    for path in [
        r"C:\Users\u\$Recycle.Bin",
        r"C:\Recycle.Bin",
        r"\\server\share\$Recycle.Bin",
        "",
        "C:",
    ] {
        assert!(!is_recycle_bin_path(path), "{path}");
    }
}
