# 진입점 · 도구 요약 - U1 foundation (`winder-app`, `tools`)

- 계획 Step M20 ~ M22 결과 + M24 문서 (`aidlc-docs/construction/plans/foundation-code-generation-plan.md` 4절 F · G)
- 위치: `crates/winder-app` (실행 파일 `winder.exe`, 소스 7개 + `build.rs` + `winder.manifest`), `tools/` (스크립트 2개), `.github/workflows/ci.yml`
- 기준: business-rules (BR-F-01 ~ 07 · 14 · 15 · 46 · 48 · 75 · 82), logical-components (LC-08 StartupSequencer · LC-12 Metrics), nfr-requirements (NFR-01 · 04 · 12 · 13 · 18), spike-report (S1 매니페스트 · 링커, S4 측정 방식)
- `#![forbid(unsafe_code)]`: Win32 호출은 `winder-shell` · `winder-ui` 공개 API 로만. 검증에 필요한 Win32 호출은 두 crate 에 `probe` 모듈로 추가 (8절, 기존 API 변경 없음)
- 사용자 안내 (빌드 · 실행 · 검사 · 실행 단축키 되돌리기) = workspace 루트 `README.md`

## 1. 파일

| 파일 | 주요 항목 | 내용 | Step |
| --- | --- | --- | --- |
| `src/main.rs` | `main`, `run`, `run_agent_mode`, `hotkey_off`, `run_window`, `startup_failed` | 시작 순서 (BR-F-01), 분기 (주 창 · 상주 실행 모드 · `--hotkey-off`), 종료 코드, release `windows_subsystem = "windows"` | M20 |
| `src/launch.rs` | `AppArgs` (`from_env` · `parse`), `MeasureArgs` | 앱 전용 옵션 (측정 · 검증) 을 떼어 내고 나머지를 core `parse_launch_args` 에 넘김 | M20 · M21 |
| `src/measure.rs` | `MeasureObserver` (`StartupObserver`), `CSV_HEADER`, `csv_row`, `csv_path`, `profile` | `--measure-startup`: 측정 1회 → CSV 1줄 → 창 닫기 (LC-12, TV-04 반복용) | M21 |
| `src/verify/mod.rs` (debug) | `Verification` (`new` · `install` · `observer` · `attach`), `parse_plan`, `AutoRun` | 검증 작업 실행 함수 연결 (`ShellTaskHandler::with_verifier`), `--verify` 자동 실행 | M21 |
| `src/verify/runner.rs` (debug) | `Runner` (`wait_for` · `span_start` · `span_end` · `go_to` · `navigate` · `items` · `resolve`), `UiSpan`, `TempDir`, `same_folder`, `verdict`, `log_line_time_ms` | TV 공통 도구: UI 상태 기다리기, 구간별 UI 응답, 임시 폴더, 로그 읽기 | M21 |
| `src/verify/screen.rs` (debug) | `tv01`, `tv03`, `tv05`, `tv07` | 화면 쪽 TV | M21 |
| `src/verify/system.rs` (debug) | `tv02`, `tv04`, `tv06`, `on_demand_only` | 시스템 쪽 TV (실행 단축키 · 콜드 스타트 · 휴지통) | M21 |
| `build.rs` | 링커 인수 | `/MANIFEST:EMBED` + `/MANIFESTINPUT:winder.manifest`, `/MANIFESTUAC:NO` (실행 권한은 매니페스트 한 곳), `/DEPENDENTLOADFLAG:0x800` (정적 의존 DLL = System32 만), msvc 대상에서만 | M20 |
| `winder.manifest` | - | asInvoker, PerMonitorV2 (+ `true/pm` 대체), Common Controls 6.0, supportedOS Windows 10/11 GUID, `activeCodePage` 없음 (UTF-16 API 만) | M20 |
| `Cargo.toml` | `[[bin]] name = "winder"` | exe 이름 = `winder.exe` (core `EXE_FILE_NAME` 판정과 일치) | M20 |
| `tools/check.ps1` | `-SkipTests` | fmt → clippy `-D warnings` → test → 소스 검사, 종료 코드 0 · 1 (CI 와 같은 순서) | M1 |
| `tools/measure-startup.ps1` | `-Runs` · `-Exe` · `-Build` · `-IdleSeconds` · `-Out` · `-PauseMs` | release 콜드 스타트 N회 (기본 10) → 중앙값 · 최소 · 최대, NFR-01 · 04 판정, 종료 코드 0 · 1 · 2 | M22 |
| `.github/workflows/ci.yml` | job `check` | push · pull request 마다 `windows-latest`, `rustup toolchain install` (1.95.0) → `tools/check.ps1`, cargo 캐시, 60분 제한 | M1 |

