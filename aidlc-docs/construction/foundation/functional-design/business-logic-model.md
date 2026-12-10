# 비즈니스 로직 모델 - U1 foundation

## 1. 시작 흐름 (BR-F-01 ~ BR-F-08)

```text
main
 |- Logger.init (실패해도 계속)            -> timing[LogInit]
 |- install_panic_hook
 |- os_build < 22621 ?  -> 안내 -> exit 2
 |- 상주 실행 인수 ?     -> run_agent (창 없음, BR-F-48) -> 종료
 |- --hotkey-off ?      -> disable (창 없음, BR-F-42 · 46) -> 종료
 |- COM init (STA)      실패 -> 안내 -> exit 3
 |- WindowStore.initial (시작 위치 = 내 PC, 명령줄 경로는 작업 스레드에서 해석 BR-F-06 · 82)
 |- MainWindow.create   실패 -> 안내 -> exit 3
 |    |- ExplorerBrowserHost.create  실패 -> exit 3
 |    |- NavTree.create              실패 -> exit 3
 |- 첫 프레임 표시 -> timing[FirstFrame]
 |- Info "startup total=..."
 |- LaunchHotkey.status() == PathMismatch && 닫은 적 없는 쌍 ? -> 배너
 '- 메시지 루프 (WM_SETHOTKEY 는 기본 처리에 넘기지 않음, BR-F-49)
```

## 2. 명령 처리 흐름 (단방향)

1. 창 메시지 · COM 이벤트 · 작업 결과 → `Command`
2. `reduce(state, command)` → `(state', effects)` (core, 순수)
3. MainWindow 가 `state'` 를 화면에 반영, `effects` 를 순서대로 실행
4. `SubmitTask` → TaskRunner → 결과 `TaskFinished` 명령으로 1 로

### 작업 결과 처리 (BR-F-32 ~ BR-F-35)

```text
reduce(TaskFinished(key, gen, outcome)):
  if table[key].current != gen  -> 버림 (상태 변화 없음)
  match outcome:
    Items(batch, last) -> 항목 반영, first_result_seen = true, 대기 표시 해제
    Done               -> 완료 표시
    Failed(err)        -> 실패 표시 (기능 단위), 효과 없음
    Cancelled          -> 아무것도 안 함

reduce(TaskSlow(key)):
  if !table[key].first_result_seen -> 대기 표시
```

### 이동 대기 · 트리 연결 · 경로 해석 (BR-F-80 ~ BR-F-83)

```text
reduce(NavigationPending(pane))     -> pane 대기 표시 (BR-F-83)
reduce(LocationChanged(pane, loc))  -> 대기 표시 해제, 화면 반영 시 트리 선택 동기화 (SetItemState, BR-F-81)
reduce(NavigationFailed(pane, err)) -> 대기 표시 해제, 실패 안내
  (취소 = 다른 폴더로 이동: 새 이동이 이전 이동을 대체)

NavTree.OnSelectionChanged(item):   // 화면 계층 (NavTree), BR-F-80
  if now - last_user_input (OnItemClick | OnKeyboardInput) > 2s -> 무시 (시작 직후 자동 선택 포함)
  if item == pane.location -> 무시
  else -> pane 이동

경로 해석 (주소 입력 · 세션 복원 · 명령줄, BR-F-82):
  SubmitTask(Pane(pane), ResolvePath(text))   // UI 스레드에서 SHParseDisplayName 등 호출 안 함
  Resolved(item) -> pane 이동 / Failed -> 안내, 현재 위치 유지
  300ms 안에 결과 없음 -> TaskSlow -> 대기 표시 · 취소 가능 (BR-F-35)
```

## 3. 실행 단축키 켜기 · 끄기 · 상주 프로세스 (BR-F-40 ~ BR-F-49)

