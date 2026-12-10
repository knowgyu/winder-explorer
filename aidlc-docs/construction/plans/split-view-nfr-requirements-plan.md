# NFR Requirements 계획 - U5 split-view

## 1. 입력

- `aidlc-docs/construction/split-view/functional-design/` (4개 파일, 특히 BR-S-06 · 07 · 09 · 10 · 25, business-logic-model 11절 속성 P-01 ~ 05)
- `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18, 특히 NFR-03 · 04 · 06 · 17), 6절 기술 제약 (공개 API 만, crate 추가는 사용자 확인)
- U1 ~ U4 결정 (다시 묻지 않고 재사용):
  - 측정 환경 = 이 PC · release · 10회 중앙값, LC-06 UI 감시 · `ResponsivenessProbe`, 종료 코드 0 / 1 / 2
  - `--measure-folder` 시나리오 구조 · `tools/measure-folder.ps1`, 오류 주입 지점 방식 (U3 `OpsFault`, U4 `PreviewFault`)
  - 참고 실측: 1 pane 유휴 9.0 MB (U4 `idle`), 칼럼뷰 사용 유휴 59.4 MB (U4 `column-idle`, 그래픽 장치 포함), 기본 보기 4개 동시 8.0 MB (U1 스파이크 S4)
- 환경: Rust 1.95.0 stable, x86_64-pc-windows-msvc, Windows 11 build 26300, 논리 코어 16

## 2. U5 해당 NFR (초안)

| NFR | U5 해당 여부 | U5 에서 다루는 범위 |
| --- | --- | --- |
| NFR-01 창 표시 300ms | 회귀 | 처음 창 = 1분할, 다른 pane 은 처음 보일 때 만듦. 첫 프레임 전 추가 작업 없음 |
| NFR-02 · 05 | 회귀 | pane 마다 같은 기준 (4분할에서 한 pane 의 1만 항목 열거) |
| NFR-03 UI 스레드 50ms | 해당 | 레이아웃 전환 (셸 보기 생성 · 해제 포함), 경계 끌기, 창 크기 변경, 활성 pane 전환 · 트리 추종, 숨긴 pane 다시 보이기 (Q2) |
| NFR-04 메모리 100MB | 해당 (추가 기준) | 원 조건 (1분할) 회귀 + 4분할 기준 신설 (Q1) |
| NFR-06 느린 경로 격리 | 해당 (완성) | 한 pane 대기 중 다른 pane · 트리 · 레이아웃 · 경계 조작 NFR-03 유지 (Q3) |
| NFR-07 · 08 | 회귀 | pane 늘어도 셸 확장 경계 그대로 |
| NFR-09 세션 저장 | 이후 unit | U6 (레이아웃 · 비율 · pane 위치는 직렬화 가능한 순수 값으로만 준비) |
| NFR-10 오류 로그 | 해당 | 레이아웃 전환 · pane 생성 · 해제 실패, 레이아웃 시간 |
| NFR-11 · 13 · 14 · 16 · 18 | 변화 없음 | 새 파일 API · 레지스트리 · 외부 파일 없음 |
| NFR-12 지원 OS | 확인 | `DeferWindowPos` · 셸 보기 생성 · 해제 = 22621 이전부터 있는 API |
| NFR-15 DPI v2 | 해당 | 경계 · 최소 크기 · 테두리 DIP 배율, 모니터 이동 때 비율 유지 |
| NFR-17 테스트 | 해당 | "분할 레이아웃 상태" 단위 시험 필수 (요구 원문), PBT P-01 ~ 05 |

## 3. 실행 체크리스트

- [x] Step 1: Functional Design 분석 (U5 해당 NFR 식별, 위 2절)
- [x] Step 2: 질문 답변 수집 (4절, 모두 추천값)
- [x] Step 3: 답변 모호성 검토 (모호함 없음)
- [x] Step 4: `aidlc-docs/construction/split-view/nfr-requirements/nfr-requirements.md` 작성 (U5 NFR 별 측정 방법 · 합격 기준 · 검증 단계)
- [x] Step 5: `aidlc-docs/construction/split-view/nfr-requirements/tech-stack-decisions.md` 작성 (U4 대비 변경분)
- [x] Step 6: PBT-09 준수 확인 (U1 `proptest` 설정 재사용, 새 생성기 위치) - 준수

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요

## Question 1 [중요]
4분할 메모리 기준은 무엇입니까? (NFR-04 원문은 1분할 조건만 정함)

A) 4분할 · pane 마다 1천 항목 폴더 · 자세히 보기 · 1분 유휴 = 개인 작업 집합 150 MB 이하. 원 조건 (1분할) 100 MB 는 회귀로 유지. 칼럼뷰 pane 섞인 경우는 기록만
B) 4분할도 100 MB 이하
C) 4분할은 기록만 (기준 없음)
X) Other (please describe after [Answer]: tag below)

**추천**: A (1 pane 9 MB · 기본 보기 4개 8 MB 실측 기준으로 여유가 크지만, 셸 보기마다 Windows 가 쓰는 메모리가 폴더 · 확장에 따라 달라 100 MB 고정은 위험. 150 MB 는 넘으면 숨은 누수 신호로 볼 수 있는 값)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:32:47Z)

## Question 2 [중요]
레이아웃 전환 · 다시 보이기의 시간 기준은 무엇입니까?

A) 전환 명령 → 모든 pane 사각형 배치 (첫 프레임) ≤ 100 ms, 새로 보이는 pane 의 첫 항목 표시 ≤ 300 ms (1천 항목 로컬 폴더, 1 → 4 분할), 전환 중 UI 단일 작업 ≤ 50 ms. 경계 끌기 · 창 크기 변경 중 UI ≤ 50 ms (4분할, pane 마다 1천 항목)
B) A 와 같지만 새 pane 첫 항목 ≤ 200 ms (NFR-05 와 같은 값)
C) 시간은 기록만, UI 50 ms 만 판정
X) Other (please describe after [Answer]: tag below)

**추천**: A (셸 보기 3개를 한 메시지씩 나눠 만들므로 마지막 pane 은 첫 pane 보다 늦음. 300 ms = 창 표시 기준과 같은 체감 한도)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:32:47Z)

## Question 3
pane 격리 (NFR-06) 는 어떻게 확인합니까?

A) debug 주입 지점 `PaneFault::HangEnumerate(pane)` 로 한 pane 의 열거를 멈추게 하고, 그동안 다른 pane 이동 · 트리 · 레이아웃 전환 · 경계 끌기 = UI ≤ 50 ms, 멈춘 pane 만 대기 표시 · 중지 가능. 실제 응답 없는 네트워크 주소 시험은 TV-07 과 함께 Build and Test (사용자 승인 뒤)
B) 실제 응답 없는 네트워크 주소로만 확인 (매번 승인 필요)
X) Other (please describe after [Answer]: tag below)

**추천**: A (네트워크 접속 없이 자동 시험으로 반복 가능, 실제 경로 확인은 한 번만 승인 받아 함께 실행)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:32:47Z)

## Question 4
U5 측정 실행 범위는 무엇입니까?

A) `--measure-folder` 시나리오 3개 추가 (`split` = 전환 · 새 pane 첫 항목 · 활성 전환, `split-drag` = 경계 끌기 · 창 크기 변경, `split-idle` = 4분할 1분 유휴 메모리) + 오류 주입 1개 (Q3) + U1 ~ U4 시나리오 회귀 (`startup`, `navigate`, `column`, `idle`). 약 40분
B) A 에서 회귀는 `startup` · `idle` 만 (약 20분)
X) Other (please describe after [Answer]: tag below)

**추천**: A (분할은 기존 모든 pane 경로를 다시 거치므로 회귀 범위가 넓음. 묶음 실행 1회로 진행)

[Answer]: A (사용자 '모두 추천값' 2026-12-10T12:32:47Z)

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 측정 환경 · 방식 | U1 ~ U4 그대로: 이 PC, release, 10회 중앙값, LC-06 최대값, 종료 코드 0 / 1 / 2 | U1 Q7-A · Q8-A |
| 새 crate | 없음. 필요하면 crate 없는 대안을 택하고 사용자에게 먼저 질문 | requirements 6절, CLAUDE.md 2절 |
| NFR-12 API | `DeferWindowPos`, `IExplorerBrowser` 생성 · `Destroy`, `SetCapture`, 커서 = 모두 22621 이전부터 문서화된 API, Code Generation 에서 확인 기록 | NFR-12 |
| NFR-15 | 경계 4 DIP · 테두리 2 DIP · `PANE_MIN` = DIP 단위, 배율 다른 모니터 이동 때 비율 유지 · 다시 배치 (수동 확인 = Build and Test) | NFR-15 |
| 보안 · 시스템 영향 | Security Baseline 미사용 유지. 새 레지스트리 · 외부 통신 없음 | NFR-13 |
| 사용성 · 접근성 | 모든 분할 동작 키보드 가능 (레이아웃 · pane 이동 키), 경계 키보드 조절은 1차 제외 (메뉴 · 두 번 클릭 균등으로 대신), 활성 테두리 고대비 = 시스템 강조 색 | BR-S-16 · 17 |
| PBT | U1 설정 재사용 (`proptest` 256 사례, `proptest-regressions/` 커밋), 새 생성기 = `tests/common/mod.rs` (레이아웃 · 비율 · 영역 · 분할 명령 순서) | PBT-07 ~ 09, business-logic-model 11절 |
| 확장성 · 가용성 | pane 상한 4 (요구 FR-10), 서버 부하 없음 | FR-10 |
