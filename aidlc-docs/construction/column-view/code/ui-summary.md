# 화면 요약 - U4 column-view (`winder-ui` 칼럼뷰 · 미리보기 · 오른쪽 패널)

- 범위: 계획 Step C13 ~ C15 (트랙 UC, 칼럼뷰), C16 ~ C17 (트랙 UP, 미리보기 · 오른쪽 패널), C20 (병합 정리). 작성 2026-12-09, 병합본 2026-12-10 (C22, `ui-summary-column.md` · `ui-summary-preview.md` 를 합침)
- 작업 방식: 트랙 UC (`u4-ui-column`) · UP (`u4-ui-preview`) · D (`u4-app`) 를 main `7b5c5d3` 기준 worktree 에서 병렬 → 충돌 없이 병합 (`80cabe4` · `93ea918` · `40a0436`) → C20 정리 `6952565`
- 새 crate 없음, `Cargo.toml` · `Cargo.lock` 변경 없음
- 검사 (C20 뒤): `pwsh -File tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 작업 공간 시험 669 통과 / 0 실패 / 4 무시 · 소스 검사)

## 1. `win/app.rs` 연결 위치 (C12 연결 줄 + C20)

| 연결 | 위치 | 부르는 함수 |
| --- | --- | --- |
| 필드 | `Inner.column_ui` · `Inner.preview_ui` · `Inner.preview_host` | 하위 모듈 상태 (C20 에서 `allow(dead_code)` 제거, `Inner.column_measure` 삭제) |
| 메시지 갈래 | 칼럼뷰 · 오른쪽 패널 · 경계 창 프로시저, `WM_APP_COLUMN_CHANGE` · `WM_APP_GRAPHICS_RETRY` | `column_ui` · `preview_ui` |
| 효과 갈래 | `PrepareGraphics` · `WatchFolders` · `LoadPreview` · `UnloadPreview` · `CancelPreviewCall` · `AbandonPreviewThread` | `column_ui` · `preview_ui` · `column_measure::effect` |
| 타이머 | 미리보기 150 ms (머묾) · 5 s 감시, `TIMER_COLUMN_RESCAN`, `TIMER_SELECTION_READ` (0x5A10, 타이머 함수) | `column_ui` · `preview_ui` |
| 화면 반영 | `render` → `column_ui::render` · `preview_ui::render`, `publish_snapshot` → `column_measure::fill_snapshot` | 상태 요약 비교 뒤 바뀐 것만 |
| 메뉴 | [보기] "칼럼" (Ctrl+Shift+9), [표시] 미리보기 창 (Alt+P) · 세부 정보 창 (Alt+Shift+P) | `SetViewMode(Column)` · `ToggleSidePanel` |
| 정리 | `teardown` → `shell_ui::teardown` (칼럼뷰 이름 편집 취소) → `column_ui::teardown` · `preview_ui` · `column_measure::teardown` | - |
| 삭제 (C20) | U1 시험 패널: `ColumnPanel` · `ColumnSync` · `column_proc` · `CLASS_COLUMN_TEST` · `IDC_TOOLBAR_COLUMN_TEST` · `PaneUi.column` · `win/column/test_panel.rs` · `shell_ui` 대체 경로 · `MenuTarget::Item` | BR-C-58 |

## A. 칼럼뷰 (트랙 UC)
### A1. 파일

| 파일 | 구분 | 내용 |
| --- | --- | --- |
| `src/column_layout.rs` | 채움 (순수) | 열 띠 배치 `strip` · `Strip` (열 x 범위 · 미리보기 열 · 보이는 열), `scroll_to_show` (BR-C-26, P-09), 너비 범위 · 끌기 너비 · 맞춤 폭 · 맞춤 표본 64개 (BR-C-24 · 25), 좌표 판정 `hit_test`, 열 손잡이 `thumb` · `scroll_from_thumb`, DIP ↔ 픽셀 |
| `src/keys.rs` | 수정 | `ColumnKey` · `column_key` (칼럼뷰 컨트롤 키: 방향키 · Home · End · Page (Shift 범위) · → · ← · Enter · Ctrl+A), `type_ahead_char` (완성 글자만), `vk::PRIOR` · `vk::NEXT` |
| `src/win/column.rs` | 다시 씀 | `ColumnView` (`Winder.ColumnView`, pane 마다 1개): 상태 반영 `sync` (열 화면 상태 `ColumnId` 짝 · 활성 열 필터 · 세로 위치 · 가로 자동 스크롤), 처리기 자리 알림, 키 (`on_key` · `on_char`), 선택 스냅숏 · 상태 표시줄 값, 이름 편집 상자 (`IDC_NAME_EDIT` 401), 메뉴, 끌기 · 놓기 판별 (`ColumnDrop`), 창 프로시저 `column_view_proc` |
| `src/win/column/paint.rs` | 채움 | 그리기 (LC-38): GDI 배경 (장치 전), 보이는 열 · 행만, 항목 아이콘 = 열거 인덱스 → `PaneModel.icons` 조회 결과 → 모르면 기본 아이콘으로 그리고 그리기 뒤 `IconsNeeded` 1회 (C20), 열별 글자 배치 보관, 선택 강조 (활성 = 강조색, 경로 = 흐린 회색 `separator`), 폴더 화살표, 열 상태 문구, 손잡이, 경계선, 포커스 · 놓기 강조, 미리보기 열 (썸네일 · 큰 아이콘 · 정보 4가지 · 여러 항목 요약), 측정 지점 |
| `src/win/column/graphics.rs` | 채움 (`check:graphics-module`) | 작업 스레드 장치 준비 `prepare` (D3D11 BGRA 하드웨어 → WARP, 다중 스레드 D2D 팩터리 · 장치), 창당 장치 자리 `GraphicsSlot`, 장치 손실 다시 준비 `reprepare` (이름 있는 스레드 1개), 실측 시험 1개 |
| `src/win/column/input.rs` | 채움 | 마우스: 클릭 · Ctrl · Shift · 빈 공간 · 두 번 클릭 · 경계 끌기 · Shift+끌기 · 경계 두 번 클릭 맞춤 · 손잡이 끌기 · 휠 · Shift+휠 · 가로 휠 · 가로 스크롤 막대 · 끌기 시작 · 경계 커서 |
| `src/win/render.rs` | 수정 (`check:graphics-module`) | 그리기 대상 2경로: 스왑 체인 (`with_devices`: 장치 컨텍스트 + DXGI 플립 스왑 체인 버퍼 2, `Present`, `ResizeBuffers`), 대체 (`ID2D1HwndRenderTarget`, D2D 팩터리는 처음 필요할 때). 공통 `ID2D1RenderTarget` 으로 그림. 장치 손실 코드 3종 (`D2DERR_RECREATE_TARGET` · `DXGI_ERROR_DEVICE_REMOVED` · `RESET`). 썸네일 픽셀 → 비트맵 `bitmap_from_bgra`, 글자 폭 `layout_width`, `prepare_target` |
| `src/win/watcher.rs` | 수정 | `FolderWatch` (열 폴더 1개 등록, 하위 제외, 항목 이벤트, 알림 `WM_APP_COLUMN_CHANGE`), `FolderWatch::read` (잠금 안 PIDL 복사 + 패닉 경계 → 바뀐 폴더 후보). LC-19 위치 감시는 그대로 |
| `src/win/app/column_ui.rs` | 채움 | C12 연결 함수 13개 전부 + 칼럼뷰 창 표 · 장치 경로 · 감시 등록 표 · 다시 열거 (2 ~ 4절) |
| `src/win/app/shell_ui.rs` | 최소 수정 | U3 Winder 화면 경로를 칼럼뷰 창으로 먼저 보냄: `focus_of` (`Column` · `NameEdit`), `pre_translate` (편집 상자 금지 문자), `focused_column_selection`, `begin_rename`, `select_items`, `selection`. 시험 패널 대체 경로는 C20 에서 삭제 |
| `tests/column_layout.rs` | 신규 | 11개: 배치 · DIP 왕복 · 범위 · 끌기 · 맞춤 폭 · 표본 64 · `scroll_to_show` 사례 · 경계 사례 · 보이는 열 · 좌표 판정 · 손잡이 |
| `tests/column_layout_prop.rs` | 신규 | P-09 2개: 임의 조절 순서 (core `reduce` `ColumnResize` + 끌기 너비) 뒤 너비 범위 · Shift 뒤 모두 같음, `scroll_to_show` 범위 · 대상 보임 · 합계 ≤ 폭 = 0 |
| `tests/keys.rs` | 수정 | +3: 칼럼뷰 컨트롤 키 · 넘기는 키, 입력 검색 글자, `Column` 맥락 (U4 전역 키 3개 · 열 안 이동 키 표 없음 · 파일 키) |
| `tests/ids.rs` | 수정 | +1 · 단언 추가: U4 창 클래스 4개, 칼럼뷰 · 오른쪽 패널 · 메뉴 항목 ID, 타이머, 범위 겹침 없음 |
| `tests/rows.rs` | 수정 | +1: 열 단위 가상화 범위 (1만 항목 열 끝 · 짧은 열 · 빈 열) |

### A2. 그래픽 장치 경로 (LC-37, 결정 지점 7절 결정 5)

| 단계 | 스레드 | 구현 |
| --- | --- | --- |
| 준비 | 작업 스레드 (`TaskKind::PrepareGraphics`) | `graphics_preparer` → `graphics::prepare`: `D3D11CreateDevice` (BGRA, 하드웨어 → WARP) → `D2D1CreateFactory(MULTI_THREADED)` → `CreateDevice` → 창당 장치 자리 |
| UI 단계 | UI (`column_ui::render`, `graphics = Ready` 뒤) | `RenderContext::with_devices`: `CreateDeviceContext` + `CreateSwapChainForHwnd` (플립 순차, 버퍼 2) + 백 버퍼 비트맵. 측정 지점 `GraphicsUi{Worker}` (창당 1회) |
| 준비 전 | UI | GDI 테마 배경만 (`paint`) |
| 대체 | UI 1회 | 준비 실패 (`Failed`) 또는 UI 단계 실패 → `RenderContext::new` + `prepare_target` (`CreateHwndRenderTarget`), 시간 Info (150 ms 넘으면 Warn), `GraphicsUi{Fallback}`. 그것도 실패 = GDI 배경 `GraphicsUi{Gdi}` |
| 장치 손실 | UI → 스레드 1개 | 모든 칼럼뷰 그리기 대상 떼기 → `graphics::reprepare` (스레드 `winder-graphics` 에서 같은 `prepare`, 끝나면 `WM_APP_GRAPHICS_RETRY`) → 다시 UI 단계. 1분 안 3회 넘으면 대체 경로 |

실측 (2026-12-09, 이 PC, debug, 시험 `win::column::graphics::tests::devices_prepared_off_thread_draw_on_this_thread`): 작업 스레드 준비 47.4 ms (하드웨어), UI 스레드 단계 (장치 컨텍스트 + 스왑 체인) 2.4 ms, 그리기 1회 성공. **작업 스레드 장치 준비가 공개 방법으로 가능** → 결정 5 (대체 경로 기본화) 발동 안 함, NFR-03 1회성 예외 불필요.

### A3. 칼럼뷰 창 동작 (C13)

| 규칙 | 구현 |
| --- | --- |
| BR-C-02 · 05 · 07 · 08 | 클릭 = `ColumnSelect` (Ctrl = Toggle, Shift = Extend), 빈 공간 = `ColumnClear`. 선택된 여러 항목 중 하나를 그냥 누르면 끌기 판정 뒤 `Replace` |
| BR-C-22 · 23 | 행 = 16 DIP 아이콘 + 이름 + 폴더 화살표, 활성 열 선택 = 강조색, 다른 열 선택 = `separator` 색, 열 상태 문구 3종 (느린 불러오기 · 빈 열 · 실패) |
| BR-C-24 · 25 | 경계 끌기 = `ColumnResize` (움직일 때마다, 같은 값은 생략), Shift = `all`, 미리보기 열 오른쪽 경계 = `Preview`, 두 번 클릭 = 이름 길이 상위 64개 글자 배치 폭 + 아이콘 · 여백 · 화살표 · 손잡이 |
| BR-C-26 | 상태 반영 때: 활성 열이 바뀌면 활성 열, 열 · 미리보기 열이 새로 생기면 가장 오른쪽 구간을 `scroll_to_show` (둘 다면 오른쪽 우선), 합계 ≤ 폭 = 0 |
| BR-C-28 · 29 | 키 = `column_key` → `ColumnMove` · `ColumnOpen` (활성 열 포커스 항목, 선택에 없으면 첫 선택) · `ColumnSelectAll`. 두 번 클릭: 폴더 = `NavigateRequested` (그 열 활성만), zip · 파일 = `ColumnOpen` |
| BR-C-30 | `WM_CHAR` 완성 글자 = `ColumnTypeAhead{now}` |
| BR-C-31 | 휠 = 커서 아래 열 세로, Shift+휠 · 가로 휠 · 가로 스크롤 막대 = 열 띠 가로 |
| BR-C-48 (화면) | 같은 포커스 항목이 다시 열거 · 정렬로 옮겨지면 세로 위치를 같은 화면 자리로 보정, 포커스가 바뀌면 보이게 |
| BR-C-53 | 활성 열만 `filter_items` (열 · 세대 · 항목 수 · 필터가 같으면 다시 계산 안 함) |
| BR-C-56 | 창 1개 · 그리기 대상 1개, 보이는 열 · 행만, 글자 배치 = 열마다 보이는 행 ± 1화면 (`ItemId` 키), 아이콘 LRU 창당 (U1 `IconCache`), 썸네일 비트맵 자리당 1개 |
| BR-C-04 · 33 · 34 · 37 · 40 | 미리보기 열 = `preview_target` 이 있을 때만. 처리기 자리 = 큰 미리보기 칸 (`preview_host::place(ColumnPreview(pane), 칼럼뷰 창, 사각형)`, 숨김 · 대상 없음 · 화면 밖 = 빈 사각형, 같은 값은 다시 안 알림). 처리기가 그 자리에 보이는 중이면 칸을 비우고, 아니면 썸네일 (`PreviewInfo.thumbnail` 픽셀 → D2D 비트맵) → 큰 아이콘. 정보 = 이름 · `size_text` · `type_text` · `modified_text`, 실패 = "미리 볼 수 없습니다", 여러 항목 = "{0}개 항목" + 합계 크기 |
| NFR-03 | 상태 반영은 요약 비교로 같으면 바로 돌아감, 아이콘 비트맵 생성 그리기당 8 ms 예산, 선택이 16개 넘으면 강조 판정에 집합 |

### A4. Winder 화면 연결 · 감시 · 상태 표시줄 (C14)

| 항목 | 구현 |
| --- | --- |
| `SelectionSource` (BR-C-42) | `ColumnView::selection` = `{pane, Surface::Column, 활성 열 폴더, 활성 열 선택}`. 파일 키 · 명령 모음 (`shell_ui::selection`) 이 씀 |
| `SelectItems` · `BeginRename` | 활성 열에서 그 행을 보이게 (선택은 `reduce` 가 이미 함), 아직 없으면 5초까지 목록이 바뀔 때 다시 봄. 이름 편집 상자 = 행 글자 칸 위, 스크롤 · 열 닫힘 · 숨김 = 취소, Enter · Esc = `column_ui::pre_translate`, 금지 문자 = `shell_ui::pre_translate` |
| 메뉴 (BR-C-45) | 행 우클릭 = 선택 안 된 행이면 그 행만 선택 후 열 선택 전체 항목 메뉴, 빈 공간 = `ColumnClear` 후 그 열 폴더 배경 메뉴, 메뉴 키 · Shift+F10 = 활성 열 포커스 행. 오류 경계 · `OpsFault::SurfaceMenu` · 대기 커서 (`mark_menu`) = U3 그대로 |
| 끌기 · 놓기 (BR-C-47) | 끌기 = 그 열 선택으로 `dragdrop::begin_drag` (원본 열 폴더 · 항목 기억). 놓기 판별기 = 폴더 행 (`DropSite::ColumnFolder`) · 그 밖 열 안 = 열 폴더, 원본 항목 · 원본 열 = 대상 아님, `drop_allowed` (파싱 이름 캐시), 폴더 행 위 1초 = 우편함으로 `ColumnSelect`, 놓기 = U3 D-2 (`FileOpRequested`, 출처 `Surface::Column`) |
| 실행 취소 (BR-C-46) | `UndoNonView` 경로 그대로 (변경 없음) |
| 열 폴더 감시 (LC-36) | 등록 표 (폴더 → 등록 1개), `WatchFolders` 차이만 등록 · 해제, 상한 64 (보이는 열 먼저), stale 폴더 열이 다시 보이면 등록 + `ColumnChanged` 1회. 알림 → 폴더별 처음 알림 + 500 ms · `next_rescan_at` 중 늦은 때 → `TIMER_COLUMN_RESCAN` → `ColumnChanged` (그 폴더를 연 pane 마다). 진행 끝 = 그 폴더 열 `rescan.pending` 모두 거짓 → `last_end` · `last_duration` 기록 + `RescanApplied{busy}` |
| 상태 표시줄 (BR-C-53 · 54) | 칼럼뷰가 보이는 pane: 첫 칸 = 활성 열 항목 수 (필터면 "필터: n개 표시 (전체 m개)"), 불러오는 중 "(읽는 중)", 둘째 칸 = 선택 수 |

### A5. C20 반영 · 남은 항목

| # | 항목 | 결과 |
| --- | --- | --- |
| 1 | U1 시험 패널 삭제 (BR-C-58) | 반영 (C20 `6952565`, 1절 삭제 행) |
| 2 | `Inner::column_ui` 의 `allow(dead_code)` | 제거 |
| 3 | 항목별 아이콘 (exe · lnk, `Item.icon = None`) | 반영: core `IconsNeeded` 를 칼럼뷰 pane 으로 옮김 (`PaneModel.icons`), 그리기가 모르는 아이콘을 요청하고 결과 수가 바뀌면 다시 그림 (상태 요약 `look` 에 조회 수 포함). 실제 표시는 C25 확인 |
| 4 | 숨긴 항목 흐림 (BR-C-22) | 알려진 항목 K-U4-01: `Item` 에 숨김 속성 없음 (core `Item` + shell 열거 변경 필요) |
| 5 | 장치 손실 뒤 다시 준비 core 명령 | 알려진 항목 K-U4-02: 화면 계층 스레드 1개로 같은 준비 함수 호출 (동작 충족), `WindowState.graphics` 는 `Ready` 그대로 |
| 6 | `Column.stale` 미사용 (stale 목록 = `ColumnUi.unwatched`) | 기록만 |
| 7 | 플립 모델 스왑 체인 위 자식 창 (이름 편집 상자 · 미리보기 자리 창) 표시 | C25 확인 (안 보이면 `render.rs` 를 비트블릿 방식으로) |
| 8 | 감시 알림 폴더 매칭 = PIDL 바이트 같음 (라이브러리 경유 PIDL 은 놓칠 수 있음) | C25 확인 |
| 9 | 칼럼뷰 전환 화면 GUI 확인 (잠긴 PC) | C25 |

### A6. 트랙 D · UP 에 주는 계약

- 측정 지점 (`column_measure::point`): `ColumnPainted{pane, column}` = 열마다 항목이 든 첫 그리기 1회, `ScrollEndPainted{pane, column}` = `Ready` 열을 아래로 스크롤한 상태에서 마지막 행이 그려질 때 1회, `GraphicsUi{path, elapsed}` = 창당 1회 (`Worker` · `Fallback` · `Gdi`), `RescanApplied{pane, column, busy}` = 다시 열거 1회 끝날 때
- 칼럼뷰 창 = 클래스 `Winder.ColumnView`, ID `IDC_COLUMN_VIEW_FIRST + pane`. 끝까지 스크롤 = `ColumnMove{End}` 명령 (활성 열 포커스가 끝 행 → 그 행이 보이게 세로 위치)
- UP: `preview_host::place(ColumnPreview(pane), 칼럼뷰 창, 큰 미리보기 칸)` 만 부름 (상태 반영 · 크기 · 가로 스크롤 · 보임 · 숨김 때, 같은 값은 생략, 숨김 = 빈 사각형). 미리보기 열 썸네일은 UC 가 `PreviewInfo.thumbnail` 로 직접 그림 (UP `thumbs` 캐시 안 씀)

## B. 미리보기 · 오른쪽 패널 (트랙 UP)

### B1. 파일

| 파일 | 내용 |
| --- | --- |
| `crates/winder-ui/src/thumbs.rs` | 순수 썸네일 캐시 `ThumbCache<B>` (5장 · 16 MB · 장변 1024 px, 키 = `ThumbKey { item, size_px, dpi }`), `thumb_fits` · `thumb_bytes` · `fit_within` |
| `crates/winder-ui/src/layout.rs` | `reserve_side` (pane 영역 오른쪽에서 [경계 | 패널] 떼기, pane 가로 좌표 비례 축소), `side_width_px` (200 DIP ~ 창 폭 절반), `px_to_dip`, `SideRects`, `SIDE_DIVIDER_DIP` = 5 |
| `crates/winder-ui/src/win/preview_host.rs` | 처리기 자리 (LC-39 화면 쪽 · LC-40 실행): 창당 미리보기 스레드, 자리별 부모 · 사각형, 세대, `Resize` 만, 취소 · 버림 · 버린 자리 창 비동기 숨김, `accept` (세대 대조) |
| `crates/winder-ui/src/win/side_panel.rs` | 패널 · 경계 창 프로시저 (경계 안에서 `preview_ui` 로 넘김), 썸네일 DIB (`Dib`), 큰 아이콘 (`BigIcons`), 미리보기 창 그리기 · 영역 나누기 |
| `crates/winder-ui/src/win/details.rs` | 세부 정보 창 그리기 (`DetailsView`, 여러 항목 = "{0}개 항목 선택", 읽는 중 문구, 세로 스크롤 범위) |
| `crates/winder-ui/src/win/app/preview_ui.rs` | C12 연결 함수 몸통 전부 + 패널 · 경계 메시지, 큰 선택 이어 읽기, [그룹] 비활성 |
| `crates/winder-ui/src/win/explorer.rs` (U1 ~ U3 소유, 최소 변경) | `SelectionReader` (선택 배열을 보관하고 기한까지 PIDL 복사), `read_selection`. `selected_items` 는 이것으로 다시 씀 (동작 같음) |
| `crates/winder-ui/src/win/toolbar.rs` (U1 ~ U3 소유, 최소 변경) | `Toolbar::set_group_enabled` 1개 |
| `crates/winder-ui/tests/thumbs.rs` (신규) | 9개: 상한 값, 5장, 최근 사용 유지, 16 MB, 장변 · 빈 그림 거절, 키에 DPI · 크기, 같은 키 교체, 빠른 변경 상한 · 비우기, `fit_within` |
| `crates/winder-ui/tests/layout.rs` | +6개 (`side_panel` 모듈): 폭 범위, px → DIP, pane 1개 영역 합, pane 여러 개, 최소 · 아주 작은 창, pane 없음 |

`win/app.rs` · `win/mod.rs` · `ids.rs` · `lib.rs` 는 고치지 않음.

### B2. 미리보기 흐름 (화면 계층)

```text
SchedulePreview -> (app.rs) 150 ms -> PreviewSettled -> LoadPreview
  -> preview_ui::load -> preview_host::load: generation += 1, target = (slot, item, gen)
     place 값 있음 -> (첫 필요 시 PreviewThread::start) -> Load { slot, item, parent, rect, gen }
     place 값 없음 -> 대상만 기억, 다음 place 에서 Load
