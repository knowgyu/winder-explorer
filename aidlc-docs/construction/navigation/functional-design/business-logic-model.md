# 비즈니스 로직 모델 - U2 navigation

- 명령 처리 원칙은 U1 과 같음 (U1 business-logic-model 2절): 창 메시지 · COM 이벤트 · 작업 결과 → `Command` → `reduce` (core, 순수) → 새 상태 + `Effect` → 화면 반영 · 효과 실행
- 의사 코드의 `reduce(...)` = core, 그 밖 = 화면 계층 (winder-ui) 또는 작업 스레드 (winder-shell)
- 규칙 번호 = business-rules.md (`BR-N-xx`), U1 규칙 = `BR-F-xx`

## 1. 주소 입력 → 해석 → 이동 (BR-N-01 ~ 05, BR-N-10, BR-F-82)

```text
AddressBar: Ctrl+L | Alt+D | F4 | 빈 영역 클릭 -> 편집 시작 (edit_text 전체 선택, BR-N-10)
AddressBar: Enter -> Command::AddressSubmitted(pane, text)

reduce(AddressSubmitted(pane, text)):
  if text == 편집 시작 때 보여 준 edit_text -> BR-N-05 (편집 종료 또는 진행 중 이동 취소)
  kind = classify(trim(text))                       // 순수, BR-N-01
  Empty    -> 편집 종료
  OtherUri -> 배너 PathNotFound(text), 편집 유지     // 실행 안 함, 설계 Q2-A
  _        -> base = search.Showing ? spec.scope : pane.location      // BR-N-03
              submit(Pane(pane), ResolvePath{ text, base })           // 이전 Pane 작업 대체 (BR-F-32)
              resolving = { text, slow: false }

작업 스레드 ResolvePath:                             // BR-N-02
  text' = expand_env(text); kind' = classify(text')
  ShellName | FileUri | Unc | Absolute -> parse_name(text')
  Relative -> parse_in(base, text') 실패면 parse_name(text')
  OtherUri -> Failed(NotFound)
  도달성 확인 (U1) -> SFGAO_FOLDER (zip 포함) ? Resolved(Folder(loc)) : Resolved(File{ parent, item })

reduce(TaskFinished(Pane(pane), gen, outcome)):      // 세대가 다르면 버림 (BR-F-33)
  resolving = None
  Resolved(Folder(loc))        -> 이동 요청 (4절, pending = Normal)
  Resolved(File{parent, item}) -> parent == location && !navigating ? SelectItem(pane, item)
                                  : select_after = item; 이동 요청 (4절)
  Failed(e)                    -> 배너 PathNotFound(text), 주소창 편집 유지 · 전체 선택 (AC-01-3)
  Cancelled                    -> 아무것도 안 함 (BR-F-16)
reduce(TaskSlow(Pane(pane), gen)) -> resolving.slow = true -> pane 대기 표시 (BR-F-35)
```

## 2. breadcrumb · 구간 하위 폴더 메뉴 (BR-N-06 ~ 08)

```text
도착 (4절) -> submit(Describe(pane), Describe(location))
작업 스레드: prefixes = location.id.prefixes() - 바탕 화면 루트
             crumbs = [(prefix, display_name(prefix))], edit_text = 경로 모양 파싱 이름 | 표시 이름
reduce(TaskFinished(Describe(pane), Described(d))) -> address.described = (location, d)

구간 i 클릭        -> NavigateRequested(pane, crumbs[i].id)      // 마지막 구간 = 같은 위치, 생략
구간 i 뒤 '>' 클릭 -> CrumbMenuRequested(pane, i)
  reduce: submit(CrumbMenu(pane), ListSubfolders{ of: crumbs[i], include_zip: false })
  메뉴 즉시 표시 ("불러오는 중...") -> Subfolders(items) -> 이름순, 다음 구간 굵게
  항목 선택 -> NavigateRequested ;  메뉴 닫기 -> CrumbMenuClosed -> cancel(CrumbMenu(pane))
폭 부족 -> 앞 구간부터 '«' 메뉴로 접음, 마지막 구간은 항상 표시 (BR-N-07)
```

