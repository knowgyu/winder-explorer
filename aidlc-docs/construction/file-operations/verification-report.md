# 검증 보고서 - U3 file-operations (Phase E, Step O24)

- 목적: U3 NFR (NFR-01 ~ 04 · 06 ~ 08 · 10 ~ 13 · 15 · 16) 과 AC 를 1회 통합 실행 결과로 판정하고, 남은 항목을 Build and Test 와 사용자 확인 목록으로 넘김
- 실행: 2026-12-08 14:55 ~ 15:12 UTC, 항목마다 1회 (재실행 없음, 작은 미달은 알려진 항목으로 기록). 사용자 승인 2026-12-08T14:46:01Z (약 10GB 시험 파일 · 클립보드 · 실행 취소 기록 · 휴지통 왕복 1회). 네트워크 · TEST-NET 단계는 승인 범위 밖이라 실행하지 않음
- 환경: Windows 11 Home 10.0.26300 (x64), 로컬 SSD, U1 · U2 와 같은 PC. 코드 = main `277dc9a` (O1 ~ O23 병합), 코드 변경 없음
- 실행 목록
  - 빌드: `cargo build --workspace` (debug) · `cargo build --release -p winder-app` 경고 없음
  - debug `winder.exe --verify all`: 자동 모드는 TV-06 · TV-07 을 요청 실행 전용으로 건너뜀 (`runner.auto`) → TEST-NET 단계 실행 0건. 결과 = `%LOCALAPPDATA%\Winder\verify\verification-log.md` (PID 35864)
  - release `tools/measure-startup.ps1` (기본 10회), `tools/measure-folder.ps1` (5개 시나리오 전체, 기본 10회 + 1분 유휴), `tools/measure-ops.ps1 -Runs 1` (5개 시나리오, 경로 `button` · `paste`)
  - debug GUI 1회 (UI Automation 선택 + 게시한 명령 모음 `WM_COMMAND` + 전경 확인 뒤 실제 키 입력, 시험 폴더 `%TEMP%\winder-o24-gui` 만): M-06 · 이름 바꾸기 → 비보기 Ctrl+Z · Shift+Delete · TV-06 요청 실행 (검증 메뉴, PID 32504)
  - 근거 로그: `%LOCALAPPDATA%\Winder\logs\winder.log` (2026-12-08T14:55Z ~ 15:12Z)
- 결함 수정 · 재측정 (2026-12-08T15:21Z ~ 15:42Z, 사용자 결정 A = audit 2026-12-08T15:17:44Z): D-1 ~ D-3 코드 수정 (3절), release `tools/measure-ops.ps1 -Scenario longcopy,closewait,drag -Via paste -Runs 1 -SkipExplorerCompare` 1회 (15:37Z ~ 15:40Z). 이 시간 동안 PC 가 잠김 상태 (LogonUI 실행 중) 라 시스템 클립보드 열기가 거부됨 (`OpenClipboard` = `ERROR_ACCESS_DENIED`) → 클립보드를 쓰는 `paste` 경로 (`longcopy` · `closewait`) 는 측정 불가, `drag` 만 유효 (3.1절)
- 판정 표기: 통과, 확인 필요 (자동 기준 통과, 눈 · 실제 입력 남음 → 4절), 실패 (기준 미달 → 2 · 3절), Build and Test (실행하지 않고 넘김 → 2절)

## 1. 요약

### 1.1 NFR 판정