## 2. 시작 순서 · 종료 코드

| 순서 | 단계 | 실패 시 | 기록 |
| --- | --- | --- | --- |
| 0 | `AppArgs::from_env` (앱 옵션 분리) | 값 없는 옵션 = 아래 2 뒤 Warn 로그, 경로로 쓰지 않음 | - |
| 1 | `log::init(LogConfig::for_app())` | 디버거 출력만 (BR-F-03, 시작 실패 아님) | `LogInit` |
| 2 | `boundary::install_panic_hook()` | - | - |
| 3 | `system::os_build()` + `is_supported_build` (22621) | 미지원 = 종료 코드 2. 빌드를 읽지 못하면 막지 않음 (Warn) | `OsCheck` |
| 4 | `parse_launch_args` 분기 | `HotkeyAgent` → `agent::run_agent` / `HotkeyOff` → `LaunchHotkey::disable` (둘 다 주 창 없음, 미지원 OS = 안내창 없이 2) | - |
| 5 | `ComApartment::ole()` (UI 스레드 OLE STA, `run` 끝까지 유지) | 종료 코드 3 + 안내창 | `ComInit` |
| 6 | `ShellTaskHandler` (debug = 검증 실행 함수 설치) → `MainWindowConfig` (`open_path` = 명령줄 경로, `hotkey` = `LaunchHotkey::for_current_exe().ok()`, `observer` = 측정 > 자동 검증) | 실행 단축키 구성 실패 = Warn, `hotkey = None` 으로 계속 | - |
| 7 | `MainWindow::create` | `Startup(단계)` = 종료 코드 3 + 안내창 (`startup_failure_message`: 단계 · 오류 요약 · 로그 경로), `Panic` = 종료 코드 4 (안내창은 주 창이 이미 보임) | `WindowCreate` · `BrowserCreate` · `TreeCreate` (주 창) |
| 8 | `handler.set_owner(hwnd)`, debug `verification.attach(window.handle())` | - | - |
| 9 | `MainWindow::run` (첫 프레임 · 시작 요약 1줄 · `ready` 1줄 · 메시지 루프) | 반환 `exit_code` 그대로 | `FirstFrame` (주 창) |

| 종료 코드 | `ExitCode` | 경우 |
| --- | --- | --- |
| 0 | `Normal` | 정상 종료, `--hotkey-off` 성공, 상주 실행 모드 종료 · 이미 실행 중 (`AgentExit::Stopped` · `AlreadyRunning`) |
| 2 | `UnsupportedOs` | OS 빌드 22621 미만 (BR-F-04, AC-34-2). 창 모드만 안내창 (`UNSUPPORTED_OS_MESSAGE`) |
| 3 | `StartupFailed` | 필수 단계 실패 (BR-F-05), `--hotkey-off` 실패, 상주 실행 모드 시작 실패 (`AgentExit::Failed`) |
| 4 | `Panic` | UI 스레드 패닉 (BR-F-14), `main` 의 `catch_panic("진입점")` 이 잡은 경계 밖 패닉 (BR-F-15, 기본 101 대신) |

## 3. 명령줄 옵션

`launch.rs` 가 앱 옵션을 먼저 떼어 내고 (대소문자 무시, 위치 무관), 나머지만 core `parse_launch_args` 로 해석 (첫 인수 기준)