## 3. 주소 자동 완성 (BR-N-09 · 62, 로컬 경로만)

```text
편집 중 입력 변경 -> 100ms 타이머 -> AddressEditChanged(pane, text)
reduce(AddressEditChanged(pane, text)):
  (parent_part, tail) = split_at_last_separator(text)
  if parent_part 비어 있음 | kind in { ShellName, OtherUri } | is_network(parent_part, base, state.drives) -> 후보 없음, 작업 제출 없음
     // is_network = BR-N-62 (UNC · 원격 · 모르는 드라이브 · 네트워크 기준 상대 경로), 순수 · 차단 없음
  elif fold_case(parent_part) == fold_case(completion.parent_text) -> 기존 entries 로 후보 계산
  else -> completion = { parent_text: parent_part, entries: [], loading: true }
          submit(Complete(pane), ListSubfolders{ of: ResolveRequest{ parent_part, base }, include_zip: true })
reduce(TaskFinished(Complete(pane), gen, Subfolders(items))) -> entries = items, loading = false
후보 = entries.filter(starts_with_fold(name, tail)).sort_by_name().take(50)   // 순수 함수
↓ ↑ 선택 | Tab -> 입력 = parent_part + 후보 + '\' (다음 단계 시작) | Enter -> 선택 후보 위치로 이동 또는 입력 제출
Esc -> 목록 닫기 (목록 없으면 편집 종료) ; 편집 종료 -> AddressEditEnded -> cancel(Complete(pane)), completion 초기화
```

## 4. 이동 공통: 요청 · 대기 · 도착 · 기록 (BR-N-11 ~ 13, BR-N-16, BR-N-45, BR-F-80 ~ 83)

```text
reduce(NavigateRequested(pane, loc)):              // 트리 · breadcrumb · 기록 메뉴 · zip · 위로 공용
  cancel(Pane(pane))                               // 진행 중 해석 · 검색 준비 · 상위 찾기 취소 (BR-N-45)
  if pane.already_at(loc) -> 생략                   // 진행 중이면 생략하지 않음 (U1 TV-07)
  pending = { target: loc, kind: Normal } ; Effect::Navigate(pane, loc)

ExplorerBrowserHost: Navigate -> BrowseToIDList (비동기). 거절 (ERROR_BUSY) -> 보기 교체 (12절)
  OnNavigationPending  -> NavigationPending(pane)
  OnViewCreated        -> pane.view 적용 (첫 그리기 전, BR-N-19 · 20), 상태 변화 없음
  OnNavigationComplete -> LocationChanged(pane, loc)
  OnNavigationFailed   -> NavigationFailed(pane, err)

reduce(NavigationPending(pane)):
  navigating = true
  if Pane(pane) 진행 중 && pending 없음 -> cancel(Pane(pane))          // 기본 보기 안 사용자 이동 (BR-N-45)

reduce(LocationChanged(pane, loc)):
  navigating = false ; cancel(Pane(pane)) (진행 중이면, BR-N-45)
  if !location.same_place(loc):
     match pending:
       Some{ target == loc, History(n) }      -> history.jump(n)          // 목록 이동 (BR-N-13)
       Some{ target == loc, ReplaceCurrent }  -> 현재 항목만 교체           // BR-N-16
       _                                      -> history.push(current_entry()) // forward 비움, back <= 100 (BR-N-11)
     filter = "" -> ApplyFilter(pane, "")                                   // 다른 폴더 = 필터 해제 (BR-N-29)
     if loc 가 검색 결과 위치가 아님 -> search = None
  location = loc ; pending = None
  if select_after == Some(item) && loc 가 item 의 상위 -> SelectItem(pane, item) ; select_after = None
  Effects: SubmitTask(Describe(pane)) (2절), SyncTree(트리에 있으면 Some(loc) else None) (11절)

reduce(NavigationFailed(pane, err)):
  navigating = false ; pending = None ; select_after = None      // 기록 변화 없음 (BR-N-12)
  if err.is_cancelled() -> 끝
  if 새로 고침 중 "없음" 오류 -> LocationVanished 처리 (13절)
  else -> 배너 "폴더를 열지 못했습니다: {0}"
```

