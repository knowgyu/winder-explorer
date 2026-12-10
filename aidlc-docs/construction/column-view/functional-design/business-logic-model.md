# 비즈니스 로직 모델 - U4 column-view

- 명령 처리 원칙은 U1 ~ U3 와 같음: 창 메시지 · COM 이벤트 · 작업 결과 → `Command` → `reduce` (core, 순수) → 새 상태 + `Effect` → 화면 반영 · 효과 실행
- 의사 코드의 `reduce(...)` = core, 그 밖 = 화면 계층 (winder-ui) 또는 작업 · 미리보기 스레드 (winder-shell)
- 파일 조작 · 메뉴 · 드래그 · 실행 취소의 실행부는 U3 흐름 그대로 (U3 business-logic-model 1 ~ 8절). 아래는 칼럼뷰 쪽 연결만
- 규칙 번호 = business-rules.md (`BR-C-xx`), U1 = `BR-F`, U2 = `BR-N`, U3 = `BR-O`

## 1. 칼럼뷰 전환 (BR-C-16 ~ 18, BR-C-55)

```text
[보기] "칼럼" | Ctrl+Shift+9 -> Command::SetViewMode(pane, Column)
reduce(SetViewMode(pane, Column)):                       // 이미 칼럼뷰면 변화 없음
  pane.view.mode = Column
  pane.column = ColumnModel::new(root = pane.location)    // 열 0 = Loading, 활성 0
  ShowDefaultView(pane, false) ; SubmitTask(Column(pane, 0), Enumerate(root, sort))
  graphics == NotStarted -> PrepareGraphics                 // 13절
  select_after = 기본 보기 선택 항목 (열 0 항목 도착 때 BR-C-05 적용)
reduce(SetViewMode(pane, other)) (칼럼뷰였음):
  열 작업 · PreviewInfo 취소, UnloadPreview(그 pane 자리)
  pane.column = None ; ShowDefaultView(pane, true)
  기본 보기 위치 != pane.location -> Navigate(pane.location) ; SelectItems(활성 열 선택)
  ApplyView(other)                                          // BR-N-19
```

## 2. 열 선택 → 오른쪽 열 교체 · 열거 (BR-C-03 ~ 08, BR-C-19, NFR-05)

```text
ColumnView: 행 클릭 -> ColumnSelect{ pane, k, item, Replace | Toggle | Extend }
reduce(ColumnSelect):
  col[k].selection = apply(mode, item)                      // 같은 열 안만 (BR-C-07)
  active != k -> active = k ; arrive(pane, col[k].folder)   // 4절 arrive
  reconcile_right(k)
reconcile_right(k):                                         // BR-C-05 · 06
  sel = col[k].selection
  sel == [폴더 f] && col[k+1]?.folder == f -> 변화 없음
  sel == [폴더 f] -> close(k+1..) ; push Column{ f, Loading, gen+1 } ; SubmitTask(Column(pane, k+1), Enumerate(f))
  그 밖 -> close(k+1..)                                      // 파일 · zip · 여러 · 없음
  target = preview_target(model) ; 바뀌었으면 -> 3절
close(j..) = 각 열 CancelTask(Column(pane, j)) ; WatchFolders(column_watch_set) 갱신

작업 스레드 Enumerate(f):
  첫 묶음 즉시 -> TaskFinished(Column(pane, i), gen, Batch(items, caps))
reduce(TaskFinished(Column(pane, i), gen, Batch)):
  gen != col[i].generation -> 버림                           // BR-F-33
  merge_sorted(col[i].items, batch, view.sort) ; load = Ready (끝 묶음) | Loading
  col[i].caps = caps ; select_after 있으면 선택 후 reconcile_right(i)
  300 ms 안 첫 묶음 없음 (TaskSlow) -> load = Loading{ slow: true }   // 열 안 "불러오는 중..."
```

## 3. 미리보기 열 (BR-C-33 ~ 37, BR-C-40)

