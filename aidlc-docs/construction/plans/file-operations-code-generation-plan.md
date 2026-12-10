# Code Generation 계획 - U3 file-operations

- **이 계획이 U3 Code Generation 의 유일한 기준 (single source of truth)**. 계획에 없는 코드는 만들지 않고, 순서대로 (병렬 표시가 있는 트랙은 동시에) 실행하며 Step 마다 체크박스를 즉시 갱신. 진행 중 계획에 없는 구조 변경이 필요해지면 멈추고 계획 수정 승인 요청
- Workspace 루트: `c:\Users\knowgyu\Desktop\AI Essential 3rd\실습코드 1207\self-pjt`. U1 · U2 코드가 있는 상태에서 진행 (brownfield): 기존 파일은 그 자리에서 수정, `*_new` · `*_v2` 같은 사본 파일을 만들지 않음. 각 Step 에 "수정" 과 "신규" 를 구분해 적음
- 애플리케이션 코드 = workspace 루트 (`crates/`, `tools/`, `README.md`). 문서 = `aidlc-docs/construction/file-operations/` (markdown 만)
- 저장소: GitHub private `knowgyu/winder`. Phase 경계에서 사용자에게 알리고, push 는 사용자가 요청할 때만 (병렬 트랙의 브랜치 커밋은 7절 결정 1)
- 빌드 유지 규칙: 각 Step 끝에 `cargo build --workspace` 통과. 각 Phase · 트랙 끝에 `tools/check.ps1` 통과
- 표시: ⚠ = 시스템을 바꾸거나 사용자 주의가 필요한 Step (되돌리는 방법을 함께 적음), ∥ = 다른 트랙과 동시 실행

## 1. Unit 맥락

| 항목 | 내용 |
| --- | --- |
| 담당 스토리 (전체) | US-04 (복사 · 이동 · 붙여넣기), US-05 (삭제), US-06 (이름 바꾸기 · 새 폴더), US-07 (실행 취소), US-08 (컨텍스트 메뉴 · 속성 · 연결 프로그램), US-09 (다른 앱과 드래그앤드롭) |
| 담당 스토리 (일부) | US-33 (회귀: AC-33-2 · AC-33-4), U2 이관 AC-12-2 (zip 복사, U2-M14 · K-13) |
| 설계 입력 | Functional Design `file-operations/functional-design/` (BR-O-01 ~ 42, 흐름 1 ~ 9, 속성 P-01 ~ P-05, domain-entities 9절 NFR Design 추가분), NFR Requirements `file-operations/nfr-requirements/`, NFR Design `file-operations/nfr-design/` (패턴 21개, LC-24 ~ 33) |
| 선행 unit | U1 (`reduce` · `Command` · `Effect`, LC-04 우편함, `guard` · `guard_callback`, Logger, `recycle` (BR-F-50 ~ 53), `menu.rs` (C-14 최소), `task/file_ops.rs` (LC-14 직렬 큐)), U2 (`PaneModel`, `keymap` · `keys`, `strings`, `DriveKinds` (LC-22), `Describe` 작업, `crumbs` · `win/address.rs`, `win/explorer.rs`, `win/app.rs` 와 하위 모듈 방식 (`win/app/folder_measure.rs`), `--measure-folder` (LC-20)) |
| 넘겨받은 항목 | U1 M-06 (앱 휴지통 삭제 뒤 기본 보기 Ctrl+Z), M-08 · M-09 · 건수 실측 (FR-03), 기본 보기가 아닌 화면의 실행 취소 (FR-09 위험), U1 코드 BR-F-50 수정 (`recycle.rs` 항상 `FOF_NOCONFIRMATION` → Windows 설정에 따름), U2 BR-N-52 파일 조작 키, U2-M14 · K-13 zip 복사, domain-entities 9절의 `FolderCapsReady` → `Described(.., FolderCaps)` 대체 |
| 이후 unit 에 주는 인터페이스 | 화면 중립 `FileOpRequest` · `SelectionSnapshot` · `SelectionSource` (U4 칼럼뷰), `check_name` · 이름 편집 상자 (U4), `UndoMethod` 확인 결과 (U4 칼럼뷰 Ctrl+Z), 셸 드롭 위임 · `drop_allowed` (U4 칼럼뷰 · U5 pane 간), `ActiveOps` · 프로세스 유지 (U6 세션 저장 순서) |
| 소유 데이터 | 없음 (새 파일 · 레지스트리 쓰기 없음). 사용자 파일 조작은 모두 Windows 셸 (`IFileOperation` · 셸 드롭 처리) |
| crate 경계 | U1 그대로: `winder-core` (순수, unsafe 금지) → `winder-shell` (Win32 · COM) → `winder-ui` (창) → `winder-app` (진입점, unsafe 금지) |
| 의존성 | 새 crate 없음. `windows` feature 추가 예상: `Win32_System_DataExchange` (`winder-ui`, `winder-shell`), `Win32_System_Memory` (필요 시) |
| 시험 파일 규칙 | 예시 = `crates/<crate>/tests/<주제>.rs`, 속성 = `crates/<crate>/tests/<주제>_prop.rs`, 생성기 = `crates/winder-core/tests/common/mod.rs` |
| 자동화 친화 | 새 컨트롤도 고정 창 클래스 `Winder.<Component>` · 컨트롤 ID `IDC_<COMPONENT>_<ROLE>` (`ids.rs`) |

## 2. 실행 순서 · 병렬 트랙

