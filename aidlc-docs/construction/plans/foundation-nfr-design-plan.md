# NFR Design 계획 - U1 foundation

## 1. 입력

- `aidlc-docs/construction/foundation/nfr-requirements/` (nfr-requirements.md, tech-stack-decisions.md)
- `aidlc-docs/construction/foundation/functional-design/` (BR-F-01 ~ BR-F-74, 흐름 · 엔티티)
- `aidlc-docs/inception/application-design/` (C-01 ~ C-34, 스레드 모델: UI STA + STA 작업 스레드 min(4, 코어 수), 비동기 runtime 없음)

## 2. 범주별 해당 여부

| 범주 | 해당 | 근거 |
| --- | --- | --- |
| 복원력 (Resilience) | 해당 | NFR-07 · 08 · 10 · 14 (오류 경계, 로그, Win+E 원복) |
| 확장성 (Scalability) | 일부 | 서버 부하 없음. 대상 = 폴더 항목 수 (NFR-02) · 작업 큐 크기 |
| 성능 (Performance) | 해당 | NFR-01 ~ 04, 06 |
| 보안 (Security) | 일부 | Security 확장 사용 안 함. NFR-13 (HKCU 만 · 네트워크 없음) + portable exe 의 DLL 로딩 위험 |
| 논리 컴포넌트 (Logical Components) | 해당 | 작업 큐 · 스레드 간 전달 · 로그 잠금 · 아이콘 캐시 |

## 3. 실행 체크리스트

