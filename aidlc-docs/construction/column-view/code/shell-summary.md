# 시스템 연동 계층 요약 - U4 column-view (`winder-shell`)

- 계획 Step C7 ~ C10 결과 (`aidlc-docs/construction/plans/column-view-code-generation-plan.md` 4절 Phase B)
- 진행 방식: Phase A (`winder-core`) · Phase T (도구) 와 별도 git worktree (`u4-shell` 브랜치, 기준점 = A0 커밋 `2a6acf3`) 에서 병렬 진행. A0 가 선언한 shell 공개 시그니처 (`column_enum` · `preview` · `preview_info` · `details`) 를 그대로 채움. `winder-core` · `winder-ui` · `winder-app` · `tools/` · `log.rs` 는 바꾸지 않음
- 기준: business-rules (BR-C-19 ~ 21 · 29 · 34 ~ 37 · 41 · 42), nfr-design (LC-35 · 39 · 41 · 43 · 46), tech-stack-decisions 2절, A0 인계 (스레드 계약: 썸네일 = 픽셀, 계약 10: `preview.rs` = 두 표시)
- `unsafe` 는 셸 · COM 호출 경계에만, 블록마다 `// SAFETY:` 주석. 미리보기 처리기 이름 (`IPreviewHandler` · `IInitializeWith*`) 은 머리에 `check:preview-module` · `check:worker-module` 이 함께 있는 `preview.rs` 에만, 그 모듈의 CLSCTX 값은 `CLSCTX_LOCAL_SERVER` 만

## 1. 모듈 (수정 · 신규)

| 모듈 | 구분 | 주요 타입 · 함수 | 내용 | Step | 실행 스레드 |
| --- | --- | --- | --- | --- | --- |
| `column_enum` | 채움 | `enumerate_column(folder, sort, options, policy, ctx)`, `open_items(owner, items, ctx)`, `TYPE_TEXT_CACHE_LIMIT` (1024), `file_type_text(name)`, `type_text_cache_len()` | LC-35 열 열거 (2.1), 기본 동사 실행 (2.2) | C7 | 작업 스레드 |
| `shell_tasks` | 수정 | crate 내부 `enumerate_with(.., attributes, on_item, on_batch)` · `ChildContext` | U1 `enumerate` 의 적응형 묶음 루프를 공통 함수로 뽑음 (U1 `enumerate` 는 이 함수 + `Items` 묶음, 동작 같음). 열 열거가 항목마다 값을 더 채움 | C7 | 작업 스레드 |
| `clipboard` | 수정 (K-18) | `create_data_object` (시그니처 그대로), 새 `has_format(data, format)` | 셸 항목 배열 경로 + U3 경로 대체, 형식 확인 = `S_OK` 비교 (2.3) | C7 | UI 스레드 (데이터 객체는 아무 OLE 스레드) |
| `preview` | 채움 | `PreviewThread { start, send, thread_id, slot_window, abandon }` (Drop = `Quit`), `cancel_call(thread_id)`, `handler_clsid(ext)`, `create_handler(clsid)`, `PreviewCommand` · `PreviewReport` · `PreviewSink` · debug `PreviewFault` (A0 그대로) | LC-39 · 40 · 46 미리보기 호스트 (2.4) | C8 | 전용 미리보기 STA 스레드 (UI 스레드 = `send` · `cancel_call` · `slot_window` 만) |
| `preview_info` | 채움 | `load_preview_info(item, thumbnail_px, ctx)`, `format_size(bytes)`, `format_file_time(FileTime)`, crate 내부 `shell_item2` · `item_string` | LC-41 정보 4가지 + 썸네일 픽셀 (2.5) | C8 | 작업 스레드 |
| `details` | 채움 | `load_details(target, ctx)` | LC-43 세부 정보 행 (2.6) | C8 | 작업 스레드 |
| `lib.rs` · `Cargo.toml` | 수정 | 모듈 표 · 작업 스레드 모듈 목록, feature 2개 (`Win32_Storage_EnhancedStorage` = `PKEY_*`, `Win32_System_Time` = 파일 시각 → 지역 시각) | 새 crate 없음, `Cargo.lock` 변화 없음 | C7 · C8 | - |

