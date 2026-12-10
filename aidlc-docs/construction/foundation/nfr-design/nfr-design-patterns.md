# NFR 설계 패턴 - U1 foundation

- 출처: `nfr-requirements/nfr-requirements.md`, 계획 `plans/foundation-nfr-design-plan.md` Q1 ~ Q13 (모두 A, 2026-12-07T10:35:03Z)
- 논리 컴포넌트 ID (LC-xx) = `logical-components.md`

## 1. 복원력 (Resilience)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 오류 경계 (Bulkhead per call) | NFR-08 | COM 콜백 · 셸 호출 · 작업 실행은 `guard` / `guard_callback` 으로 감쌈 (`catch_unwind`). 패닉 · COM 오류 = 그 호출만 실패, COM 콜백은 `E_FAIL` 반환. 자동 차단 없음 (Q1-A), 매 발생 Error 로그. 창 프로시저 · 메시지 루프 패닉은 계속 실행하지 않음 (아래 "UI 스레드 패닉") | LC-05 |
| 작업 단위 격리 + 감시 재생성 (Supervisor) | NFR-08, NFR-03, NFR-06 | 작업마다 `catch_unwind` → `TaskOutcome::Failed`, 스레드 유지. 스레드가 예기치 않게 끝나면 다시 생성. 한 작업에서 10초 이상 돌아오지 않는 스레드는 "막힘" 으로 풀에서 빼고 새 스레드로 보충 (최대 4개 추가, BR-F-39, 리뷰 H3) | LC-02, LC-03 |
| 재시도 없음 · 사용자 재실행 (Fail fast) | NFR-06 | 열거 · 휴지통 복원 실패 시 자동 재시도 없음, 실패 표시만 (Q3-A) | LC-01 |
| 로그 실패 무해화 (Fallback + Backoff) | NFR-10 | 쓰기 실패한 줄은 `OutputDebugStringW` 로만 출력. 연속 3회 실패 시 30초 동안 파일 쓰기 시도 중단 후 재개 (Q4-A). 로그 경로 자체를 못 만들면 `OutputDebugStringW` 만 사용 (BR-F-01 "실패해도 계속") | LC-07 |
| UI 스레드 패닉 (Catch-log-exit) | NFR-08 | 창 프로시저 · 메시지 루프에서 잡음 → Error 로그 → (U6 이후 세션 저장) → unwind 완료 후 루프 밖에서 안내 대화상자 → 종료 코드 4. 패닉 훅은 로그만 (BR-F-14 · 15, 리뷰 M2) | LC-05 |
| 설정 변경 검증 후 원복 (Verify-then-rollback) | NFR-14 | 실행 단축키 `enable(combo)` = 조합 검증 (BR-F-47) → 상주 프로세스 시작 · 조합 등록 (이미 쓰는 조합이면 `HotkeyTaken` 으로 중단, Run 값은 쓰지 않음) → Run 값 쓰기 후 다시 읽어 기대값과 다르면 호출 직전 상태로 되돌리고 이번에 만든 백업 삭제. `disable` = 상주 프로세스 종료 + Run 값이 Winder 를 가리킬 때만 백업 상태로 복원, 다른 프로그램이 바꾼 값은 건드리지 않음. 복구 명령 `--hotkey-off` (BR-F-41 · 42 · 46, 리뷰 M1) | LC-11 |
| 경로 해석 작업 스레드 위임 (Offload) | NFR-06, NFR-03 | 경로 해석 (주소창 입력, 세션 복원 경로, 명령줄 경로) 은 UI 스레드에서 `SHParseDisplayName` · `SHCreateItemFromParsingName` 호출 금지 → 작업 스레드에서 해석 · 도달성 확인 후 성공한 항목 (PIDL) 만 보기 · 트리에 전달, 300ms 넘으면 대기 표시 · 취소 (BR-F-35 · 82). 근거 = S6 실측: UI 스레드 해석은 응답 없는 UNC 경로에서 42 s 정지 | LC-01, LC-02 |
| 비동기 이동 대기 구간 (Pending tracking) | NFR-06 | 기본 보기 이동 · 트리 펼치기는 비동기 (S6 실측 UI 정지 0 ms) → 이동 시작 (`OnNavigationPending`) 부터 완료 · 실패 이벤트까지 = pane 대기 구간 (300ms 넘으면 대기 표시), 취소 = 다른 폴더로 이동 (실패 이벤트까지 약 75 s, BR-F-83) | C-23, C-27 |

