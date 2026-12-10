# 논리 컴포넌트 - U2 navigation

- 인프라 (서버 · 큐 서비스 · 캐시 서버) 없음. 논리 컴포넌트 = 프로세스 안의 구성 요소 (U1 과 같음)
- C-xx = application-design 컴포넌트, LC-xx = NFR 설계용 논리 컴포넌트. LC-01 ~ 14 = U1 (`foundation/nfr-design/logical-components.md`), 이 문서 = LC-15 ~ 23 신설 + U1 LC 연동 변경
- 출처: `nfr-design-patterns.md`, 계획 `plans/navigation-nfr-design-plan.md` Q1 (X) ~ Q7 (2026-12-08T09:09:08Z)

## 1. 목록 (신설)

| LC | 이름 | 소속 (C-xx · crate) | 책임 | 스레드 |
| --- | --- | --- | --- | --- |
| LC-15 | LocalCompletion | C-28 AddressBar · `winder-core` (판정 · 후보 계산) + `winder-shell` (열거) | 자동 완성은 로컬 상위에서만 (설계 Q1-X): 순수 함수 `completion_scope(text, base, drives) -> Local(parent) \| None` (UNC · 원격 · 모르는 드라이브 · 네트워크 기준 위치의 상대 경로 = `None`), 같은 상위 재사용, 후보 계산 (최대 50, 이름순). `Local` 일 때만 `Complete(pane)` 작업 제출 | 판정 = UI 스레드 (`reduce`, 순수), 열거 = 작업 스레드 |
| LC-16 | FilterIndex (조건부) | C-05 · `winder-core` (집합 계산) + `winder-shell` (이름 목록 열거) + `winder-ui` (조회) | 활성 조건 충족 시에만 생성 (nfr-design-patterns 3절): pane 당 이름 목록 1개, 필터별 통과 항목 해시 집합 (key `Filter(pane)`), 보기 필터 콜백은 집합 조회 + 새 항목만 직접 판정 | 계산 = 작업 스레드, 조회 = 보기 필터 호출 스레드 |
| LC-17 | BrowserRetirer | C-23 ExplorerBrowserHost · `winder-ui` (`nav` 모듈 확장) | 교체된 보기 목록 (pane 당 활성 1 + 교체 ≤ 3), 순수 `retire_plan(retired, cap)`, 해제 순서 (이벤트 수신 해제 → 파괴 → 참조 해제) 를 메시지 1회에 1개씩 (`WM_APP_RETIRE`), 단계별 QPC + Warn 로그, 이전 이동 완료 · 실패 이벤트 때 즉시 해제 (U1) | UI 스레드 |
| LC-18 | SearchPreparer | C-11 ShellGateway · `winder-shell` (`check:worker-module`) | 검색어 해석 → 검색 결과 위치 생성 → 색인 범위 확인 (단계 사이 취소 확인), 작업 스레드별 검색어 해석기 지연 생성 · 보관, 결과 `SearchReady { location, indexed }` | 작업 스레드 |
| LC-19 | LocationWatcher | C-21 MainWindow · `winder-ui` (등록 · 수신) + `winder-core` (영향 판정 · 새 위치 계산) | 창당 셸 변경 알림 1개 (바탕 화면 루트, 하위 포함, 폴더 삭제 · 폴더 이름 변경 · 드라이브 제거 · 미디어 제거 · 서버 연결 끊김), 알림 PIDL 복사 후 잠금 해제, 500ms 묶음, pane 마다 순수 판정 → `LocationVanished` (확인 작업) · `LocationRenamed`. `WM_DEVICECHANGE` 볼륨 제거 = 보조 계기 | UI 스레드 (수신 · 판정), 확인 = 작업 스레드 |
| LC-20 | FolderMetrics | C-33 AppHost · `winder-app` (측정 모드 · CSV) + `winder-ui` (`FolderObserver` 연결점) | `--measure-folder` 때만 관찰자 연결: 아래 측정 지점 기록 → 시나리오별 CSV 1줄. 측정 중에만 5ms 타이머 | UI 스레드 |
| LC-21 | Strings | C-10 · `winder-core` (`strings/mod.rs` · `strings/ko.rs`) | `StrKey` → 한국어 문구 (match 표), `text` · `text_with` (`{0}` 자리), U1 사용자 문구 이관. 검사 시험 `tests/ui_strings.rs` (토큰 분석) | 전체 (읽기 전용 상수) |
| LC-22 | DriveKindTable | C-17 SystemPaths · `winder-shell` (조회) + `winder-core` (`WindowState.drives` 보관) | 드라이브 문자 26개 종류 (`Local` · `Removable` · `Remote` · `Unknown`) 를 작업 스레드에서 `GetDriveTypeW` 로 채워 `DriveKindsChanged` 명령으로 전달. 갱신 = 첫 프레임 뒤 1회 · `WM_DEVICECHANGE` (500ms 묶음) · 표에 없는 문자 입력 (묶어서 1회). 표 없음 · `Unknown` = 네트워크로 간주 | 조회 = 작업 스레드 (key `DriveKinds`), 보관 = UI 스레드 상태 |
| LC-23 | DisplayOptionsSync | C-21 · `winder-ui` | 표시 옵션 쓰기 (`SHGetSetSettings`), `WM_SETTINGCHANGE` 100ms 묶음 → 1회 읽기 → `DisplayOptionsChanged` | UI 스레드 (짧은 호출) |