- [x] Step 1: NFR Requirements 분석 (위 2절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/foundation/nfr-design/nfr-design-patterns.md` 작성 (NFR 별 패턴)
- [x] Step 5: `aidlc-docs/construction/foundation/nfr-design/logical-components.md` 작성 (논리 컴포넌트 · 연동)
- [x] Step 6: nfr-requirements 항목별 대응 패턴 누락 확인 (ND-1)

## 4. 질문

- 각 `[Answer]:` 뒤에 선택지 문자 기입. 추천 = (추천) 표시. 전부 추천대로면 "추천대로" 한 마디도 가능
- 모든 추천안은 새 crate 추가 없음

### 복원력 (Resilience)

#### Q1. 같은 기능의 반복 오류 (셸 확장 · COM 콜백)

A) 오류마다 그 호출만 실패 처리 + Error 로그. 자동 차단 없음 (U1 은 오류 관찰이 목적) (추천)
B) 차단기 (circuit breaker): 같은 기능이 60초 안에 3회 패닉 · 실패하면 이번 세션 동안 그 기능을 끄고 안내
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q2. 작업 스레드 안의 패닉

A) 작업 단위로 `catch_unwind` → `TaskOutcome::Failed` 로 돌려주고 스레드는 계속 사용. 스레드 자체가 끝나면 감시 후 다시 생성 (추천)
B) 스레드 종료를 허용하고 남은 스레드로만 운영
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q3. 실패한 작업 재시도 (열거 · 휴지통 복원)

A) 자동 재시도 없음. 실패 표시 후 사용자가 다시 실행 (느린 네트워크 경로에서 재시도가 지연을 키우는 것 방지) (추천)
B) 1회 자동 재시도 (500ms 후)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q4. 로그 쓰기 실패 (디스크 가득 · 권한 · 파일 잠김)

A) 로그 실패는 앱 동작에 영향 없음: 그 줄은 `OutputDebugStringW` 로만 남기고 계속. 연속 실패 시 30초 동안 파일 쓰기 시도 중단 (추천)
B) 실패 시 매번 재시도 (I/O 지연이 UI 로 번질 위험)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

### 확장성 (Scalability)

#### Q5. 작업 큐 한도

A) 높은 우선순위 큐 = 한도 없음 (사용자 조작 결과라 버리면 안 됨), 낮은 우선순위 큐 (썸네일 등) = 512개 한도, 넘으면 가장 오래된 것부터 버림 (화면 밖으로 지나간 요청). 같은 `TaskKey` 새 제출 시 이전 대기 작업은 큐에서 바로 제거 (추천)
B) 두 큐 모두 한도 없음
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q6. 열거 결과 묶음 크기 (NFR-02 첫 화면 200ms)

A) 첫 묶음 = 100개 또는 50ms 중 먼저 도달, 이후 묶음 = 1,000개 또는 100ms 중 먼저 도달 (첫 화면 빠르게 + UI 반영 횟수 억제) (추천)
B) 고정 500개 묶음
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

### 성능 (Performance)

#### Q7. 시작 시 초기화 순서 (NFR-01 300ms)

A) 첫 프레임 전: 창 · 기본 보기 · 폴더 트리 생성. 첫 프레임 후로 미룸: Direct2D · DirectWrite 팩터리 (칼럼뷰 시험 첫 전환 시), Win+E 상태 확인, 작업 스레드 2 ~ 4번째. TV-04 미달 시 기본 보기 · 트리도 첫 프레임 뒤로 이동 (추천)
B) 처음부터 첫 프레임에는 빈 창만 그리고 나머지 전부 첫 프레임 뒤 생성 (화면은 빨리 뜨지만 내용이 잠깐 빈 상태)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q8. 칼럼뷰 시험 패널 렌더링 방식

A) `ID2D1HwndRenderTarget` (단순, 장치 손실 시 대상만 다시 생성). `RenderContext` (C-34) 뒤에 숨겨 U4 에서 필요하면 DXGI 스왑 체인 방식으로 교체 (추천)
B) 처음부터 D3D11 + DXGI flip 스왑 체인 + `ID2D1DeviceContext` (현대적, 크기 조절 · 합성 효율 좋음, 코드 · 장치 손실 처리 복잡)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q9. 아이콘 캐시

A) 시스템 이미지 목록 인덱스 (`SHGetFileInfo`, 작업 스레드에서 조회) → Direct2D 비트맵은 인덱스 · 크기 · DPI 키로 LRU 512개 캐시. 확장자 같은 일반 파일은 인덱스 공유로 조회 최소화 (추천)
B) 항목마다 아이콘 조회 · 캐시 없음
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q10. UI 스레드 작업 시간 감시 (NFR-03)

A) 메시지 루프에서 메시지마다 `QueryPerformanceCounter` 로 처리 시간 측정 (항상 켬, 비용 미미). 50ms 초과 시 Warn 로그 (메시지 종류 · 시간), 최대값은 상태 · 검증 보고서에 사용 (추천)
B) debug 빌드에서만 측정
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

### 보안 (Security, NFR-13 범위)

#### Q11. portable exe 의 DLL 로딩 · 레지스트리 쓰기 보호

A) 시작 직후 `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` 로 exe 폴더 (예: 다운로드 폴더) 의 가짜 DLL 로딩 차단. 레지스트리 키 경로는 코드 상수만 사용, 등록할 exe 경로는 `GetModuleFileNameW` 결과를 따옴표로 감싸서 기록 (추천)
B) 레지스트리 보호만 (DLL 검색 경로 기본값 유지)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

### 논리 컴포넌트 (Logical Components)

#### Q12. 작업 스레드 → UI 스레드 결과 전달

A) 결과를 공유 큐 (`Mutex<VecDeque>`) 에 넣고 창에 `PostMessage(WM_APP_TASK)` 1회 알림 (이미 알림이 대기 중이면 생략). UI 스레드는 한 번에 최대 8ms 분량만 처리하고 남으면 다시 알림 (NFR-03 보호) (추천)
B) 결과마다 `PostMessage` 로 개별 전달 (메시지 큐 폭주 위험)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)

#### Q13. 여러 프로세스의 로그 파일 순환 잠금

A) 이름 있는 뮤텍스 `Local\Winder.LogRotate` (현재 로그온 세션 범위). 줄 쓰기는 `FILE_APPEND_DATA` 한 번의 `WriteFile` 로 원자적 추가, 순환 시에만 뮤텍스 획득 (추천)
B) 로그 파일 자체 잠금 (`LockFileEx`) 으로 매 줄 쓰기마다 잠금
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:35:03Z)
