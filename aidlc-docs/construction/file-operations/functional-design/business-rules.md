# 비즈니스 규칙 - U3 file-operations

- 규칙 ID = `BR-O-xx` (O = operations). U1 `BR-F-xx` · U2 `BR-N-xx` 는 번호 그대로 참조, U3 의 보완 · 변경은 BR-O 로 추가하고 상위 문서 수정 제안은 11절
- 용어: "기본 보기 기본 기능" = 기본 보기 (`IExplorerBrowser`) 안에서 셸이 직접 처리하는 키 · 마우스 · 메뉴 · 드래그. "Winder 조작" = Winder 가 C-13 · C-14 · C-15 로 실행하는 조작 (명령 모음 버튼 · Winder 화면)
- "Winder 화면" = Winder 가 그리는 항목 화면: U3 = 주소창 breadcrumb, 폴더 트리 (컨트롤 기본 기능이 없는 부분), debug 칼럼뷰 시험 패널 / U4 = 칼럼뷰

## 1. 조작 경로 (C-13, 설계 Q2-A)

| ID | 규칙 |
| --- | --- |
| BR-O-01 | 기본 보기 안 조작 (Ctrl+C · X · Z · Y, F2, Delete, Shift+Delete, Alt+Enter, Enter, 우클릭 메뉴, 드래그 · 드롭) = 기본 보기 기본 기능. Winder 는 가로채지 않고 결과는 셸 변경 알림으로만 봄 (BR-N-52 유지). 예외 = 붙여넣기 키 (Ctrl+V · Shift+Insert): 기본 보기 가속키는 셸이 UI 스레드에서 복사를 끝까지 하므로 (O24 결함 D-1, 최대 31 s 무응답) Winder 가 가로채 명령 모음 붙여넣기와 같은 `PasteRequested` (BR-O-09, 조작 스레드) 로 처리. 이름 바꾸기 편집 상자 안 = 글자 붙여넣기 그대로, 붙여넣기 단추 비활성 상태 (BR-O-42, 클립보드 · 폴더 능력을 아직 모름 · 파일 형식 아님) = 기본 보기 가속키로 넘김, 자동 반복 = 삼킴. 기본 보기 우클릭 메뉴 "붙여넣기" 는 기본 기능 그대로 (UI 스레드 동기, 알려진 항목). zip 내부 복사 · 드래그 = Windows 압축 폴더 기능 (AC-12-2) |
| BR-O-02 | Winder 조작 = 명령 모음 버튼 (BR-O-41) + Winder 화면의 키 · 메뉴 · 드래그 · 드롭. 입력 = `FileOpRequest` (셸 항목 목록 · 대상 위치 · 출처) 하나로, 화면 종류별 분기 없음. 선택 항목은 활성 화면의 `SelectionSource` 가 제공 (U4 칼럼뷰 = 같은 경로) |
| BR-O-03 | 실행 수단: 복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더 = `IFileOperation` (NFR-11), 붙여넣기 · 드롭 = 대상 폴더의 셸 드롭 처리 (셸이 내부에서 같은 엔진 사용, 메일 첨부 같은 가상 파일 포함, Winder 화면 드롭의 파일 시스템 항목 복사 · 이동은 `IFileOperation`, BR-O-31). 자체 복사 · 이동 · 삭제 로직 금지. 자동 검사 (AC-04-5): 4 crate `src` 에서 파일 복사 · 이동 · 삭제 API (Win32 `CopyFile` · `MoveFile` · `DeleteFile` 계열, `std::fs::copy` · `rename` · `remove_*`) 사용 시 실패. 허용 = Winder 자체 파일 (로그 C-20, 이후 설정 · 세션 C-19) 모듈 |
| BR-O-04 | 대화상자 (진행률 · 충돌 · 확인 · 오류 · 권한 상승) 부모 = 주 창. Windows 대화상자는 Windows 언어 (BR-N-60) |

## 2. 조작별 플래그 (C-13)

| ID | 규칙 |
| --- | --- |
| BR-O-05 | 조작별 플래그 (아래 표). 영구 삭제 외 모든 조작 = 셸 실행 취소 기록 합류 (FR-03, BR-F-50) |
| BR-O-06 | 플래그 결정 = core 순수 함수 `flags_for(kind, DeleteConfirm)`, shell 은 Windows 상수로 변환만 (속성 P-01) |
| BR-O-07 | 사용 금지 플래그: 진행률 숨김 (`FOF_SILENT`), 오류 UI 숨김 (`FOF_NOERRORUI`), 충돌 시 자동 이름 변경 (`FOF_RENAMEONCOLLISION`, 새 폴더 제외), 영구 삭제의 확인 생략 (`FOF_NOCONFIRMATION`). 진행률 · 충돌 처리는 Windows 기본 대화상자 (FR-03, AC-04-1 · 3) |

