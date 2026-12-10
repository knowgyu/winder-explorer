# 화면 컴포넌트 - U2 navigation

U2 종료 시 화면 = 단일 pane 으로 기본 탐색기처럼 이동 · 보기 · 검색하는 실제 창. 웹 API 연동 없음 (데스크톱 앱), "연동 지점" 은 셸 · 시스템 API. 문구는 모두 Strings (C-10) 키로 표시 (BR-N-57)

## 1. 화면 배치

도식 표기 (ASCII 표준상 영문): Title bar = 제목 표시줄, Notice banner = 안내 배너, Command bar = 명령 모음 (활성 pane 대상), View / Sort / Group / Show = 보기 · 정렬 · 그룹 · 표시 (숨긴 항목 · 파일 확장명), NavTree = 폴더 트리, Quick access = 즐겨찾기, This PC = 내 PC, pane header = pane 머리 줄, `[<][>][^][R]` = 뒤로 · 앞으로 · 위로 · 새로 고침 (대기 중 = 중지), Srch = 검색창, wait strip = 대기 표시 띠, default view = 기본 보기, Status bar = 상태 표시줄

```text
+------------------------------------------------------------+
| Title bar: Winder - <location>  (Mica, accent per setting) |
+------------------------------------------------------------+
| Notice banner: path not found / not indexed / ...      [x] |
+------------------------------------------------------------+
| Command bar: [View v] [Sort v] [Group v] [Show v]          |
+----------------+-------------------------------------------+
| NavTree        | pane 0 header                             |
|  Quick access  | [<][>][^][R] This PC > C: > Work > [Srch] |
|  This PC       +-------------------------------------------+
|   C:           | wait strip (after 300 ms, this pane only) |
|    Work        | ExplorerBrowserHost (default view)        |
|                |  folder / filter / search results / zip   |
|                | ColumnTestPanel (debug build only)        |
+----------------+-------------------------------------------+
| Status bar: n items | n selected | filter: n of m          |
+------------------------------------------------------------+
```

- 주소창 · 검색창 · 이동 버튼은 pane 머리 줄에 둠 (FR-11 "pane 마다 1개", C-22). 명령 모음 · 폴더 트리는 창 전체에 1개이며 활성 pane 대상 (U2 = pane 0)
- 칼럼뷰 시험 패널 · 검증 메뉴는 debug 빌드에만 (release 명령 모음에 없음)

## 2. 컴포넌트 계층 · 상태

