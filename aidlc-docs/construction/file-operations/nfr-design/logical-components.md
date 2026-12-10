# 논리 컴포넌트 - U3 file-operations

- 인프라 (서버 · 큐 서비스 · 캐시 서버) 없음. 논리 컴포넌트 = 프로세스 안의 구성 요소 (U1 · U2 와 같음)
- C-xx = application-design 컴포넌트, LC-xx = NFR 설계용 논리 컴포넌트. LC-01 ~ 14 = U1, LC-15 ~ 23 = U2, 이 문서 = LC-24 ~ 33 신설 + U1 · U2 LC 연동 변경
- 출처: `nfr-design-patterns.md`, 계획 `plans/file-operations-nfr-design-plan.md` Q1 ~ Q6 (모두 A)

## 1. 목록 (신설)

| LC | 이름 | 소속 (C-xx · crate) | 책임 | 스레드 |
| --- | --- | --- | --- | --- |
| LC-24 | FileOpRunner | C-13 FileOperations · `winder-shell` (`check:fileop-module` + `check:worker-module`) | 조작마다 STA 스레드 생성 → `flags_for` 결과로 `IFileOperation` 준비 (부모 창 = 주 창, 닫는 중이면 확인 결과에 따라 부모 없음) → 실행 (붙여넣기 = 대상 폴더 셸 드롭 처리에 클립보드 데이터 전달) → `GetAnyOperationsAborted` → 결과 (`Done` · `Recycled` · `Cancelled` · `Failed`) 를 LC-04 로 → COM 해제 → 종료. 휴지통 확인 설정은 조작마다 읽음 | 조작별 전용 STA 스레드 |
| LC-25 | OpProgressSink | C-13 · `winder-shell` | 조작 1건당 1개. `Post*Item` 의 새 항목 (`created`) · 휴지통 항목 (`RecycledRecord`, U1) 수집만. 진입점 = 오류 경계, 패닉 · 오류 시 `S_OK` + Warn (조작 계속) | 그 조작 스레드 |
| LC-26 | ProcessKeepAlive | C-21 MainWindow · `winder-ui` (등록 · 참조 수) + `winder-core` (닫기 판정) | 첫 프레임 뒤 프로세스 참조 객체 (원자적 참조 수) 를 셸에 등록. 참조 수 변화 → UI 스레드 메시지 → `ShellRefsChanged`. 닫는 중 판정 (`reduce`): 모두 0 → 500ms 확인 타이머 → 그때도 0 이면 클립보드 확정 후 종료. 셸 참조만 30분 → Warn 1회 | 참조 수 = 아무 스레드 (원자적), 판정 = UI 스레드 |
| LC-27 | ClipboardBridge | C-13 · `winder-ui` | 복사 · 잘라내기 = 셸 데이터 객체 + "Preferred DropEffect" → 클립보드 쓰기. 클립보드 변경 알림 등록 (첫 프레임 뒤) → 형식 존재만 조회 → `ClipboardChanged`. 조건부: 측정에서 50ms 초과 시 클립보드 전용 STA 스레드 (메시지 루프, 지연 생성, 프로세스 끝까지) 로 쓰기 이동. 종료 직전 클립보드 확정 | UI 스레드 (조건부 = 클립보드 스레드) |
| LC-28 | SurfaceDropTarget | C-15 DragDrop · `winder-ui` (등록 · 위임) + `winder-core` (`drop_allowed`) | Winder 화면 창마다 드롭 대상 1개 등록 (U3 = breadcrumb 구간 · 트리 기본 기능 없을 때). 좌표 → `DropSite` → 대상 폴더, `drop_allowed(location, drives)` 거짓 (UNC · `Remote` · `Unknown`) 이면 "효과 없음". 허용 대상은 들어올 때 셸 드롭 처리 1회 얻어 들어옴 · 이동 · 떠남 · 놓기 위임, 떠남 · 놓기 때 해제. 구간 강조. 놓기 (O24 결함 D-2): 왼쪽 단추 · Windows 효과 복사 · 이동 · 셸 항목 목록이 모두 파일 시스템 항목이면 셸 드롭 처리에는 떠남만 보내고 `FileOpRequested(Copy · Move)` 를 우편함으로 넘김 (LC-24 조작 스레드), 그 밖은 셸에 놓기 위임 | UI 스레드 (OLE 규약) |
| LC-29 | DragStarter | C-15 · `winder-ui` | Winder 화면 항목 끌기 → 셸 데이터 객체 + `SHDoDragDrop`, 결과 효과 로그만 | UI 스레드 (모달 드래그 루프) |
| LC-30 | SurfaceMenu | C-14 ContextMenuHost · `winder-ui` | Winder 화면 항목 · 빈 공간 메뉴: 대기 커서 → 메뉴 생성 (Shift = 확장 동사) → 표시 → 선택 동사 이름 확인 → 앱 처리 동사면 `MenuAppVerb`, 아니면 셸 실행. 하위 메뉴 그리기 메시지는 주 창 메시지 처리에서 전달. 오류 = 메뉴 닫힘 + Warn | UI 스레드 (NFR-03 예외) |
| LC-31 | UndoRouter | C-09 UndoJournal · `winder-core` (`undo_route`, `UndoMethod` 상수) + `winder-ui` (전달) | 포커스 영역 → 경로 (`NativeView` · `ForwardToView` · `TextEdit` · `NonViewSurface`). `NonViewSurface` = `UndoMethod` 에 따라 셸 명령 호출 또는 LC-32 전달 (U3 확인 결과로 상수 확정) | UI 스레드 |
| LC-32 | HiddenUndoView | C-23 ExplorerBrowserHost · `winder-ui` | 창당 숨긴 기본 보기 1개. 기본 보기가 아닌 화면의 Ctrl+Z 가 셸 명령 직접 호출로 안 될 때 처음 생성 (지연), 그 화면의 현재 폴더로 이동해 둠, 가속키 전달, 창 닫을 때 해제. 생성 · 메모리 증가량 로그 | UI 스레드 |
| LC-33 | OpsMetrics | C-33 AppHost · `winder-app` (`--measure-ops`, CSV) + `winder-ui` (`OpsObserver` 연결점) + `tools/measure-ops.ps1` | 측정 모드에서만 관찰자 연결. 시나리오 `clipboard` · `longcopy` · `concurrent` · `drag` · `closewait`. LC-20 의 CSV · 관찰 구조 공유. 스크립트 = 시험 파일 생성 (디스크 여유 확인) · 탐색기 비교 복사 (기록) · 프로세스 종료 시각 · 스레드 수 · 10회 집계 · 종료 코드 | UI 스레드 (관찰), 스크립트 = 외부 |

