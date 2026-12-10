# 시스템 연동 계층 요약 - U1 foundation (`winder-shell`)

- 계획 Step M10 ~ M15 결과 (`aidlc-docs/construction/plans/foundation-code-generation-plan.md` 4절 D)
- 위치: `crates/winder-shell/src` (15개 모듈 + `task/` 4개 파일), 시험 `crates/winder-shell/tests` (9개 파일)
- 기준: business-rules (BR-F-10 ~ 16, 20 ~ 25, 30 ~ 39, 40 ~ 53, 60 ~ 63, 70 · 72 · 82), logical-components (LC-01 ~ 14), spike-report (2.2b · 2.5 · 2.6 · 3절)
- `winder-core` 는 바꾸지 않음 (core 의 포트 · 판정 함수를 그대로 사용)
- `unsafe` 는 이 crate 에만, 블록마다 `// SAFETY:` 주석 (workspace lint `undocumented_unsafe_blocks` 통과)

## 1. 모듈

| 모듈 | 주요 타입 · 함수 | 내용 | Step | 실행 스레드 |
| --- | --- | --- | --- | --- |
| `boundary` | `guard`, `guard_callback`, `guard_callback_hr`, `catch_panic`, `install_panic_hook`, `ShellResultExt::or_shell`, `shell_error`, `win32_error`, `log_error` | 오류 경계 · 패닉 훅 · HRESULT → `AppError` | M10 | 전체 |
| `com` | `ComApartment::sta`, `ComApartment::ole` | COM 아파트 RAII (`Send` 아님, 같은 스레드에서 해제) | M10 | 전체 |
| `system` | `os_info` · `os_build` (`RtlGetVersion`), `local_app_data`, `app_data_dir`, `log_dir`, `verification_log_path`, `exe_path`, `now_ms`, `current_thread_id` | OS 버전 · 경로 · 시각 | M10 | 전체 |
| `log` | `Logger`, `LogConfig`, `LoggerStats`, `init`, `global`, `write`, `write_at`, `write_forced`, `enabled`, `debug_output`, 매크로 `log_error!` · `log_warn!` · `log_info!` · `log_debug!` · `log_at!` | LC-07 Logger | M11 | 전체 (프로세스 안 `Mutex`) |
| `sync` | `OwnedHandle`, `NamedMutexGuard`, `create_instance_marker`, `wait_pumping`, `pump_messages`, `WaitOutcome` | 커널 개체 · 이름 있는 뮤텍스 · 메시지 처리하며 대기 | M11 · M12 | 전체 |
| `pidl` | `Pidl`, `is_well_formed` | `ItemId` (절대 PIDL 바이트) 소유 · 검사 · 변환 | M12 | 전체 (이름 · 경로 조회는 작업 스레드 권장) |
| `task` | `TaskRunner`, `TaskRunnerConfig`, `RunnerStats`, `FileOpQueue`, `TaskHandler`, `TaskContext`, `TaskEventSink`, `TaskEvent`, `CancelToken` | C-16 TaskRunner (LC-01 ~ 03), LC-14 FileOpQueue | M12 | 작업 · 파일 조작 · 감시 스레드 |
| `shell_tasks` (작업 스레드 모듈) | `ShellTaskHandler`, `EnumOptions`, `Verifier`, `enumerate`, `icons`, `icon_index`, `resolve_path` | 열거 · 아이콘 · 경로 해석 (BR-F-82) | M12 | 작업 스레드 |
| `recycle` (작업 스레드 모듈) | `recycle_items`, `restore`, `recycle_bin_entries` | LC-13 RecycleOps (BR-F-50 ~ 53) | M13 | 파일 조작 스레드 |
| `registry` | `HkcuRegistry` (`RegistryPort`), `TEST_ROOT`, `read_dword`, `key_exists`, `delete_test_tree`, `delete_key_if_empty` | HKCU 값 단위 읽기 · 쓰기 · 삭제 | M13 | 호출 스레드 |
| `agent` | `run_agent`, `AgentArgs`, `AgentExit`, `AgentInstance`, `ProcessAgent` (`AgentPort`), `agent_command_line`, `encode_combo` · `decode_combo` · `encode_reply` · `decode_reply`, `WM_AGENT_*` | 실행 단축키 상주 프로세스 (BR-F-48) | M13 | 상주 프로세스 메시지 루프 / 호출 스레드 |
| `hotkey` | `LaunchHotkey` (`for_current_exe`, `enable`, `disable`, `apply`, `status`, `startup_notice`, `save_dismissal`) | C-18 실제 포트 묶음 | M13 | UI 스레드 (짧은 호출) |
| `theme` | `current_theme`, `accent_color`, `accent_on_title_bar`, `is_high_contrast`, `system_colors` | 강조색 · 제목 표시줄 설정 · 고대비 · 시스템 색 | M13 | UI 스레드 |
| `metrics` | `memory_usage`, `process_memory_usage`, `since_process_start`, `MemoryUsage` | 메모리 · 프로세스 시작 후 시간 | M13 | 전체 |
| `menu` | `ContextMenu` (`for_items`, `for_background`, `summary`, `track`, `invoke`, `verb`), `show_for_items`, `show_for_background`, `handle_menu_message`, `MenuOutcome`, `MenuSummary` | C-14 클래식 전체 메뉴 호스트 | M13 | UI 스레드 (NFR-03 예외) |

