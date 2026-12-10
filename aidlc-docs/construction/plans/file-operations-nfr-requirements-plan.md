# NFR Requirements 계획 - U3 file-operations

## 1. 입력

- `aidlc-docs/construction/file-operations/functional-design/` (4개 파일, 특히 business-rules.md 13절 "NFR Requirements (U3) 로 넘기는 항목", BR-O-33 ~ 38)
- `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18), 6절 기술 제약 (공개 API 만, crate 추가는 사용자 확인), 9절 위험 (실행 취소 범위)
- U1 · U2 결정 (다시 묻지 않고 재사용):
  - U1 `foundation/nfr-requirements/nfr-requirements.md` · `tech-stack-decisions.md`
    - 측정 환경 = 이 PC, release, 10회 중앙값 (Q7-A · Q8-A)
    - 의존성 = `windows` · `windows-core` · (dev) `proptest`, 툴체인 · clippy · fmt · `unsafe` 경계
    - PBT 설정 (256 사례 · seed 보관), CI = GitHub Actions + `tools/check.ps1`
  - U1 `foundation/nfr-design/` LC-01 ~ 04 (작업 큐 · 작업 스레드 · 막힘 교체 · 결과 우편함), LC-06 (UI 감시, 50ms 초과 Warn), LC-12 (측정)
  - U1 `foundation/verification-report.md` TV-06 (휴지통 삭제 3개 186.8 ms), 수동 확인 M-05 · M-06 · M-08 · M-09, 셸 메뉴 NFR-03 예외 (생성 전 대기 커서)
  - U2 `navigation/nfr-requirements/nfr-requirements.md` · `tech-stack-decisions.md`
    - NFR-03 판정 방식 (시나리오별 LC-06 최대값), NFR-04 원 조건 (1천 항목 · 자세히 · 1분 유휴)
    - 측정 도구 `tools/measure-startup.ps1` · `tools/measure-folder.ps1` (`--measure-folder`), 종료 코드 0 / 1 / 2
    - 검사 분담 (기능 = `cargo test`, API 위치 = `check.ps1`, 성능 = 로컬 측정, CI 밖)
  - U2 `navigation/nfr-design/` (필터 대체 구조 · 드라이브 종류 표), U2 `verification-report.md` K-13 · U2-M14 (zip 복사 = U3)
- 환경: Rust 1.95.0 stable, x86_64-pc-windows-msvc, Windows 11 build 26300, 논리 코어 16

## 2. U3 해당 NFR (초안)

| NFR | U3 해당 여부 | U3 에서 다루는 범위 |
| --- | --- | --- |
| NFR-01 창 표시 300ms | 회귀 | 명령 모음 파일 조작 버튼 7개 · 클립보드 알림 등록 · 프로세스 참조 등록 추가 뒤 `measure-startup.ps1` 재측정 |
| NFR-02 1만 항목 표시 | 회귀 | 열거 경로 변화 없음. 이동 도착 때 `FolderCaps` 조회 추가 (작업 스레드) 뒤 `measure-folder.ps1` 재측정 |
| NFR-03 UI 스레드 50ms | 해당 | 클립보드 쓰기 · 형식 조회 (Q1), 긴 복사 중 응답 (Q2), 드래그 중 드롭 대상 위임 (Q7), 버튼 활성 판정, 편집 상자, 셸 메뉴 예외 유지 (BR-O-25) |
| NFR-04 메모리 100MB | 해당 | 조작 진행 중 · 동시 조작 (Q3), 창을 닫은 뒤 숨김 프로세스 (Q4), 원 조건 회귀 |
| NFR-05 칼럼뷰 200ms | 이후 unit | U4 |
| NFR-06 느린 경로 격리 | 해당 | 조작 = 전용 스레드 (BR-O-33) 라 느린 네트워크 조작이 보기 · 다른 조작을 막지 않음, `FolderCaps` 조회 = pane 작업 (300ms 대기 표시 규칙), 응답 없는 드롭 대상 (Q7) |
| NFR-07 프로세스 격리 | 일부 | 창을 닫은 뒤 숨김 프로세스 (Q4), 숨김 중 실행 단축키 · Ctrl+N = 새 프로세스 |
| NFR-08 셸 확장 오류 방어 | 해당 | Winder 화면 메뉴 (C-14), `IFileOperation` 진행 알림 콜백, 셸 드롭 처리 위임 (C-15), 셸 데이터 객체 = 모두 오류 경계 (BR-F-10 · 11, C-12) |
| NFR-09 세션 2초 저장 | 이후 unit | U6. 창을 숨기기 전 세션 저장 순서만 BR-O-37 에 예약 |
| NFR-10 오류 로그 | 해당 | 조작 결과 로그 (BR-O-35), 메뉴 · 드롭 오류 Warn, 동시 조작 · 숨김 상태 Warn |
| NFR-11 데이터 안전 | 해당 (완성) | `IFileOperation` 만 (AC-04-5 자동 검사), 휴지통 기본 · 영구 삭제 확인 (BR-O-11 · 12), 일부 실패 · 취소 · 중단 (Q6) |
| NFR-12 지원 OS | 확인 | 실행 취소 합류 플래그 · 셸 설정 읽기 · 프로세스 참조 · 셸 드래그 API 의 22621 지원 확인 |
| NFR-13 권한 · 시스템 영향 | 해당 | 레지스트리 쓰기 없음 (휴지통 확인 설정은 셸 API 로 읽기만), Winder 가 권한 상승 요청 안 함 (보호 폴더 권한 상승은 Windows 대화상자), 외부 통신 없음 |
| NFR-14 실행 단축키 원복 | 변화 없음 | - |
| NFR-15 DPI v2 | 해당 | 명령 모음 버튼 · 편집 상자 · 드롭 강조 · 상태 표시줄 작업 수 배율 대응 |
| NFR-16 portable exe | 해당 | 새 문구 = 문자열 표 내장, 새 외부 파일 없음 |
| NFR-17 테스트 | 해당 | PBT P-01 ~ P-05, AC-04-5 파일 API 금지 검사, 실행 취소 실측 (Q5) |
| NFR-18 상주 프로세스 자원 | 변화 없음 | - |

## 3. 실행 체크리스트

- [x] Step 1: Functional Design 분석 (U3 해당 NFR 식별, 위 2절 · 넘겨받은 항목 = business-rules.md 13절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/file-operations/nfr-requirements/nfr-requirements.md` 작성 (U3 NFR 별 측정 방법 · 합격 기준 · 검증 단계)
- [x] Step 5: `aidlc-docs/construction/file-operations/nfr-requirements/tech-stack-decisions.md` 작성 (U1 · U2 대비 변경분: `windows` feature 추가 · 검사 도구 확장 · 측정 도구)
- [x] Step 6: PBT-09 준수 확인 (U1 `proptest` 설정 재사용, 새 생성기 위치 · seed 보관)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 전부 추천대로면 "추천대로" 한 마디도 가능

