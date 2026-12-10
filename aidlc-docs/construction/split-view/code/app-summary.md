# 앱 · 셸 계층 요약 - U5 split-view (`winder-app` · `winder-shell`)

- 범위: 계획 Step S6 (shell `PaneFault`), S14 (새 창 레이아웃 인수), S15 (분할 측정), S16 (검증 메뉴 TV-08), 작성 2026-12-10
- 새 crate · `windows` feature 없음. `tools/check.ps1` 통과

## 1. 파일

| 파일 | 변경 | 내용 | LC · BR |
| --- | --- | --- | --- |
| `winder-shell/src/probe.rs` | 수정 | debug `PaneFault::HangEnumerate(PaneId)`, `arm_pane_fault` · `pane_fault` (원자 값 1개) | LC-53, BR-S-25 |
| `winder-shell/src/shell_tasks.rs` | 수정 | `hold_for_pane_fault`: 건 pane 의 `Enumerate` · `EnumerateColumn` · `FilterNames` 를 취소까지 멈춤 (20 ms 간격 확인, 로그 1줄) | LC-53 |
| `winder-shell/src/system.rs` | 수정 | `launch_new_window(arg, options)`: 옵션을 경로 앞에 | BR-S-24 |
| `winder-app/src/launch.rs` | 수정 | 숨은 옵션 `--layout <1\|2\|2v\|3\|4>` · `--ratios <x>,<y>` → `AppArgs::layout` (잘못된 값 = 무시 + 경고, 1분할), 시나리오 `split` · `split-drag` · `split-idle` · `split-fault` | BR-S-24, LC-52 |
| `winder-app/src/main.rs` | 수정 | `MainWindowConfig::layout`, 분할 시나리오 = `SplitMeasureObserver` | - |
| `winder-app/src/measure/split.rs` | 신규 | 분할 측정 순수 상태 기계 (`SplitRun`) + 관찰자, CSV 열 `layout_painted_ms` · `layout_painted_max_ms` · `pane_first_item_ms` · `pane_first_item_max_ms` · `split_panes` · `fault_pane` | LC-52 |
| `winder-app/src/measure/folder.rs` · `column.rs` | 수정 | CSV 머리 · 줄에 U5 열 덧붙임 (`ColumnMetrics::split`) | LC-52 |
| `winder-app/src/verify/split.rs` | 신규 | TV-08 (아래 3절) | BR-S-25 |
| `winder-app/src/verify/mod.rs` | 수정 | TV-08 연결, `--verify safe` 에 TV-08 포함 | - |
| `winder-core/src/verify.rs` | 수정 | `TvId::Tv08` | - |
| `winder-ui/src/win/app/split_measure.rs` | 신규 | `SplitDriver` (레이아웃 · 경계 · 활성 · 칼럼뷰 명령 발행, pane 별 항목 수), 상태 요약 `UiSnapshot::split` · `pane_items` | LC-52 |
| `tools/measure-folder.ps1` | 수정 | 분할 시나리오 4개 (시험 폴더 `files-1000`), 판정, `-FaultExe` (split-fault = debug exe) | - |

## 2. 측정 시나리오 (`tools/measure-folder.ps1`)

| 시나리오 | 진행 | 판정 |
| --- | --- | --- |
| `split` | 2 좌우 → 4 → 2 상하 → 3 → 1 → 4 → pane 2 · 3 · 4 · 1 활성 | `layout_painted_max_ms` <= 100, `pane_first_item_max_ms` <= 300, `ui_max_ms` <= 50 |
| `split-drag` | 4분할 → 경계 끌기 60번 (16 ms) | `ui_max_ms` <= 50 |
| `split-idle` | 4분할 (pane 마다 1천 항목) → 유휴 | `idle_pws_mb` <= 150 |
| `split-fault` | (debug) pane 4 칼럼뷰 → 숨김 → 멈춤 켬 → 4분할 (pane 4 열 다시 읽기 멈춤) → 다른 pane 활성 → 숨김 → 멈춤 끔 | `ui_max_ms` <= 50 |

- 실행 확인 (debug 1회, 판정 아님): `split`, `split-fault` 모두 끝까지 진행 · CSV 기록 (`timed_out` 0). release 판정은 S22

## 3. TV-08 (`--verify TV-08`, safe 포함)

| 단계 | 확인 |
| --- | --- |
| (1) | 레이아웃 5종 → 보이는 pane 마다 첫 항목 (5 s 한도), 전환 구간 UI 응답 (NFR-03) |
| (2) | `ActivatePane` 2 → 3 → 4 → 1, `CyclePane` 거꾸로 → 4, 앞으로 → 1 |
| (3) | pane 4 칼럼뷰 열 다시 읽기를 멈춘 채 4분할 → pane 1 ~ 3 첫 항목 · 활성 바꾸기 · 2분할 숨김 (작업 취소), 구간 UI 응답 (NFR-06) |
| 확인 목록 | 활성 테두리, 경계 끌기 · 두 번 클릭, pane 간 끌어 놓기 · 붙여넣기, Ctrl+N 새 창 레이아웃 |

- debug 실행 결과 (2026-12-10): (1) ~ (3) 통과, 판정 = 확인 필요 (확인 목록 남음)

## 4. 설계와 다른 점

| 항목 | 내용 |
| --- | --- |
| 열거 멈춤 대상 | 기본 보기는 셸 (`IExplorerBrowser`) 이 스스로 열거해 Winder 작업이 없음 → 멈춤 주입은 칼럼뷰 pane (`EnumerateColumn`) 으로 확인. 기본 보기 pane 의 느린 열거 격리는 Build and Test 실제 네트워크 시험 (TV-07 과 함께) |
| 검증 메뉴 `PaneFault` 켜기 · 끄기 | 메뉴 항목 대신 TV-08 · `split-fault` 가 스스로 켜고 끔 (수동 토글 불필요) |
| 측정 시나리오 수 | 계획 3개 + 주입 시나리오를 `split-fault` 로 분리 (4개) |
