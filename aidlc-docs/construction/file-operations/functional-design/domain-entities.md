# 도메인 엔티티 - U3 file-operations

- 표기: Rust 풍 의사 정의. 필드 이름 · 타입은 Code Generation 에서 확정
- 위치 열 = 정의할 crate (core = `winder-core`, shell = `winder-shell`, ui = `winder-ui`)
- U1 · U2 엔티티 (`Location`, `ItemId`, `PaneId`, `TaskKey::Op(n)`, `TaskOutcome`, `RecycledRecord`, `CompletedOp`, `KeyContext`, `KeyAction`, `Keymap`, `StrKey`, `NoticeKind`) 는 U1 · U2 `domain-entities.md` 와 현재 코드가 기준. 이 문서는 U3 의 신설 · 확장만 적음
- 화면 중립 원칙: 조작 · 메뉴 · 드래그 엔티티는 셸 항목 목록 (`ItemId`) · 위치 (`Location`) · 출처 화면 (`Surface`) 만 담음. 화면 종류별 필드 없음 (U4 칼럼뷰 재사용)
- 규칙 참조: `BR-O-xx` = 이 unit 의 business-rules.md, `BR-F-xx` = U1, `BR-N-xx` = U2

## 1. 조작 요청 · 결과 (C-13 FileOperations)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Surface` | core | 조작 출처 화면: `DefaultView`, `Tree`, `Breadcrumb`, `CommandBar`, `Column` (U1 시험 패널 debug · U4 칼럼뷰) | 출처는 로그 · 조작 후 선택 대상 결정에만 사용 (BR-O-36) |
| `FileOpKind` | core | `Copy`, `Move`, `Recycle`, `DeletePermanent`, `Rename { new_name: String }`, `NewFolder`, `Paste` | `Paste` = 셸 붙여넣기 위임 (BR-O-09). 드롭은 셸이 직접 처리해 조작 종류 아님 (BR-O-31) |
| `FileOpRequest` | core | `{ kind: FileOpKind, items: Vec<ItemId>, target: Option<Location> (복사 · 이동 · 새 폴더 · 붙여넣기 대상 폴더), origin: OpOrigin }` | 소유 창 (대화상자 부모) 은 shell 이 주 창으로 채움 (BR-O-04) |
| `OpOrigin` | core | `{ pane: PaneId, surface: Surface }` | |
| `OpFlags` | core | `{ allow_undo, add_undo_record, recycle, no_confirmation, want_nuke_warning, rename_on_collision: bool }` + 순수 함수 `flags_for(kind, confirm: DeleteConfirm) -> OpFlags` | shell 이 Windows 플래그로 변환. 속성 P-01 (BR-O-05 · 06) |
| `DeleteConfirm` | core | `{ confirm_recycle: bool }`. Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 값 (shell 이 조작마다 읽음) | BR-O-11 |
| `CompletedOp` (확장) | core | U1 `Recycled(RecycledRecord)` 에 `Done { kind: FileOpKind, created: Vec<ItemId> (새로 생긴 · 이름이 바뀐 항목), aborted: bool (취소 · 건너뛰기 있음) }` 추가 | `created` = `IFileOperation` 진행 알림의 새 항목 (BR-O-36). 셸 위임 붙여넣기는 빈 목록 |
| `TaskKind` (추가) | core | `FileOp(FileOpRequest)`. U1 `RecycleDelete` 는 `FileOp(Recycle)` 로 통합, `RecycleRestore` 는 유지 (debug · 대체 경로, BR-O-23) | `TaskKey::Op(n)` 고유 key (BR-F-32) |

