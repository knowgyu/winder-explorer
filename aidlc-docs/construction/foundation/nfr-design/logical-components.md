# 논리 컴포넌트 - U1 foundation

- 인프라 (서버 · 큐 서비스 · 캐시 서버) 없음. 논리 컴포넌트 = 프로세스 안의 구성 요소
- C-xx = application-design 컴포넌트, LC-xx = NFR 설계용 논리 컴포넌트 (C-xx 내부 구성)

## 1. 목록

| LC | 이름 | 소속 (C-xx · crate) | 책임 | 스레드 |
| --- | --- | --- | --- | --- |
| LC-01 | TaskQueue | C-16 TaskRunner · `winder-shell` (판정 로직 = `winder-core`) | 보기 작업 High · Low 2단 큐, Low 512 한도 · 오래된 것 폐기, 같은 `TaskKey` 대기 작업 대체 (파일 조작은 LC-14) | 공유 (`Mutex` + `Condvar`) |
| LC-02 | WorkerPool | C-16 · `winder-shell` | min(4, 코어 수) 작업 스레드, 각 스레드 COM STA 초기화 + 대기 시 `MsgWaitForMultipleObjectsEx` 로 메시지 처리, 작업 단위 `catch_unwind`, 열거 적응형 묶음 + 아이콘 인덱스 동시 조회, 경로 해석 · 도달성 확인 (UI 스레드 해석 금지, BR-F-82) | 작업 스레드 |
| LC-03 | WorkerSupervisor | C-16 · `winder-shell` | 스레드 종료 감지 → 재생성, 10초 이상 돌아오지 않는 스레드는 막힘 표시 후 보충 (최대 4개 추가) + Warn 로그 | UI 스레드 (알림 처리 시) |
| LC-04 | ResultMailbox | C-16 · `winder-ui` | 결과 공유 큐 (`Mutex<VecDeque>`), 알림 대기 플래그 (`AtomicBool`), `PostMessage(WM_APP_TASK)` 1회, UI 측 8ms 예산 처리, 세대 번호 폐기는 `reduce` (`winder-core`) | 작업 → UI |
| LC-05 | ErrorBoundary | C-12 · `winder-shell` (모델 = `winder-core`) | `guard` / `guard_callback`, 패닉 → `AppError`, COM 콜백 `E_FAIL`, 창 프로시저 패닉 = 잡고 종료 코드 4 (대화상자는 unwind 후), 패닉 훅 = 로그만 | 전체 |
| LC-06 | UiWatchdog | C-21 MainWindow · `winder-ui` | 메시지마다 QPC 측정, 50ms 초과 Warn, 최대값 보관 | UI 스레드 |
| LC-07 | Logger | C-20 · `winder-shell` (형식 · 순환 계획 = `winder-core`) | 한 줄 형식, 줄마다 `FILE_APPEND_DATA` 로 열고 단일 `WriteFile` 후 닫기, 순환 시 이름 있는 뮤텍스 `Local\Winder.LogRotate` + 크기 재확인, 실패 시 `OutputDebugStringW` + 30초 쉼 | 전체 (프로세스 내 `Mutex`) |
| LC-08 | StartupSequencer | C-33 AppHost · `winder-app` | 시작 순서 (로그 → 패닉 훅 → OS 확인 → COM → 창 → 첫 프레임 → 지연 단계), 단계별 시각 · 요약 1줄, 종료 코드. 명령줄 분기: `--hotkey-off` · 상주 실행 모드는 주 창 없이 LC-11 실행 | UI 스레드 |
| LC-09 | RenderContext | C-34 · `winder-ui` | Direct2D · DirectWrite 팩터리 (지연 생성), `ID2D1HwndRenderTarget`, 장치 손실 재생성, DPI, `Palette` 색 (단일 출처) · 고대비 시스템 색, 텍스트 배치 보관 (보이는 행 ± 1화면) | UI 스레드 |
| LC-10 | IconCache | C-11 · `winder-shell` (조회) + `winder-ui` (비트맵 LRU) | 작업 스레드 인덱스 조회, UI 스레드 Direct2D 비트맵 LRU 512 | 작업 · UI |
| LC-11 | LaunchHotkey | C-18 LaunchHotkey · `winder-shell` (`RegistryPort` 실제 구현, 상주 실행 모드) + `winder-core` (enable · disable · 상태 판정 · 조합 검증 로직) | Run 값 (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 1개, 따옴표 exe 경로 + 상주 실행 모드 인자) 쓰기 후 재확인 · 직전 상태 원복, 최초 1회 백업 (Winder 값은 `Absent` 로), 다른 프로그램 값 보호, 상태 판정, `--hotkey-off` (BR-F-40 ~ 46). 조합 검증 (BR-F-47). 상주 실행 모드 = 사용자 세션당 1개 (이름 있는 뮤텍스), 메시지 전용 창, `RegisterHotKey(MOD_NOREPEAT)` → `WM_HOTKEY` 마다 `CreateProcess` (현재 exe) + `AllowSetForegroundWindow`, 설정 변경 알림 시 조합 다시 등록, 키보드 훅 없음 (BR-F-48) | 앱 = UI 스레드 (짧은 레지스트리 호출, 상주 프로세스 시작 · 종료 요청), 상주 프로세스 = 메시지 루프 스레드 1개 |
| LC-12 | Metrics | C-33 · `winder-app` | 시작 시간 (+ 참고 지표 2개: 창 전체 첫 그리기, 항목 그리기 끝) · UI 최대 처리 시간 · 메모리 (`GetProcessMemoryInfo`) 수집 → 검증 보고서 | UI 스레드 |
| LC-14 | FileOpQueue | C-13 · `winder-shell` | 파일 조작 전용 직렬 큐 + 전용 STA 스레드 1개, 제출 순서대로 실행, 대체 · 폐기 없음 (BR-F-38) | 파일 조작 스레드 |
| LC-13 | RecycleOps | C-13 · `winder-shell` | `IFileOperation` 휴지통 삭제 (`FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD` = 셸 실행 취소 기록 합류, FR-03), 작업 시작 직전 시각과 `PostDeleteItem` 이 주는 휴지통 안 물리 파일 (`$R...`) 경로 기록, 복원 = 휴지통 폴더 (`FOLDERID_RecycleBinFolder`) 열거 → 같은 `$R` 경로 항목에 `undelete` 실행 (`MoveItem` 되돌리기 금지) (BR-F-50 ~ 53) | 파일 조작 스레드 (LC-14) |