| NFR | 측정 · 근거 | 값 | 기준 | 판정 |
| --- | --- | --- | --- | --- |
| NFR-01 첫 프레임 (회귀) | `measure-startup` release 10회 | 중앙값 130.3 ms (118.7 ~ 148.2), ready 84.8 ms, 시작 직후 6.2 MB | 중앙값 ≤ 300 ms | 통과 (U1 140.1 대비 🔻9.8 ms, U2 K-04 해소) |
| NFR-02 1만 항목 첫 화면 · 열거 | `measure-folder navigate` | 114.8 ms · 77.8 ms | ≤ 200 ms · ≤ 1 s | 통과 (U2 106.1 · 71.0, `FolderCaps` 추가 뒤) |
| NFR-03 이동 · 자동 완성 | `navigate` · `complete` `ui_max_ms` | 최대 30.6 ms · 3.3 ms, 완성 120.8 ms | ≤ 50 ms · ≤ 300 ms | 통과 |
| NFR-03 필터 (U2 K-01) | `filter` 판정 9회 | UI 최대 49.4 ms (예열 포함 51.0), 입력 → 결과 262.8 ms, 결과 1개 | ≤ 50 ms · ≤ 350 ms | 통과 (여유 0.6 ms, K-07) |
| NFR-03 클립보드 (1만 항목) | `ops clipboard` | `clip_set` 15.0 ms, `clip_notify` 0.4 ms, UI 25.0 ms | 각 ≤ 50 ms | 통과 → LC-27 (클립보드 전용 스레드) 불필요 |
| NFR-03 긴 조작 - 명령 모음 경로 | `longcopy button` big · small · zip | UI 8.3 · 19.7 · 20.5 ms, 무응답 0 | ≤ 50 ms | 통과 |
| NFR-03 긴 조작 - 기본 보기 Ctrl+V 경로 | `longcopy paste` big · small · zip | O24: UI 451.9 · 26,485 · 31,112 ms (= 조작 시간), 무응답 0 · 250 · 1,485 ms. 수정 뒤 재측정: 무효 (잠금으로 Ctrl+C 가 클립보드에 쓰지 못해 붙여넣을 것 없음, 3.1절) | ≤ 50 ms | 수정 (D-1), 재측정 필요 (K-19) |
| NFR-03 동시 8건 | `ops concurrent` (1GB × 8) | UI 1.5 ms, 조작 스레드 0 → 8 → 0, 16.7 s | ≤ 50 ms, 끝 0개 | 통과 |
| NFR-03 드래그 · 드롭 | `ops drag` (breadcrumb 로컬, 1KB × 10) | O24: UI 206.2 ms (놓기 호출 = 복사 207 ms), 조작 스레드 0. 수정 뒤: UI 6.3 ms, 무응답 0, 조작 스레드 0 → 1 → 0, Winder 복사 70 ms (결과항목 10) | ≤ 50 ms | 통과 (D-2 수정, 199.9 ms 감소) |
| NFR-04 (1) 1천 항목 유휴 | `measure-folder idle` 60 s | 9.6 MB | ≤ 100 MB | 통과 |
| NFR-04 (2) 조작 중 메모리 | `ops` `pws_*` | 1만 개 복사 최대 350.8 MB (끝 39.7), zip 307.6 MB, 동시 8건 1건당 0.7 MB | 기록만 | 기록 (K-08) |
| NFR-04 · 07 숨김 프로세스 | `ops closewait` | `button`: 마지막 작업 끝 → 종료 625 ms, 숨긴 뒤 진행률 창 보임 (제출 + 1,030.8 ms). `paste`: 측정 줄 없음 (O24 · 수정 뒤 재측정 모두, 재측정은 잠금으로 붙여넣을 것 없음) | ≤ 2 s | 통과 (`button`), 측정 실패 (`paste`, 재측정 필요 K-19) |
| NFR-06 zip UI | `measure-folder zip` | zip-10000 30.6 ms, zip-1gb 27.7 ms (첫 화면 747.6 ms · 열거 1,342 ms 기록) | ≤ 50 ms | 통과 |
| NFR-06 응답 없는 원격 복사 격리 | TV-07 (7) | 미실행 (TEST-NET 승인 범위 밖) | 다른 조작 · UI 지연 없음 | Build and Test (K-05) |
| NFR-07 새 창 = 새 프로세스 | TV-02 Ctrl+N (debug 자동) | 새 프로세스 3/3, 위치 3/3, 1개 종료 뒤 2/2 응답 | 3/3 | 통과 (숨김 중 새 창 = U3-M13) |
| NFR-08 콜백 패닉 격리 | TV-03 (U2 11개 + U3 3개), TV-06 (4) | U2 11/11, U3 클립보드 알림 · 드롭 대상 · 진행 알림 통과, 화면 메뉴 = 제품 동작 통과 · 검증기 판정 실패 | 지점마다 Error 1 · 앱 유지 | 통과 (TV-03 Fail 표시는 V-1) |
| NFR-10 조작 결과 로그 | debug 로그 · release 로그 | O24: debug = 종류 · 출처 · 항목 · 결과 · 중단 · 시간 Info 1줄, release = 0줄 (Winder 조작 12건). 수정 뒤 release: Winder 조작 1건 = 1줄 (pid 12048 15:39:31.742Z `ops.rs:348` "파일 작업 결과: 종류=copy 출처=Breadcrumb 항목=10 결과=completed 결과항목=10 중단=false 걸린시간=68ms 작업=Op(1)") | 완료 Info · 실패 Warn | 통과 (D-3 수정) |
| NFR-11 데이터 안전 | O21 `check.ps1` (파일 API 금지 0건), TV-06 (4) 진행 알림 패닉 → 복사 완료 · 내용 같음 | 통과 | 0건 · 완료 | 통과 (일부 실패 · 취소 = U3-M10 · M11) |
| NFR-12 · 13 | tech-stack 2절 API 표, O21 `check.ps1` 소스 검사 | 위반 0건 | 문서 · 검사 기준 | 통과 (O24 재실행 없음) |
| NFR-15 DPI | 수동 | - | 흐림 · 잘림 없음 | 확인 필요 (U3-M18) |
| NFR-16 단일 exe | `dumpbin /dependents` | 미실행 | U2 와 같음 | Build and Test (K-11) |

