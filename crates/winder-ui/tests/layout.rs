//! 주 창 배치 순수 함수 시험 (M19 · U2 N22). 대상: frontend-components 1절 배치 (U2: pane 머리 줄), 다중 pane
//! 구조 (리뷰 M9, U1 = 1개), BR-F-83 (pane 대기 표시 띠), NFR-15 (DPI 배율), 작은 창에서도 사각형이 영역 안 ·
//! 겹침 없음. U3 (계획 Step O15, BR-O-41 · NFR-15): 명령 모음 = 파일 조작 단추 7개 + 보기 드롭다운 등 배치, 좁은 폭.

use winder_core::layout::{LayoutKind, LayoutModel, Ratios, Splitter};
use winder_ui::geometry::{Rect, scale};
use winder_ui::layout::{
    BANNER_ROW_HEIGHT_DIP, COMMAND_BUTTON_HEIGHT_DIP, COMMAND_GROUP_GAP_DIP, COMMAND_PADDING_DIP,
    CommandBarLayout, FILE_BUTTON_COUNT, FILE_BUTTON_GAP_DIP, FILE_BUTTON_WIDTH_DIP, LayoutInput,
    MAX_BANNER_ROWS, MENU_BUTTON_COUNT, MENU_BUTTON_WIDTH_DIP, MIN_WINDOW_SIZE_DIP, MainLayout,
    PANE_GAP_DIP, PANE_HEADER_HEIGHT_DIP, PANE_STRIP_HEIGHT_DIP, STATUS_HEIGHT_DIP,
    TOOLBAR_HEIGHT_DIP, TREE_WIDTH_DIP, command_bar_layout, main_layout,
};

fn input(width: i32, height: i32, dpi: u32, banner_rows: usize, strips: &[bool]) -> LayoutInput {
    LayoutInput {
        client: Rect::new(0, 0, width, height),
        dpi,
        banner_rows,
        pane_strips: strips.to_vec(),
        // pane 수 = 띠 목록 길이 (U5 레이아웃 종류).
        split: LayoutModel {
            kind: match strips.len() {
                0 | 1 => LayoutKind::One,
                2 => LayoutKind::TwoColumns,
                3 => LayoutKind::Three,
                _ => LayoutKind::Four,
            },
            ratios: Ratios::default(),
        },
        tree_width_dip: TREE_WIDTH_DIP,
    }
}

/// 모든 영역이 클라이언트 안에 있고 넓이 있는 영역끼리 겹치지 않는다.
fn assert_tiles(layout: &MainLayout, client: Rect) {
    let mut tiles = vec![layout.banner, layout.toolbar, layout.tree, layout.status];
    for pane in &layout.panes {
        tiles.push(pane.header);
        if let Some(strip) = pane.strip {
            tiles.push(strip);
        }
        tiles.push(pane.content);
        assert!(pane.area.contains_rect(&pane.header), "{pane:?}");
        assert!(pane.area.contains_rect(&pane.content), "{pane:?}");
    }
    for (i, a) in tiles.iter().enumerate() {
        assert!(client.contains_rect(a), "{a:?} 가 {client:?} 밖");
        assert!(a.width() >= 0 && a.height() >= 0);
        for b in &tiles[i + 1..] {
            assert!(!a.intersects(b), "{a:?} 와 {b:?} 가 겹침");
        }
    }
}