| 조작 | 실행 취소 합류 (`FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`) | 휴지통 (`FOFX_RECYCLEONDELETE`) | 확인 생략 (`FOF_NOCONFIRMATION`) | 영구 삭제 경고 (`FOF_WANTNUKEWARNING`) | 충돌 시 이름 변경 |
| --- | --- | --- | --- | --- | --- |
| 복사 · 이동 | O | X | X | X | X (Windows 충돌 대화상자) |
| 휴지통 삭제 | O | O | Windows 설정이 "확인 안 함" 일 때만 (BR-O-11) | O | X |
| 영구 삭제 | X | X | X (항상 확인) | X | X |
| 이름 바꾸기 | O | X | X | X | X |
| 새 폴더 | O | X | X | X | O ("새 폴더 (2)") |

## 3. 클립보드 (C-13)

| ID | 규칙 |
| --- | --- |
| BR-O-08 | 복사 · 잘라내기 = 선택 항목의 셸 데이터 객체 (셸 항목 목록 · 파일 경로 목록 형식 + "Preferred DropEffect" = 복사 / 이동) 를 Windows 클립보드에 둠 (UI 스레드, 메모리 작업만). 탐색기 · 다른 앱이 그대로 붙여넣음 (AC-04-4). 잘라내기 항목 흐리게 표시는 하지 않음 (기본 보기 기본 기능의 잘라내기만 Windows 가 표시) |
| BR-O-09 | 붙여넣기 = 클립보드 데이터 객체를 대상 폴더의 셸 드롭 처리에 넘김 (파일 조작 스레드). 잘라내기 뒤 처리 (원본 제거 · 클립보드 비움) 는 셸 규약 그대로. 탐색기 · 다른 앱에서 복사한 데이터도 같은 경로 (AC-04-4 반대 방향) |
| BR-O-10 | 붙여넣기 가능 = 클립보드에 파일 형식 있음 (`ClipboardState.has_files`, 클립보드 변경 알림 때 형식만 조회) + 대상 `FolderCaps.accepts_paste` (이동 도착 때 작업 스레드 조회, zip 포함) |

## 4. 삭제 (C-13, US-05)

| ID | 규칙 |
| --- | --- |
| BR-O-11 | 휴지통 삭제 확인 = Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 를 조작마다 읽어 켜짐 → Windows 확인 대화상자, 꺼짐 (Windows 11 기본) → 확인 없음 (탐색기와 같음, AC-05-1). U1 코드 (`winder-shell/src/recycle.rs` 가 항상 확인 생략) 는 U3 Code Generation 에서 수정 |
| BR-O-12 | 영구 삭제 = Shift+Delete (기본 보기 기본 · Winder 화면), Winder 메뉴의 셸 동사. 항상 Windows 영구 삭제 확인 (AC-05-2), 실행 취소 기록 없음 (FR-03). 명령 모음 삭제 버튼 = 휴지통만 |
| BR-O-13 | 휴지통 미지원 위치 · 용량 초과 = Windows 영구 삭제 경고 (`FOF_WANTNUKEWARNING`, AC-05-3). 휴지통 항목 기록 · 복원 규칙은 BR-F-50 ~ 53 그대로 |

## 5. 이름 바꾸기 · 새 폴더 (C-13, US-06)

| ID | 규칙 |
| --- | --- |
| BR-O-14 | 기본 보기 이름 바꾸기 = 기본 보기 기본 기능 (F2 · 메뉴 · 명령 모음 버튼 = 기본 보기에 편집 시작 요청). 확장자 제외 선택 · 금지 문자 안내 · 여러 항목 이름 바꾸기 · 확장명 변경 경고 = Windows (AC-06-1 · 2) |
| BR-O-15 | Winder 편집 상자 (Winder 화면): BR-F-73 + 시작 시 확장자를 뺀 부분 선택 (폴더 · 확장명 숨김 설정이면 전체), 입력 중 금지 문자 = 입력 막고 안내 풍선 (`NameForbidden`, Windows 와 같은 뜻), Enter · 포커스 잃음 = 확정, Esc = 취소. 확정 이름이 원래와 같으면 조작 없음 |
| BR-O-16 | `check_name`: 앞뒤 공백 제거 → 빈 이름 = 변경 없이 편집 종료, 금지 문자 (`\ / : * ? " < > \|`) · 제어 문자 = 거부 (처음 나온 문자 반환). 그 밖 무효 이름 (예약 이름 · 끝 마침표 · 길이 초과 · 같은 이름 존재) = `IFileOperation` 의 Windows 안내 (속성 P-02) |
| BR-O-17 | 새 폴더: 위치 = 출처 화면의 현재 폴더, 이름 = `StrKey` "새 폴더" (충돌 시 Windows 가 "(2)" 등 부여), 완료 → 만든 항목 선택 + 이름 편집 시작 (기본 보기 = 기본 보기 편집, Winder 화면 = BR-O-15), Esc = "새 폴더" 유지, 실행 취소 대상. `FolderCaps.file_system` 이 아니면 (내 PC · 검색 결과 · 휴지통) 비활성 (AC-06-3) |
| BR-O-18 | Ctrl+Shift+N: 기본 보기 기본 기능으로 처리되면 그대로, 아니면 `View` 맥락 키 표에 `NewFolder` 추가해 BR-O-17 실행. Code Generation 실측으로 확정하고 코드 요약에 기록 |

