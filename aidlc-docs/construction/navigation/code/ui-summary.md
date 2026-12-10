# winder-ui 코드 요약 (U2 navigation)

- U2 Phase C 는 두 갈래로 병렬 구현 후 병합 (2026-12-08): 1부 = 보기 · 트리 · 작업 연결 (N16 retire_plan · N17 · N18), 2부 = 입력 · 단축키 · 문자열 (N16 crumbs · keys · N19 ~ N21). 병합 뒤 `tools/check.ps1` 통과 (시험 458 통과 · 0 실패 · 2 무시), debug exe 명령줄 경로 시작 확인

---

# 1부. 보기 · 트리 · 작업 연결


- 계획 Phase C 중 이 브랜치 (`u2-ui-view`) 담당분: N16 의 `retire_plan` 부분 + `proptest` dev-dependency, N17 (기본 보기 확장 · 교체 보기 해제), N18 (폴더 트리), N22 의 이 부분 시험, shell → core 작업 연결 (`shell-summary.md` 4절 표). 입력 부분 (crumbs · keys, 주소창 · 검색창 · 이동 버튼 · 명령 모음 · 상태 표시줄, N19 · N20 · N21) 은 `u2-ui-input` 브랜치. 두 요약은 나중에 `ui-summary.md` 로 합침
- 기준: business-rules BR-N-19 ~ 22 · 27 ~ 30 · 37 · 41 ~ 44 · 47 · 50, nfr-design LC-17 · LC-20 (`enum_done` 지점) · 패턴 1절 (새 COM 콜백 경계), U1 `foundation/code/ui-summary.md`
- `unsafe` 는 `win` 모듈 (창 · COM 경계) 에만, 블록마다 `// SAFETY:` (U1 규칙 그대로). 새 crate 없음

## 1. 파일 (수정 · 신규)

| 파일 | 구분 | 내용 | Step |
| --- | --- | --- | --- |
| `crates/winder-ui/src/nav.rs` | 수정 | `RETIRED_BROWSER_CAP` (3), `RetiredBrowser`, `retire_plan(retired, cap)` (순수, P-10), `BrowserSlot` 교체 시각 보관 (`install_at` · `retired` · `retire_plan`), `merge_read_back` (되읽기 병합, BR-N-20 · 21), `PathRelation` · `path_relation` (트리 따라가기 경로 관계, BR-N-42) | N16 · N17 · N18 |
| `crates/winder-ui/Cargo.toml` | 수정 | dev-dependency `proptest = "1.12.0"` (승인 2026-12-08T09:09:08Z), `windows` feature `Win32_System_SystemServices` 1개 추가 (`SFGAO_*`: zip 판정 · 트리 거르개) | N16 · N17 |
| `crates/winder-ui/src/win/explorer.rs` | 수정 | 보기 상태 적용 · 되읽기, 이름 필터 (`NameFilter`: `IFolderFilter`), site + 호스트 콜백 (`BrowserSite`: `IServiceProvider` · `ICommDlgBrowser` · `ICommDlgBrowser2`), 폴더 보기 이벤트 (`ViewEvents`: `DShellFolderViewEvents`), 항목 선택 · 새로 고침, 해제 단계 시간 (`ReleaseTiming`, `release_timed`) | N17 |
| `crates/winder-ui/src/win/tree.rs` | 수정 | 즐겨찾기 루트 변경, 항목 거르개 (`TreeFilter`: `IShellItemFilter`), 표시 옵션별 열거 · 루트 다시 구성 (`set_display`), 따라가기 (`follow` · `tree_changed` · `cancel_follow` · `waiting`) | N18 |
| `crates/winder-ui/src/win/app.rs` | 수정 | 효과 실행 (`ApplyView` · `ApplyFilter` · `SelectItem` · `RefreshView` · `SyncTree`), 새 보기 이벤트 처리, 교체 보기 상한 해제 (`WM_APP_RETIRE`), 트리 따라가기 재시도 타이머, 명령줄 경로 순서 수정 (4절) | N17 · N18 |
| `crates/winder-ui/src/win/mod.rs` | 수정 | `WM_APP_RETIRE`, `UiEvent::TreeExpanded`, `BrowserEvent::{EnumDone, ViewChanged, OpenFolder}` | N17 · N18 |
| `crates/winder-ui/src/win/probe.rs` | 수정 | `UiSnapshot` 필드 4개 (5절) | N17 |
| `crates/winder-ui/src/lib.rs` | 수정 | 모듈 표 설명만 | - |
| `crates/winder-shell/src/shell_tasks.rs` | 수정 | `ShellTaskHandler::run` 의 `Unsupported` 줄 → 새 작업 6종 연결 (2절), `list_target_subfolders` · `filter_names` · `DriveType::to_core` 신규, `resolve_path` 도달성 확인을 드라이브 · UNC 경로일 때만 (3절) | 연결 · N18 |
| `crates/winder-shell/tests/shell_tasks.rs` | 수정 | 시험 2개 추가 (6절) | N22 |
| `crates/winder-ui/tests/nav.rs` | 수정 | 시험 7개 추가 (6절) | N22 |
| `crates/winder-ui/tests/nav_prop.rs` | 신규 | P-10 속성 시험 2개 | N22 |

- `strings/ko.rs` 변경 없음: 이 부분에 새 사용자 문구 없음 (검색 결과 화면 이름은 기존 `StrKey::SearchResultsTitle`, 트리 루트 이름은 Windows 표시 이름). 한글 리터럴은 로그 매크로 · `AppError` 문맥 · `guard` 이름 인수에만 (N21 검사 제외 범위)

## 2. shell → core 작업 연결 (`ShellTaskHandler::run`)

| `TaskKind` | 실행 | `TaskOutcome` |
| --- | --- | --- |
| `Describe(location)` | `describe` | `Described(Description { crumbs: Crumb {id, name}, edit_text })` (필드 1:1) |
| `ListSubfolders { of, include_zip }` | `list_target_subfolders`: `ListTarget::Location` = 그대로, `ListTarget::Path(ResolveRequest)` = `resolve_path(text, base)` → `into_folder` 뒤 `list_subfolders` | `Subfolders(Vec<Item>)` (정렬 없음) |
| `CreateSearch(spec)` | `search::prepare_search(query, scope, text_with(SearchResultsTitle, [query]))` | `SearchReady { location, indexed }` |
| `FindExistingAncestor(location)` | `find_existing_ancestor` | `Ancestor(location)` |
| `DriveKinds` | `drive_types` → `DriveType::to_core` 로 26칸 `DriveKinds::set` | `DriveKinds(table)` |
| `FilterNames { location, text }` | `filter_names`: `enumerate` 묶음을 보내지 않고 모아 `FilterSet::compute` (LC-16, N26 실측으로 활성: core `filter_changed` 가 비어 있지 않은 필터마다 제출, 도착하면 `ApplyFilter`) | `FilterSet(set)` |

