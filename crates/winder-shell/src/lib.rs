//! Winder 시스템 연동 계층 (Win32 · COM).
//!
//! `winder-core` 의 포트 (trait) 를 Windows API 로 구현한다. `unsafe` 는 이 crate 와
//! `winder-ui` 의 창 · 렌더 경계에만 두고, 블록마다 `// SAFETY:` 주석을 단다 (workspace lint).
//! 파일 열거 · 파일 조작 · 경로 해석처럼 UI 스레드에서 금지된 호출은 작업 스레드 모듈 (파일 첫
//! 15줄에 작업 스레드 표시가 있는 모듈: [`shell_tasks`], [`recycle`], [`search`], [`fileop`], U4 [`column_enum`] ·
//! [`preview_info`] · [`details`] · [`preview`] (전용 미리보기 스레드)) 에만 둔다 (AC-33-4, BR-F-82, `tools/check.ps1`).
//! 미리보기 처리기 생성 · 호출은 [`preview`] (`check:preview-module`) 에만, 생성은 프로세스 밖만 (U4 BR-C-36).
//!
//! | 모듈 | 내용 | 계획 Step |
//! | --- | --- | --- |
//! | [`boundary`] | 오류 경계 (`guard` · `guard_callback`), 패닉 훅, HRESULT → `AppError` | M10 |
//! | [`com`] | COM 아파트 RAII (STA · OLE) | M10 |
//! | [`system`] | OS 버전 (`RtlGetVersion`), 경로 (`%LOCALAPPDATA%\Winder`, exe), 시각, 새 창 실행 (Ctrl+N) | M10, N13 |
//! | [`log`] | Logger (줄마다 열고 닫기, 순환 뮤텍스, 실패 쉼), 기록 매크로 | M11 |
//! | [`sync`] | 커널 개체 핸들, 이름 있는 뮤텍스, 메시지를 처리하며 기다리기 | M11 · M12 |
//! | [`pidl`] | PIDL (`ItemId`) 소유 · 변환, 앞부분 · 상위 · 표시 이름 | M12, N11 |
//! | [`task`] | TaskRunner (STA 작업 스레드 · 막힘 교체 · 300ms `TaskSlow`), 파일 조작 스레드 (조작마다 1개) | M12, O7 |
//! | [`shell_tasks`] | 작업 스레드 셸 작업: 열거 · 아이콘 · 경로 해석 (기준 위치 · 파일 결과), 위치 설명, 하위 폴더, 존재하는 상위, 드라이브 종류, 폴더 능력 (`FolderCaps`), `ShellTaskHandler` | M12, N11, O8 |
//! | [`search`] | 작업 스레드 색인 검색 준비 (검색어 해석 · 검색 결과 위치 · 색인 범위, LC-18) | N12 |
//! | [`recycle`] | 휴지통 삭제 (Windows 확인 설정 따름) · 복원 (파일 조작 스레드) | M13, O7 |
//! | [`registry`] | HKCU `RegistryPort` | M13 |
//! | [`agent`] | 실행 단축키 상주 프로세스 (`AgentPort` 실제 구현, 상주 실행 모드) | M13 |
//! | [`hotkey`] | 실행 단축키 켜기 · 끄기 · 상태 묶음 (`LaunchHotkey`) | M13 |
//! | [`display`] | 표시 옵션 (숨긴 항목 · 파일 확장명 · 보호된 시스템 파일) 읽기 · 쓰기 (`SHGetSetSettings`) | N13 |
//! | [`theme`] | 강조색 · 제목 표시줄 강조색 설정 · 고대비 · 시스템 색 | M13 |
//! | [`metrics`] | 메모리 (`PrivateWorkingSetSize`) · 프로세스 시작 후 시간 | M13 |
//! | [`menu`] | 클래식 전체 컨텍스트 메뉴 호스트, 앱 처리 동사, 속성 창 | M13, O8 |
//! | [`probe`] | 기술 검증 · 측정 보조 (UI 응답 확인, DWM 속성, 창 · 프로세스, 합성 입력, 메뉴 요약, 패닉 주입) | M21, O7 |
//! | [`fileop`] | U3 파일 조작 실행기 · 진행 알림 · 휴지통 확인 설정 (파일 조작 스레드) | O2 골격, O7 |
//! | [`clipboard`] | U3 셸 데이터 객체 (U4 K-18: 셸 항목 배열 경로) · 클립보드 쓰기 · 확정 · 형식 조회 | O2 골격, O8, C7 |
//! | [`dragdrop`] | U3 Winder 화면 드롭 대상 · 드래그 시작 | O2 골격, O8 |
//! | [`keepalive`] | U3 셸 프로세스 참조 (창 닫기 중 작업 유지) | O2 골격, O8 |
//! | [`column_enum`] | U4 칼럼뷰 열 열거 (크기 · 날짜 · 유형 · 종류 · 정렬 조각 · 폴더 능력) · 기본 동사 실행 (작업 스레드) | C2 골격, C7 |
//! | [`preview`] | U4 미리보기 STA 스레드 · 자리 창 · 처리기 (프로세스 밖 생성만, `check:preview-module`) · 호출 취소 · 오류 주입 | C2 골격, C8 |
//! | [`preview_info`] | U4 미리보기 정보 · 썸네일 픽셀 (작업 스레드) | C2 골격, C8 |
//! | [`details`] | U4 세부 정보 속성 목록 (작업 스레드) | C2 골격, C8 |

pub mod agent;
pub mod boundary;
pub mod clipboard;
pub mod column_enum;
pub mod com;
pub mod details;
pub mod display;
pub mod dragdrop;
pub mod fileop;
pub mod hotkey;
pub mod keepalive;
pub mod known;
pub mod log;
pub mod menu;
pub mod metrics;
pub mod pidl;
pub mod preview;
pub mod preview_info;
pub mod probe;
pub mod quick_access;
pub mod recycle;
pub mod registry;
pub mod scan;
pub mod search;
pub mod settings;
pub mod shell_tasks;
pub mod sync;
pub mod system;
pub mod task;
pub mod theme;
pub mod updater;
pub mod win_e;
