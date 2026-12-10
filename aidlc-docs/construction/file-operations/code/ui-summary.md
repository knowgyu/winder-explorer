# 화면 계층 요약 - U3 file-operations (`winder-ui`)

- 계획 Step O12 (C0 연결 줄) · O13 ~ O15 (트랙 C1: 명령 모음 · 클립보드 · 닫는 중) · O16 ~ O18 (트랙 C2: Winder 화면 메뉴 · 이름 편집 상자 · 드래그 · 드롭 · 실행 취소 경로) 결과, O21 정리 · O23 문서 합침 (`aidlc-docs/construction/plans/file-operations-code-generation-plan.md` 6 · 7절)
- 진행 방식: C0 (main) 가 `win/app.rs` 연결 줄 · 빈 함수 시그니처를 고정한 뒤 트랙 C1 (`u3-ui-ops`) · C2 (`u3-ui-shell`) · D (`u3-app`) 를 별도 git worktree 에서 병렬 진행, 모두 main 에 병합. O21 에서 Phase E 정리 목록 반영 (10절)
- 기준: business-rules (BR-O-01 · 04 · 08 · 10 · 14 ~ 18 · 20 · 22 · 24 ~ 28 · 30 ~ 32 · 34 ~ 39 · 41 · 42), nfr-design (LC-26 ~ 29 · 31 · 32), frontend-components (명령 모음 · NameEditBox · DropTargetAdapter · ColumnTestPanel · NavTree), `shell-summary.md` 5절
- 측정 · 검증 연결 (`ops_measure.rs` · `probe.rs`) 은 `app-summary.md`

## 1. 파일

| 파일 | 트랙 | 내용 | Step |
| --- | --- | --- | --- |
| `win/app.rs` | C0 | U3 연결 줄 (2절), 닫는 중 확인 타이머, 셸 참조 알림 · 클립보드 알림 경계, 화면 종류 판정 | O12 |
| `win/app/ops.rs` | C1 | 버튼 → 명령, 버튼 활성, 상태 표시줄 작업 수, 프로세스 참조 · 클립보드 알림 등록, 클립보드 쓰기 · 확정, 속성 창, 기본 보기 선택 · 이름 편집, Ctrl+Shift+N, 조작 결과 로그, 창 숨김, 선택 공급, 정리. `OpsUi` · `OpsEvent` | O13 · O14 |
| `win/toolbar.rs` | C1 | 파일 조작 단추 7개 (자체 그리기 아이콘 글꼴 · 접근성 이름 · 도구 설명), `set_file_states`, 배치 = `layout::command_bar_layout`, Tab 순서 = 화면 순서 | O13 |
| `layout.rs` | C1 | `command_bar_layout` (순수 함수) · 명령 모음 크기 상수 | O13 |
| `win/status.rs` | C1 | `with_file_ops` (셋째 칸 앞에 "파일 작업 {0}건 진행 중") | O13 |
| `win/explorer.rs` | C1 | `selected_items` (선택 공급), 선택 바뀜 · 내용 바뀜 이벤트 → `UiEvent::Ops`, `select_items` · `begin_rename` · `retry_pending_ops` (조작 뒤 선택 · 편집 대기) | O13 |
| `win/app/shell_ui.rs` | C2 | `ShellUi { crumb_drops }`, `CrumbResolver` (LC-28), 포커스 · 키 · 메뉴 · 드롭 · 실행 취소 · 선택 공급 함수 | O16 ~ O18 |
| `keys.rs` | C2 | `Focus::Column` · `NameEdit` → `KeyContext::Column` · `NameEdit` (F6 순환에서 내용 자리 취급), `undo_command`, `FileKeyCommand` · `file_key_command`, `name_edit::{initial_selection, blocks_char, strip_forbidden}` | O16 · O18 |
| `crumbs.rs` | C2 | `drop_slot(layout, x)`, `slot_center(layout, index)` | O17 |
| `win/address.rs` | C2 | `AddressView.drop_path`, `AddressBar::drop_target_at` · `drop_path` · `set_drop_highlight` · `crumb_points`, 머무는 구간 강조 | O17 |
| `win/column.rs` | C2 | 이름 편집 상자, 메뉴 오류 경계 · 앱 처리 동사, 끌기 시작, `selection` · `select_items` · `begin_rename_item` · `reject_char`, 목록에 아직 없는 항목의 선택 · 편집 대기 (5초) | O16 · O17 |
| `win/tree.rs` | C2 | 기본 기능 실측 결과 기록 (문서만, 코드 변경 없음) | O16 · O17 |
| `win/undo_view.rs` | C2 | `invoke(UndoAction)`: 셸 명령 `Windows.undo` · `Windows.redo` 처리기 (`IExplorerCommand::Invoke`), 실측 표 | O18 |
| `ids.rs` | C0 · O21 | `IDC_TOOLBAR_NEW_FOLDER` 250 ~ `PROPERTIES` 256 · `IDC_TOOLBAR_FILE_OPS` (Windows 11 순서), `IDC_NAME_EDIT` 401 (U4 예약), `TIMER_CLOSE_EXIT_CONFIRM` 0x5901 · `TIMER_CLOSE_REF_WARN` 0x5902 · `TIMER_OPS_MEASURE` 0x5802. 창 클래스 10개 (O21 에서 `Winder.UndoViewHost` 삭제) | O12 · O21 |
| `rows.rs` | O21 | `invalid_name_chars` 삭제 (금지 문자 검사 = core `fileop::check_name`) | O21 |

