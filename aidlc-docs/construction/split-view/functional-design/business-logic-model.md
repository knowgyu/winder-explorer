# 비즈니스 로직 모델 - U5 split-view

- 규칙 참조 = business-rules.md 의 `BR-S-xx`, 엔티티 = domain-entities.md
- 흐름 표기: 입력 -> core `reduce` (상태 변경 + `Effect`) -> 화면 계층 (ui) 처리. core 는 셸 · Win32 호출 없음 (U1 원칙)

## 1. 레이아웃 전환 (BR-S-01 ~ 04, AC-17-1 · 17-2)

```
Ctrl+Alt+n / [Layout] menu
  -> Command::SetLayout(kind)
  -> core: same kind? -> no change
           old n -> new n
           panes beyond new n      -> residency = Parked, Effect::ParkPane(id)
           panes 1..new n missing  -> create (BR-S-11), Effect::ShowPane(id)
           panes 1..new n Parked   -> residency = Live, Effect::ShowPane(id)
           active hidden?          -> active = PaneId(0), Effect::FocusPane(0)
           Effect::Relayout
  -> ui: ParkPane  = cancel pane tasks, stop watch, destroy shell view / column surface
         ShowPane  = create shell view (or column view) at kept location, enumerate
         Relayout  = compute_rects -> move child windows in one batch (DeferWindowPos)
```

- 전환 1회 = UI 스레드 단일 작업 50 ms 이하 (셸 보기 생성은 pane 마다 메시지 하나씩 나눠 처리)

## 2. 경계 끌기 (BR-S-05 ~ 07, AC-17-3)

1. 포인터가 `SplitterRect` 위 = 커서 모양 (좌우 · 상하 · 교차)
2. 누름 = 포인터 잡기 (SetCapture), 움직임마다 `Command::DragSplitter(splitter, point)`
3. core: 새 비율 = 포인터 위치 / pane 영역 크기, 각 pane 이 `PANE_MIN` 이상이 되도록 [하한, 상한] 으로 자름 (pane 영역이 너무 작으면 자르지 않고 0.5 유지)
4. `Effect::Relayout` -> 자식 창 이동. 끌기 중 다시 그리기 합침 (마지막 위치만)
5. 두 번 클릭 = `Command::ResetSplitter` -> 0.5

## 3. 창 크기 변경 · DPI 변경 (BR-S-08)

- `WM_SIZE` · `WM_DPICHANGED` -> pane 영역 다시 계산 -> `compute_rects` (비율 그대로) -> 자식 창 이동
- 오른쪽 패널 (BR-C-38) 은 pane 영역에서 먼저 떼어 냄, 패널 폭 범위는 U4 그대로

## 4. 활성 pane 바꾸기 (BR-S-12 ~ 16, AC-19-2 · 19-3, AC-18-4)

```
click in pane / focus enters pane / Alt+n / Ctrl+F6
  -> Command::ActivatePane(id) | CyclePane{reverse}
  -> core: id visible? no -> no change
           active = id
           Effect::SyncTree(location of id)        (BR-N-42 follow)
           Effect::UpdateChrome                    (title, status bar, command bar)
           Effect::SidePanelTarget(selection of id) (BR-C-38)
           key / cycle -> Effect::FocusPane(id)
  -> ui: redraw old and new active border (2 DIP accent, only when visible >= 2)
```

- 필터 · 검색 · 주소창 입력은 그 pane 머리 줄 컨트롤에만 적용 (pane 별 상태, AC-18-4)

## 5. 트리 추종 (BR-S-13 · 20, AC-02-4)

- 활성 pane 바뀜 · 활성 pane 이동 완료 -> 트리 선택 = 활성 pane 위치 (U2 따라가기, 펼침 규칙 그대로)
- 비활성 pane 이동 완료 -> 트리 변화 없음
- 트리에서 폴더 선택 -> 활성 pane 이동 (`Command::Navigate(active, location)`)

## 6. 숨긴 pane 다시 보이기 (BR-S-09 · 10)

1. `ShowPane(id)` + residency 가 Parked 였음
2. 기본 보기 = 보존한 위치 · 보기 상태로 셸 보기 생성 -> 열거 (pane key 새 세대)
3. 칼럼뷰 = 보존한 열 경로를 앞 열부터 다시 열거, 열마다 선택 다시 맞춤, 사라진 폴더가 있으면 그 열부터 닫음 (U4 BR-C-49)
4. 검색 결과 상태였음 = 같은 검색어 · 범위로 다시 검색
5. 기록 · 필터 문자열 · 주소창 내용은 그대로

