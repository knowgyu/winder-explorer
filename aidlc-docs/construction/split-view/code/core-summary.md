# 비즈니스 로직 요약 - U5 split-view (`winder-core`)

- 범위: 계획 Phase A, Step S1 (레이아웃 순수 함수) · S2 (상태 · 명령 · 효과) · S3 (키 표 · 문구) · S4 (예시 시험) · S5 (속성 시험 · 이 문서), 작성 2026-12-10
- crate 성격 그대로: 순수 로직, 표준 라이브러리만 (새 crate 없음, dev = `proptest`), Windows 의존 없음, `#![forbid(unsafe_code)]`
- 시험: `cargo test -p winder-core` 421 통과 · 0 실패 · 0 무시 (U4 끝 397 대비 +24 = 예시 17 · 키 표 1 · 속성 3 · 단위 시험 이동 등). 속성 시험 `PROPTEST_CASES=1024` 통과. clippy `-D warnings` · fmt 통과

## 1. 모듈 · 공개 API

| 모듈 | 공개 API | 역할 | BR |
| --- | --- | --- | --- |
| `layout` (신규, LC-47 · 48) | `LayoutKind` (One · TwoColumns · TwoRows · Three · Four, `ALL` · `visible_count` · `shows` · `splitters` · `name` · `from_name`), `Ratios` (x · y, 기본 0.5), `LayoutModel`, `Splitter` (Vertical · Horizontal · Cross), `RectF` · `SlotRect` · `SplitterRect`, 상수 `PANE_MIN_WIDTH` 240 · `PANE_MIN_HEIGHT` 160 · `SPLITTER_DIP` 4 · `SPLITTER_HIT_DIP` 3 · `ACTIVE_BORDER_DIP` 2 · `MAX_PANES` 4 | 데이터 · 상수 | BR-S-01 · 05 · 06 · 16 |
| `layout` 함수 | `compute_rects(area, model, gap)` (보이는 pane 사각형, 번호 순서), `splitter_rects(area, model, gap, hit)` (교차점 먼저), `drag_ratio(splitter, x, y, area, model, gap)`, `reset_ratio`, `parse_ratios("x,y")` | 순수 계산 | BR-S-05 ~ 07 · 24 |
| `state` | `WindowState.layout: LayoutModel`, `PaneModel.residency: Residency` (Live · Parked), `Command` 5개 · `Effect` 4개 (2절), `Effect::LaunchNewWindow(Option<Location>, LayoutModel)` (둘째 값 추가) | 상태 · 명령 | BR-S-02 ~ 04 · 09 ~ 15 · 24 |
| `state/split.rs` (비공개, 신규) | `set_layout` · `park` · `revive` · `create` · `set_ratios` · `reset` · `activate` · `cycle` | `reduce` 내부 | LC-49 · 51 |
| `keymap` | `KeyAction::SetLayout(LayoutKind)` · `FocusPane(u8)` · `CyclePane { reverse }`, `KeyChord::ctrl_alt` · `ctrl_alt_shift`, 표 항목 11개 (3절) | 키 표 | BR-S-17 · 18 |
| `strings` | `StrKey::LayoutMenu` · `LayoutOne` · `LayoutTwoColumns` · `LayoutTwoRows` · `LayoutThree` · `LayoutFour` · `PaneCreateFailed` ({0}) | 문구 | BR-S-19 |
| `column` | `column_watch_set` = 보이는 (`Live`) pane 만 | 감시 집합 | BR-S-09 |

## 2. 명령 → 상태 · 효과

| `Command` | 판정 · 상태 변화 | `Effect` | BR |
| --- | --- | --- | --- |
| `SetLayout(kind)` | 같은 종류 = 무시. ① 새 레이아웃에 없는 Live pane 숨김: 작업 취소 · 칼럼뷰 열 열거 중지 · 이동 대기 정리, `Parked` ② 활성 pane 이 숨겨지면 활성 = pane 1 ③ 보일 pane 을 활성 pane → 번호 순서로: 숨김이면 `Live` 로 되살림 (칼럼뷰면 열 전체 다시 열거), 없으면 활성 pane 의 위치 · 보기 상태 복사로 새로 만듦 (기록 · 필터 · 검색 비움, 칼럼뷰면 첫 열 열거) | `ParkPane` (먼저) → `ShowPane` → `Relayout`, 활성 pane 이 바뀌면 `SyncTree` · `FocusPane(0)` | BR-S-02 ~ 04 · 09 ~ 11 |
| `DragSplitter(ratios)` | 0 ~ 1 로 자름 (NaN = 0.5), 같으면 무시 | `Relayout` | BR-S-06 |
| `ResetSplitter(s)` | 그 경계 축만 0.5 (교차점 = 둘 다) | `Relayout` | BR-S-06 |
| `ActivatePane { pane, focus }` | 보이는 pane 만. 바뀌면 활성 갱신 (위치 · 기록 불변) | `SyncTree(새 활성 pane 의 트리 대상)`, `focus` 면 `FocusPane` | BR-S-12 ~ 14 |
| `CyclePane { reverse }` | 보이는 pane 2개 이상일 때 번호 순서 순환 (끝 → 처음) | `ActivatePane { focus: true }` 와 같음 | BR-S-15 |
| `NewWindowRequested` | 그대로 + 지금 레이아웃 | `LaunchNewWindow(위치, layout)` | BR-S-24 |
| `DisplayOptionsChanged` | 숨긴 pane 은 다시 그리기 · 열 다시 열거 없음 (되살릴 때 함) | `RefreshView` = Live pane 만 | BR-S-09 |