### LC-33 측정 지점

| 지점 | 기록 내용 | 쓰는 NFR |
| --- | --- | --- |
| `clip_set` | 복사 · 잘라내기 처리 UI 스레드 시간 (QPC) | NFR-03 클립보드 |
| `clip_notify` | 변경 알림 처리 UI 스레드 시간 | NFR-03 클립보드 |
| `op_submit` · `op_done` | 조작 제출 · 결과 도착 시각, 결과 · 항목 수 | NFR-03 긴 조작 (기록) |
| `progress_shown` | 진행률 창이 처음 보인 시각 (창 생성 감시) | 기록 |
| `op_threads` | 조작 스레드 수 (시작 전 · 최대 · 끝난 뒤) | NFR-03 동시 |
| `ui_max` · `probe_max` | LC-06 최대 처리 시간, `ResponsivenessProbe` 최장 무응답 | NFR-03 |
| `pws` | 개인 작업 집합 (시작 · 최대 · 끝) | NFR-04 (2), 숨김 (기록) |
| `close_req` · `last_op_end` · `exit` | 닫기 요청, 마지막 작업 끝 (조작 0 · 셸 참조 0), 프로세스 종료 (스크립트가 기록) | NFR-04 · 07 숨김 (종료 ≤ 2s) |

## 2. 상호작용 흐름

```text
[조작 실행] (설계 Q1-A)
reduce(FileOpRequested) -> active.winder += Op(n) -> Effect::SubmitTask(Op(n), FileOp(req))
UI: SubmitTask(Op) -> LC-24 spawn thread (not the LC-02 pool)
Op thread: CoInitialize(STA) -> flags = flags_for(kind, read_confirm()) -> IFileOperation
           + Advise(LC-25 sink) -> PerformOperations (Windows dialogs) -> aborted?
           -> Mailbox(TaskFinished(Op(n), outcome)) -> CoUninitialize -> thread ends
LC-25 sink: Post*Item -> push created ; panic/error -> S_OK + Warn
reduce(TaskFinished(Op(n))) -> active.winder -= Op(n) -> SelectItems | banner | exit check

[창 닫기 중 작업] (설계 Q2-A)
first frame + delay -> register ProcessRef with shell
ProcessRef AddRef/Release (any thread) -> PostMessage(WM_APP_REFS, n) -> ShellRefsChanged(n)
CloseRequested -> active empty && refs == 0 ? exit : Closing + HideWindow
Closing && all zero -> Effect::ScheduleExitCheck(500ms)
ExitCheckDue -> still all zero ? FlushClipboard + ExitWhenIdle : keep waiting
Closing && refs > 0 && winder == 0 for 30 min -> Warn once

[클립보드] (AI 판단, 조건부 스레드)
ClipboardRequested -> SetClipboard -> LC-27: SHCreateDataObject + DropEffect -> OleSetClipboard
WM_CLIPBOARDUPDATE -> format check only -> ClipboardChanged{ has_files }

[드롭] (설계 Q3-A)
DragEnter/Over(pt) -> site = resolver(pt) -> loc
  !drop_allowed(loc, drives) -> effect NONE (no shell call)
  site changed -> old.DragLeave + release ; new = GetUIObjectOf(IDropTarget) once -> DragEnter
  DragOver -> cached target -> Windows effect
Drop -> cached.Drop -> release ; highlight off

[실행 취소 경로] (설계 Q4-A)
UndoRequested(a, ctx) -> undo_route(ctx, pane)
  ForwardToView(p) -> default view TranslateAccelerator(Ctrl+Z | Ctrl+Y)
  NonViewSurface -> UndoMethod:
    ShellCommand -> public shell call
    HiddenView   -> LC-32 exists ? reuse : create (lazy) -> browse to surface folder -> TranslateAccelerator
    AppJournal   -> not built (needs user re-approval, FR-03)

[측정] (설계 Q5-A)
--measure-ops <scenario> -> OpsObserver -> scenario -> LC-33 points -> CSV line -> close
tools/measure-ops.ps1 -> prepare files (disk check) -> run 10x -> median -> exit code 0/1/2
```

