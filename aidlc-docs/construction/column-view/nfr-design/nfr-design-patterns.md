# NFR 설계 패턴 - U4 column-view

- 출처: `nfr-requirements/nfr-requirements.md` · `tech-stack-decisions.md`, 계획 `plans/column-view-nfr-design-plan.md` Q1 ~ Q6 (모두 A, 위임 승인 2026-12-08T15:17:44Z) · AI 판단 항목
- 논리 컴포넌트 ID: LC-34 ~ 46 = `logical-components.md` (이 unit), LC-01 ~ 14 = U1, LC-15 ~ 23 = U2, LC-24 ~ 33 = U3
- U1 ~ U3 패턴은 다시 적지 않고 그대로 적용함: 오류 경계, 재시도 없음, 같은 대상 대체 · 세대 판정, 지연 초기화, UI 감시, 결과 전달 8 ms 예산, STA 대기 중 메시지 처리, 막힌 작업 스레드 교체, 측정 모드 전용 관찰자, 원격 위치 놓기 제외 · 놓기 = Winder 조작 (D-2)

## 1. 복원력 (Resilience)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 타사 미리보기 코드 프로세스 밖 고정 | NFR-07, NFR-08 | NFR Q2-A: 처리기는 `CLSCTX_LOCAL_SERVER` 로만 생성 (Windows 미리보기 대리 프로세스). 프로세스 안 전용 · 생성 실패 = `NoHandler` (썸네일 · 정보). 대리 프로세스가 죽으면 다음 호출 실패 → `Failed` 표시, 다음 선택에서 새로 생성 | LC-39 |
| 미리보기 스레드 격리 · 비동기 창 조작 | NFR-03, NFR-08 | 설계 Q1-A: 창당 미리보기 STA 스레드 1개 + 그 스레드 소유 자리 창. 처리기 호출 전부 그 스레드. UI 스레드 → 자리 창 = `SWP_ASYNCWINDOWPOS` 위치 변경 · `PostMessage` 만 (동기 메시지 0건) | LC-39 |
| 시간 초과 단계 상승 (취소 → 버림 → 끔) | NFR-08 (시간 상한) | NFR Q3-A · 설계 Q1-A: 로딩 시작 → 5 s → `CoCancelCall` (미리보기 스레드는 `CoEnableCallCancellation`) → 1 s → 스레드 · 자리 창 버림 (돌아오면 `Unload` · 해제 · 종료) + 새 스레드. 버린 스레드 창당 2개 초과 = 그 창 처리기 미리보기 끔 (Warn). 판정 = 순수 상태 기계 `preview_watch` (시각 입력) | LC-40 |
| 장치 준비 대체 사슬 | NFR-03 (첫 그리기) | 설계 Q2-A: 작업 스레드 장치 준비 → 실패 · 불가 판명 = U1 `ID2D1HwndRenderTarget` UI 스레드 1회 생성 (NFR-03 1회성 예외, 상한 150 ms, Info 기록) → 그것도 실패 = 칼럼뷰 영역에 GDI 배경 + 오류 문구, 보기 모드 유지 (다른 보기로 바꿀 수 있음) | LC-37 |
| 장치 손실 다시 준비 | NFR-03, BR-F-74 | 장치 손실 → 그리기 대상 해제 → `Graphics` 작업 다시 제출, 준비 중 = GDI 배경. 3회 연속 실패 = 대체 경로 | LC-37 |
| 새 셸 호출 오류 경계 | NFR-08 | 열거 · 유형 조회 (LC-35), 썸네일 (LC-41), 속성 (LC-43), 변경 알림 수신 (LC-36), 처리기 호출 (LC-39) = `guard` · `guard_callback`. 실패 = 그 열 · 그 미리보기 · 그 세부 정보만 실패 표시 + Warn, 패닉 = Error. 작업 스레드 막힘 = LC-03 교체 | LC-35 · 36 · 39 · 41 · 43 |
| 응답 없는 열 격리 | NFR-06 | 열 열거 = 열별 key 작업 (LC-01 · 02), 300 ms 뒤 열 안 대기 표시, 중지 = 그 pane 열 작업 모두 취소. 다른 열 · pane 의 작업은 다른 key 라 막히지 않음 (스레드 막힘은 LC-03) | LC-34, LC-35 |