## 2. 클립보드 · 선택 (C-13, 화면 중립)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `ClipIntent` | core | `Copy`, `Cut` | 데이터 자체는 Windows 클립보드 (셸 데이터 객체) 에만 둠 (BR-O-08) |
| `ClipboardState` | core | `{ has_files: bool }`. 클립보드 변경 알림 때 형식만 조회해 갱신 | 붙여넣기 버튼 활성 (BR-O-10) |
| `SelectionSnapshot` | core | `{ pane: PaneId, surface: Surface, folder: Location (그 화면의 현재 폴더), items: Vec<ItemId> }` | 명령 모음 · 메뉴 · 키 처리 시점에 화면 계층이 만듦 |
| `SelectionSource` | ui | 화면 공통 인터페이스: `snapshot() -> SelectionSnapshot`, `select(items)`, `begin_rename(item)`. 구현 = ExplorerBrowserHost (U3), ColumnView (U4) | 화면별 차이는 이 구현 안에만 |
| `FolderCaps` | core | `{ file_system: bool (파일 시스템 폴더), accepts_paste: bool (셸 드롭을 받는 위치, zip 포함) }`. 이동 도착 때 작업 스레드가 조회해 pane 에 둠 | 새 폴더 · 붙여넣기 버튼 활성 (BR-O-10 · 17) |
| `CommandStates` | core | 순수 함수 `command_states(sel_count, clipboard, caps) -> { new_folder, cut, copy, paste, rename, delete, properties: bool }` | 속성 P-04 (BR-O-42) |

## 3. 이름 (C-13)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `NameCheck` | core | `Ok(String)` (앞뒤 공백 제거한 이름), `Empty`, `Forbidden(char)` (처음 나온 금지 문자) + 순수 함수 `check_name(&str) -> NameCheck` | 금지 문자 = `\ / : * ? " < > \|` + 제어 문자. 그 밖 무효 이름은 Windows 판정 (BR-O-16). 속성 P-02 |
| `NameEditState` | ui | `{ pane, surface, item: ItemId, original: String }`. Winder 편집 상자 (BR-F-73) 1개 | U4 칼럼뷰 · 트리 (기본 기능 없을 때) 사용 |

## 4. 실행 취소 (C-09 UndoJournal 재정의)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `UndoAction` | core | `Undo` (Ctrl+Z), `Redo` (Ctrl+Y) | |
| `UndoRoute` | core | `NativeView` (기본 보기가 가속키로 직접 처리), `ForwardToView(PaneId)` (활성 pane 기본 보기로 전달), `TextEdit` (입력란 · 편집 상자 글자 취소), `NonViewSurface` (기본 보기가 아닌 화면, BR-O-22 결과로 채움) | 앱 자체 기록 · 역조작 계산 없음 (FR-03) |
| `undo_route` | core | 순수 함수 `undo_route(focus: KeyContext, active_pane: PaneId) -> UndoRoute` | C-09 의 남는 역할 전부 (BR-O-20). 당초 `record` · `pop_undo` · `inverse_of` 삭제 |
| `RecycledRecord` · `RecycleState.last` | core | U1 그대로 | 화면 미노출, debug 검증 메뉴 · BR-O-22 (3) 대체 경로용 (BR-O-23) |

## 5. 메뉴 (C-14 ContextMenuHost)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `MenuTarget` | core | `Items(SelectionSnapshot)`, `Background { pane, surface, folder: Location }` | Shift = 확장 동사 포함 (BR-O-24) |
| `AppVerb` | core | Winder 가 대신 처리하는 셸 동사: `Rename(ItemId)`, `NewFolder(Location)`, `OpenFolder(ItemId)`, `OpenInNewWindow(ItemId)`, `OpenFileLocation(ItemId)` | BR-O-26 · 27. 동사 이름 대응은 Code Generation |
| `MenuOutcome` | core | `Executed` (셸이 실행), `Dismissed`, `AppHandled(AppVerb)`, `Failed` (확장 오류, 앱 유지) | |

