//! 자동화 식별자 (계획 1절 "자동화 친화" 규칙): 고정 창 클래스 이름 `Winder.<Component>` 와 컨트롤 ID
//! `IDC_<COMPONENT>_<ROLE>`. UI Automation · `FindWindowEx` 시험이 기대므로 값을 바꾸지 않는다.
//!
//! 기본 보기 (`IExplorerBrowser`) · 폴더 트리 (`INameSpaceTreeControl`) 창은 셸이 만들어 ID 가 없다.

/// 주 창 (C-21 MainWindow).
pub const CLASS_MAIN_WINDOW: &str = "Winder.MainWindow";
/// 툴바 (명령 모음 · debug 검증 메뉴 단추를 담는 창).
pub const CLASS_TOOLBAR: &str = "Winder.Toolbar";
/// 안내 배너 (NoticeBanner).
pub const CLASS_NOTICE_BANNER: &str = "Winder.NoticeBanner";
/// 상태 표시줄 (StatusBar).
pub const CLASS_STATUS_BAR: &str = "Winder.StatusBar";
/// pane 대기 표시 띠 (BR-F-83 · 82).
pub const CLASS_PANE_STATUS: &str = "Winder.PaneStatus";

/// pane 이동 버튼 묶음 (C-22 NavButtons: 뒤로 · 앞으로 · 위로 · 새로 고침 ↔ 중지, U2).
pub const CLASS_NAV_BUTTONS: &str = "Winder.NavButtons";
/// 주소창 (C-28 AddressBar: breadcrumb 표시 · 편집, U2).
pub const CLASS_ADDRESS_BAR: &str = "Winder.AddressBar";
/// 검색창 (C-29 SearchBox: 이름 필터 · 색인 검색, U2).
pub const CLASS_SEARCH_BOX: &str = "Winder.SearchBox";
/// 주소 자동 완성 목록 (CompletionList, 소유 팝업 창, U2).
pub const CLASS_COMPLETION_LIST: &str = "Winder.CompletionList";

/// U4 칼럼뷰 창 (C-24 ColumnView, pane 마다 1개, 계획 Step C12 · C13).
pub const CLASS_COLUMN_VIEW: &str = "Winder.ColumnView";
/// U4 창 오른쪽 패널 (미리보기 창 · 세부 정보 창, 창당 1개, LC-44).
pub const CLASS_SIDE_PANEL: &str = "Winder.SidePanel";
/// U4 오른쪽 패널 경계 (끌어서 폭 조절, BR-C-38).
pub const CLASS_SIDE_DIVIDER: &str = "Winder.SideDivider";
/// U4 미리보기 처리기 자리 창 (LC-39). 등록 · 생성은 `winder_shell::preview` 미리보기 스레드가 한다 (같은 문자열).
pub const CLASS_PREVIEW_SLOT: &str = "Winder.PreviewSlot";

/// 모든 창 클래스 이름.
pub const CLASS_NAMES: [&str; 13] = [
    CLASS_MAIN_WINDOW,
    CLASS_TOOLBAR,
    CLASS_NOTICE_BANNER,
    CLASS_STATUS_BAR,
    CLASS_PANE_STATUS,
    CLASS_NAV_BUTTONS,
    CLASS_ADDRESS_BAR,
    CLASS_SEARCH_BOX,
    CLASS_COMPLETION_LIST,
    CLASS_COLUMN_VIEW,
    CLASS_SIDE_PANEL,
    CLASS_SIDE_DIVIDER,
    CLASS_PREVIEW_SLOT,
];

/// 툴바 창.
pub const IDC_TOOLBAR_HOST: u16 = 100;
/// 안내 배너 창.
pub const IDC_BANNER_HOST: u16 = 101;
/// 상태 표시줄 창.
pub const IDC_STATUS_BAR: u16 = 102;
/// pane 대기 표시 띠 (pane n = 이 값 + n).
pub const IDC_PANE_STATUS_FIRST: u16 = 110;
/// 툴바: 검증 메뉴 단추 (debug 빌드만, `RunVerification`).
pub const IDC_TOOLBAR_VERIFY: u16 = 201;

