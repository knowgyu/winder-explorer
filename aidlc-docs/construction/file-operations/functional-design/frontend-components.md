# 화면 컴포넌트 - U3 file-operations

U3 종료 시 화면 = U2 창에 명령 모음 파일 조작 버튼 · Winder 화면 메뉴 · 드롭 대상 · 창 닫기 중 작업 유지가 더해진 상태. 기본 보기 안 조작은 Windows 기본 기능 그대로. 웹 API 연동 없음, "연동 지점" 은 셸 · 시스템 API. 문구는 모두 Strings (C-10) 키 (BR-O-40)

## 1. 화면 배치 (U2 대비 변경분)

도식 표기 (ASCII 표준상 영문): New folder · Cut · Copy · Paste · Rename · Delete · Props = 새 폴더 · 잘라내기 · 복사 · 붙여넣기 · 이름 바꾸기 · 삭제 · 속성 버튼, crumb drop = breadcrumb 구간 드롭 강조, ops = 상태 표시줄 작업 수, Windows progress = Windows 진행률 대화상자 (Winder 가 그리지 않음)

```text
+--------------------------------------------------------------------+
| Title bar                                                          |
+--------------------------------------------------------------------+
| Notice banner: operation could not start ...                 [x]   |
+--------------------------------------------------------------------+
| Command bar: [New folder][Cut][Copy][Paste][Rename][Delete][Props] |
|              [View v] [Sort v] [Group v] [Show v]                  |
+----------------+---------------------------------------------------+
| NavTree        | pane 0 header: [<][>][^][R] C: > Work > [Srch]    |
|  (native menu, |                 ^ crumb drop target               |
|   drag if any) +---------------------------------------------------+
|                | default view (native copy / paste / rename /      |
|                |   delete / undo / menu / drag)                    |
|                | ColumnTestPanel (debug: name edit box, menu,      |
|                |   drag, undo route trial)                         |
+----------------+---------------------------------------------------+
| Status bar: n items | n selected | ops: n running                  |
+--------------------------------------------------------------------+
            [ Windows progress / conflict / confirm dialogs ]
```

- 버튼은 활성 pane 의 활성 화면 대상 (BR-O-41). 비활성 조건 = BR-O-42
- 창 닫기 중 작업이 남으면 창만 숨고 Windows 진행률 창은 남음 (BR-O-37)

## 2. 컴포넌트 계층 · 상태 (U3 신설 · 확장)

| 컴포넌트 | 부모 | 입력 (props 성격) | 자체 상태 | 발행 명령 |
| --- | --- | --- | --- | --- |
| MainWindow (C-21, 확장) | - | `WindowState.close`, `active` | 클립보드 변경 알림 등록, 프로세스 참조 객체 (`ProcessRef`) | `ClipboardChanged`, `ShellRefsChanged`, `CloseRequested`, `UndoRequested` (트리 · 명령 모음 맥락 키) |
| FileOpButtons (CommandBar 확장) | CommandBar | `command_states(...)` 결과 (BR-O-42) | 없음 | `ClipboardRequested`, `PasteRequested`, `FileOpRequested(Recycle)`, `RenameRequested`, `NewFolderRequested`, `PropertiesRequested` |
| ExplorerBrowserHost (C-23, 확장) | PaneView | U2 입력 + `SelectItems` · `BeginRename` · `ForwardUndo` 효과 | U2 와 같음 | U2 명령 + `Described(.., FolderCaps)` (9절) (도착 때 조회 결과). `SelectionSource` 구현 (선택 항목 · 현재 폴더) |
| NameEditBox (C-24 기초 확장, U4 재사용) | Winder 화면 | `NameEditState` | Edit 컨트롤 (BR-F-73), 금지 문자 안내 풍선 | `RenameCommitted` |
| ContextMenuHost (C-14) | Winder 화면 | `MenuTarget`, 소유 창 | 열린 메뉴 (하위 메뉴 메시지 전달), 대기 커서 | `MenuAppVerb`, `MenuFailed` (셸 동사는 직접 실행) |
| DropTargetAdapter (C-15) | BreadcrumbStrip, NavTree (기본 기능 없을 때), 이후 칼럼뷰 · pane | resolver (좌표 → `DropSite` → 대상 폴더) | 현재 대상 폴더의 셸 드롭 처리, 강조 중인 구간 | 없음 (셸이 실행, 효과 로그만) |
| DragSourceAdapter (C-15) | Winder 화면 | 선택 항목 | `DragSession` | 없음 |
| BreadcrumbStrip (U2, 확장) | AddressBar | U2 와 같음 | 드롭 강조 구간 | U2 명령 |
| StatusBar (U2, 확장) | MainWindow | U2 입력 + `active.winder` 수 | 없음 | 없음 ("파일 작업 {0}건 진행 중", BR-O-34) |
| ColumnTestPanel (debug, 확장) | PaneView | U1 과 같음 | U1 과 같음 | U3 시험: 편집 상자 · 메뉴 · 드래그 · 실행 취소 경로 (BR-O-22) |