/// pane 1개: 위에서 아래로 툴바 (명령 모음) → [트리 | pane (머리 줄 → 내용)] → 상태 표시줄, 배너 없음.
#[test]
fn one_pane_at_100_percent() {
    let layout = main_layout(&input(1200, 760, 96, 0, &[false]));
    assert_eq!(layout.banner.height(), 0);
    assert!(layout.banner_rows.is_empty());
    assert_eq!(layout.toolbar, Rect::new(0, 0, 1200, TOOLBAR_HEIGHT_DIP));
    assert_eq!(
        layout.status,
        Rect::new(0, 760 - STATUS_HEIGHT_DIP, 1200, 760)
    );
    assert_eq!(
        layout.tree,
        Rect::new(
            0,
            TOOLBAR_HEIGHT_DIP,
            TREE_WIDTH_DIP,
            760 - STATUS_HEIGHT_DIP
        )
    );
    assert_eq!(layout.panes.len(), 1);
    let pane = layout.panes[0];
    assert_eq!(pane.strip, None);
    assert_eq!(
        pane.area,
        Rect::new(
            TREE_WIDTH_DIP,
            TOOLBAR_HEIGHT_DIP,
            1200,
            760 - STATUS_HEIGHT_DIP
        )
    );
    assert_eq!(
        pane.header,
        Rect::new(
            TREE_WIDTH_DIP,
            TOOLBAR_HEIGHT_DIP,
            1200,
            TOOLBAR_HEIGHT_DIP + PANE_HEADER_HEIGHT_DIP
        )
    );
    assert_eq!(
        pane.content,
        Rect::new(
            TREE_WIDTH_DIP,
            TOOLBAR_HEIGHT_DIP + PANE_HEADER_HEIGHT_DIP,
            1200,
            760 - STATUS_HEIGHT_DIP
        )
    );
    assert_tiles(&layout, Rect::new(0, 0, 1200, 760));
}

/// 빈 pane 목록은 pane 1개로 본다.
#[test]
fn no_pane_input_means_one_pane() {
    let layout = main_layout(&input(800, 600, 96, 0, &[]));
    assert_eq!(layout.panes.len(), 1);
}

/// 배너 줄 수만큼 툴바 · 내용이 내려가고, 줄 사각형은 배너 안에서 차례로 붙는다. 최대 줄 수를 넘는 알림은
/// 감춘다.
#[test]
fn banner_rows_push_the_toolbar_down() {
    let layout = main_layout(&input(1000, 700, 96, 2, &[false]));
    assert_eq!(
        layout.banner,
        Rect::new(0, 0, 1000, 2 * BANNER_ROW_HEIGHT_DIP)
    );
    assert_eq!(
        layout.banner_rows,
        vec![
            Rect::new(0, 0, 1000, BANNER_ROW_HEIGHT_DIP),
            Rect::new(0, BANNER_ROW_HEIGHT_DIP, 1000, 2 * BANNER_ROW_HEIGHT_DIP),
        ]
    );
    assert_eq!(layout.toolbar.top, layout.banner.bottom);
    assert_eq!(layout.tree.top, layout.toolbar.bottom);
    assert_tiles(&layout, Rect::new(0, 0, 1000, 700));

    let many = main_layout(&input(1000, 700, 96, MAX_BANNER_ROWS + 3, &[false]));
    assert_eq!(many.banner_rows.len(), MAX_BANNER_ROWS);
    assert_eq!(
        many.banner.height(),
        BANNER_ROW_HEIGHT_DIP * MAX_BANNER_ROWS as i32
    );
}

/// BR-F-83: 대기 중인 pane 은 머리 줄 아래에 띠, 내용은 그 아래.
#[test]
fn a_waiting_pane_gets_a_strip_above_its_content() {
    let layout = main_layout(&input(1200, 760, 96, 0, &[true]));
    let pane = layout.panes[0];
    let strip = pane.strip.expect("대기 표시 띠");
    assert_eq!(pane.header.top, pane.area.top);
    assert_eq!(strip.top, pane.header.bottom);
    assert_eq!(strip.height(), PANE_STRIP_HEIGHT_DIP);
    assert_eq!(pane.content.top, strip.bottom);
    assert_eq!(pane.content.bottom, pane.area.bottom);
    assert_tiles(&layout, Rect::new(0, 0, 1200, 760));
}

