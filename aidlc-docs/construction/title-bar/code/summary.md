# Code 요약 - U18 title-bar (4 사이클 추가)

| 위치 | 변경 |
|---|---|
| `crates/winder-ui/src/win/app/caption.rs` (신규) | `WM_NCCALCSIZE` = 위쪽 제목 표시줄만 내용 영역으로 (최대화 때 테두리 두께만큼 내림), `WM_NCHITTEST` = 위 가장자리 크기 조절 · 탭 줄 빈 곳 제목 표시줄 판정, 만든 뒤 `SWP_FRAMECHANGED` |
| `crates/winder-ui/src/win/app/tabs_ui.rs` | 높이 40 DIP, 최소화 · 최대화 (복원) · 닫기 단추 (46 DIP, `WM_SYSCOMMAND`), 탭 뒤 끌기 자리 48 DIP, 빈 곳 · 위 가장자리 = `HTTRANSPARENT` 로 주 창에 넘김, 배치 때 다시 그림 |
| `crates/winder-ui/src/win/app.rs` | `caption` 모듈 연결 (`WM_NCCALCSIZE` · `WM_NCHITTEST`, 탭 줄 만든 뒤 틀 다시 계산) |
| `crates/winder-core/src/theme.rs` | 닫기 단추 마우스 올림 색 (`CAPTION_CLOSE_HOVER` · `CAPTION_CLOSE_TEXT`) |

- 한계: Windows 11 스냅 레이아웃 (최대화 단추 위 마우스 올림 메뉴) 은 이 방식에서 뜨지 않음 (Win+Z 는 동작)