- 기록 목록 (`History`) 은 도착 때만 바뀜. 요청 · 실패 · 취소 · 같은 위치 도착 (새로 고침 포함) 은 목록을 바꾸지 않음 (BR-N-12)
- `current_entry()` = 검색 결과 화면이면 `Search(spec)`, 아니면 `Place(location)`

## 5. 뒤로 · 앞으로 · 기록 목록 · 위로 (BR-N-13 ~ 15, BR-N-17)

```text
GoBack = HistoryJump(-1) ; GoForward = HistoryJump(+1) ; 목록 메뉴 항목 k = HistoryJump(±k) (BR-N-14)

reduce(HistoryJump(pane, n)):
  entry = n < 0 ? back[len - |n|] : forward[len - n] ; 없으면 무시
  cancel(Pane(pane))
  Place(loc)   -> pending = { loc, History(n) } ; Effect::Navigate(pane, loc)     // 재해석 없음
  Search(spec) -> search = Preparing{ spec, return_to: spec.scope }
                  submit(Pane(pane), CreateSearch(spec)) ; 결과 도착 시 pending = { 검색 위치, History(n) }
  도착 -> 4절 history.jump(n): 현재 + 건너뛴 항목을 반대쪽 목록으로 순서대로 이동
  실패 -> 배너, 목록 그대로 ; 도착 전 다른 이동 -> pending 대체, 목록 그대로

history.jump(n), n < 0:
  moved = back.split_off(len - |n|)               // [대상, ..., 가장 최근]
  target = moved[0]
  forward.push(current_entry()) ; forward.extend(moved[1..] 역순)   // 가장 가까운 것이 forward 끝
  (n > 0 은 대칭)

reduce(GoUp(pane)):
  search.Showing -> NavigateRequested(pane, spec.scope)
  ThisPc         -> NavigateRequested(pane, 바탕 화면)
  else           -> location.id.parent() : Some(p) -> NavigateRequested(pane, p) ; None -> 무시 (버튼 비활성)
```

## 6. 보기 모드 · 정렬 · 그룹 (BR-N-18 ~ 24)

```text
명령 모음 · Ctrl+Shift+1 ~ 8 -> SetViewMode(pane, mode) | SetSort(pane, spec) | SetGroup(pane, spec)
reduce: pane.view 갱신 -> Effect::ApplyView(pane, view)                  // pane 단위 (설계 Q5-A)

ExplorerBrowserHost.apply_view(view):                                     // 보기 생성 시 · ApplyView 시
  mode 적용 (Icons{px} = 아이콘 크기 지정)
  sort.key 열이 이 폴더에 있음 ? sort 적용 : 이름 오름차순 (이 폴더만, BR-N-20)
  group.key 열이 있음 ? group 적용 : 그룹 없음 (이 폴더만)
  "적용 직후" 표시 -> 이 직후 보기 변경 알림은 되읽지 않음 (BR-N-21)

기본 보기 자체 조작 (열 머리글 클릭 · 빈 공간 메뉴 · Ctrl+휠) 직후:
  view' = 보기에서 읽음 -> ViewReadBack(pane, view')
  reduce: view' != pane.view -> pane.view = view' (다음 폴더부터 적용, 효과 없음)
```

- 기본 보기는 보기 상태 저장을 끈 채 만들고 (Windows 폴더별 보기 기억을 읽지도 쓰지도 않음), 시작 보기 모드는 pane 값으로 지정 (BR-N-19)

## 7. 표시 옵션 (숨긴 항목 · 파일 확장명) (BR-N-25 · 26)

