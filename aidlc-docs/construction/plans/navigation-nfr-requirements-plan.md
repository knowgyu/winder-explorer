# NFR Requirements 계획 - U2 navigation

## 1. 입력

- `aidlc-docs/construction/navigation/functional-design/` (4개 파일, 특히 business-rules.md 14절 "NFR Requirements (U2) 로 넘기는 항목")
- `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18), 6절 기술 제약 (공개 API 만, crate 추가는 사용자 확인)
- U1 결정 (다시 묻지 않고 재사용):
  - `aidlc-docs/construction/foundation/nfr-requirements/nfr-requirements.md`, `tech-stack-decisions.md`
    - 측정 환경 = 이 PC (Q7-A)
    - 첫 프레임 측정 방식 (Q8-A)
    - 의존성 = `windows` · `windows-core` · (dev) `proptest`
    - 툴체인 1.95.0, release 설정, clippy · fmt, `unsafe` 경계
    - PBT 설정 (256 사례 · seed 보관)
    - CI = GitHub Actions + `tools/check.ps1`
  - `aidlc-docs/construction/foundation/nfr-design/logical-components.md`, `nfr-design-patterns.md`
    - LC-01 ~ 04 작업 큐 · 작업 스레드 · 막힘 교체 · 결과 우편함
    - LC-06 UI 감시 (메시지마다 QPC, 50ms 초과 Warn)
    - LC-12 측정
  - `aidlc-docs/construction/foundation/code/app-summary.md`
    - `--measure-startup` · `tools/measure-startup.ps1`
    - 참고 지표 "항목 처음 보임 · 항목 그리기 끝"
    - `probe` (`ResponsivenessProbe` 등)
    - `tools/check.ps1` 소스 검사 (네트워크 API · HKLM · 키보드 훅 · 색 상수 · 작업 스레드 모듈 `check:worker-module`)
  - `aidlc-docs/construction/foundation/verification-report.md`
    - TV-04: 첫 프레임 140.1 ms · 1분 유휴 7.1 MB
    - TV-05: 칼럼뷰 1만 항목 첫 화면 31.3 ms
    - TV-07: 응답 없는 경로 · 교체된 보기, 150 s 넘게 해제 안 됨
- 환경: Rust 1.95.0 stable, x86_64-pc-windows-msvc, Windows 11 build 26300, 논리 코어 16

## 2. U2 해당 NFR (초안)

| NFR | U2 해당 여부 | U2 에서 다루는 범위 |
| --- | --- | --- |
| NFR-01 창 표시 300ms | 회귀 | U2 화면 (주소창 · 검색창 · 명령 모음 · 트리 루트 2개) 추가 뒤 `measure-startup.ps1` 재측정 |
| NFR-02 1만 항목 표시 | 해당 (완성) | 기본 보기 기준 AC-03-5 측정 방법 확정 (Q1) |
| NFR-03 UI 스레드 50ms | 해당 | 필터 (Q2) · 지연 값 (Q3) · breadcrumb · 자동 완성 · 트리 따라가기 · 보기 적용 · 교체 보기 해제 (Q4) · Ctrl+N 파싱 이름 (BR-N-54) |
| NFR-04 메모리 100MB | 해당 | 1천 항목 · 자세히 · 1분 유휴 (U1 에서 재지 않은 조건) + 교체된 보기 · 기록 · 검색 결과 (Q4) |
| NFR-05 칼럼뷰 200ms | 이후 unit | U4 |
| NFR-06 느린 경로 격리 | 해당 (완성) | US-30 전체: 해석 · 검색 준비 · 상위 찾기 · 자동 완성 (Q7) · zip (Q6), 중지 · 교체 보기 (BR-N-45 ~ 49) |
| NFR-07 프로세스 격리 | 일부 | Ctrl+N = 새 프로세스 (BR-N-54) |
| NFR-08 셸 확장 오류 방어 | 해당 | 새 COM 연동 (보기 필터 · 기본 동작 가로채기 · 보기 이벤트 · 검색 폴더 · 검색어 해석) 모두 오류 경계 (BR-F-10 · 11) |
| NFR-09 세션 2초 저장 | 이후 unit | U6 |
| NFR-10 오류 로그 | 일부 | 새 Warn 로그 (교체 보기 · 막힘 · 해석 실패) 는 기존 Logger 사용 |
| NFR-11 데이터 안전 | 해당 없음 | 파일 조작은 U3, zip 압축 해제 복사는 Windows 기본 동작 (BR-N-39) |
| NFR-12 지원 OS | 확인 | 색인 검색 · 쿼리 해석 API 의 22621 지원 확인 (Q5) |
| NFR-13 권한 · 시스템 영향 | 해당 | 표시 옵션 = 셸 설정 API (레지스트리 직접 쓰기 없음, BR-N-25), 색인 검색 = 로컬 Windows Search 서비스 (외부 통신 없음, Q5) |
| NFR-14 실행 단축키 원복 | 변화 없음 | - |
| NFR-15 DPI v2 | 해당 | 주소창 · 검색창 · 명령 모음 · 상태 표시줄 배율 변경 대응 |
| NFR-16 portable exe | 해당 | 문자열 표 exe 내장 (외부 리소스 파일 없음, BR-N-57) |
| NFR-17 테스트 | 해당 | PBT P-01 ~ P-10, 회귀 검사 (Q9) |
| NFR-18 상주 프로세스 자원 | 변화 없음 | - |

## 3. 실행 체크리스트

- [x] Step 1: Functional Design 분석 (U2 해당 NFR 식별, 위 2절 · 넘겨받은 항목 = business-rules.md 14절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/navigation/nfr-requirements/nfr-requirements.md` 작성 (U2 NFR 별 측정 방법 · 합격 기준 · 검증 단계)
- [x] Step 5: `aidlc-docs/construction/navigation/nfr-requirements/tech-stack-decisions.md` 작성 (U1 대비 변경분: `windows` feature 추가 · 검색 API · 검사 도구)
- [x] Step 6: PBT-09 준수 확인 (U1 `proptest` 설정 재사용, 새 생성기 위치 · seed 보관)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 전부 추천대로면 "추천대로" 한 마디도 가능

