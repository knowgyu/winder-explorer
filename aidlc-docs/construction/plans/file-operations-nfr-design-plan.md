# NFR Design 계획 - U3 file-operations

## 1. 입력

- `aidlc-docs/construction/file-operations/nfr-requirements/` (nfr-requirements.md, tech-stack-decisions.md)
- `aidlc-docs/construction/file-operations/functional-design/` (BR-O-01 ~ 42, 흐름 1 ~ 9, 엔티티, 속성 P-01 ~ P-05)
- U1 · U2 NFR Design (다시 묻지 않고 재사용): `foundation/nfr-design/` · `navigation/nfr-design/` 의 `nfr-design-patterns.md` · `logical-components.md`

| 재사용 | 내용 |
| --- | --- |
| 작업 큐 · 실행 | LC-01 TaskQueue (같은 key 대체, `Op(n)` 고유 key), LC-02 WorkerPool (STA, 보기 작업), LC-03 WorkerSupervisor (보기 작업 막힘 교체. 조작 스레드는 대상 아님, NFR-06 행) |
| 결과 전달 | LC-04 ResultMailbox (`WM_APP_TASK` 1회 알림, 8ms 예산), 세대 번호 폐기 (`reduce`) |
| 오류 처리 | LC-05 ErrorBoundary (`guard` · `guard_callback`), 재시도 없음 (Fail fast), 차단기 없음 |
| 감시 · 측정 | LC-06 UiWatchdog (50ms Warn, 시나리오 최대값), LC-12 Metrics, LC-20 FolderMetrics (관찰자 · CSV 구조), `ResponsivenessProbe` |
| 로그 · 문자열 | LC-07 Logger, LC-21 Strings |
| 드라이브 판정 | LC-22 DriveKindTable (로컬 · 원격 · 알 수 없음, 작업 스레드 조회 · UI 는 읽기만) |
| 보안 · 검사 | DLL 검색 경로 고정, asInvoker, 레지스트리 쓰기 = U1 모듈만, 네트워크 API 없음, `check.ps1` 의 `check:worker-module` · 허용 표시 방식 |

## 2. 범주별 해당 여부

| 범주 | 해당 | 근거 · 질문 |
| --- | --- | --- |
| 복원력 (Resilience) | 해당 | NFR-08 (진행 알림 · 드롭 대상 · 메뉴 콜백), NFR-11 (콜백 오류가 조작을 끊지 않음), NFR-06 (조작별 스레드 격리), 창을 닫은 뒤 작업 유지, 실행 취소 대체 경로. 질문 Q1 · Q2 · Q4 |
| 확장성 (Scalability) | 일부, 질문 없음 | 서버 · 사용자 부하 없음 (U1 판단 그대로). 동시 조작 수 = 상한 없음으로 NFR Requirements Q3-A 확정 (스레드는 조작이 끝나면 종료, 8건 초과 Warn). 조작 항목 수 (1만 개) 처리는 Windows 엔진. 늘어나는 자료구조 = 진행 중 조작 집합 · `created` 목록뿐이고 조작 수 · 항목 수에 비례해 끝나면 사라짐 |
| 성능 (Performance) | 해당 | 클립보드 대안 (조건부, AI 판단), 드래그 중 드롭 대상 처리 (Q3), 측정 도구 (Q5) |
| 보안 (Security) | 일부, 질문 없음 | 새 위협 없음: 레지스트리 쓰기 없음 (휴지통 확인 설정 = `SHGetSetSettings` 읽기), Winder 의 권한 상승 요청 없음, 외부 통신 없음, 다른 앱의 클립보드 · 드롭 데이터는 Winder 가 해석하지 않고 셸에 그대로 넘김, 메뉴 동사 실행은 셸 (탐색기와 같은 신뢰 경계). 데이터 안전용 파일 API 금지 규칙 위치만 Q6. 네트워크 드롭 대상 범위는 Q3 |
| 논리 컴포넌트 (Logical Components) | 해당 | 조작 실행기 · 진행 알림 · 프로세스 유지 · 드롭 대상 · 실행 취소 경로 · 조작 측정 · 검사 규칙. 질문 Q1 ~ Q6 |

## 3. 실행 체크리스트

