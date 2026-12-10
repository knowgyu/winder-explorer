# Application Design (통합)

세부 문서: `components.md`, `component-methods.md`, `services.md`, `component-dependency.md`

## 1. 설계 결정 요약

| 항목 | 결정 | 출처 |
| --- | --- | --- |
| 코드 구조 | Rust workspace 4 crate: `winder-core` / `winder-shell` / `winder-ui` / `winder-app` | 설계 Q1-A |
| 상태 관리 | 단방향 상태 흐름 (`Command` → 순수 `reduce` → 상태 + `Effect`) | 설계 Q2-A |
| 스레드 | UI 스레드 (STA) + 셸 작업 STA 스레드 풀, async 런타임 없음 | 설계 Q3-A |
| 칼럼뷰 | Direct2D · DirectWrite 로 직접 만든 컨트롤 (렌더링 · 가상화 · 스크롤 · 키보드 · 입력 검색 직접 구현, 이름 편집만 Edit 컨트롤 덧씌우기로 한글 IME 지원) | 설계 Q4-B (사용자 변경) |
| 기본 보기 | `IExplorerBrowser` 내장 | requirements Q4-A |
| 폴더 트리 | `INameSpaceTreeControl`, 루트 = 즐겨찾기 · 내 PC | 설계 Q5-A |
| 셸 확장 방어 | 프로세스 안 오류 경계 (COM 오류 · 패닉) + 창마다 별도 프로세스, 미리보기는 Windows 별도 프로세스 (prevhost.exe) | 설계 Q6-A |
| 실행 취소 | Windows 셸 실행 취소 기록 합류 (앱 자체 기록 없음): Winder 가 하는 파일 조작도 셸 기록에 넣어 기본 보기의 Ctrl+Z 로 함께 되돌림, 기록 범위 · 건수는 셸이 정함. 당초 Q7-A (앱 자체 기록, 창 단위 최근 20건) 는 U1 스파이크 S5 (TV-06) 결과로 변경 | 설계 Q7-A → S7 재합의 |
| 파일 형식 | 설정 · 세션 = TOML | 설계 Q8-A |
| 위험 검증 | 첫 unit = 기술 검증 unit | 설계 Q9-A |

### AI 판단 항목

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 주소창 breadcrumb | 직접 구현 | 공개 breadcrumb 컨트롤 없음 |
| 색인 검색 결과 | 검색 결과 셸 폴더를 기본 보기 호스트에 표시 | Windows 기능 활용 |
| 창 간 설정 반영 | 저장 후 다른 창에 알림 메시지 → 다시 읽기 | AC-24-1, AC-25-1 |
| 세션 파일 | 창 (프로세스) 마다 1개, 정상 종료 시 삭제, 주인 프로세스 없는 파일 = 비정상 종료 | FR-16 |
| Ctrl+N | 새 창 = 새 프로세스 | AC-26-1 |
| 칼럼뷰 접근성 | 1차는 화면 낭독기 (UI Automation) 지원 제외, 2차 후보 | 칼럼뷰 직접 구현 (Q4-B) 으로 생긴 범위. requirements.md 에 접근성 요구 없음. 사용자 확인 필요 |

## 2. 컴포넌트 개요

| crate | 컴포넌트 |
| --- | --- |
| winder-core | C-01 WindowStore, C-02 LayoutModel, C-03 PaneModel, C-04 ColumnModel, C-05 ItemModel, C-06 SettingsModel, C-07 SessionModel, C-08 Keymap, C-09 UndoJournal, C-10 Strings |
| winder-shell | C-11 ShellGateway, C-12 ErrorBoundary, C-13 FileOperations, C-14 ContextMenuHost, C-15 DragDrop, C-16 TaskRunner, C-17 SystemPaths, C-18 LaunchHotkey, C-19 AtomicFile, C-20 Logger |
| winder-ui | C-21 MainWindow, C-22 PaneView, C-23 ExplorerBrowserHost, C-24 ColumnView, C-25 PreviewPane, C-26 DetailsPane, C-27 NavTree, C-28 AddressBar, C-29 SearchBox, C-30 ThemeManager, C-31 SettingsDialog, C-32 InstanceNotifier, C-34 RenderContext |
| winder-app | C-33 AppHost |

서비스: S-01 Navigation, S-02 FileOperation, S-03 ShellInteraction, S-04 Search, S-05 Preview, S-06 Session, S-07 Settings, S-08 Hotkey, S-09 Lifecycle (`services.md`)

## 3. 기술 검증 항목 (첫 unit 대상)

