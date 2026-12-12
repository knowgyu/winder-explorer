# Code 요약 - U19 column-marquee · 새로 고침 (4 사이클 추가)

| 위치 | 변경 |
|---|---|
| `crates/winder-core/src/state.rs` · `state/columns.rs` | `Command::ColumnSelectItems` · `select_marquee` (표시 순서 정렬, 기준 = 첫 항목, 초점 = 마지막) |
| `crates/winder-ui/src/win/column.rs` | `Drag::Marquee` (시작 열, 내용 좌표, Ctrl 기준 선택, 보낸 선택) |
| `crates/winder-ui/src/win/column/input.rs` | 빈 곳 · 이름 글자 오른쪽 누름 = 사각형 선택 시작 (`past_name` = 글자 배치 폭), 끌기 = 겹친 행 선택 (Ctrl = 뒤집어 더함), 위 · 아래 밖 = 한 줄씩 자동 스크롤 |
| `crates/winder-ui/src/win/column/paint.rs` · `render.rs` | 시작 열 안 반투명 강조색 사각형 + 테두리 (`fill_translucent`) |
| `crates/winder-core/src/keymap.rs` | Ctrl+R = 새로 고침 (전역) |
| `crates/winder-ui/src/win/app.rs` · `strings` | `Command::Refresh` 처리 뒤 상태 표시줄 셋째 칸 "새로 고침함" 1.5 초 (`StatusRefreshed`) |
| `crates/winder-core/tests/settings.rs` | 사용자 지정 키 예시를 Ctrl+R → Ctrl+Shift+R (Ctrl+R 이 기본값이 됨) |

- 원인: 칼럼뷰 F5 는 원래 동작했지만 바뀐 것이 없으면 내용을 그대로 두고 다시 읽기만 해 반응이 보이지 않았음
