# 컴포넌트 정의 (Components)

## 구조 원칙

| 원칙 | 내용 | 근거 |
| --- | --- | --- |
| 계층형 4 crate | `winder-core` / `winder-shell` / `winder-ui` / `winder-app` (앱 이름 Winder, Units Generation Q4 에서 확정. Rust 표준 `core` crate 와 이름 충돌을 피하려고 접두어 사용) | 설계 Q1-A |
| 의존 방향 | app → ui → shell → core, ui → core (역방향 · 순환 금지) | 설계 Q1-A |
| 단방향 상태 흐름 | 입력 · 작업 결과 = `Command` → `core` 의 순수 갱신 함수 → 새 상태 + `Effect` 목록 → UI 반영 · 작업 실행 | 설계 Q2-A |
| 스레드 | UI 스레드 1개 (STA) + 셸 작업 STA 스레드 풀, 결과는 UI 스레드 메시지로 전달 | 설계 Q3-A |
| unsafe 격리 | Win32 · COM 호출 (unsafe) 은 `winder-shell` 과 `winder-ui` 의 컨트롤 래퍼에만 둠. `winder-core` 는 unsafe 없음 | 설계 Q1-A, NFR-08 |

## 컴포넌트 목록

### winder-core (순수 로직, Windows 의존 없음)

| ID | 컴포넌트 | 목적 · 책임 | 인터페이스 (요약) |
| --- | --- | --- | --- |
| C-01 | WindowStore | 창 상태 전체 (레이아웃, pane 4개, 활성 pane, 설정 스냅샷) 보유. `Command` 를 받아 새 상태와 `Effect` 목록을 돌려주는 순수 갱신 함수 | `reduce(state, command) -> (state, effects)` |
| C-02 | LayoutModel | 1 · 2 (좌우 / 상하) · 3 · 4 분할 정의, 경계 비율, pane 사각형 계산, 숨겨진 pane 상태 보존 | `compute_rects`, `set_layout`, `drag_splitter` |
| C-03 | PaneModel | pane 별 위치 · 보기 모드 · 탐색 기록 (뒤로 · 앞으로) · 이름 필터 · 로딩 상태 | `navigate`, `back`, `forward`, `up`, `set_view_mode`, `set_filter` |
| C-04 | ColumnModel | 칼럼뷰 뿌리 · 열 목록 · 열별 선택 (같은 열 안 여러 항목) · 활성 열 (= pane 현재 폴더) · 열 너비 · 미리보기 대상. 상위 열 선택 변경 시 오른쪽 열 교체 규칙, 바깥 이동 (보이는 열 활성 · 뿌리 아래 경로 재구성 · 새 뿌리) 판정 (U4 BR-C-01 ~ 15) | `select`, `move_focus`, `open`, `navigate`, `resize`, `columns` |
| C-05 | ItemModel | 셸 항목의 앱 내부 표현 (표시 이름, 종류, 크기, 날짜, 속성 플래그), 정렬 · 필터 함수 | `sort_items`, `filter_items` |
| C-06 | SettingsModel | 설정 구조 (시작 위치, 단축키, 표시 옵션, 실행 단축키 켜기 여부 · 조합. 테마 선택은 2차 FR-29), 기본값 · 검증 · TOML 직렬화 | `default`, `validate`, `to_toml`, `from_toml` |
| C-07 | SessionModel | 창 세션 구조 (레이아웃, pane 별 위치 · 보기 모드), TOML 직렬화 | `from_window_state`, `to_toml`, `from_toml` |
| C-08 | Keymap | 단축키 표 (Windows 탐색기 기본 + 분할 · 칼럼뷰 전용), 키 → `Command` 변환, 충돌 검사 | `default_keymap`, `resolve`, `find_conflicts` |
| C-09 | UndoJournal | 실행 취소 연결 (FR-03). 앱 자체 기록 없음: Winder 파일 조작은 Windows 셸 실행 취소 기록에 합류 (기록 범위 · 건수는 셸이 정함). 역할 = 포커스 영역별 셸 실행 취소 호출 경로 결정 (U3 BR-O-19 ~ 22, 칼럼뷰 경로는 U3 확인 결과로 U4 확정) | `undo_route` |
| C-10 | Strings | 한국어 UI 문자열 리소스 (키 → 문자열) | `text(key)` |

### winder-shell (Windows 셸 · 시스템 연동, unsafe 격리)