- 작업 스레드 모듈 (`shell_tasks.rs` · `recycle.rs`) = 첫 줄에 `check:worker-module` 표시. 파일 열거 · 파일 조작 · 경로 해석 API 는 이 두 파일에만 있음 (AC-33-4, `tools/check.ps1` 소스 검사 통과)
- `log.rs` 의 로그 폴더 나열 1줄은 `check:allow-ui-thread` + 이유 주석 (순환할 때만, 순환 잠금 안)

## 2. winder-ui · winder-app 이 쓰는 공개 API

| 쓰는 곳 (Step) | API | 쓰는 방법 |
| --- | --- | --- |
| 시작 순서 (M20, BR-F-01) | `log::init(LogConfig::for_app())` → `boundary::install_panic_hook()` → `system::os_build()` + `winder_core::os::is_supported_build` → `ComApartment::ole()` | 로그 폴더 실패 = 디버거 출력만 (BR-F-03), OLE 실패 = 종료 코드 3 |
| 명령줄 분기 (M20, BR-F-46 · 48) | `winder_core::startup::parse_launch_args` → `HotkeyAgent { combo }` 면 `agent::run_agent(&AgentArgs::production(combo))` 후 `AgentExit::exit_code()`, `HotkeyOff` 면 `LaunchHotkey::for_current_exe()?.disable()` | 상주 실행 모드 · 복구 명령은 주 창을 만들지 않음 |
| 시작 요약 (M20, BR-F-02) | `metrics::since_process_start()`, `log::write_forced(LogLevel::Info, &timing.summary_line())` | release 에서도 1줄 |
| 작업 (M16 · M18, LC-04) | `TaskRunner::new(config, Arc::new(ShellTaskHandler::new()), sink)`, `submit(spec)` (`Effect::SubmitTask`), `cancel(&key)` (`Effect::CancelTask`), `start_remaining_workers()` (첫 프레임 뒤), `ShellTaskHandler::set_owner(Some(hwnd))` | `sink` = UI 의 `TaskEventSink` 구현 (공유 큐 + `PostMessage` 1회, 막지 않을 것), 받은 `TaskEvent::into_command()` 를 `reduce` 에 |
| 검증 (M21, BR-F-75) | `ShellTaskHandler::with_verifier(Arc<Verifier>)`, `menu::ContextMenu::summary`, `recycle::recycle_bin_entries`, `metrics::process_memory_usage(pid)` | `Verify(TvId)` 작업 실행 함수 |
| 실행 단축키 (M16 · M20) | `LaunchHotkey::apply(combo)` (`Effect::ApplyHotkey` → `Command::HotkeyToggled`), `startup_notice()` (첫 프레임 뒤 → `Command::HotkeyNotice`), `save_dismissal()` (`Effect::SaveNoticeDismissal`) | 모두 `guard` 안에서 실행 |
| 테마 (M16, BR-F-61) | `theme::current_theme()` (시스템 색 변경 알림 때 다시 읽어 `Command::ThemeChanged`), `theme::system_colors()` → `winder_core::theme::palette` | 색 상수는 core 에만 |
| 메뉴 (M17) | 우클릭 → `menu::show_for_items(owner, &ids, point)` / `show_for_background`, 창 프로시저 첫머리에서 `menu::handle_menu_message(msg, wparam, lparam)` | `MenuOutcome::Rename` 이면 제자리 편집 시작 |
| COM 콜백 (M16 · M17) | `#[implement]` 메서드 본문을 `guard_callback(이름, \|\| { ... })` 로 감쌈 | 패닉 → `E_FAIL`, Error 로그 1줄 |
| 창 프로시저 (M16, BR-F-14) | `boundary::catch_panic(이름, \|\| ...)` 로 잡고, `Err` 면 루프 밖에서 안내 후 종료 코드 4 | 훅이 이미 Error 로그를 남김 |

