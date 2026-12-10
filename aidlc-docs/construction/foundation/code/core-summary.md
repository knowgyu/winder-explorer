# 비즈니스 로직 요약 - U1 foundation (`winder-core`)

- 범위: 계획 Step M2 ~ M6 (구현) · M7 (예시 기반 테스트) · M8 (속성 기반 테스트) · M9 (이 문서), 작성 2026-12-08
- crate 성격: 순수 로직, 표준 라이브러리만 (외부 의존성 0, dev = `proptest` 1.12), Windows 의존 없음, `#![forbid(unsafe_code)]`. Windows 에 기대는 동작은 포트 (`RegistryPort` · `AgentPort`) 로 두고 `winder-shell` 이 구현
- 시험: `cargo test -p winder-core` = 소스 안 단위 시험 57 + 예시 기반 136 + 속성 기반 28 (무시 0개). M7 · M8 시험이 드러낸 BR 위반 = 0건, 미결 사항 2건 중 1건은 해소 (7절)

## 1. 모듈 · 공개 API

| 모듈 | 공개 API (이후 unit 이 쓰는 것) | 역할 | BR |
| --- | --- | --- | --- |
| `error` | `AppError { kind, context, site }` (`new` · `at` · `io` · `not_found` · `unsupported` · `cancelled` · `from_panic` · `is_cancelled` · `log_level` · `summary`), `ErrorKind`, `Site`, `AppResult`, `panic_message`, `PanicHookGuard` | 오류 값 · 기록 수준 · 안내 요약 · 패닉 내용 추출 · 훅 재진입 방지 | BR-F-10, 12, 13, 15, 16, 37 |
| `startup` | `StartupStage` (`ALL` · `name` · `display_name` · `is_required`), `StartupTiming` (`record` · `stage` · `stages` · `summary_line`, `total` · `since_process_create`), `ready_line`, `ExitCode` (`code`), `startup_failure_message`, `PANIC_EXIT_MESSAGE`, `LaunchMode`, `parse_launch_args` | 시작 단계 · 시작 요약 1줄 · 종료 코드 · 명령줄 분기 | BR-F-01 ~ 06, 14, 46, 48 |
| `os` | `MIN_SUPPORTED_BUILD`, `UNSUPPORTED_OS_MESSAGE`, `is_supported_build` | 지원 OS 판정 | BR-F-04, NFR-12 |
| `log` | `LogLevel`, `should_write`, `LogRecord`, `format_line`, `format_utc_millis`, `LINE_END`, `LOG_DIR`, `RotationLimits`, `LogIndex`, `log_file_name` · `parse_log_file_name`, `needs_rotation`, `rotation_plan`, `RotationPlan` (`apply_to_model`), `PlanError`, `WriteBackoff`, `LOG_ROTATE_LOCK_TIMEOUT` · `LOG_FAIL_LIMIT` · `LOG_FAIL_PAUSE` | 한 줄 형식 · 순환 계획 · 쓰기 실패 쉼 (파일 입출력은 shell `Logger`) | BR-F-20 ~ 25, LC-07 |
| `task` | `PaneId`, `ItemId`, `Item`, `Location`, `TaskKey`, `Generation`, `Priority`, `TaskKind`, `TaskSpec`, `TaskOutcome`, `TaskTable` (`new_op_key` · `submit` · `cancel` · `current` · `is_running` · `accept` · `is_slow`), `Acceptance`, `DualQueue` · `Queued`, `BatchPolicy`, `worker_count`, `WorkerStatus`, `SupervisionPlan`, `plan_supervision`, `SLOW_THRESHOLD` · `LOW_QUEUE_LIMIT` · `WORKER_STUCK_AFTER` · `WORKER_EXTRA_MAX` | 작업 key · 세대 판정 · 보기 작업 2단 큐 · 적응형 묶음 · 막힘 판정 (스레드 · COM 은 shell `TaskRunner`) | BR-F-30 ~ 39, 75, LC-01 ~ 03 |
| `hotkey` | 상수 (`RUN_SUBKEY` · `RUN_VALUE_NAME` · `APP_SUBKEY` · `BACKUP_VALUE_NAME` · `DISMISSED_VALUE_NAME` · `MAX_DISMISSALS` · `EXE_FILE_NAME` · `AGENT_ARG` · `HOTKEY_OFF_ARG`), `HotkeyKey`, `HotkeyCombo` (`DEFAULT` · `validate` · `Display` · `FromStr`), `ComboError`, `RegType`, `RegValue`, `RunValueState`, `HotkeyBackup` (`encode` · `decode`), `HotkeyStatus` (`label`), `NoticeDismissal`, 포트 `RegistryPort` · `AgentPort` (`Registration` · `AgentStart` · `AgentState`), 판정 `is_allowed_registry_target` · `command_exe_path` · `run_value_for` · `classify_run_value` (`RunTarget`) · `points_to_winder` · `status_from`, 엔진 `read_run_value` · `load_backup` · `status` · `enable` · `disable`, 안내 `path_mismatch_message` · `startup_notice` · `load_dismissals` · `save_dismissal`, 메모리 구현 `MemoryRegistry` (`RegistryFault` · `RegistryChange`) · `MemoryAgent` | 실행 단축키 엔진 (켜기 · 끄기 · 상태 · 조합 검증 · 경로 불일치 안내) | BR-F-40 ~ 47, NFR-13 · 14 |
| `path` | `normalize`, `paths_equal`, `fold_case`, `file_name`, `has_forbidden_name_chars` | 경로 정규화 · 비교 (파일 시스템 조회 없음) | BR-F-43, 45 |
| `recycle` | `RecycledItem`, `RecycledRecord`, `CompletedOp`, `BinEntry`, `RestorePick`, `pick_restore`, `ItemRestore`, `RestoreReport` (`total` · `restored` · `remaining` · `message`), `recycled_message`, `RESTORE_TOLERANCE_MS`, `RESTORE_NOT_FOUND_MESSAGE` | 휴지통 삭제 기록 · 복원 대상 선택 · 결과 안내 (삭제 · 복원 실행은 shell) | BR-F-50 ~ 53 |
| `theme` | `Rgb` (`new` · `from_colorref` · `to_colorref` · `from_argb` · `luminance`), `DEFAULT_ACCENT`, `ThemeInfo`, `accent_on_title_bar`, `SystemColors`, `Palette` (`light` · `high_contrast` · `verification` · `colors`), `palette` | 색의 단일 출처 (색 상수는 `theme.rs` 에만, 소스 검사) | BR-F-60 ~ 63, AC-25-2 |
| `state` | `WindowState` (`new` · `pane` · `active_pane`, 필드 `theme` · `dpi` · `panes` · `active` · `notices` · `tasks` · `recycle` · `startup` · `hotkey`), `PaneStub`, `PaneContent`, `ColumnTestState` (`icon` · `is_icon_pending` · `pending_icon_count`), `IconState`, `ResolveState`, `NoticeId`, `NoticeKind` (`text`), `RecycleState`, `Command`, `Effect`, `reduce`, `DEFAULT_DPI` · `COLUMN_TEST_INDEX` · `TREE_SELECTION_WINDOW` | 다중 pane 창 상태 · 명령 → 상태 변경 + 효과 (순수) | BR-F-06, 32 ~ 35, 44, 50 ~ 52, 61, 70 ~ 75, 80 ~ 83 |
| `verify` | `TvId` (`ALL` · `code` · `title`), `Outcome`, `VerificationResult` (`new` · `measure` · `note`), `render_section`, `median`, `VERIFICATION_LOG` | 기술 검증 결과 · 보고서 한 절 · 중앙값 | BR-F-75, TV-01 ~ 07 |