## 6. 실행 취소 (C-09, US-07, 설계 Q3-A · Q4-A)

| ID | 규칙 |
| --- | --- |
| BR-O-19 | 기록 = Windows 셸 실행 취소 기록 하나 (FR-03). Winder 조작은 BR-O-05 플래그로 합류, 앱 자체 기록 · 역조작 계산 없음. 다시 실행 (Ctrl+Y) 도 셸 기록 |
| BR-O-20 | 경로 (`undo_route`): 기본 보기 포커스 = `NativeView` (기본 보기 가속키), 폴더 트리 · 주소창 표시 모드 · 명령 모음 · 그 밖 = `ForwardToView(활성 pane)`, 주소창 편집 · 검색창 · 편집 상자 = `TextEdit`, 칼럼뷰 = `NonViewSurface` (BR-O-22) |
| BR-O-21 | 되돌릴 조작 없음 = 셸이 아무것도 하지 않음, Winder 안내 없음 (AC-07-2). 기록 범위는 사용자 세션 단위 (탐색기 · 다른 Winder 창 공유, 탐색기 재시작 시 소실) 로 가정 → 다른 창 조작이 먼저 되돌려질 수 있음. U3 실측: M-06 (Winder 휴지통 삭제 → 기본 보기 Ctrl+Z), M-08 (탐색기 Ctrl+Z), M-09 (Winder 재시작 후), 연속 이름 바꾸기 n회 뒤 되돌릴 수 있는 횟수 (건수 상한). 결과는 FR-03 · U3 verification-report 에 기록 |
| BR-O-22 | 기본 보기가 아닌 화면의 실행 취소 (Q3-A) 확인 순서: (1) 공개 셸 명령으로 직접 호출 → (2) 같은 pane 의 숨긴 기본 보기에 가속키 전달 → (3) 둘 다 안 되면 C-09 에 Winder 조작만 담는 앱 자체 기록 (FR-03 변경이므로 사용자 재확인 후 적용). (1) · (2) 는 U3 Code Generation 에서 debug 칼럼뷰 시험 패널로 확인, 결과 = U4 입력 |
| BR-O-23 | 앱 복원 (BR-F-51, `UndoRecycle`) 은 화면 미노출 (Q4-A). debug 검증 메뉴와 BR-O-22 (3) 대체 경로용으로 유지 |

## 7. 우클릭 메뉴 · 속성 · 연결 프로그램 (C-14, US-08, 설계 Q5-A)

| ID | 규칙 |
| --- | --- |
| BR-O-24 | 기본 보기 메뉴 = 기본 기능 (클래식 전체 메뉴, U1 확인). Winder 화면 메뉴 = C-14: 항목 메뉴 (선택 항목) · 빈 공간 메뉴 (현재 폴더), 클래식 전체 메뉴 + 확장 메뉴, Shift+우클릭 = 확장 동사 포함, 메뉴 키 · Shift+F10 = 포커스 항목 위치에 표시 (AC-08-1). 폴더 트리는 컨트롤 기본 메뉴가 있으면 그것 사용 (Code Generation 확인) |
| BR-O-25 | 메뉴 생성 · 실행 = UI 스레드 (NFR-03 예외), 생성 전 대기 커서, 확장 호출은 오류 경계 (C-12) 안. 확장 오류 · 패닉 = 메뉴 닫고 Warn 로그, 앱 유지 (AC-08-4, NFR-08). 하위 메뉴 그리기 메시지는 `handle_menu_message` 로 전달 |
| BR-O-26 | 앱 처리 동사 (실행 전 동사 이름 확인): 이름 바꾸기 → 편집 시작 (BR-O-14 · 15), 새로 만들기 > 폴더 → BR-O-17, 폴더 열기 계열 → BR-O-27. 그 밖 동사 (복사 · 붙여넣기 · 삭제 · 보내기 · 확장 메뉴 등) = 셸 실행 |
| BR-O-27 | 폴더 열기 계열 (Q5-A): "열기" (폴더 · 폴더 바로 가기 · zip) = 같은 pane 이동 (`NavigateRequested`), "새 창에서 열기" = 새 Winder 프로세스 (BR-N-54, 인수 = 그 폴더), "파일 위치 열기" = 상위 폴더로 이동 후 항목 선택 (U2 `select_after`). 기본 보기 기본 메뉴의 같은 동사도 공개 방법 (셸 보기 호스트 콜백 · 메뉴 실행 알림 등) 으로 가로챌 수 있는 범위를 Code Generation 에서 확인, 못 가로채는 동사는 탐색기 창으로 열림을 코드 요약 · 사용 안내에 기록 |
| BR-O-28 | 속성: Alt+Enter · 메뉴 속성 = 셸 (기본 보기 기본 또는 C-14), 명령 모음 속성 = C-11 `show_properties` (선택 없음 = 현재 폴더, 여러 항목 = 합친 속성 창, AC-08-2). 연결 프로그램 = 메뉴 "연결 프로그램" · "다른 앱 선택" = Windows 프로그램 선택 창, Enter · 더블클릭 = 기본 보기 기본 (zip = 폴더 이동 BR-N-37, AC-08-3) |

