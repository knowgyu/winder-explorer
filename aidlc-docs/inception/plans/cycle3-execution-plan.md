# 실행 계획 - 3 사이클 (Execution Plan, Cycle 3)

입력 = `requirements/cycle3/requirements.md` (FR-45 ~ 56, NFR-23 ~ 27), `user-stories/cycle3/stories.md` (US-53 ~ 60). 사용자 일괄 위임 (2026-12-11T09:47:17Z): 모든 질문 추천값, 리뷰 생략, v0.3.0 Release 까지.

## 1. 변경 영향

| 영역 | 영향 | 위험 |
|---|---|---|
| winder-core | 칼럼 열 제한, 빠른 이동 (후보 · 점수 · 기록 파일), 탭 상태 (창 상태 묶음 교체), 세션 형식, 테마 설정, 키 | 높음 (탭) |
| winder-shell | 다크 모드 테마 적용 (uxtheme), 알려진 폴더 경로 | 중 (Windows 비공개 순서 번호 함수) |
| winder-ui | 탭 줄 · 빠른 이동 창 (새 창 2개), 사이드바 고정 영역 (새 창), 팔레트 다크 · Mica 그리기, 설정 창 · 명령 모음 정돈 | 높음 |
| winder-app | 측정 시나리오 (탭 · 빠른 이동 · 테마) | 낮음 |

## 2. Stage 실행 결정

| Stage | 결정 | 근거 |
|---|---|---|
| Reverse Engineering | SKIP | 1 · 2 사이클 산출물 최신 |
| User Stories | COMPLETED (간이) | 사용자에게 보이는 변경 |
| Application Design | EXECUTE (minimal) | 새 컴포넌트 (탭 묶음, 빠른 이동, 고정 영역, 테마) |
| Units Generation | EXECUTE | 기능 단위 6개 |
| Functional Design | EXECUTE (unit 별 간이) | 규칙 · 상태 |
| NFR Requirements · Design | SKIP | NFR-23 ~ 27 수치 확정, 1 사이클 패턴 재사용 |
| Infrastructure Design | SKIP | 인프라 없음 |
| Code Generation | EXECUTE (unit 별) | |
| Build and Test | EXECUTE | 회귀 측정 · 화면 캡처 · 사용자 확인 목록 |
| Deployment Pipeline | EXECUTE (minimal) | v0.3.0, release.yml · publish-public.ps1 재사용 |

## 3. Unit 순서

```text
U11 column-depth --> U12 quick-jump --> U13 theme --> U14 sidebar-v3 --> U15 tabs --> U16 polish --> Build and Test --> v0.3.0
```

- 작은 unit 부터 (U11, U12) 끝내 위험을 줄이고, 테마 (U13) 를 사이드바 · 탭 · 정돈 전에 넣어 새 화면이 처음부터 테마 색을 쓰게 함
- 탭 (U15) 은 빠른 이동의 Ctrl+Enter (새 탭) 를 완성하므로 U12 뒤
- unit 마다 `tools/check.ps1` 통과 후 커밋