| 순서 | Phase · 트랙 | Step | 동시 실행 | 파일 소유 (트랙 밖 파일은 건드리지 않음) |
| --- | --- | --- | --- | --- |
| 1 | A0 core 공개 API 골격 | O1 ~ O2 | 단독 (이후 모든 트랙의 기준) | core 전체 + 컴파일 맞춤용 호출부 (shell · ui · app) |
| 2 | A core 로직 · 시험 | O3 ~ O6 | ∥ B, T | `crates/winder-core/**` |
| 2 | B shell 연동 · 시험 | O7 ~ O10 | ∥ A, T | `crates/winder-shell/**` (단 `log.rs` 제외) |
| 2 | T 도구 | O11 | ∥ A, B | `tools/check.ps1`, `tools/measure-ops.ps1` |
| 3 | 병합 1 + C0 화면 골격 | O12 | 단독 | `win/app.rs` (연결 줄만), `ids.rs`, `win/app/ops.rs` · `shell_ui.rs` · `ops_measure.rs` (빈 함수), `win/mod.rs`, `winder-ui/Cargo.toml` |
| 4 | C1 화면: 조작 · 클립보드 · 프로세스 유지 | O13 ~ O15 | ∥ C2, D | `win/toolbar.rs`, `win/explorer.rs`, `win/status.rs`, `win/app/ops.rs`, `layout.rs`, `tests/ids.rs` · `layout.rs` |
| 4 | C2 화면: 메뉴 · 드래그 · 실행 취소 경로 | O16 ~ O18 | ∥ C1, D | `win/column.rs`, `win/tree.rs`, `win/address.rs`, `keys.rs`, `crumbs.rs`, 신규 `win/undo_view.rs`, `win/app/shell_ui.rs`, `tests/crumbs.rs` · `keys.rs` |
| 4 | D 측정 · 검증 메뉴 | O19 ~ O20 | ∥ C1, C2 | `crates/winder-app/**`, `win/app/ops_measure.rs`, `win/probe.rs` |
| 5 | E 병합 2 · 검사 · 문서 · 검증 | O21 ~ O24 | 단독 | 전체 (병합 충돌 해소), README, 요약 · 검증 보고서 |

- `win/app.rs` 충돌 방지: O12 가 새 기능의 연결 줄 (필드 · 생성 · 메시지 갈래 · 효과 갈래 · 타이머 · 키 · 정리) 을 모두 넣고 각 갈래는 하위 모듈 함수 1개만 부름. 트랙 C1 · C2 · D 는 `win/app.rs` 를 수정하지 않고 자기 하위 모듈 (`win/app/ops.rs` · `shell_ui.rs` · `ops_measure.rs`) 만 채움. 연결 줄이 더 필요해지면 그 트랙은 멈추고 E 단계 병합 목록에 적음
- `ids.rs` · `win/mod.rs` (창 클래스 등록) 도 O12 에서 세 트랙 몫을 미리 추가
- 트랙 사이 계약 (O1 · O2 · O12 에서 고정): core 타입 · `Command` · `Effect` 변형, shell 공개 함수 시그니처 (O2 에서 빈 구현으로 선언), 하위 모듈 함수 시그니처, `--measure-ops` CSV 열 (O11 · O19 공통, 4절 O19)

## 3. Phase A0 - core 공개 API 골격 (단독)

- [x] **Step O1: 조작 · 화면 중립 타입 · 순수 함수** - 대상: US-04 ~ US-09, AC-04-5 · AC-05-1 · AC-05-2 · AC-06-2, BR-O-02 · 05 ~ 07 · 10 · 11 · 16 · 17 · 20 · 31 · 32 · 42, LC-28 (`drop_allowed`), LC-31 (`UndoMethod`)
  - 신규 `crates/winder-core/src/fileop.rs`: `Surface`, `FileOpKind`, `FileOpRequest`, `OpOrigin`, `OpFlags` · `DeleteConfirm` · `flags_for`, `ClipIntent` · `ClipboardState`, `SelectionSnapshot`, `FolderCaps` · `CommandStates` · `command_states`, `NameCheck` · `check_name`, `DropSite` · `DropEffect` · `drop_allowed`, `MenuTarget` · `AppVerb`
  - 신규 `crates/winder-core/src/undo.rs`: `UndoAction`, `UndoRoute`, `UndoMethod`, `undo_route`
  - 수정 `recycle.rs` (`CompletedOp::Done { kind, created, aborted }`), `lib.rs` (모듈 등록)
- [x] **Step O2: 명령 · 효과 · 작업 · 키 · 문자열 골격 + 호출부 컴파일 맞춤** - 대상: US-04 ~ US-09, BR-O-33 · 37 · 39 · 40, domain-entities 8 · 9절, AC-07-1 · AC-07-2 (키 경로)
  - 수정 `state.rs`: `ActiveOps`, `CloseState`, `CloseCheck`, `ClipboardState` · `FolderCaps` 보관 자리, 새 `Command` (`FileOpRequested` · `ClipboardRequested` · `PasteRequested` · `NewFolderRequested` · `RenameRequested` · `RenameCommitted` · `PropertiesRequested` · `UndoRequested` · `MenuAppVerb` · `MenuFailed` · `ClipboardChanged` · `ShellRefsChanged` · `CloseCheckDue`), 새 `Effect` (`SetClipboard` · `BeginRename` · `SelectItems` · `ShowProperties` · `ForwardUndo` · `HideWindow` · `ExitWhenIdle` · `ScheduleCloseCheck` · `FlushClipboard`), `reduce` 갈래는 빈 처리 (O3 에서 채움), `RecycleRequested` = `FileOpRequested(Recycle)` 별칭
  - 수정 `task.rs`: `TaskKind::FileOp(FileOpRequest)` (U1 `RecycleDelete` 통합), `TaskOutcome::Described(Description, FolderCaps)`
  - 수정 `keymap.rs`: `KeyContext` 의 `View` 를 `View` · `Column` 으로 나누고 `NameEdit` 추가, `KeyAction` 에 `Undo` · `Redo` · `FileKey(FileKeyOp)` (표 항목은 O3)
  - 수정 `strings/mod.rs` · `strings/ko.rs`: U3 `StrKey` (버튼 7개 이름 · 도움말, 새 폴더 이름, 금지 문자 안내, 작업 시작 실패, 상태 표시줄 작업 수)
  - 호출부 최소 수정 (동작 변경 없이 컴파일만): shell `task/file_ops.rs` (`FileOp(Recycle)` = 기존 휴지통 삭제, 그 밖 종류 = `Unsupported`), `shell_tasks.rs` (`Described` 에 `FolderCaps::default()`), 새 shell 공개 함수 시그니처를 빈 구현으로 선언 (`fileop` · `clipboard` · `dragdrop` · `keepalive` 모듈 파일 생성, 몸통 = `Unsupported` 오류 반환), ui `keys.rs` · `win/column.rs` · `win/app.rs` (`KeyContext::Column`, 새 효과 = 빈 갈래), app `verify/*.rs`
  - 끝에 `cargo build --workspace` · `cargo test --workspace` · `tools/check.ps1` 통과 → 트랙 A · B · T 분기 기준점