## 2. 화면 · 서비스 계층이 쓰는 방법

- 단방향 흐름: 창 메시지 · COM 이벤트 · 작업 결과 → `Command` → `reduce(&mut state, command)` → 바뀐 상태 그리기 + `Vec<Effect>` 를 순서대로 실행
- 작업 결과는 `Command::TaskFinished(key, generation, outcome)` 로 그대로 넘김. 세대 판정 (늦은 결과 폐기) 은 `reduce` 안 `TaskTable` 이 맡음

| `Effect` | 실행하는 곳 | 비고 |
| --- | --- | --- |
| `SubmitTask(TaskSpec)` | `Op(n)` key = 파일 조작 직렬 큐, 그 밖 = 작업 스레드 큐 | 같은 보기 작업 key 의 진행 중 작업은 실행 측이 취소 토큰 설정 (BR-F-32) |
| `CancelTask(TaskKey)` | 작업 실행 측 | 진행 중일 때만 나옴 |
| `Navigate(PaneId, Location)` | 기본 보기 (비동기 이동, BR-F-83) | 완료 · 실패는 `LocationChanged` · `NavigationFailed` 로 돌아옴 |
| `ApplyTheme(ThemeInfo)` | 주 창 (Mica · 제목 표시줄 · 팔레트) | 테마가 바뀐 경우만 |
| `ApplyHotkey(Option<HotkeyCombo>)` | 실행 단축키 서비스 (`enable` · `disable`) | 결과 = `Command::HotkeyToggled` |
| `SaveNoticeDismissal(NoticeDismissal)` | `save_dismissal` (HKCU) | 경로 불일치 배너를 닫은 경우만 |
| `WriteVerificationReport(Vec<VerificationResult>)` | 검증 보고서 파일 (`render_section`) | debug |
| `Exit(ExitCode)` | 진입점 | `CloseRequested` = 종료 코드 0 |