### LC-20 측정 지점 (설계 Q5-A)

| 지점 | 기록 내용 | 쓰는 NFR |
| --- | --- | --- |
| `nav_call` | `Navigate` 효과로 기본 보기 이동 호출 시각 (QPC) | NFR-02 시작 |
| `nav_complete` | 이동 완료 이벤트 시각 | 참고 |
| `items_first` | 5ms 타이머로 본 보기 항목 수가 처음 0 보다 커진 시각 | NFR-02 첫 화면 (앞 단계) |
| `items_painted` | `items_first` 뒤 그릴 창이 남지 않은 첫 시각 (U1 "항목 그리기 끝" 방식) | NFR-02 첫 화면 |
| `enum_done` | 보기 `EnumDone` 시각 | NFR-02 전체 열거 |
| `filter_input` · `filter_applied` · `filter_painted` | 마지막 필터 입력, 필터 적용, 결과 반영 후 그릴 창 없음 | NFR-03 입력 지연 · 필터 |
| `completion_shown` | 완성 목록 표시 시각 | NFR-03 입력 지연 |
| `ui_max` | 시나리오 동안 LC-06 최대 처리 시간 | NFR-03 |
| `pws` · `private` | 개인 작업 집합 · `PrivateUsage` (시나리오 끝 · 유휴 뒤) | NFR-04 |

## 2. 상호작용 흐름

```text
[자동 완성] (설계 Q1-X, BR-N-09)
AddressEdit 변경 -> 100ms -> AddressEditChanged(pane, text)
reduce: scope = completion_scope(text, base, state.drives)        // 순수, 차단 없음
  None (네트워크 · 모르는 드라이브 · shell: 등) -> 목록 없음, 작업 제출 없음
       (모르는 드라이브 문자면 Effect::SubmitTask(DriveKinds) 1회 묶음)
  Local(parent) -> 같은 상위 ? 보관 목록 재사용 : SubmitTask(Complete(pane), ListSubfolders)
Worker -> Subfolders(items) -> Mailbox -> TaskFinished -> 후보 계산 (순수) -> 목록 표시

[드라이브 종류] 
첫 프레임 뒤 / WM_DEVICECHANGE (500ms 묶음) / 모르는 문자
  -> SubmitTask(DriveKinds) -> Worker: GetDriveTypeW x 26 -> DriveKindsChanged -> state.drives

[색인 검색 준비] (설계 Q2-A)
SearchSubmitted -> SubmitTask(Pane(pane), CreateSearch(spec))
Worker (LC-18): parser = thread_local 지연 생성 -> parse(query)   -> 취소 확인
                ISearchFolderItemFactory(scope, condition) -> PIDL -> 취소 확인
                scope 가 파일 시스템 경로 ? IncludedInCrawlScope : 생략 -> indexed
  -> SearchReady{ location, indexed } -> reduce -> Navigate + (indexed 아니면) 배너

[위치 감시] (설계 Q3-B)
첫 프레임 뒤: SHChangeNotifyRegister(바탕 화면, 하위 포함, 폴더 수준 이벤트) -> 창 메시지
알림 -> PIDL 바이트 복사 -> 잠금 해제 -> 500ms 묶음
  -> pane 마다 affects(pane.location, event) (순수, ItemId 앞부분)
     삭제 · 제거 계열 -> LocationVanished(pane) -> 확인 작업 (Pane key) -> 상위로 이동
     이름 변경        -> renamed_location(pane.location, old, new) (순수)
                        새 위치가 휴지통 안 ? LocationVanished : LocationRenamed
WM_DEVICECHANGE 볼륨 제거 -> 해당 드라이브 위에 있는 pane 만 확인 작업 + 드라이브 종류 갱신

[교체 보기 해제] (설계 Q6-A)
BrowseToIDList 거절 -> 새 보기 생성 · 이동 시작 -> PostMessage(WM_APP_RETIRE)
WM_APP_RETIRE -> plan = retire_plan(retired, 3) (순수)
  -> 대상 1개: Unadvise (QPC) -> Destroy (QPC) -> Release (QPC) -> Warn 로그
  -> 남았으면 PostMessage(WM_APP_RETIRE) (메시지 1회에 1개)
교체 보기의 이동 완료 · 실패 이벤트 -> 그 보기 즉시 해제 (U1)

[필터 사전 계산] (조건부, 설계 Q4-A)
FilterChanged -> 이름 목록 없음 ? SubmitTask(Filter(pane), 열거 + 집합) : SubmitTask(Filter(pane), 집합)
Worker -> filter_items (core) -> 해시 집합 -> FilterSetReady -> ApplyFilter(집합)
ShouldShow(item) -> 집합 조회 (없으면 name_matches 직접)

[측정] (설계 Q5-A)
--measure-folder <경로> --measure-scenario <이름> -> FolderObserver 연결 -> 시나리오 실행
  -> LC-20 지점 기록 -> CSV 1줄 -> 창 닫기 -> tools/measure-folder.ps1 이 10회 집계 · 판정
```