- 조작 시간 (기록, Winder 명령 모음 · 기본 보기 중앙값 / 탐색기 비교 복사): 1GB 535 / 1,081 ms, 1KB × 1만 26,010 / 30,786 ms, zip 1만 30,790 / 43,481 ms → 탐색기 대비 0.49 · 0.84 · 0.71 배 (이상 없음)
- 진행률 창 표시 (명령 모음): 1만 개 1,517 ms, zip 2,729 ms, 동시 8건 1,098 ms, 1GB 1건은 618 ms 에 끝나 표시 전 종료
- TV-04 (debug 참고): 첫 프레임 133.6 ms, 1분 유휴 39.2 MB. TV-05 칼럼뷰 1만 개 61.8 ms · 스크롤 50 ms 초과 0건

### 1.2 AC 판정 (U3 대상, 계획 9절)

| AC | 자동 · 실행 근거 | 판정 |
| --- | --- | --- |
| AC-04-1 복사 · 붙여넣기 | `longcopy` 6회 · `concurrent` 8건 · `closewait button` 완료, 진행률 = Windows 창. 기본 보기 Ctrl+V = Winder 붙여넣기로 수정 (D-1) | 확인 필요 (U3-M08, Ctrl+V 경로 재측정 K-19) |
| AC-04-2 잘라내기 → 이동 | `clipboard` 잘라내기 10회 (쓰기만, 이동 실행 없음) | 확인 필요 (U3-M08) |
| AC-04-3 충돌 대화상자 | 자동 없음 | 확인 필요 (U3-M07) |
| AC-04-4 다른 앱 · 탐색기와 클립보드 | 클립보드 형식 시험 (O9), 실제 왕복 없음 | 확인 필요 (U3-M08) |
| AC-04-5 `IFileOperation` 만 | O21 `check.ps1` 파일 API 금지 0건 | 통과 |
| AC-05-1 휴지통 | GUI: 명령 모음 삭제 → 휴지통 이동 (확인 창 없음 = 이 PC Windows 설정). TV-06 (1) 은 V-2 로 실패 | 통과 (GUI), 확인 필요 (TV-06 재실행 K-09) |
| AC-05-2 Shift+Delete 확인 | GUI 자동화 실패: 확장 키 플래그 없는 Delete = 숫자패드 Del → Shift 해제 → 휴지통으로 감 (제품 무관, V-3) | 확인 필요 (U3-M06) |
| AC-05-3 휴지통 없는 위치 | 네트워크 필요 | Build and Test (K-12) |
| AC-06-1 이름 바꾸기 | GUI: 명령 모음 이름 바꾸기 → 기본 보기 편집 → `r1-renamed.txt` (확장자 유지) | 확인 필요 (U3-M14 확장명 숨김) |
| AC-06-2 금지 문자 | core 시험 (O4), 풍선 = 수동 | 확인 필요 (U3-M16) |
| AC-06-3 Ctrl+Shift+N | 실제 키 미실행 | 확인 필요 (U3-M15) |
| AC-07-1 실행 취소 | GUI: M-06 (명령 모음 삭제 → 기본 보기 Ctrl+Z → `x.txt` 원위치) 통과, 이름 바꾸기 → 트리 포커스 Ctrl+Z → 로그 "실행 취소 경로 ... Undo 셸 명령 0.6ms" (`Windows.undo`) → 원래 이름 | 통과 (M-08 · M-09 · 건수 = U3-M02 ~ M04) |
| AC-07-2 되돌릴 것 없음 · 다시 실행 | 자동 없음 | 확인 필요 (U3-M05) |
| AC-08-1 클래식 메뉴 | TV-03 메뉴 만들기 명령 35 · 하위 메뉴 5 | 확인 필요 (실제 우클릭) |
| AC-08-2 속성 | 자동 없음 | 확인 필요 (U3-M12 와 함께) |
| AC-08-3 열기 · 열기 동사 | 자동 없음 (BR-O-27 범위 = 정적 판단) | 확인 필요 (U3-M12) |
| AC-08-4 메뉴 확장 오류 | TV-03 화면 메뉴 주입: Error 1 · 메뉴 닫힘 · `MenuFailed` Warn · 다시 열면 메뉴 | 통과 (검증기 줄 수 = V-1) |
| AC-09-1 다른 앱으로 드래그 | 자동 없음 | 확인 필요 (U3-M09) |
| AC-09-2 · 3 드롭 · 안내 | `drag`: d3 → d2 → d1 이동 · 머무름 → d1 놓기 = 복사 완료. O24 UI 206 ms (D-2) → 수정 뒤 UI 6.3 ms (놓기 = Winder 복사, 조작 스레드) | 확인 필요 (U3-M09) |
| AC-12-2 (U2 이관) zip 복사 | zip 1만 → 로컬: 명령 모음 30.5 s · UI 20.5 ms 통과, Ctrl+V 경로 = 명령 모음과 같은 경로로 수정 (D-1) | 확인 필요 (Ctrl+V 재측정 K-19) |
| AC-33-2 측정 회귀 | `measure-folder` 종료 코드 0, `measure-ops` 종료 코드 2 (`closewait paste` 측정 줄 없음). 수정 뒤 재측정도 종료 코드 2 (잠금으로 `paste` 경로 무효) | 확인 필요 (K-06 · K-19) |
| AC-33-4 검사 회귀 | O21 `check.ps1` 통과 | 통과 |