/// NFR-15: 150% (144 DPI) 에서는 DIP 크기가 1.5배 픽셀.
#[test]
fn sizes_scale_with_dpi() {
    let dpi = 144;
    let layout = main_layout(&input(1800, 1140, dpi, 1, &[true]));
    assert_eq!(scale(TOOLBAR_HEIGHT_DIP, dpi), 60);
    assert_eq!(layout.banner.height(), scale(BANNER_ROW_HEIGHT_DIP, dpi));
    assert_eq!(layout.toolbar.height(), scale(TOOLBAR_HEIGHT_DIP, dpi));
    assert_eq!(layout.status.height(), scale(STATUS_HEIGHT_DIP, dpi));
    assert_eq!(layout.tree.width(), scale(TREE_WIDTH_DIP, dpi));
    assert_eq!(
        layout.panes[0].strip.map(|s| s.height()),
        Some(scale(PANE_STRIP_HEIGHT_DIP, dpi))
    );
    assert_eq!(
        layout.panes[0].header.height(),
        scale(PANE_HEADER_HEIGHT_DIP, dpi)
    );
    assert_tiles(&layout, Rect::new(0, 0, 1800, 1140));
}

/// 폴더 트리는 pane 영역보다 넓어지지 않는다 (좁은 창).
#[test]
fn the_tree_never_takes_more_than_half() {
    let layout = main_layout(&input(300, 400, 96, 0, &[false]));
    assert_eq!(layout.tree.width(), 150);
    assert_eq!(layout.panes[0].content.width(), 150);
}

/// 아주 작은 · 0 크기 · 음수 크기 클라이언트에서도 영역 밖 · 겹침 · 음수 크기가 없다.
#[test]
fn tiny_windows_stay_inside_the_client() {
    for (width, height) in [(0, 0), (1, 1), (40, 30), (120, 50), (600, 80), (-5, -5)] {
        for rows in [0, 1, 3] {
            for strips in [&[false][..], &[true], &[true, false, true, false]] {
                let layout = main_layout(&input(width, height, 144, rows, strips));
                let client = Rect::new(0, 0, width.max(0), height.max(0));
                assert_tiles(&layout, client);
                assert_eq!(layout.panes.len(), strips.len());
            }
        }
    }
}

/// U5 BR-S-01 · 05 · 07 · 16: 5가지 레이아웃 = 개수 · 영역 안 · 겹침 없음, 2개 이상 = 활성 테두리 여백, 경계 사각형.
#[test]
fn every_layout_splits_the_pane_area_without_overlap() {
    for dpi in [96, 144] {
        for kind in LayoutKind::ALL {
            let split = LayoutModel {
                kind,
                ratios: Ratios::default(),
            };
            let layout = main_layout(&LayoutInput {
                split,
                ..input(1600, 900, dpi, 0, &[false; 4])
            });
            assert_eq!(layout.panes.len(), kind.visible_count(), "{kind:?}");
            for (i, a) in layout.panes.iter().enumerate() {
                assert!(layout.pane_area.contains_rect(&a.area), "{kind:?} {a:?}");
                for b in &layout.panes[i + 1..] {
                    assert!(!a.area.intersects(&b.area), "{kind:?} {a:?} {b:?}");
                }
            }
            assert_eq!(layout.splitters.len(), kind.splitters().len(), "{kind:?}");
            if kind == LayoutKind::One {
                assert_eq!(layout.panes[0].area, layout.pane_area);
            } else {
                let border = scale(2, dpi);
                assert!(
                    layout
                        .panes
                        .iter()
                        .all(|p| p.area.top >= layout.pane_area.top + border)
                );
            }
        }
    }
    // 4분할 = 교차점 먼저 (화면 계층이 앞에서부터 판정).
    let four = main_layout(&input(1600, 900, 96, 0, &[false; 4]));
    assert_eq!(four.splitters[0].splitter, Splitter::Cross);
    let cross = four.splitters[0].rect;
    assert!(
        four.splitters[1..]
            .iter()
            .all(|s| s.rect.intersects(&cross))
    );
    let _ = PANE_GAP_DIP;
}
/// DIP → 픽셀 반올림, DPI 0 = 96.
#[test]
fn scale_rounds_and_treats_zero_dpi_as_96() {
    assert_eq!(scale(24, 96), 24);
    assert_eq!(scale(24, 120), 30);
    assert_eq!(scale(24, 144), 36);
    assert_eq!(scale(1, 144), 2);
    assert_eq!(scale(16, 0), 16);
    assert_eq!(scale(0, 288), 0);
}

