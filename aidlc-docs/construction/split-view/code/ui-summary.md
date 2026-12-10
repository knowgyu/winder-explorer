# 화면 계층 요약 - U5 split-view (`winder-ui`)

- 범위: 계획 Phase C, Step S7 (배치) · S8 (pane 대기열) · S9 (경계 · 활성 · 테두리) · S10 (키 · 메뉴) · S11 (pane 간 드롭) · S12 (시험) · S13 (이 문서), 작성 2026-12-10
- 새 crate · `windows` feature 없음. `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 전체 시험 · 소스 검사)
- 화면 확인 · 측정은 S22, 측정 · 검증 연결 (S15 · S16) 은 `app-summary.md`

## 1. 파일

| 파일 | 변경 | 내용 | LC · BR |
| --- | --- | --- | --- |
| `src/layout.rs` | 수정 | `LayoutInput.split`, `MainLayout.pane_area` · `splitters` (`SplitterBand`) · `split` · `strips`, `split_panes` (물리 픽셀 → DIP → core `compute_rects` → 물리 픽셀), 보이는 pane 2개 이상 = 모든 pane 에 활성 테두리 여백 2 DIP, `reserve_side` = 남은 폭으로 다시 나눔 (비례 축소 대신). `pane_grid` · `split` 삭제, `MENU_BUTTON_COUNT` 4 → 5 | LC-48, BR-S-05 ~ 08 · 16 |
| `src/win/app/split_ui.rs` | 신규 | pane 대기열 (`ShowPane` · `ParkPane` → 해제 먼저, 생성은 받은 순서, `WM_APP_SPLIT` 1개에 1개), 처음 보일 때 대기 띠 · 머리 줄 생성, 셸 보기 생성 (보존 위치 · 보기, 칼럼뷰 pane 이면 칼럼뷰 창), 해제 (셸 보기 `destroy` · 칼럼뷰 창 해제, 포커스가 있었으면 활성 pane 으로), 경계 커서 · 끌기 (`SetCapture`) · 두 번 누름 = 균등 · `SPLITTER_LIVE`, 마우스 누름 · 키 입력 위치로 활성 pane 바꾸기, 활성 테두리 그리기 | LC-49 · 50 · 51, BR-S-02 · 06 · 09 ~ 13 · 16 |
| `src/win/app.rs` | 수정 | 모듈 · 상태 연결, 효과 4개 갈래, `WM_APP_SPLIT` · `WM_SETCURSOR` · `WM_LBUTTONDOWN` · `WM_MOUSEMOVE` · `WM_LBUTTONUP` · `WM_CAPTURECHANGED`, `WM_PAINT` 테두리, 배치를 pane 번호로 (숨긴 pane = 빈 사각형), 머리 줄 배치 · Tab 순환 = 보이는 pane 만, `add_input_widgets` (pane 1개), [레이아웃] 메뉴, 새 창 `--layout` · `--ratios` | BR-S-17 · 19 · 24 |
| `src/win/app/column_ui.rs` | 수정 | `release_view` (숨긴 pane 칼럼뷰 창 해제) | BR-S-09 |
| `src/win/app/shell_ui.rs` | 수정 | breadcrumb 드롭 대상을 아직 없는 pane 에만 등록 (`pane_added`), 처음 보이는 pane 도 등록 | BR-S-21 |
| `src/win/toolbar.rs` · `src/ids.rs` · `src/win/mod.rs` | 수정 | [레이아웃] 단추 (`IDC_TOOLBAR_LAYOUT` 206, 메뉴 650 ~ 654), `WM_APP_SPLIT` | BR-S-19 |
| `src/win/app/split_measure.rs` · `src/win/probe.rs` | 신규 · 수정 | 분할 측정 손잡이 `SplitDriver` (S15), 상태 요약 `UiSnapshot::split` · `pane_items` (S16, TV-08) | LC-52 |
| `src/keys.rs` | 수정 | `SetLayout` · `FocusPane(n)` (= `ActivatePane { focus: true }`) · `CyclePane` | BR-S-14 · 15 |

## 2. 흐름 (1 → 4분할)

1. 키 · 메뉴 → `Command::SetLayout(Four)` → core 가 pane 2 ~ 4 를 활성 pane 위치 · 보기로 만들고 `ShowPane(1..3)` · `Relayout`
2. `ShowPane` = 대기 띠 · 머리 줄 바로 생성 (가벼움) + 셸 보기 생성 일을 줄 세우고 `WM_APP_SPLIT` 게시
3. `Relayout` = 4칸 배치 + 다시 그림 (빈 칸은 배경, 활성 pane 테두리)
4. 메시지마다 셸 보기 1개 생성 → 그 pane 배치

## 3. 시험

| 파일 | 추가 · 변경 |
| --- | --- |
| `tests/layout.rs` | `every_layout_splits_the_pane_area_without_overlap` (5종 · DPI 96 / 144 · 테두리 여백 · 경계 수 · 교차점 먼저), 격자 시험 삭제, 오른쪽 패널 시험 = 다시 나눈 결과, 최소 창 폭 = [레이아웃] 단추 감춤 |
| `tests/keys.rs` | `split_actions_become_split_commands` |

## 4. 설계와 다른 점 · 알려진 항목

| 항목 | 내용 |
| --- | --- |
| 활성 테두리 | pane 둘레에 그리려고 보이는 pane 2개 이상이면 모든 pane 사각형을 2 DIP 안쪽으로 줄임 (활성이 바뀌어도 배치 그대로) |
| 활성화 계기 | 컨트롤마다 포커스 알림을 붙이는 대신 메시지 루프에서 마우스 누름 위치 · 키 입력 때 포커스 창 위치로 pane 판정 (모든 컨트롤 공통) |
| 최소 창 폭 | [레이아웃] 단추는 뒤에서부터 감추는 규칙으로 480 DIP 창에서 감춤 (키는 그대로) |
| 셸 보기 생성 위치 | pane 의 보존 위치로 바로 만듦 (첫 이동이 생성 호출 안에서 끝남). 응답 없는 네트워크 위치를 보존한 pane 을 다시 보이면 그 동안 UI 가 기다릴 수 있음 → K-U5-02, Build and Test 실제 네트워크 시험에서 확인 |