## 2. 알려진 항목 · Build and Test 로 넘기는 항목

| ID | 항목 | 내용 | 처리 |
| --- | --- | --- | --- |
| K-01 | 기본 보기 Ctrl+V 동기 복사 (D-1) | NFR-03 · AC-12-2 · closewait `paste` 실패의 원인 | 해결: 결정 A 로 수정 (3절 D-1). 수치 확인은 K-19 |
| K-02 | breadcrumb 드롭 동기 복사 (D-2) | 놓기 = 셸 드롭 처리 위임이 UI 스레드에서 복사까지 함 | 해결: 놓기 → `FileOpRequested(Copy · Move)` (3절 D-2), `drag` UI 206.2 → 6.3 ms |
| K-03 | release 조작 결과 로그 없음 (D-3) | NFR-10 은 완료 Info 를 요구, U1 로그 정책은 release = Warn 이상 | 해결: 조작 결과 Info 줄만 `write_forced` (조작 1건당 1줄, 3절 D-3) |
| K-04 🟢 | 패닉 주입 뒤 조작 스레드 수 (D-4) | 원인 미확정, 재현 1회 | `RunnerStats.file_ops_running` · 상태 요약 갱신 시점 확인 (진행 알림 패닉 복사 후 30 s 안에 0 이 되는지) |
| K-05 | TV-07 네트워크 실행 (U2 · U3) | U2 (5) 해석 중 기본 보기 이동 · (6) 교체 보기 4회 강제 해제 · 보기당 메모리 (U2 K-02), U3 (7) 응답 없는 주소 복사 중 이동 · 다른 복사 · 새 창 (NFR-06 · 07). 모두 TEST-NET (`\\192.0.2.x`) 연결 시도 | 실행 직전 사용자 승인 뒤 검증 메뉴 TV-07 1회 (약 5 ~ 10분) |
| K-06 | `measure-ops` 반복 · 재측정 | O24 는 `-Runs 1`. `closewait paste` 측정 줄 없음 | K-19 확인 뒤 Build and Test 에서 `-Runs 10` 전체 재실행 (종료 코드 0 확인) |
| K-07 | 필터 UI 여유 | 판정 9회 최대 49.4 ms, 예열 포함 51.0 ms (U2 K-01 은 이번에 통과로 바뀜, 여유 작음) | Build and Test 10회 재측정, 넘으면 U2 K-01 선택지 A |
| K-08 | 1만 개 복사 중 메모리 | 개인 작업 집합 최대 350.8 MB (끝 39.7 MB), zip 307.6 MB. 기록만 기준이나 NFR-04 의 3배 | 같은 복사의 탐색기 메모리와 비교해 셸 진행률 · 항목 목록 비용인지 확인 |
| K-09 | 검증기 수정 · 재실행 | V-1 · V-2 (3절) | 수정 뒤 TV-03 · TV-06 1회 (TV-06 은 새 프로세스에서 먼저) |
| K-10 | 영구 삭제 확인 자동화 | V-3 으로 AC-05-2 자동 확인 못 함 | 사용자 확인 U3-M06 으로 대체 |
| K-11 | 회귀 · 배포 | NFR-16 `dumpbin /dependents`, 재부팅 직후 콜드 스타트, `cargo test` · `check.ps1` 재실행 (O24 는 O21 결과 인용) | Build and Test |
| K-12 | 실제 네트워크 · 장치 | AC-05-3, 원격 breadcrumb 드롭 효과 없음 실장치, 매핑 드라이브 기본 보기 드롭 | 계획 11절 그대로 |
| K-13 | 장시간 · 세션 | 셸 참조 30분 Warn 실환경, 로그오프 · 종료 중 숨김 프로세스, 8건 넘는 동시 조작 | 계획 11절 그대로 |
| K-14 🟢 | 셸 실행 취소 뒤 남는 휴지통 기록 (D-5) | 앱 휴지통 기록이 셸 Ctrl+Z 복원을 모름 | U1 앱 복원 경로를 유지할지 함께 결정 |
| K-15 | U1 · U2 넘김 항목 | U2 보고서 2절 (K-04 NFR-01 회귀 · K-05 병합 뒤 폴더 재측정은 이번에 해소) | 각 보고서 그대로 |
| K-16 | 기본 보기 붙여넣기의 나머지 경로 | 기본 보기 우클릭 메뉴 "붙여넣기" · 폴더 트리 붙여넣기 · 클립보드 상태를 아직 모를 때 (붙여넣기 단추 비활성) 의 Ctrl+V = 기본 기능 그대로 (UI 스레드 동기 복사 가능). 메뉴 명령은 호스트가 가로챌 공개 수단이 없음 | 기록만 (큰 복사는 Ctrl+V · 명령 모음 붙여넣기) |
| K-17 | breadcrumb 놓기의 셸 위임 경우 | 오른쪽 드래그 메뉴 · 바로 가기 (Alt · Ctrl+Shift) · 가상 항목 · 셸 항목 목록 없이 파일 경로 목록만 주는 앱 · 같은 폴더 안 이동은 예전처럼 셸 놓기 (동기) | 기록만 |
| K-18 | 여러 폴더 항목의 데이터 객체 (수정 시험 중 발견) | `create_data_object` 의 다른 폴더 갈래 (바탕 화면 기준 절대 PIDL) 가 형식 없는 객체를 만든다 (`QueryGetData` = `S_FALSE`, `GetData` = `DV_E_FORMATETC`). 기존 시험 `has_format` · `has_file_formats` 는 `is_ok()` 라 `S_FALSE` 를 있음으로 봄. 같은 폴더 항목은 정상. 여러 스레드가 동시에 만들면 가끔 빈 객체 (시험 병렬 20회 중 4회, 앱은 UI 스레드 1개) | U4 칼럼뷰 · 검색 결과 여러 폴더 선택 전에 수정 (`S_OK` 비교, 만들기 방식 재검토) |
| K-19 | Ctrl+V 경로 재측정 | 수정 뒤 재측정 (2026-12-08T15:37Z) 은 PC 잠김으로 클립보드 거부 → `longcopy paste` 3건 = 붙여넣을 것 없이 47 ~ 48 ms 로 끝남 (무효), `closewait paste` = 측정 줄 없음 | 잠금 해제 상태에서 `pwsh -NoProfile -Command "& ./tools/measure-ops.ps1 -Scenario longcopy,closewait -Via paste -Runs 1 -SkipExplorerCompare"` 1회 (기대 = 명령 모음 경로와 같은 UI 8 ~ 21 ms 수준) |

