# U5 split-view 검증 보고서

- 대상: 계획 `aidlc-docs/construction/plans/split-view-code-generation-plan.md` S1 ~ S22, 작성 2026-12-11
- 자동 검증 (S17 · S21) = 실행 완료, 측정 · 화면 확인 (S22) = 4절 (결과는 4.1절)
- 판정 표기: 통과 · 실패 · 측정 대기 (S22) · 수동 (Build and Test 사용자 확인)

## 1. 요약

### 1.1 NFR 판정

| NFR | 기준 | 확인 방법 | 결과 |
| --- | --- | --- | --- |
| NFR-03 레이아웃 전환 | 첫 프레임 ≤ 100 ms, 새 pane 첫 항목 ≤ 300 ms, UI ≤ 50 ms | `split` (release) | 첫 프레임 max 77.9 통과, 새 pane 첫 항목 max 199.3 통과, UI max 52.4 실패 (K-U5-04) |
| NFR-03 활성 전환 | UI ≤ 50 ms | `split` 안 활성 4회, TV-08 (2) | TV-08 (2) 통과 (debug), `split` 안 포함 (위 UI max) |
| NFR-03 경계 끌기 | UI ≤ 50 ms | `split-drag` (release) | 실시간 배치 max 51.5 · 55.7 실패 → 대체 방식 (놓을 때 1회 배치) 적용, 1회 배치 비용은 K-U5-04 |
| NFR-04 회귀 | 1분할 ≤ 100 MB | `idle` | 8.9 MB 통과 |
| NFR-04 4분할 (신설) | ≤ 150 MB | `split-idle` 60 s | 10.5 MB 통과 |
| NFR-01 회귀 | 첫 프레임 ≤ 300 ms | `measure-startup.ps1` | release 중앙값 134.8 ms 통과 |
| NFR-02 · 05 회귀 | 1만 항목 · 칼럼뷰 200 ms | `navigate` · `column` | 1만 항목 첫 화면 105.8 · 열거 77.1 · UI 28.2 통과, 칼럼뷰 다음 열 3.1 통과 (칼럼뷰 UI 는 4.1절) |
| NFR-06 pane 격리 | 한 pane 멈춤 중 다른 pane · 분할 조작 UI ≤ 50 ms | TV-08 (3), `split-fault` (debug) | TV-08 (3) 통과 (50 ms 초과 0건, 최장 무응답 0 ms), `split-fault` debug 1회 UI 최대 43.5 ms |
| NFR-07 · 08 | 프로세스 격리 · 셸 확장 오류 방어 | `--verify safe` | 회귀 없음 (TV-03 실패 = 알려진 검증기 항목 V-1 그대로, 2절) |
| NFR-10 · 11 · 13 · 14 · 16 · 18 | 로그 · 데이터 안전 · 레지스트리 · 외부 통신 | `tools/check.ps1` | 통과 |
| NFR-15 | DIP 단위 · 모니터 이동 | 수동 | 수동 (Build and Test) |
| NFR-17 | 속성 시험 | `split_prop` 1024 사례 | 통과 (3개) |

### 1.2 AC 판정 (계획 9절)

| AC | 자동 | 화면 · 수동 | 결과 |
| --- | --- | --- | --- |
| AC-17-1 레이아웃 선택 | core 예시 시험, ui 배치 시험, TV-08 (1) 5종 통과 | [레이아웃] 메뉴 · Ctrl+Alt+숫자 화면 | 자동 통과, 화면 S22 |
| AC-17-2 줄임 · 복원 | core 시험 · P-03 | 숨긴 pane 다시 보이기 화면 | 자동 통과, 화면 S22 |
| AC-17-3 크기 (PBT) | P-01 · P-02 (1024), ui 배치 시험 | 경계 끌기 화면 | 자동 통과, 화면 S22 |
| AC-18-1 pane 별 상태 | core 시험 · P-03 | - | 통과 |
| AC-18-2 pane 별 주소창 · 검색창, 트리 1개 | - | 화면 | S22 |
| AC-18-3 pane 별 기록 | P-04 | - | 통과 |
| AC-18-4 pane 별 필터 | core 시험 | 화면 | 자동 통과, 화면 S22 |
| AC-19-1 pane 간 드래그 | - (breadcrumb 드롭 등록 = 새 pane 포함) | 실제 마우스 끌기 | 수동 (Build and Test) |
| AC-19-2 활성 표시 · 트리 · 키 대상 | core 시험 · P-05 | 테두리 화면 | 자동 통과, 화면 S22 |
| AC-19-3 pane 포커스 키 | keymap · keys 시험, TV-08 (2) | 실제 키 입력 | 자동 통과, 실제 키 수동 |
| AC-19-4 다른 pane 붙여넣기 | core 시험 | 실제 Ctrl+C · Ctrl+V | 수동 (Build and Test) |
| AC-26-2 전용 키 겹침 | keymap 시험 (Explorer 키 · 기존 키와 겹침 없음) | - | 통과 |
| AC-33-2 · AC-33-4 회귀 | check 699개 통과 · 무시 4, `--verify safe` | 측정 회귀 | 자동 통과, 측정 S22 |

