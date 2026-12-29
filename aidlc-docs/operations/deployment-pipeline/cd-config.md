# CD 파이프라인 구성 (cd-config)

| 항목 | 내용 |
| --- | --- |
| 파일 | `.github/workflows/release.yml` |
| 트리거 | 태그 push `v*.*.*` (예: `v0.1.0`) |
| 실행 환경 | 검사와 빌드는 `windows-latest` 및 `rust-toolchain.toml`, 초안 생성은 `ubuntu-latest` |
| 권한 | 검사와 빌드는 읽기 전용, 초안 생성 작업만 `contents: write` |

## 단계

버전 태그는 Release에서 CI 워크플로를 한 번 호출한다. 브랜치 push와 PR에서는 CI가 직접 실행된다.

1. Windows 러너 두 대에서 다음 작업을 동시에 진행한다.
   - 검사 작업은 main이 저장한 Rust 의존성 캐시를 복원하고 `tools/check.ps1`의 fmt, clippy, 시험, 소스 검사를 모두 실행한다. 캐시가 없어도 검사는 동일하다.
   - 빌드 작업은 `cargo build --workspace --release --locked`로 빌드한다. 설치 파일, 휴대용 실행 파일, 두 SHA-256 파일과 업데이트 목록을 `winder-dist`로 7일간 보관한다.
2. 두 작업이 모두 성공해야 초안 생성 작업이 실행된다. 내려받은 두 실행 파일의 SHA-256을 확인하고 태그가 존재하는지 검증해 다섯 파일을 초안에 첨부한다. 실패 시 태그는 남는다.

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

## v1.0.0 (2026-12-21)

- 공개 커밋 af3e4e8 · 태그 v1.0.0 (개발 3daf235), Release 워크플로 50794285582 성공
- 받은 설치 파일 · portable SHA-256 과 `winder-update.txt` 일치, portable 실행 확인 → 게시 2026-12-21T11:55:08Z (Latest)
- 개발 저장소 (private) 에는 태그 · 릴리스를 만들지 않음

## v1.0.1 (2026-12-22)

- 분할 보기 성능 수정 릴리스 (개발 커밋 0d3b33a + 버전 변경)
- `tools/check.ps1` 통과 (자동 시험 778개 통과, 수동 7개 제외), `cargo build --workspace --release --locked` 성공
- 개발 저장소 (private) main 4a6931c · 태그 `v1.0.1` push. 이 저장소의 CI · Release 워크플로는 GitHub 계정 결제 문제로 작업이 시작되지 않음 (50831814451, 50831814953)
- `tools/publish-public.ps1 -Tag v1.0.1` → 공개 커밋 7a9a330 · 태그 v1.0.1, Release 워크플로 50831921301 · CI 50831920329 성공
- 받은 설치 파일 · portable SHA-256 이 `.sha256` · `winder-update.txt` (version=1.0.1) 와 일치, 파일 버전 1.0.1, 별도 설정 폴더 (`--config-dir`) 로 portable 실행 · 정상 종료 (0) 확인 → 게시 2026-12-21T15:20:09Z (Latest)
- `releases/latest` → v1.0.1, `releases/latest/download/winder-update.txt` 가 받은 목록과 같음 (자동 업데이트 대상 1.0.1)
- 개발 저장소 릴리스 `v1.0.1` 은 워크플로 대신 공개 릴리스에서 확인한 같은 파일 5개를 올려 게시 (해시 동일 확인)

## v1.0.2 (2026-12-24)

- 탭 전환 · 깜빡임 수정 릴리스 (개발 커밋 137a189, 사용자 요청 "배포까지해 공개랑비공개둘다")
- `tools/check.ps1` 통과, `cargo build --workspace --release --locked` 성공. 측정 6개 (split · split-drag · navigate · column · tabs-idle · column-watch) 는 사용자 결정으로 재지 않음
- 개발 저장소 (private) main · 태그 `v1.0.2` push. CI · Release 워크플로는 GitHub 계정 결제 문제로 시작되지 않음 (51531263534, 51531263872)
- `tools/publish-public.ps1 -Tag v1.0.2` → 공개 커밋 e22b1f9, Release 워크플로 51531274176 · CI 51531269870 성공
- 받은 설치 파일 · portable SHA-256 이 `.sha256` · `winder-update.txt` (version=1.0.2) 와 일치, portable 파일 버전 1.0.2, 별도 설정 폴더로 실행 · 정상 종료 (0) 확인 → 게시 2026-12-24T07:02:45Z (Latest)
- `releases/latest/download/winder-update.txt` = 1.0.2. 개발 저장소 릴리스에는 같은 파일 5개를 올림 (해시 동일)