/// 안내 배너 닫기 단추 (배너 줄 n = 이 값 + n, `NoticeDismissed`).
pub const IDC_BANNER_CLOSE_FIRST: u16 = 300;
/// U6 안내 배너 동작 단추 (배너 줄 n = 이 값 + n, `NoticeAction`).
pub const IDC_BANNER_ACTION_FIRST: u16 = 310;

/// 검증 메뉴: TV 항목 (`TvId::ALL` 순번 n = 이 값 + n, debug).
pub const IDC_VERIFY_MENU_FIRST: u16 = 500;
/// 검증 메뉴: 시험용 팔레트 전환 (TV-05 팔레트 교체 확인, debug).
pub const IDC_VERIFY_MENU_PALETTE: u16 = 520;

// ---------- U2 입력 (계획 Step N19 · N20): pane 머리 줄 · 명령 모음 ----------

/// pane 이동 버튼 묶음 창 (pane n = 이 값 + n).
pub const IDC_NAV_BUTTONS_FIRST: u16 = 130;
/// 주소창 창 (pane n = 이 값 + n).
pub const IDC_ADDRESS_BAR_FIRST: u16 = 140;
/// 검색창 창 (pane n = 이 값 + n).
pub const IDC_SEARCH_BOX_FIRST: u16 = 150;

/// 명령 모음: 보기 메뉴 단추 (`SetViewMode`).
pub const IDC_TOOLBAR_VIEW: u16 = 202;
/// 명령 모음: 정렬 메뉴 단추 (`SetSort`).
pub const IDC_TOOLBAR_SORT: u16 = 203;
/// 명령 모음: 그룹 메뉴 단추 (`SetGroup`).
pub const IDC_TOOLBAR_GROUP: u16 = 204;
/// 명령 모음: 표시 메뉴 단추 (`ToggleDisplayOption`).
pub const IDC_TOOLBAR_SHOW: u16 = 205;
/// 명령 모음: 레이아웃 메뉴 단추 (U5 `SetLayout`, BR-S-19).
pub const IDC_TOOLBAR_LAYOUT: u16 = 206;
/// 명령 모음: 설정 단추 (U6 `OpenSettings`).
pub const IDC_TOOLBAR_SETTINGS: u16 = 207;

/// 이동 버튼 (이동 버튼 묶음 창 안): 뒤로 (`GoBack`, 우클릭 = 기록 메뉴).
pub const IDC_NAV_BACK: u16 = 210;
/// 이동 버튼: 앞으로 (`GoForward`, 우클릭 = 기록 메뉴).
pub const IDC_NAV_FORWARD: u16 = 211;
/// 이동 버튼: 위로 (`GoUp`).
pub const IDC_NAV_UP: u16 = 212;
/// 이동 버튼: 새로 고침 ↔ 중지 (`Refresh` · `StopLoading`).
pub const IDC_NAV_REFRESH: u16 = 213;
/// 이동 버튼: 사이드바 고정 · 해제 (U9 FR-39).
pub const IDC_NAV_PIN: u16 = 214;

/// 주소창 편집 Edit (주소창 창 안).
pub const IDC_ADDRESS_EDIT: u16 = 230;
/// 검색창 Edit (검색창 창 안).
pub const IDC_SEARCH_EDIT: u16 = 240;