## 2. 확장성 (Scalability)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 파일 조작 직렬 큐 | NFR-11 | 파일 조작은 전용 직렬 큐 1개 (작업 스레드와 별도), 제출마다 고유 key `Op(n)`, 대체 · 폐기 없음 (BR-F-38, 리뷰 H7) | LC-14 |
| 우선순위 2단 큐 + 한도 | NFR-03, NFR-06 | High = 한도 없음, Low = 512개 한도 (넘으면 가장 오래된 것 폐기, 결과 = `Cancelled`) (Q5-A) | LC-01 |
| 같은 대상 대체 (Supersede) | NFR-06 | 보기 작업만: 같은 `TaskKey` 새 제출 → 큐의 이전 대기 작업 즉시 제거, 실행 중 작업은 `CancelToken` 설정 + 세대 번호로 늦은 결과 폐기 (BR-F-32 ~ 35) | LC-01, LC-04 |
| 적응형 묶음 (Adaptive batching) | NFR-02 | 첫 묶음 = 100개 또는 50ms, 이후 = 1,000개 또는 100ms 중 먼저 도달 (Q6-A) | LC-02 |
| 고정 스레드 수 | NFR-03 | 작업 스레드 = min(4, 논리 코어 수). 1번은 시작 즉시, 2 ~ 4번은 첫 프레임 뒤 생성 | LC-02 |

## 3. 성능 (Performance)

| 패턴 | 대상 NFR | 설계 | 컴포넌트 |
| --- | --- | --- | --- |
| 지연 초기화 (Lazy init) | NFR-01, NFR-04 | 첫 프레임 전 = 로그 · OS 확인 · COM · 창 · 기본 보기 · 폴더 트리 · 작업 스레드 1개. 첫 프레임 뒤 = 작업 스레드 2 ~ 4, 실행 단축키 상태 확인 (BR-F-43 · 44). 칼럼뷰 시험 첫 전환 시 = Direct2D · DirectWrite 팩터리 (Q7-A) | LC-08 |
| 조건부 추가 지연 (Fallback plan) | NFR-01 | TV-04 중앙값 > 300ms 이면 기본 보기 · 폴더 트리 생성도 첫 프레임 뒤로 이동 (빈 영역 배경만 먼저 표시). S4 실측 중앙값 110.6 ms 로 미발동 → 설계 순서 유지 (지연 생성은 빈 창만 약 60 ms 일찍 보이고 항목 표시는 약 14 ms 늦음) | LC-08 |
| 단순 렌더 대상 + 교체 가능 추상화 | NFR-03, NFR-15 | `ID2D1HwndRenderTarget`, `D2DERR_RECREATE_TARGET` 시 대상만 재생성, DPI 변경 시 `SetDpi` + 다시 그림. `RenderContext` (C-34) 인터페이스 뒤에 숨겨 U4 에서 스왑 체인 교체 가능 (Q8-A) | LC-09 |
| 가상화 그리기 | NFR-02, NFR-03 | 칼럼뷰 시험 패널은 보이는 행 + 위아래 1화면만 텍스트 배치 (`IDWriteTextLayout`) 생성 · 보관 | LC-09 |
| 2단 아이콘 캐시 | NFR-02, NFR-04 | 열거 중 작업 스레드에서 아이콘 인덱스 함께 조회 (빠진 항목만 `Icons` 요청, 요청 = 보이는 행 중 아이콘 없는 전체, 종료 시 대기 목록 정리, BR-F-72) → UI 스레드에서 (인덱스, 크기, DPI) 키로 Direct2D 비트맵 LRU 512개 (Q9-A) | LC-10 |
| 메시지 처리 시간 감시 (Watchdog) | NFR-03 | 메시지마다 QPC 측정 (항상 켬), 50ms 초과 = Warn 로그 (메시지 · 시간), 최대값 보관 → 상태 표시줄 · 검증 보고서 (Q10-A). 셸 컨텍스트 메뉴 생성 · 실행 구간 (NFR-03 예외) 은 구분해 기록하고 최대값 판정에서 제외 | LC-06 |
| 셸 메뉴 예외 구간 + 대기 커서 | NFR-03 | 셸 컨텍스트 메뉴 생성 · 실행 (타사 확장 코드 포함) 은 UI 스레드에서 실행하는 50ms 기준 예외, 생성 전 대기 커서 표시. 작업 스레드에서 메뉴를 만드는 방식은 COM 아파트 · 메뉴 메시지 전달 제약으로 쓰지 않음. 근거 = S6 실측: 응답 없는 UNC 항목에서도 0.46 s, 응답 없음 상태까지 가지 않음 | C-14, LC-06 |
| STA 대기 중 메시지 처리 | NFR-08 | STA 작업 스레드는 큐 대기 시 `Condvar` 대신 `MsgWaitForMultipleObjectsEx` 로 기다리며 COM 메시지를 처리 (셸 확장의 STA 호출 교착 방지, 리뷰 M10) | LC-02 |
| 결과 전달 묶음 처리 + 시간 예산 | NFR-03 | 결과 공유 큐 + 대기 알림 1개만 유지, UI 스레드는 1회 최대 8ms 분량 처리 후 남으면 다시 알림 (Q12-A) | LC-04 |
| 시작 시간 계측 | NFR-01 | 프로세스 생성 시각 (`GetProcessTimes`) 기준 단계별 시각 기록 → 시작 요약 1줄 + 첫 폴더 표시 완료 `ready` 1줄. 참고 지표 2개 함께 기록 (M21 측정기): 창 전체 첫 그리기 (그릴 창이 남지 않은 첫 시점, 부모 첫 `WM_PAINT` 때는 자식 창이 아직 그려지기 전), 항목 그리기 끝 (`ready` 뒤 그릴 창이 남지 않은 첫 시점). 재부팅 직후 콜드 스타트 1회는 Build and Test | LC-08, LC-12 |
| 메모리 계측 | NFR-04 | `GetProcessMemoryInfo` + `PROCESS_MEMORY_COUNTERS_EX2` (`PrivateWorkingSetSize`, 참고 `PrivateUsage`) 를 검증 메뉴에서 기록 | LC-12 |

