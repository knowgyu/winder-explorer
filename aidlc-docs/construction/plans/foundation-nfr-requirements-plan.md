# NFR Requirements 계획 - U1 foundation

## 1. 입력

- `aidlc-docs/construction/foundation/functional-design/` (4개 파일)
- `aidlc-docs/inception/requirements/requirements.md` (NFR-01 ~ NFR-17)
- `aidlc-docs/inception/application-design/unit-of-work.md` (U1 범위)
- 환경: Rust 1.95.0 stable, x86_64-pc-windows-msvc, Windows 11 build 26300, 논리 코어 16

## 2. U1 해당 NFR (초안)

| NFR | U1 해당 여부 | U1 에서 다루는 범위 |
| --- | --- | --- |
| NFR-01 창 표시 300ms | 해당 | TV-04 측정 |
| NFR-02 1만 항목 표시 | 일부 | TV-05 칼럼뷰 시험 패널 (첫 화면 · 전체 열거 시간 기록) |
| NFR-03 UI 스레드 50ms | 해당 | 작업 스레드 기반 (TaskRunner), TV-05 측정 |
| NFR-04 메모리 100MB | 해당 | TV-04 측정 |
| NFR-05 칼럼뷰 200ms | 이후 unit | U4 (U1 은 1개 열만) |
| NFR-06 느린 경로 격리 | 일부 | 300ms 대기 표시 · 취소 토큰 기반, 완성은 U2 |
| NFR-07 프로세스 격리 | 해당 | 창마다 새 프로세스 (Win+E 포함) |
| NFR-08 셸 확장 오류 방어 | 해당 | 오류 경계 (BR-F-10 ~ 16), TV-03 |
| NFR-09 세션 2초 저장 | 이후 unit | U6 |
| NFR-10 오류 로그 | 해당 | Logger 완성 |
| NFR-11 데이터 안전 | 일부 | 휴지통 삭제 · 복원 (`IFileOperation`) |
| NFR-12 지원 OS | 해당 | 시작 시 build 확인 |
| NFR-13 권한 · 시스템 영향 | 해당 | asInvoker 매니페스트, HKCU 만, 네트워크 통신 없음 |
| NFR-14 Win+E 원복 | 해당 | 연결 엔진 · 왕복 PBT |
| NFR-15 DPI v2 | 해당 | 매니페스트 + DPI 변경 처리 |
| NFR-16 portable exe | 해당 | 단일 exe 빌드 설정 |
| NFR-17 테스트 | 해당 | 단위 테스트 · PBT 프레임워크 |

## 3. 실행 체크리스트

- [x] Step 1: Functional Design 분석 (U1 해당 NFR 식별, 위 2절)
- [x] Step 2: 질문 답변 수집 (4절)
- [x] Step 3: 답변 모호성 검토, 필요 시 후속 질문
- [x] Step 4: `aidlc-docs/construction/foundation/nfr-requirements/nfr-requirements.md` 작성 (U1 NFR 별 측정 방법 · 합격 기준)
- [x] Step 5: `aidlc-docs/construction/foundation/nfr-requirements/tech-stack-decisions.md` 작성 (crate · 빌드 설정 · 근거)
- [x] Step 6: PBT-09 준수 확인 (프레임워크 선택 · 축소 · seed 재현)

## 4. 질문

- 각 질문의 `[Answer]:` 뒤에 선택지 문자 기입. 추천 = (추천) 표시. 전부 추천대로면 "추천대로" 한 마디도 가능
- crate 추가는 이 답변으로 사전 승인 (CLAUDE.md "패키지 추가는 사람에게 먼저 질문"). 여기 없는 crate 는 이후에도 따로 질문

### Q1. Windows API 바인딩 crate

COM (`IExplorerBrowser`, `IFileOperation` 등) · Direct2D · DirectWrite 를 써야 함

A) `windows` (Microsoft 공식, COM 인터페이스 래퍼 포함, 필요한 feature 만 켜서 빌드 시간 · 크기 억제) (추천)
B) `windows-sys` 만 (C 함수 선언만, COM 은 vtable 직접 호출 → unsafe 코드 대폭 증가)
C) `winapi` (유지보수 중단, COM 범위 부족)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q2. 속성 기반 테스트 (PBT) 프레임워크 (PBT-09)