## 2. 기능별 동작

### 2.1 열 열거 (`column_enum::enumerate_column`, LC-35, BR-C-19 ~ 21)

- U1 열거와 같은 적응형 묶음 (`BatchPolicy`: 첫 100개 · 50 ms, 이후 1,000개 · 100 ms), 항목마다 취소 확인 (취소 = `Cancelled` 오류 → 실행기가 `TaskOutcome::Cancelled`)
- 항목마다 추가 값
  - 종류: `SFGAO_FOLDER` + `SFGAO_STREAM` = `Zip` (BR-N-37 판정), 폴더만 = `Folder`, 그 밖 = `File`. `is_folder` 는 U1 그대로 (zip = 참)
  - 크기 · 수정 날짜: `SHGetDataFromIDListW(SHGDFIL_FINDDATA)` (PIDL 안 찾기 자료, 디스크 읽기 없음). 크기 = 파일 · zip 만, 가상 항목 = 둘 다 `None`
  - 유형: 파일 = 확장자 (소문자) 키 캐시 → `SHGetFileInfoW(SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES)`, 폴더 = 키 1개, 가상 항목 (파일 이름 없음) = PIDL 조회 (캐시 안 함). 캐시 = 프로세스 전역 (작업 스레드 공유), 1024개를 넘기면 비우고 다시 채움. 조회 실패도 `None` 으로 기억
  - 아이콘: 폴더가 `IShellIcon` 을 주면 빠른 인덱스만 (모름 = `None`), 주지 않는 가상 폴더 (내 PC 등) 는 항목마다 `SHGetFileInfoW(SHGFI_SYSICONINDEX)`
- 묶음마다 core `sort::sort_items(&mut batch, sort)` 후 전달. 중간 = `ctx.emit(ColumnItems { last: false, caps: None })`, 마지막 = 반환 `ColumnItems { last: true, caps: Some(folder_caps(folder)) }` (빈 폴더 = 빈 마지막 묶음 1개)
- 열 정렬 결과는 묶음 안에서만 정렬됨 (묶음 사이 합치기 = core `reduce`, BR-C-19)

### 2.2 기본 동사 실행 (`column_enum::open_items`, BR-C-29)

- 항목마다 `ShellExecuteExW` (`SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC`, `lpIDList` = 절대 PIDL, 부모 = `ShellTaskHandler` 소유 창, `SW_SHOWNORMAL`). 오류 안내는 Windows 가 보이고 (`SEE_MASK_FLAG_NO_UI` 없음), 첫 실패에서 멈춰 `Failed`. 빈 목록 = `Done`, 항목 사이 취소 확인

### 2.3 K-18 수정 (`clipboard::create_data_object`, 계획 7절 결정 2)

- 새 경로: `SHCreateShellItemArrayFromIDLists(절대 PIDL 목록)` → `IShellItemArray::BindToHandler(BHID_DataObject)` (같은 폴더 · 다른 폴더 공통)
- 만든 객체에 셸 항목 목록 형식이 `S_OK` 가 아니거나 만들지 못하면 U3 경로 (`SHCreateDataObject`) 로 대체
- 형식 확인 (`has_format` · `has_file_formats`) = `QueryGetData(..) == S_OK`. U3 K-18 원인 = `.is_ok()` 가 `S_FALSE` (형식 없음) 를 있음으로 본 것
- 실측 (2026-12-09): U3 경로만 쓰도록 임시로 바꾸면 다른 폴더 시험 · 동시 생성 시험이 5회 모두 실패 (`S_FALSE`), 새 경로 = 3회 연속 모두 통과. 대체 조건 (C7 실패 시 버튼 비활성) 은 필요 없음
- 칼럼뷰 여러 선택 = 같은 열 제한은 그대로 (BR-C-07)

