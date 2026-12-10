# 논리 컴포넌트 - U5 split-view

- 인프라 (서버 · 큐 서비스 · 캐시 서버) 없음. 논리 컴포넌트 = 프로세스 안의 구성 요소 (U1 ~ U4 와 같음)
- C-xx = application-design 컴포넌트, LC-xx = NFR 설계용 논리 컴포넌트. LC-01 ~ 14 = U1, LC-15 ~ 23 = U2, LC-24 ~ 33 = U3, LC-34 ~ 46 = U4, 이 문서 = LC-47 ~ 53 신설 + U1 ~ U4 LC 연동 변경
- 출처: `nfr-design-patterns.md`, 계획 `plans/split-view-nfr-design-plan.md` Q1 ~ Q4 (모두 A, 사용자 2026-12-10T12:35:42Z)

## 1. 목록 (신설)

| LC | 이름 | 소속 (C-xx · crate) | 책임 | 스레드 |
| --- | --- | --- | --- | --- |
| LC-47 | LayoutStore | C-02 LayoutModel · `winder-core` | `LayoutModel` (종류 · 비율) · pane residency · `active` 상태 기계 (`reduce`): `SetLayout` · `DragSplitter` · `ResetSplitter` · `ActivatePane` · `CyclePane`, 효과 `ShowPane` · `ParkPane` · `FocusPane` · `Relayout`. 순수 함수 `compute_rects` · `splitter_rects` · `clamp_ratio` | UI 스레드 (reduce) |
| LC-48 | PaneArranger | C-21 MainWindow · `winder-ui` (`layout.rs`) | `compute_rects` 결과 (DIP) → 물리 픽셀 `PaneRects` (머리 줄 · 대기 띠 · 내용), `DeferWindowPos` 묶음 이동, 빈 pane 자리 배경 그리기 | UI 스레드 |
| LC-49 | PaneLifecycle | C-22 PaneView · `winder-ui` | pane 생성 · 해제 대기열 (해제 먼저, 생성은 활성 → 번호 순서), 메시지 하나에 pane 1개: 생성 = 머리 줄 컨트롤 · 셸 보기 (또는 칼럼뷰 창) + 첫 이동, 해제 = 작업 취소 · 감시 해제 · 셸 보기 `Destroy` · 칼럼뷰 스왑 체인 해제. 실패 = 그 pane 오류 문구 + Warn | UI 스레드 (`PostMessage` 로 나눔) |
| LC-50 | SplitterDrag | C-21 MainWindow · `winder-ui` | 경계 판정 (`splitter_rects` · 커서), `SetCapture` 끌기, 쌓인 마우스 이동 합침, 두 번 클릭 = 균등. 대체 모드 (경계 선만 그리기) 전환 스위치 (상수, 측정 결과로 결정) | UI 스레드 |
| LC-51 | ActivePaneSync | C-21 · C-27 NavTree · `winder-ui` | 활성 pane 바뀜 효과 처리: 트리 선택 동기화 (U2 선택 이벤트 없는 동기화, BR-F-81), 창 제목 · 상태 표시줄 · 명령 모음 사용 가능 여부, 오른쪽 패널 대상, 활성 테두리 다시 그리기, `FocusPane` = 그 pane 내용에 포커스 | UI 스레드 |
| LC-52 | SplitMeasure | `winder-app` 측정 · `winder-ui` 관찰자 | `--measure-folder` 시나리오 `split` · `split-drag` · `split-idle`: 명령 흉내 (`SetLayout` · `ActivatePane` · `DragSplitter` · 창 크기 변경), 측정 지점 `layout_painted_ms` · `pane_first_item_ms`, LC-06 최대값, 개인 작업 집합 | UI 스레드 (관찰자) |
| LC-53 | PaneFault | `winder-shell` 열거 작업 앞 (debug 전용) | `HangEnumerate(pane)` 켜짐 = 그 pane key 열거 작업이 취소 신호까지 대기 (U3 `OpsFault` · U4 `PreviewFault` 방식), 검증 메뉴에서 켬 | 작업 스레드 |

## 2. 상호작용 흐름

