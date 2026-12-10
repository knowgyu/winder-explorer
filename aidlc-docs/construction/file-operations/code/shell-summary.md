# 시스템 연동 계층 요약 - U3 file-operations (`winder-shell`)

- 계획 Step O7 ~ O10 결과 (`aidlc-docs/construction/plans/file-operations-code-generation-plan.md` 4절 Phase B)
- 진행 방식: Phase A (`winder-core`) · Phase T (도구) 와 별도 git worktree (`u3-shell` 브랜치) 에서 병렬 진행. 기준점 = Phase A0 (O1 · O2) 커밋. A0 가 선언한 shell 공개 함수 시그니처 (`fileop` · `clipboard` · `dragdrop` · `keepalive`) 를 그대로 채움. `winder-core` · `winder-ui` · `winder-app` 은 바꾸지 않음
- 기준: business-rules (BR-O-03 ~ 13 · 24 ~ 28 · 30 · 31 · 33 ~ 38, BR-F-50 수정), nfr-design (LC-24 ~ 30, 2절 흐름), tech-stack-decisions 2절, U1 · U2 `shell-summary.md`
- `unsafe` 는 셸 · COM 호출 경계에만, 블록마다 `// SAFETY:` 주석. `IFileOperation` 은 머리에 `check:fileop-module` · `check:worker-module` 이 있는 모듈 (`fileop.rs` · `recycle.rs`) 에만
- 모든 `#[implement]` 타입 (`OpSink`, `SurfaceDropTarget`) 은 `Send + Sync` (windows-core 0.101 요구). 스레드 이동 불가 인터페이스는 `UiThreadCell` (만든 스레드에서만 꺼냄) 에 둠. 프로세스 참조 객체는 참조 수를 봐야 해 `#[implement]` 대신 `IUnknown` 표를 손으로 만듦 (원자적 값만 사용)

- 최종 상태 (main 병합 · O21 정리 뒤): 5절 인계는 모두 처리 (결과 열). `MenuOutcome::Rename` 삭제, 시작 전 실패 문맥의 `check:diagnostic-context` 표시 6줄 삭제 (`not_started` 를 진단 호출 목록에 추가). 기본 보기 밖 실행 취소 (O18 `ShellCommand`) 는 화면 계층 `win/undo_view.rs` 가 셸 명령 처리기 (`IExplorerCommand`) 로 실행하며 이 crate 에는 실행 취소 모듈이 없음 (`ui-summary.md` 8절)

## 1. 모듈 (수정 · 신규)