| `Command` | 보내는 곳 |
| --- | --- |
| `Started` · `DpiChanged` · `ThemeChanged` · `CloseRequested` | 주 창 (첫 프레임 · `WM_DPICHANGED` · 시스템 색 변경 · 닫기) |
| `NavigationPending` · `LocationChanged` · `NavigationFailed` | 기본 보기 이동 이벤트 |
| `NavigateRequested` | 폴더 트리 (클릭 · 키 입력 뒤 `TREE_SELECTION_WINDOW` 2초 안의 선택만, 판단은 화면 계층) |
| `OpenPathRequested` | 명령줄 경로 (U1), 주소창 · 세션 복원 (이후 unit) |
| `TaskSlow` · `TaskFinished` | 작업 실행 측 (300ms 감시 · 결과) |
| `IconsNeeded` | 칼럼뷰 시험 패널 (보이는 행 중 아이콘 없는 항목 전체) |
| `HotkeyNotice` | 시작 시 `status` → `startup_notice` 결과 |
| `HotkeyToggle` · `HotkeyToggled` | 설정 화면 (U6) · 실행 단축키 서비스 결과 |
| `NoticeDismissed` · `ToggleColumnTestPanel` · `RecycleRequested` · `UndoRecycle` · `RunVerification` (debug) | 배너 · 툴바 · 기본 보기 · 검증 메뉴 |

## 3. BR 반영 · 시험 (모듈별)

| 모듈 | BR | 반영 | 시험 (예시 / 속성) |
| --- | --- | --- | --- |
| `startup` · `os` | BR-F-01 · 02 | 단계 순서 = `StartupStage::ALL`, 요약 1줄 (기록된 단계만, 밀리초 소수 1자리), `ready` 1줄 | startup.rs |
| `startup` · `os` | BR-F-03 · 04 · 05 · 14 | 필수 단계 4개, 안내 문구 (로그 경로 줄 선택), 종료 코드 0 · 2 · 3 · 4, 22621 미만 거부 | startup.rs |
| `startup` | BR-F-06 · 46 · 48 | 인수 없음 = 시작 위치, 첫 인수 = 경로, `--hotkey-off`, `--hotkey-agent [조합]` | startup.rs, hotkey_prop.rs (조합 인수 왕복) |
| `error` | BR-F-10 · 12 · 13 · 15 · 16 · 37 | `Shell(hr)`, 패닉 → `Panic` (위치 포함), 취소 = 기록 없음, 패닉 · 시작 실패 = Error, 그 밖 = Warn, 훅 재진입 방지 | error.rs |
| `log` | BR-F-20 · 21 | release = Error · Warn + 강제 1줄, 한 줄 형식 (제어 문자 · U+2028 · U+2029 치환), UTC 밀리초 | log.rs / log_prop.rs (한 줄 형식, 시각 왕복) |
| `log` | BR-F-22 · 23 | 파일 이름, (현재 + 줄) > 10MB 순환, 4 삭제 + 번호 5 이상 잔여 삭제 + 한 칸씩 밀기 | log.rs / log_prop.rs (순환 한도, 파일 이름 왕복) |
| `log` | BR-F-25 · LC-07 | 3회 연속 실패 → 30초 쉼 | log.rs |
| `task` | BR-F-30 · 31 · 32 · 33 · 34 · 35 | 스레드 수, High 먼저 · Low 512, 보기 작업 대체 · `Op(n)` 고유, 최신 세대만 수용, 취소 = 세대 올림, 첫 결과 전에만 대기 표시 | task.rs / task_prop.rs (표 모델 · 2단 큐 모델) |
| `task` | BR-F-38 · 39 | 파일 조작 key 대체 · 폐기 없음, 10초 막힘 → 보충 최대 4 | task.rs / task_prop.rs (막힘 판정) |
| `hotkey` | BR-F-40 | 쓰기 허용 대상 = Run 의 `Winder` 값 + `Software\Winder` 아래 (메모리 구현도 거부) | hotkey.rs / hotkey_prop.rs (바뀐 값 확인) |
| `hotkey` | BR-F-41 | 검증 → 상주 프로세스 → `before` → 최초 백업 (Winder 값이면 `Absent`) → 쓰기 · 확인 → 실패 시 `before` 롤백 · 이번 백업 · 상주 프로세스 정리 | hotkey.rs / hotkey_prop.rs (왕복, 켜기 실패 불변, 반복 켜기) |
| `hotkey` | BR-F-42 · 46 | Winder 값만 백업 상태로 복원, 다른 프로그램 값은 그대로 + 백업 삭제, 확인 실패 = 백업 남김 | hotkey.rs / hotkey_prop.rs (왕복) |
| `hotkey` · `path` | BR-F-43 · 45 | exe 경로 추출 (따옴표 · `.exe` 경계), 정규화 + 단순 대문자 비교, 상태 6가지 | hotkey.rs, path.rs / hotkey_prop.rs (상태 오라클), path_prop.rs (멱등 · 모양 · 비교) |
| `hotkey` | BR-F-44 | `PathMismatch` 만 안내, 닫은 쌍 기억 (최근 8쌍) | hotkey.rs, state.rs / hotkey_prop.rs (저장 왕복) |
| `hotkey` | BR-F-47 | Ctrl · Alt · Shift 중 2개 이상 + A ~ Z · 0 ~ 9 · F1 ~ F24, Win 거부, 기본 Ctrl+Alt+E | hotkey_combo.rs (전수 960) / hotkey_prop.rs (전체 입력 공간 · 표기 왕복) |
| `recycle` | BR-F-50 ~ 52 | `$R` 경로 우선, 대체 = 시작 - 2초 이후 가장 이른 것, 항목당 1번, 결과 안내 · 다시 시도 기록 | recycle.rs, state.rs |
| `theme` | BR-F-60 ~ 63 | 라이트 팔레트 (선택 = 강조색), 고대비 = 시스템 색, 색 8가지 단일 출처, 검증용 팔레트 | theme.rs / theme_prop.rs (색 변환 왕복, 팔레트 선택) |
| `state` | BR-F-61 · 70 ~ 75 | 테마는 바뀐 경우만 적용, 칼럼뷰 열거 · 아이콘 요청 · 검증 세대 | state.rs / task_prop.rs (칼럼뷰 최신 세대) |
| `state` | BR-F-80 ~ 83 | 같은 폴더 생략, 경로 해석 = 작업 스레드 (`Pane` key), 성공만 `Navigate`, 이동 대기 상태 | state.rs |

