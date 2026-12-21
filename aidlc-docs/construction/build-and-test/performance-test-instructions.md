# 성능 테스트 안내서 (Performance Test Instructions)

## 목적 (Purpose)

NFR-01 ~ 06 · 09 (시작 · 열거 · 칼럼뷰 · 분할 · 메모리 · 격리 · 세션 저장) 을 release exe 에서 확인한다.

## 성능 요구사항 (Performance Requirements)

| NFR | 기준 |
| --- | --- |
| NFR-01 | 첫 프레임 ≤ 300 ms |
| NFR-02 | 1만 항목 첫 화면 ≤ 200 ms |
| NFR-03 | UI 단일 작업 ≤ 50 ms, 최장 무응답 ≤ 50 ms |
| NFR-04 | 1분할 유휴 ≤ 100 MB, 4분할 ≤ 150 MB |
| NFR-05 | 칼럼뷰 다음 열 ≤ 200 ms |
| NFR-09 | 세션 변경 → 파일 ≤ 2.1 s |

## 성능 테스트 환경 구성

### 1. 테스트 환경 준비

- PC 잠금 해제, 다른 무거운 작업 · 빌드를 동시에 돌리지 않음 (측정값 오염 확인됨 2026-12-11)

### 2. 테스트 매개변수 구성

- 기본 10회 (`-Runs 10`), 유휴 60초 (`-IdleSeconds 60`)

## 성능 테스트 실행

```powershell
cargo build --workspace --release
pwsh -NoProfile -File tools/measure-startup.ps1
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario navigate,column,split,split-drag -Runs 10"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario idle -IdleSeconds 60
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario split-idle -IdleSeconds 60
pwsh -NoProfile -File tools/measure-ops.ps1
```

- 결과 CSV: `%LOCALAPPDATA%\Winder\verify\folder-runs.csv` 등, 스크립트가 `통과` · `실패` 판정 줄 출력

## 성능 최적화

- UI 단일 작업 초과는 로그 WARN `UI 메시지 처리 <메시지> (<창 클래스>)` 로 원인 메시지를 찾는다
- 알려진 경계 항목: K-U5-04 (4 pane 다시 배치 50 ~ 56 ms), 칼럼뷰 UI 최대 (build-and-test-summary 참고)
  - K-U5-04 는 v1.0.1 에서 완화: 경계 끌기 · 레이아웃 전환 중 활성 pane 만 즉시 배치, 나머지 pane 은 분할 작업 대기열의 `Resize` 작업 1개로 묶어 마지막 크기로 배치

## 측정 기록

| 버전 | 시나리오 (release, 각 20회) | `ui_max_ms` 중앙값 | 비고 |
| --- | --- | ---: | --- |
| v1.0.0 | `split-drag` | 28.4 | 기준 |
| v1.0.1 | `split-drag` | 8.8 | 비활성 pane 배치 미룸 |
| v1.0.0 | `split` | 33.7 | 기준 |
| v1.0.1 | `split` | 25.8 | 레이아웃 전환에도 같은 방식 적용 |

- v1.0.1: 부하 측정에서 50 ms 초과 UI 단일 작업 없음 (NFR-03 충족)
