# 진입점 · 측정 · 검증 메뉴 요약 - U3 file-operations (`winder-app` + `ops_measure`)

- 계획 Step O19 · O20 결과 (`aidlc-docs/construction/plans/file-operations-code-generation-plan.md` 5절 Phase D)
- 진행 방식: 트랙 C1 (`u3-ui-ops`) · C2 (`u3-ui-shell`) 와 별도 git worktree (`u3-app` 브랜치, 기준점 = C0 `89d659e`) 에서 병렬 진행. 소유 파일 = `crates/winder-app/**`, `crates/winder-ui/src/win/app/ops_measure.rs`, `crates/winder-ui/src/win/probe.rs`. `win/app.rs` · `lib.rs` · `ids.rs` 는 고치지 않음 (C0 연결 줄로 충분, Phase E 병합 목록 추가 없음)
- 기준: nfr-design LC-33 (측정 지점), `tools/measure-ops.ps1` 머리말 (명령줄 · CSV 계약, 트랙 T), handoff "From C0" (`OpsDriver` · 연결점) · "From track B" (`OpPanicSite`, `arm_op_panic`, `RunnerStats.file_ops_running`, `dragdrop::shell_target_lookups`)
- `winder-app` 은 `#![forbid(unsafe_code)]` 그대로. Win32 호출 (키 상태 · 드롭 대상 · 창 찾기 · 메시지 게시) 은 `ops_measure.rs` 에만, 블록마다 `// SAFETY:`
- 최종 상태 (main 병합 · O21 정리 뒤): 트랙 C1 · C2 함수 (`ops::on_command_button` · `ops::select_items` · `ops::selection` · `shell_ui::drop_probe`) 가 모두 연결되어 `OpsDriver` 가 실제로 동작. O21 에서 `shell_ui::{drop_probe, DropProbe, selection}` 의 `#[allow(dead_code)]` 삭제, `OpsDriver` 문서 주석 갱신. 6절 의존 동작은 O24 측정 · GUI 실행에서 확인
- 실행 취소 (O18 확정 `UndoMethod::ShellCommand`): TV-06 확인 목록 AC-07-1 의 Ctrl+Z 는 기본 보기 포커스면 기본 보기 가속키, 명령 모음 · 트리 · 주소창 표시 모드 포커스면 셸 명령 처리기 `Windows.undo` · `Windows.redo` (`IExplorerCommand::Invoke`, `win/undo_view.rs`). 측정 · 검증 코드는 실행 취소를 직접 부르지 않음
- 측정 모드 비용: 관찰자가 없으면 연결점은 스레드 지역 값 1개만 봄 (release). debug 는 검증 요청 확인용 원자 값 1회 더 (`after_message`)

## 1. 파일 (수정 · 신규)

