# 배포 전략 (deployment-strategy)

- 방식: portable 단일 exe 의 버전별 Release (서버 · 트래픽 없음 → blue/green · canary 해당 없음). 사용자는 exe 를 내려받아 이전 파일과 교체

## 환경 승격 표

| 단계 | 조건 | 누가 |
| --- | --- | --- |
| 개발 (main) | 로컬 `tools/check.ps1` 통과, CI 통과 | 개발자 |
| 후보 (태그) | Build and Test 요약 = 자동 항목 통과, 사용자 확인 목록 (e2e) 중 E-01 · E-04 · E-14 통과 | 저장소 소유자 |
| 초안 Release | `release.yml` 성공 (검사 · 빌드 · 첨부) | 자동 |
| 게시 Release | 초안의 exe 를 내려받아 시작 · 탐색 · 설정 창 smoke 확인 (아래) | 저장소 소유자 |

## 게시 전 smoke 확인

| # | 확인 | 기대 |
| --- | --- | --- |
| 1 | 내려받은 exe 의 SHA-256 = 첨부 `.sha256` | 같음 |
| 2 | exe 실행 → 내 PC 표시 | 첫 프레임 1초 안, 오류 없음 |
| 3 | 폴더 이동 · Ctrl+Alt+2 · Ctrl+, | 정상 |
| 4 | `%LOCALAPPDATA%\Winder\logs\winder.log` | ERROR 없음 |

## 기능 플래그

- 사용 안 함. debug 전용 기능 (검증 메뉴 · `--verify` · 실패 주입) 은 release 빌드에 들어가지 않음 (`cfg(debug_assertions)`)
