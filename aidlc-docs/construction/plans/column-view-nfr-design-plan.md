# NFR Design 계획 - U4 column-view

## 1. 입력

- `aidlc-docs/construction/column-view/nfr-requirements/` (nfr-requirements.md, tech-stack-decisions.md: NFR Q1 ~ Q6 모두 A)
- `aidlc-docs/construction/column-view/functional-design/` (BR-C-01 ~ 59, 흐름 1 ~ 11, 엔티티, 속성 P-01 ~ P-09)
- U1 ~ U3 NFR Design (다시 묻지 않고 재사용): `foundation/` · `navigation/` · `file-operations/nfr-design/`

| 재사용 | 내용 |
| --- | --- |
| 작업 큐 · 실행 | LC-01 TaskQueue (High · Low, 같은 key 대체), LC-02 WorkerPool (STA, 최대 4), LC-03 WorkerSupervisor (10초 막힘 교체), LC-04 ResultMailbox (8 ms 예산, 세대 폐기) |
| 오류 처리 | LC-05 ErrorBoundary (`guard` · `guard_callback`), 재시도 없음, 차단기 없음 |
| 렌더링 | LC-09 RenderContext (교체 가능 추상화, U1 Q8-A 스왑 체인 전환 가능), LC-10 IconCache (비트맵 LRU 512) |
| 감시 · 측정 | LC-06 UiWatchdog, LC-19 LocationWatcher (창당 1개, 500 ms 묶음), LC-20 FolderMetrics (`--measure-folder` 관찰자 · CSV), `ResponsivenessProbe` |
| 파일 조작 · 셸 | LC-24 FileOpRunner, LC-28 SurfaceDropTarget (놓기 = Winder 조작, D-2), LC-29 DragStarter, LC-30 SurfaceMenu, LC-31 UndoRouter (`ShellCommand`) |
| 검사 | `check.ps1` 파일 머리 표시 방식 (`check:worker-module` · `check:fileop-module`), 줄 단위 허용 표시 |

## 2. 범주별 해당 여부

| 범주 | 해당 | 근거 · 질문 |
| --- | --- | --- |
| 복원력 (Resilience) | 해당 | NFR-07 · 08 미리보기 처리기 격리 · 시간 상한 (NFR Q2 · Q3), 그래픽 장치 준비 실패 · 장치 손실, 응답 없는 열 (NFR-06). 질문 Q1 · Q2 |
| 확장성 (Scalability) | 해당 | 열 수 상한 없음 · 열당 1만 항목 · pane 4개 × 열 감시 등록 수, 변경 잦은 폴더 (NFR Q6). 질문 Q5 |
| 성능 (Performance) | 해당 | NFR-05 (대상 열 우선 열거), 첫 그리기 (Q2), 썸네일 · 비트맵 메모리 (NFR-04), 측정 지점. 질문 Q2 · Q4 |
| 보안 (Security) | 일부 | 새 외부 입력 · 통신 없음. 위협 = 타사 미리보기 코드 (NFR Q2-A 프로세스 밖만) → 강제 수단 = `check.ps1` 규칙 위치 (Q6). 레지스트리는 셸 연결 API 읽기만 |
| 논리 컴포넌트 (Logical Components) | 해당 | 열 상태 기계 · 열 작업 key (Q3), 미리보기 호스트 · 시간 감시, 그래픽 장치, 열 감시, 썸네일 캐시, 측정. 질문 Q1 ~ Q6 |

## 3. 실행 체크리스트

- [x] Step 1: NFR Requirements 분석 (위 1 · 2절)
- [x] Step 2: 질문 답변 수집 (4절, 위임 추천값)
- [x] Step 3: 답변 모호성 검토 (모호함 없음, 후속 질문 없음)
- [x] Step 4: `aidlc-docs/construction/column-view/nfr-design/nfr-design-patterns.md` 작성 (U4 NFR 별 패턴, U1 ~ U3 패턴은 참조만)
- [x] Step 5: `aidlc-docs/construction/column-view/nfr-design/logical-components.md` 작성 (LC-34 ~ 46 신설 · 상호작용 흐름 · U1 ~ U3 LC 연동)
- [x] Step 6: nfr-requirements 항목별 대응 패턴 누락 확인 (누락 없음, nfr-design-patterns.md 6절)
- [x] Step 7: 새 엔티티를 functional-design `domain-entities.md` 6절에 추가, 관련 상위 문서 최소 수정 (변경 이력 행)