### 2.4 미리보기 호스트 (`preview`, LC-39 · 40 · 46, BR-C-34 ~ 36, NFR-08)

- `PreviewThread::start(sink)`: 스레드 `winder-preview` 시작 → COM STA · `CoEnableCallCancellation` · 메시지 큐 준비 · 취소 이벤트 등록 뒤 스레드 ID 를 받고 돌아옴 (UI 스레드는 이 준비만 기다림)
- `send(command)`: 우편함 (`Mutex<VecDeque>`) + `PostThreadMessageW(WM_APP + 0x50)`. 스레드가 끝났으면 오류. 한 번에 꺼낸 명령 중 뒤에 `Load` · `Unload` · `Quit` 이 있는 `Load` 는 건너뜀 (결과 없음)
- `Load { slot, item, parent, rect, generation }`
  1. 이전 처리기 해제 (`Unload` + 참조 놓기, 결과 없음) · 자리 창 숨김
  2. debug 주입 지점 (`probe::preview_fault()`): `Panic` = 패닉, `ComError` = `E_FAIL`, `Hang` = 이 스레드 취소 이벤트 대기 (`cancel_call` 이 신호) → `RPC_E_CALL_CANCELED`
  3. 확장자 (폴더 안 파싱 이름) → `AssocQueryStringW(ASSOCSTR_SHELLEXTENSION, "{8895b1c6-..}")` → CLSID. 없음 = `NoHandler`
  4. `create_handler` = `CoCreateInstance(CLSCTX_LOCAL_SERVER)` 만. 실패 (프로세스 안 전용 등록 · 대리 프로세스 실패) = `NoHandler`
  5. 초기화: `IInitializeWithStream` (셸 항목 `BHID_Stream`) → `IInitializeWithItem` → `IInitializeWithFile` (파일 시스템 경로) 순, 지원 없음 = `NoHandler`
  6. 자리 창 (`Winder.PreviewSlot`, `WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS`, `WS_EX_NOPARENTNOTIFY`, 숨김) 생성 또는 부모 변경 (`SetParent`) · 배치 → `SetWindow` · `SetRect` (자리 창 클라이언트 0, 0 기준) → `DoPreview` → `ShowWindow(SW_SHOWNA)` → `Shown`
  7. 단계 2 ~ 6 은 `guard("미리보기 처리기 로딩")` 안: 오류 · 패닉 = 처리기 해제 + 숨김 + `Failed(AppError 요약)` (Warn 이상 로그 1줄)
- `Resize(rect)` = 자리 창 `SetWindowPos` + 처리기 `SetRect`. `Unload` = 해제 + 숨김 + `Unloaded` (마지막 `Load` 대상이 있을 때만 1번). `Quit` · Drop = 해제 · 자리 창 파괴 · 스레드 종료 (기다리지 않음)
- `cancel_call(thread_id)` = 그 스레드 취소 이벤트 신호 + `CoCancelCall(thread_id, 0)`. 진행 중 호출 없음 (`RPC_E_NO_CONTEXT` · `E_NOINTERFACE`) · 이미 끝남 (`RPC_E_CALL_COMPLETE` · `RPC_E_CALL_CANCELED`) = 성공
- `abandon(self)` = 버림 표시 + 깨우기만. 버린 스레드는 막힌 호출에서 돌아오면 결과를 보내지 않고 해제 · 자리 창 파괴 · 종료
- 결과는 `sink(PreviewReport)` (미리보기 스레드에서, `catch_panic` 경계 안). `slot` · `item` · `generation` 은 `Load` 값 그대로
- 실측 (C9 `#[ignore]` 시험 1회 수동 실행, 2026-12-09): `.txt` = Windows TXT Previewer 가 대리 프로세스로 생성 · 표시 (`Shown`) → `Unloaded`

### 2.5 미리보기 정보 · 썸네일 (`preview_info::load_preview_info`, LC-41, BR-C-34)

