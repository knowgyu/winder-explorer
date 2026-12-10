# Functional Design 계획 - U5 split-view

## 입력
- `aidlc-docs/inception/application-design/unit-of-work.md` (U5 정의: C-02 LayoutModel, C-22 PaneView 여러 개 · 활성 표시, C-21 MainWindow 레이아웃 · 경계, C-08 Keymap pane 포커스 · 레이아웃 키)
- `aidlc-docs/inception/application-design/unit-of-work-story-map.md` (U5: US-17, US-18, US-19 / 부분 US-02 AC-02-4, US-16 AC-16-3 다른 pane 대상, US-26 전용 단축키, US-33 회귀)
- `aidlc-docs/inception/user-stories/stories.md` (위 스토리 AC)
- `aidlc-docs/inception/requirements/requirements.md` (FR-10, FR-11, FR-12, FR-15 마지막 분할 레이아웃, FR-19, NFR-03, NFR-04, NFR-06)
- `aidlc-docs/inception/application-design/components.md` · `component-methods.md` (C-02 `set_layout` · `drag_splitter` · `compute_rects`)
- U1 산출물: `WindowState.panes` 처음부터 여러 pane 구조 (리뷰 M9), TV-04 기본 보기 4개 동시 표시 메모리 기록
- U2 산출물: BR-N-42 트리 따라가기, BR-N-49 pane 격리, BR-N-56 키 표 · 탐색기 키 겹침 검사 (U5 전용 키), `PaneModel` (pane 별 위치 · 기록 · 보기 · 필터 · 검색 · 주소)
- U3 산출물: BR-O-30 ~ 32 드래그 · 드롭 (`DropSite::PaneArea(PaneId)` 예약), 클립보드 붙여넣기 대상 = 활성 pane
- U4 산출물: BR-C-38 오른쪽 패널 = 창 단위 1개 (분할에서도 1개, 활성 pane 선택 기준), BR-C-47 칼럼뷰 끌기 (다른 pane 대상 = U5)

## unit 범위 요약
- 레이아웃 5가지 (1 · 2 좌우 · 2 상하 · 3 · 4) 전환, 경계 끌기 · 창 크기 변경 때 pane 사각형 계산 (최소 크기, 합 = 전체)
- 숨겨진 pane 상태 보존 · 복원 (AC-17-2)
- pane 별 독립 상태 (경로 · 보기 모드 · 기록 · 주소창 · 검색창 · 필터), 폴더 트리 1개 = 활성 pane 추종 (AC-02-4)
- 활성 pane 표시 · 전환 (클릭 · 단축키), 단축키 · 붙여넣기 대상 = 활성 pane
- pane 간 드래그 · 드롭 (기본 보기 · 칼럼뷰 양쪽), 레이아웃 · 포커스 전용 단축키 (탐색기 키와 겹침 없음)

## 이어받은 결정 (다시 묻지 않음)

| 항목 | 결정 | 출처 |
| --- | --- | --- |
| pane 상태 단위 | 위치 · 기록 · 보기 모드 · 정렬 · 필터 · 검색 · 주소창 = pane 별, 숨긴 항목 · 확장명 = Windows 전역 | FR-11, BR-N-18 · 25 · 26 |
| 폴더 트리 | 창 왼쪽 1개, 활성 pane 기준 동작 | FR-11, AC-18-2 |
| 오른쪽 패널 | 창 단위 1개 (미리보기 · 세부 정보), 대상 = 활성 pane 선택 | BR-C-38 |
| 파일 조작 · 드래그 | Windows `IFileOperation` · 셸 드래그 규칙, Winder 화면 놓기 = U3 붙여넣기 경로, UNC · 원격 놓기 제외 | NFR-11, BR-O-30 ~ 32 |
| pane 격리 | 한 pane 의 대기 · 열거는 다른 pane · 트리 · 메뉴를 막지 않음 | BR-N-49, NFR-06 |
| 키 표 | 데이터 표 (`Keymap`), 같은 맥락 중복 없음, 탐색기 키와 겹치지 않음, 사용자 정의는 U6 | BR-N-56, AC-26-2 |
| 레이아웃 저장 | 마지막 분할 레이아웃 기억 · 세션 저장은 U6 (U5 는 메모리 안 상태만) | FR-15, U6 정의 |

## 실행 체크리스트

### Part 1 - Planning
- [x] unit 맥락 분석
- [x] 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (11개 모두 추천값, 모호함 없음)

