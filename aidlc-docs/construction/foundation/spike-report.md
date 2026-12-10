# 스파이크 보고서 - U1 foundation (Phase S, S1 ~ S6)

- 목적: 설계를 뒤집을 수 있는 기술 검증 (TV) 항목을 본 구현 (Phase M) 전에 실측하고, 결과로 요구 · 설계를 재합의 (계획 Step S7)
- 기간: 2026-12-07 (S1 ~ S6 실측, 보고서 작성)
- 환경: Windows 11 Home 26H2 (build 26300.9974, x64), 논리 코어 16, 화면 DPI 144 (150 %), Windows 앱 모드 다크, 투명 효과 꺼짐, 제목 표시줄 강조색 켜짐, Rust 1.95.0, windows 0.101.0 + windows-core 0.101.0 (2026-12-07 승인)
  - build 26300 은 Insider 전용이 아니라 일반 배포 26H2 (활성화 패키지 KB5121794). Microsoft 설명상 24H2 (26100) · 25H2 (26200) · 26H2 (26300) 는 같은 시스템 파일을 공유하므로, 이 보고서의 셸 동작은 같은 월간 업데이트 수준의 24H2 · 25H2 에도 해당 (기능 플래그 배포 상태만 PC 마다 다를 수 있음)
- 스파이크: `spikes/tv-spike/` (일회용, 제품 코드에서 참조하지 않음). 원본 기록 = `spikes/tv-spike/results.md` (프로그램이 쓴 절 + 수동 진단 절), 원시 자료 = `spikes/tv-spike/results/` (git 제외: 캡처, 실행 기록, CSV)
- TV-05 (칼럼뷰 1천 · 1만 항목) 는 칼럼뷰 구현이 필요해 Phase M (M18 · M25) 에서 실시 (계획 그대로)

## 1. 요약

| TV | 판정 | 핵심 근거 | 설계 영향 |
| --- | --- | --- | --- |
| TV-01 다크 모드에서 라이트 일관 | 통과 (제목 표시줄 = 사용자 설정) | 평균 밝기 트리 0.99 · 보기 1.00 · 스크롤 막대 0.94 · 상태 표시줄 0.91, 제목 표시줄 0.37 = 사용자의 강조색 표시 설정 | 3.4 (BR-F-60 · 62 문구) |
| TV-02 Win+E 연결 | 연결 실패, 원복 통과 | Win+E 를 탐색기의 직접 실행 경로 (DirectLaunch) 가 먼저 처리하고, HKCU 동사 연결은 그 경로가 실패할 때만 쓰임. 2026-08 업데이트 (26100.9278) 부터 들어온 코드, PC 별 단계 배포. 원복 = 키 4개 없음으로 정확히 복귀 | 3.1 (사용자 결정으로 Win+E 제외) |
| TV-02b 실행 단축키 (S2b, Win+E 대체) | 상주 RegisterHotKey 방식 통과 | 입력 → 첫 프레임 중앙값 108.8 ms, 전체 화면 앱 앞에서도 동작, 상주 1.1 MB. 바로 가기 키 방식은 3.1 s (탐색기 3.0 s 고정 대기) · 전체 화면 앞 미동작 | 3.1 (FR-13 · FR-14 · NFR-01 · NFR-14 변경, NFR-18 신설) |
| TV-03 호스팅 기능 | 통과 | 트리 ↓ 키 → 보기 이동, 클래식 전체 메뉴 (하위 메뉴 · 타사 확장), F2 · Ctrl+Z · Ctrl+C · Ctrl+V · Del · Ctrl+Z 가속키, 콜백 패닉 포착 후 정상 | 3.5 (트리 ↔ 보기 연결 규칙) |
| TV-04 시작 시간 · 메모리 | 통과 | 첫 프레임 중앙값 110.6 ms (10회), 1천 항목 · 60초 유휴 개인 작업 집합 8.8 MB | 3.3 (변경 없음, 참고 지표) |
| TV-06 휴지통 · 실행 취소 | 방식 확정 | FOF_ALLOWUNDO 로 Winder 자체 삭제가 셸 실행 취소 기록에 합류 (기본 보기 Ctrl+Z 로 복원), 앱 복원 = 휴지통 목록 항목 + undelete | 3.2 (FR-03 · BR-F-50 · 51) |
| TV-07 응답 없는 경로 | 부분 실패 | UNC 경로 해석 UI 스레드 42 s 정지 (응답 없음 표시), 보기 이동 · 트리 펼치기는 비동기 (정지 0 ms), 메뉴 0.46 s, 작업 스레드 검사는 UI 영향 없음 | 3.6 (작업 스레드 해석 필수, NFR-03 메뉴 예외) |

## 2. TV 별 측정 · 관찰

### 2.1 S1 골격 (빌드 · 호스팅 기반)