- `IShellItem2`: 이름 = `SIGDN_NORMALDISPLAY`, 크기 = `System.Size` (폴더 (zip 제외) = `None`), 유형 = `System.ItemTypeText`, 수정 날짜 = `System.DateModified`
- 문구: 크기 = `StrFormatByteSizeEx` (반올림 표시), 날짜 = UTC → 지금 시간대 → `GetDateFormatEx(DATE_SHORTDATE)` + 공백 + `GetTimeFormatEx(TIME_NOSECONDS)` (사용자 지역)
- 썸네일 (`thumbnail_px > 0`, `THUMBNAIL_MAX_PX` 로 자름): `IShellItemImageFactory::GetImage(SIIGBF_THUMBNAILONLY)` → `GetDIBits` 32bpp 위에서 아래 행 → `Thumbnail { width, height, bgra }` (행 간격 = 폭 x 4). 비트맵 핸들은 작업 스레드에서 바로 해제 (`OwnedBitmap` Drop). 알파가 모두 0 = 불투명 255, 아니면 색을 알파 이하로 자름 (미리 곱한 형식 불변식). 썸네일 없음 · 실패 = `None` (오류 아님)
- 단계 사이 취소 확인

### 2.6 세부 정보 (`details::load_details`, LC-43, BR-C-41)

- 1개 항목 · `Folder(location)`: `GetPropertyDescriptionList(System.PropList.PreviewDetails)` + `GetPropertyStore(GPS_DEFAULT, 실패 시 GPS_BESTEFFORT)` → 속성마다 (OS 표시 이름, `PSFormatForDisplayAlloc` 값), 빈 값 제외. 못 읽음 · 빈 목록 = 이름 · 유형 2행 (행 이름 = 속성 시스템 표시 이름)
- 여러 항목: 크기 1행 (`System.Size` 표시 이름, 폴더 (zip 제외) 를 뺀 합계 `StrFormatByteSizeEx`). "{0}개 항목 선택" 문구는 화면 계층이 `DetailsTarget::Items` 길이로 만듦 (shell 에 사용자 문구 없음)
- 빈 선택 = 행 없음. 잘못된 항목 = 오류. 항목 · 속성마다 취소 확인

## 3. 업무 규칙 · AC · LC 대응

| 항목 | 반영 위치 | 시험 |
| --- | --- | --- |
| BR-C-19 · 20 · 21, AC-13-1, LC-35 | `column_enum::enumerate_column` | `tests/column_enum.rs` 4건, `tests/shell_tasks.rs` 1건 |
| BR-C-29, AC-14-4 · AC-16-3 | `column_enum::open_items` | `tests/shell_tasks.rs` (빈 목록 = `Done`, 잘못된 항목 = `Failed`). 실제 실행은 앱 실행이 생겨 자동 시험 없음 (C25) |
| BR-C-42, K-18, AC-16-1 | `clipboard::create_data_object` · `has_format` | `tests/clipboard.rs` (다른 폴더 · 동시 20회 · `S_OK` 비교) |
| BR-C-34, AC-15-1 · 2, LC-41 | `preview_info` | `tests/preview.rs` 정보 · 썸네일 2건 |
| BR-C-36, AC-15-2 · 4, NFR-08, LC-39 · 40 · 46 | `preview` | `tests/preview.rs` 조회 · 생성 · 우편함 · 세대 · 겹침 · 종료 · 주입 3건 + `#[ignore]` 실제 표시 1건 |
| BR-C-41, AC-29-1, LC-43 | `details` | `tests/details.rs` 3건 |
| AC-33-4 (U4 회귀) | 새 모듈 4개 모두 머리 `check:worker-module`, `preview.rs` 는 `check:preview-module` 도 | `tools/check.ps1` 소스 검사 |

## 4. 시험 (C9)