### Part 2 - Generation
- [x] Step 1: domain-entities.md - 레이아웃 (`LayoutKind`, 경계 비율, 칸 → pane 배치), pane 칸 (`PaneSlot`), 숨긴 pane 보관, 활성 pane, 드롭 대상 `PaneArea`
- [x] Step 2: business-rules.md - 규칙 ID `BR-S-xx` (S = split). 레이아웃 전환 · 숨김 · 복원, 경계 · 최소 크기 · 창 크기 변경, 활성 pane · 표시, 트리 추종, 단축키 · 붙여넣기 대상, pane 간 드래그, 새 pane 시작 위치, 자원 해제
- [x] Step 3: business-logic-model.md - 흐름: 레이아웃 전환, 경계 끌기, 창 크기 변경, pane 활성화 (클릭 · 키), 트리 추종, pane 간 드래그 · 드롭, 붙여넣기, 숨긴 pane 복원, `Command` → 상태
- [x] Step 4: frontend-components.md - pane 영역 (pane 마다 주소창 · 검색창 · 보기), 경계 컨트롤, 활성 표시, 명령 모음 레이아웃 메뉴, 컴포넌트별 입력 · 자체 상태 · 발행 명령, 사용자 상호작용 흐름
- [x] Step 5: 테스트 가능한 속성 (PBT-01) 식별 - 후보: pane 사각형 합 = 전체 · 최소 크기 (AC-17-3), 전환 왕복 시 숨긴 pane 상태 보존 (AC-17-2), pane 별 기록 독립 (AC-18-3), 활성 pane 은 항상 보이는 pane
- [x] Step 6: U5 스토리 AC 반영 점검 (US-17, US-18, US-19 + 부분 US-02 AC-02-4, US-16 AC-16-3, US-26, US-33)

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요

## Question 1 [중요]
3분할 배치는 어느 모양입니까?

