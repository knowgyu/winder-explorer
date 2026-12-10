# Code Generation 계획 - U2 navigation

- **이 계획이 U2 Code Generation 의 유일한 기준 (single source of truth)**. 계획에 없는 코드는 만들지 않고, 순서대로 실행하며 Step 마다 체크박스를 즉시 갱신. 진행 중 계획에 없는 구조 변경이 필요해지면 멈추고 계획 수정 승인 요청
- Workspace 루트: `c:\Users\knowgyu\Desktop\AI Essential 3rd\실습코드 1207\self-pjt`. U1 코드가 있는 상태에서 진행 (brownfield 방식): 기존 파일은 그 자리에서 수정, `*_new` · `*_v2` 같은 사본 파일을 만들지 않음. 각 Step 에 "수정" (기존 파일) 과 "신규" 를 구분해 적음
- 애플리케이션 코드 = workspace 루트 (`crates/`, `tools/`, `README.md`). 문서 = `aidlc-docs/construction/navigation/` (markdown 만)
- 저장소: GitHub private `knowgyu/winder`. Phase 경계 (A ~ E 끝) 에서 사용자에게 알리고, 커밋 · push 는 사용자가 요청할 때만
- 빌드 유지 규칙: 각 Step 끝에 `cargo build --workspace` 가 통과해야 함. core 공개 API 를 바꾸는 Step (N1 · N4 · N7) 은 shell · ui · app 의 호출부를 같은 Step 에서 최소 수정 (동작 변경 없이 컴파일만 맞춤). 각 Phase 끝에 `tools/check.ps1` 통과
- 표시: ⚠ = 시스템을 바꾸거나 사용자 주의가 필요한 Step (되돌리는 방법을 함께 적음)

## 1. Unit 맥락

| 항목 | 내용 |
| --- | --- |
| 담당 스토리 (전체) | US-01 (주소창 · 이동 버튼), US-02 (폴더 트리, AC-02-4 는 U5), US-03 (보기 모드 · 정렬 · 그룹 · 표시 옵션), US-10 (이름 필터), US-11 (색인 검색), US-12 (zip), US-30 (느린 경로 격리) |
| 담당 스토리 (일부) | US-26 (기본 단축키: AC-26-1 · AC-26-2 의 U2 부분), US-27 (한국어 문자열: AC-27-4 · AC-27-5), US-33 (회귀: AC-33-2 · AC-33-4) |
| 설계 입력 | Functional Design `navigation/functional-design/` (BR-N-01 ~ 62, 흐름 1 ~ 15, 속성 P-01 ~ P-10), NFR Requirements `navigation/nfr-requirements/`, NFR Design `navigation/nfr-design/` (패턴, LC-15 ~ 23) |
| 선행 unit | U1 foundation (공개 API: `Command` · `Effect` · `reduce`, `TaskRunner` · 세대 판정, `guard` · `guard_callback`, `Logger` 매크로, `MainWindow` · `ExplorerHost` · `NavTree`, `Mailbox` · `Watchdog`, `ResponsivenessProbe`, `--measure-startup`, `tools/check.ps1`) |
| U1 에서 넘겨받은 미결 | (1) core 미결 2: 경로 해석 중 기본 보기 안 이동 → BR-N-45 로 해소 (Step N4 · N8 · N9) (2) 교체된 기본 보기 수명 → BR-N-47 · LC-17 (Step N16 · N17 · N25) |
| 설계가 요구하는 상류 수정 | (1) shell 경로 해석에 기준 위치 인수 추가 (U1 은 프로세스 현재 폴더 기준, BR-N-03, Step N11) (2) U1 사용자 문구를 Strings 로 이관 (BR-N-60, Step N7 · N21) (3) 폴더 트리 루트가 AC-02-1 (즐겨찾기 · 내 PC, Windows "홈" 없음) 과 맞는지 확인 · 수정 (Step N18) |
| 이후 unit 에 주는 인터페이스 | `PaneModel` (여러 pane 구조 유지, U5), `History`, `ViewState` (U4 `Column` 추가, U6 세션), `Keymap` 데이터 표 (U5 전용 키 · U6 사용자 정의), `Strings` (U3 ~ U6 문구), `LocationWatcher` (창당 1개, U5 여러 pane), `FolderObserver` (U4 측정), `name_matches` · `filter_items` (U4 칼럼뷰) |
| 소유 데이터 | 없음 (DB · 파일 · 레지스트리 새로 쓰지 않음). 숨긴 항목 · 파일 확장명 토글은 Windows 전역 설정을 셸 API 로 바꿈 (BR-N-25) |
| crate 경계 | U1 그대로: `winder-core` (순수, unsafe 금지) → `winder-shell` (Win32 · COM) → `winder-ui` (창 · 렌더) → `winder-app` (진입점, unsafe 금지) |
| 의존성 | 새 crate 없음. `windows` feature 추가 (`Win32_System_Search`, `Win32_System_Search_Common`, `winder-shell`). `proptest` 1.12 를 `winder-ui` dev-dependency 로 추가 (사용자 승인 2026-12-08T09:09:08Z) |
| API 범위 | 공개 Windows API 만, 외부 통신 없음 (색인 검색 = 로컬 COM) |
| 시험 파일 규칙 | 예시 기반 = `crates/<crate>/tests/<주제>.rs`, 속성 기반 = `crates/<crate>/tests/<주제>_prop.rs` (PBT-10), 생성기 = `crates/winder-core/tests/common/mod.rs` |
| 자동화 친화 | U1 규칙 그대로: 새 컨트롤도 고정 창 클래스 `Winder.<Component>` · 컨트롤 ID `IDC_<COMPONENT>_<ROLE>` (`ids.rs`) |