| 항목 | 결과 |
| --- | --- |
| 매니페스트 포함 (asInvoker, PerMonitorV2, Common Controls 6.0, supportedOS Windows 10/11, activeCodePage 없음) | 통과 (RT_MANIFEST 1506 bytes) |
| DPI 인식 = PerMonitorV2, comctl32 v6 로드 | 통과 |
| /DEPENDENTLOADFLAG:0x800 (exe 의 DependentLoadFlags) | 0x0800, 통과 (dumpbin 교차 확인) |
| VCRUNTIME 의존 | 없음 (정적 CRT) |
| 기본 보기 (IExplorerBrowser) · 폴더 트리 (INameSpaceTreeControl) 호스팅 | 통과 (내 PC 표시, 트리 루트 펼침) |
| 같은 프로세스에 올라온 Windows 폴더 밖 모듈 | 2개 (OneDrive FileSyncShell64, Adobe CoreSync): 셸 확장이 프로세스 안으로 들어옴 (NFR-08 근거) |
| 키보드 포커스 | 보기 (DirectUIHWND). 지연 생성에서도 보기로 이동 (리뷰 COM-1 수정) |

### 2.2 TV-02 Win+E (S2)

| 단계 | 결과 |
| --- | --- |
| 켜기 전 HKCU | 키 4개 (CLSID {52205fd8-...} / shell / opennewwindow / command) 모두 없음. HKLM 은 open · OpenNewWindow 동사 (DelegateExecute = {52205fd8-...}) |
| 켜기 (백업 → (기본값) = 따옴표 exe, DelegateExecute = "" → 재확인 → SHChangeNotify) | 통과 |
| Win+E (합성 키 입력, 사용자 입력 4분 대기 중 없음) | 일반 탐색기 창 ("홈"), 스파이크 0 |
| 같은 동사 직접 실행 (ShellExecute shell:::{52205fd8-...} opennewwindow) | 스파이크 실행 1 (인자 없음): 연결 값 자체는 유효 |
| explorer.exe 재시작 후 Win+E, open 동사 추가 재정의 후 Win+E, 둘 다 + 재시작 | 모두 일반 탐색기 |
| 끄기 (원복) | 원복 후 상태 = 켜기 전 상태 (키 4개 없음, 값 형식 · 바이트 비교), 백업 삭제. 독립 확인: reg query 키 없음, 원복 후 동사 경로 = 일반 탐색기 |
| NFR-07 (Win+E 3회 → 프로세스 3개, 1개 강제 종료 시 나머지 유지) | Win+E 로는 확인 불가. 직접 실행 창 3개 사전 시험에서 통과 (3개 · 1개 강제 종료 · 나머지 2개 유지 · 정상 종료 2/2) |

원인 (Win+E 대안 조사: 이 PC 의 explorer.exe · ExplorerFrame.dll 등을 Microsoft 공개 기호로 읽기 전용 역어셈블, 레지스트리 · 기능 상태 읽기 전용 조회, 타사 사례):

- 탐색기의 Win+E 처리 (CTray::_HandleGlobalHotkey) 는 기능 플래그 63202390 이 켜져 있으면 HKCU `Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\<세션>\DirectLaunchHandlers` 에 등록된 탐색기 내부 창으로 실행 메시지 (WM_COPYDATA, 5초 제한) 를 먼저 보냄. 성공하면 끝, 실패할 때만 기존 경로 (shell:::{52205fd8} 의 opennewwindow 동사 ShellExecuteEx = HKCU 재정의 적용)
- 처리기 창은 탐색기가 시작할 때마다 다시 등록됨 (ExplorerFrame, 기능 플래그 62678564) → 탐색기 재시작 · 동사 범위 확대 · SHChangeNotify 가 효과 없던 이유. 이 PC 실측: 값 존재, 창 클래스 MessageWindowClass, 소유 = 재시작한 explorer.exe
- 코드 도입 시점: 26100.9278 (2026-08-27 업데이트) 부터. 22631 (23H2) · 26100.9168 이하는 동사 경로만 (HKCU 연결이 Win+E 에 적용). 같은 빌드라도 PC 마다 기능 플래그 배포 상태가 다름. 다른 파일 관리자 (Directory Opus, Files, Arke, RustyFiles) 도 2026-10 ~ 11 에 같은 현상 보고
- 이 PC 기능 상태 (읽기 전용 조회): 62678564 = 켜짐 (단계 배포 우선순위), 63202390 = 별도 설정 없음 (기본값으로 켜짐 동작)
- HKCU 동사 연결이 지금도 적용되는 경로: {52205fd8} 동사 직접 실행 (S2 실측), 인자 없는 explorer.exe 실행 (정적 분석), 직접 실행이 실패한 Win+E (처리기 미등록 · 5초 무응답 · 관리자 권한 탐색기)
- 시작 메뉴 · 작업 표시줄의 파일 탐색기 실행도 직접 실행을 먼저 시도하는 코드가 있고 이 PC 에서 해당 기능이 켜져 있음 (실행 시험 안 함)
- Windows 에는 기본 파일 관리자를 지정하는 공식 설정이 없음 (2026-12 기준)
- 사용자 결정 (2026-12-07T15:37:05Z): Win+E 는 쓰지 않고, 바꿀 수 있는 다른 키 조합으로 Winder 를 실행 → 2.2b 에서 방식 실측