```text
명령 모음 "표시" -> ToggleDisplayOption(opt)
reduce: Effect::WriteDisplayOption(opt, !display[opt])
효과 실행: 셸 설정 API 로 Windows 전역 설정 변경 (레지스트리 직접 쓰기 없음) -> Windows 가 변경 알림 방송

첫 프레임 뒤 1회 + 시스템 설정 변경 알림 (WM_SETTINGCHANGE) 마다:
  d = 셸 설정 읽기 -> DisplayOptionsChanged(d)
  reduce: d != display -> display = d -> RefreshView(각 pane), 트리 루트 다시 구성 + SyncTree(활성 pane 위치)
```

- 다른 Winder 창 · 탐색기 · 파일 대화상자도 같은 알림으로 함께 바뀜 (설계 Q6-A)

## 8. 이름 필터 (BR-N-27 ~ 30)

```text
SearchBox 입력 변경 (한글 조합 중 포함) -> 150ms 타이머 -> FilterChanged(pane, text)
reduce(FilterChanged(pane, text)):
  if search.Showing -> 무시 (검색 결과 화면은 필터 없음, BR-N-35)
  t = trim(text) ; t == filter.text -> 무시
  filter.text = t -> Effect::ApplyFilter(pane, t)          // "" = 해제
ExplorerBrowserHost: 보기 항목 필터 = name_matches(item, t) -> 보기가 항목을 다시 채움
  name_matches(item, t) = t.is_empty() || fold_case(item.file_name ?? item.name).contains(fold_case(t))
SearchBox Esc | 비움 -> FilterChanged(pane, "") (AC-10-4)
다른 폴더 도착 -> 4절에서 해제 + 검색창 비움
상태 표시줄: "필터: {표시 수}개 표시 (전체 {전체}개)" (BR-N-61)
```

## 9. 색인 검색 (BR-N-31 ~ 36)

```text
SearchBox Enter -> SearchSubmitted(pane, text)
reduce(SearchSubmitted(pane, text)):
  q = trim(text) ; q.is_empty() -> 무시
  scope = search.Showing ? spec.scope : location
  return_to = search.Showing ? 기존 return_to : location
  filter 해제 (ApplyFilter(pane, ""))
  search = Preparing{ spec{q, scope}, return_to } ; submit(Pane(pane), CreateSearch(spec))   // 대기 표시 300ms
작업 스레드 CreateSearch:
  location = 셸 검색 결과 위치 (범위 = scope + 하위, 탐색기와 같은 검색어 해석)
  indexed  = 범위가 색인 대상 && Windows Search 실행 중
  -> SearchReady{ location, indexed }
reduce(TaskFinished(Pane(pane), gen, SearchReady{loc, indexed})):
  search = Showing{ spec, return_to, indexed } ; pending = { loc, Normal (기록 이동이면 History(n)) }
  Effect::Navigate(pane, loc) ; !indexed -> 배너 NotIndexed (BR-N-33, 검색은 진행)
도착 -> 4절 (이전 항목 back 추가, 현재 항목 = Search(spec)) ; 결과 채우기 = 기본 보기 (UI 스레드 밖)

Esc (검색창 · 기본 보기, 대기 중이 아닐 때) -> SearchClosed(pane)            // AC-11-3
reduce(SearchClosed(pane)):
  Preparing -> cancel(Pane(pane)) ; search = None
  Showing   -> back.last() == Place(return_to) ? HistoryJump(-1) : NavigateRequested(pane, return_to)
결과 항목: 파일 열기 = 기본 보기 기본 동작, 폴더 = 이동 (검색 종료), "파일 위치 열기" = 기본 보기 메뉴 (BR-N-36)
```

## 10. zip 열기 (BR-N-37 ~ 40)

```text
ExplorerBrowserHost 기본 동작 콜백 (더블클릭 · Enter):
  sel = 선택 항목
  if sel.len() == 1 && ext(sel[0]) == ".zip" (대소문자 무시) && 셸이 폴더로 열 수 있음:
     NavigateRequested(pane, sel[0]) ; 기본 동작 실행 안 함          // 연결 프로그램 무시 (설계 Q9-A)
  else -> 기본 보기 기본 동작 그대로 (여러 선택 · 7z · rar · 폴더로 못 여는 zip)
zip 안 도착 -> 주소창 '... > a.zip > 하위', 편집 문자열 'C:\x\a.zip\하위' (2절), 트리 선택 해제 (11절)
손상 zip -> NavigationFailed (또는 Windows 오류 대화상자) -> 현재 위치 유지 + 배너 (4절)
압축 프로그램으로 열기 -> 우클릭 메뉴 "연결 프로그램" (FR-04)
```

