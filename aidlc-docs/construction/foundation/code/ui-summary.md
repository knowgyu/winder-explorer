# 화면 계층 요약 - U1 foundation (`winder-ui`)

- 계획 Step M16 ~ M19 결과 (`aidlc-docs/construction/plans/foundation-code-generation-plan.md` 4절 E)
- 위치: `crates/winder-ui/src` (순수 계산 모듈 8개 + 창 · 렌더 경계 `win/` 11개 파일), 시험 `crates/winder-ui/tests` (7개 파일)
- 기준: business-rules (BR-F-01 · 02 · 05 ~ 08 · 14 · 36 · 49 · 60 ~ 63 · 70 ~ 74 · 80 ~ 83), logical-components (LC-04 · 06 · 08 · 09 · 10), nfr-requirements (NFR-01 · 03 · 06 · 15, 5절 사용성 · 접근성), spike-report (S2b `WM_SETHOTKEY`, S3 가속키 · 메뉴, S6 메뉴 시간)
- `winder-core` · `winder-shell` 은 바꾸지 않음 (공개 API 만 사용)
- `unsafe` 는 `win` 모듈 아래에만, 블록마다 `// SAFETY:` 주석 (workspace lint `undocumented_unsafe_blocks` 통과). 순수 계산 모듈 (`geometry` · `layout` · `rows` · `lru` · `watchdog` · `mailbox` · `nav` · `ids`) 은 Win32 · `unsafe` 없음

## 1. 모듈