```text
enable(combo, exe):                          // 조합 변경도 같은 경로
  validate(combo)?                           // BR-F-47, 거부 -> 오류
  (started, reg) = agent.start_or_reregister(combo)   // BR-F-48
  if reg == ERROR_HOTKEY_ALREADY_REGISTERED:
     if started -> agent.stop()              // 실행 중이던 상주 프로세스는 이전 조합 유지
     return HotkeyTaken                      // Run 값은 쓰지 않음
  before = read(run_value)
  if points_to_current_exe(before) -> return Ok
  created = false
  if !backup_exists():
     save_backup(points_to_winder(before) ? Absent : before); created = true
  write(run_value, quote(exe) + " " + agent_arg)
  if write 실패 || read(run_value) != expected:
     write(run_value, before)                // 직전 상태로 되돌림 (Absent 면 값 삭제)
     if created -> delete_backup()
     if started -> agent.stop()
     return Err

disable():
  agent.stop()                               // 단축키 해제 후 종료
  cur = read(run_value)
  if !points_to_winder(cur):                 // Off 또는 다른 프로그램이 바꿈
     delete_backup(); return NotOurs          // Run 값은 건드리지 않음
  if let Some(b) = load_backup():
     restore(b.state)   // Absent -> 값 삭제, Present -> 값 형식 · 데이터 복원
     delete_backup()
  else -> delete value

run_agent(combo):                            // 상주 실행 모드 (켜기 시 enable 이, 로그온 시 Run 값이 시작)
  if !acquire_session_mutex() -> exit        // 사용자 세션당 1개
  create_message_only_window()               // 창 없음, 키보드 훅 없음
  RegisterHotKey(combo, MOD_NOREPEAT)        // 실패 -> 상태 판정에서 HotkeyTaken (BR-F-43)
  loop:
     WM_HOTKEY      -> CreateProcess(current_exe) + AllowSetForegroundWindow
     설정 변경 알림  -> 조합 다시 등록
     종료 요청       -> UnregisterHotKey -> exit
```

- 레지스트리 접근은 `RegistryPort`, 상주 프로세스 제어는 `AgentPort` trait 를 통해서만 → 테스트에서 메모리 구현으로 왕복 속성 검증

## 4. 로그 순환 (BR-F-23)

```text
write_line(line):
  if size(current) + len(line) > max_bytes:
     with global_lock (최대 1초 대기, 실패 시 순환 생략):
        if size(current) + len(line) > max_bytes:   // 재확인
           apply(rotation_plan(existing_files, limits))   // 번호 5 이상도 삭제
  open(current, append) -> write(line) 1회 -> close   // 줄마다 열고 닫기
```

- `rotation_plan` 은 순수 함수 (파일 목록 · 한도 → 이름 변경 · 삭제 계획) → 속성 기반 테스트 대상

## 5. 휴지통 삭제 · 복원 (BR-F-50 ~ BR-F-53)

```text
recycle(items):
  started = now
  IFileOperation(FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOFX_ADDUNDORECORD)   // 셸 실행 취소 기록 합류 (FR-03)
     PostDeleteItem(item, newly_created) -> bin_item = fs_path(newly_created)   // 휴지통 안 $R 물리 파일
  -> RecycledRecord{ items: [(original, path, bin_item)], started }
restore(record):
  bin = enumerate(FOLDERID_RecycleBinFolder)              // 휴지통 목록 항목
  for it in record.items:
     target = bin where fs_path(entry) == it.bin_item
     if none -> target = earliest of bin where original == it.path && deleted_at >= started - 2s
     if none -> NotFound
     else    -> invoke "undelete" on target               // MoveItem 금지 ($I 정보 파일 잔류)
  실패가 있으면 record 유지 (다시 시도 가능), 결과 = (복원 수, 전체 수)
```

## 6. 기술 검증 시나리오 (TV-01 ~ TV-06)

공통: debug 빌드 "검증" 메뉴에서 항목별 실행 (설계 Q1-A). 자동 측정값은 앱이 기록하고, 눈으로 볼 항목은 확인 목록으로 보고서에 남김. 보고서 = `aidlc-docs/construction/foundation/verification-report.md` (Code Generation 이 작성 · 갱신)