## Question 1
클립보드 처리 (복사 · 잘라내기 = 셸 데이터 객체를 클립보드에 쓰기, 붙여넣기 버튼 활성 = 클립보드 변경 알림 때 형식 조회) 는 UI 스레드에서 실행됩니다 (BR-O-08 · 10). 기준은?

A) NFR-03 그대로 (UI 단일 작업 ≤ 50ms)
- 측정: 측정 모드에서 1만 항목 폴더 전체 선택 → 복사 · 잘라내기, 다른 앱 (메모장 텍스트 · 탐색기 파일) 복사로 변경 알림 발생, LC-06 최대값
- 50ms 를 넘으면 클립보드 전용 STA 스레드 1개로 옮김 (데이터 객체 생성 · 클립보드 쓰기를 그 스레드에서)

B) 셸 메뉴처럼 NFR-03 예외 (기준 없음, 대기 커서만)

C) 처음부터 클립보드 전용 스레드로 구현

X) Other (please describe after [Answer]: tag below)

**추천**: A (예외를 늘리지 않고 실측으로 판단, 1만 항목에서도 메모리 작업만이라 기준 안일 가능성이 큼. 넘을 때의 대안을 미리 정해 둠)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 2 [중요]
긴 파일 조작 (Winder 조작 · 기본 보기 기본 조작 모두) 이 진행되는 동안의 기준은? (U2 에서 넘어온 K-13 "zip 복사 시작 중 UI 응답" 포함)

