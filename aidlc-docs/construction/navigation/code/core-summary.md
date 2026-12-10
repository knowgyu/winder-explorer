# 비즈니스 로직 요약 - U2 navigation (`winder-core`)

- 범위: 계획 Phase A, Step N1 ~ N7 (구현) · N8 (예시 기반 시험) · N9 (속성 기반 시험) · N10 (이 문서), 작성 2026-12-08
- 작업 방식: git worktree `u2-core` 에서 Phase B (`winder-shell`) 와 병렬 진행, 병합은 사람이 함
- crate 성격 그대로: 순수 로직, 표준 라이브러리만 (새 crate 없음, dev = `proptest` 1.12), Windows 의존 없음, `#![forbid(unsafe_code)]`
- 시험: `cargo test -p winder-core` = 소스 안 단위 시험 58 + 예시 기반 207 + 속성 기반 41 (무시 0개). U1 대비 예시 +71 · 속성 +13 · 단위 +1. `tools/check.ps1` 통과 (fmt · clippy `-D warnings` · 전체 시험 · 소스 검사)
- 시험이 드러낸 결함 1건 (속성 시험, 수정 완료): 자동 완성 범위 판정이 정리 전 입력 (큰따옴표로 감싼 UNC) 을 나눠 로컬로 판정함 → 정리한 입력으로 판정하도록 수정, 실패 seed 를 `proptest-regressions/address_prop.txt` 에 기록 (7절)

## 1. 모듈 · 공개 API