## 2. `win/app.rs` 연결 위치 (C0, O12)

`win/app.rs` 파일 끝 절 "U3 (계획 Step O12)" 와 U1 · U2 함수 안 한 줄 호출에 모음. 트랙 C1 · C2 · D 는 `app.rs` 를 고치지 않음.

| U1 · U2 함수 | 연결 | 호출 순서 |
| --- | --- | --- |
| `create_inner` | `ops_measure::install(config.ops_observer)` | - |
| `process` (메시지 루프) | `pre_translate` → `u3_pre_translate` = `shell_ui::pre_translate` → `ops::pre_translate`, 이어서 단축키 표. 메시지마다 `ops_measure::after_message` | C2 → C1 → 키 표 |
| `after_first_frame` | `ops::after_first_frame` (프로세스 참조 · 클립보드 알림 등록), `shell_ui::after_first_frame` (breadcrumb 드롭 대상) | C1 → C2 |
| `main_message` | `WM_APP_REFS` → `ShellRefsChanged(keepalive::shell_refs())` (바뀐 때만), `WM_CLIPBOARDUPDATE` → `catch_panic` 안 `ops::on_clipboard_update` (주입 지점 · `clip_notify` 구간), `shell_ui::menu_message` | - |
| `on_timer` | `TIMER_CLOSE_*` → `CloseCheckDue(kind)` + 30분 셸 참조 Warn 1회 (`shell_ref_warned()`), 측정 타이머 | U2 nav-slow 갈래 앞 |
| `on_toolbar_command` | `IDC_TOOLBAR_FILE_OPS` → `ops::on_command_button` | - |
| `handle_event` | `UiEvent::Ops` → `ops::on_event` | - |
| `dispatch` | `ops::observe_command` · `ops_measure::command` → `reduce` | `reduce` 앞 |
| `execute` | `ops::observe_effect` · `ops_measure::effect` → 효과 실행: `SetClipboard` (`clip_set` 구간) · `FlushClipboard` · `ShowProperties` · `SelectItems` · `BeginRename` (화면 종류로 `ops` (기본 보기) / `shell_ui` (Winder 화면) 분기) · `HideWindow` · `ExitWhenIdle` (= `Exit(Normal)`) · `ScheduleCloseCheck` (종류마다 1회용 타이머, 같은 종류는 다시 시작) · `ForwardUndo` · `UndoNonView` | `execute` 앞 |
| `render` · `refresh_status` · `publish_snapshot` | `ops::render` (단추 활성), `ops::status_parts`, `ops_measure::fill_snapshot` | - |
| `focus_area` · `run_key_action` | `shell_ui::focus_of` 먼저, `shell_ui::key_action` 먼저 (`None` = U2 경로) | - |
| `teardown` | `shell_ui::teardown` (편집 상자 취소 · 드롭 대상 해제), `ops::teardown` (알림 해제 · 클립보드 확정 · 프로세스 참조 해제), `ops_measure::teardown` | - |

## 3. 명령 모음 파일 조작 단추 (C1, BR-O-41 · 42, NFR-15)

