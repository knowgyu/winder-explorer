# U2 검증 메뉴 확장 메모 (계획 Step N25, N30 입력)

- 작성 2026-12-08, 브랜치 `u2-verify` (main fef5af6 기준)
- 범위: debug 검증 메뉴 확장 = TV-02 (Ctrl+N, NFR-07), TV-03 (새 COM 콜백 패닉 주입, NFR-08), TV-07 (해석 중 기본 보기 안 이동 · 교체 보기 4회 강제 해제, BR-N-45 · 47, NFR-04 (2) · NFR-06)
- TV-07 확장은 이 단계에서 실행하지 않음 (문서용 주소 192.0.2.x 연결 시도, 실행 직전 사용자 알림 필요). N30 에서 실행

## 1. 바꾼 파일

| 파일 | 구분 | 내용 |
| --- | --- | --- |
| `crates/winder-app/src/verify/system.rs` | 수정 | TV-02 에 Ctrl+N 부분 (`new_windows`) 추가, TV-03 용 패닉 주입 실행기 (`panic_injection`, `inject`, `open_first_item`, `TreeCandidates`) |
| `crates/winder-app/src/verify/screen.rs` | 수정 | TV-03 에서 `panic_injection` 호출, TV-07 (5) `resolve_then_view_navigation` · (6) `retire_moves`, 강제 해제 Warn 줄 해석 + 단위 시험 1개 |
| `crates/winder-app/src/verify/runner.rs` | 수정 | 이 프로세스 로그 줄 (`own_log_lines` · `own_error_lines` · `log_line_level`), 개인 작업 집합 (`memory_mb`) |
| `crates/winder-app/src/verify/mod.rs` | 수정 | 자동 실행 · 요청 실행 표 (TV-02 · 03 · 07) |
| `crates/winder-shell/src/probe.rs` | 수정 | `window_text` · `window_responds` · `terminate_process`, `view_windows` (기본 보기 폴더 보기 · 항목 창 찾기), `post_context_menu` · `cancel_mode`, `notify_folder_removed`, 패닉 주입 등록부 (`PanicSite` · `arm_panic` · `disarm_panic` · `fire_panic`, debug 전용) |
| `crates/winder-ui/src/win/probe.rs` | 수정 | `arm_callback_panic` (TV-03 기존) 을 등록부로 연결, `fire_callback_panic(PanicSite)` (`track_caller`) |
| `crates/winder-ui/src/win/explorer.rs` | 수정 | 주입 지점 6곳 (`OnViewCreated` · `Invoke` · `ShouldShow` · `QueryService` (out 포인터 비운 뒤) · `OnDefaultCommand` · `Notify`), 모두 `#[cfg(debug_assertions)]` 1줄 |
| `crates/winder-ui/src/win/tree.rs` | 수정 | 주입 지점 3곳 (`IncludeItem` · `OnAfterExpand` · `OnItemAdded`) |
| `crates/winder-ui/src/win/watcher.rs` | 수정 | 수신 진입점 `read` 에 패닉 경계 (`catch_panic`) 추가 + 주입 지점 (잠금 해제 뒤). 3절 발견 2 |
| `crates/winder-shell/src/search.rs` | 수정 | 주입 지점 1곳 (`prepare_search` 시작, 작업 실행 경계 안) |

- `app.rs` · `measure.rs` · `launch.rs` 는 건드리지 않음 (N23 · N26 병렬 작업 영역)
- 새 crate · 새 `windows` feature 없음. 사용자 문구 리터럴 없음 (검증기 · probe 는 한글 리터럴 검사 제외 경로)

## 2. 새 검사 (무엇을 · 어떻게 실행)

### 2.1 TV-02 Ctrl+N 부분 (NFR-07, BR-N-54, AC-26-1)

| 단계 | 내용 | 판정 |
| --- | --- | --- |
| 준비 | `%TEMP%\winder-verify-<pid>-ctrln` 으로 이동, 이 창 제목 기억 ("Winder - <폴더>") | - |
| Ctrl+N x3 | `Command::NewWindowRequested` 3회 (Ctrl+N 키가 단축키 표를 거쳐 내는 명령과 같음, 시스템 입력 아님) → 새 `Winder.MainWindow` 창의 PID 수집 | 새 프로세스 3개 (이 PID 아님) |
| 위치 | 새 창 제목이 이 창 제목과 같아질 때까지 (20 s) | 3/3 일치 |
| 1개 종료 | 첫 창 프로세스 강제 종료 (`TerminateProcess`) → 2 s 뒤 나머지 2개 프로세스 살아 있음 + `WM_NULL` 응답, 이 창 응답 | 모두 |
| 정리 | 나머지 `WM_CLOSE` → 10 s 안에 안 끝나면 강제 종료, 내 PC 로 돌아간 뒤 시험 폴더 삭제 | 기록 (n/3) |