| 모듈 | 공개 API (이후 Phase · unit 이 쓰는 것) | 역할 | BR |
| --- | --- | --- | --- |
| `task` (확장) | `ItemId` (`desktop` · `from_segments` · `is_well_formed` · `is_desktop` · `segments` · `depth` · `prefixes` · `parent` · `last_segment` · `starts_with`), `Item.file_name` · `Item::match_name`, `Location` (`item_id` · `desktop` · `is_desktop` · `is_parent_of`), `TaskKey` (`Describe` · `Complete` · `CrumbMenu` · `DriveKinds` · `Filter` 추가), `ListTarget`, `TaskKind` (`ResolvePath(ResolveRequest)` 변경, `Describe` · `ListSubfolders` · `CreateSearch` · `FindExistingAncestor` · `DriveKinds` · `FilterNames` 추가), `TaskOutcome` (`Resolved(ResolvedTarget)` 변경, `Described` · `Subfolders` · `SearchReady` · `Ancestor` · `DriveKinds` · `FilterSet` 추가) | PIDL 바이트 구간 해석 (셸 호출 없음), 새 작업 key · 종류 · 결과 | BR-N-02 · 06 · 07 · 08 · 09 · 15 · 27 · 32 · 42 · 45 · 48 · 62 |
| `address` (신규) | `InputKind`, `Classified`, `clean`, `classify`, `drive_letter`, `has_env`, `expand_env`, `ResolveRequest`, `ResolvedTarget`, `Crumb` (`location`), `Description`, `DriveKind` (`is_local`), `DriveKinds` (`new` · `get` · `set` · `is_known`), `CompletionScope`, `split_parent`, `is_network`, `completion_scope`, `completion_candidates`, `COMPLETION_MAX` | 주소 입력 정리 · 분류, 해석 요청 · 결과 모양, 위치 표시 모양, 드라이브 종류 표, 자동 완성 범위 (로컬만) · 후보 | BR-N-01 ~ 09 · 62, LC-15 · 22 |
| `history` (신규) | `History` (`new` · `back` · `forward` · `can_go_back` · `can_go_forward` · `push` · `target` · `jump` · `menu`), `HistoryEntry` (`Place` · `Search`, `title`), `HISTORY_LIMIT` (100) · `HISTORY_MENU_ITEMS` (20) | 기록 모델 (현재 항목은 pane 이 가짐) | BR-N-11 ~ 14 |
| `view` (신규) | `ViewMode` (`STANDARD` · `standard` · `label`), `ICON_EXTRA_LARGE` · `ICON_LARGE` · `ICON_MEDIUM` · `ICON_SMALL`, `SortKey` (`NAME` · `DATE_MODIFIED` · `TYPE` · `SIZE` · `MENU` · `new` · `name` · `as_str` · `label`), `SortSpec`, `GroupSpec`, `ViewState` (`Default` · `for_folder`), `DisplayOptions` (`get`), `DisplayOption` (`ALL` · `label`) | pane 보기 상태 · 기본값 · 열 없는 폴더 대체 · 표시 옵션 | BR-N-18 ~ 26 |
| `filter` (신규) | `name_matches`, `filter_items`, `pass_set`, `FilterSet` (`compute` · `contains`) | 이름 필터 판정 (기본 보기 · 칼럼뷰 공용), 조건부 대안 집합 | BR-N-27 · 30, LC-16 |
| `search` (신규) | `SearchSpec`, `ShownSearch`, `SearchState` (`None` · `Preparing` · `Showing`, `is_showing` · `is_preparing` · `shown` · `shown_scope` · `return_to` · `without_preparation`) | 검색 단계 | BR-N-31 ~ 35 |
| `watch` (신규) | `ChangeEvent`, `LocationChange`, `affects`, `renamed_location`, `location_change`, `is_recycle_bin_path`, `RECYCLE_BIN_CLSID` · `RECYCLE_BIN_FOLDER` | 셸 변경 알림의 pane 영향 판정 · 이름 변경 새 위치 | BR-N-16 · 48, LC-19 |
| `keymap` (신규) | `KeyCode`, `KeyChord` (`plain` · `ctrl` · `alt` · `shift` · `ctrl_shift`), `KeyContext` (`ALL`), `KeyAction`, `KeyBinding`, `Keymap` (`new` · `bindings` · `resolve` · `find_conflicts`), `KeyConflict`, `default_keymap` | 기본 단축키 표 (데이터) | BR-N-51 ~ 56 |
| `strings` (신규) | `StrKey` (`ALL` · `args`), `text` (const fn), `text_with`, `placeholders`. 표 = `strings/ko.rs` (match 만) | UI 문자열 단일 출처 (빠진 키 = 컴파일 오류) | BR-N-57 ~ 60, LC-21 |
| `state` (확장) | `PaneModel` (U1 `PaneStub` 대체, 별칭 `PaneStub` 유지: `nav` · `history` · `view` · `filter` · `search` · `address` 추가, `already_at` · `is_loading` · `current_entry` · `base_location` · `up_target` · `tree_target`), `NavStatus`, `PendingNav`, `NavKind`, `ResolveState` (`purpose` 추가) · `ResolvePurpose`, `AddressState` (`description_for` · `edit_text`) · `AddressMode` · `CompletionState` (`candidates`) · `CrumbMenuState`, `FilterState`, `WindowState.display` · `WindowState.drives`, `NoticeKind` (`PathNotFound` · `NotIndexed` · `LocationGone` 추가), 새 `Command` · `Effect` (2절), `COMPLETION_DELAY` (100ms) · `FILTER_DELAY` (150ms) | 이동 · 주소 · 기록 · 보기 · 필터 · 검색 · 위치 변화 · 새 창 `reduce` | BR-N-01 ~ 62 (화면 전용 규칙 제외) |
| U1 이관 (`os` · `startup` · `recycle` · `hotkey` · `error` · `task`) | 공개 이름 그대로 (`UNSUPPORTED_OS_MESSAGE` · `PANIC_EXIT_MESSAGE` · `RESTORE_NOT_FOUND_MESSAGE` = `text(..)` 상수, `startup_failure_message` · `StartupStage::display_name` · `ErrorKind::label` · `HotkeyStatus::label` · `ComboError` 표시 · `path_mismatch_message` · `recycled_message` · `RestoreReport::message` · `RegValue::describe` · `Location::display_name` 이 문자열 표 사용) | U1 사용자 문구 → `StrKey` | BR-N-60 |

## 2. 화면 · 서비스 계층이 쓰는 방법 (U2 추가분)

- 흐름은 U1 그대로: 이벤트 → `Command` → `reduce` → 상태 그리기 + `Effect` 실행. 대기 표시 (300ms) · 입력 지연 (100ms · 150ms) 타이머는 화면 계층
- Winder 가 요청한 이동은 `nav.pending` (대상 + `NavKind`) 으로 기억하고 기록은 도착 (`LocationChanged`) 때만 바뀜. 기본 보기는 `Navigate` 를 받으면 시작 이벤트 (`NavigationPending`) 를 보내고, 그 뒤에 오는 시작 이벤트 · 요청하지 않은 위치의 도착 = 기본 보기 안 사용자 이동으로 봄 (BR-N-45)
- `Pane` key 작업 (경로 해석 · 검색 결과 위치 · 상위 찾기) 의 진행 상태 = `nav.resolving` (`purpose` 로 구분), 대기 표시 · 중지 버튼 판단 = `PaneModel::is_loading` (+ 300ms 타이머)