| 순서 | ID | 접근성 이름 · 도움말 (`StrKey`) | 아이콘 (Segoe Fluent Icons) | 활성 (`command_states`) | 누르면 |
| --- | --- | --- | --- | --- | --- |
| 1 | 250 | `OpNewFolder` · `OpNewFolderTip` | U+E8F4 | `file_system` | `NewFolderRequested(pane, 화면, 폴더)` |
| 2 | 251 | `OpCut` · `OpCutTip` | U+E8C6 | 선택 1개 이상 | `ClipboardRequested(Cut, 선택)` |
| 3 | 252 | `OpCopy` · `OpCopyTip` | U+E8C8 | 선택 1개 이상 | `ClipboardRequested(Copy, 선택)` |
| 4 | 253 | `OpPaste` · `OpPasteTip` | U+E77F | 클립보드 파일 형식 + `accepts_paste` | `PasteRequested(pane, CommandBar, 폴더)` |
| 5 | 254 | `OpRename` · `OpRenameTip` | U+E8AC | 선택 1개 이상 | `RenameRequested(선택)` |
| 6 | 255 | `OpDelete` · `OpDeleteTip` | U+E74D | 선택 1개 이상 | `FileOpRequested(Recycle, 출처 CommandBar)` |
| 7 | 256 | `OpProperties` · `OpPropertiesTip` | U+E946 | 항상 | `PropertiesRequested(선택)` (선택 없음 = 폴더) |

- 대상 = 활성 pane 의 활성 화면 (`ops::selection`). 누를 때 `command_states` 를 다시 확인해 그새 바뀐 상태면 무시
- 출처 화면: 새 폴더 · 이름 바꾸기 · 클립보드 · 속성 = 활성 화면 (새 폴더 완료 뒤 `BeginRename` 이 그 화면으로 감), 휴지통 삭제 · 붙여넣기 = `Surface::CommandBar` (뒤따르는 화면 효과 없음, 로그용)
- 활성 반영: 화면 반영 (`render`) 마다 + 기본 보기 선택 바뀜 이벤트 (`DISPID_SELECTIONCHANGED` → `OpsEvent::SelectionChanged`) 마다 계산, 바뀐 때만 `EnableWindow`. 선택 수 = 기본 보기는 개수 조회만, Winder 화면은 `shell_ui::selection`. 닫는 중은 건너뜀
- 그리기: 자체 그리기 단추 (`BS_OWNERDRAW`) 에 아이콘 글꼴 글자, 팔레트 색. 창 글자 = 접근성 이름. 도움말 = 도구 설명 창 (`TTF_IDISHWND | TTF_SUBCLASS`)

| 배치 (`layout::command_bar_layout`) | 값 (DIP) |
| --- | --- |
| 단추 높이 | 28 (막대 40 의 세로 가운데) |
| 파일 조작 단추 너비 (보통 / 좁은 폭) | 36 / 26, 사이 간격 2 |
| 메뉴 단추 너비 (보통 / 좁은 폭) | 72 / 48 |
| 바깥 여백 · 묶음 사이 · 메뉴 사이 | 8 |
| debug 단추 | 칼럼뷰 시험 120, 검증 72 (줄지 않음) |

- 보통 크기로 다 들어가지 않으면 좁은 폭, 그래도 넘치면 뒤에서부터 감춤 (debug 단추가 먼저 빠짐). 최소 창 (480 DIP) 에서도 release 단추 11개가 모두 보임 (배율 100 ~ 300% 시험). 보통 크기 합계 = release 600 DIP, debug 808 DIP

## 4. 선택 공급 · 기본 보기 연동 (C1, BR-O-02 · 14 · 17 · 36)

| 기능 | 구현 |
| --- | --- |
| 선택 공급 (`ops::selection`) | 기본 보기 = `IFolderView::Items(SVGIO_SELECTION \| SVGIO_FLAG_VIEWORDER)` (실패 시 `IFolderView2::GetSelection`) → 항목마다 절대 PIDL 복사 (화면 순서), 폴더 = pane 의 지금 위치. Winder 화면 = `shell_ui::selection` (칼럼뷰 시험 패널 선택 0 · 1개 + 현재 폴더) |
| 조작 뒤 선택 (`SelectItems`) | 첫 항목 = `SVSI_SELECT \| DESELECTOTHERS \| ENSUREVISIBLE \| FOCUSED`, 나머지 = `SVSI_SELECT`. Winder 화면 = `shell_ui::select_items` |
| 이름 편집 (`BeginRename` 기본 보기) | 보기에 포커스 1번 → `SVSI_EDIT \| ENSUREVISIBLE \| FOCUSED` (여러 항목 이름 바꾸기는 Windows 기본) |
| 대기 · 재시도 | 조작 결과가 셸 변경 알림보다 먼저 오면 5초 (`PENDING_OPS_LIMIT`) 동안 다시 함: 내용 바뀜 이벤트 (`DISPID_CONTENTSCHANGED`), 열거 끝, 화면 반영, 1초 상태 갱신. 다른 폴더 보기가 만들어지면 버림, 재시도 때는 포커스를 다시 빼앗지 않음 |
| Ctrl+Shift+N (`ops::pre_translate`) | 포커스가 활성 pane 기본 보기 안 (이름 편집 상자 제외) 이면 `NewFolderRequested`, 키 반복은 삼킴 (7절 실측) |