## 4. 보안 (Security, NFR-13 · NFR-18 범위)

| 패턴 | 설계 | 컴포넌트 |
| --- | --- | --- |
| DLL 검색 경로 고정 | 링커 `/DEPENDENTLOADFLAG:0x800` 로 정적 import DLL 을 System32 에서만 로드, 앱이 직접 여는 DLL 은 System32 전체 경로. 런타임 `SetDefaultDllDirectories` 는 쓰지 않음 (타사 셸 확장 영향 회피, 리뷰 M3) | 빌드 설정 |
| 쓰기 대상 고정 (Allow-list) | 레지스트리 쓰기 경로 = 코드 상수 2개 (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 1개, `HKCU\Software\Winder`). Run 값 = `GetModuleFileNameW` 결과를 큰따옴표로 감싼 exe 경로 + 상주 실행 모드 인자 | LC-11 |
| 최소 권한 | 매니페스트 asInvoker, HKLM 쓰기 없음, 네트워크 API 없음 (소스 검사) | 빌드 설정 |
| 상주 최소화 · 키 입력 감시 없음 | 상주 프로세스는 실행 단축키를 켠 경우만 사용자 세션당 1개 (이름 있는 뮤텍스), 창 없음 (메시지 전용 창). `RegisterHotKey(MOD_NOREPEAT)` 로 등록한 조합 1개의 `WM_HOTKEY` 만 받고 키보드 훅은 쓰지 않음. 조합 = Ctrl · Alt · Shift 중 2개 이상 + 문자 · 숫자 · F1 ~ F24 만 허용 (단일 수정 키 · Win 키 조합 거부, 다른 앱 단축키를 빼앗는 범위 최소화) (BR-F-47 · 48) | LC-11 |

## 5. 호환성 · 배포 · 유지보수성