| 새 `Effect` | 실행하는 곳 (Phase C) | 비고 |
| --- | --- | --- |
| `ApplyView(PaneId, ViewState)` | 기본 보기 (모드 · 정렬 · 그룹 적용, 열이 없으면 `ViewState::for_folder` 로 그 폴더만 대체) | 설정 명령마다 나옴. 적용 직후 보기 변경 알림은 되읽지 않음 (BR-N-21) |
| `ApplyFilter(PaneId, String)` | 기본 보기 필터 (`name_matches`, 빈 문자열 = 해제) | 다른 폴더 도착 · 검색 시작 때 필터가 있었으면 `""` |
| `SelectItem(PaneId, ItemId)` | 기본 보기 항목 선택 | 주소창 파일 경로 (BR-N-04) |
| `RefreshView(PaneId)` | 기본 보기 새로 고침 | `Refresh` (이동 진행 중이면 나오지 않음) · 표시 옵션 변경 |
| `SyncTree(Option<Location>)` | 폴더 트리 따라가기 (`None` = 선택 해제) | 도착마다 · 표시 옵션 변경. 검색 결과 화면 = `None`. 내 PC 아래인지 · 노드를 찾는지는 트리가 판단 (BR-N-42) |
| `WriteDisplayOption(DisplayOption, bool)` | 셸 설정 API 쓰기 (shell `display.rs`) | Windows 전역 설정, 결과는 `WM_SETTINGCHANGE` → `DisplayOptionsChanged` 로 돌아옴 |
| `LaunchNewWindow(Option<Location>)` | 새 프로세스 (shell `launch_new_window`) | 값 = 활성 pane 위치 (검색 결과 화면이면 범위). 실행 때 파싱 이름을 구해 인수 1개로, 없으면 인수 없이 (6절 3) |
| `SubmitTask` (새 key) | 작업 실행 측 | `Describe` = 도착마다, `Complete` · `CrumbMenu` · `DriveKinds` · `Pane` (검색 · 상위 찾기) |

| 새 `Command` | 보내는 곳 (Phase C) |
| --- | --- |
| `AddressSubmitted` · `AddressEditChanged` (100ms 지연) · `AddressEditEnded` | 주소창 (Enter · 입력 변경 · Esc / 포커스 이동). 편집 시작 때 보여 줄 문자열 = `address.edit_text(location)`, 해석 실패 = `address.mode == Edit` + `failed_text` (입력 복원 · 전체 선택) |
| `CrumbMenuRequested(pane, i)` · `CrumbMenuClosed` | breadcrumb `>` · 메뉴 닫힘. 메뉴 내용 = `address.crumb_menu` (`entries = None` = 불러오는 중, `failed`) |
| `GoBack` · `GoForward` · `HistoryJump(pane, ±k)` · `GoUp` | 이동 버튼 · 기록 메뉴 (`History::menu`) · 단축키 · 마우스 X1 · X2. 위로 버튼 활성 = `up_target().is_some()` |
| `Refresh` · `StopLoading` | 새로 고침 ↔ 중지 버튼 (`is_loading`), F5, Esc (`KeyAction::Cancel` = `is_loading` 이면 `StopLoading`, 아니면 `search.is_showing()` 이면 `SearchClosed`) |
| `SetViewMode` · `SetSort` · `SetGroup` · `ViewReadBack` | 명령 모음 · Ctrl+Shift+1 ~ 8 · 기본 보기 자체 조작 뒤 되읽기 |
| `ToggleDisplayOption` · `DisplayOptionsChanged` | 명령 모음 "표시" · 첫 프레임 뒤 1회 + `WM_SETTINGCHANGE` (100ms 묶음) 읽기 |
| `FilterChanged` (150ms 지연) · `FilterSetReady` (조건부) | 검색창 입력 · 작업 결과 (N26 발동 시) |
| `SearchSubmitted` · `SearchClosed` | 검색창 Enter · Esc |
| `LocationVanished` · `LocationRenamed` | 셸 변경 알림 판정 (`watch::location_change`) · 새로 고침 실패 |
| `RefreshDriveKinds` · `DriveKindsChanged` | 첫 프레임 뒤 1회 · `WM_DEVICECHANGE` (500ms 묶음). 작업 결과 (`TaskOutcome::DriveKinds`) 는 `TaskFinished` 로 그대로 반영되므로 `DriveKindsChanged` 는 직접 읽은 표를 넣을 때만 |
| `NewWindowRequested` · `CloseRequested` | Ctrl+N · Ctrl+W |

