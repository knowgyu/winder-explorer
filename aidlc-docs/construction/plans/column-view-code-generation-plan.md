# Code Generation 계획 - U4 column-view

- **이 계획이 U4 Code Generation 의 유일한 기준 (single source of truth)**. 계획에 없는 코드는 만들지 않고, 순서대로 (병렬 표시가 있는 트랙은 동시에) 실행하며 Step 마다 체크박스를 즉시 갱신. 진행 중 계획에 없는 구조 변경이 필요해지면 멈추고 계획 수정 승인 요청
- Workspace 루트: `c:\Users\knowgyu\Desktop\AI Essential 3rd\실습코드 1207\self-pjt`. U1 ~ U3 코드가 있는 상태에서 진행 (brownfield): 기존 파일은 그 자리에서 수정, `*_new` · `*_v2` 같은 사본 파일을 만들지 않음. 각 Step 에 "수정" 과 "신규" 를 구분해 적음
- 애플리케이션 코드 = workspace 루트 (`crates/`, `tools/`, `README.md`). 문서 = `aidlc-docs/construction/column-view/` (markdown 만)
- 저장소: GitHub private `knowgyu/winder`. push 는 사용자가 요청할 때만 (병렬 트랙의 브랜치 커밋은 7절 결정 1)
- 빌드 유지 규칙: 각 Step 끝에 `cargo build --workspace` 통과. 각 Phase · 트랙 끝에 `tools/check.ps1` 통과
- 잠긴 PC 규칙 (7절 결정 3): 사용자가 자리에 없는 동안 PC 가 잠겨 GUI 측정 · 클립보드 (`OpenClipboard` 접근 거부, U3 재측정) · 화면 확인이 믿을 수 없음 → 자동 빌드 · 시험 · 검사는 C24 에서 바로, GUI · 측정 · 검증 메뉴 실행은 모두 C25 한 Step 으로 묶어 사용자 복귀 뒤 실행
- 표시: ⚠ = 시스템을 바꾸거나 사용자 주의가 필요한 Step (되돌리는 방법을 함께 적음), ∥ = 다른 트랙과 동시 실행

## 1. Unit 맥락