## 5. 클립보드 · 조작 결과 로그 (C1, BR-O-08 · 10 · 34 · 35, LC-27, NFR-10)

| 시점 | 동작 |
| --- | --- |
| 첫 프레임 뒤 | `AddClipboardFormatListener(주 창)` (실패 = Warn), 처음 상태 1회 |
| `WM_CLIPBOARDUPDATE` | `clipboard_state()` (형식 존재만) → 다르면 `ClipboardChanged`. 클립보드 주인이 이 프로세스가 아니면 확정 대상 표시 지움 |
| `SetClipboard` | `clipboard::set_clipboard` (UI 스레드, 메모리 작업만), 성공 = 확정 대상 표시, 실패 = Warn |
| `FlushClipboard` · 창 정리 | 확정 대상 표시가 있고 클립보드 주인이 이 프로세스일 때만 `flush_clipboard` (한 번만). 정리 = 알림 해제 → 확정 → 프로세스 참조 해제 (`Exit(Normal)` 바로 종료 경로 포함) |

- 상태 표시줄: `state.ops.winder.len()` > 0 이면 셋째 칸 앞에 "파일 작업 {0}건 진행 중" (`StrKey::StatusFileOps`), 칸 수는 U2 그대로 3칸
- 결과 로그: `observe_effect` 가 `SubmitTask(Op)` 의 종류 · 출처 · 항목 수 · 제출 시각을 기억, `observe_command` 가 `TaskFinished(Op)` 때 1줄. 완료 · 일부 중단 · 복원 · 취소 = Info (종류 · 출처 · 항목 · 결과 · 결과항목 · 중단 · 걸린시간 · 작업 key), 실패 (취소 제외) = Warn (+ 오류 요약), `MenuFailed` = Warn. 파일 내용은 쓰지 않음
- LC-27 조건부 (클립보드 전용 스레드) 는 O24 `measure-ops clipboard` 결과로 판단

## 6. 창 닫기 중 작업 · 프로세스 유지 (C0 · C1, BR-O-04 · 37 · 38, LC-26)

| 항목 | 구현 |
| --- | --- |
| 프로세스 참조 | 첫 프레임 뒤 `ProcessRef::register(콜백)`. 콜백 (아무 스레드) = 주 창에 `WM_APP_REFS` `PostMessage` 만, 실패 = Warn |
| `HideWindow` | 주 창 `SW_HIDE` + Info 1줄 (남은 조작 수 · 셸 참조 수). 메시지 루프 · 셸 컨트롤 · 알림 등록은 그대로 |
| 종료 | `ScheduleCloseCheck(ExitConfirm, 500ms)` 타이머 → `CloseCheckDue` → `FlushClipboard` + `ExitWhenIdle`. 30분 셸 참조 Warn 1회 (`TIMER_CLOSE_REF_WARN`) |
| BR-O-04 결정 | 닫는 중에도 대화상자 부모 = 주 창 그대로 (`set_owner(None)` 하지 않음). 근거: (1) Windows 는 소유 창을 소유자 최소화 때만 숨기고 `SW_HIDE` 로는 숨기지 않음, (2) 소유 창은 조작 제출 때 정해져 숨긴 뒤 바꿔도 효과 없음, (3) 화면 계층은 실행기의 소유 창을 바꿀 수단이 없음. 실제 표시는 O24 `closewait` 에서 확인, 함께 숨으면 부모 없음 연결 추가 |

## 7. Winder 화면 (칼럼뷰 시험 패널, C2)

### 7.1 이름 편집 상자 (NameEditBox, BR-F-73 · BR-O-15 · 16, AC-06-1 · 2)