## 3. 업무 규칙 · AC · LC 대응

| ID | 구현 | 시험 (파일: 시험) |
| --- | --- | --- |
| BR-F-03 | `Logger::new` (폴더 생성 실패 → 디버거 출력만) | logger: `an_unusable_folder_means_debugger_output_only` |
| BR-F-04 · NFR-12 | `system::os_info` (`RtlGetVersion`) | system: `os_version_and_paths` |
| BR-F-10 · AC-31-1 | `guard`, `ShellResultExt::or_shell` (HRESULT → `Shell(hr)`) | boundary: `a_real_com_error_becomes_a_shell_error` |
| BR-F-11 · AC-31-2 | `guard_callback` (패닉 → `E_FAIL`), 휴지통 `PostDeleteItem` 콜백 | boundary: `a_panic_inside_a_com_callback_returns_e_fail_to_the_caller` |
| BR-F-12 · NFR-08 | `guard` · `catch_panic` (패닉 위치, Error 1줄) | boundary: `a_panic_inside_guard_fails_only_that_call`, `one_caught_panic_is_one_error_line_and_cancel_is_not_logged` |
| BR-F-13 | `task::execute` (작업마다 포착, 스레드 유지) | task_runner: `a_panicking_task_fails_alone_and_the_worker_keeps_running` |
| BR-F-14 · 15 | 로그만 쓰는 패닉 훅 (1회 설치, 재진입 방지 = core `PanicHookGuard`, 이전 훅 이어 부름), 창 프로시저용 `catch_panic` | boundary (훅 1회 설치 · 1줄 기록) |
| BR-F-16 · 37 | `guard` · `boundary::log_error` (취소 = 기록 안 함, 실패 = Warn, 패닉 = Error) | boundary: 위 1줄 시험 (cancel · io 표식) |
| BR-F-20 ~ 25 · AC-32-1 ~ 3 · LC-07 | `log::Logger` (줄마다 열고 닫기, `Local\Winder.LogRotate` 1초, 크기 재확인, 5 이상 잔여 삭제, 실패 쉼) | logger: 6개 (자식 프로세스 4개 동시 쓰기 + 순환 포함) |
| BR-F-30 · 31 · LC-01 · LC-02 | `TaskRunnerConfig::default` (min(4, 코어)), STA 작업 스레드, `DualQueue` (High 먼저, Low 512) | task_runner: `low_queue_overflow_cancels_the_oldest_and_high_runs_first` |
| BR-F-32 · 33 | 같은 보기 key = 대기 작업 제거 + 실행 중 취소 토큰, `Op` = 대체 없음, 세대 판정은 `reduce` | task_runner: `the_same_key_supersedes_queued_and_cancels_running_tasks` |
| BR-F-34 | `CancelToken` (열거 · 아이콘 · 휴지통 목록 항목마다 확인) | shell_tasks: `this_pc_enumerates_and_cancellation_stops_early` |
| BR-F-35 · NFR-06 | `SlowWatch` + 감시 스레드 (첫 결과 없이 300ms → `Slow` 1회) | task_runner: `slow_signal_fires_once_300ms_after_submit_without_a_first_result` |
| BR-F-36 | `TaskEventSink` 로만 전달 | 모든 task_runner 시험 |
| BR-F-38 · LC-14 | `FileOpQueue` (전용 STA 스레드, FIFO, 취소 · 폐기 없음) | task_runner: `file_ops_run_in_order_none_dropped_even_while_view_workers_are_blocked`, `a_standalone_file_op_queue_keeps_order_and_cancels_after_shutdown` |
| BR-F-39 · LC-03 | `Pool::supervise` (core `plan_supervision`: 막힘 = 풀에서 빼고 보충, 최대 4, 넘으면 Warn) | task_runner: `a_stuck_worker_is_replaced_up_to_the_limit_and_exits_after_its_task` |
| BR-F-70 · 72 | `enumerate` (적응형 묶음, 절대 PIDL, 빠른 아이콘), `icons` | shell_tasks: `a_folder_resolves_to_a_pidl_and_enumerates_in_batches` |
| BR-F-82 | `resolve_path` (작업 스레드, 도달성 확인, 폴더만) | shell_tasks: 4개 (해석 · 거부 · 작업 스레드 실행) |
| BR-F-40 · NFR-13 | `HkcuRegistry` (HKCU 만, 허용 대상만 쓰기 · 삭제, 키 삭제 없음) | registry: `the_registry_port_and_engine_round_trip_under_the_test_key_only`, 단위 시험 2개 |
| BR-F-41 · 42 · 43 · NFR-14 · AC-20-2 · AC-20-3 | core 엔진 + `HkcuRegistry` + `ProcessAgent` (`LaunchHotkey`) | agent: `enable_and_disable_with_the_test_key_and_a_real_agent`, registry 시험 |
| BR-F-44 · AC-20-4 | `LaunchHotkey::startup_notice` · `save_dismissal` (판정 = core) | core 시험 (shell 은 연결만) |
| BR-F-46 | `LaunchHotkey::disable` (`--hotkey-off` 가 부름) | agent: 위 시험의 끄기 |
| BR-F-47 | `ProcessAgent::start_or_reregister` 검증, `decode_combo` 거부 | 단위: `combos_and_replies_round_trip` |
| BR-F-48 · NFR-18 | `run_agent` (뮤텍스 세션당 1개, 메시지 전용 창, `RegisterHotKey(MOD_NOREPEAT)`, `WM_HOTKEY` → `CreateProcessW` + `AllowSetForegroundWindow`, 조합 변경 메시지 다시 등록, 키보드 훅 없음) | agent: 4개 (등록 · 다시 등록 · 종료, 세션당 1개, 사용 중 조합, 보이는 창 0개 · 개인 작업 집합 0.8 MB) |
| BR-F-50 ~ 53 · LC-13 | `recycle_items` (플래그 · `$R` 경로 · 시작 시각), `restore` (휴지통 열거 + core `pick_restore` + `undelete`) | recycle: 목록 읽기 · 일치 없음 = `NotFound` (왕복은 `#[ignore]`) |
| BR-F-60 ~ 62 · AC-25-1 · AC-25-3 | `theme::current_theme` 등 | system: `theme_detection_reads_without_changing_anything` |
| BR-F-63 · AC-25-2 | shell 에 색 상수 없음 | `tools/check.ps1` 소스 검사 |
| AC-33-4 | 작업 스레드 모듈 표시 | `tools/check.ps1` 소스 검사 |
| AC-34-4 · NFR-13 | 네트워크 API · HKLM 없음 | `tools/check.ps1` 소스 검사 |
| LC-04 | UI 쪽 (`TaskEventSink` 구현) | - |
| LC-10 (조회 부분) | 열거 중 `IShellIcon` 인덱스, `icon_index` (`SHGetFileInfoW`) | shell_tasks |
| LC-11 | `registry` · `agent` · `hotkey` | registry · agent |
| LC-12 (조회 부분) | `metrics` | system · agent |