| ID | 검증 내용 | 성공 기준 | 실패 시 대응 |
| --- | --- | --- | --- |
| TV-01 | Windows 가 다크 모드일 때 기본 보기 · 폴더 트리 · 제목 표시줄 · 칼럼뷰가 라이트로 일관 표시되는지, Mica 가 보이는 영역 (공개 API 만, FR-17 제외 · FR-18 라이트 1종 재합의 반영) | 섞임 없이 라이트 일관 (AC-25-1). 단 제목 표시줄 · 창 테두리는 Windows 강조색 표시 설정을 따름 (BR-F-60, S7 재합의) | 섞이는 요소 목록화 후 재합의 |
| TV-02 | 실행 단축키 (Win+E 대체, S7 재합의): 창 없는 상주 프로세스의 조합 등록 (`RegisterHotKey`) · 누를 때마다 새 프로세스 실행, 자동 시작 (HKCU Run 값) 켜기 · 원복. 당초 Win+E 레지스트리 연결은 S2 에서 연결 실패 (build 26100.9278 이후 탐색기가 직접 실행 경로로 먼저 처리, 원복은 통과) → 사용자 결정 (2026-12-07T15:37:05Z) 으로 제외 | 단축키 입력 → 창 첫 프레임 300ms 이내 (NFR-01), 누를 때마다 새 프로세스 (FR-14), 끄기 후 Run 값 · 상주 프로세스가 켜기 전 상태로 복귀 (NFR-14) | 실행 방식 재검토 후 재합의 |
| TV-03 | Rust 에서 `IExplorerBrowser` · `INameSpaceTreeControl` · 컨텍스트 메뉴 (클래식 전체 메뉴, 하위 메뉴 포함) COM 연동, 호스팅 보기 안 F2 · Del · Ctrl+C · Ctrl+V 가속키 전달 | 기능 모두 한 창에서 동작, COM 콜백 패닉이 경계를 넘지 않음 | 해당 기능 구현 방식 재설계 |
| TV-04 | 콜드 스타트 · 메모리 | 창 첫 프레임 300ms 이내 + 첫 폴더 표시 완료 시각 기록 (`IExplorerBrowser` 포함), 1 pane 유휴 100MB 이하, 4개 `IExplorerBrowser` 동시 표시 메모리 기록 (U5 대비) | 지연 초기화 등 설계 보완, 미달 시 NFR 재합의 |
| TV-05 | Direct2D 칼럼뷰 기초 | 1천 항목 열 표시 · 스크롤 시 프레임 지연 없이 UI 스레드 50ms 이하, 셸 아이콘 비트맵 그리기, 테마 팔레트 교체 반영, Edit 덧씌우기 한글 이름 편집 | 렌더링 · 캐시 설계 보완 |
| TV-06 | 실행 취소 방식 (FR-03): `IFileOperation` + 셸 실행 취소 기록 합류 (`FOF_ALLOWUNDO` + `FOFX_ADDUNDORECORD`) 와 기본 보기 안 조작의 Ctrl+Z 동작, 휴지통 복원 (삭제 시 휴지통 안 $R 경로 기록 → 휴지통 목록 항목 `undelete`, BR-F-50 · 51) | 이 앱 · 기본 보기에서 한 조작이 한 가지 실행 취소 경로로 되돌려짐, 휴지통 파일 3개 원위치 복원 | FR-03 실행 취소 방식 확정 · 재합의 |
| TV-07 | 응답 없는 네트워크 경로 (끊긴 UNC · 매핑 드라이브) 에서 기본 보기 이동 · 폴더 트리 펼치기 · 컨텍스트 메뉴 | UI 스레드 차단 시간 측정, 다른 조작 가능 여부 (NFR-03 · NFR-06) | 사전 도달성 검사 · 작업 스레드 선행 바인딩 등 대응 설계 후 재합의 |

- Phase S 결과 (S1 ~ S6) · 재합의 (S7, 사용자 승인 2026-12-07T16:03:26Z) = `aidlc-docs/construction/foundation/spike-report.md`. TV-01 통과 (제목 표시줄 = 강조색 표시 설정), TV-03 · TV-04 통과, TV-02 = Win+E 제외 후 실행 단축키로 대체 (S2b 통과), TV-06 = 셸 실행 취소 기록 합류로 확정, TV-07 = 경로 해석 작업 스레드 · 비동기 이동 대기 표시 · 셸 메뉴 NFR-03 예외로 대응 (BR-F-82 · 83), TV-05 = Phase M

## 4. 스토리 ↔ 컴포넌트 배정