| 파일 | 구분 | 주요 항목 | 내용 | Step |
| --- | --- | --- | --- | --- |
| `winder-app/src/launch.rs` | 수정 | `OpsScenario` (5개) · `OpsVia` (`button` · `paste`) · `OpsArgs`, `AppArgs.ops`, `--measure-ops` · `--measure-src` · `--measure-dst` · `--measure-via` (`--measure-out` 재사용) | 우선순위 = 조작 측정 > 폴더 측정 > 시작 측정. 시나리오 · 원본 · (clipboard 밖) 대상 중 하나라도 없으면 측정 안 함 + 경고 1건 (보통 창) | O19 |
| `winder-app/src/measure.rs` | 수정 | `pub mod ops` | 분기 (CSV · 메모리 도구 공유) | O19 |
| `winder-app/src/measure/ops.rs` | 신규 | `OpsRun` (상태 기계) · `OpsUi` (주 창 조작 추상) · `OpsMeasureObserver` (`OpsObserver` 구현) · `OpsMetrics` · `csv_row` · `CSV_HEADER` · `drag_plan` · `epoch_ms` | 시나리오 실행 · CSV 1줄 · 스스로 종료 (2절) | O19 |
| `winder-app/src/main.rs` | 수정 | `config.ops_observer` | `--measure-ops` 면 관찰자 연결, 자동 검증 관찰자 없음 | O19 |
| `winder-ui/src/win/app/ops_measure.rs` | 채움 | `OpsObserver { point, tick, teardown }`, `OpsPoint`, `OpsDriver` (3절), `OpsButton` · `ViewShortcut` · `ShortcutPath` · `OpsCount`, `OpsFault::{ALL, name, marker}`, debug `arm_fault` · `disarm_fault` · `debug_drag` · `DragCheck` · `post_clipboard_update` | 측정 지점 · 관찰 · 입력 흉내, 검증 요청 (UI 스레드 실행) | O19 · O20 |
| `winder-ui/src/win/probe.rs` | 수정 | `UiSnapshot` + `ops_running` · `shell_refs` · `closing` · `clipboard_has_files` · `op_threads`, debug `arm_fault` · `disarm_fault` · `fire_fault` | U3 상태 요약 (`ops_measure::fill_snapshot` 이 채움), 화면 계층 주입 지점 슬롯 (셸 `OpPanicSite` 슬롯과 별개) | O20 |
| `winder-app/src/verify/system.rs` | 수정 | `u3_panic_injection`, `progress_sink_copy` (TV-06 (4)), `stuck_copy` (TV-07 (7)), `inject_marked` (일반화), `report_u3` · `drag_once` · `menu_once` | 4절 | O20 |
| `winder-app/src/verify/screen.rs` | 수정 | TV-03 5단계 · TV-07 (7) 연결, 확인 목록 문구 | 4절 | O20 |

## 2. `--measure-ops` (LC-33, O19)

### 2.1 명령줄 · CSV (트랙 T 계약)

```text
winder.exe --measure-ops <clipboard|longcopy|concurrent|drag|closewait> --measure-src <폴더>
           [--measure-dst <폴더>] [--measure-via button|paste] --measure-out <csv>
```

- CSV 열 = `scenario, clip_set_ms, clip_notify_ms, op_submit, op_done, progress_shown_ms, op_threads_before, op_threads_max, op_threads_after, ui_max_ms, probe_max_ms, pws_start_mb, pws_max_mb, pws_end_mb, close_req, last_op_end` + 선택 열 `profile`. 파일이 없거나 비었으면 머리줄 먼저 (U1 `append_row` 공유). 시각 = Unix epoch ms UTC, 시간 = ms 소수 1자리, 메모리 = MB, 없는 값 = 빈 칸
- 기본 CSV = `%LOCALAPPDATA%\Winder\verify\ops-runs.csv`. `exit` 시각 · 프로세스 스레드 수는 스크립트가 잼

### 2.2 시나리오 진행

공통: 첫 폴더 표시 (`ready`) + 1초, 보조 스레드 (STA) 가 원본 열거 (`resolve_path` + `enumerate`, zip 포함) · `concurrent` 대상 (`<dst>\op-1` ~ `op-8`) 해석을 끝내면 시작. 원본 열기 = 주소 제출 (`AddressSubmitted`), 도착 = 이동 호출 (`Effect::Navigate`) 수 증가 + 이동 · 요청 · 해석 끝 + 보기 항목 수 ≥ 원본 항목 수. 전체 선택 = `ops::select_items(원본 항목)` → 보기 선택 수 ≥ 원본 항목 수.