## 4. 시험

| 파일 | 수 | 내용 | 결과 (2026-12-08, 이 PC) |
| --- | --- | --- | --- |
| `src` 단위 시험 | 8 | PIDL 모양 검사 · 복사, 레지스트리 시험 키 제한 · 허용 대상, 조합 · 응답 부호화, 상주 인수 · 명령줄, 대기 표시 기한 | 통과 |
| `tests/boundary.rs` | 5 | COM 오류, 경계 패닉, COM 콜백 패닉 = `E_FAIL`, COM 아파트, 패닉 1건 = Error 1줄 · 취소 기록 없음 | 통과 |
| `tests/logger.rs` | 6 | 자식 프로세스 4개 x 400줄 동시 쓰기 + 8KB 순환 (줄 온전 · 순번 · 파일 수 ≤ 5), 잔여 파일 삭제, 실패 쉼, 폴더 없음, release 수준 | 통과 |
| `tests/task_runner.rs` | 9 | 패닉 작업, 대체, 300ms 신호, 막힘 교체 · 한도, Low 한도 · High 먼저, 파일 조작 순서 · 폐기 없음 · 독립, 단독 큐, 취소 · 지연 스레드, 종료 | 통과 (6회 반복 통과) |
| `tests/shell_tasks.rs` | 4 | 임시 폴더 해석 · 묶음 열거 · 아이콘 · 메뉴 요약, 파일 · 없는 경로 · 잘못된 ID 거부, 내 PC · 취소, TaskRunner + `ShellTaskHandler` | 통과 |
| `tests/registry.rs` | 1 | 값 형식 · 바이트 왕복, 허용 대상, 엔진 왕복 4가지 초기 상태 (시험 키), 실제 Run 값 · 백업 불변 | 통과 |
| `tests/agent.rs` (`harness = false`) | 4 | 상주 프로세스 시작 · 등록 · 같은 조합 · 조합 변경 · 종료, 세션당 1개 (두 번째 = 바로 종료), 사용 중 조합, 실제 상주 프로세스 + 시험 키로 켜기 · 끄기 · `AgentNotRunning` · `HotkeyTaken` | 통과 |
| `tests/system.rs` | 3 | OS · 경로, 메모리 · 프로세스 시간, 테마 (읽기만) | 통과 |
| `tests/recycle.rs` | 2 (+1 `#[ignore]`) | 휴지통 목록 읽기, 일치 없음 = `NotFound`. 왕복 (삭제 → 복원) 은 수동 | 통과 |