/// U2: pane 마다 머리 줄 1개 (FR-11), 여러 pane 이어도 각 pane 영역 맨 위.
#[test]
fn every_pane_gets_its_own_header_row() {
    let layout = main_layout(&input(1600, 900, 96, 1, &[false, true, false]));
    assert_eq!(layout.panes.len(), 3);
    for pane in &layout.panes {
        assert_eq!(pane.header.top, pane.area.top);
        assert_eq!(pane.header.left, pane.area.left);
        assert_eq!(pane.header.right, pane.area.right);
        assert_eq!(pane.header.height(), PANE_HEADER_HEIGHT_DIP);
        let below = pane.strip.map_or(pane.header.bottom, |s| s.bottom);
        assert_eq!(pane.content.top, below);
    }
    assert_tiles(&layout, Rect::new(0, 0, 1600, 900));
}

// ---------- 명령 모음 단추 (U3 계획 Step O15, BR-O-41, NFR-15) ----------

/// debug 단추 (칼럼뷰 시험 전환 · 검증 메뉴) 너비 (DIP, `win/toolbar.rs` 와 같은 값).
const DEBUG_EXTRAS_DIP: [i32; 2] = [120, 72];

/// 화면 순서 (파일 조작 → 메뉴 → 고정 폭) 로 모든 칸.
fn slots(layout: &CommandBarLayout) -> Vec<Option<Rect>> {
    layout
        .file
        .iter()
        .chain(layout.menus.iter())
        .chain(layout.extras.iter())
        .copied()
        .collect()
}

/// 보이는 단추는 막대 안 · 왼쪽부터 겹치지 않고 차례로, 감춘 단추는 끝쪽에만 (보이는 단추 사이에 빈칸 없음).
fn assert_command_bar(layout: &CommandBarLayout, bar: Rect) {
    let all = slots(layout);
    let shown = all.iter().take_while(|s| s.is_some()).count();
    assert!(
        all[shown..].iter().all(Option::is_none),
        "감춘 단추 뒤에 보이는 단추: {all:?}"
    );
    let mut previous: Option<Rect> = None;
    for rect in all.iter().flatten() {
        assert!(bar.contains_rect(rect), "{rect:?} 가 {bar:?} 밖");
        assert!(rect.width() > 0 && rect.height() > 0, "{rect:?}");
        if let Some(previous) = previous {
            assert!(
                previous.right <= rect.left,
                "{previous:?} 와 {rect:?} 순서 · 겹침"
            );
            assert_eq!(previous.top, rect.top);
            assert_eq!(previous.height(), rect.height());
        }
        previous = Some(*rect);
    }
}