## 2. 확장성 (Scalability)

서버 · 사용자 부하 없음. 규모 = 열 수 · 열당 항목 수 · pane 수 × 감시 폴더 수 · 변경 빈도

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 열 고유 번호 작업 key | NFR-03, NFR-05 | 설계 Q3-A: `TaskKey::Column(PaneId, ColumnId)` (`ColumnId` = pane 안 증가 번호, 재사용 없음). 열 닫힘 = 그 key 취소, 다시 열거 = 같은 key 대체 (세대 +1), 왼쪽 열 추가 (BR-C-13) 에도 진행 중 작업 유지. 쌓이는 작업 = 열린 열 수 이하 | LC-34 |
| 감시 등록 공유 · 상한 | NFR-03 (자동 갱신), NFR-04 | 설계 Q5-A: 창당 등록 표 (폴더 → 참조 수), 같은 폴더 = 등록 1개, 열 집합 차이만 등록 · 해제. 상한 64: 넘으면 보이지 않는 열부터 해제 (`stale` 표시), 다시 보이면 1회 다시 열거 후 등록 | LC-36 |
| 적응형 다시 열거 간격 | NFR-03 (자동 갱신), NFR-06 | NFR Q6-A: 순수 함수 `next_rescan_at(last_end, last_duration, now)` = max(500 ms, 직전 열거 시간 × 2) 뒤. 그 사이 알림은 "다시 열거 필요" 표시 1개로 합침 (몇 번 와도 1회) | LC-36 |
| 메모리 비례 · 상한 있는 캐시만 | NFR-04 | 열 항목 = 열 수 · 항목 수에 비례 (상한 없음, 측정 기록). 캐시는 모두 상한: 아이콘 LRU 512 (U1), 썸네일 5장 · 16 MB, 유형 문구 1024개, 글자 배치 = 보이는 행 ± 1화면 | LC-38, LC-42 |

## 3. 성능 (Performance)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 장치 생성만 작업 스레드 | NFR-03 (첫 그리기), NFR-01 | 설계 Q2-A: High 작업 `Graphics` (창당 1회, 칼럼뷰 첫 필요 시) = Direct3D 11 장치 (BGRA, 하드웨어 → WARP) + 다중 스레드 Direct2D 팩터리 · 장치 → 우편함. UI 스레드 = 장치 컨텍스트 + DXGI 플립 스왑 체인 (버퍼 2) · 그리기 · `Present`. 준비 전 = GDI 배경. 칼럼뷰를 안 쓰는 창 비용 0 | LC-37 |
| 대상 열 우선 열거 | NFR-05, NFR-02 | 사용자가 고른 열 · 바깥 이동 대상 열 = High, 재구성 상위 열 · 감시 다시 열거 · 미리보기 정보 · 세부 정보 = Low. 대상 열은 첫 묶음 즉시 전달 (U1 BR-F-34) | LC-34, LC-35 |
| 작업 스레드 정렬 · UI 합치기만 | NFR-03, NFR-05 | 열거 묶음은 작업 스레드에서 정렬 값 (크기 · 날짜 · 유형) 조회 · `sort_items` 까지 끝내고 전달, UI 스레드는 정렬된 두 목록 합치기 + 선택 `ItemId` 유지만. 우편함 8 ms 예산 안 열 단위 | LC-35, LC-34 |
| 열 단위 가상화 그리기 | NFR-03, NFR-02 | 보이는 열만, 열마다 보이는 행만 그림, 글자 배치는 열마다 보이는 행 ± 1화면 보관. 가로 스크롤 = 그리기 원점 이동 (다시 배치 없음). 맞춤 폭 = 이름 길이 상위 64개만 측정 (BR-C-25) | LC-38 |
| 미리보기 머묾 지연 | NFR-03 (미리보기), AC-15-3 | 대상 변경 즉시 정보 · 썸네일 (Low 작업, 대체), 처리기는 150 ms 머문 뒤만. 키 반복 중 처리기 생성 0회 | LC-41, LC-39 |
| 상한 있는 썸네일 캐시 | NFR-04 | 설계 Q4-A: 창당 현재 1장 + 최근 4장 LRU, 장당 최대 1024 px 변, 합계 16 MB (넘으면 오래된 것 해제). 작업 스레드가 `HBITMAP` 생성 → UI 스레드가 Direct2D 비트맵으로 1회 변환 · 원본 해제 | LC-42 |
| 확장자별 유형 문구 캐시 | NFR-05, NFR-02 | 유형 문구 = 확장자별 1회 조회 (작업 스레드 공유 캐시, 1024개 상한, 잠금 = 조회 · 삽입 순간만) | LC-35 |
| 측정 모드 전용 관찰자 (칼럼뷰 지점) | NFR-02 · 03 · 04 · 05 | NFR Q1-A: LC-20 `FolderObserver` 에 칼럼뷰 지점 추가 (일반 실행 = `bool` 확인 1회). `tools/measure-folder.ps1` 이 시험 폴더 · 변경 생성기 · 대리 프로세스 메모리 담당 | LC-45 |