## 3. 사용자 상호작용 흐름

| 흐름 | 단계 |
| --- | --- |
| 복사 · 붙여넣기 | 항목 선택 → Ctrl+C (기본 보기) 또는 [복사] → 다른 폴더 → Ctrl+V 또는 [붙여넣기] → Windows 진행률 · 충돌 대화상자 → 끝. 탐색기 · 다른 앱과도 양방향 (흐름 1 · 2) |
| 잘라내기 · 이동 | Ctrl+X 또는 [잘라내기] → 붙여넣기 → 원본 사라짐 (흐름 2) |
| 삭제 | Delete 또는 [삭제] → (Windows 설정이 켜져 있으면 확인) → 휴지통. Shift+Delete → Windows 영구 삭제 확인 (흐름 3) |
| 이름 바꾸기 | F2 또는 [이름 바꾸기] → 확장자 앞까지 선택된 편집 → Enter 확정 · Esc 취소, 금지 문자 입력 시 안내 (흐름 4) |
| 새 폴더 | Ctrl+Shift+N 또는 [새 폴더] → "새 폴더" 생성 · 선택 · 이름 편집 → Enter (흐름 5) |
| 실행 취소 | Ctrl+Z (기본 보기 · 트리 · 명령 모음 어디서든) → 직전 조작 되돌림, Ctrl+Y → 다시 실행. 되돌릴 것 없으면 변화 없음 (흐름 6) |
| 우클릭 | 항목 · 빈 공간 우클릭 → (대기 커서) → 클래식 전체 메뉴 → 폴더 열기 계열은 Winder 안에서, 그 밖은 Windows 처리. Alt+Enter → 속성 (흐름 7) |
| 드래그앤드롭 | 기본 보기 ↔ 바탕 화면 · 탐색기 · 다른 앱, breadcrumb 구간 위로 드롭 → Windows 규칙대로 복사 · 이동 (흐름 8) |
| 닫기 중 작업 | 큰 복사 중 Ctrl+W → 창 사라짐, 진행률 창 계속 → 끝나면 프로세스 종료 (흐름 9) |

## 4. 입력 검증

| 대상 | 규칙 |
| --- | --- |
| 이름 편집 상자 | 금지 문자 · 제어 문자 = 입력 단계 차단 + 안내 풍선, 확정 때 `check_name` (BR-O-15 · 16). 그 밖 무효 이름 = Windows 안내 |
| 기본 보기 이름 편집 | Windows 기본 (AC-06-2) |
| 명령 모음 버튼 | 입력값 없음, 활성 조건만 (BR-O-42) |
| 붙여넣기 | 클립보드 형식 · 대상 `accepts_paste` 판정 (BR-O-10), 데이터 해석은 셸 |

## 5. 연동 지점

| 컴포넌트 | 셸 · 시스템 연동 |
| --- | --- |
| FileOperations (C-13, 파일 조작 스레드) | `IFileOperation` (플래그 BR-O-05, 진행 알림 싱크로 새 항목 수집), 대상 폴더 셸 드롭 처리 (붙여넣기), 셸 설정 읽기 (휴지통 삭제 확인, BR-O-11) |
| MainWindow · FileOpButtons | Windows 클립보드 (셸 데이터 객체 쓰기 · 형식 조회 · 변경 알림), 셸 프로세스 참조 등록 (BR-O-38) |
| ExplorerBrowserHost | 선택 항목 · 현재 폴더 조회, 항목 선택 · 이름 편집 시작 (`IFolderView2`), 가속키 전달 (Ctrl+Z · Y), 폴더 열기 동사 가로채기 가능 범위 확인 (BR-O-27) |
| ContextMenuHost (C-14) | 셸 컨텍스트 메뉴 (항목 · 빈 공간, 확장 동사), 하위 메뉴 그리기 메시지, 동사 이름 조회, 오류 경계 (C-12) |
| DropTargetAdapter · DragSourceAdapter (C-15) | OLE 드롭 대상 등록, 대상 폴더 셸 드롭 처리 위임, 셸 데이터 객체 · 셸 드래그 (드래그 이미지 포함) |
| 속성 | C-11 `show_properties` (여러 항목 합친 속성 창) |
| NavTree | `INameSpaceTreeControl` 기본 메뉴 · 드래그 지원 여부 확인 (없으면 C-14 · C-15 연결) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:16:09Z | 작성 (U3 화면 변경분, 컴포넌트 10개, 상호작용 · 입력 검증 · 연동 지점) | file-operations-functional-design-plan.md Q1 ~ Q8 답변 · AI 판단 항목 |