| ID | 컴포넌트 | 목적 · 책임 | 인터페이스 (요약) |
| --- | --- | --- | --- |
| C-11 | ShellGateway | 경로 · UNC · 셸 항목 해석 (작업 스레드 전용, 도달성 확인 후 성공한 항목만 전달, BR-F-82), 폴더 열거 (취소 가능), 아이콘 · 썸네일, 표시 이름, 연결 프로그램 실행, 속성 창, zip 폴더, 색인 검색 결과 폴더 생성. 모든 호출을 오류 경계로 감쌈 | `parse_location`, `enumerate`, `icon`, `thumbnail`, `open_item`, `show_properties`, `create_search_folder` |
| C-12 | ErrorBoundary | COM 오류 (HRESULT) · Rust 패닉을 앱 오류 타입으로 변환하고 기록. 셸 · COM 콜백 진입점마다 적용 | `guard(f)`, `guard_callback(f)` |
| C-13 | FileOperations | `IFileOperation` 으로 복사 · 이동 · 삭제 (휴지통 / 영구) · 이름 바꾸기 · 새 폴더 (영구 삭제 외 Windows 셸 실행 취소 기록 합류, FR-03), 완료 조작 반환. 휴지통 삭제 = `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD` (BR-F-50), 휴지통 복원 = 휴지통 목록 항목 `undelete` (BR-F-51) | `copy`, `move_items`, `delete`, `rename`, `new_folder`, `restore_from_recycle_bin` |
| C-14 | ContextMenuHost | 셸 컨텍스트 메뉴 생성 · 표시 · 실행 (Windows 클래식 전체 메뉴 + 확장 메뉴, 하위 메뉴 메시지 전달). UI 스레드에서 실행 (타사 확장 코드 포함, NFR-03 50ms 예외), 생성 전 대기 커서 | `show_for_items`, `show_for_background`, `handle_menu_message` |
| C-15 | DragDrop | 드래그 시작 (데이터 객체 생성), 드롭 대상 등록 · 처리 (복사 · 이동 규칙, 드롭 안내) | `begin_drag`, `register_drop_target` |
| C-16 | TaskRunner | STA 작업 스레드 풀, 작업 제출 · 취소 토큰, 완료 결과를 UI 스레드 메시지로 전달, 지연 감지 (300ms) | `submit`, `cancel`, `post_result` |
| C-17 | SystemPaths | 알려진 폴더 (`%APPDATA%`, `%LOCALAPPDATA%`, 바탕화면, 사용자 폴더, 내 PC), 프로세스 생존 확인, OS 빌드 확인 | `known_folder`, `is_process_alive`, `os_build` |
| C-18 | LaunchHotkey | 실행 단축키 (FR-13 · FR-14): 창 없는 상주 실행 모드 (사용자 세션당 1개, `RegisterHotKey` 로 조합 등록, 누를 때마다 `CreateProcess` 로 새 Winder 실행, 키보드 훅 없음), 켜기 · 끄기 · 조합 검증, 자동 시작 (HKCU Run 값) 변경 전 상태 백업 · 원복, 상태 진단 | `enable`, `disable`, `status`, `run_agent` |
| C-19 | AtomicFile | 임시 파일 쓰기 후 교체 (원자적 저장), 손상 시 백업 보존 | `write_atomic`, `read_with_backup` |
| C-20 | Logger | 로그 파일 기록 (시각 · PID · 내용 · 위치), 10MB x 5 순환, 다중 프로세스 안전 추가 쓰기, 패닉 훅 | `init`, `log`, `install_panic_hook` |

### winder-ui (창 · 컨트롤 · 렌더링)

