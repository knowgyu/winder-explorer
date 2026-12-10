# 진입점 · 측정 · 검증 요약 - U4 column-view (트랙 D, `winder-app` + `winder-ui` 측정 연결점)

- 범위: 계획 Phase D, Step C18 (칼럼뷰 측정 시나리오 `--measure-folder column*`) · C19 (검증 메뉴 확장, debug). 작성 2026-12-09
- 작업 방식: git worktree `u4-app` (브랜치 `u4-app`, 기준 main `7b5c5d3`) 에서 트랙 UC (`u4-ui-column`) · UP (`u4-ui-preview`) 와 병렬. 병합 = C20
- 새 crate 없음, `Cargo.lock` 그대로. `win/app.rs` · `lib.rs` · `ids.rs` · `win/mod.rs` 수정 없음
- 시험: `pwsh -File tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 전체 시험 645 통과 · 0 실패 · 4 무시 · 소스 검사). winder-app 단위 시험 +10 (칼럼뷰 진행기 9, 시나리오 이름 1)
- 잠긴 PC: 측정 · GUI 검증은 실행하지 않음 (C25). 작은 임시 폴더로 `column-deep` 1회 연기 확인만: CSV 45열 (U2 27 + U4 18), `pid` = winder.exe, UC 지점이 없어 `timed_out = 1` (예상대로), `graphics_ready_ms` 기록, 프로세스 · 임시 폴더 정리

## 1. 파일

| 파일 | 구분 | 내용 |
| --- | --- | --- |
| `crates/winder-ui/src/win/app/column_measure.rs` | 채움 | 측정 연결점 (`point` · `command` · `effect` · `fill_snapshot` · `teardown`), 사건 `ColumnEvent`, 요약 `ColumnSnapshot` · `ColumnState` · `PreviewStage`, 관찰자 손잡이 `ColumnDriver` (`driver()`), `start` · `stop` · `take_events` · `input_max` · `reset_input_max`, `GraphicsPath::csv` |
| `crates/winder-ui/src/win/probe.rs` | 수정 | `UiSnapshot.column_view: ColumnSnapshot` (U4 검증 · 측정 공용 요약), 머리말 (주입 지점 = 셸 미리보기 스레드) |
| `crates/winder-app/src/launch.rs` | 수정 | `FolderScenario` 6개 추가 (`column` · `column-large` · `column-deep` · `column-preview` · `column-watch` · `column-idle`), `is_column`, `ALL` |
| `crates/winder-app/src/measure.rs` · `main.rs` | 수정 | `column` 모듈 등록, 칼럼뷰 시나리오 = `ColumnMeasureObserver` (같은 `folder_observer` 자리) |
| `crates/winder-app/src/measure/folder.rs` | 수정 | `CSV_HEADER` 끝에 U4 열 18개, `csv_row` · `write_and_close` 에 칼럼뷰 결과 인수, `Arrival` 재사용 (`pub(super)`) |
| `crates/winder-app/src/measure/column.rs` | 신규 | 순수 진행기 `ColumnRun` (단계 표 · 사건 · 관찰), 관찰자 `ColumnMeasureObserver` (응답 확인 `ResponsivenessProbe`), 시험 9개 |
| `crates/winder-app/src/verify/column.rs` | 신규 | TV-05 칼럼뷰 열, TV-03 미리보기 오류 주입, U3 `SurfaceMenu` 계기 (칼럼뷰 창), TV-07 (8) 응답 없는 칼럼뷰 열 |
| `crates/winder-app/src/verify/{mod,screen,system,runner}.rs` | 수정 | 위 함수 연결, U1 시험 패널 참조 제거 (`ToggleColumnTestPanel` · `PaneContent::ColumnTest` · `column_items` 등 verify 사용 0건) |

`win/app/folder_measure.rs` 는 고치지 않음: `FolderDriver` 의 `inner` 가 비공개라 칼럼뷰 조작은 `column_measure::driver()` (주 창 `current()`) 로 얻는다.

## 2. 측정 (C18, LC-45)

명령줄 · CSV 계약 = C11 `tools/measure-folder.ps1` 머리말 그대로 (새 앱 인수 없음). 모든 칼럼뷰 시나리오의 앞부분 = 첫 폴더 표시 + 1 s → 기본 보기 주소 이동 `<경로>` (U2 도착 판정) → 0.5 s → 측정 구간 시작 (UI 최대 · 응답 확인 초기화).

| 시나리오 | 진행 (입력 흉내 = 칼럼뷰 명령 직접 발행) | 주요 열 |
| --- | --- | --- |
| `column` | `SetViewMode(Column)` (첫 전환) → 열 0 `dir-01` 선택 → ↓ 20회 (150 ms 간격) → ↓ 키 반복 50회 (30 ms) → 자세히 → 칼럼뷰 두 번째 전환 | `switch_painted_ms` · `switch2_painted_ms` · `next_col_painted_ms` (21회 중앙값) · `next_col_painted_max_ms` · `graphics_*` |
| `column-large` | 전환 → 열 0 `files-10000` 선택 → → (그 열 활성) → 0.3 s → End | `col_first_painted_ms` · `col_enum_done_ms` · `scroll_end_painted_ms` |
| `column-deep` | 전환 → 주소 제출 `<경로>\d01\...\d12` (이름으로 만듦) | `deep_target_painted_ms` · `deep_all_ready_ms` |
| `column-preview` | 미리보기 창 켬 → 전환 → `preview-1.txt` (표시까지) → `preview-2.pdf`, 로딩 중 `preview-3.png` (취소) → 자세히 → 기본 보기 선택 `preview-1.txt` (`DefaultViewSelection`) | `preview_shown_ms` (마지막 표시) · `preview_unload_ms` |
| `column-watch` | 전환 → `files-10000` 선택 → 다시 열거 반영 1회 이상 + 다시 열거 요청 · 반영이 5 s 없음 + 진행 중 다시 열거 없음 → 끝 | `rescan_count` · `rescan_busy_ms` · `rescan_last_applied_utc` |
| `column-idle` | 전환 → 주소 제출 `<경로>\d01\...\d12\files-10000` → 모든 열 `Ready` → `image.png` 선택 (처리기 단계 끝 + 정보 · 썸네일) → 끝 → `--measure-idle` 초 유휴 | `idle_pws_mb` |

- 시간 기준: 명령 시각 = 관찰자가 명령을 보낸 관찰 시각. 열 지점 = 그 명령 뒤 첫 관찰의 대상 열 (`active + 1`, 스크롤 = 활성 열, 깊은 경로 = 열 12) `ColumnId` 의 첫 지점. 열 모델을 다시 만들면 `ColumnId(0)` 이 다시 쓰여 지점 목록은 "시각 이후 첫 것" 으로 찾음
- ↓ 표본은 앞 선택의 다음 열이 그려진 뒤에만 다음 ↓ 를 보냄 (150 ms 는 최소 간격). 느린 표본이 다음 선택에 덮여 사라지는 편향을 막기 위함 (계획의 "150 ms 간격" 해석). 파일에 닿은 ↓ (다음 열 없음) 는 표본 없음
- `ui_max_ms` = U2 값 (LC-06) 과 `column_measure::input_max` (흉내 낸 명령의 `dispatch` 시간) 중 큰 값. `probe_max_ms` = 측정 구간 `ResponsivenessProbe` 최장 무응답 (250 ms 확인 시간 초과 구간만 세는 근사, U3 와 같음)
- `graphics_path` = UC 지점 `GraphicsUi` 가 없으면 빈 칸. `rescan_last_applied_utc` = 단조 시계 시각을 끝에 벽시계로 환산 (ms 근사)
- U2 시나리오 행의 U4 열은 빈 칸 (`rescan_count` 포함). 칼럼뷰 시나리오의 `items` = 끝났을 때 활성 열 항목 수
- 한도: 첫 관찰부터 60 s (`RUN_TIMEOUT`) → 잰 값만 쓰고 `timed_out = 1`. 선택할 이름이 열에 없음 = Warn 로그 + 같은 처리

## 3. 검증 메뉴 (C19, debug)

검증 메뉴 항목 자체는 `TvId` 표 (`win/app.rs` · core) 라 새 메뉴 항목을 만들지 않고, 기존 TV 안에 U4 단계를 넣었다.

| TV | 추가 · 변경 | 자동 (`--verify safe`) |
| --- | --- | --- |
| TV-05 | 대상 = U1 시험 패널 → 실제 칼럼뷰 열 1개 (BR-C-58). 1천 · 1만 파일 → `SetViewMode(Column)` → 열 0 첫 묶음 · 마지막 묶음 (기록) → 열 이동 명령 (PageDown 40 · End · Home · ↓ 50 · End, 15 ms) 동안 UI 응답 (NFR-03 판정). 칼럼뷰 창 · 장치 상태 기록. 아이콘 대기 확인은 삭제 (열 아이콘 = 열거 결과) | 예 |
| TV-03 (6) | 미리보기 오류 주입 (LC-46, `winder_shell::probe::arm_preview_fault`): 시험 폴더 .txt 10개, 칼럼뷰 열 0 에서 ↓ 로 다음 파일. 기준 (주입 없음) → `Panic` (Failed · Error 1줄 · 다음 선택 정상 · 창 응답) → `ComError` (Failed · Error 0 · 주입 WARN 줄 ≥ 1 · 다음 선택 정상) → `Hang` 3회 연속 (각 로딩 → `Failed` 가 5 s ± 0.5 s) → 끔 여부 기록 → 다음 선택 정상. 구간 UI 응답 판정 | 예 (약 30 s) |
| TV-03 (5) | U3 `SurfaceMenu` 계기 = 칼럼뷰 창 (`UiSnapshot.column_view.view_hwnd`) 에 키보드식 메뉴 → Esc | 예 |
| TV-07 (8) | NFR-06: 로컬 시험 폴더 칼럼뷰 → 응답 없는 주소 (192.0.2.230 ~ 249) 로 `NavigateRequested` (새 뿌리 열 0) → 대기 표시 (`Loading{slow}`) → 막힌 동안 오른쪽 패널 켜고 끄기 · 로컬 폴더 열 0 (3 s) · 하위 열 (2 s) → 다시 열고 `StopLoading` → `Stopped` (2 s) → 구간 UI 응답 | 아니오 (메뉴에서 직접, 실행하지 않음) |
| 공통 | `Runner::show_explorer` = 칼럼뷰면 자세히로 전환 (시험 패널 토글 대체) | - |

## 4. 계획 · 설계와 다른 점

| # | 계획 · 설계 | 구현 | 이유 |
| --- | --- | --- | --- |
| 1 | C19 "`PreviewFault` 메뉴 항목" | TV-03 안의 단계 (새 메뉴 항목 없음) | 메뉴 = `TvId` 표 (`win/app.rs`, core), 트랙 D 소유 밖. U3 `OpsFault` 와 같은 방식 |
| 2 | NFR-08 "`Hang` 3회 연속 = 처리기 미리보기 끔 · Warn 1건" | 3회 시간 초과 (5 s ± 0.5 s) 만 판정, 끔은 기록 | 트랙 B 의 `Hang` = 취소 가능 대기라 5 s COM 호출 취소로 풀림 → 버림이 없어 끔 (버림 > 2) 이 이 주입으로 재현되지 않음. 끔 경로 = core `preview_watch` 단위 시험. 끔까지 주입으로 보려면 취소되지 않는 대기 변형이 필요 (트랙 B · C20 판단) |
| 3 | C18 "↓ 20 (150 ms)" | 150 ms 최소 간격 + 앞 다음 열이 그려진 뒤 | 표본 유실 방지 (2절) |
| 4 | C18 "1만 항목 열 끝까지 스크롤" | → 로 그 열 활성 (첫 파일 선택) 뒤 End (열 이동 명령) | 열 세로 스크롤만 하는 명령 · UC 함수 없음. 키보드 End 가 사용자 동작. 파일 선택으로 미리보기 열 정보 작업이 함께 돎 |
| 5 | C18 "기본 보기에서 같은 선택" | `DefaultViewSelection(pane, [item])` 직접 발행 (칼럼뷰에서 찾은 `ItemId`) | 기본 보기 선택 이벤트 경로 (UP `on_default_selection`) 와 같은 명령. 실제 기본 보기 화면 선택은 바뀌지 않음 |
| 6 | 계획 소유 표의 `win/app/folder_measure.rs` 수정 | 수정 없음 | `current()` 로 칼럼뷰 손잡이를 얻어 필요 없음 |
| 7 | TV-07 확장 "다른 열 지연 없음" | 응답 없는 열은 새 뿌리 (열 1개) 라 같은 칼럼뷰 안 다른 열과 나란히 둘 수 없음 → 막힌 동안 로컬 폴더 열 0 · 하위 열 열기로 확인 | 로컬 폴더 아래 응답 없는 하위 폴더를 만들 수 없음 |

## 5. 의존하는 UC · UP 동작 (병합 뒤 C25 에서 확인)

| 트랙 | 동작 |
| --- | --- |
| UC | `column_measure::point(ColumnPainted)` = 항목이 든 열의 첫 그리기마다 1회, 열 모델을 다시 만들면 (칼럼뷰 재진입 · 새 뿌리) 다시 1회 |
| UC | `point(ScrollEndPainted)` = 활성 열 마지막 행이 보이는 그리기 (End 뒤) |
| UC | `point(GraphicsUi { path, elapsed })` = UI 스레드 장치 단계 1회 (없으면 `graphics_path` 빈 칸) |
| UC | `point(RescanApplied { busy })` = 감시 다시 열거 반영마다, `ColumnChanged` 는 UC 가 묶음 · 간격 뒤에만 보냄 (`column-watch` 끝 판정의 "조용 5 s") |
| UC | `column_ui::view_hwnd` = 보이는 칼럼뷰 창 (TV-03 `SurfaceMenu` 계기 · TV-05 기록), 칼럼뷰 창 `WM_CONTEXTMENU` (키보드식, lParam -1) → U3 `shell_ui` 메뉴 경계 (`OpsFault::SurfaceMenu`) |
| UC | `ColumnMove` · `ColumnSelect` 처리 결과를 그리기 · 미리보기 열 자리 (`preview_host::place`) 로 반영 (TV-03 미리보기 주입은 칼럼뷰 미리보기 열에 로딩됨) |
| UP | `point(PreviewShown)` · `point(PreviewUnloaded)` = 지금 세대 보고만 (`on_report`) |
| UP | `LoadPreview` → 처리기 로딩, 시간 감시 (C0 타이머) → 5 s `CancelPreviewCall` → `preview_host::cancel_call` (Hang 해제 → `Failed`) |
| UP | 오른쪽 패널 미리보기 창 (`ToggleSidePanel(Preview)`) 에서도 처리기 자리 배치 · 로딩 (`column-preview` 기본 보기 단계) |
| core (병합됨) | `SetViewMode(Column)` = 열 모델 · 장치 준비, 칼럼뷰 pane `AddressSubmitted` = 재구성 (대상 열 먼저), `TaskFinished(Column)` 마지막 묶음, `preview.phase` 단계 |

## 6. C20 연결 줄 (반영 결과)

- 추가 연결 줄 없음 (C12 연결점만 사용)
- `Inner.column_measure` 필드 삭제 (사건은 스레드 지역 값)
- U1 시험 패널 삭제 (C20 6952565): `UiSnapshot` 의 `content` · `column_items` · `column_loading` · `column_slow` · `column_error` · `column_hwnd` · `pending_icons` 삭제, verify 사용 0건 그대로
- `Hang` 3회 → 끔 재현용 취소 불가 대기 변형: 만들지 않음 (알려진 항목, 끔 경로 = core `preview_watch` 단위 시험)