| 모듈 | 주요 타입 · 함수 | 내용 | Step |
| --- | --- | --- | --- |
| `win::app` | `MainWindow`, `MainWindowConfig`, `StartupClock`, `StartupReport`, `StartupObserver`, `RunOutcome`, `UiHandle` | 주 창 (C-21): 만들기 순서 · 첫 프레임 · `ready`, 메시지 루프 (처리 시간 감시 · 가속키 · Tab 순환), 명령 처리 (`reduce` → 효과 실행 → 바뀐 부분만 화면 반영), 우편함 처리, DPI · 테마 · `WM_SETHOTKEY` | M16 |
| `win` (mod) | `Sender`, `UiEvent`, `BrowserEvent`, `guarded`, `record_panic`, `show_panic_dialog`, `GdiFont`, `Painter` | 창 클래스 · 자식 창, 창 프로시저 패닉 경계 (BR-F-14), 우편함 보내기, 시스템 글꼴, GDI 그리기 (팔레트 색만) | M16 |
| `win::theme` | `current_theme`, `palette_for`, `apply_frame` | 라이트 제목 표시줄 · Mica (고대비 = 끔), 팔레트 선택 (고대비 = 시스템 색) | M16 |
| `win::toolbar` · `win::banner` · `win::status` | `Toolbar`, `Banner`, `status_proc`, `strip_proc` | 툴바 (칼럼뷰 시험 전환, debug "검증" 메뉴), 안내 배너 (`NoticeId` 줄마다 닫기 단추, 최대 4줄), 상태 표시줄 3칸 (시작 · 준비 시간, 항목 수 · 아이콘 캐시, UI 최대 처리 시간), pane 대기 표시 띠 | M16 |
| `win::explorer` | `ExplorerHost`, `BrowserEvents` (`#[implement]`) | 기본 보기 (C-23, `IExplorerBrowser`, 자세히 보기), 이동 · 이동 이벤트 → 우편함, 가속키 전달, 항목 수 | M17 |
| `win::tree` | `NavTree`, `TreeEvents` (`#[implement]`), `QUICK_ACCESS` | 폴더 트리 (C-27, `INameSpaceTreeControl`, 루트 = 홈 + 내 PC), 트리 ↔ 보기 (BR-F-80 · 81), 메뉴 전 대기 커서 | M17 |
| `win::render` | `RenderContext`, `DrawOutcome` | Direct2D HWND 렌더 대상 · DirectWrite 시스템 메시지 글꼴 (C-34, LC-09), 장치 손실 재생성 (BR-F-74), HICON → D2D 비트맵 (WIC) | M18 |
| `win::icons` | `IconCache`, `IconKey`, `IconBitmap` | 시스템 이미지 목록 → D2D 비트맵, LRU 512 (LC-10), 기본 아이콘 (스톡 아이콘) | M18 |
| `win::column` | `ColumnPanel` | 칼럼뷰 시험 패널 (C-24 기초): 가상화 1개 열, 키보드 · 휠 · 스크롤 막대, F2 Edit 덧씌우기, 클래식 메뉴 | M18 |
| `geometry` | `Rect`, `scale`, `scale_f32`, `BASE_DPI` | 정수 사각형 · DIP → 픽셀 (반올림, DPI 0 = 96) | M16 |
| `layout` | `main_layout`, `pane_grid`, `LayoutInput`, `MainLayout`, `PaneRects`, 크기 상수 | 배너 · 툴바 (40) · 트리 (260, 가운데 너비의 절반 이하) · pane (대기 띠 28 + 내용) · 상태 표시줄 (24) 배치 (DIP) | M16 |
| `rows` | `visible_rows`, `retained_rows`, `content_height`, `clamp_scroll`, `scroll_to_show`, `row_at`, `page_rows`, `move_selection`, `wheel_scroll`, `invalid_name_chars`, `NavKey` | 가시 행 · 스크롤 · 키보드 선택 · 이름 금지 문자 (행 높이 24 DIP) | M18 |
| `lru` | `LruCache`, `ICON_CACHE_CAPACITY` | 용량 고정 LRU (아이콘 512) | M18 |
| `watchdog` | `Watchdog`, `Verdict`, `WatchdogStats`, `UI_WARN_THRESHOLD`, `HEARTBEAT_INTERVAL` | 메시지 1건 처리 시간 판정 (모달 루프 대기 제외, 메뉴 구간 구분, 창 닫기 정리 제외) | M16 |
| `mailbox` | `Mailbox`, `Drained`, `UI_BUDGET_PER_WAKE` | 알림 1회 + 8ms 예산 처리 (알림당 최소 1건) | M16 |
| `nav` | `SelectionGate`, `TREE_SELECTION_WINDOW` | 트리 선택 = 사용자 선택 판정 (클릭 · 키 입력 뒤 2초) | M17 |
| `ids` | `CLASS_*`, `CLASS_NAMES`, `IDC_*` | 고정 창 클래스 이름 `Winder.<Component>` · 컨트롤 ID `IDC_<COMPONENT>_<ROLE>` | M16 ~ M18 |

## 2. winder-app 이 쓰는 공개 API

| API | 내용 |
| --- | --- |
| `StartupClock::new(main_start)` + `timing.record(stage, 시간)` | app 이 `LogInit` · `OsCheck` · `ComInit` 기록. `WindowCreate` · `BrowserCreate` · `TreeCreate` · `FirstFrame` · `total` · `since_process_create` 는 주 창이 기록 |
| `MainWindowConfig::new(task_handler, clock)` | 필드: `start` (기본 내 PC), `open_path` (명령줄 경로, 작업 스레드에서 해석), `task_handler`, `runner` (`TaskRunnerConfig`), `hotkey` (`Option<LaunchHotkey>`), `startup`, `observer` |
| `MainWindow::create(config) -> AppResult<MainWindow>` | 보이기 전까지 (창 · TaskRunner · 기본 보기 · 폴더 트리). 실패 `kind`: `Startup(단계)` (만든 것 정리 후 반환) 또는 `Panic` (BR-F-14 안내창까지 보인 뒤 반환) |
| `MainWindow::hwnd()` | `ShellTaskHandler::set_owner` 용 |
| `MainWindow::handle() -> UiHandle` | `send(Command)` · `close()`, `Send + Sync` (다른 스레드에서 우편함으로) |
| `MainWindow::run(self) -> RunOutcome` | 보이기 → 첫 프레임 → 메시지 루프 → 정리 · TaskRunner 종료. `exit_code` (정상 0, 패닉 4), `panic`, `startup: StartupReport`, `watchdog: WatchdogStats` |
| `StartupObserver` | `first_frame` · `ready` · `measured` (UI 스레드, 기본 구현 = 아무것도 안 함). M21 측정 모드용 |
| `StartupReport` | `timing`, `ready`, `full_frame`, `items_shown`, `content_frame` (모두 프로세스 생성 기준) |
| `RenderContext` · `IconCache` · `IconKey` · `IconBitmap` · `DrawOutcome`, 순수 모듈 | 이후 Unit (C-24 칼럼뷰 본구현) · 시험용. app 은 쓰지 않음 |

