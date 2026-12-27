//! Winder 화면 계층 (창 · 렌더).
//!
//! 주 창, 기본 보기 · 폴더 트리 호스팅, Direct2D · DirectWrite 렌더링을 담당한다. 그리는 색은
//! 모두 `winder-core` 의 `Palette` 에서 가져오고 (AC-25-2), 파일 열거 · 파일 I/O · 경로 해석은
//! UI 스레드에서 직접 하지 않고 작업 스레드에 맡긴다 (AC-33-4, BR-F-82).
//!
//! | 모듈 | 내용 | 계획 Step |
//! | --- | --- | --- |
//! | [`MainWindow`] (`win::app`) | 주 창 (C-21): 시작 단계 · 첫 프레임 · `ready`, 메시지 루프 (패닉 = 종료 코드 4), 명령 처리 · 화면 반영, 우편함 (LC-04), 메시지 처리 시간 감시 (LC-06), DPI · 테마 · `WM_SETHOTKEY` | M16 |
//! | `win::toolbar` · `win::banner` · `win::status` | 툴바 · 안내 배너 (`NoticeId`) · 상태 표시줄 · pane 대기 표시 띠 | M16 |
//! | `win::explorer` · `win::tree` | 기본 보기 (C-23, `IExplorerBrowser`) · 폴더 트리 (C-27, `INameSpaceTreeControl`), 트리 ↔ 보기 (BR-F-80 · 81). U2: 보기 상태 적용 · 되읽기, 이름 필터, zip 기본 동작, `EnumDone`, 교체 보기 해제 순서, 트리 루트 (즐겨찾기 · 내 PC) · 따라가기 | M17 · N17 · N18 |
//! | [`RenderContext`] · [`IconCache`] (`win::render` · `win::icons`) · `win::column` | Direct2D · DirectWrite (C-34, LC-09), 아이콘 비트맵 LRU 512 (LC-10), 칼럼뷰 시험 패널 (C-24 기초) | M18 |
//! | [`geometry`] · [`layout`] · [`rows`] · [`lru`] · [`watchdog`] · [`mailbox`] · [`nav`] | 순수 계산 (배치 · 가시 행 · LRU · 감시 판정 · 우편함 · 트리 선택 판정, U2: 교체된 보기 해제 계획 `retire_plan` · 되읽기 병합 · 트리 따라가기 경로 관계), `tests/` 시험 대상 | M19 · N16 |
//! | [`ids`] | 고정 창 클래스 이름 `Winder.<Component>` · 컨트롤 ID `IDC_<COMPONENT>_<ROLE>` | M16 ~ M18 |
//! | [`crumbs`] · [`keys`] | 주소창 breadcrumb 폭 맞춤 (BR-N-07), 키 · 포커스 → 단축키 표 맥락 · 명령 (BR-N-51 ~ 55) | N16 |
//! | `win::address` · `win::search_box` · `win::nav_buttons` · `win::watcher` | 주소창 · 검색창 · 이동 버튼 (pane 머리 줄), 셸 변경 알림 (LC-19) | N19 · N20 |
//! | [`column_layout`] · [`thumbs`] | U4 순수 계산: 칼럼뷰 열 x 범위 · 자동 스크롤 · 너비 범위 (UC), 썸네일 캐시 LRU (LC-42, UP) | C13 · C16 |
//! | `win::column` (+ `paint` · `graphics` · `input`) · `win::preview_host` · `win::side_panel` · `win::details` | U4 칼럼뷰 창 (C-24) · 그래픽 장치 (LC-37), 미리보기 자리 (LC-39 화면 쪽), 오른쪽 패널 (LC-44) · 세부 정보 (C-26). 주 창 연결 줄 = `win/app.rs` 끝 절 "U4 (계획 Step C12)" | C12 ~ C17 |
//!
//! `unsafe` 는 창 · 렌더 경계 (`win` 모듈) 에만, 블록마다 `// SAFETY:` 주석 (workspace lint).

pub mod column_layout;
pub mod crumbs;
pub mod geometry;
pub mod ids;
pub mod keys;
pub mod layout;
pub mod lru;
pub mod mailbox;
pub mod nav;
pub mod read_queue;
pub mod rows;
pub mod thumbs;
pub mod watchdog;

mod win;

pub use win::app::folder_measure::{
    FilterStats, FolderDriver, FolderObserver, FolderPoint, take_filter_stats,
};
// U3 조작 측정 (`--measure-ops`, LC-33, 트랙 D): 모듈 전체를 내보내 새 공개 항목도 이 파일 수정 없이 보이게.
pub use win::app::ops_measure::{self, OpsObserver};
// U4 칼럼뷰 측정 (`--measure-folder column*`, LC-45, 트랙 D): 모듈 전체를 내보내 새 공개 항목도 이 파일 수정 없이 보이게.
pub use win::app::column_measure::{self, ColumnPoint, GraphicsPath};
/// U5 분할 측정 (LC-52).
pub use win::app::split_measure;
pub use win::app::{
    MainWindow, MainWindowConfig, RunOutcome, StartupClock, StartupObserver, StartupReport,
    UiHandle,
};
pub use win::icons::{IconBitmap, IconCache, IconKey};
#[cfg(debug_assertions)]
pub use win::probe::arm_callback_panic;
pub use win::probe::{UiSnapshot, show_alert};
pub use win::render::{DrawOutcome, RenderContext};