| ID | 컴포넌트 | 목적 · 책임 | 인터페이스 (요약) |
| --- | --- | --- | --- |
| C-21 | MainWindow | 최상위 창, 메시지 루프, 툴바, 폴더 트리 + pane 영역 배치, `Command` 발행 · 상태 반영, Mica · DPI 처리, `WM_SETHOTKEY` 기본 처리 안 함 (FR-14 보호, BR-F-49) | `create`, `run`, `apply_state` |
| C-22 | PaneView | pane 1개의 컨테이너: 주소창 · 검색창 · 내용 영역 (기본 보기 호스트 또는 칼럼뷰 전환), 활성 표시, 대기 표시 | `create`, `apply_pane_state`, `set_active` |
| C-23 | ExplorerBrowserHost | `IExplorerBrowser` 내장, 이동 · 보기 모드 · 정렬 · 표시 옵션, 선택 · 이동 이벤트를 `Command` 로 변환. 이동은 비동기 (대기 표시 = 이동 시작 ~ 완료 · 실패 이벤트, BR-F-83) | `create`, `navigate`, `set_view_mode`, `selection` |
| C-24 | ColumnView | Direct2D · DirectWrite 로 직접 만든 칼럼뷰 컨트롤 (설계 Q4-B): Finder 스타일 렌더링 (열 구분선, 폴더 화살표, 선택 강조, 테마 팔레트 색 · 시스템 기본 글꼴), 보이는 행만 그리는 가상화, 세로 · 가로 스크롤, 열 너비 조절, 키보드 탐색 · 입력 검색, 제자리 이름 편집 (편집 시에만 Windows Edit 컨트롤을 덧씌워 한글 IME 지원), 셸 아이콘 · 썸네일을 비트맵으로 변환해 그림 (캐시), 마우스 · 드래그 시작 · 드롭 대상 처리, 미리보기 열 배치 | `create`, `apply_column_state`, `set_items`, `focus`, `begin_rename`, `hit_test` |
| C-25 | PreviewPane | 셸 미리보기 처리기 (`IPreviewHandler`) 호스팅, 로딩 취소, 실패 안내 (칼럼뷰 미리보기 열 · 미리보기 창 공용). 처리기는 창당 1개 (미리보기 창이 켜져 있으면 창, 아니면 활성 칼럼뷰 미리보기 열, U4 BR-C-40), 프로세스 밖 생성 · 전용 미리보기 스레드 | `show`, `clear` |
| C-26 | DetailsPane | 선택 항목 속성 표시 (Windows 속성 시스템) | `show`, `clear` |
| C-27 | NavTree | `INameSpaceTreeControl` 내장, 루트 = 즐겨찾기 · 내 PC, 활성 pane 경로 추종. 트리 → 보기 = 클릭 · 키 입력 뒤 2초 안의 선택만 이동 (시작 직후 자동 선택 무시, BR-F-80), 보기 → 트리 = 선택 이벤트 없는 동기화 (BR-F-81) | `create`, `sync_to`, `on_select` |
| C-28 | AddressBar | breadcrumb 표시 · 클릭 이동, 경로 직접 입력 모드, 오류 안내 | `create`, `set_location`, `begin_edit` |
| C-29 | SearchBox | 이름 필터 입력, 색인 검색 실행 · 취소 | `create`, `set_text`, `on_submit` |
| C-34 | RenderContext | Direct2D 장치 · 렌더 대상 · DirectWrite 글꼴 형식 · 아이콘 비트맵 캐시 관리, 장치 손실 (그래픽 드라이버 재시작 등) 시 자원 재생성 | `new`, `text_format`, `bitmap_from_icon`, `handle_device_lost` |
| C-30 | ThemeManager | 테마 팔레트 (1차 라이트 1종, 앱이 그리는 모든 색의 단일 출처), 시스템 강조색 · 고대비 감지 · 변경 알림, Mica · 제목 표시줄 적용 (제목 표시줄 · 창 테두리는 Windows 강조색 표시 설정을 따름, BR-F-60). 다크 모드 · 폰트 없음 (FR-17 제외, FR-29 2차) | `current_theme`, `apply_to`, `palette` |
| C-31 | SettingsDialog | 설정 화면 (시작 위치, 단축키, 실행 단축키 켜기 · 끄기 · 조합 변경 · 상태) | `show` |
| C-32 | InstanceNotifier | 같은 앱의 다른 창 (프로세스) 에 설정 변경 알림 전송 · 수신 | `broadcast_settings_changed`, `on_message` |

### winder-app (진입점 · 조립)

| ID | 컴포넌트 | 목적 · 책임 | 인터페이스 (요약) |
| --- | --- | --- | --- |
| C-33 | AppHost | 프로세스 시작 순서 (로그 → OS 확인 → COM 초기화 → 설정 로드 → 비정상 종료 세션 확인 → 창 생성), 명령줄 해석 (시작 경로, 실행 단축키 상주 실행 모드, 복구 명령 `--hotkey-off`), 서비스 조립 | `main`, `bootstrap` |

## 2차 (P2) 확장 지점

| 스토리 | 확장 위치 |
| --- | --- |
| US-35 탭 | PaneModel (C-03) 에 탭 목록 추가, PaneView (C-22) 에 탭 줄 추가 |
| US-36 폴더 열기 연결 | LaunchHotkey (C-18) 의 HKCU 값 백업 · 원복 방식을 재사용해 폴더 연결 추가 |
| US-37 설치 프로그램 | 별도 패키징 + LaunchHotkey (C-18) 끄기 (자동 시작 값 원복 · 상주 프로세스 종료) 호출 |
| US-38 분할 프리셋 | SessionModel (C-07) 구조 재사용 |
| US-39 프로세스 모드 | AppHost (C-33) 시작 분기 |
