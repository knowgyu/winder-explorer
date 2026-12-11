# 애플리케이션 설계 - 3 사이클 (minimal)

| ID | 컴포넌트 | 계층 | 책임 | FR |
|---|---|---|---|---|
| C3-01 | ColumnTrim | core `state/columns.rs` | 열 추가 뒤 폴더 열 > 4 = 왼쪽 열 버림 · 뿌리 내림 (작업 취소 · 재열거 묶음 정리) | FR-45 |
| C3-02 | JumpIndex | core `jump.rs` (신규) | 방문 기록 (경로 · 수 · 시각), 점수 (빈도 · 최근), 퍼지 일치 · 순위, 파일 형식 (TSV) 읽기 · 병합 · 쓰기 (순수 함수) | FR-47, 48 |
| C3-03 | QuickJumpWindow | ui `win/quick_jump.rs` (신규) | 팝업 창 (입력 상자 + 자체 그리기 목록), 키 처리, 결과 → 명령 | FR-46 |
| C3-04 | ThemeMode | core `settings.rs` · `theme.rs` | 테마 설정 · 다크 팔레트 · 실제 모드 판정 (시스템 · 고대비) | FR-53 |
| C3-05 | DarkShell | shell `dark.rs` (신규) | uxtheme 순서 번호 함수 (`SetPreferredAppMode` 135, `AllowDarkModeForWindow` 133, `FlushMenuThemes` 136) 확인 · 호출, `SetWindowTheme("DarkMode_Explorer")` | FR-53 |
| C3-06 | MicaTop | ui `win/theme.rs` | 상단 확장 여백 (`DwmExtendFrameIntoClientArea`), 상단 영역 알파 그리기 (BufferedPaint) | FR-54 |
| C3-07 | PinnedList | ui `win/pinned_list.rs` (신규) | 사이드바 고정 영역 자체 그리기 목록 (아이콘 · 이름 · 핀, 강조, 스크롤, 우클릭) | FR-55 |
| C3-08 | TabSet | core `state/tabs.rs` (신규) | 탭 목록 (탭별 pane 묶음 · 레이아웃 · 활성 pane), 새 탭 · 닫기 · 전환 (숨김 · 다시 보이기 효과), 세션 탭 | FR-49 ~ 52 |
| C3-09 | TabStrip | ui `win/tab_strip.rs` (신규) | 탭 줄 그리기 · 클릭 · 가운데 클릭 · [+] · 스크롤 | FR-49 |
| C3-10 | Polish | ui `settings_dialog.rs` · `toolbar.rs` | 범주 둥근 강조 · 카드, 명령 모음 묶음 | FR-56 |

## 탭 상태 설계 요지 (C3-08)

- 활성 탭 상태는 지금처럼 `WindowState.panes` · `active` · `layout` 에 그대로 둔다 (나머지 코드 변경 최소화)
- 숨긴 탭 = `TabSnapshot { panes, active, layout, title }` 로 `WindowState.tabs` 에 보관 (모든 pane `Parked`)
- 전환 = 지금 탭 pane 모두 숨김 (`park` 재사용, 작업 취소 · 칼럼 열거 중지) → 스냅숏 교체 → 새 탭의 보이는 pane `ShowPane` (`revive` 재사용) → `Relayout` · `SyncTree` · 제목 갱신
- `PaneId` 는 탭 안 칸 번호 (0 ~ 3) 그대로. 작업 key 는 pane 단위라, 숨길 때 모두 취소해 다른 탭 결과가 섞이지 않음
