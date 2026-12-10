# Unit of Work

## 분해 원칙

| 항목 | 결정 | 출처 |
| --- | --- | --- |
| 배포 모델 | 모놀리스 (portable exe 1개). unit = 개발 순서 단위 (Module 묶음) | unit-of-work-plan.md |
| 분할 기준 | 기능 수직 분할: unit 마다 core · shell · ui 를 함께 만들어 unit 종료 시 실행 확인 가능 | Q1-A |
| 진행 순서 | foundation → navigation → file-operations → column-view → split-view → settings-session | Q2-A |
| foundation 코드 | 최종 구조를 따르는 기반 코드로 유지 | Q3-A |
| 앱 이름 | Winder (`winder.exe`, `winder-*` crate, `%APPDATA%\Winder`, `%LOCALAPPDATA%\Winder`) | Q4-X |
| 완료 기준 (공통) | 실행 가능한 exe + 해당 스토리 자동 테스트 통과 + 수동 확인 목록 통과 + 성능 회귀 확인 (창 표시 300ms, UI 스레드 단일 작업 50ms) | Q6-A |

## 코드 구성 전략 (Greenfield)

작업 공간 루트에 Cargo workspace (Q5-A). 애플리케이션 코드는 루트에만, `aidlc-docs/` 에는 문서만

```text
self-pjt/
+-- Cargo.toml              (workspace 정의, 공통 설정)
+-- crates/
|   +-- winder-core/        (순수 로직, Windows 의존 없음)
|   |   +-- src/
|   |   +-- tests/          (예시 기반 테스트 + 속성 기반 테스트, 파일 이름으로 구분)
|   +-- winder-shell/       (Win32 · COM 셸 연동, unsafe 격리)
|   |   +-- src/
|   |   +-- tests/
|   +-- winder-ui/          (창 · 컨트롤 · Direct2D 렌더링)
|   |   +-- src/
|   +-- winder-app/         (진입점, 실행 파일 winder.exe)
|       +-- src/
+-- tools/                  (성능 측정 · 수동 확인 보조 도구)
+-- aidlc-docs/             (문서 전용)
```

- 각 unit 은 위 crate 에 모듈을 추가하는 방식으로 진행. unit 별 디렉터리를 따로 만들지 않음
- 테스트 구분 (PBT-10 대비): 예시 기반 = `tests/<주제>.rs`, 속성 기반 = `tests/<주제>_prop.rs`

## Unit 목록

### U1 foundation
- **목적**: 위험 항목 기술 검증 (TV-01 ~ TV-06) + 이후 unit 이 올라설 뼈대
- **포함 컴포넌트**: C-33 AppHost (시작 순서), C-21 MainWindow (최소), C-01 WindowStore (Command · Effect 골격), C-12 ErrorBoundary, C-20 Logger, C-16 TaskRunner, C-17 SystemPaths, C-18 LaunchHotkey (실행 단축키 엔진: 상주 실행 모드 · Run 값 백업 · 원복), C-23 ExplorerBrowserHost (최소), C-27 NavTree (최소), C-14 ContextMenuHost (최소), C-34 RenderContext, C-24 ColumnView (기초: 1개 열 렌더링 · 스크롤 · 이름 편집 시험), C-13 FileOperations (휴지통 삭제 · 복원만), C-30 ThemeManager (완성: 라이트 팔레트 · 강조색 · 고대비 · Mica)
- **책임**: 4 crate workspace 생성, 프로세스 시작 · 오류 경계 · 로그 · 작업 스레드 기반, 기술 검증 결과 보고서 작성
- **완료 기준 (추가)**: TV-01 ~ TV-06 결과 보고 (`aidlc-docs/construction/foundation/` 아래) + 결과에 따른 설계 · 요구사항 재합의 필요 여부 사용자 확인

### U2 navigation
- **목적**: 단일 pane 으로 기본 탐색기처럼 이동 · 보기 · 검색
- **포함 컴포넌트**: C-01 WindowStore (확장), C-03 PaneModel, C-05 ItemModel, C-08 Keymap (기본 단축키), C-10 Strings, C-11 ShellGateway, C-22 PaneView (1개), C-23 ExplorerBrowserHost (완성), C-27 NavTree (완성), C-28 AddressBar, C-29 SearchBox
- **책임**: 주소창 · 기록 · 트리 · 보기 모드 · 정렬 · 표시 옵션, 이름 필터 · 색인 검색, zip, 느린 경로 대기 · 취소 (U1 에서 구현한 트리 ↔ 보기 연결 · 경로 해석 작업 스레드 · 비동기 이동 대기 표시 규칙 BR-F-80 ~ 83 을 이어받음)

### U3 file-operations
- **목적**: 파일 조작 · 실행 취소 · 셸 상호작용 완성 (기본 보기 기준)
- **포함 컴포넌트**: C-09 UndoJournal, C-13 FileOperations (완성), C-14 ContextMenuHost (완성), C-15 DragDrop
- **책임**: 복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더, 실행 취소 (Windows 셸 실행 취소 기록 합류: 기록 범위 · 건수 실측 문서화, 기본 보기가 아닌 화면의 호출 방법은 debug 칼럼뷰 시험 패널로 확인해 U4 입력으로 넘김), 컨텍스트 메뉴 · 속성 · 연결 프로그램, 다른 앱과 드래그앤드롭

### U4 column-view
- **목적**: Finder 스타일 칼럼뷰 완성 + 미리보기 · 세부 정보
- **포함 컴포넌트**: C-04 ColumnModel, C-24 ColumnView (완성), C-25 PreviewPane, C-26 DetailsPane, C-34 RenderContext (확장)
- **책임**: 열 교체 규칙, 가상화 · 가로 스크롤 · 열 너비, 키보드 · 입력 검색, 미리보기 열, 칼럼뷰 안 파일 조작 · 메뉴 · 드래그 (U3 재사용, 칼럼뷰의 셸 실행 취소 호출 방법 확인 FR-09), 미리보기 창 · 세부 정보 창

### U5 split-view
- **목적**: 1 ~ 4 분할과 pane 별 독립 작업
- **포함 컴포넌트**: C-02 LayoutModel, C-22 PaneView (여러 개 · 활성 표시), C-21 MainWindow (레이아웃 · 경계), C-08 Keymap (pane 포커스 · 레이아웃 키)
- **책임**: 레이아웃 전환 · 경계 조절 · 숨겨진 pane 상태 보존, pane 별 주소창 · 검색창 · 기록, 공유 폴더 트리의 활성 pane 추종, pane 간 드래그 · 포커스 이동

### U6 settings-session
- **목적**: 설정 · 외형 · 세션으로 일상 사용 완성
- **포함 컴포넌트**: C-06 SettingsModel, C-07 SessionModel, C-19 AtomicFile, C-31 SettingsDialog, C-32 InstanceNotifier, C-08 Keymap (사용자 정의 · 충돌 검사), C-18 LaunchHotkey (설정 화면 연결 · 상태 표시)
- **책임**: TOML 설정 파일 · 손상 대체, 시작 위치, 단축키 적용과 창 간 전파, 세션 저장 (2초) · 비정상 종료 복원, 실행 단축키 설정 UI (켜기 · 끄기 · 조합 변경 · 상태)

## 2차 (P2) 백로그
- US-35 ~ US-39 는 1차 unit 에 배정하지 않음. 1차 완료 후 다음 "Using AI-DLC" 요청의 입력으로 사용 (확장 지점은 components.md)
