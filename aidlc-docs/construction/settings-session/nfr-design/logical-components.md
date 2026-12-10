# 논리 컴포넌트 - U6 settings-session

| ID | 컴포넌트 | crate · 모듈 | 책임 |
| --- | --- | --- | --- |
| LC-54 | TomlLite | core `toml_lite` | TOML 부분 집합 읽기 · 쓰기 |
| LC-55 | SettingsModel (C-06) | core `settings` | `Settings` 기본값 · 검증 · `to_toml` · `from_toml` (`LoadReport`), 키 재정의 적용 |
| LC-56 | SessionModel (C-07) | core `session` | `SessionFile` · `to_toml` · `from_toml`, `from_window_state`, 주인 없는 파일 판정 (이름 해석), 지연 저장 상태 |
| LC-57 | AtomicFile (C-19) | shell `atomic_file` | 원자 저장 · 백업 복사 · 주입 지점 |
| LC-58 | ConfigPaths | shell `config_paths` | 설정 · 세션 폴더, 시작 위치 해석 (Known Folder) |
| LC-59 | SettingsDialog (C-31) | ui `win/settings_dialog` | 설정 창 · 키 입력 상자 · 확인 대화 · 폴더 선택 |
| LC-60 | InstanceNotifier (C-32) | ui `win/app/notify` | 등록 메시지 broadcast · 수신 |
| LC-61 | SessionUi | ui `win/app/session_ui` | 2초 타이머, 세션 저장 요청, 복원 배너 · `--restore` 실행, 정상 종료 삭제 |
| LC-62 | SessionMeasure | app `measure/session` + ui 연결점 | `session` 시나리오 |
| LC-63 | Tv09 | app `verify/settings` | 설정 · 세션 검증 |

## 흐름

```text
시작: app main -> ConfigPaths -> settings_io load (LC-55 + LC-57 read) -> MainWindowConfig
      첫 프레임 뒤 -> 작업: 주인 없는 세션 (LC-56 판정) -> RestoreOffered
변경: core reduce -> session dirty -> SessionUi 타이머 2 s -> 작업: LC-56 to_toml -> LC-57 write
설정: SettingsDialog -> SettingsSaved -> 작업: LC-57 write -> InstanceNotifier broadcast
수신: InstanceNotifier -> 작업: load -> SettingsReloaded
```