M20 사용 순서:

1. `log::init(LogConfig::for_app())` → `boundary::install_panic_hook()` → OS 빌드 확인 → UI 스레드에서 `ComApartment::ole()` (`run` 이 끝날 때까지 유지). 단계마다 `clock.timing.record`
2. `parse_launch_args` 분기 (상주 실행 · `--hotkey-off` 는 주 창을 만들지 않음)
3. `let handler = Arc::new(ShellTaskHandler::new())` (debug 는 `with_verifier`), `MainWindowConfig::new(handler.clone(), clock)`, `open_path` = 명령줄 경로, `hotkey = LaunchHotkey::for_current_exe().ok()`
4. `MainWindow::create(config)`: `Err` 의 `kind` 가 `Startup(stage)` 면 `startup_failure_message` 안내창 + 종료 코드 3, `Panic` 이면 안내창이 이미 보였으므로 종료 코드 4 로 끝내기만
5. `handler.set_owner(Some(window.hwnd()))`
6. `let outcome = window.run();` → `outcome.exit_code.code()` 로 종료
7. 시작 요약 1줄 · `ready` 1줄은 주 창이 `log::write_forced` 로 씀 (app 은 다시 쓰지 않음)

## 3. 업무 규칙 · AC · LC 대응

| ID | 구현 | 확인 |
| --- | --- | --- |
| BR-F-01 · 02 · NFR-01 | 만들기 순서 (창 → TaskRunner 작업 스레드 1개 → 기본 보기 → 폴더 트리), 첫 WM_PAINT + `DwmFlush` = 첫 프레임 → 시작 요약 1줄, 첫 `OnNavigationComplete` = `ready` 1줄 (둘 다 release 포함), 참고 지표 2개 (`GetQueueStatus(QS_PAINT)` = 그릴 창 없음), 상태 표시줄 | 실행 확인 (로그 · 상태 표시줄) |
| BR-F-05 | 필수 단계 실패 = `ErrorKind::Startup(단계)` 반환, 만든 것 정리 | 코드 (안내창 · 종료 코드 3 은 M20) |
| BR-F-06 · 82 | 명령줄 경로 · `OpenPathRequested` → core 가 작업 제출 → winder-shell `resolve_path` (작업 스레드) → 검증된 PIDL 만 `Navigate` 효과. UI 는 `Pidl::from_item_id` (모양 검사) 와 이미 해석된 PIDL 이름 조회만 | 실행 확인 (System32, 응답 없는 UNC), `tools/check.ps1` 소스 검사 |
| BR-F-07 · AC-21-1 | 단일 인스턴스 검사 없음 (창마다 프로세스) | 코드 |
| BR-F-08 · NFR-15 · AC-34-3 | Per-Monitor V2 문맥 확인 (아니면 Warn), `WM_DPICHANGED` = 권장 사각형 · 글꼴 · 배치 · `DpiChanged`, 칼럼뷰 글꼴 · 글자 배치 · 아이콘 키가 DPI 별 | 코드 (배율 다른 모니터 이동은 수동) |
| BR-F-14 · AC-31-3 (U1 부분) · NFR-08 | 모든 창 프로시저 = `guarded` (`catch_panic`), 메시지 1건 처리 = `catch_panic`, 첫 패닉 기록 + `WM_QUIT` (중첩 모달 루프 탈출), 패닉 뒤 창 프로시저는 끝까지 기본 처리만, 루프 밖에서 창 감춤 → 안내창 (`PANIC_EXIT_MESSAGE`, 별도 스레드) → 정리 → 종료 코드 4. 만드는 중 패닉도 같은 안내 | 실행 확인 (창 프로시저 · 메시지 루프 패닉 각 5회: 안내창 표시 · 유지, 종료 코드 4, Error 1줄) |
| BR-F-36 · LC-04 | 다른 스레드 · COM 콜백 → `Sender` (우편함 + `WM_APP_MAILBOX` 1회), UI 스레드만 `reduce`, 8ms 예산 · 남으면 다시 알림 | mailbox 시험 7개 |
| BR-F-49 | `WM_SETHOTKEY` → 0 반환 (`DefWindowProc` 에 넘기지 않음) | 코드 |
| BR-F-60 ~ 62 · AC-25-1 · AC-25-3 | 라이트 제목 표시줄 (`DWMWA_USE_IMMERSIVE_DARK_MODE` = FALSE), Mica (`DWMSBT_MAINWINDOW`, 고대비 = 없음), 강조색 표시는 Windows 설정을 따름, 시스템 색 · 설정 · 테마 · 강조색 변경 → 다시 판정 + `ThemeChanged` | 실행 확인 (라이트 UI, 강조색 제목 표시줄) |
| BR-F-63 · AC-25-2 | 그리는 색 = core `Palette` 만 (GDI · Direct2D · 단추 바탕 붓), debug 시험용 팔레트 전환 (TV-05) | `tools/check.ps1` 소스 검사 |
| 가속키 경로 (S3) · TV-03 | 기본 보기에 포커스가 있으면 `IInputObject::TranslateAcceleratorIO` 로 전달 (F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z) | 코드 (실제 키 입력은 TV-03) |
| BR-F-70 · 71 · LC-09 | 칼럼뷰 시험 패널: 1개 열, 보이는 행만 그림, DirectWrite 글자 배치는 보이는 행 ±1화면만 유지 | rows 시험 12개, 실행 확인 (System32 4689개, 끝까지 스크롤) |
| BR-F-72 · LC-10 | 보이는 행 중 아이콘 모르는 항목만 `IconsNeeded` (모두 요청 중이면 생략), 비트맵 LRU 512, 그리기 1회당 새 비트맵 8ms 예산 | lru 시험 8개, 실행 확인 |
| BR-F-73 | F2 = Edit 덧씌우기 (전체 선택, 금지 문자 안내, Enter 확정 = Info 로그만, Esc · 포커스 잃음 = 취소, IME 는 표준 Edit 처리) | 실행 확인 (Enter 확정, ':' 안내). 한글 조합은 수동 |
| BR-F-74 | `EndDraw` = `D2DERR_RECREATE_TARGET` → 렌더 대상 · 아이콘 캐시 버리고 다시 그림 (장치 세대 증가) | 코드 (장치 손실 재현은 수동) |
| BR-F-80 · TV-03 | `OnItemClick` · `OnKeyboardInput` 시각 → `SelectionGate` (2초), 그 밖 선택 (시작 직후 자동 선택 등) 무시, 같은 폴더는 `reduce` 가 생략 | nav 시험 5개, 실행 확인 (자동 선택 무시 로그, 트리 키 입력 → 보기 이동) |
| BR-F-81 | `LocationChanged` 뒤 트리 `SetItemState(NSTCIS_SELECTED)` (선택 이벤트가 생기지 않아 되돌이 이동 없음) | 실행 확인 (System32 까지 동기화) |
| BR-F-83 · NFR-06 · TV-07 | `OnNavigationPending` → pane 기한 타이머 300ms → 대기 띠 ("폴더를 여는 중입니다... 다른 폴더를 고르면 취소됩니다"), 완료 · 실패 때 해제. 경로 해석 느림 = core `resolving.slow` 띠. 취소 = 다른 위치로 이동 | 실행 확인 (응답 없는 UNC: 해석 대기 띠, UI 최대 7 ~ 13ms) |
| NFR-03 · LC-06 | 메시지 1건 처리 시간 (처리 중에만 15ms 심장 박동 타이머: 모달 루프 대기 제외), 50ms 초과 Warn (메시지 · 창 클래스 · 시간), 셸 메뉴 구간은 Debug 로 따로 기록 · 판정 제외, 창 닫기 정리 제외, 누적 값 = `RunOutcome::watchdog` · 상태 표시줄 | watchdog 시험 10개, 실행 확인 |
| NFR-03 (메뉴 예외) · AC-08-1 | 기본 보기 · 트리 = 셸 컨트롤 자체 클래식 전체 메뉴 (S3), 칼럼뷰 시험 패널 = winder-shell `show_for_items` · `show_for_background`, 만들기 전 대기 커서 | 코드 (화면 확인은 TV-03) |
| AC-31-1 | 셸 호출 = `guard` · `guard_callback` (오류 = 그 기능만 실패, COM 콜백 패닉 = `E_FAIL`) | winder-shell 시험 (UI 는 사용) |
| LC-08 | 첫 프레임 뒤 지연: 작업 스레드 2 ~ 4, 실행 단축키 상태 확인, 트리 즐겨찾기 루트, 상태 표시줄 타이머. 칼럼뷰 패널 · Direct2D 장치는 처음 열 때 | 실행 확인 |
| 접근성 (nfr-requirements 5절) | Tab 순환 (툴바 단추 → 트리 → 내용 → 배너 닫기), 우리 단추 Enter = 누름, 칼럼뷰 방향키 · Home · End · PageUp · PageDown · F2 · Esc, 고대비 = 시스템 색 + Mica 끔. 기본 보기 · 트리 = Windows 컨트롤 기본 접근성 | 실행 확인 (게시한 키 입력), 고대비는 수동 |