| 패턴 | 대상 NFR | 설계 |
| --- | --- | --- |
| 시작 시 환경 검사 | NFR-12 | `RtlGetVersion` build < 22621 → 안내 → 종료 코드 2 (판정은 `winder-core` 순수 함수) |
| 매니페스트 선언 | NFR-13, NFR-15 | asInvoker, PerMonitorV2, Common Controls v6, supportedOS, UTF-8 코드 페이지 |
| 단일 파일 배포 | NFR-16 | CRT 정적 링크, 외부 리소스 파일 없음 |
| 포트 · 어댑터 (Ports and adapters) | NFR-14, NFR-17 | Windows 의존 동작 (레지스트리 · 시계 · 파일 목록) 은 `winder-core` trait 로 추상화, 실제 구현 = `winder-shell`, 테스트 구현 = 메모리 → PBT 로 검증 |
| 순수 계산 분리 | NFR-10, NFR-17 | 로그 순환 계획 · 한 줄 형식 · 작업 세대 판정 · OS 판정 · 실행 단축키 조합 검증 (BR-F-47) = 순수 함수 (`winder-core`) |
| 프로세스 격리 | NFR-07 | 주 창은 단일 인스턴스 검사 없음, 창 = 프로세스 1개. 실행 단축키는 누를 때마다 상주 프로세스가 `CreateProcess` (현재 exe) + `AllowSetForegroundWindow` (BR-F-48). 주 창은 `WM_SETHOTKEY` 를 `DefWindowProc` 에 넘기지 않음 (단축키가 창에 묶이면 다음 입력이 기존 창만 활성화, BR-F-49) |

## 6. NFR 대응 확인 (ND-1)

| NFR | 패턴 (절) |
| --- | --- |
| NFR-01 | 3 지연 초기화 · 조건부 추가 지연 · 시작 시간 계측 |
| NFR-02 | 2 적응형 묶음, 3 가상화 그리기 · 아이콘 캐시 |
| NFR-03 | 2 큐 · 고정 스레드 수, 3 감시 · 결과 전달 시간 예산 · 셸 메뉴 예외 구간 |
| NFR-04 | 3 지연 초기화 · 아이콘 캐시 한도 · 메모리 계측 |
| NFR-06 | 1 재시도 없음 · 막힌 스레드 교체 · 경로 해석 작업 스레드 위임 · 비동기 이동 대기 구간 (TV-07 결과, BR-F-82 · 83), 2 같은 대상 대체 (대기 표시 300ms 는 BR-F-35) |
| NFR-07 | 5 프로세스 격리 (실행 단축키 포함) |
| NFR-08 | 1 오류 경계 · 작업 격리 · 경계 밖 패닉 |
| NFR-10 | 1 로그 실패 무해화, 5 순수 계산 분리, 잠금 = LC-07 |
| NFR-11 | `IFileOperation` 사용 (LC-13: `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, 복원 = 휴지통 목록 항목 `undelete`), 파일 조작 직렬 큐 (LC-14), 자체 삭제 로직 없음 |
| NFR-12 | 5 시작 시 환경 검사 |
| NFR-13 | 4 전체 |
| NFR-14 | 1 검증 후 원복, 5 포트 · 어댑터 |
| NFR-15 | 3 렌더 대상 DPI 처리, 5 매니페스트 |
| NFR-16 | 5 단일 파일 배포 |
| NFR-17 | 5 포트 · 어댑터 · 순수 계산 분리 |
| NFR-18 | 4 상주 최소화 · 키 입력 감시 없음 |
| 유지보수성 · 접근성 | nfr-requirements 4 · 5절 기준을 Code Generation 에서 그대로 적용 (색 = `Palette` 단일 출처, 고대비 = 시스템 색, LC-09) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | UI 스레드 패닉 = 잡고 종료, 막힌 작업 스레드 교체, 파일 조작 직렬 큐 (LC-14), 보기 작업만 대체, STA 대기 중 메시지 처리, Win+E 롤백 보정, 아이콘 요청 보정, DLL 로딩 = 링커 옵션, 측정 지표 보정 | 외부 리뷰 H3 · H7 · M1 · M2 · M3 · M4 · M10 · Low |
| 2026-12-07T16:03:26Z | Win+E → 실행 단축키 (검증 후 원복 · 지연 초기화 · 쓰기 대상 = Run 값, 프로세스 격리에 `WM_SETHOTKEY` 처리), 상주 최소화 · 키 입력 감시 없음 (NFR-18) 신설, 경로 해석 작업 스레드 위임 · 비동기 이동 대기 구간 · 셸 메뉴 예외 구간 신설, 시작 시간 참고 지표 2개, 조건부 추가 지연 미발동 기록, 휴지통 플래그 · 복원 방식 확정 | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