## 3. 공유 자원 · 동기화

| 자원 | 보호 방식 | 잠금 보유 시간 |
| --- | --- | --- |
| 조작 요청 · 결과 | 요청은 값으로 조작 스레드에 이동, 결과는 LC-04 우편함 → UI 스레드 상태에만 반영 (잠금 없음) | - |
| `IFileOperation` · 진행 알림 | 그 조작 스레드 전용 (STA, 스레드 간 이동 없음) | - |
| 프로세스 참조 수 | 원자적 정수, 변화는 메시지로만 UI 에 전달 | - |
| 클립보드 데이터 객체 | 쓰는 스레드 (UI 또는 조건부 클립보드 스레드) 소유, 다른 스레드는 형식 조회만 | - |
| 드롭 대상 · 숨긴 기본 보기 · 메뉴 | UI 스레드 전용 | - |
| 붙여넣기용 클립보드 데이터 | 조작 스레드가 `OleGetClipboard` 로 자기 스레드에서 얻음 (UI 스레드 객체를 넘기지 않음) | - |
| U1 · U2 자원 | U1 · U2 3절 그대로 | 같음 |

## 4. 설정값 (상수, U6 에서 설정 파일 노출 여부 결정)

| 상수 | 값 | 근거 |
| --- | --- | --- |
| `OP_CONCURRENCY_WARN` | 8건 | BR-O-33, NFR Q3-A |
| `EXIT_IDLE_CONFIRM` | 500ms | 설계 Q2-A (종료 ≤ 2s 안) |
| `SHELL_REF_WARN_AFTER` | 30분 | NFR Q4-A |
| `CLIPBOARD_THREAD_TRIGGER` | UI 스레드 복사 1회 > 50ms (1만 항목, Code Generation 실측) | NFR Q1-A |
| `UndoMethod` | U3 Code Generation 확인 결과 (`ShellCommand` · `HiddenView` · `AppJournal` 미구현) | 설계 Q4-A, BR-O-22 |

## 5. U1 · U2 논리 컴포넌트 연동 변경

| 기존 LC | 변경 |
| --- | --- |
| LC-01 TaskQueue | `Op(n)` 작업은 큐에 들어가지 않고 LC-24 가 바로 스레드 생성 (BR-F-38 변경 반영). 보기 작업 규칙 그대로 |
| LC-02 WorkerPool | 변경 없음 (조작은 풀 밖). U2 `Describe` 작업 결과에 `FolderCaps` 추가 |
| LC-03 WorkerSupervisor | 조작 스레드는 감시 대상 아님 (막힘 교체 없음) |
| LC-04 ResultMailbox | 조작 결과 · 참조 수 변화 메시지 (`WM_APP_REFS`) 추가 |
| LC-05 ErrorBoundary | 새 진입점: 진행 알림 (성공 반환형), 드롭 대상, 클립보드 알림, Winder 화면 메뉴 |
| LC-06 UiWatchdog | 변경 없음, LC-33 `ui_max` 에 사용. 드래그 모달 루프 안 메시지도 감시 |
| LC-08 StartupSequencer | 첫 프레임 뒤 지연 단계에 추가: 프로세스 참조 등록 (LC-26), 클립보드 알림 등록 (LC-27) |
| LC-12 Metrics · LC-20 FolderMetrics | `--measure-ops` (LC-33) 추가, CSV · 관찰 구조 공유. `--measure-folder` 는 그대로 |
| LC-22 DriveKindTable | LC-28 `drop_allowed` 가 읽기 (변경 없음) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:35:40Z | 작성 (LC-24 ~ 33, 흐름 6개, U1 · U2 LC 연동 변경) | file-operations-nfr-design-plan.md Q1 ~ Q6 답변 (모두 A) · AI 판단 항목 |
| 2026-12-08T15:42:26Z | LC-28 놓기를 Winder 조작 (조작 스레드) 으로 넘김 | O24 결함 D-2 수정, 사용자 결정 A (audit 2026-12-08T15:17:44Z) |
