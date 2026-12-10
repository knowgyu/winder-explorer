# 기술 스택 결정 - U3 file-operations

- 출처: 계획 `aidlc-docs/construction/plans/file-operations-nfr-requirements-plan.md` Q1 ~ Q7 (모두 A) · AI 판단 항목
- 기준 = U1 `foundation/nfr-requirements/tech-stack-decisions.md` + U2 `navigation/nfr-requirements/tech-stack-decisions.md`. 이 문서는 U2 대비 변경분만 적음 (적지 않은 항목은 U1 · U2 그대로)

## 1. 변경 없음 (U1 · U2 그대로)

| 항목 | 내용 |
| --- | --- |
| 언어 · 툴체인 · 대상 | Rust edition 2024, 1.95.0 고정, `x86_64-pc-windows-msvc` |
| 의존성 crate | `windows` `=0.101.0`, `windows-core` `=0.101.0`, (dev) `proptest` 1.12 (`winder-core` · `winder-ui`). **새 crate 없음** (AI 판단 항목, requirements 6절 · CLAUDE.md 2절: 새 crate 는 사용자 승인 후에만) |
| 빌드 설정 · 품질 도구 · CI | U1 그대로 (release 설정, rustfmt, clippy `-D warnings`, `unsafe` 경계, GitHub Actions → `tools/check.ps1`) |
| 비동기 · UI 프레임워크 | 쓰지 않음. U3 추가 = 조작별 전용 STA 스레드 (표준 라이브러리 스레드 + COM 초기화, BR-O-33) |

## 2. `windows` feature 추가 · 사용 API (Code Generation 에서 확정)

새 다운로드 없음 (같은 `windows` crate 의 feature 만 켬). 모두 공개 문서화 API, 최소 지원 OS ≤ 22621 (NFR-12), 로컬 셸 · COM 호출만 (외부 통신 없음, NFR-13)

| crate | 추가 feature (예상) | 용도 |
| --- | --- | --- |
| `winder-ui` | `Win32_System_DataExchange` | 클립보드 변경 알림 (`AddClipboardFormatListener` · `WM_CLIPBOARDUPDATE`), 형식 조회 (`IsClipboardFormatAvailable`), 셸 클립보드 형식 등록 (`RegisterClipboardFormatW`) |
| `winder-shell` · `winder-ui` | `Win32_System_Memory` (필요 시) | "Preferred DropEffect" 값의 전역 메모리 (`GlobalAlloc`) |
| 나머지 | 기존 `Win32_UI_Shell` · `Win32_System_Ole` · `Win32_System_Com` · `Win32_UI_Shell_Common` 범위 (추가 없음 예상) | 아래 표의 셸 · OLE API |

