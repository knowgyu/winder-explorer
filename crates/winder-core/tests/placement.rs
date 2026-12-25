//! 마지막 창 위치 (BR-G-16): 저장 · 읽기와 모니터가 바뀐 때의 자리.

use winder_core::placement::{WorkArea, carry, cascade, fit};
use winder_core::session::WindowPlacement;
use winder_core::settings::{LastLayout, Settings};

const MAIN: WorkArea = WorkArea {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1032,
};
/// 왼쪽에 둔 보조 모니터 (음수 좌표).
const LEFT: WorkArea = WorkArea {
    left: -2560,
    top: -200,
    right: 0,
    bottom: 1192,
};

fn at(left: i32, top: i32, width: i32, height: i32) -> WindowPlacement {
    WindowPlacement {
        left,
        top,
        width,
        height,
        maximized: false,
    }
}

#[test]
fn a_place_on_a_present_monitor_is_kept_exactly() {
    for place in [
        at(-2000, 100, 1200, 800),
        // 화면 왼쪽 반에 붙인 창 (보이지 않는 테두리만큼 벗어남).
        at(-7, 0, 974, 1039),
        // 두 모니터에 걸친 창.
        at(-600, 100, 1200, 800),
    ] {
        assert_eq!(fit(place, &[MAIN, LEFT]), Some(place));
    }
}

#[test]
fn a_place_on_a_missing_monitor_falls_back_to_the_default() {
    assert_eq!(fit(at(-2000, 100, 1200, 800), &[MAIN]), None);
    assert_eq!(fit(at(100, 100, 0, 800), &[MAIN]), None);
    assert_eq!(fit(at(100, 100, 800, 600), &[]), None);
    for far in [i32::MIN, i32::MAX] {
        assert_eq!(fit(at(far, far, i32::MAX, i32::MAX), &[]), None);
        let _ = fit(at(far, far, i32::MAX, 1), &[MAIN, LEFT]);
    }
}

#[test]
fn a_place_partly_outside_is_pulled_in_and_shrunk() {
    assert_eq!(
        fit(at(1500, 700, 1200, 800), &[MAIN]),
        Some(at(720, 232, 1200, 800))
    );
    // 4K 모니터에서 쓰던 크기.
    assert_eq!(
        fit(at(100, 50, 3000, 2000), &[MAIN]),
        Some(at(0, 0, 1920, 1032))
    );
}

#[test]
fn another_window_at_the_same_place_moves_the_new_one_aside() {
    let place = at(100, 100, 800, 600);
    let areas = [MAIN];
    assert_eq!(cascade(place, &[], 32, &areas), place);
    assert_eq!(cascade(place, &[(400, 100)], 32, &areas), place);
    let second = cascade(place, &[(100, 100)], 32, &areas);
    assert_eq!((second.left, second.top), (132, 132));
    let third = cascade(place, &[(132, 132), (100, 100)], 32, &areas);
    assert_eq!((third.left, third.top), (164, 164));
    // 화면을 꽉 채운 창은 비킬 자리가 없다.
    let full = at(0, 0, 1920, 1032);
    assert_eq!(cascade(full, &[(0, 0)], 32, &areas), full);
}

#[test]
fn a_maximized_window_reopens_on_the_monitor_it_was_maximized_on() {
    let place = WindowPlacement {
        maximized: true,
        ..at(300, 200, 1200, 760)
    };
    let moved = carry(place, MAIN, LEFT);
    assert_eq!((moved.left, moved.top), (-2260, 0));
    assert!(moved.maximized);
    assert_eq!(fit(moved, &[MAIN, LEFT]), Some(moved));
    assert_eq!(carry(place, MAIN, MAIN), place);
}

#[test]
fn last_window_place_round_trips_and_old_files_stay_quiet() {
    for maximized in [false, true] {
        let settings = Settings {
            last: LastLayout {
                window: Some(WindowPlacement {
                    maximized,
                    ..at(-1900, 40, 1400, 900)
                }),
                ..LastLayout::default()
            },
            ..Settings::default()
        };
        let report = Settings::from_toml(&settings.to_toml());
        assert!(report.replaced.is_empty(), "{:?}", report.replaced);
        assert_eq!(report.settings.last, settings.last);
    }
    // 1.0.2 까지의 파일에는 없다: 백업 · 배너 없이 기본 자리.
    let old = Settings::default().to_toml();
    assert!(!old.contains("window"));
    let report = Settings::from_toml(&old);
    assert!(!report.backup_needed(), "{:?}", report.replaced);
    assert_eq!(report.settings.last.window, None);
}

#[test]
fn a_broken_window_place_is_ignored_alone() {
    let text = Settings::default()
        .to_toml()
        .replace("[last]\n", "[last]\nwindow = [1, 2, -3, 4]\n");
    let report = Settings::from_toml(&text);
    assert_eq!(report.replaced, vec!["last.window".to_owned()]);
    assert_eq!(report.settings.last, LastLayout::default());
}