```text
preview_target 변경 -> t:
  None        -> UnloadPreview(slot) ; CancelTask(PreviewInfo(pane))
  Many{n, b}  -> UnloadPreview(slot) ; 요약 표시 (BR-C-37)
  File(item)  -> SubmitTask(PreviewInfo(pane), item)          // 크기 · 종류 · 날짜 · 썸네일
                 slot = preview_slot(state)
                 slot == ColumnPreview(pane) -> UnloadPreview ; SchedulePreview(slot, item)   // 150 ms
화면 타이머 150 ms -> Command::PreviewSettled(slot, item)
reduce(PreviewSettled): 지금 대상 == item -> phase = Loading(item) ; LoadPreview(slot, item)
미리보기 스레드: 처리기 찾기 (프로세스 밖 생성, 오류 경계)
  없음 -> NoHandler ; 있음 -> 초기화 · 표시 -> Shown ; 오류 · 패닉 -> Failed(요약)
  -> Command::PreviewReported(slot, item, outcome)
reduce(PreviewReported): item 이 지금 대상이 아니면 버림 (BR-C-35)
  NoHandler -> 썸네일 있으면 썸네일, 없으면 큰 아이콘 유지 ; Failed -> "미리 볼 수 없습니다" + Warn 로그
```

## 4. 키보드 · 입력 검색 (BR-C-28 ~ 32)

```text
ColumnView 키 (키 표보다 먼저, 이름 편집 중 아님):
  ↑ ↓ Home End PgUp PgDn (+Shift) -> ColumnMove{ pane, mv }    // reconcile_right(active)
  → -> sel == [폴더 · zip] ? (zip 이면 열 만들기) ; active += 1 ; 첫 항목 선택 ; arrive
  ← -> active > 0 ? active -= 1 ; arrive : go_up_root (BR-C-13)
  Enter -> ColumnOpen: 파일 -> SubmitTask(Open(n), 기본 동사) ; 폴더 · zip -> → 와 같음
  글자 (WM_CHAR) -> ColumnTypeAhead{ pane, ch, now }
  그 밖 -> 키 표 (Column 맥락: U2 View 줄 + U3 파일 키, Ctrl+Shift+9 · Alt+P 등 전역)
reduce(ColumnTypeAhead): (item, ta') = type_ahead(col[active], model.type_ahead, ch, now)
  item -> 선택 Replace + reconcile_right ; model.type_ahead = ta'
arrive(pane, folder):                                       // BR-C-14 · 15
  folder == pane.location -> 끝
  U2 도착 처리 (LocationChanged 와 같은 효과): 기록 (BR-N-11 · 13), SubmitTask(Describe), SyncTree, 필터 해제
```

## 5. 바깥 이동 ↔ 열 (BR-C-09 ~ 13, BR-C-15)

```text
NavigateRequested | GoBack | GoForward | HistoryJump | GoUp | 주소 해석 결과 (칼럼뷰 pane):
  target 결정 (U2 그대로: 경로 해석 = 작업 스레드, 기록 pending.kind 설정)
  match plan_navigation(model, target):
    Activate(j)          -> active = j
    Rebuild{keep, path}  -> close(keep..) ; path 마다 열 추가 (다음 경로 폴더 선택 = select_after)
                            ; SubmitTask(Column) 를 target 열부터 ; active = 마지막
    Reroot(t)            -> ColumnModel::new(root = t) ; SubmitTask(Column(pane, 0))
  arrive(pane, target)   ; 가로 스크롤 = 활성 열 보이게 (6절)
GoUp (active == 0) | ← (열 0):                               // BR-C-13
  p = parent_location(root) (BR-N-15) ; 없음 -> 무시
  columns = [Column{ p, Loading, selection = [root] }] ++ columns ; root = p ; active = 0
  SubmitTask(Column(pane, 새 ColumnId)) ; 나머지 열 작업은 그대로 (key = ColumnId, 열 번호와 무관, NFR Design Q3-A)
  arrive(pane, p)
```

