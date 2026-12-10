# 컴포넌트 메서드 (Component Methods)

- 표기: Rust 풍 의사 시그니처. 실제 타입 · 이름은 Functional Design · Code Generation 에서 확정
- 상세 규칙 (열 교체 규칙, 대체 규칙, 디바운스 등) 은 Functional Design 에서 정의
- 공통 오류 타입: `AppError` (종류: Io, Shell(HRESULT), Panic, NotFound, Cancelled, Unsupported)
- 공통 식별자: `PaneId` (0 ~ 3), `Location` (파싱된 셸 위치: 파일 시스템 경로 · UNC · 가상 위치 (내 PC 등) · zip 내부), `ItemId` (셸 항목 식별자의 앱 내부 표현)

## winder-core

### C-01 WindowStore
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `reduce(state: WindowState, cmd: Command) -> (WindowState, Vec<Effect>)` | 모든 상태 변경의 단일 진입점 | 현재 상태, 명령 | 새 상태, 실행할 부수 효과 (열거 요청, 셸 이동, 저장 요청 등) |
| `initial(settings: &Settings, start: StartRequest) -> WindowState` | 새 창 초기 상태 (FR-15) | 설정, 시작 요청 (명령줄 경로 / 세션 복원) | 초기 상태 |

### C-02 LayoutModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `set_layout(&mut self, kind: LayoutKind)` | 분할 전환, 숨겨지는 pane 상태 보존 | 1 / 2H / 2V / 3 / 4 | - |
| `drag_splitter(&mut self, splitter: SplitterId, pos: f32)` | 경계 이동 (최소 크기 보장) | 경계 ID, 비율 | - |
| `compute_rects(&self, area: Rect) -> Vec<(PaneId, Rect)>` | 화면 배치 계산 | 전체 영역 | 보이는 pane 사각형 |

### C-03 PaneModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `navigate(&mut self, loc: Location)` | 이동 + 기록 추가 (앞으로 기록 삭제) | 위치 | - |
| `back(&mut self) -> Option<Location>` / `forward` / `up` | 기록 · 상위 이동 | - | 이동할 위치 |
| `set_view_mode(&mut self, mode: ViewMode)` | 자세히 · 목록 · 아이콘 (크기) · 칼럼뷰 | 보기 모드 | - |
| `set_filter(&mut self, text: String)` | 이름 필터 | 문자열 | - |
| `set_loading(&mut self, state: LoadState)` | 대기 · 완료 · 실패 표시 상태 | 로딩 상태 | - |

### C-04 ColumnModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `reset(&mut self, root: Location)` | 칼럼뷰 시작 위치 (뿌리 = 현재 폴더, U4 BR-C-09 · 17) | 위치 | - |
| `select(&mut self, column: usize, item: ItemId, mode: SelectMode) -> Vec<Effect>` | 선택 (같은 열 안 교체 · 토글 · 범위) + 활성 열 + 오른쪽 열 교체 / 닫기 / 미리보기 대상 (U4 BR-C-05 ~ 08) | 열 번호, 항목, 선택 방식 | 열 열거 · 취소 요청 · 미리보기 요청 |
| `set_column_items(&mut self, column: usize, generation: Generation, items: Vec<Item>, caps: Option<FolderCaps>)` | 열거 결과 반영 (세대 다르면 버림, 정렬 위치에 합침) | 열 번호, 세대, 항목 묶음, 폴더 능력 | - |
| `move_focus(&mut self, mv: ColumnMove) -> Vec<Effect>` | 키보드 탐색 (US-14, ↑ ↓ ← → Home End Page, U4 BR-C-28) | 이동 | 열 열거 요청 · 미리보기 요청 |
| `open(&mut self, column: usize, item: ItemId) -> Vec<Effect>` | Enter · 두 번 클릭 (파일 = 기본 동사, 폴더 · zip = 들어가기, U4 BR-C-29) | 열 번호, 항목 | 열거 요청 · 열기 요청 |
| `navigate(&mut self, target: &Location) -> Vec<Effect>` | 바깥 이동 반영 (`plan_navigation`: 보이는 열 활성 · 뿌리 아래 재구성 · 새 뿌리, U4 BR-C-12 · 13) | 목적지 | 열 열거 요청 |
| `resize(&mut self, column: ColumnRef, width: f32, all: bool)` | 열 너비 조절 (U4 BR-C-24) | 열 · 미리보기 열, 너비, 모든 열 여부 | - |
| `current_folder(&self) -> &Location` | 활성 열 폴더 (= pane 현재 폴더, U4 BR-C-01) | - | 위치 |
| `columns(&self) -> &[Column]` | 표시용 열 목록 | - | 열 목록 |

