# NFR 설계 패턴 - U5 split-view

- 출처: `nfr-requirements/nfr-requirements.md` · `tech-stack-decisions.md`, 계획 `plans/split-view-nfr-design-plan.md` Q1 ~ Q4 (모두 A, 사용자 2026-12-10T12:35:42Z) · AI 판단 항목
- 논리 컴포넌트 ID: LC-47 ~ 53 = `logical-components.md` (이 unit), LC-01 ~ 14 = U1, LC-15 ~ 23 = U2, LC-24 ~ 33 = U3, LC-34 ~ 46 = U4
- U1 ~ U4 패턴은 다시 적지 않고 그대로 적용함: 오류 경계, 같은 대상 대체 · 세대 판정, 지연 초기화, UI 감시 (LC-06), 결과 전달 8 ms 예산, 막힌 작업 스레드 교체 (LC-03), 측정 모드 전용 관찰자, 놓기 = Winder 조작 (D-2), 칼럼뷰 장치 작업 스레드 준비 · 손실 다시 준비 (LC-37)

## 1. 복원력 · 격리 (Resilience)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| pane 별 작업 key 격리 | NFR-06 | U2 pane key · 세대 그대로. 한 pane 의 대기 · 실패 · 막힘은 그 pane 대기 띠만 바꿈. 레이아웃 · 경계 · 활성 전환은 작업 결과를 기다리지 않음 (UI 스레드 상태 변경만) | LC-47, U2 LC-15 |
| 숨김 = 작업 취소 | NFR-06, NFR-04 | 설계 Q2-A: `ParkPane` = 그 pane key 작업 모두 취소 (열거 · 열 열거 · 검색 · 아이콘 · 위치 해석) → 결과가 늦게 와도 세대가 달라 버림 | LC-49 |
| pane 생성 · 해제 실패 격리 | NFR-08, NFR-10 | 셸 보기 생성 실패 = 그 pane 내용에 오류 문구 + Warn, 다른 pane · 레이아웃 정상. 다음 전환 · 이동 때 다시 생성 시도 (재시도 루프 없음) | LC-49 |
| 오류 주입 | NFR-06 확인 | debug `PaneFault::HangEnumerate(pane)` = 그 pane 열거 작업 앞에서 대기 (취소 신호까지), 검증 메뉴에서 켬, release 빌드 없음 | LC-53 |

## 2. 성능 (Performance)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 배경 먼저 · 셸 보기 나눠 만들기 | NFR-03, 전환 ≤ 100 ms | 설계 Q1-A: 전환 명령 1회 = 상태 변경 + 모든 pane 사각형 배치 + 빈 pane 자리 배경 그리기 (첫 프레임). 새 셸 보기는 생성 대기열 (`PostMessage`, 활성 pane → 번호 순서) 에서 메시지 하나에 1개 = 생성 + 첫 이동 시작 | LC-48, LC-49 |
| 해제도 나눠 처리 | NFR-03 | 설계 Q2-A: 숨긴 pane 의 셸 보기 `Destroy` · 칼럼뷰 스왑 체인 해제 = 같은 대기열에서 pane 1개씩 (해제 먼저, 생성 나중) | LC-49 |
| 묶음 배치 | NFR-03 | `BeginDeferWindowPos` 로 모든 pane 자식 창 (머리 줄 · 대기 띠 · 기본 보기 · 칼럼뷰) 을 한 번에 이동 | LC-48 |
| 경계 실시간 배치 · 대체 조건 | NFR-03 (끌기 ≤ 50 ms) | 설계 Q4-A: 마우스 이동 합침 (대기 중 최신 위치만, `PeekMessage` 로 쌓인 `WM_MOUSEMOVE` 건너뜀) → 비율 갱신 → 묶음 배치. 측정에서 끌기 중 UI 최대값 > 50 ms 면 대체 = 끌기 중 경계 선만 그리고 놓을 때 배치 (결과 · 전환 사유를 verification-report 에 기록) | LC-50 |
| 칼럼뷰 자원 공유 | NFR-04, NFR-03 | 설계 Q3-A: 그래픽 장치 = 창당 1개 (U4 LC-37), 스왑 체인 = 칼럼뷰 pane 마다, 숨김 · 기본 보기로 바꿈 = 그 pane 스왑 체인 해제. 장치 손실 = 칼럼뷰 pane 모두 다시 준비 (U4 경로) | U4 LC-37 · 38 |
| 다시 보이기 = 다시 열거 | NFR-04 | 숨긴 pane 은 순수 상태만 (`PaneModel`, 열 항목 비움), 다시 보일 때 열거 (새 pane 첫 항목 ≤ 300 ms) | LC-47, LC-49 |

