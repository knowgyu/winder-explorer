# 화면 컴포넌트 - U4 column-view

U4 종료 시 화면 = U3 창에 칼럼뷰 (보기 모드 9번째) 와 창 오른쪽 패널 (미리보기 창 · 세부 정보 창) 이 더해진 상태. 칼럼뷰는 Winder 가 그리는 화면 (Direct2D · DirectWrite), 파일 조작 · 메뉴 · 드래그는 U3 화면 중립 부품 재사용. 웹 API 연동 없음, "연동 지점" 은 셸 · 시스템 API. 문구는 모두 Strings (C-10) 키 (BR-C-59)

## 1. 화면 배치 (U3 대비 변경분)

도식 표기 (ASCII 표준상 영문): col = 열 (folder > = 폴더 화살표, [sel] = 활성 열 선택, (sel) = 경로 선택 흐린 강조), | = 열 경계 (드래그 · 두 번 클릭), Preview column = 미리보기 열 (큰 미리보기 + 이름 · 크기 · 종류 · 수정한 날짜), Side panel = 미리보기 창 또는 세부 정보 창, <-> = 가로 스크롤

```text
+--------------------------------------------------------------------------------+
| Command bar: [New folder][Cut][Copy][Paste][Rename][Delete][Props]             |
|              [View v: ... | Column] [Sort v] [Group v (off)] [Show v: Preview, |
|              Details]                                                          |
+----------------+---------------------------------------------+-----------------+
| NavTree        | pane 0 header: [<][>][^][R] C: > Work > A   | Side panel      |
| (follows       +---------------------------------------------+ (Preview pane   |
|  current       | col 0: C:\Work | col 1: A      | Preview    |  or Details     |
|  folder)       |  (A)         > |  [b.pdf]      | column     |  pane, one per  |
|                |   B          > |   c.txt       | [ large    |  window)        |
|                |   x.txt        |               |   preview ]|                 |
|                |                |               | name, size,|                 |
|                |                |               | type, date |                 |
|                |<------------ horizontal scroll ------------>|                 |
+----------------+---------------------------------------------+-----------------+
| Status bar: n items | n selected | ops: n running                              |
+--------------------------------------------------------------------------------+
```

- 현재 폴더 = 활성 열 (위 예: 열 1 "A"), 주소창 · 트리 · 상태 표시줄이 따라감 (BR-C-01)
- 오른쪽 패널은 창당 1개, 꺼져 있으면 pane 영역이 창 오른쪽 끝까지 (BR-C-38)
- 검색 결과 화면 동안 칼럼뷰 pane 은 기본 보기 (자세히) 로 표시 (BR-C-52)

## 2. 컴포넌트 계층 · 상태 (U4 신설 · 확장)

| 컴포넌트 | 부모 | 입력 (props 성격) | 자체 상태 | 발행 명령 |
| --- | --- | --- | --- | --- |
| ColumnView (C-24 완성) | PaneView | `ColumnModel` (열 · 활성 · 너비), `DisplayOptions`, 팔레트, `GraphicsState` | 가로 위치, 열별 세로 위치, 글자 배치 캐시, 끌기 · 놓기 강조, 입력 검색 글자 수신 | `ColumnSelect` · `ColumnClear` · `ColumnMove` · `ColumnOpen` · `ColumnTypeAhead` · `ColumnSelectAll` · `ColumnResize`, `IconsNeeded`. U3 `SelectionSource` 구현 (BR-C-42) |
| ColumnList (열 1개, 그리기 단위) | ColumnView | `Column` (항목 · 선택 · 적재 상태), 활성 여부 | 보이는 행 범위 | 없음 (ColumnView 가 좌표 → 열 · 행 판별) |
| ColumnDivider (열 경계) | ColumnView | 열 너비 · 범위 (BR-C-24) | 드래그 중 너비 (Shift 여부) | `ColumnResize` |
| PreviewColumn (미리보기 열) | ColumnView | `PreviewTarget`, `PreviewInfo`, `PreviewPhase`, 처리기 자리 여부 (BR-C-40) | 썸네일 비트맵 1개 | `PreviewSettled` (150 ms 타이머) |
| PreviewHostWindow (C-25) | PreviewColumn 또는 SidePanel | 처리기 자리 (`PreviewSlot`), 대상 항목, 사각형 | 미리보기 스레드 · 자식 창 (창당 1개) | `PreviewReported` |
| SidePanel (오른쪽 패널) | MainWindow | `SidePanel`, `side_width`, 활성 pane 선택 | 경계 드래그 중 폭 | `ToggleSidePanel`, `SideWidth` |
| DetailsPane (C-26) | SidePanel | `DetailsResult` | 세로 스크롤 | 없음 (읽기 전용) |
| NameEditBox (U3, `IDC_NAME_EDIT` 401) | ColumnView | `NameEditState` (surface = `Column`) | Edit 컨트롤 (한글 IME), 금지 문자 풍선 | `RenameCommitted` |
| DropTargetAdapter · DragSourceAdapter (U3 C-15) | ColumnView | resolver (좌표 → 폴더 행 · 열 빈 공간 → 대상 폴더, `drop_allowed`) | 강조 대상, 머문 시간 (1초 열기) | `ColumnSelect` (1초 머묾), 그 밖 없음 (셸 · U3 D-2 경로 실행) |
| CommandBar (U2 · U3, 확장) | MainWindow | `view.mode`, `side_panel`, `command_states` (활성 열 `caps`) | 없음 | `SetViewMode(Column)`, `ToggleSidePanel`, U3 조작 명령 |
| StatusBar (U2, 확장) | MainWindow | 칼럼뷰면 활성 열 항목 · 선택 · 필터 수 | 없음 | 없음 |
| ColumnTestPanel (U1 · U3 debug) | - | - | - | 삭제 (BR-C-58) |

