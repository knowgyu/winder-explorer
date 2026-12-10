# 진입점 · 도구 요약 - U2 navigation (`winder-app`, `tools`)

- 계획 Step N23 (폴더 측정 모드) · N24 (측정 스크립트 · 검사 규칙) · N25 (검증 메뉴 확장) · N26 (필터 측정 · LC-16 대안) 결과 + N28 · N29 문서 (`aidlc-docs/construction/plans/navigation-code-generation-plan.md` 5절 · 6절)
- 기준 코드: main 7c1670c (U2 Phase A ~ D 병합). 구조 = U1 `aidlc-docs/construction/foundation/code/app-summary.md` 와 같음, 이 문서는 U2 변경분만
- 세부 기록 (원본): 측정 = `measure-notes.md`, 검증 확장 = `verify-notes.md`, 스크립트 · 검사 규칙 = `shell-summary.md` 5절
- 기준: nfr-design LC-20 (FolderMetrics) · LC-16 (필터 조건부 대안) · 패턴 "새 COM 콜백 경계", nfr-requirements NFR-02 · 03 · 04 · 06 · 07 · 08 · 13
- `#![forbid(unsafe_code)]` 유지: 측정 · 검증에 필요한 Win32 호출은 `winder-ui` (`FolderDriver`, `win/app/folder_measure.rs`) · `winder-shell` (`probe`) 공개 API 로만. 새 crate · 새 `windows` feature 없음
- 사용자 안내 (탐색 사용법 · 단축키 · 폴더 측정 · 검증 실행) = workspace 루트 `README.md`

## 1. 파일

| 파일 | 구분 | 주요 항목 | 내용 | Step |
| --- | --- | --- | --- | --- |
| `src/launch.rs` | 수정 | `FolderScenario` (`name` · `parse`), `FolderArgs`, `AppArgs.folder` | `--measure-folder <경로>` · `--measure-scenario <이름>` 해석, `--measure-out` · `--measure-idle` 은 두 측정 모드 공용 (`FolderArgs.common`), 폴더 측정이 있으면 시작 측정 끔. 진단 문구 3곳 `check:diagnostic-context` 표시 (N21) | N23 · N21 |
| `src/main.rs` | 수정 | `run_window` | `config.folder_observer` = `FolderMeasureObserver`, 시작 관찰자 우선순위 (2절). `--hotkey-off` 출력 문구 → `StrKey::HotkeyOffDone` · `HotkeyOffFailed` (N21) | N23 · N21 |
| `src/measure.rs` | 수정 | `append_row(path, header, row)`, `csv_path`, `profile`, `spawn` | 시작 · 폴더 측정이 CSV 쓰기 · 메모리 도구를 함께 쓰도록 머리줄을 인수로 | N23 |
| `src/measure/folder.rs` | 신규 | `FolderRun` (`new` · `point` · `step` · `metrics` · `finished`), `Probe`, `Action`, `FolderMetrics` (`filter_thread`), `FolderMeasureObserver`, `CSV_HEADER`, `DEFAULT_CSV`, `csv_row` | 폴더 측정 모드 (LC-20): 시나리오 5종 순수 상태 기계 + 관찰자 (3절) | N23 · N26 |
| `src/verify/system.rs` (debug) | 수정 | `new_windows`, `panic_injection`, `inject`, `open_first_item`, `TreeCandidates` | TV-02 Ctrl+N 부분 (NFR-07), TV-03 패닉 주입 실행기 (NFR-08) | N25 |
| `src/verify/screen.rs` (debug) | 수정 | `tv03` (주입 호출), `resolve_then_view_navigation`, `retire_moves`, 강제 해제 Warn 줄 해석 | TV-07 확장 (5) · (6) (BR-N-45 · 47, NFR-04 (2) · NFR-06) | N25 |
| `src/verify/runner.rs` (debug) | 수정 | `own_log_lines` · `own_error_lines` · `log_line_level`, `memory_mb`. `resolve` = shell `resolve_path(text, None, ..)` + `into_folder` | 이 프로세스 로그 줄 세기 (패닉 · Error 줄 차이), 개인 작업 집합. shell 시그니처 변경 반영 (N11) | N25 · N11 |
| `src/verify/mod.rs` (debug) | 수정 | 모듈 문서 표 | 자동 실행 · 요청 실행 표에 TV-02 · 03 · 07 의 U2 부분 (동작 변경 없음) | N25 |
| `tools/measure-folder.ps1` | 신규 | `-Scenario` · `-Runs` · `-WarmupRuns` · `-IdleSeconds` · `-Exe` · `-Build` · `-Out` · `-PauseMs` · `-KeepFiles` · `-CheckFixtures` | 시험 파일 생성 → 시나리오마다 N회 → 중앙값 · 최소 · 최대 → 판정 → 시험 파일 삭제 (4절) | N24 · N23 · N26 |
| `tools/check.ps1` | 수정 | `Find-Violation -SkipComments` | 작업 스레드 모듈 규칙 대상 API 추가, 레지스트리 쓰기 위치 규칙 (6절) | N24 |