## 4. 시험

| 파일 | 수 | 내용 | 결과 (2026-12-08, 이 PC) |
| --- | --- | --- | --- |
| `tests/layout.rs` | 9 | 1개 pane 100%, pane 없음 입력, 배너 줄 수, 대기 띠, DPI 배율, 트리 절반 제한, 아주 작은 창, pane 격자 겹침 없음, 반올림 · DPI 0 | 통과 |
| `tests/rows.rs` | 12 | 부분 행 포함, 경계값 (0 · 높이 0 · 매우 큰 수), 1만 행 끝까지, ±1화면 유지, 스크롤 제한, 필요할 때만 스크롤, 픽셀 → 행, 페이지 ≥ 1, 키보드 선택, 휠, 금지 문자 1번씩, 행 높이 | 통과 |
| `tests/lru.rs` | 8 | 용량 512, 가장 오래된 항목 제거, `get` 갱신, `peek` 비갱신, 같은 키 교체, 제거 · 비우기, 용량 ≥ 1, 참조 모델과 비교 | 통과 |
| `tests/watchdog.rs` | 10 | 기준 50ms, 느린 메시지 보고, 모달 대기 제외, 모달 안 긴 간격, 마지막 박동 뒤 꼬리, 메뉴 구간 구분, 처리 밖 신호 무시, 중첩 처리 = 바깥 기준, 버린 처리, 기준 변경 | 통과 |
| `tests/mailbox.rs` | 7 | 예산 8ms, 첫 넣기만 알림, 예산에서 멈춤, 알림당 최소 1건, 처리 중 들어온 항목, 빈 처리, 동시 생산자 유실 없음 | 통과 |
| `tests/nav.rs` | 5 | 2초, 입력 없는 선택 무시, 2초 안 선택 수락, 최근 입력 기준, 기한 변경 | 통과 |
| `tests/ids.rs` | 3 | 클래스 이름 규칙, 컨트롤 ID 고정, ID 범위 겹침 없음 | 통과 |

