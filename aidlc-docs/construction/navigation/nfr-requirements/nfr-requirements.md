# NFR 요구사항 - U2 navigation

- 출처: `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18), 계획 `navigation-nfr-requirements-plan.md` Q1 ~ Q9 (모두 A) · AI 판단 항목, U2 Functional Design (`business-rules.md` 14절 넘겨받은 항목)
- U2 의 목적 = 단일 pane 탐색 완성. 성능 NFR 은 U2 측정 도구로 Code Generation 검증 단계에서 1차 판정, 최종 판정은 Build and Test
- U1 결정 재사용 (다시 정하지 않음): 측정 환경 = 이 PC (Windows 11 build 26300, 논리 코어 16), release 빌드, 다른 무거운 프로그램 종료 상태, 10회 중앙값 (U1 Q7-A · Q8-A). UI 감시 (LC-06), 응답 확인 (`ResponsivenessProbe`), 측정 모드 구조 (`--measure-startup`), 소스 검사 (`tools/check.ps1`)
- 시험 폴더 · 파일은 측정 도구가 `%TEMP%\winder-measure\` 아래에 만들고 끝나면 지움 (사용자 파일을 건드리지 않음)

## 1. 성능 (Performance)

| ID | 요구 (원 NFR) | U2 목표 · 범위 | 측정 방법 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- | --- |
| NFR-01 | 창 첫 프레임 300ms | 회귀: U2 화면 (주소창 · 검색창 · 명령 모음 · 트리 루트 2개 · 문자열 표) 추가 뒤 내 PC 시작 | U1 그대로 (`tools/measure-startup.ps1`, 프로세스 생성 → 첫 `WM_PAINT` + `DwmFlush`, `ready` · 참고 지표 기록) | 10회 중앙값 ≤ 300ms. U1 값 (140.1 ms) 대비 증가량 기록 | U2 Code Generation 검증, Build and Test |
| NFR-02 | 1만 항목 첫 화면 200ms, 전체 1초 (AC-03-5) | 기본 보기 (자세히 보기, 로컬 SSD 시험 폴더 빈 파일 1만 개) | 설계 Q1-A. 시작 = `Navigate` 효과로 기본 보기 이동을 호출한 시각 (QPC). 첫 화면 = 보기 항목 수가 0 보다 커진 뒤 그릴 창이 남지 않은 첫 시점 (U1 참고 지표 "항목 처음 보임 · 항목 그리기 끝" 방식). 전체 열거 = 기본 보기 열거 완료 알림 (셸 폴더 보기 자동화 이벤트 `EnumDone`). 도구 = 측정 모드 `--measure-folder <경로>` + `tools/measure-folder.ps1` (같은 폴더로 10회 이동, 매회 다른 폴더를 거쳐 돌아옴) | 10회 중앙값: 첫 화면 ≤ 200ms, 전체 열거 ≤ 1s. 첫 회 (캐시 차가움) 값은 기록만 | U2 측정 (`measure-folder.ps1`), Build and Test |
| NFR-03 | UI 스레드 단일 작업 ≤ 50ms (셸 메뉴 예외 유지) | 이름 필터 · 자동 완성 · breadcrumb 메뉴 · 트리 따라가기 · 보기 적용 · 표시 옵션 반영 · 교체 보기 해제 · Ctrl+N 파싱 이름 | U1 LC-06 UI 감시 (메시지마다 QPC, 50ms 초과 Warn, 최대값). 측정 모드 시나리오 (아래 행들) 동안 최대값 기록. 셸 메뉴 구간은 U1 대로 판정 제외 | 시나리오별 UI 단일 작업 최대값 ≤ 50ms | U2 측정, Build and Test 회귀 |
| NFR-03 (필터, AC-10-3) | 입력 중 UI 50ms | 1만 항목 폴더 이름 필터 | 설계 Q2-A. Code Generation 에서 필터 판정 호출 스레드 · 필터 변경 1회당 UI 스레드 시간 기록. 측정 모드에서 1만 항목 폴더에 필터 10자 연속 입력 (글자 사이 30ms, 지연 타이머가 마지막에 1회 동작하는 조건과 글자 사이 200ms 로 매번 동작하는 조건 2가지) | UI 단일 작업 최대값 ≤ 50ms. 판정이 UI 스레드에서 불리고 50ms 를 넘으면 대안 (작업 스레드가 통과 항목 집합 미리 계산 + 판정은 집합 조회) 적용 후 재측정 | Code Generation 실측, U2 측정 |
| NFR-03 (입력 지연) | 필터 · 자동 완성 결과 표시 | 지연 상수: 자동 완성 100ms (BR-N-09), 필터 150ms (BR-N-28), 설정으로 바꾸지 않음 | 설계 Q3-A. 마지막 입력 시각 → 결과가 보인 시각 (필터 = 보기 항목 수 변화 후 그릴 창이 남지 않은 시점, 자동 완성 = 후보 목록 표시 시점) | 1만 항목 로컬 폴더 필터 ≤ 350ms (지연 150 + 200), 로컬 폴더 자동 완성 ≤ 300ms (지연 100 + 200), 입력 중 UI 단일 작업 ≤ 50ms | U2 측정 |
| NFR-03 (Ctrl+N) | 파싱 이름 조회 | Ctrl+N 새 창 인수 (BR-N-54) | LC-06 감시로 해당 메시지 처리 시간 확인 | ≤ 50ms, 넘으면 조회를 작업 스레드로 옮김 | Code Generation 실측 |
| NFR-04 | 개인 작업 집합 ≤ 100MB | (1) 원 조건: 1천 항목 폴더 · 자세히 보기 · 1분 유휴 (U1 에서 재지 않은 조건) (2) 최악 상태: 교체된 기본 보기 3개 남음 (BR-N-47) | U1 방식 (`PrivateWorkingSetSize`, 참고 `PrivateUsage`). (1) = `measure-folder.ps1 -IdleSeconds 60` (2) = 설계 Q4-A, TV-07 방식 확장: 응답 없는 문서용 주소 (`\\192.0.2.N\...`) 로 이동 → 다른 폴더로 이동을 4회 반복 (4번째에서 강제 해제) → 개인 작업 집합 · 보기 1개당 증가량 기록 | (1) ≤ 100MB (2) 교체 보기 3개 상태 ≤ 100MB. 기록 100개 · 완성 후보 50개 · 메뉴 20개는 상한이 있어 별도 예산 없음 (측정에 포함) | U2 측정, Build and Test |
| NFR-04 (교체 보기 해제) | 강제 해제 비용 | 4번째 교체 때 가장 오래된 교체 보기 강제 해제 (BR-N-47) | 위 (2) 시나리오에서 해제 호출 구간 UI 스레드 시간 (QPC) + `ResponsivenessProbe` 최장 무응답 | 해제 1회 UI 스레드 ≤ 50ms. 넘으면 설계 Q12-B (상한 없음 + 3개 초과 배너) 로 후퇴하고 BR-N-47 갱신 | Code Generation 실측 |
| NFR-06 | 느린 경로 300ms 대기 표시 · 취소 (US-30 완성) | 경로 해석 · 검색 결과 위치 만들기 · 존재하는 상위 찾기 (`Pane` key), 기본 보기 이동 · 트리 펼치기 · zip 이동, 중지 · 다른 폴더 이동 취소, pane 격리 (BR-N-45 ~ 49) | U1 방식 (지연 주입 예시 시험 + TV-07 방식 응답 없는 문서용 주소 실측, `ResponsivenessProbe`) | 300ms ± 50ms 안에 대기 표시. 중지 · 다른 폴더 이동 = 대기 표시 사라짐 · 늦은 결과 폐기. 대기 중 UI 단일 작업 ≤ 50ms, 응답 없음 표시 없음 (셸 메뉴 예외 유지) | 단위 시험, U2 측정, Build and Test |
| NFR-06 (자동 완성) | 응답 없는 경로에서 작업 스레드 고갈 방지 | 자동 완성은 로컬 경로에서만 (NFR Design Q1-X, BR-N-62): 네트워크 상위 (UNC · 원격 드라이브 · 모르는 드라이브 · 네트워크 기준 상대 경로) 에는 자동 완성 작업을 한 번도 제출하지 않음. 입력 · Enter 이동은 그대로 | 예시 시험 (`reduce` 수준): 네트워크 상위 입력 사례 (UNC, 원격 드라이브 문자, 표에 없는 드라이브 문자, 드라이브 표 미작성 상태, 네트워크 기준 위치의 상대 경로, 네트워크 경로로 확장되는 환경 변수) 마다 `SubmitTask(Complete)` 효과 0건 · 목록 없음, 로컬 상위는 제출 1건 | 네트워크 상위에서 자동 완성 작업 제출 0건 (자동 완성 때문에 막히는 작업 스레드 0) | 예시 시험 (Code Generation) |
| NFR-06 (zip) | zip 탐색 | 설계 Q6-A: 일반 폴더와 같은 기준 (300ms 대기 표시 · UI 50ms · 취소 = 다른 폴더 이동), 크기 상한 없음 | 시험 zip 2종 (항목 1만 개 · 1GB 파일 1개, 측정 도구가 Windows 기본 압축 기능으로 생성) 으로 열기 · 스크롤 · 복사 시작 중 UI 응답 · 메모리 · 시간 기록 | UI 단일 작업 ≤ 50ms 만 판정. 메모리 · 열기 시간은 기록 (문제가 보이면 재합의) | U2 측정 |

## 2. 안정성 · 신뢰성 (Reliability)

| ID | 요구 (원 NFR) | U2 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-07 | 창마다 별도 프로세스 | Ctrl+N = 새 프로세스 (`CreateProcess` + `AllowSetForegroundWindow`, BR-N-54). 새 창은 BR-F-06 으로 인수 해석 | Ctrl+N 3회 → 프로세스 3개, 각 창 위치 = 원래 창 활성 pane 위치 (검색 결과면 범위), 1개 강제 종료 시 나머지 유지 | U2 검증 (자동 + 수동 확인 목록) |
| NFR-08 | 셸 확장 오류 방어 | 새 COM 연동 모두 오류 경계 (BR-F-10 · 11): 보기 필터 콜백, 기본 동작 가로채기 (zip), 보기 자동화 이벤트 (`EnumDone`), 검색 폴더 · 검색어 해석 · 색인 범위 확인, 셸 변경 알림, 트리 열거 필터. 콜백 = `guard_callback` | 각 새 콜백에 의도적 패닉 주입 (debug 전용) 시 프로세스 유지 + Error 로그 1건 + 해당 기능만 실패 | U2 검증 (U1 TV-03 방식) |
| NFR-10 | 오류 로그 | 새 Warn 로그: 교체 보기 · 강제 해제 (pane, 수, 개인 작업 집합, BR-N-47), 판정 50ms 초과 (LC-06). 기존 Logger · 형식 사용 | U1 기준 그대로 (한 줄 형식, 순환) | U1 시험 그대로 |

## 3. 호환성 · 시스템 영향 · 배포

| ID | 요구 (원 NFR) | U2 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-12 | Windows 11 22H2 (22621)+ | 새 API (검색 폴더 · 검색어 해석 · 색인 관리 · 셸 설정 · 셸 폴더 보기 자동화) 는 모두 22621 이전부터 제공되는 문서화된 API | 공개 문서 기준 최소 지원 OS ≤ 22621 (tech-stack-decisions 2절 표), 이 PC (26300) 실행 | Code Generation 확인 |
| NFR-13 | asInvoker · HKCU 만 · 네트워크 통신 없음 | 표시 옵션 = 셸 설정 API (Windows 가 자기 위치에 저장, Winder 의 레지스트리 직접 쓰기 없음, BR-N-25). 색인 검색 = 로컬 Windows Search 서비스 (로컬 COM). 네트워크 접근은 사용자가 연 · 입력한 네트워크 경로뿐 (AC-34-4 예외 그대로) | 소스 검사: 네트워크 API · HKLM 쓰기 · 키보드 훅 0건 (U1), 새 규칙: 표시 옵션 처리 모듈의 레지스트리 쓰기 API 0건 | `tools/check.ps1` (CI) |
| NFR-15 | Per-Monitor DPI v2 | 주소창 · 검색창 · 명령 모음 · 상태 표시줄 · 메뉴 · 완성 목록 | 배율 변경 시 흐림 · 잘림 없음 (글꼴 · 아이콘 · 버튼 크기 재계산) | 수동 확인 목록 |
| NFR-16 | portable 단일 exe | 문자열 표는 소스 파일로 exe 에 포함 (외부 리소스 파일 없음, BR-N-57) | exe 1개 복사로 실행, `dumpbin /dependents` 결과 U1 과 같음 (새 DLL 의존 없음) | Build and Test |

## 4. 유지보수성 (Maintainability, Q8 · Q9)

| 항목 | 기준 |
| --- | --- |
| 툴체인 · 정적 검사 · unsafe 경계 | U1 그대로 (1.95.0, fmt · clippy `-D warnings`, `winder-core` · `winder-app` = `#![forbid(unsafe_code)]`, `// SAFETY:` 주석) |
| 의존성 (Q8-A) | 새 crate 없음. `windows` feature 추가만 (tech-stack-decisions 2절). 유니코드 정규화 한계 (BR-N-27) 는 유지, 필요해지면 Windows API (`NormalizeString`) 로 해결 |
| 테스트 (NFR-17) | `winder-core` 순수 로직 예시 시험 + PBT P-01 ~ P-10 (business-logic-model 17절). 예시 기반 = `tests/<주제>.rs`, 속성 기반 = `tests/<주제>_prop.rs` (PBT-10). P-10 (`retire_plan`) 은 `winder-ui` 시험 (`proptest` 1.12 dev-dependency, 사용자 승인 2026-12-08T09:10:01Z) |
| 회귀 검사 (Q9-A) | 기능 = `cargo test` (CI 자동 포함): 한글 문자열 리터럴 검사 (BR-N-59), 기본 단축키 표 맥락별 중복 없음 (BR-N-56), 문자열 표 전수 (비어 있지 않음 · 자리 표시 수). API 위치 = `tools/check.ps1` 소스 검사 확장 (tech-stack-decisions 4절). 성능 = CI 밖, 종료 코드로 판정하는 로컬 `tools/measure-*.ps1` (Build and Test 에서 실행, CI 러너는 성능 편차가 커 판정 불가) |
| CI | U1 그대로 (`.github/workflows/ci.yml` → `tools/check.ps1`). 변경 = 검사 항목 추가뿐 |