| 항목 | 내용 |
| --- | --- |
| 담당 스토리 (전체) | US-13 (칼럼뷰 마우스 탐색), US-14 (키보드), US-15 (미리보기 열), US-16 (파일 조작 · 셸 기능), US-28 (미리보기 창), US-29 (세부 정보 창) |
| 담당 스토리 (일부) | US-33 (NFR-05 측정 · 회귀 AC-33-2 · AC-33-4). AC-16-3 의 다른 pane 대상은 U5 |
| 설계 입력 | Functional Design `column-view/functional-design/` (BR-C-01 ~ 59, 흐름 1 ~ 11, 속성 P-01 ~ P-09, domain-entities 6절 NFR Design 추가분), NFR Requirements `column-view/nfr-requirements/` (NFR Q1 ~ Q6), NFR Design `column-view/nfr-design/` (패턴 26개, LC-34 ~ 46) |
| 선행 unit | U1 (`reduce` · `Command` · `Effect`, LC-01 ~ 04 작업 큐 · 풀 · 교체 · 우편함, `guard` · `guard_callback`, `win/render.rs` (LC-09), `win/icons.rs` · `lru.rs` (LC-10), `rows.rs` (가상화 행), `win/column.rs` (시험 패널)), U2 (`PaneModel` · 기록 · 도착 효과, `sort` 기준 `ViewState`, `filter_items`, `keymap` · `keys`, `strings`, `win/watcher.rs` (LC-19), `--measure-folder` (LC-20) · `measure/folder.rs` · `win/app/folder_measure.rs`), U3 (`SelectionSnapshot` · `Surface::Column` · `FolderCaps`, `check_name`, `KeyContext::Column` · `NameEdit`, `win/app/shell_ui.rs` (Winder 화면 편집 상자 · 메뉴 · 끌기 · 놓기 · 실행 취소 `ShellCommand`), LC-28 놓기 = Winder 조작 (D-2), `clipboard.rs` `create_data_object`) |
| 넘겨받은 항목 | U1 verification-report 7절 (첫 Direct2D 그리기 → LC-37), U1 M-10 · M-12 (칼럼뷰 IME · 배율, C25 재실행), U2 `ViewMode::Column` · C-05 `sort_items`, U3 core-summary 6절 #6 (칼럼뷰 폴더별 `FolderCaps`), U3 `IDC_NAME_EDIT` 401 예약, U3 verification-report **K-18** (`create_data_object` 다른 폴더 항목 = 빈 객체, C7), U1 `ColumnTestPanel` 삭제 (BR-C-58) |
| 이후 unit 에 주는 인터페이스 | `ColumnModel` 직렬화 가능 값 (U6 세션), `PreviewSlot` · 오른쪽 패널 창 단위 (U5 활성 pane 전환), `DropSite::ColumnFolder` resolver (U5 pane 간 끌기) |
| 소유 데이터 | 없음 (새 파일 · 레지스트리 쓰기 없음). 측정 시험 파일만 `%TEMP%\winder-measure\` (끝나면 삭제) |
| crate 경계 | U1 그대로: `winder-core` (순수, unsafe 금지) → `winder-shell` (Win32 · COM) → `winder-ui` (창) → `winder-app` (진입점, unsafe 금지) |
| 의존성 | 새 crate 없음. `windows` feature 추가: `Win32_Graphics_Direct3D` · `Win32_Graphics_Direct3D11` · `Win32_Graphics_Dxgi` (`winder-ui`, tech-stack-decisions 2절). 새 crate 가 필요해지면 crate 없는 대안 + 아침 확인 목록 |
| 시험 파일 규칙 | 예시 = `crates/<crate>/tests/<주제>.rs`, 속성 = `crates/<crate>/tests/<주제>_prop.rs`, 생성기 = `crates/winder-core/tests/common/mod.rs` |
| 자동화 친화 | 새 창 = 고정 창 클래스 `Winder.<Component>` · 컨트롤 ID `IDC_<COMPONENT>_<ROLE>` (`ids.rs`) |

## 2. 실행 순서 · 병렬 트랙

| 순서 | Phase · 트랙 | Step | 동시 실행 | 파일 소유 (트랙 밖 파일은 건드리지 않음) |
| --- | --- | --- | --- | --- |
| 1 | A0 core 공개 API 골격 | C1 ~ C2 | 단독 (이후 모든 트랙의 기준) | core 전체 + 컴파일 맞춤용 호출부 (shell · ui · app), shell 새 모듈 빈 구현 |
| 2 | A core 로직 · 시험 | C3 ~ C6 | ∥ B, T | `crates/winder-core/**` |
| 2 | B shell 연동 · 시험 | C7 ~ C10 | ∥ A, T | `crates/winder-shell/**` (단 `log.rs` 제외) |
| 2 | T 도구 | C11 | ∥ A, B | `tools/check.ps1`, `tools/measure-folder.ps1` |
| 3 | 병합 1 + C0 화면 연결 골격 | C12 | 단독 | `win/app.rs` (연결 줄만), `ids.rs`, `win/mod.rs`, `lib.rs`, `winder-ui/Cargo.toml`, 신규 하위 모듈 빈 함수 (`win/app/column_ui.rs` · `preview_ui.rs` · `column_measure.rs`, `win/preview_host.rs` 공개 시그니처) |
| 4 | UC 화면: 칼럼뷰 컨트롤 · Winder 화면 연결 | C13 ~ C15 | ∥ UP, D | `win/column.rs` + 신규 `win/column/*.rs`, `column_layout.rs`, `win/render.rs`, `win/watcher.rs`, `win/status.rs`, `keys.rs`, `win/app/column_ui.rs`, `win/app/shell_ui.rs`, `tests/column_layout*.rs` · `keys.rs` |
| 4 | UP 화면: 미리보기 · 오른쪽 패널 | C16 ~ C17 | ∥ UC, D | 신규 `win/side_panel.rs` · `win/details.rs` · `thumbs.rs`, `win/preview_host.rs` (몸통), `win/toolbar.rs`, `win/explorer.rs`, `layout.rs`, `win/app/preview_ui.rs`, `tests/thumbs.rs` · `layout.rs` |
| 4 | D 측정 · 검증 메뉴 | C18 ~ C19 | ∥ UC, UP | `crates/winder-app/**`, `win/app/column_measure.rs`, `win/app/folder_measure.rs`, `win/probe.rs` |
| 5 | E 병합 2 · 검사 · 문서 · 자동 검증 · 복귀 뒤 실행 | C20 ~ C25 | 단독 | 전체 (병합 충돌 해소), README, 요약 · 검증 보고서 |

- `win/app.rs` 충돌 방지: C12 가 새 기능의 연결 줄 (필드 · 생성 · 메시지 갈래 · 효과 갈래 · 타이머 · 키 · 보기 전환 · 정리) 을 모두 넣고 각 갈래는 하위 모듈 함수 1개만 부름. 트랙 UC · UP · D 는 `win/app.rs` 를 수정하지 않고 자기 하위 모듈 (`win/app/column_ui.rs` · `preview_ui.rs` · `column_measure.rs`) 만 채움. 연결 줄이 더 필요해지면 그 트랙은 멈추지 않고 하위 모듈에 임시 우회 없이 "연결 줄 추가 필요" 를 트랙 요약에 적고 C20 에서 반영
- `ids.rs` · `win/mod.rs` (창 클래스 등록) · `lib.rs` (모듈 등록) 도 C12 에서 세 트랙 몫을 미리 추가
- 트랙 사이 계약 (C1 · C2 · C12 에서 고정): core 타입 · `Command` · `Effect` · `TaskKey` 변형, shell 공개 함수 시그니처 (C2 에서 빈 구현), UC ↔ UP 사이 = `win/preview_host.rs` 공개 함수 (`place(slot, rect)` · `load` · `unload`, C12 에서 시그니처 고정), `--measure-folder` 칼럼뷰 CSV 열 (C11 · C18 공통, 4절 C18)

## 3. Phase A0 - core 공개 API 골격 (단독)

- [x] **Step C1: 열 · 미리보기 · 정렬 타입 · 순수 함수 시그니처** - 대상: US-13 ~ US-16 · US-28 · US-29, AC-13-2 · AC-14-3 · AC-15-1, BR-C-01 ~ 06 · 12 · 21 · 24 · 30 · 33 · 40 · 48 · 50, domain-entities 1 ~ 4 · 6절
  - 신규 `crates/winder-core/src/column.rs`: `ColumnModel` (`root` · `columns` · `active` · `next_id` · 너비), `Column` (`id: ColumnId` · `stale`), `ColumnId`, `ColumnLoad`, `ColumnSelection`, `SelectMode`, `ColumnMove`, `ColumnRef`, `ColumnNav` · `plan_navigation`, `TypeAhead` · `type_ahead`, `PreviewTarget` · `preview_target`, `rename_prefix`, `column_watch_set`, `RescanState` · `next_rescan_at` (몸통 = `todo` 없는 최소 구현 또는 기본값, C3 에서 채움)
  - 신규 `crates/winder-core/src/preview.rs`: `SidePanel`, `PreviewSlot` · `preview_slot`, `PreviewInfo`, `PreviewOutcome`, `PreviewPhase`, `PreviewWatch` · `WatchStep` · `preview_watch`, `DetailsResult` · `DetailsTarget`
  - 신규 `crates/winder-core/src/sort.rs`: `sort_items`, `logical_cmp` (C-05)
  - 수정 `view.rs` (`ViewMode::Column`), `task.rs` (`Item` 에 `size` · `modified` · `type_text` · `kind: ItemKind`, `ItemKind`), `lib.rs` (모듈 등록)
- [x] **Step C2: 명령 · 효과 · 작업 · 키 · 문자열 골격 + 호출부 컴파일 맞춤** - 대상: US-13 ~ US-16 · US-28 · US-29, BR-C-16 · 55 · 59, domain-entities 5 · 6절
  - 수정 `state.rs`: `PaneModel.column: Option<ColumnModel>` (U1 debug `ColumnTestState` 대체), `WindowState.side_panel` · `side_width` · `preview_disabled` · `graphics`, 새 `Command` (`ColumnSelect` · `ColumnClear` · `ColumnMove` · `ColumnOpen` · `ColumnTypeAhead` · `ColumnSelectAll` · `ColumnResize` · `ColumnChanged` · `ToggleSidePanel` · `SideWidth` · `PreviewSettled` · `PreviewReported` · `PreviewTimer` · `PreviewDisabled` · `DefaultViewSelection` · `GraphicsReady`), 새 `Effect` (`WatchFolders` · `SchedulePreview` · `LoadPreview` · `UnloadPreview` · `CancelPreviewCall` · `AbandonPreviewThread` · `PrepareGraphics` · `ShowDefaultView`), `reduce` 갈래 = 빈 처리 (C3)
  - 수정 `task.rs`: `TaskKey::Column(PaneId, ColumnId)` (U1 `usize` 대체), `TaskKey::Graphics` · `PreviewInfo(PaneId)` · `Details` · `Open(u64)`, `TaskKind` (`EnumerateColumn` · `PrepareGraphics` · `LoadPreviewInfo` · `LoadDetails` · `OpenItems`), `TaskOutcome` (열 묶음 + `FolderCaps`, 미리보기 정보, 세부 정보)
  - 수정 `keymap.rs` (`KeyAction::ViewColumn` · `TogglePreviewPane` · `ToggleDetailsPane`, 표 항목은 C3), `strings/mod.rs` · `strings/ko.rs` (domain-entities 5절 `StrKey`)
  - 호출부 최소 수정 (동작 변경 없이 컴파일만): shell 신규 모듈 빈 구현 (`column_enum.rs` (머리 `check:worker-module`), `preview.rs` (머리 `check:preview-module`), `preview_info.rs` · `details.rs` (머리 `check:worker-module`), 몸통 = `Unsupported` 오류), `shell_tasks.rs` · `task/*.rs` (새 `TaskKey` · `TaskKind` 갈래), ui `win/column.rs` · `win/app.rs` (`ColumnTestState` 참조를 `column` 으로, 새 효과 = 빈 갈래), app `verify/*.rs`
  - 끝에 `cargo build --workspace` · `cargo test --workspace` · `tools/check.ps1` 통과 → 트랙 A · B · T 분기 기준점

## 4. 병렬 1 - Phase A (core) ∥ Phase B (shell) ∥ Phase T (도구)

### Phase A - core 로직 · 시험 (`crates/winder-core/**`)

- [x] **Step C3: 열 상태 기계 · 바깥 이동 · 미리보기 · 키 표** ∥ - 대상: US-13 ~ US-16 · US-28 · US-29, AC-13-1 · AC-13-2 · AC-14-1 ~ 4 · AC-15-1 · AC-15-3 · AC-16-1 · AC-16-4 · AC-28-1 · AC-29-1, BR-C-01 ~ 24 · 28 ~ 30 · 33 ~ 43 · 45 · 46 · 48 ~ 54 · 59, 흐름 1 ~ 10, LC-34 · LC-40 (판정)
  - 채움 `column.rs` (C1 함수 전부), `preview.rs` (`preview_slot` · `preview_target` · `preview_watch` 5 s · 1 s · 버린 수 > 2), `sort.rs` (폴더 먼저 · 4종 기준 · 이름 → `ItemId` 순, 숫자 인식 비교)
  - 수정 `state.rs`: 흐름 1 ~ 11 core 쪽 (보기 전환, 선택 · 오른쪽 열 교체 · `ColumnId` 발급 · 우선순위 (대상 High, 상위 · 감시 · 미리보기 정보 · 세부 정보 Low), 열 묶음 합치기 · 세대 폐기 · `select_after`, 활성 열 = 도착 (U2 도착 효과 재사용 · 기록 · `ReplaceCurrent`), 바깥 이동 (`NavigateRequested` · 기록 · 위로 · 주소 해석 결과 = 칼럼뷰면 `plan_navigation`), 너비, 감시 변경 · 다시 열거 간격, 이름 변경 · 사라짐, 검색 동안 기본 보기 (BR-C-52), 필터 = 활성 열 (BR-C-53), 중지 (BR-C-54), 미리보기 머묾 · 결과 · 시간 감시 · 끔, 오른쪽 패널, 장치 준비 결과, `SelectionSnapshot` 의 칼럼뷰 폴더 능력 = 활성 열 `caps`)
  - 수정 `keymap.rs` (Ctrl+Shift+9 · Alt+P · Alt+Shift+P 전역), `watch.rs` (`ChangeEvent::ContentsChanged`)
- [x] **Step C4: core 예시 기반 시험** ∥ - 대상: AC-13-1 · AC-13-2 · AC-14-1 ~ 4 · AC-15-1 · AC-15-2 · AC-16-4 · AC-28-1 · AC-29-1, BR-C-05 · 12 · 13 · 21 · 33 · 36 · 40 · 48 · 52 ~ 54 · 59
  - 신규 `tests/column.rs` (선택 4종 결과, `plan_navigation` 3갈래 · 위로 · 첫 열 ←, 열 닫힘 = 작업 취소, 세대 폐기, 다시 열거 간격, 이름 변경 · 사라짐, zip 열기), `tests/preview.rs` (`preview_slot` 패널 3 × 활성 pane 보기 × 선택 종류 전수, `preview_watch` 시간표, `preview_target`), `tests/sort.rs` (탐색기 순서 사례: 숫자 · 한글 · 대소문자 · 폴더 먼저, `StrCmpLogicalW` 와 다른 사례 기록)
  - 수정 `tests/state.rs` (보기 전환, 도착 · 기록, 검색 동안 기본 보기, 필터, 중지, 오른쪽 패널, 장치 준비), `tests/keymap.rs` (새 키 · 맥락별 중복 없음), `tests/strings.rs` (새 키 전수), `tests/task.rs` (`ColumnId` key · 새 작업 종류), `tests/view.rs` (`Column`), `tests/watch.rs` (`ContentsChanged`)
- [x] **Step C5: core 속성 기반 시험 (PBT-02 · 03 · 07 · 08)** ∥ - 대상: P-01 ~ P-08, AC-13-2 · AC-14-3
  - 수정 `tests/common/mod.rs` (생성기: 폴더 나무 (깊이 · 폭 · zip · 숫자 섞인 한글 · 영문 이름, `ItemId` 구간), 칼럼뷰 명령 순서 (선택 모드 · 이동 키 · 열기 · 입력 검색 · 열거 결과 (늦은 세대 포함) · 바깥 이동 · 위로 · 감시 변경 · 이름 변경), 정렬 기준 · 방향 × 항목 목록, 너비 조절 순서)
  - 신규 `tests/column_prop.rs` (P-01 · P-02 · P-03 · P-04 · P-05 · P-07 · P-08), `tests/sort_prop.rs` (P-06)
- [x] **Step C6: core 요약** ∥ - 대상: US-13 ~ US-16 · US-28 · US-29 (문서) → `aidlc-docs/construction/column-view/code/core-summary.md` (모듈 · 공개 API · BR 반영 · 시험 목록 · 설계와 달라진 점 · 미결)

### Phase B - shell 연동 · 시험 (`crates/winder-shell/**`, `log.rs` 제외)

- [x] **Step C7: 열 열거 · 기본 동사 · K-18 수정** ∥ - 대상: US-13 · US-14 · US-16, AC-13-1 · AC-13-6 · AC-14-4 · AC-16-1 · AC-16-3, BR-C-19 ~ 21 · 29 · 42, LC-35, K-18
  - 채움 신규 `column_enum.rs`: 열 폴더 열거 (U1 `shell_tasks::enumerate` 재사용) + 묶음마다 크기 · 수정 날짜 · 유형 (확장자 캐시 1024, `SHGetFileInfoW` `SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES`) · `ItemKind` (zip = BR-N-37 판정 재사용) · 아이콘 인덱스 → core `sort_items` 로 정렬한 조각, 첫 묶음 즉시, 마지막에 `FolderCaps` (U3 `Describe` 와 같은 조회), 묶음마다 취소 확인, 오류 경계. 기본 동사 실행 `open_items` (`ShellExecuteExW` `SEE_MASK_INVOKEIDLIST`, 부모 = 주 창)
  - 수정 `clipboard.rs` (**K-18**, 7절 결정 2): `create_data_object` 를 셸 항목 배열 (`SHCreateShellItemArrayFromIDLists`) → `BindToHandler(BHID_DataObject)` 로 만들어 다른 폴더 항목도 형식 있는 객체 생성 (같은 폴더 · 다른 폴더 공통 경로), 실패 시 기존 같은 폴더 경로 대체. 형식 확인은 `S_OK` 와 비교 (`S_FALSE` = 없음)
  - 수정 `shell_tasks.rs` · `task/mod.rs` · `task/pool.rs` (새 작업 종류 실행, `Graphics` 작업은 ui 가 넘긴 준비 함수 실행 (shell 은 그래픽 API 를 부르지 않음), 우선순위 전달), `lib.rs`
- [x] **Step C8: 미리보기 호스트 · 정보 · 썸네일 · 세부 정보 · 감시 등록** ∥ - 대상: US-15 · US-28 · US-29 · US-16, AC-15-1 ~ 4 · AC-28-1 · AC-28-2 · AC-29-1 · AC-16-4, BR-C-34 ~ 37 · 41 · 48, LC-39 · LC-41 · LC-43 · LC-46, NFR-07 · NFR-08
  - 채움 신규 `preview.rs` (머리 `check:preview-module`): 창당 미리보기 STA 스레드 (메시지 루프, `CoEnableCallCancellation`), 명령 우편함 (`PreviewCommand::Load` · `Resize` · `Unload` · `Quit` + `PostThreadMessage`), 자리 창 생성 (그 스레드 소유, ui 가 넘긴 부모 · 사각형), 처리기 조회 (`AssocQueryStringW` `ASSOCSTR_SHELLEXTENSION`) → `CoCreateInstance(CLSCTX_LOCAL_SERVER)` 만 → 초기화 (스트림 → 항목 → 파일) → `SetWindow` · `SetRect` · `DoPreview` → 결과 콜백 (세대 포함), 버림 표시 (돌아오면 `Unload` · 해제 · 종료), `cancel_call(thread_id)` (`CoCancelCall`), 오류 경계, debug 주입 지점 `PreviewFault` (`Panic` · `ComError` · `Hang` = 취소 가능한 대기)
  - 채움 신규 `preview_info.rs` (이름 · 크기 · 유형 · 수정 날짜 사용자 지역 형식 + 썸네일 `IShellItemImageFactory::GetImage(SIIGBF_THUMBNAILONLY)` 장변 ≤ 1024 px → `HBITMAP`), `details.rs` (`GetPropertyStore` → `PKEY_PropList_PreviewDetails` → `PSFormatForDisplay`, 여러 항목 = 개수 · 파일 합계 크기)
  - 수정 `task/watch.rs` 또는 `sync.rs` (열 폴더별 셸 변경 알림 등록 · 해제 함수: 하위 제외, 항목 이벤트 + `SHCNE_UPDATEDIR`, 수신 창 · 메시지 번호는 ui 가 넘김), `probe.rs` (`PreviewFault` 켜기 · 끄기, debug), `lib.rs`
- [x] **Step C9: shell 시험** ∥ - 대상: AC-13-1 · AC-15-1 · AC-15-2 · AC-15-4 · AC-16-1 · AC-29-1, BR-C-19 · 21 · 36 · 41, NFR-08, K-18
  - 신규 `tests/column_enum.rs` (`%TEMP%\winder-test\` 안: 폴더 · 파일 · zip 혼합 → 종류 · 정렬 · 묶음 · `FolderCaps`, 취소 확인, 유형 캐시 상한), `tests/preview.rs` (처리기 조회 (`.txt`), 생성 플래그가 `CLSCTX_LOCAL_SERVER` 뿐인지 (생성 함수 단위), 명령 우편함 · 세대 폐기, `PreviewFault::Panic` · `ComError` → `Failed`, `Hang` → `cancel_call` 로 풀림. 실제 처리기 표시는 창이 필요해 `#[ignore]` (C25)), `tests/details.rs` (시험 파일 속성 목록 · 여러 항목 합계)
  - 수정 `tests/clipboard.rs` (**K-18**: 다른 폴더 항목 2개 → `QueryGetData` = `S_OK` (셸 항목 목록 · 파일 경로 형식), 기존 `has_format` · `has_file_formats` 를 `S_OK` 비교로, 여러 스레드 동시 생성 20회 모두 형식 있음. 시스템 클립보드는 쓰지 않음), `tests/shell_tasks.rs` (새 작업 종류)
- [x] **Step C10: shell 요약** ∥ - 대상: US-13 ~ US-16 · US-28 · US-29 (문서) → `aidlc-docs/construction/column-view/code/shell-summary.md`

### Phase T - 도구 (`tools/**`)

- [x] **Step C11: 소스 검사 · 측정 스크립트** ∥ - 대상: US-13 · US-15 · US-33, AC-13-6 · AC-15-3 · AC-28-2 · AC-33-2 · AC-33-4, NFR-02 ~ 05 · 08, NFR Design Q6-A, LC-45 (스크립트)
  - 수정 `tools/check.ps1`: (1) 파일 머리 `check:preview-module` 모듈에서만 `IPreviewHandler` · `IInitializeWithStream` · `IInitializeWithItem` · `IInitializeWithFile`, 그 모듈 `CoCreateInstance` 줄 = `CLSCTX_LOCAL_SERVER` 만 (`CLSCTX_INPROC` · `CLSCTX_ALL` · `CLSCTX_SERVER` 0건), 다른 모듈의 처리기 이름 0건 (2) `check:graphics-module` 모듈에서만 `D3D11CreateDevice` · Direct2D `CreateDevice` · `CreateHwndRenderTarget` (3) U1 ~ U3 규칙 유지. `-SelfTest` 스위치 신설 (위반 예시 문자열이 규칙 (1) (2) 에 잡히는지 확인, 소스는 읽지 않음)
  - 수정 `tools/measure-folder.ps1`: 시험 폴더 생성 추가 (`cols-1000` = 하위 폴더 50 × 파일 1천 + 파일 950, 깊이 12 경로, 100 MB 텍스트, 100 MB PDF (최소 PDF 구조 + 큰 내용 흐름), PNG (바이트 직접 기록)), 시나리오 `column` · `column-large` · `column-deep` · `column-preview` · `column-watch` · `column-idle`, `column-watch` 동안 백그라운드 파일 생성기 (초당 20개 30초, 마지막 생성 UTC 기록), 미리보기 대리 프로세스 개인 작업 집합 (측정 중 시작된 `prevhost.exe`), 칼럼뷰 판정 (nfr-requirements 1절 합격 기준), `-CheckFixtures` (작은 시험 폴더만 만들고 지움, exe 실행 없음, 잠긴 PC 에서도 가능). 디스크 여유 약 400 MB 부족 = 종료 코드 2. CSV 열 = 4절 C18 표

## 5. 병합 1 + Phase C0 - 화면 연결 골격 (단독)

- [x] **Step C12: 트랙 A · B · T 병합, 화면 연결 골격** - 대상: US-13 ~ US-16 · US-28 · US-29, BR-C-16 ~ 18 · 38, frontend-components 2절
  - 병합 후 `cargo build` · `cargo test --workspace` · `tools/check.ps1` 통과
  - 신규 `crates/winder-ui/src/win/app/column_ui.rs` (UC 몫), `win/app/preview_ui.rs` (UP 몫), `win/app/column_measure.rs` (D 몫): 함수 시그니처 + 빈 몸통. 신규 `win/preview_host.rs` (UP 몫, UC 가 부르는 공개 함수 `place(slot, rect)` · `load` · `unload` · `on_timer` 시그니처 + 빈 몸통), `win/column/` 하위 모듈 파일 (`paint.rs` · `graphics.rs` (머리 `check:graphics-module`) · `input.rs`, 빈 몸통)
  - 수정 `win/app.rs` (연결 줄만, 파일 끝 절 `// ---------- U4 (계획 Step C12) ----------`): `Inner` 필드 (`column_ui` · `preview_ui` · `column_measure`), 생성 · 정리, 메시지 갈래 (열 감시 알림 · 미리보기 결과 · 장치 준비 결과), 명령 모음 [보기] · [표시] 명령 갈래, `pre_translate` 키 갈래 (칼럼뷰 컨트롤 키 우선), `execute` 새 효과 갈래, 타이머 (미리보기 머묾 · 시간 감시 · 다시 열거), 보기 전환 (`ShowDefaultView` · 칼럼뷰 창 표시), 배치 (오른쪽 패널 폭), `teardown`
  - 수정 `ids.rs` (칼럼뷰 창 · 미리보기 자리 창 · 오른쪽 패널 · 경계 · 타이머 ID, `IDC_NAME_EDIT` 401 사용), `win/mod.rs` (창 클래스 등록), `lib.rs` (`column_layout` · `thumbs` 모듈), `winder-ui/Cargo.toml` (Direct3D 11 · DXGI feature)
  - 끝에 빌드 · `check.ps1` 통과 → 트랙 UC · UP · D 분기 기준점

## 6. 병렬 2 - Phase UC ∥ Phase UP ∥ Phase D

### Phase UC - 화면: 칼럼뷰 컨트롤 · Winder 화면 연결

- [x] **Step C13: 칼럼뷰 컨트롤 · 그리기 · 그래픽 장치 · 입력** ∥ - 대상: US-13 · US-14 · US-15, AC-13-1 ~ 6 · AC-14-1 ~ 4 · AC-15-1 · AC-15-2, BR-C-02 · 04 · 22 ~ 32 · 55 ~ 58, LC-37 · LC-38, NFR-03 · NFR-15
  - 수정 `win/column.rs` (U1 시험 패널 → 칼럼뷰 본구현 창 `Winder.ColumnView`, 시험 패널 전용 코드 삭제 (BR-C-58), U3 편집 상자 · 메뉴 · 끌기 코드는 유지 · 열 단위로 일반화), 채움 `win/column/paint.rs` (보이는 열 · 행만, 열별 글자 배치 보관, 화살표 · 선택 강조 (활성 강조색 · 경로 흐린 회색) · 숨긴 항목 흐림 · 열 상태 문구 · 미리보기 열 (아이콘 · 썸네일 · 정보 4가지 · 요약), 맞춤 폭 상위 64개 측정), `win/column/graphics.rs` (LC-37: `Graphics` 작업 준비 함수 (작업 스레드: Direct3D 11 BGRA → WARP, 다중 스레드 Direct2D 팩터리 · 장치) → UI 스레드 장치 컨텍스트 + 플립 스왑 체인 (버퍼 2) · 시간 기록, 준비 전 GDI 배경, 장치 손실 다시 준비 3회 → 대체 `ID2D1HwndRenderTarget` (상한 150 ms, Info)), `win/column/input.rs` (방향키 · Home · End · Page · Shift 범위 · → · ← · Enter · 입력 검색 `WM_CHAR` · 클릭 · Ctrl · Shift 클릭 · 두 번 클릭 · 빈 공간 · 휠 · Shift+휠 · 경계 드래그 · Shift+드래그 · 두 번 클릭 맞춤)
  - 신규 `crates/winder-ui/src/column_layout.rs` (순수: 열 x 범위, `scroll_to_show`, 너비 범위)
  - 수정 `win/render.rs` (LC-09: 그리기 대상 추상화에 스왑 체인 경로 추가, 기존 `ID2D1HwndRenderTarget` = 대체 경로, 글자 배치 보관 열 단위), 채움 `win/app/column_ui.rs` (보기 전환 · 칼럼뷰 창 배치 · 효과 반영)
  - 결정 지점 (7절 결정 5): 작업 스레드 장치 준비가 불가 (실측 근거) 면 대체 경로를 기본으로 하고 계속 진행, 코드 요약 · 아침 확인 목록에 NFR-03 1회성 예외 필요 기록
- [x] **Step C14: Winder 화면 연결 · 감시 · 상태 표시줄** ∥ - 대상: US-16 · US-13, AC-16-1 ~ 4 · AC-13-1, BR-C-42 ~ 54, LC-36, LC-28 ~ 31 (재사용)
  - 수정 `win/app/shell_ui.rs` (칼럼뷰 = `SelectionSource` (활성 열 폴더 · 선택, `select_items` · `begin_rename_item` 행 보이게), 메뉴 (행 · 빈 공간 · 앱 처리 동사 · 메뉴 키 · Shift+F10), 끌기 (선택 안 된 행 선택 후), 놓기 resolver (폴더 행 `ColumnFolder` · 열 빈 공간 · 원본 제외 · `drop_allowed` · 1초 머묾 열기 · 놓기 = U3 LC-28 Winder 조작 경로), 실행 취소 `UndoNonView` 그대로)
  - 수정 `win/watcher.rs` (LC-36: 창당 등록 표 (폴더 → 참조 수, 상한 64, 보이지 않는 열 해제 · `stale`), 열 집합 차이 등록 · 해제, 폴더별 500 ms 묶음 → `ColumnChanged`, LC-19 위치 감시는 그대로), `win/status.rs` (칼럼뷰 = 활성 열 항목 · 선택 · 필터 수), `keys.rs` (칼럼뷰 컨트롤 키 우선 · `Column` · `NameEdit` 맥락, 새 전역 키)
  - 채움 `win/app/column_ui.rs` (감시 효과 · 검색 동안 기본 보기 표시 · 상태 표시줄)
- [x] **Step C15: UC 시험** ∥ - 대상: AC-13-3 · AC-13-4 · AC-14-1 · AC-14-2, BR-C-24 · 26 · 28 · 59, P-09
  - 신규 `crates/winder-ui/tests/column_layout.rs` (열 x 범위 · 자동 스크롤 사례 · 범위), `tests/column_layout_prop.rs` (P-09)
  - 수정 `tests/keys.rs` (칼럼뷰 키 · 새 전역 키 · 맥락), `tests/ids.rs` (새 ID · 창 클래스 고유), `tests/rows.rs` (열 단위 가상화 범위)

### Phase UP - 화면: 미리보기 · 오른쪽 패널

- [x] **Step C16: 미리보기 자리 · 시간 감시 · 썸네일 캐시 · 오른쪽 패널 · 메뉴** ∥ - 대상: US-15 · US-28 · US-29, AC-15-1 ~ 4 · AC-28-1 · AC-28-2 · AC-29-1, BR-C-34 ~ 41 · 16, LC-39 (ui 쪽) · LC-40 · LC-42 · LC-44, NFR-03 · NFR-08
  - 채움 `win/preview_host.rs` (shell `preview` 스레드 시작 (첫 필요 시) · 자리 창 배치 = `SWP_ASYNCWINDOWPOS` · `PostMessage` 만, 결과 → `PreviewReported`, 시간 감시 타이머 (core `preview_watch` 결과대로 `cancel_call` · 버림 · 새 스레드 · 끔))
  - 신규 `crates/winder-ui/src/thumbs.rs` (순수 LRU: 키 (`ItemId`, 크기, DPI), 5장 · 16 MB · 장변 1024 px, U1 `lru.rs` 재사용), `win/side_panel.rs` (창 오른쪽 패널, 경계 폭 200 DIP ~ 창 폭 절반, 미리보기 / 세부 정보 내용 영역, 고대비), `win/details.rs` (속성 표 그리기 · 세로 스크롤, 읽기 전용)
  - 수정 `win/toolbar.rs` ([보기] 9번째 "칼럼", [표시] "미리보기 창" · "세부 정보 창" 체크, 칼럼뷰 중 [그룹] 비활성), `layout.rs` (pane 영역 · 오른쪽 패널 배치), `win/explorer.rs` (기존 선택 변경 이벤트 → `DefaultViewSelection` 항목 목록 전달)
  - 채움 `win/app/preview_ui.rs` (머묾 타이머 150 ms, `preview_slot` 반영 · 자리 이동, 썸네일 `HBITMAP` → Direct2D 비트맵 (UC 장치 사용, 없으면 GDI 비트맵), 세부 정보 결과 반영)
- [x] **Step C17: UP 시험** ∥ - 대상: AC-15-3 · AC-28-1, BR-C-38 · 40, LC-42
  - 신규 `crates/winder-ui/tests/thumbs.rs` (장수 · 바이트 상한 · 장변 · 키에 DPI)
  - 수정 `tests/layout.rs` (오른쪽 패널 폭 범위 · pane 영역 합 · 최소 창)

### Phase D - 측정 · 검증 메뉴

- [x] **Step C18: 칼럼뷰 측정 시나리오 `--measure-folder column*`** ∥ - 대상: US-13 · US-15 · US-33, AC-13-6 · AC-15-3 · AC-28-2 · AC-33-2, NFR-02 ~ 05, LC-45
  - 수정 `crates/winder-app/src/launch.rs` (`--measure-scenario` 에 칼럼뷰 6개), `measure.rs` (분기), `measure/folder.rs` (`FolderRun` 확장: 칼럼뷰 전환 · 선택 명령 1 + ↓ 20 (150 ms) · ↓ 키 반복 30 ms × 50 · 1만 항목 열 · 끝까지 스크롤 · 깊은 경로 주소 이동 · 미리보기 선택 · 취소 · 변경 감시 · 1분 유휴, 입력 흉내 = 칼럼뷰 명령 직접 발행)
  - 채움 `win/app/column_measure.rs` (측정 지점: logical-components LC-45 표), 수정 `win/app/folder_measure.rs` (칼럼뷰 지점 연결만)
  - CSV 참고 열 (C11 과 공통 계약, U2 계약 열 유지): `switch_painted_ms, switch2_painted_ms, graphics_ready_ms, graphics_ui_ms, graphics_path, next_col_painted_ms, next_col_painted_max_ms, col_first_painted_ms, col_enum_done_ms, scroll_end_painted_ms, deep_target_painted_ms, deep_all_ready_ms, preview_shown_ms, preview_unload_ms, rescan_count, rescan_busy_ms, rescan_last_applied_utc, ui_max_ms, probe_max_ms, pws_mb` (`prevhost_pws_mb` · `watch_settled_ms` 는 스크립트)
- [x] **Step C19: 검증 메뉴 확장 (debug)** ∥ - 대상: AC-15-4 · AC-16-2, NFR-06 · NFR-08
  - 수정 `crates/winder-app/src/verify/screen.rs` · `verify/system.rs` (TV-05 = 칼럼뷰 열 1개로 대상 변경 (BR-C-58), TV-07 확장 = 응답 없는 문서용 주소 폴더를 칼럼뷰 열로 엶 → 다른 열 · 동작 지연 없음 · 중지, `PreviewFault` `Panic` · `ComError` · `Hang` 메뉴 항목 → 프로세스 유지 · 해당 미리보기만 실패 · `Hang` 5 s 시간 초과 · 3회 연속 = 끔, U3 `SurfaceMenu` 주입을 칼럼뷰에서), `crates/winder-ui/src/win/probe.rs` (주입 지점 연결)

## 7. 결정 (실행 전, 기본값)

| # | 항목 | 내용 | 기본값 |
| --- | --- | --- | --- |
| 1 | 병렬 트랙의 로컬 커밋 | git worktree 트랙 (A · B · T, UC · UP · D) 병합에 트랙 브랜치 로컬 커밋 필요 | 트랙 브랜치 (`u4-core` · `u4-shell` · `u4-tools` · `u4-ui-column` · `u4-ui-preview` · `u4-app`) 에 로컬 커밋 후 main 병합, push 없음 (U2 · U3 와 같은 방식) |
| 2 | K-18 (`create_data_object` 다른 폴더 항목 = 빈 객체) | U4 칼럼뷰 여러 선택은 설계상 같은 열 (같은 폴더, BR-C-07) 이라 칼럼뷰는 영향 없음. 기본 보기 검색 결과의 명령 모음 복사 · 잘라내기 (여러 폴더) 는 영향 | C7 에서 수정: 셸 항목 배열 `BindToHandler(BHID_DataObject)` 로 생성 + `S_OK` 비교 시험 (C9). 칼럼뷰 여러 선택은 같은 열 제한 유지. 수정이 안 되면 다른 폴더 선택의 복사 · 잘라내기 버튼을 비활성 + 아침 확인 |
| 3 | 잠긴 PC 검증 분리 | 밤 동안 PC 잠김 → GUI · 측정 · 클립보드 결과 불신 | C24 = 자동 빌드 · 시험 · 검사 · 작은 시험 폴더 확인 (지금 실행), C25 = GUI · 측정 · 검증 메뉴 · 수동 확인 한 묶음 (사용자 복귀 뒤, 사용자 또는 AI 가 잠금 해제 뒤 실행) |
| 4 | 시험 파일 디스크 · 부작용 | `measure-folder.ps1` 칼럼뷰 시험 파일 약 400 MB (`%TEMP%`), 미리보기 대리 프로세스 생성 | C25 에서만 생성 후 삭제, C24 는 `-CheckFixtures` (작은 파일) 만. 사용자 파일 · 클립보드 · 실행 취소 기록은 건드리지 않음 (U4 자동 시험은 파일 조작 없음) |
| 5 | 그래픽 장치 대체 발동 | C13 에서 작업 스레드 장치 준비가 공개 방법으로 불가하면 | 대체 경로 (UI 스레드 1회, 상한 150 ms) 로 계속 진행하고 코드 요약 · 아침 확인 목록에 "NFR-03 1회성 예외 = 요구사항 변경 필요" 기록 (requirements 반영은 사용자 확인 뒤) |
| 6 | U1 칼럼뷰 시험 패널 삭제 | 본구현이 시험 패널을 대체 (BR-C-58), debug "칼럼뷰 시험" 단추 · TV-05 대상 변경 | 삭제, TV-05 는 칼럼뷰 열 1개로 (C13 · C19) |
| 7 | 100 MB PDF 시험 파일 | 스크립트가 만든 최소 PDF 를 미리보기 처리기가 거부할 수 있음 | 스크립트 생성 PDF 사용, 처리기가 거부하면 C25 에서 결과 기록 후 실제 큰 PDF 를 사용자가 지정 (`-PdfPath`) |
| 8 | 연결 줄 누락 | UC · UP · D 가 `win/app.rs` 연결 줄이 더 필요할 때 | 트랙은 계속 진행, 필요 목록을 트랙 요약에 적고 C20 병합 때 반영 |

## 8. Phase E - 병합 2 · 검사 · 문서 · 검증 (단독)

- [x] **Step C20: 병합 · 빌드 · 검사** - 대상: US-33 · AC-33-4, NFR-17. 트랙 UC · UP · D 병합 (트랙이 남긴 "연결 줄 추가 필요" 목록 반영), `cargo build --workspace` (debug · release), `cargo test --workspace`, `tools/check.ps1` (미리보기 · 그래픽 모듈 규칙 · U1 ~ U3 규칙 · 한글 리터럴 · 키 표 중복 · 문자열 전수) 통과
- [x] **Step C21: README** - 대상: US-13 ~ US-16 · US-28 · US-29 (문서). 수정 `README.md`: 칼럼뷰 (전환 Ctrl+Shift+9, 현재 폴더 = 활성 열, 열 너비 Shift+드래그 · 두 번 클릭), 미리보기 창 · 세부 정보 창 (Alt+P · Alt+Shift+P), 미리보기 처리기는 별도 프로세스에서만 (일부 처리기 미리보기 없음), `measure-folder.ps1` 칼럼뷰 시나리오 사용법
- [x] **Step C22: 화면 · 진입점 요약** - 대상: US-13 ~ US-16 · US-28 · US-29 · US-33 (문서) → `aidlc-docs/construction/column-view/code/ui-summary.md` (UC · UP: `win/app.rs` 연결 위치, 장치 준비 경로 실측, 미리보기 자리 · 시간 감시, 감시 등록 표, 실측 결과), `app-summary.md` (`--measure-folder` 칼럼뷰 시나리오 · 스크립트 · 검사 규칙 · 검증 메뉴)
- [x] **Step C23: 수동 확인 목록 · 검증 보고서 골격** - 대상: U4 전체 AC (9절) (문서) → `aidlc-docs/construction/column-view/verification-report.md` 작성: 자동 결과 칸 (C24 가 채움), 측정 · GUI · 수동 확인 칸 (C25 대기), 수동 확인 목록 (U1 M-10 · M-12 재실행, 미리보기 종류별 표시 · 대리 프로세스 강제 종료, 다른 앱으로 끌기, 칼럼뷰 Ctrl+Z, 다른 앱의 변경 자동 반영, 배율 · 고대비), K-18 수정 결과
- [x] **Step C24: 자동 검증 (지금 실행, 잠긴 PC 무관)** - 대상: AC-13-2 · AC-14-3 · AC-33-4, NFR-17 · NFR-11 (회귀), K-18 → verification-report 자동 칸
  - `cargo build --workspace --release`, `cargo test --workspace` (GUI · 처리기 표시 · 시스템 클립보드 시험은 `#[ignore]` 로 제외), `$env:PROPTEST_CASES = 1024; cargo test -p winder-core --test column_prop --test sort_prop` (속성 시험 강화 1회), `pwsh -File tools/check.ps1`, `pwsh -File tools/check.ps1 -SelfTest`, `pwsh -File tools/measure-folder.ps1 -CheckFixtures`
  - 결과 (통과 수 · 무시 수 · 실패 seed) 기록. 실패는 수정 후 다시 실행
- [x] **Step C25: 사용자 복귀 뒤 실행 묶음 (GUI · 측정 · 검증 메뉴 · 수동 확인)** ⚠ - 대상: U4 전체 AC (9절), NFR-01 ~ 06 · 08 · 15 → verification-report 측정 · GUI · 수동 칸
  - 진행 (2026-12-10): 명령 1 ~ 7 · 9 실행, 결함 D-U4-01 ~ 05 수정 · 재측정 (verification-report 4.1절), GUI 통합 확인 (#10) 부분 실행 (K-U4-03 해소). TV-07 (#8) · 나머지 GUI 확인 · 사용자 확인 (5절) · K-U4-09 는 Build and Test 로 이관 (사용자 결정 2026-12-10T12:24:16Z)
  - ⚠ 실행 조건: PC 잠금 해제 · 사용자가 자리에 있음 (또는 잠금 해제 뒤 AI 실행 허락). 실행 중 창 · 미리보기 대리 프로세스가 뜨고 `%TEMP%\winder-measure\` 에 약 400 MB 시험 파일 생성 후 삭제. 다른 무거운 프로그램 종료. 정리 = `Stop-Process -Name winder, prevhost -ErrorAction SilentlyContinue`, `Remove-Item -Recurse $env:TEMP\winder-measure`
  - 명령 (workspace 루트, PowerShell 7, release 빌드 후 순서대로):
    1. `cargo build --workspace --release` · `cargo build --workspace`
    2. `pwsh -File tools/measure-startup.ps1` (NFR-01 회귀)
    3. `pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario navigate,idle"` (NFR-02 · 04 (1) 회귀)
    4. `pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario column,column-large,column-deep,column-preview,column-watch,column-idle"` (NFR-05 · 02 · 03 · 04 (2), 기본 10회)
    5. `pwsh -File tools/measure-ops.ps1 -Runs 1` (U3 회귀, 클립보드 포함 → 잠금 해제 상태에서만)
    6. `target\debug\winder.exe --verify safe` (자동 검증, TV-05 칼럼뷰 포함)
    7. debug 검증 메뉴: TV-07 (칼럼뷰 열 확장), `PreviewFault` Panic · ComError · Hang (3회 연속 → 끔 확인), `SurfaceMenu` (칼럼뷰)
    8. `cargo test --workspace -- --ignored` (처리기 실제 표시 · 시스템 클립보드 왕복 시험)
    9. (C24 뒤 추가) U3 K-19 Ctrl+V 붙여넣기 재측정: `pwsh -NoProfile -Command "& ./tools/measure-ops.ps1 -Scenario longcopy,closewait -Via paste -Runs 1 -SkipExplorerCompare"`. 실행 순서 · 예상 시간 · 정리 = verification-report 4절 (명령 10개), 수동 확인 = 5절 U4-M01 ~ M17
  - GUI 통합 실행 1회 (AI 조작 · 화면 확인): 칼럼뷰 전환 · 폴더 따라 들어가기 · 다른 갈래 교체 · 가로 자동 스크롤 · 경계 드래그 · Shift+드래그 · 두 번 클릭 맞춤 · 키보드 · 입력 검색 · Enter 열기 · 미리보기 (이미지 · PDF · 텍스트 · 처리기 없음) · 미리보기 창 · 세부 정보 창 · 칼럼뷰 우클릭 · F2 · Delete · Ctrl+Z · 열 사이 끌어 놓기 · 다른 앱이 파일 추가 → 자동 반영 · 검색 결과 = 자세히 · 뒤로 · 앞으로 · breadcrumb
  - 사용자 확인 목록 (실제 키 입력 · 눈, 사용자가 직접, C23 목록): U1 M-10 (칼럼뷰 한글 IME), M-12 (배율 다른 모니터), 대리 프로세스 강제 종료 (작업 관리자 `prevhost.exe`) → Winder 유지, 다른 앱 (메일 · 편집기) 으로 끌기 (AC-16-3), 고대비
  - 결과로 verification-report 완성, NFR 미달 · 결함은 결함 목록 (수정 여부 사용자 결정)

## 9. 스토리 · AC 추적

| AC | Step |
| --- | --- |
| AC-13-1 | C1, C3, C4, C7, C13, C14, C25 |
| AC-13-2 | C1, C3, C4, C5, C24 |
| AC-13-3 | C3, C13, C15, C25 |
| AC-13-4 | C3, C13, C15, C25 |
| AC-13-5 | C13, C25 |
| AC-13-6 | C7, C11, C18, C25 |
| AC-14-1 | C3, C4, C13, C15, C25 |
| AC-14-2 | C3, C4, C13, C15, C25 |
| AC-14-3 | C1, C3, C4, C5, C13, C24, C25 |
| AC-14-4 | C3, C7, C13, C25 |
| AC-15-1 | C1, C3, C8, C9, C13, C16, C25 |
| AC-15-2 | C4, C8, C9, C13, C25 |
| AC-15-3 | C3, C8, C11, C16, C17, C18, C25 |
| AC-15-4 | C8, C9, C16, C19, C25 |
| AC-16-1 | C3, C7, C9, C14, C25 |
| AC-16-2 | C3, C14, C19, C25 |
| AC-16-3 | C7, C14, C25 (다른 pane 대상 = U5) |
| AC-16-4 | C3, C4, C8, C14, C25 |
| AC-28-1 | C3, C4, C8, C16, C17, C25 |
| AC-28-2 | C8, C11, C16, C18, C25 |
| AC-29-1 | C3, C4, C8, C9, C16, C25 |
| AC-33-2 (회귀) | C11, C18, C25 |
| AC-33-4 (회귀) | C11, C20, C24 |

- 미반영 AC = 없음

## 10. 예상 규모

- 25 Step (A0 2, A 4, B 4, T 1, C0 1, UC 3, UP 2, D 2, E 6). 병렬 구간 2개 (A ∥ B ∥ T, UC ∥ UP ∥ D)
- 신규 소스 19개: core 3 (`column` · `preview` · `sort`), shell 4 (`column_enum` · `preview` · `preview_info` · `details`), ui 11 (`column_layout` · `thumbs` · `win/column/paint` · `win/column/graphics` · `win/column/input` · `win/preview_host` · `win/side_panel` · `win/details` · `win/app/column_ui` · `win/app/preview_ui` · `win/app/column_measure`), app 0 (기존 `measure/folder.rs` 확장), tools 0 (기존 확장)
- 수정 소스 약 36개: core 9 (`state` · `task` · `view` · `keymap` · `watch` · `lib` · `strings/mod` · `strings/ko` · `filter` (필요 시)), shell 7 (`clipboard` · `shell_tasks` · `task/mod` · `task/pool` · `task/watch` 또는 `sync` · `probe` · `lib`), ui 14 (`win/app` · `win/column` · `win/render` · `win/watcher` · `win/status` · `win/toolbar` · `win/explorer` · `win/mod` · `win/probe` · `win/app/shell_ui` · `win/app/folder_measure` · `ids` · `keys` · `layout` · `lib` · `Cargo.toml` 중 해당), app 5 (`launch` · `measure` · `measure/folder` · `verify/screen` · `verify/system`), tools 2 (`check.ps1` · `measure-folder.ps1`), `README.md`
- 시험: 신규 11개 (core `column` · `column_prop` · `preview` · `sort` · `sort_prop`, shell `column_enum` · `preview` · `details`, ui `column_layout` · `column_layout_prop` · `thumbs`), 수정 약 13개 (core `state` · `keymap` · `strings` · `task` · `view` · `watch` · `common/mod`, shell `clipboard` · `shell_tasks`, ui `keys` · `ids` · `rows` · `layout`)
- 문서 5개: `column-view/code/` 요약 4개 (core · shell · ui · app) + `column-view/verification-report.md`
- 조건부: C13 그래픽 대체 경로 기본화 (결정 5), C7 K-18 수정 실패 시 다른 폴더 선택 버튼 비활성 (결정 2), C25 PDF 대체 (결정 7)

## 11. Build and Test 로 넘기는 항목

| 항목 | 이유 |
| --- | --- |
| 실제 네트워크 폴더 열 · 응답 없는 서버 | C25 는 문서용 주소 시험, 실제 장치 확인 |
| 다양한 타사 미리보기 처리기 | 이 PC 에 설치된 처리기만 확인, 프로세스 안 전용 처리기 목록 기록 |
| 그래픽 드라이버 재시작 (장치 손실) | 수동 재현 (`Win+Ctrl+Shift+B`) 은 Build and Test |
| 4분할 칼럼뷰 · 감시 상한 64 | U5 분할 뒤 확인 |
| 세션 복원 칼럼뷰 첫 그리기 | U6 세션 뒤 확인 (NFR-01 과 함께) |
| 재부팅 직후 콜드 스타트 · U1 ~ U3 에서 넘긴 항목 | 각 계획 그대로 |

## 12. 점검 (Code Generation 계획 CG-1 ~ CG-3)

| 항목 | 결과 |
| --- | --- |
| CG-1 Step 마다 대상 스토리 · AC | 통과: C1 ~ C25 모두 "대상" 에 스토리 (문서 Step 은 대상 스토리) 와 AC · BR · LC 기재. U4 AC 21개 + 회귀 AC-33-2 · 4 가 모두 9절 표에서 1개 이상 Step 에 있음 |
| CG-2 코드 경로 | 통과: 코드 · 도구 경로는 모두 `crates/` · `tools/` · `README.md` (workspace 루트 기준), `aidlc-docs/` 에는 문서만 (요약 4개 · 검증 보고서) |
| CG-3 단위 시험 Step | 통과: C4 (core 예시), C5 (core 속성 P-01 ~ P-08), C9 (shell, K-18 포함), C15 (ui UC, P-09), C17 (ui UP), C11 · C20 · C24 (소스 검사 · 자동 검증) |

## 승인 기록

- 위임 승인 2026-12-08T15:17:44Z (기록 2026-12-08T15:46:58Z): 계획 전체 + 7절 결정 8건 모두 기본값 (1 트랙 브랜치 로컬 커밋 · push 없음, 2 K-18 = C7 수정 · 칼럼뷰 여러 선택은 같은 열 유지, 3 자동 검증 C24 지금 · GUI · 측정 · 검증 메뉴 · 수동 확인 C25 사용자 복귀 뒤, 4 시험 파일 C25 에서만 생성 · 삭제, 5 그래픽 장치 작업 스레드 준비 불가 시 대체 경로로 계속 + 아침 확인, 6 U1 시험 패널 삭제 · TV-05 대상 변경, 7 스크립트 생성 PDF · 거부 시 사용자 지정, 8 연결 줄 누락은 C20 반영)