- 오른쪽 패널 대상은 기존대로 `reduce` 끝의 `side::update` 가 활성 pane 기준으로 다시 계산 (BR-S-13). 창 제목 · 상태 표시줄 · 명령 모음 = 화면 계층이 `active` 로 다시 그림

## 3. 키 표 추가분 (전역, BR-S-17 · 18)

| 키 | 동작 |
| --- | --- |
| Ctrl+Alt+1 · 2 · 3 · 4 | 1 · 2 (좌우) · 3 · 4분할 |
| Ctrl+Alt+Shift+2 | 2분할 (상하) |
| Alt+1 ~ 4 | 번호 pane 활성화 + 포커스 |
| Ctrl+F6 · Ctrl+Shift+F6 | 보이는 pane 다음 · 이전 |

- 시험 `split_keys_are_global_and_do_not_shadow_explorer_keys`: 모든 맥락 전역, F6 · Alt+D · Alt+P 그대로, Ctrl+Alt+E (실행 단축키 기본값) · Ctrl+Tab 은 표에 없음, 충돌 없음

## 4. 시험

| 파일 | 내용 | 대상 |
| --- | --- | --- |
| `tests/split.rs` (예시 17) | 4분할 새 pane = 활성 위치 · 보기 복사, 4 → 2 → 4 숨김 · 복원, 해제 먼저 · 같은 레이아웃 무시, 활성 pane 숨김 → pane 1, 칼럼뷰 pane 숨김 = 열 작업 취소 · 감시 해제 · 되살림 = 다시 열거, 새 pane 칼럼뷰 복사, 활성화 = 트리만, 숨긴 pane 활성화 무시, 순환, pane 별 기록 · 필터 · 보기, 새 창 레이아웃 전달, 비율 자름 · 재설정, 3분할 모양, 끌기 최소 크기, 이름 · 비율 왕복 | AC-17-1 · 17-2 · 18-1 · 18-3 · 18-4 · 19-2 · 19-3 · 02-4 |
| `tests/split_prop.rs` (속성 3) | P-01 사각형 = 개수 · 영역 안 · 겹침 없음 · 덮음, P-02 영역이 충분하면 모든 비율에서 최소 크기, P-03 · 04 · 05 임의 명령 60개 순서에서 다른 pane 상태 불변 · 활성 pane 보임 · 보임 = Live | AC-17-3 · 18-3 · 19-2 |
| `tests/keymap.rs` (+1) | 3절 | AC-19-3 · 26-2 |
| `tests/state.rs` (수정) | `LaunchNewWindow` 둘째 값 | - |

## 5. 설계와 다른 점 · 해석

| 항목 | 설계 | 구현 | 이유 |
| --- | --- | --- | --- |
| 경계 끌기 명령 | 포인터 위치를 core 로 | `DragSplitter(Ratios)`: 화면 계층이 `layout::drag_ratio` 로 비율을 계산해 보냄 | pane 영역 크기는 화면 계층만 앎. 계산 함수는 core 에 있어 시험 가능 |
| 숨긴 칼럼뷰 pane | BR-S-09 "열 항목 해제" | 열 경로 · 항목은 남기고 열거만 중지, 되살릴 때 모든 열 다시 열거 | 되살릴 때 바로 그릴 내용 유지, 메모리 = 열 항목 몇 천 개 수준 (측정 S22) |
| 창 크기 축소 | AC-17-3 | `compute_rects` 가 영역이 최소 크기 합 이상이면 비율을 최소 크기 범위로 자름 (저장된 비율은 그대로) | 창을 줄였다 늘려도 사용자가 정한 비율 복원 |
| 검색 결과 pane 숨김 → 되살림 | - | 검색 상태는 남지만 결과 목록은 화면 계층이 다시 만들지 않음 | 알려진 항목 K-U5-01 (S20 보고서), Build and Test 에서 확인 |