- 실행: 자동 `winder.exe --verify TV-02` (debug, 실행 단축키 부분은 건너뜀) 또는 검증 메뉴 "TV-02" (Ctrl+N 부분 뒤에 기존 실행 단축키 부분까지 실행: 실제 Run 값 변경 · 전역 단축키 · 합성 키 입력)
- 시간: Ctrl+N 부분 약 15 s

### 2.2 TV-03 새 COM 콜백 패닉 주입 (NFR-08)

방식: 지점마다 debug 전용 1회 패닉을 걸고 (`winder_shell::probe::arm_panic`) 계기를 만든 뒤, 이 프로세스 (pid) 로그에서 그 지점 패닉 줄 수 · Error 줄 수 차이를 셈. 통과 = 패닉 줄 1 · Error 줄 1 · 주 창 응답. 지점이 불리지 않으면 실패가 아니라 확인 목록 (불린 뒤 풀지 못한 패닉이 남지 않게 끝나면 항상 해제). 마지막에 다음 이동 정상, 주입 없이 Home → Enter 가 하위 폴더로 이동하는지 확인

| 지점 (`PanicSite`) | 경계 | 계기 | 그 기능만 실패 = |
| --- | --- | --- | --- |
| `ViewCreated` | `OnViewCreated` | 시험 하위 폴더 v1 로 이동 | 그 보기의 보기 상태 적용 · 이벤트 연결 |
| `ViewEvents` | `DShellFolderViewEvents::Invoke` | v2 로 이동 | 이벤트 1건 (`EnumDone` 등) |
| `QueryService` | `IServiceProvider::QueryService` | v3 로 이동 | 그 보기의 호스트 콜백 찾기 1회 |
| `FolderFilter` | `IFolderFilter::ShouldShow` (실제 판정 경로, 호스트 `IncludeObject` 는 불리지 않음) | 1차 필터 'a' (새로 고침), 2차 필터 건 채 v1 열거 | 항목 1개 거르기 |
| `DefaultCommand` | `ICommDlgBrowser::OnDefaultCommand` | 기본 보기 항목 창에 Home → Enter 게시 | zip 가로채기 1회 |
| `BrowserNotify` | `ICommDlgBrowser2::Notify` | 폴더 보기에 키보드식 `WM_CONTEXTMENU` 게시 → 메뉴가 보이면 Esc (안 닫히면 `WM_CANCELMODE`) | 메뉴 뒤 되읽기 계기 1회 |
| `TreeFilter` · `TreeExpanded` · `TreeItemAdded` | `IncludeItem` · `OnAfterExpand` · `OnItemAdded` | `%SystemRoot%` 아래 폴더의 첫 하위 폴더로 이동 (트리 따라가기가 새 노드를 펼침, 지점마다 최대 3곳, 큰 폴더 제외, 셸 열거로 후보 찾기) | 항목 1개 거르기 · 따라가기 깨우기 1회 (200ms 재시도가 복구) |
| `ShellChange` | `LocationWatcher::read` (새 경계) | 시험 폴더에 하위 폴더 만들고 지움 → `SHChangeNotify(SHCNE_RMDIR)` | 알림 1건 |
| `PrepareSearch` | 작업 실행 경계 (`prepare_search`) | 검색 'a' 제출 → 끝나면 검색 닫기 | 그 검색 1회 |

- 실행: 자동 `winder.exe --verify TV-03` (또는 `safe`), 검증 메뉴 "TV-03". 시스템 입력 · 설정 · 레지스트리 변경 없음, `%TEMP%` 시험 폴더만 만들고 지움, `C:\Windows` 아래는 읽기 (이동) 만
- 시간: TV-03 전체 약 30 s (주입 부분 약 25 s)

### 2.3 TV-07 확장 (요청 실행만, 문서용 주소)

기존 (1) ~ (4) 뒤에 이어서 실행. 주소 = `\\192.0.2.<base + k>\winder-verify`, `base = 20 + (pid % 20) x 10` (단계마다 다른 주소, 캐시된 실패 방지)