## 6. 드래그 · 드롭 (C-15 DragDrop)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `DropSite` | core | 드롭 대상 종류: `Crumb(ItemId)`, `TreeNode(ItemId)` (트리 기본 기능 없을 때), `ColumnFolder(ItemId)` (U4), `PaneArea(PaneId)` (U5) | 화면이 좌표 → `DropSite` → 대상 폴더로 판별 (C-15 resolver) |
| `DropEffect` | core | `None`, `Copy`, `Move`, `Link` | Windows 가 결정한 값을 로그에만 (BR-O-31) |
| `DragSession` | ui | `{ items: Vec<ItemId>, surface, started_at }`. 드래그 시작 측 상태 | BR-O-30 |

## 7. 진행 중 조작 · 창 닫기 (C-01 확장)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `ActiveOps` | core | `{ winder: BTreeSet<TaskKey> (진행 중 `Op(n)`), shell_refs: u32 (셸 프로세스 참조 수) }` | 상태 표시줄 작업 수, 창 닫기 판정 (BR-O-37). 속성 P-03 |
| `CloseState` | core | `Open`, `Closing` (창 숨김, 작업 끝 대기) | `Closing` 에서 `ActiveOps` 가 모두 0 이 되면 종료 효과 1회 |
| `ProcessRef` | ui | 셸 프로세스 참조 객체 (공개 API 로 등록). 참조 수 변화 → `ShellRefsChanged(u32)` | BR-O-38 |

## 8. 명령 · 효과 · 키 · 안내 (C-01, C-08, U3 추가분)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Command` (추가) | core | 조작: `FileOpRequested(FileOpRequest)`, `ClipboardRequested(ClipIntent, SelectionSnapshot)`, `PasteRequested(PaneId, Surface, Location)`, `NewFolderRequested(PaneId, Surface, Location)`, `RenameRequested(SelectionSnapshot)`, `RenameCommitted { origin, item, text }`, `PropertiesRequested(SelectionSnapshot \| Location)`. 실행 취소: `UndoRequested(UndoAction, KeyContext)`. 메뉴: `MenuAppVerb(PaneId, AppVerb)`, `MenuFailed(String)`. 상태 갱신: `ClipboardChanged(ClipboardState)`, `FolderCapsReady(PaneId, Location, FolderCaps)`, `ShellRefsChanged(u32)`. U1 `CloseRequested` · `RecycleRequested` · `UndoRecycle` 유지 (`RecycleRequested` = `FileOpRequested(Recycle)` 별칭, `UndoRecycle` = debug) | 메뉴 표시 자체는 화면 계층 (UI 스레드, NFR-03 예외) |
| `Effect` (추가) | core | `SetClipboard(ClipIntent, Vec<ItemId>)`, `BeginRename(PaneId, Surface, ItemId)`, `SelectItems(PaneId, Vec<ItemId>)` (U2 `SelectItem` 확장), `ShowProperties(Vec<ItemId> \| Location)`, `ForwardUndo(PaneId, UndoAction)`, `HideWindow`, `ExitWhenIdle` (종료). U1 `SubmitTask` · U2 `Navigate` · `LaunchNewWindow` 재사용 | |
| `KeyContext` (변경) | core | U2 `View` 를 `View` (기본 보기) 와 `Column` (칼럼뷰 시험 패널 · U4) 로 나눔, `NameEdit` (Winder 편집 상자) 추가 | BR-O-39 |
| `KeyAction` (추가) | core | `Undo`, `Redo`, `FileKey(FileKeyOp)`. `FileKeyOp` = `Copy`, `Cut`, `Paste`, `Rename`, `Delete`, `DeletePermanent`, `NewFolder`, `Properties`, `ContextMenu` (Winder 화면 맥락에서만) | BR-O-39 |
| `NoticeKind` (추가) | core | `OpNotStarted { summary }` (작업 시작 전 실패, BR-O-35), `NameForbidden { ch }` (편집 상자 안내 풍선, 배너 아님) | |
| `StrKey` (추가) | core | 명령 모음 버튼 이름 · 도움말 7개, 새 폴더 이름, 금지 문자 안내, 작업 시작 실패, 상태 표시줄 "파일 작업 {0}건 진행 중" | BR-O-40 |