## 11. 폴더 트리 (BR-N-41 ~ 44, BR-F-80 · 81)

```text
NavTree.create: 루트 = [즐겨찾기, 내 PC], 열거 = 폴더만 (파일이면서 폴더 제외), 숨김 · 보호된 시스템 = display

SyncTree(Some(loc)):                                   // 도착마다 (4절), 설계 Q10-A
  reveal_gen += 1 ; g = reveal_gen
  chain = loc.id.prefixes()
  if chain 이 내 PC 로 시작하지 않음 -> 선택 해제 ; 끝
  node = 내 PC 노드
  for p in chain[내 PC 다음 ..]:
     펼침(node) (비동기) -> 완료 시 g != reveal_gen 이면 중단
     node = node 의 자식 중 p ; 없으면 선택 해제 ; 끝     // zip 내부 등
  SetItemState(node, SELECTED) (선택 이벤트 없음, BR-F-81) ; EnsureVisible(node)
SyncTree(None) -> 선택 해제

트리 클릭 · 키 입력 -> BR-F-80 (2초 창, 같은 폴더 생략) -> NavigateRequested(활성 pane, item)
끊긴 네트워크 드라이브: 셸의 끊김 표시만, 클릭 · 펼칠 때만 접근 (비동기, AC-02-3)
```

## 12. 느린 경로: 대기 · 중지 · 교체된 기본 보기 상한 (BR-N-45 ~ 47, BR-N-49 · 50)

```text
대기 표시 (pane 단위, BR-N-49):
  wait(pane) = resolving.slow || search.Preparing 300ms 초과 || (navigating && 300ms 초과)   // BR-F-35 · 83
  wait(pane) 이면 툴바 새로 고침 버튼 = 중지 (X)

중지 버튼 | Esc (기본 보기 · 주소창 표시 모드, 대기 중) -> StopLoading(pane)
reduce(StopLoading(pane)):
  cancel(Pane(pane)) ; resolving = None ; search.Preparing -> None
  if navigating -> pending = { location, Normal } ; Effect::Navigate(pane, location)   // 마친 위치로 = 취소 (BR-F-83)
  // 같은 위치 도착이라 기록 변화 없음

ExplorerBrowserHost.navigate(loc):                                 // 화면 계층 (winder-ui nav)
  r = browser.BrowseToIDList(loc)
  if r == ERROR_BUSY:                                              // 진행 중 이동이 새 이동을 거절 (U1 TV-07)
     active.state = Retired{ since: now } ; 새 보기 생성 (첫 이동 = 내 PC) -> loc 로 비동기 이동
     for slot in retire_plan(pane.retired, cap = 3):               // 가장 오래된 것부터 (BR-N-47)
        강제 해제 (UI 스레드 시간 측정) ; Warn 로그
     Warn "browser retired pane=.. retired=n private_ws=..MB"
  Retired 보기의 완료 · 실패 이벤트 -> 그 보기 해제 (보기 번호로 구분, 상태 반영 없음)
  창 닫기 -> 모든 보기 해제
  // Code Generation 실측: 강제 해제 > 50ms 면 상한 없음 + 3개 초과 배너 (설계 Q12-B) 로 바꿈

Refresh(pane) (F5 · 버튼, 대기 중 아님) -> Effect::RefreshView(pane)   // 기록 · 필터 · 보기 상태 유지 (BR-N-50)
```

## 13. 사라진 위치 · 이름 변경 (BR-N-16, BR-N-48)