| 기능 | API | 위치 (crate · 스레드) | 근거 |
| --- | --- | --- | --- |
| 복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더 | `IFileOperation` (`SetOperationFlags`, `CopyItems` · `MoveItems` · `DeleteItems` · `RenameItem` · `NewItem`, `PerformOperations`, `GetAnyOperationsAborted`), 진행 알림 `IFileOperationProgressSink` (`PostCopyItem` · `PostMoveItem` · `PostNewItem` · `PostRenameItem` · `PostDeleteItem`, `#[implement]` + `guard_callback`) | shell · 조작별 전용 STA 스레드 | BR-O-03 · 05 · 33 · 36, NFR-11 |
| 플래그 | `FOF_ALLOWUNDO` · `FOFX_ADDUNDORECORD` · `FOFX_RECYCLEONDELETE` · `FOF_WANTNUKEWARNING` · `FOF_RENAMEONCOLLISION` (새 폴더만) · `FOF_NOCONFIRMATION` (휴지통 + 확인 설정 꺼짐만), core `flags_for` 결과를 변환 | shell | BR-O-05 ~ 07 |
| 휴지통 삭제 확인 설정 | `SHGetSetSettings` (`SSF_NOCONFIRMRECYCLE` 읽기만) | shell · 조작 스레드 (조작마다) | BR-O-11 |
| 클립보드 쓰기 | `SHCreateDataObject` (셸 항목 목록 · 파일 경로 형식) + "Preferred DropEffect" `SetData`, `OleSetClipboard` · `OleFlushClipboard` (종료 때) | ui · UI 스레드 (NFR-03 클립보드 행, 넘으면 클립보드 전용 STA 스레드) | BR-O-08, Q1-A |
| 붙여넣기 · 드롭 위임 | `OleGetClipboard` → 대상 폴더 `IShellFolder::GetUIObjectOf(IDropTarget)` → `DragEnter` · `Drop` (붙여넣기), 드롭 대상 = 같은 `IDropTarget` 에 `DragEnter` · `DragOver` · `DragLeave` · `Drop` 전달 | 붙여넣기 = shell · 조작 스레드, 드롭 = ui · UI 스레드 (OLE 규약, NFR-03 예외 확장) | BR-O-09 · 31, Q7-A |
| 드롭 대상 등록 · 드래그 시작 | `RegisterDragDrop` · `RevokeDragDrop` (Winder 화면 창), `IDropTarget` 구현 (`#[implement]`), 드래그 시작 `SHDoDragDrop` (드래그 이미지 = 셸) | ui · UI 스레드 | BR-O-30 · 32 |
| 셸 메뉴 (Winder 화면) | `IShellFolder::GetUIObjectOf(IContextMenu)` · `CreateViewObject` (빈 공간), `IContextMenu2` · `IContextMenu3` (하위 메뉴 메시지), `QueryContextMenu` (`CMF_EXTENDEDVERBS` = Shift), `GetCommandString` (`GCS_VERBW`, 앱 처리 동사 판별), `InvokeCommand` | ui · UI 스레드 (NFR-03 예외, 생성 전 대기 커서, `guard`) | BR-O-24 ~ 27 |
| 속성 | `SHMultiFileProperties` (여러 항목), 단일 = 셸 동사 `properties` (C-11 `show_properties`) | ui · UI 스레드 (창 표시는 셸이 별도 스레드) | BR-O-28 |
| 기본 보기 연동 | `IFolderView2` (`Items` · `GetSelection` · `SelectItem` (`SVSI_SELECT` · `SVSI_EDIT` · `SVSI_ENSUREVISIBLE`)), 가속키 전달 `IShellView::TranslateAccelerator` (Ctrl+Z · Y 전달), 폴더 열기 동사 가로채기 확인 대상 = U2 셸 보기 호스트 콜백 (`ICommDlgBrowser`) 범위 | ui · UI 스레드 | BR-O-14 · 17 · 20 · 27 |
| 프로세스 참조 (창 닫기 중 작업) | `SHSetInstanceExplorer` 로 프로세스 참조 객체 (`IUnknown` 구현, 참조 수 변화 → `ShellRefsChanged`) 등록, `SHGetInstanceExplorer` 는 셸이 사용 | ui · UI 스레드 | BR-O-37 · 38, Q4-A |
| 폴더 능력 (`FolderCaps`) | `IShellItem::GetAttributes` (`SFGAO_FILESYSTEM` · `SFGAO_DROPTARGET`) | shell · 작업 스레드 (pane 작업) | BR-O-10 · 17 |

## 3. 측정 도구

