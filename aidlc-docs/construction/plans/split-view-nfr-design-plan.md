# NFR Design 계획 - U5 split-view

## 1. 입력

- `aidlc-docs/construction/split-view/nfr-requirements/` (nfr-requirements.md 1 ~ 6절, tech-stack-decisions.md)
- `aidlc-docs/construction/split-view/functional-design/` (BR-S-02 · 06 · 07 · 09 · 10 · 13 · 25, business-logic-model 1 · 2 · 6절)
- U1 ~ U4 `nfr-design/` 패턴 · 논리 컴포넌트 (다시 정하지 않고 참조): LC-06 UI 감시, LC-03 막힌 작업 스레드 교체, LC-19 폴더 감시기, U4 LC-34 ~ 46 (칼럼뷰 그래픽 장치 = 창당 1개 `GraphicsSlot`, 칼럼뷰 창 = pane 마다 1개 · 처음 칼럼뷰로 바꿀 때 생성, 미리보기 호스트 = 창당 1개)
- 현재 코드 구조: `Inner.panes: RefCell<Vec<PaneUi>>` (pane 마다 기본 보기 · 대기 띠 · 사각형), `layout.rs` 의 `MainLayout.panes: Vec<PaneRects>` (U1 부터 여러 pane 수용), `ColumnUi.views` (pane 별)
- 논리 컴포넌트 번호 = LC-47 부터

## 2. 범주별 해당 여부

| 범주 | 해당 | 내용 |
| --- | --- | --- |
| 성능 | 해당 | 셸 보기 여러 개 생성 분산 (Q1), 경계 끌기 다시 배치 (Q4), 칼럼뷰 pane 여러 개 그리기 자원 (Q3) |
| 확장성 | 해당 없음 | pane 상한 4 |
| 가용성 · 격리 | 해당 | pane 별 작업 key · 대기 (U2 그대로), 숨김 = 작업 취소 (Q2), 주입 `PaneFault` |
| 보안 | 해당 없음 | Security Baseline 미사용, 새 외부 접점 없음 |
| 메모리 | 해당 | 숨긴 pane 해제 시점 (Q2), 4분할 150 MB |

## 3. 실행 체크리스트

- [x] Step 1: NFR Requirements 분석 (위 1 · 2절)
- [x] Step 2: 질문 답변 수집 (4절, 모두 추천값)
- [x] Step 3: 답변 모호성 검토 (모호함 없음)
- [x] Step 4: `aidlc-docs/construction/split-view/nfr-design/nfr-design-patterns.md` 작성
- [x] Step 5: `aidlc-docs/construction/split-view/nfr-design/logical-components.md` 작성 (LC-47 ~ 신설 · 상호작용 흐름 · U1 ~ U4 LC 연동)
- [x] Step 6: nfr-requirements 항목별 대응 패턴 누락 확인 (누락 없음, nfr-design-patterns.md 6절)
- [x] Step 7: 새 엔티티가 있으면 functional-design `domain-entities.md` 에 추가 (변경 이력 행)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요

## Question 1 [중요]
셸 보기를 여러 개 새로 만들 때 (예: 1 → 4 분할) UI 단일 작업 50 ms 를 어떻게 지킵니까?

A) 나눠 만들기: 전환 명령 처리 = 상태 변경 · 모든 pane 사각형 배치 · 빈 pane 자리에 배경만 그림 (첫 프레임). 새 셸 보기는 `PostMessage` 로 한 번에 1개씩 (활성 pane → 번호 순서), 각 메시지 = 생성 + 첫 이동 시작. 하나가 50 ms 를 넘으면 LC-06 이 기록 (원인 = 셸 보기 생성 비용)
B) 한 번에 모두 만듦 (전환 1회 = 셸 보기 3개 생성, 50 ms 초과 가능)
X) Other (please describe after [Answer]: tag below)

**추천**: A (셸 보기 생성 비용은 폴더 · 설치된 확장에 따라 커질 수 있어 3개를 한 번에 만들면 50 ms 를 넘기 쉬움 (1개 생성 시간은 Code Generation 측정에서 기록). 첫 프레임 100 ms 기준도 배경 먼저 그리기로 지킴)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:35:42Z)