/// 넓은 창: 파일 조작 7개가 맨 앞 (Windows 11 탐색기 순서), 보통 크기, 좁은 간격으로 한 묶음, 그 뒤 넓은 간격을 두고
/// 보기 드롭다운 · 정렬 · 그룹 · 표시, 설정 · debug 단추는 오른쪽 끝. 높이 28 DIP 세로 가운데.
#[test]
fn file_buttons_come_first_then_the_view_menu() {
    let bar = Rect::new(0, 0, 1200, TOOLBAR_HEIGHT_DIP);
    let layout = command_bar_layout(bar, 96, &DEBUG_EXTRAS_DIP);
    assert_command_bar(&layout, bar);
    assert!(!layout.compact);
    assert!(slots(&layout).iter().all(Option::is_some));
    let file: Vec<Rect> = layout.file.iter().map(|r| r.unwrap()).collect();
    assert_eq!(file.len(), FILE_BUTTON_COUNT);
    assert_eq!(file[0].left, COMMAND_PADDING_DIP);
    let top = (TOOLBAR_HEIGHT_DIP - COMMAND_BUTTON_HEIGHT_DIP) / 2;
    for (i, rect) in file.iter().enumerate() {
        assert_eq!(rect.width(), FILE_BUTTON_WIDTH_DIP.0, "{i}");
        assert_eq!(rect.top, top);
        assert_eq!(rect.height(), COMMAND_BUTTON_HEIGHT_DIP);
        if i > 0 {
            assert_eq!(rect.left - file[i - 1].right, FILE_BUTTON_GAP_DIP, "{i}");
        }
    }
    let view = layout.menus[0].unwrap();
    assert_eq!(
        view.left - file[FILE_BUTTON_COUNT - 1].right,
        COMMAND_GROUP_GAP_DIP
    );
    assert_eq!(layout.menus.len(), MENU_BUTTON_COUNT);
    for menu in layout.menus.iter().flatten() {
        assert_eq!(menu.width(), MENU_BUTTON_WIDTH_DIP.0);
    }
    let column = layout.extras[0].unwrap();
    assert_eq!(column.width(), DEBUG_EXTRAS_DIP[0]);
    assert!(
        column.left - layout.menus[MENU_BUTTON_COUNT - 1].unwrap().right >= COMMAND_PADDING_DIP
    );
    let last = layout.extras.last().unwrap().unwrap();
    assert_eq!(bar.right - last.right, COMMAND_PADDING_DIP);
}

/// 최소 창 너비 (480 DIP, 창 테두리를 넉넉히 뺀 440 DIP 클라이언트) 에서 배율과 상관없이 release 단추 11개 (파일
/// 조작 7 + 메뉴 4) 가 모두 보인다 (좁은 폭 크기). U5 [레이아웃] 단추 (마지막 메뉴) 는 뒤에서부터 감추는 규칙대로
/// 이 폭에서 감춤 (Ctrl+Alt+숫자 키는 그대로, BR-S-19).
#[test]
fn every_release_button_fits_the_minimum_window() {
    let width_dip = MIN_WINDOW_SIZE_DIP.0 - 40;
    for dpi in [96, 120, 144, 168, 192, 240, 288] {
        let bar = Rect::new(0, 0, scale(width_dip, dpi), scale(TOOLBAR_HEIGHT_DIP, dpi));
        let layout = command_bar_layout(bar, dpi, &[]);
        assert_command_bar(&layout, bar);
        assert!(layout.compact, "{dpi}");
        let shown = slots(&layout);
        let (layout_button, rest) = shown.split_last().unwrap();
        assert!(rest.iter().all(Option::is_some), "{dpi}: {layout:?}");
        assert!(layout_button.is_none(), "{dpi}: {layout:?}");
        assert_eq!(
            layout.file[0].unwrap().width(),
            scale(FILE_BUTTON_WIDTH_DIP.1, dpi)
        );
        assert_eq!(
            layout.menus[0].unwrap().width(),
            scale(MENU_BUTTON_WIDTH_DIP.1, dpi)
        );
    }
}

/// 좁아지면 debug 단추가 먼저 빠지고 (뒤에서부터 감춤), 파일 조작 · 보기 드롭다운은 남는다.
#[test]
fn narrow_bars_hide_from_the_end() {
    let bar = Rect::new(0, 0, 600, TOOLBAR_HEIGHT_DIP);
    let layout = command_bar_layout(bar, 96, &DEBUG_EXTRAS_DIP);
    assert_command_bar(&layout, bar);
    assert!(layout.compact);
    assert!(layout.file.iter().chain(&layout.menus).all(Option::is_some));
    assert_eq!(layout.extras[1], None, "검증 메뉴 단추는 감춤");
    // 아주 좁은 막대: 앞쪽 파일 조작 단추만, 나머지는 감춤 (막대 밖으로 나가지 않음).
    let tiny = Rect::new(0, 0, 100, TOOLBAR_HEIGHT_DIP);
    let layout = command_bar_layout(tiny, 96, &DEBUG_EXTRAS_DIP);
    assert_command_bar(&layout, tiny);
    assert!(layout.file[0].is_some());
    assert!(layout.menus.iter().all(Option::is_none));
    // 넓이 · 높이가 없는 막대: 모두 감춤 (패닉 없음).
    for empty in [Rect::new(0, 0, 0, 40), Rect::new(0, 0, 1200, 0)] {
        let layout = command_bar_layout(empty, 96, &DEBUG_EXTRAS_DIP);
        assert!(slots(&layout).iter().all(Option::is_none), "{empty:?}");
    }
}

