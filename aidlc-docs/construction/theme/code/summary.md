# U13 theme 코드 요약 (FR-53 · 54, US-55)

## 변경 파일

| 파일 | 내용 |
| --- | --- |
| `crates/winder-core/src/theme.rs` | `ThemeMode` (System · Light · Dark, 이름 변환, `is_dark`), `ThemeInfo.dark`, `Palette::dark` (Windows 11 탐색기 다크 색), `palette` = 고대비 > 다크 > 라이트 |
| `crates/winder-core/src/settings.rs` | `[general] theme` (기본 system) 읽기 · 쓰기 |
| `crates/winder-shell/src/theme.rs` | `system_dark` (`AppsUseLightTheme` 읽기), `current_theme_for(mode)` (고대비면 다크 끔) |
| `crates/winder-ui/src/win/theme.rs` | 다크 제목 표시줄 (`DWMWA_USE_IMMERSIVE_DARK_MODE`), uxtheme 서수 135 · 136 · 133 (앱 다크 모드 · 메뉴 갱신 · 창별 허용), `SetWindowTheme` (`DarkMode_Explorer` / `Explorer`) |
| `crates/winder-ui/src/win/app.rs` · `session_ui.rs` · `tree.rs` | 시작 · 시스템 테마 변경 · 설정 변경 (명령 처리 뒤 `sync_theme`, 선택 값이 바뀔 때만 다시 판정) 에 적용, 트리 창에도 적용 |
| `crates/winder-ui/src/win/settings_dialog.rs` | 보기 범주에 [테마] 목록 (시스템 설정 따르기 · 라이트 · 다크), 범주 기본값 되돌리기 포함 |
| 시험 | `tests/theme.rs` 테마 선택 · 다크 팔레트 · 고대비 우선, 기존 시험 필드 추가 |

## 검증

- `tools/check.ps1` 통과
- release 화면 확인 (theme = dark): 제목 표시줄 · 명령 모음 · 트리 · 파일 목록 (셸 보기) · 주소창 · 상태 표시줄 모두 다크

## 요구와 다른 점

- FR-54 Mica: 제목 표시줄에만 보임 (명령 모음 · 탭 줄은 팔레트 바탕 단계 색). 클라이언트 영역에 Mica 를 비추려면 GDI 글자 알파 처리 (BufferedPaint) 를 모든 자체 그리기 영역에 적용해야 해서 이번 범위에서 제외, K-C3-01 로 기록
