# 비즈니스 로직 요약 - U3 file-operations (`winder-core`)

- 범위: 계획 Phase A, Step O3 (`reduce` · 키 표) · O4 (예시 기반 시험) · O5 (속성 기반 시험) · O6 (이 문서). 공개 API 골격 (O1 · O2) 은 Phase A0, 작성 2026-12-08
- 작업 방식: git worktree `u3-core` (브랜치 `u3-core`, 기준 main `3c8caba`) 에서 Phase B (`winder-shell`) · Phase T (`tools`) 와 병렬 진행, 병합은 사람이 함
- crate 성격 그대로: 순수 로직, 표준 라이브러리만 (새 crate 없음, dev = `proptest` 1.12), Windows 의존 없음, `#![forbid(unsafe_code)]`
- 시험: `cargo test -p winder-core` = 소스 안 단위 시험 58 + 예시 기반 302 + 속성 기반 47 (무시 0개). A0 대비 예시 +33 · 속성 +6 · 단위 0. `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 전체 시험 · 소스 검사 · 한글 리터럴 검사)
- 속성 시험 검증: P-03 (종료 1회 판정 제거) · P-05 (이동 중 판정 제거) 를 일부러 깨뜨린 변이에서 두 속성 모두 실패 확인 후 원복 (빈 속성 아님)
- 최종 상태 (main 병합 · O21 정리 뒤): 6절 미결은 모두 처리 (결과 열). O18 실측으로 `NON_VIEW_UNDO_METHOD` = `ShellCommand` 확정 (기본 보기 밖 `ForwardUndo` · `UndoNonView` 모두 화면 계층이 셸 명령 `Windows.undo` · `Windows.redo` 로 실행, `ui-summary.md` 8절). O21 에서 쓰지 않는 `StrKey::Recycled` · `RecycleFailed` · `ColumnInvalidChars` 와 `recycle::recycled_message` 삭제

## 1. 모듈 · 공개 API (U3 O3 추가 · 변경분)

| 모듈 | 공개 API | 역할 | BR |
| --- | --- | --- | --- |
| `state` (`reduce`) | A0 의 새 `Command` 13개 · `Effect` 10개 처리 채움 (2절), `RecycleRequested` = `FileOpRequested(Recycle)` 별칭 (출처 = 활성 pane · 명령 모음) | 흐름 1 ~ 9 | BR-O-02 · 09 · 10 · 12 · 14 ~ 18 · 20 · 23 · 26 · 27 · 34 ~ 39 · 42 |
| `state` (추가) | `PaneModel::caps_at(&Location) -> FolderCaps` · `PaneModel::folder_caps()` (지금 위치 능력, 모르면 기본값), `WindowState::shell_ref_warned()` (30분 Warn 판정 여부) | 버튼 활성 입력 · 닫는 중 Warn 신호 | BR-O-10 · 17 · 42, LC-26 |
| `state` (변경) | `Command::MenuAppVerb(PaneId, AppVerb)` → `MenuAppVerb(OpOrigin, AppVerb)` (5절 1) | 메뉴 동사의 출처 화면 | BR-O-14 · 15 · 17 · 26 |
| `state` (비공개) | `WindowState` 비공개 필드 `op_records` (조작별 출처 · 대상 폴더), `exit_sent`, `ref_warned` | 조작 뒤 선택 · 종료 1회 · Warn 1회 | BR-O-36 · 37, P-03 · P-05 |
| `keymap` | `KeyCode::MENU` (= `Other(0x5D)`, 메뉴 키), `default_keymap` 에 U3 줄 추가 (3절) | BR-O-39 키 표 | BR-O-39 |
| `task` | 문서만 수정 (`Op(n)` = 조작마다 전용 STA 스레드, BR-O-33) | - | BR-O-33 |
| A0 그대로 | `fileop` (`flags_for` · `check_name` · `command_states` · `drop_allowed` · `is_not_started` 등), `undo` (`undo_route` · `UndoMethod` · `NON_VIEW_UNDO_METHOD` = `ShellCommand`, O18 확정), `recycle::CompletedOp::Done`, `TaskKind::FileOp`, `TaskOutcome::Described(.., FolderCaps)`, U3 `StrKey` 18개 | O4 · O5 시험 대상 | BR-O-05 ~ 07 · 16 · 20 · 22 · 32 · 35 · 40 |

## 2. 명령 → 상태 · 효과 (화면 · 서비스 계층이 쓰는 방법)

| `Command` | 판정 · 상태 변화 | `Effect` | 흐름 |
| --- | --- | --- | --- |
| `FileOpRequested(req)` | 모양 검사 (복사 · 이동 = 항목 + 대상, 삭제 = 항목, 이름 바꾸기 = 항목 1개 + `check_name` 을 그대로 통과한 이름, 새 폴더 · 붙여넣기 = 대상), 아니면 무시. 새 `Op(n)` → `ops.winder` 추가, 휴지통 삭제는 `recycle.deleting` 도 | `SubmitTask(Op(n), FileOp(req))` (High) | 1 · 3 |
| `RecycleRequested(items)` | `FileOpRequested(Recycle, 출처 = 활성 pane · CommandBar)` 와 같음 | 같음 | 3 |
| `TaskFinished(Op(n), ..)` | `ops.winder` 에서 뺌 (모르는 key · 두 번째 결과 = 세대 판정으로 무시). `Recycled` (항목 있음) = `recycle.last`. `Done{created}` = 출처 pane 이 이동 중이 아니고 대상 폴더 (이름 바꾸기 = 항목의 상위) 를 보고 있으며 닫는 중이 아닐 때만 선택. 시작 전 실패 (`is_not_started`) 만 배너 `OpNotStarted`, 그 밖 실패 · 취소 · 일부 중단 = 안내 없음 | `SelectItems(pane, created)`, 새 폴더면 + `BeginRename(pane, 출처 화면, 새 항목)`, 닫는 중 모두 0 이 되면 `ScheduleCloseCheck(ExitConfirm, 500ms)` | 1 · 5 · 9 |
| `ClipboardRequested(intent, snap)` | 선택 없으면 무시 | `SetClipboard(intent, items)` | 2 |
| `ClipboardChanged(s)` | `state.clipboard = s` | - | 2 |
| `PasteRequested(pane, surface, folder)` | `command_states(..).paste` (클립보드 파일 형식 ∧ `pane.caps_at(folder).accepts_paste`) 일 때만 | `SubmitTask(FileOp(Paste, target = folder))` | 2 |
| `NewFolderRequested(pane, surface, folder)` | `caps_at(folder).file_system` 일 때만 | `SubmitTask(FileOp(NewFolder, target = folder))` | 5 |
| `RenameRequested(snap)` | 선택 없음 · 모르는 pane 무시 | `BeginRename(snap.pane, snap.surface, 첫 항목)` | 4 |
| `RenameCommitted{origin, item, original, text}` | `check_name(text)`: `Forbidden(c)` = 배너 목록에 `NameForbidden{c}` (편집 상자 안내 풍선용) · `Empty` = 끝 (안내 지움) · `Ok(n)` = 안내 지움, `n != original` 이면 이름 바꾸기 (대소문자만 달라도) | `Forbidden` = `BeginRename(같은 항목)` (편집 유지), `Ok` = `SubmitTask(FileOp(Rename{n}))` | 4 |
| `PropertiesRequested(snap)` | - | `ShowProperties(Items(items))`, 선택 없음 = `ShowProperties(Folder(snap.folder))` | 7 |
| `UndoRequested(action, ctx)` | `undo_route(ctx, 활성 pane)` | `ForwardToView(p)` = `ForwardUndo(p, action)`, `NonViewSurface` = `UndoNonView(활성 pane, action)`, `NativeView` · `TextEdit` = 없음 | 6 |
| `MenuAppVerb(origin, verb)` | `Rename` = 편집 시작, `NewFolder(folder)` = `NewFolderRequested` 와 같음, `OpenFolder` = 같은 pane 이동, `OpenInNewWindow` = 새 프로세스, `OpenFileLocation` = 주소창 파일 경로와 같은 처리 (상위로 이동 + `select_after`, 이미 상위면 선택만) | `BeginRename` · `SubmitTask` · `Navigate` · `LaunchNewWindow(Some(위치))` · `SelectItem` | 7 |
| `MenuFailed(_)` | 없음 (Warn 로그는 화면 계층) | - | 7 |
| `Described` 결과 (`TaskKey::Describe`) | `pane.caps = Some((지금 위치, caps))` (늦은 결과는 세대 판정으로 버림) | - | 1 |
| `ShellRefsChanged(n)` | `ops.shell_refs = n` | 닫는 중: 모두 0 이 된 순간 `ScheduleCloseCheck(ExitConfirm, 500ms)`, 셸 참조만 남게 된 순간 (Warn 전) `ScheduleCloseCheck(RefWarn, 30분)` | 9 |
| `CloseRequested` | 모두 0 = U1 그대로 바로 종료 (`exit_sent`). 아니면 `close = Closing` (닫는 중 · 종료 뒤 다시 닫기 = 무시) | `Exit(Normal)` 또는 `HideWindow` (+ 셸 참조만이면 `ScheduleCloseCheck(RefWarn)`) | 9 |
| `CloseCheckDue(ExitConfirm)` | 닫는 중 · 종료 전 · 그때도 모두 0 일 때만 (`exit_sent`, 정확히 1회) | `FlushClipboard`, `ExitWhenIdle` | 9 |
| `CloseCheckDue(RefWarn)` | 닫는 중 · 그때도 셸 참조만 남았으면 `ref_warned = true` (1회, 종료 안 함) | 없음 (`shell_ref_warned()` 로 판정 전달) | 9 |
| `UndoRecycle` (U1, debug) | 복원 작업도 `ops.winder` 에 넣음 (닫기를 미룸), 안내는 U1 그대로 | `SubmitTask(RecycleRestore)` | 3 |

- 효과 실행 쪽 약속 (C1 · C2 가 지킬 것)
  - `ScheduleCloseCheck(kind, d)`: 같은 종류 타이머가 이미 있으면 새로 시작 (대체). 만료 = `Command::CloseCheckDue(kind)`
  - `CloseCheckDue(RefWarn)` 처리 전후로 `shell_ref_warned()` 가 `false` → `true` 가 되면 Warn 로그 1회
  - `BeginRename(pane, surface, item)`: 그 항목의 편집 상자가 이미 열려 있으면 입력을 유지한 채 계속 편집 (금지 문자 확정 = 편집 유지). `RenameCommitted` 결과에 `BeginRename` 이 없으면 편집 상자를 닫음
  - `NoticeKind::NameForbidden` 은 `state.notices` 에 들어가지만 배너가 아닌 편집 상자 안내 풍선으로 그림 (BR-O-15). 닫기 = `NoticeDismissed` 또는 다음 확정 때 `reduce` 가 지움
  - 로그 (NFR-10): `reduce` 는 로그를 쓰지 않음. `Op` 결과 (종류 · 출처 · 항목 수 · 결과 · 중단 여부 · 걸린 시간) · `MenuFailed` · 시작 전 실패 외 실패는 화면 · 서비스 계층이 로그
  - 상태 표시줄 작업 수 = `state.ops.winder.len()` (`StrKey::StatusFileOps`), 버튼 활성 = `fileop::command_states(선택 수, state.clipboard, pane.folder_caps())`

## 3. 키 표 (BR-O-39)

| 맥락 | U3 추가 키 |
| --- | --- |
| `View` (기본 보기) | 없음 (기본 보기 가속키, BR-O-01). Ctrl+Shift+N 은 기본 보기가 처리하지 않아 (O13 실측) 화면 계층 `ops::pre_translate` 가 표 앞에서 처리 (표에는 넣지 않음, O21 결정) |
| `Column` (Winder 화면) | Ctrl+C `FileKey(Copy)` · Ctrl+X `Cut` · Ctrl+V `Paste` · F2 `Rename` · Delete `Delete` · Shift+Delete `DeletePermanent` · Ctrl+Shift+N `NewFolder` · Alt+Enter `Properties` · 메뉴 키 (`KeyCode::MENU`) · Shift+F10 `ContextMenu` · Ctrl+Z `Undo` · Ctrl+Y `Redo` |
| `Tree` · `AddressBar` · `Other` | Ctrl+Z `Undo` · Ctrl+Y `Redo` (트리의 그 밖 파일 키 = 없음, O16 실측: 트리 메뉴 · 드롭 · F2 모두 컨트롤 기본 기능) |
| `AddressEdit` · `SearchBox` · `NameEdit` | 없음 (입력란 글자 편집) |

- `find_conflicts` = 빈 목록 유지, `Column` 은 U2 `View` 줄 전부 + U3 추가분만 (시험으로 고정)

## 4. 시험 목록

| 파일 | 종류 | 대상 | 사례 수 |
| --- | --- | --- | --- |
| `tests/fileop.rs` (신규) | 예시 | `flags_for` 표 전수 (7종 x 확인 2), 금지 플래그 위치, 조작 이름, `check_name` 사례 (공백 · 전각 공백 · 금지 9자 · C0 · C1 제어 · 끝 마침표 · 예약 이름), `command_states` 표 전수 (선택 3 x 클립보드 2 x 능력 4), 능력 모름, `drop_allowed` (로컬 · 이동식 · 원격 · 모름 · 표 없음 · UNC · `\\?\` · 가상 폴더), `is_not_started` | 8 |
| `tests/undo.rs` (신규) | 예시 | `undo_route` 맥락 8 x pane 3 전수, `UndoMethod` 확인 순서 · 확정값 (`ShellCommand`, O21 갱신) | 2 |
| `tests/state.rs` (수정) | 예시 | 흐름 1 ~ 9 사례 18개 (조작 key · 작업 수, 불완전 요청 무시, 선택 판정, 시작 전 실패 배너, `FolderCaps` 보관 · 늦은 결과, 클립보드, 붙여넣기 판정, 이름 바꾸기 시작 · 확정 검사, 새 폴더 선택 + 편집, 속성, 실행 취소 경로, 메뉴 동사, 모르는 pane, 즉시 종료, 조작 중 닫기, 셸 참조 · Warn, Warn 조건 · 복원 작업). U1 휴지통 사례 2개는 BR-O-35 로 기대값 변경 (5절 2) | +18 (82) |
| `tests/keymap.rs` (수정) | 예시 | `View` · 입력란 맥락에 파일 키 · Ctrl+Z · Y 없음, Ctrl+Z · Y 맥락 전수, `Column` 파일 키 전수 · 다른 맥락에 없음, `Column` = `View` 줄 + U3 추가분 | +3 (9) |
| `tests/strings.rs` (수정) | 예시 | U3 `StrKey` 18개 문구 전수 · 버튼 순서 (BR-O-41) · 작업 수 문구 | +1 (5) |
| `tests/recycle.rs` (수정) | 예시 | `CompletedOp::Done` 모양 | +1 (7) |
| `tests/task.rs` (수정) | 예시 | `Completed(Done)` = 마지막 결과 (기존 `FileOp` 우선순위 · `Described` 사례 유지) | 0 (23) |
| `tests/fileop_prop.rs` (신규) | 속성 | P-01 플래그 불변 조건, P-02 불변 조건 (결정적 · 멱등 · `Ok` 모양 · `Forbidden` 문자 · `Empty`) + 오라클 (`NameCase`), P-04 규칙 표 모델 | 4 |
| `tests/ops_prop.rs` (신규) | 속성 | P-03 (조작 시작 · 끝 · 모르는 key · 중복 결과 · 셸 참조 · 닫기 · 500ms 확인 · 30분 Warn 시각을 모델과 비교, 마지막에 모두 끝내고 종료 1회 확인), P-05 (조작 제출 · 이동 요청 · 도착 · 기본 보기 안 이동 · 늦은 완료에서 선택 = 대상 폴더를 이동 없이 보고 있을 때만 · 결과 항목 그대로 · 새 폴더 편집 1회) | 2 |
| `tests/common/mod.rs` (수정) | 생성기 | `file_op_kind` · `delete_confirm` · `name_text` (한글 · 영문 · 공백 4종 · 금지 · 제어 · 임의 문자) · `name_case` · `selection_count` · `clipboard_state` · `folder_caps` · `close_op` (`CloseOp`) · `select_op` (`SelectOp`) | - |

- 설정 · 재현 (PBT-08 · 09): U1 · U2 그대로 (`common::config`, 실패 seed = `proptest-regressions/fileop_prop.txt` · `ops_prop.txt`, 이번 작업 중 실패 seed 없음)

## 5. 설계와 달라진 점

| # | 내용 | 이유 |
| --- | --- | --- |
| 1 | **공개 시그니처 변경 1건**: `Command::MenuAppVerb(PaneId, AppVerb)` → `MenuAppVerb(OpOrigin, AppVerb)` | 이름 바꾸기 · 새 폴더 뒤 편집은 출처 화면에 따라 기본 보기 편집 / Winder 편집 상자로 나뉘고 (BR-O-14 · 15 · 17), 조작 요청 `origin` 에도 화면이 필요. pane 만으로는 화면을 알 수 없음. A0 이후 이 변형을 만드는 코드는 아직 없음 (C2 가 처음 만듦) |
| 2 | U1 휴지통 삭제 완료 배너 ("n개 항목을 휴지통으로 보냈습니다") · 실패 배너 (`RecycleFailed`) 를 내지 않음 | BR-O-35 · A0 계약 (완료 = 안내 없음, 시작 전 실패만 `OpNotStarted`). `StrKey::Recycled` · `RecycleFailed` · `recycle::recycled_message` 는 O21 에서 삭제. debug 복원 (`UndoRecycle`) 안내는 U1 그대로 (BR-O-23) |
| 3 | 30분 Warn 은 효과가 아니라 `WindowState::shell_ref_warned()` 로 전달 | core 는 로그를 쓰지 않고, 로그 효과를 새로 만들면 `winder-ui` 의 효과 전수 match 가 깨짐 (트랙 A 소유 밖). 판정 (1회 · 조건) 은 `reduce` 에 둠 |
| 4 | 조작 뒤 선택 조건 = P-05 보다 좁음: 이동 중이 아님 (`already_at`) · 닫는 중이 아님 추가 | 떠나는 보기 · 숨긴 창에 선택 · 편집을 보내지 않음 (P-05 의 "선택 ⊆ 결과 · 대상 폴더일 때만" 은 그대로 만족) |
| 5 | 이름 바꾸기의 "대상 폴더" = 항목의 상위 (요청에 `target` 없음) | BR-O-36 의 "결과 항목이 지금 폴더" 판정에 필요 |
| 6 | 휴지통 복원 (debug) 작업도 `ActiveOps.winder` 에 포함 | 파일 조작 스레드 작업이므로 창 닫기 때 끝까지 기다림 (BR-O-37) |
| 7 | 붙여넣기 · 새 폴더 판정 = 그 폴더의 능력을 알 때만 (`caps_at`, 모르면 거부) | 버튼 비활성과 같은 판정 (BR-O-42). U4 칼럼뷰의 하위 폴더는 능력이 없으므로 U4 에서 보완 필요 (6절) |
| 8 | 메뉴 동사의 위치 이름 = 빈 문자열 (`AppVerb` 가 식별자만 가짐) | 도착 (`LocationChanged`) 때 기본 보기가 이름을 알려 줌, 기록 · 제목은 도착 값 사용 |
| 9 | 닫기 판정 타이머는 상태 변화 순간마다 다시 예약 (`ScheduleCloseCheck`) | 확인 시각 기준 = 마지막으로 0 이 된 때 (화면 계층이 같은 종류 타이머를 대체). 확인 때 다시 판정하므로 늦은 만료도 안전 |

## 6. 미결 · 다음 트랙에 넘김 (결과 = main 병합 · O21 기준)

| # | 항목 | 넘길 곳 | 결과 |
| --- | --- | --- | --- |
| 1 | 즉시 종료 경로 (`CloseRequested`, 모두 0) 는 U1 그대로 `Exit(Normal)` 만 냄 (`FlushClipboard` 없음) | C1 (Step O14) | C1 `ops::teardown` 이 창 정리 때 클립보드 확정 (`Exit(Normal)` 경로 포함) |
| 2 | `keys::action_command` 의 `Undo` · `Redo` · `FileKey` = `PassThrough` → 맥락 · 선택 스냅숏으로 명령 변환 | C2 (Step O16 · O18) | C2 `shell_ui::key_action` 이 U2 경로 앞에서 변환 (`UndoRequested` · 파일 명령) |
| 3 | 칼럼뷰 시험 패널을 띄운 pane 에서 트리 · 주소창 포커스 Ctrl+Z = `ForwardUndo` 의 동작 | C2 (Step O18) | `ForwardUndo` 도 셸 명령 (`Windows.undo` · `Windows.redo`) 으로 실행 → 패널 표시 여부와 무관 |
| 4 | `NON_VIEW_UNDO_METHOD` 잠정값 (`ShellCommand`) 고정 | C2 (Step O18) | O18 실측 확정, O21 에서 문서 주석 · 시험 단언 갱신 |
| 5 | Ctrl+Shift+N (`View`) · 트리 파일 키 추가 여부 | C1 (O13) · C2 (O16) | 키 표 변경 없음: Ctrl+Shift+N = 화면 계층 처리, 트리 = 기본 기능. `keymap.rs` 문서 주석만 O21 갱신 |
| 6 | U4 칼럼뷰의 폴더별 능력 (`FolderCaps`) · 폴더별 선택 판정 | U4 | 미결 (U4) |
| 7 | 쓰이지 않게 된 `StrKey::Recycled` · `RecycleFailed` · `recycled_message` 정리 여부 | Phase E | O21 삭제 (`ColumnInvalidChars` 도 함께) |

## 7. 시험이 드러낸 결함

- 없음 (속성 시험 첫 실행부터 통과, 변이 2건으로 속성이 결함을 잡는지 확인)

## 8. O24 결함 수정 (D-2, 2026-12-08T15:42Z)

- `fileop::drop_request(origin, folder, items, effect) -> Option<FileOpRequest>`: Winder 화면 놓기 → 복사 · 이동 요청 (대상 = 놓은 폴더 위치). 바로 가기 · 효과 없음 · 항목 없음 · 폴더 자신 · 모든 항목이 이미 대상 안인 이동 = `None` (셸 위임)
- `state::item_location` 을 `pub(crate)` 로 (같은 위치 만들기 재사용)
- 시험: `tests/fileop.rs` 2개 (복사 · 이동 요청, 셸에 남기는 경우)