## 3. BR 반영 · 시험 (모듈별)

| 모듈 | BR | 반영 | 시험 (예시 / 속성) |
| --- | --- | --- | --- |
| `address` | BR-N-01 | 정리 (공백 → 큰따옴표 1쌍 → 공백), 분류 순서 빈 문자열 → `shell:` → `file:` → 다른 스킴 (URI 스킴 문법 2자 이상) → UNC (`\\` · `//`) → 드라이브 → 상대, `%NAME%` 표시 | address.rs / address_prop.rs (P-07) |
| `address` · `state` | BR-N-02 · 03 · 04 · 05 · 10 | 해석 요청 = `ResolveRequest { text (정리), base (pane 위치, 검색 결과면 범위) }`, 결과 폴더 = 이동, 파일 = 상위로 이동 + 도착 뒤 선택 (이미 그 폴더면 선택만), 실패 = `PathNotFound` 배너 + 편집 유지, 다른 스킴 = 해석 없이 거부, 보여 준 문자열 그대로 = 해석 안 함 (진행 중이면 마친 위치로) | state.rs (흐름 1) |
| `address` · `state` | BR-N-09 · 62, NFR-06 | 자동 완성 = 로컬 상위만 (`completion_scope`): UNC · 원격 · 모르는 드라이브 · 그런 기준의 상대 경로 · `shell:` · URI = 작업 없음, 조회 전 드라이브 = 표 갱신 1회, 같은 상위 (`fold_case`) 재사용, 후보 = 이름순 최대 50 | address.rs, state.rs (네트워크 입력 10사례 제출 0 · 로컬 1) / filter_prop.rs (P-08), address_prop.rs |
| `task` | BR-N-07 · 15 · 42 | `ItemId` 구간 · 앞부분 · 상위 (잘못된 길이 = `None`, 패닉 없음) | task.rs / pidl_prop.rs (P-05) |
| `state` | BR-N-06 · 08 | 도착마다 `Describe` 제출, 결과 = 그 위치 표시. 구간 메뉴 = zip 제외 열거, 이름순, 실패 표시, 닫기 = 취소 | state.rs (흐름 2) |
| `history` · `state` | BR-N-11 ~ 15 | 도착 때만 기록 변경 (다른 위치 = 추가 · `forward` 비움, 같은 위치 · 실패 · 취소 = 변화 없음, 기록 안 이동 = 건너뛴 항목을 반대쪽으로), `back` 100, 메뉴 20, 위로 = 마지막 구간 제거 (내 PC → 바탕 화면, 바탕 화면 = 없음) | history.rs, state.rs (흐름 4 · 5 · 10) / history_prop.rs (P-02 · P-03 · P-04) |
| `state` | BR-N-16 · 48 | 이름 변경 = `ReplaceCurrent` (기록 추가 없음), 사라짐 = `LocationGone` 배너 + 상위 찾기 → 이동 (기록 추가), 지금 위치 다시 열기의 "없음" 실패 = 사라짐 처리 | state.rs (흐름 13), watch.rs |
| `view` · `state` | BR-N-18 ~ 26 | pane 단위 보기 상태, 기본값, 열 없는 폴더 대체 (`for_folder`), 되읽기 = 값만 갱신, 표시 옵션 쓰기 · 읽기 | view.rs, state.rs (흐름 6 · 7) / navigation_prop.rs (P-09) |
| `filter` · `state` | BR-N-27 ~ 30 | 판정 = 비교 이름 (`file_name` 우선) `fold_case` 포함, 빈 필터 = 통과, 다른 폴더 도착 = 해제, 검색 중 무시 | filter.rs, state.rs (흐름 8) / filter_prop.rs (P-01) |
| `search` · `state` | BR-N-31 ~ 35 | 검색 = 필터 해제 + `Pane` key 검색 위치 → 이동, 색인 없음 = `NotIndexed` 배너 (진행), 도착 = 결과 화면 (기록 = 이전 위치), 닫기 = 준비 중 취소 / 결과 화면이면 시작 폴더로 (바로 이전 기록이면 뒤로), 기록의 검색 = 다시 실행 | search.rs, state.rs (흐름 9) |
| `state` | BR-N-45 ~ 50 · U1 미결 2 | `Pane` key 작업은 그 결과가 아닌 이동의 시작 · 도착 때 취소, 늦은 결과 폐기. 중지 = 작업 취소 + 마친 위치로 이동 (기록 변화 없음), 새로 고침 = `RefreshView` | state.rs (흐름 12, 회귀 3건) / navigation_prop.rs (P-06) |
| `keymap` | BR-N-51 ~ 56 | U2 기본 표 (전역 · Backspace = 보기 · 트리 · Esc = 보기 · 주소창 표시 모드, Ctrl+Shift+1 ~ 8), 파일 조작 키 없음, 맥락별 중복 검사 | keymap.rs |
| `strings` | BR-N-57 ~ 60 | 표 = match 전수, `{n}` 자리 표시, U1 사용자 문구 이관 | strings.rs, startup.rs · recycle.rs · hotkey.rs · state.rs (U1 문구 비교 → `text(StrKey::..)`) |
| `state` | BR-N-54 · 55 | 새 창 = 활성 pane 위치 (검색 결과면 범위), Ctrl+W = `CloseRequested` | state.rs (흐름 15) |