### 2.2b 실행 단축키 (S2b, Win+E 대체)

시험 조합 Ctrl+Alt+E, release, 키는 SendInput 합성 입력 (조합이 등록된 것을 확인한 뒤에만 보내 다른 앱에 키가 가지 않게 함). 원본 = results.md 의 "S2b ..." 절

| 항목 | (가) 시작 메뉴 바로 가기의 "바로 가기 키" (탐색기가 등록 · 실행) | (나) 작은 상주 프로세스 + RegisterHotKey |
| --- | --- | --- |
| 등록 · 해제 | 바로 가기 (.lnk) 생성 · 삭제 즉시 (0 ms, 탐색기 재시작 없음) | RegisterHotKey · UnregisterHotKey 즉시 |
| 입력 → 프로세스 생성 | 약 3.0 s 고정 (2999 ~ 3018 ms, n=7) | 중앙값 3.1 ms (입력 → WM_HOTKEY 2.7 ms) |
| 입력 → 첫 프레임 (NFR-01 300 ms) | 중앙값 3112.6 ms (n=6), 실패 | 중앙값 108.8 ms (105.7 ~ 151.4, n=6), 통과 |
| 전체 화면 창이 앞일 때 (QUNS_BUSY, 이 PC 의 전체 화면 VS Code) | 실행 안 됨 (대조 실험: 전체 화면 앞 8 s 안 실행 없음 → 일반 창 앞 3.0 s 뒤 실행) | 6/6 동작 |
| 매번 새 프로세스 (FR-14) | 실행된 창이 STARTF_USEHOTKEY 로 단축키를 넘겨받음 (WM_SETHOTKEY). 기본 처리하면 2회차 입력이 아무것도 실행하지 않음, WM_SETHOTKEY 를 무시하면 매번 새 프로세스 | 누를 때마다 CreateProcess |
| 새 창이 앞에 표시 | 6/6 | 5/6 (AllowSetForegroundWindow 후) |
| 상주 프로세스 | 없음 | 1개 (창 없음, 키 입력 감시 없음). 유휴 개인 작업 집합 1.1 MB (PrivateUsage 1.5 MB) |

- (가) 의 동작 원인 (실행 단축키 조사, explorer.exe · windows.storage.dll · appresolver.dll 공개 기호 읽기 전용 분석):
  - 등록: IPersistFile::Save 가 시작 메뉴 · 바탕 화면 등 8개 폴더 안의 바로 가기면 그 자리에서 탐색기 작업 표시줄 창에 등록 메시지를 보내고, 탐색기가 RegisterHotKey (MOD_NOREPEAT) 로 등록 → 생성 즉시 등록. 삭제 · 이름 변경은 폴더 변경 알림으로 해제 · 갱신
  - 3.0 s: 키가 눌리면 탐색기가 "같은 단축키를 이미 가진 창" 을 찾으려고 모든 최상위 창에 WM_GETHOTKEY 를 비동기로 묻고, 3,000 ms 타이머를 건 뒤 응답이 다 오거나 타이머가 끝나야 실행. 응답이 늦는 창이 하나라도 있으면 매번 3초 (이 PC 는 6/6 회 3초). 같은 단축키를 가진 창이 있으면 새로 실행하지 않고 그 창을 앞으로 가져옴 (FR-14 위반의 원인)
  - 이 PC 의 응답 없는 창 (원인 분석 에이전트 측정): 일시 중단 상태로 남은 설정 앱 (SystemSettings.exe) 의 창 2개. 나머지 327개 창은 14 ms 안에 응답. 다른 앱의 상태에 좌우되어 Winder 가 통제할 수 없음
  - 같은 3,000 ms 검색 코드가 22621 (23H2) 부터 현재 빌드까지 모두 있음 (DirectLaunch 와 무관한 오래된 동작). 바로 가기 위치 · AppUserModelID · 키 조작으로는 피할 수 없음
  - 전체 화면 · 프레젠테이션 상태 (QUNS_BUSY) 이면 바로 가기 키를 무시하는 검사가 코드에 있음
  - 바로 가기 키는 조합을 검증하지 않음 (Ctrl+E 같은 단일 수정 키도 등록됨) · Win 조합은 표현 불가
- 후보 조합 6개 (Ctrl+Alt+E, Ctrl+Shift+E, Alt+Shift+E, Ctrl+Alt+Shift+E, Ctrl+Alt+W, Ctrl+Alt+F) 는 이 PC 에서 전역 등록 없음 (RegisterHotKey 확인. 앱 안 단축키는 이 방법으로 알 수 없음)
- 합성 입력이 RegisterHotKey 단축키를 발동시키는지 따로 확인: 자체 등록 조합 4.4 ms 에 WM_HOTKEY 수신
- 정리 확인: 시험 바로 가기 삭제, 조합 해제, 시험 창 0

### 2.3 TV-01 · TV-03 (S3)

