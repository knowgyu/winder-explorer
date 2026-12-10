# 도메인 엔티티 - U1 foundation

- 표기: Rust 풍 의사 정의. 필드 이름 · 타입은 Code Generation 에서 확정
- 위치 열 = 정의할 crate (application-design 의 4 crate)

## 1. 명령 · 효과 골격 (C-01 WindowStore)

| 엔티티 | 위치 | 정의 | 비고 |
| --- | --- | --- | --- |
| `Command` | core | 열거형. U1 범위: `Started(StartupTiming)`, `LocationChanged(PaneId, Location)`, `TaskSlow(TaskKey, Generation)`, `TaskFinished(TaskKey, Generation, TaskOutcome)`, `IconsNeeded(PaneId, Vec<ItemId>)`, `ThemeChanged(ThemeInfo)`, `DpiChanged(u32)`, `HotkeyNotice(Option<NoticeKind>)`, `HotkeyToggle(Option<HotkeyCombo>)` (Some = 켜기 · 조합 변경, None = 끄기), `HotkeyToggled(Result<HotkeyStatus, AppError>)`, `NavigationPending(PaneId)`, `NavigationFailed(PaneId, AppError)` (BR-F-83), `NoticeDismissed(NoticeId)`, `ToggleColumnTestPanel`, `RecycleRequested(Vec<ItemId>)`, `UndoRecycle`, `CloseRequested`. debug 전용: `RunVerification(TvId)` (`#[cfg(debug_assertions)]`) | 이후 unit 이 변형을 추가 |
| `Effect` | core | 열거형. U1 범위: `SubmitTask(TaskSpec)`, `CancelTask(TaskKey)`, `ApplyTheme(ThemeInfo)`, `ShowNotice(NoticeKind)`, `ShowFatalDialog(AppError)`, `Exit(ExitCode)`, `WriteVerificationReport(Vec<VerificationResult>)` | 서비스가 실행 |
| `WindowState` | core | U1 범위: `theme: ThemeInfo`, `dpi: u32`, `panes: Vec<PaneStub>` (U1 = 1개) + `active: PaneId`, `notices: Vec<(NoticeId, NoticeKind)>`, `tasks: TaskTable`, `last_recycled: Option<RecycledRecord>`. 처음부터 여러 pane 구조 (U5 재작업 방지, 리뷰 M9) | U2 에서 PaneModel 로 확장 |

## 2. 오류 · 시작 (C-12, C-33)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `AppError` | core | `{ kind: ErrorKind, context: String, location: &'static Location }` |
| `ErrorKind` | core | `Io`, `Shell(i32 /* HRESULT */)`, `Panic`, `NotFound`, `Cancelled`, `Unsupported`, `Startup(StartupStage)` |
| `StartupStage` | core | `LogInit`, `OsCheck`, `ComInit`, `SettingsLoad` (U6), `OrphanCheck` (U6), `WindowCreate`, `BrowserCreate`, `TreeCreate`, `FirstFrame` |
| `StartupTiming` | core | `Vec<(StartupStage, Duration)>` + 전체 시간. 시작 요약 로그 1줄과 TV-04 측정에 사용 |
| `ExitCode` | core | `0` 정상, `2` 지원하지 않는 OS, `3` 필수 기능 시작 실패, `4` 경계 밖 패닉 |
| `OsInfo` | shell | `{ build: u32 }` |

