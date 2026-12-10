# Build and Test 요약 (build-and-test-summary)

- 작성 2026-12-11, 사용자 일괄 위임 (2026-12-10T14:48:49Z) 에 따라 추천값으로 진행
- 자동 항목은 모두 실행, 사람 · 승인이 필요한 항목은 `e2e-test-instructions.md` 목록으로 남김

## 빌드 상태 (Build Status)

| 항목 | 결과 |
| --- | --- |
| 빌드 도구 | cargo (Rust 1.95.0 고정), workspace 4 crate |
| debug · release 빌드 | 성공, 경고 0 (clippy `-D warnings`) |
| 산출물 | `target\release\winder.exe` (portable 단일 exe) |

## 테스트 실행 요약 (Test Execution Summary)

### 단위 테스트

| 항목 | 결과 |
| --- | --- |
| `tools/check.ps1` | 통과, 726 통과 · 0 실패 · 4 무시 |
| 속성 시험 1024 사례 | 통과 (`settings_prop` 4, `split_prop` 3, U1 ~ U4 속성 시험 포함) |
| `--ignored` 4개 | 통과 (2026-12-10, U4 C25) |

### 통합 테스트

| 항목 | 결과 |
| --- | --- |
| `--verify safe` (TV-01 ~ 08) | 알려진 V-1 (TV-03 SurfaceMenu 열림 확인 검증기) 외 자동 항목 통과 (U4 · U5 실행) |
| U5 → U6 레이아웃 세션 저장 · 강제 종료 · `--restore` | 통과 (4분할 · 비율 복원) |
| U6 정상 종료 = 세션 삭제 · `last` 기록 | 통과 (10/10) |

### 성능 테스트 (release, 이 PC)

| NFR | 결과 | 판정 |
| --- | --- | --- |
| NFR-01 첫 프레임 | 중앙값 122.0 ms | 통과 |
| NFR-02 1만 항목 | 첫 화면 105.8 ms | 통과 |
| NFR-03 레이아웃 전환 | 첫 프레임 77.9, 새 pane 199.3 ms | 통과 |
| NFR-03 UI 단일 작업 | split 52.4, 칼럼뷰 59.0 ms | 실패 (경계, K-U5-04 · 05, 무응답 0) |
| NFR-04 메모리 | 1분할 8.6 MB, 4분할 10.5 MB | 통과 |
| NFR-05 칼럼뷰 다음 열 | 3.1 ms | 통과 |
| NFR-06 pane 격리 (주입) | 다른 pane UI 49.2 ms | 통과 |
| NFR-09 세션 저장 | 시작 포함 2137 ~ 2159 ms | 통과 |

### 추가 테스트

| 항목 | 결과 |
| --- | --- |
| E2E · 사용자 확인 (E-01 ~ 15) | 미실행 (사람 필요), `e2e-test-instructions.md` |
| TV-07 · 실제 네트워크 격리 (A-01 · 02) | 미실행 (승인 필요) |
| 보안 | Security Baseline 확장 opt-out (Requirements Analysis), 새 외부 통신 없음 |
| 계약 (contract) | 해당 없음 (서비스 · API 없음) |

## 알려진 항목 (Build and Test 이후)

| ID | 내용 | 중요도 |
| --- | --- | --- |
| K-U5-04 · 05 | UI 단일 작업 50 ~ 59 ms (4 pane 배치, 칼럼뷰 전환). 무응답 0, 감시 경고 없음 | 중간 |
| K-U4-09 | 칼럼뷰 자동 갱신 10회 중 1회 마지막 변경 누락 | 중간 |
| K-U4-01 | 숨긴 항목 흐리게 표시 미구현 | 낮음 |
| K-U5-01 ~ 03 | 응답 없는 네트워크 위치 pane 의 생성 · 이동 대기 | 낮음 (A-02 로 확인) |
| K-U6-01 ~ 03 | 키 상자 글자 입력, 비율 자릿수 표시, 전파 방식 | 낮음 |
| V-1 | TV-03 검증기 SurfaceMenu 열림 확인 | 낮음 (검증기) |

## 전체 상태 (Overall Status)

- 빌드: 성공
- 자동 시험: 모두 통과
- 성능: UI 단일 작업 경계 초과 2건 외 통과
- 배포 준비: 자동 항목 기준 가능. 게시 전 e2e 중요 항목 (E-01 IME · E-04 DPI · E-14 복원) 확인 권장

## 다음 단계 (Next Steps)

- 실행 계획의 Operations EXECUTE stage = Deployment Pipeline (완료, 일괄 위임). 그 밖 6개 SKIP → workflow 완료
- 배포 = 저장소 소유자가 e2e 확인 뒤 버전 태그 push (`aidlc-docs/operations/deployment-pipeline/cd-config.md`)