| 시나리오 | 진행 (`*` = 측정 구간 시작: `ui_max` 0 · 응답 확인 시작 · 스레드 · 메모리 시작값) | 끝 판정 |
| --- | --- | --- |
| `clipboard` | 원본 열기 → 전체 선택 → `*` 명령 모음 잘라내기 10회 → 복사 10회 (150ms 간격) → 1초 대기 | 시간 (마지막이 복사 = 끝난 뒤 클립보드는 복사 상태) |
| `longcopy` `button` | 원본 열기 → 전체 선택 → 명령 모음 복사 → 대상 열기 → 붙여넣기 버튼 활성 (`command_states(.., state.clipboard, folder_caps)`) 대기 → `*` 명령 모음 붙여넣기 | 제출한 `Op` 결과 모두 + Winder 조작 0 |
| `longcopy` `paste` | 원본 열기 → 전체 선택 → 기본 보기 Ctrl+C → 대상 열기 → 300ms → `*` 기본 보기 Ctrl+V (`op_submit` = 호출 시각) | 셸 참조가 생겼다가 0 (5초 안에 안 생기면 Ctrl+V 호출이 돌아온 시각) |
| `concurrent` | `*` `FileOpRequested(Copy)` 8건 연달아 (원본 전체 → `op-1` ~ `op-8`, 출처 = 명령 모음) | 8건 결과 모두 + Winder 조작 0 |
| `drag` | `<dst>\d1\d2\d3` 열기 → 드롭 대상 (`shell_ui::drop_probe`) 에 d1 · d2 · d3 구간이 보일 때까지 200ms 마다 재시도 → `*` 원본 항목 데이터 객체 (시스템 클립보드 안 씀) 로 d3 → d2 → d1 → d2 → d1 위 (구간마다 5회, 40ms 간격, 왼쪽 단추 + Ctrl = 복사) → d1 에 놓기 (`op_submit` = 놓기 호출) | 셸 참조가 생겼다가 0 (없으면 놓기 호출이 돌아온 시각). 놓기 효과가 복사가 아니면 실패 |
| `closewait` | `longcopy` 와 같음 + 조작 진행 중 (Winder 조작 또는 셸 참조 > 0) 300ms 뒤 `CloseRequested` (Ctrl+W 와 같은 명령) | 닫는 중 + 조작 0 · 셸 참조 0 = `last_op_end` (그 순간 기록, 프로세스는 500ms 확인 뒤 스스로 종료). 닫기 전에 끝나면 실패 |

- 끝난 뒤 500ms 더 지켜보고 (`ui_max` · 조작 스레드 끝) `op_threads_after` · `pws_end` · `ui_max` · `probe_max` 기록 (`closewait` 는 `last_op_end` 즉시)
- 실패 (단계마다 2분 · 시나리오 한도 150 / 1700 / 3500 s 초과, 준비 실패, 원본 비었음, 드롭 · 단축키 실패, 붙여넣기가 제출되지 않음) = CSV 줄 없이 Warn 로그 후 닫음 → 스크립트 "측정 줄 없음" = 측정 실패 (종료 코드 2)
- CSV 쓰기 = 보조 스레드. 그 밖 시나리오는 쓴 뒤 `CloseRequested`, `closewait` 는 관찰자 `teardown` 이 쓰기 스레드를 기다림 (종료 전에 줄이 남음)

### 2.3 측정 지점 (LC-33 → 구현)

| 지점 | 구현 |
| --- | --- |
| `clip_set` · `clip_notify` | C0 의 `span(OpsSpan::ClipSet · ClipNotify)` → `OpsPoint::Span` 최대값 (측정 구간 안만) |
| `op_submit` · `op_done` | `effect(SubmitTask(Op(n)))` 첫 시각 · `command(TaskFinished(Op(n)))` 마지막 시각 (제출한 `n` 만), 셸 경로 = 호출 시각 · 셸 참조 0 시각 |
| `progress_shown` | 관찰마다 이 프로세스의 보이는 `OperationStatusWindow` 창 (`FindWindowExW` + PID) → 첫 제출부터 |
| `op_threads` | `RunnerStats::file_ops_running` (시작 · 관찰 최대 · 끝) |
| `ui_max` | 메시지마다 LC-06 `last_busy` + 흉내 낸 입력 (주소 제출 · 버튼 · 단축키 · 복사 제출 · 드래그 · 닫기) 처리 시간 |
| `probe_max` | `ResponsivenessProbe` (측정 구간 시작에 시작, 끝에 읽고 UI 스레드 밖에서 멈춤) 최장 무응답 |
| `pws` | `metrics::memory_usage().private_working_set` (시작 · 100ms 마다 최대 · 끝) |
| `close_req` · `last_op_end` | `command(CloseRequested)` 시각 · 관찰에서 닫는 중 + `ActiveOps::is_idle` 이 처음 참인 시각 |

### 2.4 입력 흉내 방식 (`OpsDriver`)

