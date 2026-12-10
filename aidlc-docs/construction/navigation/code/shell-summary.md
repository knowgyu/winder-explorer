# 시스템 연동 계층 요약 - U2 navigation (`winder-shell`)

- 계획 Step N11 ~ N15 결과 + N24 의 도구 부분 (`aidlc-docs/construction/plans/navigation-code-generation-plan.md` 3절 Phase B, 5절 N24)
- 진행 방식: Phase A (`winder-core` N1 ~ N10) 와 별도 git worktree 에서 병렬 진행 (계획 승인 기록 "병렬로 구현"). 이 브랜치에는 core 의 새 타입 (`ResolveRequest` · `ResolvedTarget` · `Description` · `DriveKinds` · `SearchSpec` · `DisplayOptions` 등) 이 없으므로 `winder-core` 는 바꾸지 않고, 새 shell 함수는 shell 지역 타입 · 기존 core 타입 (`Location` · `ItemId` · `Item`) · 일반 데이터만 돌려줌. core 타입으로의 연결은 Phase C (4절 표)
- 기준: business-rules (BR-N-01 ~ 04 · 06 ~ 09 · 25 · 26 · 31 ~ 33 · 48 · 54 · 62), nfr-design (LC-15 · 18 · 22 · 23, 패턴 1 · 4절), tech-stack-decisions 2 · 4절, U1 `foundation/code/shell-summary.md`
- `unsafe` 는 이 crate 안 셸 · COM 호출 경계에만, 블록마다 `// SAFETY:` 주석 (U1 규칙 그대로). 작업 스레드 API 는 `check:worker-module` 모듈 (`shell_tasks.rs` · `search.rs`) 에만

## 1. 모듈 (수정 · 신규)

| 모듈 | 구분 | 주요 타입 · 함수 | 내용 | Step | 실행 스레드 |
| --- | --- | --- | --- | --- | --- |
| `shell_tasks` (작업 스레드 모듈) | 수정 | `resolve_path(text, base, ctx) -> ResolvedPath`, `ResolvedPath::{Folder, File}` · `into_folder`, `describe` → `PathDescription { crumbs: Vec<CrumbName>, edit_text }`, `list_subfolders(location, include_zip, EnumOptions, ctx)`, `find_existing_ancestor`, `drive_types` → `[DriveType; 26]`, `DriveType::from_win32` | 기준 위치 해석 · 파일 결과 · 다른 스킴 거부, 위치 설명, 하위 폴더, 존재하는 상위, 드라이브 종류 | N11 | 작업 스레드 |
| `pidl` | 수정 | `segment_ends`, `Pidl::prefixes` · `parent` · `is_desktop` · `display_name` · `to_location` | 구간 끝 위치 · 앞부분 · 상위 (바이트만 해석), 표시 이름 · `Location` 만들기 (작업 스레드 권장 주석 유지) | N11 | 전체 (이름 조회는 작업 스레드) |
| `search` (작업 스레드 모듈, 신규) | 신규 | `prepare_search(query, scope, display_name, ctx) -> PreparedSearch { location, indexed }`, `prepare_search_with` + `SearchSystem { parse, connect_index }`, `parse_query`, `connect_search_manager`, `release_thread_parser`, `crawl_scope_url` | LC-18 SearchPreparer: 검색어 해석 → 검색 결과 위치 → 색인 범위 확인, 단계 사이 취소 | N12 | 작업 스레드 |
| `display` | 신규 | `read_display_options() -> ShellDisplayOptions`, `write_display_option(DisplayToggle, bool)`, `DisplayRestore` (복원 guard), `ShellDisplayOptions::from_bits` | LC-23 의 셸 API 부분 (`SHGetSetSettings`) | N13 | UI 스레드 (짧은 호출) |
| `system` | 수정 | `quote_arg` (순수), `launch_new_window(arg) -> pid` | Ctrl+N 새 프로세스 (`CreateProcessW` + `AllowSetForegroundWindow`) | N13 | UI 스레드 |
| `agent` | 수정 (1줄) | `spawn_process` 를 `pub(crate)` 로 | `launch_new_window` 가 U1 프로세스 시작 함수를 재사용 | N13 | - |
| `task/pool.rs` | 수정 (2줄) | 작업 스레드 끝에서 `search::release_thread_parser()` | 스레드별 검색어 해석기를 COM 해제 전에 놓음 | N12 | 작업 스레드 |
| `lib.rs` | 수정 | `pub mod display; pub mod search;`, 모듈 표 · 작업 스레드 모듈 목록 | | N12 · N13 | - |
| `Cargo.toml` | 수정 | `windows` feature 3개 추가 (6절) | | N12 | - |