| 단계 | 처리 |
| --- | --- |
| 시작 | F2 (`Column` 표) → `RenameRequested`, 메뉴 "이름 바꾸기" → `MenuAppVerb(.., Rename)`, 새 폴더 완료 → 모두 `Effect::BeginRename(pane, Column, 항목)` → `shell_ui::begin_rename` → `ColumnPanel::begin_rename_item` |
| 글자 · 선택 | 확장명 표시 켜짐 = 파일 이름 (확장자 포함), 꺼짐 = 표시 이름. 시작 선택 = 마지막 `.` 앞 (폴더 · 확장명 숨김 · `.` 으로 시작하고 다른 `.` 없음 = 전체), UTF-16 위치 |
| 입력 차단 | `WM_CHAR` 의 금지 문자 (`\ / : * ? " < > \|`) = `shell_ui::pre_translate` 가 먹고 안내 풍선. 붙여넣기 등 = `EN_CHANGE` 에서 금지 · 제어 문자를 빼고 풍선 (`EM_SHOWBALLOONTIP`, 문구 = `StrKey::NameForbidden`) |
| 확정 | Enter · 포커스 잃음 (`EN_KILLFOCUS` → `WM_APP_RENAME_END`) = `RenameCommitted { origin = (pane, Column), item, original, text }` |
| 열어 두기 · 닫기 | 확정 처리 안에서 같은 항목 `BeginRename` 이 오면 (`reduce` 의 `NameForbidden`) 입력 그대로 열어 두고 풍선 뒤 `NoticeDismissed` (배너에는 안 나옴). 오지 않으면 닫음 |
| 취소 · 대기 | Esc · 스크롤 · 위치 바뀜 · 목록 줄어듦 · 창 닫기 = 취소. 항목이 아직 목록에 없으면 목록이 바뀔 때 다시 찾음 (5초), `SelectItems` 도 같음 |

### 7.2 메뉴 · 앱 처리 동사 (C-14, BR-O-24 ~ 27, AC-08-1 · 4)

- 우클릭 · 메뉴 키 · Shift+F10 = 패널 `WM_CONTEXTMENU` (키보드 = 선택 행 위치). 메뉴 키 · Shift+F10 은 표 (`FileKey(ContextMenu)`) 가 잡지만 `FileKeyCommand::SurfaceMenu` = 키를 패널에 넘김 (Windows 가 만드는 `WM_CONTEXTMENU` 와 겹치지 않게)
- 오류 경계: `catch_panic("Winder 화면 메뉴", ..)` 안에서 `ops_measure::fault(OpsFault::SurfaceMenu)` (트랙 D 주입 지점) → `menu::show_for_items` · `show_for_background`
- 결과: `App(verb)` → `Command::MenuAppVerb(OpOrigin { pane, Column }, verb)`, 오류 · 패닉 → `Command::MenuFailed(오류 요약)`, 그 밖 (`Dismissed` · `Invoked`) = Debug 로그. O21 에서 `MenuOutcome::Rename` 변형 삭제
- 주 창 소유 셸 메뉴는 없음 → `shell_ui::menu_message` = 늘 `None`

### 7.3 드래그 · 드롭 (C-15, BR-O-30 ~ 32, LC-28 · 29, AC-09-1 ~ 3)

| 자리 | 처리 |
| --- | --- |
| breadcrumb 드롭 대상 | `after_first_frame` 에서 pane 마다 주소창 창에 `dragdrop::register_drop_target(host, CrumbResolver)`, `teardown` 이 등록을 버림 (`RevokeDragDrop`) |
| 판별 (`CrumbResolver`) | 화면 좌표 → `drop_target_at` → 구간 위치. (1) 내 PC = `Blocked`. (2) 지금 위치의 편집 문자열이 로컬 드라이브 경로가 아니면 (`drop_allowed(경로, &state.drives)` 거짓 = UNC · 원격 · 모름 · 가상 위치) 셸 호출 없이 `Blocked`. (3) 구간 PIDL 파싱 이름으로 `drop_allowed` (같은 구간은 캐시) → `Folder { site: Crumb(id), folder: id }` 또는 `Blocked`. 허용 구간만 강조 |
| 끝 (`finished`) | 강조 해제, 놓았으면 Windows 가 정한 효과 Info 로그 |
| 칼럼뷰 시험 패널 끌기 | `DragDetect` 거리를 넘으면 `dragdrop::begin_drag(패널, [항목])`, 효과 Info 로그 (원본 정리 = 드롭 측 셸) |
| 폴더 트리 · 기본 보기 | 등록 안 함 (컨트롤 기본 드래그 · 드롭) |
| 측정용 (`drop_probe`) | 등록한 것과 같은 판별기로 만든 새 `IDropTarget` + 보이는 구간 좌표 (트랙 D `drag` · TV-03) |

### 7.4 키 → 명령 (BR-O-39, `shell_ui::key_action`)