| 항목 | 결과 |
| --- | --- |
| 평균 밝기 (Rec.709 상대 휘도, 0 ~ 1) | 폴더 트리 0.99, 기본 보기 1.00, 세로 스크롤 막대 (System32, 항목 많음) 0.94, 상태 표시줄 0.91, 제목 표시줄 0.37 (강조색). 캡처 눈 확인 일치 |
| Mica | 투명 효과가 꺼져 있어 보이지 않음 (DWMSBT_MAINWINDOW 설정은 성공) |
| 트리 → 보기 | ↓ 키 → OnSelectionChanged → 보기 이동 (약 0.51 ~ 0.58 s, 트리가 키보드 선택을 약 0.5 s 늦게 알림) |
| 트리 자동 선택 | 시작 직후 트리가 루트를 스스로 선택하고 약 0.5 s 뒤 OnSelectionChanged 를 보냄 → 그대로 따르면 시작 폴더가 내 PC 로 덮어써짐 (S4 에서 발견). 클릭 · 키 입력 뒤 2 s 안의 선택만 따르도록 해 해결 |
| SetItemState(NSTCIS_SELECTED) | 선택은 바뀌지만 OnSelectionChanged 없음 → 보기 → 트리 동기화에 써도 되돌이 이동 없음 |
| 클래식 전체 메뉴 | 파일 36 명령 · 5 하위 메뉴 (반디집, 연결 프로그램, 보내기 등 채워짐), 드라이브 12 명령 (Everything 검색 포함), 화면 표시 시 아이콘 · 하위 메뉴 정상 (IContextMenu3 메시지 전달) |
| DLL 링커 옵션 상태의 타사 확장 | Defender shellext (Program Files) 로드 · 메뉴 정상, 반디집 · Everything · 퀵 서치 항목 정상 |
| 기본 보기 가속키 (메시지 루프 → TranslateAcceleratorIO) | F2 이름 바꾸기 0.52 s, Ctrl+Z 0.21 s, Ctrl+C, Ctrl+V 0.21 s, Del (휴지통) 0.36 s, Ctrl+Z 복원 0.20 s 모두 통과 |
| COM 콜백 의도적 패닉 (OnNavigationComplete) | catch_unwind 로 포착 1건, E_FAIL 반환, 오류 로그, 다음 탐색 정상 (NFR-08) |

- 시험 키는 실제 입력 (SendInput) 대신 이 스레드의 포커스 창에 게시 + SetKeyboardState 로 수정 키 상태를 맞춤 (다른 앱으로 입력이 새지 않음). 같은 메시지 루프 경로를 지남
- 게시한 마우스 메시지로는 트리 선택이 바뀌지 않음 (실제 커서 위치 사용으로 보임) → 클릭 자동 시험은 UI Automation 등 다른 방법 필요
- 부수 영향: 시험 중 클립보드가 시험 파일로 바뀜 (Ctrl+C 시험)

### 2.4 TV-04 시작 시간 · 메모리 (S4, release)

| 지표 (프로세스 생성 기준, 각 10회) | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 지연 생성 (첫 프레임 후 생성) |
| --- | --- | --- |
| 첫 프레임 (NFR-01 정의: 부모 첫 WM_PAINT + DwmFlush) | 중앙값 110.6 ms (94.9 ~ 126.6) | 49.2 ms (41.1 ~ 61.0), 빈 창 |
| 창 전체 첫 그리기 (그릴 창 없음 첫 시점, 참고) | 119.2 ms (104.4 ~ 139.8) | 51.6 ms, 빈 창 |
| 탐색 완료 이벤트 (OnNavigationComplete) | 73.2 ms (첫 탐색은 동기라 첫 프레임보다 앞섬) | 117.2 ms |
| 항목 처음 확인 (ready) | 126.8 ms | 140.6 ms |
| 항목 그리기 끝 (ready 뒤 그릴 창 없음 첫 시점) | 130.7 ms (110.6 ~ 149.2) | 143.6 ms (132.0 ~ 187.9) |
| ready 감지 구간 폭 | 0.4 ms | 0.2 ms |

| 메모리 (PrivateWorkingSetSize) | 결과 |
| --- | --- |
| 보기 1개 · 1천 항목 폴더 · 자세히 보기 · 60초 유휴 (NFR-04 조건) | 8.8 MB (PrivateUsage 12.3 MB), 통과 |
| 보기 1개 · 내 PC · 60초 유휴 | 6.5 MB |
| 보기 4개 동시 (2 x 2, 트리 없음, U5 대비) | 8.0 MB (PrivateUsage 11.6 MB) |
| 참고: System32 표시 중 (수천 항목) | 약 16.5 MB (상태 표시줄 값) |

- 매회 새 프로세스로 시작했지만 OS 파일 캐시는 따뜻한 상태 (재부팅 직후의 완전한 콜드 스타트 아님)
- results.md 의 묶음 s4-nfr04-1000items-20261207T151538Z · ...151704Z 는 트리 자동 선택 때문에 내 PC 에서 잰 값이라 무효 (항목 수 1). 유효 값 = ...151857Z (항목 수 1000)

### 2.5 TV-06 휴지통 · 실행 취소 (S5)