| 단계 | 내용 | 판정 |
| --- | --- | --- |
| (5) BR-N-45 · U1 core 미결 2 | 시험 폴더 (하위 폴더 `sub` 1개) 로 이동 → 응답 없는 주소 입력 (`OpenPathRequested`, 해석 시작 확인) → 해석 중 기본 보기 항목 창에 Home → Enter (기본 보기 안 이동) | 10 s 안에 `sub` 도착 · 해석 끝 (취소) · 대기 띠 사라짐 |
| (5) 늦은 결과 | 해석이 원래 끝났을 시간 ((1) 걸린 시간 + 5 s, 모르면 60 s, 상한 150 s) 까지 감시 | 위치 · 해석 상태 · 새 배너 변화 없음 |
| (6) 교체 보기 4회 | 4번 반복: 응답 없는 주소로 기본 보기 이동 (대기 시작 확인) → 시험 폴더 m1 ~ m4 로 이동 (보기가 거절 → 새 보기로 교체, 교체 보기 +1) | 매회 도착 · 교체 보기 수 기대값 · 응답 없음 없음 (50ms 초과는 기록) |
| (6) 강제 해제 | UI 스레드 Warn 줄 "교체된 기본 보기 강제 해제" 의 수신 해제 · 파괴 · 참조 해제 · 합계 (QPC) | 해제 1회 합계 ≤ 50ms, 강제 해제 1건 이상 |
| (6) 메모리 | 이동 전후 개인 작업 집합 차이 (교체 보기가 늘어난 이동만) 평균 = 보기 1개당 증가, 교체 보기 3개 상태 값 | NFR-04 (2) ≤ 100MB (빌드 표기) |

- 결정 지점: 강제 해제 1회 합계 > 50ms 면 결과가 실패로 남고 노트에 "FD Q12-B (상한 없음 + 3개 초과 배너) 전환은 사용자 승인 필요" 를 적음. 검증기는 설계를 바꾸지 않음
- (3) 의 교체 보기가 150 s 안에 해제되지 않았으면 (U1 실측: 해제 안 됨) (6) 은 교체 보기 1개로 시작 → 3번째 · 4번째 이동에서 강제 해제 2건 (둘 다 판정)
- 남은 교체 보기 (최대 3개) 는 이전 이동이 끝나거나 창을 닫을 때 정리

## 3. 실행 결과 (debug, 자동 `--verify`, 2026-12-08)

| 실행 | 결과 |
| --- | --- |
| 11:01:57Z `--verify TV-02,TV-03` (PID 23584) | TV-02 Ctrl+N: 새 프로세스 3개 (245.7 ms 동안), 위치 3/3 일치, 1개 강제 종료 뒤 나머지 2/2 응답 · 이 창 응답, 시험 창 닫기 3/3 → 모두 통과. TV-03 주입: 10/11 통과, `ShouldShow` 불리지 않음 |
| 11:04:40Z `--verify TV-03` (PID 27780, 트리 후보를 셸 열거로 바꾼 뒤) | 같은 결과: 10곳 패닉 줄 1 · Error 줄 1 · 창 응답, 주입 뒤 다음 이동 52.0 ms, 주입 없이 Home → Enter = `sub` 도착. `ShouldShow` 는 1차 (필터 변경) · 2차 (다시 열거) 모두 불리지 않음 |

| 11:49:38Z `--verify TV-03` (PID 33732, main 7c1670c + 주입 지점 `ShouldShow` 로 되돌림) | 주입 11/11 통과 (`IFolderFilter::ShouldShow` 포함: 1차 필터 'a' 에서 패닉 줄 1 · Error 줄 1 · 창 응답), 주입 뒤 다음 이동 62.1 ms, 주입 없이 Home → Enter = `sub` 도착. 판정 "확인 필요" 는 기존 수동 확인 목록 (메뉴 · 가속키) 때문 |

- 트리 계기로 쓰인 폴더 (이 PC): `C:\Windows\Boot\DVD` (`IncludeItem`), `C:\Windows\Branding\Basebrd` (`OnAfterExpand`), `C:\Windows\BrowserCore\en-US` (`OnItemAdded`)
- 로그의 패닉 줄 형식: `ERROR ... 패닉 (경계 <경계 이름>, 스레드 <이름>): 검증용 의도적 패닉 (<지점>, NFR-08)`, 위치 = 주입 지점을 부른 줄 (`track_caller`)
- 판정: TV-02 · TV-03 모두 "확인 필요" (자동 항목 실패 0, 확인 목록 남음)

발견