## Question 2
숨긴 pane 의 셸 보기 · 칼럼뷰 자원은 언제 해제합니까? (FD Q3-A = 해제 결정, 시점만 정함)

A) 즉시: `ParkPane` 처리 때 작업 취소 · 감시 해제 · 셸 보기 `Destroy` · 칼럼뷰 스왑 체인 해제. 해제도 pane 1개씩 메시지로 나눔
B) 지연: 3초 뒤 해제 (그 사이 다시 늘리면 그대로 다시 보임, 빠른 왕복 전환이 즉시)
X) Other (please describe after [Answer]: tag below)

**추천**: A (상태 · 메모리 판정이 단순하고 숨은 pane 감시 알림이 남지 않음. 다시 보이는 비용 = 새 pane 첫 항목 300 ms 기준 안)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:35:42Z)

## Question 3
칼럼뷰 pane 이 여러 개일 때 그리기 자원은 어떻게 둡니까?

A) 그래픽 장치 = 창당 1개 공유 (U4 `GraphicsSlot` 그대로), 스왑 체인 = 칼럼뷰 pane 마다 1개 (U4 칼럼뷰 창 그대로), 숨김 · 기본 보기로 바꿈 = 그 pane 스왑 체인 해제. 장치 손실 = 모든 칼럼뷰 pane 다시 준비 (U4 BR-C-56 경로)
B) 칼럼뷰 전체를 창 하나의 스왑 체인 (pane 영역 전체) 에 그림
X) Other (please describe after [Answer]: tag below)

**추천**: A (U4 구조 변경 없음. 스왑 체인 1개 = 수 MB 라 4개도 150 MB 기준 안. B 는 셸 보기 pane 과 섞이면 겹침 처리가 복잡)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:35:42Z)

## Question 4
경계 끌기 중 다시 배치는 어떻게 합니까? (NFR UI ≤ 50 ms)

A) 실시간 배치: 마우스 이동 메시지 합침 (대기 중 최신 위치만) → 매번 `DeferWindowPos` 로 모든 pane 자식 창 이동. 측정에서 50 ms 를 넘으면 B 로 바꾸고 결과를 기록 (대체 조건)
B) 끌기 중엔 경계 위치 선만 그리고 버튼을 놓을 때 한 번 배치
X) Other (please describe after [Answer]: tag below)

**추천**: A (탐색기 · 대부분 분할 프로그램과 같은 체감. 셸 보기 크기 변경은 셸이 비동기로 다시 그려 대개 빠름, 넘으면 B 로 대체)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:35:42Z)

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 사각형 계산 위치 | core 순수 함수 `compute_rects` (DIP), ui `layout.rs` 가 결과를 물리 픽셀 `PaneRects` 로 바꿈 (기존 `MainLayout.panes` 재사용) | BR-S-07, P-01 |
| pane 작업 격리 | U2 pane key · 세대 그대로, 숨김 = 그 pane key 작업 취소 (U1 LC-03 경로) | BR-S-09 · 25 |
| 오류 주입 | debug `PaneFault::HangEnumerate(pane)` = 그 pane 열거 작업 앞에서 멈춤 (U3 `OpsFault` · U4 `PreviewFault` 방식, 검증 메뉴에서 켬) | NFR Q3-A |
| 측정 지점 | `layout_painted_ms` (전환 명령 → 마지막 pane 사각형 첫 그리기), `pane_first_item_ms` (pane 별), `split_drag_max_ms` (LC-06), `split-idle` 개인 작업 집합 | nfr-requirements 1절 |
| 로그 | 전환 · pane 생성 · 해제 실패 = Warn (release 에도 남음), 시간 = 측정 기록만 | NFR-10 |
| 활성 테두리 그리기 | 주 창 `WM_PAINT` 에서 pane 사각형 둘레 GDI 그리기 (pane 간격 4 DIP 안쪽), 자식 창 위에 그리지 않음 | BR-S-16 |
