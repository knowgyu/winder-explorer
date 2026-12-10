# 도메인 엔티티 - U5 split-view

- 표기: Rust 풍 의사 정의. 필드 이름 · 타입은 Code Generation 에서 확정
- 위치 열 = 정의할 crate (core = `winder-core`, ui = `winder-ui`)
- U1 ~ U4 엔티티 (`WindowState`, `PaneModel`, `PaneId`, `Location`, `History`, `ViewState`, `FilterState`, `ColumnModel`, `DropSite`, `Keymap`, `KeyAction`, `SidePanel`) 는 그대로 쓰고, 바뀌는 부분만 적는다
- 규칙 참조: `BR-S-xx` = 이 unit 의 business-rules.md, `BR-F` = U1, `BR-N` = U2, `BR-O` = U3, `BR-C` = U4

## 1. 레이아웃 (C-02 LayoutModel)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `LayoutKind` | core | `One`, `TwoColumns` (좌우), `TwoRows` (상하), `Three` (왼쪽 큰 칸 + 오른쪽 위아래), `Four` (2x2) | 설계 Q1-A. 보이는 pane 수 = 1 · 2 · 2 · 3 · 4 (`visible_count`) |
| `Ratios` | core | `{ x: f32, y: f32 }`. `x` = 세로 경계 위치 (pane 영역 폭 대비 0 ~ 1, 처음 0.5), `y` = 가로 경계 위치 (높이 대비, 처음 0.5) | 설계 Q5-A. 창 크기와 무관하게 비율로 보관 |
| `LayoutModel` | core | `{ kind: LayoutKind, ratios: Ratios }` | `WindowState.layout` 에 1개. 메모리 안 상태만 (저장 · 복원 = U6 세션, FR-15) |
| `Splitter` | core | `Vertical` (x 경계), `Horizontal` (y 경계), `Cross` (4분할 교차점 = x · y 함께) | 레이아웃마다 있는 경계는 BR-S-05 표 |
| `SlotRect` | core | `{ pane: PaneId, rect: RectF }` (DIP 실수 사각형) | `compute_rects(area, kind, ratios, min)` 결과. 보이는 pane 만, 칸 순서 = pane 번호 순서 |
| `SplitterRect` | core | `{ splitter: Splitter, rect: RectF }` | 경계 끌기 판정 영역 (간격 4 DIP + 양쪽 여유), 화면이 커서 모양 · 끌기 시작에 씀 |
| `PANE_MIN` | core | 폭 240 DIP · 높이 160 DIP | 설계 Q5-A. 창이 작아 둘 다 지킬 수 없으면 비율 유지 (BR-S-07) |

## 2. pane 목록 · 활성 pane (WindowState 확장)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `WindowState.panes` | core | `Vec<PaneModel>`, 길이 1 ~ 4, `PaneId(0) ~ PaneId(3)` = pane 번호 1 ~ 4 (칸 순서 고정) | U1 부터 여러 pane 구조 (리뷰 M9). U5 = 처음 보이게 될 때 만듦 (BR-S-11) |
| `WindowState.layout` | core | `LayoutModel` | 신설 |
| `WindowState.active` | core | `PaneId`. 불변 조건: 항상 보이는 pane (`active.0 < layout.kind.visible_count()`) | 설계 Q2-A. 숨겨지면 `PaneId(0)` (BR-S-03) |
| `PaneModel.residency` | core | `Live` (보임, 셸 보기 · 감시 있음) / `Parked` (숨김, 상태만 보존) | 설계 Q3-A. 보존 = 위치 · 기록 · 보기 상태 · 정렬 · 필터 · 검색 상태 · 칼럼뷰 열 경로 (열 폴더 · 선택 · 너비) · 주소창 내용. 해제 = 셸 보기 · 칼럼뷰 그리기 자원 · 열 항목 · 폴더 감시 · 진행 중 작업 (BR-S-09) |
| `PaneNumber` | core | 1 ~ 4 (`PaneId.0 + 1`) | 단축키 Alt+번호 · 화면 안내 문구용 |

## 3. 명령 · 효과 (U5 추가분)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Command::SetLayout(LayoutKind)` | core | 레이아웃 전환 (메뉴 · 단축키) | BR-S-01 ~ 04 |
| `Command::DragSplitter(Splitter, PointF)` | core | 경계 끌기 (pane 영역 안 DIP 좌표). 비율 갱신 | BR-S-05 ~ 07 |
| `Command::ResetSplitter(Splitter)` | core | 경계 두 번 클릭 = 균등 (0.5) | BR-S-06 |
| `Command::ActivatePane(PaneId)` | core | 클릭 · 포커스 진입 · Alt+번호 | BR-S-12 ~ 14 |
| `Command::CyclePane { reverse: bool }` | core | Ctrl+F6 · Ctrl+Shift+F6 | BR-S-15 |
| `Effect::ShowPane(PaneId)` · `Effect::ParkPane(PaneId)` | core | 화면 계층이 셸 보기 · 칼럼뷰를 만들거나 해제 (숨김 = 해제) | BR-S-09 · 10 |
| `Effect::Relayout` | core | pane 사각형 · 경계 다시 배치 | 레이아웃 · 비율 · 창 크기 변경 |
| `Effect::FocusPane(PaneId)` | core | 키보드 포커스를 그 pane 내용 (기본 보기 · 칼럼뷰) 으로 | BR-S-14 |
| `Effect::SyncTree` · `UpdateChrome` · `SidePanelTarget` | core | 활성 pane 바뀜 때 트리 선택 · 창 제목 · 상태 표시줄 · 명령 모음 · 오른쪽 패널 대상 갱신 | BR-S-13. 기존 효과가 있으면 그것을 씀 (Code Generation 에서 확정) |
| `KeyAction::SetLayout(LayoutKind)` · `FocusPane(u8)` · `CyclePane { reverse }` | core | 키 표 항목 (BR-S-17 표) | `KeyContext` = 창 전체 (global) |
| `PaneFault` (debug) | shell | `HangEnumerate(PaneId)`: 그 pane 열거 작업이 취소 신호까지 대기 | NFR Design LC-53, release 빌드에 없음 |

## 4. 드래그 · 드롭 대상 (U3 `DropSite` 사용)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `DropSite::PaneArea(PaneId)` | core (U3 예약) | 다른 pane 의 빈 곳 = 그 pane 현재 폴더 | 기본 보기 pane 은 셸 보기 자체 놓기 처리가 우선 (BR-S-20), Winder 가 직접 받는 곳은 칼럼뷰 pane 빈 곳 · pane 머리 줄 |
| `DropSite::ColumnFolder(ItemId)` | core (U4) | 다른 pane 칼럼뷰의 폴더 행 | U4 BR-C-47 그대로, 대상 pane 만 달라짐 |

## 5. 관계

```
WindowState 1 --- 1 LayoutModel (kind, ratios)
WindowState 1 --- 1..4 PaneModel (PaneId 0..3, residency Live | Parked)
WindowState 1 --- 1 active PaneId (always a visible pane)
LayoutModel  ---> SlotRect per visible pane (compute_rects)
PaneModel    0..1 ColumnModel (U4, kept while Parked: folders and selection only)
```

## 변경 이력

| 일시 | 내용 | 근거 |
| --- | --- | --- |
| 2026-12-10 | 최초 작성 | 계획 Step 1, 설계 Q1 ~ Q11 (사용자 "모두 추천값" 2026-12-10T12:27:32Z) |
| 2026-12-10T12:35:42Z | `PaneFault` (debug) 추가 | NFR Design LC-53 |