## 4. 병렬 1 - Phase A (core) ∥ Phase B (shell) ∥ Phase T (도구)

### Phase A - core 로직 · 시험 (`crates/winder-core/**`)

- [x] **Step O3: reduce · 키 표** ∥ - 대상: US-04 ~ US-09, AC-04-1 · AC-04-2 · AC-05-2 · AC-06-1 · AC-06-3 · AC-07-1 · AC-07-2 · AC-08-3, BR-O-02 · 09 · 10 · 12 · 14 ~ 18 · 20 · 23 · 26 · 27 · 34 ~ 39 · 42, 흐름 1 ~ 9, LC-26 (닫기 판정)
  - 수정 `state.rs`: 흐름 1 ~ 9 (조작 제출 · 결과 · 선택 반영 · 시작 전 실패 배너, 클립보드, 붙여넣기 판정, 이름 바꾸기 · 확정 검사, 새 폴더 → 선택 + 편집, 속성, 실행 취소 경로, 앱 처리 동사 (폴더 열기 · 새 창 · 파일 위치 열기 · 이름 · 새 폴더), 닫기 중 작업 (500ms 확인 · 30분 Warn)), `Described` 결과의 `FolderCaps` 보관
  - 수정 `keymap.rs`: BR-O-39 표 추가 (`Tree` · `AddressBar` · `Other` = Ctrl+Z · Y, `Column` = 파일 조작 키 · 메뉴 키 · Shift+F10 · Ctrl+Z · Y, `View` = 추가 없음)
- [x] **Step O4: core 예시 기반 시험** ∥ - 대상: AC-04-3 · AC-04-5 · AC-05-1 · AC-05-2 · AC-06-2 · AC-07-2, BR-O-05 ~ 07 · 16 · 20 · 32 · 39 · 42
  - 신규 `tests/fileop.rs` (조작별 플래그 표 전수, `check_name` 사례, `command_states` 표, `drop_allowed`: UNC · 원격 · 모름 · 표 없음 = 거짓), `tests/undo.rs` (`undo_route` 맥락 × 경로 전수)
  - 수정 `tests/state.rs` (흐름 1 ~ 9 사례, `FolderCaps` 보관, `RecycleRequested` 별칭), `tests/keymap.rs` (U3 추가분 · 맥락별 중복 없음 · `View` 맥락 파일 조작 키 없음), `tests/strings.rs` (새 키 전수), `tests/recycle.rs` (`Done`), `tests/task.rs` (`FileOp`, `Described`)
- [x] **Step O5: core 속성 기반 시험 (PBT-02 · 03 · 07 · 08)** ∥ - 대상: P-01 ~ P-05, AC-04-5 · AC-06-2
  - 수정 `tests/common/mod.rs` (생성기: 조작 종류 · 확인 설정, 이름 문자열 (금지 · 제어 · 한글 · 공백 · 마침표), 선택 수 · 클립보드 · `FolderCaps`, 조작 · 이동 · 셸 참조 · 닫기 · 시각 명령 순서)
  - 신규 `tests/fileop_prop.rs` (P-01 · P-02 · P-04), `tests/ops_prop.rs` (P-03 (500ms 확인 포함) · P-05)
- [x] **Step O6: core 요약** ∥ - 대상: US-04 ~ US-09 (문서) → `aidlc-docs/construction/file-operations/code/core-summary.md` (모듈 · 공개 API · BR 반영 · 시험 목록 · 설계와 달라진 점 · 미결)

### Phase B - shell 연동 · 시험 (`crates/winder-shell/**`, `log.rs` 제외)

- [x] **Step O7: 조작 실행기 · 진행 알림 · BR-F-50 수정** ∥ - 대상: US-04 ~ US-07, AC-04-1 ~ 3 · AC-05-1 ~ 3 · AC-06-3 · AC-07-1, BR-O-03 ~ 07 · 09 · 11 ~ 13 · 33 · 35 · 36, BR-F-50 (수정), LC-24 · LC-25, NFR-11
  - 수정 `task/file_ops.rs` (LC-14 직렬 큐 → 조작마다 STA 스레드 생성 · 종료, 8건 초과 Warn, 결과 = LC-04)
  - 신규 `fileop.rs` (머리 `check:worker-module` · `check:fileop-module`, O2 빈 구현 채움): `IFileOperation` 준비 (`flags_for` 변환, 부모 창, 휴지통 확인 설정 = `SHGetSetSettings(SSF_NOCONFIRMRECYCLE)` 조작마다), 복사 · 이동 · 영구 삭제 · 이름 바꾸기 · 새 폴더, 붙여넣기 (`OleGetClipboard` → 대상 폴더 셸 드롭 처리 `DragEnter` · `Drop`), 진행 알림 (`created` · 휴지통 항목 수집, 진입점 = 오류 경계 + `S_OK` 반환), `GetAnyOperationsAborted`
  - 수정 `recycle.rs` (머리에 `check:fileop-module` 추가, **BR-F-50 수정**: `FOF_NOCONFIRMATION` 을 항상 넣지 않고 `flags_for(Recycle, DeleteConfirm)` 결과 사용, 휴지통 삭제 경로를 `fileop.rs` 실행기와 같은 진행 알림으로 통합), `lib.rs`, `probe.rs` (진행 알림 · 드롭 대상 패닉 주입 지점, debug 전용)