## 3. 확장성 (Scalability)

- 서버 · 사용자 부하 없음. 규모 = pane 수 (상한 4, FR-10) × pane 별 감시 폴더 · 작업 수
- 감시: 보이는 pane 만 등록 (U2 폴더 감시 · U4 열 감시 상한 64 는 창 단위 그대로), 숨기면 해제

## 4. 보안 (Security)

- Security Baseline 미사용 (Extension Configuration). 새 외부 접점 · 레지스트리 · 파일 없음
- 키 표 추가분은 창 안 맥락만 (전역 단축키 · 훅 없음, NFR-13)

## 5. 호환성 · 유지보수성

| 항목 | 설계 |
| --- | --- |
| 사각형 계산 | core 순수 함수 `compute_rects` (DIP 실수) → ui `layout.rs` 가 물리 픽셀 `PaneRects` 로 반올림 (기존 `MainLayout.panes` 재사용). 반올림 나머지 = 마지막 칸 (BR-S-07) |
| DPI | 경계 4 DIP · 테두리 2 DIP · `PANE_MIN` 은 DIP, `WM_DPICHANGED` = 비율 그대로 다시 계산 (NFR-15) |
| 활성 테두리 | 주 창 `WM_PAINT` 에서 pane 사각형 둘레 (간격 안쪽) GDI 그리기, 자식 창 위에 그리지 않음. 색 = 팔레트 강조색, 고대비 = `COLOR_HIGHLIGHT` |
| 로그 | 전환 · pane 생성 · 해제 실패 = Warn (release 에 남음), 시간 = 측정 기록만 (NFR-10) |
| 측정 지점 | `layout_painted_ms`, `pane_first_item_ms` (pane 별), 끌기 중 LC-06 최대값, `split-idle` 개인 작업 집합 (LC-52) |

## 6. NFR 대응 확인

| nfr-requirements 항목 | 패턴 · 컴포넌트 |
| --- | --- |
| NFR-03 레이아웃 전환 | 배경 먼저 · 나눠 만들기 · 해제 나눠 처리 · 묶음 배치 (LC-48 · 49) |
| NFR-03 활성 전환 | 상태 변경 + 트리 동기화 (U2 선택 이벤트 없는 동기화) + 테두리 다시 그리기 (LC-51) |
| NFR-03 경계 · 창 크기 | 경계 실시간 배치 · 대체 조건 (LC-50), 묶음 배치 |
| NFR-04 회귀 · 4분할 150 MB | 숨김 즉시 해제, 칼럼뷰 장치 공유, 측정 `split-idle` (LC-52) |
| NFR-02 · 05 회귀 | U2 · U4 경로 그대로 (pane 단위) |
| NFR-01 회귀 | 처음 창 = 1분할, 다른 pane 은 처음 보일 때 생성 (지연 초기화) |
| NFR-06 | pane 별 작업 key 격리, 숨김 = 작업 취소, 주입 `PaneFault` (LC-53) |
| NFR-07 · 08 · 11 · 12 · 13 · 15 · 16 | U1 ~ U4 경계 그대로, 5절 |
| NFR-10 | 5절 로그 |
| NFR-17 | P-01 ~ P-05 (`split_prop.rs`), 분할 상태 예시 시험, 키 표 겹침 |

- 누락 = 없음

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-10T12:35:42Z | 작성 | split-view-nfr-design-plan.md Q1 ~ Q4 (모두 추천값) · AI 판단 항목 |
