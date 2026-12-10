# Deployment Pipeline 계획 (deployment-pipeline-plan)

- 근거: NFR-16 (portable 단일 exe, GitHub 저장소 Release, 태그 push 시 자동 빌드 · 업로드), 기존 `.github/workflows/ci.yml`, Build and Test 결과
- 진행: 사용자 일괄 위임 (2026-12-10T14:48:49Z) 에 따라 모든 질문 = 추천값 (A)
- 외부 영향 명령 (태그 push · Release 게시) 은 실행하지 않음 (공통 안전 규칙 2). 파일만 작업 공간에 작성

## 작업 체크리스트

- [x] 배포 흐름 정의 (태그 push → 검사 → release 빌드 → 패키징 → 초안 Release)
- [x] 실제 설정 파일 작성: `.github/workflows/release.yml` (작업 공간 루트)
- [x] `cd-config.md` 작성
- [x] `deployment-strategy.md` 작성 (환경 승격 표, 기능 플래그)
- [x] `rollback-runbook.md` 작성

## 질문

### Q1. 배포 전략

A) 버전 태그마다 새 Release 에 exe 를 올리고 사용자가 내려받아 교체 (portable, 서버 없음 = 단순 교체) (추천)
B) 자동 업데이트 기능 추가
C) 기타

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

### Q2. 환경 승격 기준

A) main 의 CI 통과 + Build and Test 사용자 확인 목록 통과 → 태그 → 초안 Release → 유지보수자가 게시 (추천)
B) 태그만 있으면 바로 게시
C) 기타

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

### Q3. 운영 배포 승인 절차

A) Release 를 초안 (draft) 으로 만들고 저장소 소유자가 GitHub 화면에서 직접 게시 (추천)
B) 워크플로가 바로 게시
C) 기타

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

### Q4. 롤백 절차

A) 문제 Release 를 초안으로 되돌리거나 삭제, 이전 Release 를 최신으로 표시, 사용자 PC 는 이전 exe 로 교체 + 실행 단축키를 켰다면 `--hotkey-off` 먼저 (추천)
B) 기타

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

### Q5. 기능 플래그

A) 사용 안 함 (debug 전용 기능은 빌드 구성으로 이미 분리) (추천)
B) 설정 파일 플래그 추가

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)