```text
셸 변경 알림 (현재 폴더 또는 상위 삭제 · 장치 제거 · 네트워크 끊김) | 새로 고침 "없음" 오류
  -> LocationVanished(pane)
reduce(LocationVanished(pane)):
  배너 LocationGone(location.name)
  submit(Pane(pane), FindExistingAncestor(location))             // 대기 표시 300ms
작업 스레드: for p in location.id.prefixes() 역순 (자신 제외):
               도달 가능 (U1 도달성 확인) -> Ancestor(p) ; 끝
             드라이브 · 공유 루트까지 없음 -> Ancestor(ThisPc)     // AC-30-3 USB 분리
reduce(TaskFinished(Pane(pane), gen, Ancestor(loc))) -> NavigateRequested 처리 (기록 추가)

셸 변경 알림 "현재 폴더 이름 변경 (새 위치)" -> LocationRenamed(pane, new)
reduce: pending = { new, ReplaceCurrent } ; Effect::Navigate(pane, new)   // 기록 추가 없음
```

## 14. 단축키 처리 (BR-N-51 ~ 53, BR-N-55 · 56)

```text
메시지 루프 WM_KEYDOWN / WM_SYSKEYDOWN:
  ctx = 포커스 영역 (View | Tree | AddressEdit | SearchBox | Other)
  match keymap.resolve(chord, ctx):
     Some(action) -> action -> Command (활성 pane 기준) ; 키 소비
     None         -> ctx == View    ? 기본 보기 가속키 (TranslateAcceleratorIO, 파일 조작 키, U1)
                     ctx == Tree    ? 트리 컨트롤
                     ctx == 입력란  ? 입력란 (글자 편집 키)
마우스 X1 / X2 -> GoBack / GoForward (BR-N-53)
Cancel (Esc, View · 주소창 표시 모드) -> wait(pane) ? StopLoading : search.Showing ? SearchClosed : 없음
CycleFocus -> 트리 -> 주소창 -> 검색창 -> 기본 보기 (Shift = 반대)
```

## 15. 새 창 · 창 닫기 (BR-N-54 · 55, BR-F-07)

```text
Ctrl+N -> NewWindowRequested
reduce: p = active pane
        arg = p.search.Showing ? parsing_name(spec.scope) : parsing_name(p.location)   // 없으면 None
        Effect::LaunchNewWindow(arg)
효과 실행: CreateProcess(현재 exe, arg) + AllowSetForegroundWindow
새 프로세스: BR-F-06 (인수 = 경로 -> 작업 스레드 해석, 실패 시 시작 위치) ; 인수 없음 -> 시작 위치 (FR-15)
Ctrl+W -> CloseRequested -> Exit(0)
```

- `parsing_name` 은 화면 계층이 효과 실행 때 셸에서 구함 (UI 스레드 단일 호출, 위치가 이미 열려 있어 네트워크 대기 없음. Code Generation 에서 50ms 이하 확인)

## 16. 명령 → 상태 · 효과 대응표 (U2 추가분)