## Question 1 [중요]
AC-03-5 · NFR-02 (1만 항목 폴더: 첫 화면 200ms · 전체 열거 1초) 를 기본 보기에서 어떻게 잽니까? (U1 은 칼럼뷰 시험 패널 기준만 정함, business-rules.md 14절)

A) 시작 = `Navigate` 효과로 기본 보기 이동을 호출한 시각 (QPC)
- 첫 화면: 보기 항목 수가 0 보다 커진 뒤 그릴 창이 남지 않은 첫 시점 (U1 참고 지표 "항목 처음 보임 · 항목 그리기 끝" 방식 재사용)
- 전체 열거: 기본 보기의 열거 완료 알림 (셸 폴더 보기 자동화 이벤트 `EnumDone`)
- 도구: 새 측정 모드 `--measure-folder <경로>` + `tools/measure-folder.ps1`
  - 시험 폴더 (빈 파일 1만 개, `%TEMP%` 에 생성) 로 10회 이동 → 중앙값 판정
  - 첫 회 (캐시 차가움) 값은 기록만

B) A 와 같은 시작점, 첫 화면 = 이동 완료 이벤트 (`OnNavigationComplete`) 시각, 전체 = A 와 같음. 항목이 실제로 그려졌는지는 보지 않음

C) 화면 캡처 비교: 기본 보기 영역 픽셀이 바뀐 첫 시점 · 더 바뀌지 않는 시점

X) Other (please describe after [Answer]: tag below)

**추천**: A (빈 창 · 빈 목록으로 통과하는 것을 막는 U1 방식 그대로, 공개 이벤트만 사용, U1 측정 도구 구조 재사용)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 2
AC-10-3 (1만 항목 폴더 필터 입력 중 UI 스레드 단일 작업 50ms 이하) 은 어떻게 보장 · 측정합니까? (필터 판정을 기본 보기가 어느 스레드에서 부르는지는 아직 모름, BR-N-30)