| 시험 | 결과 |
| --- | --- |
| IFileOperation 휴지통 삭제 + PostDeleteItem | 통과. 단 PostDeleteItem 이 주는 항목은 휴지통 목록 항목이 아니라 $Recycle.Bin 안 물리 파일 ($R...) 이라 메뉴에 "복원" 없음 |
| 앱 복원 | 휴지통 폴더를 열거해 $R 경로가 같은 목록 항목을 찾고 "undelete" 실행 → 원래 경로 · 내용 복원 (79 ~ 114 ms) |
| 같은 경로를 두 번 삭제 | 각 목록 항목이 자기 내용 (v1, v2) 을 복원, 통과 |
| 기본 보기 Ctrl+Z (같은 프로세스) | FOF_ALLOWUNDO 만 · FOF_ALLOWUNDO + FOFX_ADDUNDORECORD 모두 Winder 자체 삭제를 복원 (약 0.66 s). 두 플래그 모두 없으면 복원 안 됨. FOFX_ADDUNDORECORD 단독은 시험 안 함 |
| 기본 보기 안 이름 바꾸기 · 삭제 후 Ctrl+Z | S3 에서 통과 |
| MoveItem 으로 $R 파일을 되돌리는 복원 | 파일은 돌아오지만 $I 정보 파일이 남음 → 복원 방법으로 부적합 |
| 탐색기 (다른 프로세스) 의 Ctrl+Z | 그 프로세스에 실제 키 입력이 필요해 자동 시험 제외 |

- 문서 근거: SHFILEOPSTRUCT 의 FOF_ALLOWUNDO 설명 = "In Windows Vista and later systems, the scope of the undo is a user session ... The undo state is held in the Explorer.exe process". IFileOperation::SetOperationFlags 의 FOFX_ADDUNDORECORD (Windows 8 이상) = "should be placed on the undo stack ... preferred to FOF_ALLOWUNDO"
- 따라서 실행 취소 기록은 창 (프로세스) 별이 아니라 사용자 세션 단위로 다른 Winder 창 · 탐색기와 공유될 것으로 예상 (미시험)

### 2.6 TV-07 응답 없는 네트워크 경로 (S6, release)

| 단계 (단계마다 다른 문서용 주소 \\192.0.2.N) | UI 스레드 | 결과 |
| --- | --- | --- |
| 작업 스레드 도달성 검사 (파일 속성 읽기) | 정지 0 ms | 21.1 s 뒤 실패 |
| 경로 해석 (SHCreateItemFromParsingName, 주소 입력과 같은 방식) | 42.0 s 정지, IsHungAppWindow (응답 없음) 표시 | 0x80070043 (네트워크 이름 없음) |
| 기본 보기 이동 (검증 안 한 단순 PIDL) | 호출 1 ms, 정지 0 ms | 75 s 뒤 OnNavigationFailed |
| 트리 루트 추가 + 펼치기 | 호출 1 ms, 정지 0 ms | 비동기 |
| 우클릭 메뉴 만들기 | 0.46 s (응답 없음 표시 없음) | 명령 13개 |
| 끊긴 매핑 드라이브 | - | 이 PC 에 매핑 드라이브 없음, 생략 |

## 3. 재합의 항목 (변경 제안)

각 항목의 "추천" 을 승인하면 해당 문서에 반영하고 Phase M 을 시작함.

### 3.1 실행 단축키 (Win+E 대체, FR-13 · FR-14 · NFR-01 · NFR-14, BR-F-40 ~ 46, US-20 · US-21)

배경: Win+E 는 탐색기의 직접 실행 경로가 먼저 처리해 HKCU 연결로 넘겨받을 수 없고 (2.2), 가로채려면 저수준 키보드 훅 상주가 필요함. 사용자 결정 (2026-12-07T15:37:05Z) 으로 Win+E 는 제외하고, 바꿀 수 있는 다른 키 조합으로 Winder 를 실행.

방식 비교 (2.2b 실측):

| 방식 | 입력 → 첫 프레임 | 전체 화면 앱이 앞일 때 | 상주 프로세스 | 판단 |
| --- | --- | --- | --- | --- |
| (가) 시작 메뉴 바로 가기의 "바로 가기 키" (Windows 기능, 탐색기가 실행) | 약 3.1 s (탐색기 안 3.0 s 고정 대기) | 동작 안 함 | 없음 | 비추천: 빠른 실행이라는 목적에 맞지 않음 (NFR-01 의 10배) |
| (나) 작은 상주 프로세스 + RegisterHotKey | 0.11 s | 동작 | 1개 (창 없음, 1.1 MB) | 추천 |
| (다) 작업 표시줄 고정 + Win+Shift+숫자 (Windows 기능, 새 인스턴스) | 측정 안 함 | - | 없음 | 조합을 고를 수 없음, 보조 안내로만 |

(나) 는 이전 Win+E 가로채기 (키보드 훅) 와 다름: 모든 키 입력을 보지 않고, 등록한 조합 1개를 눌렀을 때만 Windows 가 알려 줌 → 훅 시간 제한 · 알림 없는 훅 제거 · 시작 메뉴 마스크 키 · 키 입력 감시로 인한 백신 오탐 우려 없음. 구현 = RegisterHotKey + 메시지 루프 + 누를 때마다 CreateProcess, 자동 시작은 HKCU Run 값 (모두 문서화 API).

