# U12 quick-jump 코드 요약 (FR-46 ~ 48, US-54)

## 변경 파일

| 파일 | 내용 |
| --- | --- |
| `crates/winder-core/src/jump.rs` (신규) | 방문 기록 `JumpIndex` (record · remove · merge · parse · to_text, 상한 300), 빈도 · 최근 점수 `frecency`, 후보 `candidates` (고정 > 알려진 폴더 > 드라이브 > 기록, 같은 경로 1개), 순위 `rank` (이름 앞부분 > 포함 > 이름 순서 > 경로 순서 → 점수) |
| `crates/winder-core/tests/jump.rs` (신규) | 예시 시험 7개 + 속성 시험 2개 (PBT-02 파일 왕복, PBT-03 순위 · 기록 불변 조건) |
| `crates/winder-core/src/keymap.rs` · `settings.rs` · `strings/*` | `KeyAction::QuickJump` = Ctrl+P (전역), 이름 `quick_jump`, 문구 (3 사이클 문구 묶음 포함) |
| `crates/winder-shell/src/known.rs` (신규) | 알려진 폴더 6개 (경로 · 셸 표시 이름 · 위치), 드라이브 뿌리 |
| `crates/winder-shell/src/settings.rs` | `ConfigPaths::jump_file` (`%LOCALAPPDATA%\Winder\jump.tsv`), `load_jump`, `save_jump` (파일 기록과 병합 후 원자 저장) |
| `crates/winder-ui/src/win/quick_jump.rs` (신규) | 팝업: 입력 상자 + 자체 그리기 결과 10줄 (이름 · 경로, 선택 강조 막대), ↑ ↓ PgUp PgDn · Enter · Ctrl+Enter · Esc · 바깥 클릭 닫기 · 마우스 클릭 |
| `crates/winder-ui/src/win/app/jump_ui.rs` (신규) | 명령 처리 뒤 pane 위치 경로 방문 기록, 시작 시 보조 스레드 읽기, 15초 간격 · 종료 시 저장, 고른 경로 존재 확인 (보조 스레드) → `AddressSubmitted`, 없으면 기록에서 빼고 배너 |
| `crates/winder-ui/src/win/app/tabs_ui.rs` (신규) | 새 탭 열기 자리 (U15 에서 구현, 그 전까지 활성 pane 이동) |
| `app.rs` · `mod.rs` · `session_ui.rs` · `keys.rs` | UiEvent `JumpData` · `JumpChosen`, 키 · 메시지 루프 · 시작 · 종료 · 타이머 연결 |

## 검증

- `tools/check.ps1` 통과 (소스 검사 포함: UI 스레드 파일 I/O 없음)
- release 빌드 화면 확인: Ctrl+P = 기록 (C:\Windows) · 알려진 폴더 6개 · 드라이브 표시, "dwn" 입력 → 다운로드 1개, Enter → 다운로드로 이동, 종료 시 `jump.tsv` 저장 (2개 기록)
