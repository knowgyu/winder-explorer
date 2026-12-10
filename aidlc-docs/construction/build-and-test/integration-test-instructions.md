# 통합 테스트 안내서 (Integration Test Instructions)

## 목적 (Purpose)

unit 사이 상호작용 (core 상태 기계 ↔ shell Win32 · COM ↔ ui 창 ↔ app 진입점) 이 실제 exe 에서 맞물리는지 확인한다. 서버 · 외부 서비스 없음.

## 테스트 시나리오 (Test Scenarios)

### 시나리오 1: U1 + U2 탐색 → U3 파일 조작 (자동)

```powershell
cargo build --workspace
target\debug\winder.exe --verify safe
```

- 기대: TV-01 ~ 08 결과가 `%LOCALAPPDATA%\Winder\verify\verification-log.md` 에 기록. 알려진 항목 V-1 (TV-03 SurfaceMenu 열림 확인) 외 실패 없음

### 시나리오 2: U4 칼럼뷰 · U5 분할 · U2 감시 (자동 측정)

```powershell
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario column,column-watch,split -Runs 3"
```

### 시나리오 3: U5 레이아웃 → U6 세션 저장 · 복원 (자동 부분)

```powershell
$d="$env:TEMP\winder-it-session"; target\release\winder.exe --config-dir $d --layout 4
```

- 4초 뒤 `$d\sessions\*.toml` 1개 → 작업 관리자로 강제 종료 → 같은 `--config-dir` 로 다시 실행 → 배너 "비정상 종료된 창 1개" → [복원] = 4분할 창

### 시나리오 4: U6 설정 전파 (수동)

- 창 2개 → 한 창 [설정] 에서 단축키 바꾸기 → [저장] → 다른 창에서 새 키 동작

## 통합 테스트 환경 구성

### 1. 필요한 서비스 시작

- 없음. Windows 검색 색인 서비스 (`WSearch`) 가 켜져 있으면 U2 색인 검색 시나리오까지 확인됨

### 2. 서비스 endpoint 구성

- 해당 없음

## 통합 테스트 실행

### 1. 통합 테스트 묶음 실행

- 위 시나리오 1 ~ 3 순서대로 (약 15분)

### 2. 서비스 상호작용 확인

- 로그 `%LOCALAPPDATA%\Winder\logs\winder.log` 에 ERROR 없음

### 3. 정리

- 측정 스크립트가 만든 `%TEMP%\winder-measure` 는 스크립트가 지움. 시나리오 3 의 `$d` 는 직접 삭제
