# 비즈니스 로직 요약 - U6 settings-session (`winder-core`)

- 범위: 계획 Phase A, Step G1 ~ G5, 작성 2026-12-11
- crate 성격 그대로: 순수 로직, 표준 라이브러리만 (새 crate 없음, TOML 은 자체 부분 집합), `#![forbid(unsafe_code)]`

## 1. 모듈 · 공개 API

| 모듈 | 공개 API | 역할 | BR |
| --- | --- | --- | --- |
| `toml_lite` (신규, LC-54) | `Value` (Str · Int · Float · Bool · Array), `Table`, `Doc` (`root` · `tables` · `arrays` · `errors`), `parse`, `Writer` (`comment` · `table` · `array_item` · `value` · `finish`) | 설정 · 세션 파일의 TOML 부분 집합 읽기 · 쓰기 (줄 단위, 오류 줄 목록) | BR-G-01 · 06 |
| `settings` (신규, LC-55) | `Settings` (`start` · `launch` · `keys` · `last`), `StartKind` · `StartSetting`, `KeyOverride` (동작 · 순번 · 키 1개), `LaunchSetting`, `LastLayout`, `LoadReport` (`replaced` · `backup_needed`), `to_toml` · `from_toml` | 설정 모델 · 항목 단위 대체 | BR-G-01 ~ 06 · 10 ~ 25 |
| `settings` 키 표 | `key_rows` · `apply_overrides` · `keymap_with` · `conflicts_with` · `set_override`, `action_name` · `action_from_name` · `action_label` · `context_label` · `chord_text` · `parse_chord` | 키 재정의 적용 · 충돌 판정 | BR-G-20 ~ 25 |
| `session` (신규, LC-56) | `SessionFile` (`from_window_state` · `to_toml` · `from_toml` · `pane`), `SessionPane`, `WindowPlacement`, `session_file_name` · `parse_session_file_name`, `Owner` · `is_orphan` · `classify_orphans`, `SessionClock`, 상수 `SAVE_DELAY` 2 s · `STALE_AFTER` 7일 · `START_TOLERANCE_MS` 2000 | 세션 파일 · 주인 판정 · 지연 저장 판단 | BR-G-30 ~ 37 |
| `state` | `WindowState.settings`, `NoticeKind::RestoreOffer` (+ `action_label` · `close_label`), 명령 · 효과 (2절) | 상태 · 명령 | BR-G-15 · 34 · 40 |
| `state/split.rs` | `restore` (세션 복원: 비율 → 숨긴 pane 미리 넣기 → 레이아웃 → 활성) | 복원 | BR-G-34 |
| `keymap` | `KeyAction::OpenSettings` (Ctrl+, 전역) | 키 표 | BR-G-50 |
| `strings` | U6 문구 약 70개 (설정 창 · 동작 이름 · 맥락 이름 · 배너) | 문구 | - |

## 2. 명령 → 상태 · 효과

| 명령 | 상태 | 효과 |
| --- | --- | --- |
| `OpenSettings` | - | `ShowSettings` |
| `SettingsSaved(Settings)` | `settings` 교체 (`last` 는 지금 값 유지) | `UseKeymap` · `WriteSettings` · `BroadcastSettingsChanged`, 실행 단축키가 바뀌면 `ApplyHotkey` |
| `SettingsReloaded(Settings)` | `settings` 교체 (`last` 유지) | `UseKeymap` |
| `RestoreOffered(files)` | 복원 제안 배너 추가 | - |
| `NoticeAction(id)` (복원 제안) | 배너 제거 | `RestoreSessions(files)` |
| `NoticeDismissed(id)` (복원 제안) | 배너 제거 | `DiscardSessions(files)` |
| `RestoreSession(SessionFile)` | 비율 · pane 2 ~ 4 위치 · 보기 · 레이아웃 · 활성 | 레이아웃 효과 (`ShowPane` · `Relayout` 등) |
| `Notify(text)` | 안내 배너 1줄 | - |

## 3. 계획 대비 바뀐 점

| 계획 | 구현 | 이유 |
| --- | --- | --- |
| `KeyOverride` = (동작, 맥락, 키 목록) | (동작, 순번, 키 1개) | 기본 키 표의 바인딩 1개 = 설정 창 1행으로 1 : 1 대응 (domain-entities 2.1 갱신) |
| 명령 `SessionChanged` · `SessionTimer` · 효과 `WriteSession` · `ArmSessionTimer` | 화면 계층 `session_ui` 가 `SessionClock` 으로 직접 판단 | 세션 내용 = 상태의 투영이라 명령 없이 명령 처리 뒤 비교가 단순 (core 는 판단 함수만) |
| `RestoreAccepted` · `RestoreDismissed` | 공통 배너 명령 `NoticeAction` · `NoticeDismissed` 재사용 | 배너 단추 구조 공유 |

## 4. 시험

| 파일 | 내용 |
| --- | --- |
| `tests/settings.rs` | TOML 읽기 · 쓰기, 설정 왕복 · 항목 대체, 키 재정의 · 충돌, 세션 왕복 · 파일 이름 · 주인 판정, reduce 효과 (17개) |
| `tests/settings_prop.rs` | 속성 P-G1 ~ G4 (설정 왕복, 손상 입력에도 패닉 없음 · 대체 기록, 키 재정의 적용 뒤 충돌 없음, 세션 왕복) |
