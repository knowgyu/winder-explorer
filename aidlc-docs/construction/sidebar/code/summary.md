# U9 sidebar - Code 요약

| 파일 | 변경 |
| --- | --- |
| `crates/winder-core/src/sidebar.rs` (신규) | 설정 모델 · 너비 범위 · 고정 목록 정리 · 접을 노드 계산 (순수 함수, 단위 시험 3) |
| `crates/winder-core/src/settings.rs` | `[sidebar]` 읽기 · 쓰기, 새 항목은 없으면 조용히 기본값 (`Reader::optional`) |
| `crates/winder-core/src/keymap.rs` · `strings/*` | `ToggleSidebar` (Ctrl+B), 문구 3개 |
| `crates/winder-ui/src/layout.rs` | `LayoutInput.tree_width_dip` (0 = 숨김), `MainLayout.tree_divider` |
| `crates/winder-ui/src/win/tree.rs` | 고정 루트 (맨 앞), 자동 펼침 기록 · 접기, 따라가기 켜기 · 끄기, 숨김 = 창 숨김 |
| `crates/winder-ui/src/win/app/sidebar_ui.rs` (신규) | 경계 끌기 (반투명 선) · 두 번 클릭 기본값, Ctrl+B, 고정 토글, 설정 → 화면 맞추기, 고정 경로 작업 스레드 해석 |
| `crates/winder-ui/src/win/nav_buttons.rs` · `ids.rs` | 고정 단추 (핀 / 고정됨 아이콘, 로컬 경로만 활성) |
| `crates/winder-ui/tests/layout.rs` | 너비 · 숨김 배치 시험 |
| `crates/winder-core/tests/settings_prop.rs` | 새 필드 |

## 확인
- `tools/check.ps1` 통과 (소스 검사 AC-33-4: 처음 UI 스레드에서 경로를 해석해 걸림 → 작업 스레드로 옮김)
- 임시 설정 폴더 (`--config-dir`) 로 창 캡처: 너비 360 반영, 고정 루트 2개가 맨 앞, 그 아래 자주 사용하는 폴더 · 내 PC, 머리 줄 고정 단추
- 끌기 · Ctrl+B · 고정 단추 누르기는 화면 조작 권한이 없어 Build and Test 로 (E2E)
