# Code Generation 계획 - U5 split-view

- **이 계획이 U5 Code Generation 의 유일한 기준 (single source of truth)**. 계획에 없는 코드는 만들지 않고 순서대로 실행하며 Step 마다 체크박스를 즉시 갱신. 진행 중 계획에 없는 구조 변경이 필요해지면 멈추고 계획 수정 승인 요청
- Workspace 루트: `c:\Users\knowgyu\Desktop\AI Essential 3rd\실습코드 1207\self-pjt`. U1 ~ U4 코드가 있는 상태에서 진행 (brownfield): 기존 파일은 그 자리에서 수정, `*_new` · `*_v2` 같은 사본 파일을 만들지 않음. 각 Step 에 "수정" 과 "신규" 를 구분해 적음
- 애플리케이션 코드 = workspace 루트 (`crates/`, `tools/`, `README.md`). 문서 = `aidlc-docs/construction/split-view/` (markdown 만)
- 빌드 유지 규칙: 각 Step 끝에 `cargo build --workspace` 통과. 각 Phase 끝에 `tools/check.ps1` 통과 + main 로컬 커밋 (push 없음)
- 표시: ⚠ = 시스템을 바꾸거나 사용자 주의가 필요한 Step

## 1. Unit 맥락

| 항목 | 내용 |
| --- | --- |
| 담당 스토리 (전체) | US-17 (분할 레이아웃), US-18 (pane 별 독립 상태), US-19 (pane 간 작업) |
| 담당 스토리 (일부) | US-02 AC-02-4 (트리 활성 pane 추종 완성), US-16 AC-16-3 (다른 pane 대상), US-26 AC-26-2 (U5 전용 키 겹침), US-33 (회귀 AC-33-2 · AC-33-4) |
| 설계 입력 | Functional Design `split-view/functional-design/` (BR-S-01 ~ 26, 흐름 1 ~ 10, 속성 P-01 ~ P-05), NFR Requirements `split-view/nfr-requirements/`, NFR Design `split-view/nfr-design/` (LC-47 ~ 53) |
| 선행 unit | U1 (`reduce` · `Command` · `Effect`, `WindowState.panes` 여러 pane 구조, LC-06 UI 감시), U2 (`PaneModel` · 기록 · 주소창 · 검색 · 트리 동기화 `Effect::SyncTree` · 키 표), U3 (`DropSite::PaneArea` 예약 · 붙여넣기 경로 · `OpsFault` 방식), U4 (칼럼뷰 pane 별 창 · 창당 그래픽 장치 · 오른쪽 패널 · `PreviewFault`) |
| 이후 unit 에 주는 인터페이스 | `LayoutModel` (종류 · 비율) · pane 위치 = 직렬화 가능한 순수 값 (U6 세션 저장 · 마지막 레이아웃 기억), 키 표 U5 항목 (U6 사용자 정의) |
| 소유 데이터 | 없음 (새 파일 · 레지스트리 쓰기 없음). 측정 시험 파일만 `%TEMP%\winder-measure\` (끝나면 삭제) |
| crate 경계 | U1 그대로: `winder-core` (순수, unsafe 금지) → `winder-shell` (Win32 · COM) → `winder-ui` (창) → `winder-app` (진입점) |
| 의존성 | 새 crate 없음, `windows` feature 추가 없음 (tech-stack-decisions 1절) |
| 시험 파일 규칙 | 예시 = `crates/<crate>/tests/<주제>.rs`, 속성 = `crates/<crate>/tests/<주제>_prop.rs`, 생성기 = `crates/winder-core/tests/common/mod.rs` |

### 현재 코드에서 바뀌는 지점 (확인 결과)

| 위치 | 지금 | U5 |
| --- | --- | --- |
| `winder-core/src/state.rs` `WindowState` | `panes: vec![pane 0]`, `active: PaneId(0)` | `layout: LayoutModel` 추가, pane 1 ~ 4 생성 · residency, `active` 불변 조건 |
| `winder-ui/src/layout.rs` `pane_grid` | 개수만 보고 2열 격자 | core `compute_rects` 결과 (종류 · 비율) 를 물리 픽셀로 바꿈, 경계 사각형 추가 |
| `winder-ui/src/win/app.rs` 창 생성 | 시작 때 `pane_ids` 전부에 대기 띠 · 입력 상자 · 셸 보기 생성 | 1 번 pane 만 시작 때, 나머지는 `ShowPane` 대기열 (LC-49) |
| `Effect::LaunchNewWindow(Option<Location>)` | 위치 인수 1개로 새 프로세스 | 레이아웃 · 비율 인수 추가 (BR-S-24) |

## 2. 실행 순서

| 순서 | Phase | Step | 파일 |
| --- | --- | --- | --- |
| 1 | A core | S1 ~ S5 | `crates/winder-core/**` |
| 2 | B shell | S6 | `crates/winder-shell/src/probe.rs` · 열거 작업 앞 |
| 3 | C ui | S7 ~ S13 | `crates/winder-ui/**` |
| 4 | D 진입점 · 측정 · 검증 메뉴 | S14 ~ S16 | `crates/winder-app/**`, `tools/measure-folder.ps1` |
| 5 | E 검사 · 문서 · 검증 | S17 ~ S22 | 전체, README, 요약 · 검증 보고서 |

- 단일 트랙 순차 실행 (7절 결정 1): U5 는 core 상태 → ui 배치 → pane 생성 순서로 서로 의존이 강해 병렬 트랙 이득이 작음

## 3. Phase A - core (`crates/winder-core/**`)

- [x] **Step S1: 레이아웃 타입 · 순수 함수** - 대상: US-17, AC-17-1 · AC-17-3, BR-S-01 · 05 ~ 08, LC-47
  - 신규 `crates/winder-core/src/layout.rs`: `LayoutKind` (`visible_count`), `Ratios`, `LayoutModel`, `Splitter`, `RectF`, `SlotRect`, `SplitterRect`, `PANE_MIN` · `SPLITTER_DIP` · `MAX_PANES`, `compute_rects(area, model, gap, min)`, `splitter_rects`, `drag_ratio(splitter, point, area, model)` (최소 크기 범위로 자름), `reset_ratio`
  - 수정 `lib.rs` (모듈 등록)
- [x] **Step S2: 상태 · 명령 · 효과** - 대상: US-17 ~ US-19, AC-17-1 · AC-17-2 · AC-18-1 · AC-19-2 · AC-19-3 · AC-02-4, BR-S-02 ~ 04 · 09 ~ 15 · 20 · 24, LC-47
  - 수정 `state.rs`: `WindowState.layout`, `PaneModel.residency` (`Live` · `Parked`), 새 `Command` (`SetLayout` · `DragSplitter` · `ResetSplitter` · `ActivatePane` · `CyclePane`), 새 `Effect` (`ShowPane` · `ParkPane` · `FocusPane` · `Relayout`), `Effect::LaunchNewWindow` 에 레이아웃 · 비율 추가 (BR-S-24)
  - 신규 `crates/winder-core/src/state/split.rs`: 전환 (줄이면 Parked + 그 pane key 작업 취소 효과, 늘리면 Parked → Live · 처음 pane = 활성 pane 위치 · 보기 복사), 활성 숨김 → pane 1, 활성 바뀜 → `SyncTree` · 창 제목 · 상태 표시줄 · 오른쪽 패널 대상 효과 (기존 효과 재사용), Alt+번호 · 순환, 경계 끌기 · 균등
  - 숨긴 pane 상태 보존 = `PaneModel` 그대로 두고 열 항목 · 진행 중 작업만 비움 (칼럼뷰는 열 폴더 · 선택 · 너비 유지), 다시 보임 = 이동 · 열 다시 열거 명령 (U2 · U4 경로)
- [x] **Step S3: 키 표 · 문자열** - 대상: US-17 · US-19 · US-26, AC-17-1 · AC-19-3 · AC-26-2, BR-S-17 ~ 19
  - 수정 `keymap.rs`: `KeyAction::SetLayout(LayoutKind)` · `FocusPane(u8)` · `CyclePane { reverse }`, 표 항목 (Ctrl+Alt+1 · 2 · Shift+2 · 3 · 4, Alt+1 ~ 4, Ctrl+F6 · Ctrl+Shift+F6, 맥락 = 전역)
  - 수정 `strings/mod.rs` · `strings/ko.rs`: [레이아웃] 메뉴 단추 · 5항목 이름, pane 생성 실패 문구
- [x] **Step S4: core 예시 시험** - 대상: AC-17-1 · AC-17-2 · AC-18-1 · AC-18-3 · AC-18-4 · AC-19-2 · AC-19-3 · AC-19-4 · AC-02-4 · AC-26-2, BR-S-01 ~ 24
  - 신규 `crates/winder-core/tests/split.rs`: 전환 · 숨김 · 복원 (4 → 2 → 4 에서 pane 3 · 4 위치 · 보기 · 기록 · 필터 · 칼럼뷰 열 경로 보존), 처음 pane = 활성 위치 복사, 활성 숨김 → pane 1, Alt+번호 · 순환 (숨은 pane 무시), 활성 바뀜 → 트리 · 제목 효과, pane 별 기록 · 필터 독립, 붙여넣기 대상 = 활성 pane, 새 창 효과에 레이아웃 포함, 경계 비율 제한 · 균등
  - 수정 `tests/keymap.rs`: U5 키 항목, `find_conflicts` 빈 목록, 탐색기 키 · Ctrl+Alt+E 와 겹침 없음
  - 수정 `tests/state.rs`: 기존 시험 중 `Effect::LaunchNewWindow` 모양 변경 맞춤
- [x] **Step S5: core 속성 시험 · 요약** - 대상: P-01 ~ P-05, AC-17-2 · AC-17-3 · AC-18-1 · AC-18-3 · AC-19-2, NFR-17 (PBT-02 · 03 · 07 · 08)
  - 신규 `crates/winder-core/tests/split_prop.rs`: P-01 (사각형 수 · 겹침 없음 · 영역 안 · 합 + 간격 = 영역), P-02 (영역이 충분하면 끌기 순서 뒤 모두 ≥ `PANE_MIN`), P-03 (전환 순서 뒤 pane 상태 보존), P-04 (pane 별 기록 독립), P-05 (`active` = 보이는 pane)
  - 수정 `tests/common/mod.rs`: 레이아웃 · 비율 · 영역 · DPI · 분할 명령 순서 생성기
  - 신규 `aidlc-docs/construction/split-view/code/core-summary.md` (모듈 · 공개 API · BR 반영 · 시험 목록 · 설계와 달라진 점)

## 4. Phase B - shell (`crates/winder-shell/**`)

- [x] **Step S6: `PaneFault` 주입 지점 (debug)** - 대상: US-19 · US-33, NFR-06, LC-53
  - 수정 `probe.rs`: `PaneFault::HangEnumerate(PaneId)` (U3 `OpsFault` · U4 `PreviewFault` 와 같은 켜기 · 끄기 방식, `cfg(debug_assertions)`)
  - 수정 `shell_tasks.rs`: pane 열거 작업 앞에서 주입 확인 → 취소 신호까지 대기
  - 시험: `crates/winder-shell/tests/` 기존 주입 시험 파일에 1건 (켜면 취소 때까지 대기 · 취소 즉시 끝남)

## 5. Phase C - ui (`crates/winder-ui/**`)

- [x] **Step S7: 배치 계산 (LC-48)** - 대상: AC-17-3 · AC-18-2, BR-S-05 ~ 08 · 16, NFR-15
  - 수정 `layout.rs`: `LayoutInput` 에 `LayoutModel` · 보이는 pane 목록 추가, `pane_grid` 를 core `compute_rects` (DIP → 물리 픽셀, 반올림 나머지 = 마지막 칸) 로 대체, `MainLayout.splitters` (경계 판정 사각형), 오른쪽 패널 (`reserve_side`) 뒤 pane 영역 재계산 유지
  - 수정 `crates/winder-ui/tests/layout.rs`: 5가지 레이아웃 배치 · 간격 · DPI 150 % · 오른쪽 패널 켬 상태
- [x] **Step S8: pane 생성 · 해제 대기열 (LC-49)** - 대상: AC-17-1 · AC-17-2 · AC-18-1 · AC-18-2, BR-S-02 · 09 ~ 11 · 26, NFR Design Q1-A · Q2-A
  - 수정 `win/app.rs`: 시작 = pane 1 만 생성 (지금 동작 유지), `Effect::ShowPane` · `ParkPane` · `Relayout` · `FocusPane` 갈래, 대기열 (해제 먼저, 생성은 활성 → 번호 순) 을 앱 메시지로 1개씩 처리, 묶음 배치 `DeferWindowPos`, 빈 pane 자리 배경 그리기
  - 신규 `crates/winder-ui/src/win/app/split_ui.rs`: 대기열 · pane 1개 생성 (대기 띠 · 머리 줄 입력 상자 (`create_input_widgets` 를 pane 1개 단위로 나눔) · 셸 보기 또는 칼럼뷰 창 + 보존 상태로 이동) · 해제 (작업 취소 · 감시 해제 · 셸 보기 `Destroy` · 칼럼뷰 스왑 체인 해제), 실패 = 그 pane 오류 문구 + Warn
  - 수정 `win/app/column_ui.rs`: 칼럼뷰 창 pane 별 해제 · 다시 만들기, 열 감시 = 보이는 pane 만
- [x] **Step S9: 경계 끌기 · 활성 pane · 테두리 (LC-50 · 51)** - 대상: AC-17-3 · AC-19-2 · AC-02-4, BR-S-06 · 12 · 13 · 16
  - `win/app/split_ui.rs`: 경계 위 커서 (`WM_SETCURSOR`), `SetCapture` 끌기 · 쌓인 마우스 이동 합침 · 두 번 클릭 균등, 상수 `SPLITTER_LIVE` (대체 = 선만 그리기)
  - 활성화 계기: pane 안 클릭 · 포커스 진입 (셸 보기 · 칼럼뷰 · 주소창 · 검색창의 포커스 알림) → `ActivatePane`
  - 활성 테두리 = 주 창 `WM_PAINT` 에서 보이는 pane 2개 이상일 때 강조색 2 DIP (고대비 = `COLOR_HIGHLIGHT`)
  - 수정 `win/app.rs`: 해당 메시지 갈래를 `split_ui` 함수 1개씩 부르도록 연결
- [x] **Step S10: 키 · 명령 모음 [레이아웃] 메뉴** - 대상: AC-17-1 · AC-19-3 · AC-26-2, BR-S-14 · 15 · 17 · 19
  - 수정 `keys.rs`: 새 `KeyAction` → `Command` 대응
  - 수정 `win/toolbar.rs` · `ids.rs`: [레이아웃] 메뉴 단추 (5항목 · 단축키 문구 · 현재 레이아웃 체크), 좁은 창에서 숨김 순서 (U3 BR-O-41 규칙에 추가)
  - 수정 `win/app.rs`: 메뉴 명령 → `SetLayout`
- [x] **Step S11: pane 간 드래그 · 붙여넣기** - 대상: AC-19-1 · AC-19-4 · AC-16-3, BR-S-21 ~ 23, BR-O-30 ~ 32
  - 수정 `win/app/shell_ui.rs` (놓기 대상 판별): 다른 pane 칼럼뷰 폴더 행 · 열 빈 공간 · 머리 줄 breadcrumb = 그 pane 대상 (`DropSite::PaneArea` · `ColumnFolder` · `Crumb`), 기본 보기 pane = 셸 보기 자체 놓기 그대로, 놓기 뒤 활성 pane 유지
  - 붙여넣기 · 파일 조작 키 = `state.active` 대상 (U3 경로) 확인, 필요한 곳만 수정
- [x] **Step S12: ui 시험** - 대상: AC-17-1 · AC-17-3 · AC-19-3 · AC-26-2, BR-S-05 · 07 · 17
  - 수정 `crates/winder-ui/tests/keys.rs` (새 키 → 명령), `tests/layout.rs` (S7 외 경계 사각형 · 최소 창 크기), 필요하면 `tests/layout_prop.rs` 신규 (물리 픽셀 변환 뒤에도 겹침 없음 · 합 = 영역)
- [x] **Step S13: ui 요약** - 대상: US-17 ~ US-19 (문서) → 신규 `aidlc-docs/construction/split-view/code/ui-summary.md` (U5 변경분: 배치 · pane 대기열 · 경계 · 활성 · 메뉴 · 드롭)

## 6. Phase D - 진입점 · 측정 · 검증 메뉴 (`crates/winder-app/**`, `tools/**`)

- [x] **Step S14: 새 창 레이아웃 인수** - 대상: US-17, BR-S-24, FR-15
  - 수정 `crates/winder-shell/src/system.rs` (새 프로세스 인수에 `--layout <kind> --ratios <x>,<y>` 추가), `crates/winder-app/src/launch.rs` (인수 해석 → 시작 상태 레이아웃, 1 번 pane = 전달 위치, 나머지 = 시작 위치), launch 시험 1건
- [x] **Step S15: 분할 측정 시나리오** - 대상: US-17 · US-33, AC-17-1 · AC-33-2, NFR-03 · 04 · 06, LC-52
  - 수정 `launch.rs` (`FolderScenario::Split` · `SplitDrag` · `SplitIdle`), 신규 `crates/winder-app/src/measure/split.rs` (명령 흉내 · CSV 열 `layout_painted_ms` · `pane_first_item_ms` · LC-06 최대값 · 개인 작업 집합), 신규 `crates/winder-ui/src/win/app/split_measure.rs` (관찰자)
  - 수정 `tools/measure-folder.ps1`: 시나리오 3개 판정 (전환 ≤ 100 ms, 새 pane 첫 항목 ≤ 300 ms, UI ≤ 50 ms, `split-idle` ≤ 150 MB), 주입 시나리오 (`PaneFault` 켬 → 다른 pane 조작 UI ≤ 50 ms)
- [x] **Step S16: 검증 메뉴 · 앱 요약** - 대상: US-19 · US-33, NFR-06, AC-19-1, BR-S-25
  - 수정 `crates/winder-app/src/verify/*.rs`: `PaneFault` 켜기 · 끄기 항목, 분할 검증 항목 (TV 번호는 verify.rs 표에 추가: 레이아웃 5종 전환 · 활성 표시 · pane 간 붙여넣기)
  - 갱신 `aidlc-docs/construction/split-view/code/app-summary.md` (shell 변경분 포함)

## 7. 결정 (실행 전, 기본값)

| # | 항목 | 내용 | 기본값 |
| --- | --- | --- | --- |
| 1 | 실행 방식 | U4 는 worktree 병렬 트랙 6개 | U5 = 단일 트랙 순차, main 에 Phase 마다 로컬 커밋, push 없음 (의존이 강해 병렬 이득 작음, 병합 충돌 없음) |
| 2 | GUI · 측정 실행 시점 | 측정 · 화면 확인은 PC 잠금 해제 상태 필요 | S21 = 자동 검증 (언제든), S22 = 측정 · GUI 묶음 (사용자 자리에 있을 때, 실행 직전 알림) |
| 3 | 경계 끌기 대체 | 측정에서 끌기 중 UI > 50 ms | `SPLITTER_LIVE = false` (선만 그리기) 로 바꾸고 보고서에 기록 (NFR Design Q4-A) |
| 4 | 새 창 인수 | Ctrl+N 레이아웃 전달 = 명령줄 인수 신설 | `--layout` · `--ratios` (숨은 인수, README 에 기록), 잘못된 값 = 무시하고 1분할 |
| 5 | 실제 네트워크 격리 시험 | TV-07 과 같은 응답 없는 주소 접속 | Build and Test 에서 사용자 승인 뒤 (U5 는 `PaneFault` 주입으로 확인) |

## 8. Phase E - 검사 · 문서 · 검증

- [x] **Step S17: 빌드 · 검사** - 대상: US-33 · AC-33-4, NFR-17. `cargo build --workspace` (debug · release), `cargo test --workspace`, `PROPTEST_CASES=1024` 로 `split_prop` 1회, `tools/check.ps1`
- [x] **Step S18: README** - 대상: US-17 ~ US-19 (문서). 수정 `README.md`: 분할 (메뉴 · Ctrl+Alt+숫자), pane 이동 (Alt+번호 · Ctrl+F6), 경계 끌기 · 두 번 클릭, 숨긴 pane 상태 보존, 측정 시나리오 3개
- [x] **Step S19: 요약 정리** - 대상: US-17 ~ US-19 (문서). core · ui · app 요약 최종화, 설계와 달라진 점 모음
- [x] **Step S20: 검증 보고서 골격** - 대상: U5 전체 AC (9절) (문서) → 신규 `aidlc-docs/construction/split-view/verification-report.md`: NFR · AC 판정표, 측정 명령, GUI · 수동 확인 목록, 알려진 항목
- [x] **Step S21: 자동 검증** - 대상: AC-17-3 · AC-18-3 · AC-26-2 · AC-33-4, NFR-17 → 보고서 자동 칸
- [x] **Step S22: 측정 · GUI · 검증 메뉴 묶음** ⚠ - 대상: U5 전체 AC (9절), NFR-01 · 03 · 04 · 06 → 보고서 측정 · GUI 칸. 측정 약 40분 (시험 폴더 생성 · 삭제, 창 · 클립보드 사용), 화면 확인은 Winder 창 조작 권한 요청 뒤. 실패 결함은 D-U5-xx 로 기록 후 수정 여부 질문

## 9. 스토리 · AC 추적

| AC | Step |
| --- | --- |
| AC-17-1 레이아웃 선택 | S1 · S2 · S3 · S4 · S10 · S22 |
| AC-17-2 줄임 · 복원 | S2 · S4 · S5 (P-03) · S8 · S22 |
| AC-17-3 크기 (PBT) | S1 · S5 (P-01 · P-02) · S7 · S9 · S12 |
| AC-18-1 pane 별 상태 | S2 · S4 · S5 (P-03) · S8 · S22 |
| AC-18-2 pane 별 주소창 · 검색창, 트리 1개 | S7 · S8 · S22 |
| AC-18-3 pane 별 기록 (자동) | S4 · S5 (P-04) |
| AC-18-4 pane 별 필터 | S4 · S22 |
| AC-19-1 pane 간 드래그 | S11 · S16 · S22 |
| AC-19-2 활성 표시 · 트리 · 키 대상 | S2 · S4 · S5 (P-05) · S9 · S22 |
| AC-19-3 pane 포커스 키 | S3 · S4 · S10 · S12 · S22 |
| AC-19-4 다른 pane 붙여넣기 | S4 · S11 · S22 |
| AC-02-4 트리 활성 pane 추종 | S2 · S4 · S9 · S22 |
| AC-16-3 다른 pane 대상 | S11 · S22 |
| AC-26-2 전용 키 겹침 | S3 · S4 · S12 |
| AC-33-2 · AC-33-4 회귀 | S15 · S17 · S21 · S22 |

## 10. 예상 규모

- 22 Step (A 5, B 1, C 7, D 3, E 6), 순차
- 신규 소스 5개: core `layout.rs` · `state/split.rs`, ui `win/app/split_ui.rs` · `win/app/split_measure.rs`, app `measure/split.rs`
- 수정 소스 약 15개: core `state.rs` · `keymap.rs` · `lib.rs` · `strings/*`, shell `probe.rs` · `shell_tasks.rs` · `system.rs`, ui `layout.rs` · `win/app.rs` · `win/app/column_ui.rs` · `win/app/shell_ui.rs` · `keys.rs` · `win/toolbar.rs` · `ids.rs`, app `launch.rs` · `verify/*`
- 시험: 신규 2개 (core `split` · `split_prop`), 수정 약 6개 (core `keymap` · `state` · `common`, shell 주입, ui `keys` · `layout`)
- 문서: `split-view/code/` 요약 3개 (core · ui · app) + `split-view/verification-report.md`

## 11. Build and Test 로 넘기는 항목

| 항목 | 이유 |
| --- | --- |
| 실제 응답 없는 네트워크 경로로 pane 격리 | 네트워크 접속 승인 필요 (TV-07 과 함께) |
| 배율이 다른 모니터 사이 이동 | 모니터 2대 수동 확인 (NFR-15) |
| 4분할 칼럼뷰 · 열 감시 상한 64 | U4 에서 넘긴 항목, S22 에서 1회 확인하고 나머지는 Build and Test |
| 마지막 레이아웃 기억 · 세션 복원 | U6 |
| U1 ~ U4 에서 넘긴 항목 | 각 계획 그대로 |

## 12. 점검 (Code Generation 계획 CG-1 ~ CG-3)

| 항목 | 결과 |
| --- | --- |
| CG-1 Step 마다 대상 스토리 · AC | 통과: S1 ~ S22 모두 "대상" 에 스토리 · AC · BR · LC 기재. U5 AC 11개 + 부분 AC 4개 (AC-02-4 · AC-16-3 · AC-26-2 · AC-33) 가 모두 9절 표에서 1개 이상 Step 에 있음 |
| CG-2 코드 경로 | 통과: 코드 · 도구 경로는 모두 `crates/` · `tools/` · `README.md` (workspace 루트 기준), `aidlc-docs/` 에는 문서만 |
| CG-3 단위 시험 Step | 통과: S4 (core 예시), S5 (core 속성 P-01 ~ P-05), S6 (shell 주입), S12 (ui), S17 · S21 (검사 · 자동 검증) |

## 승인 기록

- 사용자 승인 2026-12-10T12:41:46Z ("계획대로 진행"): 계획 전체 + 7절 결정 5건 기본값
