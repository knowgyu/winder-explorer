# NFR 요구사항 - U4 column-view

- 출처: `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18), 계획 `column-view-nfr-requirements-plan.md` Q1 ~ Q6 (모두 A, 위임 승인 2026-12-08T15:17:44Z) · AI 판단 항목, U4 Functional Design (`business-rules.md` 16절 넘겨받은 항목)
- U4 의 목적 = 칼럼뷰 완성 + 미리보기 · 세부 정보. 성능 NFR 은 U4 측정으로 Code Generation 검증 단계에서 1차 판정, 최종 판정은 Build and Test
- U1 ~ U3 결정 재사용 (다시 정하지 않음): 측정 환경 = 이 PC (Windows 11 build 26300, 논리 코어 16), release, 다른 무거운 프로그램 종료, 10회 중앙값. UI 감시 (LC-06, 시나리오별 최대값), `ResponsivenessProbe`, 측정 모드 구조 (`--measure-folder`), 종료 코드 0 / 1 / 2, 검사 분담 (기능 = `cargo test`, API 위치 = `check.ps1`, 성능 = 로컬 측정)
- 시험 폴더 · 파일은 측정 도구가 `%TEMP%\winder-measure\` 아래에 만들고 끝나면 지움 (사용자 파일을 건드리지 않음)

## 1. 성능 (Performance)

| ID | 요구 (원 NFR) | U4 목표 · 범위 | 측정 방법 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- | --- |
| NFR-05 | 칼럼뷰 폴더 선택 → 다음 열 첫 항목 200ms (1천 항목 이하 로컬) | 열 선택 · ↓ 이동으로 오른쪽 열 교체 (BR-C-05 · 06 · 19) | 설계 Q1-A. `--measure-folder <cols-1000> --measure-scenario column`: 칼럼뷰 전환 → 하위 폴더 선택 명령 1회 + ↓ 20회 (150 ms 간격) → 선택마다 `next_col_painted_ms` (선택 명령 처리 → 다음 열 첫 항목 그려짐) | 실행 1회 값 = 선택 21회 중앙값, 10회 실행 중앙값 ≤ 200 ms. 선택별 최대값 기록 | U4 측정, Build and Test |
| NFR-02 (칼럼뷰) | 1만 항목 첫 화면 200ms · 전체 1s | 1만 항목 열 (U1 시험 패널 측정 대체, BR-C-58) | `column-large`: `files-10000` 폴더를 열에서 선택 → 그 열 첫 항목 그려짐 · 마지막 묶음 반영, 이어서 끝까지 스크롤 | 첫 항목 ≤ 200 ms, 전체 ≤ 1 s (10회 중앙값), 스크롤 중 UI ≤ 50 ms | U4 측정 |
| NFR-02 · 05 (깊은 경로) | 바깥 이동 재구성 | 깊이 12 경로로 주소 이동 (뿌리 아래 재구성, 대상 열 먼저 열거, BR-C-12) | `column-deep` | 대상 열 첫 항목 ≤ 200 ms, UI ≤ 50 ms. 모든 열 반영 시간 · 메모리 기록 | U4 측정 |
| NFR-03 | UI 스레드 단일 작업 ≤ 50ms (셸 메뉴 · 기본 보기 드롭 예외 유지) | 열 선택 · 키 반복 · 입력 검색 · 묶음 합치기 · 정렬 · 가로 스크롤 (열 12개) · 너비 드래그 · 맞춤 폭 (1만 항목 열, BR-C-25) · 다시 열거 반영 · 오른쪽 패널 전환 · 편집 상자 | LC-06 시나리오별 최대값: `column` (↓ 키 반복 30 ms 간격 50회 포함), `column-large`, `column-deep`, `column-preview`, `column-watch` | 시나리오별 최대값 ≤ 50 ms, `ResponsivenessProbe` 최장 무응답 ≤ 50 ms | U4 측정, Build and Test 회귀 |
| NFR-03 (첫 그리기) | 그래픽 장치 생성 비용 (U1 verification-report 7절) | 설계 Q8-C: 장치 = 작업 스레드 준비, 준비 전 = 테마 배경만 (BR-C-55) | 설계 Q5-A. `column` 시나리오의 첫 전환 (새 프로세스마다 1회) + 같은 실행 안 두 번째 전환: LC-06 최대값, `switch_painted_ms` (전환 명령 → 첫 열 첫 항목 그려짐), `graphics_ready_ms` (준비 시작 → 완료) | 첫 전환 포함 UI ≤ 50 ms. `switch_painted_ms` ≤ 300 ms (첫 전환) · ≤ 200 ms (이후 전환), 10회 중앙값. `graphics_ready_ms` 기록 | U4 측정 |
| NFR-03 (미리보기) | 미리보기 로딩 중 UI 50ms (AC-15-3 · AC-28-2) | 처리기 = 미리보기 스레드 · 별도 프로세스 (BR-C-36), 정보 · 썸네일 = 작업 스레드 | `column-preview`: 100 MB 텍스트 · 100 MB PDF (스크립트 생성) · 이미지 선택, 로딩 중 다른 항목 선택 (취소), 미리보기 창 켠 기본 보기에서 같은 선택 1회 | 로딩 · 취소 중 UI ≤ 50 ms, 최장 무응답 ≤ 50 ms. 표시까지 시간 · 이전 처리기 해제 시간 기록 | U4 측정, 수동 확인 |
| NFR-03 (자동 갱신) | 변경 잦은 폴더 (AC-16-4) | 설계 Q6-A: 같은 열 다시 열거 간격 ≥ max(500 ms, 직전 열거 시간 × 2) (BR-C-48) | `column-watch`: 1만 항목 열이 열린 상태에서 도구가 초당 20개 파일을 30초 생성 | 그동안 UI ≤ 50 ms, 마지막 변경 뒤 열 반영 ≤ 2 s. 다시 열거 횟수 · 작업 스레드 점유 시간 기록 | U4 측정 |
| NFR-04 | 개인 작업 집합 ≤ 100MB | (1) 원 조건 회귀 (1천 항목 · 자세히 · 1분 유휴) (2) 칼럼뷰 실사용 상태 (설계 Q4-A) | (1) `measure-folder.ps1 -IdleSeconds 60` (`idle`) (2) `column-idle`: 깊은 경로 열 12개 (열마다 1천 항목 이하) + 1만 항목 열 1개 + 이미지 파일 선택 (썸네일 · 미리보기 표시) → 1분 유휴 | (1) ≤ 100 MB (2) Winder 프로세스 ≤ 100 MB. 미리보기 대리 프로세스 개인 작업 집합 · 열 1개 · 1만 항목당 증가량 기록 (판정 아님) | U4 측정, Build and Test |
| NFR-06 | 느린 경로 격리 | 응답 없는 네트워크 폴더 열 = 그 열만 대기 표시 (BR-C-23 · 54), 열거 = 작업 스레드, 막히면 교체 (BR-F-39) | TV-07 방식 (응답 없는 문서용 주소 폴더를 열로 엶) → 다른 열 선택 · 스크롤 · 다른 동작, 중지 | 다른 열 · 동작 UI ≤ 50 ms, 중지 = 열 열거 취소 (`Stopped`) | U4 측정 (검증 메뉴) |

### NFR-03 첫 그리기 대체 조건 (설계 Q5-A)

- 기본 = 위 표 (작업 스레드 장치 준비, 예외 없음). requirements NFR-03 변경 없음
- 대체 발동 조건: NFR Design 또는 Code Generation 에서 장치를 작업 스레드에서 준비하는 공개 방법이 없음을 실측 근거와 함께 확인한 경우만
- 대체 내용: NFR-03 1회성 초기화 예외 (칼럼뷰 그래픽 장치 생성, 창당 1회, 상한 150 ms, 매번 Info 로그에 걸린 시간 기록) 로 requirements NFR-03 행 · 변경 이력을 바꾸고 아침 확인 목록에 올림. `switch_painted_ms` 기준은 그대로

## 2. 안정성 · 신뢰성 (Reliability)

| ID | 요구 (원 NFR) | U4 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-07 · 08 (미리보기 격리) | 프로세스 격리 · 셸 확장 오류 방어 | 설계 Q2-A: 처리기는 항상 별도 프로세스로 생성 (Windows 미리보기 대리 프로세스). 프로세스 안 전용 처리기 · 별도 프로세스 생성 실패 = "처리기 없음" 처리 (썸네일 · 아이콘 + 정보, Info 로그). Winder 프로세스에 타사 미리보기 코드 로딩 0건 | 소스 검사: 처리기 생성은 별도 프로세스 생성 플래그만 (프로세스 안 생성 0건). 수동: 대리 프로세스 강제 종료 → Winder 유지 · 해당 미리보기 실패 표시 · 다음 선택에서 다시 생성 | `check.ps1`, 수동 확인 목록 |
| NFR-08 (미리보기 시간 상한) | 응답 없는 처리기 | 설계 Q3-A: 5초 안에 표시되지 않으면 시간 초과 ("미리 볼 수 없습니다" + 썸네일 · 정보, Warn). COM 호출 취소 시도 → 안 풀리면 미리보기 스레드 버리고 새 스레드. 버린 스레드 창당 2개 초과 = 그 창 처리기 미리보기 끔 (썸네일 · 정보만, 창을 다시 열면 복구, Warn) | debug 주입 `PreviewFault::Hang`: 5초 (± 0.5 s) 뒤 시간 초과 표시, 다음 선택 미리보기 정상. 3회 연속 = 처리기 미리보기 꺼짐 · Warn 1건. UI ≤ 50 ms 유지 | U4 검증 (주입), 단위 시험 (상태 기계) |
| NFR-08 (오류 · 패닉) | 셸 확장 오류 방어 | 미리보기 스레드 처리기 호출 · 썸네일 · 속성 처리기 (작업 스레드) · 칼럼뷰 메뉴 · 드래그 (U3 경계) 모두 오류 경계 (C-12) | debug 주입 `PreviewFault::Panic` · `ComError`: 프로세스 유지, 해당 미리보기만 실패 표시, Error (패닉) · Warn (COM 오류) 로그 1건. 메뉴 주입 = U3 `SurfaceMenu` 방식을 칼럼뷰에서 재실행 | U4 검증 (U1 TV-03 방식) |
| NFR-10 | 오류 로그 | 미리보기 실패 · 시간 초과 · 처리기 미리보기 꺼짐 (Warn), 장치 준비 시간 (Info) · 실패 (Warn), 다시 열거 간격이 늘어난 열 (Debug), 열거 실패 (Warn). 파일 내용 기록 없음 | U1 형식 · 순환 그대로 | U1 시험 그대로 |
| NFR-11 | 데이터 안전 (회귀) | 칼럼뷰 조작 = U3 경로 (`IFileOperation`, 셸 드롭 · 붙여넣기), 새 파일 API 없음 | `check.ps1` 파일 API 금지 검사 0건 (U3 규칙 그대로) | `check.ps1` (CI) |

## 3. 호환성 · 시스템 영향 · 배포

| ID | 요구 (원 NFR) | U4 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-01 | 창 첫 프레임 300ms (회귀) | 칼럼뷰 부품 (그래픽 장치 · 미리보기 스레드 · 감시 등록) 은 처음 필요할 때만 생성 | `measure-startup.ps1` 10회 중앙값 ≤ 300 ms, U3 값 대비 증가량 기록 | U4 측정, Build and Test |
| NFR-12 | Windows 11 22H2 (22621)+ | 새 API (미리보기 처리기 · 썸네일 · 속성 시스템 · 변경 알림 · 기본 동사 실행 · Direct3D 11 · DXGI 스왑 체인 · Direct2D 장치 컨텍스트) 모두 22621 이전부터 제공되는 문서화 API | 공개 문서 기준 최소 지원 OS ≤ 22621 (tech-stack-decisions 2절), 이 PC (26300) 실행 | Code Generation 확인 |
| NFR-13 | asInvoker · HKCU 만 · 네트워크 통신 없음 | 처리기 조회 = 셸 연결 API (레지스트리 읽기만), 레지스트리 쓰기 · 권한 상승 · 외부 통신 없음 | 소스 검사: U1 ~ U3 규칙 유지 | `tools/check.ps1` (CI) |
| NFR-15 | Per-Monitor DPI v2 | 열 행 · 아이콘 · 화살표 · 경계 · 미리보기 열 · 썸네일 · 오른쪽 패널 · 편집 상자 | 배율 변경 시 흐림 · 잘림 없음, 너비 = DIP 유지 (BR-C-27) | 수동 확인 목록 (U1 M-12 재실행 포함) |
| NFR-16 | portable 단일 exe | 새 문구 = 문자열 표, 새 외부 파일 · DLL 없음 (Direct3D 11 · DXGI = Windows 시스템 DLL) | `dumpbin /dependents` 결과 = U3 + 시스템 DLL (`d3d11.dll` · `dxgi.dll`) 만 | Build and Test |

## 4. 유지보수성 (Maintainability)

| 항목 | 기준 |
| --- | --- |
| 툴체인 · 정적 검사 · unsafe 경계 | U1 그대로 |
| 의존성 | 새 crate 없음. `windows` feature 추가만 (tech-stack-decisions 2절) |
| 테스트 (NFR-17) | `winder-core` 순수 로직 예시 시험 + PBT P-01 ~ P-09 (business-logic-model 13절), 예시 기반 전수 (`preview_slot` · `preview_target` 표, 키 표 추가분, 문자열 표). 미리보기 시간 상한 · 스레드 교체 = 순수 상태 기계로 분리해 예시 시험. 예시 = `tests/<주제>.rs`, 속성 = `tests/<주제>_prop.rs` |
| 회귀 검사 | 기능 = `cargo test` (CI): 열 상태 불변 조건 (요구 7절), 키 표 중복 없음 (Ctrl+Shift+9 · Alt+P · Alt+Shift+P 포함), 문자열 표 전수, 한글 리터럴 검사. API 위치 = `check.ps1` 확장 (tech-stack-decisions 4절). 성능 = CI 밖 로컬 측정 |
| CI | U1 그대로 (`check.ps1`), 검사 항목 추가뿐 |

## 5. 사용성 · 접근성 (Usability)

| 항목 | 기준 | 검증 |
| --- | --- | --- |
| 키보드 조작 | 칼럼뷰 모든 동작 키보드 가능 (BR-C-28 ~ 30, U3 `Column` 키 표), 오른쪽 패널 = Alt+P · Alt+Shift+P | 수동 확인 목록 |
| 화면 낭독기 | 칼럼뷰 UI Automation 1차 제외 (요구 8절) 유지. 오른쪽 패널 · 세부 정보 = 표준 컨트롤 기반이면 이름 읽힘 (Code Generation 확인) | 수동 확인 |
| 고대비 · 한국어 · IME | 고대비 = 시스템 색 (BR-C-57), 새 문구 한국어 (Strings 표), 편집 상자 한글 조합 (U1 M-10 재실행) | 수동 확인 |

## 6. 확장성 · 가용성 · 보안 판단

| 범주 | 판단 |
| --- | --- |
| 확장성 | 서버 부하 없음. 규모 = 열 수 (12개 확인, 상한 없음) · 열당 항목 수 (1만 확인) · 변경 알림 빈도 (초당 20개 확인) |
| 가용성 | U1 그대로 (프로세스 격리 · 오류 경계). U4 추가 = 미리보기 처리기 별도 프로세스, 미리보기 스레드 교체 · 시간 상한 |
| 보안 | Security Baseline 미사용 유지. 최소 기준 = NFR-13. 타사 미리보기 코드는 Winder 프로세스에 로딩하지 않음 (Q2-A). 로그에 파일 내용 없음 |

## 7. U4 범위 밖 NFR

| ID | 담당 unit | 사유 |
| --- | --- | --- |
| NFR-09 세션 2초 저장 | U6 | 칼럼뷰 상태는 직렬화 가능한 순수 값으로만 준비 |
| NFR-14 · NFR-18 | U1 (변화 없음) | 실행 단축키 엔진 · 상주 프로세스 |

## 8. 측정 시나리오 · 도구 요약

| 도구 | 시나리오 | 판정 대상 |
| --- | --- | --- |
| `tools/measure-startup.ps1` (U1) | 콜드 스타트 10회 | NFR-01 회귀 |
| `tools/measure-folder.ps1` (U2, 확장) | 기존 `navigate` · `idle` 등 + 칼럼뷰 `column`, `column-large`, `column-deep`, `column-preview`, `column-watch`, `column-idle`. 시험 폴더 추가 생성: `cols-1000` (하위 폴더 50 × 파일 1천 + 파일 950), 깊이 12 경로, 100 MB 텍스트 · 100 MB PDF · 이미지, 변경 생성기 (초당 20개) | NFR-05, NFR-02 (칼럼뷰), NFR-03 (전 시나리오 · 첫 그리기 · 미리보기 · 자동 갱신), NFR-04 (1) (2) |
| `tools/measure-ops.ps1` (U3) | 회귀 1회 | U3 NFR 회귀 |
| 검증 메뉴 (debug) | TV-05 (칼럼뷰 열 1개로 대체), TV-07 확장 (응답 없는 폴더 열), `PreviewFault` 주입 (`Panic` · `ComError` · `Hang`), U3 `SurfaceMenu` 칼럼뷰 재실행 | NFR-06, NFR-08 |
| 수동 확인 목록 (U4 verification) | U1 M-10 · M-12 재실행, 대리 프로세스 강제 종료, DPI, 고대비, 미리보기 표시 (이미지 · PDF · 텍스트 · 처리기 없음) | NFR-07 · 08 · 15, 사용성 |
| `tools/check.ps1` (확장) | fmt → clippy → test → 소스 검사 | NFR-08 (프로세스 안 생성 0건), NFR-11, NFR-13, NFR-17 |

- 종료 코드 (U1 ~ U3 와 같음): 0 = 통과, 1 = 기준 미달, 2 = 측정 실패
- 시험 파일 디스크 사용량 약 400 MB (100 MB 파일 2개 + 폴더 나무 + 1만 항목). 여유 부족 시 종료 코드 2

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:36:55Z | 작성 | column-view-nfr-requirements-plan.md Q1 ~ Q6 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
