# CD 파이프라인 구성 (cd-config)

| 항목 | 내용 |
| --- | --- |
| 파일 | `.github/workflows/release.yml` |
| 트리거 | 태그 push `v*.*.*` (예: `v0.1.0`) |
| 실행 환경 | GitHub 호스트 `windows-latest`, 툴체인 = `rust-toolchain.toml` |
| 권한 | `contents: write` (Release 만들기), 그 밖 비밀값 없음 (`GITHUB_TOKEN` 만) |

## 단계

| # | 단계 | 실패 시 |
| --- | --- | --- |
| 1 | checkout | 중단 |
| 2 | 툴체인 설치 | 중단 |
| 3 | `tools/check.ps1` (fmt · clippy · 시험 · 소스 검사, CI 와 같음) | 중단, Release 안 만듦 |
| 4 | `cargo build --workspace --release --locked` | 중단 |
| 5 | 패키징: `dist/winder-<tag>-x64.exe` + SHA-256 파일 | 중단 |
| 6 | `gh release create <tag> --draft` (exe · sha256 첨부) | 중단 (태그는 남음, 롤백 runbook 1절) |

## 실행 방법 (사람이 실행)

```powershell
git tag v0.1.0
```

```powershell
git push origin v0.1.0
```

- 이 두 명령은 외부 저장소에 영향을 주므로 AI 가 실행하지 않음. 저장소 소유자가 Build and Test 확인 뒤 실행

## 실행 기록

| 시각 (UTC) | 내용 |
| --- | --- |
| 2026-12-10T22:21Z | main push, `v0.1.0` 태그 push (사용자 요청 2026-12-10T22:20:36Z "다 푸시하고 릴리즈 태그 뭐 다 알아서 해") |
| 2026-12-10T22:3xZ | Release · CI 실패: 러너 TEMP 가 8.3 짧은 경로 (`RUNNER~1`) 라 셸 경로 비교 시험 실패, 다른 드라이브 (D:) 에서 데이터 객체 속성 확인 실패 |
| 2026-12-10T22:4xZ | 수정: 시험 경로 정규화, 워크플로 TEMP = `RUNNER_TEMP`, `file_system_items` 항목별 속성 확인, `check.ps1` `--no-fail-fast`. main CI 통과 |
| 2026-12-10T22:46Z | 태그를 `ca1a951` 로 다시 만들어 push → Release 워크플로 성공 (초안) |
| 2026-12-10T22:57Z | 첨부 exe 내려받기 → SHA-256 일치, 실행 · 세션 파일 · 정상 종료 확인 → 게시 (Latest) |
| 2026-12-10T23:5xZ | 공개 저장소 `knowgyu/winder-explorer` 새로 만듦 (사용자 결정 2026-12-10T23:42:09Z). 강의 자료 (`.aidlc-rule-details/` · `.claude/` · `CLAUDE.md`) 제외, MIT `LICENSE`, 커밋 1개 (작성자 = GitHub noreply). `v0.1.0` Release 워크플로 성공 → 해시 · 실행 확인 → 게시. 이 private 저장소는 개발용으로 유지 |

## 실행 기록 - v0.1.1 (공개 저장소, 2 사이클)
- 2026-12-11: `tools/publish-public.ps1 -Tag v0.1.1` 로 공개 저장소 push → Release 워크플로 성공 (검사 · 빌드 · 초안)
- 내려받은 exe SHA-256 일치, 실행 확인 → 게시 (Latest). 이슈 #1 · #5 닫음

## v0.2.0 실행 기록 (2026-12-11)
- `tools/publish-public.ps1 -Tag v0.2.0 -Push` → 공개 저장소 커밋 86a663e · 태그 v0.2.0 (개발 저장소 c73510c)
- Release 워크플로 48717054391 성공, 자산 `winder-v0.2.0-x64.exe` (3,327,488 B) SHA-256 일치, 실행 확인 후 게시 (Latest)
- 이슈 #2 · #3 · #4 · #6 닫음 (#1 · #5 는 v0.1.1). 열린 이슈 0

## v0.2.1 (2026-12-11)

- 공개 커밋 14069bd, 개발 커밋 e987063
- Release workflow 성공, CI 성공, SHA-256 일치, 실행 확인
- 게시 2026-12-11T08:52:39Z (Latest)
