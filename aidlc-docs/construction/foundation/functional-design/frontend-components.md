# 화면 컴포넌트 - U1 foundation

U1 종료 시 화면 = 최소 실제 창 (설계 Q1-A). 웹 API 연동 없음 (데스크톱 앱), "연동 지점" 은 셸 · 시스템 API

## 1. 화면 배치

도식 표기 (ASCII 표준상 영문): Title bar = 제목 표시줄, accent per setting = Windows 강조색 표시 설정을 따름 (BR-F-60), Notice banner = 안내 배너, hotkey path mismatch = 실행 단축키 경로 불일치, on startup = 시작 시, Toolbar = 툴바, NavTree = 폴더 트리, This PC = 내 PC, Status bar = 상태 표시줄

```text
+------------------------------------------------------------+
| Title bar: Winder - This PC  (Mica, accent per setting)    |
+------------------------------------------------------------+
| Notice banner: hotkey path mismatch (on startup, closable) |
+------------------------------------------------------------+
| Toolbar: [Column test toggle] [Verify menu - debug only]   |
+----------------+-------------------------------------------+
| NavTree        | pane 0                                    |
|  Quick access  |  - ExplorerBrowserHost (default view)     |
|  This PC       |    or                                     |
|                |  - ColumnTestPanel (1 column, Direct2D)   |
+----------------+-------------------------------------------+
| Status bar: startup n ms | item count                      |
+------------------------------------------------------------+
```

## 2. 컴포넌트 계층 · 상태

| 컴포넌트 | 부모 | 입력 (props 성격) | 자체 상태 | 발행 명령 |
| --- | --- | --- | --- | --- |
| MainWindow (C-21) | - | `WindowState` | 창 핸들, 자식 배치 사각형 | `ThemeChanged`, `DpiChanged`, `CloseRequested` |
| NoticeBanner | MainWindow | `notices` | 없음 | `NoticeDismissed(NoticeId)` |
| Toolbar | MainWindow | `pane0.content`, 빌드 종류 | 없음 | `ToggleColumnTestPanel`, `RunVerification(TvId)` |
| NavTree (C-27) | MainWindow | 루트 = 즐겨찾기 · 내 PC, `pane0.location` (선택 동기화, BR-F-81) | 셸 컨트롤 내부 상태, 마지막 클릭 · 키 입력 시각 (BR-F-80) | U1: 클릭 · 키 입력 뒤 2초 안의 선택만 pane0 기본 보기 이동, 시작 직후 자동 선택 · 같은 폴더는 무시 (BR-F-80, TV-03) |
| ExplorerBrowserHost (C-23) | MainWindow | `pane0.location` | 셸 컨트롤 내부 상태 | U1: 이동 시작 · 완료 · 실패 → `NavigationPending` · `LocationChanged` · `NavigationFailed` (pane 대기 표시, BR-F-83), 이동 완료 로그 |
| ColumnTestPanel (C-24 기초) | MainWindow | 열거 결과, 팔레트 (시스템 기본 글꼴) | 스크롤 위치, 선택 행, 편집 중 여부 | `SubmitTask` 유발 (열기 시 열거) |
| StatusBar | MainWindow | `StartupTiming`, 항목 수 | 없음 | 없음 |

- 실행 단축키 상주 프로세스 (C-18, BR-F-48) 는 창이 없어 화면 컴포넌트 없음. 설정 화면 (켜기 · 끄기 · 조합 변경 · 상태) 은 U6

## 3. 사용자 상호작용 흐름

| 흐름 | 단계 |
| --- | --- |
| 시작 | 실행 단축키 (상주 프로세스가 새 프로세스로 실행) 또는 exe 실행 → 창 (내 PC) → 상태 표시줄에 시작 시간 |
| 폴더 트리 이동 | 트리 항목 클릭 · 키 입력 → 기본 보기 해당 폴더로 이동 (BR-F-80) → 보기 이동 완료 시 트리 선택 동기화 (BR-F-81) |
| 느린 경로 이동 | 응답 없는 경로로 이동 → pane 대기 표시 (이동 시작 ~ 완료 · 실패, BR-F-83) → 다른 폴더로 이동하면 취소, 대기 중에도 창 이동 · 메뉴 조작 가능 |
| 칼럼뷰 시험 | 툴바 전환 → 현재 위치 항목을 1개 열로 표시 → 스크롤 · 방향키 선택 · F2 한글 입력 시험 → 다시 전환하면 기본 보기 |
| 우클릭 | 기본 보기 · 트리 항목 우클릭 → 대기 커서 → Windows 클래식 전체 메뉴 (타사 확장 코드 포함, NFR-03 예외) |
| 경로 불일치 배너 | 실행 단축키 자동 시작이 다른 위치의 Winder 를 가리킴 → 시작 시 표시 (BR-F-44) → 닫기 → 같은 경로 쌍은 다시 표시 안 함 |
| 검증 (debug) | 검증 메뉴 → TV 선택 → 실행 · 측정 → 결과 알림 + 보고서 갱신 |

## 4. 입력 검증

| 대상 | 규칙 |
| --- | --- |
| 칼럼뷰 시험 F2 입력 | U1 은 실제 이름 바꾸기 없음. Windows 파일 이름 금지 문자 포함 시 입력란 옆에 안내만 표시 (실제 검증 규칙은 U3) |
| 명령줄 경로 | BR-F-06, 해석은 작업 스레드 (BR-F-82) |
| 실행 단축키 조합 | BR-F-47 (U1 = 엔진 검증, 설정 화면 입력은 U6) |

## 5. 연동 지점

| 컴포넌트 | 셸 · 시스템 연동 |
| --- | --- |
| ExplorerBrowserHost | `IExplorerBrowser`, 이동 이벤트 (`OnNavigationPending` · `OnNavigationComplete` · `OnNavigationFailed`) |
| NavTree | `INameSpaceTreeControl`, 이벤트 (`OnSelectionChanged` · `OnItemClick` · `OnKeyboardInput`), 선택 동기화 (`SetItemState`) |
| 컨텍스트 메뉴 | 셸 컨텍스트 메뉴 = Windows 클래식 전체 메뉴 (ContextMenuHost, C-14), 생성 전 대기 커서 (NFR-03 예외) |
| ColumnTestPanel | 셸 열거 (C-11, 작업 스레드), 셸 아이콘 (C-11), Direct2D · DirectWrite (C-34) |
| MainWindow | DWM (Mica, 제목 표시줄 · 창 테두리 = Windows 강조색 표시 설정을 따름, BR-F-60 · 62), DPI 알림, 시스템 색 (강조색 · 고대비) 변경 알림, `WM_SETHOTKEY` 기본 처리 안 함 (BR-F-49) |
| NoticeBanner | 실행 단축키 상태 (C-18), 닫은 쌍 기억 (HKCU\Software\Winder) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | 라이트 테마 1종 (다크 제목 표시줄 · 폰트 입력 제거), 컨텍스트 메뉴 = 클래식 전체 메뉴 | 사용자 결정 2026-12-07T10:58:54Z · 11:03:47Z |
| 2026-12-07T16:03:26Z | Win+E → 실행 단축키 (경로 불일치 배너 · 시작 흐름 · 연동 지점, 상주 프로세스는 화면 없음, 조합 입력 검증), 제목 표시줄 = Windows 강조색 표시 설정, 폴더 트리 ↔ 보기 연결 (BR-F-80 · 81), 이동 대기 표시 (BR-F-83) · 느린 경로 흐름, 우클릭 대기 커서 (NFR-03 예외), 배너 닫기 명령 이름을 `NoticeDismissed(NoticeId)` 로 맞춤 | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