## 2. Phase A - 비즈니스 로직 (`winder-core`)

각 Step 의 "대상" = 반영할 스토리 · AC · BR · NFR · LC

- [x] **Step N1: PIDL 구간 · 항목 확장** - 대상: US-01 · US-02 · AC-01-1 · AC-01-4, BR-N-07 · 15 · 27 · 42, P-05
  - 수정 `crates/winder-core/src/task.rs`: `ItemId::segments` · `prefixes` · `parent` (SHITEMID 바이트 해석, 잘못된 길이 = 거부, 패닉 없음), `Item.file_name: Option<String>`, `Location` 보조 함수
  - 호출부 최소 수정: `winder-shell` `shell_tasks.rs` (열거 결과에 `file_name` 채움, 값 없으면 `None`)
- [x] **Step N2: 주소 입력 · 자동 완성 판정** - 대상: US-01 · AC-01-2 · AC-01-3, BR-N-01 ~ 05 · 09 · 62, NFR-06 (자동 완성), LC-15 · LC-22 (표 타입), P-07 · P-08
  - 신규 `crates/winder-core/src/address.rs`: `InputKind` · `classify` (정리 · 분류), `ResolveRequest` · `ResolvedTarget`, `DriveKind` · `DriveKinds` (26칸 표), `is_network(parent, base, drives)` (BR-N-62: UNC · 원격 · 모르는 드라이브 · 네트워크 기준 상대 경로), `split_parent`, `completion_candidates` (최대 50, 이름순, `fold_case`)
  - 수정 `lib.rs` (모듈 등록)
- [x] **Step N3: 기록 · 보기 상태 · 필터 · 검색 · 감시 모델** - 대상: US-01 · US-03 · US-10 · US-11 · US-30 · AC-01-4 · AC-03-1 ~ 4 · AC-10-1 · AC-10-2 · AC-10-4 · AC-11-1 · AC-11-3 · AC-30-3, BR-N-11 ~ 16 · 18 ~ 36 · 48, LC-16 (집합 계산 함수) · LC-19 (판정), P-01 · P-02 · P-04
  - 신규 `history.rs` (`History`, `HistoryEntry`, `push` · `jump` · 상한 100), `view.rs` (`ViewMode` 8종 + `Icons{size_px}`, `SortKey` · `SortSpec` · `GroupSpec` · `ViewState` (기본값), `DisplayOptions` · `DisplayOption`), `filter.rs` (`name_matches`, `filter_items`, `pass_set` (LC-16 조건부 대안용 순수 함수)), `search.rs` (`SearchSpec`, `SearchState`), `watch.rs` (`ChangeEvent`, `affects`, `renamed_location`, 휴지통 안 판정)
  - 수정 `lib.rs`
- [x] **Step N4: 창 상태 · reduce (이동 · 주소 · 기록 · 검색 · zip · 느린 경로)** - 대상: US-01 · US-11 · US-12 · US-30 · AC-01-1 ~ 5 · AC-11-1 ~ 3 · AC-12-1 · AC-12-3 · AC-30-1 ~ 3, BR-N-01 ~ 17 · 31 ~ 40 · 45 ~ 50 · 54 · 55, 흐름 1 ~ 5 · 9 · 10 · 12 · 13 · 15, U1 core 미결 2 (BR-N-45)
  - 수정 `crates/winder-core/src/state.rs`: `PaneStub` → `PaneModel` (같은 파일에서 이름 · 구조 변경, `already_at` 유지), `NavStatus` · `PendingNav` · `NavKind`, `AddressState` · `CompletionState`, 새 `Command` · `Effect` (domain-entities 7절 + NFR Design 추가분 `DriveKindsChanged` · `FilterSetReady`)
  - 수정 `task.rs`: `TaskKey` (`Describe` · `Complete` · `CrumbMenu` · `DriveKinds` · `Filter`, `Pane` 의미 확장), `TaskKind` (`ResolvePath(ResolveRequest)` 변경, `Describe` · `ListSubfolders` · `CreateSearch` · `FindExistingAncestor` · `DriveKinds` · `FilterNames`), `TaskOutcome` (`Resolved(ResolvedTarget)` 변경, `Described` · `Subfolders` · `SearchReady` · `Ancestor` · `DriveKinds` · `FilterSet`)
  - 호출부 최소 수정: shell `shell_tasks.rs` (새 `TaskKind` 는 `Unsupported` 로 일단 응답), ui `win/app.rs` · `win/explorer.rs` · `win/tree.rs` · `win/column.rs` (`PaneModel` 필드 이름), app `verify/*.rs`
