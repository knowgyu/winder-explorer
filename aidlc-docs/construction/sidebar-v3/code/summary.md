# U14 sidebar-v3 코드 요약 (FR-55, US-57)

## 변경 파일

| 파일 | 내용 |
| --- | --- |
| `crates/winder-ui/src/win/sidebar_top.rs` (신규) | 고정 영역: 알려진 폴더 6개 + 고정 폴더 (핀 표시), 아이콘 글자 + 이름, 마우스 올림 = 둥근 바탕, 현재 위치 = 둥근 선택 바탕 + 강조 막대, 클릭 = 활성 pane 이동, 고정 폴더 우클릭 = [고정 해제] |
| `crates/winder-ui/src/win/app/sidebar_ui.rs` | 고정 영역 만들기 · 줄 구성 · 갱신 (명령 처리 뒤, 바뀐 것만 다시 그림) · 배치 (사이드바 위쪽 = 고정 영역, 나머지 = 트리). U9 고정 폴더 트리 루트 해석 제거 |
| `crates/winder-ui/src/win/tree.rs` | 트리 루트 = 내 PC (펼침) + 네트워크. 즐겨찾기 · 고정 폴더 루트 제거. 따라가기 펼치기 설정 (`set_expand`, 기본 끔 = 보이는 노드만 선택, 없으면 선택 해제) |
| `crates/winder-ui/src/win/theme.rs` | 트리 자식 창까지 다크 테마 · 트리 바탕 · 글자 색 (`TVM_SETBKCOLOR` · `TVM_SETTEXTCOLOR`) |
| `crates/winder-core/src/sidebar.rs` · `settings.rs` · `strings/*` | `[sidebar] expand` (기본 false), 문구 |
| `crates/winder-ui/src/win/settings_dialog.rs` | 탐색 창 범주에 [따라갈 때 열린 폴더까지 펼치기] (따라가기 켜짐일 때만 사용 가능) |
| `crates/winder-ui/src/win/app/jump_ui.rs` | 알려진 폴더 목록 · 활성 pane 경로 제공 (U12 작업 스레드 결과 재사용) |

## 검증

- `tools/check.ps1` 통과
- release 화면 확인: 고정 영역 6줄 + 내 PC · 네트워크 트리, 다운로드에서 시작 = 다운로드 줄 선택 표시, 첫 줄 클릭 = 바탕 화면으로 이동, 다크 테마에서 트리 바탕 · 글자 다크