| 동작 (맥락) | 처리 |
| --- | --- |
| `Undo` · `Redo` (`Column` · `Tree` · `AddressBar` · `Other`) | `UndoRequested(동작, keys::context(focus))` → core `undo_route` → `UndoNonView` (`Column`) · `ForwardUndo` (그 밖) |
| `FileKey(op)` (`Column` 만) | 포커스 패널 선택 → `file_key_command`: Ctrl+C · X = `ClipboardRequested`, Ctrl+V = `PasteRequested(현재 폴더)`, F2 = `RenameRequested`, Delete = `FileOpRequested(Recycle)`, Shift+Delete = `FileOpRequested(DeletePermanent)`, Ctrl+Shift+N = `NewFolderRequested(현재 폴더)`, Alt+Enter = `PropertiesRequested`, 메뉴 키 · Shift+F10 = 패널에 넘김 |
| 그 밖 | `None` (U2 `action_command`) |

- 포커스 판정 (`shell_ui::focus_of`): 패널 안 이름 편집 Edit = `NameEdit`, 패널 (또는 자식) = `Column`. `NameEdit` 맥락 표에는 파일 키 · Ctrl+Z 가 없어 Edit 가 글자 편집으로 처리

## 8. 실행 취소 경로 (C2 O18, BR-O-20 · 22, LC-31 · 32, U4 입력)

| 후보 (`UndoMethod::TRIAL_ORDER`) | 방법 | 실측 (2026-12-08, Windows 11 26300) |
| --- | --- | --- |
| (1) `ShellCommand` | 탐색기 명령 저장소 `Windows.undo` 처리기 `{0DBD7044-8EA5-4573-A924-FE8565CCE18F}` 를 `CoCreateInstance` → `IExplorerCommand::Invoke(None, None)` | **통함** (직전 이름 바꾸기 되돌림) |
| (2) `HiddenView` | 보이지 않는 `IExplorerBrowser` 에 Ctrl+Z (`TranslateAcceleratorIO` · `IShellView::TranslateAccelerator`) | **안 됨** (`S_FALSE`, 포커스 없는 보기는 가속키를 처리하지 않음) |

- 확정: `undo::NON_VIEW_UNDO_METHOD` = `UndoMethod::ShellCommand` (O21 에서 core 문서 주석 확정 반영). 앱 자체 기록 (3) 필요 없음
- `Effect::UndoNonView` (칼럼뷰) · `Effect::ForwardUndo` (트리 · 주소창 표시 모드 · 명령 모음 등) 모두 `shell_ui::run_shell_undo` → `undo_view::invoke` (같은 셸 명령, 로그의 경로 이름만 다름). 기본 보기 전달 경로도 그 보기에 포커스가 없어 가속키가 처리되지 않으므로 셸 명령을 씀 (셸 실행 취소 기록은 보기 · 폴더와 무관, BR-O-21)
- 결정 (C1 · C2 병합 뒤): `ExplorerHost::forward_undo` (보기에 합성 Ctrl+Z 를 넘기는 경로) 는 연결하지 않음 (실측 안 됨, 이중 실행 취소 · 대체 경로 누락 위험) → O21 에서 삭제
- 숨긴 기본 보기 (LC-32) 는 만들지 않음 → O21 에서 `CLASS_UNDO_VIEW_HOST` · `IDC_UNDO_VIEW_HOST` · `undo_view_host_proc` 삭제
- 다시 실행 = `Windows.redo` 처리기 `{1CC6B704-D0F5-4DC3-A521-13620D89E8BC}` (같은 방식, 실제 기록으로는 확인 안 함 → O24)
- 실패 (처리기 만들기 · 실행) = Warn 로그, 앱 유지. 성공 = Info 로그 (경로 · pane · 동작 · 처리 시간 ms)
- 기본 보기 포커스의 Ctrl+Z · Y = 기본 보기 가속키 그대로 (`NativeView`), 주소창 편집 · 검색창 · 이름 편집 상자 = 글자 편집 (`TextEdit`)

## 9. 실측 · 확인 결과