## 6. 열 너비 · 가로 스크롤 (BR-C-24 ~ 27)

```text
경계 드래그 -> ColumnResize{ pane, Index(k) | Preview, w, all: Shift }
reduce: w' = clamp(w) ; all ? (모든 열 width = w', default_width = w') : 그 열만 (Preview -> preview_width)
경계 두 번 클릭 -> 화면 계층이 이름 길이 상위 64개 측정 -> ColumnResize{ .., fit_w, all: false }
화면 반영 (모델 변경 뒤): x = ColumnLayout::scroll_to_show(target)
  target = 새로 생긴 가장 오른쪽 (열 · 미리보기 열) | 바뀐 활성 열 ; 합계 < 폭 -> x = 0
```

## 7. 파일 조작 · 메뉴 · 실행 취소 (BR-C-42 ~ 46, U3 재사용)

```text
키 (Column 맥락) · 명령 모음 -> snap = ColumnView.snapshot()  // { pane, Column, 활성 열 폴더, 선택 }
  -> U3 Command (ClipboardRequested · PasteRequested · FileOpRequested · RenameRequested
                 · NewFolderRequested · PropertiesRequested)  // 판정 caps = col[active].caps
U3 효과 BeginRename(pane, Column, item) -> ColumnView: 행 보이게 + 편집 상자 (IDC_NAME_EDIT)
U3 효과 SelectItems(pane, created) -> 활성 열 폴더 == 대상 폴더일 때 그 열 선택
우클릭 행 -> (선택 안 됨 ? ColumnSelect Replace) ; 대기 커서 ; C-14 Items(snap)
우클릭 빈 공간 -> ColumnClear(k) ; C-14 Background(col[k].folder)
  MenuOutcome::App(OpenFolder f)       -> NavigateRequested(f) -> 5절 (Activate · Rebuild)
  MenuOutcome::App(OpenFileLocation i) -> NavigateRequested(parent(i)) + select_after = i
  MenuOutcome::App(Rename · NewFolder) -> U3 흐름 4 · 5
Ctrl+Z · Ctrl+Y -> UndoRequested(action, Column) -> undo_route = NonViewSurface
  -> Effect::UndoNonView -> 셸 명령 Windows.undo · Windows.redo (ShellCommand) -> 결과는 9절 감시로 반영
```

## 8. 드래그 · 드롭 (BR-C-47)

```text
행에서 끌기 (DragDetect 거리 초과) -> (선택 안 됨 ? 그 행 선택) ; C-15 begin_drag(선택 항목)
놓기 대상 resolver (좌표):
  폴더 행 f      -> DropSite::ColumnFolder(f), 대상 = f
  열 k 빈 공간   -> 대상 = col[k].folder
  원본 항목 · 원본 열 자체 | !drop_allowed(대상, drives) -> Blocked (효과 없음)
  같은 폴더 행 위 1초 -> ColumnSelect{ k, f, Replace } (오른쪽 열 열기, 끌기 계속)
놓기 -> U3 D-2 결정 경로 (UI 스레드에서 복사 안 함), 효과 = Windows 결정, 결과 = 9절 감시로 반영
```

## 9. 자동 갱신 · 사라짐 · 이름 변경 (BR-C-48 ~ 51)

```text
열 집합 변경 -> Effect::WatchFolders(column_watch_set(state))   // 화면 계층 감시기 (LC-19 확장)
알림 (폴더별 500 ms 묶음) -> ContentsChanged(f) -> Command::ColumnChanged{ pane, f }
reduce(ColumnChanged): 열 i (folder == f) -> gen+1 ; SubmitTask(Column(pane, i), Enumerate(f))
  결과 반영 = 2절 merge (전체 교체 후 선택 · 포커스 · 기준 ItemId 유지)
  선택에서 사라진 항목 제거 -> reconcile_right(i)                    // BR-C-49
  활성 열이 닫힘 -> active = 마지막 열 ; arrive(ReplaceCurrent)
FolderRenamed{ from, to }:
  to 가 뿌리 아래 -> rename_prefix(model, from, to) ; 현재 폴더면 LocationRenamed (BR-N-16)
  아니면 -> 그 열부터 close (BR-C-49 와 같음)
뿌리 삭제 -> LocationVanished (BR-N-48) -> FindExistingAncestor -> Reroot
```