- [x] **Step O8: 클립보드 · 드래그 · 드롭 · 메뉴 · 속성 · 프로세스 참조** ∥ - 대상: US-04 · US-07 ~ US-09, AC-04-4 · AC-08-1 ~ 4 · AC-09-1 ~ 3, BR-O-08 · 10 · 24 ~ 28 · 30 · 31 · 38, LC-26 ~ 30
  - 신규 `clipboard.rs`: 셸 데이터 객체 (`SHCreateDataObject`) + "Preferred DropEffect", 클립보드 쓰기 · 확정 (`OleSetClipboard` · `OleFlushClipboard`), 파일 형식 존재 조회
  - 신규 `dragdrop.rs`: 드롭 대상 COM 객체 (`IDropTarget` 구현, 화면이 넘긴 판별 함수 → 대상 폴더, `drop_allowed` 거짓이면 효과 없음, 허용 대상 셸 드롭 처리 1회 얻기 · 위임 · 해제, 진입점 오류 경계), 등록 · 해제 (`RegisterDragDrop` · `RevokeDragDrop`), 드래그 시작 (`SHDoDragDrop`)
  - 신규 `keepalive.rs`: 프로세스 참조 객체 (원자적 참조 수 + 변화 콜백), 등록 · 해제 (`SHSetInstanceExplorer`)
  - 수정 `menu.rs` (앱 처리 동사 판별 확장: `rename` · 새 폴더 · `open` (폴더) · `opennewwindow` · `openfilelocation` → `MenuOutcome::App(AppVerb)`, 확장 오류 = 메뉴 닫힘 + Warn, 속성 = `SHMultiFileProperties` · `properties` 동사), `shell_tasks.rs` (`Describe` 에 `FolderCaps` = `SFGAO_FILESYSTEM` · `SFGAO_DROPTARGET`), `lib.rs`, `Cargo.toml` (feature 추가)
