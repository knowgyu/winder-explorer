# 인프라 요약 - U6 settings-session (`winder-shell`)

- 범위: 계획 Step G6, 작성 2026-12-11. 새 crate · `windows` feature 없음

## 1. 모듈 `settings` (LC-57 AtomicFile · LC-58 ConfigPaths, `check:worker-module`)

| API | 역할 | BR · AC |
| --- | --- | --- |
| `ConfigPaths` (`user` · `under` · `settings_file` · `session_file`) | 설정 = `%APPDATA%\Winder\settings.toml`, 세션 = `%LOCALAPPDATA%\Winder\sessions\`. `under(dir)` = `--config-dir` (측정 · 시험) | BR-G-01 · 30 |
| `load_settings` → `LoadedSettings` (`report` · `backup` · `backup_failed`) | 없음 = 기본값, 대체가 있으면 원본을 `.bak` (있으면 `.bak-<UTC>`) 로 복사 | BR-G-02 · 04 |
| `write_atomic` · `save_settings` · `save_session` | 같은 폴더 임시 파일 전체 쓰기 → `sync_all` → `MoveFileExW(REPLACE_EXISTING · WRITE_THROUGH)`. 실패 = 임시 파일 삭제, 이전 파일 그대로 | BR-G-05, AC-23-4 |
| `arm_write_fault` (debug) | 다음 원자 저장들이 교체 직전 실패 (TV-09 대용 시험) | NFR-09 |
| `own_start_ms` · `own_session_name` · `owner_of` · `orphan_sessions` | 세션 파일 이름 `<pid>-<시작 ms>.toml`, `OpenProcess(QUERY_LIMITED)` + `GetProcessTimes` 생성 시각 비교 (± 2 s) 로 주인 없는 파일 판정 | BR-G-33 |
| `read_session` · `delete_session` | 세션 이름 형식이 아닌 파일은 지우지 않음 | BR-G-32 · 37 |

- 자체 파일 조작 줄 (`fs::copy` · `MoveFileExW` · `fs::remove_file`) 은 모두 `check:allow-own-file` 표시 (검사 규칙 AC-04-5 예외 경로 `crates/winder-shell/src/settings.rs`)

## 2. 시험 `tests/settings_files.rs` (6개, 실패 주입 스위치가 전역이라 한 잠금으로 순서 실행)

| 시험 | 확인 |
| --- | --- |
| `atomic_write_creates_and_replaces` | 만들기 · 교체, 임시 파일 안 남음 |
| `atomic_write_failure_keeps_previous_file` (debug) | 주입 실패 = 이전 내용 · 파일 1개 (AC-23-4) |
| `missing_settings_file_gives_defaults_without_backup` | 파일 없음 = 기본값, 백업 없음 |
| `settings_round_trip_through_file` | 저장 → 읽기 왕복 |
| `damaged_settings_are_backed_up_once_per_name` | `.bak` → 두 번째는 `.bak-<시각>` |
| `orphan_sessions_skip_own_and_live_owner` | 자기 파일 · 다른 이름 파일 제외, 없는 pid = 주인 없음 |
