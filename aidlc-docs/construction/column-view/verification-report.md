# 검증 보고서 - U4 column-view (Phase E, Step C23 · C24 · C25)

- 목적: U4 NFR (NFR-01 ~ 06 · 08 · 10 ~ 13 · 15 · 16 · 17) 과 AC (US-13 ~ 16 · 28 · 29, 회귀 AC-33-2 · 33-4) 를 판정하고, 남은 항목을 사용자 확인 목록과 Build and Test 로 넘김
- 단계: C23 = 이 골격 (2026-12-10), C24 = 자동 검증 (3절), C25 = 측정 · 검증 메뉴 · `--ignored` 실행 완료 (4.1절, 2026-12-10T10:14Z ~ 10:50Z), GUI 통합 실행 · TV-07 · 사용자 확인은 남음
- 환경: Windows 11 Home 10.0.26300 (x64), 로컬 SSD, U1 ~ U3 와 같은 PC. 코드 = main `6952565` (C20 정리까지)
- 판정 표기: 통과, 확인 필요 (자동 기준 통과, 눈 · 실제 입력 남음 → 5절), 실패 (기준 미달 → 2절), C25 대기 (측정 · GUI 실행 전), Build and Test (실행하지 않고 넘김)

## 1. 요약

### 1.1 NFR 판정