A) 실측 우선
- Code Generation 에서 판정 함수 호출 스레드 · 1회 필터 변경당 UI 스레드 시간을 기록
- 판정이 UI 스레드에서 불리고 1만 항목에서 50ms 를 넘으면 대안 적용: 작업 스레드가 통과 항목 집합을 미리 계산하고 판정은 집합 조회만
- 측정: 측정 모드에서 1만 항목 폴더에 필터 10자를 연속 입력, LC-06 UI 감시 최대값

B) 처음부터 대안 방식 (작업 스레드 사전 계산 + 집합 조회) 으로 구현, 측정은 A 와 같음

C) 측정 없이 UI 감시 로그 (50ms 초과 Warn) 로만 확인

X) Other (please describe after [Answer]: tag below)

**추천**: A (불필요한 복잡도 없이 시작하고, 실측으로 판단. 측정은 U1 감시 · 측정 모드 재사용)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 3
입력 지연 값 (자동 완성 100ms · 이름 필터 150ms, BR-N-09 · 28) 의 기준은?

A) 고정 상수 + 합격 기준
- 입력이 멈춘 뒤 결과가 보이기까지: 1만 항목 로컬 폴더 필터 ≤ 지연 + 200ms (= 350ms), 로컬 폴더 자동 완성 목록 ≤ 지연 + 200ms (= 300ms)
- 입력 중 UI 단일 작업 ≤ 50ms
- 측정 = Q2 측정 모드에 포함

B) 지연 없음 (입력마다 즉시 적용) + 같은 UI 50ms 기준

C) 고정 상수만, 결과 표시 시간 기준 없음

X) Other (please describe after [Answer]: tag below)

**추천**: A ("즉시" (AC-10-1) 를 숫자로 확인 가능, 200ms 는 NFR-02 첫 화면 기준과 같은 값. 설정 화면에서 바꾸는 기능은 넣지 않음)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 4 [중요]
교체된 기본 보기의 강제 해제 비용과 메모리 예산 (BR-N-47, NFR-04) 은?

A) 합격 기준
- 강제 해제 1회의 UI 스레드 시간 ≤ 50ms
- 교체된 보기 3개가 남은 상태의 개인 작업 집합 ≤ 100MB (NFR-04 전체 예산 안)
- 측정: TV-07 방식 확장 (응답 없는 문서용 주소로 이동 → 다른 폴더 4회 반복 → 4번째에서 강제 해제), 보기 1개당 증가량 기록
- 해제가 50ms 를 넘으면 설계 Q12-B 로 후퇴 (상한 없음 + 배너)

B) 교체된 보기 메모리는 NFR-04 와 별도 예산 (보기당 ≤ 20MB), 강제 해제 기준은 A 와 같음

C) 기준 없이 Warn 로그 값만 기록

X) Other (please describe after [Answer]: tag below)

**추천**: A (최악 상태에서도 NFR-04 를 지키는지 직접 확인, U1 TV-07 절차 · 응답 확인 도구 (`ResponsivenessProbe`) 재사용)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 5
색인 검색 (Windows Search) 은 어떤 공개 API 로 구현합니까? (조건: 공개 API 만, 외부 네트워크 통신 없음 (NFR-13), 결과는 기본 보기에 표시 (BR-N-32), 색인 없는 위치도 검색 (BR-N-33))

A) 셸 검색 폴더 방식
- 검색 결과 위치: 셸 검색 폴더 생성 (`ISearchFolderItemFactory`, 범위 = 현재 위치)
- 검색어 해석: Windows 검색어 해석기 (`IQueryParserManager` · `IQueryParser`, 시스템 언어) 로 탐색기와 같은 고급 구문 해석
- 색인 범위 확인: Windows Search 관리 API (`ISearchManager` → `ISearchCrawlScopeManager::IncludedInCrawlScope`), 서비스가 꺼져 있으면 생성 실패 = 색인 없음
- 모두 로컬 COM, 작업 스레드 모듈 (`check:worker-module`) 에서만

B) `search-ms:` 문자열 방식: 검색어 · 범위를 `search-ms:query=...&crumb=location:...` 문자열로 만들어 셸 이름 해석으로 이동. 검색어 escape 필요, 색인 범위 확인은 A 와 같음

