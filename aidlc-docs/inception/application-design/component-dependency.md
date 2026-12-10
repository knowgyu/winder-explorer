# 컴포넌트 의존성 (Component Dependency)

## crate 의존 방향

```mermaid
flowchart LR
    APP["winder-app"] --> UI["winder-ui"]
    APP --> SHELL["winder-shell"]
    APP --> CORE["winder-core"]
    UI --> SHELL
    UI --> CORE
    SHELL --> CORE
```

텍스트 대안: app → ui, shell, core / ui → shell, core / shell → core / core → 없음. 역방향 · 순환 없음

## crate 간 의존성 매트릭스

행이 열에 의존 (O = 의존, - = 없음)

| 사용하는 쪽 \ 사용되는 쪽 | core | shell | ui | app |
| --- | --- | --- | --- | --- |
| core | - | - | - | - |
| shell | O | - | - | - |
| ui | O | O | - | - |
| app | O | O | O | - |

## 컴포넌트 간 주요 의존

| 컴포넌트 | 의존 대상 | 통신 방식 |
| --- | --- | --- |
| C-01 WindowStore | C-02, C-03, C-04, C-05, C-08, C-09 | 같은 crate 함수 호출 (순수) |
| C-11 ShellGateway | C-12, C-05 (Item 타입) | 함수 호출 |
| C-13 FileOperations | C-12, C-09 (CompletedOp · UndoPlan 타입) | 함수 호출 |
| C-14 ContextMenuHost | C-12, C-11 | 함수 호출, 창 메시지 전달 |
| C-15 DragDrop | C-12, C-11 | COM 콜백 → ErrorBoundary → `Command` 전달 |
| C-16 TaskRunner | C-12 | 작업 스레드 → UI 스레드 메시지 (`PostMessage`) |
| C-18 LaunchHotkey | C-12, C-17 | 함수 호출. 상주 실행 모드 = 메시지 전용 창 (`WM_HOTKEY`) → 새 프로세스 실행 (`CreateProcess`) |
| C-19 AtomicFile | (std 파일 API) | 함수 호출 |
| C-21 MainWindow | C-01, C-22, C-27, C-30, C-32, 서비스 S-01 ~ S-09 | 창 메시지, `Command` · `Effect` |
| C-22 PaneView | C-23, C-24, C-28, C-29, C-25 | 자식 창 · 함수 호출 |
| C-23 ExplorerBrowserHost | C-11, C-12 | COM (`IExplorerBrowser`, 이벤트 콜백) |
| C-24 ColumnView | C-34, C-04 (표시용 상태), C-11 (아이콘), C-15, C-14 | 함수 호출, 창 메시지 |
| C-27 NavTree | C-11, C-12 | COM (`INameSpaceTreeControl`, 이벤트 콜백) |
| C-30 ThemeManager | C-06, C-34 | 함수 호출, 시스템 설정 변경 메시지 |
| C-33 AppHost | 모든 crate | 조립 |

- ui 는 셸 COM 이벤트를 직접 상태에 반영하지 않고 반드시 `Command` 로 변환해 WindowStore 를 거침 → 상태 변경 경로 1개 유지
- shell 은 ui 를 모름. 결과는 콜백 · 메시지로만 전달

## 스레드 경계

| 스레드 | 실행 컴포넌트 | 규칙 |
| --- | --- | --- |
| UI 스레드 (STA, 1개) | C-01, C-21 ~ C-32, C-34, 컨텍스트 메뉴 · 드래그앤드롭 · `IExplorerBrowser` · `INameSpaceTreeControl` | 단일 작업 50ms 이하 (NFR-03, 예외: 셸 컨텍스트 메뉴 생성 · 실행 = 생성 전 대기 커서), 파일 I/O · 열거 · 경로 해석 (`SHParseDisplayName` · `SHCreateItemFromParsingName`) 금지 (BR-F-82). 기본 보기 이동 · 트리 펼치기는 비동기 호출 (BR-F-83) |
| 셸 작업 스레드 풀 (STA, 고정 개수) | C-11 경로 해석 · 도달성 확인 · 열거 · 썸네일 · 검색, C-13 파일 조작 (대화상자 소유 창은 UI 창) | 취소 토큰 확인, 결과는 메시지로만 전달 (경로 해석은 성공한 항목 (PIDL) 만) |
| 저장 작업 | C-19 (세션 · 설정 저장) | 작업 스레드에서 실행, 디바운스 2초 |
| 실행 단축키 상주 프로세스 (별도 프로세스, 켠 경우 사용자 세션당 1개) | C-18 상주 실행 모드 | 창 없음 (메시지 전용 창), 키보드 훅 없음, `WM_HOTKEY` 마다 새 Winder 프로세스 실행만 (BR-F-48, NFR-18) |

## 데이터 흐름

```mermaid
flowchart LR
    Input["입력 (마우스 · 키 · 셸 이벤트)"] --> Cmd["Command"]
    Cmd --> Store["WindowStore reduce"]
    Store --> State["새 WindowState"]
    Store --> Eff["Effect 목록"]
    State --> Render["UI 반영"]
    Eff --> Svc["서비스"]
    Svc --> Task["TaskRunner 작업 스레드"]
    Task --> Result["결과 · 실패 · 지연"]
    Result --> Cmd
```

텍스트 대안: 입력 → Command → WindowStore reduce → (새 상태 → UI 반영) + (Effect → 서비스 → 작업 스레드 → 결과를 다시 Command 로)

## 순환 의존 점검

- crate 수준: 순환 없음 (위 매트릭스가 하삼각)
- 컴포넌트 수준: shell → ui 의존 없음, core → 다른 crate 의존 없음. 셸 이벤트 → ui 전달은 콜백 · 메시지 (의존 역전) 로 처리
