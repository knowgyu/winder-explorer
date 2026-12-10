# NFR Requirements 계획 - U6 settings-session

## 입력
- `aidlc-docs/construction/settings-session/functional-design/` (BR-G-01 ~ 54, P-G1 ~ G4)
- `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-09, NFR-10, NFR-13, NFR-14, NFR-17, NFR-18, 회귀 NFR-01 · 03 · 04)
- U1 `tech-stack-decisions.md` ("U6 에서 질문할 crate: TOML 처리"), U1 ~ U5 측정 · 검사 도구

## 실행 체크리스트
- [x] Functional Design 분석
- [x] 계획 · 질문 작성 (이 파일)
- [x] 답변 수집 (4개 모두 추천값, 사용자 일괄 위임 2026-12-10T14:48:49Z)
- [x] nfr-requirements.md 작성
- [x] tech-stack-decisions.md 작성

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재. 이번 unit 은 사용자 일괄 위임으로 모두 추천값

## Question 1 [중요]
TOML 읽기 · 쓰기 구현은?

A) crate 추가 없이 core 에 작은 TOML 부분 집합 읽기 · 쓰기 (표 `[a]` · 표 배열 `[[keys]]` · 문자열 · 정수 · 실수 · bool · 한 줄 배열, 주석). 부분 집합 밖 문법 = 그 줄이 속한 항목만 읽지 못함 (BR-G-03)
B) `toml` + `serde` crate 추가 (패키지 추가 승인 필요)
X) Other (please describe after [Answer]: tag below)

**추천**: A (설정 구조가 얕고 항목 수가 적음, 지금까지 새 crate 0개 원칙 유지, CLAUDE.md "패키지 추가는 먼저 질문" 을 피함, 항목 단위 손상 대체가 직접 구현에서 더 쉬움)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 2
설정 · 세션 저장 시간 기준은?

A) 설정 · 세션 파일 1개 원자 저장 = 작업 스레드 (UI 차단 0), 끝까지 ≤ 50 ms (이 PC, 로컬 SSD). 시작 때 설정 읽기 = UI 스레드 ≤ 5 ms (첫 프레임 회귀 ≤ +10 ms)
B) 기준 없이 기록만
X) Other (please describe after [Answer]: tag below)

**추천**: A (NFR-01 첫 프레임 300 ms 회귀 보호, NFR-09 2초 안 저장)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 3
세션 2초 저장 (NFR-09) 확인 방법은?

A) 측정 시나리오 `session`: 이동 1회 → 세션 파일 수정 시각 · 내용 확인, 2.0 s + 저장 시간 안 반영 10회 (release). 쓰기 실패 주입 (debug 주입 지점 `SessionFault::FailWrite`) = 이전 파일 그대로 (예시 시험 + 검증 TV-09)
B) 수동 확인만
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-23-3 성능 · AC-23-4 자동)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 4
비정상 종료 복원 확인 범위는?

A) 자동 = 주인 없는 세션 판정 (core 예시 · 속성 시험), `--restore <파일>` 으로 창 상태 복원 (검증 TV-09). 실제 강제 종료 · 재부팅 → 다시 실행 → 배너 [복원] = Build and Test 사용자 확인
B) 검증 도구가 자기 창을 강제 종료하고 다시 실행까지 자동
X) Other (please describe after [Answer]: tag below)

**추천**: A (강제 종료 자동화는 측정 PC 의 다른 Winder 창 세션을 건드릴 위험, 판정 · 적용 로직은 자동으로 충분히 확인)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## AI 판단 항목 (질문 없음)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 속성 시험 | P-G1 ~ G4, `proptest` (U1 설정 그대로), 생성기 = `tests/common/mod.rs` | NFR-17 |
| 파일 접근 | 설정 · 세션 · 백업 파일만, `%APPDATA%\Winder` · `%LOCALAPPDATA%\Winder\sessions` 밖 쓰기 없음 | NFR-13 |
| 전파 메시지 | `RegisterWindowMessageW` + `PostMessageW(HWND_BROADCAST)` (블록 없음) | NFR-03 |
| 보안 | Security Baseline 사용 안 함 (기존 결정), 설정 파일 경로 · 키 이름 검증 (경로 이동 문자 거부) | requirements 7절 |
