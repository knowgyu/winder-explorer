# 기술 스택 결정 - U5 split-view

- 출처: 계획 `aidlc-docs/construction/plans/split-view-nfr-requirements-plan.md` Q1 ~ Q4 (모두 A, 사용자 2026-12-10T12:32:47Z) · AI 판단 항목
- 기준 = U1 ~ U4 `tech-stack-decisions.md`. 이 문서는 U4 대비 변경분만 적음

## 1. 변경 없음 (U1 ~ U4 그대로)

| 항목 | 내용 |
| --- | --- |
| 언어 · 툴체인 · 대상 | Rust edition 2024, 1.95.0 고정, `x86_64-pc-windows-msvc` |
| 의존성 crate | `windows` `=0.101.0`, `windows-core` `=0.101.0`, (dev) `proptest` 1.12. **새 crate 없음** (requirements 6절 · CLAUDE.md 2절: 필요해지면 사용자에게 먼저 질문) |
| `windows` feature | 추가 없음 예상 (`Win32_UI_WindowsAndMessaging` 의 `DeferWindowPos` · `SetCapture` · 커서, `Win32_UI_Shell` 의 `IExplorerBrowser` 는 이미 켜져 있음). 필요하면 Code Generation 에서 기록 |
| 빌드 설정 · 품질 도구 · CI | U1 그대로 (rustfmt, clippy `-D warnings`, GitHub Actions → `tools/check.ps1`) |
| 비동기 · UI 프레임워크 | 쓰지 않음. 스레드 추가 없음 (pane 작업은 기존 작업 스레드 · pane key) |

## 2. 사용 API (Code Generation 에서 확정)

| 기능 | API | 위치 (crate · 스레드) | 근거 |
| --- | --- | --- | --- |
| 사각형 계산 | core 순수 함수 `compute_rects` (DIP 실수 → ui 에서 물리 픽셀) | core | BR-S-07, P-01 · 02 |
| 자식 창 묶음 배치 | `BeginDeferWindowPos` · `DeferWindowPos` · `EndDeferWindowPos` | ui · UI 스레드 | 깜박임 · 다시 그리기 횟수 감소 |
| pane 셸 보기 생성 · 해제 | `IExplorerBrowser::Initialize` · `BrowseToIDList` · `Destroy` (U2 그대로), 새 pane 은 메시지 하나에 1개씩 | ui · UI 스레드 | BR-S-09 · 10, NFR-03 |
| 경계 끌기 | `SetCapture` · `ReleaseCapture`, `WM_MOUSEMOVE` 합침 (마지막 위치만), 커서 `IDC_SIZEWE` · `IDC_SIZENS` · `IDC_SIZEALL` | ui · UI 스레드 | BR-S-05 · 06 |
| 활성 테두리 | 테마 팔레트 강조색, 고대비 = `GetSysColor(COLOR_HIGHLIGHT)`, GDI 테두리 그리기 (pane 영역 둘레) | ui · UI 스레드 | BR-S-16 |

## 3. 측정 · 검사 도구

| 도구 | 내용 | 기준 |
| --- | --- | --- |
| `--measure-folder` 분할 시나리오 | `split`, `split-drag`, `split-idle` 추가. 입력 흉내 = 분할 명령 (`SetLayout` · `ActivatePane` · `DragSplitter` · 창 크기 변경) | 설계 Q2-A · Q4-A |
| `tools/measure-folder.ps1` 확장 | 시나리오 3개 판정 (`layout_painted_ms` ≤ 100, `pane_first_item_ms` ≤ 300, `split-idle` ≤ 150 MB) | 설계 Q1-A · Q2-A |
| 오류 주입 | debug `PaneFault::HangEnumerate(pane)` (U3 `OpsFault` · U4 `PreviewFault` 방식, release 에 없음) | 설계 Q3-A, NFR-06 |
| `tools/check.ps1` | U1 ~ U4 규칙 유지, 추가 규칙 없음 | NFR-11 · 13 |
| `cargo test` | 분할 상태 예시 시험, 속성 P-01 ~ P-05, 키 표 겹침 | NFR-17 |

## 4. PBT 설정 (PBT-09 준수 확인)

| PBT-09 요구 | 충족 방법 | 판정 |
| --- | --- | --- |
| 프레임워크 선택 · 설정 | `proptest` 1.12 (U1 Q2-A) 그대로 | 준수 |
| 도메인 타입용 사용자 정의 생성기 | `crates/winder-core/tests/common/mod.rs` 에 추가: 레이아웃 종류 · 비율 · pane 영역 (0 ~ 8000 px) · DPI · 분할 명령 순서 (전환 · 활성 · 끌기 · pane 별 이동 · 뒤로 · 필터) | 준수 |
| 실패 사례 자동 축소 | 기본값 유지 | 준수 |
| seed 기반 재현 | `proptest-regressions/` 커밋 (U1 설정) | 준수 |
| 기존 시험 실행기와 통합 | `cargo test --workspace`, 파일 = `tests/split_prop.rs` (PBT-10) | 준수 |

- PBT-09 판정: 준수 (차단 사항 없음)

## 5. 쓰지 않기로 한 선택지

| 선택지 | 제외 사유 |
| --- | --- |
| 숨긴 pane 셸 보기 유지 | 메모리 · 숨은 감시 비용 (FD Q3-B) |
| 4분할도 100 MB | 셸 보기별 메모리가 폴더 · 확장에 따라 달라 오판정 위험 (Q1-B) |
| 실제 네트워크 경로만으로 격리 확인 | 매번 승인 필요, 반복 불가 (Q3-B) |
| 분할 UI 라이브러리 · 새 crate | Win32 자식 창 배치로 충분, 의존성 최소 원칙 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-10T12:32:47Z | 작성 | split-view-nfr-requirements-plan.md Q1 ~ Q4 · AI 판단 항목 |