| `Command` | 상태 변화 | `Effect` | 흐름 |
| --- | --- | --- | --- |
| `AddressSubmitted` | `resolving` | `SubmitTask(Pane)` 또는 배너 | 1 |
| `AddressEditChanged` · `AddressEditEnded` | `address.completion` | `SubmitTask(Complete)` · `CancelTask(Complete)` | 3 |
| `CrumbMenuRequested` · `CrumbMenuClosed` | - | `SubmitTask(CrumbMenu)` · `CancelTask(CrumbMenu)` | 2 |
| `NavigateRequested` | `pending` | `CancelTask(Pane)`, `Navigate` | 4 |
| `NavigationPending` | `navigating` | `CancelTask(Pane)` (사용자 이동일 때) | 4 |
| `LocationChanged` | `location`, `history`, `filter`, `search`, `pending`, `select_after` | `SubmitTask(Describe)`, `SyncTree`, `ApplyFilter`, `SelectItem` | 4 |
| `NavigationFailed` | `navigating`, `pending` | 배너 | 4 |
| `GoBack` · `GoForward` · `HistoryJump` | `pending` (`History(n)`) | `Navigate` 또는 `SubmitTask(Pane, CreateSearch)` | 5 |
| `GoUp` | (`NavigateRequested` 와 같음) | `Navigate` | 5 |
| `SetViewMode` · `SetSort` · `SetGroup` | `view` | `ApplyView` | 6 |
| `ViewReadBack` | `view` | - | 6 |
| `ToggleDisplayOption` | - | `WriteDisplayOption` | 7 |
| `DisplayOptionsChanged` | `display` | `RefreshView`, `SyncTree` | 7 |
| `FilterChanged` | `filter` | `ApplyFilter` | 8 |
| `SearchSubmitted` | `search = Preparing` | `ApplyFilter("")`, `SubmitTask(Pane, CreateSearch)` | 9 |
| `TaskFinished(Pane, SearchReady)` | `search = Showing`, `pending` | `Navigate`, 배너 (`NotIndexed`) | 9 |
| `SearchClosed` | `search` | `CancelTask(Pane)` 또는 이동 | 9 |
| `StopLoading` | `resolving`, `search`, `pending` | `CancelTask(Pane)`, `Navigate(마친 위치)` | 12 |
| `Refresh` | - | `RefreshView` | 12 |
| `LocationVanished` | 배너 | `SubmitTask(Pane, FindExistingAncestor)` | 13 |
| `LocationRenamed` | `pending` (`ReplaceCurrent`) | `Navigate` | 13 |
| `NewWindowRequested` | - | `LaunchNewWindow` | 15 |
| `TaskFinished(Describe · Complete · CrumbMenu)` | `address` | - | 2, 3 |

## 17. 테스트 가능한 속성 (PBT-01, 부분 적용 모드 권고)