- U2 에서 바꾸지 않은 것: `build.rs` · `winder.manifest` · `Cargo.toml` (의존성 그대로), 종료 코드, 시작 순서 (U1 app-summary 2절)

## 2. 명령줄 옵션 (U2 추가분)

| 옵션 | 처리 | 빌드 | 내용 |
| --- | --- | --- | --- |
| `--measure-folder <경로>` | 앱 | 모두 | 폴더 측정 모드 (3절). 값 없음 = Warn, 측정 없음 |
| `--measure-scenario <이름>` | 앱 | 모두 | `navigate` (기본) · `idle` · `filter` · `complete` · `zip` (대소문자 무시). 모르는 이름 = Warn + 측정 없이 보통 창 |
| `--measure-out <파일>` | 앱 | 모두 | 두 측정 모드 공용. 기본 = `%LOCALAPPDATA%\Winder\verify\` 아래 `startup-runs.csv` (시작) · `folder-runs.csv` (폴더) |
| `--measure-idle <초>` | 앱 | 모두 | 두 측정 모드 공용 (상한 3600). 폴더 측정은 시나리오와 관계없이 기록 뒤 유휴 대기 (스크립트는 idle 시나리오에만 넘김) |

- 폴더 측정 경로는 주 창 시작 경로가 되지 않음 (앱 옵션으로 먼저 떼어 냄). 시나리오 이름이 틀리면 그 경로는 버려지고 나머지 인수로 보통 창
- 관찰자 우선순위: 폴더 측정 (`folder_observer`) > 시작 측정 (`--measure-startup`) > 자동 검증 (`--verify`, debug). 폴더 측정이 있으면 시작 측정 · 자동 검증 관찰자를 붙이지 않음 (검증 실행 함수 설치 = 메뉴 실행은 그대로)
- `--verify` 의 형식 (`safe` · `all` · 목록) 은 U1 그대로

## 3. 폴더 측정 모드 (`--measure-folder`, LC-20)

| 항목 | 내용 |
| --- | --- |
| 흐름 | 주 창의 `FolderObserver` 로 붙음 → 첫 폴더 표시 (`ready`) 뒤 1초 쉼 → 시나리오 실행 → `Finish` → 별도 스레드에서 메모리 · (유휴 대기) · CSV 1줄 → 창 닫기 (종료 코드 0) |
| 상태 기계 | `FolderRun::step(&Probe) -> Vec<Action>`: 관찰 값 (`ready` · 드라이브 종류 앎 · 항목 수 · 그릴 창 남음 · UI 최대 · 필터 판정 기록) 과 측정 지점 (`FolderPoint`: 이동 호출 · 이동 완료 · `EnumDone` · 필터 적용 · 완성 목록 표시 등) 만 보는 순수 코드. 화면 조작 = `Action` (`ResetUiMax` · `Open` · `TypeFilter` · `BeginAddress` · `TypeAddress` · `ScrollToEnd` · `Finish`) |
| UI 연결 | `winder-ui` `FolderDriver` (관찰 · 조작) + `win/app/folder_measure.rs`. 관찰자가 없으면 연결점 = 스레드 지역 `bool` 1회 확인 (정상 실행 비용 거의 없음), 측정 중에만 5ms 관찰 타이머 |
| 입력 흉내 | 주소 제출 = `AddressSubmitted` (Enter 와 같음), 필터 = 검색창 Edit 글자 바꾸기 (`EN_CHANGE` → 150ms → `FilterChanged`), 자동 완성 = 주소창 편집 시작 + Edit 글자 바꾸기 (100ms 지연), 스크롤 = `IFolderView::SelectItem(마지막, SVSI_ENSUREVISIBLE)`. 시스템 입력 (`SendInput`) 없음 |
| `ui_max_ms` | LC-06 감시기의 메시지별 막힌 시간을 측정 구간 (첫 조작 ~ 끝 + 500ms) 동안만 모은 최대 |
| 한도 | 첫 관찰부터 60초. 넘으면 잰 값만 쓰고 `timed_out` = 1 (빈 칸 = 못 잼) |

| 시나리오 | 진행 | 판정 열 (기준 시각) |
| --- | --- | --- |
| `navigate` | 내 PC 시작 → 주소 제출 → 이동 호출 · 이동 완료 · 항목 처음 보임 · 항목 그리기 끝 · `EnumDone` | `items_painted_ms` · `enum_done_ms` (이동 호출) |
| `filter` | 이동 → 0.5초 → (A) `file-00999` 10자 30ms 간격 → 결과 반영 → 필터 지움 → (B) 같은 10자 200ms 간격 (글자마다 적용) → 결과 반영 | `filter_painted_ms` ((A) 마지막 입력), `items` (AC-10-1 회귀) |
| `complete` | 주소창 편집 시작 (`<경로>\`) → `dir-0` 5자 30ms 간격 → 완성 목록 표시 (드라이브 종류 표를 안 뒤) | `completion_shown_ms` (마지막 입력) |
| `zip` | `navigate` 와 같음 + 0.5초 뒤 끝까지 스크롤 → 그리기 끝 | 시간 · 메모리 기록, `ui_max_ms` |
| `idle` | `navigate` 와 같음 → 메모리 → `--measure-idle` 초 유휴 → 메모리 | `idle_pws_mb` |

CSV 열 (`folder.rs` `CSV_HEADER`, 열 순서 고정, 시간 ms · 메모리 MB, 없는 값 = 빈 칸)

| 열 | 내용 |
| --- | --- |
| `utc` · `profile` · `pid` · `scenario` · `folder` | 기록 시각, `release` · `debug`, 프로세스 ID, 시나리오, 시험 경로 |
| `items` · `ui_max_ms` | 끝났을 때 보기 항목 수, 측정 구간 UI 단일 작업 최대 |
| `items_first_ms` · `items_painted_ms` · `nav_complete_ms` · `enum_done_ms` | 이동 호출 기준: 항목 처음 보임 (참고) · 항목 그리기 끝 (NFR-02 첫 화면) · 이동 완료 (참고) · 전체 열거 (NFR-02) |
| `filter_applied_ms` · `filter_painted_ms` · `filter_step_painted_ms` | (A) 마지막 입력 → 필터 적용 시작 (참고) · 결과 반영 (NFR-03), (B) 마지막 입력 → 결과 반영 (참고) |
| `filter_thread` · `filter_ui_calls` · `filter_other_calls` · `filter_ui_ms_max` · `filter_other_ms_max` | 보기 필터 판정 호출 스레드 (`ui` · `other` · `both` · `none`) · 호출 수 · 변경 1회당 판정 시간 최대 (N26 대안 판단용) |
| `completion_shown_ms` · `scroll_painted_ms` | 마지막 주소 입력 → 완성 목록 (NFR-03), 스크롤 → 그리기 끝 (zip 참고) |
| `timed_out` · `pws_mb` · `private_mb` · `idle_s` · `idle_pws_mb` · `idle_private_mb` | 한도 초과 (1), 측정 직후 메모리, 유휴 초 · 유휴 뒤 메모리 (NFR-04 (1)) |

## 4. 측정 스크립트 (`tools/measure-folder.ps1`)

| 항목 | 내용 |
| --- | --- |
| 시험 파일 | `%TEMP%\winder-measure\`: `files-10000\` (빈 파일 1만, navigate · filter · zip 원본), `files-1000\` (idle), `dirs-1000\` (빈 하위 폴더 1천, complete), `zip-10000.zip` · `zip-1gb.zip` (`System.IO.Compression.ZipFile`). 디스크 약 2.5GB, 끝나면 삭제 (`-KeepFiles` = 남김) |
| 실행 | 회마다 `ProcessStartInfo.ArgumentList` 로 `--measure-folder <경로> --measure-scenario <이름> --measure-out <csv>` (idle 은 `--measure-idle <초>`), 앞 프로세스가 끝난 뒤 다음 회. 회당 한도 120초 + 유휴 초 (넘으면 강제 종료 후 기록 없음) |
| 횟수 | 시나리오마다 `-Runs` (기본 10), zip 은 zip 2개 각각, idle 1회. 처음 `-WarmupRuns` (기본 1) 회는 판정에서 뺌 |
| 판정 (release) | navigate: `items_painted_ms` 중앙값 ≤ 200, `enum_done_ms` 중앙값 ≤ 1000 / filter: `filter_painted_ms` 중앙값 ≤ 350, `items` 최대 ≤ 1 / complete: `completion_shown_ms` 중앙값 ≤ 300 / idle: `idle_pws_mb` ≤ 100 / zip: 기록만 / 모든 시나리오: `ui_max_ms` 최대 ≤ 50 |
| 출력 | 시나리오별 표 (중앙값 · 최소 · 최대 · n, filter 는 N26 열 · 판정 호출 스레드, zip 은 `scroll_painted_ms`) + 판정 줄. debug 값이면 주의 |
| 종료 코드 | 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 빌드 실패 · 시험 파일 생성 실패 · 측정 줄 없음 · 판정 열 없음). `-CheckFixtures` = 시험 파일 생성 · 삭제만 (0 · 2) |

## 5. 검증 실행기 확장 (debug 전용, TV-02 · 03 · 07)

| TV | 자동 실행 (`--verify`) | 검증 메뉴에서 직접 시작할 때만 | 자동 확인 · 측정 |
| --- | --- | --- | --- |
| TV-02 (U2 부분) | Ctrl+N 부분 실행 (U1 은 TV-02 전체 건너뜀) | Ctrl+N 부분 뒤 U1 실행 단축키 부분 | `%TEMP%\winder-verify-<pid>-ctrln` 으로 이동 → `Command::NewWindowRequested` 3회 (Ctrl+N 키가 내는 명령, 시스템 입력 아님) → 새 프로세스 3개 (이 PID 아님) · 새 창 제목 = 이 창 제목 (20 s) 3/3 → 1개 `TerminateProcess` 뒤 2 s 나머지 2개 · 이 창 `WM_NULL` 응답 → 나머지 `WM_CLOSE` (10 s, 안 끝나면 강제 종료) (BR-N-54, NFR-07, AC-26-1) |
| TV-03 (U2 부분) | 실행 (U1 부분 뒤) | - | `PanicSite::U2` 11곳마다 debug 1회 패닉 (`winder_shell::probe::arm_panic`) → 계기 → 이 프로세스 로그의 그 지점 패닉 줄 1 · Error 줄 1 · 주 창 응답. 불리지 않은 지점 = 실패가 아니라 확인 목록 (끝나면 항상 해제). 마지막에 주입 없이 다음 이동 · Home → Enter 하위 폴더 이동 확인 (NFR-08) |
| TV-07 (U2 부분) | 건너뜀 (U1 과 같음) | 기존 (1) ~ (4) 뒤 (5) · (6) | (5) 해석 중 기본 보기 안 이동 → 10 s 안 도착 · 해석 취소 · 대기 띠 사라짐, 늦은 결과 감시 (위치 · 해석 상태 · 배너 변화 없음) (BR-N-45). (6) 응답 없는 이동 → 다른 폴더 이동 4회 → 교체 보기 수 · 강제 해제 1회 합계 ≤ 50ms (QPC, 로그 Warn "교체된 기본 보기 강제 해제") · 보기 1개당 메모리 증가 (BR-N-47, NFR-04 (2) · NFR-06). 주소 = `\\192.0.2.<base + k>\winder-verify`, `base = 20 + (pid % 20) x 10` |

TV-03 주입 지점 (`PanicSite::U2`, 지점 = `winder-ui` · `winder-shell` 의 `#[cfg(debug_assertions)]` 1줄)