## 8. 드래그앤드롭 (C-15, US-09, 설계 Q7-A)

| ID | 규칙 |
| --- | --- |
| BR-O-29 | 기본 보기의 드래그 · 드롭 (다른 앱 · 바탕 화면 · 탐색기 양방향) = 기본 기능 (AC-09-1 ~ 3 은 Windows 동작). U3 는 수동 확인만 |
| BR-O-30 | Winder 화면 드래그 시작 (`begin_drag`) = 선택 항목의 셸 데이터 객체 + 셸 드래그 (드래그 이미지 · 효과 안내 = Windows). 결과가 이동이어도 원본 정리는 드롭 측 셸이 함 (Winder 삭제 없음) |
| BR-O-31 | 드롭 (`register_drop_target`) = 좌표 → `DropSite` → 대상 폴더 판별 후 그 폴더의 셸 드롭 처리에 들어옴 · 이동 · 떠남을 위임. 효과 (같은 드라이브 = 이동, 다른 드라이브 = 복사, Ctrl = 복사, Shift = 이동, Ctrl+Shift · Alt = 바로 가기), 오른쪽 드래그 메뉴, 드롭 안내 문구 = Windows 결정 (AC-09-2 · 3). Winder 효과 계산 없음. 대상이 거부하면 효과 없음 표시. 놓기 (O24 결함 D-2 로 변경): 셸 드롭 처리의 놓기는 UI 스레드에서 복사를 끝까지 하므로, 왼쪽 단추 드래그이고 Windows 가 정한 효과가 복사 · 이동이고 데이터 객체의 셸 항목 목록이 모두 파일 시스템 항목이면 `FileOpRequested(Copy · Move, 출처 = Breadcrumb)` (core `drop_request`, 조작 스레드, 실행 취소 합류) 로 넘기고 셸 드롭 처리에는 떠남만 보낸 뒤 바로 돌아감. 이동은 Winder 가 옮기므로 원본에 "효과 없음" 을 돌려줌 (원본이 지우지 않게). 그 밖 (바로 가기 · 오른쪽 드래그 메뉴 · 가상 항목 · 파일 경로 목록만 주는 앱 · 같은 폴더 안 이동) = 예전처럼 셸 드롭 처리에 놓기 위임 (동기, 알려진 항목) |
| BR-O-32 | U3 적용 화면 = breadcrumb 구간 (드롭 대상, 머무는 동안 구간 강조), 폴더 트리 (컨트롤 기본 기능이 없을 때만 드래그 · 드롭). U4 칼럼뷰 · U5 pane 간은 같은 C-15 재사용. Winder 화면 드롭 대상에서 UNC · 원격 · 알 수 없는 드라이브 (U2 드라이브 종류 표) 위치는 제외 (효과 없음, 셸 드롭 처리 호출 없음). 네트워크 폴더로의 드롭은 기본 보기 기본 기능 (NFR Design Q3-A) |

## 9. 작업 실행 · 진행 · 결과 (C-13, C-16, 설계 Q8-B)

| ID | 규칙 |
| --- | --- |
| BR-O-33 | BR-F-38 변경 (Q8-B): Winder 조작마다 전용 STA 스레드 1개에서 실행 (끝나면 종료), 동시 실행, 보기 작업 풀과 분리. `Op(n)` 고유 key 유지 (대체 · 폐기 없음, BR-F-32). 동시 8건 초과 시 Warn 로그만 (제한 없음) |
| BR-O-34 | 진행률 · 취소 = Windows 진행률 대화상자 (셸이 일정 시간 뒤 표시, 여러 작업 함께 표시, 취소 버튼). Winder 별도 진행 표시 없음. 상태 표시줄 "파일 작업 {0}건 진행 중" = Winder 조작 수 (`ActiveOps.winder`) |
| BR-O-35 | 결과: 완료 · 일부 중단 (취소 · 건너뛰기) = 안내 없음, 실패 중 작업 시작 전 실패 (원본 사라짐 · 대상 없음 · 클립보드 비었음) 만 배너 `OpNotStarted`. 항목별 오류 (접근 거부 · 사용 중 · 권한 상승) 는 Windows 대화상자가 이미 처리해 배너 없음. 모든 결과 로그 (조작 종류 · 항목 수 · 결과 · 걸린 시간, Info / 실패 Warn, NFR-10). 결과 Info 줄은 release 에서도 조작 1건당 1줄 기록 (강제 기록, O24 결함 D-3) |
| BR-O-36 | 조작 후: 결과 항목 (`CompletedOp::Done.created`) 이 있고 출처 pane 이 그 대상 폴더를 보고 있으면 `SelectItems` (첫 항목 보이게). 셸 위임 (붙여넣기 · 드롭) 은 결과 항목을 모르므로 셸 · 기본 보기 동작에 맡김. 목록 갱신 = 셸 변경 알림 (강제 새로 고침 없음). 이름 바꾼 항목이 현재 폴더면 U2 `LocationRenamed` (BR-N-16) |