| 도구 | 내용 | 기준 |
| --- | --- | --- |
| U3 조작 측정 모드 | U2 `--measure-folder` 구조에 시나리오 추가 (`clipboard`, `longcopy`, `concurrent`, `drag`, `closewait`) 또는 `tools/measure-ops.ps1` 신설. Code Generation 에서 하나로 결정. 시험 파일 생성 · 삭제는 `%TEMP%\winder-measure\`, 디스크 여유 부족 시 종료 코드 2 | release 판정 |
| 탐색기 비교 (기록) | 같은 복사를 탐색기로 실행해 걸린 시간 기록 (`longcopy`). 판정 아님 (Q2-A) | 기록만 |
| 조작 스레드 수 · 메모리 | 프로세스 스레드 수 (`CreateToolhelp32Snapshot` 또는 성능 카운터) · `PrivateWorkingSetSize` (U1 방식) | `concurrent` · `closewait` |
| UI 감시 · 응답 확인 | U1 LC-06 · `ResponsivenessProbe` 그대로 | NFR-03 |
| 수동 확인 목록 | U3 verification-report: M-06 · M-08 · M-09 · 건수 (Q5-A), 일부 실패 · 취소 (Q6-A), 숨김 프로세스 격리, DPI · 내레이터 | FR-03, NFR-07 · 11 · 15 |

## 4. 검사 도구 변경

| 위치 | 추가 검사 | 근거 |
| --- | --- | --- |
| `tools/check.ps1` 소스 검사 | 파일 복사 · 이동 · 삭제 API 금지: `CopyFile*` · `MoveFile*` · `DeleteFile*` · `RemoveDirectory*` · `SHFileOperation*` · `std::fs::copy` · `std::fs::rename` · `std::fs::remove_*`. 허용 = 로그 모듈 (C-20) · 이후 설정 · 세션 파일 모듈 (C-19) | AC-04-5, BR-O-03, NFR-11 |
| `tools/check.ps1` 소스 검사 | `IFileOperation` 생성 · `PerformOperations` 는 `winder-shell` 파일 조작 모듈에서만 (`winder-ui` · `winder-app` 0건) | BR-O-33, NFR-03 |
| `tools/check.ps1` 소스 검사 | U1 · U2 규칙 유지 (네트워크 API · HKLM · 키보드 훅 · 레지스트리 쓰기 위치 · 작업 스레드 모듈) | NFR-13 |
| `cargo test` | 키 표 맥락별 중복 없음 (U3 추가분), `View` 맥락 파일 조작 키 미포함, `undo_route` 표 전수, 문자열 표 전수 | BR-O-20 · 39 · 40 |
| CI | 변경 없음 (`check.ps1` 이 위 검사 포함). 성능 측정은 CI 밖 | U2 Q9-A |

## 5. PBT 설정 (PBT-09 준수 확인)

| PBT-09 요구 | 충족 방법 | 판정 |
| --- | --- | --- |
| 주 언어에 맞는 프레임워크 선택 · 설정 | `proptest` 1.12 (U1 Q2-A), U3 도 같은 설정 | 준수 |
| 도메인 타입용 사용자 정의 생성기 | `crates/winder-core/tests/common/mod.rs` 에 추가: 조작 종류 (`FileOpKind`, 이름 바꾸기 새 이름 포함) × 휴지통 확인 설정, 이름 문자열 (금지 문자 · 제어 문자 · 한글 · 공백 · 마침표 비율 조절), 선택 수 · 클립보드 · `FolderCaps` 조합, 조작 · 이동 · 셸 참조 · 닫기 명령 순서 (모르는 key 의 끝 · 늦은 완료 포함). `BoxedStrategy` (debug 스택 한도) | 준수 |
| 실패 사례 자동 축소 | 축소 기본값 유지 | 준수 |
| seed 기반 재현 | 실패 seed = `proptest-regressions/<파일>.txt` (U1 설정), 저장소 커밋, CI 로그에 축소 입력 · seed 출력 | 준수 |
| 기존 시험 실행기와 통합 | `cargo test --workspace` (CI · `check.ps1` 포함). 속성 시험 파일 = `tests/<주제>_prop.rs` (PBT-10) | 준수 |

- 속성 위치: P-01 ~ P-05 = 모두 `winder-core` 시험 (순수 함수 · `reduce` 수준). 새 dev-dependency 위치 확대 없음
- 사례 수: 기본 256 (`PROPTEST_CASES` 로 변경 가능)
- PBT-09 판정: 준수 (차단 사항 없음)

## 6. 쓰지 않기로 한 선택지

| 선택지 | 제외 사유 |
| --- | --- |
| `SHFileOperation` | 실행 취소 합류 · 진행 알림이 `IFileOperation` 보다 약함, AC-04-5 는 `IFileOperation` 경유 요구 |
| 붙여넣기를 `IFileOperation::CopyItems` 로 직접 | 메일 첨부 같은 가상 파일 · 잘라내기 후 처리 규약을 놓침 → 대상 폴더 셸 드롭 처리 위임 (BR-O-09) |
| Winder 효과 계산 드롭 | 오른쪽 드래그 메뉴 · 가상 파일을 놓침 (설계 FD Q7-C) |
| 드롭 처리 준비를 작업 스레드에서 | OLE 객체 스레드 제약 · 전달 비용 (Q7-B) |
| 실제 키 입력 자동화 스크립트 (실행 취소 실측) | 전경 창 포커스 경합으로 결과 흔들림 (Q5-B) |
| 동시 조작 상한 · 대기열 | 사용 빈도 대비 복잡도, 탐색기 · 기본 보기도 상한 없음 (Q3-B · C) |
| 새 crate (클립보드 · 드래그 래퍼 등) | `windows` 로 같은 API 직접 사용 가능, 의존성 최소 원칙 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:29:48Z | 작성 | file-operations-nfr-requirements-plan.md Q1 ~ Q7 답변 (모두 A) · AI 판단 항목 |
