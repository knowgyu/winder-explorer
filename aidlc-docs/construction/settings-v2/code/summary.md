# U10 settings-v2 - Code 요약

| 파일 | 변경 |
| --- | --- |
| `crates/winder-core/src/settings.rs` | `RestorePolicy`, `GeneralSetting`, `Settings.general`, `[general]` 읽기 · 쓰기 (없으면 조용히 기본값) |
| `crates/winder-core/src/state.rs` | `RestoreOffered`: 복원 방식에 따라 배너 · 바로 복원 · 바로 버림 |
| `crates/winder-app/src/main.rs` | 레이아웃 기억을 끄면 1분할 + 기본 보기로 시작 |
| `crates/winder-core/src/strings/*` | 설정 화면 문구 30개 |
| `crates/winder-ui/src/win/settings_dialog.rs` | 다시 작성: 범주 목록 · 검색 · 6 범주 · 키 잡기 · 즉시 적용 · 범주 기본값 · 크기 조절 · 마지막 범주 |
| `crates/winder-ui/src/win/mod.rs` | `GdiFont::message_sized` (제목 글꼴) |
| `crates/winder-ui/src/win/app/session_ui.rs` | `settings_dir()` (정보 범주) |
| `crates/winder-core/tests/settings.rs` | 일반 설정 저장 · 읽기, 복원 방식 시험 2 |
| `crates/winder-core/tests/settings_prop.rs` | 새 필드 |

## 확인
- `tools/check.ps1` 통과, 설정 시험 19 통과
- 임시 설정 폴더로 설정 창 캡처: 일반 · 단축키 범주 (제목 · 범주 목록 · 검색 상자 안내 · 키 목록 · 범주 기본값 단추)
- 키 잡기 · 검색 입력 · 크기 조절 · 고대비는 화면 조작 권한이 없어 Build and Test (E2E) 로