## 2. 기능별 동작

### 2.1 경로 해석 (`resolve_path`, BR-N-01 ~ 04, 상류 수정 (1))

1. 앞뒤 공백 제거, 전체를 감싼 큰따옴표 1쌍 제거, 환경 변수 확장 (정의 안 된 변수는 그대로)
2. 분류 (shell 내부 `input_shape`, BR-N-01 순서): `shell:` · `file:` = 셸 이름 해석 1회. 그 밖의 `<scheme>:` (2자 이상) = 해석 · 실행 없이 `Unsupported`. UNC (`\\` · `//`) · 드라이브 (`C:` · `C:x`) = core `path::normalize` (`/` → `\`, `C:x` → `C:\x`) 뒤 셸 이름 해석
3. 상대 경로: `base = Some(위치)` 면 (1) 기준 폴더 안에서 해석 (정규화 뒤 앞쪽 `..` 마다 기준 PIDL 을 한 단계 위로, 남은 부분을 그 셸 폴더의 `ParseDisplayName` 으로, zip 내부 · 가상 폴더 포함. 남은 부분이 없으면 그 폴더 자체) (2) 실패하면 입력 전체를 셸 이름으로 1회 더 (예: `::{GUID}`). `base = None` 이면 U1 그대로 프로세스 현재 폴더 기준 절대화 (명령줄 인수용)
4. 도달성 확인 (U1: 파일 시스템 경로면 속성 읽기), 단계 사이 취소 확인
5. `SFGAO_FOLDER` (zip 포함) = `Folder(Location)`, 그 밖 = `File { parent: 상위 Location, item: 절대 PIDL }` (실행 없음)

- `ShellTaskHandler` 의 `TaskKind::ResolvePath(String)` 는 U1 의미 그대로 (`base = None`, `into_folder` 로 파일 = `Unsupported`)
- 호출부 최소 수정 (동작 같음): `crates/winder-ui/src/win/app.rs` 트리 루트 해석, `crates/winder-app/src/verify/runner.rs` `Runner::resolve`, `crates/winder-shell/tests/recycle.rs` 모두 `resolve_path(text, None, ctx).and_then(ResolvedPath::into_folder)`

### 2.2 위치 설명 · 하위 폴더 · 상위 찾기 · 드라이브 종류

| 함수 | 동작 | 근거 |
| --- | --- | --- |
| `describe` | 구간 = 바탕 화면 루트를 뺀 앞부분 PIDL (짧은 것부터, 마지막 = 위치 자신), 이름 = 표시 이름 (실패하면 파싱 이름). 위치가 바탕 화면이면 1구간. 편집 문자열 = 파싱 이름이 `X:\` · `\\` 모양이면 그것 (zip 내부 포함), 아니면 마지막 구간 표시 이름 ("내 PC" 등). 구간마다 취소 확인 | BR-N-06 · 07 |
| `list_subfolders` | 폴더 (`SFGAO_FOLDER`) 만. 파일 겸 폴더 (`SFGAO_STREAM`, zip) 는 `include_zip` 일 때만 (그때만 `SHCONTF_NONFOLDERS` 도 열거). 숨김 = `EnumOptions.include_hidden`. 항목은 U1 `describe_child` 로 만듦 (Phase A 의 `Item.file_name` 이 그대로 반영됨). 정렬 없음 (이름순은 core · 화면 계층). 항목마다 취소 확인 | BR-N-08 · 09 |
| `find_existing_ancestor` | 가까운 상위부터: 파일 시스템 경로면 속성 읽기, 없으면 (zip 내부 · 가상) 셸 폴더로 열리는지. 가장 바깥 파일 시스템 앞부분 (드라이브 · 공유 루트) 보다 위 (내 PC · 네트워크) 로는 가지 않고 `Location::ThisPc`. 위치 자신은 확인 안 함 | BR-N-48, AC-30-3 |
| `drive_types` | `GetLogicalDrives` 에 없는 문자 = `Unknown`, 있는 문자만 `GetDriveTypeW`: 고정 · RAM = `Local`, 이동식 · CD = `Removable`, 원격 = `Remote`, 그 밖 = `Unknown`. 문자마다 취소 확인 | BR-N-62, LC-22 |

### 2.3 색인 검색 준비 (`search`, LC-18)

1. 검색어 해석: 작업 스레드마다 처음 검색할 때 `IQueryParserManager::CreateLoadedParser("SystemIndex", 사용자 UI 언어)` + `InitializeOptions(자연어 구문 끔, 자동 와일드카드 켬)` 로 만든 해석기를 `thread_local` 에 보관 → `Parse` → `GetQuery` → `Resolve` (상대 날짜 = 지금 시각). 해석기 생성 · 해석이 실패하면 이름 포함 조건 (`System.ItemNameDisplay` `COP_VALUE_CONTAINS`) 으로 대신 (검색은 진행)
2. 검색 결과 위치: `ISearchFolderItemFactory` (표시 이름 = 호출 측이 준 문자열, 범위 = `scope` 1개 + 하위, 조건) → `GetIDList` → `Location::Item { id, name: display_name }`
3. 색인 범위: `scope` 에 파일 시스템 경로가 있을 때만 `CSearchManager` (로컬 서버) → `GetCatalog("SystemIndex")` → `GetCrawlScopeManager` → `IncludedInCrawlScope("file:///<경로>\")`. 연결 실패 (서비스 꺼짐) · 확인 실패 = `indexed = false` (Debug 로그 1줄, 검색은 진행). 파일 시스템 경로가 없는 범위 (내 PC 등) = 확인 생략, `indexed = true`
4. 시작 전 · 각 단계 뒤 취소 확인 (취소 = `Cancelled`)

- 스레드별 해석기 해제: `task/pool.rs` 작업 스레드가 COM 해제 전에 `release_thread_parser()`. 그래도 남은 개체는 TLS 정리 때 `Release` 없이 버림 (COM 해제 뒤 `Release` 방지)
- `SearchSystem { parse, connect_index }` = 시험이 생성 실패를 주입하는 자리 (실제 = `SearchSystem::windows()`)

### 2.4 표시 옵션 · 새 창 (N13)

| 함수 | 동작 |
| --- | --- |
| `read_display_options` | `SHGetSetSettings(SSF_SHOWALLOBJECTS \| SSF_SHOWEXTENSIONS \| SSF_SHOWSUPERHIDDEN, 읽기)` → `SHELLSTATE` 첫 비트 필드 0 · 1 · 15번 비트 |
| `write_display_option` | 마스크 1개 (`SSF_SHOWALLOBJECTS` 또는 `SSF_SHOWEXTENSIONS`) 로 그 필드만 쓰기. 레지스트리 직접 쓰기 없음. 주의: Windows 전역 설정 변경: 지금은 어디서도 부르지 않음 (자동 시험 · 실행 경로 모두). N30 에서 사용자에게 알린 뒤 1회 |
| `DisplayRestore` | `capture()` 때 읽어 둔 값과 버릴 때 (패닉 unwind 포함) 값이 다른 토글만 원래대로 쓰기 |
| `quote_arg` | 항상 큰따옴표로 감쌈, 안쪽 `"` = `\"`, `"` 앞 · 끝의 역슬래시 = 두 배 (`C:\` → `"C:\\"`) |
| `launch_new_window(arg)` | 명령줄 = `quote_arg(exe)` + (`arg` 가 있으면 ` ` + `quote_arg(arg)`), U1 `agent::spawn_process` (핸들 상속 없음) → `AllowSetForegroundWindow(pid)` → pid 반환 |

## 3. 업무 규칙 · AC · LC 대응

| ID | 구현 | 시험 (파일: 시험) |
| --- | --- | --- |
| BR-N-01 · 02 · AC-01-2 | `resolve_path` (정리 · 확장 · 분류 · 다른 스킴 거부 · 정규화 · 셸 해석), `input_shape` | lib: `input_shapes_follow_br_n_01_order`, `cleaning_strips_one_pair_of_quotes_and_spaces`, shell_tasks: `files_missing_paths_and_bad_ids_are_rejected`, `relative_paths_resolve_against_the_base_location` |
| BR-N-03 | `resolve_path(.., Some(base), ..)` 기준 폴더 해석 · 전체 이름 1회 | shell_tasks: `relative_paths_resolve_against_the_base_location` (`sub` · `sub/deeper` · `.` · `..` · `..\<이름>\sub` · 내 PC 셸 이름 대체) |
| BR-N-04 · AC-01-3 | `ResolvedPath::File { parent, item }`, 실패 = 오류 (현재 위치 유지는 core · 화면) | shell_tasks: 파일 결과 · 없는 경로 · 빈 입력 |
| BR-N-06 · 07 | `describe`, `Pidl::prefixes` | lib: `segments_prefixes_and_parent_follow_the_cb_chain`, `path_shape_and_drive_type_mapping`, shell_tasks: `descriptions_and_subfolders_come_from_the_shell` |
| BR-N-08 · 09 | `list_subfolders` (zip · 숨김 선택) | shell_tasks: `descriptions_and_subfolders_come_from_the_shell` |
| BR-N-25 · 26 · AC-03-4 (읽기) | `display` | lib: `bits_follow_the_shellstate_field_order`, display: `display_options_are_read_without_changing_them` (탐색기 저장 값과 비교, 읽기만), `a_write_round_trip_restores_the_original_values` (`#[ignore]`, N30) |
| BR-N-31 · 32 · AC-11-1 | `search::prepare_search` | search: `a_search_location_is_created_for_a_test_folder` |
| BR-N-33 · AC-11-2 | `indexed = false` (연결 · 확인 실패) | search: `a_failed_index_service_or_parser_still_prepares_the_search` (생성 실패 주입) |
| NFR-06 (검색 단계 취소) | `prepare_search_with` 단계 사이 확인 | search: `cancellation_is_checked_between_steps` |
| BR-N-48 · AC-30-3 | `find_existing_ancestor` | shell_tasks: `the_nearest_existing_ancestor_is_found_after_deletion` (시험 폴더 삭제 후) |
| BR-N-54 · NFR-07 · AC-26-1 (Ctrl+N 부분) | `system::launch_new_window`, `quote_arg` | system: `new_window_arguments_are_quoted_as_one_argument` (실행은 N25 · N30) |
| BR-N-62 · LC-22 | `drive_types` | system: `drive_type_table_marks_the_system_drive_local_and_missing_letters_unknown` |
| BR-F-34 · NFR-06 (새 작업 취소) | 새 작업 모두 취소 확인 | shell_tasks: `new_worker_tasks_stop_when_cancelled` |
| NFR-08 | 새 셸 호출은 모두 `AppResult` (HRESULT → `Shell(hr)`), 콜백 없음 (콜백 경계는 Phase C) | 위 시험 전체 |
| NFR-13 | 검색 = 로컬 COM, 표시 옵션 = `SHGetSetSettings` 만, 레지스트리 쓰기 없음 | `tools/check.ps1` 소스 검사 (5절) |
| AC-33-4 | `search.rs` = `check:worker-module`, 새 해석 · 열거 · 검색 API 는 작업 스레드 모듈에만 | `tools/check.ps1` |

## 4. shell → core 연결 지점 (Phase C 가 할 일)

병합 뒤 core (Phase A) 의 새 `TaskKind` · `TaskOutcome` · `Command` · `Effect` 에 아래처럼 연결한다. 이 브랜치의 `ShellTaskHandler::run` 은 U1 `TaskKind` 만 처리한다 (Phase A N4 가 새 `TaskKind` 를 `Unsupported` 로 받는 줄을 같은 함수에 넣으므로 병합 때 이 함수는 충돌 예상, 두 쪽 변경을 합치면 됨).

| shell (이 브랜치) | core (Phase A) | 연결 위치 · 메모 |
| --- | --- | --- |
| `resolve_path(&req.text, req.base.as_ref(), ctx)` → `ResolvedPath` | `TaskKind::ResolvePath(ResolveRequest { text, base })` → `TaskOutcome::Resolved(ResolvedTarget)` | `ShellTaskHandler::run`. `Folder(l)` → `ResolvedTarget::Folder(l)`, `File { parent, item }` → `ResolvedTarget::File { parent, item }`. 지금의 `base = None` + `into_folder` 줄을 바꿈 |
| `describe(location, ctx)` → `PathDescription { crumbs: Vec<CrumbName { id, name }>, edit_text }` | `TaskKind::Describe(Location)` → `TaskOutcome::Described(Description { crumbs: Vec<Crumb { id, name }>, edit_text })` | 필드 1:1 |
| `list_subfolders(location, include_zip, EnumOptions { include_hidden }, ctx)` → `Vec<Item>` | `TaskKind::ListSubfolders { of, include_zip }` → `TaskOutcome::Subfolders(Vec<Item>)` | `of = ResolveRequest` (자동 완성) 면 먼저 `resolve_path(..)?.into_folder()?` 로 위치를 얻어 열거. `include_hidden` = 표시 옵션 (`WindowState.display.show_hidden`) 을 작업에 넘길 방법이 필요 (`TaskKind` 인수 추가 또는 `ShellTaskHandler` 옵션 갱신). 이름순 정렬은 core (`completion_candidates`) · 화면 (구간 메뉴) |
| `find_existing_ancestor(location, ctx)` → `Location` | `TaskKind::FindExistingAncestor(Location)` → `TaskOutcome::Ancestor(Location)` | 1:1 |
| `drive_types(ctx)` → `[DriveType; 26]` (`Local` · `Removable` · `Remote` · `Unknown`) | `TaskKind::DriveKinds` → `TaskOutcome::DriveKinds(DriveKinds)` → `Command::DriveKindsChanged` | 변형 4개 1:1 (core `DriveKind`) |
| `search::prepare_search(&spec.query, &spec.scope, display_name, ctx)` → `PreparedSearch { location, indexed }` | `TaskKind::CreateSearch(SearchSpec { query, scope })` → `TaskOutcome::SearchReady { location, indexed }` | `display_name` = core 문자열 표 (N7) 의 "검색 결과: {0}" 를 핸들러가 `text_with` 로 만들어 넘김 (shell 에 한글 문자열 리터럴을 두지 않으려고 인수로 받음, N21 검사 대비) |
| `display::read_display_options()` → `ShellDisplayOptions { show_hidden, show_extensions, show_protected_os }` | `DisplayOptions` (같은 필드) → `Command::DisplayOptionsChanged` | 첫 프레임 뒤 1회 + `WM_SETTINGCHANGE` 100ms 묶음 (N20) |
| `display::write_display_option(DisplayToggle, bool)` | `Effect::WriteDisplayOption(DisplayOption, bool)` | `Hidden` ↔ `Hidden`, `Extensions` ↔ `Extensions`. 주의: N30 전에는 사용자 확인 없이 부르지 않음 |
| `system::launch_new_window(arg.as_deref())` | `Effect::LaunchNewWindow(Option<String>)` | 인수 = `Pidl::parsing_name` (UI 스레드 1회, BR-N-54) |
| shell 내부 `input_shape` | core `address::classify` | 병합 뒤 core 함수로 바꿀 수 있음. 차이 가능성: shell 은 다른 스킴 이름에 RFC 문자 (영문자 · 숫자 · `+` · `-` · `.`) 를 허용해 `ms-settings:` 도 거부 (BR-N-01 의 "영문자 2자 이상" 보다 넓음, 실행 형식 입력을 더 안전하게 거부) |
| `pidl::segment_ends` · `Pidl::prefixes` · `Pidl::parent` | core `ItemId::segments` · `prefixes` · `parent` (N1) | 같은 SHITEMID 해석. shell 은 `Pidl` (COM 메모리) 을 바로 다루려고 따로 둠 |
| `Item.file_name` (N1) | core `Item` | `list_subfolders` 는 U1 `describe_child` 를 그대로 써서 `Item { .. }` 를 새로 만들지 않음 → Phase A 의 `describe_child` 수정이 자동 반영 |

## 5. 도구 (N24 의 도구 부분)

| 파일 | 변경 | 내용 |
| --- | --- | --- |
| `tools/check.ps1` | 수정 | (1) 작업 스레드 모듈 규칙 대상 API 추가: `SearchFolderItemFactory` (CLSID, `ISearchFolderItemFactory` 는 U1 에 있음), `IQueryParserManager` · `QueryParserManager`, `CSearchManager`, `ISearchManager`, `ParseDisplayName` (`winder-ui` · `winder-app` 0건, shell 은 `check:worker-module` 모듈만) (2) 레지스트리 쓰기 API (`RegSetValue*` · `RegSetKeyValue*` · `RegCreateKey*` · `RegDeleteValue*` · `RegDeleteKey*` · `RegDeleteTree*` · `RegCopyTree*` · `RegRestoreKey*` · `RegReplaceKey*` · `RegSaveKey*` · `RegRenameKey*` · `RegLoadKey*` · `RegUnLoadKey*`, `SHSetValue*` · `SHDeleteKey*` · `SHDeleteEmptyKey*` · `SHDeleteValue*` · `SHRegSetUSValue*` · `SHRegWriteUSValue*` · `SHCopyKey*`) 는 `crates/winder-shell/src/registry.rs` 에만 (모든 crate 의 `src` · `tests`). 이 규칙만 주석 줄 (`//`) 을 보지 않음 (core `hotkey.rs` 문서 주석에 `RegSetValueExW` 언급) |
| `tools/measure-folder.ps1` | 신규 | `%TEMP%\winder-measure\` 에 시험 파일 생성 (빈 파일 1만 개 · 1천 개, 빈 하위 폴더 1천 개, zip 2종 = 1만 항목 · 1GB 파일 1개, `System.IO.Compression.ZipFile`) → 시나리오마다 `winder.exe --measure-folder <경로> --measure-scenario <이름> --measure-out <csv> [--measure-idle <초>]` 를 N회 (기본 10, idle 1회) → 중앙값 · 최소 · 최대 → 판정 → 시험 파일 삭제. 종료 코드 0 · 1 · 2 (U1 `measure-startup.ps1` 과 같음) |

`measure-folder.ps1` 이 기대하는 앱 쪽 약속 (Phase D N23 이 맞출 것, 스크립트 도움말에도 있음):

| 항목 | 내용 |
| --- | --- |
| 명령줄 | `--measure-folder <경로>` `--measure-scenario <navigate \| idle \| filter \| complete \| zip>` `--measure-out <csv>` (`--measure-idle <초>` 는 idle 만). 시나리오를 마치면 CSV 1줄을 덧붙이고 창을 닫음 (종료 코드 0) |
| 시나리오 · 폴더 | navigate · filter = `files-10000`, complete = `dirs-1000` (빈 하위 폴더 1천 개, 로컬 자동 완성), zip = `zip-10000.zip` · `zip-1gb.zip` (각각 N회), idle = `files-1000` |
| CSV 열 | 공통 `scenario`, `profile` (release · debug), `folder`, `ui_max_ms`, `pws_mb`, `private_mb`. navigate · zip: `items_painted_ms` (판정), `enum_done_ms` (판정, navigate), `items_first_ms` · `nav_complete_ms` (참고). filter: `filter_painted_ms` (판정, 마지막 입력 기준, 지연 150ms 포함), `filter_applied_ms` (참고). complete: `completion_shown_ms` (판정, 지연 100ms 포함). idle: `idle_pws_mb` (판정), `idle_private_mb`. 시간 ms · 메모리 MB, 소수점 `.` |
| 판정 | 처음 `-WarmupRuns` (기본 1) 회는 기록만. navigate: `items_painted_ms` 중앙값 ≤ 200, `enum_done_ms` 중앙값 ≤ 1000. filter: `filter_painted_ms` 중앙값 ≤ 350. complete: `completion_shown_ms` 중앙값 ≤ 300. idle: `idle_pws_mb` ≤ 100. 모든 시나리오: `ui_max_ms` 최대 ≤ 50. 판정 열이 없으면 종료 코드 2 |
| 보조 옵션 | `-CheckFixtures` (exe 실행 없이 시험 파일 생성 · 삭제만 확인), `-KeepFiles`, `-Build`, `-Exe`, `-Out`, `-PauseMs` |

- 이 브랜치에서 확인한 것: 스크립트 구문 분석 오류 0, `-CheckFixtures` 실행 (생성 19.9 s: 하위 폴더 1천 · 파일 1천 · 파일 1만 · zip 1.0 MB · zip 1,079.9 MB, 삭제 확인), exe 없음 = 종료 코드 2. 측정 실행 자체는 앱의 `--measure-folder` (Phase D) 가 생긴 뒤 (N26 · N30)

## 6. 시험

| 파일 | 수 | 내용 | 결과 (2026-12-08, 이 PC) |
| --- | --- | --- | --- |
| `src` 단위 시험 | 14 (+6) | U1 8 + PIDL 구간 · 앞부분 · 상위, 입력 분류 · 따옴표 정리, 경로 모양 · 드라이브 종류 대응, `SHELLSTATE` 비트, 크롤 범위 URL | 통과 |
| `tests/shell_tasks.rs` | 8 (+4) | U1 4 (파일 = `File` 결과로 수정, 다른 스킴 거부 추가) + 기준 위치 상대 경로 · 대체 해석 · `file:` · `/` · zip, 위치 설명 · 하위 폴더 (zip · 숨김), 상위 찾기 (삭제 후), 새 작업 취소 | 통과 (16회 반복 통과) |
| `tests/search.rs` | 3 (신규) | 시험 폴더 범위 검색 위치 · 해석기 재사용 · 내 PC 범위 · 빈 검색어, 서비스 연결 · 해석기 생성 실패 주입, 단계 사이 취소 3가지 | 통과 (반복 통과) |
| `tests/display.rs` | 1 (+1 `#[ignore]`) | 읽기 2회 같음 · 탐색기 저장 값 (`Hidden` · `HideFileExt` · `ShowSuperHidden`, 읽기만) 과 일치. 쓰기 왕복은 `#[ignore]` + `DisplayRestore` (N30) | 통과 |
| `tests/system.rs` | 5 (+2) | 드라이브 종류 표 (시스템 드라이브 = `Local`, 없는 문자 = `Unknown`, 취소), `quote_arg` 예시 8개 | 통과 |
| `tests/recycle.rs` | 2 (+1 `#[ignore]`) | 호출부만 수정 (`resolve_path(.., None, ..)`) | 통과 |
| 그 밖 U1 시험 | 변경 없음 | agent 4 · boundary 5 · logger 6 · registry 1 · task_runner 9 | 통과 |

- shell 합계: 58 통과 (U1 42 → +16), `#[ignore]` 2 (휴지통 왕복 U1, 표시 옵션 쓰기 왕복 N30)
- `tools/check.ps1` 전체 (fmt · clippy `-D warnings` · `cargo test --workspace` · 소스 검사) 통과

시험이 사용자 환경을 바꾸지 않게 한 방법:

- 파일: `%TEMP%\winder-shell-<pid>-<n>` · `winder-search-<pid>-<n>` 아래만 만들고 끝나면 지움 (숨김 속성은 시험 폴더 안 하위 폴더에만)
- 표시 옵션: 자동 시험은 읽기만 (`SHGetSetSettings` 읽기 + HKCU 탐색기 값 읽기). 쓰기 왕복은 `#[ignore]` 로만 두고 실행하지 않음
- 색인 검색: 검색 결과 위치만 만들고 검색은 실행하지 않음. 실제 색인 확인 결과 (`indexed`) 는 값을 따지지 않음 (서비스 상태 무관), 서비스 꺼짐 = 생성 실패 주입
- 새 창: 프로세스를 실행하지 않음 (인수 따옴표 규칙만). 네트워크 · 레지스트리 쓰기 없음

## 7. 설계 판단 (문서가 열어 둔 부분)

| 주제 | 판단 | 이유 |
| --- | --- | --- |
| 기준 위치 없는 해석 | `base = None` = U1 그대로 (프로세스 현재 폴더 기준) | 명령줄 인수 (BR-F-06) 는 셸 현재 폴더 기준이 맞고, U1 호출부 동작을 바꾸지 않음. 주소창은 Phase C 가 항상 `Some(pane 위치)` 를 넘김 (BR-N-03) |
| 상대 경로의 `..` | 정규화 (`normalize`, 가운데 `..` 정리) 뒤 앞쪽 `..` 은 PIDL 바이트로 한 단계씩 올라감 | 셸 폴더의 `ParseDisplayName` 은 `..` 를 보장하지 않음. PIDL 기준이라 zip 내부 · 가상 폴더에서도 같은 방식 |
| 다른 스킴 판정 | 영문자로 시작 + 영문자 · 숫자 · `+` · `-` · `.`, 2자 이상 + `:` | `ms-settings:` 같은 실행형 URI 도 해석 없이 거부 (주소창은 실행하지 않음, 설계 4절). 드라이브 (`C:`) 는 1자라 겹치지 않음 |
| 파일 결과의 위치 이름 | 상위 = 표시 이름 (실패하면 파싱 이름) | `Location.name` 은 표시용 |
| 하위 폴더 zip 판정 | `SFGAO_FOLDER` + `SFGAO_STREAM` = 파일 겸 폴더. zip 을 뺄 때는 `SHCONTF_FOLDERS` 만 열거 | 열거자에 따라 zip 이 파일 쪽으로 나와 속성으로 거르는 방식이 안전. zip 을 빼면 파일 열거 비용 없음 |
| 상위 찾기 범위 | 파일 시스템 앞부분 중 가장 바깥 (드라이브 · 공유 루트) 보다 위로 가지 않고 내 PC. 가상 앞부분 (zip 내부 등) 은 셸 폴더로 열리는지로 확인 | BR-N-48 "드라이브 · 공유 루트까지 없으면 내 PC". 응답 없는 서버 · 네트워크 루트로 이동하지 않음 |
| 드라이브 종류 상수 | `DRIVE_*` 값을 모듈 상수로 (WinBase.h 값) | 상수 7개 때문에 `Win32_System_WindowsProgramming` feature 를 켜지 않음 |
| CD/DVD | `Removable` | 이동식 매체 (빠지면 사라짐), 네트워크 아님 (자동 완성 허용) |
| 검색어 해석 실패 | 이름 포함 조건으로 대신 | 계획 · 설계에 없는 추가. 해석기를 만들 수 없는 환경 (색인 구성 손상 등) 에서도 BR-N-33 "검색은 그대로 진행" 을 지키려고 |
| 파일 시스템 밖 검색 범위 | 색인 확인 생략, `indexed = true` (배너 없음) | 설계 LC-18 "범위가 파일 시스템 경로가 아니면 색인 확인 생략". 내 PC 범위는 Windows 가 색인 범위를 정하므로 경고하지 않음 |
| 크롤 범위 URL | `file:///<경로>\` (폴더라 끝 `\`) | 색인 범위 규칙 형식 (`file:///C:\Users\*`) 과 같은 모양 |
| 해석기 수명 | `thread_local` + 작업 스레드 끝에서 명시 해제, TLS 정리 때는 `Release` 없이 버림 | COM 해제 뒤 `Release` 는 해제된 DLL 호출 위험. 정상 경로는 `pool.rs` 해제 |
| 검색 결과 이름 | 호출 측 인수 | 사용자 문구는 core 문자열 표 (N7 · N21) 에서 와야 함 |
| 표시 옵션 비트 | shlobj.h `SHELLSTATE` 선언 순서 (0 = 숨긴 항목, 1 = 확장명, 15 = 보호된 시스템 파일) | `windows` crate 는 비트 필드를 `_bitfield1` 정수로만 줌. 시험에서 탐색기 저장 값과 비교해 확인 |
| 새 창 프로세스 시작 | U1 `agent::spawn_process` 를 `pub(crate)` 로 재사용 | 같은 `CreateProcessW` 코드 중복 방지 |
| U1 아이콘 시험 | 첫 조회에서 빠진 항목을 1회 다시 조회 | 이 브랜치에서 같은 프로세스의 셸 시험이 8개로 늘자 `a.txt` 첫 `SHGetFileInfoW` 가 가끔 (약 25%) 실패, 바로 다시 조회하면 성공 (실측). 빠진 아이콘 = 기본 아이콘 (BR-F-72) 이라 제품 동작은 그대로 |

## 8. 의존성 · 빌드

| 항목 | 내용 |
| --- | --- |
| 새 crate | 없음 |
| 추가 `windows` feature (`winder-shell`) | `Win32_System_Search`, `Win32_System_Search_Common` (tech-stack-decisions 2절), `Win32_Globalization` (`GetUserDefaultUILanguage`: 검색어 해석기 언어 = 시스템 UI 언어, 설계 "시스템 언어 기준" 을 지키려고 추가. tech-stack-decisions 표에는 없던 feature) |
| core 변경 | 없음 (Phase A 담당) |
| shell 밖 수정 | `crates/winder-ui/src/win/app.rs` (트리 루트 해석 1곳), `crates/winder-app/src/verify/runner.rs` (`Runner::resolve`) |

## 9. 남은 항목 · 한계

- core 타입 연결 (4절) 과 실제 기준 위치 전달은 Phase C. 그 전까지 새 함수는 시험에서만 쓰임
- 표시 옵션 쓰기 왕복: N30 에서 사용자에게 알린 뒤 `cargo test -p winder-shell --test display -- --ignored` 1회 (원래 값 복원 확인)
- 실제 검색 실행 · 결과 열거 · 색인된 사용자 폴더 실검색 · Windows Search 실제 중지 상태는 자동 시험 안 함 (생성 실패 주입만). N30 · Build and Test
- 네트워크 경로 (UNC 해석 · 원격 드라이브 종류 · 공유 루트 위 상위 찾기) 는 자동 시험 안 함 (네트워크 접근 금지). 매핑 드라이브가 있으면 Build and Test
- zip 내부 위치의 설명 (`C:\x\a.zip\b` 편집 문자열) · 상위 찾기는 자동 시험 안 함 (빈 zip 은 내부 폴더 없음). N30 화면 확인
- `measure-folder.ps1` 측정 실행은 Phase D (`--measure-folder`) 이후. CSV 열 이름은 5절 약속대로 Phase D 가 맞추거나, 바꾸면 스크립트를 함께 수정
- `include_hidden` 을 하위 폴더 작업에 넘기는 방법은 Phase C 에서 결정 (4절)