| 지점 | 경계 (실제 위치, 7c1670c) | 계기 |
| --- | --- | --- |
| `ViewCreated` · `ViewEvents` · `QueryService` | `OnViewCreated` · `DShellFolderViewEvents::Invoke` · `IServiceProvider::QueryService` (out 포인터 비운 뒤) | 시험 하위 폴더 v1 · v2 · v3 로 이동 |
| `FolderFilter` | `ICommDlgBrowser::IncludeObject` (N26 수정 뒤 이름 필터의 실제 판정 경로. 보고서 이름은 아직 `IFolderFilter::ShouldShow`, 8절) | 1차 필터 'a' (새로 고침), 2차 필터 건 채 v1 이동 |
| `DefaultCommand` | `ICommDlgBrowser::OnDefaultCommand` | 기본 보기 항목 창에 Home → Enter 게시 |
| `BrowserNotify` | `ICommDlgBrowser2::Notify` | 키보드식 `WM_CONTEXTMENU` → Esc (안 닫히면 `WM_CANCELMODE`) |
| `TreeFilter` · `TreeExpanded` · `TreeItemAdded` | `IShellItemFilter::IncludeItem` · `OnAfterExpand` · `OnItemAdded` | `%SystemRoot%` 아래 처음 펼칠 폴더로 이동 (지점마다 최대 3곳, 셸 열거로 후보) |
| `ShellChange` | `LocationWatcher::read` (N25 에서 경계 추가) | 시험 폴더에 하위 폴더 만들고 지움 → `SHChangeNotify(SHCNE_RMDIR)` |
| `PrepareSearch` | 작업 실행 경계 (`prepare_search` 시작) | 검색 'a' 제출 → 검색 닫기 |

