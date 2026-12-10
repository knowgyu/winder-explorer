# NFR Requirements 계획 - U4 column-view

## 1. 입력

- `aidlc-docs/construction/column-view/functional-design/` (4개 파일, 특히 business-rules.md 16절 "NFR Requirements (U4) 로 넘기는 항목" · "사용자 확인 항목", BR-C-19 · 25 · 34 ~ 36 · 48 · 55 · 56)
- `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18, 특히 NFR-02 · 03 · 04 · 05 · 08), 6절 기술 제약 (공개 API 만, crate 추가는 사용자 확인), 9절 위험 (셸 확장 네이티브 비정상 종료)
- `aidlc-docs/inception/application-design/application-design.md` (셸 확장 방어: 미리보기 = Windows 별도 프로세스 (prevhost.exe), 설계 Q6-A)
- U1 ~ U3 결정 (다시 묻지 않고 재사용):
  - U1 `foundation/nfr-requirements/` · `nfr-design/`: 측정 환경 = 이 PC · release · 10회 중앙값, LC-06 UI 감시 · `ResponsivenessProbe`, LC-03 막힌 작업 스레드 교체 (BR-F-39), LC-09 RenderContext (교체 가능 추상화, 스왑 체인 전환 가능 Q8-A), LC-10 아이콘 캐시 LRU 512, 의존성 = `windows` · `windows-core` · (dev) `proptest`
  - U1 `verification-report.md` 4.5 · 7절: TV-05 1만 항목 첫 화면 31.3 ms · 전체 61.8 ms · 스크롤 50 ms 초과 0건, 첫 Direct2D 그리기 58.9 ~ 156.9 ms (debug) · 55 ~ 60 ms (다시 만들 때 1 ms 미만)
  - U2 `navigation/nfr-requirements/`: `--measure-folder` 구조 (시나리오 · CSV 계약 · `tools/measure-folder.ps1` · 종료 코드 0 / 1 / 2), NFR-04 원 조건 (1천 항목 · 자세히 · 1분 유휴)
  - U3 `file-operations/nfr-requirements/`: NFR-03 예외 확장 (셸 메뉴 · 기본 보기 드롭), `--measure-ops` · `tools/measure-ops.ps1`, 오류 주입 지점 방식 (`OpsFault`)
- 환경: Rust 1.95.0 stable, x86_64-pc-windows-msvc, Windows 11 build 26300, 논리 코어 16
- 위임: 모든 질문 · 승인 = 추천값 (audit.md 2026-12-08T15:17:44Z)

## 2. U4 해당 NFR (초안)

| NFR | U4 해당 여부 | U4 에서 다루는 범위 |
| --- | --- | --- |
| NFR-01 창 표시 300ms | 회귀 | 칼럼뷰 부품은 처음 필요할 때 만듦 (그래픽 장치 · 미리보기 스레드 포함). 첫 프레임 전 추가 작업 없음 확인 |
| NFR-02 1만 항목 표시 | 해당 | 칼럼뷰 1만 항목 열 (U1 시험 패널 측정을 본구현으로 대체, BR-C-58) |
| NFR-03 UI 스레드 50ms | 해당 | 열 선택 · 키 반복 · 묶음 합치기 · 정렬 · 가로 스크롤 · 너비 조절 · 맞춤 폭 · 다시 열거 반영 · 미리보기 로딩 · 첫 그리기 장치 준비 (Q5) |
| NFR-04 메모리 100MB | 해당 | 열 여러 개 · 1만 항목 열 · 썸네일 · 미리보기 (Q4) |
| NFR-05 칼럼뷰 200ms | 해당 (완성) | 폴더 선택 → 다음 열 첫 항목 표시 (Q1) |
| NFR-06 느린 경로 격리 | 해당 | 응답 없는 네트워크 폴더 열: 열 단위 대기 표시, 다른 열 · pane 영향 없음, 막힌 작업 스레드 교체 (BR-F-39) |
| NFR-07 프로세스 격리 | 일부 | 미리보기 처리기 = 별도 프로세스 (Q2) |
| NFR-08 셸 확장 오류 방어 | 해당 | 미리보기 처리기 (Q2 · Q3), 썸네일 · 속성 처리기, 칼럼뷰 메뉴 · 드래그 (U3 경계 재사용) |
| NFR-09 세션 2초 저장 | 이후 unit | U6 (칼럼뷰 상태는 직렬화 가능한 순수 값으로만 준비) |
| NFR-10 오류 로그 | 해당 | 미리보기 실패 · 시간 초과, 장치 준비 시간 · 실패, 감시 다시 열거 빈도 |
| NFR-11 데이터 안전 | 회귀 | 칼럼뷰 조작 = U3 `IFileOperation` 경로 그대로, 새 파일 API 없음 |
| NFR-12 지원 OS | 확인 | 미리보기 처리기 · 썸네일 · 속성 · 변경 알림 · Direct3D 11 · Direct2D 장치 컨텍스트 API 의 22621 지원 |
| NFR-13 권한 · 시스템 영향 | 해당 | 처리기 조회 = 레지스트리 읽기만 (셸 연결 API), 레지스트리 쓰기 · 외부 통신 없음 |
| NFR-14 · NFR-18 | 변화 없음 | - |
| NFR-15 DPI v2 | 해당 | 열 · 경계 · 미리보기 열 · 오른쪽 패널 · 썸네일 배율 |
| NFR-16 portable exe | 해당 | 새 문구 = 문자열 표, 새 외부 파일 · DLL 없음 |
| NFR-17 테스트 | 해당 | PBT P-01 ~ P-09, 열 상태 불변 조건 (요구 7절) |

## 3. 실행 체크리스트

- [x] Step 1: Functional Design 분석 (U4 해당 NFR 식별, 위 2절 · 넘겨받은 항목 = business-rules.md 16절)
- [x] Step 2: 질문 답변 수집 (4절, 위임 추천값)
- [x] Step 3: 답변 모호성 검토 (모호함 없음, 후속 질문 없음)
- [x] Step 4: `aidlc-docs/construction/column-view/nfr-requirements/nfr-requirements.md` 작성 (U4 NFR 별 측정 방법 · 합격 기준 · 검증 단계)
- [x] Step 5: `aidlc-docs/construction/column-view/nfr-requirements/tech-stack-decisions.md` 작성 (U3 대비 변경분: `windows` feature 추가 · 측정 도구 확장 · 검사 도구)
- [x] Step 6: PBT-09 준수 확인 (U1 `proptest` 설정 재사용, 새 생성기 위치 · seed 보관) - 준수
- [x] Step 7: Functional Design 반영 (Q3 · Q6 결과를 business-rules.md BR-C-36 · 48 에 반영, 변경 이력 행)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요

## Question 1 [중요]
NFR-05 (폴더 선택 → 다음 열 첫 항목 200 ms) 의 측정 · 판정 방법은?

A) U2 `--measure-folder` 에 칼럼뷰 시나리오 추가 (`tools/measure-folder.ps1` 확장, 새 도구 없음)
- 시험 폴더 `cols-1000` (스크립트 생성): 뿌리 = 하위 폴더 50개 + 파일 950개, 하위 폴더마다 파일 1천 개
- `column`: 칼럼뷰 전환 → 첫 열 그려짐 → 하위 폴더를 선택 명령 (클릭과 같은 `ColumnSelect`) 으로 고르고, 이어서 ↓ 20회 (150 ms 간격) → 선택마다 "선택 명령 처리 시각 → 다음 열 첫 항목 그려진 시각" (`next_col_painted_ms`)
- 판정: 실행 1회 = 선택 21회 값의 중앙값, 10회 실행 중앙값 ≤ 200 ms. 선택별 최대값은 기록

B) 칼럼뷰 전용 새 측정 모드 (`--measure-column` + `tools/measure-column.ps1`)

C) 수동 확인 (화면 녹화 프레임 세기)

X) Other (please describe after [Answer]: tag below)

**추천**: A (U2 측정 구조 · CSV 계약 · 종료 코드를 그대로 쓰고, 같은 시험 폴더 생성 스크립트에 칼럼뷰 폴더만 더함. 선택 21회로 열거 지연 한 번의 흔들림을 줄임. C 는 반복 · 회귀가 안 됨)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 2 [중요]
미리보기 처리기 격리 (NFR-08 · NFR-07) 는? (대부분의 처리기는 Windows 미리보기 대리 프로세스 (prevhost.exe) 에서 실행되도록 등록되어 있지만, 일부 타사 처리기는 "프로세스 격리 끔" 으로 등록되어 호출한 프로세스 안에서만 실행됨)

A) 프로세스 밖 생성만: 처리기를 항상 별도 프로세스로 생성 (Windows 미리보기 대리 프로세스). 프로세스 안 전용 처리기 · 별도 프로세스 생성 실패 = "처리기 없음" 과 같게 처리 (썸네일 · 아이콘 + 정보, Info 로그). Winder 프로세스 안에는 타사 미리보기 코드가 절대 올라오지 않음

B) 프로세스 밖 우선, 안 되면 프로세스 안 생성 (오류 경계만, 네이티브 비정상 종료는 막지 못함)

C) 모두 프로세스 안 생성 (오류 경계만)

X) Other (please describe after [Answer]: tag below)

**추천**: A (미리보기는 파일을 고를 때마다 자동 실행되는 타사 코드라 위험 노출이 가장 큼. 별도 프로세스면 처리기의 비정상 종료 · 메모리 누수가 Winder 창을 죽이거나 NFR-04 를 깨지 못함. 잃는 것은 일부 타사 처리기의 미리보기뿐이고 그 경우도 썸네일 · 정보는 보임)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 3 [중요]
미리보기 처리기가 응답하지 않을 때 (처리기 로딩 · 표시 호출이 끝나지 않음) 의 시간 상한과 처리는?

A) 상한 5초: 5초 안에 표시되지 않으면 "미리 볼 수 없습니다" + 썸네일 · 아이콘 + 정보, Warn 로그. 막힌 호출은 COM 호출 취소를 먼저 시도하고, 안 풀리면 그 미리보기 스레드를 버리고 새 스레드로 다음 미리보기 (U1 막힌 작업 스레드 교체와 같은 방식). 버린 스레드가 창당 2개를 넘으면 그 창의 처리기 미리보기를 끄고 썸네일 · 정보만 (창을 다시 열면 복구, Warn 로그)

B) 상한 없음: "불러오는 중" 유지, 다른 항목 선택 시 해제 시도만

C) A 와 같은 처리, 상한 2초

X) Other (please describe after [Answer]: tag below)

**추천**: A (UI 스레드는 처리기와 분리되어 멈추지 않지만, 상한이 없으면 막힌 처리기 하나 때문에 그 창의 미리보기가 계속 비어 있음. 5초는 100MB PDF 같은 큰 파일의 정상 로딩을 끊지 않을 여유. C 는 큰 파일을 시간 초과로 잘못 판정할 수 있음)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 4
칼럼뷰의 메모리 기준 (NFR-04 원 조건 = 1천 항목 · 자세히 보기 · 1분 유휴) 은?

A) 칼럼뷰 판정 시나리오 추가: 깊은 경로 열 12개 (각 열 1천 항목 이하) + 1만 항목 열 1개 + 이미지 파일 선택 (썸네일 · 미리보기 표시) 상태로 1분 유휴 → Winder 프로세스 개인 작업 집합 ≤ 100 MB. 미리보기 대리 프로세스 메모리는 별도 기록 (판정 아님, 다른 프로세스). 열 수 · 항목 수 상한은 두지 않고 열 1개 · 1만 항목당 증가량 기록

B) 원 조건만 판정, 칼럼뷰는 기록만

C) 칼럼뷰 전용 상한 150 MB

X) Other (please describe after [Answer]: tag below)

**추천**: A (칼럼뷰는 여러 폴더를 동시에 들고 있어 자세히 보기보다 무거운 경우라 같은 100 MB 를 실사용 상태로 확인. 예상치 (항목 1만 개 약 3 MB, 아이콘 LRU 약 1 MB, 썸네일 1장 최대 4 MB, 그래픽 장치) 로 여유가 있음)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 5 [중요]
칼럼뷰 첫 그리기 (설계 Q8-C: 그래픽 장치를 작업 스레드에서 준비) 의 판정 기준과 대체 조건은?

A) 첫 전환 포함 UI 단일 작업 ≤ 50 ms 판정 + 화면 지연 기준: 전환 → 첫 열 첫 항목 그려짐 ≤ 300 ms (창에서 첫 전환, 장치 준비 포함) · ≤ 200 ms (이후 전환). 작업 스레드 준비가 기술적으로 불가하다고 NFR Design · Code Generation 에서 확인되면 대체 = NFR-03 1회성 예외 (창당 1회, 상한 150 ms, 매번 Info 기록) 로 requirements NFR-03 을 바꾸고 아침 확인 목록에 올림

B) 첫 그리기는 판정 제외 (기록만), UI 50 ms 는 그 밖 그리기에만

C) UI 50 ms 만 판정, 화면 지연 기준 없음

X) Other (please describe after [Answer]: tag below)

**추천**: A (설계 Q8-C 의 목적인 "UI 정지 없음" 을 판정으로 고정하고, 사용자가 보는 빈 화면 시간도 상한을 둠. 대체 경로의 상한 (150 ms) 을 미리 정해 두어 불가 판명 시 기준 없이 늘어나지 않음)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 6
변경이 잦은 폴더 (다운로드 · 로그 폴더 등) 가 열에 열려 있을 때 자동 갱신 (설계 Q9-A: 500 ms 묶음 → 그 열 다시 열거) 의 부하 기준은?

A) 적응형 최소 간격: 같은 열의 다시 열거 간격 ≥ max(500 ms, 직전 열거 시간 × 2). 판정 시나리오 `column-watch`: 1만 항목 열에서 초당 20개 파일 생성 30초 → 그동안 UI ≤ 50 ms, 마지막 변경 뒤 열 반영 ≤ 2초, 작업 스레드 점유율 기록

B) 500 ms 고정 묶음 (열거 시간과 무관)

C) 1초 고정 묶음

X) Other (please describe after [Answer]: tag below)

**추천**: A (작은 폴더는 500 ms 로 빠르게 반영하고, 큰 폴더는 열거 시간에 비례해 간격을 늘려 작업 스레드가 다시 열거만 하는 상태를 막음. B 는 1만 항목 · 네트워크 폴더에서 작업 스레드를 계속 점유할 수 있음)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 측정 환경 · 방식 | U1 ~ U3 그대로: 이 PC, release, 다른 무거운 프로그램 종료, 10회 중앙값, LC-06 최대값 · `ResponsivenessProbe`, 종료 코드 0 / 1 / 2 | U1 Q7-A · Q8-A |
| 측정 도구 | 새 스크립트 없음. `--measure-folder` 시나리오 추가 (`column`, `column-large`, `column-deep`, `column-preview`, `column-watch`, `column-idle`) + `tools/measure-folder.ps1` 의 시험 폴더 생성 · 판정 확장 | Q1-A, U2 도구 구조 |
| NFR-02 (칼럼뷰) | `column-large`: 1만 항목 폴더 선택 → 그 열 첫 항목 그려짐 ≤ 200 ms, 마지막 묶음 반영 ≤ 1 s, 끝까지 스크롤 중 UI ≤ 50 ms (U1 TV-05 를 본구현으로 대체) | NFR-02, BR-C-58 |
| NFR-03 시나리오 | 열 선택 · ↓ 키 반복 (30 ms 간격 50회) · 입력 검색 · 가로 스크롤 (열 12개) · 너비 드래그 · 맞춤 폭 (1만 항목 열) · 다시 열거 반영 (1만 항목) · 미리보기 로딩 · 취소 · 오른쪽 패널 전환 = 모두 LC-06 최대값 ≤ 50 ms. 셸 메뉴 구간은 U1 대로 판정 제외 | NFR-03, BR-C-25 · 48 |
| 미리보기 응답 (AC-15-3 · AC-28-2) | `column-preview`: 100 MB 텍스트 · 100 MB PDF (스크립트 생성) · 이미지 선택 → 로딩 중 UI ≤ 50 ms · 최장 무응답 ≤ 50 ms, 로딩 중 다른 항목 선택 → 이전 처리기 해제 시간 기록, 표시까지 시간 기록. 미리보기 창 (기본 보기 대상) 도 같은 시나리오 1회 | AC-15-3, AC-28-2 |
| 오류 주입 (NFR-08) | debug 주입 지점 `PreviewFault` (`Panic` · `ComError` · `Hang`) 를 미리보기 스레드 처리기 호출 앞에 둠 (U3 `OpsFault` 방식). 판정: 프로세스 유지, 해당 미리보기만 실패 표시, Error · Warn 로그 1건, `Hang` = 5초 뒤 시간 초과 표시 · 다음 미리보기 정상 | NFR-08, Q3-A |
| 썸네일 · 속성 처리기 | 작업 스레드 (`PreviewInfo` · `Details`) + 오류 경계, 막히면 U1 막힌 작업 스레드 교체 (BR-F-39). 썸네일은 셸 썸네일 API (셸이 정하는 격리 그대로) | NFR-08, BR-C-34 · 41 |
| NFR-06 | TV-07 방식 (응답 없는 문서용 주소 폴더를 열로 엶) → 그 열만 대기 표시, 다른 열 · 다른 동작 UI ≤ 50 ms, 중지 = 열 열거 취소 | NFR-06, BR-C-54 |
| 깊은 경로 | `column-deep`: 깊이 12 경로를 주소창으로 이동 (뿌리 아래 재구성) → 모든 열 반영 시간 · UI 최대 · 메모리 기록, 대상 열 첫 항목 ≤ 200 ms (대상 열 먼저 열거, BR-C-12) | BR-C-12 |
| NFR-01 회귀 | `measure-startup.ps1` ≤ 300 ms, U3 값 대비 증가량 기록 (칼럼뷰 부품은 처음 필요할 때만 생성) | US-33 회귀 |
| 새 crate | 없음. `windows` feature 추가만 (Direct3D 11 · DXGI, tech-stack-decisions 2절). 새 crate 가 필요해지면 crate 없는 대안을 택하고 아침 확인 목록에 올림 | requirements 6절, CLAUDE.md 2절, 위임 지시 |
| NFR-12 API 확인 | 미리보기 처리기 · 썸네일 · 속성 시스템 · 변경 알림 · 기본 동사 실행 · Direct3D 11 · DXGI 스왑 체인 · Direct2D 장치 컨텍스트 = 모두 22621 이전부터 제공되는 문서화된 API, Code Generation 에서 확인 결과 기록 | NFR-12 |
| 보안 · 시스템 영향 | Security Baseline 미사용 유지. 처리기 조회 = 셸 연결 API 로 읽기만, 레지스트리 쓰기 · 외부 통신 없음. 로그에 파일 내용 없음 | NFR-13, NFR-10 |
| 사용성 · 접근성 | 칼럼뷰 UI Automation 1차 제외 (요구 8절) 유지, 모든 칼럼뷰 동작 키보드 가능 (BR-C-28 ~ 30), 고대비 = 시스템 색, 오른쪽 패널 = 키 (Alt+P · Alt+Shift+P) · 메뉴 | requirements 8절, BR-C-57 |
| PBT | U1 설정 재사용 (`proptest` 256 사례, `proptest-regressions/` 커밋, 축소 켜짐), 새 생성기 = `tests/common/mod.rs` (폴더 나무 · 칼럼뷰 명령 순서 · 너비 조절 순서) | PBT-07 ~ 09, business-logic-model 13절 |
| 확장성 · 가용성 | U1 판단 그대로 (서버 부하 없음). 규모 = 열 수 (12개 확인, 상한 없음) · 열당 항목 수 (1만 확인) | U1 nfr-requirements 6절 |