| 옵션 | 처리 | 빌드 | 내용 |
| --- | --- | --- | --- |
| `<경로>` | core (`Window { path }`) | 모두 | 시작 폴더. 첫 인수만, 작업 스레드에서 해석 (BR-F-06 · 82), 실패 = 내 PC + 배너 "경로를 열지 못했습니다: ..." |
| `--hotkey-off` | core (`HotkeyOff`) | 모두 | 창 없이 BR-F-42 끄기 → 결과 1줄 (`log::write_forced` + 표준 출력), 성공 0 · 실패 3 (BR-F-46) |
| `--hotkey-agent [조합]` | core (`HotkeyAgent`) | 모두 | 상주 실행 모드 (BR-F-48). `--agent-instance <이름>` 이 있으면 `AgentArgs::parse` (winder-shell 시험 인스턴스), 없으면 `AgentArgs::production(combo)` |
| `--measure-startup` | 앱 | 모두 | 측정 모드 (4절) |
| `--measure-out <파일>` | 앱 | 모두 | 측정 CSV 경로. 값 없음 = Warn |
| `--measure-idle <초>` | 앱 | 모두 | 측정 뒤 유휴 대기 (상한 3600). 숫자 아님 = Warn |
| `--verify <항목>` | 앱 | debug | `safe` (TV-01 · 03 · 04 · 05) · `all` · `TV-01,TV-05` (`tv01` · `1` 도 받음, 구분자 `,` · 공백 · `;`), 모르는 항목 = Warn. release = Warn 후 무시 |

- `--measure-out` · `--measure-idle` 은 `--measure-startup` 이 있을 때만 측정 모드를 켬
- 측정 모드와 `--verify` 를 함께 주면 측정 관찰자만 붙음

## 4. 측정 출력 형식 (`--measure-startup`)

- 주 창의 `StartupObserver` 로 붙어 `measured` (참고 지표까지 잰 시점) 에 CSV 1줄을 쓰고 창을 닫음 (종료 코드 0)
- 파일 쓰기 · 유휴 대기 = 별도 스레드 (UI 스레드 밖). 첫 프레임 뒤 40초 + 유휴 초 안에 끝나지 않으면 행 없이 닫음 (Warn)
- 기본 CSV = `%LOCALAPPDATA%\Winder\verify\startup-runs.csv`, 새 파일 · 빈 파일이면 머리줄 먼저, 없는 값 = 빈 칸, 소수 1자리
- 시간 기준 = 프로세스 생성 시각 (`GetProcessTimes`, NFR-01 측정 정의)

| 열 | 내용 |
| --- | --- |
| `utc` · `profile` · `pid` | 기록 시각 (UTC 밀리초), `release` · `debug`, 프로세스 ID |
| `first_frame_ms` | 첫 프레임 = 주 창 첫 `WM_PAINT` + `DwmFlush` 완료 (NFR-01 판정 값) |
| `process_to_main_ms` · `main_to_frame_ms` | 첫 프레임을 `main` 진입 전 (로더 · 정적 초기화) 과 뒤 (`StartupTiming.total`) 로 나눔 |
| `log_ms` · `os_ms` · `com_ms` · `window_ms` · `browser_ms` · `tree_ms` · `frame_ms` | 시작 요약 1줄의 단계 시간 (BR-F-02) |
| `ready_ms` | 첫 폴더 표시 완료 (기본 보기 첫 `OnNavigationComplete`) |
| `full_frame_ms` | 참고 지표: 창 전체 첫 그리기 (첫 프레임 뒤 그릴 창이 남지 않은 첫 시점) |
| `items_shown_ms` | 기본 보기에 항목이 처음 보인 시점 |
| `content_frame_ms` | 참고 지표: 항목 그리기 끝 (항목이 보인 뒤 그릴 창이 남지 않은 첫 시점) |
| `pws_mb` · `private_mb` | 측정 직후 `PrivateWorkingSetSize` · `PrivateUsage` (MB) |
| `idle_s` · `idle_pws_mb` · `idle_private_mb` | `--measure-idle` 초 유휴 뒤 메모리 (NFR-04: 60초) |

`tools/measure-startup.ps1` 출력

- 지표 12개 표 (첫 프레임, main 전 · 후, 단계 4개 (창 · 기본 보기 · 폴더 트리 · 첫 프레임), `ready`, 참고 지표 2개, 항목 처음 보임, 시작 직후 개인 작업 집합): 중앙값 · 최소 · 최대 · n
- 판정 줄: `NFR-01 통과` · `실패` (첫 프레임 중앙값 ≤ 300 ms), `-IdleSeconds` > 0 이면 1회 더 실행해 `NFR-04 통과` · `실패` (≤ 100 MB). debug 빌드 값이면 주의 줄
- 매회 `ProcessStartInfo.ArgumentList` 로 인수 전달 (공백 · 한글 경로), 회당 제한 90초 + 유휴 초 (넘으면 종료 후 실패 1회), 각 회 사이 `-PauseMs`
- 종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 빌드 실패 · 측정 줄 없음)