## 10. 미리보기 창 · 세부 정보 창 (BR-C-38 ~ 41)

```text
Alt+P | Alt+Shift+P | [표시] 메뉴 -> ToggleSidePanel(Preview | Details)
reduce: side_panel = (같은 값 ? None : 그 값) ; 처리기 자리 다시 계산 (preview_slot)
  자리 바뀜 -> UnloadPreview(이전 자리) ; 대상 있으면 SchedulePreview(새 자리, item)
대상 = 활성 pane 선택:
  기본 보기 선택 변경 이벤트 -> DefaultViewSelection(pane, items)
  칼럼뷰 -> preview_target (미리보기), 활성 열 선택 (세부 정보)
  활성 pane 변경 (U5) -> 다시 계산
미리보기 창: 파일 1개 -> 3절과 같은 순서 (자리 = SidePanel) ; 그 밖 -> "미리 볼 파일을 선택하세요"
세부 정보 창: SubmitTask(Details, Items(sel) | Folder(location)) -> DetailsResult -> 표 갱신 (읽기 전용)
```

## 11. 그래픽 장치 준비 · 그리기 (BR-C-55 ~ 57)

```text
PrepareGraphics -> 작업 스레드: 장치 준비 (방법 = NFR Design) -> Command::GraphicsReady(result)
준비 전 WM_PAINT -> 테마 배경색만 GDI 로 칠함 (열 내용 없음)
reduce(GraphicsReady(Ok)) -> 칼럼뷰 pane 다시 그리기 요청
GraphicsReady(Err) -> Warn ; UI 스레드에서 1회 생성 (U1 방식, 걸린 시간 로그)
그리기: 보이는 열만, 열마다 보이는 행만 (BR-F-71), 빠진 아이콘 -> IconsNeeded (BR-F-72)
장치 손실 -> BR-F-74 ; DPI -> BR-F-08 ; 팔레트 · 고대비 -> 다시 그림
```

## 12. 명령 → 상태 · 효과 대응표 (U4 추가분)