| ID | 대상 | 속성 분류 | 속성 | 강제 규칙 |
| --- | --- | --- | --- | --- |
| P-01 | 이름 필터 `filter_items` · `name_matches` (BR-N-27, AC-10-2) | 불변 조건 + 오라클 | 임의 항목 목록 (한글 · 대소문자 혼합 · 확장자 · 파일 이름 없는 가상 항목 · `*` `?` 포함 이름) 과 임의 필터에서: 결과 ⊆ 원래 목록 (인덱스 오름차순 · 중복 없음), 모든 결과의 비교 이름이 필터를 포함 (`fold_case`), 제외된 항목은 포함하지 않음 (= 단순 모델과 일치), 빈 필터 = 전체 | PBT-03 |
| P-02 | 기록 왕복 (`History`, BR-N-11 · 13) | 왕복 | 임의 이동 순서 뒤 `jump(-k)` 후 `jump(+k)` (k ≤ back 길이) → 현재 위치 · `back` · `forward` 가 원래와 같음 | PBT-02 |
| P-03 | 기록 모델 일치 (BR-N-11 · 12 · 13) | 상태 기반 (오라클) | 임의 명령 순서 (이동 요청 · 도착 (같은 위치 포함) · 실패 · 취소 · 뒤로 · 앞으로 · 목록 이동 · 도중 다른 이동) 에서 `reduce` 수준 기록 = 단순 모델 (항목 목록 + 현재 인덱스, 도착 때만 변경). 항상 `back` ≤ 100, 일반 도착 뒤 `forward` 비어 있음 | PBT-03, 권고 PBT-06 |
| P-04 | 같은 위치 · 실패는 기록 불변 (BR-N-12) | 불변 조건 | 임의 기록 상태에서 같은 위치 도착 · 이동 실패 · 취소 → `back` · `forward` 변화 없음 | PBT-03 |
| P-05 | PIDL 구간 (`ItemId::segments` · `prefixes` · `parent`, BR-N-07 · 15) | 왕복 + 불변 조건 | 임의 SHITEMID 목록으로 만든 PIDL 에서: 구간을 이어 붙이면 원래 바이트, `prefixes` 마지막 = 자신, 각 앞부분은 다음 앞부분의 앞쪽, `parent` = 끝에서 두 번째 앞부분 (루트면 `None`), 구간 수 = breadcrumb 구간 수. 잘못된 길이 · 잘린 바이트는 패닉 없이 거부 | PBT-02, PBT-03 |
| P-06 | 해석 중 사용자 이동 (BR-N-45, U1 미결 2) | 상태 기반 | 임의 순서의 주소 제출 · 기본 보기 안 이동 (`NavigationPending` · `LocationChanged`) · 트리 이동 · 작업 결과 (늦은 세대 포함) 에서: 사용자 이동이 시작된 뒤에 도착한 해석 결과는 `Navigate` 를 내지 않음, 내보낸 `Navigate` 는 항상 마지막 사용자 의도의 대상 | PBT-03 |
| P-07 | 주소 입력 분류 `classify` (BR-N-01) | 오라클 | 분류별 생성기 (공백 · 따옴표 감싸기, `shell:` · `file:` · 다른 스킴 · UNC (`\\` · `//`) · 드라이브 (`C:` · `C:x` · `c:\`) · 상대 (`..` · 한글 · 공백 · `%VAR%` 포함)) 의 생성 분류 = 결과 분류, 정리 (trim) 는 멱등 | PBT-03, 권고 PBT-04 |
| P-08 | 자동 완성 후보 (BR-N-09) | 불변 조건 | 임의 하위 폴더 목록 · 끝부분에서 후보 ⊆ 목록, 모두 끝부분으로 시작 (`fold_case`), 개수 ≤ 50, 이름순, 같은 상위 부분이면 작업 제출 없음 | PBT-03 |
| P-09 | 보기 상태 (BR-N-18 · 20 · 21) | 상태 기반 | 임의 순서의 `SetViewMode` · `SetSort` · `SetGroup` · `ViewReadBack` · 도착에서 pane 보기 상태 = 마지막 사용자 설정 (도착 · 폴더 대체가 바꾸지 않음) | PBT-03 |
| P-10 | 교체된 보기 해제 계획 `retire_plan` (BR-N-47) | 불변 조건 | 임의 교체 보기 목록 (시각 · 수) 과 상한에서: 계획 적용 뒤 남은 수 ≤ 상한, 해제 대상 = 가장 오래된 것들, 상한 이하면 빈 계획 | PBT-03 |
| - | 기본 단축키 표 (BR-N-51 · 56) | - | PBT 속성 없음: 표가 작아 예시 기반 전수 (맥락별 중복 없음, Ctrl+Shift+1 ~ 8 대응, 파일 조작 키 미포함) | N/A |
| - | 문자열 표 (BR-N-57 · 58) | - | PBT 속성 없음: 모든 `StrKey` 전수 예시 (비어 있지 않음, 자리 표시 수 = 호출 인수 수) | N/A |
| - | Ctrl+N 인수 · 상태 표시줄 문구 (BR-N-54 · 61) | - | PBT 속성 없음: 고정 형식, 예시 기반 | N/A |

- 속성은 업무 규칙에서 도출하고 생성기를 구현에 맞춰 좁히지 않음 (U1 리뷰 M7)
- 생성기 (PBT-07): U1 `tests/common/mod.rs` 에 추가 - 항목 목록 (이름 · 파일 이름 · 폴더 여부, 한글 · 대소문자 · 특수 문자), SHITEMID 목록 기반 PIDL (길이 0 · 최대 · 잘림 포함), 이동 명령 순서 (요청 · 도착 · 실패 · 취소 · 기록 이동, 같은 위치 비율 조절), 주소 입력 분류별 생성기 (정답 분류 포함). debug 스택 한도 대비 `BoxedStrategy`
- 설정 · 재현 (PBT-08 · 09): U1 과 같음 (`proptest`, 실패 seed = `proptest-regressions/`, 축소 켜짐)

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T08:46:43Z | 작성 (흐름 15개, 명령 대응표, 속성 P-01 ~ P-10) | navigation-functional-design-plan.md Q1 ~ Q14 답변 · AI 판단 항목 |
| 2026-12-08T09:11:17Z | 3절 자동 완성: 네트워크 상위면 후보 · 작업 제출 없음 (BR-N-62) | 사용자 답변 2026-12-08T09:09:08Z (NFR Design Q1-X) |