## 4. 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 모든 선택지는 새 crate 없음

### 복원력 (Resilience)

## Question 1 [중요]
미리보기 처리기 호스팅 구조와 시간 초과 처리 (NFR Q2-A 프로세스 밖만 · Q3-A 5초) 는?

A) 창당 미리보기 STA 스레드 1개 (메시지 루프 포함) + 그 스레드가 소유하는 미리보기 자리 창 1개
- 처리기 생성 · 초기화 · `SetWindow` · `DoPreview` · `Unload` 는 모두 그 스레드에서, 처리기 창 부모 = 미리보기 자리 창
- UI 스레드 → 자리 창은 비동기 위치 변경 (`SWP_ASYNCWINDOWPOS`) · `PostMessage` 만 (동기 메시지 금지 → 미리보기 쪽이 막혀도 UI 정지 없음)
- 시간 감시: 로딩 시작 → UI 스레드 타이머 5초 → 아직이면 `CoCancelCall` → 1초 더 → 그래도 아니면 그 스레드 · 자리 창을 버리고 (돌아오면 스스로 정리 · 종료) 새 스레드 · 자리 창. 버린 스레드 창당 2개 초과 = 그 창 처리기 미리보기 끔
- 판정 상태 기계는 `winder-core` 순수 함수 (시각 입력)

B) 처리기 호출을 매번 새 스레드에서 (끝나면 종료), 시간 초과 시 그 스레드만 버림 (스레드 생성 · 자리 창 생성이 선택마다 반복)

C) A 와 같지만 시간 초과 시 미리보기 대리 프로세스를 강제 종료 (그 대리 프로세스를 다른 프로그램과 함께 쓰면 그쪽 미리보기도 끊김)

X) Other (please describe after [Answer]: tag below)

**추천**: A (스레드 · 자리 창이 재사용되어 선택마다 비용이 없고, UI 스레드는 미리보기 쪽에 동기 메시지를 보내지 않아 어떤 처리기도 UI 를 멈추지 못함. 취소 → 버림 → 끔 순서로 단계가 명확. C 는 Winder 밖에 영향)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

### 성능 (Performance)

## Question 2 [중요]
그래픽 장치를 작업 스레드에서 준비하는 구조 (FD Q8-C, NFR Q5-A) 는?

A) 장치 = 작업 스레드, 그리기 대상 = UI 스레드
- 작업 풀 (LC-02) High 작업 `Graphics` (창당 1회): Direct3D 11 장치 (BGRA 지원, 하드웨어 → 실패 시 WARP) + 다중 스레드 Direct2D 팩터리 · Direct2D 장치 생성 → 우편함으로 넘김 (모두 스레드 간 사용 가능 객체)
- UI 스레드: Direct2D 장치 컨텍스트 + DXGI 스왑 체인 (칼럼뷰 창 1개, 플립 방식, 버퍼 2개) 생성 · 그리기 · `Present`. 이 단계 시간을 측정해 50 ms 안인지 확인
- 준비 전 · 장치 손실 뒤 다시 준비 중 = 테마 배경색 GDI 칠하기
- 대체 (불가 판명 시): U1 `ID2D1HwndRenderTarget` 을 UI 스레드에서 1회 생성 (NFR-03 1회성 예외, 상한 150 ms)

B) 전용 그리기 스레드가 칼럼뷰 그리기 전체를 맡음 (UI 스레드는 상태만 넘김, 그리기 · 입력 동기화가 복잡)

C) 첫 프레임 뒤 유휴 시간에 UI 스레드에서 장치 미리 생성 (UI 정지는 사용자 입력이 없는 때 1회, 칼럼뷰를 안 써도 비용)

X) Other (please describe after [Answer]: tag below)