## 4. 시험 목록 (U2 신규 · 수정)

| 파일 | 종류 | 수 | 대상 |
| --- | --- | --- | --- |
| `tests/address.rs` (신규) | 예시 | 8 | 분류 표 · 정리 · 환경 변수 · 상위 나누기 · `is_network` 16사례 · 완성 범위 · 후보 · 드라이브 표 |
| `tests/history.rs` (신규) | 예시 | 5 | 추가 · 한도 100 · 이동 · 메뉴 20 · 검색 항목 이름 |
| `tests/view.rs` (신규) | 예시 | 5 | 8종 · 기본값 · 대체 · 정렬 메뉴 · 표시 옵션 |
| `tests/filter.rs` (신규) | 예시 | 3 | 빈 필터 · 대소문자 · 파일 이름 · 와일드카드 글자 그대로 · 통과 집합 |
| `tests/search.rs` (신규) | 예시 | 2 | 단계 판정 · 준비 취소 시 이전 결과 화면 |
| `tests/watch.rs` (신규) | 예시 | 4 | 앞부분 판정 · 이름 변경 새 위치 · 판정 종류 · 휴지통 |
| `tests/keymap.rs` (신규) | 예시 | 6 | 맥락별 중복 없음 · 전역 키 · Ctrl+Shift+1 ~ 8 · Backspace · Esc · 파일 조작 키 미포함 · 충돌 보고 |
| `tests/strings.rs` (신규) | 예시 | 4 | 모든 키 비어 있지 않음 · 자리 표시 수 = 매개변수 수 · 채우기 · 설계 문구 |
| `tests/state.rs` (수정) | 예시 | 63 (+27) | `PaneModel` 반영, 흐름 1 ~ 15 사례, U1 미결 2 회귀 (기본 보기 안 이동 시작 · 도착 · 두 번째 시작 이벤트), 네트워크 상위 자동 완성 제출 0건 · 로컬 1건 (NFR-06), 같은 위치 기록 이동, U1 문구 비교 → `text(StrKey::..)` |
| `tests/task.rs` (수정) | 예시 | 23 (+5) | 새 key · 종류 · 결과 (마지막 결과 · High), `Pane` key 대체, PIDL 구간 예시 · 잘못된 바이트, 비교 이름, 위치 보조 함수 |
| `tests/startup.rs` · `recycle.rs` · `hotkey.rs` (수정) | 예시 | 수 변화 없음 | U1 문구 비교 → `text(StrKey::..)` · `text_with` |
| `tests/filter_prop.rs` (신규) | 속성 | 3 | P-01 (단순 모델 일치), P-08 (후보 = 정렬된 앞부분), P-08 (같은 상위 = 작업 없음, `reduce`) |
| `tests/history_prop.rs` (신규) | 속성 | 3 | P-02 (왕복), P-03 (`reduce` 수준 상태 기반 오라클, 명령 160개까지), P-04 (같은 위치 · 실패 · 취소 불변) |
| `tests/pidl_prop.rs` (신규) | 속성 | 3 | P-05 (구간 왕복 · 앞부분 · 상위, 길이 0 · 최대 `cb` 포함), 잘린 · 남는 · 짧은 바이트 거부, 임의 바이트 패닉 없음 |
| `tests/address_prop.rs` (신규) | 속성 | 2 | P-07 (분류별 생성기 정답 = 결과, 정리 멱등), 경로가 아닌 입력 완성 없음 |
| `tests/navigation_prop.rs` (신규) | 속성 | 2 | P-06 (해석 중 사용자 이동, 내보낸 `Navigate` = 마지막 의도, 마지막 의도는 이동), P-09 (보기 상태 = 마지막 사용자 설정) |
| `src/strings/mod.rs` (단위) | 예시 | 1 | 자리 표시 채우기 · 모르는 중괄호 유지 |