## 4. 시험 목록

| 파일 | 종류 | 수 | 다루는 내용 | 대상 |
| --- | --- | --- | --- | --- |
| `src/*.rs` (`#[cfg(test)]`) | 예시 (단위) | 57 | 모듈별 기본 동작 (M2 ~ M6 작성) | M2 ~ M6 |
| `tests/startup.rs` | 예시 | 10 | 단계 순서, 요약 · `ready` 줄, OS 판정, 종료 코드, 필수 단계, 안내 문구, 명령줄 분기 | BR-F-01 ~ 06 · 14 · 46 · 48 |
| `tests/error.rs` | 예시 | 6 | `Shell(hr)`, 패닉 → 오류, 기록 수준, 오류 위치, 표기, 훅 재진입 | BR-F-10 · 12 · 13 · 15 · 16 · 37 |
| `tests/log.rs` | 예시 | 11 | 기록 수준, 한 줄 형식 · 치환, UTC 시각, 파일 이름, 순환 조건 · 계획, 잔여 파일 (리뷰 M7 회귀), 쓰기 실패 쉼 | BR-F-20 ~ 25 |
| `tests/task.rs` | 예시 | 18 | 스레드 수, key 종류, 세대 · 늦은 결과, 파일 조작 고유 key (리뷰 H7), 취소, 대기 표시, 검증 key, 우선순위, 2단 큐, 묶음, 막힘, 위치 비교 | BR-F-30 ~ 39 · 75 |
| `tests/hotkey.rs` | 예시 | 29 (1 `#[ignore]`) | 허용 대상, Run 값 형식, 왕복 (값 없음 · 있음, 바이트 그대로), 자기 백업 · Run 값 롤백 (리뷰 M1 회귀), 이번 호출 정리, 롤백 확인 실패, 조합 사용 중, 잘못된 조합, 최초 백업 유지, 끄기 (다른 프로그램 값 보호 · 백업 복원 · 실패 재시도 · 종료 실패), 상태 6가지, exe 경로 추출, 안내 · 닫은 쌍, 백업 형식 | BR-F-40 ~ 46 · AC-20-2 · AC-20-3 |
| `tests/hotkey_combo.rs` | 예시 (전수) | 6 | 수정 키 16 x 키 60 전수, 기본 · 거부 사례, 범위 밖 키, 문자열 읽기, 안내 문구, 가상 키 코드 | BR-F-47 · AC-20-4 |
| `tests/path.rs` | 예시 | 7 | 규칙별 정규화, 멱등용 표기, 비멱등 회귀 (리뷰 M7 · Low), 장치 경로, 비교, 파일 이름, 금지 문자 | BR-F-45 |
| `tests/recycle.rs` | 예시 | 6 | `$R` 우선 (리뷰 H6), 대체 규칙 · 2초 경계, 항목당 1번, 찾지 못함, 안내, 다시 시도 기록 | BR-F-50 ~ 52 |
| `tests/theme.rs` | 예시 (전수) | 5 | 제목 표시줄 설정 3가지, 라이트 · 고대비 팔레트, 색 8가지 · 팔레트 교체, 색 변환 | BR-F-60 ~ 63 |
| `tests/state.rs` | 예시 | 34 | 새 창, 이동 대기 · 실패, 이동 요청 · 경로 해석, 칼럼뷰 열거, 아이콘 요청 교대 (리뷰 M4 회귀), 검증 결과 수용 (리뷰 M5 회귀), 삭제 중 재삭제 (리뷰 H7 회귀), 복원 결과, 배너, 실행 단축키 결과, 테마 · DPI · 종료 | BR-F-06 · 32 ~ 35 · 44 · 50 ~ 52 · 61 · 70 ~ 75 · 80 ~ 83 |
| `tests/verify.rs` | 예시 | 4 | TV-01 ~ 07, 결과 모델, 보고서 절 · 이스케이프, 중앙값 | BR-F-75 |
| `tests/hotkey_prop.rs` | 속성 | 11 | 아래 표 | PBT-02 · 03 |
| `tests/path_prop.rs` | 속성 | 5 | 아래 표 | PBT-03 · 04 |
| `tests/log_prop.rs` | 속성 | 5 | 아래 표 | PBT-02 · 03 |
| `tests/task_prop.rs` | 속성 | 5 | 아래 표 | PBT-02 · 03 · 06 |
| `tests/theme_prop.rs` | 속성 | 2 | 아래 표 | PBT-02 · 03 |
| `tests/common/mod.rs` | 공용 생성기 | - | proptest 설정, Run 값 · 조합 · exe · 경로 · 로그 메시지 생성기 | PBT-07 · 08 |