/// 배율 (NFR-15): 200% 에서 크기 · 간격이 두 배, 막대 위치가 원점이 아니어도 그 안에.
#[test]
fn command_bar_scales_with_dpi_and_follows_the_bar() {
    let bar = Rect::new(10, 50, 10 + 2400, 50 + scale(TOOLBAR_HEIGHT_DIP, 192));
    let layout = command_bar_layout(bar, 192, &DEBUG_EXTRAS_DIP);
    assert_command_bar(&layout, bar);
    assert!(!layout.compact);
    let first = layout.file[0].unwrap();
    assert_eq!(first.left, 10 + scale(COMMAND_PADDING_DIP, 192));
    assert_eq!(first.width(), scale(FILE_BUTTON_WIDTH_DIP.0, 192));
    assert_eq!(first.height(), scale(COMMAND_BUTTON_HEIGHT_DIP, 192));
    let second = layout.file[1].unwrap();
    assert_eq!(second.left - first.right, scale(FILE_BUTTON_GAP_DIP, 192));
}

// ---------- U4 창 오른쪽 패널 (계획 Step C17, BR-C-38, AC-28-1) ----------

mod side_panel {
    use winder_core::preview::{DEFAULT_SIDE_WIDTH, SIDE_WIDTH_MIN};
    use winder_ui::geometry::{Rect, scale};
    use winder_ui::layout::{
        MIN_WINDOW_SIZE_DIP, SIDE_DIVIDER_DIP, main_layout, px_to_dip, reserve_side, side_width_px,
    };

    use super::{assert_tiles, input};

    /// 폭 범위 = 200 DIP ~ 창 폭 절반 (DPI 배율).
    #[test]
    fn the_side_width_stays_in_range() {
        assert_eq!(side_width_px(DEFAULT_SIDE_WIDTH, 96, 1200), 320);
        assert_eq!(side_width_px(100, 96, 1200), 200);
        assert_eq!(side_width_px(5000, 96, 1200), 600);
        assert_eq!(side_width_px(320, 144, 1800), 480);
        assert_eq!(side_width_px(100, 144, 1800), scale(200, 144));
        // 창 폭 절반이 최소보다 작으면 절반 (pane 이 남게).
        assert_eq!(side_width_px(320, 96, 300), 150);
        assert_eq!(side_width_px(320, 96, 0), 0);
        assert_eq!(SIDE_WIDTH_MIN, 200);
    }

    /// 픽셀 → DIP 반올림 (경계 끌기 결과).
    #[test]
    fn pixels_round_back_to_dips() {
        assert_eq!(px_to_dip(320, 96), 320);
        assert_eq!(px_to_dip(480, 144), 320);
        assert_eq!(px_to_dip(481, 144), 321);
        assert_eq!(px_to_dip(-5, 96), 0);
        assert_eq!(px_to_dip(300, 0), 300);
        for dip in [200, 257, 320, 999] {
            for dpi in [96, 120, 144, 192] {
                assert_eq!(px_to_dip(scale(dip, dpi), dpi), dip as u32, "{dip} @ {dpi}");
            }
        }
    }