## 3. 작업 (C-16 TaskRunner)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `TaskKey` | core | 작업이 속한 대상. 보기 작업 (같은 key 새 제출 시 대체): `Pane(PaneId)`, `Column(PaneId, usize)`, `Icons(PaneId)`, `Verify(TvId)`. 파일 조작 (대체 · 폐기 없음, 직렬 실행): `Op(u64)` 제출마다 고유 번호 (리뷰 H7) |
| `Generation` | core | `u64`. 같은 `TaskKey` 에 새 작업을 제출할 때마다 +1 |
| `TaskSpec` | core | `{ key: TaskKey, kind: TaskKind, priority: Priority }` |
| `TaskKind` | core | U1 범위: `Enumerate(Location)`, `ResolvePath(String)` (경로 해석 · 도달성 확인, BR-F-82, key = `Pane`), `Icons(Vec<ItemId>)`, `RecycleDelete(Vec<ItemId>)`, `RecycleRestore(RecycledRecord)`, `Verification(TvId)` |
| `ItemId` | core | 셸 항목의 불투명 식별자 = 절대 PIDL 바이트 (`Vec<u8>`). 가상 항목 (내 PC 하위 · zip · 검색) 도 왕복 안정, 재파싱 없음 (리뷰 M6). 표시 이름 · 폴더 여부 · 아이콘 인덱스는 열거 결과 `Item` 에 함께 담음 |
| `Item` | core | `{ id: ItemId, name: String, is_folder: bool, icon: Option<i32> }`. 아이콘 인덱스는 열거 중 조회 가능하면 채움 |
| `Priority` | core | `High` (열거 · 파일 조작 · 검색 · 검증), `Low` (썸네일 · 미리보기 준비) |
| `TaskOutcome` | core | `Items(Vec<Item>, bool /* 마지막 묶음 */)`, `Resolved(ItemId)` (경로 해석 성공 항목, BR-F-82), `Done`, `Failed(AppError)`, `Cancelled` |
| `TaskTable` | core | `TaskKey → { current: Generation, first_result_seen: bool }` |
| `CancelToken` | shell | 공유 원자 플래그. 작업이 묶음 경계마다 확인 |

## 4. 로그 (C-20 Logger)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `LogLevel` | core | `Error`, `Warn`, `Info`, `Debug` |
| `LogRecord` | core | `{ time_utc, level, pid, tid, location: "file:line", message }` |
| `RotationLimits` | core | `{ max_bytes: 10 * 1024 * 1024, max_files: 5 }` (현재 파일 포함 전체 5개) |
| `RotationPlan` | core | 순수 계산 결과. `NoRotate` 또는 `Rotate { renames: Vec<(from, to)>, delete: Option<file> }` |