## 2. 상호작용 흐름

```text
[작업 제출]
reduce -> Effect::SubmitTask -> LC-01 TaskQueue.push (같은 key 대기 작업 제거)
LC-02 Worker.pop -> guard(run) -> 묶음마다 CancelToken 확인 -> LC-04 Mailbox.push
LC-04: 알림 대기 중 아니면 PostMessage(WM_APP_TASK)
UI: WM_APP_TASK -> 8ms 예산 안에서 Command::TaskFinished -> reduce (세대 확인)
     -> 남으면 PostMessage 재요청 -> LC-03 스레드 상태 점검

[로그]
임의 스레드 -> LC-07 format_line (core) -> 크기 초과? -> Local\Winder.LogRotate 획득
  -> 크기 재확인 -> rotation_plan (core) 적용 -> 해제 -> WriteFile(append)
  실패 -> OutputDebugStringW, 연속 3회면 30초 쉼

[시작]
LC-08: Logger -> panic hook -> OS check -> COM STA
  -> MainWindow + ExplorerBrowserHost + NavTree + Worker#1 -> first frame
  -> (지연) Worker#2..4, Hotkey status, (칼럼뷰 첫 전환 시) LC-09 factories

[실행 단축키] (BR-F-40 ~ 49)
설정 화면 (U6) -> S-08 HotkeyService -> LC-11 enable(combo)
  -> 조합 검증 (BR-F-47) -> 상주 프로세스 시작 + RegisterHotKey(MOD_NOREPEAT)
       실패 (ERROR_HOTKEY_ALREADY_REGISTERED) -> HotkeyTaken, Run 값 쓰지 않음
  -> Run 값 before 읽기 -> 백업 없으면 최초 백업 -> 쓰기 -> 다시 읽어 확인
       실패 -> before 로 롤백, 이번 호출이 만든 백업이면 삭제
상주 프로세스 (세션당 1개 = 이름 있는 뮤텍스, 메시지 전용 창, 키보드 훅 없음)
  WM_HOTKEY -> CreateProcess(현재 exe) + AllowSetForegroundWindow -> 새 Winder 창
  설정 변경 알림 -> 조합 다시 등록
LC-11 disable -> 상주 프로세스 종료 (단축키 해제)
  -> Run 값이 Winder 를 가리키지 않음 -> 값은 그대로, 백업만 삭제 + 안내
  -> 가리킴 -> 백업 상태로 복원 (Absent 면 값 삭제) 후 백업 삭제, 백업 없으면 값 삭제

[경로 해석, 이동] (BR-F-82, BR-F-83)
주소창 입력 / 세션 복원 경로 / 명령줄 경로
  -> SubmitTask: 작업 스레드에서 해석 + 도달성 확인 (UI 스레드 해석 금지)
  -> 300ms 안에 결과 없으면 TaskSlow -> 대기 표시, 취소 가능 (BR-F-35)
  -> 성공한 항목 (PIDL) 만 UI 로 -> 기본 보기 이동 (비동기)
OnNavigationPending -> pane 대기 구간 시작 -> 완료 / 실패 이벤트에서 끝
  (300ms 넘으면 대기 표시, 취소 = 다른 폴더로 이동)
```