## 5. 검증 실행기 (debug 전용, BR-F-75)

- 흐름: 툴바 "검증" 메뉴 (TV 7개 + "시험용 팔레트 (TV-05 팔레트 교체)") 또는 `--verify` → `Command::RunVerification(TvId)` → `reduce` 가 `Verify(TvId)` 작업 제출 (세대 수용, 결과 폐기 없음) → 작업 스레드 (STA) 에서 `verify` → `TaskOutcome::Verified` → 배너 "TV-0n ... 완료: 판정" + `%LOCALAPPDATA%\Winder\verify\verification-log.md` 에 절 덧붙임 (`render_section`)
- 실행기는 주 창을 우편함 명령 (`UiHandle::send`) 으로만 움직이고 (BR-F-36), 결과는 `UiHandle::snapshot` 을 10ms 간격으로 읽어 기다림
- 자동 실행 (`AutoRun`): 첫 프레임 2초 뒤 항목을 차례로 (항목당 최대 20분), 끝나면 창 닫기. 결과마다 실행 방식 (자동 · 검증 메뉴) · 빌드 · PID 기록
- 판정 (`verdict`): 자동 확인 실패 있음 = Fail, 눈으로 볼 항목이 남음 = NeedsReview (확인 목록을 보고서 메모로), 모두 자동 = Pass

| TV | 자동 실행 (`--verify`) | 검증 메뉴에서 직접 시작할 때만 | 자동 확인 · 측정 |
| --- | --- | --- | --- |
| TV-01 | 실행 | - | 앱 모드 · 투명 효과 · 강조색 표시 · 고대비 읽기, 주 창 `DWMWA_USE_IMMERSIVE_DARK_MODE` = FALSE, `DWMWA_SYSTEMBACKDROP_TYPE` = Mica (고대비 = 없음), 라이트 팔레트 사용 |
| TV-02 | 건너뜀 | 전부 (실제 Run 값 켜기 · 끄기, 전역 단축키 등록, `SendInput` 합성 입력 3회, 새 창 3개) | 상주 프로세스 보이는 창 0개 · 개인 작업 집합 ≤ 10 MB (NFR-18), 입력 3회 → 새 프로세스 3개 (NFR-07), 입력 → 첫 프레임 중앙값 ≤ 300 ms (로그 시각 기준), 끄기 뒤 Run 값 형식 · 바이트 원복 (NFR-14) · 백업 삭제 · 상주 프로세스 없음. 시작 전 상태가 `Off` · `ChangedByOther` 가 아니면 시험 안 함 (사용자 설정 보호) |
| TV-03 | 실행 | - (가속키 · 트리 클릭 · 메뉴 화면은 확인 목록) | 임시 폴더 이동 시간 · 이동 중 UI 응답, 클래식 전체 메뉴 만들기 (화면에 띄우지 않음, `delete` · `copy` · `properties` 동사), `OnNavigationComplete` 의도적 패닉 → Error 로그 · 프로세스 유지 · 다음 이동 정상 |
| TV-04 | 실행 (새 프로세스 `--measure-startup` 10회, 창이 잠깐 보임) | - | 첫 프레임 중앙값 (release 만 판정), main 전 · `ready` · 참고 지표 · 단계 · 시작 직후 메모리, 이 창 1분 유휴 개인 작업 집합 ≤ 100 MB |
| TV-05 | 실행 (임시 폴더 1천 · 1만 파일, 패널에 키 메시지 게시) | - | 칼럼뷰 첫 화면 · 전체 시간 (NFR-02 기록), 열기 · 스크롤 중 UI 응답 (NFR-03), 보이는 행 아이콘 대기 0 |
| TV-06 | 건너뜀 | 전부 (실제 휴지통 삭제 · 복원, 셸 실행 취소 기록) | 3개 휴지통 삭제 · `$R` 경로 기록 → 앱 복원 (원위치 · 내용 일치 · 남은 휴지통 항목 0), 같은 경로 두 번 삭제 시 첫 기록 = 첫 내용 · 마지막 되돌리기 = 둘째 내용 |
| TV-07 | 건너뜀 | 전부 (TEST-NET `\\192.0.2.x` 해석 · 이동 · 메뉴, 수 분 SMB 연결 시도) | 경로 해석 · 300ms 대기 표시 · 해석 중 UI 응답, 기본 보기 이동 대기 구간 · UI 응답, 메뉴 만들기 시간 (참고). 단계마다 다른 주소 (캐시된 실패 방지) |

