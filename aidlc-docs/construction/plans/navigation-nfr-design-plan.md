# NFR Design 계획 - U2 navigation

## 1. 입력

- `aidlc-docs/construction/navigation/nfr-requirements/` (nfr-requirements.md, tech-stack-decisions.md)
- `aidlc-docs/construction/navigation/functional-design/` (BR-N-01 ~ 61, 흐름 1 ~ 15, 엔티티, 속성 P-01 ~ P-10)
- U1 NFR Design (다시 묻지 않고 재사용): `aidlc-docs/construction/foundation/nfr-design/nfr-design-patterns.md`, `logical-components.md`

| 재사용 | 내용 |
| --- | --- |
| 작업 큐 · 실행 | LC-01 TaskQueue (High 한도 없음 · Low 512 · 같은 key 대체), LC-02 WorkerPool (STA, 적응형 묶음), LC-03 WorkerSupervisor (10초 막힘 → 보충 최대 4) |
| 결과 전달 | LC-04 ResultMailbox (`WM_APP_TASK` 1회 알림, 8ms 예산), 세대 번호 폐기 (`reduce`) |
| 오류 처리 | LC-05 ErrorBoundary (`guard` · `guard_callback`), 재시도 없음 (Fail fast), 차단기 없음 |
| 감시 · 측정 | LC-06 UiWatchdog (메시지마다 QPC, 50ms Warn), LC-12 Metrics, `ResponsivenessProbe` (`probe`) |
| 로그 | LC-07 Logger (형식 · 순환 · 실패 무해화) |
| 보안 | DLL 검색 경로 고정, 레지스트리 쓰기 대상 고정, asInvoker, 네트워크 API 없음 (소스 검사) |

## 2. 범주별 해당 여부

| 범주 | 해당 | 근거 · 질문 |
| --- | --- | --- |
| 복원력 (Resilience) | 해당 | NFR-06 (응답 없는 경로의 자동 완성 · 검색 준비 · 사라진 위치), NFR-08 (새 COM 콜백). 질문 Q1 · Q2 · Q3 |
| 확장성 (Scalability) | 일부, 질문 없음 | 서버 · 사용자 부하 없음 (U1 판단 그대로). U2 의 늘어나는 자료구조는 Functional Design · NFR Requirements 에서 모두 상한이 정해짐: 기록 100, 완성 후보 50, 기록 메뉴 20, 교체 보기 3, 작업 스레드 = U1 고정. 남은 상한 1개 (자동 완성 건너뛰기 표 크기) 는 Q1 안에서 정함 |
| 성능 (Performance) | 해당 | NFR-02 · 03 · 04 측정과 필터 대안. 질문 Q4 · Q5 |
| 보안 (Security) | 일부, 질문 없음 | 새 위협 없음: 새 레지스트리 쓰기 없음 (표시 옵션 = `SHGetSetSettings`), 외부 통신 없음 (색인 검색 = 로컬 COM), 주소창은 실행하지 않음 (BR-N-04), 검사 규칙은 NFR Requirements Q9-A 로 확정. 세부는 아래 "AI 판단" 표 (Ctrl+N 인수 따옴표 등) |
| 논리 컴포넌트 (Logical Components) | 해당 | 교체 보기 해제기 · 위치 감시기 · 문자열 표 · 측정 관찰자 등 U2 신설 구성 요소. 질문 Q3 · Q5 · Q6 · Q7 |

## 3. 실행 체크리스트

