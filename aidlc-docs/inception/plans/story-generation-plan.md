# 스토리 생성 계획 (Story Generation Plan)

## 입력
- `aidlc-docs/inception/requirements/requirements.md` (FR-01 ~ FR-28, NFR-01 ~ NFR-17)
- `aidlc-docs/inception/plans/user-stories-assessment.md`

## 스토리 분할 방식 비교 (Question 2 참고)

| 방식 | 장점 | 단점 |
| --- | --- | --- |
| 사용자 여정 기반 | 실제 사용 흐름 (Win+E → 탐색 → 조작) 그대로 | 여러 기능이 한 스토리에 섞여 FR 추적이 어려움 |
| 기능 기반 | FR 과 1:1 에 가까워 추적 쉬움 | 기능 사이 흐름 (분할 창 간 드래그 등) 누락 가능 |
| Persona 기반 | 사용자 유형별 요구 구분 | 단일 사용자 프로젝트라 효과 작음 |
| 도메인 기반 | 탐색 · 파일 조작 · 외형 등 영역별 정리 | 기능 기반과 거의 동일 |
| Epic 기반 | Epic (기능 영역) 아래 스토리 계층, 1차 · 2차 구분과 Units Generation 연결 쉬움 | 계층 관리 부담 약간 |

## 실행 체크리스트

### Part 1 - Planning
- [x] User Stories 필요성 평가 (`user-stories-assessment.md`)
- [x] 스토리 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (Q1 ~ Q10 + story-clarification-questions.md Q1 ~ Q3)
- [x] 계획 승인 (2026-12-07T09:49:42Z)

### Part 2 - Generation
- [x] Step 0: requirements.md 에 이번 결정 반영 (FR-15 시작 위치, FR-01 네트워크 표시 범위, 7절 이후 UI 결정 사항) - 변경 이력 표기
- [x] Step 1: personas.md 생성 (Question 1 결과 반영)
- [x] Step 2: Epic 구성 확정 (Question 2 결과 반영)
- [x] Step 3: P1 스토리 작성 - 기본 탐색기 기능 (FR-01 ~ FR-06)
- [x] Step 4: P1 스토리 작성 - 칼럼뷰 (FR-07 ~ FR-09, NFR-05)
- [x] Step 5: P1 스토리 작성 - 분할 보기 (FR-10 ~ FR-12)
- [x] Step 6: P1 스토리 작성 - 창 · 실행 · Win+E · 세션 (FR-13 ~ FR-16)
- [x] Step 7: P1 스토리 작성 - 외형 · 설정 (FR-17 ~ FR-21)
- [x] Step 8: P1-Should 스토리 작성 - 미리보기 창 · 세부 정보 창 (FR-22, FR-23)
- [x] Step 9: 성능 · 안정성 NFR 반영 (Question 5 결과 방식, NFR-01 ~ NFR-17)
- [x] Step 10: P2 스토리 작성 (FR-24 ~ FR-28, Question 6 결과 방식)
- [x] Step 11: 각 스토리에 인수 조건 작성 (Question 4 형식, 오류 · 예외 AC 포함)
- [x] Step 12: INVEST 기준 점검 (Independent, Negotiable, Valuable, Estimable, Small, Testable)
- [x] Step 13: persona ↔ 스토리 매핑, FR · NFR ↔ 스토리 추적표 작성 (stories.md 끝)

## 확정 결정 사항 (스토리 작성 기준)

| 항목 | 결정 | 출처 |
| --- | --- | --- |
| persona | 1개 (사용자 본인, 파워 유저), 키보드 · 마우스 경로 모두 AC 로 | Q1-A |
| 분할 방식 | Epic 기반 (requirements.md 4.1 ~ 4.7 영역) | Q2-A |
| 스토리 크기 | 중간 (약 25 ~ 35개) | Q3-A |
| AC 형식 | Given-When-Then + 검증 방법 (자동 / 수동 / 성능 측정) | Q4-C |
| NFR 반영 | 관련 스토리 AC 에 포함 + 공통 안정성 항목은 별도 품질 스토리 | Q5-A |
| P2 상세도 | 백로그 수준 (스토리 문장 + 핵심 AC 1 ~ 2개) | Q6-A |
| 분할 시 UI 배치 | 주소창 · 검색창 = pane 마다, 폴더 트리 = 창 전체 1개 (활성 pane 기준) | Q7-A |
| 시작 위치 | 기본 = 내 PC, 설정에서 내 PC / $HOME / 바탕화면 / 지정 폴더, Windows "홈" 제외 | 확인 Q1-A |
| 네트워크 · 클라우드 | 연결된 네트워크 드라이브 표시 (끊김은 상태만), 클라우드 폴더는 일반 폴더로, "홈" 류 클라우드 조회 없음, "네트워크" 찾아보기 1차 제외, UNC 경로 직접 입력 가능 | 확인 Q2-A |
| 칼럼뷰 외형 | 칼럼뷰만 Finder 스타일 (열 구분선, 폴더 화살표, 큰 미리보기 열), 색상 · 폰트는 앱 테마, 나머지 Windows 11 스타일, 셸 기능 (아이콘 · 메뉴 · 드래그 · 썸네일) 은 기본 보기와 동일 | Q9, 확인 Q3-A |
| 기본 단축키 | Windows 탐색기 단축키 그대로 + 분할 · 칼럼뷰 전용 키 추가 | Q10-A |

