# 도메인 엔티티 - U4 column-view

- 표기: Rust 풍 의사 정의. 필드 이름 · 타입은 Code Generation 에서 확정
- 위치 열 = 정의할 crate (core = `winder-core`, shell = `winder-shell`, ui = `winder-ui`)
- U1 ~ U3 엔티티 (`Location`, `ItemId` (`segments` · `prefixes` · `parent`), `Item`, `TaskKey`, `Generation`, `PaneModel`, `ViewState`, `SortSpec`, `History`, `NavKind`, `FolderCaps`, `SelectionSnapshot`, `Surface::Column`, `NameEditState`, `DropSite::ColumnFolder`, `UndoRoute::NonViewSurface`, `KeyContext::Column`) 는 각 unit `domain-entities.md` 와 현재 코드가 기준. 이 문서는 U4 의 신설 · 확장만 적음
- 규칙 참조: `BR-C-xx` = 이 unit 의 business-rules.md, `BR-F` = U1, `BR-N` = U2, `BR-O` = U3

## 1. 열 모델 (C-04 ColumnModel)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `ViewMode` (추가) | core | `Column` 변형 추가 (탐색기 8종 뒤 9번째) | BR-C-16, U2 "U4 에서 `Column` 추가" |
| `ColumnModel` | core | `{ root: Location, columns: Vec<Column>, active: usize, default_width: f32 (DIP, 처음 220), preview_width: f32 (DIP, 처음 320), type_ahead: TypeAhead }`. pane 의 `column: Option<ColumnModel>` (칼럼뷰일 때만 있음, U1 debug `ColumnTestState` 대체) | 불변 조건 = BR-C-03 (속성 P-01). 직렬화 가능한 순수 값 (세션 저장은 U6) |
| `Column` | core | `{ folder: Location, items: Vec<Item> (BR-C-21 순서), load: ColumnLoad, selection: ColumnSelection, caps: Option<FolderCaps>, width: f32, generation: Generation }` | `caps` = 열거 때 함께 조회 (U3 미결 #6, BR-C-42) |
| `ColumnLoad` | core | `Loading { slow: bool }` (300 ms 뒤 `slow`), `Ready`, `Failed(String)` (열 수 없음), `Stopped` (중지로 취소) | 열 안 표시만, 배너 없음 (BR-C-23) |
| `ColumnSelection` | core | `{ items: Vec<ItemId> (표시 순서), anchor: Option<ItemId> (Shift 확장 기준), focus: Option<ItemId> (포커스 행) }` | 행 번호가 아닌 `ItemId` 로 보관 (다시 열거 · 정렬 뒤에도 유지, BR-C-48) |
| `ColumnNav` | core | 바깥 이동 판정 결과: `Activate(usize)` (보이는 열), `Rebuild { keep: usize, path: Vec<Location> }` (뿌리 아래, 앞 `keep` 개 열 재사용 + 나머지 경로), `Reroot(Location)` (뿌리 밖) + 순수 함수 `plan_navigation(&ColumnModel, &Location) -> ColumnNav` | BR-C-12, Q2-A, 속성 P-05 |
| `SelectMode` | core | `Replace` (클릭 · 방향키), `Toggle` (Ctrl+클릭), `Extend` (Shift+클릭 · Shift+방향키) | BR-C-07 |
| `ColumnMove` | core | `Up`, `Down`, `Home`, `End`, `PageUp(rows)`, `PageDown(rows)`, `Left`, `Right` (+ `extend: bool`) | 한 화면 행 수는 화면 계층이 넘김 (BR-C-28) |
| `TypeAhead` | core | `{ text: String, last_at: Option<Instant> }` + 순수 함수 `type_ahead(&Column, &TypeAhead, ch, now) -> (Option<ItemId>, TypeAhead)` | 1초 안 입력 이어 붙임, 같은 글자 반복 = 순환 (BR-C-30, 속성 P-07) |
| `PreviewTarget` | core | `None`, `File(ItemId)` (zip 선택 포함), `Many { count: usize, file_bytes: Option<u64> }` + 순수 함수 `preview_target(&ColumnModel)` (마지막 열 선택에서 계산) | BR-C-33 · 37 |
| `ColumnRef` | core | `Index(usize)`, `Preview` (미리보기 열) | 너비 조절 대상 (BR-C-24) |

## 2. 항목 · 정렬 (C-05 ItemModel 확장)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Item` (확장) | core | U1 · U2 `Item` 에 `size: Option<u64>`, `modified: Option<FileTime>`, `type_text: Option<String>` (확장자별 캐시로 작업 스레드 조회), `kind: ItemKind` 추가 | 정렬 4종 · 미리보기 정보 (BR-C-19 · 21) |
| `ItemKind` | core | `Folder` (폴더로 열림, 화살표 표시), `Zip` (zip, 파일처럼 선택 · → 로 열기, BR-N-37 판정), `File` | BR-C-20 · 31 |
| `sort_items` | core | `sort_items(items: &mut [Item], spec: &SortSpec)` (C-05): 폴더 먼저, 4종 기준 + 방향, 같은 값이면 이름 → `ItemId` 순 (안정). 4종 밖 기준 = 이름 오름차순 | BR-C-21, 속성 P-06 |
| `logical_cmp` | core | 숫자 인식 이름 비교 (`fold_case`, 숫자 구간 = 수 값 비교) | 탐색기와 드문 차이 허용 (BR-C-21) |

## 3. 미리보기 · 세부 정보 (C-25 PreviewPane, C-26 DetailsPane)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `SidePanel` | core | `None`, `Preview`, `Details`. 창 단위 `WindowState.side_panel` + `side_width: f32` (DIP, 처음 320) | Q6-A, BR-C-38 |
| `PreviewSlot` | core | 처리기 자리: `SidePanel`, `ColumnPreview(PaneId)`, `Nowhere` + 순수 함수 `preview_slot(&WindowState) -> PreviewSlot` | 창당 처리기 1개 (BR-C-40) |
| `PreviewInfo` | core | `{ item: ItemId, name, size: Option<u64>, type_text, modified: Option<FileTime>, thumbnail: bool }`. `TaskKey::PreviewInfo(PaneId)` 결과 (썸네일 비트맵 자체는 ui) | 4가지 정보 (FR-08, BR-C-34) |
| `PreviewOutcome` | core | 미리보기 스레드 결과: `Shown`, `NoHandler`, `Failed(String)`, `Unloaded` | AC-15-2 · 4 (BR-C-34 · 36) |
| `PreviewPhase` | core | 자리별 상태: `Idle`, `Settling(ItemId)` (150 ms 대기), `Loading(ItemId)`, `Shown(ItemId)`, `NoHandler(ItemId)`, `Failed(ItemId, String)` | 늦은 결과 = `ItemId` · 세대 비교로 버림 (BR-C-35) |
| `DetailsResult` | core | `{ target: DetailsTarget, rows: Vec<(String, String)> (속성 표시 이름, 값) }`. `DetailsTarget` = `Items(Vec<ItemId>)` 또는 `Folder(Location)` | 읽기 전용 (BR-C-41) |
| `PreviewHost` | ui | 창당 미리보기 스레드 1개 (STA) + 자식 창. 명령 = 로드 (항목, 부모 창, 사각형) · 크기 변경 · 해제 | 처리기 = 프로세스 밖 생성 (BR-C-36), 구조는 NFR Design |

## 4. 감시 · 렌더링

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `ChangeEvent` (추가) | core | U2 LC-19 알림에 `ContentsChanged(ItemId)` (열 폴더 안 항목 추가 · 삭제 · 이름 변경 · 폴더 전체 갱신) 추가 | Q9-A, BR-C-48 |
| `column_watch_set` | core | 순수 함수: 칼럼뷰 pane 들의 열 폴더 집합 (중복 제거). 바뀌면 화면 계층이 감시 등록을 맞춤 | BR-C-48 |
| `rename_prefix` | core | 순수 함수: 열 폴더 · 항목 `ItemId` 의 앞부분 `from` 을 `to` 로 교체 | BR-C-50, 속성 P-08 |
| `GraphicsState` | ui | `NotStarted`, `Preparing`, `Ready`, `Failed` (창당 1개, 칼럼뷰 첫 필요 시 시작) | Q8-C, BR-C-55 |
| `ColumnLayout` | ui | 순수 함수: 열 너비 목록 · 보이는 폭 · 가로 위치 → 열별 x 범위, `scroll_to_show(target)` = 대상 열이 보이는 최소 가로 위치 | BR-C-26, 속성 P-09 |

## 5. 명령 · 효과 · 작업 · 키 · 문자열 (U4 추가분)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Command` (추가) | core | 열: `ColumnSelect { pane, column, item, mode }`, `ColumnClear { pane, column }` (빈 공간 클릭), `ColumnMove { pane, mv }`, `ColumnOpen { pane, column, item }` (Enter · 두 번 클릭 · →), `ColumnTypeAhead { pane, ch, now }`, `ColumnSelectAll(pane)`, `ColumnResize { pane, column: ColumnRef, width, all: bool }`, `ColumnChanged { pane, folder }` (감시 묶음). 패널 · 미리보기: `ToggleSidePanel(SidePanel)`, `SideWidth(f32)`, `PreviewSettled(PreviewSlot, ItemId)` (150 ms 타이머), `PreviewReported(PreviewSlot, ItemId, PreviewOutcome)`, `DefaultViewSelection(PaneId, Vec<ItemId>)` (기본 보기 선택 변경, 미리보기 · 세부 정보용). 장치: `GraphicsReady(Result<(), AppError>)`. U2 `SetViewMode` · `NavigateRequested` · `GoBack` · `GoUp` · `SearchSubmitted` 재사용 (칼럼뷰 분기, BR-C-12 ~ 18 · 52) | 열거 결과 = U1 `TaskFinished(Column(pane, i), ..)` |
| `Effect` (추가) | core | `WatchFolders(Vec<Location>)`, `SchedulePreview(PreviewSlot, ItemId)` (150 ms), `LoadPreview(PreviewSlot, ItemId)`, `UnloadPreview(PreviewSlot)`, `PrepareGraphics`, `ShowDefaultView(PaneId, bool)` (보기 전환). U1 `SubmitTask` · `CancelTask`, U2 `Navigate` (기본 보기일 때만) · `SubmitTask(Describe)` · `SyncTree`, U3 `SelectItems` · `BeginRename` 재사용 | |
| `TaskKey` (추가) | core | `PreviewInfo(PaneId)` (정보 · 썸네일), `Details` (창당 1개), `Open(u64)` (기본 동사 실행, 고유, 작업 종류 = `TaskKind::OpenItems(Vec<ItemId>)`). `Column(PaneId, ColumnId)` 로 변경 (U1 `Column(PaneId, usize)` 대체, 6절) | 보기 작업 = 대체, `Open` = 대체 없음 (BR-C-29) |
| `KeyAction` (추가) | core | `ViewColumn` (Ctrl+Shift+9), `TogglePreviewPane` (Alt+P), `ToggleDetailsPane` (Alt+Shift+P) | 열 안 방향키 · 입력 검색은 칼럼뷰 컨트롤이 처리 (키 표 아님, BR-C-28) |
| `StrKey` (추가) | core | 보기 메뉴 "칼럼", 표시 메뉴 "미리보기 창" · "세부 정보 창", 열 상태 "불러오는 중..." · "비어 있음" · "이 폴더를 열 수 없습니다", 미리보기 "미리 볼 수 없습니다" · "{0}개 항목" · "미리 볼 파일을 선택하세요", 세부 정보 "{0}개 항목 선택" | BR-C-59 |

## 6. NFR Design 에서 더한 항목 (U4 nfr-design 반영)

| 이름 | 위치 | 내용 | 근거 |
| --- | --- | --- | --- |
| `ColumnId` · `Column.id` · `ColumnModel.next_id` | core | pane 안 열 고유 번호 (열이 생길 때 증가, 재사용 없음). 작업 key = `TaskKey::Column(PaneId, ColumnId)` → 왼쪽 열 추가 (BR-C-13) 에도 진행 중 열거 유지 | NFR Design Q3-A, LC-34 |
| `TaskPriority` (사용) | core | 대상 열 (사용자 선택 · 바깥 이동 대상) = High, 재구성 상위 열 · 감시 다시 열거 · `PreviewInfo` · `Details` = Low | NFR Design AI 판단, LC-01 · 34 |
| `TaskKey::Graphics` · `Command::GraphicsReady` (확장) | core | 창당 1회 장치 준비 작업 (High). 결과 = 장치 핸들 (ui 가 보관) 또는 오류 → 대체 경로 | NFR Design Q2-A, LC-37 |
| `GraphicsPath` | ui | `Deferred` (작업 스레드 장치 + 스왑 체인), `Fallback` (U1 `ID2D1HwndRenderTarget`, NFR-03 1회성 예외), `Unavailable` (GDI 배경 + 오류 문구) | LC-37 |
| `preview_watch` · `PreviewWatch` · `WatchStep` | core | 순수 상태 기계: `{ started_at, cancel_sent, abandoned: u8 }` + 시각 → `Wait`, `CancelCall` (5 s), `Abandon` (+1 s), `Disable` (버린 수 > 2) | NFR Design Q1-A, LC-40 |
| `Command::PreviewTimer(slot, item, now)` · `Effect::CancelPreviewCall` · `Effect::AbandonPreviewThread` · `Command::PreviewDisabled` | core | 시간 감시 타이머 · 취소 · 버림 · 창 단위 끔 (`WindowState.preview_disabled`) | LC-40 |
| `next_rescan_at` · `RescanState` | core | `next_rescan_at(last_end, last_duration, now)` = max(500 ms, 직전 열거 × 2), 열별 `{ pending: bool, last_end, last_duration }` | NFR Q6-A, LC-36 |
| `WatchRegistry` | ui | 폴더 → 참조 수 · 등록 핸들, 창당 상한 64, 초과 시 보이지 않는 열 해제 (`Column.stale = true`) | NFR Design Q5-A, LC-36 |
| `Column.stale` | core | 감시 해제된 열 표시 → 다시 보이면 1회 다시 열거 + 등록 | LC-36 |
| `ThumbnailCache` | ui | 키 = (`ItemId`, 크기, DPI), 5장 · 16 MB · 장변 1024 px | NFR Design Q4-A, LC-42 |
| `PreviewCommand` | shell | 미리보기 스레드 명령: `Load { slot, item, rect, generation }`, `Resize(rect)`, `Unload`, `Quit` | LC-39 |
| `PreviewFault` | shell | debug 주입: `Panic`, `ComError`, `Hang` | LC-46 |
| `FolderScenario` (추가) | app | `--measure-folder` 칼럼뷰 시나리오: `Column`, `ColumnLarge`, `ColumnDeep`, `ColumnPreview`, `ColumnWatch`, `ColumnIdle` | NFR Q1-A, LC-45 |

## 관계

```text
PaneModel    1 --- 0..1 ColumnModel        (view mode = Column only)
ColumnModel  1 --- 1..* Column             (columns[0].folder = root)
Column[i]    1 --- 1    Column[i+1]        (selected folder of i = folder of i+1)
Column       1 --- 1    ColumnSelection --- * ItemId
Column       1 --- 0..1 FolderCaps
ColumnModel  --- preview_target --> PreviewTarget
WindowState  1 --- 1    SidePanel
WindowState  --- preview_slot --> PreviewSlot (one handler per window)
PreviewSlot  1 --- 0..1 PreviewPhase / PreviewInfo
ColumnModel.columns[active].folder == PaneModel.location   (BR-C-01)
ColumnView (ui) --- implements --> SelectionSource (U3) --> SelectionSnapshot { surface: Column }
```

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:25:02Z | 작성 | column-view-functional-design-plan.md Q1 ~ Q10 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
| 2026-12-08T15:40:59Z | 6절 추가 (열 고유 번호 · 작업 우선순위 · 장치 준비 · 미리보기 시간 감시 · 다시 열거 간격 · 감시 등록 표 · 썸네일 캐시 · 미리보기 명령 · 오류 주입 · 측정 시나리오), `TaskKey::Column` 을 `ColumnId` 기준으로 변경 | U4 NFR Design Q1 ~ Q6 (위임 승인 2026-12-08T15:17:44Z, 추천값) |