- [x] Step 1: NFR Requirements 분석 (위 1 · 2절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/file-operations/nfr-design/nfr-design-patterns.md` 작성 (U3 NFR 별 패턴, U1 · U2 패턴은 참조만)
- [x] Step 5: `aidlc-docs/construction/file-operations/nfr-design/logical-components.md` 작성 (U3 신설 논리 컴포넌트 · 상호작용 흐름 · U1 · U2 LC 연동)
- [x] Step 6: nfr-requirements 항목별 대응 패턴 누락 확인 (누락 없음, nfr-design-patterns.md 6절)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 전부 추천대로면 "추천대로" 한 마디도 가능. 모든 선택지는 새 crate 없음

### 복원력 (Resilience)

## Question 1
조작별 전용 STA 스레드 (BR-O-33, 동시 실행) 와 진행 알림 (`IFileOperationProgressSink`) 의 구조는?

A) 조작마다 새 스레드 (요청 시 생성 · 끝나면 종료)
- 스레드: 생성 → STA 초기화 → `IFileOperation` 준비 (플래그 = core `flags_for`, 부모 창 = 주 창) → `PerformOperations` (Windows 가 진행률 창 · 대화상자의 메시지 처리) → 결과를 LC-04 로 전달 → COM 해제 → 종료
- 진행 알림: 조작마다 1개, 새 항목 (`Post*Item`) 을 모으기만 함. 콜백 진입점 = 오류 경계, 패닉 · 오류 시 성공을 반환해 조작은 계속 + Warn (NFR-11 Q6-A, U2 의 "기능만 실패" 와 다름)
- 붙여넣기 (셸 드롭 위임) 도 같은 스레드 구조
- 스레드 목록 = 진행 중 조작 집계 (`ActiveOps.winder`) 와 같은 생명 주기, 8건 초과 Warn
- `winder-shell` 파일 조작 모듈 1곳 (`check:worker-module`)

B) 조작 스레드를 미리 2개 만들어 재사용, 모자라면 늘리고 30초 쉬면 줄임 (스레드 생성 비용 절약, 관리 복잡도 증가)

C) 기존 보기 작업 풀 (LC-02, 최대 4) 에서 실행 (긴 복사가 보기 작업 스레드를 점유해 탐색이 늦어짐, BR-O-33 위반)

X) Other (please describe after [Answer]: tag below)

**추천**: A (스레드 생성 비용 (수 ms) 은 파일 조작 시간에 비해 무시할 만함, 끝나면 남는 스레드 0개 (NFR-03 동시 조작 기준) 를 구조로 보장)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 2 [중요]
창을 닫은 뒤 작업이 끝날 때까지 프로세스를 유지하는 구조 (BR-O-37 · 38, NFR 숨김 프로세스 행: 마지막 작업 끝 → 종료 ≤ 2s) 는?

A) 시작 때 등록 + 짧은 확인 대기
- 프로세스 참조 객체 (원자적 참조 수, `IUnknown` 만 구현) 를 첫 프레임 뒤 지연 단계 (LC-08) 에서 셸에 등록 (`SHSetInstanceExplorer`)
- 참조 수 변화는 어느 스레드에서든 UI 스레드로 메시지 전달 → `ShellRefsChanged`
- 종료 판정: 닫는 중 + Winder 조작 0 + 셸 참조 0 이 500ms 동안 유지되면 종료 (셸이 단계 사이에 참조를 잠깐 놓았다 다시 잡는 경우 대비)
- 종료 직전 클립보드 내용 확정 (`OleFlushClipboard`, Winder 가 복사한 데이터가 종료 뒤에도 붙여넣기 가능)
- 셸 참조만 30분 남으면 Warn 1회 (종료하지 않음)

B) 창을 닫을 때만 등록 (그 전에 시작된 기본 보기 작업의 참조는 못 잡음)

C) A 와 같지만 확인 대기 없이 0 이 되는 즉시 종료 (단계 사이 순간적인 0 에서 작업이 끊길 위험)

X) Other (please describe after [Answer]: tag below)

**추천**: A (닫기 전에 시작된 기본 보기 복사까지 보호, 500ms 대기로도 종료 ≤ 2s 기준 안. 클립보드 확정은 탐색기와 달리 프로세스가 끝나는 Winder 에 필요한 보완)

[Answer]: A (사용자 "다 추천대로" 응답)

### 성능 (Performance)

## Question 3 [중요]
Winder 화면 (breadcrumb 구간, 폴더 트리 기본 기능이 없을 때) 의 드롭 대상 등록 · 네트워크 제외 범위 (NFR-03 예외 확장, Q7-A "알려진 원격 드라이브는 제외") 는?

A) 원격 위치는 Winder 화면 드롭 대상에서 모두 제외
- 화면 창마다 드롭 대상 1개 등록, 좌표 → 구간 → 대상 폴더 판별
- 대상 폴더가 UNC 이거나 드라이브 종류 표 (LC-22) 에서 원격 · 알 수 없음이면 셸 드롭 처리를 얻지 않고 "효과 없음"
- 로컬 대상의 셸 드롭 처리는 그 구간에 들어올 때 1회 얻고 떠나거나 놓을 때 해제
- 네트워크 폴더로의 드롭은 기본 보기 (기본 기능) 에서 그대로 가능

B) 원격 드라이브도 허용, 드라이브 종류 표에서 "연결 끊김" 으로 확인된 드라이브만 제외 (응답 없는 서버는 미리 알 수 없어 UI 정지 가능)

C) 원격까지 허용하되 대상 폴더 도달성을 작업 스레드에서 먼저 확인 (300ms 넘으면 효과 없음). 드래그 중 비동기 판정 · 상태 관리 추가

X) Other (please describe after [Answer]: tag below)

**추천**: A (U2 자동 완성 결정 ("네트워크는 하지 않음, 로컬만") 과 같은 원칙, UI 정지 가능성을 구조로 제거. breadcrumb 드롭은 보조 기능이라 네트워크는 기본 보기로 충분)

[Answer]: A (사용자 "다 추천대로" 응답)

### 논리 컴포넌트 (Logical Components)

## Question 4
실행 취소 경로 (BR-O-20 · 22) 중 기본 보기가 아닌 화면의 대체 경로 (2) "숨긴 기본 보기에 Ctrl+Z 전달" 을 U3 에서 시험할 구조는? (실행 취소 기록은 사용자 세션 단위라 어느 기본 보기든 같은 기록을 되돌림)

A) 창당 숨긴 기본 보기 1개, 처음 필요할 때 생성
- 칼럼뷰 (U3 = debug 시험 패널) 에서 Ctrl+Z 가 (1) 공개 셸 명령 직접 호출로 안 될 때만 생성, 이후 창이 닫힐 때까지 유지
- 위치 = 그 화면의 현재 폴더로 이동해 둠 (되돌린 결과가 그 폴더에 보이게)
- 메모리 증가량을 기록 (NFR-04 원 조건에는 칼럼뷰를 쓰지 않으면 영향 없음)
- 경로 선택 = 순수 함수 `undo_route` + 확인 결과 (어느 방법이 통했는지) 를 설정 상수로

B) pane 마다 숨긴 기본 보기 1개 (U5 여러 pane 에서 메모리 n 배)

C) Ctrl+Z 마다 숨긴 기본 보기를 만들고 전달 후 파괴 (메모리 0, 매번 보기 생성 비용 수십 ~ 수백 ms)

X) Other (please describe after [Answer]: tag below)

**추천**: A (기록이 세션 공통이라 창당 1개로 충분, 칼럼뷰를 쓰지 않는 실행에는 비용 0 (지연 초기화 원칙). 결과는 U4 입력으로 넘김)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 5
U3 조작 측정 (`clipboard` · `longcopy` · `concurrent` · `drag` · `closewait`, NFR Requirements 8절) 을 어디에 둡니까?

A) 새 측정 모드 `--measure-ops <시나리오>` + `tools/measure-ops.ps1`
- 관찰자 · CSV 쓰기는 LC-20 구조 재사용 (공통 부분만 공유)
- 스크립트: 시험 파일 생성 (1GB · 1만 개 · zip, 디스크 여유 확인), 탐색기 비교 복사 (기록), `closewait` 의 프로세스 종료 시각 · 스레드 수 측정, 종료 코드 0 / 1 / 2
- `measure-folder` 는 그대로 (회귀 도구로 유지)

B) `--measure-folder` 에 시나리오 5개 추가, `measure-folder.ps1` 확장 (도구 1개, 대신 큰 시험 파일 준비 · 디스크 확인 · 외부 프로세스 관찰이 폴더 측정에 섞임)

C) debug 검증 메뉴 항목으로만 (release 판정 불가)

X) Other (please describe after [Answer]: tag below)

**추천**: A (시험 준비 (수 GB) 와 판정 항목이 폴더 측정과 달라 분리가 단순, U2 회귀 도구를 바꾸지 않음, 공통 관찰 구조는 재사용)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 6
데이터 안전 검사 (AC-04-5, tech-stack-decisions 4절: 파일 복사 · 이동 · 삭제 API 금지, `IFileOperation` 은 파일 조작 모듈에서만) 를 어디에 둡니까? (현재 `check.ps1` 은 `IFileOperation` · `CopyFile` 등을 "UI 쪽 금지" 로만 검사)

A) `check.ps1` 소스 검사 확장
- 전 crate 금지: `CopyFile*` · `MoveFile*` · `DeleteFile*` · `RemoveDirectory*` · `SHFileOperation*` · `std::fs::copy` · `fs::rename` · `fs::remove_*` (Winder 자체 파일 모듈 = 로그 · 이후 설정 · 세션 은 줄 단위 허용 표시 `check:allow-own-file`)
- `IFileOperation` · `PerformOperations` = 파일 머리 표시 `check:fileop-module` 이 있는 `winder-shell` 모듈에서만
- 기존 "UI 쪽 파일 I/O" 규칙은 그대로

B) std 함수는 clippy `disallowed-methods` (`clippy.toml`), Win32 이름은 `check.ps1` (검사가 두 곳에 나뉨)

C) `cargo test` 의 소스 훑기 시험 (U2 한글 리터럴 검사와 같은 방식)

X) Other (please describe after [Answer]: tag below)

**추천**: A (API 위치 규칙 = `check.ps1` 이라는 U2 분담 (NFR Requirements Q9-A) 과 일치, 기존 허용 표시 · 모듈 표시 방식 재사용, 한 곳에서 관리)

[Answer]: A (사용자 "다 추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| U1 · U2 패턴 재사용 | 오류 경계 · 재시도 없음 · 작업 단위 격리 · 결과 전달 8ms 예산 · 지연 초기화 · UI 감시는 U3 새 구성 요소에 그대로 적용. `FolderCaps` 조회는 U2 `Describe(PaneId)` 작업에 덧붙임 (새 key 없음) | U1 · U2 nfr-design-patterns |
| 클립보드 대안 (조건부) | 처음엔 UI 스레드에서 실행. 측정에서 50ms 를 넘을 때만 클립보드 전용 STA 스레드 1개 (메시지 루프 포함, 처음 필요할 때 생성 · 프로세스 끝까지 유지, 클립보드 소유 스레드 규약) 로 옮김. 형식 조회 · 변경 알림 수신은 UI 스레드 유지 (짧은 호출) | NFR Requirements Q1-A |
| 새 콜백 경계 | 진행 알림 = 패닉 · 오류 시 성공 반환 + Warn (조작 계속), 드롭 대상 = 패닉 시 "효과 없음" + Error 로그, 메뉴 = U1 방식 (메뉴 닫힘 + Warn), 클립보드 알림 = 무시 + Warn | NFR-08, NFR-11 Q6-A |
| 진행률 창 부모 | 부모 = 주 창. 창을 숨긴 뒤에도 진행률 창이 보이는지 Code Generation 에서 확인, 함께 숨으면 닫는 중에는 부모 없이 (바탕 화면) 표시 | BR-O-04 · 37 |
| 셸 메뉴 (Winder 화면) | UI 스레드 생성 · 실행, 생성 전 대기 커서, 하위 메뉴 메시지는 주 창 메시지 처리에서 `handle_menu_message` 로 전달, 앱 처리 동사는 `GCS_VERBW` 이름으로 판별 | BR-O-24 ~ 27, NFR-03 예외 |
| 드래그 시작 | `SHDoDragDrop` (드래그 이미지 · 안내 = 셸), UI 스레드 모달 루프 동안 LC-06 감시는 루프 안 메시지 기준으로 계속 | BR-O-30 |
| 새 논리 컴포넌트 번호 | U2 LC-23 에 이어 LC-24 부터 (조작 실행기 · 진행 알림 · 프로세스 유지 · 클립보드 연결 · 드롭 대상 · 드래그 시작 · 실행 취소 경로 · 조작 측정 · 숨긴 기본 보기 (Q4)) | U1 · U2 logical-components |
| 로그 필드 | 조작 결과 = 조작 종류 · 출처 화면 · 항목 수 · 결과 · 중단 여부 · 걸린 시간 (파일 내용 없음, 경로는 U1 로그 정책) | NFR-10, BR-O-35 |
| PBT | 속성 P-01 ~ P-05 는 `winder-core` 순수 함수 · `reduce` 수준이라 NFR Design 구조와 무관. 프로세스 유지 종료 판정 (500ms 유지) 은 P-03 에 시각 입력을 더해 확인 | PBT-03, business-logic-model 11절 |