| 속성 (파일: 시험) | 분류 | PBT 규칙 | 내용 |
| --- | --- | --- | --- |
| hotkey_prop: `enable_then_disable_restores_the_run_value` | 왕복 | PBT-02 | 임의 초기 Run 값 · 유효 조합에서 켜기 → 끄기 = (Winder 를 가리켰으면 `Absent`, 아니면 형식 · 바이트 그대로), 백업 · 상주 프로세스 없음, 바뀐 값은 허용 대상뿐 (NFR-14, AC-20-2 · 3) |
| hotkey_prop: `a_failed_enable_leaves_the_state_as_it_was` | 불변 | PBT-03 | 쓰기 실패 · 확인 불일치 · 읽기 실패 · 백업 실패 · 조합 사용 중 · 시작 실패 주입 → Run 값 · 백업 · 상주 프로세스가 호출 전 그대로, 실패가 일어나는 경우엔 성공을 돌려주지 않음 |
| hotkey_prop: `repeated_enable_keeps_the_first_backup_and_one_agent` | 불변 | PBT-03 | 다른 조합 (일부 사용 중) 으로 여러 번 켜도 백업 = 최초 성공 직전 상태, 실행 중이면 다시 시작 안 함, 끄면 왕복 |
| hotkey_prop: `status_follows_the_kind_of_run_value` | 오라클 | PBT-03 | 생성 분류 (값 없음 · 다른 프로그램 · 현재 exe · 다른 위치) 와 상태 판정 일치 (BR-F-43) |
| hotkey_prop: `the_written_run_value_points_back_to_the_exe` | 왕복 | PBT-02 | 켜기가 쓴 값 → exe 경로 추출 = 현재 exe, 판정 = 현재 exe |
| hotkey_prop: `combo_text_round_trip`, `the_combination_rule_over_the_whole_input_space` | 왕복 · 불변 | PBT-02 · 03 | 조합 표기 ↔ 해석 (순서 · 대소문자 · 공백 · 다른 이름, 상주 실행 인수), 범위 밖 키를 포함한 판정 |
| hotkey_prop: `backup_encoding_round_trip`, `decoding_any_value_never_panics` | 왕복 | PBT-02 | 백업 `WHB1` 형식 왕복, 잘림 · 덧붙음 · 다른 형식 = 백업 없음 |
| hotkey_prop: `registry_strings_round_trip`, `dismissed_pairs_round_trip` | 왕복 | PBT-02 | REG_SZ · REG_MULTI_SZ 문자열, 닫은 안내 쌍 저장 · 읽기 (같은 쌍 1번, 최근 8쌍) |
| path_prop: `normalize_is_idempotent` | 멱등 | PBT-04 (권고) | 구조 경로 · 구조 문자 문자열 · 임의 유니코드에서 `normalize(normalize(p)) == normalize(p)` |
| path_prop: `normalized_paths_have_the_rule_shape`, `prefixes_are_removed_once_and_dot_dot_stops_at_the_root`, `comparison_ignores_case_and_separator_style`, `case_folding_keeps_one_char_per_char` | 불변 | PBT-03 | 결과 모양 (구분자 · 빈 구간 · `.` · `..` · 드라이브 대문자 · 표기), 접두어 한 번 제거, 루트 위로 안 올라감, 비교 규칙, 단순 대문자 변환 |
| log_prop: `rotation_keeps_the_ten_megabyte_five_file_limit`, `rotation_rules_hold_for_any_limits` | 불변 | PBT-03 | 임의 기존 파일 (번호 5 이상 포함) · 연속 쓰기 크기에서 순환 조건, 파일 수 <= 5, 현재 파일 <= 10MB (한 줄 초과분 제외), 이름 충돌 없음, 최근 순서, 남는 파일 |
| log_prop: `a_record_is_always_one_well_formed_line` | 불변 | PBT-03 | 임의 메시지 · 파일 이름 (제어 문자 · U+2028 · 서로게이트 쌍 · 한글) → 한 줄, 형식 일치, 역슬래시 없는 원문은 치환을 되돌리면 그대로 |
| log_prop: `utc_timestamps_round_trip`, `log_file_names_round_trip` | 왕복 | PBT-02 | UTC 시각 형식 ↔ 시험용 독립 해석 (윤년 · 월말), 파일 이름 ↔ 번호 |
| task_prop: `the_task_table_accepts_only_the_latest_generation` | 상태 기반 | PBT-03 · 06 (권고) | 임의 제출 · 취소 · 결과 · 300ms 알림 · 파일 조작 순서에서 표 = 모델, 수용된 결과는 항상 최신 세대 |
| task_prop: `the_column_panel_shows_only_the_latest_enumeration` | 상태 기반 | PBT-03 · 06 (권고) | `reduce` 수준: 칼럼뷰 항목 = 마지막 열거 세대의 묶음뿐, 대기 표시 · 로딩 상태 일치 |
| task_prop: `the_dual_queue_follows_the_two_level_rules`, `supervision_never_exceeds_the_extra_limit`, `item_ids_keep_their_bytes` | 상태 기반 · 불변 · 왕복 | PBT-02 · 03 | 2단 큐 = 모델, 막힘 교체 <= 보충 여유, `ItemId` 바이트 왕복 |
| theme_prop: `color_conversions_round_trip`, `the_palette_follows_the_theme` | 왕복 · 불변 | PBT-02 · 03 | `COLORREF` · ARGB ↔ `Rgb`, 고대비 = 시스템 색 · 그 밖 = 라이트 |

