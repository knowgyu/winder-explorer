# 논리 컴포넌트 - U4 column-view

- 인프라 (서버 · 큐 서비스 · 캐시 서버) 없음. 논리 컴포넌트 = 프로세스 안의 구성 요소 (U1 ~ U3 와 같음)
- C-xx = application-design 컴포넌트, LC-xx = NFR 설계용 논리 컴포넌트. LC-01 ~ 14 = U1, LC-15 ~ 23 = U2, LC-24 ~ 33 = U3, 이 문서 = LC-34 ~ 46 신설 + U1 ~ U3 LC 연동 변경
- 출처: `nfr-design-patterns.md`, 계획 `plans/column-view-nfr-design-plan.md` Q1 ~ Q6 (모두 A, 위임 승인 2026-12-08T15:17:44Z)

## 1. 목록 (신설)

| LC | 이름 | 소속 (C-xx · crate) | 책임 | 스레드 |
| --- | --- | --- | --- | --- |
| LC-34 | ColumnStore | C-04 ColumnModel · `winder-core` | 열 상태 기계 (`reduce`): `ColumnId` 발급, 열 상태 `Loading` → `Ready` · `Failed` · `Stopped` (다시 열거 = `Ready` 유지 + 새 세대), 선택 · 활성 열 · 오른쪽 열 교체 · `plan_navigation` · 너비. 작업 효과 = `SubmitTask(Column(pane, ColumnId), 우선순위)` · `CancelTask`, 열 집합 변화 = `WatchFolders` | UI 스레드 (`reduce`) |
| LC-35 | ColumnEnumerator | C-11 ShellGateway · `winder-shell` (`check:worker-module`) | 열 폴더 열거 → 묶음마다 크기 · 수정 날짜 · 유형 (확장자 캐시 1024) · `ItemKind` · 아이콘 인덱스 조회 → `sort_items` 로 정렬한 조각 → 첫 묶음 즉시 · 이후 묶음 전달, 마지막에 `FolderCaps`. 취소 토큰 확인 = 묶음마다. 오류 경계 | 작업 풀 (LC-02) |
| LC-36 | ColumnWatchSet | C-21 MainWindow · `winder-ui` (등록 · 수신 · 타이머) + `winder-core` (`column_watch_set` · `next_rescan_at`) | 창당 등록 표 (폴더 → 참조 수, 상한 64), 열 폴더마다 셸 변경 알림 (하위 제외, 항목 이벤트), 열 집합 차이만 등록 · 해제, 상한 초과 = 보이지 않는 열 해제 (`stale`) → 다시 보이면 1회 다시 열거 후 등록. 폴더별 500 ms 묶음 → `next_rescan_at` 까지 "다시 열거 필요" 표시 1개로 합침 → `ColumnChanged` | UI 스레드 |
| LC-37 | GraphicsDevice | C-34 RenderContext · `winder-ui` (`check:graphics-module`) | 창당 1개. 칼럼뷰 첫 필요 시 High 작업 `Graphics` → 작업 스레드에서 Direct3D 11 장치 (BGRA, 하드웨어 → WARP) · 다중 스레드 Direct2D 팩터리 · Direct2D 장치 → 우편함 → UI 스레드가 장치 컨텍스트 + DXGI 플립 스왑 체인 (버퍼 2) 생성 (시간 기록). 상태 `NotStarted` · `Preparing` · `Ready` · `Fallback` · `Failed`. 장치 손실 = 다시 준비 (3회 연속 실패 = 대체). 대체 = `ID2D1HwndRenderTarget` UI 스레드 1회 생성 (상한 150 ms, Info) | 준비 = 작업 풀, 그리기 = UI 스레드 |
| LC-38 | ColumnRenderer | C-24 ColumnView · `winder-ui` | 칼럼뷰 창 1개 · 그리기 대상 1개 (LC-37). 보이는 열만, 열마다 보이는 행만, 글자 배치 = 열마다 보이는 행 ± 1화면 보관 (LC-09 확장), 가로 스크롤 = 원점 이동, `ColumnLayout` (순수) 로 열 x 범위 · `scroll_to_show`. 준비 전 · 장치 없음 = GDI 배경. 맞춤 폭 = 상위 64개 측정. 그린 뒤 관찰자에 "열 · 첫 행 그려짐" 통지 (측정 모드만) | UI 스레드 |
| LC-39 | PreviewHost | C-25 PreviewPane · `winder-shell` (`check:preview-module`) + `winder-ui` (자리 창 배치) | 창당 미리보기 STA 스레드 1개 (메시지 루프, `CoEnableCallCancellation`) + 그 스레드 소유 자리 창. 명령 (`Load(slot, item, rect)` · `Resize` · `Unload` · `Quit`) = 스레드 우편함 + `PostThreadMessage`. 처리기 조회 (`AssocQueryStringW`) → `CLSCTX_LOCAL_SERVER` 생성 → 초기화 (스트림 → 항목 → 파일) → `SetWindow(자리 창)` · `SetRect` · `DoPreview` → 결과 `PreviewReported` (UI 우편함). UI → 자리 창 = `SWP_ASYNCWINDOWPOS` · `PostMessage` 만. 오류 경계 + 주입 지점 (LC-46). 첫 필요 시 생성 | 미리보기 스레드 |
| LC-40 | PreviewWatchdog | C-25 · `winder-core` (`preview_watch` 순수 상태 기계) + `winder-ui` (타이머 · 실행) | 로딩 시작 시각 기록 → 5 s 타이머 → 아직이면 `CancelPreviewCall` (`CoCancelCall(미리보기 스레드 ID)`) → 1 s → 아직이면 `AbandonPreviewThread` (LC-39 에 버림 표시, 새 스레드 · 자리 창 생성) → 버린 수 > 2 = `PreviewDisabled` (창 단위, Warn). 버린 스레드는 돌아오면 `Unload` · 해제 · 종료 (결과는 세대로 폐기) | UI 스레드 |
| LC-41 | PreviewInfoLoader | C-25 · C-11 · `winder-shell` (`check:worker-module`) | Low 작업 `PreviewInfo(pane)` (대체): 이름 · 크기 · 유형 · 수정 날짜 (사용자 지역 형식) + 썸네일 (`IShellItemImageFactory`, `SIIGBF_THUMBNAILONLY`, 장변 ≤ 1024 px) → `HBITMAP` 전달. 오류 경계 | 작업 풀 |
| LC-42 | ThumbnailCache | C-25 · `winder-ui` | 키 = (`ItemId`, 크기, DPI). 현재 1장 + 최근 4장 LRU, 합계 16 MB 상한 (넘으면 오래된 것 해제), `HBITMAP` → Direct2D 비트맵 1회 변환 후 원본 해제. 장치 손실 = 비우기 | UI 스레드 |
| LC-43 | DetailsLoader | C-26 DetailsPane · `winder-shell` (`check:worker-module`) | Low 작업 `Details` (창당, 대체): `GetPropertyStore` → 미리보기 세부 정보 목록 → `PSFormatForDisplay` → `DetailsResult`. 여러 항목 = 개수 · 파일 합계 크기, 실패 = 이름 · 종류만. 오류 경계 | 작업 풀 |
| LC-44 | SidePanelHost | C-21 · C-25 · C-26 · `winder-ui` (+ `winder-core` `preview_slot`) | 창 오른쪽 패널 1개 (미리보기 · 세부 정보 · 없음), 경계 폭, 처리기 자리 계산 (`preview_slot`) → 자리 바뀜 = LC-39 `Unload` 후 새 자리 `Load`. 150 ms 머묾 타이머 (창당 1개). 기본 보기 선택 변경 이벤트 → `DefaultViewSelection` | UI 스레드 |
| LC-45 | ColumnMetrics | C-33 AppHost · `winder-app` (CSV) + `winder-ui` (LC-20 `FolderObserver` 확장) + `tools/measure-folder.ps1` | 측정 모드에서만: 칼럼뷰 시나리오 6개 진행 (`FolderRun` 확장, 입력 흉내 = 칼럼뷰 명령 직접 발행), 아래 측정 지점 기록 → CSV 1줄. 스크립트 = 시험 폴더 생성 (`cols-1000` · 깊이 12 · 100 MB 텍스트 · PDF · PNG), `column-watch` 변경 생성기, 대리 프로세스 개인 작업 집합, 10회 집계 · 종료 코드 | UI 스레드 (관찰), 스크립트 = 외부 |
| LC-46 | PreviewFaultInjector | C-25 · `winder-shell` (`#[cfg(debug_assertions)]`) | 미리보기 스레드 처리기 호출 앞 1곳: `Panic` · `ComError` · `Hang` (끝나지 않는 대기 = 취소 가능 대기), 검증 메뉴에서 켬 (U3 `OpsFault` 방식). release 에 없음 | 미리보기 스레드 |