- 환경 영향: TV-02 Ctrl+N · TV-03 은 `%TEMP%` 시험 폴더만 만들고 지움, `C:\Windows` 아래는 이동 (읽기) 만, 시스템 입력 · 설정 · 레지스트리 변경 없음. TV-07 확장은 문서용 주소 (TEST-NET-1) 로 SMB 연결 시도 → 실행 직전 사용자 알림 (계획 7절)
- 결정 지점 (TV-07 (6)): 강제 해제 1회 합계 > 50ms 면 실패로 남기고 "FD Q12-B (상한 없음 + 3개 초과 배너) 전환은 사용자 승인 필요" 메모. 검증기는 설계를 바꾸지 않음

## 6. 검사 규칙 (U2 추가)

| 위치 | 규칙 | 근거 |
| --- | --- | --- |
| `tools/check.ps1` | 작업 스레드 모듈 규칙 대상 API 추가: `SearchFolderItemFactory`, `IQueryParserManager` · `QueryParserManager`, `CSearchManager` · `ISearchManager`, `ParseDisplayName` → `winder-ui` · `winder-app` 0건, `winder-shell` 은 `check:worker-module` 모듈만 | AC-33-4 |
| `tools/check.ps1` | 레지스트리 쓰기 API (`Reg(SetValue\|CreateKey\|DeleteValue\|DeleteKey\|DeleteTree\|...)*`, `SH(SetValue\|DeleteKey\|...)*`) 는 `crates/winder-shell/src/registry.rs` 에만 (모든 crate `src` · `tests`, 주석 줄 제외) | NFR-13, BR-N-25 (표시 옵션 = `SHGetSetSettings` 만) |
| `winder-core/tests/keymap.rs` | 기본 단축키 표 같은 맥락 · 같은 키 중복 0건 (`find_conflicts`) | BR-N-56, AC-26-2 |
| `winder-core/tests/ui_strings.rs` | 4 crate `src` 의 한글 리터럴 = 문자열 표 · 진단 호출 (로그 · 오류 문맥 · `check:diagnostic-context`) 안에만. `winder-app/src/verify/` 는 제외 경로 | AC-27-4 · 27-5, LC-21 |
| `winder-app/src/measure/folder.rs` (측정 판정) | filter `items` 최대 ≤ 1: 보기 필터 콜백은 실제 셸이 필요해 단위 시험 대신 측정 판정으로 회귀 검사 | AC-10-1 (N26 결함 재발 방지) |

