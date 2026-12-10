# NFR 요구사항 - U1 foundation

- 출처: `aidlc-docs/inception/requirements/requirements.md` 6절 (NFR-01 ~ NFR-18), 계획 답변 Q1 ~ Q10 (모두 A)
- U1 의 목적 = 위험 항목 기술 검증 + 뼈대. 성능 NFR 은 U1 에서 측정 기반을 만들고 TV 로 1차 판정, 최종 판정은 Build and Test
- 2026-12-07T11:03:47Z 변경: 외부 리뷰 · 사용자 결정 반영 (다크 모드 · 폰트 제외, CI = GitHub Actions, 측정 지표 보정, TV-07 추가)
- 2026-12-07T12:27:19Z 변경: 의존성에 `windows-core` 추가 (Code Generation Phase S 중 사용자 승인, COM 콜백 구현)
- 2026-12-07T16:03:26Z 변경: S7 재합의 반영 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z). Win+E → 실행 단축키 (NFR-01 · 07 · 13 · 14), NFR-18 신설, NFR-03 셸 메뉴 예외, NFR-06 경로 해석 작업 스레드 · 비동기 이동 대기 구간, NFR-11 휴지통 플래그 · 복원 방식, NFR-01 참고 지표 2개 · 재부팅 직후 콜드 스타트 (Build and Test)
- 측정 환경 (Q7-A): 이 PC (Windows 11 build 26300, 논리 코어 16), release 빌드, 다른 무거운 프로그램 종료 상태

## 1. 성능 (Performance)

| ID | 요구 (원 NFR) | U1 목표 · 범위 | 측정 방법 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- | --- |
| NFR-01 | 창 첫 프레임 300ms | 내 PC 위치로 시작하는 콜드 스타트 | 프로세스 생성 시각 (`GetProcessTimes`) → 첫 `WM_PAINT` 처리 후 `DwmFlush` 완료 시각 (Q8-A). 빈 창으로 통과하지 않도록 첫 폴더 표시 완료 (기본 보기 이동 완료) 시각 `ready` 도 함께 기록. 참고 지표 2개 (창 전체 첫 그리기, 항목 그리기 끝) 도 함께 기록 (M21 측정기). 시작 요약 로그 + 상태 표시줄. 실행 단축키 입력부터의 시간 = S2b 합성 입력 실측 (입력 → 첫 프레임 중앙값 108.8 ms), 실제 키 입력 확인은 Build and Test | 첫 프레임 10회 중앙값 ≤ 300ms (`ready` · 참고 지표는 기록 · 보고) | TV-04, Build and Test (재부팅 직후 콜드 스타트 1회, 실행 단축키 실제 키 입력) |
| NFR-02 | 1만 항목 첫 화면 200ms, 전체 1초 | 칼럼뷰 시험 패널 (1개 열) 기준 | 열거 작업 제출 → 첫 묶음 화면 반영 시각, 마지막 묶음 반영 시각 | 첫 화면 ≤ 200ms, 전체 ≤ 1s (로컬 SSD 폴더) | TV-05 (기록), 최종 판정 U2 · U4 |
| NFR-03 | UI 스레드 단일 작업 ≤ 50ms (예외: 셸 컨텍스트 메뉴 생성 · 실행 = 타사 확장 코드 포함, 생성 전 대기 커서 표시) | 메시지 처리 1건 단위 | debug · release 모두 메시지 처리 시간 측정, 50ms 초과 시 Warn 로그 (메시지 종류 · 소요 시간). TV 중 최대값 기록. 셸 메뉴 구간은 구분해 기록하고 판정에서 제외 (S6 실측: 응답 없는 UNC 항목에서도 0.46 s) | 스크롤 · 테마 전환 · 트리 이동 중 최대값 ≤ 50ms | TV-03, TV-05 |
| NFR-04 | 개인 작업 집합 ≤ 100MB | 내 PC 표시 상태 1분 유휴 (+ 기본 보기 4개 동시 표시 값 기록, U5 대비) | `GetProcessMemoryInfo` + `PROCESS_MEMORY_COUNTERS_EX2` 의 `PrivateWorkingSetSize` (요구 정의와 같은 지표), 참고로 `PrivateUsage` 도 기록 | 1 pane ≤ 100MB | TV-04 |
| NFR-06 | 느린 경로 300ms 대기 표시 · 취소 | 작업 스레드 기반 (BR-F-30 ~ 39: 막힌 작업 스레드 교체 포함). 경로 해석 (주소창 입력 · 세션 복원 경로 · 명령줄 경로) 은 UI 스레드에서 하지 않고 작업 스레드에서 해석 · 도달성 확인 후 성공한 항목 (PIDL) 만 보기 · 트리에 전달 (BR-F-82). 기본 보기 이동 · 트리 펼치기는 비동기 (S6 실측 UI 정지 0 ms) → 이동 시작 (`OnNavigationPending`) 부터 완료 · 실패 이벤트까지 = pane 대기 구간 (300ms 넘으면 대기 표시), 취소 = 다른 폴더로 이동 (BR-F-83) | 첫 결과 없이 300ms 경과 시 `TaskSlow` 발생 여부 (예시 테스트: 지연 주입 열거), TV-07 UI 스레드 정지 시간 | 300ms ± 50ms 안에 대기 표시, 취소 시 결과 폐기. 응답 없는 경로의 해석 · 이동 · 트리 펼치기 중 UI 스레드 단일 작업 ≤ 50ms (NFR-03, 셸 메뉴는 예외) | 단위 테스트, TV-07 (S6 실측, M25 재확인), 완성 판정 U2 |