- [x] **Step O9: shell 시험** ∥ - 대상: AC-04-1 ~ 4 · AC-05-1 · AC-06-3 · AC-08-1, BR-O-03 · 05 · 09 · 11 · 31 · 36 · 38, NFR-08 · NFR-11
  - 신규 `tests/fileop.rs` (`%TEMP%\winder-test\` 안: 복사 · 이동 · 이름 바꾸기 · 새 폴더 ("새 폴더 (2)") · 결과 `created` · 취소 없는 완료 · 진행 알림 패닉 주입 시 조작 완료 · 스레드 끝난 뒤 0개). 자동 시험은 실행 취소 기록을 남기지 않는 시험 전용 옵션으로 실행 (7절 결정 2), 영구 삭제 확인 대화상자 경로는 자동 시험 제외 (O24 수동)
  - 신규 `tests/clipboard.rs` (데이터 객체 생성 · 형식 · Preferred DropEffect 값, 시스템 클립보드는 쓰지 않음. 실제 클립보드 왕복은 `#[ignore]`, O24 에서 1회), `tests/dragdrop.rs` (판별 함수 → 효과 없음 · 허용, 원격 위치에서 셸 호출 0건), `tests/keepalive.rs` (참조 수 증감 · 콜백)
  - 수정 `tests/recycle.rs` (확인 설정 반영 · `FOF_NOCONFIRMATION` 은 설정이 꺼졌을 때만), `tests/shell_tasks.rs` (`FolderCaps`)
- [x] **Step O10: shell 요약** ∥ - 대상: US-04 ~ US-09 (문서) → `aidlc-docs/construction/file-operations/code/shell-summary.md`

### Phase T - 도구 (`tools/**`)

- [x] **Step O11: 소스 검사 · 측정 스크립트** ∥ - 대상: US-04 · US-33, AC-04-5 · AC-33-4 · AC-12-2, BR-O-03, NFR-03 · 04 · 07 · 11 · 13 · 17, LC-33 (스크립트)
  - 수정 `tools/check.ps1` (NFR Design Q6-A): 전 crate 파일 복사 · 이동 · 삭제 API 금지 (`CopyFile*` · `MoveFile*` · `DeleteFile*` · `RemoveDirectory*` · `SHFileOperation*` · `std::fs::copy` · `fs::rename` · `fs::remove_*`), 허용 = 줄 단위 `check:allow-own-file` + 경로 목록 (Logger `winder-shell/src/log.rs`, debug 검증 도구 `winder-app/src/verify/`, `tests/`), `IFileOperation` · `PerformOperations` = 머리 `check:fileop-module` 모듈에서만
  - 신규 `tools/measure-ops.ps1`: 디스크 여유 확인 (부족 = 종료 코드 2) → `%TEMP%\winder-measure\ops\` 에 시험 파일 (1GB 1개 · 작은 파일 1만 개 · zip 항목 1만 개) 생성 → `--measure-ops <clipboard | longcopy | concurrent | drag | closewait>` 실행 → 탐색기 비교 복사 (기록) → 프로세스 종료 시각 · 스레드 수 → 판정 (종료 코드 0 · 1 · 2) → 시험 파일 삭제. CSV 열 = 4절 O19 표 (LC-33 측정 지점)

## 5. 병합 1 + Phase C0 - 화면 골격 (단독)

- [x] **Step O12: 트랙 A · B · T 병합, 화면 연결 골격** - 대상: US-04 ~ US-09, BR-O-01 · 02, frontend-components 2절
  - 병합 후 `cargo build` · `cargo test --workspace` · `tools/check.ps1` 통과
  - 신규 `crates/winder-ui/src/win/app/ops.rs` (C1 몫), `win/app/shell_ui.rs` (C2 몫), `win/app/ops_measure.rs` (D 몫): 함수 시그니처 + 빈 몸통
  - 수정 `win/app.rs` (연결 줄만, 파일 끝 절 `// ---------- U3 (계획 Step O12) ----------`): `Inner` 필드 (`ops` · `shell_ui` · `ops_measure`), 생성 · 정리, 메시지 갈래 (`WM_CLIPBOARDUPDATE` · `WM_APP_REFS` · 드롭 · 메뉴 메시지), 명령 모음 명령 갈래, `pre_translate` 키 갈래 (`Column` · `NameEdit` 맥락, 기본 보기 밖 Ctrl+Z · Y), `execute` 새 효과 갈래, 타이머 (`CloseCheck`), `after_first_frame` (프로세스 참조 · 클립보드 알림 등록), `CloseRequested` 처리 (숨김 분기), `teardown`
  - 수정 `ids.rs` (버튼 7개 · 편집 상자 · 숨긴 보기 · 측정 타이머 ID), `win/mod.rs` (창 클래스 등록), `winder-ui/Cargo.toml` (feature)
  - 끝에 빌드 · `check.ps1` 통과 → 트랙 C1 · C2 · D 분기 기준점

## 6. 병렬 2 - Phase C1 ∥ Phase C2 ∥ Phase D

### Phase C1 - 화면: 조작 · 클립보드 · 프로세스 유지

- [x] **Step O13: 명령 모음 버튼 · 선택 공급 · 클립보드 · 조작 결과 반영** ∥ - 대상: US-04 ~ US-08, AC-04-1 · AC-04-2 · AC-04-4 · AC-06-1 · AC-06-3 · AC-07-1 · AC-08-2 · AC-08-3, BR-O-01 · 08 · 10 · 14 · 17 · 18 · 27 · 28 · 34 · 36 · 41 · 42, LC-27, NFR-15
  - 수정 `win/toolbar.rs` (Windows 11 탐색기 순서 버튼 7개 · 아이콘 · 도움말 · 접근성 이름 · 활성 상태), `layout.rs` (명령 모음 폭), `win/status.rs` ("파일 작업 {0}건 진행 중")
  - 수정 `win/explorer.rs` (`SelectionSource` 구현: 선택 · 현재 폴더 스냅숏, `SelectItems` (`SVSI_SELECT` · `SVSI_ENSUREVISIBLE`), 이름 편집 시작 (`SVSI_EDIT`), 가속키 전달 (Ctrl+Z · Y), Ctrl+Shift+N 기본 처리 여부 실측 → 안 되면 BR-O-18 대로 Winder 처리, 기본 보기 메뉴의 폴더 열기 동사 가로채기 가능 범위 확인 (BR-O-27, 결과 기록))
  - 채움 `win/app/ops.rs`: 버튼 명령 → `Command`, 효과 `SetClipboard` · `ShowProperties` · `SelectItems` · `BeginRename` (기본 보기) · `FlushClipboard`, 클립보드 변경 알림 → `ClipboardChanged`, 조작 결과 화면 반영
- [x] **Step O14: 창 닫기 중 작업 · 프로세스 유지** ∥ ⚠ - 대상: US-04 (데이터 안전), BR-O-04 · 37 · 38, LC-26, NFR-04 · 07 · 11
  - 채움 `win/app/ops.rs`: 첫 프레임 뒤 프로세스 참조 등록 (shell `keepalive`), 참조 수 → `WM_APP_REFS` → `ShellRefsChanged`, `HideWindow`, `ScheduleCloseCheck` 타이머 (500ms · 30분), `ExitWhenIdle` (클립보드 확정 후 종료), 진행률 창 부모 확인 (숨긴 뒤에도 보이는지 실측, 함께 숨으면 닫는 중에는 부모 없음)
  - ⚠ 시험 중 창을 닫아도 프로세스가 남을 수 있음 (작업이 끝나면 종료). 남은 프로세스 정리 = 작업 관리자 또는 `Stop-Process -Name winder`
- [x] **Step O15: C1 시험** ∥ - 대상: AC-08-2 (ID), BR-O-41 · 42
  - 수정 `crates/winder-ui/tests/ids.rs` (새 ID 고유성), `tests/layout.rs` (버튼 7개 + 보기 드롭다운 배치 · 좁은 폭)

### Phase C2 - 화면: 메뉴 · 드래그 · 실행 취소 경로

- [x] **Step O16: Winder 화면 메뉴 · 앱 처리 동사 · 이름 편집 상자** ∥ - 대상: US-06 · US-08, AC-06-1 · AC-06-2 · AC-08-1 · AC-08-3 · AC-08-4, BR-O-15 · 16 · 24 ~ 27 · 39, LC-30, NFR-08
  - 수정 `win/column.rs` (debug 시험 패널 = Winder 화면 시험대: 메뉴 → `MenuAppVerb`, 이름 편집 상자 (BR-F-73 + 확장자 앞 선택 · 금지 문자 입력 차단 · 안내 풍선 · 확정 = `RenameCommitted`), `Column` 맥락 키), `win/tree.rs` (컨트롤 기본 메뉴 · 드래그 · F2 지원 실측 → 없는 것만 C-14 · C-15 연결), `keys.rs` (`Column` · `NameEdit` 포커스 → 맥락)
  - 채움 `win/app/shell_ui.rs`: `MenuAppVerb` 효과 실행 (폴더 열기 → 이동, 새 창, 파일 위치 열기), 메뉴 메시지 전달
- [x] **Step O17: 드래그 · 드롭 (breadcrumb · 트리 · 시험 패널)** ∥ - 대상: US-09, AC-09-1 ~ 3, BR-O-29 ~ 32, LC-28 · LC-29, NFR-03 (드래그)
  - 수정 `win/address.rs` (breadcrumb 표시 창에 드롭 대상 등록, 좌표 → 구간 판별, 머무는 구간 강조), `crumbs.rs` (구간 좌표 판별 순수 함수가 필요하면 `hit_test` 확장), `win/column.rs` (항목 끌기 → 드래그 시작), `win/tree.rs` (기본 드래그 없을 때만)
  - 채움 `win/app/shell_ui.rs`: 드롭 판별 함수 (`drop_allowed` + `state.drives`), 등록 · 해제 수명
  - 수정 `tests/crumbs.rs` (구간 판별 사례)
- [x] **Step O18: 실행 취소 경로 · 숨긴 기본 보기 시험 구조** ∥ - 대상: US-07, AC-07-1, BR-O-19 ~ 22, LC-31 · LC-32, FR-09 위험
  - 신규 `win/undo_view.rs` (창당 숨긴 기본 보기 1개, 처음 필요할 때 생성 (기존 `ExplorerHost` 생성 함수 재사용, `explorer.rs` 는 수정하지 않음), 화면 현재 폴더로 이동, 가속키 전달, 창 닫을 때 해제, 생성 · 메모리 로그)
  - 채움 `win/app/shell_ui.rs`: `ForwardUndo` 실행, `NonViewSurface` = `UndoMethod` 순서대로 시험 ((1) 공개 셸 명령 직접 호출 후보 실측 → (2) 숨긴 기본 보기)
  - 수정 `tests/keys.rs` (`Column` · `NameEdit` 맥락)
  - 결정 지점: (1) · (2) 모두 안 되면 멈추고 사용자에게 (3) 앱 자체 기록 (FR-03 변경) 여부 질문. 확인 결과는 `UndoMethod` 상수 + ui 요약에 기록 (U4 입력)

### Phase D - 측정 · 검증 메뉴

- [x] **Step O19: 조작 측정 모드 `--measure-ops`** ∥ - 대상: US-04 · US-33, AC-12-2 · AC-33-2, NFR-03 (클립보드 · 긴 조작 · 동시 · 드래그) · NFR-04 (2) · NFR-04 · 07 (숨김), LC-33
  - 수정 `crates/winder-app/src/launch.rs` (`--measure-ops <시나리오>`, `--measure-out` 재사용), `measure.rs` (분기)
  - 신규 `crates/winder-app/src/measure/ops.rs` (`OpsObserver` 구현 · 시나리오 실행 · CSV 1줄)
  - 채움 `win/app/ops_measure.rs` (측정 지점, LC-20 구조 공유)
  - CSV 열 (O11 과 공통 계약): `scenario, clip_set_ms, clip_notify_ms, op_submit, op_done, progress_shown_ms, op_threads_before, op_threads_max, op_threads_after, ui_max_ms, probe_max_ms, pws_start_mb, pws_max_mb, pws_end_mb, close_req, last_op_end` (`exit` 시각은 스크립트가 기록)
- [x] **Step O20: 검증 메뉴 확장 (debug)** ∥ - 대상: AC-08-4 · AC-07-1, NFR-06 · NFR-07 · NFR-08 · NFR-11
  - 수정 `crates/winder-app/src/verify/screen.rs` · `verify/system.rs` (새 콜백 패닉 주입: 진행 알림 → 조작 완료 확인, 드롭 대상 · 클립보드 알림 · 메뉴 → 프로세스 유지 · 기능만 실패, TV-07 확장: 문서용 주소로 복사 시작 → 같은 창 이동 · 다른 조작 지연 없음, 숨김 프로세스가 있는 동안 새 창 동작), `crates/winder-ui/src/win/probe.rs` (주입 지점 연결)

## 7. 사용자 확인이 필요한 항목 (실행 전 결정)

| # | 항목 | 내용 | 계획의 기본 처리 (추천) |
| --- | --- | --- | --- |
| 1 | 병렬 트랙의 로컬 커밋 | git worktree 트랙 (A · B · T, C1 · C2 · D) 을 병합하려면 트랙 브랜치에 로컬 커밋이 필요 | 트랙 브랜치 (`u3-core` · `u3-shell` · `u3-tools` · `u3-ui-ops` · `u3-ui-shell` · `u3-app`) 에 로컬 커밋 후 main 에 병합, push 없음 (U2 와 같은 방식) |
| 2 | 자동 시험의 실행 취소 기록 | 실제 플래그 (`FOFX_ADDUNDORECORD`) 로 자동 시험을 돌리면 사용자 세션의 실행 취소 기록 (탐색기와 공유) 에 시험 조작이 쌓임 | 자동 시험 (O9) 은 시험 전용 옵션으로 실행 취소 기록 없이 실행. 실제 플래그는 속성 P-01 로 보장하고 O24 에서 알린 뒤 1회 실조작 |
| 3 | 클립보드 · 휴지통 부작용 | 실제 클립보드 쓰기는 사용자 클립보드 내용을 바꿈. 휴지통 시험은 휴지통에 항목을 넣었다 복원 (U1 과 같음) | 자동 시험은 시스템 클립보드를 쓰지 않음 (O9). 클립보드 왕복 · 휴지통 삭제 · 영구 삭제 확인은 O24 에서 알린 뒤 시험 폴더 파일로만 |
| 4 | 수 GB 시험 파일 | `measure-ops` 의 `longcopy` · `concurrent` · zip 시나리오에 약 10GB (`%TEMP%`) 필요 | O24 에서 알린 뒤 1회 실행, 끝나면 삭제. 여유 부족이면 종료 코드 2 로 멈추고 크기 축소 여부 질문 |
| 5 | 실행 취소 대체 경로 (3) | O18 에서 공개 셸 명령 · 숨긴 기본 보기 모두 안 될 때 | 멈추고 앱 자체 기록 (FR-03 변경) 여부 질문 (NFR Design Q4-A) |

## 8. Phase E - 병합 2 · 검사 · 문서 · 검증 (단독)

- [x] **Step O21: 병합 · 빌드 · 검사** - 대상: US-33 · AC-04-5 · AC-33-4, NFR-17. 트랙 C1 · C2 · D 병합 (트랙이 남긴 "연결 줄 추가 필요" 목록 반영), `cargo build --workspace` (debug · release), `cargo test --workspace`, `tools/check.ps1` (파일 API 금지 · fileop 모듈 규칙 · 한글 리터럴 · 키 표 중복 · 문자열 전수) 통과, GitHub Actions CI 는 push 요청 시 확인
- [x] **Step O22: README** - 대상: US-04 ~ US-09 (문서). 수정 `README.md`: 명령 모음 파일 조작, 실행 취소 = Windows 셸 기록 (탐색기 · 다른 창과 공유), 휴지통 확인 = Windows 설정, 창을 닫아도 작업 중이면 끝날 때까지 프로세스 유지, breadcrumb 드롭 = 로컬만 (네트워크는 기본 보기), `tools/measure-ops.ps1` 사용법
- [x] **Step O23: 화면 · 진입점 요약** - 대상: US-04 ~ US-09 · US-33 (문서) → `aidlc-docs/construction/file-operations/code/ui-summary.md` (C1 · C2: `win/app.rs` 연결 위치, 실측 결과 (Ctrl+Shift+N · 폴더 열기 가로채기 범위 · 트리 기본 기능 · 진행률 창 부모 · `UndoMethod`)), `app-summary.md` (`--measure-ops` · 스크립트 · 검사 규칙 · 검증 메뉴)
- [x] **Step O24: 통합 검증 (GUI 1회 + 측정 1회) · 검증 보고서** ⚠ - 대상: U3 전체 AC (9절), NFR-01 ~ 04 · 06 ~ 08 · 10 ~ 13 · 15 · 16 → `aidlc-docs/construction/file-operations/verification-report.md`
  - ⚠ 실행 전 사용자에게 한 번에 알림 (7절 결정 2 ~ 4): 시험 폴더 (`%TEMP%\winder-verify\`) 의 실제 조작이 세션 실행 취소 기록에 들어감, 클립보드 내용이 바뀜, 휴지통에 시험 파일이 들어갔다 복원 · 삭제됨, 약 10GB 시험 파일 생성 후 삭제
  - 자동 (1회씩): debug `--verify` (확장 검증), `tools/measure-startup.ps1` (NFR-01 회귀), `tools/measure-folder.ps1 navigate · idle` (NFR-02 · 04 회귀), `tools/measure-ops.ps1` 시나리오 5개 각 1회 실행 (10회 반복 대신 1회 실행 안에서 스크립트가 정한 반복만)
  - GUI 통합 실행 1회 (AI 가 조작 · 화면 확인): 버튼 7개 · 붙여넣기 활성 · 새 폴더 편집 · 이름 금지 문자 (시험 패널) · 메뉴 앱 동사 · breadcrumb 드롭 (로컬 · 원격 효과 없음) · 창 닫기 중 복사 (숨김 → 종료) · 클립보드 왕복 (탐색기에 붙여넣기)
  - 사용자 확인 목록 (실제 키 입력 · 눈, 사용자가 직접): **M-06** (명령 모음 삭제 → 기본 보기 Ctrl+Z → 원위치), **M-08** (같은 세션 탐색기 창 Ctrl+Z, 결과 기록), **M-09** (Winder 재시작 뒤 Ctrl+Z, 결과 기록), **건수** (시험 파일 이름 바꾸기 30회 → Ctrl+Z 반복, 되돌린 횟수 기록), Shift+Delete 영구 삭제 확인 대화상자 (AC-05-2), 충돌 대화상자 (AC-04-3), 다른 앱 (메일 · 편집기) 으로 드래그 (AC-09-1), 일부 실패 (사용 중 파일 섞인 이동 → 건너뛰기) · 큰 복사 취소 (NFR-11), 내레이터 버튼 이름 · 배율 변경 (NFR-15)
  - 결과로 FR-03 기록 범위 · 건수 문구 제안 (requirements 반영은 사용자 확인 뒤)

## 9. 스토리 · AC 추적

| AC | Step |
| --- | --- |
| AC-04-1 | O1, O3, O7, O8, O13, O24 |
| AC-04-2 | O3, O7, O8, O13, O24 |
| AC-04-3 | O1, O4, O7, O24 |
| AC-04-4 | O8, O9, O13, O24 |
| AC-04-5 | O1, O4, O5, O7, O11, O21 |
| AC-05-1 | O1, O4, O7 (BR-F-50 수정), O9, O24 |
| AC-05-2 | O1, O3, O4, O7, O24 |
| AC-05-3 | O7, O24 |
| AC-06-1 | O3, O13, O16, O24 |
| AC-06-2 | O1, O4, O5, O16, O24 |
| AC-06-3 | O3, O7, O9, O13, O24 |
| AC-07-1 | O2, O3, O7, O13, O18, O20, O24 (M-06) |
| AC-07-2 | O2, O3, O4, O24 |
| AC-08-1 | O8, O9, O16, O24 |
| AC-08-2 | O8, O13, O15, O24 |
| AC-08-3 | O3, O13, O16, O24 |
| AC-08-4 | O8, O16, O20, O24 |
| AC-09-1 | O8, O17, O24 |
| AC-09-2 | O8, O17, O24 |
| AC-09-3 | O8, O17, O24 |
| AC-12-2 (U2 이관) | O11, O19, O24 |
| AC-33-2 (회귀) | O19, O24 |
| AC-33-4 (회귀) | O11, O21 |

- 미반영 AC = 없음

## 10. 예상 규모

- 24 Step (A0 2, A 4, B 4, T 1, C0 1, C1 3, C2 3, D 2, E 4). 병렬 구간 2개 (A ∥ B ∥ T, C1 ∥ C2 ∥ D)
- 신규 소스 12개: core 2 (`fileop` · `undo`), shell 4 (`fileop` · `clipboard` · `dragdrop` · `keepalive`), ui 4 (`win/app/ops` · `win/app/shell_ui` · `win/app/ops_measure` · `win/undo_view`), app 1 (`measure/ops`), tools 1 (`measure-ops.ps1`)
- 수정 소스 약 34개: core 7 (`state` · `task` · `keymap` · `recycle` · `lib` · `strings/mod` · `strings/ko`), shell 7 (`task/file_ops` · `recycle` · `menu` · `shell_tasks` · `probe` · `lib` · `Cargo.toml`), ui 14 (`win/app` · `ids` · `layout` · `keys` · `crumbs` · `win/mod` · `win/toolbar` · `win/explorer` · `win/status` · `win/column` · `win/tree` · `win/address` · `win/probe` · `Cargo.toml`), app 4 (`launch` · `measure` · `verify/screen` · `verify/system`), `tools/check.ps1`, `README.md`
- 시험: 신규 8개 (core `fileop` · `undo` · `fileop_prop` · `ops_prop`, shell `fileop` · `clipboard` · `dragdrop` · `keepalive`), 수정 약 11개 (core `state` · `keymap` · `strings` · `recycle` · `task` · `common/mod`, shell `recycle` · `shell_tasks`, ui `ids` · `layout` · `crumbs` · `keys`)
- 문서 5개: `file-operations/code/` 요약 4개 (core · shell · ui · app) + `file-operations/verification-report.md`
- 조건부: O13 Ctrl+Shift+N Winder 처리 (기본 처리 안 될 때), O16 · O17 트리 연결 (기본 기능 없을 때), LC-27 클립보드 전용 스레드 (O24 측정 50ms 초과 시, 그때 계획 수정 승인)

## 11. Build and Test 로 넘기는 항목

| 항목 | 이유 |
| --- | --- |
| 실행 취소 기록 재확인 (탐색기 재시작 후 · 다른 Winder 창) | O24 는 1회 기록, 재현성 확인 |
| 실제 네트워크 드라이브 · 응답 없는 서버 | 이 PC 에 매핑 드라이브가 없으면 breadcrumb 드롭 제외 · 기본 보기 네트워크 드롭 · 원격 조작 격리 (NFR-06) 를 실제 장치로 |
| 셸 참조 30분 Warn | O24 에서 30분 대기는 하지 않음 (판정 로직은 P-03 시험), 실환경 장시간 확인 |
| 대용량 실사용 복사 · 8건 넘는 동시 조작 | O24 는 시나리오 1회, 반복 측정 · 편차는 Build and Test |
| 로그오프 · Windows 종료 중 숨김 프로세스 | 막지 않음 (Windows 처리) 확인 |
| 재부팅 직후 콜드 스타트 (NFR-01) | U1 · U2 와 같음 |
| U1 · U2 에서 넘긴 항목 | 각 계획 그대로 (트리 클릭 자동화, USB 분리, 색인 실검색 등) |

## 12. 점검 (Code Generation 계획 CG-1 ~ CG-3)

| 항목 | 결과 |
| --- | --- |
| CG-1 Step 마다 대상 스토리 · AC | 통과: O1 ~ O24 모두 "대상" 에 스토리 (문서 Step 은 대상 스토리) 와 AC · BR 기재. U3 AC 20개 + U2 이관 AC-12-2 + 회귀 AC-33-2 · 4 가 모두 9절 표에서 1개 이상 Step 에 있음 |
| CG-2 코드 경로 | 통과: 코드 · 도구 경로는 모두 `crates/` · `tools/` · `README.md` (workspace 루트 기준), `aidlc-docs/` 에는 문서만 (요약 4개 · 검증 보고서) |
| CG-3 단위 시험 Step | 통과: O4 (core 예시), O5 (core 속성 P-01 ~ P-05), O9 (shell), O15 (ui C1), O17 · O18 (ui C2 `crumbs` · `keys`), O11 · O21 (소스 검사) |

## 승인 기록

- 2026-12-08T12:49:26Z 사용자 승인: 계획 전체 + 7절 결정 5건 모두 기본값 (1 track 브랜치 로컬 커밋 · push 없음, 2 자동 시험은 실행 취소 기록 없는 시험 옵션, 3 클립보드 · 휴지통 실제 확인은 O24 1회 사전 안내, 4 약 10GB 시험 파일 O24 1회 사전 안내 후 삭제, 5 기본 보기 외 실행 취소 대안 모두 실패 시 멈추고 질문)