- `winder-app` 이 U2 에서 쓰는 한글 리터럴: `launch.rs` 진단 3곳 (`check:diagnostic-context`), `verify/` (제외 경로), 로그 매크로 안 (`measure/folder.rs`). 사용자 문구 리터럴 없음

## 7. 실행 방법

| 무엇 | 명령 | 빌드 · 주의 |
| --- | --- | --- |
| 폴더 측정 전체 (N30 입력) | `pwsh -NoProfile -File tools/measure-folder.ps1 -Build` | release. 약 2.5GB 시험 파일, 띄운 창은 앱이 스스로 닫음 |
| 시나리오 일부 | `pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario navigate,filter -Runs 10` | release |
| 유휴 메모리 | `pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario idle -IdleSeconds 60` | release, 1회 |
| 시험 파일만 확인 | `pwsh -NoProfile -File tools/measure-folder.ps1 -CheckFixtures` | exe 실행 없음 |
| 1회 직접 | `target\release\winder.exe --measure-folder <경로> --measure-scenario filter --measure-out <csv>` | 시험 폴더는 직접 준비 |
| 시작 시간 회귀 (NFR-01) | `pwsh -NoProfile -File tools/measure-startup.ps1 -Build` | U1 그대로 |
| TV-02 Ctrl+N · TV-03 주입 | `cargo run -p winder-app -- --verify "TV-02,TV-03"` (또는 `--verify safe` = TV-03 포함) | debug. 새 창 3개가 잠깐 보임, TV-03 약 30 s · Ctrl+N 약 15 s |
| TV-02 실행 단축키 부분 | debug exe → 명령 모음 "검증" → TV-02 | 실제 Run 값 · 전역 단축키 · 합성 키 입력 (U1 과 같음) |
| TV-07 확장 | debug exe → 명령 모음 "검증" → "TV-07 응답 없는 경로의 UI 스레드 차단" | 약 5분 (최대 약 8분), 실행 직전 사용자 알림, 실행 중 창 조작 금지. 결과 = `%LOCALAPPDATA%\Winder\verify\verification-log.md` TV-07 절 + 로그 Warn 줄 |
| 표시 옵션 쓰기 왕복 | `cargo test -p winder-shell --test display -- --ignored` | Windows 전역 설정 (탐색기 · 파일 대화상자 공유) 을 잠시 바꾸고 원래 값 복원 (guard). 사용자 알림 뒤 1회 |
| 전체 검사 | `pwsh -NoProfile -File tools/check.ps1` | fmt → clippy → test → 소스 검사 |