1. (해결, 4절 뒤 기록 참고) `IFolderFilter::ShouldShow` 가 필터 변경 (보기 새로 고침) 에도, 필터를 건 채 다른 폴더를 열거할 때에도 불리지 않음 (주입 지점이 콜백 맨 앞인데 패닉 줄 0). 이름 필터 (BR-N-27 ~ 29, AC-10-1) 가 기본 보기에 전혀 적용되지 않을 가능성이 높음. ui-summary 6절에 적힌 대로 필터는 아직 화면에서 확인하지 않았음. N26 (필터 측정) · N30 에서 먼저 실제 화면으로 확인 필요 (이 Step 범위 밖이라 고치지 않음)
2. 셸 변경 알림 수신 (`WM_APP_SHELL_CHANGE` → `LocationWatcher::read`) 에 자체 경계가 없었음 (nfr-design 패턴 "셸 변경 알림 처리 진입점 = 경계" 와 다름). 패닉이면 창 프로시저 경계 (BR-F-14) 까지 올라가 창이 닫히는 구조였음 → `read` 를 `catch_panic` 으로 감쌈 (그 알림만 버림). 주입 지점은 잠금 해제 뒤 (패닉으로 잠금이 남지 않게). 주입 확인 통과

### 발견 1 해결 기록 (병합 뒤)

| 항목 | 내용 |
| --- | --- |
| 병합 직후 증상 | `--verify TV-03` 에서 `FolderFilter` 지점 "불리지 않음". 병합 때 주입을 호스트 `ICommDlgBrowser::IncludeObject` 로 옮겼기 때문 |
| 원인 | 호스트 `IncludeObject` 는 한 번도 불리지 않음 (임시 계측: 필터 측정 1회 전체 0회, `ShouldShow` 는 필터 변경 1회당 약 2만 회). 기본 보기의 항목 판정은 ExplorerBrowser 를 거쳐 `IFolderFilter::ShouldShow` 로 온다. N26 수정에서 실제로 효과가 있었던 것은 `GetViewFlags` = 0 (`CDB2GVF_NOINCLUDEITEM` 이면 판정 자체를 건너뜀). `GetViewFlags` 는 일부 보기에만 영향이 있는 것이 아니라 이 판정 전체의 켜고 끄기 |
| 수정 | `explorer.rs`: 주입을 `ShouldShow` 경계 안으로 되돌림, 쓰이지 않는 `IncludeObject` 판정 경로 (`NameFilter::include`, site 의 필터 참조) 제거 (`IncludeObject` = 항상 `S_OK`). 지점 이름 `IFolderFilter::ShouldShow` 는 실제 경로라 그대로 (`probe.rs` 설명만 보강) |
| 결과 | 11:49:38Z 실행 (위 표): `IFolderFilter::ShouldShow` 통과 |
| debug 필터 측정 `items` 10 | 측정 상태 기계의 결과 반영 판정 결함 (앞 글자 적용을 받음). 마지막 필터 손실 아님. `measure-notes.md` 3.4절 |

## 4. TV-07 확장 실행 방법 (N30, 실행 직전 사용자 알림)

- debug 빌드 (`cargo build`) → `target\debug\winder.exe` 실행 → 명령 모음 "검증" → "TV-07 응답 없는 경로의 UI 스레드 차단"
- 자동 실행 (`--verify TV-07` · `all`) 에서는 건너뜀 (기존과 같음)
- 걸리는 시간: 약 5 분 (최대 약 8 분). (1) 해석 약 42 s (U1 실측, 상한 150 s) · (2) 15 s · (3) 교체 보기 해제 대기 최대 150 s (U1: 끝나지 않음) · (5) 약 45 ~ 50 s ((1) 시간 + 5 s) · (6) 약 10 ~ 20 s
- 실행 중 창을 조작하지 않음. 결과 = 배너 + `%LOCALAPPDATA%\Winder\verify\verification-log.md` 의 TV-07 절, 강제 해제 원본 값 = 로그 `%LOCALAPPDATA%\Winder\logs\winder.log` 의 Warn 줄 "교체된 기본 보기 강제 해제"

## 5. 확인 목록 · 한계 (N30)

- 실제 Ctrl+N 키 입력, 검색 결과 화면에서 Ctrl+N (새 창 위치 = 검색 범위)
- ~~`ShouldShow` 주입 (발견 1 해결 뒤 다시 실행)~~ → 병합 뒤 실행 통과 (3절 11:49:38Z)
- (5) 의 기본 보기 안 이동은 항목 창에 키 메시지를 게시해 만든 것. 실제 더블클릭 · 키 입력으로 같은 상황 (해석 중 대기 띠가 보일 때 하위 폴더 열기) 을 한 번 확인
- 트리 주입 지점은 처음 펼치는 노드가 있어야 불림 (같은 프로세스에서 TV-03 을 다시 실행하면 후보가 이미 펼쳐져 확인 목록으로 넘어갈 수 있음)
- 중지 (`StopLoading`) 로 응답 없는 이동을 멈추는 경우의 교체 · 해제는 이번 확장에 없음 (계획 N25 범위 밖, 필요하면 N30 수동 확인)
