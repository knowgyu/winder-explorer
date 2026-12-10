# 단위 테스트 실행 안내서 (Unit Test Instructions)

## 단위 테스트 실행

### 1. 모든 단위 테스트 실행 (fmt · clippy · 시험 · 소스 검사 한 번에)

```powershell
pwsh -NoProfile -File tools/check.ps1
```

- 속성 시험 사례 수 올려 실행 (NFR-17):

```powershell
$env:PROPTEST_CASES='1024'; cargo test --workspace
```

### 2. 테스트 결과 검토

| 항목 | 기대 (2026-12-11 기준) |
| --- | --- |
| `tools/check.ps1` | `검사 통과`, 시험 726 통과 · 0 실패 · 4 무시 |
| 무시 4개 | 실제 휴지통 · 실행 단축키 레지스트리 왕복 등 사용자 PC 를 바꾸는 시험 (`cargo test -- --ignored` 로 따로, 4개 통과 확인 2026-12-10) |
| 속성 시험 1024 | `column_prop` · `sort_prop` · `split_prop` · `settings_prop` 등 모두 통과 |
| 소스 검사 자체 시험 | `pwsh -NoProfile -File tools/check.ps1 -SelfTest` = 종료 코드 0 |

### 3. 실패한 테스트 수정

- `ui_strings` 실패 = 문자열 표 밖 한국어 글자. 진단 문맥이면 줄에 `// check:diagnostic-context` 표시, 사용자 문구면 `strings/ko.rs` 로 옮김
- 소스 검사 실패 = 규칙 이름 (AC-04-5 등) 이 원인 줄과 함께 나옴. 자체 파일 조작 줄은 `check:allow-own-file`