## 2. 안정성 · 신뢰성 (Reliability)

| ID | 요구 (원 NFR) | U1 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-07 | 창마다 별도 프로세스 | exe 실행 · 실행 단축키 모두 새 프로세스, 주 창은 단일 인스턴스 검사 없음. 상주 프로세스는 누를 때마다 `CreateProcess` (BR-F-48), 주 창은 `WM_SETHOTKEY` 를 `DefWindowProc` 에 넘기지 않음 (BR-F-49) | 실행 단축키 3회 → 프로세스 3개 (기존 창 활성화 없음), 1개 강제 종료 시 나머지 유지 | S2 · S2b 사전 확인, M25 재확인 (합성 입력), Build and Test (실제 키 입력) |
| NFR-08 | 셸 확장 오류 방어 | COM 콜백 · 작업 스레드 · 메시지 처리 경계에서 패닉 · 오류 포착 (BR-F-10 ~ 16), `panic="unwind"` | 의도적 패닉 주입 시 프로세스 유지 + Error 로그 1건 | TV-03 |
| NFR-10 | 오류 로그 | 형식 · 순환 (BR-F-20 ~ 25). release = Error · Warn + 시작 요약 1줄 | 10MB x 5 유지, 다중 프로세스 동시 쓰기에서 줄 섞임 없음 | PBT (순환 계획 · 한 줄 형식), 다중 프로세스 쓰기 통합 테스트 |
| NFR-11 | 데이터 안전 | 휴지통 삭제 · 복원만, `IFileOperation` 사용 (`FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, BR-F-50), 복원 = 휴지통 목록 항목의 `undelete` 실행 (`MoveItem` 되돌리기 금지, BR-F-51), 자체 삭제 로직 없음 | 삭제 3개 → 복원 3개 원위치 | TV-06 (S5 통과, M25 재확인) |
| NFR-14 | 실행 단축키 원복 보장 | `enable(combo)` · `disable` (BR-F-40 ~ 46 · 48), 대상 = `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 1개, `RegistryPort` 추상화. 끄기 = 상주 프로세스 종료 + Run 값을 변경 전 상태로 복원 (없었으면 삭제) | 임의 초기 상태에서 켜기 → 끄기 왕복 후 Run 값 상태 동일 (초기가 Winder 값이면 없음), 끄기 후 상주 프로세스 0개 | PBT-02 왕복, M14 (시험 키 대체 · 상주 프로세스 시험), Build and Test (로그온 자동 시작 = 실제 Run 값) |

## 3. 호환성 · 시스템 영향 · 배포

| ID | 요구 (원 NFR) | U1 범위 | 합격 기준 | 검증 |
| --- | --- | --- | --- | --- |
| NFR-12 | Windows 11 22H2 (22621)+ x64 | 시작 시 `RtlGetVersion` build 확인 → 미만이면 안내 후 종료 코드 2. 매니페스트 `supportedOS` = Windows 10/11 GUID | build 판정 함수 예시 테스트 (22620 / 22621 / 26300) | 단위 테스트 |
| NFR-13 | asInvoker · HKCU 만 · 네트워크 통신 없음 · 상주 프로세스는 실행 단축키를 켠 경우 1개만 | 매니페스트 `requestedExecutionLevel=asInvoker`. 레지스트리 쓰기는 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 1개와 `HKCU\Software\Winder` 만. 네트워크 API 사용 없음. 상주 프로세스 = 실행 단축키를 켠 경우만 사용자 세션당 1개 (이름 있는 뮤텍스, BR-F-48) | 소스 검사: `HKEY_LOCAL_MACHINE` 쓰기 · 소켓 · HTTP API 사용 0건 (AC-34-4). 상주 프로세스 중복 실행 방지 | Code Generation 검사 항목, M14 상주 프로세스 시험 |
| NFR-15 | Per-Monitor DPI v2 | 매니페스트 `dpiAwareness=PerMonitorV2`, `WM_DPICHANGED` 처리 (권장 사각형 적용, 렌더 대상 재생성) | 배율 다른 모니터 이동 시 흐림 없음 (모니터 1대면 배율 변경으로 대체) | 수동 확인 (TV-05 와 함께) |
| NFR-16 | portable 단일 exe | CRT 정적 링크, 외부 DLL · 설치 · 레지스트리 등록 없이 실행. 배포 = GitHub Release (태그 push 시 자동 빌드 · 업로드, Deployment Pipeline stage) | exe 1개 복사로 실행 (`dumpbin /dependents` 로 `VCRUNTIME*.dll` 의존 없음 확인) | Build and Test, Deployment Pipeline |
| NFR-18 | 상주 프로세스 자원: 창 없음, 키 입력 감시 (키보드 훅) 없음, 개인 작업 집합 ≤ 10MB | 실행 단축키 상주 실행 모드 (C-18 LaunchHotkey, BR-F-48): 메시지 전용 창, `RegisterHotKey(MOD_NOREPEAT)` 로 등록한 조합 1개의 `WM_HOTKEY` 만 수신 | 보이는 창 0개, 키보드 훅 API (`SetWindowsHookEx`) 사용 0건 (소스 검사), 유휴 개인 작업 집합 (`PrivateWorkingSetSize`) ≤ 10MB (S2b 실측 1.1 MB) | Code Generation 검사 항목, M25 재확인 |

## 4. 유지보수성 (Maintainability, Q4 · Q6 · Q9)

| 항목 | 기준 |
| --- | --- |
| 툴체인 | `rust-toolchain.toml` = 1.95.0, MSRV 1.95 |
| unsafe 경계 | `winder-core` · `winder-app` = `#![forbid(unsafe_code)]`. `unsafe` 는 `winder-shell` 과 `winder-ui` 의 창 프로시저 · 렌더 경계만, 블록마다 `// SAFETY:` 주석 |
| 정적 검사 | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` 통과 |
| 테스트 (NFR-17) | `winder-core` 순수 로직 단위 테스트 필수. PBT = `proptest`, 사례 256개 기본, 실패 seed 는 `proptest-regressions/` 에 기록 · 보관 |
| CI | GitHub Actions (`windows-latest`): push · PR 마다 fmt → clippy → test → 소스 검사 (네트워크 API · HKLM 쓰기 · 키보드 훅 API · core 의 windows 의존 0건). 로컬은 같은 순서의 `tools/check.ps1`. PBT 실패 시 seed · 축소 입력이 로그에 출력되고 `proptest-regressions/` 는 저장소에 커밋 (PBT-08) |
| 저장소 | Git, GitHub private `knowgyu/winder`. 커밋 · push 는 사용자 요청 시 |
| 의존성 | U1 = `windows` + `windows-core` (COM 콜백 `#[implement]`, 2026-12-07T12:27:19Z 승인) + (dev) `proptest` 만 (Q3-A). 추가는 사용자 사전 질문 |

## 5. 사용성 · 접근성 (Usability, Q10)

| 항목 | 기준 | 검증 |
| --- | --- | --- |
| 키보드 조작 | U1 시험 기능 전부 키보드로 가능: 툴바 항목 Tab 이동, 칼럼뷰 시험 패널 방향키 · Home · End · PageUp · PageDown · F2 · Esc, 배너 닫기 | 수동 확인 목록 (검증 보고서) |
| 고대비 | 고대비 테마 감지 (`SPI_GETHIGHCONTRAST`) 시 칼럼뷰 시험 패널 · 배너 · 상태 표시줄이 시스템 색 (`GetSysColor`) 사용, Mica 끔 | 수동 확인 |
| 화면 낭독기 | 기본 보기 · 폴더 트리는 Windows 컨트롤 기본 지원. 칼럼뷰 UI Automation 은 1차 범위 제외 (요구사항 8절) | N/A |

## 6. 확장성 · 가용성 · 보안 판단

| 범주 | 판단 |
| --- | --- |
| 확장성 (Scalability) | 서버 · 사용자 부하 개념 없음. 데이터 규모 = 폴더 항목 수 (NFR-02, 1만 항목) 로 대체. 작업 스레드 = min(4, 코어 수) 고정 |
| 가용성 (Availability) | 단일 사용자 데스크톱 앱. 프로세스 격리 (NFR-07) · 오류 경계 (NFR-08) 로 대체, 세션 복원은 U6 |
| 보안 (Security) | Security Baseline 확장 사용 안 함. 최소 기준 = NFR-13 (권한 · HKCU · 네트워크 없음 · 상주 프로세스 1개 한정) + NFR-18 (키 입력 감시 없음) |

## 7. U1 범위 밖 NFR

| ID | 담당 unit | 사유 |
| --- | --- | --- |
| NFR-05 칼럼뷰 200ms | U4 | U1 은 1개 열만 |
| NFR-09 세션 2초 저장 | U6 | 세션 모델 · AtomicFile 은 U6 |