- 합계 54개 통과. 창 · COM · Direct2D 부분은 자동 시험 대신 아래 실행 확인
- 실행 확인 = 저장소 밖 일회용 하네스 (공개 API 만 사용, 예제 · 바이너리는 저장소에 두지 않음)

| 실행 확인 | 결과 |
| --- | --- |
| 기본 (내 PC 시작 → 닫기) | 종료 코드 0, Warn 0, UI 최대 7ms. 라이트 UI, 강조색 제목 표시줄, 트리 홈 + 내 PC 펼침 |
| 칼럼뷰 (System32 → 칼럼뷰 시험 → 되돌림) | 종료 코드 0, 4689개 가상화 표시 · 아이콘 · 폴더 화살표, Warn 1 (첫 그리기 Direct2D 장치 생성, debug 61 ~ 88ms · release 68 ~ 77ms, 1회) |
| 스크롤 (PageDown 40 · End · Home · 휠 60 · Down 50) | 첫 그리기 외 Warn 0 |
| F2 이름 입력 | Edit 덧씌우기, ':' 입력 시 금지 문자 안내, Enter = Info 로그 |
| 트리 ↔ 보기 | 시작 직후 자동 선택 무시, 트리 키 입력 (아래) → 보기 "로컬 디스크 (C:)" 이동, 보기 이동 → 트리 동기화 |
| 느린 경로 (`\\192.0.2.7\share`) | 해석 대기 띠 표시, UI 최대 7 ~ 13ms |
| 배너 | 안내 2줄 → 닫기 → 1줄 |
| 패닉 (창 프로시저 · 메시지 루프, 각 5회) | 안내창 표시 · 닫을 때까지 유지, 종료 코드 4, Error 로그 1줄 |
| 시작 시간 (release, 하네스) | main → 첫 프레임 149 ~ 200ms, 프로세스 생성 → 첫 프레임 453 ~ 569ms (main 전 약 300ms), `ready` 403 ~ 480ms, 창 전체 첫 그리기 461 ~ 577ms, 항목 그리기 끝 480 ~ 593ms |