## 3. 공유 자원 · 동기화

| 자원 | 보호 방식 | 잠금 보유 시간 |
| --- | --- | --- |
| 드라이브 종류 표 | 작업 스레드 결과를 명령으로 전달, UI 스레드 상태 (`WindowState.drives`) 에만 보관 → 잠금 없음 | - |
| 검색어 해석기 | 작업 스레드 지역 (`thread_local`), 그 STA 스레드 안에서만 사용 | - |
| 교체 보기 목록 · 셸 변경 알림 등록 · 측정 관찰자 | UI 스레드 전용 | - |
| 필터 통과 집합 (조건부) | 작업 스레드가 만든 집합을 `Arc` 로 넘김, 보기 필터 콜백은 읽기만 (호출 스레드가 UI 가 아니어도 읽기 전용 공유) | - |
| 셸 변경 알림 PIDL | 알림 잠금 구간 안에서 바이트 복사 후 즉시 잠금 해제 | 복사 동안만 |
| U1 자원 | U1 3절 그대로 (TaskQueue · Mailbox · CancelToken · 로그 · COM 객체 스레드 고정) | U1 과 같음 |

## 4. 설정값 (상수, U6 에서 설정 파일 노출 여부 결정)

| 상수 | 값 | 근거 |
| --- | --- | --- |
| `HISTORY_LIMIT` | 100 | BR-N-11 |
| `HISTORY_MENU_ITEMS` | 20 | BR-N-14 |
| `COMPLETION_MAX` | 50 | BR-N-09 |
| `COMPLETION_DELAY` | 100ms | BR-N-09, NFR-03 입력 지연 |
| `FILTER_DELAY` | 150ms | BR-N-28, NFR-03 입력 지연 |
| `RETIRED_BROWSER_CAP` | pane 당 3 | BR-N-47 |
| `CHANGE_NOTIFY_BATCH` | 500ms | 설계 Q3-B |
| `DEVICE_CHANGE_BATCH` | 500ms | LC-22 (AI 판단: 장치 알림 연속 방송 묶음) |
| `SETTINGS_CHANGE_BATCH` | 100ms | AI 판단 (설계 계획 표) |
| `MEASURE_POLL` | 5ms (측정 모드만) | 설계 Q5-A |
| `FILTER_FALLBACK_TRIGGER` | UI 스레드 필터 변경 1회 > 50ms (1만 항목, Code Generation 실측) | NFR-03 필터 행 |

- 자동 완성 제한기 · 건너뛰기 표 상수 없음 (설계 Q1-X 로 불필요)

## 5. U1 논리 컴포넌트 연동 변경

| U1 LC | 변경 |
| --- | --- |
| LC-01 TaskQueue | 새 보기 작업 key (`Describe` · `Complete` · `CrumbMenu` · `DriveKinds` · `Filter`, `Pane` 의미 확장), 모두 High · 같은 key 대체 |
| LC-02 WorkerPool | 새 작업 종류 실행: 기준 폴더 해석 · 하위 폴더 열거 · 표시 이름 · 검색 준비 (LC-18) · 상위 찾기 · 드라이브 종류 (LC-22) |
| LC-05 ErrorBoundary | 새 COM 콜백 진입점 4종에 `guard_callback` |
| LC-06 UiWatchdog | 변경 없음, 측정 시나리오 판정에 사용 (LC-20 `ui_max`) |
| LC-08 StartupSequencer | 첫 프레임 뒤 지연 단계에 추가: 드라이브 종류 1회 (LC-22), 셸 변경 알림 등록 (LC-19), 표시 옵션 읽기 (LC-23) |
| LC-12 Metrics | `--measure-folder` (LC-20) 추가, `--measure-startup` 은 그대로 (NFR-01 회귀) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T09:11:17Z | 작성 (LC-15 ~ 23, 흐름 7개, U1 LC 연동 변경) | navigation-nfr-design-plan.md Q1 (X) ~ Q7 답변 2026-12-08T09:09:08Z · AI 판단 항목 |