### C-05 ItemModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `sort_items(items: &mut [Item], key: SortKey, order: Order)` | 칼럼뷰 열 정렬 | 항목, 기준, 방향 | - |
| `filter_items(items: &[Item], text: &str) -> Vec<usize>` | 이름 필터 (대소문자 무시) | 항목, 문자열 | 통과 항목 인덱스 |

### C-06 SettingsModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `Settings::default() -> Settings` | 기본값 (시작 위치 = 내 PC 등) | - | 설정 |
| `from_toml(text: &str) -> (Settings, Vec<SettingsIssue>)` | 읽기, 잘못된 · 빠진 항목은 기본값 대체 후 문제 목록 반환 | TOML 문자열 | 설정, 문제 목록 |
| `to_toml(&self) -> String` | 쓰기 | - | TOML 문자열 |

### C-07 SessionModel
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `from_window_state(state: &WindowState) -> Session` | 저장할 세션 추출 | 창 상태 | 세션 |
| `to_toml` / `from_toml` | 직렬화 왕복 | 세션 / 문자열 | 문자열 / 세션 |

### C-08 Keymap
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `default_keymap() -> Keymap` | Windows 탐색기 기본 + 전용 키 | - | 단축키 표 |
| `resolve(&self, key: KeyChord, ctx: KeyContext) -> Option<Command>` | 키 → 명령 | 키 조합, 포커스 위치 | 명령 |
| `find_conflicts(&self) -> Vec<Conflict>` | 충돌 검사 (AC-26-2, AC-26-3) | - | 충돌 목록 |

### C-09 UndoJournal
- S7 재합의 (FR-03): 앱 자체 실행 취소 기록 없음. 역할 = 실행 취소 · 다시 실행 요청을 포커스 영역별 셸 실행 취소 호출 경로로 연결 (U3 설계 BR-O-19 ~ 22). 기본 보기가 아닌 화면 (칼럼뷰) 경로는 U3 Code Generation 확인 결과로 U4 에서 확정

| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `undo_route(focus: KeyContext, active_pane: PaneId) -> UndoRoute` | 실행 취소 · 다시 실행 경로 결정 (기본 보기 직접 · 활성 pane 기본 보기로 전달 · 입력란 글자 취소 · 기본 보기가 아닌 화면) | 포커스 영역, 활성 pane | 경로 |

### C-10 Strings
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `text(key: StrKey) -> &'static str` | UI 문자열 조회 | 문자열 키 | 한국어 문자열 |

## winder-shell

### C-11 ShellGateway
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `parse_location(input: &str) -> Result<Location, AppError>` | 경로 · UNC · 셸 경로 해석 + 도달성 확인. 작업 스레드 전용 (UI 스레드 호출 금지, BR-F-82) | 문자열 | 위치 |
| `enumerate(loc: &Location, opts: EnumOptions, cancel: CancelToken, sink: impl FnMut(Vec<Item>))` | 폴더 열거 (묶음 단위 전달, 취소 가능) | 위치, 옵션 (숨김 포함 등) | 항목 묶음 (콜백) |
| `icon(item: &ItemId, size: IconSize) -> Result<IconHandle, AppError>` / `thumbnail` | 셸 아이콘 · 썸네일 | 항목, 크기 | 아이콘 · 비트맵 |
| `open_item(items: &[ItemId]) -> Result<(), AppError>` | 기본 동작 (열기, zip 은 폴더 이동 요청) | 항목 | - |
| `show_properties(items: &[ItemId], owner: Hwnd)` | 속성 창 | 항목, 소유 창 | - |
| `create_search_folder(scope: &Location, query: &str) -> Result<Location, AppError>` | 색인 검색 결과 셸 폴더 | 범위, 검색어 | 검색 결과 위치 |

### C-12 ErrorBoundary
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `guard<T>(name: &str, f: impl FnOnce() -> Result<T, AppError>) -> Result<T, AppError>` | 패닉 포착 · 기록 · 오류 변환 | 호출 이름, 함수 | 결과 |
| `guard_callback(name: &str, f: impl FnOnce() -> HRESULT) -> HRESULT` | COM 콜백 경계 (패닉이 COM 경계를 넘지 않게) | 호출 이름, 함수 | HRESULT |

