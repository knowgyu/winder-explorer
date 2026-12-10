# 비즈니스 로직 모델 - U3 file-operations

- 명령 처리 원칙은 U1 · U2 와 같음: 창 메시지 · COM 이벤트 · 작업 결과 → `Command` → `reduce` (core, 순수) → 새 상태 + `Effect` → 화면 반영 · 효과 실행
- 의사 코드의 `reduce(...)` = core, 그 밖 = 화면 계층 (winder-ui) 또는 파일 조작 스레드 (winder-shell)
- 기본 보기 기본 기능 (BR-O-01) 은 셸이 처리해 이 흐름에 나오지 않음. 아래는 Winder 조작만
- 규칙 번호 = business-rules.md (`BR-O-xx`), U1 = `BR-F-xx`, U2 = `BR-N-xx`

## 1. 명령 모음 버튼 → 조작 공통 (BR-O-02 ~ 06, BR-O-33 ~ 36, BR-O-41 · 42)

```text
CommandBar: 버튼 활성 = command_states(sel_count, clipboard, pane.caps)   // BR-O-42, 선택 · 클립보드 · 도착 때 갱신
CommandBar: 클릭 -> snap = active_surface.snapshot()                      // SelectionSource, 화면 중립
  잘라내기 · 복사 -> Command::ClipboardRequested(intent, snap)             // 2절
  붙여넣기       -> Command::PasteRequested(pane, surface, snap.folder)     // 2절
  삭제           -> Command::FileOpRequested{ Recycle, snap.items }         // 3절
  이름 바꾸기     -> Command::RenameRequested(snap)                          // 4절
  새 폴더        -> Command::NewFolderRequested(pane, surface, snap.folder) // 5절
  속성           -> Command::PropertiesRequested(snap.items 또는 snap.folder) // 7절

reduce(FileOpRequested(req)):
  key = Op(next_n); active.winder.insert(key)                // 상태 표시줄 작업 수 (BR-O-34)
  SubmitTask(key, FileOp(req))                               // 전용 STA 스레드, 동시 실행 (BR-O-33)

파일 조작 스레드 FileOp(req):
  flags = flags_for(req.kind, read_delete_confirm())          // BR-O-05 · 06 · 11
  시작 전 검사 실패 (원본 사라짐 · 대상 없음) -> Failed(NotStarted)
  IFileOperation (부모 = 주 창, BR-O-04) 실행 -> Windows 진행률 · 충돌 · 확인 · 오류 대화상자
  진행 알림의 새 항목 수집 -> Completed(Done{ kind, created, aborted }) | Cancelled | Failed(e)

reduce(TaskFinished(Op(n), outcome)):
  active.winder.remove(Op(n))
  Done{created}  -> pane 이 req.target 을 보고 있으면 SelectItems(pane, created)   // BR-O-36
  Failed(NotStarted) -> 배너 OpNotStarted                    // BR-O-35
  그 밖 (일부 중단 · 취소 · 항목별 실패) -> 로그만
  closing 이고 active 모두 0 -> ExitWhenIdle                  // 9절
```

## 2. 복사 · 잘라내기 → 붙여넣기 (BR-O-08 ~ 10)

```text
reduce(ClipboardRequested(intent, snap)) -> SetClipboard(intent, snap.items)   // UI 스레드, 셸 데이터 객체 + Preferred DropEffect
클립보드 변경 알림 -> 형식만 조회 -> Command::ClipboardChanged{ has_files }    // 다른 앱 · 탐색기 복사 포함
reduce(ClipboardChanged(s)) -> clipboard = s (버튼 활성 갱신)

reduce(PasteRequested(pane, surface, folder)):
  !clipboard.has_files || !caps.accepts_paste -> 무시 (버튼 비활성 상태와 같음)
  FileOpRequested{ Paste, target = folder } 와 같이 제출 (1절)
파일 조작 스레드 Paste:
  data = 클립보드 데이터 객체 (없으면 Failed(NotStarted))
  대상 폴더 셸 드롭 처리.DragEnter -> Drop (효과 = Preferred DropEffect)    // 잘라내기 뒤 처리 = 셸 규약
  -> Completed(Done{ Paste, created: [] })                    // 선택은 셸 동작에 맡김 (BR-O-36)
```

## 3. 삭제 (휴지통 · 영구, BR-O-11 ~ 13)