    /// pane 1개: [pane | 경계 | 패널] 이 원래 pane 영역을 빈틈없이 나눈다.
    #[test]
    fn one_pane_and_the_panel_share_the_pane_area() {
        let mut layout = main_layout(&input(1200, 760, 96, 0, &[false]));
        let before = layout.panes[0];
        let side = reserve_side(&mut layout, 320, 96).expect("패널 자리");
        let pane = layout.panes[0];
        assert_eq!(side.panel.width(), 320);
        assert_eq!(side.divider.width(), SIDE_DIVIDER_DIP);
        assert_eq!(side.panel.right, before.area.right);
        assert_eq!(side.panel.left, side.divider.right);
        assert_eq!(pane.area.right, side.divider.left);
        assert_eq!(pane.area.left, before.area.left);
        assert_eq!(
            pane.area.width() + side.divider.width() + side.panel.width(),
            before.area.width()
        );
        assert_eq!(
            (side.panel.top, side.panel.bottom),
            (before.area.top, before.area.bottom)
        );
        assert_eq!(pane.content.right, side.divider.left);
        assert_eq!(pane.header.right, side.divider.left);
        assert_eq!(
            (pane.content.top, pane.content.bottom),
            (before.content.top, before.content.bottom)
        );
        assert_tiles(&layout, Rect::new(0, 0, 1200, 760));
        for rect in [side.panel, side.divider] {
            assert!(!rect.intersects(&layout.tree));
            assert!(!rect.intersects(&pane.area));
            assert!(!rect.intersects(&layout.status));
            assert!(!rect.intersects(&layout.toolbar));
        }
    }

    /// pane 여러 개 (U5 대비): 모든 pane 이 경계 왼쪽, 서로 겹치지 않음, 대기 띠도 함께 줄어듦.
    #[test]
    fn several_panes_shrink_left_of_the_panel() {
        let mut layout = main_layout(&input(1600, 900, 120, 1, &[true, false, false]));
        let side = reserve_side(&mut layout, 400, 120).expect("패널 자리");
        assert_eq!(side.panel.width(), scale(400, 120));
        for pane in &layout.panes {
            assert!(pane.area.right <= side.divider.left, "{pane:?}");
            assert!(pane.area.width() > 0);
            if let Some(strip) = pane.strip {
                assert!(pane.area.contains_rect(&strip));
            }
            assert!(!pane.area.intersects(&side.panel));
        }
        assert_tiles(&layout, Rect::new(0, 0, 1600, 900));
        // U5: 남은 폭으로 다시 나눔, 맨 오른쪽 pane 끝 = 경계 왼쪽 - 활성 테두리 여백.
        let right_edge = layout.panes.iter().map(|p| p.area.right).max();
        assert_eq!(right_edge, Some(side.divider.left - scale(2, 120)));
        assert_eq!(layout.pane_area.right, side.divider.left);
    }

    /// 최소 창 · 아주 작은 창: 사각형이 클라이언트 안, pane 과 겹치지 않음, 음수 크기 없음.
    #[test]
    fn small_windows_stay_valid() {
        for dpi in [96, 144, 192] {
            let (w, h) = (
                scale(MIN_WINDOW_SIZE_DIP.0, dpi),
                scale(MIN_WINDOW_SIZE_DIP.1, dpi),
            );
            for (width, height) in [(w, h), (120, 80), (1, 1)] {
                let client = Rect::new(0, 0, width, height);
                let mut layout = main_layout(&input(width, height, dpi, 2, &[false]));
                let side = reserve_side(&mut layout, 5000, dpi);
                assert_tiles(&layout, client);
                if let Some(side) = side {
                    assert!(side.panel.width() <= width / 2, "{side:?} @ {width}");
                    for rect in [side.panel, side.divider] {
                        assert!(client.contains_rect(&rect), "{rect:?} 가 {client:?} 밖");
                        assert!(rect.width() >= 0 && rect.height() >= 0);
                        assert!(!rect.intersects(&layout.tree));
                        assert!(!rect.intersects(&layout.panes[0].area));
                    }
                }
            }
        }
    }

    /// pane 이 없으면 떼지 않는다.
    #[test]
    fn no_panes_means_no_panel() {
        let mut layout = main_layout(&input(1200, 760, 96, 0, &[false]));
        layout.panes.clear();
        assert_eq!(reserve_side(&mut layout, 320, 96), None);
    }
}

