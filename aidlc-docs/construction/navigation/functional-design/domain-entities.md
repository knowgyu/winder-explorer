# 도메인 엔티티 - U2 navigation

- 표기: Rust 풍 의사 정의. 필드 이름 · 타입은 Code Generation 에서 확정
- 위치 열 = 정의할 crate (application-design 의 4 crate)
- U1 엔티티 (`Location`, `ItemId`, `Item`, `TaskKey`, `TaskSpec`, `TaskTable`, `NoticeKind` 등) 는 U1 `domain-entities.md` 와 `code/core-summary.md` 6절 (실제 타입 모양) 이 기준. 이 문서는 U2 의 신설 · 확장만 적음
- 규칙 참조: `BR-N-xx` = 이 unit 의 business-rules.md, `BR-F-xx` = U1

## 1. pane (C-03 PaneModel, C-01 WindowStore 확장)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `PaneModel` | core | U1 `PaneStub` 을 대체. `{ id: PaneId, location: Location (마지막으로 이동을 마친 위치), content: PaneContent, nav: NavStatus, history: History, view: ViewState, filter: FilterState, search: SearchState, address: AddressState, column: ColumnTestState (debug) }` | `WindowState.panes` 는 그대로 여러 pane 목록 (U5 대비, U1 리뷰 M9). `already_at` (U1 TV-07 수정) 유지 |
| `NavStatus` | core | `{ navigating: bool (기본 보기 이동 진행 중, BR-F-83), pending: Option<PendingNav>, resolving: Option<ResolveState> (U1), select_after: Option<ItemId> (도착 뒤 선택할 파일, BR-N-04) }` | U1 `navigating` · `resolving` 을 묶음 |
| `PendingNav` | core | `{ target: Location, kind: NavKind }`. Winder 가 요청한 이동 1건. 기본 보기 안에서 사용자가 시작한 이동 (더블클릭 등) 은 `pending` 없이 도착 이벤트만 옴 | 도착 (`LocationChanged`) 때 기록 갱신 방식 결정 (BR-N-11 ~ 13) |
| `NavKind` | core | `Normal` (기록 추가), `History(i32)` (기록 안 이동: 음수 = 뒤로, 양수 = 앞으로, BR-N-13), `ReplaceCurrent` (현재 기록 항목 교체: 이름이 바뀐 현재 폴더 따라가기, BR-N-16) | |

## 2. 기록 (C-03)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `History` | core | `{ back: VecDeque<HistoryEntry>, forward: Vec<HistoryEntry> }`. 현재 위치는 pane 의 `location` (+ 검색 중이면 `search`) 이 맡고 기록에는 없음. `back` 최대 100개 (`HISTORY_LIMIT`), 넘으면 가장 오래된 것 삭제 (BR-N-11) | `back` · `forward` 는 도착 때만 바뀜 (BR-N-13) |
| `HistoryEntry` | core | `Place(Location)` 또는 `Search(SearchSpec)` (검색 결과 화면, 다시 가면 같은 검색을 다시 실행, BR-N-13) | 표시 이름 = `Location.name` 또는 "검색 결과: <검색어>" (목록 메뉴, BR-N-14) |

## 3. 보기 상태 · 표시 옵션 (C-03, C-23)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `ViewMode` | core | `Icons { size_px: u16 }`, `List`, `Details`, `Tiles`, `Content`. 표준 아이콘 크기 = 아주 큰 256 · 큰 96 · 보통 48 · 작은 16 (Ctrl+Shift+1 ~ 4), Ctrl+마우스 휠로 바뀐 그 밖의 크기도 `Icons` 로 보존. U4 에서 `Column` 추가 | 탐색기 8종 (BR-N-22, 문서 모순 1) |
| `SortKey` | core | 셸 속성 정식 이름 문자열 (`System.ItemNameDisplay`, `System.DateModified`, `System.ItemTypeText`, `System.Size` 등). 기본 보기 열 머리글로 고른 다른 속성도 그대로 담음 | 명령 모음 드롭다운 = 4가지 (BR-N-23) |
| `SortSpec` | core | `{ key: SortKey, descending: bool }` | 기본 = 이름 오름차순 |
| `GroupSpec` | core | `{ key: SortKey, descending: bool }`. 그룹 없음 = `None` | 기본 = 없음 |
| `ViewState` | core | `{ mode: ViewMode, sort: SortSpec, group: Option<GroupSpec> }`. pane 단위 (설계 Q5-A, BR-N-18) | 새 pane 기본 = `Details` · 이름 오름차순 · 그룹 없음 (U6 에서 마지막 사용값으로 대체) |
| `DisplayOptions` | core | `{ show_hidden: bool, show_extensions: bool, show_protected_os: bool }`. Windows 전역 설정의 사본 (설계 Q6-A). `show_protected_os` 는 읽기만 (BR-N-26) | `WindowState.display` 1개 (창 공통) |
| `DisplayOption` | core | `Hidden`, `Extensions` (토글 대상 2가지) | |