| 항목 | 방법 | 결과 |
| --- | --- | --- |
| Ctrl+Shift+N 기본 처리 (BR-O-18, O13) | 셸 DLL 가속키 표 정적 덤프 (`RT_ACCELERATOR`) | shell32 기본 보기 표 (Ctrl+Z · Y · X · C · V · A, F2, Delete, Alt+Enter, Ctrl+Shift+1 ~ 8 등) 에 없음. 명령 40999 는 `ExplorerFrame.dll` (탐색기 창 틀) · shell32 파일 대화상자 틀 표에만 → `ops::pre_translate` 가 처리. core 키 표 `View` 맥락으로는 옮기지 않음 (O21 결정: 이름 편집 상자 제외 · 키 반복 처리를 이 함수가 맡음). 실제 키 입력은 O24 |
| 폴더 열기 동사 가로채기 범위 (BR-O-27, O13) | 정적 판단 (호스트 공개 인터페이스 = `IExplorerBrowserEvents`, `ICommDlgBrowser` · `2`) | "열기" (폴더) = 같은 보기 안 이동 (같은 pane). zip 기본 동작 = `OnDefaultCommand` (U2). "새 창에서 열기" · "파일 위치 열기" = 셸이 직접 탐색기 창을 엶 (호스트 콜백 없음, README 기록). Winder 화면 메뉴는 앱 처리 동사로 가로챔. O24 확인 |
| 폴더 트리 기본 기능 (O16 · O17) | 같은 스타일 `INameSpaceTreeControl` 임시 시험 창 | 우클릭 메뉴 · 드롭 대상 (`SysTreeView32` OLE 등록) · F2 편집 모두 있음 → C-14 · C-15 연결 · 키 추가 없음. 드래그 시작 · Delete 는 O24 수동 |
| 진행률 창 부모 (O14) | 6절 결정 | O24 `closewait` 에서 확인 |
| `UndoMethod` (O18) | 8절 | `ShellCommand` 확정 |
| 단추 접근성 · 활성 (smoke) | debug 실행 + UI Automation 이름 · 활성 읽기 | 이름 7개 = 문자열 표, 선택 없음 = 새 폴더 · 속성만 활성, 항목 선택 뒤 잘라내기 · 복사 · 이름 바꾸기 · 삭제 활성 |
| UIA Invoke | 속성 단추에 Invoke 패턴 | 자체 그리기 단추는 관리 코드 UIA 클라이언트에서 Invoke 미지원 (U2 이동 버튼과 같음). 키보드 · 마우스는 정상. 내레이터는 O24 (필요하면 표준 단추 + `NM_CUSTOMDRAW`) |

- GUI smoke 실행은 실제 파일 조작 · 클립보드 쓰기 · 실행 취소 기록 없음. C2 실측용 실제 실행 취소 기록 2건 중 1건 ((2) 시험분) 은 되돌리지 못한 채 시험 폴더를 지움 (사용자 파일 영향 없음)

## 10. Phase E 정리 (O21)

| 항목 | 처리 |
| --- | --- |
| `#[allow(dead_code)]` | `UiEvent::Ops` (`win/mod.rs`), `shell_ui::{selection, drop_probe, DropProbe}` 표시 삭제 (모두 사용됨) |
| `ExplorerHost::forward_undo` | 삭제 (8절 결정), `explorer.rs` 머리말 갱신 |
| 숨긴 기본 보기 부품 | `CLASS_UNDO_VIEW_HOST` · `IDC_UNDO_VIEW_HOST` · `undo_view_host_proc` · `register_u3_classes` 삭제, `CLASS_NAMES` 11 → 10. `IDC_NAME_EDIT` 401 은 U4 예약으로 문서화해 유지 |
| `MenuOutcome::Rename` | 삭제 (`winder-shell` `menu.rs`) |
| 쓰지 않는 문구 · 함수 | `StrKey::Recycled` · `RecycleFailed` · `ColumnInvalidChars`, `recycle::recycled_message`, `rows::invalid_name_chars` 와 그 시험 삭제 |
| 진단 문맥 검사 | `ui_strings.rs` `DIAGNOSTIC_CALLS` 에 `not_started` 추가, `winder-shell` `fileop.rs` 의 `check:diagnostic-context` 표시 6줄 삭제 |
| 문서 주석 | `undo.rs` "잠정값" → O18 확정, `keymap.rs` 트리 파일 키 = 없음 · Ctrl+Shift+N 처리 위치, `tests/undo.rs` 확정값 단언 (`NON_VIEW_UNDO_METHOD == ShellCommand`) |
| Ctrl+Shift+N 키 표 이동 | 하지 않음 (9절) |

## 11. 시험

| 파일 | 내용 |
| --- | --- |
| `tests/ids.rs` | 새 ID 고정 값 (250 ~ 256 · 401), Windows 11 순서, 고유 · U2 단추와 안 겹침, 범위 겹침, U3 타이머 번호, 클래스 이름 규칙 (10개) |
| `tests/layout.rs` | 명령 모음 배치 (넓은 창 · 최소 창 배율 100 ~ 300% · 좁은 막대 · 배율 200% · 원점 아닌 막대) |
| `tests/keys.rs` | Winder 화면 맥락, 맥락별 파일 키 · 실행 취소, 실행 취소 키의 포커스 맥락, 파일 키 → 명령, F6 순환, 편집 상자 시작 선택 · 금지 문자 차단 |
| `tests/crumbs.rs` | 드롭 구간 판별 (이름 · `>` · `«` · 빈 곳), 구간 가운데 좌표 |