- UI 응답 (`UiSpan`) = 주 창 처리 시간 감시의 50ms 초과 수 차이 + 다른 스레드의 `WM_NULL` 확인 (250ms 제한, 50ms 간격, 근사) 최장 무응답 · 응답 없음 표시
- 임시 폴더 = `%TEMP%\winder-verify-<pid>-<이름>` (끝나면 삭제)

## 6. 업무 규칙 · AC 대응

| ID | 구현 | 확인 |
| --- | --- | --- |
| BR-F-01 | `run` 단계 순서, 상주 실행 모드 · `--hotkey-off` 는 OS 확인 뒤 분기 (주 창 없음) | 코드, 실행 확인 |
| BR-F-02 · NFR-01 · AC-33-1 | 로그 · OS · COM 단계 시간 기록 (`StartupClock`), 나머지 · 요약 줄은 주 창, `--measure-startup` · `measure-startup.ps1` | 실측 (7절) |
| BR-F-03 | `log::init` 실패를 시작 실패로 보지 않음 | 코드 (판정은 shell `Logger`) |
| BR-F-04 · NFR-12 · AC-34-2 | `os_build` + `is_supported_build`, 창 모드 안내창 · 종료 코드 2 | 코드 (22621 미만 PC 실행은 수동) |
| BR-F-05 | `startup_failed` (COM 실패 · `MainWindow::create` 의 `Startup(단계)`) → 안내창 + 3 | 코드 |
| BR-F-06 · 82 | 명령줄 경로 = `config.open_path` (작업 스레드 해석은 core · ui) | 실행 확인 (ui-summary) |
| BR-F-07 · AC-21-1 | 단일 인스턴스 검사 없음 | 코드, TV-02 (새 프로세스 3개) |
| BR-F-14 · 15 | `Panic` = 4 (주 창), `main` 의 `catch_panic` = 4 | 코드 (주 창 패닉은 ui-summary 실행 확인) |
| BR-F-46 · AC-20-4 (엔진) | `hotkey_off` (`LaunchHotkey::disable`), README `reg delete` 안내 | shell agent 시험 (끄기), `README.md` |
| BR-F-48 | `run_agent_mode` (`AgentArgs`, `AgentExit::exit_code`) | shell agent 시험 |
| BR-F-75 | `Verification::install` (`with_verifier`) + 메뉴 · `--verify` | 실행 확인 |
| AC-21-2 · AC-20-2 · AC-20-3 · NFR-07 · 14 · 18 | TV-02 (직접 시작) | M25 |
| AC-25-1 · AC-25-3 | TV-01 | M25 (눈으로 볼 항목) |
| AC-31-2 · NFR-08 | TV-03 콜백 의도적 패닉 | 자동 검증 (7절) |
| AC-33-3 · NFR-04 | `--measure-idle`, TV-04 1분 유휴 | 실측 (7절, 내 PC 기준) · M25 (1천 항목 폴더 조건) |
| AC-05-1 · AC-07-1 (검증) | TV-06 (직접 시작) | M25 |
| AC-34-1 · NFR-13 | 매니페스트 asInvoker · `/MANIFESTUAC:NO`, CRT 정적 링크 (`.cargo/config.toml` `+crt-static`) | VCRUNTIME 의존 없음 확인 (M20), UAC 요청 없음은 수동 확인 대상 |
| NFR-15 · BR-F-08 | 매니페스트 PerMonitorV2 | 코드 (주 창이 스레드 문맥 확인) |
| NFR-17 | `tools/check.ps1`, `ci.yml` | 로컬 통과 (7절), CI 통과는 M23 |

## 7. 시험 · 실측

