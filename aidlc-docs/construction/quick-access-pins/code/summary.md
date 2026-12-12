# Code 요약 - U17 quick-access-pins (4 사이클)

| 위치 | 변경 |
|---|---|
| `crates/winder-shell/src/quick_access.rs` (신규) | `pinned_folders` = 빠른 액세스 이름 공간 열거 + `System.Home.IsPinned` (탐색기 순서, 파일 시스템 · 네트워크 경로), `set_pinned` = 고정 `pintohome` (폴더 항목) · 해제 `unpinfromhome` (빠른 액세스 목록 항목). 보조 스레드 전용, 함수마다 STA 초기화 |
| `crates/winder-ui/src/win/app/jump_ui.rs` | 시작 읽기에 빠른 액세스 포함, `refresh_pins` (창 활성화, 2 s 간격), `set_quick_access_pin` (바꾼 뒤 다시 읽기), `is_pinned` (Winder 목록 또는 빠른 액세스), Ctrl+P 고정 후보에 빠른 액세스 포함 (FR-59) |
| `crates/winder-ui/src/win/app/sidebar_ui.rs` | 고정 영역 = 빠른 액세스 고정 목록 (+ 빠른 액세스에 없는 Winder 고정), 읽기 실패 = 기존 알려진 폴더 6개. 고정 단추: 빠른 액세스를 읽을 수 있으면 고정은 빠른 액세스에만, 해제는 양쪽 |
| `crates/winder-ui/src/win/app.rs`, `win/mod.rs` | `UiEvent::PinnedFolders`, `WM_ACTIVATE` 활성 때 다시 읽기, 이동 단추 줄 핀 표시 = `jump_ui::is_pinned` |
| `crates/winder-shell/tests/quick_access_pins.rs` (신규) | 읽기 형식 시험, 고정 → 해제 왕복 (`#[ignore]`, 사용자 빠른 액세스를 잠시 바꿈, 2026-12-12 수동 실행 통과) |

- 요구사항: FR-57 (고정 영역), FR-58 (고정 · 해제 동기화, 2 사이클 Q9 변경), FR-59 (빠른 이동 후보)

## 보완 (v0.3.4, 사용자 피드백 2026-12-12)

| 위치 | 변경 |
|---|---|
| `crates/winder-ui/src/win/sidebar_top.rs` | 고정 줄 오른쪽 핀 칸 클릭 = 바로 고정 해제 (마우스를 올리면 해제 아이콘 + 둥근 바탕). 우클릭 메뉴는 그대로 |
| `crates/winder-shell/src/quick_access.rs` | `watch_pins`: 빠른 액세스 고정 파일 (`AutomaticDestinations\f01b4d95cf55d32a...`) 변경 감시 스레드 → 바뀌면 다시 읽기 (창 활성화 없이 반영) |
| `crates/winder-ui/src/win/app/jump_ui.rs` · `sidebar_ui.rs` | 시작 때 감시 시작, Winder 고정 · 해제는 결과를 기다리지 않고 사이드바를 바로 바꿈 |
