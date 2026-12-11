# 실행 계획 - 2 사이클 (Execution Plan, Cycle 2)

입력 = `requirements/cycle2/requirements.md` (FR-30 ~ 44, NFR-19 ~ 22), `user-stories/cycle2/stories.md` (US-41 ~ 52). 사용자 일괄 위임 (2026-12-11T03:46:01Z): 질문은 추천값, 버전마다 공개 Release, 완료 조건 = 이슈 #1 ~ #6 처리 후 닫기.

## 1. 변경 영향

| 영역 | 영향 | 위험 |
|---|---|---|
| winder-core | 칼럼뷰 열 경로 (FR-30), 설정 항목 · 고정 목록 · 사이드바 상태 (FR-36 ~ 43) | 중 (상태 기계 변경, 시험 많음) |
| winder-shell | 트리 섹션 · 고정 루트 (FR-38, 39), 아이콘 리소스 없음 | 중 (`INameSpaceTreeControl` 동작 확인 필요) |
| winder-ui | 주소창 배치 (FR-31), 디자인 토큰 · 아이콘 단추 (FR-33 ~ 35), 사이드바 경계 · 숨기기, 설정 창 재작성 | 높음 (화면 전반) |
| winder-app | 아이콘 리소스 (FR-32), 측정 시나리오 | 낮음 |
| tools | 공개 배포 스크립트 (FR-44) | 낮음 |

## 2. Stage 실행 결정

| Stage | 결정 | 근거 |
|---|---|---|
| Workspace Detection | COMPLETED | |
| Reverse Engineering | SKIP | 1 사이클 설계 · 코드 요약이 최신 |
| Requirements Analysis | COMPLETED | |
| User Stories | COMPLETED | 사용자에게 보이는 변경 |
| Workflow Planning | EXECUTE (이 문서) | |
| Application Design | EXECUTE (minimal) | 새 컴포넌트 (사이드바 섹션 · 고정 목록, 설정 창 구조, 디자인 토큰) |
| Units Generation | EXECUTE | 이슈 · 버전 단위로 4개 |
| Functional Design | EXECUTE (unit 별, minimal) | U7 = 원인 분석, U9 · U10 = 상태 · 규칙 |
| NFR Requirements | SKIP | NFR-19 ~ 22 가 요구사항에서 수치로 확정, 기술 스택 변경 = crate 1개 (승인됨) |
| NFR Design | SKIP | 1 사이클 패턴 (UI 50 ms, 원자적 저장) 재사용 |
| Infrastructure Design | SKIP | 인프라 없음 |
| Code Generation | EXECUTE (unit 별) | |
| Build and Test | EXECUTE | 회귀 측정 · 사용자 확인 목록 갱신 |
| Deployment Pipeline | EXECUTE (minimal) | FR-44 스크립트, release.yml 재사용 |
| Operations 나머지 | SKIP | 운영 서버 없음 |

## 3. Unit 순서

```text
U7 fixes-v011  --> v0.1.1 Release (공개)
      |
      v
U8 visual      --> U9 sidebar --> U10 settings --> Build and Test --> v0.2.0 Release
```

- U7 을 먼저 끝내 버그 수정본을 바로 배포 (Q1-A)
- U8 디자인 토큰 · 아이콘 단추를 U9 · U10 이 사용하므로 U8 이 앞
- 각 unit 끝에 `tools/check.ps1` 통과 + 해당 측정

## 4. 깊이

| Unit | Functional Design | Code Generation |
|---|---|---|
| U7 | 원인 확정 + 수정 규칙 | 실패 시험 먼저 (NFR-22) |
| U8 | 토큰 표 · 단추 상태 | 화면 우선순위 ① ~ ④ |
| U9 | 따라가기 · 섹션 · 고정 규칙 | 트리 컨트롤 확인 스파이크 포함 |
| U10 | 설정 모델 · 키 잡기 규칙 | 창 재작성 |
