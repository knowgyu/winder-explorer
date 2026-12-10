# 서비스 (Services)

서비스 = 여러 컴포넌트를 묶어 하나의 사용자 기능을 완성하는 조율 단위. 모두 UI 스레드에서 `Effect` 를 받아 실행을 시작하고, 오래 걸리는 일은 TaskRunner (C-16) 로 넘긴 뒤 결과를 `Command` 로 되돌림 (단방향 상태 흐름, 설계 Q2-A)

## 공통 흐름

1. UI 컨트롤 · 단축키 · 셸 이벤트 → `Command`
2. WindowStore (C-01) `reduce` → 새 상태 + `Effect` 목록
3. MainWindow (C-21) 가 새 상태를 화면에 반영하고 `Effect` 를 해당 서비스에 전달
4. 서비스가 셸 연동 · 작업 스레드를 호출, 결과 · 실패 · 지연을 `Command` 로 UI 스레드에 전달 → 2 로 반복

## 서비스 목록

| ID | 서비스 | 책임 | 사용 컴포넌트 | 관련 스토리 |
| --- | --- | --- | --- | --- |
| S-01 | NavigationService | pane 이동 (주소창 · 트리 · 기록 · 더블클릭), 보기 모드별 이동 처리 (기본 보기 = ExplorerBrowserHost 비동기 이동, 칼럼뷰 = 열 열거 요청), 300ms 지연 시 대기 표시 · 취소, 경로 없음 · 분리된 장치 처리. 경로 해석은 작업 스레드에서만 (BR-F-82), 기본 보기 대기 표시 = 이동 시작 ~ 완료 · 실패 이벤트 (BR-F-83), 트리 ↔ 보기 연결 (BR-F-80 · 81) | C-01, C-03, C-04, C-11, C-16, C-22 ~ C-24, C-27, C-28 | US-01 ~ US-03, US-12 ~ US-14, US-18, US-30 |
| S-02 | FileOperationService | 복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더 실행 (Windows 셸 실행 취소 기록 합류, 앱 자체 기록 없음), 휴지통 복원, 실행 취소 연결 (기본 보기 = 셸 Ctrl+Z, 기본 보기가 아닌 화면은 U3 · U4 에서 확인) | C-09, C-13, C-15, C-21 | US-04 ~ US-07, US-16, US-19 |
| S-03 | ShellInteractionService | 컨텍스트 메뉴 (UI 스레드, NFR-03 예외: 생성 전 대기 커서), 속성, 연결 프로그램, 드래그앤드롭 (pane 간 · 다른 앱) | C-12, C-14, C-15, C-11 | US-08, US-09, US-16, US-19 |
| S-04 | SearchService | 이름 필터 (core 함수, UI 스레드에서 50ms 이하 유지 위해 큰 목록은 작업 스레드), 색인 검색 결과 폴더 생성 · 표시 · 취소 | C-05, C-11, C-16, C-29 | US-10, US-11 |
| S-05 | PreviewService | 미리보기 대상 선택 → 미리보기 처리기 로딩 (취소 가능), 세부 정보 표시 | C-25, C-26, C-11 | US-15, US-28, US-29 |
| S-06 | SessionService | 상태 변경 후 2초 이내 세션 저장 (디바운스), 정상 종료 시 세션 파일 삭제, 시작 시 비정상 종료 세션 감지 · 복원 제안 | C-07, C-17, C-19, C-33 | US-22, US-23 |
| S-07 | SettingsService | 설정 로드 · 검증 · 저장, 단축키 적용, 다른 창에 변경 알림 · 수신 시 다시 읽기 | C-06, C-08, C-19, C-31, C-32 | US-26, US-27 |
| S-08 | HotkeyService | 실행 단축키 켜기 · 끄기 · 조합 변경 · 상태 진단 (설정 화면에서 호출) | C-18, C-31 | US-20 |
| S-09 | LifecycleService | 프로세스 시작 순서 (명령줄 분기: 일반 창 · 실행 단축키 상주 실행 모드 · `--hotkey-off`), 새 창 = 새 프로세스 실행 (Ctrl+N · 실행 단축키), OS 버전 확인, 로그 · 패닉 훅, 종료 처리 | C-17, C-18, C-20, C-33 | US-21, US-31 ~ US-34 |

## 주요 상호작용