- [x] **Step N5: reduce (보기 · 표시 옵션 · 필터 · 트리 동기화 · 드라이브 표 · 자동 완성)** - 대상: US-02 · US-03 · US-10 · AC-02-1 ~ 3 · AC-03-1 ~ 4 · AC-10-1 · AC-10-4, BR-N-09 · 18 ~ 30 · 41 ~ 44 · 61 · 62, 흐름 3 · 6 · 7 · 8 · 11, NFR-06 (네트워크 상위 자동 완성 제출 0)
  - 수정 `state.rs`: `SetViewMode` · `SetSort` · `SetGroup` · `ViewReadBack`, `ToggleDisplayOption` · `DisplayOptionsChanged`, `FilterChanged` · `FilterSetReady`, `SyncTree` 효과, `DriveKindsChanged` · 모르는 드라이브 문자 → `DriveKinds` 제출 (묶어서 1회), `AddressEditChanged` (BR-N-62 판정 후 로컬만 `Complete` 제출)
- [x] **Step N6: 단축키 표** - 대상: US-01 · US-26 · AC-01-5 · AC-26-1 (U2) · AC-26-2 (U2), BR-N-51 ~ 56
  - 신규 `crates/winder-core/src/keymap.rs`: `KeyChord` · `KeyCode` · `KeyContext` · `KeyAction` · `Keymap` (`default_keymap` · `resolve` · `find_conflicts`), 파일 조작 키는 표에 넣지 않음 (기본 보기로 전달)
- [x] **Step N7: 문자열 표 · core 문구 이관** - 대상: US-27 · AC-27-4 · AC-27-5, BR-N-57 ~ 60, LC-21
  - 신규 `crates/winder-core/src/strings/mod.rs` (`StrKey` · `text` · `text_with`), `strings/ko.rs` (match 표만)
  - 수정 (U1 사용자 문구 → `StrKey`): `startup.rs` (시작 실패 · 패닉 종료 안내), `os.rs` (지원하지 않는 OS), `recycle.rs` (복원 결과 안내), `hotkey.rs` (경로 불일치 배너 · 상태 이름), `state.rs` (배너 문구), `verify.rs` 는 debug 보고서 문구라 이관 대상 아님 (N21 검사 제외 목록)
  - 문구를 그대로 비교하던 U1 시험 (`tests/startup.rs` · `recycle.rs` · `hotkey.rs` · `state.rs`) 은 `text(StrKey::…)` 비교로 수정
- [x] **Step N8: core 예시 기반 시험** - 대상: Phase A 전체 BR · AC-01-4 (자동) · AC-10-2 (예시) · AC-26-2 (U2) · AC-27-5 (표 전수), U1 미결 2 회귀, NFR-06 자동 완성 행 (예시 시험)
  - 신규 `crates/winder-core/tests/address.rs` (분류 · 기준 위치 · `is_network` 표 사례 · 후보), `history.rs`, `view.rs` (8종 · 기본값 · 대체), `filter.rs`, `search.rs`, `watch.rs` (앞부분 판정 · 이름 변경 새 위치 · 휴지통), `keymap.rs` (맥락별 중복 없음 · Ctrl+Shift+1 ~ 8 · 파일 조작 키 미포함), `strings.rs` (모든 `StrKey` 비어 있지 않음 · 자리 표시 수)
  - 수정 `tests/state.rs` (`PaneModel` 반영 + 흐름 1 ~ 15 사례 + 미결 2 회귀 + 네트워크 상위 입력 사례별 `SubmitTask(Complete)` 0건 · 로컬 1건 (NFR-06)), `tests/task.rs` (새 key · 결과)
- [x] **Step N9: core 속성 기반 시험 (PBT-02 · 03 · 07 · 08)** - 대상: P-01 ~ P-09 (business-logic-model 17절), AC-10-2, AC-01-4
  - 수정 `tests/common/mod.rs` (생성기: 항목 목록, SHITEMID 기반 PIDL (길이 0 · 최대 · 잘림), 이동 명령 순서, 주소 입력 분류별 (정답 분류 포함))
  - 신규 `filter_prop.rs` (P-01 · P-08), `history_prop.rs` (P-02 · P-03 · P-04), `pidl_prop.rs` (P-05), `address_prop.rs` (P-07), `navigation_prop.rs` (P-06 · P-09, `reduce` 상태 기반)
- [x] **Step N10: core 요약** - 대상: US-01 · 02 · 03 · 10 · 11 · 12 · 26 · 27 · 30 (문서) → `aidlc-docs/construction/navigation/code/core-summary.md` (모듈 · 공개 API · BR 반영 · 시험 목록 · 설계와 달라진 점 (`DriveKindsChanged` · `Filter` key 는 domain-entities 11절에 반영 완료) · 미결)

## 3. Phase B - 시스템 연동 (`winder-shell`)

- [x] **Step N11: 경로 해석 · 열거 확장** - 대상: US-01 · US-02 · US-30 · AC-01-2 · AC-01-3 · AC-30-3, BR-N-02 ~ 04 · 06 · 08 · 09 · 48 · 62, LC-15 (열거) · LC-22, 상류 수정 (1)
  - 수정 `crates/winder-shell/src/shell_tasks.rs` (작업 스레드 모듈): `resolve_path` 에 기준 위치 (`ResolveRequest.base`) 반영 (기준 폴더 `ParseDisplayName` → 실패 시 전체 이름 1회), `File` 결과 (상위 + 항목), `OtherUri` 거부, `Describe` (구간 표시 이름 · 편집 문자열), `ListSubfolders` (zip 포함 여부), `FindExistingAncestor` (가까운 상위부터 도달성 확인), `DriveKinds` (`GetDriveTypeW` x 26)
  - 수정 `pidl.rs` (표시 이름 · 파싱 이름 조회 보조, 작업 스레드 권장 주석 유지)