| 모듈 | 구분 | 주요 타입 · 함수 | 내용 | Step | 실행 스레드 |
| --- | --- | --- | --- | --- | --- |
| `fileop` (작업 · 조작 모듈) | 채움 | `run(owner, request, ctx)`, `run_with(.., RunOptions)`, `RunOptions { undo_record }` · `TEST_NO_UNDO`, `delete_confirm()`, `win_flags(OpFlags, RunOptions)`, `operation_flags(kind, confirm, options)`, crate 내부 `PreparedOp` · `OpSink` (LC-25) · `PostReport` · `is_user_cancel` · `fs_path` | LC-24 실행기: 복사 · 이동 · 영구 삭제 · 이름 바꾸기 · 새 폴더 (`IFileOperation`), 붙여넣기 (클립보드 → 셸 드롭 처리), 휴지통 = `recycle` 위임, 시작 전 실패 = `not_started`, 완료 Info 로그 | O7 | 조작 스레드 (STA + OLE) |
| `task/file_ops.rs` | 수정 (대체) | `FileOpThreads { new, submit, running, shutdown }` (U1 `FileOpQueue` 대체) | 조작마다 STA (OLE) 스레드 1개 생성 · 끝나면 종료, 동시 실행, 8건 초과 Warn, 종료 뒤 제출 = `Cancelled` | O7 | 조작 스레드 |
| `task/mod.rs` · `task/pool.rs` | 수정 | `RunnerStats.file_ops_queued` → `file_ops_running` | `TaskRunner` 가 `Op(n)` 을 `FileOpThreads` 로 보냄 | O7 | - |
| `recycle` | 수정 | `recycle_items` (시그니처 그대로), `recycle_items_with(.., RunOptions)` | **BR-F-50 수정**: 플래그 = `flags_for(Recycle, delete_confirm())` 변환 (`FOF_NOCONFIRMATION` 은 Windows 설정이 꺼졌을 때만, `FOF_WANTNUKEWARNING` 항상). 진행 알림 = `fileop::OpSink` 공유 (U1 `DeleteSink` 삭제), 사용자 취소 = `Cancelled` | O7 | 조작 스레드 |
| `clipboard` | 채움 | `create_data_object(items, intent)`, `preferred_effect(data)`, `has_file_formats(data)`, `set_clipboard`, `flush_clipboard`, `clipboard_state`, crate 내부 `drop_effect` · `win_effect` | LC-27: `SHCreateDataObject` (같은 상위 = 그 폴더 기준, 섞임 = 바탕 화면 기준 절대 PIDL) + "Preferred DropEffect" (`GlobalAlloc` DWORD, `SetData` 소유 이전) | O8 | UI 스레드 (데이터 객체는 아무 OLE 스레드) |
| `dragdrop` | 채움 | `register_drop_target` → `DropRegistration` (Drop = `RevokeDragDrop`), `drop_target(owner, resolver) -> IDropTarget`, `begin_drag`, `shell_target_lookups()`, crate 내부 `folder_drop_target` | LC-28 · 29: 좌표 → `DropResolver` → `Blocked` · `Nothing` = 효과 없음 (셸 호출 없음), `Folder` = 셸 드롭 처리 1회 얻어 위임, 자리 바뀜 = 떠남 + 새로 얻음. 진입점 = `guard_callback`, 효과 출력은 먼저 "없음" | O8 | UI 스레드 |
| `keepalive` | 채움 | `ProcessRef::register(on_change)` · `count()` · Drop (`SHSetInstanceExplorer(None)`), `shell_refs()` | LC-26: 손으로 만든 `IUnknown` (`IAgileObject` 응답), 참조 수 = 전체 - 등록 직후 값, 변화마다 콜백 (경계 안) + 전역 값 | O8 | 등록 = UI 스레드, 참조 · 콜백 = 아무 스레드 |
| `menu` | 수정 | `MenuOutcome::App(AppVerb)`, `ContextMenu::app_verb(verb)` · `invoke_verb(owner, verb)`, `show_properties(owner, &PropertiesTarget)` | 앱 처리 동사 판별 (2.4), 속성 창 (항목 1개 · 폴더 = `properties` 동사, 여러 개 = `SHMultiFileProperties`) | O8 | UI 스레드 |
| `shell_tasks` | 수정 | `folder_caps(location) -> FolderCaps`, `Describe` 결과에 연결 | `SFGAO_FILESYSTEM` · `SFGAO_DROPTARGET` (실패 = 기본값) | O8 | 작업 스레드 |
| `probe` | 수정 (debug) | `OpPanicSite { ProgressSink, DropTarget }` · `ALL` · `name` · `marker`, `arm_op_panic`, `fire_op_panic` | U3 패닉 주입 지점 (U1 · U2 `PanicSite` 와 같은 슬롯, `disarm_panic` 공용) | O7 · O8 | - |
| `lib.rs` · `Cargo.toml` | 수정 | 모듈 표, feature 2개 (6절) | | O7 · O8 | - |

## 2. 기능별 동작

### 2.1 조작 실행 (`fileop::run`, LC-24, BR-O-03 ~ 07 · 33 · 35 · 36)

1. `TaskRunner::submit(Op(n))` → `FileOpThreads::submit` → 새 스레드 `winder-fileop-<n>` → `ComApartment::ole()` → U1 작업 경계 (`execute`: 패닉 = `Failed(Panic)`, 실패 로그) → `ShellTaskHandler` → `fileop::run(주 창, 요청, ctx)` → 결과 LC-04 → 스레드 끝
2. 종류별 갈래

| 종류 | 처리 | 결과 |
| --- | --- | --- |
| 복사 · 이동 | 원본 확인 → 대상 폴더 확인 → `CopyItem` · `MoveItem` (항목마다) | `Done { created = Post*Item 새 항목 }` |
| 영구 삭제 | `DeleteItem` (확인 생략 없음 = 항상 Windows 확인, 실행 취소 기록 없음) | `Done { created = [] }` |
| 이름 바꾸기 | 항목 1개 `RenameItem` (2개 이상 = `Unsupported`) | `Done { created = [새 이름 항목] }` |
| 새 폴더 | `NewItem(대상, 디렉터리, StrKey::NewFolderName)` + `FOF_RENAMEONCOLLISION` | `Done { created = ["새 폴더" 또는 "새 폴더 (2)"] }` |
| 휴지통 | `recycle::recycle_items_with` | `Recycled(기록)` |
| 붙여넣기 | 2.2 | `Done { created = [] }` (셸 위임) |