### 2.1 1 → 4 분할 전환

```
key Ctrl+Alt+4
  -> LC-47 reduce SetLayout(Four)
       panes 2..4 created (state only), Effect ShowPane x3, Relayout
  -> LC-48 arrange all rects (DeferWindowPos), paint empty slots   [first frame]
  -> LC-49 queue: show pane 2, show pane 3, show pane 4
       msg 1: create pane 2 header + shell view, navigate -> worker enumerate
       msg 2: pane 3 ...
       msg 3: pane 4 ...
  -> each pane first item painted -> LC-52 pane_first_item_ms
```

### 2.2 4 → 2 분할 전환

```
key Ctrl+Alt+2
  -> LC-47 reduce SetLayout(TwoColumns)
       panes 3, 4 -> Parked, Effect ParkPane x2, active hidden? -> active = pane 1
  -> LC-48 arrange panes 1, 2
  -> LC-49 queue: park pane 3, park pane 4
       cancel pane tasks, unwatch, destroy shell view / release swap chain
```

### 2.3 경계 끌기

```
mouse down on splitter -> LC-50 SetCapture
mouse move (coalesced) -> LC-47 DragSplitter -> ratios clamp -> Relayout -> LC-48
mouse up -> ReleaseCapture
double click -> ResetSplitter
```

### 2.4 활성 pane 바꾸기

```
click / Alt+n / Ctrl+F6 -> LC-47 ActivatePane -> LC-51
  tree sync (no select event), title, status bar, command bar, side panel target, border repaint
```

## 3. 공유 자원 · 동기화

| 자원 | 공유 범위 | 규칙 |
| --- | --- | --- |
| `WindowState` (layout · panes · active) | UI 스레드만 | `reduce` 안에서만 변경 (U1 원칙) |
| 작업 스레드 · 작업 key | 모든 pane | pane key 로 구분, 숨김 = 그 key 취소 (U1 LC-01 ~ 03) |
| 그래픽 장치 | 창당 1개 | 칼럼뷰 pane 모두 공유 (U4 LC-37), 스왑 체인은 pane 별 |
| 폴더 트리 · 오른쪽 패널 · 미리보기 호스트 | 창당 1개 | 활성 pane 기준 (LC-51) |
| 폴더 감시 | 보이는 pane 만 | 숨김 = 해제, 다시 보임 = 등록 |

## 4. 설정값 (상수, U6 에서 설정 파일 노출 여부 결정)

| 상수 | 값 | 근거 |
| --- | --- | --- |
| `PANE_MIN` | 폭 240 DIP · 높이 160 DIP | 설계 Q5-A |
| `SPLITTER_DIP` | 4 (판정 여유 양쪽 3) | BR-S-05 |
| `ACTIVE_BORDER_DIP` | 2 | BR-S-16 |
| `MAX_PANES` | 4 | FR-10 |
| `SPLITTER_LIVE` | true (대체 = false, 측정 결과로 결정) | NFR 설계 Q4-A |

## 5. U1 ~ U4 논리 컴포넌트 연동 변경

| LC | 변경 |
| --- | --- |
| LC-06 UI 감시 (U1) | 변경 없음. 전환 · 끌기 구간도 판정 대상 |
| LC-15 ~ 23 (U2) pane 이동 · 기록 · 주소창 · 검색 | pane 여러 개 동시 (이미 pane 별 구조), 숨김 = 상태만 남기고 작업 취소 |
| U2 트리 동기화 | 대상 = 활성 pane (LC-51 이 호출) |
| U3 드롭 대상 · 붙여넣기 | `DropSite::PaneArea(PaneId)` 사용 시작, 붙여넣기 대상 = 활성 pane |
| U4 LC-36 열 감시 · LC-37 장치 · 칼럼뷰 창 | 보이는 칼럼뷰 pane 만 감시 · 스왑 체인, 숨김 = 해제 |
| U4 LC-46 `PreviewFault` | 변경 없음 (LC-53 은 같은 방식 별도 지점) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-10T12:35:42Z | 작성 | split-view-nfr-design-plan.md Q1 ~ Q4 · nfr-design-patterns.md |