## 산출물
- `aidlc-docs/inception/user-stories/personas.md`
- `aidlc-docs/inception/user-stories/stories.md` (ID 형식: 스토리 `US-01`, 인수 조건 `AC-01-1`)

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용

## Question 1
persona 를 몇 개로 정의합니까?

A) 1개 - 사용자 본인 (Windows 파워 유저: 키보드 · 마우스 병행, 여러 경로를 동시에 다루는 작업 많음). 키보드 · 마우스 조작 경로는 인수 조건에서 모두 다룸

B) 2개 - 파워 유저 (키보드 · 분할 · 칼럼뷰 중심) + 일반 사용자 (기본 탐색기 사용 습관, 마우스 중심)

C) 3개 - B + 설정 관리자 관점 (Win+E 연결 · 원복, 설치 · 제거)

X) Other (please describe after [Answer]: tag below)

**추천**: A (개인 일상 사용 프로젝트, persona 를 늘려도 스토리 차이가 작음)

[Answer]: A (사용자 "추천대로" 응답)

## Question 2
스토리 분할 방식은? (위 비교표 참고)

A) Epic 기반 - Epic = requirements.md 4.1 ~ 4.7 기능 영역 (기본 탐색 · 칼럼뷰 · 분할 보기 · 창과 Win+E · 외형과 설정 · 부가 기능 · 2차), 그 아래 기능 단위 스토리

B) 기능 기반 - Epic 없이 FR 단위 스토리 나열

C) 사용자 여정 기반 - "Win+E 로 열고 폴더 찾기", "두 폴더 간 파일 정리" 같은 작업 흐름 단위

X) Other (please describe after [Answer]: tag below)

**추천**: A (FR 추적 쉬움 + 1차 · 2차 경계 명확, Units Generation 으로 연결 쉬움)

[Answer]: A (사용자 "추천대로" 응답)

## Question 3
스토리 크기 (세분화 수준) 는?

A) 중간 - 대체로 FR 1개 = 스토리 1 ~ 2개 (약 25 ~ 35개), 스토리 1개 = 독립적으로 시연 가능한 기능 1개

B) 작게 - 동작 단위 (예: "복사", "이동", "삭제" 각각) 로 세분화 (약 50개 이상)

C) 크게 - Epic 수준에 가까운 스토리 (약 12 ~ 15개)

X) Other (please describe after [Answer]: tag below)

**추천**: A (INVEST 의 Small · Testable 충족, 관리 부담 적정)

[Answer]: A (사용자 "추천대로" 응답)

## Question 4
인수 조건 (AC) 형식은?

A) Given-When-Then (조건 · 행동 · 기대 결과), 수치가 있는 NFR 은 기대 결과에 수치 그대로 기재 (예: "200ms 이내")

B) 체크리스트 형식 (확인 항목 나열)

C) A + 각 AC 에 검증 방법 표시 (자동 테스트 / 수동 확인 / 성능 측정)

X) Other (please describe after [Answer]: tag below)

**추천**: C (Build and Test 단계에서 AC 를 테스트 항목으로 바로 재사용, UI · 셸 연동은 수동 확인이 많아 구분 필요)

[Answer]: C (사용자 "추천대로" 응답)

## Question 5
성능 · 안정성 NFR 은 스토리에 어떻게 반영합니까?

A) 관련 기능 스토리의 AC 에 포함 (예: 폴더 열기 스토리에 NFR-02 수치) + 여러 기능에 걸친 항목 (느린 경로 격리, 셸 확장 오류 방어, 비정상 종료 복원, 오류 로그) 은 별도 품질 스토리로 작성

B) 모든 NFR 을 별도 품질 스토리로 분리

C) 스토리에는 넣지 않고 requirements.md 의 NFR 만 기준으로 사용

X) Other (please describe after [Answer]: tag below)

**추천**: A (성능 · 안정성 최우선 요구를 검증 가능한 AC 로 고정, 중복 최소화)

[Answer]: A (사용자 "추천대로" 응답)