C) Windows Search OLE DB (SQL 질의) 로 결과를 직접 받아 목록 표시. 기본 보기 표시 불가, 색인 없는 위치 검색 불가

X) Other (please describe after [Answer]: tag below)

**추천**: A (기본 보기에 결과를 그대로 표시하고 색인 없는 위치도 Windows 가 검색, 문자열 escape 오류 위험 없음, 22621 에서 제공되는 문서화된 API. `windows` feature 만 추가)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 6
zip 탐색 (Windows 기본 압축 폴더, 우리 프로세스 안에서 실행) 의 성능 · 한도 기준은?

A) 일반 폴더와 같은 기준만 적용
- 기준: 300ms 대기 표시 · UI 단일 작업 50ms · 취소 = 다른 폴더 이동
- 측정: 시험 zip 2종 (항목 1만 개 · 큰 파일 1GB 1개) 으로 열기 · 스크롤 · 복사 시작 중 UI 응답 · 메모리 기록
- UI 응답만 판정, 메모리 · 시간은 기록
- 크기 상한 없음

B) A + 크기 상한: 압축 파일 2GB 또는 항목 5만 개를 넘으면 폴더로 열지 않고 안내 후 연결 프로그램 사용

C) A + zip 내부 첫 화면에도 NFR-02 (200ms) 적용

X) Other (please describe after [Answer]: tag below)

**추천**: A (zip 처리는 Windows 가 하므로 Winder 가 지킬 수 있는 것은 UI 응답 · 취소, 상한은 실측에서 문제가 보이면 재합의)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 7 [중요]
자동 완성 열거가 응답 없는 경로 (UNC · 끊긴 네트워크 드라이브) 에 걸릴 때의 기준은? (막힌 호출은 취소로 끊을 수 없어 작업 스레드를 점유하고, 막힘 교체 (BR-F-39, 최대 4개 보충) 를 다 쓰면 다른 열거가 늦어짐)

A) 제한
- 자동 완성 작업은 창당 동시 1개: 이전 작업이 아직 셸 호출 안에 있으면 새 제출 없이 기다림
- 같은 상위 경로가 실패 · 시간 초과면 30초 동안 다시 제출 안 함
- 합격 기준: 응답 없는 UNC 상위로 계속 입력해도 막힌 작업 스레드 ≤ 1, 같은 창의 폴더 이동 · 열거 지연 없음
- 측정 = TV-07 방식

B) 네트워크 위치 (UNC · 네트워크 드라이브) 는 자동 완성 끔, 로컬 드라이브만

C) 제한 없음 (BR-F-39 막힘 교체에 맡김)

X) Other (please describe after [Answer]: tag below)

**추천**: A (네트워크 경로에서도 자동 완성은 유지하면서 작업 스레드 고갈 방지)

[Answer]: A (사용자 "다 추천대로" 응답)

참고: 이 답변은 NFR Design Q1-X (사용자 답변 2026-12-08T09:09:08Z, 자동 완성은 로컬 경로에서만) 로 대체됨. 기록된 답변은 그대로 둠

## Question 8
U2 에 새 crate 가 필요합니까? (U1 의존성 = `windows` · `windows-core` · (dev) `proptest`. 추가는 사용자 승인 필요)

A) 새 crate 없음. `windows` feature 추가만
- 추가 후보: 검색 · 검색어 해석 · 속성 값 관련 (Code Generation 에서 확정, 다운로드되는 새 crate 없음)
- 유니코드 정규화 한계 (BR-N-27) 는 그대로 둠
- 필요해지면 Windows 공개 API (`NormalizeString`) 로 해결

B) `unicode-normalization` 추가: 필터 · 자동 완성 비교 전 NFC 정규화 (macOS 에서 만든 분해형 한글 이름도 일치)

X) Other (please describe after [Answer]: tag below)

**추천**: A (의존성 최소 원칙 (U1 Q3-A) 유지, 정규화가 필요해져도 Windows API 로 crate 없이 가능)

