# Unit of Work - 3 사이클

| Unit | 이름 | 범위 | 스토리 | 컴포넌트 |
|---|---|---|---|---|
| U11 | column-depth | 칼럼뷰 폴더 열 최대 4개 | US-53 | C3-01 |
| U12 | quick-jump | Ctrl+P 빠른 이동, 방문 기록 파일 | US-54 | C3-02, 03 |
| U13 | theme | 시스템 · 라이트 · 다크, Mica 상단 | US-57, 58 | C3-04, 05, 06 |
| U14 | sidebar-v3 | 고정 영역 + 트리 (내 PC · 네트워크), 따라가기 기본값 | US-59 | C3-07 |
| U15 | tabs | 탭 줄 · 탭 상태 · 단축키 · 세션 | US-55, 56 | C3-08, 09 |
| U16 | polish | 설정 창 · 명령 모음 정돈 | US-60 | C3-10 |

## 의존

| Unit | 의존 | 이유 |
|---|---|---|
| U11 | 없음 | |
| U12 | U11 | 순서상 (코드 충돌 없음) |
| U13 | U12 | 빠른 이동 창도 테마 색 |
| U14 | U13 | 고정 영역 = 테마 색 · 다크 |
| U15 | U12, U13 | Ctrl+Enter 새 탭, 탭 줄 = Mica 상단 |
| U16 | U13 | 다크 팔레트 |

## 완료 기준 (unit 공통)

- `tools/check.ps1` 통과
- 자동 AC 시험 통과, 화면 항목은 캡처 확인 또는 Build and Test 이관
- 코드 요약 `aidlc-docs/construction/{unit}/code/summary.md`