preview thread -> sink -> Sender.send(UiEvent::Preview) -> preview_ui::on_report
  Unloaded -> column_measure PreviewUnloaded (지금 대상 아님, dispatch 없음)
  accept(gen, slot, item) 실패 -> 버림 (Debug)
  Shown -> column_measure PreviewShown; NoHandler -> Info; Failed -> Warn (확장자 · 요약 · ms)
  -> dispatch PreviewReported
PreviewTimer (app.rs) -> core preview_watch
  CancelPreviewCall -> preview_host::cancel_call -> shell cancel_call(thread_id)
  AbandonPreviewThread -> preview_host::abandon: gen += 1, target = None,
     thread.abandon(), ShowWindowAsync(slot_window, SW_HIDE), 다음 load 때 새 스레드
UnloadPreview -> preview_host::unload: 지금 대상의 자리면 Unload (보낸 Load 가 있을 때만)
```

| 경우 | 동작 |
| --- | --- |
| `place` 같은 값 | 아무것도 안 함 (그릴 때마다 불러도 됨) |
| `place` 사각형만 바뀜 (로딩 · 표시 중) | `Resize(rect)` 만 (자리 창은 미리보기 스레드가 옮김) |
| `place` 부모가 바뀜 (로딩 · 표시 중) | 새 세대로 `Load` 다시 (같은 항목) |
| 빈 사각형 | 그대로 `Load` · `Resize` (자리 창 크기 0 = 안 보임). 다시 보이면 `Resize` |
| 스레드 시작 · 명령 보내기 실패 | 그 세대의 `Failed` 를 우편함으로 (5 s 를 기다리지 않음), 끝난 스레드는 버리고 다음에 새로 |
| 창 닫기 | 자리 창이 남은 버린 스레드 · 지금 스레드에 `cancel_call`, 지금 스레드 Drop (`Quit`), 기다리지 않음 |

### B3. 오른쪽 패널 (BR-C-38 ~ 41)

- 배치: `reserve_side` (배치 계산마다) 가 pane 영역 오른쪽에서 [경계 5 DIP | 패널] 을 떼고, `layout` 이 창을 처음 켤 때 만들고 옮기거나 숨김. pane 이 여러 개면 가로 좌표를 비례로 줄임 (U5 분할에서도 패널 1개)
- 폭: 200 DIP ~ 창 폭 절반 (창 폭 절반 < 200 DIP 이면 절반). 경계 끌기 = 경계 창만 따라 움직이고 놓을 때 `SideWidth(DIP)` 1회, 붙잡기를 잃으면 원래 배치
- 미리보기 창: 위 = 처리기 자리 (`preview_host::place(SidePanel, 패널, 자리)`), 아래 = 정보 4줄 (이름 · 유형 · 크기 · 수정한 날짜, 이름표 = 기존 `Sort*` 문자열). 처리기 표시 전 · 없음 · 끔 = 썸네일 (있으면) → 큰 아이콘 (96 DIP, 칼럼뷰 열 항목 아이콘 인덱스 또는 폴더 · 문서 재고 아이콘). 실패 · 시간 초과 = 그 위에 "미리 볼 수 없습니다"
- 대상 (BR-C-39): 칼럼뷰 pane = 마지막 열 선택 1개의 파일 · zip, 기본 보기 = 마지막으로 보낸 선택이 1개일 때 그 항목, 그 밖 = "미리 볼 파일을 선택하세요" (core `preview_goal` 과 같은 규칙)
- 세부 정보 창: `details::paint` (이름 칸 40%), 세로 스크롤 막대 · 휠 3줄. 미리보기 창 · 꺼짐 = 스크롤 범위 0 (막대 숨김)
- 다시 그리기: 화면 반영마다 그릴 내용 (`SideView`) 을 비교해 바뀐 때만 (썸네일 픽셀 비교 없음 = 크기만)
- 색 = 팔레트만 (바탕 `background`, 글자 `text` · `secondary_text`, 경계 `separator`), 고대비 팔레트 그대로 적용
- 명령 모음 [그룹]: 활성 pane 이 칼럼뷰면 비활성 (BR-C-16), 바뀔 때만 `EnableWindow`

### B4. 큰 선택 처리 (`on_default_selection`, NFR-03)

- 선택 바뀜 → `ExplorerHost::read_selection` (선택 수 + 선택 배열) → 16 ms (`SELECTION_SLICE`) 까지 PIDL 복사
- 다 읽음 (보통의 선택) = 그 자리에서 `DefaultViewSelection(pane, 전체)` 1번
- 남음 (Ctrl+A 수천 개) = 주 창 타이머 `TIMER_SELECTION_READ` (0x5A10, 타이머 함수라 `win/app.rs` `on_timer` 를 거치지 않음, 패닉 경계 안) 로 1 ms 간격 이어 읽기 → 끝나면 1번 보냄. 그사이 선택이 또 바뀌면 처음부터
- 일부 목록 (처음 N개) 은 보내지 않음: core 가 세부 정보 개수 · 합계 크기와 칼럼뷰 전환 열 0 선택에 전체 목록을 쓰고, `DefaultViewSelection` 에 개수 칸이 없음
- 남는 비용: core `details_goal` 이 세부 정보 창이 켜진 동안 명령마다 선택 목록을 복제함 (1만 개 = 명령당 수 ms 예상, C25 측정 대상)

### B5. 설계 변경 · 판단

| 항목 | 계획 · 설계 | 구현 | 이유 |
| --- | --- | --- | --- |
| 오른쪽 패널 썸네일 | Direct2D 비트맵 (UC 장치), 없으면 GDI | GDI DIB (`CreateDIBSection` + `GdiAlphaBlend`) 만 | UC 장치는 칼럼뷰 창 전용 · 이 브랜치에 없음, 그림 1장이라 GDI 로 충분 (장치 손실 처리 불필요) |
| 썸네일 캐시 키 크기 | (`ItemId`, 크기, DPI) | 크기 = 받은 그림의 장변 | 요청 픽셀은 core 안 계산 (자리 폭 x DPI), 같은 요청 = 같은 그림이라 결과가 같음 |
| 큰 선택 | UP 결정 | 나눠 읽기 + 타이머 1개 (`TIMER_SELECTION_READ`, C20 에서 `ids.rs` 로 옮김 · 고유 시험) | 1절 · 4절 |
| 부모 없는 로딩 | `place` 전 = 미룸 | 같음. 빈 사각형은 미루지 않고 크기 0 으로 로딩 | 스크롤로 가린 미리보기 열에서도 처리기를 미리 준비, 가짜 시간 초과 방지 |
| 패널 창 파괴 | 정리에서 해제 | 정리에서 파괴하지 않음 (주 창과 함께) | 패널 안 자리 창 = 미리보기 스레드 소유, 먼저 파괴하면 UI 스레드가 그 스레드를 기다릴 수 있음 |
| `explorer.rs` · `toolbar.rs` | UP 소유 목록에 있음 (계획 표) | 최소 변경 (선택 읽개 · [그룹] 활성 함수) | 조정자 지시 |

### B6. 다른 트랙에 넘기는 것

- UC: `preview_host::place(ColumnPreview(p), 칼럼뷰 창, 사각형)` 을 미리보기 열 배치 · 가로 스크롤마다 (같은 값이면 비용 없음), 안 보이면 빈 사각형. 칼럼뷰 창은 `WS_CLIPCHILDREN` (자리 창 위에 그리지 않게). `place` 를 한 번도 안 부르면 로딩이 미뤄져 5 s 뒤 시간 감시가 `Failed` · 버린 수 +1. 칼럼뷰 썸네일은 `thumbs::ThumbCache<ID2D1Bitmap>` 를 같은 키 규칙 (항목 · 그림 장변 · DPI) 으로 쓸 수 있음
- D: 측정 지점 `PreviewShown` = 지금 세대 `Shown` 결과 수신 (`dispatch` 앞), `PreviewUnloaded` = `Unloaded` 결과 수신마다 (세대 대조 없음). 시작 시각은 `column_measure::effect` 의 `LoadPreview` · `UnloadPreview`. 기본 보기 큰 선택은 `DefaultViewSelection` 이 16 ms 조각 뒤에 올 수 있음. 오류 주입 `Hang` = `cancel_call` 이 풀어 줌 (5 s 취소 → 6 s 버림 경로)
- C25: 실제 표시 (txt · pdf · png), 창 닫기 중 막힘 없음 (특히 `Hang` 주입 · 버린 스레드가 있을 때), 큰 선택 UI 지연, 경계 끌기 · 고대비

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-09 | 트랙 UC (C13 ~ C15) · UP (C16 · C17) 요약 작성 (파일 2개) | 계획 Step C13 ~ C17, 위임 승인 2026-12-08T15:17:44Z |
| 2026-12-10 | 두 요약을 합치고 C20 반영 (연결 위치 · 시험 패널 삭제 · 항목별 아이콘 · 남은 항목) | 계획 Step C20 · C22 |