## 10. 창 닫기 중 작업 (C-01, C-21, 설계 Q6-A)

| ID | 규칙 |
| --- | --- |
| BR-O-37 | 창 닫기 요청 (Ctrl+W · 닫기 버튼 · Alt+F4) 때 `ActiveOps` (Winder 조작 수 + 셸 프로세스 참조 수) 가 0 이면 바로 종료 (U1 그대로). 0 이 아니면 닫기 처리 (이후 U6 세션 저장 포함) 뒤 창 숨김 (`Closing`), 메시지 루프 유지, Windows 진행률 창은 그대로 → 모두 0 이 되면 종료 (코드 0). 숨김 상한 시간 없음 |
| BR-O-38 | 셸 프로세스 참조 = 공개 API 로 프로세스에 등록한 참조 객체의 참조 수 (기본 보기 기본 기능 · 셸 드롭 처리 · 셸 복사 엔진이 작업 중 잡음). 로그오프 · Windows 종료는 막지 않음 (Windows 처리). 숨김 중 실행 단축키 · Ctrl+N 은 새 프로세스라 영향 없음 |

## 11. 단축키 · 문자열 · 명령 모음 (C-08, C-10, C-21)

| ID | 규칙 |
| --- | --- |
| BR-O-39 | U3 키 표 추가분: `View` (기본 보기) = 추가 없음 (전달, BR-O-18 조건부 제외, 붙여넣기 키는 단축키 표 앞에서 화면 계층이 가로챔 = BR-O-01 예외). `Tree` · `AddressBar` · `Other` = Ctrl+Z → `Undo`, Ctrl+Y → `Redo` (BR-O-20). `Column` (Winder 화면) = Ctrl+C · X · V, F2, Delete, Shift+Delete, Ctrl+Shift+N, Alt+Enter, 메뉴 키 · Shift+F10, Ctrl+Z · Y → 해당 동작. 트리는 컨트롤 기본 기능이 없는 키만 추가. `find_conflicts` = 빈 목록 유지 (BR-N-56) |
| BR-O-40 | 새 UI 문구 (버튼 이름 · 도움말, 새 폴더 이름, 금지 문자 안내, 작업 시작 실패, 상태 표시줄 작업 수) = `StrKey` 표 (BR-N-57). 자동 검사 BR-N-59 그대로 |
| BR-O-41 | 명령 모음 파일 조작 버튼 (Q1-A, Windows 11 탐색기 순서): 새 폴더 · 잘라내기 · 복사 · 붙여넣기 · 이름 바꾸기 · 삭제 (휴지통) · 속성. 보기 · 정렬 · 그룹 · 표시 (U2) 앞에 둠. 실행 취소 버튼 없음 (Ctrl+Z). 대상 = 활성 pane 의 활성 화면. 변경 (2026-12-27, 사용자 요청): 보통 폭에서 파일 조작과 메뉴 묶음 사이 24 DIP, [설정] 은 오른쪽 끝 |
| BR-O-42 | 버튼 활성 (`command_states`): 새 폴더 = `file_system`, 잘라내기 · 복사 · 삭제 = 선택 1개 이상, 이름 바꾸기 = 선택 1개 이상 (여러 개면 기본 보기의 여러 항목 이름 바꾸기), 붙여넣기 = BR-O-10, 속성 = 항상 (선택 없음 = 현재 폴더). 이동 중 · 검색 준비 중에도 현재 위치 기준으로 판정 (속성 P-04) |

## 12. 문서 모순 · 보완 처리

질문 단계에서 찾은 불일치와 처리. "제안 문구" = 상위 문서에 반영할 정확한 문구

- 반영 상태: 제안 1 ~ 7 모두 상위 문서에 반영 완료 (2026-12-08T12:21:15Z). 변경 이력 표가 있는 문서 (U1 · U2 business-rules.md) 에는 이력 행 추가, stories.md · component-methods.md · components.md · unit-of-work.md 는 이력 표 없음