## 7. pane 간 드래그 · 드롭 (BR-S-21 · 22, AC-19-1 · AC-16-3)

| 끌기 시작 | 놓는 곳 | 처리 |
| --- | --- | --- |
| 기본 보기 (셸) | 다른 pane 기본 보기 | 셸 보기 자체 놓기 (Windows 규칙) |
| 기본 보기 (셸) | 다른 pane 칼럼뷰 폴더 행 · 열 빈 곳 | Winder 놓기 대상 (`ColumnFolder` · `PaneArea`) -> U3 D-2 붙여넣기 경로 |
| 칼럼뷰 (U4 끌기) | 다른 pane 기본 보기 | 셸 보기 자체 놓기 |
| 칼럼뷰 | 다른 pane 칼럼뷰 | Winder 놓기 대상 -> U3 붙여넣기 경로 |
| 어느 쪽이든 | 다른 pane 머리 줄 breadcrumb | U3 `Crumb` |

- 효과 결정 (복사 · 이동 · 바로가기) = Windows 규칙 (같은 드라이브 = 이동, 다른 드라이브 = 복사, Ctrl · Shift 수정), UNC · 원격 제외 = BR-O-32
- 놓기 뒤 활성 pane 은 끌기 시작한 pane 그대로. 두 pane 의 폴더 감시가 각자 갱신

## 8. 붙여넣기 · 파일 조작 키 (BR-S-23, AC-19-4)

- 키 입력 -> 키 표 해석 -> 대상 = `state.active` pane (선택 · 현재 폴더) -> U3 흐름 그대로
- 다른 pane 에서 복사 (Ctrl+C) -> Alt+2 -> Ctrl+V = 2 번 pane 현재 폴더에 붙여넣기

## 9. Ctrl+N 새 창 (BR-S-24)

- 새 창 시작 인자 = { layout, ratios, pane1 = 활성 pane 위치 · 보기 모드 } -> 나머지 보이는 pane = 시작 위치

## 10. 명령 -> 상태 · 효과 대응표 (U5 추가분)

| 명령 | 상태 변경 | 효과 |
| --- | --- | --- |
| `SetLayout(kind)` | `layout.kind`, pane residency, 필요하면 pane 생성 · `active` | `ParkPane`, `ShowPane`, `FocusPane`, `Relayout` |
| `DragSplitter(s, p)` | `layout.ratios` | `Relayout` |
| `ResetSplitter(s)` | `layout.ratios` = 0.5 | `Relayout` |
| `ActivatePane(id)` | `active` | `SyncTree`, `UpdateChrome`, `SidePanelTarget` |
| `CyclePane{reverse}` | `active` | 위 + `FocusPane` |
| `Resize(area)` | 없음 (비율 그대로) | `Relayout` |

## 11. 테스트 가능한 속성 (PBT-01, 부분 적용 모드 권고)

| ID | 속성 | 생성기 | AC |
| --- | --- | --- | --- |
| P-01 | 어떤 레이아웃 · 비율 · pane 영역이든 `compute_rects` 결과 = 보이는 pane 수만큼, 서로 겹치지 않음, 영역 안, 사각형 합 + 간격 = 영역 넓이 | kind 5가지, 비율 0 ~ 1, 영역 0 ~ 8000 px, DPI 96 ~ 288 | AC-17-3 |
| P-02 | 영역이 `PANE_MIN` 합 이상이면 경계 끌기 (임의 포인터 순서) 뒤 모든 pane >= `PANE_MIN` | 끌기 순서 0 ~ 50개 | AC-17-3 |
| P-03 | 레이아웃 전환 임의 순서 뒤에도 각 pane 상태 (위치 · 기록 · 보기 · 필터) 는 그 pane 에서 한 명령으로만 바뀜 (전환 왕복 = 보존) | 전환 · 이동 · 필터 명령 섞은 순서 | AC-17-2 · 18-1 |
| P-04 | 한 pane 의 뒤로 · 앞으로는 다른 pane 의 기록 · 위치를 바꾸지 않음 | pane 별 이동 · 뒤로 섞은 순서 | AC-18-3 |
| P-05 | 어떤 명령 순서 뒤에도 `active` = 보이는 pane | 위 명령 전체 | AC-19-2 |

- 그 밖 (트리 추종, 드롭 대상, 키 표 겹침) = 예시 시험

## 변경 이력

| 일시 | 내용 | 근거 |
| --- | --- | --- |
| 2026-12-10 | 최초 작성 | 계획 Step 3 · 5 |
