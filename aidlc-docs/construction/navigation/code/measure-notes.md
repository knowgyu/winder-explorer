# U2 측정 기록 (N23 폴더 측정 모드 · N26 필터 측정)

N30 (U2 검증 보고서) 입력용. 측정 = 이 브랜치 (`u2-measure`) release 빌드, `pwsh -File tools/measure-folder.ps1` (기본값: 시나리오 전체, 각 10회, 첫 1회 판정 제외, idle 60초).

## 1. 측정 모드 (N23, LC-20)

| 항목 | 내용 |
| --- | --- |
| 명령줄 | `winder.exe --measure-folder <경로> --measure-scenario <navigate \| idle \| filter \| complete \| zip> [--measure-out <csv>] [--measure-idle <초>]`. 시나리오 기본 = `navigate`, 잘못된 시나리오 = 경고 후 보통 창. `--measure-startup` 과 함께 주면 폴더 측정이 우선 |
| 구조 | U1 `--measure-startup` 과 같은 모양: `winder-app` 이 관찰자 (`FolderObserver`) 를 `MainWindowConfig::folder_observer` 로 넣고, 첫 폴더 표시 뒤 1초 쉬고 시나리오 실행 → CSV 1줄 (UI 스레드 밖) → 창 닫기 (종료 코드 0). 60초 안에 안 끝나면 잰 값만 쓰고 닫음 (`timed_out` = 1) |
| 시나리오 진행 | `crates/winder-app/src/measure/folder.rs` `FolderRun` = 관찰 값 · 측정 지점만 보는 순수 상태 기계 (예시 시험 7개), 화면 조작은 `Action` 으로 돌려줌 |
| UI 연결점 | `crates/winder-ui/src/win/app/folder_measure.rs` (app.rs 하위 모듈). app.rs 에는 표시된 블록 1개 (모듈 선언) + 한 줄 호출 7곳 (`process` 앞뒤, `Effect::Navigate`, 이동 완료, `EnumDone`, `apply_filter`, 주 창 만들기 · 설정 필드). 주소창 `update_list` 에 `completion_shown` 한 줄 |
| 정상 실행 비용 | 관찰자가 없으면 연결점 = 스레드 지역 `bool` 1회 확인, 필터 판정 콜백 = 원자 읽기 1회. 타이머 없음 |
| 측정 중에만 | 5ms 관찰 타이머 (`MEASURE_POLL`, 실제 간격은 시스템 타이머 단위), 메시지 1건 처리마다 관찰. 관찰 타이머 메시지는 LC-06 감시에서 뺌 |
| `ui_max_ms` | LC-06 감시기의 메시지별 막힌 시간 (`Watchdog::last_busy`, 새 접근자) 을 측정 구간 동안만 따로 모은 최대 + 흉내 낸 입력 처리 시간. 측정 구간 = 첫 조작 (주소 제출 · 필터 첫 글자 · 주소 편집 시작) ~ 끝 + 500ms |
| 입력 흉내 | 주소 제출 = `AddressSubmitted` (Enter 와 같음), 필터 = 검색창 Edit 글자 바꾸기 (`EN_CHANGE` → 150ms → `FilterChanged`), 자동 완성 = 주소창 편집 시작 + Edit 글자 바꾸기 (`EN_CHANGE` → 100ms), zip 스크롤 = `IFolderView::SelectItem(마지막, SVSI_ENSUREVISIBLE)` |

### 시나리오 · 측정 지점