조합 규칙 (추천):

- 기본 = Ctrl+Alt+E (이 PC 에서 전역 등록 없음). 설정에서 변경 가능
- 허용 = Ctrl · Alt · Shift 중 2개 이상 + 문자 · 숫자 · F1 ~ F24
- 단일 수정 키 조합 (예: Ctrl+E) 금지: 전역 단축키는 켜져 있는 동안 모든 앱에서 그 조합을 빼앗음. Ctrl+E 는 브라우저 주소창 검색, 탐색기 검색 상자, Word 가운데 맞춤 등에 쓰임
- Win 키 조합 금지 (RegisterHotKey 문서상 Windows 예약)
- 등록 실패 (다른 프로그램이 이미 사용, ERROR_HOTKEY_ALREADY_REGISTERED) → 설정 화면에 안내하고 다른 조합 선택

추천 (나) 반영 시 요구 변경안:

| ID | 현행 | 변경안 |
| --- | --- | --- |
| FR-13 | Win+E 연결: 앱 설정에서 켜기 · 끄기. 켜면 Win+E 가 이 앱을 실행하도록 HKCU 레지스트리 설정, 끄면 변경 전 상태로 원복. 관리자 권한 불필요 | 실행 단축키: 앱 설정에서 켜기 · 끄기 · 조합 변경 (기본 Ctrl+Alt+E, 관리자 권한 불필요). 켜면 창 없는 작은 상주 프로세스가 조합을 등록하고 로그온 시 자동 시작 (HKCU Run), 끄면 상주 프로세스 종료 + 자동 시작 등록을 변경 전 상태로 원복. 조합 = Ctrl · Alt · Shift 중 2개 이상 + 키, 다른 프로그램이 쓰는 조합이면 안내 |
| FR-14 | Win+E 를 누를 때마다 (이미 실행 중이어도) 새 창을 별도 프로세스로 실행. 기존 창을 앞으로 가져오지 않음 | "Win+E" → "실행 단축키" (내용 같음) |
| NFR-01 | Win+E 입력 (또는 exe 실행) 부터 창 첫 프레임 표시까지 300ms 이내 | "Win+E 입력" → "실행 단축키 입력" (S2b 실측 108.8 ms) |
| NFR-13 | 관리자 권한 요구 없음, 레지스트리는 HKCU 만 변경, 외부 통신 없음 | 변경 없음 + "상주 프로세스는 실행 단축키를 켠 경우 1개만" 명시 |
| NFR-14 | Win+E 원복 보장: 끄기 시 변경 전 레지스트리 값 (없었던 경우 키 삭제 포함) 으로 정확히 복원 | 실행 단축키 원복 보장: 끄기 시 자동 시작 값 (HKCU Run) 을 변경 전 상태로 정확히 복원 (없었으면 삭제), 상주 프로세스 종료 |
| NFR-18 (신설) | - | 상주 프로세스: 창 없음, 키 입력 감시 (훅) 없음, 개인 작업 집합 10 MB 이하 (실측 1.1 MB) |
| 8절 범위 제외 | - | Win+E 연결 (탐색기 직접 실행 경로로 HKCU 연결 불가, 가로채기는 키보드 훅 상주 필요 → 2026-12-07 사용자 결정으로 제외) |
| 9절 위험 | Win+E 레지스트리 연결 방식은 Windows 업데이트로 동작이 바뀔 수 있음 | 해소 (Win+E 제외). 새 위험: Windows 설정에서 자동 시작을 끄거나 exe 를 옮기면 단축키가 동작 안 함 → 설정 화면 상태 표시 · 경로 다름 안내 |

설계 · 계획 영향:

- U1: C-18 WinEIntegration → 실행 단축키 엔진 (창 없는 상주 실행 모드, RegisterHotKey, 누를 때마다 CreateProcess, 중복 실행 방지, Run 값 백업 · 원복, 등록 실패 · 경로 다름 상태). BR-F-40 ~ 46 은 대상만 Run 값으로 바꾸고 규칙 (최초 원래 상태 백업, 정확한 원복, 다른 프로그램 값 보호, 경로 정규화 · 경로 다름 안내, 복구 명령 `--hotkey-off`) 은 유지. M7 · M13 · M14 · M25 대상 조정
- U6: 설정 화면 (켜기 · 끄기 · 조합 변경 · 상태). US-20 · US-21 과 AC 의 Win+E 문구를 실행 단축키로
- Win+E 용 키보드 훅 스파이크 (TV-08) 불필요. 실제 키 입력 · 관리자 권한 창 앞 · 로그온 자동 시작 확인은 Build and Test

### 3.2 실행 취소 · 휴지통 (FR-03, BR-F-50 · 51)