3. 플래그 = core `flags_for(kind, DeleteConfirm)` → `win_flags` (변환만, BR-O-06). `FOF_SILENT` · `FOF_NOERRORUI` 는 표에 없음. 휴지통 확인 설정 (`delete_confirm`) 은 휴지통 삭제 때 조작마다 읽음 (`SHGetSetSettings(SSF_NOCONFIRMRECYCLE)`, `SHELLSTATE` 비트 2, 읽기만)
4. 결과 판정: 성공 보고 0건 + `PerformOperations` 오류 = 사용자 취소 (`COPYENGINE_E_USER_CANCELLED` · `ERROR_CANCELLED`) 면 `Cancelled`, 아니면 `Shell` 오류. 성공 보고 0건 + 중단 = `Cancelled`. 그 밖 = `Done { aborted = 중단 또는 일부 오류 }`
5. 시작 전 실패 (`not_started` = `NotFound`, 배너 `OpNotStarted` 대상): 원본 파일 시스템 경로가 없음, 대상 위치 없음 · 대상 폴더 경로가 없음, 항목 없음, 클립보드에 파일 형식 없음, 대상이 붙여넣기를 받지 않음
6. 로그: 완료 = Info 1줄 (종류 · 요청 항목 수 · 결과 항목 수 · 중단 · ms), 실패 = U1 작업 경계가 수준별 기록 (취소 = 기록 안 함)

### 2.2 붙여넣기 (BR-O-09)

1. 대상 폴더 확인 → 이 조작 스레드에서 `OleGetClipboard` (UI 스레드 객체를 넘기지 않음, nfr-design 3절)
2. 파일 형식 (`Shell IDList Array` · `CF_HDROP`) 없으면 시작 전 실패
3. 효과 = "Preferred DropEffect" (잘라내기 = 이동), 없으면 복사 (탐색기 붙여넣기와 같음)
4. 대상 폴더 셸 드롭 처리 (`folder_drop_target`: 상위 `GetUIObjectOf(IDropTarget)`, 바탕 화면 = `CreateViewObject`) 에 `DragEnter` → 효과 없음이면 `DragLeave` + 시작 전 실패, 아니면 `Drop` (잘라내기 뒤처리 · 충돌 · 진행률 = 셸)
5. 셸 파일 시스템 드롭 처리는 복사를 뒤처리 스레드에서 하며 이 스레드의 클립보드 데이터 객체를 부를 수 있어, 셸 프로세스 참조 (`keepalive::shell_refs`) 가 0 이 될 때까지 메시지를 처리하며 스레드를 유지 (프로세스 참조 미등록 = 바로 끝). 그동안 `ActiveOps.winder` 에 남아 상태 표시줄 작업 수에 포함됨

### 2.3 진행 알림 (`OpSink`, LC-25)

- `PostCopyItem` · `PostMoveItem` · `PostRenameItem` · `PostNewItem` · `PostDeleteItem` 만 기록 (원본 경로 · HRESULT · 새 항목 PIDL · 새 항목 경로). 빌린 인터페이스는 보관하지 않음
- 진입점 = `catch_panic`: 패닉 = 경계가 Error 1줄, 그 밖 오류 = Warn, 둘 다 `S_OK` 반환 (조작 계속). debug 패닉 주입 = `OpPanicSite::ProgressSink`
- 휴지통 삭제도 같은 수신 개체 (`created_path` = 휴지통 안 `$R...` 경로 → `RecycledRecord`)

### 2.4 메뉴 앱 처리 동사 (`menu`, BR-O-24 ~ 28)

| 동사 (대소문자 무시) | 조건 | 결과 |
| --- | --- | --- |
| `rename` | 항목 메뉴 | `App(Rename(첫 항목))` |
| `NewFolder` (`CMDSTR_NEWFOLDERA`) | 빈 공간 메뉴 | `App(NewFolder(폴더 Location, 이름 = 표시 이름))` |
| `open` | 항목 1개 + 폴더 · zip (`SFGAO_FOLDER`) 또는 폴더를 가리키는 바로 가기 (`BHID_LinkTargetItem`) | `App(OpenFolder(항목 또는 대상))`. 파일 · 여러 항목 = 셸 실행 |
| `opennewwindow` | 항목 1개 | `App(OpenInNewWindow(폴더 또는 대상))` |
| `openfilelocation` | 항목 1개 | `App(OpenFileLocation(바로 가기 = 대상, 그 밖 = 항목))` |
| 그 밖 | - | 셸 실행 → `Invoked { verb }` |