| 시나리오 | 폴더 | 진행 | 판정 열 |
| --- | --- | --- | --- |
| navigate | `files-10000` | 내 PC 시작 → 주소 제출 → 이동 호출 (`nav_call`) · 이동 완료 · 항목 처음 보임 (이동 완료 뒤 항목 수 > 0) · 항목 그리기 끝 (그 다음 관찰부터 그릴 창 없음) · `EnumDone` | `items_painted_ms`, `enum_done_ms` (이동 호출 기준) |
| filter | `files-10000` | 이동 → 0.5초 → (A) `file-00999` 10자를 30ms 간격 → 결과 반영 (필터 적용 뒤 `EnumDone` + 그릴 창 없음) → 필터 지움 → (B) 같은 10자를 200ms 간격 (글자마다 적용) → 결과 반영 | `filter_painted_ms` (A 마지막 입력 기준), `items` (AC-10-1 회귀) |
| complete | `dirs-1000` | 주소창 편집 시작 (`<경로>\`) → `dir-0` 5자 30ms 간격 → 완성 목록 표시 | `completion_shown_ms` (마지막 입력 기준) |
| zip | `zip-10000.zip`, `zip-1gb.zip` | navigate 와 같음 + 0.5초 뒤 끝까지 스크롤 → 그리기 끝 | `ui_max_ms` (시간 · 메모리 기록) |
| idle | `files-1000` (자세히 보기 기본) | navigate 와 같음 → 메모리 → 60초 유휴 → 메모리 | `idle_pws_mb` |

### CSV 계약 (shell-summary 5절) 과의 관계

- 계약 열 모두 그대로 (이름 · 단위 · 빈 칸 규칙). 스크립트 판정 로직 변경 없음
- 앱이 더 쓰는 참고 열: `utc`, `pid`, `items`, `filter_step_painted_ms`, `filter_thread`, `filter_ui_calls`, `filter_other_calls`, `filter_ui_ms_max`, `filter_other_ms_max`, `scroll_painted_ms`, `timed_out`, `idle_s`
- `tools/measure-folder.ps1` 수정 (같은 방향): 도움말에 참고 열 설명, filter 표에 N26 열 · 판정 호출 스레드 표시, zip 표에 `scroll_painted_ms`, filter 판정에 `items` 최대 ≤ 1 (AC-10-1 회귀 검사) 추가
- 기본 CSV (스크립트 없이 실행) = `%LOCALAPPDATA%\Winder\verify\folder-runs.csv`

## 2. 측정 결과 (N23)

측정 2026-12-08 (UTC 11:3x), Windows 11 Home 10.0.26300, 로컬 SSD, release 빌드 (`u2-measure` 최종 코드), 스크립트 종료 코드 0. 판정 = 첫 1회 제외 9회 (idle 은 1회). 시간 ms, 메모리 MB. 원본 CSV 는 임시 폴더 (보관 안 함), 값은 아래 표가 전부.

| 시나리오 · 지표 | 중앙값 | 최소 | 최대 | 기준 | 판정 |
| --- | --- | --- | --- | --- | --- |
| navigate: 첫 화면 `items_painted_ms` (1만 항목) | 106.1 | 104.9 | 130.0 | 중앙값 ≤ 200 | 통과 |
| navigate: 전체 열거 `enum_done_ms` | 71.0 | 69.3 | 84.0 | 중앙값 ≤ 1000 | 통과 |
| navigate: 항목 처음 보임 · 이동 완료 (참고) | 46.0 · 39.8 | 43.7 · 37.2 | 58.5 · 52.4 | - | 기록 |
| navigate: `ui_max_ms` | 22.5 | 21.6 | 24.0 | 최대 ≤ 50 | 통과 |
| navigate: 개인 작업 집합 · PrivateUsage | 12.2 · 16.3 | 11.9 · 15.9 | 12.9 · 17.0 | - | 기록 |
| filter: 마지막 입력 → 결과 반영 `filter_painted_ms` (지연 150 포함) | 259.2 | 253.8 | 266.4 | 중앙값 ≤ 350 | 통과 |
| filter: 필터 적용 시작 (참고, 지연 150 + 통과 집합 계산) | 176.9 | 167.6 | 181.3 | - | 기록 |
| filter: 글자마다 적용 (200ms 간격) 마지막 입력 → 결과 반영 (참고) | 244.5 | 232.1 | 260.1 | - | 기록 |
| filter: 결과 항목 수 `items` (`file-00999`) | 1 | 1 | 1 | 최대 ≤ 1 (AC-10-1) | 통과 |
| filter: `ui_max_ms` | 48.1 | 46.9 | 49.8 | 최대 ≤ 50 (AC-10-3) | 통과 (여유 0.2) → 병합 뒤 재측정 실패 (3.4절) |
| complete: 마지막 입력 → 완성 목록 `completion_shown_ms` (지연 100 포함) | 122.8 | 118.6 | 134.8 | 중앙값 ≤ 300 | 통과 |
| complete: `ui_max_ms` | 3.5 | 3.2 | 4.5 | 최대 ≤ 50 | 통과 |
| zip-10000.zip: 첫 화면 · 전체 열거 | 679.6 · 1,256.7 | 653.5 · 1,204.8 | 694.1 · 1,311.3 | 기록만 (NFR-06) | 기록 |
| zip-10000.zip: 끝까지 스크롤 → 그리기 끝 | 26.6 | 24.7 | 33.1 | - | 기록 |
| zip-10000.zip: `ui_max_ms` | 26.6 | 25.5 | 31.3 | 최대 ≤ 50 | 통과 |
| zip-10000.zip: 개인 작업 집합 · PrivateUsage | 15.1 · 19.7 | 14.9 · 19.4 | 15.9 · 20.2 | 기록만 | 기록 |
| zip-1gb.zip: 첫 화면 · 전체 열거 | 61.2 · 49.7 | 58.0 · 48.0 | 65.2 · 54.9 | 기록만 | 기록 |
| zip-1gb.zip: `ui_max_ms` | 26.4 | 26.0 | 27.8 | 최대 ≤ 50 | 통과 |
| zip-1gb.zip: 개인 작업 집합 · PrivateUsage | 9.4 · 13.2 | 9.3 · 12.9 | 9.9 · 13.7 | 기록만 | 기록 |
| idle: 1천 항목 자세히 보기 60초 유휴 뒤 개인 작업 집합 | 9.6 | - | - | ≤ 100 (NFR-04 (1)) | 통과 |
| idle: 60초 유휴 뒤 PrivateUsage · 측정 직후 개인 작업 집합 | 13.5 · 10.0 | - | - | - | 기록 |

- 첫 회 (캐시 차가움) 도 판정 값과 같은 범위 (시험 파일을 방금 만들어 디스크 캐시가 이미 따뜻함)
- zip-10000 은 셸 zip 폴더 자체가 느림 (이동 완료 이벤트까지 약 610ms, 열거 약 1.26초). UI 단일 작업은 31ms 이하라 NFR-06 판정만 통과, 시간은 기록 (재합의 필요 여부는 N30 판단)
- 시험 파일 (`%TEMP%\winder-measure\`) 은 스크립트가 끝에 지움. 띄운 창은 모두 앱이 스스로 닫음 (종료 코드 0, 강제 종료 0회)

## 3. 필터 측정 · 대안 판단 (N26)

### 3.1 먼저 찾은 결함: 이름 필터가 동작하지 않음 (AC-10-1)

| 항목 | 내용 |
| --- | --- |
| 증상 | 1만 항목 폴더에 필터를 넣어도 항목 수 그대로 (측정 `items` = 10000), `IFolderFilter::ShouldShow` 호출 0건 (판정 기록 `none`). 병렬 N25 패닉 주입에서도 같은 관찰 |
| 원인 | 보기 호스트 site (`BrowserSite`) 가 `SID_SExplorerBrowserFrame` 으로 자체 `ICommDlgBrowser` 를 준다 (zip 기본 동작 가로채기 BR-N-37). 이러면 기본 보기는 ExplorerBrowser 안쪽의 `ICommDlgBrowser` (= `IFolderFilterSite` 로 지정한 필터를 부르는 곳) 대신 호스트 것을 쓴다. 호스트 `IncludeObject` 는 항상 `S_OK`, `GetViewFlags` 는 `CDB2GVF_NOINCLUDEITEM` (항목마다 묻지 말 것) 이라 아무것도 걸러지지 않음 |
| 확인 | 실험으로 site 가 `ICommDlgBrowser` 를 주지 않게 하면 `ShouldShow` 가 UI 스레드에서 불리고 필터가 동작 (items = 1). 실험 코드는 되돌림 |
| 수정 (`explorer.rs`) | (3.4절 정정: 실제로 효과가 있었던 것은 `GetViewFlags` = 0 뿐. 판정은 `ShouldShow` 로 불리고 호스트 `IncludeObject` 는 0회라 아래 `IncludeObject` 판정 경로는 병합 뒤 지움) 호스트 `ICommDlgBrowser::IncludeObject` 가 같은 `NameFilter` 판정을 부르게 함 (`NameFilter::include`: 보기 → `IFolderView::GetFolder` (폴더) · `IPersistFolder2::GetCurFolder` (폴더 PIDL, 필터 폴더 확인용) → 공통 `judge`). `GetViewFlags` = 0 (항목마다 `IncludeObject`). `ShouldShow` 는 남겨 두고 같은 `judge` 를 씀. site 가 필터 개체를 함께 가짐 (생성 순서만 바꿈). zip 가로채기 · 메뉴 닫힘 알림은 그대로 |
| 회귀 검사 | `measure-folder.ps1` filter 판정에 `items` 최대 ≤ 1 추가 (필터가 다시 안 걸리면 실패). 보기 콜백은 실제 셸이 필요해 단위 시험 대신 측정 판정으로 둠 |
| N25 와 겹침 | N25 가 `ShouldShow` 에 패닉 주입을 넣었다면, 실제 경로는 이제 `IncludeObject` → `NameFilter::include` → `judge` 이므로 주입 위치를 `judge` (또는 `IncludeObject`) 로 옮겨야 함. 이 브랜치는 `ShouldShow` 본문을 `judge` 로 옮겼으므로 병합 때 충돌 가능 |

### 3.2 판정 호출 스레드 · 변경 1회당 UI 스레드 시간

판정 호출 기록 = 콜백 진입 ~ 끝 (`folder_measure::filter_call_start` · `filter_call_end`, 측정 모드만), 스레드 = UI 스레드 여부. 변경 1회 = 필터 입력 ~ 다음 입력 또는 결과 반영 사이 구간의 합.

| 조건 (10회) | 판정 호출 스레드 | 변경 1회당 UI 스레드 판정 시간 최대 (중앙값 · 범위) | `ui_max_ms` (중앙값 · 범위) | `filter_painted_ms` 중앙값 | 판정 |
| --- | --- | --- | --- | --- | --- |
| 수정 전 (`ShouldShow` 경로) | 호출 없음 | - | - | (필터 동작 안 함) | AC-10-1 실패 |
| 수정 후, 대안 없음 (항목마다 이름 판정) | UI 스레드만 (1회당 약 2만 3천 호출) | 25.8 (24.8 ~ 31.5) | 59.2 (51.0 ~ 85.6) | 253.5 | NFR-03 UI 50ms 실패 |
| 수정 후 + LC-16 대안 (최종) | UI 스레드만 | 9.7 (9.3 ~ 10.7) | 48.1 (46.9 ~ 49.8) | 259.2 | 통과 |

- 50ms 를 넘긴 메시지 = 검색창 필터 지연 타이머 `WM_TIMER (Winder.SearchBox)` 1건 (로그 Warn 50.1 ~ 66.2ms): `FilterChanged` → `apply_filter` → `IShellView::Refresh` 가 UI 스레드에서 동기로 1만 항목을 다시 채우고 그 안에서 `IncludeObject` 가 항목마다 불림
- 대안 발동 근거: 판정이 UI 스레드에서 불리고, 필터 변경 1회의 UI 스레드 단일 작업이 1만 항목에서 50ms 초과 (`FILTER_FALLBACK_TRIGGER`). 판정 시간만으로는 25.8ms 라 50ms 미만이지만, 판정이 다시 채우기 메시지 안에서 돌아 그 메시지 전체가 기준을 넘으므로 발동으로 판단 (⚠ 판단 근거를 N30 에서 확인 요청)

### 3.3 LC-16 대안 (발동, 계획 N26 대로)

| 위치 | 변경 |
| --- | --- |
| core `state.rs` | `FilterChanged` (비어 있지 않음) = `SubmitTask(Filter(pane), FilterNames { 지금 위치, 필터 })` (그동안 이전 결과 유지, 바로 `ApplyFilter` 안 함). 빈 필터 = `CancelTask(Filter)` + `ApplyFilter("")`. `Filter` 작업 실패 = 집합 없이 바로 `ApplyFilter` (가상 폴더 등은 콜백이 직접 판정). 도착 = 기존 `filter_set_ready` (지금 필터 것만 보관 → `ApplyFilter`) |
| core `filter.rs` | `FilterSet.seen` (계산 때 본 모든 항목 마지막 구간) + `lookup` (`Some(통과)` = 본 항목, `None` = 새 항목) |
| shell `shell_tasks.rs` | 변경 없음 (`FilterNames` 열거 · `FilterSet::compute` 는 Phase B 에 이미 있음) |
| ui `explorer.rs` · `app.rs` | `apply_filter` 가 상태의 통과 집합 (같은 필터) 을 `set_filter` 로 넘김. `judge` = 필터 폴더 확인 → 집합 조회 (자식 PIDL 첫 구간 바이트) → 처음 보는 항목만 `name_matches`. 필터 사양은 `Arc` 로 보관 (판정마다 폴더 PIDL 복사 없음) |
| 시험 | core `tests/filter.rs` `the_lookup_separates_known_failures_from_new_items`, `tests/state.rs` `filter_set_tasks_fall_back_or_cancel` · `the_filter_applies_until_another_folder_opens` (집합 경유로 수정) |

- 결과: 변경 1회당 UI 판정 시간 25.8 → 9.7ms, `ui_max_ms` 최대 85.6 → 49.8ms (통과), 입력 지연 253.5 → 259.2ms (작업 스레드 열거 약 20ms 추가, 기준 350 안)
- ⚠ 남은 위험 (→ 3.4절에서 원인 재분석, 병합 뒤 실패로 확인): filter `ui_max_ms` 여유 0.2ms. 남은 약 38ms 는 셸 보기 다시 채우기 (`IShellView::Refresh` 동기 처리) 자체라 판정 쪽으로는 더 줄이기 어려움. 더 느린 PC 에서는 넘을 수 있음 → N30 · Build and Test 에서 재확인, 넘으면 다시 채우기를 다른 방식 (예: 보기 항목 숨김 대신 열거 필터만 바꾸고 새로 고침을 나눔) 으로 재합의 필요

### 3.4 병합 뒤 재측정 · 원인 재분석 (2026-12-08, main 7c1670c 기준)

결론: 필터 변경의 UI 단일 작업 최대는 셸 보기 `IShellView::Refresh` 동기 처리 자체 (약 45 ~ 50ms) 가 차지하고, 우리 판정 (`ShouldShow`) 은 그 메시지 밖에서 돈다. Winder 코드 쪽으로는 50ms 아래 여유를 만들 수 없어 설계는 바꾸지 않고 Build and Test 확인 항목으로 남김 (⚠ 아래 "대안" 은 사용자 결정 필요).

| 측정 (release, filter 시나리오, 첫 1회 판정 제외) | `ui_max_ms` 중앙값 · 범위 | `filter_painted_ms` 중앙값 | `filter_ui_ms_max` 중앙값 | `items` | 판정 |
| --- | --- | --- | --- | --- | --- |
| 병합 직후 (10회) | 49.4 · 47.9 ~ 63.7 | 265.2 | 9.7 | 1 | NFR-03 UI 50ms 실패 |
| 수정 뒤 (5회, 판정 4회: `IncludeObject` 죽은 경로 제거 · 주입 지점 이동만, 시간 경로 변경 없음) | 51.0 · 49.5 ~ 52.6 | 274.5 | 9.6 | 1 | NFR-03 UI 50ms 실패 (기록) |

원인 분석 (임시 계측, 코드는 되돌림)

| 확인 | 결과 |
| --- | --- |
| 50ms 초과 메시지 | `WM_APP_MAILBOX` (LC-16 통과 집합 도착 → `ApplyFilter`) 1건씩. 메시지 = `set_filter` 0.4 ~ 1.9ms (이전 통과 집합 해제) + `IShellView::Refresh` 45 ~ 55ms + 화면 반영 0.01ms |
| `Refresh` 안의 판정 호출 | 0회. 판정 (`ShouldShow`, 변경 1회당 약 2만 회 = 항목당 2회, 합 약 9.7ms) 은 그 뒤 셸 보기 자체 메시지들에서 나뉘어 불림 (각 메시지 50ms 미만). 호스트 `IncludeObject` 는 측정 전체에서 0회 |
| `Refresh` 시간 | 화면에 행이 가득 (보기 항목 100 ~ 1만) = 45 ~ 55ms, 보기 항목 10 = 30 ~ 33ms, 1 = 20 ~ 22ms. 호출 직후 보기 항목 수 = 0 (다시 채우기는 비동기) |
| `Refresh` 안의 시간 (UI 스레드 표본 0.5ms 간격) | 전부 셸 내부: DirectUI 보기 요소 해체 · 재구성 (`DUI70` `Element::DestroyAll` · `Add` · 스크롤 막대 창 다시 만들기), UI 자동화 구조 변경 알림 (`NotifyWinEvent`, 표본의 약 27%), 셸 내부 대기 (`MsgWaitForMultipleObjectsEx`). Winder 콜백은 `QueryService` 36회 (무시할 수준) |
| 효과 없던 시도 | `IFolderView2::SetRedraw(false)` 로 감싸기 47 ~ 55ms, 보기 창 숨김 44 ~ 50ms, 보기 크기 0 으로 줄임 44 ~ 49ms, 같은 폴더로 다시 이동 (`BrowseToIDList`) = 보기를 다시 만들지 않아 필터 미적용 (items 1만) |
| 판정 쪽 줄이기 | 판정은 `Refresh` 메시지 밖이라 줄여도 최대값이 바뀌지 않음 (집합 조회 · 할당 줄이기 미적용) |
| 측정 훅 · 로그 | 측정 훅은 판정 콜백마다 `Instant` 2회 (판정 메시지 쪽, 최대 메시지 밖). 로그 · 상태 요약 반영 0.01ms |

대안 (검증된 것, 미적용, ⚠ 사용자 결정 필요)

| 안 | 내용 | 실측 (임시 구현) | 비용 · 위험 |
| --- | --- | --- | --- |
| A. 두 메시지로 나누기 (권장) | `ApplyFilter` 메시지에서 `IShellFolderView::RemoveObject(NULL)` (보기 비우기 0.6ms) → 약 30ms 뒤 타이머 메시지에서 `Refresh` | `Refresh` 23 ~ 27ms, `ui_max_ms` 최대 29.8 (2회) | 입력 → 결과 약 +30ms (중앙값 약 295 예상, 기준 350). `IShellFolderView` 는 "이후 버전에서 바뀔 수 있음" 표시된 구형 인터페이스 → 실패 시 바로 `Refresh` 로 대체. 지연 0 (바로 다음 메시지) 은 46 ~ 50ms 로 효과 없음. 대기 중 이동 · F5 · 재필터 처리, 측정 결과 반영 판정 (아래 측정 결함) 도 함께 고쳐야 함 |
| B. NFR-03 예외로 재합의 | 셸 클래식 메뉴처럼 "기본 보기 새로 고침 (셸 내부 동기 처리)" 를 50ms 판정에서 빼고 따로 기록 | - | 설계 · 요구 변경 (N30 · 사용자 승인) |
| C. 그대로 기록 | 51 ~ 55ms 를 Build and Test 확인 항목으로 | - | 더 느린 PC 에서 더 넘을 수 있음 |

측정 결함 (debug `items` = 10, 실제 결함 아님)

- 증상: debug 측정에서 `file-00999` 결과 항목 수 10 (= `file-0099` 결과)
- 원인: 측정 상태 기계 `FilterWait` (`crates/winder-app/src/measure/folder.rs`) 가 마지막 입력 뒤 첫 `FilterApplied` 를 필터 글자와 관계없이 받음. debug 처럼 느리면 앞 글자 (`file-0099`) 의 LC-16 집합이 마지막 입력 뒤에 도착 → 그 적용 · `EnumDone` 을 결과로 보고 항목 수를 읽음. 위 대안 A 임시 구현 (release) 에서도 `Refresh` 를 늦추자 같은 값 10 이 나와 같은 경로임을 확인
- 마지막 필터가 버려지지 않는 근거: core `filter_set_ready` 는 지금 필터 글자와 같은 집합만 받고, `apply_filter` 도 같은 글자 집합만 넘김 (옛 집합 적용 불가). TV-03 의 필터 'a' 도 보기 필터 글자 확인 뒤 주입 통과
- 고칠 곳 (3.5절에서 적용): `FilterWait` 가 기대 글자 (보기 필터 글자) 와 같은 적용만 받게. release 판정 (`items` 1) 에는 영향 없음

### 3.5 대안 A 적용 · 측정 결함 수정 (2026-12-27, 이슈 #6 · #7)

`apply_filter` = 보기 비우기 → 30ms 타이머 → `Refresh` (3.4절 대안 A). 비우기를 할 수 없는 보기는 바로 `Refresh`. `FilterWait` 는 마지막 입력과 같은 글자의 적용만 결과로 받음.

| 측정 (release, filter, 같은 PC · 같은 날) | `ui_max_ms` 중앙값 · 최대 | 마지막 입력 → 결과 중앙값 · 최대 | `items` 최대 | 판정 |
| --- | --- | --- | --- | --- |
| 1.0.3 (11회) | 54.1 · 65.9 | 256.7 · - | 10 (측정 결함) | 실패 |
| 적용 뒤 (준비 1회 + 판정 10회) | 27.3 · 34.5 | 284.2 · 319.5 | 1 | 통과 |

- 비우면 선택이 풀리므로 선택 · 초점을 기억했다가 열거가 끝나면 되살림 (500개까지, 그보다 많으면 1.0.3 과 같이 풀림)
- 셸은 보기에 없는 항목의 선택 요청을 기억했다가 나중에 나타나면 고름 (실측). 새 필터가 가린 항목은 되살리지 않음: 그대로 넘기면 필터를 지울 때 사용자가 새로 고른 항목에 더해짐

### 3.6 색인 없는 위치의 이름 검색 (2026-12-27)

색인이 없는 위치에서 Windows 검색은 20초 뒤에도 결과 0건 (이 PC, 사용자 폴더가 색인에서 제외됨). 폴더 목록만 읽는 이름 검색 (`scan.rs`) 으로 바꿈.

| 측정 (release, 이 PC, 한 번 읽은 폴더) | 값 |
| --- | --- |
| 파일을 열어 보는 방식, 처음 (36,132개, 5,000개에서 추산) | 약 156 s |
| 저장소 폴더 (약 3만 6천 개) 전체 | 0.04 ~ 0.06 s |
| 상위 작업 폴더 (약 14만 개) 전체 | 0.26 ~ 0.35 s |
| 사용자 폴더 전체 (약 94만 개) | 약 4.5 s (첫 결과 약 0.4 ~ 0.75 s) |
| 결과 10,000개일 때 최장 멈춤 (실제 창, 마지막 빌드 6회) | 16 ~ 34 ms (기준 50 ms) |

- 셸 결과 폴더는 새 화면에 항목을 더하고 바로 정렬하면 항목을 모두 잃음 (20번 중 20번). 100 ms 뒤 정렬 = 0번
- 셸 결과 폴더는 지우거나 이름을 바꾼 항목을 고치지 않음. 검색 범위의 변경 알림을 받아 해당 항목만 고침
- 다른 보안 프로그램을 쓰는 PC 에서는 재지 않음

## 4. 남은 항목

- NFR-03 filter UI 단일 작업 최대 50 ms 초과: 대안 A 적용으로 해소 (3.5절)
- NFR-03 필터 2조건 중 "글자 사이 200ms" 조건은 `filter_step_painted_ms` · `ui_max_ms` 에 포함 (별도 판정 열 없음)
- zip "복사 시작 중 UI 응답" 은 측정하지 않음 (파일 조작은 U3, 측정 모드는 파일을 쓰지 않음)
- 측정 모드 UI 연결점은 단위 시험 대신 실제 실행 (이 문서 값) 으로 확인. 상태 기계 · CSV · 명령줄은 예시 시험 (`winder-app` 9개)