시험이 사용자 환경을 바꾸지 않게 한 방법:

- 레지스트리: `HKCU\Software\Winder\Test\<이름>-<pid>` 아래만 (`HkcuRegistry::redirected` 가 다른 곳을 거부). 끝나면 시험 키를 지우고, 시험 전에 없던 `HKCU\Software\Winder` 는 비어 있으면 지움. 실제 Run 값 · 실제 백업이 시험 전후 같은지 확인
- 상주 프로세스: 시험 전용 인스턴스 (`Winder.Test.Agent.<pid>`: 뮤텍스 · 창 제목), 비어 있는 시험 조합 (Ctrl+Alt+Shift+F6 ~ F11 중 2개), 시험 인스턴스는 단축키를 받아도 프로세스를 만들지 않음. 키 입력은 보내지 않고, 조합 점유는 시험 프로세스가 잠깐 등록해 보는 방법으로 확인. 시험마다 끝에 상주 프로세스를 끝내고 남은 것이 없는지 확인
- 파일: 임시 폴더 아래 `winder-*-<pid>` 폴더만 만들고 끝나면 지움. 로그 순환 잠금 이름도 시험 전용
- 휴지통: 자동 시험은 읽기 전용. 실제 삭제 · 복원 왕복 (휴지통 · 셸 실행 취소 기록에 흔적) 은 `#[ignore]` 로 두고 TV-06 검증 때 사용자 확인 후 실행

## 5. 설계 판단 (문서가 열어 둔 부분)

