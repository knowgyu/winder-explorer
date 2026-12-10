# NFR 요구사항 - U5 split-view

- 출처: `aidlc-docs/inception/requirements/requirements.md` 5절 (NFR-01 ~ NFR-18), 계획 `split-view-nfr-requirements-plan.md` Q1 ~ Q4 (모두 A, 사용자 2026-12-10T12:32:47Z) · AI 판단 항목, U5 Functional Design (`business-rules.md` BR-S-01 ~ 26, `business-logic-model.md` 11절)
- U5 의 목적 = 1 ~ 4 분할과 pane 별 독립 작업. 성능 NFR 은 U5 측정으로 Code Generation 검증 단계에서 1차 판정, 최종 판정은 Build and Test
- U1 ~ U4 결정 재사용 (다시 정하지 않음): 측정 환경 = 이 PC (Windows 11 build 26300, 논리 코어 16), release, 다른 무거운 프로그램 종료, 10회 중앙값. UI 감시 (LC-06, 시나리오별 최대값), `ResponsivenessProbe`, 측정 모드 구조 (`--measure-folder`), 종료 코드 0 / 1 / 2
- 시험 폴더는 측정 도구가 `%TEMP%\winder-measure\` 아래에 만들고 끝나면 지움 (사용자 파일을 건드리지 않음)

## 1. 성능 (Performance)

| ID | 요구 (원 NFR) | U5 목표 · 범위 | 측정 방법 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- | --- |
| NFR-03 (레이아웃 전환) | UI 스레드 단일 작업 ≤ 50 ms | 전환 1 → 2 → 3 → 4 → 2 → 4 → 1 (셸 보기 생성 · 해제, 숨긴 pane 다시 보이기 포함, BR-S-02 · 09 · 10) | 설계 Q2-A · Q4-A. `split` 시나리오: pane 마다 `files-1000` 폴더, 전환 명령마다 `layout_painted_ms` (명령 → 모든 pane 사각형 배치 · 첫 그리기), 새로 보이는 pane 마다 `pane_first_item_ms` | 전환 중 UI ≤ 50 ms, `layout_painted_ms` ≤ 100 ms, 새 pane 첫 항목 ≤ 300 ms (10회 중앙값) | U5 측정 |
| NFR-03 (활성 전환) | 같음 | Alt+번호 · Ctrl+F6 · 클릭 → 트리 추종 · 상태 표시줄 · 오른쪽 패널 갱신 (BR-S-13) | `split` 안: 4분할에서 활성 전환 20회 (150 ms 간격) | UI ≤ 50 ms | U5 측정 |
| NFR-03 (경계 · 창 크기) | 같음 | 경계 끌기 · 교차점 끌기 · 창 크기 변경 (4분할, pane 마다 1천 항목, BR-S-06 · 08) | `split-drag`: 경계 이동 명령 100회 (16 ms 간격), 창 크기 변경 30회 | UI ≤ 50 ms, 끌기 중 무응답 0 | U5 측정 |
| NFR-04 (회귀) | 개인 작업 집합 ≤ 100 MB (1분할 · 자세히 · 1천 항목 · 1분 유휴) | 원 조건 그대로 | `idle` (U2 그대로) | ≤ 100 MB | U5 측정 (회귀) |
| NFR-04 (4분할, 신설) | 원 NFR 은 1분할만 정함 | 설계 Q1-A: 4분할 · pane 마다 1천 항목 폴더 · 자세히 · 1분 유휴 | `split-idle` 60 s | ≤ 150 MB. 칼럼뷰 pane 섞인 경우 (pane 2 = 칼럼뷰) 는 기록만 | U5 측정 |
| NFR-02 · 05 (회귀) | 1만 항목 · 칼럼뷰 200 ms | 4분할 안 한 pane 에서도 같은 기준 | `navigate` · `column` 회귀 (1분할) + `split` 안 4분할 pane 1개에서 `files-10000` 이동 1회 | 첫 항목 ≤ 200 ms, 전체 ≤ 1 s | U5 측정 |
| NFR-01 (회귀) | 창 첫 프레임 ≤ 300 ms | 처음 창 = 1분할, 다른 pane 은 처음 보일 때 생성 | `measure-startup.ps1` | ≤ 300 ms, U4 값 (117.5 ms) 대비 증가량 기록 | U5 측정 (회귀) |

## 2. 안정성 · 격리 (Reliability)

| ID | 요구 (원 NFR) | U5 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-06 | 느린 경로 = 그 pane 만 대기, 다른 pane · 메뉴 · 분할 조작 NFR-03 유지, 300 ms 지연 시 대기 표시, 취소 가능 | 설계 Q3-A: debug 주입 지점 `PaneFault::HangEnumerate(pane)` 로 한 pane 의 열거를 멈춤 → 다른 pane 이동 · 트리 · 레이아웃 전환 · 경계 끌기 · 활성 전환 | 다른 조작 UI ≤ 50 ms, 멈춘 pane 만 대기 표시 (300 ms 뒤), 중지 = 그 pane 작업 취소, 멈춘 pane 을 숨기면 작업 취소 (BR-S-09) | U5 측정 (주입). 실제 응답 없는 네트워크 경로 = TV-07 과 함께 Build and Test (사용자 승인 뒤) |
| NFR-07 · 08 | 프로세스 격리 · 셸 확장 오류 방어 | pane 수와 무관 (U1 ~ U4 경계 그대로) | 회귀 시험 통과 | `--verify safe` 회귀 |
| NFR-10 | 오류 로그 | 레이아웃 전환 · pane 생성 · 해제 실패 = Warn, 전환 시간 · pane 생성 시간 = 측정 기록 | 실패 시 로그 1건, 프로세스 유지 | 예시 시험 · 측정 |
| NFR-11 | 데이터 안전 | pane 간 드래그 · 붙여넣기 = U3 `IFileOperation` 경로 그대로 | 새 파일 API 0건 (검사 도구) | `check.ps1` |

## 3. 호환성 · 배포

| ID | U5 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- |
| NFR-12 | `DeferWindowPos`, `IExplorerBrowser` 생성 · `Destroy`, `SetCapture`, 크기 조절 커서 | 모두 22621 이전부터 문서화된 API (Code Generation 요약에 기록) | 문서 확인 |
| NFR-13 · 14 · 16 · 18 | 새 레지스트리 · 외부 통신 · 외부 파일 없음 | 검사 도구 규칙 통과 | `check.ps1` |
| NFR-15 | 경계 4 DIP · 테두리 2 DIP · `PANE_MIN` DIP 단위, 모니터 이동 때 비율 유지 | 배율 다른 모니터 이동 후 비율 · 테두리 정상 | 수동 확인 (Build and Test) |

## 4. 사용성 · 접근성

- 모든 분할 동작 키보드 가능: 레이아웃 (Ctrl+Alt+숫자), pane 이동 (Alt+번호 · Ctrl+F6), 경계 = 메뉴 · 두 번 클릭 균등으로 대신 (경계 키보드 조절 1차 제외)
- 활성 테두리 고대비 = 시스템 강조 색 (BR-S-16)
- 키 표 겹침 검사 = 자동 시험 (BR-S-18, AC-26-2)

## 5. 테스트 (NFR-17)

| 대상 | 방식 | 기준 |
| --- | --- | --- |
| 분할 레이아웃 상태 (요구 원문 필수) | 단위 · 예시 시험: 전환 · 숨김 · 복원 · 활성 규칙 (BR-S-01 ~ 16) | 모두 통과 |
| 속성 P-01 ~ P-05 | `proptest` (U1 설정), 기본 256 사례, Code Generation 검증 때 1024 사례 1회 | 모두 통과 |
| 키 표 | `find_conflicts` 빈 목록, 탐색기 키 · 실행 단축키와 겹침 없음 | 통과 |
| 회귀 | 기존 시험 전체 (`check.ps1`) | 실패 0 |

## 6. 측정 실행 범위 (설계 Q4-A)

| 묶음 | 시나리오 | 예상 시간 |
| --- | --- | --- |
| U5 신규 | `split`, `split-drag`, `split-idle` (60 s), 주입 `PaneFault` | 약 20분 |
| 회귀 | `measure-startup.ps1`, `navigate`, `column`, `idle` | 약 20분 |
| 합계 | 묶음 1회 실행 (백그라운드) | 약 40분 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-10T12:32:47Z | 작성 | split-view-nfr-requirements-plan.md Q1 ~ Q4 (모두 추천값) · AI 판단 항목 |