```text
명령 모음 삭제 | Winder 화면 Delete       -> FileOpRequested{ Recycle, items }
Winder 화면 Shift+Delete | 메뉴 영구 삭제  -> FileOpRequested{ DeletePermanent, items }   // 메뉴 동사는 셸 실행
flags_for(Recycle, c)         = undo + recycle + nuke_warning + (c.confirm_recycle ? 확인 : 확인 생략)
flags_for(DeletePermanent, _) = 실행 취소 없음, 항상 Windows 확인
휴지통 결과 -> Completed(Recycled(record)) -> recycle.last = record (BR-F-50, 화면 미노출 BR-O-23)
휴지통 불가 항목 -> Windows 영구 삭제 경고 (AC-05-3)
```

## 4. 이름 바꾸기 (BR-O-14 ~ 16)

```text
reduce(RenameRequested(snap)):
  snap.items 비었음 -> 무시
  BeginRename(pane, snap.surface, snap.items[0])
화면 계층 BeginRename:
  DefaultView -> 기본 보기 편집 시작 (여러 항목 = Windows 여러 항목 이름 바꾸기)    // 이후 셸이 처리 (BR-O-14)
  Column | Tree(기본 기능 없음) -> 편집 상자 (BR-F-73), 확장자 앞까지 선택      // BR-O-15
편집 상자 입력 -> 금지 문자면 입력 막고 안내 풍선 NameForbidden
편집 상자 Enter | 포커스 잃음 -> Command::RenameCommitted{ origin, item, text } ; Esc -> 닫기
reduce(RenameCommitted):
  check_name(text): Empty -> 편집 종료 ; Forbidden(c) -> 편집 유지 + 안내 ; Ok(name) == 원래 이름 -> 종료
  Ok(name) -> FileOpRequested{ Rename{name}, [item] }        // 그 밖 무효 이름 = Windows 안내 (BR-O-16)
```

## 5. 새 폴더 (BR-O-17 · 18)

```text
명령 모음 새 폴더 | Ctrl+Shift+N (기본 보기가 처리하지 않을 때, Winder 화면) | 메뉴 새로 만들기 > 폴더 (Winder 화면)
  -> NewFolderRequested(pane, surface, folder)
reduce: !caps.file_system -> 무시 ; else FileOpRequested{ NewFolder, target = folder }   // 이름 = StrKey 새 폴더
결과 Done{ created: [new] } -> SelectItems(pane, [new]) + BeginRename(pane, surface, new)
충돌 -> Windows 가 "새 폴더 (2)" ; Esc -> 이름 유지 ; Ctrl+Z -> 셸 기록으로 삭제
```

## 6. 실행 취소 · 다시 실행 (BR-O-19 ~ 23)

```text
키 Ctrl+Z | Ctrl+Y (맥락별, BR-O-39):
  View (기본 보기)     -> 키 표에 없음 -> 기본 보기 가속키 (셸이 처리)          // NativeView
  AddressEdit · SearchBox · NameEdit -> 입력란 글자 취소                        // TextEdit
  Tree · AddressBar · Other -> Command::UndoRequested(action, ctx)
  Column              -> Command::UndoRequested(action, Column)
reduce(UndoRequested(a, ctx)):
  match undo_route(ctx, active_pane):
    ForwardToView(p) -> ForwardUndo(p, a)                    // 활성 pane 기본 보기에 가속키 전달
    NonViewSurface   -> BR-O-22 확인 결과 경로 (U3 = 시험, U4 확정)
되돌릴 조작 없음 -> 셸이 아무것도 하지 않음, 안내 없음 (AC-07-2)
```

## 7. 우클릭 메뉴 · 속성 · 연결 프로그램 (BR-O-24 ~ 28)

```text
Winder 화면 우클릭 | 메뉴 키 | Shift+F10:
  대기 커서 -> C-14 show_for_items(snap) | show_for_background(folder) (Shift = 확장 동사)  // UI 스레드, NFR-03 예외
  확장 오류 · 패닉 -> guard 가 잡음 -> 메뉴 닫힘, Command::MenuFailed(요약) -> Warn 로그       // AC-08-4
  선택된 동사가 앱 처리 동사면 셸 실행 대신 Command::MenuAppVerb(pane, verb)
reduce(MenuAppVerb):
  Rename(item)            -> 4절
  NewFolder(folder)       -> 5절
  OpenFolder(item)        -> NavigateRequested(pane, item)              // BR-O-27
  OpenInNewWindow(item)   -> LaunchNewWindow(Some(parsing_name(item)))   // BR-N-54
  OpenFileLocation(item)  -> select_after = item; NavigateRequested(pane, parent(item))
기본 보기 메뉴 -> 기본 기능, 같은 폴더 열기 동사는 가로챌 수 있는 범위만 위 처리 (Code Generation 확인)
속성: Alt+Enter · 메뉴 = 셸 ; 명령 모음 = ShowProperties(items | folder) -> C-11 show_properties
연결 프로그램: 메뉴 하위 메뉴 · 다른 앱 선택 = 셸 (Windows 프로그램 선택 창)
```