| 파일 | 수 | 내용 |
| --- | --- | --- |
| `src/launch.rs` | 3 | 앱 옵션 분리 뒤 경로 유지, `--hotkey-off` · `--hotkey-agent` · 인수 없음 통과, 값 없는 옵션 = 경로로 쓰지 않음 · 측정 모드는 `--measure-startup` 만 |
| `src/measure.rs` | 2 | 머리줄 열마다 값 1개 · 계산 (main 전 = 첫 프레임 - total), 빈 보고서도 모든 열 |
| `src/verify/mod.rs` (debug) | 1 | `safe` · `all` · 코드 · 숫자 · 중복 · 모르는 항목 |
| `src/verify/runner.rs` (debug) | 2 | 로그 시각 ↔ 로그 형식 왕복, 판정 합치기 |

- `tools/check.ps1` 통과 (2026-12-08, 이 PC): workspace 시험 321 통과 · 실패 0 · 무시 1, 소스 검사 0건. release 빌드 통과

시작 시간 · 메모리 (release, `tools/measure-startup.ps1`, 2026-12-08, 이 PC, OS 파일 캐시 따뜻한 상태)

| 지표 | 값 | 기준 |
| --- | --- | --- |
| 첫 프레임 (프로세스 생성 → 첫 `WM_PAINT` + `DwmFlush`) | 중앙값 140.1 ms (127.3 ~ 160.8, 10회) | NFR-01 ≤ 300 ms 통과 |
| 그중 main 진입 전 | 중앙값 13.4 ms | - |
| `ready` (첫 폴더 표시 완료) | 중앙값 87.7 ms | 기록 |
| 시작 직후 개인 작업 집합 | 6.2 MB | - |
| 1분 유휴 개인 작업 집합 (내 PC) | 7.1 MB | NFR-04 ≤ 100 MB 통과 |

- `ready` 가 첫 프레임보다 앞섬: 첫 이동이 기본 보기 만들기 안에서 동기로 끝남 (ui-summary 5절 `ready` 정의)
- ui-summary 의 하네스 값 (첫 프레임 453 ~ 569 ms, main 전 약 300 ms) 과 달리 실제 exe 의 main 전 = 13.4 ms → 하네스 몫이었음
- M20 ~ M22 작업 중 자동 검증 (debug, 참고): TV-03 이동 62 ms · 메뉴 명령 35개 · 콜백 패닉 포착, TV-04 10/10 정상 종료, TV-05 1만 항목 스크롤 중 50ms 초과 0건. 정식 결과 · 판정은 M25 `verification-report.md`

## 8. winder-shell · winder-ui 에 더한 검증 보조 (`probe`)

`winder-app` 은 `unsafe` 를 쓰지 않으므로 검증에 필요한 Win32 호출을 두 crate 에 모음. 기존 공개 API · 동작 변경 없음, 새 의존성 · `windows` 기능 없음

| 위치 | 항목 | 쓰는 곳 | 내용 |
| --- | --- | --- | --- |
| `winder_shell::probe` | `ResponsivenessProbe` (`start` · `reset` · `read`), `Responsiveness`, `PROBE_TIMEOUT` (250ms) · `PROBE_INTERVAL` (50ms) | TV-03 · 05 · 07 | 다른 스레드에서 주 창에 `WM_NULL` (`SendMessageTimeoutW`) 을 계속 보내 최장 무응답 구간 · `IsHungAppWindow` (S6 방식) |
| `winder_shell::probe` | `frame_attributes` (`FrameAttributes`) | TV-01 | 주 창 `DWMWA_USE_IMMERSIVE_DARK_MODE` · `DWMWA_SYSTEMBACKDROP_TYPE` 읽기 |
| `winder_shell::probe` | `top_level_windows` (`TopWindow`), `close_window`, `wait_process_exit` | TV-02 | 새 Winder 창 · 상주 프로세스 보이는 창 세기, 시험이 연 창 닫기 · 종료 대기 |
| `winder_shell::probe` | `send_chord` | TV-02 | `SendInput` 합성 키 입력 1회 (다른 앱에 갈 수 있어 검증 메뉴 직접 시작 때만) |
| `winder_shell::probe` | `post_key` | TV-05 | 우리 창에 키 메시지 게시 (시스템 입력 아님) |
| `winder_shell::probe` | `simple_item_id` | TV-07 | `SHSimpleIDListFromPath` (네트워크 · 파일 시스템 접근 없이 PIDL) |
| `winder_shell::probe` | `menu_summary` | TV-03 · 07 | 클래식 전체 메뉴를 띄우지 않고 만들어 요약 + 만드는 시간 |
| `winder_ui` (`win::probe`) | `UiSnapshot`, `UiHandle::snapshot` | 검증 실행기 | UI 상태 요약 (위치 · 이동 · 해석 · 칼럼뷰 · 아이콘 대기 · 휴지통 · 배너 · 처리 시간 감시 · 시험용 팔레트). 화면 반영 뒤 (`publish_snapshot`) · 메시지 1건 뒤 (`publish_watchdog`) 갱신 |
| `winder_ui` (`win::probe`) | `show_alert` | 진입점 | 시작 실패 · 지원하지 않는 OS 안내창 (`MessageBoxW`) |
| `winder_ui` (`win::probe`, debug) | `arm_callback_panic`, `OnNavigationComplete` 안의 `fire_callback_panic` | TV-03 | 다음 이동 완료 콜백에서 의도적 패닉 1회 (`guard_callback` 이 `E_FAIL` 로 바꿈) |