A) `proptest` (dev-dependency 전용, 사용자 정의 strategy · 자동 축소 · 실패 seed 파일 기록 (`proptest-regressions/`) 지원, `cargo test` 통합) (추천)
B) `quickcheck` (단순하지만 축소 · seed 재현 기능이 약함)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q3. 그 밖의 의존성 정책 (U1 범위)

U1 에 필요한 로그 · 오류 타입 · 작업 스레드 · 시각 형식은 표준 라이브러리 + Win32 로 충분

A) 최소 의존성: U1 은 `windows` + (dev) `proptest` 만. 로그 · 오류 타입 · 스레드 풀 · UTC 시각 형식은 직접 구현. TOML 처리 crate 는 U6 에서 질문 (추천)
B) 편의 crate 허용: `log` (로그 facade), `thiserror` (오류 타입), `crossbeam-channel` (작업 큐) 추가
C) 생태계 표준 적극 사용: B + `tracing`, `chrono`, `serde` 를 지금 추가
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q4. Rust 버전 고정

A) `rust-toolchain.toml` 로 1.95.0 고정, MSRV = 1.95 (빌드 재현성) (추천)
B) stable 채널 추종 (최신 stable 로 자동 갱신)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q5. release 빌드 설정 (NFR-01 · NFR-04 · NFR-16)

A) `opt-level=3`, `lto="thin"`, `codegen-units=1`, `panic="unwind"` (오류 경계 필요), CRT 정적 링크 (`+crt-static`, VC++ 재배포 패키지 없이 실행), 디버그 정보 = 별도 pdb 만 (추천)
B) A 에서 `lto="fat"` (빌드 시간 증가, 크기 · 속도 소폭 이득)
C) A 에서 `opt-level="s"` (크기 우선)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q6. 코드 품질 기준 (유지보수성)

A) `unsafe` 는 `winder-shell` 과 `winder-ui` 의 렌더 · 창 프로시저 경계에만 허용, `winder-core` · `winder-app` 은 `#![forbid(unsafe_code)]`. `cargo clippy -D warnings` · `rustfmt` 통과 필수. `unsafe` 블록마다 `// SAFETY:` 주석 (추천)
B) A 에서 clippy 경고 허용 (경고만 표시)
C) 규칙 없음
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q7. 성능 측정 기준 환경 (TV-04 · TV-05 판정)

A) 이 PC (Windows 11 build 26300, 16 논리 코어) 의 release 빌드 결과로 판정. 측정 시 다른 무거운 프로그램 종료 상태 (추천)
B) 더 낮은 사양 기준 (예: 4 코어 · HDD) 을 가정해 여유 기준 적용 (목표값의 70%)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q8. 첫 프레임 시간 (NFR-01) 측정 시작점

A) 프로세스 생성 시각 (`GetProcessTimes`) 부터 첫 `WM_PAINT` 완료 (DWM 표시) 까지. Win+E 입력부터의 시간은 TV-04 에서 화면 녹화 등으로 1회 수동 확인만 (추천)
B) `main` 진입부터 첫 프레임까지 (프로세스 로딩 시간 제외, 측정은 쉬우나 NFR-01 정의보다 짧게 잼)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q9. PBT 실행 횟수 · 재현 (PBT-08)

CI 가 없는 개인 프로젝트 (로컬 portable exe)

A) 기본 실행 = 사례 256개 (`proptest` 기본), 실패 seed 는 `proptest-regressions/` 에 자동 기록 후 저장소 보관 → 다음 실행 때 먼저 재실행. "CI" 는 Build and Test 의 로컬 검사 스크립트 (`tools/check.ps1`: fmt · clippy · test) 로 대체 (추천)
B) A + 별도 집중 실행 (사례 1만 개, 환경 변수 `PROPTEST_CASES`) 을 Build and Test 지침에 추가
C) GitHub Actions 등 실제 CI 구성 (저장소 · 원격 필요)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)

### Q10. 접근성 (사용성)

기본 보기 · 폴더 트리 (Windows 컨트롤) 는 화면 낭독기 자동 지원. 칼럼뷰 UI Automation 은 요구사항 8절에서 1차 범위 제외로 확정

A) U1 은 키보드만으로 모든 시험 기능 조작 가능 + 고대비 테마 감지 시 시스템 색 사용까지만 (추천)
B) 키보드 조작만 (고대비는 U6 에서)
X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 "추천대로", 2026-12-07T10:32:18Z)