- [x] **Step N12: 색인 검색 준비** - 대상: US-11 · AC-11-1 · AC-11-2, BR-N-31 ~ 33, LC-18, NFR-13 (로컬 COM)
  - 신규 `crates/winder-shell/src/search.rs` (첫 줄 `check:worker-module`): 작업 스레드별 검색어 해석기 지연 생성 (`thread_local`), 해석 → `ISearchFolderItemFactory` 검색 결과 위치 → 색인 범위 확인 (파일 시스템 범위만, `CSearchManager` 생성 실패 = 색인 없음), 단계 사이 취소 확인
  - 수정 `shell_tasks.rs` (`CreateSearch` 연결), `lib.rs`, `crates/winder-shell/Cargo.toml` (feature `Win32_System_Search` · `Win32_System_Search_Common`)
- [x] **Step N13: 표시 옵션 · 새 창 실행** ⚠ - 대상: US-03 · US-26 · AC-03-4 · AC-26-1 (Ctrl+N), BR-N-25 · 26 · 54, LC-23 (API), NFR-07 · NFR-13
  - 신규 `crates/winder-shell/src/display.rs`: `read_display_options` (`SHGetSetSettings` 읽기), `write_display_option` (쓰기, 레지스트리 직접 쓰기 없음)
  - 수정 `system.rs`: `launch_new_window(arg)` (`CreateProcess` 현재 exe + 큰따옴표 인수 1개 + `AllowSetForegroundWindow`), `quote_arg` (순수)
  - ⚠ `write_display_option` 은 Windows 전역 설정 (탐색기와 공유) 을 바꿈. 자동 시험은 읽기만 (N14), 쓰기 왕복은 검증 단계 (N30) 에서 사용자에게 알린 뒤 1회, 원래 값을 먼저 읽고 끝나면 복원 (복원 보장용 guard)
- [x] **Step N14: shell 시험** - 대상: AC-01-2 · AC-01-3 · AC-11-1 · AC-11-2 · AC-30-3 · AC-03-4 (읽기), BR-N-02 ~ 04 · 31 ~ 33 · 48 · 54 · 62, NFR-08 (새 경로 오류 경계)
  - 수정 `crates/winder-shell/tests/shell_tasks.rs` (`%TEMP%` 시험 폴더: 기준 위치 상대 경로 · 파일 결과 · 다른 스킴 거부 · 하위 폴더 열거 · 상위 찾기 (시험 폴더 삭제 후)), `tests/system.rs` (드라이브 종류 표: 시스템 드라이브 = 로컬, 없는 문자 = 모름, `quote_arg` 예시)
  - 신규 `tests/search.rs` (시험 폴더 범위 검색 위치 생성 · 단계 사이 취소 · 색인 확인 실패 시 `indexed = false` 로 진행 (생성 실패를 주입해 확인)), `tests/display.rs` (읽기만 자동, 쓰기 왕복은 `#[ignore]` + 복원 guard, 실행은 N30)
- [x] **Step N15: shell 요약** - 대상: US-01 · 03 · 11 · 30 (문서) → `aidlc-docs/construction/navigation/code/shell-summary.md`

## 4. Phase C - 화면 (`winder-ui`)

- [x] **Step N16: 화면 순수 모듈** - 대상: US-01 · US-26 · US-30 · AC-01-1 · AC-26-1, BR-N-07 · 47 · 51 · 52 · 55, LC-17 (`retire_plan`), frontend-components 1절 배치, P-10
  - 신규 `crates/winder-ui/src/crumbs.rs` (breadcrumb 폭 맞춤 · 앞 구간 접기, 마지막 구간 항상 표시), `keys.rs` (가상 키 + 수정 키 → `KeyChord`, 포커스 → `KeyContext`, X1 · X2)
  - 수정 `layout.rs` (명령 모음 줄 · pane 머리 줄 (이동 버튼 · 주소창 · 검색창) 배치), `nav.rs` (`retire_plan(retired, cap)`, `BrowserSlot` 교체 상태 확장), `ids.rs` (새 창 클래스 · 컨트롤 ID), `lib.rs`
  - 수정 `crates/winder-ui/Cargo.toml`: dev-dependency `proptest = "1.12.0"` (승인 2026-12-08T09:09:08Z, `Cargo.lock` 에 이미 있음)