| 스토리 | 주 컴포넌트 | 서비스 |
| --- | --- | --- |
| US-01 주소창 · 이동 | C-28, C-03, C-11 | S-01 |
| US-02 폴더 트리 | C-27, C-11 | S-01 |
| US-03 보기 모드 · 정렬 | C-23, C-03 | S-01 |
| US-04 복사 · 이동 | C-13, C-09 | S-02 |
| US-05 삭제 | C-13 | S-02 |
| US-06 이름 바꾸기 · 새 폴더 | C-13, C-23, C-24 | S-02 |
| US-07 실행 취소 | C-09, C-13 | S-02 |
| US-08 컨텍스트 메뉴 · 속성 | C-14, C-11, C-12 | S-03 |
| US-09 다른 앱 드래그앤드롭 | C-15, C-23 | S-03 |
| US-10 이름 필터 | C-29, C-05 | S-04 |
| US-11 색인 검색 | C-29, C-11, C-23 | S-04 |
| US-12 zip 탐색 | C-11, C-23 | S-01 |
| US-13 칼럼뷰 열 탐색 | C-24, C-04, C-34 | S-01 |
| US-14 칼럼뷰 키보드 | C-24, C-04, C-08 | S-01 |
| US-15 칼럼뷰 미리보기 열 | C-24, C-25 | S-05 |
| US-16 칼럼뷰 파일 조작 | C-24, C-13, C-14, C-15 | S-02, S-03 |
| US-17 분할 레이아웃 | C-02, C-21 | - (core 상태) |
| US-18 pane 독립 상태 · UI 배치 | C-03, C-22, C-28, C-29 | S-01 |
| US-19 pane 간 드래그 · 포커스 | C-15, C-22, C-08 | S-02, S-03 |
| US-20 실행 단축키 켜기 · 끄기 · 조합 변경 | C-18, C-31 | S-08 |
| US-21 실행 단축키마다 새 프로세스 | C-33, C-18, C-21 | S-09 |
| US-22 새 창 시작 상태 | C-01, C-06, C-17 | S-06 |
| US-23 세션 복원 | C-07, C-19, C-17, C-33 | S-06 |
| US-24 폰트 (제외, FR-17) | - | - |
| US-25 라이트 테마 · 테마 구조 | C-30, C-21, C-34 | - (U1) |
| US-26 단축키 | C-08, C-31 | S-07 |
| US-27 설정 파일 · 한국어 | C-06, C-19, C-10 | S-07 |
| US-28 미리보기 창 | C-25, C-22 | S-05 |
| US-29 세부 정보 창 | C-26 | S-05 |
| US-30 느린 경로 격리 | C-16, C-03, C-22 | S-01 |
| US-31 셸 확장 오류 방어 | C-12, C-33 | S-09 |
| US-32 오류 로그 | C-20 | S-09 |
| US-33 성능 기준 | C-16, C-34, C-33 | S-09 |
| US-34 플랫폼 · 권한 · DPI | C-17, C-21, C-33 | S-09 |
| US-35 탭 (P2) | C-03, C-22 | S-01 |
| US-36 폴더 열기 연결 (P2) | C-18 | S-08 |
| US-37 설치 프로그램 (P2) | C-18, C-33 | S-08 |
| US-38 분할 프리셋 (P2) | C-07, C-02 | S-06 |
| US-39 프로세스 모드 (P2) | C-33 | S-09 |

스토리가 없는 컴포넌트 점검: C-10 (US-27), C-12 (US-08, US-31), C-16 (US-30, US-33), C-17 (US-22, US-23, US-34), C-19 (US-23, US-27), C-20 (US-32), C-32 (US-24, US-25 설정 전파), C-34 (US-13, US-24) → 모든 컴포넌트에 스토리 있음

## 5. 다음 stage 로 넘길 사항

- Units Generation: 첫 unit = 기술 검증 unit (TV-01 ~ TV-06), 이후 crate · 기능 영역 기준 분할
- Functional Design: 칼럼뷰 열 교체 규칙, 레이아웃 계산, 기록 규칙, 세션 디바운스 · 비정상 종료 판정, 시작 위치 대체 규칙, 실행 취소 연결 (S7 재합의로 셸 실행 취소 기록 합류 확정, 앱 역조작 규칙 없음), 속성 기반 테스트 대상 (AC-10-2, AC-13-2, AC-17-3, AC-23-5, AC-27-2)
- NFR Requirements: crate 후보 (Win32 바인딩, TOML 직렬화, PBT 프레임워크) - 추가 전 사용자 확인