A) 왼쪽 큰 pane 1개 + 오른쪽 위아래 2개 (Total Commander · 많은 분할 탐색기 방식)
B) 세로 3열 나란히
C) 위 큰 pane 1개 + 아래 좌우 2개
X) Other (please describe after [Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (기준 pane 하나를 크게 두고 나머지 두 곳을 대상으로 쓰는 경우가 많음, 4분할에서 오른쪽 경계 하나만 줄인 모양이라 전환이 자연스러움)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 2 [중요]
pane 을 줄일 때 (예: 4분할 → 2분할) 어떤 pane 이 남습니까? (AC-17-2)

A) 번호 순서 고정: 1 · 2 번 pane 이 남고 3 · 4 번은 숨김 (상태 보존). 활성 pane 이 숨겨지면 활성 = 1 번 pane
B) 활성 pane 은 항상 남김: 활성 pane 을 1 번 칸으로 옮기고 나머지는 번호 순서
X) Other (please describe after [Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (pane 번호 · 자리가 바뀌지 않아 다시 늘렸을 때 같은 자리에 같은 pane 이 돌아옴, 단축키 Alt+번호와도 일치)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 3
숨긴 pane 의 자원은 어떻게 둡니까?

A) 상태 (위치 · 기록 · 보기 모드 · 정렬 · 필터 · 칼럼뷰 열 경로) 만 보존하고, 셸 보기 · 칼럼뷰 그리기 자원 · 폴더 감시는 해제. 다시 보이면 그 위치를 다시 열거 (스크롤 위치는 맨 위)
B) 셸 보기까지 살려 두고 숨기기만 함 (다시 보일 때 즉시, 메모리 더 씀)
X) Other (please describe after [Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (NFR-04 메모리 100 MB 기준 · 숨은 pane 감시 알림 비용 없음, 다시 열거는 1천 항목 기준 수십 ms)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 4
처음으로 보이게 되는 pane (예: 1분할에서 처음 2분할) 은 어디에서 시작합니까?

A) 활성 pane 과 같은 위치 · 같은 보기 모드 (기록은 빈 상태로 새로 시작)
B) 설정한 시작 위치 (기본 = 내 PC)
C) 내 PC 고정
X) Other (please describe after [Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (분할 직후 바로 옆에서 하위 폴더로 들어가 복사 · 이동하는 흐름이 가장 흔함)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 5
경계 조절 · 최소 크기 규칙은 무엇입니까? (AC-17-3)

A) 경계 위치 = 비율로 저장 (창 크기를 바꿔도 비율 유지), pane 최소 크기 = 폭 240 DIP · 높이 160 DIP (주소창 · 검색창 · 몇 행이 보이는 크기), 경계 두 번 클릭 = 균등 분할, 4분할은 가로 · 세로 경계 하나씩 (가운데 교차점 끌기 = 둘 다 이동)
B) A 와 같지만 4분할 위 · 아래 행의 세로 경계를 따로 움직임 (경계 3개)
X) Other (please describe after [Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (경계가 적어 단순, 2x2 격자 모양 유지. 창이 최소 크기보다 작아지면 비율을 유지하고 최소 크기는 창이 허락하는 만큼만 보장)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 6
활성 pane 은 어떻게 표시합니까? (AC-19-2)

A) 분할일 때만 활성 pane 둘레에 강조색 (Windows 강조색, 테마 팔레트) 2 DIP 테두리, 비활성 pane 은 테두리 없음
B) A + 비활성 pane 의 주소창 · 검색창을 흐리게
C) 활성 pane 의 주소창 배경만 강조색
X) Other (please describe after [Answer]: B (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (한눈에 보이고 내용을 가리지 않음. 1분할에서는 표시 없음)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 7 [중요]
레이아웃 전환 · pane 포커스 이동 단축키는 무엇입니까? (AC-17-1, AC-19-3, FR-19, 탐색기 키와 겹치지 않아야 함)

A) 레이아웃 = Ctrl+Alt+1 (1분할) · Ctrl+Alt+2 (2분할 좌우) · Ctrl+Alt+Shift+2 (2분할 상하) · Ctrl+Alt+3 (3분할) · Ctrl+Alt+4 (4분할), pane 포커스 = Alt+1 ~ Alt+4 (번호 pane), Ctrl+F6 · Ctrl+Shift+F6 (다음 · 이전 pane)
B) 레이아웃 = 명령 모음 메뉴만 (단축키 없음), pane 포커스 = Ctrl+Tab · Ctrl+Shift+Tab
X) Other (please describe after [Answer]:  (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (탐색기는 Ctrl+Shift+1 ~ 8 = 보기 모드, Alt+D · Alt+P 등을 쓰지만 Ctrl+Alt+숫자 · Alt+숫자 · Ctrl+F6 은 쓰지 않음. 실행 단축키 기본값 Ctrl+Alt+E 와도 겹치지 않음. Ctrl+Tab 은 탐색기 탭 전환이라 피함. 키 표 데이터라 U6 에서 바꿀 수 있음)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 8
폴더 트리는 활성 pane 을 어떻게 따라갑니까? (AC-02-4)

A) 활성 pane 이 바뀌면 트리 선택이 새 활성 pane 위치로 바로 따라감 (U2 BR-N-42 따라가기 규칙 그대로), 트리에서 폴더를 누르면 활성 pane 이 그 폴더로 이동
B) A 와 같지만 트리 선택 변경은 활성 pane 이 바뀐 뒤 그 pane 에서 이동했을 때만
X) Other (please describe after [Answer]:  (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (AC-02-4 문구 그대로, 트리가 항상 활성 pane 위치를 보여 줌)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 9
다른 pane 으로 끌어 놓을 때 놓기 대상은 무엇입니까? (AC-19-1, AC-16-3)

A) 기본 보기 pane = 셸 보기 기본 동작 (폴더 항목 위 = 그 폴더, 빈 곳 = 그 pane 현재 폴더), 칼럼뷰 pane = U4 놓기 대상 (폴더 행 · 열 빈 공간). 놓아도 활성 pane 은 바뀌지 않음 (끌기 시작한 pane 유지), 효과 (복사 · 이동) · 안내 = Windows 규칙
B) A 와 같지만 놓은 뒤 놓은 쪽 pane 을 활성 pane 으로
X) Other (please describe after [Answer]:  (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (탐색기 창 두 개 사이 끌기와 같은 동작, 놓은 뒤 원래 작업 pane 에서 계속 작업 가능)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 10
명령 모음의 레이아웃 선택 UI 는 무엇입니까? (AC-17-1)

A) 명령 모음에 [레이아웃] 메뉴 단추 1개: 1분할 · 2분할 (좌우) · 2분할 (상하) · 3분할 · 4분할 5항목 (모양 아이콘 + 단축키 표시, 현재 레이아웃 체크)
B) 명령 모음에 레이아웃 단추 5개를 나란히
X) Other (please describe after [Answer]:  (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: A (명령 모음 공간 절약, U4 [보기] · [표시] 메뉴와 같은 방식)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:27:32Z)

## Question 11
Ctrl+N (새 창) 으로 열 때 분할 상태는 어떻게 합니까? (FR-15 "마지막으로 사용한 분할 레이아웃")

A) 같은 레이아웃으로 열고, 1 번 pane = 원래 창 활성 pane 위치, 나머지 pane = 원래 창 같은 번호 pane 의 위치 (기록은 비움)
B) 같은 레이아웃으로 열고, 1 번 pane = 원래 창 활성 pane 위치, 나머지 pane = 설정한 시작 위치
C) 새 창은 항상 1분할 (활성 pane 위치)
X) Other (please describe after [Answer]:  (사용자 '모두 추천값' 2026-12-10T12:27:32Z)tag below)

**추천**: B (FR-15 의 레이아웃 기억을 따르면서 위치 규칙은 단순. 실행 단축키 · exe 실행 새 창의 레이아웃 기억은 U6 세션 저장)

[Answer]: B (사용자 '모두 추천값' 2026-12-10T12:27:32Z)
