# NFR Design 계획 - U6 settings-session

## 입력
- `settings-session/functional-design/`, `settings-session/nfr-requirements/`
- U1 작업 스레드 (TaskRunner) · 배너 · 로그, U2 폴더 측정 관찰자, U5 pane 대기열 · `LayoutModel`

## 실행 체크리스트
- [x] NFR 요구 분석
- [x] 계획 · 질문 작성 (이 파일)
- [x] 답변 수집 (3개 모두 추천값, 사용자 일괄 위임 2026-12-10T14:48:49Z)
- [x] nfr-design-patterns.md 작성
- [x] logical-components.md 작성

## Question 1
세션 · 설정 파일 쓰기 스레드는?

A) U1 TaskRunner 의 파일 작업 줄 (기존 작업 스레드) 에 `SaveFile` 작업으로 넣음. 같은 파일 쓰기는 최신 1건만 남김 (앞선 대기 작업 버림)
B) 전용 저장 스레드 1개 추가
X) Other (please describe after [Answer]: tag below)

**추천**: A (스레드 수 유지, 쓰기 빈도 낮음)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 2
2초 지연 저장 타이머는?

A) 세션 변경 때만 1회성 타이머 (`SetTimer` 2 s, 이미 있으면 유지) → 만료 때 저장 판단. 변경이 없으면 타이머 없음 (유휴 CPU 0)
B) 1 s 주기 타이머 상시
X) Other (please describe after [Answer]: tag below)

**추천**: A (유휴 깨움 없음, NFR-04 · 배터리)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 3
주인 없는 세션 판정은?

A) 파일 이름 `<pid>-<시작 ms>` → `OpenProcess` 실패 = 없음, 성공이면 `GetProcessTimes` 생성 시각 (ms) 과 비교해 다르면 없음 (pid 재사용). 판정 · 읽기 = 첫 프레임 뒤 작업 스레드
B) 잠금 파일 (프로세스가 열어 둔 핸들) 로 판정
X) Other (please describe after [Answer]: tag below)

**추천**: A (잠금 파일은 강제 종료 뒤 해제 시점이 OS 에 달림, A 는 단순)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)