- 자동 시험은 시스템 클립보드 · 휴지통 · 셸 실행 취소 기록을 쓰지 않음 (화면 계층 시험 = 순수 함수만)
- O21 기준 `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · workspace 시험 552 통과 · 3 무시 · 소스 검사), `cargo build --workspace --release` 경고 없음

## 12. 남은 위험 · O24 확인 항목

| 항목 | 내용 |
| --- | --- |
| 기본 보기 폴더 열기 동사 (BR-O-27) | "새 창에서 열기" · "파일 위치 열기" 가 탐색기 창으로 열리는지 |
| 진행률 창 (BR-O-04) | `HideWindow` 뒤 진행률 · 충돌 창이 보이는지 (`closewait` `progress_shown_ms`) |
| 실행 취소 기록 공유 (M-08) | Winder 조작을 탐색기 Ctrl+Z 로 되돌릴 수 있는지, 다시 실행 (`Windows.redo`) 실제 동작, 큰 조작 되돌림의 UI 정지 (로그 처리 시간) |
| 확장명 숨김 이름 바꾸기 | `IFileOperation::RenameItem` 이 숨긴 확장자를 유지하는지 |
| Ctrl+Shift+N | 실제 키 입력으로 새 폴더 + 이름 편집, 이름 편집 상자 안에서는 무시 |
| 접근성 | 자체 그리기 단추의 내레이터 동작 (UIA Invoke 미지원) |
| 셸 명령 처리기 CLSID | 코드에 고정 (실행 중 레지스트리 안 읽음). Windows 업데이트로 바뀌면 Warn + 동작 없음 |
| 화면 흐름 | 7절 흐름 (금지 문자 풍선 · 포커스 잃음 확정 · 새 폴더 뒤 편집 상자 · breadcrumb 드롭 강조 · 다른 앱에서 드롭) GUI 수동 확인 |

## 13. O24 결함 수정 (D-1 ~ D-3, 2026-12-08T15:42Z)

사용자 결정 A (audit 2026-12-08T15:17:44Z), 근거 = `verification-report.md` 3절.

| 결함 | 수정 | 위치 |
| --- | --- | --- |
| D-1 기본 보기 Ctrl+V 동기 복사 | 붙여넣기 키 (Ctrl+V · Shift+Insert, 다른 수정 키 없음) 를 `ops::pre_translate` 가 단축키 표 · 기본 보기 가속키 앞에서 가로채 `PasteRequested(pane, DefaultView, 지금 위치)` (명령 모음 붙여넣기와 같은 조작 스레드 경로). 판정 = 순수 함수 `keys::view_paste_key` (`ViewKeyPlace` = 기본 보기 / 그 안 편집 상자 / 밖, 자동 반복 = 삼킴, 붙여넣기 단추 비활성 상태 = 기본 보기에 넘김). Ctrl+C · X 는 기본 보기 그대로 (클립보드 쓰기만) | `win/app/ops.rs` `paste_key`, `keys.rs` |
| D-2 breadcrumb 놓기 동기 복사 | `CrumbResolver::submit_drop` = core `drop_request` → `UiEvent::Command(FileOpRequested(Copy · Move, 출처 Breadcrumb))` 를 우편함에 넣고 바로 돌아감 (OLE 드래그 루프 안에서 `reduce` 를 돌리지 않음). 셸 쪽 판단은 `shell-summary.md` 8절 | `win/app/shell_ui.rs` |
| D-3 release 결과 로그 없음 | `log_op_result` 의 완료 · 일부 중단 · 복원 · 취소 Info 줄을 `log::write_forced` 로 (조작 1건당 1줄). 실패 Warn 은 그대로 | `win/app/ops.rs` |

- 측정 연결: `OpsDriver::view_shortcut` 이 메시지 루프와 같은 순서 (`u3_pre_translate` → 보기 가속키) 로 키를 넘김. 새 경로 `ShortcutPath::Winder`
- 알려진 항목: 기본 보기 우클릭 메뉴 "붙여넣기" · 폴더 트리 붙여넣기 = 기본 기능 그대로 (UI 스레드 동기), 클립보드 상태를 아직 모를 때의 Ctrl+V = 기본 보기 가속키 (예전 동작)
- 시험: `tests/keys.rs` 붙여넣기 키 2개 (Winder 경로 · 자동 반복, 편집 상자 · 밖 · 비활성 · 다른 조합)