### LC-45 측정 지점

| 지점 | 기록 내용 | 쓰는 NFR |
| --- | --- | --- |
| `switch_cmd` · `first_col_painted` | 칼럼뷰 전환 명령 처리 → 첫 열 첫 행 그려짐 (`switch_painted_ms`, 실행 안 첫 전환 · 두 번째 전환 따로) | NFR-03 (첫 그리기) |
| `graphics_start` · `graphics_ready` · `graphics_ui_ms` | 장치 준비 시작 → 완료, UI 스레드 단계 (장치 컨텍스트 · 스왑 체인) 시간, 경로 (작업 스레드 · 대체) | NFR-03 (첫 그리기), 대체 판정 근거 |
| `select_cmd[n]` · `next_col_painted[n]` | 선택 명령 처리 → 다음 열 첫 행 그려짐 (`next_col_painted_ms`, 선택 21회 중앙값 · 최대) | NFR-05 |
| `col_first_painted` · `col_enum_done` · `scroll_end_painted` | 1만 항목 열 첫 행 · 마지막 묶음 반영 · 끝까지 스크롤 그려짐 | NFR-02 (칼럼뷰) |
| `deep_target_painted` · `deep_all_ready` | 깊은 경로 대상 열 첫 행 · 모든 열 `Ready` | NFR-02 · 05 (깊은 경로) |
| `preview_settled` · `preview_shown` · `preview_unload` | 머묾 끝 → 처리기 표시, 취소 때 해제 완료 | NFR-03 (미리보기), 기록 |
| `rescan_count` · `rescan_busy_ms` · `rescan_last_applied` | 다시 열거 횟수 · 작업 스레드 점유 합 · 마지막 반영 시각 (UTC, 스크립트의 마지막 생성 시각과 비교 → `watch_settled_ms`) | NFR-03 (자동 갱신) |
| `ui_max` · `probe_max` | LC-06 최대 처리 시간, `ResponsivenessProbe` 최장 무응답 (시나리오 구간) | NFR-03 전체 |
| `pws` · `prevhost_pws` | Winder 개인 작업 집합 (1분 유휴 뒤), 대리 프로세스 개인 작업 집합 (스크립트) | NFR-04 (2) |