| 주제 | 판단 | 이유 |
| --- | --- | --- |
| LC-03 감시 위치 | UI 스레드 대신 TaskRunner 안 감시 스레드 1개가 대기 표시 기한 (300ms) 과 막힘 판정을 함께 본다 (할 일이 없으면 1초마다 깸) | 작업 스레드가 모두 막히면 결과 알림이 없어 UI 쪽 감시가 돌지 않음. 300ms 신호도 어차피 타이머 필요 |
| 대체된 대기 작업 | 알림 없이 버림. Low 한도 초과로 빠진 작업만 `Cancelled` 알림 | 대체된 작업은 이미 늦은 세대 (UI 가 버림). 한도 초과 작업은 아직 최신 세대라 끝 알림 필요 |
| 막힌 작업 결과 | 그대로 전달 (취소하지 않음) | 아직 최신 세대면 사용자가 기다리는 결과, 대체됐으면 세대 판정으로 버려짐 (BR-F-39) |
| 실행기 마지막 결과 | `Items(_, false)` 로 돌려줘도 `Items(_, true)` 로 보정 | 작업이 끝나지 않은 채 남는 것 방지 |
| 파일 조작 취소 · 종료 | `cancel(Op)` 무시. 종료 시 실행 중 조작은 `shutdown_wait` (2초) 까지 기다리고, 시작 전 조작은 `Cancelled` 알림 | BR-F-32 · 38 (대체 · 폐기 없음). 종료가 끝없이 막히지 않게 |
| 종료 대기 | 작업 스레드 · 파일 조작 스레드를 2초까지 기다린 뒤 두고 나감 | 응답 없는 경로에 묶인 스레드 때문에 창 닫기가 멈추지 않게 |
| 패닉 기록 1줄 | 훅이 위치 · 경계 이름 · 스레드와 함께 기록하고, 경계는 훅이 기록한 패닉을 다시 쓰지 않음 (훅이 없으면 경계가 기록). 훅은 이전 훅 (기본 = 표준 오류 출력) 을 이어 부름 | NFR-08 합격 기준 "Error 로그 1건", 시험 · debug 콘솔에서 패닉 문구 유지 (대화상자는 띄우지 않음) |
| `guard` 기록 | 오류는 `AppError::log_level` 대로 1줄 (취소 없음), `guard_callback` 은 패닉만 기록 | COM 콜백은 `E_NOTIMPL` · `S_FALSE` 같은 정상 응답이 많음 |
| 로그 파일 쓰기 | 표준 라이브러리 추가 모드 (`FILE_APPEND_DATA`, 삭제 공유) + 단일 쓰기, 순환은 `rename` · `remove_file`. 순환해도 크기가 줄지 않으면 (다른 프로그램이 파일을 붙잡음) 30초 동안 순환 재시도 안 함 | 다른 프로세스가 연 파일도 이름 변경 가능, 줄마다 잠금 · 폴더 나열 반복 방지 |
| 로그 기록 중 패닉 | 스레드별 기록 중 표시: 기록 중 패닉의 훅 기록은 디버거 출력으로 | 같은 잠금 재진입 교착 방지 |
| 상주 프로세스 통신 | 메시지 전용 창 (`Winder.HotkeyAgent`, 제목 = 인스턴스 이름) 을 `FindWindowExW(HWND_MESSAGE)` 로 찾고 `WM_APP + 1 ~ 3` (상태 · 조합 변경 · 종료) 을 2초 제한으로 보냄. 상태 응답 = 등록 여부 + 조합 | 공개 API 만, 별도 IPC 없음. 조합 변경 메시지 = BR-F-48 의 "설정 변경 알림" |
| 조합 다시 등록 | 새 조합을 다른 ID 로 먼저 등록하고 성공하면 이전 ID 해제. 같은 조합이면 그대로 | 사용 중 조합이면 이전 조합 유지 (BR-F-41) |
| 상주 인수 · 인스턴스 | `--hotkey-agent [조합] [--agent-instance <이름>]`. 인스턴스 이름 = 뮤텍스 `Local\<이름>` + 창 제목, 시험만 다른 이름 사용 | 시험 전용 뮤텍스 이름 요구 (M14). 실제 앱은 인수 없이 기본 인스턴스 |
| 로그온 자동 시작의 조합 | Run 값에는 조합이 없어 (core `run_value_for` 고정) 기본 조합 Ctrl+Alt+E 등록. 사용자 조합 저장 · 읽기는 U6 설정에서 | core 시그니처 변경 금지, U1 에는 조합 설정 화면 없음 |
| 상주 프로세스 시작 | `CREATE_NO_WINDOW`, 현재 폴더 = exe 폴더, 창이 뜰 때까지 5초 대기 (못 뜨면 시작한 프로세스를 끝내고 오류), 먼저 뜬 다른 상주 프로세스가 있으면 그것에 조합 변경. 상주 실행 모드는 `FreeConsole` 로 콘솔에서 분리 | 보이는 창 0개 (debug 빌드 포함, NFR-18), 시작한 폴더를 붙잡지 않음, "오류면 이번에 시작한 상주 프로세스 없음" 약속 |
| 휴지통 삭제 플래그 | `FOFX_RECYCLEONDELETE + FOF_ALLOWUNDO + FOFX_ADDUNDORECORD` 에 `FOF_NOCONFIRMATION + FOF_WANTNUKEWARNING` 추가 (진행 · 오류 대화상자는 그대로) | 휴지통 삭제는 되돌릴 수 있어 확인 생략, 휴지통에 넣을 수 없어 영구 삭제될 항목만 Windows 경고 (데이터 안전 NFR-11) |
| 휴지통 기록 | `PostDeleteItem` 의 원본 경로로 요청 항목과 짝짓고, 새 `$R` 항목이 있는 것만 기록 (영구 삭제 · 실패 · 사용자 취소 항목 제외) | BR-F-50 "실제로 휴지통으로 간 항목" |
| 휴지통 목록의 원래 경로 | 원래 폴더 (`PID_DISPLACED_FROM`) + `System.FileName` (확장자 포함), 삭제 시각 = `PID_DISPLACED_DATE` | 표시 이름은 확장자 숨김 설정이면 확장자가 빠짐 (이 PC 실측) |
| 경로 해석 | 따옴표 · 공백 제거, 환경 변수 확장, 상대 경로 절대화, 파일 시스템 경로면 속성 읽기로 도달성 확인, 폴더 (`SFGAO_FOLDER`, zip 포함) 만 `Resolved` | BR-F-06 · 82 (위치 = 폴더) |
| 열거 | 숨김 항목 제외 (기본), 표시 이름 = 폴더 안 이름, 빠른 아이콘은 `IShellIcon::GetIconOf` 가 `S_OK` 일 때만 (원시 vtable 호출로 `S_FALSE` 구분) | 래퍼는 `S_FALSE` 도 성공으로 접어 틀린 인덱스를 줄 수 있음 |
| 메뉴 | `CMF_NORMAL` + `CMF_EXPLORE` + `CMF_CANRENAME` (+ `CMF_ITEMMENU`, Shift = `CMF_EXTENDEDVERBS`), "이름 바꾸기" 는 실행하지 않고 `Rename` 반환, 실행은 `CMINVOKECOMMANDINFOEX` (유니코드 · 위치 · 수정 키) | 호스트가 제자리 편집을 해야 하는 동사 |
| 강조색 | `DwmGetColorizationColor` | 공개 API, core `Rgb::from_argb` 와 같은 형식 |
| 시험 키 정리 | 시험 키 전체 삭제는 `TEST_ROOT` 아래만, 빈 키 삭제는 `HKCU\Software\Winder` 아래만 받음 | 정리 함수가 다른 키를 지우는 일 방지 |
| 상주 프로세스 메모리 측정 | `metrics::process_memory_usage(pid)` 추가 | M25 NFR-18 재확인 · 시험 (시험 exe 0.8 MB) |

