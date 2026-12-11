# U15 tabs 코드 요약 (FR-49 ~ 52, US-58)

## 변경 파일

| 파일 | 내용 |
| --- | --- |
| `crates/winder-core/src/state/tabs.rs` (신규) | `Tabs` · `TabSnapshot`, 상한 `TAB_LIMIT` = 20. 새 탭 (활성 pane 위치 · 보기 복사, 1분할), 고르기, 다음 · 이전, 닫기 (마지막 탭 = 창 닫기). 전환 = 지금 탭 pane 숨김 (U5 park) → 상태 교체 → 새 탭 보이는 pane 다시 보임 (U5 revive) |
| `crates/winder-core/src/state.rs` · `state/split.rs` | `WindowState.tabs`, 명령 `NewTab` · `CloseTab` · `SelectTab` · `CycleTab`, park · revive 공유 |
| `crates/winder-core/src/keymap.rs` · `settings.rs` | Ctrl+T 새 탭, Ctrl+W 탭 닫기 (기존 창 닫기에서 변경, 마지막 탭 = 창 닫기), Ctrl+Tab · Ctrl+Shift+Tab, Ctrl+1 ~ 8, Ctrl+9 = 마지막 탭. 설정 이름 `new_tab` · `close_tab` · `next_tab` · `prev_tab` · `tab_N` · `last_tab` |
| `crates/winder-ui/src/win/app/tabs_ui.rs` | 탭 줄 (36 DIP, 주 창 맨 위): 제목 = 활성 pane 위치 이름, 활성 탭 = 내용 바탕색 둥근 위 모서리, 닫기 단추 (활성 · 마우스 올림), [+], 가운데 클릭 = 닫기. 빠른 이동 Ctrl+Enter = 새 탭으로 열기 |
| `crates/winder-ui/src/win/app/split_ui.rs` | 해제 전에 다시 보이는 pane (탭 전환으로 같은 pane 번호 재사용) = 보존 위치로 다시 이동 |
| `crates/winder-core/tests/tabs.rs` (신규) | 예시 시험 4 + 속성 시험 1 (탭 수 범위, 활성 탭 자리, 숨은 탭 pane = 모두 숨김, 활성 탭 보이는 pane = 모두 보임) |

## 설계와 다르게 한 점

- K-C3-02: 세션 파일은 활성 탭만 저장 (다시 열면 탭 1개). 세션 형식 변경은 다음 버전

## 검증

- `tools/check.ps1` 통과
- release 화면 확인: Ctrl+T 2회 = 탭 3개, 탭 클릭 · Ctrl+Tab · Ctrl+1 전환, 탭마다 다른 폴더 (다운로드 · 바탕 화면) 유지, Ctrl+W = 지금 탭 닫기