## 8. 시험 · 측정 결과

`winder-app` 단위 시험 (U2 추가 10개)

| 파일 | 수 | 내용 |
| --- | --- | --- |
| `src/launch.rs` | 5 (+2) | 폴더 측정 경로 · 시나리오 · 공용 옵션 (대소문자 무시, 폴더 측정 우선, 시험 경로가 시작 경로가 되지 않음), 기본 `navigate` · 모르는 시나리오 · 값 없음 = 문제 1건 · 5종 이름 왕복 |
| `src/measure/folder.rs` | 7 (신규) | navigate 기준 시각 · 끝 500ms 지켜봄, 그리기 끝 = 다음 관찰부터, filter 빠름 · 느림 입력과 변경별 추적, complete 는 드라이브 종류를 안 뒤 · 마지막 글자 기준, zip 스크롤 뒤 그리기, 한도 초과 = 잰 값만, CSV 행 열 수 = 머리줄 |
| `src/verify/screen.rs` (debug) | 1 (신규) | 강제 해제 Warn 줄 단계 시간 해석 |

측정 결과 (`measure-notes.md` 2절 · 3절. 2026-12-08, Windows 11 Home 10.0.26300, 로컬 SSD, release, 브랜치 `u2-measure` 최종 코드 = 병합 전, 스크립트 종료 코드 0, 첫 1회 제외 9회)