- `MenuOutcome` = `Dismissed` · `Invoked { verb }` · `App(AppVerb)`. U1 · U2 의 `Rename` 변형은 O21 에서 삭제 (이름 바꾸기 = `App(Rename)`)
- 확장 오류 · 패닉 = `guard` 가 기록하고 `Err` (메뉴 닫힘, 앱 유지, AC-08-4)

### 2.5 드롭 대상 · 드래그 시작 (`dragdrop`, BR-O-30 ~ 32)

- 들어옴 · 이동 · 놓기마다 `resolver.resolve(점)`. 같은 `DropSite` = 얻어 둔 셸 드롭 처리에 `DragOver`, 다른 자리 = 이전 자리 `DragLeave` → 새 폴더 셸 드롭 처리 얻기 (`shell_target_lookups` +1) → `DragEnter`
- `Blocked` · `Nothing` = 효과 없음, 셸 호출 없음 (core `drop_allowed` 판정은 화면 계층 resolver 몫)
- 놓기 = 위임 중인 셸 드롭 처리에 드래그 원본의 허용 효과로 `Drop` (효과 = Windows), 끝나면 `resolver.finished(Some(효과))`. 떠남 = `finished(None)`
- `begin_drag(owner, items)` = 데이터 객체 (효과 없음) + `SHDoDragDrop(복사 · 이동 · 바로 가기 허용)` → 결과 효과 (로그용)

## 3. 업무 규칙 · AC · LC 대응

| 규칙 · AC | 반영 위치 |
| --- | --- |
| BR-O-03 · AC-04-5 | 파일 조작 = `IFileOperation` · 셸 드롭 처리만 (`fileop` · `recycle`), 자체 복사 · 이동 · 삭제 없음 |
| BR-O-04 | `PreparedOp::new(owner)` = `SetOwnerWindow(주 창)`, 붙여넣기 · 드롭 처리 소유 창 |
| BR-O-05 ~ 07 · P-01 | `win_flags` (변환만), 시험 `windows_flags_follow_the_core_table` |
| BR-O-08 · 10 · AC-04-4 | `clipboard` (데이터 객체 · Preferred DropEffect · 형식 조회) |
| BR-O-09 | `fileop::paste` |
| BR-O-11 · BR-F-50 수정 · AC-05-1 | `delete_confirm` + `recycle_items_with` |
| BR-O-12 · AC-05-2 | 영구 삭제 플래그 0 (항상 확인) |
| BR-O-13 · AC-05-3 | `FOF_WANTNUKEWARNING` (휴지통 삭제) |
| BR-O-17 · AC-06-3 | 새 폴더 이름 = 문자열 표, 충돌 = Windows 번호, `FolderCaps.file_system` |
| BR-O-24 ~ 28 · AC-08-1 ~ 4 | `menu` (2.4, `show_properties`) |
| BR-O-30 ~ 32 · AC-09-1 ~ 3 | `dragdrop` |
| BR-O-33 · BR-F-38 변경 | `FileOpThreads` |
| BR-O-35 · 36 | 시작 전 실패 = `not_started`, `Done.created` |
| BR-O-37 · 38 | `keepalive` |
| LC-24 · 25 · 26 · 27 · 28 · 29 · 30 | `fileop` · `OpSink` · `keepalive` · `clipboard` · `dragdrop` (대상 · 시작) · `menu` |
| NFR-08 | 진행 알림 · 드롭 대상 · 참조 수 콜백 = 경계 안, 패닉 주입 시험 |
| NFR-11 | 일부 실패 · 취소 = Windows 대화상자, 결과 `aborted` |

## 4. 시험 (O9)

- 자동 시험은 실행 취소 기록 없이 (`RunOptions::TEST_NO_UNDO`), 이 시험이 만든 `%TEMP%\winder-test\...` 폴더에서만 (끝나면 지우고, 비었으면 `winder-test` 도 지움). 시스템 클립보드 · 휴지통 · 레지스트리 · 네트워크 · GUI 없음. 영구 삭제 · 휴지통 삭제 · 붙여넣기 실행 없음