## 3. 발견한 결함 (D-1 ~ D-3 = 2026-12-08T15:42Z 수정, D-4 · D-5 = 수정하지 않음)

| # | 결함 | 근거 (로그 · 측정) | 추정 원인 · 영향 |
| --- | --- | --- | --- |
| D-1 (수정) | 기본 보기 Ctrl+V 붙여넣기가 UI 스레드에서 끝까지 실행됨 | `longcopy paste`: `ui_max_ms` = 조작 시간 (452 · 26,485 · 31,113 ms), `probe_max_ms` 250 · 1,485 ms, `op_threads` 0, 진행률 창 첫 감지 = 조작 끝 (26,485 ms). 가속키 · 보기 명령 대체 중 어느 경로였는지는 release 로그로 알 수 없음 (대체 경로 기록이 Info, D-3). `closewait paste` = winder.log 2026-12-08T15:09:34.862Z pid=28472 "조작 측정 (closewait) 을 끝내지 못해 기록 없이 닫습니다: operation ended before Ctrl+W (running)" | DefView 붙여넣기가 `TranslateAccelerator` 안에서 중첩 모달 루프로 동기 복사, 셸 참조 (`ProcessRef`) 도 오르지 않음. 그동안 Winder 메시지 처리 · 측정 관찰이 멈추고 큰 복사에서 1.5 s 무응답. 실제 키 입력도 같은 가속키 경로 (O19 설계) 라 같은 동작으로 추정, U3-M13 · K-01 (C) 로 확인 |
| D-2 (수정) | breadcrumb 드롭 놓기가 UI 스레드에서 복사 | `drag`: `ui_max_ms` 206.2 = 놓기 호출 207 ms (1KB × 10), `op_threads` 0 | 셸 드롭 처리 (`IDropTarget::Drop`) 동기 복사. 항목 수에 비례해 커짐 |
| D-3 (수정) | release 에서 조작 결과 Info 줄이 없음 | release 측정 프로세스의 Winder 조작 12건 → `파일 작업 결과` 0줄. debug (pid 32504) = `ops.rs:344` "파일 작업 결과: 종류=recycle 출처=CommandBar 항목=1 결과=completed ... 56ms" | `log::enabled` = release Warn 이상, 강제 기록은 시작 요약뿐. 실패 (Warn) 만 남음 |
| D-4 🟢 | 진행 알림 패닉 복사 뒤 "조작 0 · 스레드 0" 대기 30 s 시간 초과 | TV-06 (4) "조작 끝 끝나지 않음 (30096.7 ms)", 같은 조작 로그 15:11:34.285Z "copy 끝 ... 85ms" · `Op(7)` 결과. 30 s 뒤 창 닫기는 바로 종료 (Winder 조작 0) | 조작 스레드 수 감소 또는 상태 요약 갱신 누락 의심. 재현 1회라 미확정 |
| D-5 🟢 | 셸 Ctrl+Z 로 복원한 뒤에도 앱 휴지통 기록이 남음 | M-06 (Ctrl+Z 로 `x.txt` 복원) 뒤 TV-06 의 `UndoRecycle` → 15:11:03.767Z "종류=restore 항목=1 결과=restored 결과항목=0" | `recycle_last` 가 셸 실행 취소를 모름. 영향 = 앱 복원 0건 (사용자 경로는 배너 제거로 거의 없음) |

