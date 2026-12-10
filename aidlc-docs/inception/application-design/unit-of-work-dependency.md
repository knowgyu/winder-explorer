# Unit 의존성 (Unit of Work Dependency)

## 의존성 매트릭스

행이 열에 의존 (O = 의존, - = 없음)

| 사용하는 쪽 \ 사용되는 쪽 | U1 foundation | U2 navigation | U3 file-operations | U4 column-view | U5 split-view | U6 settings-session |
| --- | --- | --- | --- | --- | --- | --- |
| U1 foundation | - | - | - | - | - | - |
| U2 navigation | O | - | - | - | - | - |
| U3 file-operations | O | O | - | - | - | - |
| U4 column-view | O | O | O | - | - | - |
| U5 split-view | O | O | O | O | - | - |
| U6 settings-session | O | O | O | O | O | - |

## 의존 근거

| 의존 | 근거 |
| --- | --- |
| U2 → U1 | 시작 순서 · 오류 경계 · 작업 스레드 · ExplorerBrowserHost · NavTree 기반 (트리 ↔ 보기 연결 · 경로 해석 작업 스레드 · 비동기 이동 대기 표시 규칙 BR-F-80 ~ 83 포함) |
| U3 → U2 | 파일 조작 대상 선택 · 이동 후 갱신이 pane · 셸 항목 모델 필요 |
| U4 → U3 | 칼럼뷰 안 파일 조작 · 메뉴 · 드래그 (US-16) 가 U3 기능 재사용 |
| U5 → U3 | pane 간 드래그앤드롭 · 붙여넣기 (US-19) 가 U3 DragDrop · FileOperations 재사용 |
| U5 → U4 | pane 마다 칼럼뷰 보기 모드 선택 (AC-18-1) |
| U6 → U2 ~ U5 | 세션이 레이아웃 · pane · 칼럼 상태를 저장, 단축키 사용자 정의가 모든 명령 대상 |

## 진행 순서

```mermaid
flowchart LR
    U1["U1 foundation"] --> U2["U2 navigation"]
    U2 --> U3["U3 file-operations"]
    U3 --> U4["U4 column-view"]
    U4 --> U5["U5 split-view"]
    U5 --> U6["U6 settings-session"]
```

텍스트 대안: U1 → U2 → U3 → U4 → U5 → U6 (직렬)

## 점검
- 순환 의존: 없음 (매트릭스가 하삼각)
- 순서 일치: 모든 unit 이 자기가 의존하는 unit 보다 뒤에 옴
- 공유 자원: 4 crate 를 모든 unit 이 함께 수정. 직렬 진행이라 충돌 없음. 각 unit Code Generation 은 앞 unit 의 공개 인터페이스를 깨지 않는 것을 원칙으로 하고, 깨야 하면 계획에 명시