- [x] **Step N17: 기본 보기 확장 · 교체 보기 해제** - 대상: US-03 · US-10 · US-12 · US-30 · AC-03-1 ~ 4 · AC-10-1 · AC-10-3 · AC-12-1 · AC-12-2 · AC-12-3 · AC-30-2 · AC-30-4, BR-N-04 · 19 ~ 22 · 27 ~ 30 · 37 ~ 39 · 47 · 50, LC-17, NFR-08
  - 수정 `crates/winder-ui/src/win/explorer.rs`: 보기 상태 저장 끔 옵션, 보기 생성 때 pane `ViewState` 적용 · 없는 열 대체, 사용자 조작 직후 되읽기 (`ViewReadBack`), 보기 필터 (`name_matches`, `guard_callback`), 기본 동작 가로채기 (단일 선택 zip → 이동), `EnumDone` 연결 · 다시 연결, 항목 선택 (`SelectItem`), 새로 고침
  - 수정 `win/app.rs`: 교체 보기 해제 순서 (`WM_APP_RETIRE`, 메시지 1회에 1개, 이벤트 수신 해제 → 파괴 → 참조 해제, 단계별 QPC · Warn 로그)
- [x] **Step N18: 폴더 트리** - 대상: US-02 · AC-02-1 ~ 3 (AC-02-4 기초), BR-N-41 ~ 44, 상류 수정 (3)
  - 수정 `crates/winder-ui/src/win/tree.rs`: 루트 = 즐겨찾기 (빠른 액세스) · 내 PC 확인 (Windows "홈" 노드가 보이면 수정, AC-02-1), 폴더만 · 파일 겸 폴더 (zip) 제외 (실측 확인), 숨김 · 보호된 시스템 = 표시 옵션, 표시 옵션 변경 때 루트 다시 구성, 따라가기 (내 PC 아래 앞부분 차례로 펼침 · 세대 · 못 찾으면 선택 해제), 대기 중 트리 클릭 = 취소
- [x] **Step N19: 주소창 · 검색창 · 이동 버튼 · 명령 모음 · 상태 표시줄** - 대상: US-01 · US-03 · US-10 · US-11 · AC-01-1 ~ 3 · AC-01-5 · AC-03-1 ~ 4 · AC-10-1 · AC-10-4 · AC-11-1 · AC-11-3, BR-N-06 ~ 10 · 14 · 17 · 22 · 23 · 28 · 29 · 31 · 34 · 35 · 46 · 61 · 62, frontend-components 2절, NFR-15
  - 신규 `crates/winder-ui/src/win/address.rs` (AddressBar · BreadcrumbStrip · CrumbMenu · CompletionList, 표시 · 편집 모드, 100ms 타이머), `win/search_box.rs` (SearchBox, 150ms 타이머, Enter · Esc), `win/nav_buttons.rs` (NavButtons · HistoryMenu, 새로 고침 ↔ 중지)
  - 수정 `win/toolbar.rs` (U1 툴바를 명령 모음으로 확장: 보기 8종 · 정렬 · 그룹 · 표시 드롭다운, debug 칼럼뷰 시험 · 검증 메뉴는 debug 에만 유지. 새 파일 만들지 않음), `win/status.rs` (BR-N-61), `win/mod.rs` (창 클래스 등록), `win/app.rs` (배치 · 상태 반영 · 효과 실행)
- [x] **Step N20: 입력 · 창 수준 연동** - 대상: US-01 · US-26 · US-30 · AC-01-5 · AC-26-1 · AC-30-3, BR-N-16 · 48 · 51 ~ 55 · 62, LC-19 · LC-22 (갱신 계기) · LC-23
  - 수정 `win/app.rs`: 메시지 루프 키 처리 (`keys` → `Keymap::resolve` → `Command`, 없으면 U1 가속키 경로), 마우스 X1 · X2, F6 순환, Ctrl+N (`LaunchNewWindow` → shell `launch_new_window`), Ctrl+W, `WM_DEVICECHANGE` (500ms 묶음 → 드라이브 종류 갱신 · 확인 작업), `WM_SETTINGCHANGE` (100ms 묶음 → 표시 옵션 읽기), 첫 프레임 뒤 지연 단계 (드라이브 종류 · 셸 변경 알림 등록 · 표시 옵션)
  - 신규 `win/watcher.rs`: 창당 셸 변경 알림 1개 (바탕 화면 루트, 하위 포함, 폴더 수준 이벤트), PIDL 복사 후 잠금 해제, 500ms 묶음, `affects` · `renamed_location` (core) → `LocationVanished` · `LocationRenamed`
- [x] **Step N21: UI 문자열 이관 · 한글 리터럴 검사** - 대상: US-27 · AC-27-4 · AC-27-5, BR-N-57 ~ 60, LC-21
  - 수정 (사용자에게 보이는 문구 → `StrKey`): `crates/winder-ui/src/win/app.rs` · `banner.rs` · `column.rs` · `explorer.rs` · `mod.rs` (패닉 안내) · `status.rs` · `toolbar.rs` · `tree.rs`, `crates/winder-app/src/main.rs` (시작 실패 안내) · `launch.rs` · `measure.rs` (사용자 출력만)
  - 신규 `crates/winder-core/tests/ui_strings.rs`: 4 crate `src` 를 토큰 분석 (일반 · raw · 바이트 문자열, 문자 리터럴, 주석) 해 문자열 리터럴 안 한글 검사
  - 검사 제외 (⚠ 사용자 확인 필요, 7절): 문자열 표 파일, `tests/` · `#[cfg(test)]` 모듈, 주석, 로그 매크로 (`log_error!` · `log_warn!` · `log_info!` · `log_debug!` · `log_at!`) 인수, `AppError` 진단 문맥 인수 (로그 · 오류 요약용), debug 전용 개발 도구 (`winder-app/src/verify/`, `winder-shell/src/probe.rs`, `winder-ui/src/win/probe.rs`, core `verify.rs`)
