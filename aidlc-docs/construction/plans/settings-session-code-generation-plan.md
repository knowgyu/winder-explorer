# Code Generation 계획 - U6 settings-session

- 입력: `settings-session/functional-design/` (BR-G-01 ~ 54), `nfr-requirements/`, `nfr-design/` (LC-54 ~ 63), U1 ~ U5 코드
- 승인: 사용자 일괄 위임 2026-12-10T14:48:49Z ("끝까지 추천안대로") = Part 1 승인으로 기록
- 실행: 단일 트랙, Phase 마다 main 로컬 커밋, push 없음. 새 crate 없음

## 1. 현재 코드에서 바뀌는 지점

| 위치 | 지금 | U6 |
| --- | --- | --- |
| `core/startup.rs` | `SettingsLoad` · `OrphanCheck` 단계 이름만 (U6 예약) | 실제 단계 연결 |
| `app/main.rs` | 시작 위치 = 내 PC 고정 | 설정 읽기 → 시작 위치 · `last` 레이아웃, `--restore` |
| `core/keymap.rs` | 기본 키 표만 | `with_overrides`, 동작 · 맥락 이름 표, `conflicts_with` |
| `core/state.rs` | 실행 단축키 켜기 · 끄기 명령 (U1 메뉴) | 설정 창 명령 · 세션 지연 저장 · 복원 명령 |
| `ui/win/app.rs` | 명령 모음 [레이아웃] 까지 | [설정] 단추, 설정 창, 전파 메시지, 세션 타이머 |

## 2. 단계

### Phase A core
- [x] **Step G1:** `toml_lite.rs` (LC-54): 부분 집합 읽기 (줄 오류 목록) · 쓰기, 예시 시험 `tests/toml_lite.rs`
- [x] **Step G2:** `settings.rs` (LC-55): `Settings` · `StartKind` · `KeyOverride` · `LastLayout` · `LoadReport`, `from_toml` (항목 단위 대체) · `to_toml`, 키 재정의 적용 (`keymap::with_overrides` · `action_name` · `context_name` · `conflicts_with`)
- [x] **Step G3:** `session.rs` (LC-56): `SessionFile` · `SessionPane` · `SessionLocation`, 왕복, 파일 이름 `<pid>-<ms>.toml` 해석, 주인 판정 (`Owner` 입력 → 주인 없음), 7일 정리 판정, `SessionClock` (2초 지연 판단)
- [x] **Step G4:** state · 명령 · 효과 (`OpenSettings` · `SettingsSaved` · `SettingsReloaded` · `SessionChanged` · `SessionTimer` · `RestoreOffered` · `RestoreAccepted` · `RestoreDismissed`, `Effect::ShowSettings` · `WriteSettings` · `BroadcastSettingsChanged` · `WriteSession` · `DeleteSession` · `RestoreSessions` · `ArmSessionTimer`), 키 표 Ctrl+, , 문자열 표
- [x] **Step G5:** 시험: 예시 (`tests/settings.rs` · `tests/session.rs`), 속성 (`tests/settings_prop.rs` P-G1 ~ G4)

### Phase B shell
- [x] **Step G6:** `atomic_file.rs` (LC-57): `write_atomic` · `read_text` · `backup_copy`, debug 주입 `SessionFault::FailWrite`; `config_paths.rs` (LC-58): 설정 · 세션 폴더, Known Folder 시작 위치, 주인 프로세스 판정 (`OpenProcess` · `GetProcessTimes`); 시험

### Phase C ui
- [x] **Step G7:** `win/settings_dialog.rs` (LC-59): 설정 창 (시작 위치 · 실행 단축키 · 단축키 목록), 키 입력 상자, 충돌 확인 (`TaskDialogIndirect`), 폴더 선택 (`IFileOpenDialog`)
- [x] **Step G8:** `win/app/session_ui.rs` (LC-61) · `notify.rs` (LC-60): 2초 타이머 · 세션 저장 요청 · 정상 종료 삭제 · `last` 기록, 복원 배너 · `--restore` 실행, 전파 broadcast · 수신, 명령 모음 [설정]
- [x] **Step G9:** ui 시험 (키 입력 상자 조합 변환, 명령 모음 [설정] 배치), `ui-summary.md`

### Phase D app
- [x] **Step G10:** `main.rs` · `launch.rs`: 설정 읽기 · 백업 · 시작 위치 · `last` 레이아웃, `--restore <파일>`, 측정 · 검증 모드 세션 끔
- [x] **Step G11:** 측정 `session` 시나리오 (LC-62), `measure-folder.ps1` 판정 (NFR-09 ≤ 2.1 s)
- [x] **Step G12:** 검증 TV-09 (LC-63), `app-summary.md`

### Phase E 마무리
- [x] **Step G13:** 빌드 · `check.ps1` · 속성 시험 1024
- [x] **Step G14:** README (설정 · 세션 절), core · shell 요약
- [x] **Step G15:** `verification-report.md` (NFR · AC 판정, 알려진 항목, 사용자 확인 목록)
- [x] **Step G16:** 측정 (`session` · 회귀 `startup` · `idle`) · `--verify safe`

## 3. AC 추적

| AC | Step |
| --- | --- |
| AC-20-1 · 4 | G7 · G8 (설정 창 실행 단축키 절, U1 절차), 수동 = Build and Test |
| AC-20-2 · 3 | U1 시험 회귀 (G13) |
| AC-22-1 · 2 · 4 | G2 · G6 · G10 |
| AC-22-3 | G2 (`last`) · G8 (닫을 때 기록) · G10 |
| AC-23-1 · 2 | G3 · G8 · G10, 실제 강제 종료 = Build and Test |
| AC-23-3 | G8 · G11 |
| AC-23-4 | G6 · G12 |
| AC-23-5 | G5 (P-G2) |
| AC-26-1 · 2 | 회귀 (키 표 시험) |
| AC-26-3 | G2 · G5 (P-G4) · G7 |
| AC-27-1 · 2 · 3 | G1 · G2 · G5 · G6 |
| AC-27-4 · 5 | G4 문자열 표 · `ui_strings` 시험 |
| AC-31-3 | G8 (복원 제안) |

## 4. 결정 (기본값)

| # | 항목 | 기본값 |
| --- | --- | --- |
| 1 | 실행 | 단일 트랙, Phase 커밋 |
| 2 | 설정 창 구현 | 대화 상자 템플릿 없이 `CreateWindowExW` 자식 컨트롤 (기존 화면 코드 방식, 리소스 파일 없음) |
| 3 | 측정 · 검증 경로 | TV-09 · `session` 은 `%TEMP%\winder-measure\config` 를 설정 · 세션 폴더로 씀 (사용자 설정 안 건드림, 숨은 인수 `--config-dir`) |