## 3. 공유 자원 · 동기화

| 자원 | 보호 방식 | 잠금 보유 시간 |
| --- | --- | --- |
| TaskQueue | `Mutex` + `Condvar` | push · pop 만 (작업 실행 중 미보유) |
| ResultMailbox | `Mutex<VecDeque>` + `AtomicBool` 알림 플래그 | push · 묶음 꺼내기만 |
| CancelToken | `Arc<AtomicBool>` | 잠금 없음 |
| 로그 파일 (프로세스 간) | 이름 있는 뮤텍스 (순환 시만), 줄 쓰기는 append 원자성 | 순환 중만 (최대 수 ms, 대기 한도 1초 후 순환 생략 · 계속 쓰기) |
| 로그 파일 (프로세스 내) | `Mutex` (줄마다 열고 닫음, 핸들 보관 안 함) | 한 줄 쓰기 |
| 상주 프로세스 (프로세스 간) | 이름 있는 뮤텍스 (사용자 세션당 1개, BR-F-48) | 상주 프로세스 수명 동안 |
| IconCache 비트맵 | UI 스레드 전용 (잠금 없음) | - |
| COM 객체 | 생성한 STA 스레드 안에서만 사용, 스레드 간 이동 없음 (결과는 PIDL · 문자열 · 아이콘 인덱스 등 값으로 전달) | - |

## 4. 설정값 (상수, U6 에서 설정 파일 노출 여부 결정)

| 상수 | 값 | 근거 |
| --- | --- | --- |
| `WORKER_COUNT` | min(4, 논리 코어 수) | Application Design |
| `LOW_QUEUE_LIMIT` | 512 | Q5-A |
| `FIRST_BATCH` / `NEXT_BATCH` | 100개 · 50ms / 1,000개 · 100ms | Q6-A |
| `SLOW_THRESHOLD` | 300ms | NFR-06, BR-F-35 · 82 · 83 |
| `UI_BUDGET_PER_WAKE` | 8ms | Q12-A |
| `UI_WARN_THRESHOLD` | 50ms | NFR-03, Q10-A |
| `ICON_CACHE_CAPACITY` | 512 | Q9-A |
| `LOG_MAX_BYTES` / `LOG_MAX_FILES` | 10MB / 5 | NFR-10 |
| `LOG_FAIL_PAUSE` | 연속 3회 실패 → 30초 | Q4-A |
| `LOG_ROTATE_LOCK_TIMEOUT` | 1초 | AI 판단: 다른 프로세스 정지 시 무한 대기 방지 |
| `WORKER_STUCK_AFTER` / `WORKER_EXTRA_MAX` | 10초 / 4개 | BR-F-39 (리뷰 H3, AI 판단 값, TV-07 결과로 조정) |
| `HOTKEY_DEFAULT` | Ctrl+Alt+E | FR-13, BR-F-47 (설정 화면에서 변경) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | LC-14 FileOpQueue 신설, LC-01 · 02 · 03 · 05 · 07 · 08 · 09 · 11 · 13 책임 보정, 상수 추가 | 외부 리뷰 H3 · H6 · H7 · M1 · M2 · M3 · M8 · M10 |
| 2026-12-07T16:03:26Z | LC-11 WinERegistry → LaunchHotkey (Run 값 백업 · 원복, 상주 실행 모드, 조합 검증, `--hotkey-off`), LC-02 경로 해석 (BR-F-82), LC-08 명령줄 분기, LC-12 참고 지표 2개, LC-13 휴지통 플래그 · 복원 방식 확정, 흐름 [실행 단축키] · [경로 해석, 이동] 추가, 공유 자원 (상주 프로세스 뮤텍스), 상수 `HOTKEY_DEFAULT` 추가 · `SLOW_THRESHOLD` 근거 BR 보정 | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