**추천**: A (비용의 대부분인 장치 생성만 작업 스레드로 옮기고 그리기 경로는 U1 과 같은 UI 스레드 단일 소유라 동기화가 없음. U1 LC-09 의 스왑 체인 교체 경로 그대로)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 3
열 작업 key 와 열 상태 기계는? (FD: `TaskKey::Column(PaneId, usize)` = 열 번호. 첫 열 왼쪽에 상위 열이 추가되면 (BR-C-13) 열 번호가 모두 밀림)

A) 열 고유 번호 `ColumnId` (pane 안에서 열이 생길 때마다 증가, 다시 쓰지 않음) 로 key = `Column(PaneId, ColumnId)`. 열 번호가 밀려도 진행 중 열거를 다시 낼 필요 없음. 열 닫힘 = 그 key 취소, 다시 열거 = 같은 key 대체 (세대 +1). 우선순위: 사용자가 고른 열 · 바깥 이동 대상 열 = High, 재구성 중 상위 경로 열 · 감시 다시 열거 = Low. 상태 기계 (`Loading` → `Ready` · `Failed` · `Stopped`, 다시 열거 = `Ready` 유지 + 새 세대) 는 `winder-core` `reduce`

B) 열 번호 key 유지, 왼쪽 추가 때 진행 중 열거를 취소하고 새 번호로 다시 제출

C) 열 폴더 `ItemId` 를 key 로 (같은 폴더가 여러 pane 에 열리면 key 가 섞이지 않게 pane 포함)

X) Other (please describe after [Answer]: tag below)

**추천**: A (열 번호 변화와 작업 수명이 분리되어 단순하고, 같은 폴더를 닫았다 다시 연 경우도 새 열로 구분되어 늦은 결과가 섞이지 않음. C 는 같은 폴더를 다시 열면 이전 결과와 구분이 세대에만 의존)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

## Question 4
미리보기 썸네일 · 비트맵 메모리 상한 (NFR-04 칼럼뷰 시나리오 100 MB) 은?

A) 썸네일 캐시 = 창당 현재 1장 + 최근 4장 (LRU), 한 장 최대 1024 px 변, 합계 16 MB 상한 (넘으면 오래된 것부터 해제). 행 아이콘 = U1 LRU 512 (창당 공유) 그대로, 행 썸네일 없음. 유형 문구 캐시 = 확장자 1024개 상한. 열 항목 자체는 상한 없음 (열 수 · 항목 수에 비례, 측정 기록)

B) 현재 1장만 (캐시 없음, 되돌아가면 다시 읽음)

C) 썸네일 64장 LRU (상한 없음)

X) Other (please describe after [Answer]: tag below)

**추천**: A (↑ · ↓ 로 훑다가 돌아올 때 다시 읽지 않을 만큼만 보관하고 최악 16 MB 로 묶음. C 는 큰 이미지 폴더에서 수백 MB 가능)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

### 확장성 (Scalability)

## Question 5
열 감시 등록 (FD Q9-A, NFR Q6-A) 구조는?

A) 열 폴더마다 셸 변경 알림 1개 (하위 제외, 항목 이벤트). 창당 등록 표 (폴더 → 참조 수): 같은 폴더가 여러 pane · 열에 열리면 등록 1개 공유, 열 집합이 바뀔 때 차이만 등록 · 해제. 창당 상한 64개: 넘으면 화면에 보이지 않는 열부터 등록 해제하고, 다시 보일 때 1회 다시 열거 후 등록. 다시 열거 시점 = 순수 함수 (적응형 간격). U2 LC-19 (위치 사라짐 · 이름 변경 감시) 는 그대로

B) U2 LC-19 의 바탕 화면 루트 등록 (하위 포함) 에 항목 이벤트를 더해 한 곳에서 받음 (시스템 전체 파일 변경이 모두 UI 스레드로 들어옴)

C) 화면에 보이는 열만 등록

X) Other (please describe after [Answer]: tag below)

**추천**: A (필요한 폴더의 알림만 받아 브라우저 캐시 · 임시 파일 같은 시스템 전체 변경이 UI 스레드에 들어오지 않음. 4분할 × 깊은 경로에서도 상한으로 묶임. C 는 스크롤해 보이게 된 열이 낡아 있음)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