[Answer]: A (사용자 "다 추천대로" 응답)

## Question 9
U2 회귀 검사를 `tools/check.ps1` · CI 에 어떻게 넣습니까?

A) 기능 검사는 `cargo test`, API 위치 규칙은 `check.ps1`, 성능은 로컬 측정 도구
- `cargo test` (CI 자동 포함)
  - 한글 리터럴 검사 (BR-N-59) 를 통합 시험으로
  - 기본 단축키 표 중복 없음 (BR-N-56)
  - 문자열 표 전수
- `check.ps1` 소스 검사 확장
  - 색인 검색 · 검색어 해석 · 셸 이름 해석 · 하위 폴더 열거 API 를 작업 스레드 모듈 규칙 대상에 추가
  - 표시 옵션 쓰기는 셸 설정 API 만 (레지스트리 직접 쓰기 0건)
- 성능 (Q1 ~ 4 · 6 · 7) 은 CI 밖: 종료 코드로 판정하는 로컬 `tools/measure-*.ps1` 로 Build and Test 에서 실행 (CI 러너는 성능 편차가 커 판정 불가)

B) A 에서 한글 리터럴 검사를 `cargo test` 대신 `check.ps1` 의 소스 검사로

C) A + CI 에서 성능 측정도 실행 (기록만, 판정 없음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (Functional Design 의 "시험이 검사" (BR-N-59) 와 일치, U1 의 검사 분담 (기능 = 시험, API 위치 = 소스 검사, 성능 = 로컬 측정) 그대로)

[Answer]: A (사용자 "다 추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 측정 환경 · 방식 | U1 그대로: 이 PC, release, 다른 무거운 프로그램 종료, 10회 중앙값 | U1 Q7-A · Q8-A |
| NFR-01 회귀 | U2 화면 추가 뒤 `measure-startup.ps1` 10회 중앙값 ≤ 300ms (U1 140.1 ms 대비 증가량 기록) | NFR-01, US-33 회귀 |
| NFR-04 조건 | 1천 항목 폴더 · 자세히 보기 · 1분 유휴 ≤ 100MB (U1 에서 재지 않은 원 조건) | NFR-04, verification-report 4.4 |
| 기록 · 검색 메모리 | 기록 최대 100개 · 완성 후보 50개 · 메뉴 20개로 상한이 정해져 있어 별도 예산 없음, NFR-04 측정에 포함 | BR-N-09 · 11 · 14 |
| NFR-06 판정 | 경로 해석 · 검색 준비 · 상위 찾기 · 트리 펼치기 · zip 이동 모두 300ms ± 50ms 대기 표시, 대기 중 UI 단일 작업 ≤ 50ms (셸 메뉴 예외 유지) | NFR-06, U1 판정 방식 |
| Ctrl+N 파싱 이름 | UI 스레드 단일 호출 ≤ 50ms 를 LC-06 감시로 확인, 넘으면 작업 스레드로 이동 | BR-N-54 |
| 사용성 · 접근성 | 주소창 · 검색창 · 명령 모음 · 버튼은 Windows 표준 컨트롤 기반 (화면 낭독기 기본 지원), U2 기능 전부 키보드로 조작 가능 (F6 순환 · 단축키 표), 고대비 = U1 팔레트 규칙 | U1 Q10-A, BR-N-51 ~ 55 |
| 보안 · 시스템 영향 | Security Baseline 미사용 유지. 새 레지스트리 쓰기 없음 (표시 옵션은 Windows API), 외부 네트워크 통신 없음 (사용자가 연 네트워크 경로 · 로컬 Windows Search 서비스만) | NFR-13, BR-N-25 |
| PBT | U1 설정 재사용 (`proptest` 256 사례, `proptest-regressions/` 커밋, 축소 켜짐), 새 생성기는 `tests/common/mod.rs` 에 추가 | PBT-07 ~ 09, business-logic-model 17절 |
| 확장성 · 가용성 | U1 판단 그대로 (서버 부하 없음, 데이터 규모 = 폴더 항목 수, 가용성 = 프로세스 격리 · 오류 경계) | U1 nfr-requirements 6절 |