## 2. 상호작용 흐름

```text
[Column select -> next column] (Q3-A)
ColumnSelect -> reduce (LC-34): close right columns -> CancelTask(Column(p, id_old))
  new Column{ id = next_id++, Loading } -> SubmitTask(Column(p, id), High)
LC-01 High queue -> LC-02 worker -> LC-35 enumerate batch -> sort -> Mailbox
Mailbox (8 ms budget) -> TaskFinished(Column(p, id), gen, batch) -> merge sorted
LC-38 paint visible rows -> (measure) next_col_painted

[Graphics device] (Q2-A)
first column-view need -> PrepareGraphics -> SubmitTask(Graphics, High)
worker: D3D11CreateDevice(BGRA, HW | WARP) -> D2D factory(MT) -> ID2D1Device -> Mailbox
UI: GraphicsReady(Ok) -> DeviceContext + CreateSwapChainForHwnd(flip, 2) -> paint
before ready: WM_PAINT -> GDI theme background only
GraphicsReady(Err) | UI step impossible -> Fallback: CreateHwndRenderTarget on UI (1x, <= 150 ms)
device lost -> drop target -> SubmitTask(Graphics) again (3 fails -> Fallback)

[Preview] (Q1-A, NFR Q2-A, Q3-A)
target changed -> SubmitTask(PreviewInfo(p), Low) -> info + thumbnail -> LC-42 cache
150 ms settled -> LC-44 slot -> LC-39 PostThreadMessage(Load(slot, item, rect))
preview thread: AssocQueryString -> CoCreateInstance(LOCAL_SERVER) -> Initialize
  -> SetWindow(slot window) -> DoPreview -> Mailbox(PreviewReported)
LC-40: t0 = load start -> +5 s pending -> CoCancelCall(preview thread)
  -> +1 s pending -> abandon thread + new thread/slot window -> abandoned > 2 -> disable
UI -> slot window: SetWindowPos(SWP_ASYNCWINDOWPOS) | PostMessage only

[Column watch] (Q5-A, NFR Q6-A)
column set changed -> WatchFolders(column_watch_set) -> LC-36 diff -> register | release
  registry > 64 -> release hidden columns (stale) ; visible again -> rescan once + register
notify (folder f) -> 500 ms batch -> pending[f] = true
  now >= next_rescan_at(last_end, last_dur) -> ColumnChanged{ p, f } -> SubmitTask(Column(p, id), Low)

[Measure] (NFR Q1-A)
--measure-folder <root> --measure-scenario column* -> FolderObserver (column points)
  -> scenario drives commands -> LC-45 points -> CSV line -> close
tools/measure-folder.ps1 -> fixtures + change generator -> 10 runs -> median -> exit 0/1/2
```