## Question 6
2차 (P2) 요구사항 (FR-24 ~ FR-28) 은 어느 수준으로 작성합니까?

A) 백로그 수준 - 스토리 문장 + 핵심 AC 1 ~ 2개만 작성, 상세 AC 는 2차 착수 시 보완

B) 1차와 같은 상세 수준

C) 스토리로 작성하지 않음 (requirements.md 에만 유지)

X) Other (please describe after [Answer]: tag below)

**추천**: A (1차 설계 때 2차 확장 지점 (탭 · 폴더 연결) 을 고려할 근거는 남기되 과잉 상세화 방지)

[Answer]: A (사용자 "추천대로" 응답)

---

## 제품 결정 질문 (사용자 의견 필수)

아래 4개는 스토리의 인수 조건을 바로 바꾸는 제품 결정이라 AI 가 정할 수 없는 항목 (requirements.md 에서 정하지 않은 부분)

## Question 7
분할 보기에서 주소창 · 검색창 · 탐색 창 (폴더 트리) 은 어떻게 배치합니까?

A) 창 (pane) 마다 주소창 · 검색창, 탐색 창은 창 전체에 1개 (활성 pane 기준으로 동작, Q-Dir 방식에 가까움)

B) 창 (pane) 마다 주소창 · 검색창 · 탐색 창 모두 따로

C) 창 전체에 주소창 · 검색창 · 탐색 창 각 1개, 활성 pane 을 따라 내용이 바뀜 (화면이 가장 넓음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (어느 pane 이 어느 경로인지 항상 보임 + 4분할에서도 파일 목록 공간 확보)

[Answer]: A (사용자 답변: 주소창 · 검색창은 pane 마다, 폴더 트리는 하나)

## Question 8
FR-15 의 시작 위치 기본값 "홈" 은 무엇을 뜻합니까?

A) Windows 11 탐색기의 "홈" (즐겨찾기 · 최근 파일 · 고정 폴더를 모아 보여 주는 가상 위치)

B) "내 PC" (드라이브 목록)

C) 사용자 폴더 (`C:\Users\<사용자>`)

X) Other (please describe after [Answer]: tag below)

**추천**: B (가상 위치 "홈" 은 최근 파일 · 클라우드 조회로 첫 표시가 느릴 수 있어 NFR-01 300ms 목표에 불리. 설정에서 변경 가능)

[Answer]: X (사용자 답변: 내 PC · $HOME · 바탕화면 중 미정, 클라우드 조회 불필요, 사내 네트워크 드라이브는 보일 필요 있음) - story-clarification-questions.md Q1 · Q2 로 확정

## Question 9
칼럼뷰는 직접 그리므로 Windows 가 그리는 다른 보기 (자세히 · 목록 · 아이콘) 와 외형 · 동작이 조금 다를 수 있습니다. 어느 수준을 목표로 합니까?

A) 외형은 Windows 11 스타일에 맞추되 차이 허용. 대신 칼럼뷰 안에서도 셸 아이콘 · 컨텍스트 메뉴 · 드래그앤드롭 · 이름 바꾸기 · 썸네일은 기본 보기와 같은 셸 기능 사용

B) 기본 보기와 구분이 안 될 정도로 외형 · 동작 일치 (개발 비용 큼)

C) 칼럼뷰는 탐색 전용 (아이콘 · 이름 · 미리보기만), 파일 조작은 다른 보기로 전환해서 수행

X) Other (please describe after [Answer]: tag below)

**추천**: A (FR-09 요구 충족, 외형 완전 일치는 비용 대비 효과 낮음)

[Answer]: X (사용자 답변: A 기반, Windows 11 스타일에 맞추되 차이 허용, 성능 · 비용이 같으면 Mac Finder 스타일도 좋음) - story-clarification-questions.md Q3 으로 범위 확정

## Question 10
기본 단축키 체계는 어느 쪽을 따릅니까? (FR-19 사용자 정의 전 기본값)

A) Windows 탐색기 단축키 그대로 (Ctrl+C/X/V, F2, Delete, Alt+방향키, Ctrl+L 등) + 분할 · 칼럼뷰 전용 단축키만 새로 추가 (예: Ctrl+1 ~ 4 = pane 포커스, Ctrl+Shift+1 ~ 4 = 분할 레이아웃, 보기 모드 전환 키)

B) A + Finder 습관 단축키 추가 (예: Ctrl+방향키로 칼럼 이동 등)

X) Other (please describe after [Answer]: tag below)

**추천**: A (기본 탐색기 대체 목표와 일치, 근육 기억 유지)

[Answer]: A (사용자 답변: Windows 탐색기 단축키 그대로 + 분할 · 칼럼뷰 전용 키)