| 파일 | 구분 | 시험 수 | 내용 |
| --- | --- | --- | --- |
| `tests/fileop.rs` | 신규 | 8 | 플래그 표 변환, 복사 (원본 유지 · `created`), 이동, 이름 바꾸기 (한글 이름), 새 폴더 2회 ("새 폴더" · "새 폴더 (2)"), 시작 전 실패 4종, 진행 알림 패닉 주입 (debug: 조작 완료 · 보고 1건만 빠짐), 조작 스레드 실행기로 실행 후 스레드 0개 |
| `tests/clipboard.rs` | 신규 | 3 (+1 ignore) | 형식 (셸 항목 목록 · `CF_HDROP`, 다른 폴더 섞임 포함), Preferred DropEffect (복사 · 잘라내기 · 없음), 빈 · 잘못된 항목 거부. `#[ignore]` = 실제 클립보드 왕복 (O24) |
| `tests/dragdrop.rs` | 신규 | 3 | 제외 · 대상 없음 = 효과 없음 + 셸 호출 0건, 허용 폴더 = 1회 얻어 위임 · 제외 자리로 옮기면 효과 없음, 들어옴 패닉 주입 (debug) 뒤 다음 드래그 정상. 놓기 없음 |
| `tests/keepalive.rs` | 신규 | 1 | 실제 등록 → `SHGetInstanceExplorer` 로 참조 (다른 스레드 포함) → 참조 수 · 콜백 · 전역 값 → 해제 뒤 알림 없음 |
| `tests/recycle.rs` | 수정 | +1 | 확인 설정 읽기, `FOF_NOCONFIRMATION` 은 설정 꺼짐일 때만 |
| `tests/shell_tasks.rs` | 수정 | +1, 보강 2 | `folder_caps` (내 PC · zip · 잘못된 식별자), `Describe` 결과 `FolderCaps`, 메뉴 앱 동사 판별 (띄우지 않음) |
| `tests/task_runner.rs` | 수정 | 9 (+1) | 직렬 순서 시험 → 조작별 스레드 (순서 무관 · 빠짐 없음 · 패닉 격리 · 끝난 뒤 0개), 막힌 조작이 다음 조작을 막지 않음, 종료 뒤 제출 = `Cancelled` |

- `winder-shell` 합계: 77 통과, 3 무시 (U1 휴지통 왕복 · U2 표시 옵션 쓰기 · U3 클립보드 왕복)

## 5. 다른 트랙에 넘기는 것 (결과 = main 병합 · O21 기준)

| 대상 | 내용 | 결과 |
| --- | --- | --- |
| C1 (`win/app/ops.rs`) | `clipboard::set_clipboard` · `flush_clipboard` · `clipboard_state` (UI 스레드, OLE), `menu::show_properties(hwnd, &PropertiesTarget)`, `keepalive::ProcessRef::register(Arc<dyn Fn(u32)>)` (콜백 → `PostMessage(WM_APP_REFS)`), 숨김 상태 `ShellTaskHandler::set_owner(None)` 여부 (BR-O-04) | 모두 연결. BR-O-04 = 부모 유지 (`set_owner` 안 함), 진행률 창 표시는 O24 확인 |
| C2 (`win/column.rs` · `win/app/shell_ui.rs`) | 메뉴 결과 `MenuOutcome::App(AppVerb)` 처리, `MenuOutcome::Rename` 갈래 정리, 드롭 = `register_drop_target(hwnd, Arc<dyn DropResolver>)` (`drop_allowed` + `state.drives` 로 `Blocked`), `begin_drag(hwnd, items)` | 모두 연결 (breadcrumb 드롭 대상 · 칼럼뷰 끌기). `Rename` 변형 O21 삭제 |
| D (`verify`) | `probe::OpPanicSite` (`ProgressSink` · `DropTarget`) + `arm_op_panic`, `RunnerStats.file_ops_running`, `dragdrop::shell_target_lookups()` | 모두 사용 (TV-03 · TV-06 (4) · `op_threads` 측정, `app-summary.md`) |
| A (core 시험) | `ui_strings.rs` `DIAGNOSTIC_CALLS` 에 `not_started` 추가 뒤 `fileop.rs` 의 `check:diagnostic-context` 표시 6곳 삭제 | O21 처리 |

## 6. 의존성 · 빌드

