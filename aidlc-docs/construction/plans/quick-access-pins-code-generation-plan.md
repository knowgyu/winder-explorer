# Code Generation 계획 - U17 quick-access-pins (4 사이클)

- 요구사항: FR-57 ~ 59 (`inception/requirements/cycle4/requirements.md`)
- 승인: 사용자 'Light cycle 4' 2026-12-12T10:15:24Z (추천값 위임)

## Steps
- [x] S1 shell `quick_access.rs`: 고정 목록 읽기 (`pinned_folders`), 고정 · 해제 (`set_pinned`), 작업 스레드 전용
- [x] S2 ui `jump_ui`: 시작 · 창 활성화 때 보조 스레드에서 읽기, 빠른 이동 후보에 포함 (FR-59)
- [x] S3 ui `sidebar_ui`: 고정 영역 = 빠른 액세스 고정 + Winder 고정 (FR-57), 고정 단추 · 해제 = 양쪽 동기화 (FR-58)
- [x] S4 검사 (`tools/check.ps1`), 고정 · 해제 왕복 확인, 화면 캡처
- [ ] S5 요약 `construction/quick-access-pins/code/summary.md`, build-and-test 요약, 게시 v0.3.3