- [x] Step 1: NFR Requirements 분석 (위 1 · 2절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/navigation/nfr-design/nfr-design-patterns.md` 작성 (U2 NFR 별 패턴, U1 패턴은 참조만)
- [x] Step 5: `aidlc-docs/construction/navigation/nfr-design/logical-components.md` 작성 (U2 신설 논리 컴포넌트 · 상호작용 흐름 · U1 LC 연동)
- [x] Step 6: nfr-requirements 항목별 대응 패턴 누락 확인 (누락 없음, nfr-design-patterns.md 6절)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 전부 추천대로면 "추천대로" 한 마디도 가능. 모든 선택지는 새 crate 없음

미결 사항: `winder-ui` 에 `proptest` 를 dev-dependency 로 둘지는 사용자 결정 대기. 이 계획은 그 결정에 기대지 않음. 순수 함수 (`retire_plan` 등) 는 Windows 타입 없이 만들어 `winder-ui` · `winder-core` 어느 쪽에도 둘 수 있게 함

### 복원력 (Resilience)

## Question 1 [중요]
자동 완성의 응답 없는 경로 제한 (NFR-06 자동 완성 행: 창당 동시 1개 + 실패 상위 30초 건너뛰기) 을 어떤 구조로 만듭니까?

A) 네트워크 상위에만 문 (gate)
- 상위 경로가 UNC 이거나 네트워크 드라이브면 (드라이브 종류 판정, 네트워크 접근 없음) 창당 동시 1개 + 최신 입력 1개만 대기
- 로컬 상위는 문 없이 기존 대체 규칙 (BR-F-32) 으로 바로 제출
- 건너뛰기 표: 키 = `fold_case(상위)`, 실패 또는 결과 없이 5초 지난 상위를 30초 기억, 최대 32개 (오래된 것부터 삭제)
- 문 · 표 = `winder-core` 순수 상태 기계 (시각은 호출 측이 넘김) → 속성 시험 가능

B) 모든 상위에 문 (NFR 문구 그대로 창당 동시 1개): 막힌 네트워크 호출이 끝날 때까지 (최대 수십 초) 로컬 자동 완성도 멈춤. 건너뛰기 표는 A 와 같음

C) 문 대신 자동 완성 전용 작업 스레드 1개: 막혀도 다른 작업에는 영향 없지만 로컬 자동 완성도 그 스레드 뒤에서 대기

X) Other (please describe after [Answer]: tag below)

**추천**: A (막히는 작업 스레드 ≤ 1 (NFR) 은 그대로 지키면서 로컬 자동 완성은 늦어지지 않음. 로컬 호출은 막혀도 짧아 제한이 필요 없음. NFR 행의 "창당 동시 1개" 는 "네트워크 상위 기준" 으로 nfr-design 에 명시)

[Answer]: X - 자동 완성은 로컬 경로에서만. 네트워크 경로 (UNC, 네트워크 드라이브) 는 자동 완성을 하지 않음 (사용자 답변 2026-12-08T09:09:08Z: "네트워크는 그냥 하지마. 로컬에서만 혀")

## Question 2
색인 검색 준비 작업 (BR-N-32, 작업 스레드 `Pane` key) 의 단계 · 취소 구조는?

A) 단계별 취소 확인 + 해석기 재사용
- 단계: (1) 검색어 해석 (2) 검색 결과 위치 생성 (3) 색인 범위 확인. 단계 사이마다 취소 토큰 확인
- 검색어 해석기는 작업 스레드마다 처음 쓸 때 만들어 보관 (STA 스레드 소속, 다음 검색부터 재사용)
- 색인 확인 실패 · 서비스 꺼짐 = `indexed = false` (검색은 진행)
- 이동 시작 뒤의 취소 = 다른 폴더로 이동 (BR-F-83)

B) A 와 같지만 검색마다 해석기를 새로 만듦 (단순, 검색마다 로딩 비용)

C) A + 첫 프레임 뒤 작업 스레드 1개에서 해석기를 미리 만들어 둠 (첫 검색도 빠름, 검색을 안 쓰는 실행에도 비용)

X) Other (please describe after [Answer]: tag below)

**추천**: A (두 번째 검색부터 로딩 비용 없음, 쓰지 않는 실행에는 비용 0 (U1 지연 초기화 원칙), 취소 지점이 명확)

[Answer]: A (사용자 "나머지는 추천대로" 응답)

## Question 3
사라진 위치 · 이름 변경 감시 (BR-N-16 · 48) 는 어떻게 등록합니까?

A) pane 마다 현재 위치 1개를 셸 변경 알림에 등록 (하위 포함 안 함), 이동할 때마다 다시 등록. 장치 제거 (`WM_DEVICECHANGE`) 는 현재 위치 드라이브 확인 작업의 계기로만. 상위 폴더 삭제 · 이름 변경은 이 등록으로 잡히지 않음 (새로 고침 · 이동 실패 때 감지)

B) 창당 1개
- 바탕 화면 루트를 하위 포함으로 등록, 받는 이벤트 = 폴더 삭제 · 폴더 이름 변경 · 드라이브 제거 · 미디어 제거 (폴더 수준만이라 건수 적음)
- 알림 PIDL 이 pane 위치의 앞부분인지 순수 함수로 판정 (`ItemId` 앞부분, P-05 확장)
  - 삭제 · 제거 → 존재 확인 작업 (BR-N-48)
  - 이름 변경 → 새 앞부분 + 남은 구간으로 새 위치 계산 → `LocationRenamed`
- `WM_DEVICECHANGE` (볼륨 제거) 는 보조 계기
- 알림은 500ms 묶어서 처리
- U5 여러 pane 도 같은 등록 1개로 처리

C) 알림 없이 이동 · 새로 고침 실패 때만 감지

X) Other (please describe after [Answer]: tag below)

**추천**: B (상위 삭제 · 상위 이름 변경까지 잡고, 판정이 순수 함수라 시험 가능, pane 수와 무관하게 등록 1개)

[Answer]: B (사용자 "나머지는 추천대로" 응답)

### 성능 (Performance)

## Question 4
필터 대안 (NFR-03 필터 행: 판정이 UI 스레드에서 불리고 1만 항목에서 50ms 를 넘을 때만 적용) 의 구조는?

A) 작업 스레드 사전 계산
- pane 당 "현재 폴더 이름 목록" 1개를 작업 스레드 열거로 받아 보관 (위치가 바뀌면 버림)
- 필터 문자열이 바뀌면 작업 스레드가 통과 항목 집합 (항목 PIDL 마지막 구간 바이트의 해시 집합) 을 계산 (key `Filter(pane)`, 대체 · 세대 규칙)
- 결과 도착 때 `ApplyFilter`, 계산 중에는 이전 필터 결과 유지
- UI 스레드 판정 = 집합 조회만. 집합에 없는 새 항목 (이후 생성) 은 그 항목만 `name_matches` 로 직접 판정

B) UI 스레드에서 판정하되 항목별 `fold_case` 이름을 캐시해 비교 비용만 줄임 (구조 단순, 1만 항목 순회 자체는 남음)

C) 대안 없이 필터 지연을 300ms 로 늘림

X) Other (please describe after [Answer]: tag below)

**추천**: A (UI 스레드 비용이 항목 수와 무관해짐, U1 작업 큐 · 세대 규칙 재사용. 실측에서 기준을 넘을 때만 만드는 조건부 구성)

[Answer]: A (사용자 "나머지는 추천대로" 응답)

## Question 5
`--measure-folder` 측정 지점 (NFR-02 · 03 · 04 · 06) 은 어떻게 심습니까?

A) 측정 모드에서만 켜지는 관찰자
- U1 `StartupObserver` 와 같은 방식의 `FolderObserver`
- 기록 지점:
  - 이동 호출
  - 이동 완료 이벤트
  - 보기 항목 수가 처음 0 보다 커진 시점: 측정 중에만 5ms 타이머로 항목 수 확인
  - 그 뒤 그릴 창이 남지 않은 첫 시점
  - `EnumDone`
  - 필터 적용 · 결과 반영
  - 완성 목록 표시
  - 메모리
- 일반 실행에서는 관찰자 없음 (비용 0)

B) 항상 켜진 계측: 이동마다 시간을 재 상태 표시줄 · debug 로그에 표시 (측정 모드는 결과만 모음)

C) 외부 관찰: 별도 측정 프로세스가 UI Automation 으로 창을 관찰 (앱 코드 변경 최소, 정밀도 낮음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (U1 측정 구조와 같음, 일반 실행에 영향 없음, 기준 시각을 앱 안에서 정확히 기록)

[Answer]: A (사용자 "나머지는 추천대로" 응답)

### 논리 컴포넌트 (Logical Components)

## Question 6
교체된 기본 보기의 해제 순서 (BR-N-47, NFR-04 해제 비용 행) 는?

A) 정해진 순서 + 실측으로 설계 결정 (실행 중 자동 전환 없음)
- 새 보기를 만들어 목적지로 이동을 시작한 뒤, 다음 메시지 차례에 해제 계획 (`retire_plan`) 계산
- 해제 대상 1개씩, 메시지 1회에 1개: 이벤트 수신 해제 → (이미 숨김) → 보기 파괴 → COM 참조 해제
- 단계별 QPC + Warn 로그
- 실측에서 50ms 를 넘으면 설계를 상한 없음 + 배너 (FD Q12-B) 로 바꿈

B) A + 실행 중 자동 후퇴: 해제 1회가 50ms 를 넘으면 그 세션 동안 상한을 끄고 배너로 전환

C) 파괴를 미룸: 상한을 넘은 보기는 이벤트 수신만 해제하고 숨긴 채 두었다가, 그 보기의 이동이 끝날 때 파괴 (UI 정지 위험 없음, 메모리는 남음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (NFR Requirements 결정 (실측 후 설계 확정) 과 일치, 실행 중 분기 없음. `retire_plan` 은 Windows 타입 없는 순수 함수로 두어 `proptest` 위치 결정 (미결) 과 무관하게 시험 가능)

[Answer]: A (사용자 "나머지는 추천대로" 응답)

## Question 7
문자열 표 (C-10, BR-N-57) 와 한글 리터럴 검사 시험 (BR-N-59) 의 위치 · 방식은?

A) 문자열 표와 시험 모두 `winder-core`
- 위치: `winder-core/src/strings/mod.rs` (`StrKey` · `text` · `text_with`) + `strings/ko.rs` (match 표만)
- 검사 시험: `winder-core/tests/ui_strings.rs`
  - 4 crate `src` 를 표준 라이브러리로 읽음
  - 간단한 토큰 분석으로 문자열 리터럴 (일반 · raw · 여러 줄) 만 골라 한글 (완성형 · 자모) 검사
  - 허용 = 표 파일 · 시험 코드 · 주석 · 로그 기록 호출 인수 (U1 Logger 호출 이름 목록으로 판별)

B) A 와 같지만 검사를 줄 단위 정규식으로 (단순, raw 문자열 · 여러 줄 문자열 · 주석 안 따옴표에서 오탐 · 누락 가능)

C) A 의 검사 시험만 `winder-app/tests/` 에 둠 (앱 crate 가 모든 crate 를 의존해 위치가 자연스러움)

X) Other (please describe after [Answer]: tag below)

**추천**: A (토큰 분석이라 오탐 · 누락이 적음, `winder-core` 는 외부 의존 없이 표준 라이브러리만으로 가능, 문자열 표 옆에 검사가 있어 관리 쉬움)

[Answer]: A (사용자 "나머지는 추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| U1 패턴 재사용 | 오류 경계 · 재시도 없음 · 작업 단위 격리 · 우선순위 2단 큐 · 같은 대상 대체 · 적응형 묶음 · 지연 초기화 · UI 감시 · 결과 전달 8ms 예산은 U2 의 모든 새 작업 (해석 · 열거 · 검색 · 상위 찾기 · 완성 · 메뉴) 에 그대로 적용, 새 key 는 모두 High | U1 nfr-design-patterns |
| 새 COM 콜백 경계 | 보기 필터 · 기본 동작 가로채기 · `EnumDone` 수신 · 셸 변경 알림 처리 진입점 = `guard_callback` (패닉 → `E_FAIL` + Error 로그, 기능만 실패) | NFR-08, BR-F-11 |
| 색인 확인 대상 | 범위가 파일 시스템 경로일 때만 색인 범위 확인, 가상 위치 (내 PC 등) 는 확인 생략 (배너 없음, Windows 가 범위 결정) | BR-N-31 · 33 |
| `EnumDone` 연결 | 보기가 새 폴더 보기를 만들 때마다 이전 연결을 끊고 새 보기에 다시 연결 (교체 보기는 해제 순서에서 먼저 끊음) | NFR-02 측정, Q6 |
| 표시 옵션 반영 | `WM_SETTINGCHANGE` 를 100ms 묶어 1회만 읽고 반영 (Windows 가 여러 번 방송하는 경우 대비) | BR-N-26, NFR-03 |
| Ctrl+N 인수 | 파싱 이름을 큰따옴표로 감싸 명령줄 1개 인수로 전달 (Windows 파일 이름에는 `"` 가 올 수 없어 깨지지 않음), 새 프로세스는 U1 명령줄 해석 그대로 | BR-N-54, 보안 |
| 새 논리 컴포넌트 번호 | U1 LC-01 ~ 14 에 이어 LC-15 부터 (자동 완성 문 · 필터 사전 계산 (조건부) · 교체 보기 해제기 · 검색 준비 · 위치 감시기 · 폴더 측정 관찰자 · 문자열 표) | U1 logical-components |
| `proptest` 위치 | 미결 (사용자 결정 대기). 순수 함수는 Windows 타입 없이 작성해 어느 crate 에서도 속성 시험 가능하게 유지 | NFR Requirements 보고 |