## 6. 의존성 · 빌드

| 항목 | 내용 |
| --- | --- |
| 추가 의존성 | `windows-core = "=0.101.0"` (사전 승인, `#[implement]` 용). 그 밖 추가 없음 |
| 추가 `windows` 기능 | `Wdk_System_SystemServices` (`RtlGetVersion`), `Win32_Graphics_Dwm`, `Win32_System_Console`, `Win32_System_Environment`, `Win32_System_SystemServices`, `Win32_UI_Input_KeyboardAndMouse` |
| 시험 대상 | `[[test]] name = "agent" harness = false` (시험 exe 를 상주 프로세스로 다시 실행) |
| core 변경 | 없음 |

## 7. 남은 항목 · 한계

- 휴지통 실제 삭제 → 복원 왕복은 자동 시험에서 빼고 `#[ignore]` 로 둠 (사용자 휴지통 · 셸 실행 취소 기록 변경). TV-06 (M21 · M25) 에서 실행
- `WM_HOTKEY` → 새 Winder 프로세스 경로는 키 입력 금지 조건 때문에 자동 시험 안 함 (등록 · 해제 · 세션당 1개 · 조합 변경만 시험). M25 (합성 입력, 사용자 확인) · Build and Test (실제 키 입력)
- 메뉴를 화면에 띄우는 `track` 과 명령 실행은 자동 시험 안 함 (만들기 · 요약만). M17 · TV-03 에서 확인
- `ContextMenu` · `run_agent` 는 UI · 상주 스레드 전용 (`Send` 아닌 COM · 창 상태)
- debug 빌드 exe 를 로그온 자동 시작에 쓰면 콘솔 하위 시스템이라 시작 순간 콘솔이 잠깐 생길 수 있음 (상주 실행 모드가 바로 `FreeConsole`). release 는 창 하위 시스템