| 시나리오 · 지표 | 중앙값 (최소 ~ 최대) | 기준 | 판정 |
| --- | --- | --- | --- |
| navigate 첫 화면 `items_painted_ms` (1만 항목) | 106.1 (104.9 ~ 130.0) | 중앙값 ≤ 200 (NFR-02) | 통과 |
| navigate 전체 열거 `enum_done_ms` | 71.0 (69.3 ~ 84.0) | 중앙값 ≤ 1000 (NFR-02) | 통과 |
| navigate `ui_max_ms` | 22.5 (21.6 ~ 24.0) | 최대 ≤ 50 | 통과 |
| filter 마지막 입력 → 결과 반영 (지연 150 포함) | 259.2 (253.8 ~ 266.4) | 중앙값 ≤ 350 (NFR-03) | 통과 |
| filter 결과 항목 수 `items` | 1 | ≤ 1 (AC-10-1) | 통과 |
| filter `ui_max_ms` | 48.1 (46.9 ~ 49.8) | 최대 ≤ 50 (AC-10-3) | 통과 (여유 0.2, 병합 뒤 초과: 9절) |
| complete 마지막 입력 → 완성 목록 (지연 100 포함) | 122.8 (118.6 ~ 134.8) | 중앙값 ≤ 300 (NFR-03) | 통과 |
| complete `ui_max_ms` | 3.5 (3.2 ~ 4.5) | 최대 ≤ 50 | 통과 |
| zip-10000 첫 화면 · 전체 열거 | 679.6 · 1,256.7 | 기록만 (NFR-06) | 기록 |
| zip-10000 `ui_max_ms` · 개인 작업 집합 | 26.6 · 15.1 MB | 최대 ≤ 50 · 기록 | 통과 · 기록 |
| zip-1gb 첫 화면 · 전체 열거 · `ui_max_ms` | 61.2 · 49.7 · 26.4 | 기록 · 기록 · 최대 ≤ 50 | 기록 · 통과 |
| idle 1천 항목 자세히 보기 60초 유휴 뒤 개인 작업 집합 | 9.6 MB (1회) | ≤ 100 MB (NFR-04 (1)) | 통과 |

- N26 필터 결과: 이름 필터가 기본 보기에 전혀 걸리지 않던 결함 (site 의 `ICommDlgBrowser` 가 `IFolderFilter` 경로를 가림) 을 `IncludeObject` 경로로 수정 → LC-16 대안 발동 (작업 스레드 통과 집합 + UI 스레드 조회). 변경 1회당 UI 판정 시간 25.8 → 9.7ms, `ui_max_ms` 최대 85.6 → 49.8ms, 입력 지연 253.5 → 259.2ms (`measure-notes.md` 3절)
- zip-10000 은 셸 zip 폴더 자체가 느림 (이동 완료까지 약 610ms, 열거 약 1.26 s), UI 단일 작업은 31ms 이하 → 시간 재합의 여부는 N30 판단