## 4. 보안 (Security)

| 패턴 | 설계 | 컴포넌트 |
| --- | --- | --- |
| 미리보기 처리기 생성 방식 강제 | 설계 Q6-A (`check.ps1`): 파일 머리 `check:preview-module` 이 있는 `winder-shell` 모듈에서만 `IPreviewHandler` · `IInitializeWithStream` · `IInitializeWithItem` · `IInitializeWithFile` 사용, 그 모듈 `CoCreateInstance` = `CLSCTX_LOCAL_SERVER` 만 (`CLSCTX_INPROC*` · `CLSCTX_ALL` · `CLSCTX_SERVER` 0건). 다른 모듈의 처리기 관련 이름 0건 | LC-39, `check.ps1` |
| 그래픽 장치 생성 위치 고정 | `check:graphics-module` 표시 모듈에서만 `D3D11CreateDevice` · Direct2D `CreateDevice`, 다른 모듈 0건 (UI 스레드 모듈에서 장치 생성 방지). 대체 경로 (`CreateHwndRenderTarget`) 도 같은 모듈 | LC-37, `check.ps1` |
| 레지스트리 읽기 전용 · 통신 없음 | 처리기 조회 = `AssocQueryStringW` (읽기), 레지스트리 쓰기 · 네트워크 API 없음 (U1 ~ U3 소스 검사 유지). 파일 내용은 처리기 · 썸네일 · 속성 처리기 (셸) 만 읽고 Winder 는 해석하지 않음 | LC-39 · 41 · 43 |

## 5. 호환성 · 유지보수성

| 패턴 | 대상 NFR | 설계 |
| --- | --- | --- |
| 순수 계산 분리 (U1 ~ U3 확장) | NFR-17 | 열 상태 기계 (`reduce`), `plan_navigation`, `sort_items` · `logical_cmp`, `type_ahead`, `rename_prefix`, `preview_target` · `preview_slot`, `preview_watch` (시간 초과 판정), `next_rescan_at`, `column_watch_set`, `ColumnLayout` = Windows 타입 없는 순수 함수 → 예시 · 속성 시험 (P-01 ~ P-09) |
| 공개 API · 지원 OS | NFR-12 | tech-stack-decisions 2절 API 모두 22621 이전부터 문서화 (Direct3D 11.1 · DXGI 1.2 플립 방식 = Windows 8 이상) |
| 로그 필드 고정 | NFR-10 | 장치 준비 = 경로 (작업 스레드 · 대체) · 걸린 시간 · 어댑터 종류 (하드웨어 · WARP), 미리보기 실패 = 확장자 · 결과 (`NoHandler` · `Failed` · 시간 초과 · 끔) · 걸린 시간 (파일 이름 · 내용 없음), 다시 열거 간격 늘어남 = Debug |
| 시스템 DLL 만 | NFR-16 | `d3d11.dll` · `dxgi.dll` = Windows 시스템 DLL (U1 DLL 검색 경로 고정 규칙 그대로), 새 외부 파일 없음 |