/// 명령 모음 보기 메뉴: `ViewMode::STANDARD` 순번 n = 이 값 + n (표준이 아닌 아이콘 크기 = + 8).
pub const IDC_VIEW_MENU_FIRST: u16 = 600;
/// 명령 모음 정렬 메뉴: 기준 n (`SortKey::MENU`) = + n, 다른 열 = + 4, 오름차순 = + 5, 내림차순 = + 6.
pub const IDC_SORT_MENU_FIRST: u16 = 610;
/// 명령 모음 그룹 메뉴: 없음 = + 0, 기준 n = + 1 + n, 다른 열 = + 5, 오름차순 = + 6, 내림차순 = + 7.
pub const IDC_GROUP_MENU_FIRST: u16 = 620;
/// 명령 모음 표시 메뉴: `DisplayOption::ALL` 순번 n = 이 값 + n.
pub const IDC_SHOW_MENU_FIRST: u16 = 630;
/// 명령 모음 레이아웃 메뉴 첫 항목 (U5, `LayoutKind::ALL` 순서 5개).
pub const IDC_LAYOUT_MENU_FIRST: u16 = 650;
/// 기록 메뉴 (BR-N-14): 뒤로 k 번째 = 이 값 + k - 1, 앞으로 k 번째 = 이 값 + 20 + k - 1.
pub const IDC_HISTORY_MENU_FIRST: u16 = 700;
/// 주소창 접힌 구간 메뉴 (`«`): 구간 n = 이 값 + n (최대 200개).
pub const IDC_CRUMB_OVERFLOW_MENU_FIRST: u16 = 800;
/// 주소창 구간 하위 폴더 메뉴 (BR-N-08): 항목 n = 이 값 + n (최대 [`CRUMB_MENU_MAX`] 개).
pub const IDC_CRUMB_MENU_FIRST: u16 = 10000;
/// 구간 하위 폴더 메뉴에 넣는 최대 항목 수 (메뉴 명령 ID 범위).
pub const CRUMB_MENU_MAX: u16 = 2000;

// ---------- U3 (계획 Step O12): 명령 모음 파일 조작 버튼 · 이름 편집 상자 · 숨긴 보기 · 주 창 타이머 ----------

/// 명령 모음: 새 폴더 (`NewFolderRequested`, BR-O-17).
pub const IDC_TOOLBAR_NEW_FOLDER: u16 = 250;
/// 명령 모음: 잘라내기 (`ClipboardRequested(Cut)`, BR-O-08).
pub const IDC_TOOLBAR_CUT: u16 = 251;
/// 명령 모음: 복사 (`ClipboardRequested(Copy)`, BR-O-08).
pub const IDC_TOOLBAR_COPY: u16 = 252;
/// 명령 모음: 붙여넣기 (`PasteRequested`, BR-O-09 · 10).
pub const IDC_TOOLBAR_PASTE: u16 = 253;
/// 명령 모음: 이름 바꾸기 (`RenameRequested`, BR-O-14 · 15).
pub const IDC_TOOLBAR_RENAME: u16 = 254;
/// 명령 모음: 삭제 (`FileOpRequested(Recycle)`, BR-O-11).
pub const IDC_TOOLBAR_DELETE: u16 = 255;
/// 명령 모음: 속성 (`PropertiesRequested`, BR-O-28).
pub const IDC_TOOLBAR_PROPERTIES: u16 = 256;
/// 명령 모음 파일 조작 버튼 (Windows 11 탐색기 순서, 왼쪽부터).
pub const IDC_TOOLBAR_FILE_OPS: [u16; 7] = [
    IDC_TOOLBAR_NEW_FOLDER,
    IDC_TOOLBAR_CUT,
    IDC_TOOLBAR_COPY,
    IDC_TOOLBAR_PASTE,
    IDC_TOOLBAR_RENAME,
    IDC_TOOLBAR_DELETE,
    IDC_TOOLBAR_PROPERTIES,
];

/// Winder 화면 이름 편집 상자 (C-24 NameEditBox, BR-O-15 · 16): U4 칼럼뷰 창 (U1 시험 패널의 400 · 120 ~ 123 ·
/// 툴바 200 은 C20 에서 시험 패널과 함께 삭제, 값은 다시 쓰지 않음).
pub const IDC_NAME_EDIT: u16 = 401;

/// 주 창 타이머: 닫는 중 종료 확인 (`CloseCheck::ExitConfirm`, 500ms, LC-26). U1 · U2 타이머 번호 (1 · 2 ·
/// 10 ~ 13 · 40 · 0x5701 ~ 0x5703 · 0x5801) 와 겹치지 않는 값.
pub const TIMER_CLOSE_EXIT_CONFIRM: usize = 0x5901;
/// 주 창 타이머: 닫는 중 셸 참조 Warn 확인 (`CloseCheck::RefWarn`, 30분, LC-26).
pub const TIMER_CLOSE_REF_WARN: usize = 0x5902;
/// 주 창 타이머: 조작 측정 관찰 (`--measure-ops`, LC-33, 측정 중에만).
pub const TIMER_OPS_MEASURE: usize = 0x5802;

