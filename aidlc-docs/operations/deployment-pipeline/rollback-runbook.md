# 롤백 runbook (rollback-runbook)

## 1. 워크플로 실패 (초안 Release 없음)

| 단계 | 명령 · 조작 |
| --- | --- |
| 1 | Actions 로그에서 실패 단계 확인 (검사 · 빌드 · 첨부) |
| 2 | 원인 수정 후 같은 태그를 다시 쓰려면 원격 · 로컬 태그 삭제 후 다시 push (사람이 실행) |

```powershell
git push origin --delete v0.1.0
```

```powershell
git tag -d v0.1.0
```

## 2. 게시한 Release 에 결함

| 단계 | 조작 |
| --- | --- |
| 1 | GitHub Release 화면에서 문제 Release 를 초안으로 되돌리거나 삭제 |
| 2 | 이전 Release 를 "Latest" 로 표시 |
| 3 | 사용자 안내: 실행 단축키를 켰다면 새 exe 로 `winder.exe --hotkey-off` 먼저 (HKCU `Run` 값 · 상주 프로세스 정리), 그 뒤 이전 exe 로 교체 |
| 4 | 설정 파일 호환: `settings.toml` 은 `version = 1`, 이전 버전이 모르는 항목은 대체 + 백업 (`.bak`) 되므로 데이터 손실 없음 |

## 3. 사용자 PC 에서 완전 제거

| 단계 | 명령 · 조작 |
| --- | --- |
| 1 | `winder.exe --hotkey-off` (실행 단축키 끄기) |
| 2 | exe 삭제 |
| 3 | (선택) `%APPDATA%\Winder` · `%LOCALAPPDATA%\Winder` 폴더 삭제 |
| 4 | 레지스트리 `HKCU\Software\Winder` 는 `--hotkey-off` 가 정리 (README "exe 없이 되돌리기" 절) |