## 5. 설계 판단 (문서가 열어 둔 부분)

| 주제 | 판단 | 이유 |
| --- | --- | --- |
| Mica 범위 | 제목 표시줄 · 창 테두리만 Mica, 클라이언트 영역은 팔레트 배경으로 불투명 | 불투명 셸 컨트롤과 섞임 없이 일관 (AC-25-1 · 3 "불투명 자식 영역 뒤는 Mica 안 보임") |
| 처리 시간 측정 | 루프의 1건 처리 = 시작 · 끝, 처리 중에만 15ms 심장 박동 타이머. 모달 루프 (메뉴 · 크기 조절 · 대화상자) 안에서는 박동 사이 간격 최대값만 바쁨 | 모달 루프의 사용자 대기를 50ms 초과로 오판하지 않게 (LC-06) |
| 메뉴 예외 구분 | 처리 전에 메뉴 계기 (기본 보기 · 트리 안 우클릭, 메뉴 키, Shift+F10, 칼럼뷰 패널 메뉴) 를 보고 그 처리 전체를 메뉴 구간으로 기록 (판정 제외) + 대기 커서 | NFR-03 예외 (S6: 메뉴 생성 최대 0.46s) |
| 우편함 하나 | 작업 결과 · COM 이벤트 · 보조 스레드 결과 모두 `UiEvent` 우편함 1개, 처리 중 화면 반영은 끝에 1번 | LC-04 8ms 예산과 알림 메시지를 한 곳에서 |
| COM 이벤트 처리 | `IExplorerBrowserEvents` · `INameSpaceTreeControlEvents` 콜백은 PIDL 복사본만 보내고 바로 반환, 상태 변경 · 이동은 UI 스레드 다음 처리에서 | 콜백 안 재진입 (이동 중 이동) 방지, `#[implement]` 의 `Send + Sync` 요구 |
| `ready` 정의 | 첫 `OnNavigationComplete` 콜백 시각 (프로세스 생성 기준). 첫 이동은 기본 보기 만들기 안에서 동기로 끝나므로 이벤트 연결을 첫 `BrowseToIDList` 전에 | 빈 창 통과 방지 (NFR-01 측정 정의) |
| `FirstFrame` 단계 | 트리 만들기 끝 → 첫 WM_PAINT + `DwmFlush` 완료, `total` = main → 같은 시점 | BR-F-02 단계 합 = 전체 |
| 첫 Direct2D 장치 비용 | 칼럼뷰 패널 첫 그리기의 장치 생성 1회 (55 ~ 60ms, 다시 만들 때 1ms 미만) 를 미리 하지 않음 → Warn 1줄 남음 | 시험 패널을 열지 않는 실행의 시작 비용 0 (LC-08). U4 칼럼뷰 본구현에서 첫 프레임 뒤 미리 만들기 재검토 (verification-report 7절) |
| 즐겨찾기 루트 | 트리 첫 루트 "홈" (`shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}`) 은 첫 프레임 뒤 보조 STA 스레드에서 `shell_tasks::resolve_path` 로 해석, 접힌 채 맨 앞에 넣음. 실패 = Debug 로그 | 경로 해석은 UI 스레드 밖 (BR-F-82), 맞는 `TaskKey` 가 없어 core 변경 없이 보조 스레드 |
| 실행 단축키 · 검증 보고서 | 상태 확인 · 켜기 · 끄기 · 닫은 안내 저장, 검증 보고서 쓰기는 보조 스레드 (결과는 우편함) | 상주 프로세스 시작 · 종료 대기 (최대 5초) 가 UI 를 막지 않게 (NFR-03). LC-11 의 "UI 스레드 짧은 호출" 보다 보수적 |
| 트리 동기화 실패 | `SetItemState` 실패 (트리에 없는 위치 등) 는 Debug 로그만 | 보기 이동은 이미 끝남, 트리는 보조 표시 |
| 기본 보기 감추기 | 칼럼뷰 시험 패널을 보일 때 기본 보기는 `SetRect(빈 사각형)` | `IExplorerBrowser` 에 감추기 API 없음, 파괴 · 재생성 비용 회피 |
| 렌더 좌표 | HWND 렌더 대상 DPI = 96 고정 (1 DIP = 1 픽셀), 크기 · 글꼴은 `scale(dip, dpi)` 로 픽셀 계산 | 행 위치 · 적중 판정이 정수 픽셀로 일치, 흐림 없음 |
| 아이콘 | 키 = (이미지 목록 인덱스, 픽셀 크기, DPI), 목록 = SHIL_SMALL · LARGE · EXTRALARGE 중 필요한 크기 이상인 가장 작은 것, 그리기 1회당 새 비트맵 8ms 예산 (넘으면 다음 그리기) | 점프 스크롤 때 한 번에 수십 개 변환 (실측 60ms) 방지 |
| 칼럼뷰 시험 패널 동작 | 전체 너비 1개 열, Enter · 두 번 클릭 = 폴더면 `NavigateRequested`, F2 확정 = 이름을 바꾸지 않고 Info 로그, 포커스 잃음 = 취소 | U1 = 렌더 · 입력 검증용 (BR-F-73) |
| 크롬 (툴바 · 배너 · 상태) | 직접 그리는 GDI 창 (팔레트 색) + 표준 단추 (`WM_CTLCOLORBTN` 붓 = 팔레트) | 팔레트 밖 색 사용 방지 (AC-25-2) |
| 키보드 | Tab 순환은 메시지 루프에서 직접, 우리 단추 Enter = `BM_CLICK`, 기본 보기 가속키는 원시 vtable `HasFocusIO` · `TranslateAcceleratorIO` (`S_OK` 만 처리됨) | 셸 컨트롤이 섞여 `IsDialogMessage` 를 쓰지 않음, S3 실측 경로, 래퍼는 `S_FALSE` 를 성공으로 접음 |
| 검증 메뉴 (debug) | 툴바 "검증" → TV 항목 실행 (`RunVerification`) + 시험용 팔레트 전환 | TV-05 팔레트 교체, release 에는 단추 없음 |
| 패닉 흐름 | 패닉 표시는 패닉을 꺼낸 뒤에도 유지 (안내창 · 정리 중에도 창 프로시저 기본 처리만), 안내창은 별도 스레드에서 띄우고 UI 스레드는 보낸 (Send) 메시지만 처리하며 기다림 | UI 스레드에서 띄우면 남은 `WM_QUIT` (셸 보조 창이 다시 넣기도 함) 때문에 안내창이 바로 닫힘 (실측, 미리 꺼내도 절반쯤 실패) |
| DPI 인식 | 프로세스 DPI 인식 설정은 매니페스트 (M20) 몫, 주 창은 스레드 문맥이 Per-Monitor V2 가 아니면 Warn 1줄 | 확인만, 설정 변경 안 함 |
| 칼럼뷰 패널 만들기 실패 | Error 로그 + 우편함으로 `ToggleColumnTestPanel` 을 다시 보내 기본 보기로 되돌림 | 화면 반영 중 재진입 회피 |

