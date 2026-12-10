# 화면 요약 - U6 settings-session (`winder-ui`)

- 범위: 계획 Step G7 ~ G9, 작성 2026-12-11

## 1. 모듈

| 모듈 | 역할 | BR |
| --- | --- | --- |
| `win/settings_dialog.rs` (신규, C-31) | 설정 창: 시작 위치 라디오 4 + 경로 + [찾아보기] (`IFileOpenDialog` 폴더), 실행 단축키 체크 + 조합 상자, 단축키 목록 (ListView 3열) + 새 키 상자 + [바꾸기] · [기본값으로] · [모두 기본값], 안내 줄, [저장] · [취소]. 주 창 소유 모달리스 + 주 창 입력 막음, Tab · Enter · Esc = 주 메시지 루프의 `IsDialogMessageW` | BR-G-10 ~ 25 |
| `win/app/session_ui.rs` (신규, LC-59 ~ 61) | 시작 (설정 · 키 표 · 마지막 보기 · 복원 · 첫 배너), 세션 지연 저장 (명령 처리 뒤 비교 → 첫 변경 + 2 s 1회 타이머, 창 위치는 1 s 확인), 설정 · 세션 작업 스레드 1개, 다른 창 알림 (`RegisterWindowMessageW` + `HWND_BROADCAST`, wParam = pid), 정상 종료 = `last` 저장 → 작업 스레드 끝 → 자기 세션 삭제, [복원] = 파일마다 `--restore` 새 창 | BR-G-13 · 15 · 31 ~ 40 |
| `win/banner.rs` | 줄별 동작 단추 (복원 제안 [복원]) · 줄별 닫기 문구 ([버리기]) | BR-G-34 |
| `win/toolbar.rs` | 명령 모음 [설정] (고정 폭, 좁으면 뒤에서부터 감춤) | frontend 4절 |
| `keys.rs` | `KeyAction::OpenSettings` → `Command::OpenSettings` | BR-G-50 |

## 2. 계획 대비 바뀐 점

| 계획 | 구현 | 이유 |
| --- | --- | --- |
| 키 입력 상자 (누른 조합을 잡음) | 조합 글자 입력 (`Ctrl+R`), `parse_chord` · `HotkeyCombo::from_str` 로 검증 | 시간 상자 (Win · 시스템 키는 글자로 표현 불가 = 자연히 거부). Build and Test 사용성 확인 항목 |
| 충돌 확인 `TaskDialogIndirect` [교체] [취소] | `MessageBoxW` 예 · 아니요 + 문구에 "교체하면" 설명 | 같은 결정 흐름, 구현 단순 |
| 실행 단축키 상태 줄 · [상태 다시 확인] | 생략 (저장 때 U1 켜기 · 끄기 결과가 배너로 나옴) | 시간 상자 |
| `notify.rs` 별도 모듈 | `session_ui.rs` 안 | 코드 양이 작음 |
| ui 시험 (키 상자 변환 · [설정] 배치) | 생략 (변환은 core `parse_chord` 시험, 배치는 기존 `command_bar_layout` 시험이 고정 폭 단추 포함) | 중복 |
| 경계 끌기 (U5) 실시간 배치 | `SPLITTER_LIVE = false`: 반투명 경계 선 팝업만 옮기고 놓을 때 1회 배치 | U5 S22 측정 경계 끌기 UI 51.5 · 55.7 ms (NFR Design Q4-A 대체 규칙) |
