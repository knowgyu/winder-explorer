# U11 column-depth - Code 요약

Functional Design (간이): 폴더 열 상한 = 4 (`MAX_FOLDER_COLUMNS`, 미리보기 열 제외). `reduce` 끝에서 한 번 (`trim_all`) 넘은 만큼 맨 왼쪽 열부터 버리고 뿌리 = 남은 열 0. 활성 열과 그 오른쪽은 버리지 않음 (위로 이동으로 왼쪽에 붙은 열은 유지). 버린 열의 열거 작업 · 감시 다시 열거 묶음 취소. pane 위치 · 기록 · 선택 불변.

| 파일 | 변경 |
| --- | --- |
| `crates/winder-core/src/column.rs` | `MAX_FOLDER_COLUMNS = 4` |
| `crates/winder-core/src/state/columns.rs` | `trim_all` |
| `crates/winder-core/src/state.rs` | `reduce` 끝에서 `columns::trim_all` |
| `crates/winder-core/tests/column.rs` | `deep_columns_keep_at_most_four_folder_columns` (AC-53-1 ~ 3) |
| `crates/winder-core/tests/column_prop.rs` | P-01 · P-02 · P-05 를 상한 반영으로 수정 (활성 열 = 번호 대신 폴더 비교, 잘린 만큼 열 번호 밀기) |

## 확인
- `tools/check.ps1` 통과, 속성 시험 1024 사례 통과
- UI 는 열 모델을 매번 읽어 그리므로 화면 계층 변경 없음 (가로 스크롤은 기존 규칙)