## 5. 사용성 · 접근성 (Usability)

| 항목 | 기준 | 검증 |
| --- | --- | --- |
| 키보드 조작 | U2 기능 전부 키보드로 가능: 기본 단축키 표 (BR-N-51), F6 포커스 순환, 주소창 편집 · 완성 목록 (↑ ↓ Tab Enter Esc), 메뉴 · 명령 모음 (Alt · 방향키), 기록 목록 | 수동 확인 목록 |
| 화면 낭독기 | 주소창 · 검색창 · 명령 모음 · 버튼은 Windows 표준 컨트롤 기반 (기본 지원). breadcrumb 를 직접 그리면 구간 이름을 접근성 이름으로 노출 (최소). 기본 보기 · 트리 = Windows 컨트롤 기본 지원 | 수동 확인 (내레이터로 주소창 · 검색창 · 구간 이름 읽힘) |
| 고대비 | U1 팔레트 규칙 (고대비 = 시스템 색) 을 새 컨트롤에도 적용 | 수동 확인 |
| 한국어 | 모든 메뉴 · 안내 · 버튼 문구 한국어 (Strings 표), Windows 가 띄우는 대화상자는 Windows 언어 (AC-27-4) | 문자열 표 전수 시험, 수동 확인 |

## 6. 확장성 · 가용성 · 보안 판단