- 키보드 훅 · 입력 감시 없음 (NFR-18, `tools/check.ps1` 통과)

## 9. 설계 판단 (문서가 열어 둔 부분)

| 주제 | 판단 | 이유 |
| --- | --- | --- |
| 앱 옵션 해석 | `launch.rs` 가 측정 · 검증 옵션을 먼저 빼고 나머지를 core `parse_launch_args` 에 넘김 | core 시그니처 변경 금지, 측정 옵션이 경로로 읽히지 않게 |
| 값 없는 옵션 | Warn 로그만, 다음 인수를 경로로 쓰지 않음 | 잘못된 명령줄이 엉뚱한 폴더 열기로 이어지지 않게 |
| OS 빌드 읽기 실패 | 막지 않고 Warn | `RtlGetVersion` 은 구조체 크기만 맞으면 실패하지 않음, 거짓 차단 방지 |
| 창 없는 모드의 미지원 OS | 안내창 없이 종료 코드 2 | 상주 실행 모드는 로그온 때 자동 시작 (화면에 안내창이 뜨면 안 됨) |
| 경계 밖 패닉 | `main` 전체를 `catch_panic` 으로 감싸 4 | Rust 기본 101 대신 정의된 종료 코드 (BR-F-15), 기록은 훅 |
| 실행 단축키 구성 실패 | Warn 후 `hotkey = None` 으로 주 창 계속 | 필수 단계 아님 (BR-F-05 목록 밖) |
| 관찰자 우선순위 | 측정 > 자동 검증 (주 창 관찰자는 1개) | 측정 줄에 검증 작업 부하가 섞이지 않게, 측정 모드는 기록 뒤 바로 창을 닫음 |
| 측정 종료 | 참고 지표까지 잰 뒤 (`measured`) 별도 스레드에서 쓰고 닫기, 40초 + 유휴 초 제한 | UI 스레드에서 파일 쓰기 · 대기 금지, 첫 이동이 끝나지 않는 환경에서 무한 대기 방지 |
| 검증 실행 위치 | `Verify(TvId)` 작업 스레드 (STA), UI 는 명령으로만 | BR-F-36 · 75, 검증 중에도 UI 응답 측정이 의미 있게 |
| 환경을 바꾸는 TV | TV-02 · 06 · 07 은 자동 실행에서 건너뜀 (사유 기록), 메뉴 직접 시작 때만 | 실제 Run 값 · 전역 단축키 · 합성 입력 · 휴지통 · 실행 취소 기록 · 긴 SMB 대기는 사용자 확인 뒤에만 |
| TV-02 시작 조건 | `Off` · `ChangedByOther` 일 때만, 끝나면 끄고 원복 확인 | 사용자가 켜 둔 실행 단축키 보호 |
| 입력 → 첫 프레임 (TV-02) | 입력 시각 → 새 프로세스 시작 요약 줄의 로그 시각 차 | 다른 프로세스의 첫 프레임 시각을 공개 API 로 직접 받을 길 없음, 로그는 밀리초 UTC |
| TV-07 주소 | TEST-NET-1 `\\192.0.2.x` (RFC 5737), 단계 · 프로세스마다 다른 주소 | 라우팅되지 않는 문서용 주소, 캐시된 실패로 짧게 끝나는 것 방지 |
| 매니페스트 | `/MANIFESTUAC:NO` 로 링커 UAC 조각을 빼고 매니페스트 `trustInfo` 한 곳만, `dpiAware true/pm` 대체 값 포함, `activeCodePage` 없음 | 실행 권한 정의 중복 방지, UTF-16 API 만 사용 |
| 링커 인수 | 인수 1개씩 (`cargo:rustc-link-arg-bins`), msvc 대상에서만 | 경로 공백 · 한글에 따옴표 처리 불필요 (S1 실측), 다른 대상 빌드 방해 안 함 |