### 3.1 D-1 ~ D-3 수정 · 재측정 (2026-12-08T15:42Z)

| # | 원인 | 수정 | 재측정 (release, 1회, 15:37Z ~ 15:40Z) | 판정 |
| --- | --- | --- | --- | --- |
| D-1 | Ctrl+V 를 기본 보기 가속키로 넘김 → DefView 가 UI 스레드 안 중첩 루프에서 셸 복사 | 붙여넣기 키 (Ctrl+V · Shift+Insert) 를 메시지 루프 번역 전 (`ops::pre_translate`, 단축키 표 · 가속키 앞) 에서 가로채 `PasteRequested(pane, DefaultView, 지금 위치)` → 명령 모음 붙여넣기와 같은 조작 스레드 경로. 판정 `keys::view_paste_key`: 이름 바꾸기 편집 상자 · 기본 보기 밖 = 그대로 (글자 붙여넣기), 붙여넣기 단추 비활성 상태 = 기본 보기에 넘김, 자동 반복 = 삼킴. Ctrl+C · X 는 기본 보기 그대로. 측정 `view_shortcut` 도 메시지 루프와 같은 순서로 바꿈 | 무효: PC 잠김 (LogonUI) 으로 `OpenClipboard` = `ERROR_ACCESS_DENIED` → 기본 보기 Ctrl+C 가 클립보드에 쓰지 못함 → 붙여넣기 단추 비활성 5 s 대기 뒤 Ctrl+V = 할 것 없음. `longcopy paste` big · small · zip = 47 · 48 · 48 ms (복사 없음, 조작 스레드 0), `closewait paste` = "operation ended before Ctrl+W" (측정 줄 없음). debug 1MB 재현에서도 `clipboard.has_files = false` 확인 | 수정 완료, 수치 확인 = K-19 |
| D-2 | 놓기를 셸 드롭 처리 `Drop` 에 위임 → 셸이 그 호출 안에서 복사 | `SurfaceDropTarget::Drop`: 놓는 자리의 Windows 효과를 다시 받고 (드래그 중 마우스 단추 기억), 왼쪽 단추 · 복사 · 이동 · 셸 항목 목록 (`CIDA`) 이 모두 파일 시스템 항목이면 판별기 `submit_drop` → core `drop_request` → 우편함 `FileOpRequested(Copy · Move, 출처 Breadcrumb)` (조작 스레드), 셸 드롭 처리에는 떠남만. 이동은 원본에 효과 없음을 돌려줌 (Winder 가 옮김, 원본이 지우지 않게). 그 밖은 셸 위임 (K-17) | `drag`: UI 6.3 ms (O24 206.2, 199.9 ms 감소), 무응답 0, 조작 스레드 0 → 1 → 0, 복사 70 ms, 결과항목 10 | 통과 |
| D-3 | 결과 줄이 `log_info!` = release 기록 수준 (Warn 이상) 에서 버려짐 | 결과 Info 줄 (완료 · 일부 중단 · 복원 · 취소) 만 `log::write_forced` (조작 1건당 1줄, 실패 Warn 그대로) | release 로그 pid 12048 15:39:31.742Z `ops.rs:348` "파일 작업 결과: 종류=copy 출처=Breadcrumb 항목=10 결과=completed 결과항목=10 중단=false 걸린시간=68ms 작업=Op(1)" (Winder 조작 1건 = 1줄) | 통과 |

- 측정 기록: `%TEMP%\winder-ops-20261208T153724Z.csv` · `-runs.csv` (근거로 남김). 스크립트 종료 코드 2 (`closewait paste` 측정 줄 없음, K-19)
- 시험: core `drop_request` 2, ui 붙여넣기 키 2, shell 놓기 넘김 2 · 데이터 객체 항목 1, 측정 끝 판정 2 (계 9 추가). `tools/check.ps1` 통과 (fmt · clippy · workspace 시험 561 통과 · 3 무시 · 소스 검사). 첫 실행은 기존 시험 `shell_tasks::a_folder_resolves_to_a_pidl_and_enumerates_in_batches` 1회 실패 (열거 0 / 4, 셸 병렬 사용 때 가끔, 단독 5회 통과, 이번 수정과 무관) → 다시 실행 통과

검증 도구 결함 (제품 아님)

| # | 내용 | 근거 |
| --- | --- | --- |
| V-1 | TV-03 화면 메뉴 지점 "패닉 줄 2" 로 Fail: `site_lines` 가 표지 문자열을 세는데 `MenuFailed` Warn 이 패닉 문구를 인용 | 14:56:04.410Z ERROR `column.rs:637` + WARN `ops.rs:307` "... panic: 검증용 의도적 패닉 (SurfaceMenu ...)". Error 줄 1, 다시 열기 통과 |
| V-2 | TV-06 (1) 이 세션의 이전 휴지통 기록을 새 삭제로 봄 | "(1) 휴지통 삭제 3개 0.1 ms · 사라짐 0/3", 앱 복원 30 s 초과, 시험 파일 3개가 휴지통에 남음 (정리함). M-06 을 같은 프로세스에서 먼저 실행한 탓 |
| V-3 | O24 GUI 스크립트의 Shift+Delete | `keybd_event(VK_DELETE)` 확장 키 플래그 없음 → 숫자패드 Del → Shift 해제 → `p1.txt` 휴지통 이동 (영구 삭제 확인 창 없음) |