| # | 불일치 | 처리 | 상위 문서 수정 |
| --- | --- | --- | --- |
| 1 | FR-03 실행 취소 대상에 복사 포함, AC-07-1 에는 복사 없음 | 복사도 대상 (셸 기록 합류, BR-O-05) | stories.md AC-07-1 (제안 1) |
| 2 | C-09 `record` · `pop_undo` · `inverse_of`, C-13 `execute_undo` = 앱 자체 기록 전제 (FR-03 S7 재합의와 충돌, 문서가 U3 재정의로 미룸) | C-09 = `undo_route` 만, C-13 `execute_undo` 삭제 · `set_clipboard` · `paste` 추가 (BR-O-08 · 09 · 20) | component-methods.md C-09 · C-13, components.md C-09 행 (제안 2 · 3) |
| 3 | BR-F-38 "U3 조작도 직렬 큐 1개" vs 기본 보기 기본 기능 조작은 동시 실행 | 조작별 전용 스레드 동시 실행 (Q8-B, BR-O-33) | U1 business-rules.md BR-F-38 (제안 4) |
| 4 | unit-of-work U3 책임 "기본 보기가 아닌 화면의 호출 방법 확인" vs U3 에 그런 화면 없음 (칼럼뷰 = U4) | debug 칼럼뷰 시험 패널로 확인, 결과 = U4 입력 (BR-O-22) | unit-of-work.md U3 책임 (제안 5) |
| 5 | AC-05-1 "Windows 설정의 확인 대화상자 동작을 따름" vs BR-F-50 에 확인 설정 규칙 없음, U1 코드는 항상 확인 생략 | 설정을 조작마다 읽어 결정 (BR-O-11), 코드 수정은 U3 Code Generation | U1 business-rules.md BR-F-50 (제안 6) |
| 6 | BR-N-52 기본 보기 전달 키 목록에 Ctrl+Y (다시 실행) 없음 (표에 없는 키는 어차피 전달되어 동작 차이는 없음) | Ctrl+Y 명시, 기본 보기 밖 Ctrl+Z · Y 경로 추가 (BR-O-20 · 39) | U2 business-rules.md BR-N-52 (제안 7) |
| 7 | 계획 파일의 질문 표시 기호가 CLAUDE.md "문서 이모지 금지" 와 충돌 | 처리 완료: 계획 파일은 "[중요]" 로 교체됨, 이후 문서도 "[중요]" 사용 | 불필요 |

제안 문구 (기존 행 · 줄을 그대로 교체, 반영 완료)

1. `aidlc-docs/inception/user-stories/stories.md` US-07 의 AC-07-1:

```text
- **AC-07-1** (수동) Given 직전에 이동 · 복사 · 이름 바꾸기 · 휴지통 삭제 · 새 폴더를 실행함 (기본 보기 기본 기능 또는 Winder 명령 모음), When Ctrl+Z, Then 해당 조작이 되돌려짐 (되돌리는 방식은 Windows 셸 실행 취소 기록 동작, FR-03)
```

2. `aidlc-docs/inception/application-design/component-methods.md` C-09 절 전체:

```text
### C-09 UndoJournal
- S7 재합의 (FR-03): 앱 자체 실행 취소 기록 없음. 역할 = 실행 취소 · 다시 실행 요청을 포커스 영역별 셸 실행 취소 호출 경로로 연결 (U3 설계 BR-O-19 ~ 22). 기본 보기가 아닌 화면 (칼럼뷰) 경로는 U3 Code Generation 확인 결과로 U4 에서 확정

| 메서드 | 목적 | 입력 | 출력 |
| --- | --- | --- | --- |
| `undo_route(focus: KeyContext, active_pane: PaneId) -> UndoRoute` | 실행 취소 · 다시 실행 경로 결정 (기본 보기 직접 · 활성 pane 기본 보기로 전달 · 입력란 글자 취소 · 기본 보기가 아닌 화면) | 포커스 영역, 활성 pane | 경로 |
```

   같은 파일 C-13 표: `execute_undo` 행 삭제, 아래 2행 추가

```text
| `set_clipboard(items, intent: ClipIntent)` | 복사 · 잘라내기: 셸 데이터 객체 + "Preferred DropEffect" 를 Windows 클립보드에 둠 (U3 BR-O-08) | 항목, 복사 / 잘라내기 | - |
| `paste(target: &Location, owner) -> Result<CompletedOp, AppError>` | 클립보드 데이터를 대상 폴더의 셸 드롭 처리에 전달 (가상 파일 포함, U3 BR-O-09) | 대상 폴더, 소유 창 | 완료 조작 |
```

3. `aidlc-docs/inception/application-design/components.md` C-09 행:

```text
| C-09 | UndoJournal | 실행 취소 연결 (FR-03). 앱 자체 기록 없음: Winder 파일 조작은 Windows 셸 실행 취소 기록에 합류 (기록 범위 · 건수는 셸이 정함). 역할 = 포커스 영역별 셸 실행 취소 호출 경로 결정 (U3 BR-O-19 ~ 22, 칼럼뷰 경로는 U3 확인 결과로 U4 확정) | `undo_route` |
```