- [x] **Step N22: ui 시험 · 요약** - 대상: US-01 · 26 · 30 · AC-01-1 · AC-26-1, P-10, BR-N-07 · 47 · 51 · 52
  - 신규 `crates/winder-ui/tests/crumbs.rs` (폭별 접기 · 마지막 구간 표시), `tests/keys.rs` (키 변환 · 맥락), `tests/nav_prop.rs` (P-10 `retire_plan`)
  - 수정 `tests/nav.rs` (교체 4회 → 가장 오래된 것 해제, 늦은 이벤트), `tests/layout.rs` (새 줄 배치), `tests/ids.rs` (새 ID 고유성)
  - 문서 → `aidlc-docs/construction/navigation/code/ui-summary.md`

## 5. Phase D - 진입점 · 측정 · 도구 (`winder-app`, `tools`)

- [x] **Step N23: 폴더 측정 모드** - 대상: US-03 · US-10 · US-33 · AC-03-5 · AC-10-3 · AC-33-2, NFR-02 · 03 · 04 · 06 (zip), LC-20
  - 수정 `crates/winder-app/src/launch.rs` (`--measure-folder <경로>`, `--measure-scenario <navigate | idle | filter | complete | zip>`, 기존 `--measure-out` · `--measure-idle` 재사용), `measure.rs` (`FolderObserver` 구현 · 시나리오 실행 · CSV 1줄)
  - 수정 `crates/winder-ui/src/win/app.rs` (`FolderObserver` 연결점, 측정 중에만 5ms 타이머 (항목 수 · 그릴 창 남음), LC-20 측정 지점)