## 4. 사용자 확인 목록 (눈 · 실제 키보드 · 마우스 입력)

debug 빌드 (`target\debug\winder.exe`) 로 실행. 파일 조작은 임시 시험 폴더 (예: `%TEMP%\winder-manual`, 끝나면 삭제) 에서만. 실행 취소 기록은 탐색기와 공유되므로 Ctrl+Z 는 시험 조작 수만큼만 누름.

| ID | AC · NFR | 항목 | 확인 방법 | 통과 조건 |
| --- | --- | --- | --- | --- |
| U3-M01 | AC-07-1, M-06 | 명령 모음 삭제 → Ctrl+Z | 시험 파일 선택 → 명령 모음 삭제 → 기본 보기 클릭 → Ctrl+Z | 파일 원위치 (O24 자동 1회 통과, 실제 클릭으로 재확인) |
| U3-M02 | FR-03, M-08 | 탐색기와 기록 공유 | 명령 모음으로 이름 바꾸기 → 같은 세션 탐색기 창에서 Ctrl+Z, 탐색기 재시작 뒤 한 번 더 | 결과 기록 (되돌려짐 = 공유) |
| U3-M03 | FR-03, M-09 | Winder 재시작 뒤 | 명령 모음 이름 바꾸기 → Winder 닫고 다시 실행 → 기본 보기 Ctrl+Z | 결과 기록 |
| U3-M04 | FR-03 건수 | 실행 취소 건수 | 시험 파일 1개를 30회 이름 바꾸기 → 변화가 없을 때까지 Ctrl+Z | 되돌린 횟수 기록 (FR-03 문구 제안 근거) |
| U3-M05 | AC-07-2, 다시 실행 | 되돌릴 것 없음 · Ctrl+Y | 새 로그온 직후 Ctrl+Z, U3-M04 뒤 Ctrl+Y (기본 보기 · 트리 포커스 각각) | 변화 · 오류 없음, Ctrl+Y = 직전 되돌림 다시 실행 (`Windows.redo`) |
| U3-M06 | AC-05-2, BR-O-12 | Shift+Delete | 기본 보기 · 칼럼뷰 시험 패널에서 Shift+Delete → 아니요 → 다시 → 예 | 항상 Windows 영구 삭제 확인, 아니요 = 그대로, 예 = 삭제 (휴지통에 없음) |
| U3-M07 | AC-04-3 | 충돌 대화상자 | 같은 이름 파일이 있는 폴더에 명령 모음 붙여넣기 · 기본 보기 Ctrl+V | Windows 충돌 창 (바꾸기 · 건너뛰기 · 비교), 고른 대로 처리 |
| U3-M08 | AC-04-1 · 2 · 4 | 클립보드 왕복 | Winder 복사 → 탐색기 붙여넣기, 탐색기 Ctrl+X → Winder 붙여넣기 버튼, Winder 잘라내기 → 다른 폴더 붙여넣기 | 양방향 정상, 붙여넣기 버튼 활성 따라감, 잘라내기 = 이동 |
| U3-M09 | AC-09-1 · 2 · 3 | 다른 앱과 드래그 | Winder 파일 → 바탕화면 · 메일 첨부 · 편집기, 탐색기 파일 → 기본 보기 · breadcrumb 구간 (Ctrl · Shift 바꿔 가며) | 받는 쪽이 받음, 같은 드라이브 = 이동 · 다른 드라이브 = 복사, 커서 안내가 Windows 와 같음 |
| U3-M10 | NFR-11 | 일부 실패 이동 | 파일 1개를 다른 프로그램으로 잠근 채 여러 파일 이동 → 건너뛰기 | 나머지만 이동, 잠긴 파일은 원본에 남음, 로그 결과 · 처리 수 |
| U3-M11 | NFR-11 | 큰 복사 취소 | 1GB 이상 복사 중 진행률 창 취소 | 처리된 항목만 남음 (탐색기 취소와 같음), 자동 롤백 없음, 로그 = 취소 |
| U3-M12 | AC-08-2 · 3, BR-O-27 | 열기 동사 · 속성 | 기본 보기 폴더 우클릭 → 열기 · 새 창에서 열기 · 파일 위치 열기 (검색 결과), Alt+Enter, 칼럼뷰 같은 메뉴 | 열기 = 같은 pane 이동, 새 창 · 파일 위치 = 탐색기 창 (README 와 같음), 속성 창 표시, 칼럼뷰 메뉴 = 앱 처리 |
| U3-M13 | BR-O-04 · 37, NFR-07 | 창 닫은 뒤 진행률 창 | 큰 복사 중 Ctrl+W (명령 모음 · 기본 보기 Ctrl+V 각각) → 진행률 창 → 끝날 때까지, 숨김 중 Ctrl+N | 진행률 창이 보이고 취소 가능, 끝나면 프로세스 종료 (작업 관리자), 숨김 중 새 창 정상 |
| U3-M14 | AC-06-1 | 확장명 숨김 이름 바꾸기 | 확장명 표시를 끈 채 명령 모음 이름 바꾸기 · F2 → 이름만 입력 → Enter | 확장자 유지, 확장명 켜짐이면 확장자 앞까지 선택 |
| U3-M15 | AC-06-3, BR-O-18 | 실제 Ctrl+Shift+N | 기본 보기 포커스에서 Ctrl+Shift+N 2회, 이름 편집 상자 안에서 1회 | "새 폴더" · "새 폴더 (2)" + 이름 편집, 편집 상자 안에서는 무시 |
| U3-M16 | AC-06-2 | 칼럼뷰 이름 금지 문자 풍선 | 칼럼뷰 시험 패널 F2 → `\ / : * ? " < > \|` 입력 · 붙여넣기 | 글자가 들어가지 않고 편집 상자 풍선 (배너 아님), 편집 상자 유지 |
| U3-M17 | NFR 5절 화면 낭독기 | 내레이터 · 자체 그리기 버튼 | 내레이터 켜고 명령 모음 버튼 7개로 Tab · 방향키, Space · Enter | 이름이 한국어로 읽히고 실행됨 (UIA Invoke 미지원의 실제 영향 기록) |
| U3-M18 | NFR-15 | 배율 변경 | 100 → 150 → 175 % 또는 배율 다른 모니터로 이동, 이름 편집 · 풍선 · 상태 표시줄 작업 수 확인 | 버튼 · 편집 상자 · 풍선 · 드롭 강조 · 상태 표시줄에 흐림 · 잘림 없음 |