## 4. 주소창 (C-28, C-11)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `InputKind` | core | 주소 입력 분류 (BR-N-01): `Empty`, `ShellName` (`shell:`), `Unc` (`\\`), `Absolute` (드라이브 문자), `FileUri` (`file:`), `OtherUri` (그 밖의 `<scheme>:` , 거부), `Relative` (그 밖 전부). 환경 변수 (`%NAME%`) 포함 여부는 `has_env: bool` 로 따로 표시 | 순수 함수 `classify(text)`, 환경 변수 확장은 shell |
| `ResolveRequest` | core | `{ text: String, base: Option<Location> }`. `base` = 상대 경로 기준 = 그 pane 의 현재 위치 (검색 결과면 검색 범위, BR-N-03) | U1 `TaskKind::ResolvePath(String)` 을 확장 |
| `ResolvedTarget` | core | `Folder(Location)` (zip 포함 폴더처럼 열리는 항목), `File { parent: Location, item: ItemId }` (BR-N-04), 실패는 `TaskOutcome::Failed` | U1 `TaskOutcome::Resolved(Location)` 을 확장 |
| `Crumb` | core | `{ id: ItemId (그 구간까지의 절대 PIDL), name: String (표시 이름) }` | 구간 = `ItemId` 앞부분 (BR-N-07) |
| `Description` | core | `{ crumbs: Vec<Crumb>, edit_text: String }`. 작업 스레드가 위치로부터 만듦 (BR-N-06) | 표시 이름 조회가 네트워크에 닿을 수 있어 UI 스레드 밖 |
| `AddressState` | core | `{ mode: Display \| Edit, described: Option<(Location, Description)>, completion: CompletionState }`. 편집 중 입력 문자열 자체는 화면 계층 (Edit 컨트롤) 이 보유 | |
| `CompletionState` | core | `{ parent_text: Option<String> (마지막으로 열거한 상위 부분), entries: Vec<Item> (그 상위의 하위 폴더), loading: bool }`. 보여 줄 후보 = `entries` 중 이름이 입력 끝부분으로 시작하는 것 최대 50개 (BR-N-09) | 같은 상위 부분이면 다시 열거하지 않음 |
| `ItemId` (확장) | core | 순수 함수 추가: `segments()` (SHITEMID 단위 분할), `prefixes()` (앞부분 PIDL 목록), `parent()` (마지막 구간 제거, 바탕 화면 루트면 `None`) | PIDL 바이트 구조만 해석 (셸 호출 없음). BR-N-07 · 15 · 42 |

## 5. 이름 필터 · 색인 검색 (C-05, C-29, C-11)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `FilterState` | core | `{ text: String (적용된 필터, 빈 문자열 = 없음) }`. 입력 뒤 150ms 지연은 화면 계층 타이머 (BR-N-28) | |
| `Item` (확장) | core | U1 `Item` 에 `file_name: Option<String>` (확장자 포함 파일 이름, 가상 항목은 `None`) 추가. 필터 비교 이름 = `file_name` 이 있으면 그것, 없으면 `name` (BR-N-27) | |
| `filter_items` | core | `filter_items(items, text) -> Vec<usize>` (C-05). 같은 판정 함수 `name_matches(item, text)` 를 기본 보기 필터와 칼럼뷰 (U4) 가 공유 | AC-10-2 속성 대상 |
| `SearchSpec` | core | `{ query: String, scope: Location }` | 기록 · 다시 실행 단위 |
| `SearchState` | core | `None`, `Preparing { spec, return_to: Location }` (검색 결과 위치 만드는 중), `Showing { spec, return_to: Location, indexed: bool }` | `return_to` = 검색을 시작한 폴더 (Esc 복귀, BR-N-34) |

