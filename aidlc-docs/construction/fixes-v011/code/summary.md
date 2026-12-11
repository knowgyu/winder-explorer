# U7 fixes-v011 - 코드 요약 · 검증

## 변경 파일

| 파일 | 변경 | 요구사항 |
|---|---|---|
| `crates/winder-shell/src/shell_tasks.rs` | `delegate_target` · `is_delegate_root` 추가, `enumerate_with` 가 대리 항목 아래 폴더를 실제 PIDL 로 바꿔 열거 | FR-30 |
| `crates/winder-shell/tests/quick_access.rs` (신규) | 빠른 액세스 항목 → 자식 → 손자 경로 확인, 대리 루트 판정 | AC-41-1 · 2, NFR-22 |
| `crates/winder-ui/src/win/mod.rs` | `RESIZE_REDRAW` 클래스 스타일, 오른쪽 패널에 적용 | FR-31 |
| `crates/winder-ui/src/win/app.rs` | 명령 모음 · 배너 · 상태 표시줄 · pane 상태 띠에 `RESIZE_REDRAW`, 배치 끝에 주 창 다시 그리기, 머리 줄 계산을 `header_slots` 로 | FR-31 |
| `crates/winder-ui/src/win/address.rs`, `search_box.rs` | `RESIZE_REDRAW` | FR-31 |
| `crates/winder-ui/src/layout.rs`, `tests/layout.rs` | `header_slots` + 시험 2개 | AC-42-1 · 2 |
| `tools/publish-public.ps1` (신규) | 공개 저장소 배포 · 검사 · `-SelfTest` | FR-44 |
| `README.md`, `LICENSE` | 공개 저장소와 같은 내용으로 맞춤 (내려받기 · 개발 기록 · 라이선스 절, MIT) | BR-U7-07 |
| `.gitignore` | `tools/publish-public.local.txt` | BR-U7-08 |
| `Cargo.toml`, `Cargo.lock` | 버전 0.1.1 | Q1-A |

## 검증

| 항목 | 결과 |
|---|---|
| 수정 전 실패 확인 | `quick_access` 시험이 수정 전 코드에서 실패 (손자 경로가 자식 경로 아래가 아님), 수정 후 통과 |
| `tools/check.ps1` | 통과, 시험 730개 (1 사이클 726 + 4) |
| `publish-public.ps1 -SelfTest` | 통과 (깨끗한 폴더 0건, 오염 폴더 3건) |

## 수동 확인 (Build and Test 로 이관)

| AC | 내용 | 사유 |
|---|---|---|
| AC-41-4 | 칼럼뷰 · 주소창 · 사이드바 같은 폴더 | 원격 상태라 화면 조작 불가 (2026-12-11) |
| AC-42-3 | 창 가장자리 · pane 경계 끌기 중 주소창 모양 | 같음 |