## 5. 속성 기반 테스트 설정 · 재현

- U1 설정 그대로 (`common::config`, 기본 256 사례, 축소 켜짐, 실패 seed = `crates/winder-core/proptest-regressions/<파일>.txt`, 저장소에 커밋)
- 생성기 (PBT-07, `tests/common/mod.rs` 추가분, 모두 `BoxedStrategy`): `any_item` · `item_list` (한글 · 대소문자 · 확장자 · `*` `?` · ß · 합자 · 이모지, 파일 이름 없는 가상 항목, 표시 이름과 다른 파일 이름), `filter_text`, `shitem_payload` · `pidl_segments` (구간 0 ~ 7개, 내용 길이 0 · 0 바이트 · 최대 `cb` 0xFFFF), `bad_pidl` (`BadPidl`: 잘림 · 끝 표시 뒤 바이트 · `cb` = 1), `address_case` (`AddressCase`: 분류별 본문 + 공백 · 큰따옴표 감싸기, 정답 분류 · 환경 변수 여부), `history_op` (`HistoryOp`: 요청 도착 · 기본 보기 안 도착 · 실패 · 취소 · 기록 이동 · 도중 다른 이동 · 같은 위치), `intent_op` (`IntentOp`: 주소 제출 · 요청 · 기본 보기 시작 · 도착 · 요청 도착 · 최신 결과 · 늦은 결과)
- 정답은 구현이 아닌 생성 분류 · 단순 모델에서 얻음 (P-03 = 항목 목록 + 현재 인덱스, P-06 = 마지막 사용자 의도)
- 입력 공간에서 뺀 부분: 주소 입력 생성기의 상대 경로에 `:` 를 넣지 않음 (Windows 파일 이름 금지 문자, 넣으면 BR-N-01 상 다른 스킴과 구분되지 않음), 경로 구간에 `%` 를 넣지 않음 (환경 변수 정답을 생성 분류로 정하기 위함, `%` 포함 이름은 address.rs 예시로 확인)
- 기록된 실패 seed: `address_prop.txt` 1건 (7절 결함, 수정 후 통과)

## 6. 설계와 달라진 점 · Code Generation 중 정한 세부

설계 문서 (domain-entities · business-logic-model · business-rules) 와 다르거나 보완한 부분. 모두 N8 · N9 시험으로 고정