| 컴포넌트 | 부모 | 입력 (props 성격) | 자체 상태 | 발행 명령 |
| --- | --- | --- | --- | --- |
| MainWindow (C-21) | - | `WindowState` | 창 핸들, 자식 배치, 포커스 영역 (F6 순환), 키 처리 (`Keymap`) | `CloseRequested`, `NewWindowRequested`, `DisplayOptionsChanged` (설정 변경 알림), U1 명령 |
| NoticeBanner | MainWindow | `notices` (U2 추가: `PathNotFound`, `NotIndexed`, `LocationGone`) | 없음 | `NoticeDismissed(NoticeId)` |
| CommandBar | MainWindow | 활성 pane `view`, `display` | 열린 드롭다운 | `SetViewMode`, `SetSort`, `SetGroup`, `ToggleDisplayOption` (BR-N-22 · 23 · 25) |
| NavTree (C-27) | MainWindow | 루트 = 즐겨찾기 · 내 PC, `display`, `SyncTree` 대상 | 마지막 클릭 · 키 입력 시각 (BR-F-80), 따라가기 세대 (BR-N-42) | `NavigateRequested(활성 pane, item)` |
| PaneView (C-22) | MainWindow | `PaneModel` | 배치 사각형, 대기 표시 타이머 (300ms) | - (자식 컨테이너) |
| NavButtons | PaneView | `history` 길이, `wait(pane)` (BR-N-17) | 없음 | `GoBack`, `GoForward`, `GoUp`, `Refresh`, `StopLoading` |
| HistoryMenu | NavButtons | `history.back` · `forward` 최근 20개 | 열림 여부 | `HistoryJump(pane, ±k)` (BR-N-14) |
| AddressBar (C-28) | PaneView | `address.described`, `location`, `search` (검색 결과 표시) | 모드 (표시 · 편집), 편집 시작 때 보여 준 문자열 | `AddressSubmitted`, `AddressEditChanged`, `AddressEditEnded` |
| BreadcrumbStrip | AddressBar | `Description.crumbs` | 접힌 구간 수 (폭 계산) | `NavigateRequested(prefix)`, `CrumbMenuRequested(i)` |
| CrumbMenu | BreadcrumbStrip | `CrumbMenu` 작업 결과 | 열린 구간 번호 | `NavigateRequested`, `CrumbMenuClosed` |
| CompletionList | AddressBar | `address.completion` 후보 (BR-N-09) | 선택 행 | (입력 완성은 Edit 문자열 변경, 이동은 `AddressSubmitted`) |
| SearchBox (C-29) | PaneView | `filter.text`, `search` (검색어 표시) | 입력 문자열, 150ms 타이머 | `FilterChanged`, `SearchSubmitted`, `SearchClosed` |
| WaitStrip | PaneView | `wait(pane)` (BR-N-49, BR-F-35 · 83) | 없음 | - (중지는 NavButtons · Esc) |
| ExplorerBrowserHost (C-23) | PaneView | `location`, `view`, `filter`, 보기 효과 (`Navigate` · `ApplyView` · `ApplyFilter` · `SelectItem` · `RefreshView`) | 보기 슬롯 (활성 1 + 교체 ≤ 3, BR-N-47), 적용 직후 표시 (BR-N-21) | `NavigationPending` · `LocationChanged` · `NavigationFailed`, `ViewReadBack`, `NavigateRequested` (zip, BR-N-37), `LocationVanished` · `LocationRenamed` |
| StatusBar | MainWindow | 활성 pane 항목 수 · 선택 수 · `filter` · `search`, debug = `StartupTiming` | 없음 | 없음 (BR-N-61) |
| ColumnTestPanel (C-24 기초, debug) | PaneView | U1 과 같음 | U1 과 같음 | U1 과 같음 |

## 3. 사용자 상호작용 흐름

| 흐름 | 단계 |
| --- | --- |
| 경로 입력 | Ctrl+L (또는 Alt+D · F4 · 주소창 빈 곳 클릭) → 편집 문자열 전체 선택 → 입력 (자동 완성 목록, Tab 완성) → Enter → 해석 (300ms 넘으면 대기 띠) → 폴더면 이동 · 파일이면 상위 폴더에서 선택 · 실패면 배너 + 편집 유지 (흐름 1 · 3) |
| breadcrumb | 구간 클릭 → 이동. 구간 뒤 `>` → 하위 폴더 메뉴 → 선택 → 이동 (흐름 2) |
| 뒤로 · 앞으로 · 위로 | 버튼 · Alt+← → ↑ · Backspace · 마우스 X1 · X2 → 이동. 버튼 우클릭 → 최근 위치 목록 → 선택 (흐름 5) |
| 폴더 트리 | 노드 펼치기 · 클릭 → 활성 pane 이동. 보기에서 이동하면 트리가 그 위치까지 펼쳐 선택 (흐름 11) |
| 보기 바꾸기 | 명령 모음 보기 · 정렬 · 그룹 · 표시 또는 Ctrl+Shift+1 ~ 8 · 열 머리글 · Ctrl+휠 → 즉시 반영, 다른 폴더에서도 유지 (흐름 6 · 7) |
| 이름 필터 | Ctrl+F → 입력 → 150ms 뒤 걸러진 항목, 상태 표시줄 "필터: n개 표시" → Esc · 비움 → 전체 (흐름 8) |
| 색인 검색 | 검색창 입력 → Enter → 검색 결과 (주소창 "검색 결과: q", 색인 없으면 배너) → 결과 열기 · 위치 열기 → Esc → 검색 시작 폴더로 복귀 (흐름 9) |
| zip | zip 더블클릭 · Enter → zip 안 (주소창 zip 경로) → 위로 · 뒤로로 나옴. 압축 프로그램은 우클릭 "연결 프로그램" (흐름 10) |
| 느린 경로 | 응답 없는 경로 → 300ms 뒤 대기 띠 + 새로 고침 버튼 = 중지 → 중지 · Esc · 다른 폴더 클릭 → 취소, 창 · 트리 · 메뉴는 계속 조작 가능 (흐름 12) |
| 위치 사라짐 | USB 분리 · 폴더 삭제 → 배너 → 가장 가까운 존재하는 상위 (없으면 내 PC) 로 이동 (흐름 13) |
| 새 창 · 닫기 | Ctrl+N → 현재 위치로 새 창 (새 프로세스), Ctrl+W → 창 닫기 (흐름 15) |

