# Code Generation 계획 - U1 foundation (rev 2)

- **이 계획이 U1 Code Generation 의 유일한 기준 (single source of truth)**. 계획에 없는 코드는 만들지 않고, 순서대로 실행하며 Step 마다 체크박스를 즉시 갱신
- rev 2 (2026-12-07T11:03:47Z): 외부 리뷰 (Fable 5.2) 와 사용자 결정 반영. 기술 검증 (TV) 을 일회용 스파이크로 먼저 실행 (Phase S) 하고, 결과로 요구 · 설계를 재합의한 뒤 본 구현 (Phase M) 진행
- Workspace 루트: `c:\Users\knowgyu\Desktop\AI Essential 3rd\실습코드 1207\self-pjt` (Greenfield, Cargo workspace 4 crate, unit-of-work.md 디렉터리 구성)
- 애플리케이션 코드 = workspace 루트 (`Cargo.toml`, `crates/`, `tools/`, `.github/`, 스파이크 = `spikes/`). 문서 = `aidlc-docs/construction/foundation/` (markdown 만)
- 저장소: GitHub private `knowgyu/winder`. 커밋 · push 는 Phase 경계에서 사용자에게 알리고 진행

## 1. Unit 맥락

| 항목 | 내용 |
| --- | --- |
| 담당 스토리 (전체) | US-21 (실행 단축키를 누를 때마다 새 창 · 새 프로세스), US-25 (라이트 테마 · 팔레트 구조), US-31 (셸 확장 오류 방어), US-32 (오류 로그), US-34 (설치 없이 · 권한 없이 · DPI) |
| 담당 스토리 (일부) | US-20 (실행 단축키 엔진 + `--hotkey-off`, 설정 화면은 U6), US-33 (측정 기반 · 첫 측정), US-05 · US-07 (휴지통 삭제 · 복원, 셸 실행 취소 기록 합류 검증), US-13 (칼럼뷰 기초), US-08 (클래식 전체 메뉴 검증) |
| 선행 unit | 없음 (첫 unit) |
| 이후 unit 에 주는 인터페이스 | `Command` · `Effect` · `reduce` (다중 pane 구조), `AppError` · `guard`, `Logger`, `TaskRunner` · `FileOpQueue`, `ItemId`, `RegistryPort`, `Palette`, `RenderContext`, `MainWindow` 골격 |
| 소유 데이터 | DB 없음. 로그 파일 (`%LOCALAPPDATA%\Winder\logs`), 레지스트리 (`HKCU\Software\Winder`, 실행 단축키 자동 시작 값 = `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 1개) |
| crate 경계 | `winder-core` (순수, unsafe 금지, Windows 의존 없음) → `winder-shell` (Win32 · COM, unsafe 격리) → `winder-ui` (창 · 렌더) → `winder-app` (진입점, unsafe 금지) |
| 의존성 (사전 승인) | `windows` 0.101 (Step 1 에서 추가 완료), `windows-core` 0.101 (`windows` 와 같은 버전 고정, COM 콜백 `#[implement]` 용, 2026-12-07T12:27:19Z 승인), dev `proptest` 1.12 |
| API 범위 | 공개 Windows API 만 (requirements 6절) |
| 자동화 친화 (Win32 대체 규칙) | 웹 `data-testid` 대신 컨트롤 ID 상수 (`IDC_<COMPONENT>_<ROLE>`) 와 고정 창 클래스 이름 (`Winder.<Component>`), 값 변경 금지 |

## 2. 기존 작업 처리 (rev 1)

| rev 1 Step | 처리 |
| --- | --- |
| Step 1 workspace 구성 | 유지 (완료). 빌드 불가 · 품질 기준 미달 (리뷰 H1) 은 M1 에서 보완 |
| Step 2 ~ 6 `winder-core` 초안 | 리뷰에서 버그 7건 재현 (H7, M1, M4, M5, M7 등) + 설계 변경 (다중 pane, `ItemId`, 테마) → M2 ~ M6 에서 재작성 |

## 3. Phase S - 기술 검증 스파이크 (일회용)

- 위치: `spikes/tv-spike/` (workspace 밖 별도 Cargo 프로젝트, 본 코드에서 참조하지 않음). 품질 기준 (clippy · 테스트) 적용 안 함, 결과 확인용
- 목적: 설계를 뒤집을 수 있는 항목을 본 구현 전에 실측 (리뷰 H2 ~ H6)
- 실제 Win+E 레지스트리 변경 (S2) 과 응답 없는 경로 시험 (S6) 은 실행 직전 사용자에게 알림

- [x] **Step S1: 스파이크 골격** - 최소 Win32 창 + `IExplorerBrowser` + `INameSpaceTreeControl` + 시험 메뉴 (시험 항목별 실행), 측정값 · 관찰을 콘솔과 `spikes/tv-spike/results.md` 에 기록. 매니페스트 (asInvoker, PerMonitorV2, Common Controls v6) + 링커 `/DEPENDENTLOADFLAG:0x800`
- [x] **Step S2: TV-02 Win+E** - 대상 키 원래 상태 기록 → HKCU 키 쓰기 → Win+E 로 스파이크 exe 가 새 프로세스로 뜨는지 (3회, 프로세스 3개) → 원복 후 키 상태 비교 + 기본 탐색기 복귀 확인. 사용자 확인: Win+E 직접 누르기
- [x] **Step S3: TV-01 · TV-03** - Windows 다크 모드에서 기본 보기 · 트리 · 제목 표시줄 라이트 일관 여부 (사용자 화면 확인), Mica 보이는 영역. 트리 선택 → 보기 이동, 클래식 전체 메뉴 (하위 메뉴 · 타사 확장), 보기 안 F2 · Del · Ctrl+C · Ctrl+V · Ctrl+Z 가속키 전달 (`TranslateAccelerator` 경로), COM 이벤트 콜백 의도적 패닉 → 프로세스 유지, DLL 링커 옵션 상태에서 타사 셸 확장 메뉴 정상 여부
- [x] **Step S4: TV-04** - release 빌드 콜드 스타트 10회 첫 프레임 · 첫 폴더 표시 (`ready`) 시간, 1 pane 1분 유휴 `PrivateWorkingSetSize`, 기본 보기 4개 동시 표시 메모리
- [x] **Step S5: TV-06** - 임시 폴더 파일 3개를 `IFileOperation` 휴지통 삭제 (`FOFX_ADDUNDORECORD` 사용 / 미사용 비교), `PostDeleteItem` 의 휴지통 항목으로 복원, 탐색기 · 기본 보기 Ctrl+Z 동작, 기본 보기 안 이름 바꾸기 · 삭제 후 Ctrl+Z, 같은 경로 재삭제 시 복원 대상
- [x] **Step S6: TV-07** - 응답 없는 UNC (라우팅되지 않는 주소의 공유 경로) 와 끊긴 매핑 드라이브 (있으면) 로 보기 이동 · 트리 펼치기 · 우클릭 메뉴 시 UI 스레드 차단 시간, 차단 중 다른 조작 가능 여부
- [x] **Step S7: 스파이크 보고서 · 재합의** - `aidlc-docs/construction/foundation/spike-report.md` (TV 별 측정 · 관찰 · 판정 · 설계 영향). 영향 있는 요구 (FR-03, NFR-01 · 04 · 06 등) · 설계 변경안을 사용자에게 제시하고 승인 후 문서 반영. **이 Step 승인 전에는 Phase M 을 시작하지 않음**
  - 완료 메모: 재합의 3.1 ~ 3.6 추천안 사용자 승인 (2026-12-07T16:03:26Z), 보고서 = `aidlc-docs/construction/foundation/spike-report.md`. Win+E 제외 결정 (2026-12-07T15:37:05Z) 에 따라 S2b (실행 단축키 실측, 보고서 2.2b) 를 계획 외로 추가 실행. 요구 · 스토리 · 설계 문서와 이 계획 (1절 · 5절, M1 · M5 ~ M8 · M13 · M14 · M16 · M17 · M20 · M21 · M24 · M25, 7절 신설) 에 반영

## 4. Phase M - 본 구현

각 Step 의 "대상" = 반영할 AC · BR · NFR. 테스트 파일 = `crates/<crate>/tests/<주제>.rs`, PBT = `<주제>_prop.rs`

### A. 프로젝트 구조 · CI

- [x] **Step 1 (rev 1): workspace 구성** - `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, 4 crate, `windows` · `proptest` 추가
- [x] **Step M1: workspace 보완 · CI** - 대상: 리뷰 H1, NFR-17, 유지보수성 기준
  - `winder-shell` · `winder-ui` 의 `lib.rs` 생성 (빌드 가능 상태), `.gitattributes` (줄 끝 통일)
  - `.github/workflows/ci.yml` (windows-latest, Rust 1.95.0: fmt → clippy `-D warnings` → test → 소스 검사), `tools/check.ps1` (같은 순서, 로컬용)
  - 소스 검사 항목: 네트워크 API (`WinHttp`, `WinInet`, `WSAStartup`, `TcpStream`, `UdpSocket`) · `HKEY_LOCAL_MACHINE` 쓰기 0건, 키보드 훅 (`WH_KEYBOARD_LL` · `WH_KEYBOARD`) 0건 (NFR-18), `winder-core` 의 `windows` 의존 없음, 앱 코드의 색 상수는 `Palette` 밖에 없음 (AC-25-2)

### B. 비즈니스 로직 (`winder-core`, 재작성)

- [x] **Step M2: 오류 · 시작 모델** - 대상: BR-F-02 (`ready`), 04, 05, 14, 15 · AC-34-2 · AC-21-2
- [x] **Step M3: 로그 모델** - 대상: BR-F-20 ~ 25 (번호 5 이상 정리) · AC-32-1 · AC-32-2
- [x] **Step M4: 작업 모델** - 대상: BR-F-30 ~ 39 · 75. `TaskKey` (보기 작업 · `Op(n)` · `Verify`), `ItemId` · `Item`, `TaskTable`, `DualQueue` (보기 작업 전용), `BatchPolicy`, 막힘 판정 순수 함수
- [x] **Step M5: 실행 단축키 엔진 · 경로** - 대상: BR-F-40 ~ 47 · AC-20-2 · AC-20-3 · AC-20-4 (엔진) · NFR-14. 레지스트리 = HKCU `Run` 의 `Winder` 값 1개. 조합 검증, 켜기 순서 (조합 등록 실패 = `HotkeyTaken` 으로 중단, Run 값 쓰지 않음), Run 값 직전 상태 롤백, Winder 값 백업 안 함, 다른 프로그램 값 보호, 상태 판정 (`Off` · `Ok` · `PathMismatch` · `ChangedByOther` · `HotkeyTaken` · `AgentNotRunning`), 정규화 멱등 · 단순 대소문자 비교, 명령 문자열 경로 추출 보정
- [x] **Step M6: 휴지통 · 테마 · 상태 · 검증 모델** - 대상: BR-F-50 ~ 53, 60 ~ 63, 70 ~ 75 · AC-25-1 ~ 3 · AC-05-1 · AC-07-1 (검증). `RecycledRecord` (시작 시각 · 휴지통 안 `$R` 파일 경로), `Palette` (라이트 1종, 단일 출처), 다중 pane `WindowState` · `NoticeId` · `reduce` (아이콘 요청 · 검증 세대 · 파일 조작 key 보정), debug 전용 명령 분리, `verify`

### C. 비즈니스 로직 테스트 (`winder-core/tests`)

- [x] **Step M7: 예시 기반 테스트** - Step M2 ~ M6 의 BR + 리뷰 재현 사례 7건 (삭제 중 재삭제, 실행 단축키 Run 값 롤백 · 자기 백업, 아이콘 요청 교대, 검증 결과 폐기, 정규화 비멱등, 순환 잔여 파일) 을 회귀 테스트로
- [x] **Step M8: 속성 기반 테스트 (PBT-02 · 03 · 07 · 08)** - business-logic-model 7절 (보정판). 생성기는 BR 기준 (구현에 맞춰 좁히지 않음): `hotkey_prop.rs` (Run 값 왕복 · 켜기 실패 불변 · 반복 켜기 백업 불변), `path_prop.rs` (멱등), `log_prop.rs` (순환 · 한 줄 형식), `task_prop.rs` (최신 세대만 수용)
- [x] **Step M9: 비즈니스 로직 요약** - `aidlc-docs/construction/foundation/code/core-summary.md`

### D. 시스템 연동 계층 (`winder-shell`)

- [x] **Step M10: 오류 경계 · 기반** - 대상: BR-F-10 ~ 15 · AC-31-1 · AC-31-2. `guard` · `guard_callback`, 패닉 훅 (로그만), COM STA RAII, `RtlGetVersion`, 경로 (`%LOCALAPPDATA%`, exe)
- [x] **Step M11: Logger** - 대상: BR-F-20 ~ 25 · AC-32-1 ~ 3 · LC-07. 줄마다 열고 닫기, 순환 뮤텍스 (대기 1초), 실패 시 디버거 출력 · 30초 쉼
- [x] **Step M12: TaskRunner · FileOpQueue** - 대상: BR-F-30 ~ 39 · AC-33-4 · LC-01 ~ 04 · LC-14. STA 작업 스레드 (`MsgWaitForMultipleObjectsEx` 대기), 막힌 스레드 교체, 파일 조작 직렬 큐, 열거 (PIDL `ItemId` · 아이콘 인덱스 동시 조회 · 적응형 묶음), 300ms `TaskSlow`
- [x] **Step M13: 실행 단축키 엔진 · 휴지통 · 테마 · 측정 · 메뉴** - 대상: BR-F-40 ~ 53, 60 ~ 63 · AC-20-3 · NFR-18 · LC-11 · 12 · 13. 실행 단축키 엔진 (Run 값 백업 · 원복, 상주 실행 모드, RegisterHotKey, BR-F-40 ~ 49) 과 HKCU `RegistryPort` (값 단위 읽기 · 쓰기 · 삭제, `Run` 키 자체는 삭제 안 함), 휴지통 삭제 (`FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`, `PostDeleteItem` 기록) · 복원 (휴지통 목록 항목 + `undelete`, BR-F-50 · 51), 강조색 · 고대비 감지, 메모리 (`PrivateWorkingSetSize`), 클래식 전체 메뉴 호스트
- [x] **Step M14: 시스템 연동 테스트** - 대상: AC-31-1 · AC-31-2 · AC-32-3 · AC-20-2 · AC-20-3. 경계 (COM 오류 · 패닉), 여러 프로세스 동시 로그 (자식 프로세스 4개, 순환 포함), TaskRunner (패닉 작업 · 대체 · 막힘 교체), FileOpQueue (순서 · 폐기 없음), 레지스트리 (Run 값 백업 · 원복, 실제 `Run` 키 대신 `HKCU\Software\Winder\Test` 시험 키만), 상주 프로세스 (조합 등록 · 해제 · 중복 실행 방지, 시험 전용 조합 · 뮤텍스 이름)
- [x] **Step M15: 시스템 연동 요약** - `aidlc-docs/construction/foundation/code/shell-summary.md`

### E. 화면 (`winder-ui`)

- [x] **Step M16: MainWindow 골격** - 대상: BR-F-07, 08, 14, 49, 60 ~ 63 · AC-34-3 · AC-25-1 · AC-25-3 · AC-21-1 · LC-04 · LC-06. 창 프로시저 패닉 = 잡고 종료, Mica · 제목 표시줄 (Windows 강조색 표시 설정 따름, BR-F-60 · 62), DPI, 시스템 색 변경 → `ThemeChanged`, `WM_SETHOTKEY` 를 `DefWindowProc` 에 넘기지 않음 (FR-14 보호, BR-F-49), 다중 pane 배치 (U1 = 1개), 메시지 처리 시간 감시, 결과 전달 (8ms 예산), 배너 (`NoticeId`) · 툴바 · 상태 표시줄, 가속키 전달 경로 (S3 결과대로)
- [x] **Step M17: 기본 보기 · 폴더 트리 · 컨텍스트 메뉴** - 대상: BR-F-80 ~ 83 · TV-03 · TV-07 · AC-31-1 · AC-08-1 (U1 범위) · NFR-03 (메뉴 예외) · NFR-06. `IExplorerBrowser` (이동 완료 → `LocationChanged`, `ready` 시각), `INameSpaceTreeControl`, 클래식 전체 메뉴 (생성 전 대기 커서). BR-F-80 ~ 83 (트리 ↔ 보기 연결, 경로 해석 작업 스레드, 비동기 이동 대기 표시), 이동 중 재이동 동작 확인
- [x] **Step M18: RenderContext · 칼럼뷰 시험 패널** - 대상: BR-F-70 ~ 74 · TV-05 · NFR-15 · 접근성 기준 · LC-09 · LC-10. Direct2D · DirectWrite (시스템 기본 글꼴), 장치 손실 재생성, `Palette` 색만 사용, 가상화 1개 열, 키보드 조작, F2 Edit 덧씌우기 (한글 IME), 아이콘 LRU 512
- [x] **Step M19: 화면 순수 로직 테스트 · 요약** - 배치 · 가시 행 범위 · LRU 순수 함수 테스트 (`crates/winder-ui/tests/`), `aidlc-docs/construction/foundation/code/ui-summary.md`

### F. 진입점 · 검증 (`winder-app`)

- [x] **Step M20: 진입점 · 시작 순서 · 매니페스트** - 대상: BR-F-01 ~ 07, 46, 82 · AC-21-1 · AC-34-1 · AC-34-2. 시작 순서 · 종료 코드 0 / 2 / 3 / 4, 명령줄 경로 (작업 스레드에서 해석, BR-F-82), `--hotkey-off`, 상주 실행 모드 진입 (BR-F-48), `winder.manifest` (UTF-8 코드 페이지 없음), `build.rs` (`/MANIFEST:EMBED`, `/DEPENDENTLOADFLAG:0x800`), release `windows_subsystem`
- [x] **Step M21: 검증 메뉴 · TV 실행기 (debug 전용)** - 대상: TV-01 ~ 07 · AC-33-1 · AC-33-3. 스파이크 시험을 본 구조로 다시 실행할 수 있게 (`Verify(TvId)` 작업), `--measure-startup` (TV-04 반복용, 참고 지표 2개 함께 기록: 창 전체 첫 그리기 · 항목 그리기 끝), 결과 → `%LOCALAPPDATA%\Winder\verify\verification-log.md`

### G. 도구 · 문서 · 검사

- [x] **Step M22: 도구 스크립트** - `tools/measure-startup.ps1` (release 콜드 스타트 10회 → 중앙값)
- [x] **Step M23: 빌드 · 검사 확인** - `cargo build --workspace` (debug · release), `tools/check.ps1` 통과, GitHub Actions CI 통과 확인. 테스트 실행 결과 기록 · 판정은 Build and Test
- [x] **Step M24: 문서** - `README.md` (빌드 · 실행 · 검사, `--hotkey-off` · exe 없이 Run 값을 지우는 `reg delete` 명령), `aidlc-docs/construction/foundation/code/app-summary.md`
- [x] **Step M25: 기술 검증 보고서** - TV-05 실행 + 본 구조에서 TV-01 · 03 · 04 · 06 · 07 재확인, TV-02 는 실행 단축키 (상주 프로세스, 합성 입력) 재확인 + NFR-18 상주 메모리 측정 → `aidlc-docs/construction/foundation/verification-report.md`. 눈으로 볼 항목은 확인 목록으로 사용자 확인 요청
  - 완료 메모 (2026-12-08T04:50:00Z): `verification-report.md` 작성. TV-04 Pass, 나머지 확인 필요 (자동 항목 통과, 사용자 확인 목록 M-01 ~ M-15). TV-07 에서 제품 결함 (대기 중 다른 폴더 이동 불가, BR-F-83) 발견 · 수정 (계획 외 변경, 보고서 6절), 4차 실행에서 자동 항목 통과

## 5. 스토리 · AC 추적

| AC | Step |
| --- | --- |
| AC-21-1 · AC-21-3 | S2, S2b, M13, M16, M20, M25 |
| AC-21-2 · AC-33-1 | S2b, S4, M2, M20, M21, M22, M25 |
| AC-25-1 · AC-25-3 | S3, M6, M16, M25 |
| AC-25-2 | M1 (소스 검사), M6, M7 |
| AC-31-1 · AC-31-2 | S3, M10, M14, M17 |
| AC-31-3 (U1 부분) | M10, M16, M25 |
| AC-32-1 · AC-32-2 · AC-32-3 | M3, M8, M11, M14 |
| AC-33-3 | S4, M13, M21, M25 |
| AC-33-4 | M1 (소스 검사), M12 |
| AC-34-1 | M20 (매니페스트 · CRT 정적) |
| AC-34-2 | M2, M20 |
| AC-34-3 | M16, M18 |
| AC-34-4 | M1 (소스 검사) |
| AC-20-2 · AC-20-3 · AC-20-4 (엔진) | S2, S2b, M1 (훅 검사), M5, M8, M13, M14, M20 (`--hotkey-off`), M21, M25 |
| AC-05-1 · AC-07-1 (검증) | S5, M6, M13, M21, M25 |
| AC-08-1 (U1 검증) | S3, M17 |
| US-13 기초 | M6, M16, M18 |

## 6. 예상 규모

- Phase S: 7 Step, 스파이크 소스 약 5 ~ 8개 (일회용), 보고서 1개
- Phase M: 25 Step, 소스 약 50개, 테스트 약 18개, 문서 5개, workflow 2개 (CI, release 는 Deployment Pipeline stage)
- 진행 중 계획에 없는 구조 변경이 필요해지면 멈추고 계획 수정 승인 요청

## 7. Build and Test 로 넘기는 항목

S7 재합의 (`spike-report.md` 3.1 · 3.3 · 3.5 · 5절) 로 Phase M 이 아닌 Build and Test 에서 확인할 항목

- 재부팅 직후 콜드 스타트 1회 측정 (S4 · M22 는 OS 파일 캐시가 따뜻한 상태의 값)
- 실행 단축키: 실제 키 입력 (S2b · M25 는 합성 입력), 관리자 권한 창이 앞일 때, 로그온 자동 시작 (HKCU `Run`)
- 폴더 트리 클릭 시험 = UI Automation 또는 실제 입력 (게시한 마우스 메시지로는 트리 선택이 바뀌지 않음). 키 시험은 `SetKeyboardState` + 포커스 창 게시 방식 사용 가능