- [x] **Step N24: 도구 스크립트 · 소스 검사** - 대상: US-33 · AC-33-4 · AC-34-4 (회귀), NFR-02 · 04 · 13 · 17
  - 신규 `tools/measure-folder.ps1`: `%TEMP%\winder-measure\` 에 시험 폴더 (빈 파일 1만 개 · 1천 개) · 시험 zip 2종 (항목 1만 개 · 1GB 파일 1개, Windows 기본 압축) 생성 → 시나리오별 10회 → 중앙값 · 최소 · 최대 → 판정 (종료 코드 0 · 1 · 2) → 시험 파일 삭제
  - 수정 `tools/check.ps1`: 작업 스레드 모듈 규칙 대상 API 추가 (`ISearchFolderItemFactory`, `IQueryParserManager`, `CSearchManager` · `ISearchManager`, `ParseDisplayName` · `EnumObjects`), 레지스트리 쓰기 API (`RegSetValueExW` · `RegCreateKeyExW` · `RegDeleteValueW` · `RegDeleteKeyW` 등) 는 `winder-shell/src/registry.rs` 에만
- [x] **Step N25: 검증 메뉴 확장 (debug)** ⚠ - 대상: US-30 · AC-30-1 ~ 4, BR-N-45 ~ 47, NFR-04 (교체 보기 3개 · 해제 비용) · NFR-06 · NFR-07 · NFR-08
  - 수정 `crates/winder-app/src/verify/screen.rs` (TV-07 확장: 응답 없는 문서용 주소로 이동 → 다른 폴더 4회 → 4번째 강제 해제 시간 · 보기당 메모리 · `ResponsivenessProbe`, 해석 중 기본 보기 안 이동 = 해석 취소 (미결 2)), `verify/system.rs` (Ctrl+N 3회 → 프로세스 3개 · 위치 · 1개 종료 후 나머지 유지), `crates/winder-ui/src/win/probe.rs` (새 COM 콜백 패닉 주입 debug 전용, NFR-08)
  - ⚠ TV-07 은 U1 과 같이 문서용 주소 (`192.0.2.0/24`) 로 연결을 시도함 (실행 직전 사용자에게 알림). Ctrl+N 시험 창은 시험이 닫음
  - 결정 지점: 강제 해제 1회 > 50ms 면 FD Q12-B (상한 없음 + 3개 초과 배너) 로 바꾸고 BR-N-47 · 이 계획 수정 승인 요청
- [x] **Step N26: 필터 측정 · 조건부 대안 (LC-16)** - 대상: US-10 · AC-10-3, BR-N-30, NFR-03 (필터)
  - `measure-folder.ps1 -Scenario filter` 실행 → 필터 판정 호출 스레드 · 필터 변경 1회당 UI 스레드 시간 기록
  - 기준 초과 (UI 스레드 · 1만 항목 · 50ms 초과) 일 때만: 수정 `shell_tasks.rs` (`FilterNames` 열거), `state.rs` (`Filter(pane)` 제출 · `FilterSetReady`), `win/explorer.rs` (집합 조회 + 새 항목 직접 판정), 시험 추가 (`winder-core/tests/filter.rs` · `state.rs`). 미발동이면 측정값만 기록하고 체크

## 6. Phase E - 검사 · 문서 · 검증

- [x] **Step N27: 빌드 · 검사 확인** - 대상: US-33 · AC-33-4, NFR-17. `cargo build --workspace` (debug · release), `tools/check.ps1` 통과 (한글 리터럴 검사 · 단축키 중복 · 문자열 전수 포함), GitHub Actions CI 통과 확인 (push 는 사용자 요청 시)
- [x] **Step N28: README** - 대상: US-01 · 03 · 10 · 11 · 26 (문서). 수정 `README.md`: 주소창 입력 형식 (환경 변수 · `shell:` · 상대 경로, 실행하지 않음), 자동 완성 = 로컬 경로만, 기본 단축키 표, 이름 필터 · 색인 검색, 숨긴 항목 · 파일 확장명 토글 = Windows 전역 설정 (탐색기와 함께 바뀜), `tools/measure-folder.ps1` 사용법
- [x] **Step N29: 진입점 · 도구 요약** - 대상: US-33 (문서) → `aidlc-docs/construction/navigation/code/app-summary.md` (측정 모드 · 도구 · 검사 규칙 · 측정 결과 요약)
- [x] **Step N30: U2 검증 보고서** ⚠ - 대상: U2 전체 AC (8절), NFR-01 ~ 08 · 12 · 13 · 15 · 16 → `aidlc-docs/construction/navigation/verification-report.md` (U1 M25 와 같은 형식)
  - 측정: NFR-01 회귀 (`measure-startup.ps1`), NFR-02 (`navigate`), NFR-03 (필터 · 입력 지연 · Ctrl+N), NFR-04 (1) 1천 항목 유휴 · (2) 교체 보기 3개, NFR-06 (TV-07 확장 · zip), NFR-07 (Ctrl+N 3회), NFR-08 (패닉 주입)
  - ⚠ 표시 옵션 쓰기 왕복 1회 (사용자에게 알린 뒤, 원래 값 복원 확인)
  - 사용자 확인 목록 (눈 · 실제 입력): AC-01-1 · 2 · 3 · 5, AC-02-1 · 2 · 3, AC-03-1 ~ 4, AC-10-1 · 4, AC-11-1 ~ 3, AC-12-1 ~ 3, AC-30-1 · 2 · 3 (USB 가 있으면), AC-26-1 (U2 키), AC-27-4, NFR-15 (배율), 접근성 (키보드만 · 내레이터 주소창 · 검색창 읽기), 네트워크 경로에서 자동 완성 목록이 뜨지 않음 (매핑 드라이브가 있으면)

## 7. 사용자 확인이 필요한 항목

| 항목 | 내용 | 계획의 기본 처리 |
| --- | --- | --- |
| 표시 옵션 쓰기 (N13 · N14 · N30) | 숨긴 항목 · 파일 확장명 쓰기는 Windows 전역 설정을 바꿈 (탐색기 · 파일 대화상자 함께) | 자동 시험은 읽기만. 쓰기 왕복은 N30 에서 알린 뒤 1회, 원래 값 복원 |
| 한글 리터럴 검사 제외 범위 (N21) | U1 코드에 진단 · 로그 · debug 검증 문구가 많음 (`AppError` 문맥, `verify/`, `probe`) | 사용자에게 보이는 문구만 Strings 로 옮기고, 진단 문맥 · 로그 · debug 개발 도구는 검사에서 제외 |
| TV-07 확장 (N25) | 문서용 주소로 연결 시도 (U1 과 같음) | 실행 직전 알림 |
| Windows Search 꺼짐 상태 | 서비스 중지는 관리자 권한 필요 | 생성 실패 주입 시험 (N14) 으로만 확인, 실제 서비스 중지 확인은 하지 않음 |
| 폴더 트리 루트 (N18) | U1 트리 루트 표기 ("홈 + 내 PC") 가 AC-02-1 과 다를 수 있음 | 화면에서 Windows "홈" 이 보이면 즐겨찾기 (빠른 액세스) 로 고침 |

## 8. 스토리 · AC 추적

| AC | Step |
| --- | --- |
| AC-01-1 | N1, N4, N16, N19, N22, N30 |
| AC-01-2 | N2, N4, N11, N14, N19, N30 |
| AC-01-3 | N2, N4, N11, N14, N19, N30 |
| AC-01-4 | N1, N3, N4, N8, N9 |
| AC-01-5 | N4, N6, N19, N20, N30 |
| AC-02-1 | N5, N18, N30 |
| AC-02-2 | N5, N18, N30 |
| AC-02-3 | N5, N18, N30 |
| AC-02-4 (U5, 기초만) | N18 (따라가기) |
| AC-03-1 | N3, N5, N17, N19, N30 |
| AC-03-2 | N3, N5, N17, N19, N30 |
| AC-03-3 | N3, N5, N17, N19, N30 |
| AC-03-4 | N3, N5, N13, N14, N17, N19, N30 |
| AC-03-5 | N23, N24, N30 |
| AC-10-1 | N3, N5, N17, N19, N30 |
| AC-10-2 | N3, N8, N9 |
| AC-10-3 | N17, N23, N26, N30 |
| AC-10-4 | N3, N5, N19, N30 |
| AC-11-1 | N3, N4, N12, N14, N19, N30 |
| AC-11-2 | N12, N14, N30 |
| AC-11-3 | N3, N4, N19, N30 |
| AC-12-1 | N4, N17, N30 |
| AC-12-2 | N17, N30 |
| AC-12-3 | N4, N17, N30 |
| AC-30-1 | N4, N25, N30 |
| AC-30-2 | N4, N17, N25, N30 |
| AC-30-3 | N3, N4, N11, N14, N20, N30 |
| AC-30-4 | N17, N25, N30 |
| AC-26-1 (U2) | N6, N13, N16, N20, N22, N30 |
| AC-26-2 (U2) | N6, N8 |
| AC-27-4 | N7, N21, N30 |
| AC-27-5 | N7, N8, N21, N27 |
| AC-33-2 (회귀) | N23, N30 |
| AC-33-4 (회귀) | N24, N27 |

- 범위 밖 (배정대로 제외): AC-02-4 완성 (U5), AC-26-3 · AC-27-1 ~ 3 (U6)

## 9. 예상 규모

- 30 Step (Phase A 10, B 5, C 7, D 4, E 4)
- 신규 소스 18개: core 9 (`address` · `history` · `view` · `filter` · `search` · `watch` · `keymap` · `strings/mod` · `strings/ko`), shell 2 (`search` · `display`), ui 6 (`crumbs` · `keys` · `win/address` · `win/search_box` · `win/nav_buttons` · `win/watcher`), tools 1 (`measure-folder.ps1`)
- 수정 소스 약 30개: core (`task` · `state` · `lib` · `startup` · `os` · `recycle` · `hotkey`), shell (`shell_tasks` · `pidl` · `system` · `lib` · `Cargo.toml`), ui (`layout` · `nav` · `ids` · `lib` · `Cargo.toml` · `win/app` · `win/explorer` · `win/tree` · `win/toolbar` · `win/status` · `win/banner` · `win/column` · `win/mod` · `win/probe`), app (`main` · `launch` · `measure` · `verify/screen` · `verify/system`), `tools/check.ps1`, `README.md`
- 시험: 신규 19개 (core 예시 8 + 속성 5 + `ui_strings`, shell 2, ui 3), 수정 약 10개 (core `state` · `task` · `common/mod` · `startup` · `recycle` · `hotkey`, shell `shell_tasks` · `system`, ui `nav` · `layout` · `ids`)
- 문서 5개: `navigation/code/` 요약 4개 (core · shell · ui · app) + `navigation/verification-report.md`
- 조건부: N26 대안 구현 (발동 시 shell · core · ui 수정 3개 + 시험 2개)

## 10. Build and Test 로 넘기는 항목

| 항목 | 이유 |
| --- | --- |
| NFR-01 재부팅 직후 콜드 스타트 1회 | U1 과 같음 (N30 은 캐시가 따뜻한 상태) |
| 폴더 트리 클릭 자동 시험 | 게시한 마우스 메시지로는 트리 선택이 바뀌지 않음 (U1) → UI Automation 또는 실제 입력 |
| USB 분리 (AC-30-3) | N30 에서 USB 가 없으면 Build and Test 에서 실제 장치로 |
| 실제 매핑 네트워크 드라이브 | 이 PC 에 매핑 드라이브가 없으면 원격 드라이브 판정 · 자동 완성 미표시를 실제 장치로 확인 |
| 색인된 사용자 폴더 실검색 · 색인 없는 위치 실검색 | N30 은 시험 폴더 기준, 실제 사용자 폴더 · 큰 범위 검색 시간은 Build and Test 에서 기록 |
| 표시 옵션 쓰기 왕복 재확인 | N30 1회 이후 회귀 확인 |
| U1 에서 넘긴 항목 | U1 계획 7절 그대로 (실행 단축키 실제 키 입력 · 관리자 창 · 로그온 자동 시작) |

## 11. 점검 (Code Generation 계획 CG-1 ~ CG-3)

| 항목 | 결과 |
| --- | --- |
| CG-1 Step 마다 대상 스토리 · AC | 통과: N1 ~ N30 모두 "대상" 에 스토리 (문서 Step 은 대상 스토리) 와 AC · BR 기재. U2 AC 34개 (AC-02-4 는 기초만) 가 모두 8절 표에서 1개 이상 Step 에 있음 |
| CG-2 코드 경로 | 통과: 코드 · 도구 경로는 모두 `crates/` · `tools/` · `README.md` (workspace 루트 기준), `aidlc-docs/` 에는 문서만 (요약 4개 · 검증 보고서) |
| CG-3 단위 시험 Step | 통과: N8 (core 예시), N9 (core 속성), N14 (shell), N22 (ui 예시 · 속성), N21 (한글 리터럴 검사), N26 (조건부 추가 시험) |

## 승인 기록

- 2026-12-08T09:21:56Z 사용자 승인: 계획 전체 + 실행 전 결정 5건 모두 추천값 (1 표시 옵션 = 자동 시험 읽기만 · N30 사전 안내 후 왕복 1회, 2 한글 문자열 검사 제외 범위 = 추천안 (AI 판단 위임), 3 TV-07 확장 실행 직전 안내, 4 검색 서비스 꺼짐 = 모의 시험, 5 트리 루트 N18 확인)
- 실행 방식 (사용자 요청 "병렬로 구현"): Phase A (core) 와 Phase B (shell) + N24 도구를 별도 git worktree 에서 병렬 실행 후 병합, 이후 Phase C · D · E. 각 Phase 경계에서 build · `tools/check.ps1` 통과 확인
