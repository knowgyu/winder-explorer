# 화면 컴포넌트 - U5 split-view

- 규칙 참조 = business-rules.md 의 `BR-S-xx`. U1 ~ U4 화면 컴포넌트는 그대로 쓰고 바뀌는 부분만 적는다

## 1. 화면 배치 (U4 대비 변경분)

4분할 예시 (pane 영역 = 트리 오른쪽, 오른쪽 패널 왼쪽):

```
+--------------------------------------------------------------+
| banner rows (notices)                                        |
+--------------------------------------------------------------+
| command bar: [file ops] [View] [Show] [Layout v]             |
+----------+---------------------------------------+-----------+
|          | pane 1 header  |x| pane 2 header      |           |
|  folder  | pane 1 content |x| pane 2 content     |   side    |
|  tree    |-------yyyyyyyyy+X+yyyyyyyyyy----------|   panel   |
|  (one)   | pane 3 header  |x| pane 4 header      |   (one)   |
|          | pane 3 content |x| pane 4 content     |           |
+----------+---------------------------------------+-----------+
| status bar (active pane)                                     |
+--------------------------------------------------------------+
x = vertical splitter, y = horizontal splitter, X = Cross
```

- `Three` = 왼쪽 pane 1 이 전체 높이, 오른쪽 열만 가로 경계로 pane 2 · 3 분리 (BR-S-01)
- pane 마다 머리 줄 (이동 버튼 · 주소창 · 검색창) · 대기 표시 띠 · 내용 = U2 ~ U4 구성 그대로 (AC-18-2)
- 활성 표시 = 보이는 pane 2개 이상일 때 활성 pane 둘레 강조색 2 DIP 테두리 (BR-S-16)

## 2. 컴포넌트 계층 · 상태 (U5 신설 · 확장)

| 컴포넌트 | 위치 | 입력 (core 상태) | 자체 상태 (ui) | 발행 명령 |
| --- | --- | --- | --- | --- |
| C-21 MainWindow (확장) | ui | `layout`, `active`, pane 목록 | 경계 끌기 중 여부 · 잡은 경계 | `DragSplitter`, `ResetSplitter`, `Resize` |
| PaneHost (신설, C-22 PaneView 묶음) | ui | `PaneModel` 1개, residency | 자식 창 (머리 줄 · 기본 보기 · 칼럼뷰) 핸들, 테두리 그리기 | `ActivatePane` (클릭 · 포커스 진입) |
| SplitterBar (신설) | ui | `SplitterRect` 목록 | 마우스 위 경계 (커서 모양) | 위 MainWindow 경유 |
| LayoutMenu (신설, 명령 모음 단추) | ui | `layout.kind` | 메뉴 열림 | `SetLayout(kind)` |
| C-27 NavTree (변경) | ui | 활성 pane 위치 | U2 그대로 | 활성 pane 대상 `Navigate` |
| StatusBar · 창 제목 (변경) | ui | 활성 pane | - | - |
| SidePanel (U4) | ui | 활성 pane 선택 | U4 그대로 | - |

## 3. 사용자 상호작용 흐름

| 상호작용 | 동작 | 규칙 |
| --- | --- | --- |
| [레이아웃] 메뉴 -> 항목 | 레이아웃 전환, 체크 표시 이동 | BR-S-01 ~ 04 · 19 |
| Ctrl+Alt+1 · 2 · Shift+2 · 3 · 4 | 레이아웃 전환 | BR-S-17 |
| 경계 끌기 · 두 번 클릭 | 비율 변경 · 균등 | BR-S-05 ~ 07 |
| pane 안 클릭 · Tab 으로 진입 | 활성 pane 바뀜, 트리 · 상태 표시줄 · 오른쪽 패널 따라감 | BR-S-12 · 13 |
| Alt+1 ~ 4, Ctrl+F6 · Ctrl+Shift+F6 | 활성 pane + 포커스 이동 | BR-S-14 · 15 |
| 다른 pane 으로 끌어 놓기 | 복사 · 이동 (Windows 규칙), 활성 pane 유지 | BR-S-21 · 22 |
| Ctrl+C -> Alt+n -> Ctrl+V | 다른 pane 폴더에 붙여넣기 | BR-S-23 |
| Ctrl+N | 같은 레이아웃 새 창 | BR-S-24 |

## 4. 입력 검증

- 경계 비율 = 0 ~ 1 로 자르고 `PANE_MIN` 범위 적용 (BR-S-06)
- Alt+번호 = 보이는 pane 이 아니면 무시 (BR-S-14)
- 레이아웃 메뉴 · 키는 끌기 중 (포인터 잡힘) 에는 끌기 끝난 뒤 처리

## 5. 셸 · 시스템 연동 지점

| 지점 | 내용 |
| --- | --- |
| 셸 보기 생성 · 해제 | pane 마다 `IExplorerBrowser` (U2), 숨김 = `Destroy`, 다시 보임 = 새로 만들고 `BrowseToIDList` |
| 자식 창 배치 | `BeginDeferWindowPos` 묶음 이동 (깜박임 줄임) |
| 드롭 | 기본 보기 = 셸 보기 자체 `IDropTarget`, 칼럼뷰 · breadcrumb = Winder `IDropTarget` (U3 · U4) |
| 강조색 | 테마 팔레트 (U1 `ThemeInfo`), 고대비 = `GetSysColor(COLOR_HIGHLIGHT)` |
| 커서 | `IDC_SIZEWE` · `IDC_SIZENS` · `IDC_SIZEALL` |

## 변경 이력

| 일시 | 내용 | 근거 |
| --- | --- | --- |
| 2026-12-10 | 최초 작성 | 계획 Step 4 |