- 예시 기반과 속성 기반은 파일로 나눔 (`<주제>.rs` / `<주제>_prop.rs`, PBT-10). 업무상 중요한 경로 (왕복 · 롤백 · 세대 판정 · 순환 · 정규화) 는 둘 다 있음
- 조합 검증 (BR-F-47) · 테마 판정은 business-logic-model 7절대로 예시 기반 전수 (조합 960가지, 제목 표시줄 설정 3가지), 시작 요약 문자열은 예시만
- 시험 민감도 확인 (일회성, 저장소 밖 복사본에서 소스를 하나씩 바꿔 실행): 리뷰 재현 사례 7건을 되살린 변형 8개 (Run 값 롤백 · 자기 백업 · 삭제 중 재삭제 · 아이콘 요청 교대 · 검증 결과 폐기 · 정규화 비멱등 2종 · 순환 잔여 파일) 와 그 밖 BR · 구현 세부 위반 변형 14개 (다른 프로그램 값 보호, 늦은 결과 수용, 대소문자 비교, 2단 큐 순서, 복원 허용 오차 등), 모두 22개를 새 시험 (예시 또는 속성) 이 실패로 잡음

## 5. 속성 기반 테스트 설정 · 재현 (PBT-07 · 08 · 09)

| 항목 | 내용 |
| --- | --- |
| 프레임워크 | `proptest` 1.12 (기존 dev 의존성, 추가 crate 없음, PBT-09) |
| 사례 수 | proptest 기본 256 (`PROPTEST_CASES` 로 변경). 작성 중 확인용으로 hotkey 20,000 · path 200,000 · log 50,000 · task 20,000 사례 실행, 모두 통과 |
| 축소 | 기본값 (켜짐), 끄거나 우회한 시험 없음 |
| 실패 seed | `crates/winder-core/proptest-regressions/<파일>.txt` (`FileFailurePersistence::Direct`, cargo 가 통합 시험을 패키지 폴더에서 실행). 기본값 `SourceParallel` 은 `tests/` 위에서 `lib.rs` 를 찾지 못해 시험 파일 옆에 기록하고 매번 경고를 내므로 바꿈. 생성된 파일은 저장소에 커밋. 현재 기록된 seed 없음 (실패 없음) |
| 실패 출력 | proptest 가 축소된 최소 입력과 seed (`cc ...` 줄) 를 출력 → CI 로그로 재현 가능 |
| CI | `tools/check.ps1` · `.github/workflows/ci.yml` 의 `cargo test --workspace` 에 포함 (제외한 속성 시험 없음) |
| 생성기 (PBT-07) | `tests/common/mod.rs` 한곳: `run_case` (값 없음 / 다른 프로그램 / 현재 exe / 다른 위치 Winder, 정답 분류 포함), `valid_combo` · `any_combo`, `exe_path` · `folder_name`, `any_path` · `tricky_path_text`, `log_message`. 정답은 구현 함수가 아니라 생성 분류에서 얻음. debug 빌드 시험 스레드 스택을 넘지 않게 `BoxedStrategy` 로 돌려줌 |