4. `aidlc-docs/construction/foundation/functional-design/business-rules.md` BR-F-38:

```text
| BR-F-38 | 파일 조작 작업은 보기 작업 스레드 풀과 분리해 조작마다 전용 STA 스레드 1개에서 실행 (동시 실행, 기본 보기 · 탐색기와 같음, U3 설계 Q8-B · BR-O-33). `Op(n)` key 는 제출마다 고유, 대체 · 폐기 없음. 열거 지연에 막히지 않음 |
```

5. `aidlc-docs/inception/application-design/unit-of-work.md` U3 의 책임 줄:

```text
- **책임**: 복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더, 실행 취소 (Windows 셸 실행 취소 기록 합류: 기록 범위 · 건수 실측 문서화, 기본 보기가 아닌 화면의 호출 방법은 debug 칼럼뷰 시험 패널로 확인해 U4 입력으로 넘김), 컨텍스트 메뉴 · 속성 · 연결 프로그램, 다른 앱과 드래그앤드롭
```

6. `aidlc-docs/construction/foundation/functional-design/business-rules.md` BR-F-50:

```text
| BR-F-50 | 휴지통 삭제 = `IFileOperation` + `FOFX_RECYCLEONDELETE` + `FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD` + `FOF_WANTNUKEWARNING` (TV-06 확정: Winder 자체 삭제도 셸 실행 취소 기록에 합류해 기본 보기 Ctrl+Z 로 되돌림, FR-03). 확인 대화상자 = Windows 휴지통 속성 "삭제 확인 대화 상자 표시" 를 조작마다 읽어 꺼져 있을 때만 `FOF_NOCONFIRMATION` (AC-05-1, U3 BR-O-11). `PostDeleteItem` 이 주는 항목 = 휴지통 안 물리 파일 (`$R...`, 휴지통 목록 항목 아님) → 작업 시작 직전 시각과 그 파일 시스템 경로를 `RecycledRecord` 에 기록 (리뷰 H6) |
```

7. `aidlc-docs/construction/navigation/functional-design/business-rules.md` BR-N-52:

```text
| BR-N-52 | 포커스별 우선순위: 주소창 편집 · 검색창 = 글자 편집 키 (Backspace · Delete · 방향 · Home · End · Ctrl+A · Ctrl+C · X · V · Z · Y 등) 는 입력란이 처리, 표의 전역 키만 Winder 처리. 기본 보기 = 표를 먼저 보고 없으면 기본 보기 가속키로 전달 (U1 확인, 파일 조작 키 Ctrl+C · X · V · Z · Y, F2, Delete, Shift+Delete, Ctrl+Shift+N, Alt+Enter, Enter). 트리 = 표 먼저, 없으면 트리 컨트롤. 기본 보기 밖 Ctrl+Z · Y 경로와 Winder 화면 파일 조작 키는 U3 BR-O-20 · 39 |
```

## 13. 넘겨받은 항목 · 다음 단계로 넘기는 항목

넘겨받은 항목 처리