## v1.0.3 (2026-12-26)

- 창 위치 기억 릴리스 (개발 커밋 42ad858, 사용자 요청 "합치고 배포")
- `tools/check.ps1` 통과, `cargo build --workspace --release --locked` 성공. 성능 측정은 다시 하지 않음
- 개발 저장소 (private) main · 태그 `v1.0.3` push. CI · Release 워크플로는 GitHub 계정 결제 문제로 시작되지 않음 (51809604584, 51809604614)
- `tools/publish-public.ps1 -Tag v1.0.3` → 공개 커밋 136f8c4, Release 워크플로 51809612885 · CI 51809608734 성공
- 받은 설치 파일 · portable SHA-256 이 `.sha256` · `winder-update.txt` (version=1.0.3) 와 일치, portable 파일 버전 1.0.3. 별도 설정 폴더로 실행해 모니터 이동 · 최대화 · 최소화 · 여러 창 · 없는 모니터 · 옛 설정 파일 확인 (모니터 3대 모두 150%, 배율이 다른 모니터는 확인 못 함) → 게시 2026-12-25T15:53:56Z (Latest)
- `releases/latest/download/winder-update.txt` = 1.0.3. 개발 저장소 릴리스에는 같은 파일 5개를 올림 (해시 동일)

## v1.0.4 (2026-12-27)

- 하위 폴더 이름 검색 · 이슈 #1 ~ #11 수정 릴리스 (개발 커밋 86baff2, 사용자 요청 "1.0.4로 배포")
- `tools/check.ps1` 통과 (자동 시험 823개 통과, 수동 10개 제외), `cargo build --workspace --release --locked` 성공
- 개발 저장소 (private) main · 태그 `v1.0.4` push. CI · Release 워크플로는 GitHub Actions 예산 한도로 시작되지 않음 (52073934764, 52073937765)
- `tools/publish-public.ps1 -Tag v1.0.4` → 공개 커밋 d95e2a1, Release 워크플로 52073944493 · CI 52073941135 성공. `AGENTS.md` 를 공개 제외 목록에 추가
- 받은 설치 파일 · portable SHA-256 이 `.sha256` · `winder-update.txt` (version=1.0.4) 와 일치, portable 파일 버전 1.0.4. 별도 설정 폴더로 실행해 이름 검색과 결과 목록 갱신 확인 (설치 파일 실행 · 실제 클립보드 붙여넣기는 확인하지 않음) → 게시 2026-12-27T07:20:36Z (Latest)
- `releases/latest/download/winder-update.txt` = 1.0.4. 개발 저장소 릴리스에는 같은 파일 5개를 올림 (해시 동일)

## v1.0.5 (2026-12-28)

- 정렬 유지 · 보기 메뉴 · 화면 문구 · Alt+문자 실행 단축키 릴리스 (개발 커밋 28e851c, 사용자 요청 "배포해")
- `tools/check.ps1` 통과 (자동 시험 827개 통과, 수동 10개 제외), `cargo build --workspace --release --locked` 성공
- 개발 저장소 (private) main · 태그 `v1.0.5` push. CI · Release 워크플로는 GitHub Actions 예산 한도로 시작되지 않음 (52127317534, 52127321455)
- `tools/publish-public.ps1 -Tag v1.0.5` → 공개 커밋 02712e0, Release 워크플로 52127395244 · CI 52127392106 성공
- 받은 설치 파일 SHA-256 이 `.sha256` 과, portable SHA-256 이 `winder-update.txt` (version=1.0.5) 와 일치, portable 파일 버전 1.0.5 → 게시 2026-12-27T15:09:22Z (Latest)
- 정렬 유지는 배포 전 빌드를 별도 설정 폴더로 실행해 확인. 도구 모음 간격 · 새 문구 · 내림차순 폴더 먼저 (Winder 안에서) · Alt+E 실제 입력 · 설치 파일 실행은 화면으로 확인하지 않음
- `releases/latest/download/winder-update.txt` = 1.0.5. 개발 저장소 릴리스에는 같은 파일 5개를 올림 (해시 동일)