- Run 값 생성기의 입력 공간 (business-logic-model 7절): 따옴표 있음 · 없음 · 닫지 않음, 앞 공백, 인수 유무 (상주 실행 인수 · 조합 · 다른 인수 · 끝 공백), 공백 · 한글 · 괄호 · 중간 `.exe` 폴더, 같은 exe 의 다른 표기 (대소문자 · `/` · 연속 구분자 · `.\<폴더>\..` · `\\?\`), 다른 위치 Winder (다른 드라이브 · 환경 변수 경로 · 파일 이름만 · UNC), 다른 프로그램 (비슷한 이름 `winder-helper.exe` · `winder.exe.exe` 등, 인수로 현재 exe · Winder 경로를 넘기는 명령), 값 형식 (REG_SZ · REG_EXPAND_SZ · 끝 NUL 없음 · NUL 뒤 문자 · 홀수 길이 · 잘못된 UTF-16 · DWORD · QWORD · BINARY · NONE · MULTI_SZ · 알 수 없는 형식)
- 입력 공간에서 뺀 부분 (BR 이 답을 정하지 않은 입력): `.exe` 뒤에 공백이 오는 폴더 이름 (따옴표 없는 명령에서 Windows 도 파일 시스템을 찾아봐야 구분), 따옴표 없는 .exe 가 아닌 프로그램 뒤의 `.exe` 로 끝나는 인수 (7절 1, 해소 후에도 생성기에는 넣지 않고 예시 시험으로 확인)

## 6. Code Generation 중 정한 세부 (설계 문서 보완)

M2 ~ M6 에서 정한 세부로, 설계 문서 (business-rules · domain-entities · business-logic-model) 를 보완함. 모두 M7 · M8 시험으로 고정

| # | 세부 | 보완하는 설계 |
| --- | --- | --- |
| 1 | Run 값 데이터 = `"<exe>" --hotkey-agent` (조합은 넣지 않음), "현재 exe 를 가리킴" 판정은 exe 경로만 비교, 상주 실행 인수 = `--hotkey-agent [조합]` | BR-F-41 · 43 · 48 (인수 이름 확정) |
| 2 | 백업 = `HKCU\Software\Winder` 의 REG_BINARY 값 `HotkeyBackup` (형식 `WHB1`, 손상 = 백업 없음), 닫은 안내 = REG_MULTI_SZ `HotkeyNoticeDismissed` (최대 8쌍) | domain-entities `HotkeyBackup` · `NoticeDismissal`, BR-F-44 |
| 3 | "Winder 를 가리킴" = 현재 exe 와 같은 경로이거나 파일 이름이 `winder.exe`. Run 값 안의 환경 변수는 확장하지 않음 | BR-F-41 (4) · 42 · 43 |
| 4 | `enable`: 조합 사용 중 = `Ok(HotkeyTaken)`, 잘못된 조합 = `Err(Unsupported)`. 롤백 뒤 값을 다시 읽어 직전 상태와 같을 때만 이번 호출이 만든 백업 삭제. 실행 중이던 상주 프로세스를 새 조합으로 다시 등록한 뒤 Run 값 쓰기가 실패해도 다시 등록은 되돌리지 않음 | BR-F-41 (2) · (6) |
| 5 | `disable`: 상주 프로세스 종료가 실패해도 Run 값 처리를 계속한 뒤 종료 오류를 돌려줌. 반환 = `Off`, 다른 프로그램 값을 그대로 둔 경우만 `ChangedByOther` | BR-F-42 |
| 6 | `HotkeyCombo` 에 `win` 필드 (Win 조합을 표현하고 거부하기 위함) | domain-entities `HotkeyCombo`, BR-F-47 |
| 7 | 정규화 경계: 서버 이름이 `?` 인 UNC 와 드라이브 모양 상대 경로는 멱등을 위해 `\\?\UNC\?\...` · `.\C:...` 로 표기, `C:x` → `C:\x`, `\\.\` 장치 경로는 범위 밖 | BR-F-45 |
| 8 | 도메인 차이: `Location = ThisPc \| Item { id, name }`, `TaskOutcome::Resolved(Location)`, 추가 결과 `Icons` · `Completed(CompletedOp)` · `Restored` · `Verified`, `AppError.site` = 소유 문자열, `RecycledRecord.started_at_ms` | domain-entities 2 · 3 · 6절 |
| 9 | 추가 명령 `NavigateRequested` (같은 폴더 생략, 진행 중 경로 해석 취소) · `OpenPathRequested` (BR-F-06 · 82), 추가 효과 `Navigate` · `ApplyHotkey` · `SaveNoticeDismissal`. `ShowNotice` · `ShowFatalDialog` 효과 없음 (배너 = 상태) | domain-entities 1절 |
| 10 | 칼럼뷰 시험 열거 = `Column(pane, 0)`, 경로 해석 = `Pane(pane)`. `NavigationPending` 은 즉시 상태로, 300 ms 표시는 화면 계층 타이머. 트리 2초 규칙은 화면 계층 (core 상수 `TREE_SELECTION_WINDOW`) | BR-F-35 · 80 · 82 · 83 |
| 11 | 아이콘: 못 찾음 · 실패 = 기본 아이콘 (다시 요청 안 함), 취소 = 다음에 다시 요청 | BR-F-72 |
| 12 | 휴지통 복원: 복원 중 되돌리기는 무시, 결과는 기록이 그대로일 때만 반영, 찾지 못한 항목은 기록에서 빠지고 실패한 항목은 다시 시도용으로 남음 | BR-F-51 · 52 |
| 13 | 배너: 종류마다 1개 (최신), 바꿔 끼우면 새 `NoticeId` | domain-entities `NoticeKind` · `NoticeId` |
| 14 | `ThemeInfo.accent_on_title_bar` (`ColorPrevalence` 0 · 1 · 없음), 팔레트 8색 (배너 포함), 선택 글자 색 = 강조색 밝기로 선택, `Palette::verification()` (TV-05) | BR-F-60 · 62 · 63 |
| 15 | 시작 요약 = 밀리초 소수 1자리, 기록된 단계만 BR-F-01 순서로. 로그 줄 끝 = `"\n"`. `TvId` 에 `Tv07` 포함 | BR-F-02 · 21, domain-entities 8절 |

시험 중 확인한 세부 (위 표에 없는 동작, 이후 unit 참고)

- 로그 순환: 현재 파일이 비어 있으면 한 줄이 10MB 를 넘어도 순환하지 않음 (빈 파일만 밀려나 가장 오래된 로그를 잃지 않게). 현재 파일 크기 한도의 예외는 "한도보다 큰 한 줄만 든 파일" 뿐
- 로그 한 줄: 역슬래시는 치환하지 않음 (경로 가독성) → 치환은 되돌릴 수 없는 손실 변환이고 해석 함수도 없음 (PBT-02 왕복 대상 아님, 역슬래시 없는 원문은 되돌리면 그대로임을 시험)
- 타입 모양: `RunValueState::Present(RegValue)` (형식 + 바이트 묶음), `HotkeyStatus::PathMismatch` 필드 = `String`, `TaskSpec.generation` 필드, `VerificationResult.notes` = 목록 · `Outcome::NeedsReview` 추가
- `disable` 은 상주 프로세스가 없어도 동작 (`--hotkey-off` 복구 경로), 끄기 뒤 Run 값이 다른 프로그램 값이면 다시 끄기는 `ChangedByOther`

## 7. 미결 사항

| # | 내용 | 현재 동작 | 처리 |
| --- | --- | --- | --- |
| 1 | BR-F-43 이 정하지 않은 입력: 따옴표 없는 .exe 가 아닌 프로그램 (`.cmd` · `.bat` · `cmd` 등) 뒤 인수가 winder.exe 경로로 끝나는 Run 값 (예: `C:\Tools\launch.cmd D:\Apps\winder.exe`, `cmd /c C:\...\winder.exe`) | M7 시점: `command_exe_path` 가 인수까지 경로로 읽어 다른 위치의 Winder 로 판정 → 끄기가 그 값을 지울 수 있었음 | 해소 (2026-12-07, 공개 시그니처 그대로): 앞 프로그램 기준 추출 = 경로 구분자 없는 첫 낱말은 명령 이름, 경로는 바로 뒤에 공백 · 끝이 오는 가장 앞의 `.exe` · `.com` · `.bat` · `.cmd` 까지. `a_launcher_with_a_winder_argument_is_another_program` 의 `#[ignore]` 제거, 추출 예시 2건 추가 |
| 2 | BR-F-82 · 83 이 정하지 않은 경우: 경로 해석이 진행 중일 때 기본 보기 안에서 사용자가 다른 폴더로 이동 (`LocationChanged`) | 해석은 취소되지 않아 늦게 온 성공 결과가 그 pane 을 다시 이동시킴 (`NavigateRequested` 는 취소함) | 소스 · 시험 변경 없음. 주소창이 생기는 U2 에서 정할 것 |