## 3. 공유 자원 · 동기화

| 자원 | 보호 방식 | 잠금 보유 시간 |
| --- | --- | --- |
| 열 상태 (`ColumnModel`) | UI 스레드 `reduce` 만 변경, 작업 결과는 우편함 (LC-04) 으로만 | - |
| 유형 문구 캐시 | 작업 스레드 공유 `Mutex<HashMap>` (1024 상한) | 조회 · 삽입 순간만 (셸 호출은 잠금 밖) |
| Direct3D 11 장치 · Direct2D 장치 | 작업 스레드가 만들고 우편함으로 UI 스레드에 이동, 이후 UI 스레드 전용 (다중 스레드 팩터리라 생성 스레드와 달라도 안전) | - |
| 미리보기 처리기 · 자리 창 | 미리보기 스레드 전용 (STA). UI 는 명령 우편함 + `PostThreadMessage`, 자리 창은 비동기 위치 변경만 | 명령 우편함 = 넣기 · 꺼내기 순간만 |
| 버린 미리보기 스레드 | 세대 번호로 결과 폐기, 스레드가 스스로 정리 · 종료 (UI 는 기다리지 않음) | - |
| 썸네일 · 아이콘 비트맵 | UI 스레드 전용 (LC-42, LC-10) | - |
| 감시 등록 표 | UI 스레드 전용 | - |
| U1 ~ U3 자원 | 각 unit 3절 그대로 | 같음 |

## 4. 설정값 (상수, U6 에서 설정 파일 노출 여부 결정)

| 상수 | 값 | 근거 |
| --- | --- | --- |
| `PREVIEW_SETTLE` | 150 ms | BR-C-34, FD Q7-A |
| `PREVIEW_TIMEOUT` · `PREVIEW_CANCEL_GRACE` | 5 s · 1 s | NFR Q3-A, 설계 Q1-A |
| `PREVIEW_ABANDON_LIMIT` | 창당 2 (초과 시 처리기 미리보기 끔) | NFR Q3-A |
| `THUMB_CACHE` | 5장 (현재 1 + 최근 4) · 16 MB · 장변 1024 px | 설계 Q4-A |
| `TYPE_TEXT_CACHE` | 1024개 | 설계 Q4-A |
| `WATCH_LIMIT` | 창당 64 폴더 | 설계 Q5-A |
| `RESCAN_MIN` · `RESCAN_FACTOR` | 500 ms · 직전 열거 시간 × 2 | NFR Q6-A |
| `FIT_WIDTH_SAMPLE` | 이름 길이 상위 64개 | BR-C-25 |
| `GRAPHICS_FALLBACK_LIMIT` · `GRAPHICS_RETRY_LIMIT` | 대체 경로 UI 1회 150 ms 상한 · 장치 손실 3회 연속 | NFR Q5-A, 설계 Q2-A |
| 열 · 미리보기 열 너비 | 기본 220 · 320 DIP, 범위 120 ~ 1200 · 200 ~ 1200 DIP | BR-C-24 |