A) UI 응답만 판정, 처리 시간은 기록
- 판정: 진행 중 탐색 · 필터 · 명령 모음 조작 · 창 이동의 UI 단일 작업 ≤ 50ms, `ResponsivenessProbe` 최장 무응답 ≤ 50ms
- 시나리오 3종: 1GB 파일 1개 복사, 작은 파일 1만 개 복사, zip (항목 1만 개) 내부 → 로컬 폴더 복사. 각각 Winder 버튼 · 기본 보기 Ctrl+V 2가지
- 기록만: 걸린 시간 (같은 조작을 탐색기로 했을 때와 비교), 진행률 창이 뜨기까지 시간, 조작 중 메모리

B) A + 처리 시간 기준: 같은 조작의 탐색기 시간 대비 ≤ 110%

C) 기준 없이 LC-06 Warn 로그로만 확인

X) Other (please describe after [Answer]: tag below)

**추천**: A (복사 속도는 Windows 엔진이 정해 Winder 가 바꿀 수 있는 것은 UI 응답뿐. 탐색기 대비 시간은 기록해 플래그 오용 같은 이상만 찾음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 3
Winder 조작의 동시 실행 (설계 Q8-B: 조작마다 전용 STA 스레드, 상한 없음, 8건 초과 시 Warn) 의 기준은?

A) 상한 없음 유지 + 확인 기준
- 측정: 큰 복사 8건 동시 실행 (버튼 연속 클릭)
- 판정: 그동안 UI 단일 작업 ≤ 50ms, 조작이 모두 끝나면 조작 스레드 0개 (남는 스레드 없음)
- 기록: 스레드 수 · 개인 작업 집합 증가량 (조작 1건당)

B) 동시 상한 8건: 넘는 조작은 대기열, 상태 표시줄 "대기 중 n건" (BR-O-33 변경)

C) 동시 상한 4건 (B 와 같은 방식)

X) Other (please describe after [Answer]: tag below)

**추천**: A (조작은 사용자 클릭 수만큼만 생겨 8건 이상 동시는 드묾, 탐색기 · 기본 보기도 상한 없음. 남는 스레드가 없는지만 확실히 확인)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 4 [중요]
창을 닫은 뒤 작업이 끝날 때까지 남는 숨김 프로세스 (설계 Q6-A, BR-O-37 · 38) 의 기준은? (셸 확장이 프로세스 참조를 놓지 않으면 보이지 않는 프로세스가 계속 남을 수 있음)

A) 작업이 끝날 때까지 상한 없음
- 판정: 마지막 작업 끝 (Winder 조작 0 · 셸 참조 0) → 프로세스 종료 ≤ 2s
- 메모리: 숨김 상태는 NFR-04 (유휴 창 기준) 판정 대상 아님, 개인 작업 집합만 기록
- 셸 참조만 30분 넘게 남으면 Warn 로그 (종료하지 않음, 원인 확장 확인용)
- NFR-07: 숨김 프로세스는 다른 창과 별개 프로세스, 숨김 중 패닉 = U1 오류 경계 (작업은 그 시점까지만 진행, 앱 비정상 종료 때와 같음)

B) A + 안전 상한: Winder 조작 0 이고 셸 참조만 30분 남으면 종료 (확장이 참조를 놓지 않는 경우 대비, 대신 30분 넘는 기본 보기 복사는 끊길 수 있음)

C) A + 숨김 상태에도 NFR-04 (100MB) 판정 적용

X) Other (please describe after [Answer]: tag below)