- 숨김 항목 (shell-summary 4절의 열린 문제): `ListSubfolders` · `FilterNames` 는 실행할 때 Windows 표시 옵션 (`display::read_display_options().show_hidden`, 짧은 셸 호출) 을 읽어 `include_hidden` 에 반영 (core `TaskKind` 변경 없음, BR-N-26 "다음 열거부터 반영")
- 취소 · 실패는 기존 규칙 그대로 (`Cancelled` · `Failed`)

## 3. 기본 보기 확장 (N17)

| 항목 | 구현 | 근거 |
| --- | --- | --- |
| 보기 상태 저장 끔 | `SetOptions(EBO_NOBORDER \| EBO_NOPERSISTVIEWSTATE)` | BR-N-19 |
| 새 폴더 보기에 pane 값 적용 | `OnViewCreated` (첫 그리기 전, UI 스레드) 에서 `IFolderView2` 에 보기 모드 · 아이콘 크기 (`SetViewModeAndIconSize`) · 정렬 (`SetSortColumns`) · 그룹 (`SetGroupBy`, 없음 = `PKEY_Null`). 처음 보기 모드는 `FOLDERSETTINGS` 로도 지정 | BR-N-19 · 22 |
| 열이 없으면 대체 | `ViewState::for_folder` + `IColumnManager::GetColumns(CM_ENUM_ALL)` (이름 밖 기준이 있을 때만 읽음), pane 값은 그대로 | BR-N-20 |
| `ApplyView` | 다음 보기용 값 갱신 + `SetFolderSettings` + 지금 보기에 즉시 적용 | BR-N-22, AC-03-1 |
| 되읽기 | 계기 = 폴더 보기 이벤트 `ViewModeChanged` · `SortDone` · `IconSizeChanged` + `ICommDlgBrowser2::Notify(CDB2N_CONTEXTMENU_DONE)` (빈 공간 · 항목 메뉴 닫힘: 분류 방법 포함). 읽은 값이 마지막 적용값과 다를 때만, 달라진 항목 (모드 · 정렬 · 그룹) 만 pane 값에 반영 (`merge_read_back`) → `Command::ViewReadBack` | BR-N-21, AC-03-2 · 3 |
| 이름 필터 | `IFolderFilterSite::SetFilter(NameFilter)` (생성 때 1회). `ShouldShow` (실제 판정 경로, 기본 보기 → ExplorerBrowser → 이 필터, UI 스레드, 필터 변경 1회당 1만 항목에서 약 2만 회) = LC-16 통과 집합이 있으면 자식 PIDL 첫 구간으로 집합 조회, 처음 보는 항목만 비교 이름 (폴더 안 파싱 이름에 경로 문자가 없으면 파일 이름, 아니면 표시 이름) 으로 core `name_matches`. 호스트 `GetViewFlags` 가 0 이어야 불림 (`CDB2GVF_NOINCLUDEITEM` 이면 0회, N26 실측). 필터는 적용한 폴더 PIDL 에서만 (다른 폴더 = 거르지 않음: 바이트 비교 후 다르면 `ILIsEqual` 1회, 결과 기억). `ApplyFilter` 는 이 폴더에서 보이는 항목이 바뀔 수 있을 때만 `IShellView::Refresh` | BR-N-27 ~ 29, AC-10-1 · 4 |
| zip 기본 동작 가로채기 | site (`IObjectWithSite::SetSite`, 초기화 전) 의 `QueryService(SID_SExplorerBrowserFrame = IID_ICommDlgBrowser)` → `ICommDlgBrowser::OnDefaultCommand`: 선택 1개 + `SFGAO_FOLDER` + 이름 (`FILESYSPATH` 또는 `PARENTRELATIVEPARSING`) 이 `.zip` (대소문자 무시) 이면 `BrowserEvent::OpenFolder` → `NavigateRequested` 후 `S_OK`, 그 밖 `S_FALSE` (기본 동작). `GetViewFlags` = 0 (항목 판정을 묻게 둠 = 위 `ShouldShow` 가 불리는 조건). 호스트 `IncludeObject` = 항상 `S_OK` (U2 실측 호출 0회, 판정 없음) | BR-N-37, AC-12-1 |
| `EnumDone` | 폴더 보기 자동화 개체 (`GetItemObject(SVGIO_BACKGROUND)`) 의 연결점 `DShellFolderViewEvents` 에 `ViewEvents` 연결, 폴더 보기가 바뀔 때마다 끊고 다시 연결. `DISPID_FILELISTENUMDONE` → `BrowserEvent::EnumDone { at }` | LC-20, NFR-02 |
| `SelectItem` | `IShellView::SelectItem(ILFindLastID(pidl), SELECT \| DESELECTOTHERS \| ENSUREVISIBLE \| FOCUSED)`. 실패했거나 열거 전이면 기억해 `EnumDone` 때 1회 더 (새 폴더 보기가 생기면 버림) | BR-N-04, AC-01-3 |
| `RefreshView` | 지금 폴더 보기 `IShellView::Refresh` (필터 · 보기 상태 유지) | BR-N-50 |
| 콜백 경계 | 새 진입점 (`OnViewCreated`, `ShouldShow`, `QueryService`, `OnDefaultCommand`, `Notify`, `Invoke`) 모두 `guard_callback`. `IncludeObject` · `OnStateChange` · `GetViewFlags` · `GetDefaultMenuText` 는 상수만 돌려줌 (본문 없음, 경계 불필요) | NFR-08 |
| 연결 상태 보관 | COM 이벤트 개체는 `Send + Sync` 가 필요해 UI 스레드 전용 상태 (`ViewLink`: 적용값 · 연결점 · 선택 대기) 는 `thread_local` 목록에 (pane, 보기 번호) 로 두고 콜백이 찾는다 | - |

교체된 보기 해제 (BR-N-47, LC-17):