| 입력 | 방식 |
| --- | --- |
| 명령 모음 버튼 | `ops::on_command_button(id, 자식 창에서 찾은 버튼 핸들)` (BN_CLICKED 와 같은 C1 처리) |
| 기본 보기 Ctrl+C · Ctrl+V | 보기 포커스 → 이 스레드 키 상태만 Ctrl 누름 (`SetKeyboardState`, 끝나면 되돌림) → `ExplorerHost::forward_accelerator(WM_KEYDOWN)` (실제 키와 같은 S3 경로). 보기가 받지 않으면 같은 보기 명령 (`WM_COMMAND` `FCIDM_SHVIEW_COPY` 0x7019 · `PASTE` 0x701A) + Info 로그. 시스템 입력 (`SendInput`) 은 쓰지 않음 |
| 드래그 | C2 `drop_probe` 의 드롭 대상 (등록한 것과 같은 판별기) 에 `DragEnter` · `DragOver` · `Drop` 직접 호출 (UI 스레드), 데이터 객체 = `clipboard::create_data_object(항목, None)` |
| Ctrl+W | `Command::CloseRequested` (키와 같은 명령) |

## 3. `OpsDriver` 메서드 (UI 스레드, 관찰자 전용)

`handle` · `hwnd` · `ready` · `open` · `nav_calls` · `nav_settled` · `items` · `selected` · `select_items` · `press` · `paste_enabled` · `view_shortcut` · `copy_to` · `close_window` · `ops` · `op_threads` · `progress_visible` · `drag_prepare` · `drag_over` · `drag_drop` · `drag_cancel` · `ui_max` · `reset_ui_max` · `stop`

## 4. 검증 메뉴 확장 (debug, O20)

| TV | 단계 | 실행 | 자동 확인 | 대상 |
| --- | --- | --- | --- | --- |
| TV-03 | 5. U3 경계 패닉 주입 (`u3_panic_injection`) | 자동 (`--verify safe`) 가능: 시스템 클립보드 · 파일을 바꾸지 않음 | 지점마다 패닉 줄 1 · Error 줄 1 · 창 응답 · 주입 뒤 같은 기능 다시 동작 | NFR-08, AC-08-4 |
| | - `OpsFault::ClipboardNotify` | 주 창에 `WM_CLIPBOARDUPDATE` 게시 (C0 `catch_panic` 경계) | 다시 게시 → 새 Error 줄 없음 | |
| | - `OpPanicSite::DropTarget` | 검증 스레드 → `ops_measure::debug_drag` (측정 타이머 메시지 게시로 UI 스레드에서 실행) → breadcrumb 마지막 구간 들어옴 → 떠남 (놓기 없음) | 다시 들어옴 성공 · 셸 드롭 처리 조회 수 | |
| | - `OpsFault::SurfaceMenu` | 칼럼뷰 시험 패널 열기 → 키보드식 메뉴 (`WM_CONTEXTMENU`) → 보이면 Esc | 다시 열면 메뉴 보임 → 닫힘 | |
| TV-06 | (4) Winder 복사 + `OpPanicSite::ProgressSink` (`progress_sink_copy`) | 요청 실행만 (셸 실행 취소 기록에 남음) | 조작 완료 (대상 내용 같음) · 조작 0 · 스레드 0 · 패닉 줄 1 · Error 줄 1 · 창 응답 | NFR-08, NFR-11 (1) |
| | 확인 목록 AC-07-1 | 명령 모음 조작 뒤 Ctrl+Z | 수동 | AC-07-1 |
| TV-07 | (7) 응답 없는 문서용 주소 (`\\192.0.2.x\winder-verify`) 로 Winder 복사 (`stuck_copy`) | 요청 실행만 (SMB 연결 대기, Windows 오류 대화상자 가능) | 조작 스레드 대기 중 같은 창 이동 · 다른 Winder 복사 (10초 안) · UI 응답 (감시 + `ResponsivenessProbe`), 막힌 조작이 있는 동안 Ctrl+N 새 창 3개 (U2 `new_windows` 재사용: 새 프로세스 · 1개 종료 뒤 나머지 유지), 막힌 조작 끝 (150 s 한도, 기록만) | NFR-06, NFR-07 |
| | 확인 목록 NFR-07 숨김 | 창을 닫아 숨김 프로세스가 남은 동안 새 창 · 숨김 프로세스 강제 종료 | 수동 (`measure-ops closewait` 가 숨김 → 종료 시간) | NFR-07 |