/// 머리 줄 세 칸은 어떤 너비에서도 머리 줄 안에 있고 서로 겹치지 않으며 왼쪽부터 순서대로 (FR-31, AC-42-1).
#[test]
fn header_slots_stay_inside_and_never_overlap_for_any_width() {
    use winder_ui::layout::header_slots;
    for dpi_scale in [1, 2] {
        for width in (0..1600).step_by(7) {
            let area = Rect::new(37, 40, 37 + width, 40 + 32 * dpi_scale);
            let s = header_slots(
                area,
                4 * dpi_scale,
                96 * dpi_scale,
                (120 * dpi_scale, 260 * dpi_scale),
            );
            for r in [s.nav, s.address, s.search] {
                assert!(
                    r.left >= area.left && r.right <= area.right.max(area.left),
                    "{width}: {r:?}"
                );
                assert!(r.left <= r.right && r.top <= r.bottom, "{width}: {r:?}");
            }
            assert!(s.nav.right <= s.address.left, "{width}: {s:?}");
            assert!(s.address.right <= s.search.left, "{width}: {s:?}");
        }
    }
}

/// 좁은 머리 줄: 주소창이 검색창 최소 폭만큼은 남고 검색창이 먼저 준다 (E2E 재확인, 주소창 0 폭 방지).
#[test]
fn narrow_header_keeps_the_address_bar_before_the_search_box() {
    use winder_ui::layout::header_slots;
    // 머리 줄 300 px: 이동 단추 96 + 여백 뒤 주소창 120 이 먼저 확보되고 검색창은 나머지 (예전 = 주소창 0).
    let s = header_slots(Rect::new(0, 0, 300, 32), 4, 96, (120, 260));
    assert!(s.address.width() >= 120, "{s:?}");
    assert!(s.search.width() < 120, "{s:?}");
    // 넓으면 예전과 같다 (검색창 = 1/3 범위 안).
    let wide = header_slots(Rect::new(0, 0, 1200, 32), 4, 96, (120, 260));
    assert_eq!(wide.search.width(), 260);
}

/// 같은 너비면 같은 배치 (끌기 후 놓은 결과 = 새로 연 창, AC-42-2): 배치는 너비만의 함수.
#[test]
fn header_slots_depend_only_on_the_final_rect() {
    use winder_ui::layout::header_slots;
    let area = Rect::new(0, 0, 700, 32);
    let first = header_slots(area, 4, 96, (120, 260));
    let _ = header_slots(Rect::new(0, 0, 300, 32), 4, 96, (120, 260));
    assert_eq!(header_slots(area, 4, 96, (120, 260)), first);
}

/// U9 FR-37: 사이드바 너비 = 입력 너비 (pane 영역 절반까지), 숨김 (0) = 트리 폭 0 · 경계 없음 · pane 영역이
/// 왼쪽 끝부터.
#[test]
fn sidebar_width_and_hidden_state_shape_the_tree() {
    for dpi in [96, 144] {
        let wide = main_layout(&LayoutInput {
            tree_width_dip: 400,
            ..input(1600, 900, dpi, 0, &[false])
        });
        assert_eq!(wide.tree.width(), scale(400, dpi));
        assert_eq!(wide.pane_area.left, wide.tree.right);
        let divider = wide.tree_divider.expect("경계");
        assert!(divider.contains(wide.tree.right, wide.tree.top + 10));
        let hidden = main_layout(&LayoutInput {
            tree_width_dip: 0,
            ..input(1600, 900, dpi, 0, &[false])
        });
        assert_eq!(hidden.tree.width(), 0);
        assert!(hidden.tree_divider.is_none());
        assert_eq!(hidden.pane_area.left, 0);
        let narrow = main_layout(&LayoutInput {
            tree_width_dip: 480,
            ..input(600, 600, dpi, 0, &[false])
        });
        assert!(
            narrow.tree.width() <= narrow.tree.right.max(1)
                && narrow.pane_area.width() >= narrow.tree.width()
        );
    }
}