| 단계 | 구현 |
| --- | --- |
| 교체 | U1 `replace_browser` 그대로 + 새 보기에 pane 보기 상태 적용, Warn 1줄 (pane, 새 보기 번호, 교체 시간, 교체 보기 수, 개인 작업 집합) 뒤 `WM_APP_RETIRE` (wparam = pane) |
| 상한 확인 | `WM_APP_RETIRE` → `BrowserSlot::retire_plan(3)` → 가장 오래된 1개 해제, 더 남으면 다시 `WM_APP_RETIRE` (메시지 1회에 1개) |
| 해제 순서 | `ExplorerHost::release_timed`: 이벤트 수신 해제 (`Unadvise` · 폴더 보기 연결점 · `SetFilter(None)` · `SetSite(None)`) → `Destroy` → 참조 해제 (drop), 단계별 시간 |
| 로그 | 해제마다 Warn 1줄: 까닭 (이전 이동 완료 · 실패 = U1 즉시 해제, 상한 초과), 단계별 ms · 합계, 남은 교체 보기 수, 개인 작업 집합 |

- 강제 해제 실측 (50ms 기준, Q12-B 결정 지점) 은 응답 없는 주소 연결이 필요해 이 단계에서 하지 않음 (네트워크 금지). N25 (TV-07 확장) 에서 위 Warn 줄의 `합계` 로 판정

## 4. 폴더 트리 (N18) · 그 밖

| 항목 | 구현 · 실측 (2026-12-08, 이 PC) | 근거 |
| --- | --- | --- |
| 루트 | U1 의 즐겨찾기 `shell:::{679f85cb-...}` 는 Windows 11 표시 이름 "홈" (Shell.Application 실측: `{679f85cb}` · `{f874310e}` 모두 "홈") 이라 AC-02-1 에 어긋남 → Frequent Places Folder `shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}` (같은 고정 · 자주 쓰는 폴더 11개, 표시 이름 "자주 사용하는 폴더") 로 변경. 실행 로그: 루트 = '자주 사용하는 폴더' + '내 PC' | BR-N-41, AC-02-1 |
| 해석 수정 | 이 폴더는 `SFGAO_FILESYSTEM` 이지만 경로가 `::{CLSID}` 라 U1 도달성 확인 (`metadata`) 이 실패 → `resolve_path` 의 도달성 확인을 드라이브 · UNC 경로일 때만 (shell `is_path_shaped`) | - |
| 폴더만 | 열거 플래그 `SHCONTF_FOLDERS` (+ 표시 옵션: 숨김 = `INCLUDEHIDDEN`, 보호된 시스템 = `INCLUDESUPERHIDDEN`). 파일 겸 폴더 (`SFGAO_STREAM`, zip) 는 `TreeFilter::IncludeItem` 이 뺌, `GetEnumFlagsForItem` = 같은 플래그 (`E_NOTIMPL` 이면 하위를 열거하지 않음, 실측) | BR-N-41 |
| 표시 옵션 | 트리를 만들 때 Windows 표시 옵션을 직접 읽음 (`display::read_display_options`). `SyncTree` 실행 때 `WindowState.display` 가 지난번과 달라졌으면 루트 다시 구성 (`RemoveAllRoots` → 즐겨찾기 · 내 PC) 후 따라가기 | BR-N-26 · 41 |
| 따라가기 | 대상 위치에 드라이브 경로가 있으면 경로로 (내 PC → 경로의 상위인 자식 노드 → ...), 없으면 PIDL 앞부분이 내 PC 로 시작할 때만 PIDL 로. 다음 노드가 없으면 지금 노드를 펼치고 (`SetItemState(EXPANDED)`, 비동기) 선택 해제한 채 `OnAfterExpand` · `OnItemAdded` (대기 중 1회만 알림) + 200ms 재시도 타이머로 다시 찾음. 끝 = `SetItemState(SELECTED)` + `EnsureItemVisible`. 새 `SyncTree` · 사용자 트리 선택 = 이전 따라가기 버림 | BR-N-42 · 44 |
| 사용자 폴더 아래 | 셸은 `%USERPROFILE%` 아래 경로를 바탕 화면 → 사용자 폴더 (`knowgyu`) 쪽 PIDL 로 줌 (실측) → PIDL 앞부분만 보면 모두 선택 해제. 그래서 드라이브 경로가 있으면 경로로 찾음 (실측: `Desktop\Hynix` 6단계 선택) | BR-N-42 (해석) |
| 펼침 거절 | 자식이 아주 많은 폴더 (System32 · `%TEMP%`) 는 `SetItemState(EXPANDED)` 를 받아도 펼쳐지지 않음 (8 s 관찰, 거르개 · 플래그와 무관). 안쪽 `SysTreeView32` 에 `TVM_EXPAND` 를 보내면 펼쳐지지만 UI 스레드 440 ~ 600 ms 멈춤 (NFR-03 위반) 이라 쓰지 않음 → 1 s 안에 펼침 상태가 안 되면 선택 해제로 둠. 전체 대기 상한 10 s | BR-N-42 "못 찾으면 선택 해제", NFR-03 |
| 실행 확인 | `C:\Windows\Boot\EFI` 5단계 · `C:\Windows` 3단계 · `Desktop\Hynix` 6단계 선택, `System32\drivers\etc` · `%TEMP%\...` 는 위 거절로 선택 해제, zip 안 (`a\x.zip`) 선택 해제 | AC-02-2 (사용자 확인은 N30) |
| zip 실행 확인 | UI Automation 으로 목록 항목 `x` (zip) Invoke → 제목 "Winder - x", 항목 `note` (zip 안). 폴더 `b` Invoke → "Winder - b" (기본 동작 그대로) | AC-12-1 |
| 명령줄 경로 (범위 밖 수정) | 시작 때 `OpenPathRequested` 를 바로 처리하면 우편함에 먼저 들어 있던 첫 보기 (내 PC) 의 이동 시작 · 완료 이벤트가 그 뒤에 처리되며 "해석 결과가 아닌 이동" (BR-N-45) 으로 해석을 취소 → 명령줄 경로가 열리지 않음 (Phase A 병합 상태에서 실측). `create_inner` 에서 명령을 우편함 뒤로 보내도록 수정 (1곳) | BR-F-06, BR-N-45 |

## 5. 다른 부분이 알아야 할 것