| ID | 현행 | 변경안 (추천) |
| --- | --- | --- |
| FR-03 | 실행 취소 대상 = 이동 · 이름 바꾸기 · 새 폴더 · 복사 · 휴지통 삭제 (최근 20건) ... 구현 방식 (앱 자체 기록 / Windows 셸 실행 취소 기록 합류) 은 U1 스파이크 결과로 확정 | 구현 방식 = Windows 셸 실행 취소 기록 합류 (앱 자체 기록 없음). Winder 가 하는 파일 조작도 셸 기록에 넣어 기본 보기의 Ctrl+Z 로 함께 되돌림. 기록 범위 · 건수는 셸이 정함 ("최근 20건" 삭제, U3 에서 실측해 문서화) |
| BR-F-50 | 휴지통 옵션 + 셸 실행 취소 기록 합류 옵션 후보 (FOFX_ADDUNDORECORD, TV-06 결과로 확정). PostDeleteItem 이 알려준 휴지통 안 새 항목을 RecycledRecord 에 기록 | 플래그 = FOFX_RECYCLEONDELETE + FOF_ALLOWUNDO + FOFX_ADDUNDORECORD (S5 통과, 문서 권장 플래그 포함). PostDeleteItem 항목 = 휴지통 안 물리 파일 ($R) → 그 파일 시스템 경로를 기록 |
| BR-F-51 | 기록된 휴지통 항목이 아직 휴지통에 있으면 그 항목을 Windows 복원 동작으로 되돌림 ... | 휴지통 폴더 (FOLDERID_RecycleBinFolder) 를 열거해 파일 시스템 경로가 기록된 $R 경로와 같은 항목을 찾아 "undelete" 실행. MoveItem 으로 되돌리기 금지 ($I 정보 파일이 남음). 이후 대체 규칙 (원래 경로 · 삭제 시각) 은 유지 |

U3 · U4 설계 때 확인할 것:

- 실행 취소 범위: 문서상 사용자 세션 단위 (Explorer.exe 가 기록 보관) → 다른 Winder 창 · 탐색기와 기록 공유, 탐색기 재시작 시 기록 소실 예상 (미시험)
- 칼럼뷰 (U4, 기본 보기가 아닌 화면) 에서 셸 실행 취소를 호출하는 공개 방법은 이번에 확인하지 않음 → FR-09 (칼럼뷰 실행 취소) 위험으로 등록, U3 · U4 에서 확인

### 3.3 시작 시간 · 메모리 (NFR-01 · NFR-04)

- 요구 변경 없음 (추천)
- 생성 순서 = 설계 순서 유지 (지연 생성은 빈 창만 약 60 ms 일찍 보이고 항목 표시는 약 14 ms 늦음)
- 측정 정의 유지 + 참고 지표 2개 (창 전체 첫 그리기, 항목 그리기 끝) 를 M21 측정기에 함께 기록 (리뷰 MEAS-1: 부모 첫 WM_PAINT 시점에는 자식 창이 아직 그려지기 전)
- 재부팅 직후 콜드 스타트 1회 측정을 Build and Test 에 추가

### 3.4 테마 기준 (FR-18, BR-F-60 · 62, TV-01)

| ID | 현행 | 변경안 (추천) |
| --- | --- | --- |
| BR-F-60 | Windows 가 다크 모드여도 앱 · 기본 보기 · 제목 표시줄은 라이트로 표시 | 앱 · 기본 보기 · 트리 · 스크롤 막대는 라이트. 제목 표시줄 · 창 테두리는 Windows 의 "제목 표시줄 및 창 테두리에 강조색 표시" 설정을 따름 (켜면 강조색, 끄면 라이트, 탐색기와 같음) |
| BR-F-62 | 창 배경 = Mica (주 창 유형, 라이트), 제목 표시줄 = 라이트 ... | 제목 표시줄 = BR-F-60 과 같음. 투명 효과가 꺼져 있으면 Mica 대신 단색 (Windows 동작) |

### 3.5 폴더 트리 ↔ 기본 보기 연결 (U1 M17, U2 로 이어짐)

신설 BR 후보 (추천):

- 트리 → 보기: 트리 선택 변경 (OnSelectionChanged) 은 클릭 · 키 입력 (OnItemClick · OnKeyboardInput) 뒤 2초 안의 것만 보기 이동으로 연결. 트리가 시작 직후 스스로 루트를 고르는 선택은 무시 (S4 에서 시작 폴더를 덮어쓴 원인). 같은 폴더면 이동 생략
- 보기 → 트리: SetItemState(NSTCIS_SELECTED) 로 동기화 (선택 이벤트가 생기지 않아 되돌이 이동 없음)
- 시험 자동화 (Build and Test): 게시한 마우스 메시지로는 트리 선택이 바뀌지 않음 → 클릭 시험은 UI Automation 또는 실제 입력. 키 시험은 SetKeyboardState + 포커스 창 게시 방식 사용 가능

### 3.6 느린 · 응답 없는 경로 (NFR-03 · NFR-06, U1 M17 · U2)

