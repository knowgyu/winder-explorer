# Unit of Work 계획 (Unit of Work Plan)

## 입력
- `aidlc-docs/inception/application-design/` (application-design.md, components.md, services.md, component-dependency.md)
- `aidlc-docs/inception/user-stories/stories.md`
- `aidlc-docs/inception/plans/execution-plan.md`

## 배포 모델 판단
- 단일 데스크톱 앱 (portable exe 1개) = 모놀리스. unit 은 독립 배포 서비스가 아니라 **개발 순서 단위 (Module 묶음)**
- 모든 unit 이 같은 Rust workspace (4 crate) 에 코드를 더해 감

## 분해 초안 (Question 1 · 2 결과에 따라 확정)

| 순서 | Unit (초안) | 내용 | 주 스토리 |
| --- | --- | --- | --- |
| 1 | foundation | 기술 검증 (TV-01 ~ TV-06) + 뼈대: workspace, AppHost, MainWindow 최소, ErrorBoundary, Logger, TaskRunner, ExplorerBrowserHost · NavTree · 컨텍스트 메뉴 최소 연동, Win+E 연결 엔진, Direct2D 칼럼뷰 기초, 휴지통 복원 확인 | US-20 (엔진), US-21, US-31, US-32, US-34 |
| 2 | navigation | 단일 pane 탐색 완성: WindowStore · PaneModel, 주소창, 폴더 트리, 보기 모드, 이름 필터 · 색인 검색, zip, 느린 경로 격리 | US-01 ~ US-03, US-10 ~ US-12, US-30 |
| 3 | file-operations | 파일 조작 · 실행 취소 · 컨텍스트 메뉴 · 드래그앤드롭 완성 | US-04 ~ US-09 |
| 4 | column-view | 칼럼뷰 완성 (열 규칙, 키보드, 미리보기 열, 칼럼뷰 안 파일 조작) + 미리보기 창 · 세부 정보 창 | US-13 ~ US-16, US-28, US-29 |
| 5 | split-view | 분할 레이아웃, pane 별 독립 상태, pane 간 드래그 · 포커스 | US-17 ~ US-19 |
| 6 | settings-session | 설정 파일 · 설정 화면, 폰트 · 테마 · 단축키, 시작 상태, 세션 복원, Win+E 설정 UI | US-20 (UI), US-22 ~ US-27 |

- US-33 (성능 기준) 은 foundation 에서 측정 기반을 만들고 모든 unit 에서 회귀 확인, 최종 측정은 Build and Test
- P2 스토리 (US-35 ~ US-39) 는 1차 unit 에 배정하지 않고 "2차 백로그" 로 story-map 에 표기

## 실행 체크리스트

### Part 1 - Planning
- [x] 분해 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (Q2 · Q3 "상관없음" → 추천안, Q4 = Winder, Q1 · Q5 · Q6 추천안)
- [x] 계획 승인 (2026-12-07T10:19:56Z)

### Part 2 - Generation
- [x] Step 1: unit-of-work.md - unit 정의 · 책임 · 포함 컴포넌트 · 완료 기준, 코드 구성 전략 (Greenfield)
- [x] Step 2: unit-of-work-dependency.md - unit 의존성 매트릭스 · 진행 순서
- [x] Step 3: unit-of-work-story-map.md - 스토리 → unit 배정 (P2 는 2차 백로그 표기)
- [x] Step 4: 경계 · 의존성 검증 (순환 없음, 의존하는 unit 이 뒤에 옴)
- [x] Step 5: 모든 스토리 배정 확인

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. 🔴 = 사용자 판단 중요

평가 범주 중 질문하지 않는 항목과 근거
- 팀 정렬: 개발자 1명 (사용자 본인 + AI), 소유 경계 · 협업 모델 질문 불필요
- unit 별 배포 · 확장성 차이: 모든 unit 이 같은 exe 1개로 배포되어 차이 없음

## Question 1
unit 을 어떤 기준으로 나눕니까? (스토리 그룹화 · 도메인 경계)

A) 기능 수직 분할 - 위 초안처럼 기능 영역마다 core · shell · ui 를 함께 만들어 unit 이 끝날 때마다 실행해서 확인 가능 (6개)

B) crate 계층 분할 - core → shell → ui → app 순서로 계층별 unit (4개). 앱은 마지막 unit 에서야 실행 가능

C) 큰 묶음 3개 - foundation / 탐색 · 파일 조작 · 칼럼뷰 / 분할 · 설정 · 세션