## 8. 드래그 시작 · 드롭 (BR-O-29 ~ 32)

```text
Winder 화면 항목 끌기 (시스템 드래그 거리 초과) -> C-15 begin_drag(snap.items)   // 셸 데이터 객체 + 셸 드래그
  결과 효과 -> 로그만 (이동이어도 원본 정리는 드롭 측 셸)
드롭 대상 (breadcrumb 구간 · 트리 노드 (기본 기능 없을 때), 이후 칼럼뷰 · pane):
  DragEnter / Over(pt) -> site = resolver(pt) -> 대상 폴더 셸 드롭 처리에 위임 -> Windows 효과 · 안내
  site 바뀜 -> 이전 대상 DragLeave, 새 대상 DragEnter ; site 없음 -> 효과 없음
  Drop -> 대상 셸 드롭 처리.Drop (셸 복사 엔진, 실행 취소 기록 합류) ; 구간 강조 해제
기본 보기 드래그 · 드롭 = 기본 기능 (다른 앱 · 바탕 화면 · 탐색기 양방향)
```

## 9. 창 닫기 중 진행 작업 (BR-O-37 · 38)

```text
ProcessRef 참조 수 변화 -> Command::ShellRefsChanged(n)
reduce(CloseRequested):
  active.winder 비었음 && shell_refs == 0 -> 기존 종료 (U1)
  else -> 닫기 처리 (이후 U6 세션 저장) ; close = Closing ; HideWindow      // 진행률 창은 그대로
reduce(TaskFinished(Op) | ShellRefsChanged):
  close == Closing && active 모두 0 -> ExitWhenIdle (종료 코드 0, 1회)
```

## 10. 명령 → 상태 · 효과 대응표 (U3 추가분)

| `Command` | 상태 변화 | `Effect` | 흐름 |
| --- | --- | --- | --- |
| `FileOpRequested` | `active.winder` + | `SubmitTask(Op(n), FileOp)` | 1, 3 |
| `TaskFinished(Op(n))` | `active.winder` -, `recycle.last` (휴지통) | `SelectItems`, 배너 `OpNotStarted`, `ExitWhenIdle` (닫는 중) | 1, 9 |
| `ClipboardRequested` | - | `SetClipboard` | 2 |
| `ClipboardChanged` | `clipboard` | - | 2 |
| `PasteRequested` | `active.winder` + | `SubmitTask(Op(n), FileOp(Paste))` | 2 |
| `RenameRequested` | - | `BeginRename` | 4 |
| `RenameCommitted` | - | `SubmitTask(Op(n), FileOp(Rename))` 또는 편집 안내 | 4 |
| `NewFolderRequested` | `active.winder` + | `SubmitTask(Op(n), FileOp(NewFolder))` → 완료 때 `SelectItems` · `BeginRename` | 5 |
| `PropertiesRequested` | - | `ShowProperties` | 7 |
| `UndoRequested` | - | `ForwardUndo` (또는 칼럼뷰 경로) | 6 |
| `MenuAppVerb` | `select_after` (파일 위치 열기) | `Navigate`, `LaunchNewWindow`, `BeginRename`, `SubmitTask(NewFolder)` | 7 |
| `MenuFailed` | - | - (Warn 로그) | 7 |
| `Described` 결과 (`FolderCaps` 포함, domain-entities 9절) | `pane.caps` | - | 1 |
| `ShellRefsChanged` | `active.shell_refs` | `ExitWhenIdle` (닫는 중 · 모두 0) | 9 |
| `CloseRequested` (확장) | `close = Closing` | `HideWindow` 또는 기존 종료 | 9 |
| `RecycleRequested` · `UndoRecycle` (U1) | U1 그대로 | `RecycleRequested` = `FileOpRequested(Recycle)`, `UndoRecycle` = debug 전용 | 3 |

## 11. 테스트 가능한 속성 (PBT-01, 부분 적용 모드 권고)