## 9. NFR Design 에서 더한 항목 (U3 nfr-design 반영)

| 이름 | 위치 | 내용 | 근거 |
| --- | --- | --- | --- |
| `drop_allowed(location, drives) -> bool` | core | Winder 화면 드롭 대상 판정 (순수). UNC 또는 드라이브 종류 표 (U2 LC-22) 의 `Remote` · `Unknown` (표 없음 포함) = 거짓 → 셸 드롭 처리를 얻지 않고 효과 없음 | NFR Design Q3-A, LC-28, BR-O-32 |
| `UndoMethod` | core | 기본 보기가 아닌 화면의 실행 취소 방법 상수: `ShellCommand`, `HiddenView`, `AppJournal` (미구현, 사용자 재확인 필요). U3 Code Generation 확인 결과로 값 고정 | NFR Design Q4-A, LC-31 · 32, BR-O-22 |
| `CloseCheck` · `Effect::ScheduleCloseCheck(CloseCheck, Duration)` · `Command::CloseCheckDue(CloseCheck)` | core | `ExitConfirm` (닫는 중 · 모두 0 이 된 뒤 500ms 확인, 그때도 0 이면 종료), `RefWarn` (셸 참조만 30분 → Warn 1회). 타이머는 화면 계층, 판정은 `reduce` (속성 P-03 에 시각 입력 추가) | NFR Design Q2-A, LC-26 |
| `Effect::FlushClipboard` | core | 종료 직전 클립보드 내용 확정 (Winder 가 복사한 데이터가 종료 뒤에도 붙여넣기 가능) | NFR Design Q2-A, LC-26 · 27 |
| `TaskOutcome::Described` (변경) | core | U2 `Described(Description)` → `Described(Description, FolderCaps)`. 8절 `Command::FolderCapsReady` 는 이것으로 대체 (새 작업 key 없음) | NFR Design AI 판단, LC-02 |
| `TaskKey::Op(n)` (실행 방식) | core · ui | 큐 (LC-01) 에 넣지 않고 LC-24 가 조작마다 STA 스레드를 바로 생성. key · 결과 전달 (LC-04) 은 그대로 | NFR Design Q1-A, BR-O-33 |
| `WM_APP_REFS` | ui | 프로세스 참조 수 변화 알림 메시지 (아무 스레드 → UI) → `ShellRefsChanged(n)` | LC-26 |
| `OpsScenario` | app | `--measure-ops` 시나리오: `Clipboard`, `LongCopy`, `Concurrent`, `Drag`, `CloseWait` | NFR Design Q5-A, LC-33 |

## 관계

```text
WindowState  1 --- 1  ActiveOps --- *  TaskKey::Op(n)
WindowState  1 --- 1  CloseState
WindowState  1 --- 1  ClipboardState
PaneModel    1 --- 0..1 FolderCaps         (current location only)
FileOpRequest 1 --- 1 OpOrigin (pane, surface)
FileOpRequest 1 --- * ItemId ; 0..1 Location (target)
FileOpRequest -> flags_for -> OpFlags ; TaskKind::FileOp -> TaskOutcome::Completed(CompletedOp)
SelectionSource (ui) --- produces --> SelectionSnapshot --> Command
MenuTarget   --- shown by C-14 --> MenuOutcome --- 0..1 AppVerb
DropSite     --- resolves to --> Location --> shell drop handler (no Winder op)
undo_route(KeyContext, PaneId) --> UndoRoute
```

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:16:09Z | 작성 | file-operations-functional-design-plan.md Q1 ~ Q8 답변 (모두 추천값) · AI 판단 항목 |
| 2026-12-08T12:35:40Z | 9절 추가: NFR Design 에서 생긴 판정 함수 · 상수 · 명령 · 효과 · 메시지 · 측정 시나리오 | U3 NFR Design Q3-A (사용자 승인, file-operations-nfr-design-plan.md) |