## 6. 작업 (C-16 TaskRunner 확장)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `TaskKey` (추가) | core | U1 `Pane(PaneId)` = "그 pane 이 다음에 갈 곳을 정하는 작업" 으로 의미를 넓힘: 경로 해석 · 검색 결과 위치 만들기 · 존재하는 상위 찾기가 같은 key 를 써서 새 의도가 이전 것을 자동 대체 (BR-F-32). 추가: `Describe(PaneId)`, `Complete(PaneId)`, `CrumbMenu(PaneId)` | 모두 보기 작업 (대체 · 폐기 대상) |
| `TaskKind` (추가) | core | `ResolvePath(ResolveRequest)` (변경), `Describe(Location)`, `ListSubfolders { of: Location \| ResolveRequest, include_zip: bool }` (자동 완성 · breadcrumb 메뉴), `CreateSearch(SearchSpec)`, `FindExistingAncestor(Location)` | 우선순위 모두 `High` |
| `TaskOutcome` (추가) | core | `Resolved(ResolvedTarget)` (변경), `Described(Description)`, `Subfolders(Vec<Item>)`, `SearchReady { location: Location, indexed: bool }`, `Ancestor(Location)` | |

## 7. 명령 · 효과 (C-01, U2 추가분)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Command` (추가) | core | 주소창: `AddressSubmitted(PaneId, String)`, `AddressEditChanged(PaneId, String)`, `AddressEditEnded(PaneId)`, `CrumbMenuRequested(PaneId, usize)`, `CrumbMenuClosed(PaneId)`. 기록: `GoBack(PaneId)`, `GoForward(PaneId)`, `HistoryJump(PaneId, i32)`, `GoUp(PaneId)`, `Refresh(PaneId)`, `StopLoading(PaneId)`. 보기: `SetViewMode(PaneId, ViewMode)`, `SetSort(PaneId, SortSpec)`, `SetGroup(PaneId, Option<GroupSpec>)`, `ViewReadBack(PaneId, ViewState)`, `ToggleDisplayOption(DisplayOption)`, `DisplayOptionsChanged(DisplayOptions)`. 검색: `FilterChanged(PaneId, String)`, `SearchSubmitted(PaneId, String)`, `SearchClosed(PaneId)`. 위치 변화: `LocationVanished(PaneId)`, `LocationRenamed(PaneId, Location)`. 창: `NewWindowRequested`. U1 `NavigateRequested` 는 트리 · breadcrumb · 기록 메뉴 · zip 열기 공용 | `OpenPathRequested` 는 명령줄 · 세션 복원 전용으로 유지 |
| `Effect` (추가) | core | `ApplyView(PaneId, ViewState)`, `ApplyFilter(PaneId, String)`, `SelectItem(PaneId, ItemId)`, `RefreshView(PaneId)`, `SyncTree(Option<Location>)` (`None` = 트리 선택 해제), `WriteDisplayOption(DisplayOption, bool)`, `LaunchNewWindow(Option<String>)` | U1 `Navigate` · `SubmitTask` · `CancelTask` 그대로 |
| `NoticeKind` (추가) | core | `PathNotFound { text }` (AC-01-3), `NotIndexed { scope_name }` (BR-N-33), `LocationGone { name }` (BR-N-48). 그 밖 안내는 U1 `Message` | 같은 종류는 최신 1개 (U1 규칙) |

## 8. 단축키 (C-08 Keymap)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `KeyChord` | core | `{ ctrl: bool, alt: bool, shift: bool, key: KeyCode }`. `KeyCode` = 가상 키 (문자 · 숫자 · 방향 · 기능 키 · Backspace · Esc 등) | U1 `HotkeyCombo` 와 별개 (실행 단축키는 전역 등록용) |
| `KeyContext` | core | 포커스 영역: `View`, `Tree`, `AddressEdit`, `SearchBox`, `Other` | |
| `KeyAction` | core | Winder 가 처리하는 동작: `Back`, `Forward`, `Up`, `FocusAddress`, `FocusSearch`, `Refresh`, `Cancel` (중지 → 검색 닫기 순, BR-N-46 · 34), `SetViewMode(ViewMode)`, `NewWindow`, `CloseWindow`, `CycleFocus { reverse: bool }`. `resolve` 결과가 없으면 키는 포커스 컨트롤 (기본 보기 · 입력란) 이 처리 | `KeyAction` → `Command` 변환은 화면 계층 (활성 pane 기준) |
| `Keymap` | core | `Vec<(KeyChord, Vec<KeyContext>, KeyAction)>` 데이터 표. `default_keymap()`, `resolve(chord, ctx)`, `find_conflicts()` | U5 전용 키 · U6 사용자 정의는 같은 표에 추가 |