| NFR | 측정 · 근거 | 값 | 기준 | 판정 |
| --- | --- | --- | --- | --- |
| NFR-01 첫 프레임 (회귀) | `measure-startup` release 10회 (C25 #2) | 중앙값 117.5 ms | 중앙값 ≤ 300 ms, U3 130.3 ms 대비 증가량 기록 | 통과 (U3 130.3 대비 🔻12.8 ms) |
| NFR-02 1만 항목 (기본 보기 회귀) | `measure-folder navigate` (C25 #3) | 96.6 ms · 67.1 ms, UI 최대 38.3 ms | 첫 화면 ≤ 200 ms · 열거 ≤ 1 s | 통과 |
| NFR-02 1만 항목 (칼럼뷰) | `column-large` (C25 #4) | 12.9 ms · 55.6 ms, UI 최대 53.8 ms | `col_first_painted_ms` ≤ 200 · `col_enum_done_ms` ≤ 1000, 스크롤 중 UI ≤ 50 ms | 통과 (시간), UI 1회 초과 (D-U4-04) |
| NFR-02 · 05 깊은 경로 | `column-deep` | 28.5 ms, UI 최대 17.4 ms | `deep_target_painted_ms` ≤ 200, UI ≤ 50 ms | 통과 |
| NFR-05 다음 열 | `column` (선택 21회 중앙값의 10회 중앙값) | 5.7 ms (UI 최대 42.8 ms) | `next_col_painted_ms` ≤ 200 | 통과 |
| NFR-03 첫 그리기 | `column` 첫 · 두 번째 전환 | 첫 전환 67.8 ms · 두 번째 전환 5.8 ms (수정 뒤 5회, 장치 준비 50.9 ms, 경로 worker) | `switch_painted_ms` ≤ 300 · `switch2_painted_ms` ≤ 200, UI ≤ 50 ms | 통과 (D-U4-02 수정) |
| NFR-03 UI 단일 작업 | 칼럼뷰 시나리오 6개 `ui_max_ms` · `probe_max_ms` | 수정 뒤: column 42.4 · large 47.9 (5회) · watch 10회 중 1회 56.3 (나머지 ≤ 43.3) ms, clipboard 19.5 ms, 최장 무응답 모두 0.0 | 최대 ≤ 50 ms | 1회 초과 남음 (K-U4-09) |
| NFR-03 미리보기 | `column-preview` (100 MB txt · pdf · png, 취소 1회, 기본 보기 선택) | UI 최대 20.9 ms, 무응답 0.0 | UI ≤ 50 ms, 표시 · 해제 시간 기록 | 통과 |
| NFR-03 자동 갱신 | `column-watch` (초당 20개 · 30초) | 수정 뒤 10회: 다시 열거 32 ~ 36회 계속, 마지막 변경 반영 중앙값 990 ms (9회), 1회 마지막 변경 누락 | `watch_settled_ms` ≤ 2000, `watch_missed` 0, UI ≤ 50 ms | 대부분 해소 (수정 전 10/10 누락 → 1/10), 남은 1회 K-U4-09 |
| NFR-04 (1) 1천 항목 유휴 (회귀) | `measure-folder idle` 60 s | 9.0 MB | ≤ 100 MB | 통과 |
| NFR-04 (2) 칼럼뷰 실사용 유휴 | `column-idle` 60 s | 59.4 MB (대리 프로세스 약 1.8 MB) | Winder ≤ 100 MB (대리 프로세스 기록만) | 통과 |
| NFR-06 느린 경로 격리 | TV-07 (8) 검증 메뉴 (요청 실행, TEST-NET 주소) | - | 다른 열 · 동작 UI ≤ 50 ms, 중지 = `Stopped` | Build and Test (사용자 승인 필요, 이관 2026-12-10) |
| NFR-07 · 08 미리보기 프로세스 격리 | 소스 검사 (`CLSCTX_LOCAL_SERVER` 만) + 수동 (대리 프로세스 강제 종료) | 소스 검사: C24 통과 | 프로세스 안 생성 0건, 강제 종료 뒤 Winder 유지 | 확인 필요 (U4-M07) |
| NFR-08 미리보기 시간 상한 | TV-03 (6) `Hang` 3회 (`--verify safe`) + core `preview_watch` 단위 시험 | 수정 뒤 `Hang` 3회 = 5063.0 · 5062.5 · 5056.2 ms → Failed, 다음 선택 Shown | 5 s ± 0.5 s 시간 초과, 다음 선택 정상, UI ≤ 50 ms | 통과 (D-U4-03 수정) |
| NFR-08 오류 · 패닉 | TV-03 (6) `Panic` · `ComError`, TV-03 (5) `SurfaceMenu` (칼럼뷰) | Panic · ComError 통과 (프로세스 유지 · 다음 선택 Shown), SurfaceMenu = 제품 동작 통과 · 검증기 판정 실패 (U3 V-1) | 프로세스 유지, 해당 미리보기만 실패, Error · Warn 1건 | 통과 |
| NFR-10 오류 로그 | C25 실행 로그 (`winder.log`) | - | 미리보기 실패 · 시간 초과 Warn, 장치 준비 Info | Build and Test |
| NFR-11 데이터 안전 (회귀) | `check.ps1` 파일 API 금지 검사 | C24 통과 (0건) | 0건 | 통과 |
| NFR-12 · 13 | tech-stack 2절 API 표, `check.ps1` 소스 검사 (U1 ~ U4 규칙) | C24 통과 | 위반 0건 | 통과 |
| NFR-15 DPI | 수동 (U1 M-12 재실행) | - | 흐림 · 잘림 없음, 열 너비 DIP 유지 | 확인 필요 (U4-M14) |
| NFR-16 portable 단일 exe | `dumpbin /dependents target\release\winder.exe` | - | U3 + 시스템 DLL (`d3d11.dll` · `dxgi.dll`) 만 | Build and Test |
| NFR-17 시험 | `cargo test --workspace`, PBT 1024 사례 (3절) | C24 통과 | 실패 0 | 통과 |

### 1.2 AC 판정 (U4 대상, 계획 9절)

| AC | 근거 | 판정 |
| --- | --- | --- |
| AC-13-1 폴더 클릭 → 오른쪽 열 | core `tests/column.rs`, GUI (C25) | 통과 (GUI 2026-12-10) |
| AC-13-2 다른 갈래 선택 → 열 교체 (PBT) | `column_prop` P-01 · P-02 · P-04, 1024 사례 (C24) | 통과 |
| AC-13-3 가로 자동 스크롤 | `column_layout_prop` P-09, GUI (C25) | 확인 필요 (U4-M02) |
| AC-13-4 열 너비 드래그 | P-09 · `column_layout` 시험, GUI (C25) | 확인 필요 (U4-M03) |
| AC-13-5 외형 (구분선 · 화살표 · 팔레트 · 시스템 글꼴 · 셸 아이콘) | 눈 확인, 항목별 아이콘 (C20) 포함 | 확인 필요 (U4-M01) |
| AC-13-6 다음 열 200 ms (NFR-05) | `column` 측정 5.7 ms | 통과 |
| AC-14-1 ↑ ↓ 이동 · 오른쪽 열 교체 | core 시험, GUI | 확인 필요 (U4-M04) |
| AC-14-2 → · ← | core 시험, GUI | 확인 필요 (U4-M04) |
| AC-14-3 입력 검색 | core 시험 · `column_prop` P-07 (1024 사례, C24), GUI | 확인 필요 (U4-M05, 한글 IME 포함) |
| AC-14-4 Enter = 파일 열기 | core 시험, GUI | 확인 필요 (U4-M04) |
| AC-15-1 이미지 · PDF · 텍스트 큰 미리보기 + 정보 | `--ignored` 처리기 표시 시험, GUI | 이미지 · 텍스트 통과 (GUI), PDF 미확인 |
| AC-15-2 처리기 없음 = 썸네일 · 아이콘 + 정보 | core `preview` 시험, GUI | Build and Test |
| AC-15-3 큰 파일 로딩 중 UI 50 ms · 취소 | `column-preview` UI 최대 20.9 ms | 통과 |
| AC-15-4 처리기 오류 = 실패 안내 · 앱 유지 | TV-03 (6) Panic · ComError 통과 | 통과 |
| AC-16-1 Ctrl+C · X · V · Delete · F2 · Ctrl+Z | GUI | 확인 필요 (U4-M09) |
| AC-16-2 우클릭 = Windows 메뉴 | GUI, TV-03 (5) | 확인 필요 (U4-M10) |
| AC-16-3 끌기 (다른 열 · 다른 앱, 다른 pane = U5) | GUI + 사용자 (다른 앱) | 확인 필요 (U4-M11) |
| AC-16-4 다른 앱 변경 자동 갱신 | `column-watch` 수정 뒤 10회 중 9회 마지막 변경까지 반영 | 대부분 통과, 1회 누락 (K-U4-09) |
| AC-28-1 자세히 보기 + 미리보기 창 | GUI | 통과 (GUI) |
| AC-28-2 미리보기 창 큰 파일 UI 50 ms | `column-preview` 기본 보기 단계 포함 UI 최대 20.9 ms | 통과 |
| AC-29-1 세부 정보 창 속성 | GUI | 확인 필요 (U4-M13) |
| AC-33-2 (회귀) 폴더 측정 | `navigate` · `idle` 통과 | 통과 |
| AC-33-4 (회귀) 셸 API 위치 · 모듈 규칙 | `check.ps1` 소스 검사 + `-SelfTest` (C24) | 통과 |

## 2. 알려진 항목 · Build and Test 로 넘기는 항목

| ID | 항목 | 영향 | 처리 |
| --- | --- | --- | --- |
| K-U4-01 | 숨긴 항목 흐림 (BR-C-22) 미구현: `Item` 에 숨김 속성 없음 | 칼럼뷰에서 숨긴 항목이 보통 항목과 같은 색 (숨긴 항목 표시를 켰을 때만 보임) | core `Item` + shell 열거 변경 필요, 이후 unit 또는 Build and Test 결함 목록 |
| K-U4-02 | 장치 손실 뒤 다시 준비 core 명령 없음 | 동작은 충족 (화면 계층 스레드 1개로 같은 준비 함수), `WindowState.graphics` 가 `Ready` 그대로 | 기록만 |
| K-U4-03 | 플립 모델 스왑 체인 위 자식 창 (이름 편집 상자 · 미리보기 자리 창) 표시 | 해소 (2026-12-10 GUI): 편집 상자 · 텍스트 미리보기 처리기 창 모두 칼럼뷰 위에 보임 | 해소 |
| K-U4-04 | `PreviewFault::Hang` 이 취소 가능 대기라 "3회 → 끔" 이 주입으로 재현되지 않음 | NFR-08 끔 경로는 core `preview_watch` 단위 시험만 | 기록만 (취소 불가 대기 변형은 만들지 않음) |
| K-U4-05 | 열 폴더 감시 알림 매칭 = PIDL 바이트 같음 | 라이브러리 경유 등 다른 모양 PIDL 알림을 놓칠 수 있음 | C25 확인 (U4-M12) |
| K-U4-06 | 세부 정보 창이 켜진 동안 core `details_goal` 이 명령마다 선택 목록 복제 | 1만 개 선택 = 명령당 수 ms 예상 | C25 측정 (U4-M13), 넘으면 결함 |
| K-U4-07 | U3 K-19: 기본 보기 Ctrl+V 붙여넣기 경로 재측정 | 해소: `paste` longcopy UI 2.4 · 14.8 · 12.1 ms, closewait 숨김 종료 533 ms (2026-12-10) | 해소 (D-1 효과 확인) |
| K-U4-08 | NFR-16 `dumpbin` 확인 | - | Build and Test |
| K-U4-09 | `column-watch` 10회 중 1회 마지막 변경 누락 · 1회 UI 56.3 ms (D-U4-01 · 04 수정 뒤 남음) | NFR-03 · AC-16-4 일부 | Build and Test 재측정 |

## 3. C24 자동 검증 결과 (2026-12-10, 잠긴 PC 와 무관)

| 항목 | 명령 | 결과 | 판정 |
| --- | --- | --- | --- |
| release 빌드 | `cargo build --workspace --release` | 경고 · 오류 없음 | 통과 |
| 작업 공간 시험 · 정적 검사 | `pwsh -File tools/check.ps1` (fmt · clippy `-D warnings` · `cargo test --workspace` · 소스 검사) | 669 통과 · 0 실패 · 4 무시 (`#[ignore]` = 처리기 표시 · 시스템 클립보드 · 휴지통 왕복, C25 #9). C20 전 679 → 669 (시험 패널 전용 시험 삭제 -12, 칼럼뷰 아이콘 시험 +2) | 통과 |
| 속성 시험 강화 | `$env:PROPTEST_CASES = 1024; cargo test -p winder-core --test column_prop --test sort_prop` | column_prop 7 · sort_prop 3 통과, 실패 seed 없음 (P-01 ~ P-08) | 통과 |
| core 전체 1024 사례 | `$env:PROPTEST_CASES = 1024; cargo test -p winder-core` | 397 통과 · 0 실패 (address · filter · task · watch 등 다른 속성 시험 포함) | 통과 |
| 검사 규칙 자체 시험 | `pwsh -File tools/check.ps1 -SelfTest` | 49건 중 실패 0 (미리보기 · 그래픽 모듈 규칙 포함) | 통과 |
| 측정 시험 파일 | `pwsh -File tools/measure-folder.ps1 -CheckFixtures` | 작은 시험 파일 생성 · 검사 · 삭제 정상: PNG 1024 x 768, PDF 객체 11개, 변경 생성기 초당 20개, 삭제 확인 True (exe 실행 없음) | 통과 |

- 실행 시각: 2026-12-10T00:18:27Z ~ 00:18:54Z (`check.ps1` · release 빌드는 그 직전)
- GUI · 측정 · 검증 메뉴 · `--ignored` 시험은 실행하지 않음 (C25)

## 4. C25 실행 묶음 (사용자 복귀 뒤, 아직 실행하지 않음)

- 실행 조건: PC 잠금 해제 · 사용자가 자리에 있음 (또는 잠금 해제 뒤 AI 실행 허락). 다른 무거운 프로그램 종료
- 부작용: 창 · 미리보기 대리 프로세스 (`prevhost.exe`) 가 뜸, `%TEMP%\winder-measure\` 에 약 2.9 GB (U2 2.5 GB + U4 400 MB) 시험 파일 생성 후 삭제, `measure-ops` 는 시스템 클립보드 · 셸 실행 취소 기록 사용 (U3 와 같음, 시험 폴더만)
- 정리: `Stop-Process -Name winder, prevhost -ErrorAction SilentlyContinue`, `Remove-Item -Recurse -Force $env:TEMP\winder-measure`

| # | 명령 (workspace 루트, PowerShell 7) | 대상 | 예상 시간 |
| --- | --- | --- | --- |
| 1 | `cargo build --workspace --release; cargo build --workspace` | 빌드 | 2분 |
| 2 | `pwsh -NoProfile -File tools/measure-startup.ps1` | NFR-01 회귀 | 1분 |
| 3 | `pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario navigate,idle"` | NFR-02 · 04 (1) 회귀, AC-33-2 | 4분 |
| 4 | `pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario column,column-large,column-deep,column-preview,column-watch,column-idle"` | NFR-02 · 03 · 04 (2) · 05, AC-13-6 · 15-3 · 16-4 · 28-2 | 25분 |
| 5 | `pwsh -NoProfile -File tools/measure-ops.ps1 -Runs 1` | U3 회귀 (클립보드 포함, 잠금 해제 필수) | 10분 |
| 6 | `pwsh -NoProfile -Command "& ./tools/measure-ops.ps1 -Scenario longcopy,closewait -Via paste -Runs 1 -SkipExplorerCompare"` | U3 K-19 Ctrl+V 붙여넣기 경로 재측정 (K-U4-07) | 5분 |
| 7 | `target\debug\winder.exe --verify safe` | TV-05 칼럼뷰 열, TV-03 (5) 칼럼뷰 메뉴 · (6) 미리보기 오류 주입 (약 30 s), 결과 = `%LOCALAPPDATA%\Winder\verify\verification-log.md` | 3분 |
| 8 | debug 창 [검증] 메뉴 → TV-07 (요청 실행, 응답 없는 TEST-NET 주소 192.0.2.230 ~ 249, 사용자 승인 뒤) | NFR-06 | 2분 |
| 9 | `cargo test --workspace -- --ignored` | 처리기 실제 표시 · 시스템 클립보드 왕복 · 휴지통 왕복 시험 | 2분 |
| 10 | GUI 통합 실행 1회 (AI 조작 · 화면 확인, 시험 폴더만): 5절 U4-M01 ~ M13 중 AI 가 할 수 있는 항목 | AC 수동 항목 | 15분 |

- 5절 사용자 확인 목록 중 "사용자" 표시 행은 사용자가 직접 (실제 키 입력 · 눈 · 다른 앱)
- 결과로 1절 표의 "C25 대기" 칸을 채우고, 기준 미달 · 결함은 결함 목록 (수정 여부 사용자 결정)

## 4.1 C25 실행 결과 (2026-12-10T10:14Z ~ 10:50Z)

| # | 항목 | 결과 |
| --- | --- | --- |
| 1 | 빌드 | 통과 |
| 2 | `measure-startup` | 중앙값 117.5 ms, 시작 직후 5.6 MB, 통과 |
| 3 | `measure-folder navigate,idle` | 통과 (96.6 · 67.1 ms, UI 38.3 ms, 유휴 9.0 MB). 첫 실행은 `pwsh -File` 로 쉼표 목록이 문자열 1개로 넘어가 거부됨 → `-Command` 로 다시 실행, 문서 명령 수정 |
| 4 | 칼럼뷰 6개 시나리오 | 1.1 표. 실패 = D-U4-01 · 02 · 04 |
| 5 | `measure-ops -Runs 1` | clipboard UI 54.1 ms (U3 25.0, D-U4-04) 외 통과 |
| 6 | `measure-ops` paste 재측정 (K-19) | 통과 (K-U4-07 해소) |
| 7 | `--verify safe` (debug, PID 28932) | TV-03 Fail (Hang 6.0 s = D-U4-03, SurfaceMenu 검증기 V-1), TV-01 · 04 · 05 확인 필요 (자동 항목 통과: TV-05 1천 · 1만 열 스크롤 50 ms 초과 0건) |
| 8 | TV-07 (8) | Build and Test 로 이관 (사용자 결정 2026-12-10T12:24:16Z, 실행 전 승인 필요) |
| 9 | `cargo test -- --ignored` | 4 통과 · 0 실패 |
| 10 | GUI 통합 실행 | 2026-12-10T12:21Z, release, `%TEMP%\winder-c25-gui`: 아이콘 · 다음 열 · 텍스트 / PNG 미리보기 · F2 편집 상자 · 자세히 + 미리보기 창 · 세부 정보 창 확인 (5절 U4-M01 · 06 · 08 · 13 부분 통과, K-U4-03 해소) |

### 결함 (수정 여부 사용자 결정)

| ID | 결함 | 근거 | 영향 |
| --- | --- | --- | --- |
| D-U4-01 | 칼럼뷰 열 폴더 자동 갱신이 다시 열거 2회 반영 뒤 멈춤 | `column-watch` 10/10회: `rescan_count` 2, 마지막 반영이 생성 시작 약 2 s 뒤, 이후 5 s 무반영으로 끝 (생성 약 155개 중 나머지 미반영) | AC-16-4 실패, 🔴 |
| D-U4-02 | 칼럼뷰 두 번째 전환의 측정 지점 `ColumnPainted` 없음 | `switch2_painted_ms` 빈 칸 10/10회. 칼럼뷰 창의 열별 1회 집합 (`painted`) 이 열 모델 재생성 때 비워지지 않는 것으로 추정 | NFR-03 두 번째 전환 판정 불가 (측정 지점 결함, 화면 동작 영향 없음), 🟡 |
| D-U4-03 | 미리보기 응답 없음 시간 초과가 6.0 s (기준 5 s ± 0.5 s) | TV-03 (6) 3회 모두 약 6,000 ms | NFR-08 시간 기준 1 s 초과, 🟡 |
| D-U4-04 | UI 단일 작업 50 ms 소폭 초과 | `column-large` 53.8, `column-watch` 59.8, ops `clipboard` 54.1 ms (각 10회 · 1회 중 최대 1건, 최장 무응답 0.0) | NFR-03 경계 초과, 🟡 |
| D-U4-05 | 검증 기록 TV-05 제목이 "칼럼뷰 시험 패널" 그대로 | `verification-log.md` | 문구만, 🟢 |
### 결함 수정 (2026-12-10, 사용자 "모두 수정" 2026-12-10T11:35:20Z)

| ID | 원인 | 수정 | 확인 |
| --- | --- | --- | --- |
| D-U4-01 | 파일 시스템 PIDL 에 폴더 크기 · 수정 시각이 들어 있어, 폴더 안 파일이 바뀌면 그 폴더 항목의 `ItemId` 바이트가 달라짐. 부모 열 다시 열거에서 선택 폴더가 "사라진 항목" 으로 처리돼 오른쪽 열이 닫히고 감시도 풀림 | core `columns.rs`: 감시 다시 열거에서 선택 · 기준 · 포커스 · 다음 열 폴더로 쓰는 항목만, 같은 이름 · 같은 종류 새 항목이 1개면 같은 항목으로 보고 `rename_prefix` 로 모델 · pane 위치를 따라감 (`renumbered_items` · `follow_renumbered`). 최근 변경 32개를 기억해 알림 뒤 식별자가 바뀐 `ColumnChanged` 도 새 식별자로 따라감 (`current_folder`) | 시험 2개 추가. `column-watch` 10회: 다시 열거 32 ~ 36회 계속, 9회 마지막 변경까지 반영 (중앙값 990 ms). 처음 수정은 열 전체를 짝지어 1만 항목에서 UI 16 s 멈춤 → 참조 항목만으로 줄여 해소 |
| D-U4-02 | 칼럼뷰를 떠났다 다시 들어가면 열 모델이 새로 생겨 `ColumnId` 가 0 부터 다시 쓰이는데, 열별 1회 측정 집합 (`painted` · `ended`) 이 남아 있어 측정 지점이 빠짐 | ui `column.rs`: 숨길 때 두 집합을 비움 | `column` 5회: 두 번째 전환 5.8 ms 통과 |
| D-U4-03 | 5 s 에 취소만 보내고 실패 표시는 버림 (+1 s) 때 해서 6 s. 또 첫 감시 틱이 시작 시각 기록보다 일찍 울리면 6 s 틱으로 밀림 | core `side.rs`: 취소 때 시간 초과 실패를 바로 표시, 취소된 호출이 돌아오면 스레드를 버리지 않음. ui `app.rs`: 첫 틱 5 s + 50 ms, 실패 표시 중에도 버림 판정 틱 유지 | 시험 1개 추가 · 1개 수정. `--verify safe` Hang 3회 5063.0 · 5062.5 · 5056.2 ms 통과 |
| D-U4-04 | 단일 회 튐 (원인 작업 특정 못 함, 수정 뒤 재측정으로 판단) | 없음 (D-U4-01 의 열 닫힘 · 다시 열기 반복이 사라져 `column-watch` · `column-large` 감소) | `column-large` 47.9, `column` 42.4, clipboard 19.5 ms 통과. `column-watch` 10회 중 1회 56.3 ms 남음 |
| D-U4-05 | 문구 | core `verify.rs` TV-05 제목 = "칼럼뷰 대용량 열 · 팔레트 교체 · 한글 입력", 다크 모드 확인 문구에서 "시험 패널" 제거 | - |

- 검사: `tools/check.ps1` 통과 (시험 672 통과 · 0 실패 · 4 무시, 🔺3), PBT 1024 사례 column_prop · sort_prop 통과
- Build and Test 로 이관 (사용자 결정 2026-12-10T12:24:16Z): TV-07, 5절 나머지 GUI 확인 (AI) · 사용자 확인, K-U4-09. 남은 항목 K-U4-09: `column-watch` 10회 중 1회 마지막 변경 1건 누락 (마지막 반영 0.14 s 뒤 생성, 알림이 오지 않았거나 식별자 비교 불일치로 추정) · 1회 UI 56.3 ms. 수정 여부는 Build and Test 에서 재측정 뒤 판단

## 5. 사용자 확인 목록 (눈 · 실제 키보드 · 마우스 입력)

| ID | 확인 | 대상 | 누가 | 결과 |
| --- | --- | --- | --- | --- |
| U4-M01 | 칼럼뷰 외형: 열 구분선 · 폴더 화살표 · 테마 팔레트 · 시스템 글꼴 · 셸 아이콘 (exe · lnk 개별 아이콘 포함, C20) | AC-13-5 | AI · 사용자 | 부분 통과 (AI 2026-12-10): 폴더 화살표 · 셸 아이콘 · lnk 개별 아이콘 (계산기) 확인, exe 는 축소 화면이라 구분 약함 |
| U4-M02 | 열 합계가 pane 보다 넓을 때 새 열이 보이게 가로 자동 스크롤, Shift+휠 · 가로 스크롤 막대 | AC-13-3 | AI | - |
| U4-M03 | 경계 끌기 · Shift+끌기 (모든 열) · 경계 두 번 클릭 맞춤 | AC-13-4 | AI | - |
| U4-M04 | ↑ ↓ · → · ← · Home · End · Page · Enter (파일 열기 · 폴더 들어가기), 두 번 클릭 | AC-14-1 · 14-2 · 14-4 | AI | - |
| U4-M05 | 입력 검색 (영문 · 숫자), 한글 IME 조합 입력 검색 · 이름 편집 (U1 M-10 재실행) | AC-14-3 | 사용자 | - |
| U4-M06 | F2 이름 편집 상자가 칼럼뷰 위에 보이고 Enter · Esc · 금지 문자 풍선 동작 (K-U4-03) | AC-16-1 | AI | 부분 통과 (AI): F2 편집 상자가 칼럼뷰 위에 보이고 이름 (확장자 제외) 선택, Esc 취소. Enter · 금지 문자 풍선 미확인 |
| U4-M07 | 미리보기 중 작업 관리자에서 `prevhost.exe` 강제 종료 → Winder 유지, 그 미리보기 실패 표시, 다음 선택에서 다시 표시 | NFR-07 · 08 | 사용자 | - |
| U4-M08 | 미리보기 종류별 표시: 이미지 · PDF · 텍스트 · 처리기 없음 (썸네일 · 큰 아이콘 + 정보), 미리보기 열 처리기 창이 스왑 체인 위에 보임 (K-U4-03) | AC-15-1 · 15-2 | AI | 부분 통과 (AI): 텍스트 · PNG 미리보기 + 정보 (이름 · 크기 · 유형 · 날짜), PDF · 처리기 없음 미확인 |
| U4-M09 | 칼럼뷰에서 Ctrl+C · X · V · Delete · Shift+Delete · F2 · Ctrl+Shift+N · Ctrl+Z · Ctrl+Y | AC-16-1 | AI | - |
| U4-M10 | 행 우클릭 (열 선택 전체) · 빈 공간 우클릭 (열 폴더) · 메뉴 키 · Shift+F10 | AC-16-2 | AI | - |
| U4-M11 | 열 사이 끌어 놓기 · 폴더 행 위 1초 머물기 · 다른 앱 (메일 · 편집기 · 탐색기) 으로 끌기 | AC-16-3 | 사용자 (다른 앱) · AI (열 사이) | - |
| U4-M12 | 다른 앱 (탐색기 · 명령 프롬프트) 에서 열 폴더에 파일 추가 · 삭제 · 이름 변경 → 열 자동 반영, 라이브러리 경유 폴더 (K-U4-05) | AC-16-4 | AI | - |
| U4-M13 | 미리보기 창 (Alt+P) · 세부 정보 창 (Alt+Shift+P): 자세히 보기에서 미리보기, 사진 해상도 등 속성, 경계 끌기 폭, 1만 개 Ctrl+A 시 응답 (K-U4-06) | AC-28-1 · 29-1 | AI | 부분 통과 (AI): 자세히 보기 + Alt+P 미리보기 (그림 + 정보), Alt+Shift+P 세부 정보 (사진 크기 640 x 400 · 크기 · 날짜). 경계 끌기 · Ctrl+A 1만 미확인. 같은 파일 크기 표시가 미리보기 3.33KB · 세부 정보 3.32KB 로 반올림 차이 (사소) |
| U4-M14 | 배율이 다른 모니터로 창 이동 (U1 M-12 재실행): 열 행 · 아이콘 · 화살표 · 미리보기 열 · 오른쪽 패널 흐림 · 잘림 없음, 열 너비 DIP 유지 | NFR-15 | 사용자 | - |
| U4-M15 | 고대비 테마: 칼럼뷰 · 오른쪽 패널 시스템 색 | NFR-15 · 사용성 | 사용자 | - |
| U4-M16 | 검색 결과 = 자세히로 보이고 검색 밖 위치 도착 시 칼럼뷰 복귀, 뒤로 · 앞으로 · breadcrumb 이동 | BR-C-52 | AI | - |
| U4-M17 | 칼럼뷰 ↔ 자세히 전환 반복 · 창 닫기 중 막힘 없음 (미리보기 로딩 · 버린 스레드가 있을 때 포함) | NFR-03 · 08 | AI | - |

## 6. 사용자 확인 결과

- C25 뒤 기록

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-10 | 골격 작성 (C23), C24 자동 검증 결과 기록 | 계획 Step C23 · C24 |
| 2026-12-10 | C25 측정 · 검증 결과, 결함 D-U4-01 ~ 05 | 계획 Step C25, 사용자 "지금 실행" 2026-12-10T10:14:18Z |
| 2026-12-10 | 결함 D-U4-01 ~ 05 수정 · 재측정, 남은 항목 K-U4-09 | 사용자 "모두 수정" 2026-12-10T11:35:20Z |
| 2026-12-10 | C25 GUI 확인 (U4-M01 · 06 · 08 · 13 부분), K-U4-03 해소 | 사용자 "화면 확인 진행" 2026-12-10T12:21:12Z |