| 파일 | 건수 | 내용 |
| --- | --- | --- |
| `tests/column_enum.rs` (신규) | 4 | 작은 묶음 열거 (중간 · 마지막 묶음 표시, 묶음 정렬, 종류 · 크기 · 날짜 · 유형, 폴더 능력), 빈 폴더 · 취소, 내 PC (아이콘 인덱스), 유형 캐시 상한 |
| `tests/preview.rs` (신규) | 10 + 1 ignored | `.txt` 처리기 조회 · 모르는 확장자, 프로세스 안 전용 클래스 (`CLSID_DragDropHelper`) 생성 실패, 세대 · `NoHandler` · `Unloaded`, 겹친 `Load`, `Quit` 뒤 보내기 실패, debug `Panic` · `ComError` = `Failed`, `Hang` → `cancel_call` → `Failed`, 버린 스레드 = 결과 없음, 정보 4가지 · 폴더 크기 없음 · 취소, 그림 썸네일 픽셀. ignored = 실제 `.txt` 표시 (숨긴 부모 창) |
| `tests/details.rs` (신규) | 3 | 파일 1개 속성 행, 여러 항목 합계 (폴더 제외) · 빈 선택, 현재 폴더 · 잘못된 항목 · 취소 |
| `tests/clipboard.rs` (수정) | +2 (6 + 1 ignored) | 시험 도우미 `has_format` = `S_OK` 비교, 다른 폴더 2개 = 두 형식 `S_OK` + 순서, 여러 스레드 동시 생성 20회 모두 형식 있음. 모든 시험 = `serial()` 로 차례 실행, 시스템 클립보드 안 씀 |
| `tests/shell_tasks.rs` (수정) | +1 | `ShellTaskHandler` 가 열 열거 · 기본 동사 · 미리보기 정보 · 세부 정보 · 장치 준비 (함수 없음 = `Unsupported`, 있음 = `Done`) 를 실행 |
| 단위 시험 (src) | +2 | `column_enum` 확장자 키, `preview_info` 알파 보정 |