## 3. 사용자 상호작용 흐름

| 흐름 | 단계 |
| --- | --- |
| 칼럼뷰로 보기 | [보기] > 칼럼 또는 Ctrl+Shift+9 → 현재 폴더가 첫 열 (흐름 1) |
| 폴더 따라 들어가기 | 열에서 폴더 클릭 → 오른쪽에 내용 열 → 그 열 항목 클릭 (현재 폴더 = 그 열) → 다시 폴더 클릭 → 넘치면 자동 가로 스크롤 (흐름 2 · 6) |
| 다른 갈래로 바꾸기 | 앞쪽 열에서 다른 폴더 클릭 → 그 오른쪽 열이 모두 새 폴더 내용으로 바뀜 (흐름 2) |
| 키보드 | ↑ · ↓ 로 훑기 (오른쪽 열 따라 바뀜) → → 로 들어가기 → ← 로 나오기 → 글자 입력으로 이름 찾기 → Enter 로 파일 열기 (흐름 4) |
| 미리보기 | 파일 선택 → 아이콘 · 정보 즉시 → 잠시 뒤 큰 미리보기 (처리기 없으면 썸네일 · 아이콘) (흐름 3) |
| 열 너비 | 경계 드래그 (한 열), Shift+드래그 (모든 열), 두 번 클릭 (이름에 맞춤) (흐름 6) |
| 파일 조작 | Ctrl+C · X · V, F2, Delete, Ctrl+Shift+N, Ctrl+Z · Y, 우클릭 메뉴, 명령 모음 버튼 = 기본 보기와 같은 결과 (흐름 7) |
| 끌어 놓기 | 항목을 다른 열의 폴더 · 열 빈 공간 · 다른 앱으로 → Windows 규칙대로 복사 · 이동, 폴더 위 1초 머물면 그 폴더 열림 (흐름 8) |
| 미리보기 창 · 세부 정보 창 | Alt+P · Alt+Shift+P 또는 [표시] 메뉴 → 창 오른쪽 패널, 선택을 따라 갱신 (흐름 10) |

## 4. 입력 검증

| 입력 | 규칙 |
| --- | --- |
| 이름 편집 | U3 BR-O-15 · 16 그대로 (금지 문자 입력 차단 + 풍선, 빈 이름 = 변경 없음, 그 밖 무효 이름 = Windows 안내) |
| 열 너비 · 패널 폭 | 범위 밖 값은 경계값으로 (BR-C-24 · 38) |
| 입력 검색 | 제어 문자 · 조합 중 글자 무시, `WM_CHAR` 완성 글자만 (BR-C-30) |
| 놓기 대상 | 원본 항목 · 원본 열 · UNC · 원격 · 모르는 드라이브 = 대상 아님 (BR-C-47) |

## 5. 셸 · 시스템 연동 지점

| 컴포넌트 | 연동 (실행 위치) |
| --- | --- |
| ColumnView 열거 | 셸 폴더 열거 · 아이콘 인덱스 · 유형 (확장자 캐시) · `FolderCaps` (작업 스레드, `Column(pane, i)`) |
| ColumnView 감시 | 셸 변경 알림 등록 (열 폴더마다, 하위 제외, 창 감시기 LC-19 확장, UI 스레드 메시지) |
| ColumnView 그리기 | Direct2D · DirectWrite (C-34, 장치 준비 = 작업 스레드, 그리기 = UI 스레드), 셸 아이콘 → 비트맵 (BR-F-72) |
| ColumnView 열기 | 셸 기본 동사 실행 (작업 스레드, 부모 = 주 창) |
| ColumnView 메뉴 · 끌기 · 놓기 · 실행 취소 | U3 C-14 (UI 스레드, NFR-03 예외), C-15 (셸 드래그 · U3 D-2 놓기 경로), 셸 명령 `Windows.undo` · `Windows.redo` |
| PreviewColumn 정보 · 썸네일 | 셸 항목 속성 (크기 · 종류 · 날짜) · 셸 썸네일 (작업 스레드, `PreviewInfo(pane)`) |
| PreviewHostWindow | Windows 미리보기 처리기 (프로세스 밖 생성, 창당 미리보기 스레드, 오류 경계) |
| DetailsPane | Windows 속성 시스템 (파일 종류의 미리보기 세부 정보 목록, 작업 스레드 `Details`) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:25:02Z | 작성 (컴포넌트 12개 (신설 · 확장 11, 삭제 1), 흐름 9, 입력 검증, 연동 지점) | column-view-functional-design-plan.md Q1 ~ Q10 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