## 9. 문자열 (C-10 Strings)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `StrKey` | core | UI 문자열 키 열거형 (주소창 · 검색창 · 명령 모음 · 배너 · 대화상자 · 상태 표시줄 · U1 이관 문구) | 설계 Q13-A |
| 한국어 표 (`strings/ko`) | core | `fn ko(key: StrKey) -> &'static str` 의 match 표만 있는 소스 파일 1개. 매개변수 자리 = `{0}`, `{1}` | 빠진 키 = 컴파일 오류 (BR-N-57) |
| `text` · `text_with` | core | `text(key) -> &'static str`, `text_with(key, args: &[&str]) -> String` | |

## 10. 교체된 기본 보기 (C-23, `winder-ui`)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `BrowserSlot` | ui | U1 `winder_ui::nav::BrowserSlot` 확장: `{ slot_no, state: Active \| Retired { since } }`. 이벤트에 보기 번호를 붙여 교체된 보기의 늦은 이벤트를 버리는 U1 방식 유지 | verification-report 6절 |
| `RetirePolicy` | ui | `{ cap_per_pane: 3 }` + 순수 함수 `retire_plan(retired: &[RetiredInfo], cap) -> Vec<slot_no>` (해제할 가장 오래된 보기 목록) | BR-N-47, 설계 Q12-A |

## 11. NFR Design 에서 더한 항목 (U2 nfr-design 반영)

| 이름 | 위치 | 내용 | 근거 |
| --- | --- | --- | --- |
| `DriveKindTable` | core (타입), 조회 = `winder-shell` LC-22 | 드라이브 문자별 종류 (로컬 · 원격 · 알 수 없음). 작업 스레드가 채우고 `WM_DEVICECHANGE` · 모르는 드라이브 문자 입력 때 갱신, UI 스레드는 읽기만 | BR-N-62, NFR Design Q1-X |
| `Command::DriveKindsChanged(DriveKindTable)` | core | 드라이브 종류 표 갱신 결과 | BR-N-62 |
| `TaskKey::DriveKinds` | core | 드라이브 종류 조회 작업 (창당 1개, 새 요청이 이전 것을 대체) | BR-N-62, BR-F-32 |
| `TaskKey::Filter(PaneId)` · `Command::FilterSetReady(PaneId, ..)` | core | 이름 필터 대체 구조 (측정에서 UI 50ms 초과일 때만 사용): 작업 스레드가 통과 항목 집합 계산 → UI 는 조회만 | NFR Design Q4-A, LC-16 FilterIndex |

## 관계

```text
WindowState  1 --- *  PaneModel          (U2 = 1개, U5 = 최대 4개)
WindowState  1 --- 1  DisplayOptions     (Windows 전역 설정 사본)
PaneModel    1 --- 1  History  --- *  HistoryEntry (Place | Search)
PaneModel    1 --- 1  ViewState
PaneModel    1 --- 1  NavStatus --- 0..1 PendingNav
PaneModel    1 --- 1  SearchState --- 0..1 SearchSpec
PaneModel    1 --- 1  AddressState --- 0..1 Description --- * Crumb
Crumb        * --- 1  ItemId prefix of PaneModel.location
Keymap       1 --- *  (KeyChord, KeyContext, KeyAction)
PaneModel    1 --- *  BrowserSlot        (ui, Active 1 + Retired <= 3)
```

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T08:46:43Z | 작성 | navigation-functional-design-plan.md Q1 ~ Q14 답변 (모두 추천값) · AI 판단 항목 |
| 2026-12-08T09:10:01Z | 11절 추가: 드라이브 종류 표 · 필터 대체 구조의 명령 · 작업 key (NFR Design 에서 생긴 항목) | NFR Design Q1-X (사용자 2026-12-08T09:09:08Z) · Q4-A |