### 보안 (Security)

## Question 6
타사 미리보기 코드를 프로세스 안에 올리지 않는 규칙 (NFR Q2-A) 과 장치 생성 위치를 `check.ps1` 로 어떻게 강제합니까?

A) 파일 머리 표시 방식 (U3 `check:fileop-module` 과 같음): `check:preview-module` 표시가 있는 `winder-shell` 모듈에서만 `IPreviewHandler` · `IInitializeWith*` · 미리보기 처리기 `CoCreateInstance` 허용, 그 모듈의 `CoCreateInstance` 는 `CLSCTX_LOCAL_SERVER` 만 (`CLSCTX_INPROC*` · `CLSCTX_ALL` · `CLSCTX_SERVER` 0건). `check:graphics-module` 표시 모듈에서만 `D3D11CreateDevice` · `CreateDevice` (Direct2D). 다른 모듈 0건

B) 검사 대상 파일 경로를 `check.ps1` 에 직접 적음

C) 소스 검사 없이 코드 리뷰만

X) Other (please describe after [Answer]: tag below)

**추천**: A (U3 와 같은 방식이라 규칙 추가가 한 줄씩이고, 파일 이름 · 위치가 바뀌어도 표시를 따라감. 미리보기 처리기 생성 방식은 한 줄 실수로 타사 코드가 프로세스 안에 올라오므로 자동 검사가 필요)

[Answer]: A (위임 승인 2026-12-08T15:17:44Z, 추천값)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| LC 번호 | U4 = LC-34 ~ 46. U1 LC-01 ~ 14, U2 LC-15 ~ 23, U3 LC-24 ~ 33 은 참조만 | U1 ~ U3 방식 |
| 열거 묶음 합치기 예산 | 열거 결과 묶음 = 작업 스레드가 정렬까지 끝낸 조각 (BR-C-21 값 포함), UI 스레드는 정렬된 두 목록 합치기만 (1만 항목 1회 수 ms). 우편함 8 ms 예산 (LC-04) 안에서 열 단위 처리 | NFR-03, NFR-05 |
| 대상 열 우선 | 사용자가 고른 열 · 바깥 이동 대상 열 = High, 재구성 상위 열 · 감시 다시 열거 · 미리보기 정보 = Low, 세부 정보 = Low | NFR-05, BR-C-12 |
| 열 그리기 | 칼럼뷰 창 1개 · 그리기 대상 1개, 보이는 열만 · 열마다 보이는 행 ± 1화면 글자 배치 (LC-09 확장), 가로 스크롤은 그리기 원점 이동만 (다시 배치 없음) | BR-C-56, NFR-03 |
| 미리보기 정보 · 세부 정보 | 작업 풀 Low (`PreviewInfo(pane)` · `Details` 대체), 썸네일 · 속성 처리기 호출 = 오류 경계, 막히면 LC-03 교체 | NFR-08 |
| 미리보기 머묾 150 ms | UI 스레드 타이머 1개 (창당), 대상이 바뀌면 다시 시작 | BR-C-34 |
| 측정 관찰자 | LC-20 `FolderObserver` 확장 (칼럼뷰 지점 추가, 일반 실행 비용 = U2 와 같은 `bool` 확인 1회). 대리 프로세스 메모리 · 변경 생성기 = 스크립트 | NFR Q1-A |
| 오류 주입 (debug) | `PreviewFault` (`Panic` · `ComError` · `Hang`) = 미리보기 스레드 처리기 호출 앞 1곳, 검증 메뉴에서 켬 (release 없음) | NFR-08 |
| 깊은 경로 상한 | 열 수 상한 없음. 열 12개 · 1만 항목 열 측정 값으로 기록 | NFR-04, NFR Q4-A |
| 장치 손실 | `Present` · `EndDraw` 가 장치 손실 → 그리기 대상 해제 → `Graphics` 작업 다시 제출 (준비 중 = GDI 배경), 3회 연속 실패 = 대체 경로 (UI 스레드 1회 생성) | BR-F-74, BR-C-57 |