| # | 내용 | 설계 |
| --- | --- | --- |
| 1 | 드라이브 종류 표 타입 이름 = `DriveKinds` (계획 N2 이름), 칸 = `Option<DriveKind>` (`None` = 조회 전). `Command::DriveKindsChanged(DriveKinds)`, `TaskKey::DriveKinds`, `TaskKey::Filter` · `Command::FilterSetReady` 는 domain-entities 11절 그대로 | domain-entities 11절 (`DriveKindTable`) |
| 2 | `Command::RefreshDriveKinds` 추가: 첫 프레임 뒤 · 장치 변경 때 화면 계층이 표 갱신을 요청하는 명령 (설계는 계기만 적고 명령이 없었음) | LC-22 |
| 3 | `Effect::LaunchNewWindow(Option<Location>)`: 설계는 `Option<String>` (파싱 이름) 이지만 파싱 이름은 화면 계층이 효과 실행 때 구한다고 적혀 있어 core 는 위치를 넘김 | domain-entities 7절, business-logic-model 15절 |
| 4 | `KeyContext::AddressBar` 추가 (6개): BR-N-51 표의 Esc 맥락 "주소창 표시 모드" 를 편집 모드 (`AddressEdit`) 와 구분 | domain-entities 8절 |
| 5 | `ResolveState.purpose` (`ResolvePurpose`: 명령줄 · 주소 · 검색 (`NavKind`) · 상위 찾기) 추가, `nav.resolving` = 모든 `Pane` key 작업 진행 상태 (대기 표시 · 중지 공용). 명령줄 실패 = U1 안내 (`OpenPathFailed`), 주소 실패 = `PathNotFound`, 검색 실패 = 새 문구 `SearchFailed`, 상위 찾기 실패 = 내 PC 로 이동 | domain-entities 1절, BR-N-04 · 32 · 48 |
| 6 | `SearchState::Preparing { spec, return_to, shown, ready }`, `Showing { spec, return_to, location, indexed }`, `ShownSearch`: 검색 결과 화면에서 다시 검색하는 동안 이전 결과 · 기록 항목을 유지하고 준비를 그만두면 그 화면으로, 결과 화면 상태는 도착 때 확정 | domain-entities 5절 |
| 7 | `AddressState` 에 `crumb_menu` (`CrumbMenuState`) · `failed_text`, `CompletionState` 에 `tail` · `candidates()`, `FilterState` 에 `set`, `NavStatus` 에 `pending_started` 추가 | domain-entities 1 · 4 · 5절 |
| 8 | `ListTarget` (`Location` \| `Path(ResolveRequest)`), `TaskKind::FilterNames { location, text }`, `FilterSet { text, keys: Arc<HashSet<마지막 구간 바이트>> }` | domain-entities 6 · 11절 |
| 9 | 기본 보기 안 사용자 이동 판정 (BR-N-45): 요청 없음 또는 요청한 이동의 시작 이벤트를 이미 받은 뒤의 시작 이벤트, 요청 대상이 아닌 위치의 도착. 주소 제출 전에 요청한 이동의 도착은 새 주소 해석을 취소하지 않음 (마지막 의도 = 주소, P-06) | BR-N-45, business-logic-model 4절 |
| 10 | 기록 안 이동의 대상이 지금과 같은 위치여도 도착하면 목록을 옮김 (BR-N-12 "같은 위치 도착 = 변화 없음" 의 예외: 목록에서 고른 이동) | BR-N-12 · 13 |
| 11 | 자동 완성 네트워크 판정의 기준 위치 = pane 위치 표시의 편집 문자열 (드라이브 · UNC 모양). 표시가 아직 없거나 경로 모양이 아닌 가상 위치 기준의 상대 경로 = 네트워크로 봄 (안전 쪽). `file:` 입력 = 완성 없음. 판정은 정리한 입력 (+ 입력 중인 여는 따옴표 제거) 기준 | BR-N-62 (4), BR-N-09 |
| 12 | `reduce` 의 `AddressEditChanged` 는 상위 부분의 환경 변수를 프로세스 환경 블록 (`std::env::var`) 으로 확장해 판정 (BR-N-62 "프로세스 환경 블록으로 확장한 뒤"). 그 밖의 `reduce` 는 순수 그대로, 판정 함수 `completion_scope` 는 조회 함수를 인수로 받음 | BR-N-62 |
| 13 | 이동 실패 중 "없음" 오류는 실패한 이동이 지금 위치 다시 열기 (요청 대상 = 지금 위치) 일 때만 사라진 위치 처리, 그 밖은 `NavigationFailed` 안내 (새로 고침 실패는 화면 계층이 `LocationVanished` 를 직접 보낼 수 있음) | BR-N-48, business-logic-model 4절 |
| 14 | 도착 효과 순서: `CancelTask(Pane)` (요청 대상이 아닌 도착) → `ApplyFilter("")` (필터가 있었으면) → `SelectItem` → 칼럼뷰 시험 패널 다시 열거 (U1) → `SubmitTask(Describe)` (같은 위치 도착 포함 매번) → `SyncTree` | business-logic-model 4절 |
| 15 | `SetViewMode` · `SetSort` · `SetGroup` 은 값이 같아도 `ApplyView` 를 냄 (사용자 명시 요청), `Refresh` 는 이동 진행 중이면 무시 (버튼은 중지), `DisplayOptionsChanged` = 모든 pane `RefreshView` + 활성 pane `SyncTree` | BR-N-22 · 26 · 50 |
| 16 | 위로의 대상 이름 = 위치 표시 구간 이름 (없으면 빈 이름, 도착 이벤트가 실제 이름을 줌). 구간 1개 위치의 상위 = 바탕 화면 (`Location::desktop()`) | BR-N-15 |
| 17 | `StrKey` 정의 = 매크로 1곳 (열거형 · `ALL` · `args` 가 어긋나지 않게). U1 이관 범위를 계획 목록보다 넓힘: `ErrorKind::label` (배너 요약에 들어감), `StartupStage::display_name`, `ComboError` 표시, `RegValue::describe`, `Location::ThisPc` 이름, debug 검증 배너 (`VerificationDone` · `VerificationFailed`). 상태 표시줄 · 구간 메뉴 · 보기 모드 · 정렬 · 표시 옵션 이름 등 설계 문구도 미리 넣음 (Phase C 가 사용) | BR-N-57 ~ 61 |
| 18 | `Item.file_name` = shell 열거에서 `SHGDN_INFOLDER \| SHGDN_FORPARSING` 이름, `\` · `/` · `:` 가 든 이름 (가상 항목 `::{GUID}` · 드라이브 `C:\`) 은 `None` | BR-N-27 |

호출부 최소 수정 (동작 변경 없이 컴파일만 맞춤, 계획 빌드 유지 규칙)

| crate | 파일 | 수정 |
| --- | --- | --- |
| `winder-shell` | `src/shell_tasks.rs` | `ResolvePath(request)` → U1 해석 (`request.text`, 기준 위치 미반영) 결과를 `Resolved(Folder(..))` 로, 새 `TaskKind` 6종 = `Unsupported` 실패 (Phase B N11 · N12 가 구현), 열거 결과 `file_name` 채움 (표시 이름 읽기를 `folder_item_name` 으로 묶음) |
| `winder-shell` | `tests/shell_tasks.rs` · `tests/task_runner.rs` | `ResolveRequest` · `ResolvedTarget::Folder` 반영 |
| `winder-ui` | `src/win/app.rs` | `p.navigating` · `p.resolving` → `p.nav.navigating` · `p.nav.resolving` (3곳), 새 `Effect` 7종 = 아무것도 안 함 (Phase C N17 ~ N20 이 실행) |
| `winder-app` | 없음 | `verify/*.rs` 는 화면 계층 스냅샷만 써서 수정 불필요 |

## 7. 미결 사항 · 다음 Phase 로 넘기는 것

| # | 내용 | 처리 |
| --- | --- | --- |
| 1 | (해소) 속성 시험이 찾은 결함: `completion_scope` 가 큰따옴표로 감싼 입력 (`"\\Users"`) 을 정리 전 문자열로 나눠 UNC 를 로컬 상대 경로로 판정 | 정리한 입력으로 판정 · 분할하도록 수정, 예시 3건 추가, seed 커밋 |
| 2 | (해소) U1 core 미결 2: 경로 해석 중 기본 보기 안 이동 | BR-N-45 구현 (6절 9), state.rs 회귀 3건 + P-06 |
| 3 | N21 한글 리터럴 검사가 따로 판단해야 할 core `src` 의 남은 한글 리터럴 (모두 진단 문맥 · 시험): `error.rs` `panic_message` 의 고정 문구 (패닉 내용 → `AppError` 문맥), `hotkey.rs` 의 `AppError` 문맥 (`map_err` 안 `format!`, 되돌리기 실패 문맥을 담는 지역 변수 `format!` 3곳, `MemoryRegistry` · `MemoryAgent` 주입 오류), 소스 안 `#[cfg(test)]` 모듈 (`path.rs` · `recycle.rs` · `startup.rs` · `state.rs` · `error.rs` · `hotkey.rs`). 지역 변수를 거쳐 `AppError` 로 가는 문맥은 호출 형태만으로 구분되지 않으므로 N21 이 파일 · 함수 단위 허용 또는 문맥 문자열의 영문화 중 하나를 정해야 함 | Phase C N21 |
| 4 | Phase B 가 맞춰야 할 core 타입: `ResolveRequest.base` 반영 · `ResolvedTarget::File`, `Describe` → `Description` (구간 = `ItemId::prefixes` 와 같은 앞부분), `ListSubfolders { of: ListTarget, include_zip }` → `Subfolders` (정렬 안 해도 됨, 받는 쪽이 정렬), `CreateSearch` → `SearchReady`, `FindExistingAncestor` → `Ancestor` (없으면 `Location::ThisPc`), `DriveKinds` → `TaskOutcome::DriveKinds` (26칸 모두 채움) | Phase B N11 · N12 (병합 때 `shell_tasks.rs` 의 임시 `Unsupported` 줄 교체) |
| 5 | 화면 계층이 쓰는 판정: `KeyAction` → `Command` 변환 (활성 pane), `Cancel` 처리 순서, `watch::location_change` 의 휴지통 판정 함수 (새 위치 파싱 이름 → `is_recycle_bin_path`), `ViewState::for_folder` 의 열 확인, 상태 표시줄 문구 (`StatusItems` · `StatusSelected` · `StatusFiltered` · `StatusSearchResults`) | Phase C N17 ~ N21 |
| 6 | 조건부 대안 (LC-16): 타입 · `reduce` 수신 (`FilterSetReady` · `TaskFinished(Filter)`) 만 있고 `Filter` 작업 제출은 없음 | N26 측정 결과에 따라 |