## 5. U1 ~ U3 논리 컴포넌트 연동 변경

| 기존 LC | 변경 |
| --- | --- |
| LC-01 TaskQueue | 새 보기 작업 key: `Column(PaneId, ColumnId)` (U1 `Column(PaneId, usize)` 대체), `Graphics` (창당 1회, High), `PreviewInfo(PaneId)` · `Details` (Low), `Open(n)` (기본 동사, 대체 없음). 우선순위 = 대상 열 High, 상위 · 감시 다시 열거 Low |
| LC-02 WorkerPool | 새 작업 종류: 열 열거 (LC-35), 장치 준비 (LC-37), 미리보기 정보 · 썸네일 (LC-41), 세부 정보 (LC-43), 기본 동사 실행 |
| LC-03 WorkerSupervisor | 대상 그대로 (열 열거 · 썸네일 · 속성 처리기 막힘 교체). 미리보기 스레드는 대상 아님 (LC-40 이 따로 감시) |
| LC-04 ResultMailbox | 결과 종류 추가: 열 묶음, 장치, 미리보기 정보, 세부 정보, `PreviewReported` (미리보기 스레드 발신) |
| LC-05 ErrorBoundary | 새 진입점: 열거 · 유형 조회, 썸네일, 속성, 처리기 호출, 변경 알림 수신 |
| LC-06 UiWatchdog | 변경 없음, LC-45 `ui_max` 에 사용 |
| LC-08 StartupSequencer | 변경 없음 (칼럼뷰 부품 = 첫 필요 시, 세션 복원 칼럼뷰는 U6 에서 같은 지연 규칙) |
| LC-09 RenderContext | 그리기 대상 = LC-37 (스왑 체인 경로, U1 Q8-A 교체), 글자 배치 보관을 열 단위로 확장 (LC-38). `ID2D1HwndRenderTarget` 은 대체 경로로만 |
| LC-10 IconCache | 변경 없음 (창당 LRU 512, 모든 열 공유) |
| LC-19 LocationWatcher | 변경 없음 (위치 사라짐 · 이름 변경). 칼럼뷰 pane 의 `LocationRenamed` 는 `rename_prefix` (BR-C-50) 로 열에도 반영. 열 내용 감시는 LC-36 |
| LC-20 FolderMetrics | 칼럼뷰 시나리오 · 지점 추가 (LC-45), CSV 계약 열 그대로 + 참고 열 추가 |
| LC-24 · 28 ~ 31 (U3) | 칼럼뷰 = Winder 화면으로 재사용: 놓기 대상 resolver 에 `ColumnFolder` · 열 빈 공간 추가 (LC-28), 끌기 (LC-29), 메뉴 (LC-30), 실행 취소 `ShellCommand` (LC-31). U1 시험 패널 연결점은 칼럼뷰로 옮기고 삭제 (BR-C-58) |
| `check.ps1` | 파일 머리 표시 2종 추가: `check:preview-module` (처리기 관련 이름 · `CLSCTX_LOCAL_SERVER` 만), `check:graphics-module` (장치 생성). U1 ~ U3 규칙 유지 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:40:59Z | 작성 (LC-34 ~ 46, 측정 지점 9행, 흐름 5개, U1 ~ U3 LC 연동 변경) | column-view-nfr-design-plan.md Q1 ~ Q6 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