| 항목 | 변경안 (추천) |
| --- | --- |
| 경로 해석 (주소창 입력, 세션 복원, 명령줄 경로) | UI 스레드에서 SHParseDisplayName · SHCreateItemFromParsingName 호출 금지. 작업 스레드 (BR-F-30 ~ 39) 에서 해석 · 도달성 확인 후 성공한 항목 (PIDL) 만 보기 · 트리에 전달. 300 ms 넘으면 대기 표시 · 취소 (BR-F-35) |
| 기본 보기 이동 · 트리 펼치기 | 호출이 비동기임을 확인 (UI 정지 0 ms). 대기 표시 = 이동 시작 (OnNavigationPending) 부터 완료 · 실패 이벤트까지. 실패까지 약 75 s 걸리므로 취소 = 다른 폴더로 이동 (이동 중 재이동 동작은 M17 에서 확인) |
| 우클릭 메뉴 | NFR-03 에 예외 명시: "셸 컨텍스트 메뉴 생성 · 실행 (타사 확장 코드 포함) 은 50 ms 기준 예외, 생성 전 대기 커서 표시". 응답 없는 UNC 항목에서도 0.46 s 로 응답 없음 상태까지 가지 않음. 작업 스레드에서 메뉴를 만드는 방식은 COM 아파트 · 메뉴 메시지 전달 제약으로 비추천 |

## 4. 리뷰 · 검증 기록

| 회차 | 범위 | 결과 | 조치 |
| --- | --- | --- | --- |
| 1 (S1 · S2 코드, 3개 관점 + 반박 검증) | COM · Win32, 측정, 레지스트리 | 12건: 확정 8, 반박 3, 판정 불가 1 | 확정 8건 수정 (값 형식 보존 원복, 백업 디스크 반영, ready 동기 확인 등), 판정 불가 1건은 셸 알림 추가 |
| 2 (수정 코드 재검증) | 레지스트리 수정 + check 명령, S1 수정, S2 절차 | S1 수정 결함 0, 레지스트리 재실행 관련 확정 4건 (WINE2-1 ~ 4), 절차 관점 3건은 실측과 일치 | WINE2-1 ~ 4 는 5절 (재실행 전 수정) |
| Win+E 대안 조사 (3개 관점) | Win+E 내부 동작, 대안 메커니즘, 타사 사례 | 2.2 의 원인 (Win+E 는 사용자 결정으로 제외) | 6절 근거 자료 |
| 실행 단축키 조사 (3개 관점 + 반박 검증) · 실측 (S2b) | 바로 가기 키 내부 동작 · 문서 · 조합 충돌, 상주 RegisterHotKey | 2.2b, 3.1 | 6절 근거 자료 |

## 5. 남은 항목 · 한계

- Win+E 는 제외되어 스파이크 `wine.rs` 는 다시 쓰지 않음 (재검증 지적 WINE2-1 ~ 4 는 기록만 유지)
- 실행 단축키 (3.1 나): 실제 키 입력 (S2b 는 합성 입력), 관리자 권한 창이 앞일 때, 로그온 자동 시작 (HKCU Run) 은 Build and Test 에서 확인
- 역어셈블 분석은 이 PC 의 파일 (26100.9974 계열) 기준이며 이후 업데이트에서 바뀔 수 있음
- 콜드 스타트는 파일 캐시가 따뜻한 상태 값. 재부팅 직후 측정은 Build and Test 에서
- 탐색기 (다른 프로세스) Ctrl+Z, 실행 취소 기록의 세션 공유, 실제 마우스 클릭 경로는 자동 시험 제외
- TV-05 (칼럼뷰) 는 Phase M

## 6. 근거 자료 (Win+E 조사)

- Microsoft 문서: RegisterHotKey (Win 키 조합은 OS 예약), LowLevelKeyboardProc (시간 제한 · 알림 없는 훅 제거), SetForegroundWindow, Run and RunOnce Registry Keys, Application Registration (App Paths), Pin to taskbar, KB5121794 (26H2 활성화 패키지), SHFILEOPSTRUCT, IFileOperation::SetOperationFlags
- 타사 사례: Directory Opus 포럼 "Win-E shortcut opens Windows 11 File Explorer instead of Directory Opus 13" (2026-06 ~ 11), files-community/Files #19192, Koimsurai/Arke #34 · PR #59 (0.12.0-rc.1), gelenmedya/rustyfiles #44, Geoff Chappell "Global Hotkeys" (DisabledHotkeys)
- 로컬 분석 (읽기 전용): explorer.exe · ExplorerFrame.dll · twinui.appcore.dll · Taskbar.dll · StartTileData.dll 공개 기호 역어셈블, Winbindex 의 과거 explorer.exe (22631.7714, 26100.7462 ~ .9974) 비교, reg query, RtlQueryFeatureConfiguration 조회. 레지스트리 쓰기 · 프로세스 재시작 · 키 입력 없음

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T15:31:10Z | 작성 (S1 ~ S6 결과, 재합의 항목 3.1 ~ 3.6, Win+E 대안 조사 반영) | 계획 Step S7 |
| 2026-12-07T16:01:50Z | Win+E 제외 결정 반영: 2.2b 실행 단축키 실측 (S2b) 추가, 3.1 을 실행 단축키 (상주 RegisterHotKey 추천) 로 교체 | 사용자 결정 2026-12-07T15:37:05Z |