| 대상 | 내용 |
| --- | --- |
| Phase D (`--measure-folder`, LC-20) | `EnumDone` 지점 = `app.rs` `on_enum_done(inner, pane, at)` (`at` = 콜백 시각 `Instant`). `FolderObserver` 연결은 여기서. 상태 요약에도 누적 |
| `UiSnapshot` 새 필드 | `enum_done: u64` (활성 pane `EnumDone` 누적 수), `enum_done_at: Option<Instant>`, `view_filter: String` (지금 기본 보기에 건 필터), `tree_following: bool` (트리가 펼침 대기 중) |
| 새 창 메시지 · 타이머 번호 | `WM_APP_RETIRE = WM_APP_MAILBOX + 20`, `TIMER_TREE_FOLLOW = 40` (200ms, 대기 중에만). `on_timer` 의 `TIMER_TREE_FOLLOW` 줄은 `id >= TIMER_NAV_SLOW_FIRST` 줄보다 앞에 있어야 함 |
| 입력 부분 (N19 · N20) | `execute` 의 `WriteDisplayOption` · `LaunchNewWindow` 줄은 비워 둠 (그쪽 담당). 첫 프레임 뒤 표시 옵션 읽기 (`DisplayOptionsChanged`) 가 오면 `SyncTree` 경로로 트리 루트가 필요할 때만 다시 구성됨. 칼럼뷰 · 명령 모음에서 보기를 바꾸면 `ApplyView` 로 바로 반영 |
| `app.rs` 병합 지점 | 새 코드는 파일 끝 "기본 보기 · 트리 효과 (U2 N17 · N18)" 절에 모음. 그 밖 수정 = `Inner.wiring` 필드 1개 · 초기화 1줄, `create_inner` 의 보기 · 트리 생성 인수와 명령줄 경로 3줄, `main_message` 의 `WM_APP_RETIRE` 갈래, `on_timer` 갈래, `handle_event` · `on_browser_event` · `on_retired_browser_event` 갈래, `replace_browser` 끝 로그, `on_tree_selection` (따라가기 취소), `execute` 의 5개 효과 줄, `render_once` 의 U1 트리 동기화 호출 제거 (효과로 대체), `publish_snapshot` 의 `fill_view_snapshot` 호출, `teardown` 타이머 1줄 |
| 공유 임시 폴더 | 두 브랜치 작업이 같은 scratchpad 를 써서 시험 스크립트 이름이 겹칠 수 있음 (이 작업은 `view-n17\` 아래만 사용) |

## 6. 시험

| 파일 | 수 | 내용 | 결과 |
| --- | --- | --- | --- |
| `winder-ui/tests/nav.rs` | 15 (+7) | 상한 3, 교체 4회 → 가장 오래된 것 해제 · 늦은 이벤트 `Gone`, 먼저 끝난 보기는 계획에서 빠짐, `retire_plan` 순서 (시각 → 번호, 입력 순서 무관), 되읽기: 적용값 그대로면 없음 · 바뀐 항목만 반영 (모드 · 정렬 · 그룹), 경로 관계 (대소문자 · 끝 `\` · 이름 앞부분 · 한글) | 통과 |
| `winder-ui/tests/nav_prop.rs` | 2 (신규) | P-10: 남은 수 ≤ 상한, 해제 대상 = 가장 오래된 것들, 상한 이하 = 빈 계획, 중복 없음 · 넘친 만큼만 / 슬롯 경로: 임의 교체 뒤 계획 적용 → 상한 이하 · 지금 보기 유지 · 해제한 보기 `Gone` | 통과 (proptest 기본 256 사례) |
| `winder-shell/tests/shell_tasks.rs` | 10 (+2) | 처리기 연결 6종 (`Described` 편집 문자열 · 마지막 구간, `Subfolders` zip 제외 · 포함 · 기준 위치 상대 경로 `.`, `Ancestor` (삭제 후), `DriveKinds` 시스템 드라이브 = `Local` · 26칸, `FilterSet` 앞뒤 공백 · 대소문자, `SearchReady`), Frequent Places 해석 | 통과 |

- 작업 공간 전체: 441 통과, 실패 0, `#[ignore]` 2 (U1 휴지통 왕복 · N13 표시 옵션 쓰기 왕복)
- `tools/check.ps1` (fmt · clippy `-D warnings` · test · 소스 검사) 통과
- 화면 확인 (debug exe 짧게 실행 후 닫음, UI Automation · 로그): 4절 실행 확인 줄. 보기 상태 되읽기 · 필터 · 항목 선택은 입력 부분 (명령 모음 · 검색창 · 주소창) 이 없어 이 브랜치에서 실행 확인 못 함 → 병합 뒤 N30

## 7. 남은 항목

- 트리 따라가기: 자식이 아주 많은 폴더 아래는 선택 해제로 끝남 (4절 펼침 거절). 비동기로 펼칠 다른 방법이 있으면 이후 개선 (AC-02-4 U5 와 함께)
- 시작 직후 두 번째 이동에서 `0x0400 (ExplorerBrowserNavigation)` 처리 55 ~ 80 ms Warn (debug 실행). 이 부분 `OnViewCreated` 처리는 0.2 ms (실측) 라 기본 보기 자체 비용. release 측정은 N30
- `IFolderFilter::ShouldShow` 호출 스레드 · 1만 항목 비용 실측은 N26 (LC-16 활성 판단) → 결과 · 남은 NFR-03 위험은 `measure-notes.md` 3절
- 강제 해제 시간 실측 (Q12-B 결정) 은 N25

---

# 2부. 입력 · 단축키 · 문자열


- 범위: 계획 Phase C 중 입력 부분 = Step N16 (순수 모듈 `crumbs` · `keys` 만), N19 (주소창 · 검색창 · 이동 버튼 · 명령 모음 · 상태 표시줄), N20 (키 처리 · 위치 감시 · 장치 변경 · 표시 옵션 · 새 창), N21 (UI 문자열 이관 · 한글 리터럴 검사), N22 의 입력 부분 시험. 작성 2026-12-08
- 작업 방식: git worktree `u2-ui-input` (main 11c5704 기준) 에서 보기 · 트리 부분 (N16 `retire_plan` · `proptest`, N17, N18, shell `shell_tasks.rs` 새 `TaskKind` 연결, 효과 `ApplyView` · `ApplyFilter` · `SelectItem` · `RefreshView` · `SyncTree`) 과 병렬 진행. 병합 후 Phase C 전체 요약 (`ui-summary.md`) 은 이 문서와 보기 · 트리 쪽 요약을 합쳐 만듦
- `unsafe` 는 `win` 모듈 아래에만, 블록마다 `// SAFETY:` (U1 규칙 그대로). 순수 모듈 (`crumbs` · `keys`) 은 Win32 · `unsafe` 없음
- 새 crate · 새 `windows` feature 없음

## 1. 모듈

| 모듈 | 구분 | 주요 타입 · 함수 | 내용 | Step |
| --- | --- | --- | --- | --- |
| `crumbs` | 신규 (순수) | `layout_crumbs`, `hit_test`, `CrumbLayout` · `CrumbSlot` · `Span` · `CrumbHit` | breadcrumb 폭 맞춤: 앞 구간부터 `«` 로 접기, 마지막 구간 항상 표시 (모자라면 이름 폭 축소), 클릭 = `«` · 이름 · `›` · 빈 곳 | N16 |
| `keys` | 신규 (순수) | `chord`, `key_code`, `vk`, `Modifiers`, `Focus` (`View` · `Tree` · `Address{editing}` · `Search` · `Text` · `Other`), `context`, `FOCUS_CYCLE` · `next_focus`, `MouseButton` · `mouse_action`, `KeyCommand` · `action_command` | 가상 키 + 수정 키 → `KeyChord`, 포커스 → `KeyContext`, `KeyAction` → `Command` (활성 pane) · 포커스 이동, X1 · X2, F6 순환 순서 | N16 |
| `win::address` | 신규 | `AddressBar` (`create` · `layout` · `sync` · `begin_edit` · `end_edit` · `edit_key`), `AddressView`, `window_text` · `set_edit_text` · `select_all` · `edit_colors` | 주소창 (C-28): 표시 모드 breadcrumb (GDI, 팔레트 색), 구간 메뉴 · 접힌 구간 메뉴, 편집 모드 (표준 Edit), 100ms 입력 지연, 자동 완성 목록 (소유 팝업 `Winder.CompletionList`) | N19 |
| `win::search_box` | 신규 | `SearchBox` (`create` · `layout` · `focus` · `sync` · `edit_key`), `SearchView` | 검색창 (C-29): 150ms 입력 지연 → `FilterChanged`, Enter → `SearchSubmitted`, Esc → `SearchClosed` · 입력 비움 | N19 |
| `win::nav_buttons` | 신규 | `NavButtons` (`create` · `layout` · `sync` · `buttons` · `width`), `NavView` | 이동 버튼 4개 (자체 그리기, `Segoe Fluent Icons` 글자, 접근성 이름 = 문자열 표), 기록 메뉴 (우클릭 · 메뉴 키) | N19 |
| `win::watcher` | 신규 | `LocationWatcher` (`register` · `read`, `Drop` = 해제), `WM_APP_SHELL_CHANGE` | 창당 셸 변경 알림 1개 (바탕 화면 루트 · 하위 포함 · 폴더 수준 5종 · 새 전달 방식), 잠금 안에서 PIDL 복사만 | N20 |
| `win::toolbar` | 수정 (그 자리 확장) | `Toolbar` (+ `view` · `sort` · `group` · `show`) | U1 툴바 → 명령 모음 [보기] [정렬] [그룹] [표시], 칼럼뷰 시험 · 검증 단추는 debug 에만 | N19 |
| `win::app` | 수정 | 아래 2절 | 배치 · 상태 반영 · 효과 실행 · 키 처리 · 알림 | N19 · N20 |
| `win::explorer` | 수정 (함수 1개) | `ExplorerHost::selected_count` | 상태 표시줄 선택 수 (`SVGIO_SELECTION`) | N19 |
| `layout` | 수정 | `PaneRects.header`, `PANE_HEADER_HEIGHT_DIP` (40) | pane 머리 줄 (영역 맨 위) → 대기 띠 → 내용 | N19 (계획상 N16 의 `layout.rs`) |
| `ids` | 수정 | 아래 6절 | 새 창 클래스 4개 · 컨트롤 ID · 메뉴 ID 범위 | N19 |
| `win::banner` · `win::column` | 수정 | 문구만 | 닫기 단추 · 칼럼뷰 시험 문구 → `StrKey` | N21 |

## 2. `win/app.rs` 변경 위치

병합을 쉽게 하려고 U2 입력 코드는 파일 끝 절 `// ---------- U2 입력 (계획 Step N19 · N20) ----------` 에 모으고, U1 함수에는 한 줄 호출 · 한 갈래만 넣음.

| 위치 (U1 함수) | 넣은 것 |
| --- | --- |
| `use` 목록 | `strings` · `view` · `watch` · `keymap` · `display` · `pidl` · 새 `win` 모듈 · 새 ID · Win32 이름 |
| `Inner` 필드 | `input: RefCell<InputUi>` 1개 (생성 1줄) |
| `register_classes` | `register_input_classes()` |
| `create_inner` | `create_input_widgets(&inner, hwnd, &pane_ids)` (툴바 · 배너 · 상태 표시줄 다음) |
| `class_name` · `on_retired_browser_event` | 로그 전용 한글 리터럴 옆 `check:diagnostic-context` 주석 (N21) |
| `pre_translate` | 0단계 X1 · X2 (`on_x_button`), 1-1단계 `input_key` (칼럼뷰 이름 입력 다음, 기본 보기 가속키 전) |
| `is_our_button` · `focus_stops` | 이동 버튼 Enter = 누름, Tab 순환에 pane 머리 줄 (켜진 이동 버튼 → 주소창 → 검색창 → 내용) |
| `after_first_frame` | `input_after_first_frame` (드라이브 종류 1회 · 표시 옵션 읽기 · 셸 변경 알림 등록) |
| `main_message` | `WM_SETTINGCHANGE` → `schedule_display_read`, 새 갈래 `WM_DEVICECHANGE` · `WM_APP_SHELL_CHANGE` |
| `on_timer` | `id if is_input_timer(id)` 갈래 (pane 대기 타이머 갈래보다 앞) |
| `on_dpi_changed` · `refresh_theme` | `set_input_fonts` |
| `on_toolbar_command` | 보기 · 정렬 · 그룹 · 표시 단추 → `show_command_menu` |
| `show_verify_menu` | 시험용 팔레트 문구 → `StrKey::VerifyTestPalette` |
| `execute` | `WriteDisplayOption` · `LaunchNewWindow` 갈래 (보기 · 트리 효과 5종은 빈 갈래로 남김 = 보기 · 트리 쪽 몫) |
| `render` | 반복 안 `render_input` (U1 `Snapshot` 비교와 별도, 머리 줄은 자체 비교) |
| `update_strip_texts` | 대기 띠 문구 → `StripResolving` · `StripNavigating` |
| `refresh_status` | 본문 교체 (BR-N-61, 3절) + `debug_status_text` |
| `layout` | `layout_input_widgets(inner, &computed.panes, dpi)` |
| `teardown` | `input_teardown` (묶음 타이머 · 셸 변경 알림 해제) |

## 3. 업무 규칙 · AC 대응

| ID | 구현 | 확인 |
| --- | --- | --- |
| BR-N-07 · AC-01-1 | `crumbs::layout_crumbs` (접기 · 마지막 구간 유지), 구간 클릭 = `NavigateRequested`, 위치 표시 전 = 표시 이름 1구간 (`›` 없음) | `tests/crumbs.rs` |
| BR-N-08 | `›` = `CrumbMenuRequested` → "불러오는 중..." 메뉴 → 결과가 오면 `EndMenu` 후 다시 엶, 지금 경로의 다음 구간 = 굵게 (메뉴 기본 항목), 빈 목록 "하위 폴더 없음", 실패 "폴더를 열 수 없습니다", 닫기 = `CrumbMenuClosed` | 코드 (shell `ListSubfolders` 연결 뒤 N30 화면 확인) |
| BR-N-09 · 62 · AC-01-2 | 입력 변경 100ms (`COMPLETION_DELAY`) → `AddressEditChanged`, 후보 = `completion.candidates()` (로컬 판정 · 열거는 core · 작업 스레드), ↓ · ↑ 선택, Tab · 클릭 = 완성 + `\`, Enter = 선택 후보 경로 제출, Esc = 목록 닫기 | 실행 확인 (Ctrl+L → 입력 → `AddressEditChanged` · 드라이브 종류 요청), 목록 표시는 N30 |
| BR-N-10 · 04 · AC-01-3 | 편집 시작 = 빈 곳 클릭 · Enter · Space (표시 모드) · Ctrl+L · Alt+D · F4 → 편집 문자열 전체 선택, Enter = `AddressSubmitted` + 표시 모드 + 기본 보기 포커스, Esc · 포커스 이동 = `AddressEditEnded`, `failed_text` 가 새로 오면 그 입력으로 편집 다시 엶 | 실행 확인 (Ctrl+L → `C:\Windows` → Enter → 이동) |
| BR-N-14 · 17 · 46 · 50 | 이동 버튼 활성 (뒤 · 앞 기록, `up_target`), 대기 중 새로 고침 = 중지 (글자 · 아이콘 · 명령), 우클릭 = 기록 메뉴 20개 → `HistoryJump(±k)` | 실행 확인 (Alt+← · Alt+→ 왕복) |
| BR-N-22 · 23 · 25 · AC-03-1 ~ 4 | 명령 모음 메뉴: 보기 8종 (표준이 아닌 아이콘 크기 = 맨 위 회색 체크), 정렬 4기준 + 오름 · 내림 (다른 열 = 셸 속성 표시 이름 맨 위), 그룹 없음 · 4기준 · 방향, 표시 = 숨긴 항목 · 파일 확장명 (`ToggleDisplayOption`) | 코드 (메뉴 화면은 N30) |
| BR-N-27 · 28 · 31 · 34 · AC-10-1 · AC-11-1 · AC-11-3 | 검색창 150ms (`FILTER_DELAY`) → `FilterChanged`, Enter → `SearchSubmitted`, Esc → `SearchClosed` (검색 결과 · 준비 중) 또는 입력 비움 + `FilterChanged("")`, 상태 쪽 값 (도착 시 필터 해제 · 검색어) 이 바뀔 때만 입력란 갱신 | 실행 확인 (Ctrl+F → 입력 → Esc 로 비움) |
| BR-N-61 | 상태 표시줄: "{n}개 항목" · "검색 결과 {n}개" · "필터: {n}개 표시 (전체 {m}개)", "{n}개 선택", debug = 시작 · 준비 · UI 최대 | 실행 확인 ("122개 항목 · 1개 선택") |
| BR-N-51 · 52 · AC-26-1 (U2) · AC-01-5 | 메시지 루프: 키 → `keys::chord` → 포커스 맥락 (`focus_area`) → `Keymap::resolve` → `action_command` → 명령 · 포커스 이동, 표에 없으면 입력란 키 (주소창 · 검색창 Enter · Esc · ↑ · ↓ · Tab) → U1 경로 (기본 보기 가속키 · Tab 순환). 기본 보기 · 트리 · 칼럼뷰 안 이름 바꾸기 Edit = `Focus::Text` (전역 키만, Backspace 는 입력란) | `tests/keys.rs`, 실행 확인 (Ctrl+L · Alt+← · → · Ctrl+F · Esc · F6 · Ctrl+N) |
| BR-N-53 | `WM_XBUTTONUP` = 뒤로 · 앞으로, X 단추 메시지는 모두 삼킴 (셸 보기 자체 기록 이동 방지) | `tests/keys.rs` (판정), 실제 마우스는 N30 |
| BR-N-54 · 55 | Ctrl+N → `NewWindowRequested` → `LaunchNewWindow(위치)` → 파싱 이름 (UI 스레드, 이미 해석된 PIDL 이름 조회) → `system::launch_new_window`, Ctrl+W = `CloseRequested`, F6 · Shift+F6 = 트리 → 주소창 → 검색창 → 기본 보기 | 실행 확인 (Ctrl+N 새 프로세스 1개 → 닫음) |
| BR-N-16 · 48 · LC-19 · AC-30-3 | 첫 프레임 뒤 `SHChangeNotifyRegister` 1개, 알림마다 PIDL 복사 → 500ms 묶음 → pane 마다 `watch::location_change` (휴지통 판정 = 새 위치 파싱 이름 `is_recycle_bin_path`) → `LocationVanished` (하나라도) · `LocationRenamed` (마지막) | 코드 (USB · 폴더 삭제는 N30) |
| LC-22 | 첫 프레임 뒤 `RefreshDriveKinds`, `WM_DEVICECHANGE` 볼륨 도착 · 제거 → 500ms 묶음 → `RefreshDriveKinds` + 제거된 문자 위 pane (편집 문자열 드라이브) `LocationVanished` | 실행 확인 (첫 프레임 뒤 `DriveKinds` 제출) |
| LC-23 · BR-N-25 · 26 | 첫 프레임 뒤 1회 · `WM_SETTINGCHANGE` 100ms 묶음 → `read_display_options` → 값이 다를 때만 `DisplayOptionsChanged`. `WriteDisplayOption` = 사용자 메뉴 선택에서만 (`write_display_option` + 다시 읽기 예약), 자동 호출 · 시험 쓰기 없음 | 코드 (쓰기 왕복은 N30 사용자 안내 뒤 1회) |
| BR-N-57 ~ 60 · AC-27-4 · AC-27-5 · LC-21 | 남은 UI 문구 → `StrKey` (30개 추가), 한글 리터럴 검사 시험 (4절) | `winder-core/tests/ui_strings.rs` |

## 4. N21 한글 리터럴 검사 (방식 결정)

- 시험: `crates/winder-core/tests/ui_strings.rs`. 4 crate `src` 를 직접 만든 토큰 분석기로 읽음 (줄 · 중첩 블록 주석 버림, 일반 · 바이트 · raw (`r#"`) 문자열, 문자 리터럴 · 수명 구분)
- 판정: 한글 (자모 · 음절 범위) 이 든 리터럴마다 "감싼 호출 · 매크로 중 하나라도 진단 목록" 이면 통과. 진단 목록 = 로그 매크로 (`log_error!` · `log_warn!` · `log_info!` · `log_debug!` · `log_at!`), 패닉 · 단언 매크로, `AppError::*` 생성, `or_shell` · `shell_error` · `win32_error` · `guard` · `guard_callback(_hr)` · `catch_panic` · `guarded` · `expect`, 로그 직접 쓰기 (`write_at` · `write_forced` · `debug_output`). 진단 호출 안에서 클로저 (`|`) 가 시작되면 그 뒤는 다시 검사 (`guard("이름", || 본문)` 의 본문)
- 제외 (계획 결정 2): 문자열 표 (`winder-core/src/strings/`), `tests/` (src 만 읽음) · `#[cfg(test)]` 항목, 주석, debug 개발 도구 (`winder-app/src/verify/`, `winder-shell/src/probe.rs`, `winder-ui/src/win/probe.rs`, `winder-core/src/verify.rs`)
- core-summary 7절 3 (지역 변수를 거쳐 오류 · 로그로 가는 진단 문맥) 의 결정: 파일 · 함수 단위 허용이나 영문화 대신 줄 표시 `check:diagnostic-context` 주석 (이유 포함, 표시 줄과 그 아래 2줄). 적용 13곳 = core `error.rs` (패닉 값 대체 문구) · `hotkey.rs` (되돌리기 결과 문맥), shell `agent.rs` · `boundary.rs` 2 · `registry.rs` 2 · `task/mod.rs`, app `launch.rs` 3 (로그 전용 옵션 문제), ui `app.rs` 2 (로그 줄 클래스 자리 · 교체 보기 결과 이름). 이유: 호출 형태로는 구분되지 않고, 영문화하면 로그 언어가 섞이며, 파일 단위 허용은 그 파일의 새 사용자 문구를 놓침
- 시험 2개: 실제 검사 (`ui_strings_come_only_from_the_string_table`, 위반이면 `파일:줄: "리터럴"` 목록) + 검사기 자체 (주석 · raw · 문자 · 수명 · 시험 모듈 · 로그 · 진단 · 클로저 본문 · 표시 범위)
- 이관한 문구: ui `toolbar.rs` · `banner.rs` · `column.rs` · `app.rs` (대기 띠 · 상태 표시줄 · 검증 메뉴), app `main.rs` (`--hotkey-off` 콘솔 출력). `explorer.rs` · `tree.rs` · `mod.rs` · `measure.rs` 는 대상 문구 없음 (오류 문맥 · 로그만, 패닉 안내는 이미 `PANIC_EXIT_MESSAGE`)
- 문자열 표 추가 = `strings/mod.rs` · `ko.rs` 끝의 한 묶음 (`화면 입력 · 화면 문구 이관`, 30개). 키마다 비어 있지 않음 · 자리 표시 수는 core `tests/strings.rs` 가 전수 확인

## 5. 시험

| 파일 | 수 | 내용 |
| --- | --- | --- |
| `winder-ui/tests/crumbs.rs` (신규) | 5 | 넓으면 모두 · 경계 폭, 폭이 줄면 앞부터 접힘 · 마지막 구간 항상 · 접힌 수 단조, 아주 좁은 폭 (마지막 이름 축소 · 음수 폭 없음), 빈 · 1개 · 음수 입력, 클릭 판정 4종 |
| `winder-ui/tests/keys.rs` (신규) | 8 | 가상 키 → 코드, 수정 키 단독 = 없음, 포커스 → 맥락 (`Text` 포함), 기본 표를 키 메시지 모양으로 (전역 · 맥락별 · Ctrl+Shift+1 ~ 8 · 입력란 편집 키 제외), X1 · X2, F6 순환, 동작 → 명령, Esc = 중지 → 검색 닫기 → 넘김 |
| `winder-ui/tests/ids.rs` (수정) | 3 | 새 클래스 4개 규칙, 새 ID 고정 값, pane · 메뉴 범위 포함 겹침 없음 |
| `winder-ui/tests/layout.rs` (수정) | 10 (+1) | 머리 줄 → 내용 배치, 대기 띠 = 머리 줄 아래, DPI 배율, pane 마다 머리 줄 |
| `winder-ui/src/win/address.rs` (단위) | 1 | 완성 문자열 (상위 유지 · `\` 덧붙임) |
| `winder-core/tests/ui_strings.rs` (신규) | 2 | 4절 |

- `cargo test --workspace` 전체 통과, `tools/check.ps1` (fmt · clippy `-D warnings` · 시험 · 소스 검사) 통과
- 실행 확인 (debug exe, 짧게 띄우고 닫음): 명령 모음 · 머리 줄 배치, Ctrl+L → 입력 → Enter 이동, Alt+← · Alt+→, 보기 안 타이핑 (가속키 통과), Ctrl+F → 입력 → Esc 비움, F6, Ctrl+N (새 프로세스 1개, 바로 닫음), 상태 표시줄 문구. UI 최대 7 ~ 39 ms

## 6. ID · 클래스 (`ids.rs` 추가분)

| 이름 | 값 |
| --- | --- |
| 창 클래스 | `Winder.NavButtons`, `Winder.AddressBar`, `Winder.SearchBox`, `Winder.CompletionList` (`CLASS_NAMES` 10개) |
| pane 별 창 (+ pane) | `IDC_NAV_BUTTONS_FIRST` 130, `IDC_ADDRESS_BAR_FIRST` 140, `IDC_SEARCH_BOX_FIRST` 150 |
| 명령 모음 단추 | `IDC_TOOLBAR_VIEW` 202, `SORT` 203, `GROUP` 204, `SHOW` 205 |
| 창 안 컨트롤 | 이동 버튼 210 ~ 213, `IDC_ADDRESS_EDIT` 230, `IDC_SEARCH_EDIT` 240 |
| 메뉴 명령 | 보기 600 ~ 608, 정렬 610 ~ 616, 그룹 620 ~ 627, 표시 630 ~ 631, 기록 700 ~ 739, 접힌 구간 800 ~ 999, 구간 하위 폴더 10000 ~ 11999 (`CRUMB_MENU_MAX` 2000) |
| 주 창 타이머 | 0x5701 (셸 변경 묶음), 0x5702 (장치 변경), 0x5703 (설정 변경). 주소창 · 검색창 입력 지연 타이머는 각 창 (번호 1) |
| 주 창 메시지 | `WM_APP_SHELL_CHANGE` = `WM_APP + 0x40` (`win::watcher`) |

## 7. 설계 판단

| 주제 | 판단 | 이유 |
| --- | --- | --- |
| 머리 줄 부품 = 주 창 자식 3개 (pane 마다) | 이동 버튼 묶음 · 주소창 · 검색창 창이 각자 알림을 받음 (`WM_COMMAND` · `WM_DRAWITEM` · `WM_CONTEXTMENU` · `WM_CTLCOLOREDIT` · 타이머) | 주 창 프로시저 갈래를 늘리지 않음, 병합 충돌 최소 |
| 구간 메뉴 비동기 결과 | 메뉴 루프를 클릭 처리에서 돌리고, 결과가 오면 화면 반영이 `EndMenu` → 같은 루프가 결과로 다시 엶 | 열린 메뉴 항목을 바꾸면 크기가 맞지 않음, 화면 반영 안에서 모달 메뉴를 띄우지 않음 (재진입 방지) |
| 완성 목록 | 자체 그리기 소유 팝업 (`WS_EX_NOACTIVATE` + `MA_NOACTIVATE`), 키는 Edit 에 남김 | 포커스가 Edit 를 떠나지 않아 편집 끝 판정 (포커스 이동) 과 섞이지 않음 |
| Enter 제출 순서 | 편집 화면을 먼저 닫고 (`AddressEditEnded` 없이) `AddressSubmitted` | 다른 스킴 거부처럼 같은 처리 안에서 실패 (`failed_text`) 가 오면 화면 반영이 편집을 다시 열 수 있게 |
| 이동 버튼 그림 | 표준 단추 + 자체 그리기 (`Segoe Fluent Icons` 글자 E72B · E72A · E74A · E72C · E711), 단추 글자 = 접근성 이름 | 좁은 머리 줄 + 내레이터 이름 유지 + 팔레트 색 |
| 다른 입력란 | 포커스 창 클래스가 `Edit` 면 `Focus::Text` (주소창 편집과 같은 맥락) | 기본 보기 · 트리 이름 바꾸기 중 Backspace 가 뒤로가 되지 않게 (BR-N-52) |
| X 단추 | 메시지 루프에서 누름 · 뗌 · 두 번 모두 삼키고 뗄 때 실행 | 셸 보기의 자체 기록 이동 (`WM_APPCOMMAND`) 과 겹치지 않게 |
| 필터 전체 수 | 같은 pane · 같은 위치에서 필터 없을 때 본 항목 수를 기억, 모르면 "n개 항목" | 기본 보기 항목 수 (`SVGIO_ALLVIEW`) 는 필터 뒤 수만 줌 |
| 표시 옵션 다시 읽기 | 값이 다를 때만 `DisplayOptionsChanged` | `WM_SETTINGCHANGE` 는 관계없는 설정에도 와서 매번 새로 고침하지 않게 |
| 쓰기 뒤 다시 읽기 | `write_display_option` 뒤 100ms 다시 읽기 예약 | 셸이 설정 변경 알림을 보내지 않는 경우에도 상태가 맞게 |
| 위치 감시 묶음 | 첫 알림부터 500ms (계속 오는 알림에 밀리지 않음), pane 마다 사라짐 우선 · 아니면 마지막 이름 변경 | 확인 작업 (상위 찾기) 이 1번만 나가게 |
| 명령 모음 칼럼뷰 시험 | debug 빌드에만 (release 는 단추 없음, 상태 반영도 건너뜀) | frontend-components 1절 |
| 상태 표시줄 셋째 칸 | debug = 시작 · 준비 · UI 최대, release = 비움 | BR-N-61 "debug 빌드는 U1 시작 시간 유지" |

## 8. 남은 항목 · 다음 Phase 가 알 것

- 이 브랜치에서는 shell `shell_tasks.rs` 의 새 `TaskKind` (`Describe` · `ListSubfolders` · `DriveKinds` 등) 가 아직 `Unsupported` (보기 · 트리 쪽 몫) → 구간 · 구간 메뉴 · 자동 완성 후보가 비어 보이고 `Warn` 로그가 남음. 병합 뒤 동작
- 병합 충돌 예상 지점: `app.rs` `execute` 의 보기 · 트리 효과 갈래 (이 브랜치는 빈 갈래로 남김), `on_retired_browser_event` 의 `check:diagnostic-context` 주석 (N17 이 고치면 그쪽 로그 문구에 맞춰 표시 유지), `ids.rs` · `strings/mod.rs` · `ko.rs` 끝 묶음, `Inner` 필드 목록, `layout.rs` (`PaneRects.header`), `explorer.rs` (`selected_count` 1개)
- 병합 뒤 꼭 다시 돌릴 것: `cargo test -p winder-core --test ui_strings` (보기 · 트리 쪽이 사용자 문구를 리터럴로 넣었으면 여기서 실패 → `StrKey` 로 옮김)
- 발견 (범위 밖, core): 명령줄 경로 (`open_path`) 가 시작 직후 기본 보기 첫 도착 (`LocationChanged(내 PC)`, 요청 없는 도착) 에 `CancelTask(Pane)` 로 취소되어 이동하지 않음 (BR-N-45 판정, main 11c5704 의 core `location_changed`). Phase D `--measure-folder` 가 명령줄 경로를 쓰면 영향
- Phase D (N23) 측정 지점 연결: `filter_input` = `SearchBox::on_change` · 타이머, `filter_applied` = `ApplyFilter` 실행 (보기 쪽), `completion_shown` = `AddressBar::update_list` (목록 보임). 이 브랜치는 관찰자 연결점 없음
- 자동 확인 못 함 (N30 사용자 확인): 완성 목록 · 구간 메뉴 화면, 명령 모음 메뉴 화면 · 선택, 마우스 X1 · X2, 기록 메뉴 우클릭, USB 제거 · 폴더 삭제 · 이름 변경 따라가기, 표시 옵션 토글 (쓰기 = Windows 전역 설정, N30 안내 뒤 1회), 내레이터로 주소창 · 검색창 · 이동 버튼 이름 읽기, 배율 다른 모니터
- 한계: 완성 목록은 주 창을 옮기는 동안 자리를 따라가지 않음 (편집 중 창 이동 드묾, 다음 입력 · 배치 때 다시 맞춤)