## 10. 의존성 · 빌드

| 항목 | 내용 |
| --- | --- |
| 의존성 | `winder-core` · `winder-shell` · `winder-ui` (path) 만. 외부 crate 추가 없음 |
| 빌드 | release `windows_subsystem = "windows"` (debug = 콘솔), workspace release 프로필 (`lto = "thin"`, `codegen-units = 1`, `panic = "unwind"`) |
| CRT | `.cargo/config.toml` `+crt-static` (rev 1 Step 1) → VCRUNTIME 의존 없음 (exe 1개 실행, AC-34-1) |
| debug 전용 코드 | `verify` 모듈 · 툴바 "검증" · `arm_callback_panic` 은 `cfg(debug_assertions)`. `winder_shell::probe` 는 모든 빌드에 있으나 앱은 debug 검증에서만 사용 |

## 11. 남은 항목 · 한계

- M25 (기술 검증 보고서) 에서 할 일
  - TV-05 실행, 본 구조에서 TV-01 · 03 · 04 · 06 · 07 재확인, TV-02 실행 단축키 (상주 프로세스, 합성 입력) 재확인 + NFR-18 상주 메모리 측정 → `aidlc-docs/construction/foundation/verification-report.md`
  - 사용자 확인 목록 (눈으로 · 직접 조작): 다크 모드에서 모든 영역 라이트 · 강조색 제목 표시줄 · Mica 범위 (TV-01), 트리 클릭 · 키 입력 → 보기 이동, 우클릭 클래식 전체 메뉴 화면 · 실행, 기본 보기 F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z (TV-03), 시험용 팔레트 전환 · 칼럼뷰 한글 IME 이름 입력 · 배율 다른 모니터 (TV-05), 앱 휴지통 삭제 뒤 기본 보기 · 탐색기 Ctrl+Z (TV-06), 트리에서 응답 없는 경로 펼치기 · 우클릭 대기 커서 · 대기 중 다른 폴더 이동 취소 · 끊긴 매핑 드라이브 (TV-07)
  - AC-33-3 조건 (1천 항목 폴더 · 자세히 보기) 의 1분 유휴 메모리: 7절 값은 내 PC 기준
- Build and Test 로 넘김 (계획 7절): 재부팅 직후 콜드 스타트 1회, 실행 단축키 실제 키 입력 · 관리자 권한 창이 앞일 때 · 로그온 자동 시작
- M23: GitHub Actions CI 통과 확인 (로컬 `tools/check.ps1` 은 통과)
- U1 에는 실행 단축키를 켜는 화면이 없음 (U6 설정). 엔진 · `--hotkey-off` · 상주 실행 모드만 있고, 켜는 경로는 debug TV-02 뿐
- release 의 `--hotkey-off` 는 창 하위 시스템이라 콘솔 출력이 보이지 않음 → 결과는 종료 코드와 로그 1줄로 확인 (README)
- debug exe 로 실행 단축키를 켜면 (TV-02) 로그온 자동 시작 때 콘솔이 잠깐 생길 수 있음 (상주 실행 모드가 바로 `FreeConsole`, shell-summary 7절). TV-02 는 끝에 끄므로 남지 않음
- 기본 보기 4개 동시 메모리는 U1 에 다중 pane 화면이 없어 U5 에서 (S4 실측 8.0 MB)