## 6. 의존성 · 빌드

| 항목 | 내용 |
| --- | --- |
| 추가 의존성 | `windows-core = "=0.101.0"` (사전 승인, `#[implement]` 용). 그 밖 추가 없음 |
| 추가 `windows` 기능 | `Foundation_Numerics` (`Vector2`, DrawTextLayout 원점. `windows-numerics` 는 이미 빌드되고 다시 내보내기만 엶) |
| core · shell 변경 | 없음 |
| 예제 · 바이너리 | 없음 |

## 7. 남은 항목 · 한계

- 자동 확인하지 못한 항목 (수동 · TV 대상)
  - 트리 실제 마우스 클릭, 기본 보기 · 트리 실제 우클릭 메뉴 화면 · 실행 (TV-03)
  - 기본 보기 가속키 실제 키 입력 (TV-03)
  - 한글 IME 조합 이름 입력 (TV-05)
  - 장치 손실 재현 (BR-F-74), 배율 다른 모니터 이동 (AC-34-3), 고대비 전환
  - 기본 보기 이동 대기 띠 · 이동 중 재이동 취소 (BR-F-83 이동 부분, TV-07). 경로 해석 대기 띠는 확인
- 시작 시간: 하네스 release 에서 프로세스 생성 → 첫 프레임 453 ~ 569ms (NFR-01 기준 300ms 초과). 이 중 main 전 약 300ms 는 하네스 · 환경 몫으로 보이며, main 이후는 149 ~ 200ms. 판정은 M21 측정기 · TV-04 (실제 exe, 10회 중앙값) 에서
- 칼럼뷰 시험 패널 첫 그리기 Warn 1줄 (Direct2D 장치 생성 1회, 5절)
- 칼럼뷰 UI Automation 없음 (요구사항 8절 범위 제외), 이름 바꾸기 실행 없음 (U1 범위)
- `MainWindow` · `ExplorerHost` · `NavTree` · `ColumnPanel` 은 UI 스레드 전용 (`Send` 아님), 다른 스레드는 `UiHandle` 만
