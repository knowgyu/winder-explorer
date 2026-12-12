# 요구사항 문서 - 4 사이클 (Requirements, Cycle 4, minimal)

1 ~ 3 사이클 요구사항 (FR-01 ~ 56, NFR-01 ~ 27) 은 그대로 유효하다. 이 문서는 4 사이클에서 바꾸는 요구사항만 담는다. 사용자 일괄 위임 (추천값) 으로 질문 파일 없이 결정했다.

## 1. 의도 분석 (Intent Analysis)

| 항목 | 내용 |
|---|---|
| 사용자 요청 | 탐색기에서 즐겨찾기 (빠른 액세스) 에 고정한 폴더가 Winder 사이드바에 보이지 않음. 탐색기처럼 고정이 바로 보여야 함 |
| 요청 유형 | Enhancement 1건 (2 사이클 Q9 결정 변경) |
| 범위 | shell (빠른 액세스 읽기 · 고정 · 해제), ui (사이드바 고정 영역 · 고정 단추 · 빠른 이동 후보) |
| 복잡도 | Simple |
| 깊이 | Minimal |
| 배포 | v0.3.3 |

## 2. 기능 요구사항 (Functional Requirements)

| ID | 요구사항 | 우선순위 | 근거 |
|---|---|---|---|
| FR-57 | 사이드바 고정 영역 (FR-55 변경) = Windows 빠른 액세스의 고정 폴더 목록 (탐색기와 같은 순서, 파일 시스템 · 네트워크 경로 폴더) + 빠른 액세스에 없는 Winder 고정 폴더. 빠른 액세스를 읽지 못하면 기존 표시 (알려진 폴더 6개 + Winder 고정 목록) | P1-Must | 사용자 피드백 2026-12-12 |
| FR-58 | 고정 · 해제 동기화 (FR-39 변경, 2 사이클 Q9 뒤집음): Winder 고정 단추 · 사이드바 [고정 해제] 는 Winder 고정 목록과 함께 Windows 빠른 액세스에도 고정 (`pintohome`) · 해제 (`unpinfromhome`) 한다. 탐색기에서 바꾼 고정은 Winder 창이 다시 활성화될 때 반영 | P1-Must | 사용자 피드백 2026-12-12 |
| FR-59 | 빠른 이동 (Ctrl+P) 후보의 고정 폴더 (FR-47) 에 빠른 액세스 고정 폴더 포함 | P2-Should | FR-57 일관성 |

## 3. 실행 계획 (Workflow Planning, minimal)

| Stage | 판정 | 근거 |
|---|---|---|
| User Stories · Application Design · Units Generation | SKIP | 기존 US-57 · 사이드바 컴포넌트 경계 안, 단일 unit U17 |
| Functional · NFR · Infrastructure Design | SKIP | 새 비즈니스 규칙 · NFR 없음 (셸 읽기 · 동사 실행은 보조 스레드, NFR-02 UI 50 ms 유지) |
| Code Generation | EXECUTE | U17 quick-access-pins |
| Build and Test | EXECUTE | check.ps1, 고정 · 해제 왕복 확인, 화면 캡처 |
| Deployment Pipeline | EXECUTE | v0.3.3 공개 Release |

## 4. 제약 · 위험

- 빠른 액세스 읽기 = 셸 이름 공간 `shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}` 열거 + `System.Home.IsPinned` 속성. 문서화가 얇은 영역이라 실패하면 기존 표시로 대체 (FR-57)
- 해제는 빠른 액세스 항목의 `unpinfromhome` 동사로만 동작 (파일 시스템 항목에서는 동작 안 함, 2026-12-12 실측)
- 셸 호출은 UI 스레드에서 하지 않는다 (소스 검사 규칙 유지)

## 5. 추가 요구사항 (2026-12-12, 같은 사이클 변경 요청)

| ID | 요구사항 | 우선순위 | 근거 |
|---|---|---|---|
| FR-60 | 탐색기처럼 기본 제목 표시줄을 없애고 탭 줄이 그 자리를 쓴다. 오른쪽 끝 = 최소화 · 최대화 (복원) · 닫기 단추 (닫기 마우스 올림 = 빨강), 탭 뒤 빈 곳 = 창 끌어 옮기기 · 두 번 클릭 최대화 · 우클릭 창 메뉴, 위 가장자리 = 크기 조절. 내용 확대 (Ctrl+휠) 는 사용자 결정으로 제외 | P1-Must | 사용자 피드백 2026-12-12 |
