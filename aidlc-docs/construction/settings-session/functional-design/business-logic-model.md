# 비즈니스 로직 모델 - U6 settings-session

## 1. 시작

```text
main
 +-- 설정 읽기 (작업 스레드 아님: 시작 경로, 파일 1개 < 1 ms 목표)
 |     settings_io::load -> LoadReport
 |     backup_needed -> 원본 복사 (.bak), 배너 대기열에 1건
 +-- 명령줄: --restore <파일> | <경로> | --layout ... | 없음
 +-- 시작 상태
 |     --restore     -> SessionFile 적용 (BR-G-34 · 35 · 36)
 |     --layout      -> U5 (Ctrl+N)
 |     없음          -> last.layout · ratios · views + 시작 위치 (BR-G-13)
 +-- 첫 프레임 뒤 (지연 단계)
       주인 없는 세션 찾기 (작업 스레드) -> RestoreOffered(n) -> 배너
       세션 파일 이름 확정 (<pid>-<시작 ms>.toml)
```

- 시작 위치 해석 실패 (직접 지정 폴더) = 내 PC + 배너 (BR-G-11)
- 측정 · 검증 모드 = 세션 기능 끔 (BR-G-38)

## 2. 설정 창

```text
OpenSettings
  -> Effect::ShowSettings(SettingsView { settings, keymap rows, hotkey status (작업 스레드에서 채움) })
설정 창 [저장]
  -> 검증 (시작 위치 · 키 재정의 · 실행 단축키 조합)
  -> Command::SettingsSaved(new)
       core: keymap = default + overrides, start = new.start
       fx: WriteSettings(new) -> BroadcastSettingsChanged
           (실행 단축키 바뀜) ApplyLaunchHotkey { enabled, combo }
작업 스레드 결과
  -> TaskFinished(WriteSettings, Err) -> 배너 "설정을 저장하지 못했습니다"
  -> TaskFinished(LaunchHotkey, status) -> 설정 창 열려 있으면 상태 문구, 배너
```

## 3. 단축키 변경

| 단계 | 처리 |
| --- | --- |
| 목록 선택 | 행 = (동작 이름, 맥락, 지금 키) |
| 키 입력 상자 | `WM_KEYDOWN` · `WM_SYSKEYDOWN` → `KeyChord` (BR-G-22 거부 키 제외) |
| 충돌 검사 | `Keymap::conflicts_with(chord, context, except = 이 동작)` → 있으면 경고 + [교체] / [취소] |
| 교체 | 다른 동작의 그 조합 제거 (재정의 목록에 그 동작 항목 생성) |
| [기본값으로] | 그 동작 재정의 삭제 |
| 저장 | BR-G-25 |

## 4. 세션

```text
세션 대상 명령 처리 뒤 (NavigationCompleted, SetViewMode, SetLayout, DragSplitter, ActivatePane, 창 이동 · 크기)
  -> session.dirty_since.get_or_insert(now)
SessionTick (1 s 타이머, 세션 기능 켜짐일 때만)
  -> now >= dirty_since + 2 s
       snapshot = SessionFile::from_window_state(state, window rect)
       snapshot != last_saved -> Effect::WriteSession(snapshot)
       dirty_since = None
창 정상 종료 (작업 끝 대기 뒤)
  -> Effect::DeleteSession, last 갱신 -> WriteSettings (BR-G-15)
비정상 종료
  -> 파일이 남음 -> 다음 실행 BR-G-33
```

## 5. 복원

```text
RestoreOffered(n) -> 배너 [복원] [버리기]
RestoreAccepted
  -> 가장 최근 세션 = 이 창: 창 위치 · 레이아웃 · 비율 · 활성 · pane 위치 (경로 해석 작업) · 보기
  -> 나머지 = 새 프로세스 --restore <파일> (0.3 s 간격)
  -> 적용한 파일 삭제
RestoreDismissed -> 주인 없는 파일 삭제
```

## 6. 전파

```text
저장한 창: PostMessage(HWND_BROADCAST, WM_WINDER_SETTINGS, pid, 0)
받은 창 (pid 다름, Winder 주 창 클래스): 작업 스레드에서 settings_io::load -> SettingsReloaded(settings)
  core: keymap · start 교체 (pane · 레이아웃 그대로)
```

## 7. Command -> Effect 표

| Command | 상태 변화 | Effect |
| --- | --- | --- |
| `OpenSettings` | - | `ShowSettings`, `QueryLaunchHotkeyStatus` |
| `SettingsSaved(s)` | `settings = s`, 키 표 재구성 | `WriteSettings`, `BroadcastSettingsChanged`, (바뀜) `ApplyLaunchHotkey` |
| `SettingsReloaded(s)` | `settings = s`, 키 표 재구성 | - |
| 세션 대상 명령 | `session.dirty_since` | - |
| `SessionTick` | `last_saved` | `WriteSession` |
| `CloseRequested` 끝 | - | `DeleteSession`, `WriteSettings(last 갱신)` |
| `RestoreOffered(n)` | 배너 | - |
| `RestoreAccepted` | 레이아웃 · pane 적용 | `ResolvePath` (pane 마다), `LaunchRestore(파일들)`, `DeleteSessionFiles` |
| `RestoreDismissed` | 배너 닫음 | `DeleteSessionFiles` |

## 8. 테스트 가능한 속성 (PBT-01)

| ID | 속성 | AC |
| --- | --- | --- |
| P-G1 | 임의 `Settings` → `to_toml` → `from_toml` = 원래 값 (`replaced` 비어 있음) | AC-27-2 |
| P-G2 | 임의 `SessionFile` → 왕복 = 원래 값 | AC-23-5 |
| P-G3 | 정상 설정 TOML 에서 임의 항목 1개를 지우거나 값을 망가뜨림 → 그 항목만 기본값 · `replaced` = 그 항목, 다른 항목은 원래 값 | AC-27-3 |
| P-G4 | 임의 재정의 목록 → 적용한 키 표의 같은 맥락 · 전역 중복 0 (`find_conflicts` 비어 있음) | AC-26-3 |
| 예시 | 원자 저장 중 쓰기 실패 주입 → 이전 파일 내용 그대로 · 임시 파일 없음 | AC-23-4 |