검증 결과 (`verify-notes.md` 3절, debug 자동 `--verify`, 2026-12-08, 병합 전 브랜치 `u2-verify`)

| 실행 | 결과 |
| --- | --- |
| TV-02 Ctrl+N | 새 프로세스 3개 (245.7 ms 동안), 위치 3/3, 1개 강제 종료 뒤 나머지 2/2 · 이 창 응답, 시험 창 닫기 3/3 → 자동 항목 모두 통과 (판정 "확인 필요": 실제 키 입력 확인 목록) |
| TV-03 주입 | 10/11 지점 패닉 줄 1 · Error 줄 1 · 창 응답, 주입 뒤 다음 이동 52.0 ms, 주입 없이 Home → Enter = `sub` 도착. `FolderFilter` 는 당시 `ShouldShow` 에 있어 불리지 않음 (N26 결함과 같은 원인) |
| TV-03 발견 | 셸 변경 알림 수신 (`LocationWatcher::read`) 에 자체 경계가 없었음 → `catch_panic` 경계 추가, 주입 확인 통과 |

## 9. 남은 항목 · 한계

| 항목 | 상태 | 처리 |
| --- | --- | --- |
| filter `ui_max_ms` (NFR-03 · AC-10-3, 50ms) | 병합 뒤 (7c1670c) release 측정에서 약 51 ~ 55ms 로 기준 초과 (병합 전 브랜치 48.1). 남은 시간 대부분은 `IShellView::Refresh` 동기 다시 채우기 | 다른 작업자가 필터 경로 (`explorer.rs` · `app.rs`) 조사 중. 결과에 따라 이 문서 8절 · `measure-notes.md` 갱신 필요 |
| TV-07 확장 실행 | 구현만, 실행 안 함 (문서용 주소 SMB 연결 시도) | N30 에서 실행 직전 사용자 알림 뒤 1회 (7절 명령) |
| 표시 옵션 쓰기 왕복 | `#[ignore]` 시험으로만 있음, 실행 안 함 (Windows 전역 설정) | N30 에서 사용자 알림 뒤 1회, 원래 값 복원 확인 |
| TV-03 `FolderFilter` 재확인 | 8절 결과는 병합 전 (`ShouldShow` 지점). 지금 주입 지점은 `IncludeObject` | N30 에서 `--verify TV-03` 다시 실행해 11/11 확인 |
| 폴더 측정 재실행 | 8절 값은 병합 전 브랜치 | N30 에서 7c1670c 이후 코드로 `measure-folder.ps1` 전체 + `measure-startup.ps1` (NFR-01 회귀) |
| zip-10000 시간 | 첫 화면 약 680ms · 열거 약 1.26 s (셸 zip 폴더 비용) | NFR-06 판정은 UI 응답만 통과, 시간 기준 재합의 여부는 N30 |

- 측정하지 않은 것: zip "복사 시작 중 UI 응답" (파일 조작은 이후 unit, 측정 모드는 파일을 쓰지 않음), Ctrl+N 실제 키 입력 · 검색 결과 화면에서 Ctrl+N (N30 사용자 확인), 응답 없는 이동을 중지 (`StopLoading`) 로 멈출 때의 교체 · 해제 (N25 범위 밖)
- 측정 모드 UI 연결점 (`folder_measure.rs`) 은 단위 시험 대신 실제 실행 값으로 확인. 순수 상태 기계 · CSV · 명령줄은 8절 단위 시험
- 트리 주입 지점은 처음 펼치는 노드가 있어야 불림 (같은 프로세스에서 TV-03 을 다시 실행하면 확인 목록으로 넘어갈 수 있음)
- 폴더 측정의 `--measure-idle` 은 모든 시나리오에 적용됨 (스크립트는 idle 에만 넘김). shell-summary 5절 "idle 만" 은 스크립트 기준 설명