- 시험 파일 = `%TEMP%\winder-test\` 아래 시험마다 만든 폴더 (끝나면 지움). 오류 주입은 프로세스 전역 값이라 `tests/preview.rs` 의 미리보기 스레드 시험은 `serial()` 로 차례 실행 (주입은 시험 끝에 반드시 끔)
- 전체: `pwsh -File tools/check.ps1` 종료 코드 0 (fmt, clippy `-D warnings`, 시험 583 통과 / 0 실패 / 4 ignored, 소스 검사 통과). release clippy (`-p winder-shell --release --all-targets`) 도 통과
- T 의 새 소스 규칙 (`u4-tools` 커밋 `25e4dbd` 의 `check.ps1`) 을 이 트리에 임시로 돌려 봄: `winder-shell` 위반 0건 (위반 3건은 기존 `winder-ui/src/win/render.rs` 의 장치 생성 줄, B 범위 밖)

## 5. 다른 트랙에 넘기는 것

| 대상 | 내용 |
| --- | --- |
| UC (C13 ~ C15) | 열 묶음은 묶음 안에서만 정렬됨. 중간 묶음 표시 = `last: false` · `caps: None`. `Item.icon = None` 인 항목 (실행 파일 · 바로 가기 등 항목별 아이콘) 은 U1 처럼 `Icons` 작업으로 채워야 함. 기본 동사 = `TaskKind::OpenItems` (소유 창 = `ShellTaskHandler::set_owner`). 열 폴더 변경 알림 등록은 shell 함수를 만들지 않음 (6절 #2) → U2 `win/watcher.rs` 확장 |
| UP (C16 ~ C17) | `PreviewThread` 는 창당 1개, 첫 필요 시 `start`. `Load.parent` = 오른쪽 패널 · 미리보기 열 창 핸들 값, `rect` = 그 창 클라이언트 좌표 (픽셀). 결과는 미리보기 스레드에서 `sink` 로 옴 → UI 우편함 + 깨우기만 할 것 (sink 안에서 기다리기 · 창 동기 호출 금지). 세대 비교는 UI 몫. 같은 일괄 안의 앞 `Load` 는 결과 없이 건너뛸 수 있음 (마지막 `Load` 세대만 기다릴 것). 시간 감시: `cancel_call(thread.thread_id())` → `abandon()` → 새 `start`. 버린 스레드의 자리 창은 부모에 남을 수 있으니 `slot_window()` 값으로 `ShowWindowAsync(SW_HIDE)` 만 (동기 호출 금지). `NoHandler` · `Failed` 면 자리 창은 숨겨져 있음 → 썸네일 · 아이콘을 그림. 썸네일 = `Thumbnail` 픽셀 (미리 곱한 BGRA, 위에서 아래) → Direct2D 비트맵 (`DXGI_FORMAT_B8G8R8A8_UNORM` + `D2D1_ALPHA_MODE_PREMULTIPLIED`) 또는 DIB. 크기 · 날짜 문구는 `PreviewInfo.size_text` · `modified_text` (이미 지역 형식). 세부 정보 여러 항목 = 크기 1행만 (개수 문구 = 문자열 표 `DetailsManySelected`) |
| D (C18 ~ C19) | 검증 메뉴의 미리보기 오류 주입 = `probe::arm_preview_fault(Some(PreviewFault::..))` (debug), `Hang` 은 UI 시간 감시가 `cancel_call` 해야 풀림. 실제 처리기 표시 시험 = `cargo test -p winder-shell --test preview -- --ignored` (C25) |
| C12 (병합 1) | shell 공개 시그니처는 A0 그대로 + 추가만 (`PreviewThread::slot_window`, `preview::{handler_clsid, create_handler}`, `preview_info::{format_size, format_file_time}`, `column_enum::{file_type_text, type_text_cache_len}`, `clipboard::has_format`). `Cargo.toml` feature 2개 추가 (shell 만) |

## 6. 설계와 달라진 점 · 한계

| # | 항목 | 내용 |
| --- | --- | --- |
| 1 | 썸네일 전달 | 설계 LC-41 · 42 의 "`HBITMAP` 전달" 대신 픽셀 (A0 계약). 핸들은 작업 스레드에서 해제 |
| 2 | 열 폴더 감시 등록 (계획 C8 "task/watch.rs 또는 sync.rs") | shell 함수를 만들지 않음. U2 감시 등록이 이미 ui `win/watcher.rs` (UI 스레드, `SHChangeNotifyRegister`) 에 있고 LC-36 소유가 ui 라서 그 확장 (UC C14) 이 맞음 (A0 인계 "UC decides") |
| 3 | 처리기 조회 | `AssocQueryStringW` (확장자 기준, `ASSOCF_INIT_DEFAULTTOSTAR`). 확장자 없는 파일 · 가상 항목 = `NoHandler` |
| 4 | 크기 · 날짜 (열 열거) | tech-stack 의 `GetDetailsEx` · `IShellItem2` 대신 `SHGetDataFromIDListW` 찾기 자료 (PIDL 안 값, 항목마다 COM 객체 없음). 가상 항목은 값 없음 |
| 5 | 아이콘 (열 열거) | 빠른 아이콘을 주는 폴더에서 나머지 항목은 열거 중 조회하지 않음 (항목별 아이콘은 파일을 읽어 느림, NFR-05 첫 묶음) → UI 가 `Icons` 작업 |
| 6 | `cancel_call` 대상 판별 | `CoCancelCall` 은 호출이 없을 때 대상 스레드와 무관하게 `RPC_E_NO_CONTEXT` 라 "미리보기 스레드가 아님" 을 구분하지 못함 (성공으로 봄) |
| 7 | 스레드 사이 부모 · 자식 창 | 자리 창 (미리보기 스레드) 의 부모는 UI 스레드 창. 미리보기 스레드가 막힌 채 부모를 파괴하면 Windows 가 자식 정리를 그 스레드에 보내므로, 창 닫기 전 `Quit` · 버린 스레드 자리 창 숨김 순서를 UP 에서 확인 필요 (C25 확인 항목) |
| 8 | CI | `.txt` 미리보기 처리기 조회 · BMP 썸네일 시험은 Windows 기본 등록에 기댐 (Windows 11 실측 통과, GitHub `windows-latest` 는 C21 ~ C24 CI 에서 확인) |
