//! Winder 순수 로직 (Windows 의존 없음, 표준 라이브러리만).
//!
//! 상태 · 명령 · 효과 모델 (`reduce`), 오류 모델, 시작 단계 · 종료 코드, 로그 형식 · 순환 계획,
//! 작업 세대 판정 · 보기 작업 큐, 실행 단축키 엔진 (레지스트리 · 상주 프로세스 포트), 경로 정규화,
//! 휴지통 복원 대상 선택, 테마 팔레트, 검증 보고서 형식. U2: 주소 입력 분류 · 자동 완성 판정, 이동 기록,
//! 보기 상태, 이름 필터, 검색 상태, 위치 감시 판정, 단축키 표, UI 문자열 표. U3: 파일 조작 · 클립보드 ·
//! 메뉴 · 드래그 타입과 판정 (`fileop`), 실행 취소 경로 (`undo`). U4: 칼럼뷰 열 모델 (`column`), 미리보기 ·
//! 세부 정보 · 오른쪽 패널 (`preview`), 칼럼뷰 정렬 (`sort`). Windows 에 기대는 동작은
//! trait (포트) 로 두거나 작업 · 효과로 내보내고 `winder-shell` · `winder-ui` 가 실행한다.
#![forbid(unsafe_code)]

pub mod address;
pub mod column;
pub mod error;
pub mod fileop;
pub mod filter;
pub mod history;
pub mod hotkey;
pub mod jump;
pub mod keymap;
pub mod layout;
pub mod log;
pub mod os;
pub mod path;
pub mod placement;
pub mod preview;
pub mod recycle;
pub mod search;
pub mod session;
pub mod settings;
pub mod sidebar;
pub mod sort;
pub mod startup;
pub mod state;
pub mod strings;
pub mod task;
pub mod theme;
pub mod toml_lite;
pub mod undo;
pub mod update;
pub mod verify;
pub mod view;
pub mod watch;

pub use error::{AppError, AppResult, ErrorKind};