| TV | 절차 | 판정 기준 | 결과에 따른 후속 |
| --- | --- | --- | --- |
| TV-01 | Windows 를 다크 모드로 둔 상태에서 실행 → 기본 보기 (목록 · 열 머리글 · 빈 영역 · 스크롤바), 폴더 트리, 툴바, 칼럼뷰가 라이트로 일관되는지, 제목 표시줄 · 창 테두리가 Windows 강조색 표시 설정 (켜기 · 끄기) 을 따르는지, Mica 가 보이는 영역 기록 (투명 효과 켜기 · 끄기, 공개 API 만) | Pass = 제목 표시줄 · 창 테두리 외 모든 요소 라이트 + 제목 표시줄 · 창 테두리 = 설정대로 (켜면 강조색, 끄면 라이트), Fail = 다크 요소 섞임 | Fail → 섞이는 요소 목록과 공개 API 대안 조사 후 재합의 |
| TV-02 | 실행 단축키 (S7 재합의로 Win+E 대체: S2 에서 Win+E 는 탐색기 직접 실행 경로가 먼저 처리해 연결 실패, S2b 실측으로 방식 확정). (1) Run 값 원래 상태 기록 (2) 켜기 → 단축키 (합성 입력) 3회 → 새 Winder 프로세스 3개 · 기존 창 활성화 없음, 입력 → 첫 프레임 시간 (3) 끄기 → Run 값이 (1) 과 같은지 (값 형식 · 바이트) 비교 + 상주 프로세스 종료 · 조합 해제 확인. 원래 값이 있는 경우 · 없는 경우 둘 다 (메모리 구현으로 자동 + 실제 레지스트리 1회). 실제 키 입력 · 관리자 권한 창 앞 · 로그온 자동 시작은 Build and Test | 실행 · 원복 모두 성공, 입력 → 첫 프레임 중앙값 ≤ 300ms | Fail → 원인 기록 후 재합의 |
| TV-03 | 한 창에서 기본 보기 이동, 폴더 트리 선택 → 기본 보기 이동 (클릭 · 키 입력 뒤 선택만, 시작 직후 자동 선택 무시, BR-F-80), 보기 이동 → 트리 선택 동기화 (BR-F-81), 우클릭 클래식 전체 메뉴 (하위 메뉴 · 타사 확장 포함) 표시 · 실행, 기본 보기 안 F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z 가속키 전달, COM 이벤트 콜백 안에서 의도적 패닉 1회 (debug 전용). 트리 클릭 자동 시험은 UI Automation 또는 실제 입력 | 기능 모두 동작 + 콜백 패닉 시 프로세스 유지 · 로그 기록 | Fail 기능 → 구현 방식 재설계 |
| TV-04 | release 빌드로 콜드 스타트 10회 (각 회 사이 프로세스 완전 종료) 의 첫 프레임 · 첫 폴더 표시 완료 시간 + 참고 지표 2개 (창 전체 첫 그리기, 항목 그리기 끝), 내 PC 표시 1분 유휴 후 개인 작업 집합 (`PrivateWorkingSetSize`), 기본 보기 4개 동시 표시 시 메모리 (U5 대비 기록). 재부팅 직후 콜드 스타트 1회는 Build and Test | 첫 프레임 중앙값 ≤ 300ms, 1 pane 메모리 ≤ 100MB (4 pane 값 · 참고 지표는 기록만) | 미달 → 지연 초기화 (기본 보기 · 트리를 첫 프레임 뒤 생성 등) 설계 보완, 그래도 미달이면 NFR 재합의 |
| TV-05 | 1천 · 1만 항목 폴더를 칼럼뷰 시험 패널에 표시, 끝까지 스크롤, 시험용 팔레트로 교체 (debug), F2 로 한글 이름 입력 | UI 스레드 단일 작업 ≤ 50ms (스크롤 중 최대값), 아이콘 표시, 팔레트 교체 반영, 한글 조합 정상 | 미달 → 렌더링 · 캐시 설계 보완 |
| TV-06 | (1) 시험용 임시 폴더의 파일 3개를 앱에서 휴지통 삭제 (`FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, BR-F-50) → 앱 복원 (휴지통 목록 항목 + `undelete`, BR-F-51) / 기본 보기의 Ctrl+Z 로 되돌아가는지 (탐색기 Ctrl+Z 는 실제 키 입력 필요, 수동) (2) 기본 보기 안에서 이름 바꾸기 · 삭제 후 Ctrl+Z (3) 같은 경로를 다시 지운 경우의 복원 대상 | 3개 모두 원위치 복원 (`$I` 정보 파일 잔류 없음), 앱 · 기본 보기 조작이 한 가지 실행 취소 경로 (셸 실행 취소 기록) 로 되돌려짐 | S5 에서 FR-03 방식 확정 (셸 실행 취소 기록 합류, 앱 자체 기록 없음). 본 구조 재확인에서 Fail → 원인 기록 후 재합의 |
| TV-07 | 끊긴 UNC 경로 · 응답 없는 매핑 드라이브로 (1) 경로 해석 (주소 입력과 같은 방식, 작업 스레드 BR-F-82) (2) 기본 보기 이동 (3) 폴더 트리 펼치기 (4) 해당 항목 우클릭 메뉴. 각각 UI 스레드 차단 시간 측정, 차단 중 다른 조작 (창 이동 · 메뉴) 가능 여부, pane 대기 표시 (BR-F-83) | (1) ~ (3) 차단 ≤ 50ms 면 Pass, (4) 는 NFR-03 예외 (대기 커서, 응답 없음 상태 없음), 초과면 차단 시간 기록 | S6 결과로 대응 확정 (BR-F-82 · 83, 메뉴 = NFR-03 예외). 본 구조 재확인에서 초과 → 원인 기록 후 재합의 |

## 7. 테스트 가능한 속성 (PBT-01, 부분 적용 모드 권고)

| 대상 | 속성 분류 | 속성 | 강제 규칙 |
| --- | --- | --- | --- |
| 실행 단축키 켜기 → 끄기 (`RegistryPort` · `AgentPort` 메모리 구현) | 왕복 (Round-trip) | 임의 초기 Run 값 상태 (없음 / 다른 프로그램 값 / 이미 Winder 값 (다른 경로 포함) / 따옴표 · 인수 · 값 형식 차이) 와 임의 유효 조합에서 `enable` 후 `disable` → Run 값 == (초기가 Winder 를 가리키면 `Absent`, 아니면 초기 상태), 백업 없음, 상주 프로세스 없음 | PBT-02 |
| 실행 단축키 켜기 실패 | 불변 조건 | 쓰기 실패 · 조합 등록 실패 (`HotkeyTaken`) 를 주입하면 Run 값 == 호출 직전 상태, 이번 호출이 만든 백업 없음, 이번 호출이 시작한 상주 프로세스 없음 | PBT-03 |
| 실행 단축키 반복 켜기 · 조합 변경 | 불변 조건 (Invariant) | `enable` 을 (다른 조합으로) 여러 번 해도 백업 == 최초 `enable` 직전 상태, 상주 프로세스 ≤ 1 | PBT-03 |
| 조합 검증 (BR-F-47) | - | PBT 속성 없음: 입력 공간이 작아 (수정 키 4종 조합 × 허용 키) 예시 기반 전수 테스트 | N/A |
| 경로 정규화 | 멱등성 (Idempotence) | `normalize(normalize(p)) == normalize(p)` | 권고 (PBT-04, 부분 모드 비강제) |
| 로그 순환 계획 | 불변 조건 | 임의 기존 파일 집합 (번호 5 이상 포함) · 연속 쓰기 크기 순서에서 로그 파일 수 ≤ 5, 현재 파일 크기 ≤ 10MB (한 줄 초과분 제외), 이름 충돌 없음 | PBT-03 |
| 로그 한 줄 형식 | 불변 조건 | 임의 메시지 (줄바꿈 · 탭 · 유니코드 포함) → 결과에 줄바꿈 없음, 형식 정규식 일치 | PBT-03 |
| 작업 세대 판정 (`TaskTable`) | 상태 기반 (Stateful) | 임의 순서의 제출 · 완료 명령에서 수용된 결과는 항상 그 key 의 최신 세대 것 | 권고 (PBT-06, 부분 모드 비강제) |
| 시작 시간 요약 문자열 | - | PBT 속성 없음: 고정 형식 출력, 예시 기반 테스트로 충분 | N/A |
| 테마 판정 | - | PBT 속성 없음: 입력 3가지 (0 / 1 / 없음) 뿐이라 예시 기반 전수 테스트 | N/A |

- 속성은 업무 규칙 (BR) 에서 도출하고, 생성기를 구현에 맞춰 좁히지 않음 (리뷰 M7)
- 생성기 (PBT-07): `RunValueState` 생성기 (값 있음 / 없음 / Winder 경로 / 임의 경로, 따옴표 · 공백 · 한글 경로 · 인수 유무 · 값 형식 포함), `HotkeyCombo` 생성기 (BR-F-47 유효 조합), 경로 생성기 (드라이브 · UNC · `\\?\` 접두어 · `.` · `..` · 끝 구분자 · 대소문자 혼합 · 비 ASCII), 로그 메시지 생성기 (제어 문자 · 서로게이트 쌍 포함) 를 `winder-core` 테스트 공용 모듈에 정의

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | Win+E 켜기 · 끄기 흐름 (직전 상태 롤백, 다른 프로그램 값 보호), 로그 쓰기 (줄마다 열고 닫기, 잠금 대기 한도), 휴지통 흐름 (휴지통 항목 기록), TV-01 · 03 · 04 · 05 · 06 재정의, TV-07 신설, PBT 속성 보정 · 추가 | 외부 리뷰 H3 · H5 · H6 · M1 · M7 · M8 · M9 · Low, 사용자 결정 2026-12-07T11:03:47Z |
| 2026-12-07T16:03:26Z | 시작 흐름 (상주 실행 모드 · `--hotkey-off` 분기, 명령줄 경로 작업 스레드 해석, 실행 단축키 상태 배너), 2절 이동 대기 · 트리 연결 · 경로 해석 흐름 추가 (BR-F-80 ~ 83), 3절 Win+E → 실행 단축키 켜기 · 끄기 · 상주 프로세스 흐름 (BR-F-40 ~ 49), 5절 휴지통 플래그 확정 · 휴지통 목록 항목 + `undelete` 복원, TV-01 (제목 표시줄 = 강조색 표시 설정) · TV-02 (실행 단축키로 재정의) · TV-03 · 04 (참고 지표) · 06 · 07 (S5 · S6 결과 반영), PBT 대상 실행 단축키로 교체 · 조합 검증 행 추가 | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