### C-13 FileOperations
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `copy(items, dest, owner) -> Result<CompletedOp, AppError>` | 복사 (셸 실행 취소 기록 합류, 영구 삭제 외 아래 조작 공통) | 항목, 대상, 소유 창 | 완료 조작 |
| `move_items(items, dest, owner)` / `rename(item, new_name, owner)` / `new_folder(parent, owner)` | 이동 · 이름 바꾸기 · 새 폴더 | 항목 등 | 완료 조작 |
| `delete(items, mode: DeleteMode, owner)` | 휴지통 / 영구 삭제. 휴지통 = `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, 작업 시작 직전 시각 · 휴지통 안 $R 경로 기록 (BR-F-50) | 항목, 방식 | 완료 조작 (휴지통 = `RecycledRecord`) |
| `restore_from_recycle_bin(record: &RecycledRecord) -> Result<(), AppError>` | 휴지통 삭제 되돌리기: 휴지통 목록에서 기록된 $R 경로와 같은 항목을 찾아 `undelete` 실행, `MoveItem` 되돌리기 금지 (BR-F-51) | 휴지통 삭제 기록 | - |
| `set_clipboard(items, intent: ClipIntent)` | 복사 · 잘라내기: 셸 데이터 객체 + "Preferred DropEffect" 를 Windows 클립보드에 둠 (U3 BR-O-08) | 항목, 복사 / 잘라내기 | - |
| `paste(target: &Location, owner) -> Result<CompletedOp, AppError>` | 클립보드 데이터를 대상 폴더의 셸 드롭 처리에 전달 (가상 파일 포함, U3 BR-O-09) | 대상 폴더, 소유 창 | 완료 조작 |

### C-14 ContextMenuHost
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `show_for_items(items, owner, point) -> Result<MenuOutcome, AppError>` | 항목 메뉴. UI 스레드에서 생성 · 실행 (타사 확장 코드 포함, NFR-03 50ms 예외), 생성 전 대기 커서 | 항목, 위치 | 실행 결과 (이름 바꾸기 시작 등 앱 처리 필요 명령 포함) |
| `show_for_background(folder, owner, point)` | 빈 공간 메뉴 (대기 커서 · NFR-03 예외 같음) | 폴더 | 실행 결과 |
| `handle_menu_message(msg) -> Option<LRESULT>` | 하위 메뉴 그리기 메시지 전달 | 창 메시지 | 처리 결과 |

### C-15 DragDrop
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `begin_drag(items, source_hwnd) -> DropResult` | 드래그 시작 | 항목 | 결과 효과 |
| `register_drop_target(hwnd, resolver: impl Fn(Point) -> Option<Location>)` | 드롭 대상 등록 (위치 → 대상 폴더) | 창, 대상 판별 함수 | - |

### C-16 TaskRunner
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `submit(task: Task, ui: UiSink) -> TaskHandle` | STA 작업 스레드에서 실행, 결과를 UI 스레드로 전달 | 작업, UI 전달 통로 | 작업 핸들 (취소용) |
| `cancel(handle: TaskHandle)` | 취소 요청 | 핸들 | - |
| `on_slow(handle, after: Duration, notify: Command)` | 지연 감지 시 대기 표시 명령 전달 (300ms) | 핸들, 시간 | - |

### C-17 SystemPaths
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `known_folder(kind: KnownFolder) -> Result<PathBuf, AppError>` | AppData · LocalAppData · 바탕화면 · 사용자 폴더 | 종류 | 경로 |
| `is_process_alive(pid: u32, start_time: u64) -> bool` | 세션 주인 프로세스 생존 확인 (PID 재사용 대비 시작 시각 비교) | PID, 시작 시각 | 생존 여부 |
| `os_build() -> u32` | OS 빌드 확인 (22621 이상) | - | 빌드 번호 |

### C-18 LaunchHotkey
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `enable(combo: HotkeyCombo, exe_path: &Path) -> Result<(), AppError>` | 켜기 (BR-F-41): 조합 검증 (BR-F-47) → 상주 프로세스 시작 · 조합 등록 (다른 프로그램이 사용 중이면 `HotkeyTaken` 으로 중단, Run 값은 쓰지 않음) → HKCU Run 값 최초 원래 상태 백업 → 쓰기 → 다시 읽어 확인 (실패 시 롤백) | 조합, 실행 파일 경로 | - |
| `disable() -> Result<(), AppError>` | 끄기 (BR-F-42): 상주 프로세스 종료 (단축키 해제) + Run 값을 백업 상태로 원복 (없었으면 삭제). Run 값이 Winder 를 가리키지 않으면 값은 건드리지 않고 백업만 삭제 + 안내 | - | - |
| `status(exe_path: &Path) -> HotkeyStatus` | 상태 진단 (BR-F-43): 꺼짐 / 정상 / 경로 다름 / 다른 프로그램이 Run 값을 바꿈 / 다른 프로그램이 조합 사용 중 / 상주 프로세스 없음 | 실행 파일 경로 | 상태 |
| `run_agent(combo: HotkeyCombo) -> ExitCode` | 상주 실행 모드 (BR-F-48): 사용자 세션당 1개, 창 없음, 조합 등록 → `WM_HOTKEY` 마다 현재 exe 를 새 프로세스로 실행, 설정 변경 알림 시 조합 다시 등록, 키보드 훅 없음 | 조합 | 종료 코드 |

### C-19 AtomicFile
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `write_atomic(path, bytes) -> Result<(), AppError>` | 임시 파일 → 교체 | 경로, 내용 | - |
| `read_with_backup(path) -> Result<ReadOutcome, AppError>` | 읽기, 손상 시 백업 보존 | 경로 | 내용 / 손상 여부 |

### C-20 Logger
| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `init(dir: &Path, limits: RotationLimits)` | 로그 초기화 (10MB x 5) | 디렉터리, 한도 | - |
| `log(level, message, location)` | 기록 | 수준, 내용, 위치 | - |
| `install_panic_hook()` | 패닉 기록 | - | - |

## winder-ui

| 컴포넌트 | 메서드 | 목적 |
| --- | --- | --- |
| C-21 MainWindow | `create(initial: &WindowState) -> Result<MainWindow, AppError>`, `run() -> ExitCode`, `apply_state(&WindowState, &[Effect])`, `dispatch(cmd: Command)` | 창 생성 · 메시지 루프 · 상태 반영 · 명령 발행. `WM_SETHOTKEY` 는 `DefWindowProc` 에 넘기지 않음 (FR-14 보호, BR-F-49) |
| C-22 PaneView | `create(parent, pane: PaneId)`, `apply_pane_state(&PaneState)`, `set_active(bool)`, `set_bounds(Rect)` | pane 컨테이너 |
| C-23 ExplorerBrowserHost | `create(parent, rect)`, `navigate(&Location)`, `set_view_mode(ViewMode)`, `set_folder_flags(FolderFlags)`, `selection() -> Vec<ItemId>`, `events() -> Command` 변환 | `IExplorerBrowser` 래퍼. `navigate` 는 비동기 (대기 표시 = `OnNavigationPending` ~ 완료 · 실패 이벤트, BR-F-83) |
| C-24 ColumnView | `create(parent, d2d: &RenderContext)`, `apply_column_state(&ColumnModel)`, `set_items(column, items)`, `on_paint()`, `hit_test(Point) -> Option<(column, row)>`, `scroll_to(column, row)`, `begin_rename(column, row)`, `on_key(KeyChord) -> Option<Command>`, `on_type_ahead(char)`, `invalidate_icons(&[ItemId])`, `focus()` | 칼럼뷰 직접 구현 컨트롤 (Direct2D · DirectWrite) |
| C-25 PreviewPane | `show(slot: PreviewSlot, item: &ItemId)`, `clear(slot: PreviewSlot)` | 미리보기 처리기 호스팅 (창당 1개 자리: 미리보기 창 또는 활성 칼럼뷰 미리보기 열, 프로세스 밖 생성 · 전용 미리보기 스레드, U4 BR-C-36 · 40) |
| C-26 DetailsPane | `show(items: &[ItemId])`, `clear()` | 세부 정보 |
| C-27 NavTree | `create(parent, roots)`, `sync_to(&Location)`, `on_select -> Command` | 폴더 트리. `on_select` = 클릭 · 키 입력 뒤 2초 안의 선택만 이동 명령 (시작 직후 자동 선택 무시, 같은 폴더면 생략, BR-F-80), `sync_to` = `SetItemState(NSTCIS_SELECTED)` 로 선택 이벤트 없이 동기화 (BR-F-81) |
| C-28 AddressBar | `create(parent)`, `set_location(&Location)`, `begin_edit()`, `on_submit -> Command` | 주소창 |
| C-29 SearchBox | `create(parent)`, `set_text(&str)`, `on_change -> Command`, `on_submit -> Command` | 검색창 |
| C-34 RenderContext | `new(hwnd) -> Result<RenderContext, AppError>`, `resize(size)`, `text_format(dpi) -> TextFormat` (시스템 기본 글꼴), `bitmap_from_icon(IconHandle) -> Bitmap`, `handle_device_lost()` | Direct2D · DirectWrite 자원 (장치 · 글꼴 · 비트맵 캐시) 관리 |
| C-30 ThemeManager | `current_theme() -> Theme`, `palette(&Theme) -> Palette`, `apply_to(hwnd, Theme)`, `on_system_colors_changed -> Command` | 테마 팔레트 · 강조색 · 고대비 |
| C-31 SettingsDialog | `show(owner, &Settings) -> Option<Settings>` | 설정 화면 |
| C-32 InstanceNotifier | `broadcast_settings_changed()`, `on_message(msg) -> Option<Command>` | 다른 창 알림 |

## winder-app

| 컴포넌트 | 메서드 | 목적 |
| --- | --- | --- |
| C-33 AppHost | `main()`, `bootstrap(args) -> Result<AppContext, AppError>`, `detect_orphan_sessions(dir) -> Vec<Session>` | 시작 순서 · 조립 · 비정상 종료 세션 확인, 명령줄 분기 (일반 창 / 실행 단축키 상주 실행 모드 / `--hotkey-off`) |