## 4. 입력 검증

| 대상 | 규칙 |
| --- | --- |
| 주소창 입력 | 분류 BR-N-01, 해석 BR-N-02 · 03 (작업 스레드), 실패 안내 BR-N-04 (AC-01-3). 실행 파일 · 프로그램 이름 · URL 은 실행하지 않음 |
| 자동 완성 | 후보 계산 BR-N-09 (순수), 완성 결과도 Enter 때 다시 해석. 네트워크 경로 (BR-N-62) 는 목록 없음 (입력 · 이동은 그대로) |
| 검색창 (필터) | 앞뒤 공백 제거, 빈 문자열 = 해제, 와일드카드 없음 (BR-N-27) |
| 검색창 (색인 검색) | 앞뒤 공백 제거 후 빈 문자열이면 실행 안 함, 검색어 문법 오류는 Windows 검색 결과 (빈 결과) 그대로 (BR-N-31) |
| 명령 모음 | 선택지 고정 목록 (입력값 없음) |

## 5. 연동 지점

| 컴포넌트 | 셸 · 시스템 연동 |
| --- | --- |
| ExplorerBrowserHost | `IExplorerBrowser` (보기 상태 저장 끔 옵션, 이동 · 이동 이벤트 · 보기 생성 이벤트), 보기 모드 · 아이콘 크기 · 정렬 · 그룹 설정 · 읽기 (`IFolderView2`), 항목 필터 (셸 폴더 필터), 기본 동작 가로채기 (zip, 셸 보기 호스트 콜백), 항목 선택, 새로 고침. 정확한 인터페이스 · 호출 스레드는 Code Generation 에서 확정 |
| NavTree | `INameSpaceTreeControl` (루트 추가 · 열거 플래그 (폴더 · 숨김), 펼침 · 선택 동기화 `SetItemState` · 보이게 스크롤) |
| AddressBar · CompletionList · CrumbMenu | 작업 스레드: 셸 이름 해석 (기준 폴더 포함) · 표시 이름 · 파싱 이름 · 하위 폴더 열거 (C-11) |
| SearchBox | 작업 스레드: Windows Search 검색 결과 위치 생성 · 색인 범위 확인 (C-11 `create_search_folder`) |
| CommandBar (표시) | 셸 설정 읽기 · 쓰기 (숨긴 항목 · 파일 확장명), 시스템 설정 변경 알림 (`WM_SETTINGCHANGE`) |
| ExplorerBrowserHost · MainWindow | 셸 변경 알림 (현재 폴더 삭제 · 이름 변경), 장치 변경 알림 (USB 분리) → `LocationVanished` · `LocationRenamed` |
| MainWindow | 새 프로세스 실행 (`CreateProcess` + `AllowSetForegroundWindow`, Ctrl+N), 마우스 X1 · X2 버튼, U1 연동 (DWM · DPI · 테마) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T08:46:43Z | 작성 (U2 화면 배치, 컴포넌트 16개, 상호작용 · 입력 검증 · 연동 지점) | navigation-functional-design-plan.md Q1 ~ Q14 답변 · AI 판단 항목 |
| 2026-12-08T09:11:17Z | 4절 자동 완성: 네트워크 경로는 목록 없음 (BR-N-62) | 사용자 답변 2026-12-08T09:09:08Z (NFR Design Q1-X) |
