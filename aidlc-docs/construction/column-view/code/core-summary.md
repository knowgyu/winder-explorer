# 비즈니스 로직 요약 - U4 column-view (`winder-core`)

- 범위: 계획 Phase A, Step C3 (열 상태 기계 · 바깥 이동 · 미리보기 · 키 표) · C4 (예시 기반 시험) · C5 (속성 기반 시험) · C6 (이 문서). 공개 API 골격 (C1 · C2) 은 Phase A0, 작성 2026-12-09
- 작업 방식: git worktree `u4-core` (브랜치 `u4-core`, 기준 main `2a6acf3`) 에서 Phase B (`winder-shell`) · Phase T (`tools`) 와 병렬 진행, 병합은 C12
- crate 성격 그대로: 순수 로직, 표준 라이브러리만 (새 crate 없음, dev = `proptest` 1.12), Windows 의존 없음, `#![forbid(unsafe_code)]`
- 시험: `cargo test -p winder-core` 403 통과 (무시 0). A0 대비 +52 (예시 +43 · 속성 +9). 작업 공간 전체 613 통과 · 0 실패 · 3 무시 (A0 = 561). `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 전체 시험 · 소스 검사 · 한글 리터럴 검사)
- 속성 시험 검증 (변이 4종, 모두 실패 확인 후 원복): 오른쪽 열 닫기 제거 (P-01), 늦은 세대 수용 (P-03), ↑ ↓ 로 활성 열 이동 (P-04), 같은 글자 순환 제거 (P-07)
- 성능 확인 (release, 1만 항목 열, 버린 측정 시험): 두 묶음 합치기 8.5 ms, 감시 다시 열거 반영 7.6 ms, Ctrl+A 0.3 ms, Shift+↓ 0.7 ms, 필터 1.1 ms (UI 스레드 50 ms 안)

## 1. 모듈 · 공개 API (C3 채움 · 추가분)

| 모듈 | 공개 API | 역할 | BR |
| --- | --- | --- | --- |
| `column` | `plan_navigation` (Activate · Rebuild · Reroot, 앞부분 = `ItemId::prefixes`, 새 경로 이름 = 열 항목에서 찾음), `type_ahead` (1초 이어 붙임, 같은 글자 n 회 = (n-1) mod 개수 번째, 제어 문자 무시), `preview_target` (마지막 열 기준, 항목 1회 훑기), `rename_prefix` (뿌리 · 열 폴더 · 항목 · 선택 · 기준 · 포커스, `watch::renamed_location` 재사용) | 순수 판정 | BR-C-12 · 30 · 33 · 37 · 50 |
| `preview` | `preview_watch` (5 s 취소 · +1 s 버림 · 이번 버림으로 > 2 = `Disable`), `preview_slot` 조건 보완 (칼럼뷰 = 열 모델이 있을 때만) | LC-40 · 44 | BR-C-36 · 40 |
| `sort` | `sort_items` (폴더 먼저 → 4종 기준 · 방향 → 이름 → `ItemId`), `logical_cmp` (전순서, 할당 없음), 추가 `item_cmp(&Item, &Item, &SortSpec) -> Ordering` | C-05 | BR-C-21 |
| `state` (`reduce`) | U4 `Command` 16개 처리 채움, U2 · U3 명령의 칼럼뷰 분기 (2절), 모든 명령 뒤 감시 집합 · 미리보기 · 세부 정보 대상 다시 계산 | 흐름 1 ~ 11 | BR-C-01 ~ 24 · 28 ~ 30 · 33 ~ 43 · 45 · 46 · 48 ~ 54 |
| `state` (하위 모듈, 비공개) | `state/columns.rs` = 열 상태 기계 (LC-34), `state/side.rs` = 미리보기 · 오른쪽 패널 (LC-40 · 44) | 파일 분리만 | - |
| `state` (비공개 필드) | `WindowState.aux`: 기본 보기 선택 (`DefaultViewSelection`), 칼럼뷰 동안 기본 보기 위치, 칼럼뷰를 나갈 때 선택할 항목, 감시 다시 열거 묶음, 마지막 감시 집합, 미리보기 추적 (자리 · 대상 · 세부 정보 대상 · 버린 스레드 수) | `reduce` 내부 | BR-C-17 · 18 · 39 · 48, LC-40 |
| `state` (동작 보완) | `PaneModel::is_loading` = 불러오는 중인 열 포함 (중지 버튼), `PaneModel::caps_at` = 그 폴더 열의 `caps` 우선 | 중지 · 버튼 활성 | BR-C-42 · 54 |
| `keymap` | 표 항목 3개 (2절 끝), 추가 `KeyChord::alt_shift` | 키 표 | BR-C-59 |
| `watch` | `ChangeEvent::ContentsChanged(ItemId)` (`location_change` = `None`) | 열 감시 알림 | BR-C-48 |
| A0 그대로 | `column` 타입 · 상수 · `column_watch_set` · `next_rescan_at`, `preview` 타입 · 상수, `task` 새 key · 종류 · 결과, `StrKey` 10개 | C4 · C5 시험 대상 | - |

## 2. 명령 → 상태 · 효과 (화면 · 서비스 계층이 쓰는 방법)

열 번호 `column` = 명령을 만든 순간의 `ColumnModel.columns` 번호. 칼럼뷰 pane = `PaneModel.column = Some` (보기 모드 `Column` 이고 검색 결과 화면이 아닐 때).

| `Command` | 판정 · 상태 변화 | `Effect` | 흐름 |
| --- | --- | --- | --- |
| `SetViewMode(p, Column)` | 이미 칼럼뷰 = 무시. 검색 결과 화면 = 모드 값만 (`ApplyView`). 그 밖 = 열 모델 (뿌리 = pane 위치, 열 0 선택 = 기본 보기 선택 중 뿌리 자식) | `ShowDefaultView(p, false)`, 첫 1회 `PrepareGraphics` + `SubmitTask(Graphics, PrepareGraphics, High)`, `SubmitTask(Column(p, id0), EnumerateColumn, High)`, `WatchFolders` | 1 |
| `SetViewMode(p, 그 밖)` (칼럼뷰였음) | 열 모델 버림 (열 작업 취소) | `ShowDefaultView(p, true)`, 기본 보기가 다른 위치면 `Navigate(p, 위치)` (기록 변화 없음, 도착 때 `SelectItems(활성 열 선택)`), 같으면 바로 `SelectItems`, `ApplyView`, 필터 있으면 `ApplyFilter`, `UnloadPreview` · `CancelTask(PreviewInfo)` · `WatchFolders([])` | 1 |
| `ColumnSelect{p, k, item, mode}` | 열 k 에 없는 항목 = 무시. 선택 적용 (Replace · Toggle · Extend, 표시 순서 = 활성 열이면 필터 적용 목록), 활성 ≠ k 면 활성 = k + 도착, 오른쪽 열 맞춤 (폴더 1개 = 교체, 이미 열려 있으면 그대로 · 중지된 열이면 다시 열거, 그 밖 = 닫음) | 닫힌 열 `CancelTask(Column)`, 새 열 `SubmitTask(Column, High)`, 도착 효과, 미리보기 효과 | 2 |
| `ColumnClear{p, k}` | 열 k 선택 해제 + 활성 + 오른쪽 닫음 | 같음 | 2 |
| `ColumnMove{p, mv, extend}` | ↑ ↓ Home End PgUp(n) PgDn(n) = 활성 열 안 (포커스 기준, 없으면 처음 · End 는 끝), `extend` = 범위. → = 선택이 폴더 · zip 1개면 그 열 (zip 은 이때 만듦) 로 활성 + 선택이 없으면 첫 항목. ← = 상위 열 활성, 열 0 = 뿌리의 상위 (새 열 0, 이전 뿌리 선택, 기존 열 작업 유지) | 같음 | 4 |
| `ColumnOpen{p, k, item}` | 파일 = 기본 동사 (선택에 들면 선택 전체), 폴더 · zip = 그 항목만 선택 → 활성 k → → 와 같음 | `SubmitTask(Open(n), OpenItems, High)` 또는 2 와 같음 | 4 |
| `ColumnTypeAhead{p, ch, now}` | 활성 열 (필터 적용 목록) 에서 `type_ahead`, 찾으면 그 항목만 선택 + 오른쪽 맞춤 (활성 · 기록 불변) | 2 와 같음 | 4 |
| `ColumnSelectAll(p)` | 활성 열 보이는 항목 전체 | 2 와 같음 | 4 |
| `ColumnResize{p, Index(k) \| Preview, w, all}` | 열 120 ~ 1200, 미리보기 열 200 ~ 1200 DIP 로 맞춤, 열 + `all` = 모든 열 + `default_width` | - | 6 |
| `ColumnChanged{p, folder}` | 그 폴더 열마다: `Ready` = 감시 다시 열거 (`rescan.pending = true`, `Ready` 유지, 묶음을 모아 마지막에 교체), 불러오는 중 = 처음부터 (High), 실패 = 다시 불러오기, 중지 = 그대로 | `SubmitTask(Column, Low)` | 9 |
| `TaskFinished(Column(p, id), g, ColumnItems{..})` | 새로 불러오기 = 묶음마다 합쳐 정렬, 마지막 = `Ready` + `caps` + 열에 없는 선택 제거 (단 다음 열 폴더 선택은 유지: 숨긴 폴더 바로 이동). 감시 다시 열거 = 마지막 묶음에서 교체, 사라진 선택 제거, 사라진 포커스 = 이전 목록의 다음 (없으면 앞) 항목. 이어서 오른쪽 열 맞춤, 활성 열이 닫히면 남은 가장 오른쪽 열 활성 + 도착 (`ReplaceCurrent`). 실패 = 항목 비움 + `Failed(요약)` (선택 · 오른쪽 열 유지), 취소 = `Stopped` | 2 와 같음 | 2 · 9 |
| `TaskSlow(Column(..))` | 불러오는 중이면 `Loading{slow: true}` | - | 2 |
| `NavigateRequested` · `GoBack` · `GoForward` · `HistoryJump` · 주소 해석 결과 · 메뉴 "열기" · 상위 찾기 결과 (칼럼뷰 pane) | U2 그대로 목적지 · 기록 방식 결정 → `plan_navigation`: Activate = 활성만, Rebuild = 유지 열 뒤 닫고 경로 열 (다음 경로 폴더 선택) · 대상 열 활성, Reroot = 열 1개 (새 열 번호). 파일 목적지 (`File{parent, item}` · 파일 위치 열기) = 대상 열에서 그 항목 선택. 이어서 도착 | Rebuild = 대상 열 `SubmitTask(High)` 먼저, 위 새 열 `Low`. 도착 = `SubmitTask(Describe)` · `SyncTree`. 기본 보기 `Navigate` 없음 | 5 |
| `GoUp(p)` (칼럼뷰) | 활성 열 > 0 = 상위 열로 바깥 이동 (기록 추가), 열 0 = 뿌리의 상위 (바탕 화면 = 무시, 뿌리 = 내 PC 이면 상위로 Reroot) | 5 와 같음 | 5 |
| `LocationRenamed(p, 새 위치)` (칼럼뷰) | 옛 · 새 식별자의 같은 끝 구간을 뗀 `from` · `to` 가 같은 상위면 `rename_prefix` + 도착 (`ReplaceCurrent`, 열 · 선택 유지). 이동 (상위가 다름) = 바깥 이동 (`ReplaceCurrent`) | 이름 변경 = 도착 효과만 | 9 |
| `FilterChanged(p, text)` (칼럼뷰) | 활성 열에만 바로 적용 (작업 없음), 숨은 선택 제거 + 오른쪽 맞춤. 활성 열이 바뀌면 (도착) 해제 | `CancelTask(Filter)` (진행 중이면) | BR-C-53 |
| `StopLoading(p)` (칼럼뷰) | 불러오는 중 열 = `Stopped` (항목 비움), 감시 다시 열거 = 취소 (`Ready` 유지) | `CancelTask(Column)` | BR-C-54 |
| `Refresh(p)` (칼럼뷰) | 모든 열 다시 열거 (High, 중지된 열 포함), 기본 보기 새로 고침 없음 | `SubmitTask(Column, High)` | - |
| `DisplayOptionsChanged` | U2 그대로 + 칼럼뷰 pane 모든 열 감시 다시 열거 | `SubmitTask(Column, Low)` | BR-C-20 |
| `SetSort(p, s)` (칼럼뷰) | U2 그대로 + 열린 열 모두 다시 정렬 (다시 열거 없음) | `ApplyView` (숨긴 기본 보기 동기화) | BR-C-21 |
| `SearchSubmitted` → 검색 결과 준비 (칼럼뷰) | 열 모델 버림 (모드 값 `Column` 유지) 후 U2 그대로 기본 보기 이동 | `ShowDefaultView(p, true)`, `ApplyView` (자세히), `Navigate` | BR-C-52 |
| `LocationChanged(p, loc)` | 칼럼뷰 동안 = 숨긴 기본 보기 이벤트라 무시 (`navigating` 만 정리), `NavigationPending` 도 무시. 칼럼뷰 모드 · 열 모델 없음 · 검색 밖 도착 = U2 도착 뒤 칼럼뷰로 복귀 (뿌리 = 도착 위치) | 복귀 = `ShowDefaultView(p, false)` + 열 0 열거 | BR-C-52 |
| `TaskFinished(Op(n), Done{created})` (칼럼뷰) | U3 그대로 + 활성 열 폴더가 상위면 활성 열 선택 = `created` (열에 아직 없으면 보관, 감시 다시 열거로 반영) | `SelectItems` · `BeginRename` (U3 그대로) | BR-C-42 |
| `ToggleSidePanel(x)` | 같은 값 = 끔, 다른 값 = 바꿈 | 자리 이동 = `UnloadPreview(이전)` + `SchedulePreview(새 자리)` | 10 |
| `SideWidth(w)` | `max(w, 200)` (창 폭 절반 상한은 화면 계층) | - | 10 |
| `DefaultViewSelection(p, items)` | 기본 보기 선택 보관 (미리보기 창 대상 · 칼럼뷰 전환 때 열 0 선택 · 세부 정보) | 미리보기 · 세부 정보 효과 | 10 |
| `PreviewSettled(slot, item)` | 지금 자리 · 대상 · `Settling(item)` · 끄지 않음일 때만 `Loading(item)` | `LoadPreview(slot, item)` | 3 |
| `PreviewReported(slot, item, outcome)` | 지금 자리 · 대상 · `Loading` 또는 `Shown` 일 때만: `Shown` · `NoHandler` · `Failed(요약)` (`Unloaded` = 무시) | - | 3 |
| `PreviewTimer(slot, item, now)` | `Loading(item)` 일 때만. 첫 타이머 = `PreviewWatch.started_at`, 이후 `preview_watch` | `CancelCall` = `CancelPreviewCall`, `Abandon` = `AbandonPreviewThread` + `Failed`, `Disable` = 같음 + `preview_disabled` | 3 |
| `PreviewDisabled` | `preview_disabled = true`, 단계 `Idle` | 진행 · 표시 중이면 `UnloadPreview(slot)` | 3 |
| `TaskFinished(PreviewInfo(p) \| Details, ..)` | 지금 대상 것만 `preview.info` · `preview.details` | - | 3 · 10 |
| `TaskFinished(Graphics, ..)` · `GraphicsReady(r)` | `Done` · `Ok` = `Ready`, 그 밖 = `Failed` | - | 11 |
| (모든 명령 뒤) | 감시 집합이 바뀌면 (위치 비교) 보관, 미리보기 대상 (활성 pane: 칼럼뷰 = 마지막 열 파일 · zip 1개, 기본 보기 = 미리보기 창이 켜졌을 때 선택 1개) · 자리가 바뀌면 이전 해제 · 정보 작업 대체 · 머묾, 세부 정보 대상 (세부 정보 창일 때만: 활성 열 · 기본 보기 선택, 없으면 현재 폴더) 이 바뀌면 대체 | `WatchFolders(set)`, `UnloadPreview` · `CancelTask(PreviewInfo)` · `SubmitTask(PreviewInfo, LoadPreviewInfo{item, thumbnail_px}, Low)` · `SchedulePreview(slot, item)`, `SubmitTask(Details, LoadDetails, Low)` · `CancelTask(Details)` | 3 · 9 · 10 |

- 효과 실행 쪽 약속 (UC · UP · D 가 지킬 것)
  - `PrepareGraphics` = 알림 (측정 지점 `graphics_start`) 일 뿐, 실제 작업은 바로 뒤 `SubmitTask(Graphics)` (작업 실행기가 `set_graphics_preparer` 의 준비 함수 실행). 화면 계층이 따로 작업을 내지 않음. 결과는 `TaskFinished(Graphics)` 로 `reduce` 가 받음, `GraphicsReady` 는 대체 경로 · 장치 손실 뒤 결과를 알릴 때 사용
  - `SchedulePreview(slot, item)` = 150 ms 타이머 (창당 1개, 새 예약 = 대체) → `PreviewSettled(slot, item)`. `UnloadPreview(slot)` 이 오면 그 자리 타이머도 멈춤
  - `LoadPreview` 실행 직후 `PreviewTimer(slot, item, now)` 1회 (시작 시각), 이후 `PREVIEW_TIMEOUT` (5 s) · `PREVIEW_TIMEOUT + PREVIEW_CANCEL_GRACE` (6 s) 에 1회씩 (또는 1 s 주기). `PreviewReported` · `UnloadPreview` 뒤에는 멈춤
  - `WatchFolders(set)` = 등록 차이만 맞춤. 다시 열거 간격 (`next_rescan_at`) 판정 · 시각 기록은 화면 계층 (LC-36): `ColumnChanged` 를 보낸 시각과 그 열 `rescan.pending` 이 `true → false` 로 바뀐 시각으로 직전 열거 시간을 잼. `Column.stale` · `RescanState.last_end` · `last_duration` 은 `reduce` 가 채우지 않음 (시계 없음)
  - 미리보기 썸네일 크기 = 자리 폭 DIP (미리보기 열 = `preview_width`, 오른쪽 패널 = `side_width`) x DPI / 96, 최대 1024
  - 열 아이콘 = 열거 결과 `Item.icon` (LC-35), 없으면 화면이 보이는 행을 `IconsNeeded` 로 요청 → `PaneModel.icons` (`IconLookups`, 상한 `ICON_LOOKUP_LIMIT` = 4096, 칼럼뷰를 떠나면 요청 취소 · 비움). C20 에서 U1 시험 패널 경로를 옮김
  - 두 번 클릭 (폴더) 을 "그 열 활성만" 으로 하려면 `ColumnOpen` 대신 `NavigateRequested(p, 그 폴더)` (= Activate, 첫 항목 선택 없음)

키 표 (BR-C-59, 전역 = 모든 맥락): Ctrl+Shift+9 = `ViewColumn`, Alt+P = `TogglePreviewPane`, Alt+Shift+P = `ToggleDetailsPane`. `find_conflicts` = 빈 목록. 열 안 이동 · 입력 검색 키는 표에 없음 (칼럼뷰 컨트롤).

## 3. 시험 목록

| 파일 | 수 | 내용 |
| --- | --- | --- |
| 신규 `tests/column.rs` | 18 | 선택 4종 결과 · 범위 · 토글, `plan_navigation` 3갈래 (내 PC 뿌리 포함), 바깥 이동 재구성 · 활성 · 뒤로 · 뿌리 밖, 위로 · 첫 열 ← (기존 열 작업 유지, 바탕 화면 끝), 늦은 세대 폐기, 감시 다시 열거 · 삭제 따라가기 · 포커스 · 다시 열거 간격, 이름 변경 (왕복 · `LocationRenamed`), 사라진 위치, zip 열기, 방향키, Enter · 기본 동사, 입력 검색, 너비, 중지 · 실패 · `slow`, 필터, 도착 · 기록 |
| 신규 `tests/preview.rs` | 8 | `preview_slot` 패널 3 x 보기 3 x 선택 5 전수 · `preview_target`, `preview_watch` 시간표, 머묾 · 로딩 · 결과 · 늦은 결과 · 정보 대체, 시간 감시 3회 → 끔, `PreviewDisabled`, 오른쪽 패널 자리 이동 · 세부 정보, 기본 보기 선택 대상 (DPI 192 썸네일), 칼럼뷰를 나갈 때 해제 |
| 신규 `tests/sort.rs` | 4 | 숫자 · 한글 · 대소문자 · 구두점 순서, 폴더 먼저 · 방향 · 동률, 날짜 · 유형 · 크기 · 4종 밖, `StrCmpLogicalW` 와 다른 사례 5종 기록 |
| 신규 `tests/column_prop.rs` | 7 | P-01 + P-04 (명령 16종 임의 순서), P-02, P-03, P-05 (오라클 + 적용), P-07, P-08, 선택 표시 순서 예시 1 |
| 신규 `tests/sort_prop.rs` | 3 | P-06 (순열 · 폴더 먼저 · 인접 순서 · 입력 순서 무관, 전순서, 숫자 구간 = 수 값) |
| 수정 `tests/state.rs` | +8 | 칼럼뷰 전환 · 장치 준비, 기본 보기 선택 이어받기, 칼럼뷰 나가기 (이동 · 선택), 주소창 파일 · 파일 위치 열기, 검색 동안 기본 보기 · 복귀, 숨긴 기본 보기 이벤트 무시, 정렬 · 표시 옵션 · 새로 고침, 조작 뒤 선택 · 열 폴더 능력 |
| 수정 `tests/keymap.rs` | +1 | U4 전역 키 3개 · 열 안 키 표 없음 · 충돌 없음 (U2 시험의 Ctrl+Shift+9 = 없음 단언은 0 만 남김) |
| 수정 `tests/strings.rs` · `task.rs` · `watch.rs` · `view.rs` | +3, 단언 추가 | 새 `StrKey` 10개 문구, 열 key · 새 key · 우선순위 · 열 묶음 마지막 판정, `ContentsChanged`, `ViewMode::Column` 이름 |
| 수정 `tests/common/mod.rs` | 생성기 | 가상 셸 `FakeShell` · 진행기 `ColumnRig` · 불변 조건 `column_invariants`, 폴더 나무 (깊이 · 폭 · zip · 숫자 섞인 한글 · 영문 이름), 칼럼뷰 명령 16종, `chain_model` · `nav_case` (P-05 · P-08), 입력 검색 키, 정렬 항목 · 기준 |
| `proptest-regressions/column_prop.txt` | seed 2 | P-02 이미 열린 폴더 경계, P-07 한글 1글자 후보 순환 경계 (둘 다 통과, 회귀용 보관) |

## 4. 설계와 달라진 점

| # | 설계 | 구현 | 이유 |
| --- | --- | --- | --- |
| 1 | P-02 "열 k 에서 폴더 D 선택 뒤 열 수 = k+2" | D 가 이미 열 k 의 선택 (= 열 k+1) 이면 BR-C-05 "변화 없음" 이 우선 (오른쪽 열 유지) | 두 문서 충돌, BR-C-05 가 더 구체적. 속성 시험에 두 갈래로 반영 |
| 2 | BR-C-29 "두 번 클릭 (폴더) = 그 열 활성만", Enter = → | `ColumnOpen` 하나로는 둘을 구분할 수 없어 폴더 · zip = → 와 같음 (첫 항목 선택) | 화면 계층이 두 번 클릭에 `NavigateRequested` 를 쓰면 설계대로 (2절 약속) |
| 3 | 흐름 11 `PrepareGraphics` 효과 → 장치 준비 작업 | `Effect::PrepareGraphics` 뒤 `SubmitTask(Graphics)` 를 `reduce` 가 함께 냄, 결과 = `TaskFinished(Graphics)` | 작업 세대는 `reduce` 의 작업 표만 발급 가능 (화면 계층이 직접 제출하면 결과가 늦은 결과로 버려짐) |
| 4 | `PreviewWatch.started_at` = 로딩 시작 | 로딩 중 첫 `PreviewTimer` 의 시각 | `PreviewSettled` 에 시각이 없음 (A0 시그니처 유지), 화면 계층이 `LoadPreview` 직후 1회 보냄 |
| 5 | LC-36 `RescanState` · `Column.stale` (core) | `reduce` 는 `rescan.pending` 만 관리, 시각 · `stale` 은 화면 계층 | `reduce` 에 시계가 없음 (`ColumnChanged` 에 시각 없음) |
| 6 | BR-C-50 열 폴더 이름 변경 (`FolderRenamed{from, to}`) | 현재 폴더 (또는 상위) = `LocationRenamed` 에서 옛 · 새 식별자의 같은 끝 구간을 떼어 `from` · `to` 를 구해 `rename_prefix` (같은 상위일 때만, 이동은 바깥 이동). 활성 열 오른쪽 열 폴더 이름 변경 = 상위 열 감시 다시 열거로 선택이 사라져 닫힘 (BR-C-49) | `from` · `to` 를 실은 명령이 없음 (A0 시그니처 유지) |
| 7 | 기본 보기 선택 (BR-C-17 · 39) | 기본 보기 pane 의 단일 선택 = 종류를 몰라 폴더도 미리보기 대상 (처리기 없음 = 아이콘 · 정보) | `DefaultViewSelection` 에 종류 없음 |
| 8 | BR-C-18 "SelectItems(활성 열 선택)" | 기본 보기 이동이 필요하면 도착 때 `SelectItems` (비공개 보관), 같은 위치면 바로 | 이동 전 선택은 이전 폴더에 적용됨 |
| 9 | (설계 없음) 새로 고침 · 표시 옵션 변경 | 칼럼뷰 = 열 다시 열거 (새로 고침 High, 표시 옵션 Low) | BR-C-20 · F5 의 칼럼뷰 의미 |
| 10 | (설계 없음) `is_loading` | 불러오는 중인 열이 있으면 참 (중지 버튼 · Esc 가 `StopLoading` 이 되게) | BR-C-54 |

## 5. 미결 · 다음 트랙에 넘김

| # | 항목 | 넘길 곳 |
| --- | --- | --- |
| 1 | 장치 손실 뒤 다시 준비 (LC-37 "다시 `SubmitTask(Graphics)`") 를 요청할 명령이 없음. 지금은 `graphics` 가 `Ready` · `Failed` 에서 다시 `Preparing` 으로 가지 않음 | 알려진 항목 (C20 판단: UC 가 화면 계층 스레드 1개로 같은 준비 함수를 불러 동작은 충족, core 명령 추가는 보류) |
| 2 | U1 시험 패널과 칼럼뷰 열 0 이 같은 작업 key (`Column(p, ColumnId(0))`) 를 씀. 결과 배분 = 열 모델이 있으면 칼럼뷰, 없으면 시험 패널. 둘을 동시에 켜면 서로 대체 | 해결 (C20 6952565: 시험 패널 · `PaneContent` · `ColumnTestState` · `ToggleColumnTestPanel` · `COLUMN_TEST_INDEX` 삭제) |
| 3 | 칼럼뷰로 바꿀 때 진행 중이던 기본 보기 이동 (`nav.pending`) 은 버림 (숨긴 기본 보기의 도착은 무시) | 기록만 |
| 4 | U5 여러 pane: 미리보기 대상 · 정보는 활성 pane 1개 기준 (비활성 칼럼뷰 pane 의 미리보기 열 정보 작업 없음) | U5 |
| 5 | 활성 열 오른쪽 열 폴더 이름 변경을 열 유지로 반영하려면 `from` · `to` 를 싣는 명령 필요 (4절 6) | UC C14 판단 |
| 6 | `ColumnModel` 직렬화 (U6 세션) 는 값 모양만 준비 (`Instant` 가 든 `type_ahead` 는 저장 대상 아님) | U6 |

## C20 반영 (2026-12-10)

- 삭제: `PaneContent`, `ColumnTestState`, `Command::ToggleColumnTestPanel`, `COLUMN_TEST_INDEX`, 시험 패널 열거 · 결과 함수
- 추가: `IconLookups` (`PaneModel.icons`), `ICON_LOOKUP_LIMIT`, `IconLookups::lookup_count`. `IconsNeeded` = 칼럼뷰 pane (`column` 있음) 만 받음, `columns::drop_model` 이 `Icons` 작업 취소 · 조회 결과 비움
- 시험: `tests/state.rs` 시험 패널 전용 5개 삭제 (열거 · 대기 표시 · 실패 · 이동 · 닫기 = `tests/column.rs` 가 칼럼뷰 열로 덮음), 아이콘 시험 5개는 칼럼뷰 pane 으로 옮김. `tests/task_prop.rs` 시험 패널 속성 1개 삭제 (열 세대 수용 = `column_prop` P-01 · P-04). 내부 시험 +2 (칼럼뷰를 떠나면 아이콘 비움, 조회 상한)