## 2. 알려진 항목 · Build and Test 로 넘기는 항목

| ID | 내용 | 처리 |
| --- | --- | --- |
| K-U5-01 | 검색 결과를 보이던 pane 을 숨겼다 다시 보이면 검색 결과 대신 검색 전 폴더 위치로 돌아감 (core 는 위치 · 기록만 보존) | Build and Test 에서 동작 확인, 필요 시 U6 세션 복원과 함께 |
| K-U5-02 | 숨긴 pane 을 다시 보일 때 셸 보기를 빈 상태로 만든 뒤 다음 메시지에서 보존 위치로 이동 (D-U5-02 수정). 이동 호출 자체는 UI 스레드라 응답 없는 네트워크 위치를 보존한 pane 이면 그 동안 UI 가 기다릴 수 있음 | Build and Test 실제 네트워크 시험 (TV-07 과 함께, 승인 필요) |
| K-U5-03 | 기본 보기 열거는 셸이 스스로 하므로 debug 열거 멈춤 주입은 칼럼뷰 pane 으로만 확인 (TV-08 (3) · `split-fault`). 기본 보기 pane 의 느린 열거 격리 = 실제 느린 경로 필요 | K-U5-02 와 같은 시험 |
| K-U5-04 | 보이는 pane 4개 다시 배치 1회 (셸 보기 4개 크기 변경) = 이 PC release 에서 50 ~ 56 ms. 레이아웃 전환 · 경계 놓기 때 1회씩 기준 50 ms 를 조금 넘음 (화면 무응답 0 ms, 감시 경고 로그 없음) | Build and Test 에서 다른 PC · 배율로 다시 측정, 넘으면 배치를 메시지 2개로 나누기 검토 |
| K-U5-05 | 칼럼뷰 시나리오 UI 단일 작업 max 59.0 ms (U4 결함 수정 직후 42.4 ms). U5 의 pane 대기열 · 배치 경로가 칼럼뷰 전환에 더해진 것으로 추정, 화면 무응답 0 | Build and Test 에서 로그 WARN 으로 원인 메시지 확인 |
| V-1 (기존) | TV-03 `SurfaceMenu` 주입 뒤 "메뉴가 3초 안에 보이지 않음" = 검증기 확인 방식 문제 (U3 부터, 제품 동작 정상) | 기존 기록 유지 |
| 설계 차이 | 검증 메뉴 `PaneFault` 수동 토글 대신 TV-08 · `split-fault` 가 스스로 켜고 끔, 주입 시나리오 `split-fault` 분리 (측정 시나리오 4개) | `app-summary.md` 4절 |

## 3. S17 · S21 자동 검증 결과 (2026-12-10 ~ 11)

| 항목 | 결과 |
| --- | --- |
| `cargo build --workspace` (debug · release) | 통과 |
| `tools/check.ps1` (fmt · clippy `-D warnings` · 전체 시험 · 소스 검사) | 통과: 시험 699개 통과 · 0 실패 · 4 무시 (U4 끝 672개 대비 🔺27) |
| `PROPTEST_CASES=1024` `split_prop` | 3개 통과 (P-01 ~ P-05) |
| `--verify safe` (debug) | TV-01 확인 필요, TV-03 Fail (V-1 만), TV-04 확인 필요 (debug 첫 프레임 중앙값 128.4 ms), TV-05 확인 필요, TV-08 확인 필요 (자동 (1) ~ (3) 통과, 확인 목록 남음) |
| TV-08 세부 (debug) | 레이아웃 2 · 2v · 3 · 4 · 1 첫 항목 197.3 · 20.2 · 72.2 · 102.9 · 20.3 ms, 전환 구간 50 ms 초과 0건 · 구간 최대 23.1 ms, 활성 바꾸기 통과, 멈춤 주입 격리 통과 (구간 최대 ≤ 27.4 ms) |
| 분할 측정 실행 확인 (debug 1회) | `split` · `split-fault` 끝까지 진행, `timed_out` 0 (판정은 release S22) |