| `Command` | 상태 변화 | `Effect` | 흐름 |
| --- | --- | --- | --- |
| `SetViewMode(Column)` · 다른 보기 | `view.mode`, `pane.column` | `ShowDefaultView`, `SubmitTask(Column)`, `PrepareGraphics`, `Navigate` · `SelectItems` (나갈 때) | 1 |
| `ColumnSelect` · `ColumnClear` · `ColumnSelectAll` | `selection`, `active`, 열 목록, `location` · `history` (활성 변경 시) | `SubmitTask` · `CancelTask(Column)`, `WatchFolders`, `SubmitTask(Describe)`, `SyncTree`, 미리보기 효과 | 2, 3 |
| `TaskFinished(Column(pane, i))` | `items`, `load`, `caps`, `selection` (`select_after`) | 다음 열 `SubmitTask(Column)` (재구성 · 선택) | 2, 5 |
| `ColumnMove` | `selection`, `active`, `location` · `history` | 2 와 같음 | 4 |
| `ColumnOpen` | `active` (폴더 · zip) | `SubmitTask(Open(n))` (파일), 2 와 같음 (폴더) | 4 |
| `ColumnTypeAhead` | `type_ahead`, `selection` | 2 와 같음 | 4 |
| `NavigateRequested` · `GoBack` · `GoForward` · `HistoryJump` · `GoUp` (칼럼뷰 pane) | `root`, 열 목록, `active`, `location`, `history` | `SubmitTask(Column)` (대상 열 먼저), `SubmitTask(Describe)`, `SyncTree` (기본 보기 `Navigate` 없음) | 5 |
| `ColumnResize` | 열 `width`, `default_width`, `preview_width` | - | 6 |
| U3 조작 명령 (칼럼뷰 출처) | U3 그대로 | U3 그대로 (`BeginRename` · `SelectItems` 는 칼럼뷰가 처리) | 7 |
| `UndoRequested(_, Column)` | - | `UndoNonView` (셸 명령) | 7 |
| `ColumnChanged` | 열 `generation` | `SubmitTask(Column(pane, i))` | 9 |
| `LocationRenamed` · `LocationVanished` (칼럼뷰 pane) | 열 `ItemId` (`rename_prefix`), `root` | U2 그대로 + `Reroot` | 9 |
| `ToggleSidePanel` · `SideWidth` | `side_panel`, `side_width` | `UnloadPreview`, `SchedulePreview`, `SubmitTask(Details)` | 10 |
| `DefaultViewSelection` | 패널 대상 | `SchedulePreview`, `SubmitTask(PreviewInfo · Details)` | 10 |
| `PreviewSettled` · `PreviewReported` | `PreviewPhase` | `LoadPreview` | 3, 10 |
| `TaskFinished(PreviewInfo · Details)` | 미리보기 정보 · 세부 정보 | - | 3, 10 |
| `SearchSubmitted` · `SearchClosed` (칼럼뷰 pane) | U2 그대로 + `pane.column` (닫을 때 새 뿌리) | `ShowDefaultView` (검색 결과 동안 자세히) | U2 9, BR-C-52 |
| `FilterChanged` (칼럼뷰 pane) | 활성 열 표시 집합, `selection` | - | BR-C-53 |
| `StopLoading` (칼럼뷰 pane) | 열 `load = Stopped` | `CancelTask(Column(pane, *))` | BR-C-54 |
| `GraphicsReady` | 창 `graphics` | 다시 그리기 | 11 |

## 13. 테스트 가능한 속성 (PBT-01, 부분 적용 모드 권고)