| 출처 | 내용 | 처리 |
| --- | --- | --- |
| U1 verification-report M-06 | 앱 휴지통 삭제 뒤 기본 보기 Ctrl+Z (U1 화면으로 확인 불가) | U3 수동 확인 목록에 포함: 명령 모음 삭제 (BR-O-05 · 11) → 기본 보기 Ctrl+Z (BR-O-20) |
| U1 M-08 · M-09, requirements 9절 위험 (기록 범위) | 탐색기 Ctrl+Z 공유, 재시작 후 Ctrl+Z, 건수 | BR-O-21 실측 항목, 결과를 FR-03 · U3 verification-report 에 기록 |
| requirements 9절 위험 (FR-09) | 기본 보기가 아닌 화면의 셸 실행 취소 호출 방법 | BR-O-22 확인 순서, U3 Code Generation 에서 debug 칼럼뷰 시험 패널로 확인 → U4 입력 |
| component-methods C-09 · C-13 | 당초 메서드 (`record` · `pop_undo` · `inverse_of` · `execute_undo`) | 재정의 (12절 #2) |
| U1 코드 `winder-shell/src/recycle.rs` | 휴지통 삭제가 항상 확인 생략 | BR-O-11 로 수정 (U3 Code Generation) |
| U1 `UndoRecycle` · `RecycleState.last` | 앱 복원 화면 노출 여부 | debug 전용 유지 (BR-O-23) |
| U2 BR-N-52 | 파일 조작 키 완성 (U3) | BR-O-01 (기본 보기 전달 유지), BR-O-20 · 39 (기본 보기 밖 · Winder 화면) |
| U2 verification U2-M14 · K-13 | zip 내부 복사 (AC-12-2), 복사 시작 중 UI 응답 | BR-O-01 (Windows 압축 폴더 기능), 수동 확인 U3 목록, UI 응답 측정은 U3 NFR Requirements · Build and Test 회귀 |

NFR Requirements (U3) 로 넘기는 항목

| 항목 | 내용 |
| --- | --- |
| UI 스레드 시간 | 클립보드 쓰기 (BR-O-08) · 클립보드 형식 조회 (BR-O-10) · 메뉴 외 UI 스레드 작업 50ms 이하 측정 방법 |
| 긴 조작 중 응답 | 대용량 복사 · zip 복사 (K-13) 진행 중 탐색 · 다른 조작의 UI 응답 (AC-33-2) |
| 동시 조작 | 동시 조작 수 · 스레드 수 기준 (BR-O-33 Warn 기준 8건 확인) |
| 숨김 프로세스 | `Closing` 상태 메모리 · 종료 지연 기록 방법 (BR-O-37) |

## 14. 스토리 AC 반영

| AC | 반영 규칙 · 흐름 (흐름 = business-logic-model 절 번호) |
| --- | --- |
| AC-04-1 | BR-O-01, BR-O-05 · 07, BR-O-08 · 09, BR-O-34, 흐름 1 · 2 |
| AC-04-2 | BR-O-01, BR-O-08 · 09 (잘라내기 = 이동), 흐름 2 |
| AC-04-3 | BR-O-07 (충돌 자동 처리 금지 → Windows 충돌 대화상자), 흐름 2 |
| AC-04-4 | BR-O-08 · 09 (셸 데이터 객체 · 셸 붙여넣기), 흐름 2 |
| AC-04-5 | BR-O-03 (자동 검사), BR-O-06 · 속성 P-01 |
| AC-05-1 | BR-O-11, BR-O-05, 흐름 3 |
| AC-05-2 | BR-O-12, BR-O-07, 흐름 3 |
| AC-05-3 | BR-O-13, 흐름 3 |
| AC-06-1 | BR-O-14 (기본 보기), BR-O-15 (Winder 화면), 흐름 4 |
| AC-06-2 | BR-O-14, BR-O-15 · 16, 속성 P-02, 흐름 4 |
| AC-06-3 | BR-O-17 · 18, 흐름 5 |
| AC-07-1 | BR-O-19 · 20, BR-O-05, M-06 (13절), 흐름 6 |
| AC-07-2 | BR-O-21, 흐름 6 |
| AC-08-1 | BR-O-24 · 26 · 27, 흐름 7 |
| AC-08-2 | BR-O-28, 흐름 7 |
| AC-08-3 | BR-O-28, BR-O-27 (폴더 열기), 흐름 7 |
| AC-08-4 | BR-O-25, 흐름 7 |
| AC-09-1 | BR-O-29, BR-O-30, 흐름 8 |
| AC-09-2 | BR-O-29, BR-O-31, 흐름 8 |
| AC-09-3 | BR-O-29, BR-O-31 · 32, 흐름 8 |
| AC-12-2 (U2 이관) | BR-O-01, 수동 확인 U2-M14 (13절) |
| AC-33-2 · AC-33-4 (U3 회귀) | BR-O-33 (조작 = 작업 스레드), BR-O-08 · 10 (UI 스레드 작업 범위), BR-O-25 (메뉴 = NFR-03 예외), 측정 = 13절 NFR Requirements 항목 |

- 미반영 AC = 없음. AC-09-1 ~ 3 · AC-08-1 의 기본 보기 부분은 Windows 기본 기능이라 U3 는 수동 확인만 (자동 시험 대상 아님)

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T12:16:09Z | 작성 (BR-O-01 ~ 42, 문서 모순 7건 처리 · 제안 문구 7건, 넘겨받은 항목 8건, NFR Requirements 항목) | file-operations-functional-design-plan.md Q1 ~ Q8 답변 · AI 판단 항목 |
| 2026-12-08T12:21:15Z | 12절 제안 1 ~ 7 상위 문서 반영 완료 표시 | 코디네이터 요청, U3 Functional Design (질문 답변 2026-12-08T12:13:30Z, business-rules.md §12) |
| 2026-12-08T12:35:40Z | BR-O-32 에 Winder 화면 드롭 대상의 원격 위치 제외 추가 | U3 NFR Design Q3-A (사용자 승인, file-operations-nfr-design-plan.md) |
| 2026-12-08T15:42:26Z | BR-O-01 (기본 보기 Ctrl+V · Shift+Insert 를 Winder 붙여넣기로 가로챔), BR-O-31 (breadcrumb 놓기 = Winder 복사 · 이동 조작), BR-O-35 (결과 Info 줄 release 기록), BR-O-39 (붙여넣기 키 참조) | O24 결함 D-1 · D-2 · D-3 수정, 사용자 결정 A (audit 2026-12-08T15:17:44Z), verification-report.md 3절 |