| 범주 | 판단 |
| --- | --- |
| 확장성 (Scalability) | U1 그대로: 서버 · 사용자 부하 개념 없음, 데이터 규모 = 폴더 항목 수 (1만 항목) · zip 항목 수 (기록만). 작업 스레드 수 변화 없음 |
| 가용성 (Availability) | U1 그대로: 프로세스 격리 (NFR-07) · 오류 경계 (NFR-08). U2 추가 = pane 격리 (BR-N-49), 사라진 위치 자동 복구 (BR-N-48) |
| 보안 (Security) | Security Baseline 미사용 유지. 최소 기준 = NFR-13 (새 레지스트리 쓰기 없음, 외부 통신 없음). 주소창은 실행하지 않음 (프로그램 이름 · URL 거부, 실행 파일은 선택만, 설계 FD Q2-A) |

## 7. U2 범위 밖 NFR

| ID | 담당 unit | 사유 |
| --- | --- | --- |
| NFR-05 칼럼뷰 200ms | U4 | 칼럼뷰 본구현 |
| NFR-09 세션 2초 저장 | U6 | 세션 모델 |
| NFR-11 데이터 안전 | U3 | 파일 조작 (zip 압축 해제 복사는 Windows 기본 동작) |
| NFR-14 · NFR-18 | U1 (변화 없음) | 실행 단축키 엔진 · 상주 프로세스 |