| ID | 대상 | 속성 분류 | 속성 | 강제 규칙 |
| --- | --- | --- | --- | --- |
| P-01 | 열 경로 연속 (BR-C-03, AC-13-2, 요구 7절) | 상태 기반 | 임의 순서의 선택 (모드 포함) · 이동 키 · 열기 · 입력 검색 · 열거 결과 (늦은 세대 포함) · 바깥 이동 · 위로 · 감시 변경 · 이름 변경 명령 뒤 항상: 열 0 = 뿌리, 열 i+1 폴더 = 열 i 의 유일한 선택 (폴더 · 열린 zip), 마지막 열 선택 ≠ 폴더 1개, `0 ≤ active < len` | PBT-03, 권고 PBT-06 |
| P-02 | 상위 열 선택 변경 = 오른쪽 교체 (BR-C-05) | 불변 조건 | 열 k 에서 폴더 D 선택 뒤: 열 수 = k+2, 열 k+1 폴더 = D, 열 0 ~ k 의 폴더는 선택 전과 같음 (왼쪽 보존) | PBT-03 |
| P-03 | 늦은 열거 결과 (BR-C-06) | 상태 기반 | 열 교체 · 닫기 뒤 도착한 이전 세대 묶음은 어떤 열의 항목도 바꾸지 않음. 마지막 세대 묶음만 반영 (U1 `the_column_panel_shows_only_the_latest_enumeration` 확장) | PBT-03 |
| P-04 | 현재 폴더 · 기록 (BR-C-01 · 02 · 15) | 상태 기반 | 모든 명령 뒤 `location` = 활성 열 폴더. 활성 열을 바꾸지 않는 명령 (↑ · ↓ · 입력 검색 · 같은 열 클릭) 은 기록을 바꾸지 않음. 기록 `back` 크기 ≤ 100 | PBT-03 |
| P-05 | 바깥 이동 판정 `plan_navigation` (BR-C-12) | 오라클 | 임의 뿌리 · 열 경로 · 목적지 (`ItemId` 구간 생성) 에서: 결과 적용 뒤 활성 열 폴더 = 목적지, 목적지가 열에 있으면 `Activate` (열 불변), 뿌리가 목적지 앞부분이면 뿌리 불변 · 유지 열 = 공통 앞부분, 아니면 열 1개 = 목적지 | PBT-03 |
| P-06 | 정렬 `sort_items` · `logical_cmp` (BR-C-21) | 불변 조건 + 오라클 | 원소 · 개수 보존 (순열), 폴더가 모두 파일 앞, 인접 쌍이 기준 · 방향 순서, `logical_cmp` 전순서 (반사 · 반대칭 · 추이), 숫자 구간 = 수 값 순서 (`a2 < a10`), 같은 입력 = 같은 결과 | PBT-02, PBT-03 |
| P-07 | 입력 검색 `type_ahead` (BR-C-30) | 불변 조건 | 결과 항목이 있으면 이름이 누적 입력 (`fold_case`) 으로 시작, 없으면 선택 불변, 1초 넘은 입력은 새 접두어, 같은 글자 n 회 = 그 글자로 시작하는 항목을 순서대로 순환 (항목 수 주기), 같은 입력 · 시각 = 같은 결과 | PBT-03 |
| P-08 | 이름 변경 반영 `rename_prefix` (BR-C-50) | 불변 조건 | `from` 앞부분을 가진 열 · 항목만 바뀌고 나머지 불변, 바뀐 값은 `to` 로 시작하고 뒷부분 보존, 적용 뒤 P-01 성립, `to → from` 다시 적용 = 원래 값 (왕복) | PBT-02, PBT-03 |
| P-09 | 열 너비 · 가로 스크롤 (BR-C-24 · 26) | 불변 조건 | 임의 조절 순서 뒤 모든 너비 ∈ 범위, Shift 조절 뒤 모든 열 너비 같음, `scroll_to_show(target)` 결과 x 는 0 ≤ x ≤ max(0, 합계 - 폭), 대상 열 폭 ≤ 보이는 폭이면 대상 열 전체가 보임, 합계 ≤ 폭이면 x = 0 | PBT-03 |
| - | `preview_slot` · `preview_target` (BR-C-33 · 40) | - | PBT 속성 없음: 패널 3 × 활성 pane 보기 종류 × 선택 종류 표가 작아 예시 기반 전수 | N/A |
| - | 키 표 U4 추가분 (BR-C-59) | - | PBT 속성 없음: 예시 기반 전수 (`find_conflicts` 빈 목록) | N/A |

- 셸 연동 (열거 · 변경 알림 · 미리보기 처리기 · 속성 · 그래픽 장치) 은 PBT 대상 아님: 예시 기반 통합 시험 + 수동 확인
- 생성기 (PBT-07): U1 ~ U3 `tests/common/mod.rs` 에 추가 - 폴더 나무 (깊이 · 폭 · zip · 숫자 섞인 이름), 칼럼뷰 명령 순서 (선택 · 키 · 바깥 이동 · 열거 결과 · 감시 · 이름 변경), 너비 조절 순서
- 설정 · 재현 (PBT-08 · 09): U1 과 같음 (`proptest`, 실패 seed = `proptest-regressions/`, 축소 켜짐)

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:25:02Z | 작성 (흐름 11개, 명령 대응표 20행, 속성 P-01 ~ P-09) | column-view-functional-design-plan.md Q1 ~ Q10 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
| 2026-12-08T15:40:59Z | 흐름 5: 왼쪽 열 추가 때 열 작업 key 다시 매김 삭제 (작업 key = `ColumnId`) | U4 NFR Design Q3-A (위임 승인 2026-12-08T15:17:44Z, 추천값) |