X) Other (please describe after [Answer]: tag below)

**추천**: A (unit 마다 실제 앱으로 동작을 확인할 수 있어 위험을 일찍 발견, 1개 unit 크기도 적정)

[Answer]: A (추천안 적용, 사용자 별도 지정 없음 - 계획 승인으로 확정)

## Question 2 🔴
foundation 이후 진행 순서는?

A) 탐색 → 파일 조작 → 칼럼뷰 → 분할 → 설정 · 세션 (초안 순서) - 기본 탐색기로 쓸 수 있는 상태를 먼저 만들고 차별 기능 추가. 칼럼뷰 안 파일 조작 (US-16) 을 만들 때 파일 조작이 이미 완성돼 있음

B) 탐색 → 칼럼뷰 → 분할 → 파일 조작 → 설정 · 세션 - 차별 기능 (칼럼뷰 · 분할) 을 먼저 확인. 칼럼뷰 안 파일 조작 (US-16) 은 파일 조작 unit 으로 이동

X) Other (please describe after [Answer]: tag below)

**추천**: A (일상 사용 목표 기준으로 "매일 쓸 수 있는 최소 상태" 에 가장 빨리 도달, 의존 순서도 자연스러움)

[Answer]: A (사용자 답변: "어차피 쭉 끝까지 다 지금 여기서 만들거라 상관없지않나" → 순서 무관, 추천안 적용)

## Question 3
foundation (기술 검증) unit 의 코드는 어떻게 다룹니까?

A) 실제 기반 코드로 유지 - 검증용 최소 구현도 최종 구조 (4 crate, 오류 경계, 로그) 를 따라 작성하고 이후 unit 이 확장

B) 버리는 시제품 - 검증만 빠르게 하고 이후 unit 에서 새로 작성

X) Other (please describe after [Answer]: tag below)

**추천**: A (설계 Q9-A 에서 "검증 코드를 기반 코드로 재사용" 으로 결정됨, 중복 작업 방지)

[Answer]: A (사용자 답변: 끝까지 이어서 만들므로 상관없음 → 기반 코드로 유지)

## Question 4 🔴
앱 이름 (실행 파일 · crate 접두어 · 설정 폴더 이름) 은? 설정 폴더 예: `%APPDATA%\<이름>`

A) Panex (pane + explorer) - `panex.exe`, crate = `panex-core` / `panex-shell` / `panex-ui` / `panex-app`

B) Colex (column + explorer) - `colex.exe`, crate = `colex-*`

C) 작업명 유지 - `explorer-core` 등 (실행 파일 이름이 Windows `explorer.exe` 와 헷갈릴 수 있음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (분할 · 칼럼뷰 특징을 담고 짧음. 원하는 이름이 있으면 X 에 기재)

[Answer]: X - Winder (사용자 지정: "Winder 같은거 어때", Windows + Finder). `winder.exe`, crate = `winder-core` / `winder-shell` / `winder-ui` / `winder-app`, 설정 폴더 = `%APPDATA%\Winder`, 로그 폴더 = `%LOCALAPPDATA%\Winder`

## Question 5
코드 디렉터리 구조는? (Greenfield 코드 구성)

A) 작업 공간 루트에 Cargo workspace - 루트 `Cargo.toml` + `crates/<이름>-core`, `crates/<이름>-shell`, `crates/<이름>-ui`, `crates/<이름>-app`, 통합 테스트 · 성능 측정 도구는 `tools/`

B) 루트에 `src/` 하나 (단일 crate 처럼 보이게) + 내부 모듈

X) Other (please describe after [Answer]: tag below)

**추천**: A (설계 Q1-A 4 crate 결정과 일치, Rust 표준 workspace 배치)

[Answer]: A (추천안 적용, 사용자 별도 지정 없음 - 계획 승인으로 확정)

## Question 6
unit 완료 기준은?

A) unit 마다 실행 가능한 exe + 그 unit 스토리의 자동 테스트 통과 + 수동 확인 목록 통과 + 성능 회귀 확인 (창 표시 300ms, UI 스레드 50ms)

B) 자동 테스트 통과만 (수동 확인 · 성능은 Build and Test 에서 한 번에)

X) Other (please describe after [Answer]: tag below)

**추천**: A (안정성 · 성능 최우선, 문제를 만든 unit 에서 바로 잡아야 비용이 적음)

[Answer]: A (추천안 적용, 사용자 별도 지정 없음 - 계획 승인으로 확정)