// ---------- U4 (계획 Step C12): 칼럼뷰 창 · 오른쪽 패널 · 명령 모음 메뉴 항목 · 주 창 타이머 ----------

/// 칼럼뷰 창 (pane n = 이 값 + n).
pub const IDC_COLUMN_VIEW_FIRST: u16 = 160;
/// 창 오른쪽 패널.
pub const IDC_SIDE_PANEL: u16 = 103;
/// 창 오른쪽 패널 경계.
pub const IDC_SIDE_DIVIDER: u16 = 104;

/// 명령 모음 보기 메뉴: 칼럼 (9번째 항목, `SetViewMode(Column)`). `+ 8` = 표준이 아닌 지금 모드 자리.
pub const IDC_VIEW_MENU_COLUMN: u16 = IDC_VIEW_MENU_FIRST + 9;
/// 명령 모음 보기 메뉴의 "아이콘" (크기 4종을 묶은 줄).
pub const IDC_VIEW_MENU_ICONS: u16 = IDC_VIEW_MENU_FIRST + 10;
/// 명령 모음 표시 메뉴: 미리보기 창 (`ToggleSidePanel(Preview)`).
pub const IDC_SHOW_MENU_PREVIEW_PANE: u16 = IDC_SHOW_MENU_FIRST + 8;
/// 명령 모음 표시 메뉴: 세부 정보 창 (`ToggleSidePanel(Details)`).
pub const IDC_SHOW_MENU_DETAILS_PANE: u16 = IDC_SHOW_MENU_FIRST + 9;

/// 주 창 타이머: 미리보기 머묾 (`SchedulePreview` → 150 ms → `PreviewSettled`, 창당 1개, LC-44).
pub const TIMER_PREVIEW_SETTLE: usize = 0x5A01;
/// 주 창 타이머: 미리보기 처리기 시간 감시 (`LoadPreview` → 5 s, 이후 1 s 마다 `PreviewTimer`, LC-40).
pub const TIMER_PREVIEW_WATCH: usize = 0x5A02;
/// 주 창 타이머: 칼럼뷰 열 감시 다시 열거 (묶음 · 간격, LC-36, 트랙 UC 가 켜고 끔).
pub const TIMER_COLUMN_RESCAN: usize = 0x5A03;
/// U6 세션 지연 저장 확인 (1초 반복, LC-59).
pub const TIMER_SESSION: usize = 0x5B01;
/// U6 세션 지연 저장 만료 (1회, 첫 변경 + 2초).
pub const TIMER_SESSION_DUE: usize = 0x5B02;
/// 주 창 타이머: 기본 보기 큰 선택 이어 읽기 (`app/preview_ui.rs`, 타이머 함수 = `selection_timer`, 1 ms, 읽기가
/// 남은 동안만, NFR-03).
pub const TIMER_SELECTION_READ: usize = 0x5A10;
/// 주 창 타이머: 비운 기본 보기에 필터 결과 다시 채우기 (`app.rs` `apply_filter`, 1회용).
pub const TIMER_FILTER_REFILL: usize = 0x5A11;

/// 이름 검색 결과 정렬.
pub const TIMER_RESULTS_SORT: usize = 0x5A12;
/// 입력이 밀려 있어 미룬 pane 대기열 (`app/split_ui.rs`, 주 창 1회용).
pub const TIMER_SPLIT_JOB: usize = 0x5C01;
/// 다시 만든 보기의 스크롤 되살리기 다시 해 보기 (`app/split_ui.rs`, 주 창).
pub const TIMER_SCROLL_BACK: usize = 0x5C02;
/// 새 탭을 여는 동안 덮어 둔 그림 걷기 확인 (`app/cover.rs`, 주 창).
pub const TIMER_COVER: usize = 0x5C03;