- FR-03 기록 범위 · 건수 문구 제안은 U3-M02 ~ M04 결과를 받은 뒤 (requirements 반영은 사용자 확인 뒤, 계획 O24)
- 결과는 항목별 통과 · 실패와 실패 시 화면 설명으로 알려 주면 5절에 기록

## 5. 사용자 확인 결과

| ID | 결과 | 비고 |
| --- | --- | --- |
| U3-M01 ~ U3-M18 | 대기 | 사용자 확인 후 기록 |

## 6. 부작용 · 정리 기록

| 항목 | 내용 |
| --- | --- |
| 실행 취소 기록 (세션, 탐색기와 공유) | release 측정 복사 17건 (명령 모음 3 · Ctrl+V 3 · 동시 8 · 드롭 1 · closewait 2, 대상은 모두 삭제됨), debug GUI 휴지통 삭제 · 이름 바꾸기 각 1건 (둘 다 Ctrl+Z 로 되돌림), `p1.txt` 휴지통 삭제 1건, TV-06 휴지통 삭제 3건 · 복사 1건 |
| 클립보드 | `clipboard` 시나리오 · 명령 모음 · Ctrl+C 가 시험 파일 목록을 씀. 스크립트가 끝에 실행 전 텍스트만 되돌림 (텍스트였던 경우) |
| 휴지통 | 이번 실행 항목 4개 (`p1` · TV-06 `one` · `two` · `three`) 는 `$R` · `$I` 파일을 지워 제거. 이전 날짜 (2026-12-08 00:08) spike 항목 2개는 건드리지 않음 |
| 시험 파일 | `%TEMP%\winder-measure` (스크립트 삭제, 없음 확인), `%TEMP%\winder-o24-gui` 삭제, `winder-verify-*` (앱이 삭제, 없음 확인). 측정 CSV (`%TEMP%\winder-startup-* · winder-folder-* · winder-ops-*.csv`) 는 근거로 남김 |
| 프로세스 | 끝난 뒤 `winder.exe` 0개 확인 |
| 수정 뒤 재측정 (2026-12-08T15:37Z ~ 15:42Z) | 시험 파일 약 1.1GB (`%TEMP%\winder-measure\ops`, 스크립트 삭제) · debug 재현 폴더 (`%TEMP%\winder-measure\dbg`, 삭제), `%TEMP%\winder-measure` 없음 확인. 실행 취소 기록 = breadcrumb 드롭 복사 1건 (대상은 스크립트가 삭제). 클립보드 = 잠김으로 쓰기 실패 (변경 없음). 끝난 뒤 `winder.exe` 0개 확인 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08 | 작성 (NFR · AC 판정, 결함 5건 · 검증 도구 3건, 알려진 항목 15건, 사용자 확인 목록 18개) | 계획 Step O24, 사용자 승인 2026-12-08T14:46:01Z |
| 2026-12-08T15:42:26Z | D-1 ~ D-3 수정 · 재측정 (3.1절), NFR-03 드래그 · NFR-10 통과로, K-01 ~ 03 해결, K-16 ~ 19 추가 | 사용자 결정 A (audit 2026-12-08T15:17:44Z) |