- 휴지통 배너 대기 없음: U1 휴지통 배너는 사라짐 (BR-O-35). TV-06 은 상태 요약 `recycle_last` · `recycle_busy` 만 봄 (변경 없음), 자동 실행 끝 대기 (`run_plan`) 는 검증 결과 배너 (`TV-xx` 로 시작) 만 봄
- 주입 판정 · 문구는 U2 `panic_injection` 과 같음. 불리지 않은 지점 = 실패가 아니라 확인 목록

## 5. 시험

| 시험 | 대상 |
| --- | --- |
| `launch::tests::ops_measure_takes_the_script_contract` · `ops_measure_defaults_and_rejections` | 계약 명령줄, 우선순위, 기본값 (`button`, clipboard 대상 없음), 거부 (대상 · 원본 없음, 모르는 시나리오 · 경로) |
| `measure::ops::tests` (가짜 `OpsUi`) | `concurrent` 8건 제출 · 마지막 결과 · 스레드 0 → 8 → 0, `clipboard` 잘라내기 10 → 복사 10 · 측정 전 지점 버림, `closewait paste` 진행 중 닫기 · `last_op_end`, `closewait` 닫기 전에 끝나면 실패, `drag` 구간 순서 · d1 놓기 · 셸 참조 끝, 멈춘 단계 = 기록 없이 실패, 드래그 계획, CSV 열 수 · 계약 순서 · epoch 변환 |
| 연기 실행 1회 (debug, 이 PC) | `concurrent` 작은 임시 폴더 (파일 3개 → `op-1` ~ `op-8`): 8건 완료, `op_threads` 0 · 8 · 0, `ui_max` 3.1ms, `probe_max` 0, 종료 코드 0, CSV 1줄. 임시 폴더 삭제 (복사 8건은 셸 실행 취소 기록에 남음) |

`tools/check.ps1` 통과 (fmt · clippy `-D warnings` · test · 소스 검사). release clippy 도 통과. 전체 측정 (`tools/measure-ops.ps1`, 약 10GB) 은 O24.

## 6. 병합 뒤 확인할 C1 · C2 의존 동작 (O24)

| 의존 | 쓰는 시나리오 · 검증 | 확인할 것 |
| --- | --- | --- |
| C1 `ops::select_items` → `ExplorerHost::select_items` | clipboard · longcopy · closewait (전체 선택) | 1만 항목 · zip 1만 항목 선택이 끝나 보기 선택 수가 원본 수에 닿는지 (2분 한도) |
| C1 `ops::on_command_button` (+ `ops::selection`) | clipboard (잘라내기 · 복사), longcopy · closewait `button` (복사 · 붙여넣기) | 빈 대상 폴더에서 붙여넣기 버튼 처리 (선택 0개 스냅샷) |
| C1 클립보드 등록 (`AddClipboardFormatListener` → `ClipboardChanged`) · `Described` 의 `FolderCaps` | `button` 붙여넣기 활성 대기, `clip_notify` | `paste_enabled` 가 참이 되는지, `clip_notify_ms` 값이 있는지 |
| C1 `ProcessRef` 등록 (`WM_APP_REFS` → `ShellRefsChanged`) | `paste` · drag 끝 판정, closewait `last_op_end` | Ctrl+V · 드롭 뒤 셸 참조가 생기는지 (안 생기면 끝 = 호출 시각, closewait `paste` 는 닫자마자 종료) |
| C1 `hide_window` (BR-O-04 부모 유지) | closewait | 숨긴 뒤 진행률 창이 보이는지 (`progress_shown_ms`) |
| C2 `shell_ui::drop_probe` (breadcrumb 등록 · `crumb_points`) | drag, TV-03 `DropTarget` | 구간 이름이 `d1` · `d2` · `d3` 로 나오는지, 놓기 효과 = 복사 |
| C2 `column.rs` 메뉴 경계의 `fault(OpsFault::SurfaceMenu)` (메뉴 표시 전) | TV-03 `SurfaceMenu` | 주입 시 메뉴 안 뜸 + `MenuFailed` Warn, 다시 열면 메뉴 |
| 기본 보기 Ctrl+C · Ctrl+V 가속키 (`forward_accelerator`) | `paste` 경로 | 가속키로 처리되는지 (보기 명령 대체 Info 로그가 없어야 실제 키 경로) |