**추천**: A (데이터 안전 (NFR-11) 이 우선, 강제 종료는 진행 중 복사를 끊을 수 있음. 남는 경우는 Warn 로그로 원인을 찾음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 5
실행 취소 기록 범위 · 건수 실측 (FR-03 "U3 에서 실측해 문서화", M-06 · M-08 · M-09, BR-O-21) 은 어떻게 합니까? (다른 프로세스에 실제 키 입력이 필요해 U1 에서 자동 시험 제외)

A) 수동 확인 절차 고정 + 결과 기록
- 합격 판정: M-06 (Winder 명령 모음으로 휴지통 삭제 → 기본 보기 Ctrl+Z → 원위치)
- 기록만 (판정 아님): M-08 (같은 세션 탐색기 창 Ctrl+Z), M-09 (Winder 재시작 후 Ctrl+Z), 탐색기 재시작 후 Ctrl+Z, 건수 (시험 파일 이름 바꾸기 30회 → Ctrl+Z 반복, 되돌린 횟수)
- 결과 = U3 verification-report + FR-03 문구

B) A 를 실제 키 입력 자동화 스크립트 (`tools/verify-undo.ps1`, 전경 창에 키 보내기) 로 실행

C) 실측 없이 문서 근거 (사용자 세션 단위) 만 기록

X) Other (please describe after [Answer]: tag below)

**추천**: A (FR-03 이 요구하는 실측을 가장 적은 비용으로 확보. 전경 창 키 입력 자동화는 포커스 경합으로 결과가 흔들리기 쉬움)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 6 [중요]
데이터 안전 (NFR-11) 에서 일부 실패 · 취소 · 중단의 기준은? (조작 자체는 `IFileOperation` 이 하므로 이미 처리된 항목은 처리된 채, 나머지는 손대지 않은 채 남음)

A) Windows 동작 그대로 + Winder 보장 3가지
- 진행 알림 콜백 오류 · 패닉이 조작을 중단시키지 않음 (오류 경계에서 성공 반환 + Warn)
- 자동 롤백 · 재시도 없음 (되돌리기 = 사용자 Ctrl+Z)
- 결과 로그 = 완료 · 일부 중단 · 취소 · 실패 + 처리 항목 수
- 검증 (수동): 사용 중 파일이 섞인 이동 → 건너뛰기 → 원본 · 대상 상태 확인, 큰 복사 중 취소 → 남은 상태 = 탐색기와 같은지 확인

B) A + 일부 중단 때 배너 "n개 중 m개 처리" (BR-O-35 의 "안내 없음" 변경)

C) A + 조작 전 대상 드라이브 여유 공간 사전 검사 (부족하면 시작 안 함)

X) Other (please describe after [Answer]: tag below)

**추천**: A (사용자는 이미 Windows 대화상자에서 건너뛰기 · 취소를 직접 골랐으므로 추가 안내는 중복, 여유 공간 검사도 Windows 가 함. Winder 고유 위험인 콜백 오류만 막음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 7 [중요]
Winder 화면 (breadcrumb 구간 · 폴더 트리) 위로 드래그할 때 드롭 대상 폴더의 셸 드롭 처리 호출은 UI 스레드에서 일어납니다 (OLE 드래그 규약, BR-O-31). 대상이 응답 없는 네트워크 폴더면 그 호출이 길어질 수 있습니다. 기준은?

A) 로컬 대상은 NFR-03, 응답 없는 대상은 셸 메뉴와 같은 예외
- 판정: 로컬 폴더 구간 위 드래그 중 UI 단일 작업 ≤ 50ms (측정 모드 시나리오, LC-06)
- 대상 폴더의 셸 드롭 처리는 대상에 들어올 때 1회만 얻고 머무는 동안 재사용
- 응답 없는 네트워크 대상 = NFR-03 예외 (셸 메뉴와 같은 근거: 셸 코드 호출), TV-07 방식으로 정지 시간 기록
- 드라이브 종류 표 (U2) 로 응답 없는 원격 드라이브 구간은 드롭 대상에서 제외 (효과 없음 표시)

B) 응답 없는 대상까지 막음: 드롭 처리 준비를 작업 스레드에서 미리 하고 UI 스레드로 넘김 (스레드 간 전달 비용 · 구현 복잡도 증가)