## 5. 실행 단축키 (C-18 LaunchHotkey)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `HotkeyCombo` | core | `{ ctrl: bool, alt: bool, shift: bool, key: HotkeyKey }`. `HotkeyKey` = 문자 · 숫자 · F1 ~ F24. 검증 = BR-F-47 (Ctrl · Alt · Shift 중 2개 이상, Win 키 없음), 기본 = Ctrl+Alt+E. 저장 · 설정 화면은 U6 (C-06 · C-31) |
| `RunValueState` | core | 자동 시작 대상 값 (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder`) 상태 모델. `Absent` 또는 `Present { value_type: RegType, data: Vec<u8> }` (값 형식 · 바이트를 그대로 보존해 정확히 원복) |
| `HotkeyBackup` | core | 켜기 직전 `RunValueState` 사본 + 백업 시각. 저장 위치 = `HKCU\Software\Winder\HotkeyBackup` (설계 Q2-A) |
| `HotkeyStatus` | core | `Off`, `Ok`, `PathMismatch { registered: PathBuf, current: PathBuf }`, `ChangedByOther { value: String }`, `HotkeyTaken { combo: HotkeyCombo }`, `AgentNotRunning` (판정 = BR-F-43) |
| `NoticeDismissal` | core | 닫은 경로 불일치 안내 `(registered, current)` 쌍. 저장 위치 = `HKCU\Software\Winder` |
| `RegistryPort` | core (trait) | 레지스트리 읽기 · 쓰기 · 삭제 추상화. 실제 구현 = shell (HKCU), 테스트 구현 = 메모리 맵 (PBT 왕복 검증용) |
| `AgentPort` | core (trait) | 상주 프로세스 시작 · 조합 다시 등록 · 종료 · 실행 여부 · 조합 등록 결과 조회 추상화 (BR-F-48). 실제 구현 = shell (이름 있는 뮤텍스, 메시지 전용 창, `RegisterHotKey`), 테스트 구현 = 메모리 (등록 실패 주입, PBT 용) |

## 6. 휴지통 (C-13 FileOperations, U1 범위)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `RecycledRecord` | core | `{ items: Vec<RecycledItem>, started_at_utc }`. `RecycledItem { original: ItemId, original_path: String, bin_item: Option<String> }` - `bin_item` = 삭제 시 `IFileOperationProgressSink::PostDeleteItem` 이 알려준 휴지통 안 물리 파일 (`$R...`) 의 파일 시스템 경로 (휴지통 목록 항목 아님, S5). 복원 시 휴지통 폴더 열거 결과에서 파일 시스템 경로가 같은 항목을 찾음 (BR-F-51, 리뷰 H6). 못 찾을 때만 원래 경로 · 시각으로 찾음 |
| `CompletedOp` | core | U1 범위: `Recycled(RecycledRecord)`. U3 에서 이동 · 복사 · 이름 바꾸기 · 새 폴더 추가 |

## 7. 테마 · 화면 (C-30, C-21)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `ThemeInfo` | core | `{ accent: Rgb, high_contrast: bool }`. 1차는 라이트 1종이라 모드 값 없음 (FR-18 재합의) |
| `Palette` | core | 앱이 그리는 모든 색의 단일 출처 (배경 · 글자 · 보조 글자 · 선택 · 선택 글자 · 구분선 · 배너). `palette(&ThemeInfo, system_colors)` = 1차 라이트 팔레트, 고대비면 시스템 색. 2차 테마 (FR-29) 는 팔레트 교체로 추가 |
| `NoticeId` | core | 배너 고유 번호 (인덱스 대신 사용, 닫기 경합 방지) |
| `NoticeKind` | core | `HotkeyPathMismatch { registered, current }` (BR-F-44), `VerificationDone { id, outcome }`, `Message(String)` (같은 종류 메시지는 최신 1개만 유지) |

## 8. 기술 검증 (TV)

| 엔티티 | 위치 | 정의 |
| --- | --- | --- |
| `TvId` | core | `Tv01` ~ `Tv06` |
| `VerificationResult` | core | `{ id: TvId, outcome: Pass \| Partial \| Fail, measurements: Vec<(String, String)>, notes: String }` |

## 관계

```text
WindowState  1 --- 1 PaneStub
WindowState  1 --- 1 TaskTable --- * (TaskKey -> Generation)
TaskSpec     * --- 1 TaskKey
HotkeyBackup 1 --- 1 RunValueState (켜기 직전 사본)
CompletedOp  1 --- 1 RecycledRecord
```

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | 다중 pane 구조, `ItemId` (PIDL), 파일 조작 고유 key `Op`, `RecycledItem.bin_item`, 테마 = 라이트 팔레트 (모드 제거), `NoticeId`, 결과 명령 (`WinEToggled`), debug 전용 명령 분리 | 외부 리뷰 H6 · H7 · M6 · M9 · Low, 사용자 결정 (FR-17 제외 · FR-18 라이트) |
| 2026-12-07T16:03:26Z | 5절 Win+E → 실행 단축키 (C-18 LaunchHotkey: `HotkeyCombo`, `RunValueState` (값 형식 · 바이트 보존), `HotkeyBackup`, `HotkeyStatus` (`HotkeyTaken` · `AgentNotRunning` 추가), `AgentPort` 신설), 명령 `WinE*` → `Hotkey*` · 이동 대기 명령 (`NavigationPending` · `NavigationFailed`) 추가, `TaskKind::ResolvePath` · `TaskOutcome::Resolved` 추가 (경로 해석 작업 스레드), `RecycledItem.bin_item` = 휴지통 안 `$R` 물리 파일 경로, `NoticeKind::HotkeyPathMismatch` | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