- 새 crate 없음. `windows` feature 추가 2개: `Win32_System_DataExchange` (`RegisterClipboardFormatW` · `IsClipboardFormatAvailable`), `Win32_System_Memory` (`GlobalAlloc` · `GlobalLock` · `GlobalUnlock`)
- `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · test · 소스 검사)

## 7. 설계 판단 · 한계

| 항목 | 판단 |
| --- | --- |
| 조작 스레드 아파트 | 모든 조작 스레드 = OLE 초기화 (붙여넣기 `OleGetClipboard` · 셸 드롭 처리 때문, 다른 조작에도 해 없음) |
| 붙여넣기 스레드 유지 | 셸 프로세스 참조가 0 이 될 때까지 (2.2 5). 기본 보기의 다른 셸 작업이 진행 중이면 그 작업이 끝날 때까지 같이 남음 (닫기 판정은 어차피 둘 다 0 이어야 종료) |
| 원본 · 대상 존재 확인 | 파일 시스템 경로가 있는 항목만 (`try_exists` · `is_dir`). 가상 항목은 셸이 판정 (그때 실패는 Windows 대화상자 · `Shell` 오류) |
| 이름 바꾸기 여러 항목 | `RenameItem` 은 1개만 (`Unsupported`). 여러 항목 이름 바꾸기는 기본 보기 기본 기능 (BR-O-14) |
| 열기 바로 가기 | `SFGAO_LINK` 면 `BHID_LinkTargetItem` 으로 대상을 구해 대상이 폴더일 때만 `OpenFolder(대상)` (대상 없음 · 파일 = 셸 실행), 아니면 `SFGAO_FOLDER` 로 판정. 실제 폴더 바로 가기 · `.lnk` 동작은 O24 수동 확인 대상 |
| 자동 시험 범위 | 영구 삭제 확인 · 충돌 대화상자 · 붙여넣기 · 실제 드롭 · 클립보드 왕복 · 휴지통 실삭제는 GUI · 사용자 상태가 필요해 O24 수동 |
| `delete_confirm` 반환형 | A0 시그니처 (`AppResult`) 유지, 현재 실패 경로 없음 |

## 8. O24 결함 수정 (D-2, 2026-12-08T15:42Z)

| 항목 | 내용 |
| --- | --- |
| `DropResolver::submit_drop` (새 기본 메서드) | 놓기를 Winder 조작으로 받을지 (기본 = `false` = 예전처럼 셸 위임) |
| `SurfaceDropTarget::Drop` | 놓는 자리에서 Windows 효과를 다시 받음 (같은 자리 = 셸 드롭 처리 `DragOver`, 드래그 중 마우스 단추 기억 = `DragState.buttons`). 왼쪽 단추 · 효과 복사 · 이동 · `clipboard::file_system_items` 가 `Some` · 판별기가 받으면 셸 드롭 처리에 `DragLeave` 만 보내고 돌아감 (복사 = 원본에 `DROPEFFECT_COPY`, 이동 = `DROPEFFECT_NONE`: Winder 가 옮기므로 원본이 지우지 않게). 그 밖 = 셸 `Drop` 위임 (오른쪽 드래그 메뉴 · 바로 가기 · 가상 항목) |
| `clipboard::file_system_items` | 셸 항목 목록 (`CIDA`) 을 직접 읽어 상위 폴더 + 상대 PIDL → 절대 PIDL, 상위 폴더 `GetAttributesOf` 1번으로 모두 `SFGAO_FILESYSTEM` 인지 확인. `SHCreateShellItemArrayFromDataObject` 는 이 PC (26300) 에서 `SHCreateDataObject` 객체에 `DV_E_FORMATETC` 라 쓰지 않음 |
| 시험 | `tests/dragdrop.rs` Ctrl 놓기 = 복사 넘김 · 셸 복사 없음, Shift 놓기 = 이동 넘김 · 원본 효과 없음 · 파일 그대로. `tests/clipboard.rs` 데이터 객체 항목 읽기 (데이터 객체 시험은 차례로 실행: 병렬로 만들면 가끔 빈 객체, 20회 중 4회) |
| 발견 (수정 안 함) | `create_data_object` 의 다른 폴더 항목 갈래 (바탕 화면 기준 절대 PIDL) 는 형식이 빈 데이터 객체를 만든다 (`QueryGetData` = `S_FALSE`). 기존 시험 `has_format` · `has_file_formats` 는 `is_ok()` 라 `S_FALSE` 를 있음으로 봐 드러나지 않음. Winder 화면 여러 폴더 선택 (U4 칼럼뷰 · 검색 결과) 의 복사 · 드래그에 영향 가능 |