C) 기준 없음 (Warn 로그만)

X) Other (please describe after [Answer]: tag below)

**추천**: A (기본 보기 · 탐색기도 같은 규약이라 체감이 같고, U2 드라이브 종류 표로 알려진 원격 드라이브는 미리 피함. B 는 OLE 객체의 스레드 제약 때문에 위험 대비 이득이 작음)

[Answer]: A (사용자 "다 추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 측정 환경 · 방식 | U1 · U2 그대로: 이 PC, release, 다른 무거운 프로그램 종료, 10회 중앙값, LC-06 최대값 · `ResponsivenessProbe` | U1 Q7-A · Q8-A, U2 NFR-03 판정 |
| NFR-01 · 02 · 04 회귀 | `measure-startup.ps1` ≤ 300ms, `measure-folder.ps1` (1만 항목 첫 화면 ≤ 200ms · 전체 ≤ 1s, 1천 항목 1분 유휴 ≤ 100MB) U2 값 대비 증가량 기록 | US-33 회귀 |
| 측정 도구 | 새 스크립트 대신 `--measure-folder` 에 U3 시나리오 추가 (클립보드 · 긴 복사 · 동시 조작 · 드래그) 또는 `tools/measure-ops.ps1` 1개 신설 (Code Generation 에서 결정, 종료 코드 규약 같음) | U2 도구 구조 |
| 새 crate | 없음. `windows` feature 추가만 (파일 조작 · 클립보드 · OLE 드래그 · 셸 설정 관련, Code Generation 에서 확정). 새 crate 가 필요해지면 사용자 승인 후 추가 | requirements 6절, U1 Q3-A, CLAUDE.md 2절 |
| NFR-12 API 확인 | 실행 취소 합류 플래그 (Windows 8 이상), 셸 설정 읽기 (휴지통 확인), 프로세스 참조 등록, 셸 데이터 객체 · 셸 드래그는 모두 22621 이전부터 제공되는 문서화된 API. Code Generation 에서 문서 확인 결과를 tech-stack-decisions 에 기록 | NFR-12 |
| 보안 · 시스템 영향 | Security Baseline 미사용 유지. 새 레지스트리 쓰기 없음, Winder 의 권한 상승 요청 없음, 외부 통신 없음. 로그에 파일 내용 없음 (경로 기록은 U1 로그 정책 그대로) | NFR-13, NFR-10 |
| 소스 검사 확장 (`check.ps1`) | 파일 복사 · 이동 · 삭제 API 금지 (AC-04-5, 허용 = 로그 · 설정 모듈), `IFileOperation` 호출은 파일 조작 스레드 모듈에서만, 레지스트리 쓰기 0건 유지 | BR-O-03, U2 검사 분담 |
| NFR-06 조작 격리 | 조작 = 전용 스레드라 응답 없는 네트워크 조작은 그 스레드만 대기 (막힘 교체 대상 아님, 끝나거나 사용자가 Windows 대화상자에서 취소할 때까지). `FolderCaps` 조회는 pane 작업 (BR-F-32 · 35) | BR-O-33, NFR-06 |
| 사용성 · 접근성 | 명령 모음 버튼 = 표준 컨트롤 기반 (화면 낭독기 이름 = 버튼 문구, 도움말 = 단축키 표기), 모든 조작 키보드 가능 (기본 보기 키 · 메뉴 키 · Shift+F10), 고대비 = U1 팔레트 규칙 | U1 Q10-A, BR-O-39 · 41 |
| PBT | U1 설정 재사용 (`proptest` 256 사례, `proptest-regressions/` 커밋, 축소 켜짐), 새 생성기는 `tests/common/mod.rs` 에 추가 (조작 종류 · 이름 문자열 · 조작 · 이동 · 닫기 명령 순서) | PBT-07 ~ 09, business-logic-model 11절 |
| 확장성 · 가용성 | U1 판단 그대로 (서버 부하 없음, 규모 = 조작 항목 수 · 동시 조작 수, 가용성 = 프로세스 격리 · 오류 경계) | U1 nfr-requirements 6절 |
