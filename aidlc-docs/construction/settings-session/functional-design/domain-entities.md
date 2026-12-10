# 도메인 엔티티 - U6 settings-session

- 대상: C-06 SettingsModel, C-07 SessionModel, C-19 AtomicFile, C-08 Keymap (재정의), C-18 LaunchHotkey (설정 연결)
- 모든 엔티티 = `winder-core` 순수 데이터 (unsafe · OS 호출 없음). 파일 읽기 · 쓰기 · 창 메시지는 shell · ui

## 1. 파일 위치

| 파일 | 위치 | 쓰는 쪽 | 비고 |
| --- | --- | --- | --- |
| 설정 | `%APPDATA%\Winder\settings.toml` | 설정 창 [저장], 정상 종료 (`[last]` 만) | 사람이 편집 가능 (AC-27-1) |
| 설정 백업 | `%APPDATA%\Winder\settings.toml.bak` (있으면 `.bak-<yyyyMMddTHHmmssZ>`) | 손상 · 누락 감지 때 1회 | 원본 그대로 (AC-27-3) |
| 세션 | `%LOCALAPPDATA%\Winder\sessions\<pid>-<시작 ms>.toml` | 그 창 (2초 지연 저장) | 정상 종료 = 삭제 (BR-G-30) |
| 임시 | 대상과 같은 폴더 `<이름>.tmp-<pid>` | 원자 저장 중 | 교체 뒤 없음 (BR-G-05) |

## 2. Settings (C-06)

| 필드 | 형식 | 기본값 | 검증 |
| --- | --- | --- | --- |
| `version` | 정수 | 1 | 1 이 아니면 그대로 읽고 다시 저장 때 1 |
| `start.kind` | `this_pc` · `profile` · `desktop` · `folder` | `this_pc` | 모르는 값 = 기본값 |
| `start.folder` | 문자열 (절대 경로) | 없음 | `kind = folder` 일 때만 사용, 비면 `this_pc` |
| `keys` | `KeyOverride` 목록 | 비어 있음 (= 기본 키 표) | 2.1 |
| `launch_hotkey.enabled` | bool | false | 실제 상태는 레지스트리 · 상주 프로세스가 기준, 이 값은 화면 초기값 기록 |
| `launch_hotkey.combo` | 조합 문자열 (`Ctrl+Alt+E`) | `Ctrl+Alt+E` | `HotkeyCombo::validate` 실패 = 기본값 |
| `last.layout` | `1` · `2` · `2v` · `3` · `4` | `1` | `LayoutKind::from_name` |
| `last.ratios` | `[x, y]` (0 ~ 1) | `[0.5, 0.5]` | `parse_ratios` 규칙 |
| `last.views` | 보기 모드 이름 목록 (pane 번호 순, 최대 4) | `["details"]` | 모르는 이름 = `details` |

### 2.1 KeyOverride

| 필드 | 내용 |
| --- | --- |
| `action` | 동작 이름 (키 표 `KeyAction` 의 고정 이름, 예: `refresh` · `layout_4` · `open_settings`) |
| `slot` | 순번 (0부터): 기본 키 표에서 같은 동작의 몇 번째 바인딩인지 (맥락은 기본 바인딩을 따름) |
| `key` | 조합 1개 (`Ctrl+R`), 빈 문자열 = 이 자리 키 없음 |

- 적용 = 기본 키 표에서 (동작, 순번) 바인딩의 키를 바꿈. 기본 표에 없는 (동작, 순번) = 무시 + 대체 항목 기록
- Code Generation 에서 (동작, 맥락, 키 목록) 대신 (동작, 순번, 키 1개) 로 바꿈: 기본 키 표가 한 동작에 맥락이 다른 바인딩 여러 개를 두는 구조와 1 : 1 로 맞추기 위함 (설정 창 1행 = 바인딩 1개)
- 키 표 결과 = `Keymap::with_overrides(default_keymap(), &keys)`

## 3. LoadReport

| 필드 | 내용 |
| --- | --- |
| `settings` | 읽은 결과 (항상 사용 가능한 값) |
| `replaced` | 기본값으로 바꾼 항목 경로 목록 (`start.kind`, `keys[3]` 등) |
| `unreadable` | 파일 전체를 읽지 못함 (TOML 문법 오류 · 인코딩) = 모든 항목 기본값 |
| `backup_needed` | `replaced` 가 비지 않음 또는 `unreadable` |

## 4. SessionFile (C-07)

| 필드 | 형식 | 비고 |
| --- | --- | --- |
| `version` | 1 | |
| `pid` · `started_ms` | 정수 | 주인 프로세스 판정 (같은 pid 재사용 대비 시작 시각) |
| `saved_utc` | 문자열 | 기록용 |
| `window` | 좌 · 위 · 너비 · 높이 (물리 px), `maximized` | 화면 밖이면 복원 때 기본 위치 (BR-G-35) |
| `layout` · `ratios` · `active` | U5 값 | |
| `panes[]` | `id` · `location` · `view` | 보이는 pane + 숨긴 pane 모두 (숨김 = `parked = true`) |

### 4.1 SessionLocation

| 종류 | 저장 형식 | 복원 |
| --- | --- | --- |
| 내 PC | `this_pc` | 그대로 |
| 파일 시스템 · UNC 경로 | 경로 문자열 | 경로 해석 (작업 스레드), 실패 = 시작 위치 + 배너 |
| 그 밖 셸 위치 (zip 안 · 라이브러리 등) | 표시 이름 경로 (해석 가능한 경우) 또는 생략 | 해석 실패 = 시작 위치 |

## 5. 세션 상태 (창 안, 메모리)

| 필드 | 내용 |
| --- | --- |
| `dirty_since` | 마지막 저장 뒤 첫 변경 시각 (`None` = 저장할 것 없음) |
| `last_saved` | 마지막으로 쓴 내용 (같으면 쓰지 않음) |
| `orphans` | 시작 때 찾은 주인 없는 세션 파일 목록 (복원 제안 대상) |

## 6. 명령 · 효과 (core 추가)

| Command | 내용 |
| --- | --- |
| `OpenSettings` | 설정 창 열기 (Ctrl+, · [설정]) |
| `SettingsSaved(Settings)` | 설정 창 [저장] 결과 → 키 표 · 시작 위치 반영 + 저장 · 전파 효과 |
| `SettingsReloaded(Settings)` | 다른 창이 바꿨다는 알림 뒤 다시 읽은 값 |
| `SessionTick` | 2초 타이머 (지연 저장 판단) |
| `RestoreOffered(n)` · `RestoreAccepted` · `RestoreDismissed` | 복원 배너 |

| Effect | 내용 |
| --- | --- |
| `ShowSettings(SettingsView)` | 설정 창 표시 (지금 값 · 키 표 · 실행 단축키 상태) |
| `WriteSettings(Settings)` | 원자 저장 (작업 스레드) |
| `BroadcastSettingsChanged` | 다른 창 알림 |
| `WriteSession(SessionFile)` · `DeleteSession` | 세션 저장 · 정상 종료 삭제 |
| `RestoreSessions(Vec<PathBuf>)` | 첫 세션 = 이 창 적용, 나머지 = 새 프로세스 `--restore <파일>` |
| `ApplyLaunchHotkey { enabled, combo }` | U1 엔진 절차 (작업 스레드) |