### 실행 단축키 → 창 표시 (US-21, US-22, US-23, NFR-01)
1. 실행 단축키 상주 프로세스 (C-18 상주 실행 모드, 켠 경우 로그온 시 HKCU Run 값으로 자동 시작, 사용자 세션당 1개) 가 `WM_HOTKEY` 를 받을 때마다 현재 exe 를 새 프로세스로 실행 (`CreateProcess` + `AllowSetForegroundWindow`, 창이 이미 있어도 새 프로세스, BR-F-48) → AppHost (C-33). exe 직접 실행도 2 부터 같음
2. Logger 초기화 → OS 빌드 확인 → COM 초기화 (STA) → 설정 로드 (C-06, C-19)
3. 비정상 종료 세션 확인 (C-17 생존 확인) → 있으면 복원 제안 (창 표시 후 비동기 질문, 첫 프레임을 막지 않음)
4. WindowStore 초기 상태 (시작 위치 = 설정값, 레이아웃 = 마지막 사용값) → MainWindow 생성 · 첫 프레임 → 이후 pane 내용 로딩. 주 창은 `WM_SETHOTKEY` 를 기본 처리하지 않음 (다음 입력도 새 프로세스, BR-F-49)

### 칼럼뷰 폴더 선택 (US-13, NFR-05)
1. ColumnView 클릭 · 키 → `Command::ColumnSelect`
2. `reduce` → ColumnModel 오른쪽 열 교체 → `Effect::Enumerate(column, location)` (+ 파일이면 `Effect::Preview`)
3. NavigationService → TaskRunner 에서 ShellGateway `enumerate` (같은 열 key `Column(pane, ColumnId)` 의 이전 열거는 대체, 닫히는 오른쪽 열 열거는 취소, U4 BR-C-06 · NFR Design Q3-A)
4. 결과 묶음 → `Command::ColumnItems` → 화면 갱신 (첫 묶음 즉시 표시)

### 느린 경로 (US-30, NFR-03, NFR-06)
1. 경로 해석 (주소창 입력, 세션 복원 경로, 명령줄 경로) 은 UI 스레드에서 하지 않음: 작업 스레드에서 해석 · 도달성 확인 후 성공한 항목 (PIDL) 만 보기 · 트리에 전달 (BR-F-82)
2. 해석 · 열거 작업 제출 시 `on_slow(300ms)` 등록
3. 300ms 안에 첫 결과 없음 → `Command::PaneLoading` → 해당 pane 만 대기 표시, 다른 pane 은 영향 없음
4. 기본 보기 이동 · 트리 펼치기는 비동기: pane 대기 표시 = 이동 시작 (`OnNavigationPending`) 부터 완료 · 실패 이벤트까지 (BR-F-83)
5. 사용자 취소 · 다른 경로 이동 → `cancel` → 늦게 온 결과는 버림 (작업 세대 번호 비교). 기본 보기 이동의 취소 = 다른 폴더로 이동 (BR-F-83)
6. 셸 컨텍스트 메뉴 생성 · 실행은 UI 스레드에서 (타사 확장 코드 포함, NFR-03 예외): 생성 전 대기 커서 표시

### 실행 취소 (US-07, FR-03)
1. Winder 의 파일 조작은 Windows 셸 실행 취소 기록에 합류 (휴지통 삭제 = `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, BR-F-50). 앱 자체 기록 없음 (S7 재합의)
2. 기본 보기에서 Ctrl+Z → 기본 보기가 가속키 (`TranslateAcceleratorIO`) 로 받아 셸 기록에서 되돌림 (기본 보기 안 조작 · Winder 조작 공통). 기록 범위 · 건수는 셸이 정함 (U3 에서 실측), 사용자 세션 단위로 탐색기 · 다른 Winder 창과 공유 예상 (미시험)
3. 칼럼뷰 등 기본 보기가 아닌 화면의 실행 취소 · 다시 실행 = 셸 명령 `Windows.undo` · `Windows.redo` 직접 실행 (U3 O18 실측 확정 `UndoMethod::ShellCommand`, U4 BR-C-46, FR-09)
4. 휴지통 삭제 복원 (`restore_from_recycle_bin`) = 휴지통 목록에서 기록된 $R 경로와 같은 항목을 찾아 `undelete` (BR-F-51)

### 설정 변경 전파 (AC-24-1, AC-25-1)
1. SettingsDialog 확인 → SettingsService 저장 (원자적) → 자기 창 적용
2. InstanceNotifier 가 같은 앱의 다른 창에 알림 → 각 창이 설정을 다시 읽어 적용