| ID | 대상 | 속성 분류 | 속성 | 강제 규칙 |
| --- | --- | --- | --- | --- |
| P-01 | 플래그 매핑 `flags_for` (BR-O-05 ~ 07, AC-04-5) | 불변 조건 | 임의 조작 종류 (이름 바꾸기 새 이름 포함) × 임의 확인 설정에서: 실행 취소 합류 ⇔ 영구 삭제가 아님, 휴지통 ⇔ 휴지통 삭제, 확인 생략 ⇒ 휴지통 삭제이고 확인 설정 꺼짐, 영구 삭제는 확인 생략 없음, 충돌 시 이름 변경 ⇔ 새 폴더, 진행률 숨김 · 오류 UI 숨김 = 항상 없음 | PBT-03 |
| P-02 | 이름 검증 `check_name` (BR-O-16, AC-06-2) | 불변 조건 + 오라클 | 임의 문자열 (한글 · 공백 · 금지 문자 · 제어 문자 · 마침표 혼합) 에서: `Ok(n)` ⇒ n 은 앞뒤 공백 없음 · 비어 있지 않음 · 금지 · 제어 문자 없음, 금지 문자를 포함하면 `Forbidden(처음 나온 문자)`, 공백만이면 `Empty`, 같은 입력 = 같은 결과, `Ok(n)` 의 n 을 다시 검사하면 `Ok(n)` (멱등) | PBT-02, PBT-03 |
| P-03 | 진행 중 조작 · 창 닫기 (`ActiveOps`, `CloseState`, BR-O-37 · 38) | 상태 기반 | 임의 순서의 조작 시작 · 끝 (모르는 key 의 끝 포함) · 셸 참조 수 변화 · 닫기 요청에서: 작업 수는 음수가 되지 않음, 진행 중 작업이 있거나 셸 참조 > 0 이면 종료 효과 없음, 종료 효과는 닫는 중이면서 모두 0 이 되는 순간 정확히 1회, 닫기 요청이 없으면 종료 효과 없음 | PBT-03, 권고 PBT-06 |
| P-04 | 버튼 활성 `command_states` (BR-O-42) | 오라클 | 임의 선택 수 · 클립보드 상태 · `FolderCaps` 에서 결과 = 단순 모델 (규칙 표 그대로): 붙여넣기 ⇒ 파일 형식 있음 ∧ 붙여넣기 받음, 잘라내기 · 복사 · 삭제 · 이름 바꾸기 ⇔ 선택 ≥ 1, 새 폴더 ⇔ 파일 시스템 폴더, 속성 = 항상 | PBT-03 |
| P-05 | 조작 후 선택 (BR-O-36) | 상태 기반 | 임의 순서의 조작 제출 · 이동 요청 · 도착 · 조작 완료 (늦은 완료 포함) 에서: `SelectItems` 는 완료 시점에 그 pane 위치 == 조작 대상 폴더일 때만, 선택 항목 ⊆ 그 조작의 `created` | PBT-03 |
| - | 실행 취소 경로 `undo_route` (BR-O-20) | - | PBT 속성 없음: 맥락 × 경로 표가 작아 예시 기반 전수 | N/A |
| - | 키 표 U3 추가분 (BR-O-39) | - | PBT 속성 없음: 예시 기반 전수 (`find_conflicts` 빈 목록, `View` 맥락 파일 조작 키 미포함) | N/A |
| - | 문자열 표 추가분 (BR-O-40) | - | PBT 속성 없음: `StrKey` 전수 예시 (U2 시험 재사용) | N/A |

- 셸 연동 (클립보드 · 셸 드롭 위임 · 메뉴 · 대화상자) 은 PBT 대상 아님: 예시 기반 통합 시험 + 수동 확인
- 생성기 (PBT-07): U1 · U2 `tests/common/mod.rs` 에 추가 - 조작 종류 (이름 포함), 이름 문자열 (금지 · 제어 문자 · 한글 · 공백 비율 조절), 조작 · 이동 · 셸 참조 · 닫기 명령 순서
- 설정 · 재현 (PBT-08 · 09): U1 과 같음 (`proptest`, 실패 seed = `proptest-regressions/`, 축소 켜짐)

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:16:09Z | 작성 (흐름 9개, 명령 대응표, 속성 P-01 ~ P-05) | file-operations-functional-design-plan.md Q1 ~ Q8 답변 · AI 판단 항목 |
