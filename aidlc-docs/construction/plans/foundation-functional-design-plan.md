# Functional Design 계획 - U1 foundation

## 입력
- `aidlc-docs/inception/application-design/unit-of-work.md` (U1 정의)
- `aidlc-docs/inception/application-design/unit-of-work-story-map.md` (U1: US-21, US-31, US-32, US-34 완성 / US-20 엔진, US-33 측정 기반, US-05 · US-07 휴지통 검증, US-13 칼럼뷰 기초, US-25 테마 감지)
- `aidlc-docs/inception/application-design/application-design.md` (TV-01 ~ TV-06)

## unit 범위 요약
- 프로세스 시작 순서 · OS 확인 · 오류 경계 · 패닉 정책 · 로그 · 작업 스레드 (취소 · 지연 감지 · 늦은 결과 폐기)
- Win+E 연결 엔진 (켜기 · 끄기 · 백업 · 원복 · 상태 진단)
- 휴지통 삭제 · 복원, 시스템 테마 감지
- 기술 검증 TV-01 ~ TV-06 시나리오 · 판정 기준

## 실행 체크리스트

### Part 1 - Planning
- [x] unit 맥락 분석
- [x] 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (6개 모두 A, 모호함 없음)

### Part 2 - Generation
- [x] Step 1: domain-entities.md - Command · Effect 골격, AppError, TaskHandle · 세대 번호, LogRecord, WinEState · 백업, OsInfo, ThemeInfo, CompletedOp (휴지통 범위)
- [x] Step 2: business-rules.md - 시작 순서 규칙, OS 판정, 오류 분류 · 패닉 정책, 로그 순환, 작업 취소 · 지연 · 늦은 결과 폐기, Win+E 켜기 · 끄기 · 상태 판정, 휴지통 삭제 · 복원, 테마 판정
- [x] Step 3: business-logic-model.md - 시작 흐름, Win+E 흐름, 작업 흐름, 기술 검증 시나리오 (TV-01 ~ TV-06) · 판정 · 보고 형식
- [x] Step 4: frontend-components.md - U1 화면 구성 (최소 창, 검증용 메뉴, 칼럼뷰 기초 패널)
- [x] Step 5: 테스트 가능한 속성 (PBT-01, 부분 적용 모드에서 권고) 식별 섹션 작성
- [x] Step 6: U1 스토리 AC 반영 점검

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요

## Question 1
U1 이 끝났을 때 앱 화면은 어떻게 보입니까?

A) 최소 실제 창 - 폴더 트리 + 기본 보기 1개 (내 PC 에서 시작) + 칼럼뷰 기초 패널 전환 버튼. 기술 검증 실행 · 결과 확인용 "검증" 메뉴는 debug 빌드에만 표시

B) 검증 전용 창 - 실제 탐색 화면 없이 검증 버튼 · 결과 표시만 (실제 창은 U2 부터)

X) Other (please describe after [Answer]: tag below)

**추천**: A (U1 결과물로 실제 동작을 바로 보고, 콜드 스타트 측정 (TV-04) 도 실제 창 기준으로 해야 의미 있음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 2
Win+E 연결을 켤 때 "변경 전 레지스트리 값" 백업은 어디에 저장합니까?

A) HKCU\Software\Winder 아래 레지스트리 값 - 설정 파일이 지워지거나 손상돼도 원복 가능, 레지스트리 변경과 백업이 한곳에

B) `%APPDATA%\Winder` 아래 파일

X) Other (please describe after [Answer]: tag below)

**추천**: A (원복 정확성 (NFR-14) 이 설정 파일 상태에 좌우되지 않음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 3 [중요]
Win+E 연결을 켠 뒤 `winder.exe` 위치가 바뀌면 (portable 이라 폴더 이동 · 개발 중 debug / release 빌드 전환) 어떻게 합니까?

A) 자동 수정 안 함 - 설정 화면 · 시작 시 1회 안내로 "연결된 경로와 현재 실행 파일이 다름" 표시, 사용자가 다시 켜기로 갱신. 여러 복사본이 서로 연결을 빼앗는 일 없음

B) 연결이 켜져 있으면 실행할 때마다 현재 실행 파일 경로로 자동 갱신 (debug / release 를 번갈아 실행하면 연결 대상이 계속 바뀜)

X) Other (please describe after [Answer]: tag below)

**추천**: A (개발 중 빌드가 여러 개라 B 는 혼란, 시스템 변경은 사용자 동작으로만)

[Answer]: A (사용자 답변: "경로 다름 안내만 해주고 응. 좋아")

## Question 4
release 빌드의 로그 기록 수준은?

A) 오류 · 경고 · 패닉 + 시작 요약 1줄 (단계별 시작 소요 시간, 성능 회귀 확인용). debug 빌드는 상세 정보까지

B) 오류 · 패닉만

C) 모든 수준 (상세 정보 포함)

X) Other (please describe after [Answer]: tag below)

**추천**: A (원인 추적 (NFR-10) + 시작 시간 회귀 확인 (Q6-A 완료 기준) 에 필요, 로그 양은 적음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 5
시작 중 필수 기능 생성이 실패하면 (COM 초기화 실패, 기본 보기 `IExplorerBrowser` 생성 실패 등) 어떻게 합니까?

A) 오류 안내창 (원인 요약 + 로그 파일 위치) 표시 후 종료

B) 가능한 기능만으로 계속 실행 (예: 기본 보기 실패 시 칼럼뷰만으로)

X) Other (please describe after [Answer]: tag below)

**추천**: A (불완전한 상태로 파일을 다루지 않는 것이 안정성에 유리, 원인 파악은 로그로)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 6 [중요]
오류 경계 밖 (예: UI 스레드의 앱 자체 로직) 에서 패닉이 나면?

A) 기록 → (U6 이후) 세션 즉시 저장 → "문제가 발생해 이 창을 닫습니다" 안내 → 종료. 다시 실행하면 세션 복원 제안. 상태가 어긋난 채로 계속 실행하지 않음

B) 기록만 하고 가능한 한 계속 실행

X) Other (please describe after [Answer]: tag below)

**추천**: A (파일 탐색기에서 어긋난 상태로 계속 파일을 다루는 것이 더 위험, 창마다 프로세스라 다른 창은 영향 없음)

[Answer]: A (사용자 "다 추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 작업 스레드 수 | 기본 4개 (논리 코어가 4개 미만이면 코어 수), 열거 · 썸네일이 서로를 막지 않도록 작업 종류별 우선순위 2단계 | NFR-03, NFR-06 |
| 늦은 결과 폐기 | pane 마다 작업 세대 번호, 새 작업 제출 시 세대 +1, 결과의 세대가 현재와 다르면 버림 | services.md 느린 경로 |
| 패닉 처리 방식 | Cargo 패닉 전략 = unwind (오류 경계에서 포착 가능하게) | NFR-08 |
| OS 판정 | build 22621 미만이면 안내 후 종료 (AC-34-2) | NFR-12 |
| 로그 다중 프로세스 | 파일 추가 쓰기 + 줄 단위 1회 쓰기, 순환은 파일 잠금 획득한 프로세스만 수행 | AC-32-3 |