## 7. 스크립트 · 검사 규칙 (트랙 T, O11 · O21 기준)

| 항목 | 내용 |
| --- | --- |
| `tools/measure-ops.ps1` | 시험 파일 (`%TEMP%\winder-measure\ops\`, 끝나면 삭제) 생성 → 시나리오 · 경로 (`-Via button,paste`) 마다 `-Runs` 회 (기본 10) 새 프로세스로 `--measure-ops` 실행 → 중앙값 · 최소 · 최대 · 판정. 디스크 여유 약 10.2GB 부족 = 종료 코드 2 (아무것도 만들지 않음), `-CheckFixtures` = 작은 파일만 만들고 지움 (exe 실행 없음). 판정: `ui_max_ms` · `probe_max_ms` ≤ 50, `clip_set_ms` · `clip_notify_ms` ≤ 50, `concurrent` `op_threads_after` = 0, `closewait` 종료 - `last_op_end` ≤ 2000ms. 사용법 = README "파일 조작 측정 (U3)" |
| `tools/check.ps1` 파일 API 금지 (AC-04-5 · BR-O-03 · NFR-11) | 파일 복사 · 이동 · 삭제 API (`CopyFile*` · `MoveFile*` · `DeleteFile*` · `RemoveDirectory*` · `SHFileOperation*` · `std::fs::{copy, rename, remove_*, hard_link}` 등) 모든 crate 0건. 예외 = `winder-shell` 자체 파일 모듈 줄 끝 `check:allow-own-file` (현재 `log.rs`), 시험, debug 검증 도구. 주석 줄 제외 |
| `tools/check.ps1` fileop 모듈 규칙 | `IFileOperation*` · `FileOperation` CLSID · `PerformOperations` = 첫 15줄에 `check:fileop-module` 이 있는 `crates/winder-shell/src/` 모듈에만 (`fileop.rs` · `recycle.rs`) |
| `cargo test` 한글 리터럴 (`winder-core/tests/ui_strings.rs`) | 사용자 문구는 문자열 표에만. U3 에서 진단 호출 목록 `DIAGNOSTIC_CALLS` 에 `not_started` 추가 (O21, 시작 전 실패 문맥 표시 6줄 삭제) |
| `cargo test` 키 표 · 문자열 전수 | `tests/keymap.rs` 같은 맥락 중복 0건 (U3 `Column` · 실행 취소 줄 포함), `tests/strings.rs` 문자열 전수 (O21 에서 쓰지 않는 3개 삭제 뒤 통과) |

- O21 결과: `cargo build --workspace --release` 경고 없음, `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · workspace 시험 552 통과 · 3 무시 · 소스 검사)

## 8. O24 결함 수정 뒤 측정 변경 (2026-12-08T15:42Z)

- `paste` (기본 보기 Ctrl+V): 쉬는 시간 300 ms 뒤 붙여넣기 단추가 켜질 상태 (`paste_enabled`) 를 최대 5 s 더 기다렸다 보냄 (D-1 수정 뒤 Ctrl+V 는 그 상태에서만 Winder 붙여넣기)
- 끝 판정: Ctrl+V · 드롭이 Winder 조작을 제출하면 (`OpSubmitted` 지점) 셸 참조 유예 (5 s) 판정 대신 Winder 조작 판정 (결과 모두 + 셸 참조 0), `op_done` = 조작 결과 시각
- 시험: `measure/ops.rs` 2개 추가 (Winder 붙여넣기 · Winder 드롭 복사의 끝 판정), `closewait paste` 시험은 붙여넣기 단추 켜짐 상태로