## 4. S22 실행 묶음

PC 잠금 해제 상태에서 실행 (창 · 클립보드 사용, 시험 폴더 생성 · 삭제). 측정 약 40분.

```powershell
cargo build --workspace --release
pwsh -NoProfile -File tools/measure-startup.ps1
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario split,split-drag -Runs 10"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario split-idle -IdleSeconds 60
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario split-fault -Runs 5
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario navigate,column -Runs 10"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario idle -IdleSeconds 60
```

화면 확인 (Winder 창 조작): 레이아웃 메뉴 · 키, 활성 테두리, 경계 끌기 · 두 번 클릭, 숨긴 pane 다시 보이기, pane 별 주소창 · 검색창, 트리 추종.

## 4.1 S22 실행 결과 (2026-12-11)

첫 묶음 (release, 수정 전) 뒤 결함 3건을 고치고 해당 측정을 다시 실행했습니다.

| ID | 결함 | 수정 | 재측정 |
| --- | --- | --- | --- |
| D-U5-01 | 레이아웃 전환 첫 프레임을 "그릴 것이 남지 않을 때" 로 재어 셸 보기 생성 대기열 전체가 들어감 (max 255.8 ms) | 측정 지점 = 전환 뒤 주 창 첫 WM_PAINT (NFR Design 첫 프레임 정의) | max 77.9 ms 통과 |
| D-U5-02 | 셸 보기 생성 + 첫 이동이 한 메시지 (22 ~ 58 ms) | 빈 셸 보기 생성 → 다음 메시지에서 이동 (`Job::Navigate`) | 새 pane 첫 항목 max 199.3 ms 통과, UI max 59.0 → 52.4 ms |
| D-U5-03 | `split-drag` 측정이 4분할 전환까지 포함 | 측정 계획 = 4분할 → 대기 → 끌기 시작 | 끌기만 max 55.7 ms → 대체 방식 적용 (경계 선만 옮기고 놓을 때 1회 배치) |

| 측정 | 결과 |
| --- | --- |
| `measure-startup.ps1` | 중앙값 134.8 ms 통과 |
| `split` 10회 | 첫 프레임 max 77.9, 새 pane 첫 항목 max 199.3 통과, UI max 52.4 (K-U5-04) |
| `split-drag` 10회 | UI max 55.7 (실시간 배치, 대체 방식 전 값) |
| `split-idle` 60 s | 4분할 유휴 10.5 MB 통과 |
| `split-fault` (debug, 수정 뒤 재측정 5회) | 다른 pane 조작 UI max 49.2 통과, 주입 확인 통과 |
| `navigate` 10회 | 1만 항목 첫 화면 105.8, 열거 77.1, UI 28.2 통과 |
| `column` 10회 (수정 뒤, 다른 작업 없이 재측정) | 다음 열 3.1 · 첫 그리기 65.7 / 10.6 · 무응답 0 통과, UI max 59.0 실패 (K-U5-05) |
| `idle` 60 s | 8.9 MB 통과 |

- 화면 확인 (Winder 창 조작) 은 일괄 위임에 따라 Build and Test 사용자 확인 목록 (5절) 으로 넘김

## 5. 사용자 확인 목록 (Build and Test)

| # | 확인 | 관련 |
| --- | --- | --- |
| 1 | pane 1 파일을 pane 2 기본 보기 · 주소창 구간으로 끌어 놓기 (같은 드라이브 = 이동, 다른 드라이브 = 복사), 놓은 뒤 활성 pane 그대로 | AC-19-1, BR-S-21 |
| 2 | pane 1 에서 Ctrl+C → pane 2 클릭 → Ctrl+V | AC-19-4, BR-S-22 |
| 3 | 실제 키보드 Alt+1 ~ 4 · Ctrl+F6 · Ctrl+Alt+숫자 | AC-19-3 |
| 4 | 배율 다른 모니터로 창 이동 → 비율 · 테두리 · 경계 두께 | NFR-15 |
| 5 | Ctrl+N 새 창 = 같은 레이아웃 · 비율 | BR-S-24 |
| 6 | 응답 없는 네트워크 위치를 보존한 pane 숨기기 · 다시 보이기 (승인 필요) | K-U5-02 · 03, NFR-06 |

## 변경 이력

| 날짜 | 내용 |
| --- | --- |
| 2026-12-11 | 작성 (S20), S17 · S21 결과 기록 |