## 8. 측정 시나리오 · 도구 요약

| 도구 | 시나리오 | 판정 대상 |
| --- | --- | --- |
| `tools/measure-startup.ps1` (U1) | 콜드 스타트 10회 | NFR-01 회귀 |
| `tools/measure-folder.ps1` + `--measure-folder` (신규) | 1만 항목 폴더 이동 10회, 1천 항목 자세히 보기 1분 유휴, 필터 10자 입력 2조건, 자동 완성 입력, zip 2종 열기 · 스크롤 | NFR-02, NFR-03 (필터 · 지연), NFR-04 (1), NFR-06 (zip) |
| 검증 메뉴 TV-07 확장 (debug, U1 방식) | 응답 없는 문서용 주소: 해석 · 이동 · 중지 · 교체 보기 4회 | NFR-04 (2) · 교체 보기 해제, NFR-06 (취소) |
| `tools/check.ps1` (U1, 확장) | fmt → clippy → test → 소스 검사 | NFR-13, NFR-17, 회귀 검사 |

- 종료 코드 (U1 `measure-startup.ps1` 과 같음): 0 = 통과, 1 = 기준 미달, 2 = 측정 실패

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T09:02:02Z | 작성 | navigation-nfr-requirements-plan.md Q1 ~ Q9 답변 (모두 A) · AI 판단 항목 |
| 2026-12-08T09:11:17Z | NFR-06 (자동 완성) 행: 창당 동시 1개 · 30초 건너뛰기 → 네트워크 상위에는 자동 완성 작업 제출 0건 (예시 시험), NFR-10 행 자동 완성 로그 삭제, 8절 TV-07 확장에서 자동 완성 제외, 4절 P-10 위치 (`winder-ui` `proptest` 승인) | 사용자 답변 2026-12-08T09:09:08Z (NFR Design Q1-X, `proptest` dev-dependency 승인) |