## 6. NFR 대응 확인

| NFR (U4 nfr-requirements 행) | 패턴 (절) |
| --- | --- |
| NFR-05 | 3 대상 열 우선 열거 · 작업 스레드 정렬 · UI 합치기만, 2 열 고유 번호 작업 key, 3 측정 관찰자 |
| NFR-02 (칼럼뷰) | 3 작업 스레드 정렬 · 열 단위 가상화 그리기 · 유형 문구 캐시 |
| NFR-02 · 05 (깊은 경로) | 3 대상 열 우선 열거 (재구성 상위 열 = Low) |
| NFR-03 (일반) | 3 열 단위 가상화 그리기 · UI 합치기만, U1 감시 · 8 ms 예산 |
| NFR-03 (첫 그리기) | 3 장치 생성만 작업 스레드, 1 장치 준비 대체 사슬 · 장치 손실 다시 준비 |
| NFR-03 (미리보기) | 1 미리보기 스레드 격리 · 비동기 창 조작, 3 미리보기 머묾 지연 |
| NFR-03 (자동 갱신) | 2 감시 등록 공유 · 상한 · 적응형 다시 열거 간격 |
| NFR-04 (1) (2) | 2 메모리 비례 · 상한 있는 캐시만, 3 상한 있는 썸네일 캐시, 1 타사 코드 프로세스 밖 (대리 프로세스 메모리 = 별도) |
| NFR-06 | 1 응답 없는 열 격리, 2 적응형 다시 열거 간격 |
| NFR-07 · 08 (미리보기 격리) | 1 타사 미리보기 코드 프로세스 밖 고정, 4 미리보기 처리기 생성 방식 강제 |
| NFR-08 (시간 상한) | 1 시간 초과 단계 상승 |
| NFR-08 (오류 · 패닉) | 1 새 셸 호출 오류 경계, 오류 주입 = LC-46 |
| NFR-10 | 5 로그 필드 고정, U1 Logger |
| NFR-11 (회귀) | U3 파일 조작 수단 고정 그대로 (칼럼뷰 조작 = LC-24 · 28) |
| NFR-01 (회귀) | 3 장치 생성만 작업 스레드 (칼럼뷰 첫 필요 시), 미리보기 스레드 · 감시 등록도 첫 필요 시 (U1 지연 초기화) |
| NFR-12 | 5 공개 API · 지원 OS |
| NFR-13 | 4 레지스트리 읽기 전용 · 통신 없음 |
| NFR-15 | DPI 변경 = 스왑 체인 크기 · 그리기 DPI 갱신, 너비 DIP 유지 (BR-C-27), 썸네일 캐시 키에 DPI 포함 (LC-38 · 42) |
| NFR-16 | 5 시스템 DLL 만 |
| NFR-17 · 유지보수성 (의존성 · 회귀 검사 · CI) | 5 순수 계산 분리, 4 `check.ps1` 규칙 2종, 새 crate 없음 (모든 LC 가 `windows` feature 만), CI = U1 `check.ps1` 그대로 |
| 사용성 · 접근성 | nfr-requirements 5절 기준을 Code Generation 에서 적용 (키보드 전부, 고대비 = 시스템 색, 칼럼뷰 UIA 1차 제외) |

- 누락 없음: nfr-requirements.md 1 ~ 5절의 모든 행이 위 패턴 1개 이상에 대응
- 패턴 수: 복원력 7, 확장성 4, 성능 8, 보안 3, 호환성 · 유지보수성 4 = 26

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:40:59Z | 작성 (패턴 26, NFR 대응 확인 누락 없음) | column-view-nfr-design-plan.md Q1 ~ Q6 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
