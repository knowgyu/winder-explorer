# Application Design 계획 (Application Design Plan)

## 입력
- `aidlc-docs/inception/requirements/requirements.md`
- `aidlc-docs/inception/user-stories/stories.md`, `personas.md`
- `aidlc-docs/inception/plans/execution-plan.md` (위험 4건, 기술 검증 항목 권고)

## 설계 범위 (초안, 질문 답변 후 확정)

| 후보 컴포넌트 | 주요 책임 | 관련 스토리 |
| --- | --- | --- |
| 앱 진입점 · 창 관리 | 프로세스 시작, 명령줄 해석, 최상위 창 생성, OS 버전 확인, DPI · Mica | US-21, US-22, US-34 |
| 레이아웃 · pane 관리 | 1 ~ 4 분할, 경계 조절, 활성 pane, pane 별 상태 | US-17 ~ US-19 |
| 기본 보기 호스트 | `IExplorerBrowser` 내장, 보기 모드 · 정렬 · 표시 옵션 | US-03 ~ US-09, US-12 |
| 칼럼뷰 | 열 구성 · 교체 규칙, 미리보기 열, 키보드 탐색 | US-13 ~ US-16 |
| 탐색 창 (폴더 트리) | 즐겨찾기 · 드라이브 · 네트워크 드라이브, 활성 pane 추종 | US-02 |
| 주소창 · 검색창 | breadcrumb, 경로 입력, 이름 필터, 색인 검색 | US-01, US-10, US-11 |
| 셸 연동 계층 | 셸 항목 열거, 아이콘 · 썸네일, 컨텍스트 메뉴, 드래그앤드롭, `IFileOperation`, 미리보기 처리기, 오류 방어 경계 | US-04 ~ US-09, US-15, US-31 |
| 작업 스레드 | 열거 · I/O · 검색 백그라운드 실행, 취소, UI 스레드로 결과 전달 | US-30, US-33 |
| 설정 · 세션 저장 | 설정 파일, 세션 상태, 원자적 저장, 비정상 종료 감지 | US-22 ~ US-27 |
| 시스템 연동 | Win+E 레지스트리 연결 · 원복 · 상태 진단 | US-20 |
| 테마 · 폰트 · 단축키 | 시스템 테마 감지, 앱 테마 적용, 폰트, 단축키 표 | US-24 ~ US-26 |
| 로그 | 오류 · 패닉 기록, 순환, 다중 프로세스 안전 | US-32 |

## 실행 체크리스트

### Part 1 - Planning
- [x] 맥락 분석 (requirements.md, stories.md, execution-plan.md)
- [x] 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (9개 모두 추천안, 모호함 없음)
- [x] 계획 승인 (2026-12-07T10:07:48Z, "추천대로")

### Part 2 - Generation
- [x] Step 1: components.md - 컴포넌트 정의 · 책임 · 인터페이스
- [x] Step 2: component-methods.md - 메서드 시그니처 · 입출력 (상세 규칙은 Functional Design)
- [x] Step 3: services.md - 서비스 (오케스트레이션) 정의 · 상호작용
- [x] Step 4: component-dependency.md - 의존성 매트릭스 · 통신 패턴 · 데이터 흐름
- [x] Step 5: 기술 검증 항목 (위험 4건 + 질문 답변에서 생긴 항목) 정의
- [x] Step 6: application-design.md - 통합 문서 (스토리 ↔ 컴포넌트 배정표 포함)
- [x] Step 7: 완전성 · 일관성 검증 (모든 스토리 배정, 순환 의존 없음, 메서드 ↔ 책임 일치)

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. 🔴 표시는 사용자 판단이 특히 중요한 질문

## Question 1
코드 구조 (Rust workspace 의 crate 분할) 는?

A) 계층형 4 crate - `core` (순수 로직 · 상태 모델, Windows 의존 없음, 단위 · 속성 기반 테스트 집중) / `shell` (Win32 · COM 연동, 오류 방어 경계) / `ui` (창 · 컨트롤 · 렌더링) / `app` (진입점 · 조립)

B) 단일 crate + 모듈 분리

C) 기능별 crate (탐색 · 칼럼뷰 · 분할 · 설정 등 기능마다 crate)

X) Other (please describe after [Answer]: tag below)

**추천**: A (Windows 의존이 없는 `core` 를 분리해야 테스트가 쉽고 안정적, unsafe 코드를 `shell` 로 가둠)

[Answer]: A (사용자 "추천대로" 응답)

## Question 2
UI 상태 관리 방식은?

A) 단방향 상태 흐름 - 창 상태 전체를 하나의 상태 객체로 두고, 사용자 입력 · 작업 결과를 "명령" 으로 만들어 `core` 의 상태 갱신 함수에 넣은 뒤, 바뀐 부분만 UI 에 반영 (Elm · Redux 와 비슷)

B) 컨트롤별 상태 보유 - 각 UI 컨트롤 (pane, 칼럼뷰 등) 이 자기 상태를 갖고 서로 직접 호출

X) Other (please describe after [Answer]: tag below)

**추천**: A (상태 갱신이 순수 함수가 되어 속성 기반 테스트 (AC-13-2, AC-17-3 등) 와 세션 저장 · 복원이 쉬움)

[Answer]: A (사용자 "추천대로" 응답)

## Question 3
스레드 구조는?

A) UI 스레드 1개 (STA) + 셸 작업용 STA 작업 스레드 풀 (고정 개수) + 결과는 UI 스레드에 메시지로 전달. 별도 async 런타임 없음

B) A + async 런타임 (tokio 등) 으로 작업 관리

C) UI 스레드 + 작업마다 스레드 생성

X) Other (please describe after [Answer]: tag below)

**추천**: A (Windows 셸 API 는 대부분 STA 스레드를 요구, async 런타임은 시작 시간 · 메모리 (NFR-01, NFR-04) 에 불리하고 이점 작음)

[Answer]: A (사용자 "추천대로" 응답)

## Question 4 🔴
칼럼뷰의 각 열은 어떻게 구현합니까? (Finder 스타일 결정과 연결)

A) Windows 기본 ListView (가상 모드) 를 열마다 하나씩 쓰고 직접 그리기 (custom draw) 로 Finder 스타일 적용 - 열 구분선 · 폴더 화살표 · 미리보기 열 구현 가능. 키보드 탐색 · 입력 검색 · 제자리 이름 편집 (한글 입력 포함) · 접근성 · 대용량 가상화는 Windows 가 제공. 다크 모드는 Windows 11 의 공개되지 않은 테마 이름에 의존

B) Direct2D · DirectWrite 로 직접 만든 컨트롤 - 외형 · 다크 모드 · 폰트 · 애니메이션 완전 통제 (Finder 느낌을 가장 잘 냄). 대신 키보드 탐색 · 입력 검색 · 이름 편집 · 스크롤 · 접근성 · 가상화를 모두 직접 구현 (개발 비용 · 버그 위험 큼)

X) Other (please describe after [Answer]: B (2026-12-07T10:09:35Z 사용자 변경: "아니다 칼럼뷰 열 구현 직접해." 최초 "추천대로" = A 에서 변경)

**추천**: A (결정한 Finder 스타일 범위 (확인 Q3-A) 는 A 로 충분, Windows 기본 동작을 그대로 얻어 안정성 최우선 요구에 맞음. 다크 모드 방식은 기술 검증 항목에 포함)

[Answer]: A (사용자 "추천대로" 응답)

## Question 5
폴더 트리 (탐색 창) 는 어떻게 구현합니까?

A) Windows 기본 탐색 창 컨트롤 (`INameSpaceTreeControl`) - 기본 탐색기와 같은 트리, 셸 아이콘 · 네트워크 드라이브 · 드래그앤드롭 · 컨텍스트 메뉴 기본 제공, 표시할 루트 (즐겨찾기 · 내 PC) 를 직접 지정 가능

B) Windows 기본 TreeView 에 셸 항목을 직접 채움 - 표시 항목 통제 자유로움, 셸 기능은 개별 연동

X) Other (please describe after [Answer]: tag below)

**추천**: A (Windows 11 기본 기능 최대 활용 요구와 일치, 루트 지정으로 "홈" · "네트워크" 제외 가능 (AC-02-1))

[Answer]: A (사용자 "추천대로" 응답)

## Question 6
외부 셸 확장 오류 방어 (NFR-08) 수준은?

A) 프로세스 안 방어 + 창마다 별도 프로세스 - 모든 셸 호출을 오류 경계 함수로 감싸 COM 오류 · Rust 패닉을 오류로 변환. 미리보기는 Windows 가 이미 별도 프로세스 (prevhost.exe) 에서 실행. 네이티브 비정상 종료는 막지 못하므로 그 창만 종료되고 세션 복원으로 대응 (US-31)

B) A + 썸네일 · 컨텍스트 메뉴 처리를 별도 보조 프로세스로 분리 - 네이티브 비정상 종료도 격리. 대신 프로세스 간 통신 · 드래그앤드롭 · 메뉴 표시 연동이 복잡해지고 메뉴 표시 지연 증가

X) Other (please describe after [Answer]: tag below)

**추천**: A (Windows 기본 탐색기와 같은 수준의 격리, B 는 비용 · 성능 손해가 크고 컨텍스트 메뉴는 구조상 같은 프로세스 처리가 표준)

[Answer]: A (사용자 "추천대로" 응답)

## Question 7 🔴
실행 취소 (FR-03, US-07) 범위는? (사실 확인: Windows 탐색기의 실행 취소 기록은 공개 API 가 없어 이 앱과 공유할 수 없으므로 앱이 자체 기록을 가져야 함)

A) 앱 자체 기록 (창 = 프로세스 단위) - 이 창에서 한 이동 · 이름 바꾸기 · 새 폴더 · 복사 (취소 = 복사본을 휴지통으로) · 휴지통 삭제 (취소 = 휴지통에서 복원) 를 최근 20건까지 되돌림. 영구 삭제는 되돌릴 수 없음

B) A 에서 복사 · 휴지통 삭제 제외 - 이동 · 이름 바꾸기 · 새 폴더만 되돌림 (단순, 휴지통 복원 구현 없음)

C) 모든 창 (프로세스) 이 공유하는 기록 - A 범위를 창 구분 없이 되돌림 (프로세스 간 기록 공유 필요)

X) Other (please describe after [Answer]: tag below)

**추천**: A (기본 탐색기와 체감이 가장 비슷, 창마다 프로세스 구조와 맞음)

[Answer]: A (사용자 "추천대로" 응답)

## Question 8
설정 · 세션 파일 형식은? (FR-20 에서 설계 결정으로 남긴 항목)

A) TOML - 사람이 읽고 편집하기 쉬움, 주석 가능

B) JSON - 도구 지원 많음, 주석 불가

X) Other (please describe after [Answer]: tag below)

**추천**: A (설정은 사용자가 직접 편집할 수 있어야 하므로 주석 가능한 TOML. 세션 파일도 같은 형식으로 통일)

[Answer]: A (사용자 "추천대로" 응답)

## Question 9 🔴
위험 항목은 언제 · 어떻게 검증합니까? 검증 대상 후보:
- `IExplorerBrowser` 영역에 앱 폰트 (FR-17) · 다크 모드 (FR-18) 가 어디까지 적용되는지
- 칼럼뷰 ListView 다크 모드 (Q4 가 A 인 경우)
- Win+E 레지스트리 연결 · 원복이 현재 Windows 11 (build 26300) 에서 동작하는지
- Rust 에서 `IExplorerBrowser` · `INameSpaceTreeControl` · 컨텍스트 메뉴 COM 연동, 콜드 스타트 300ms 가능 여부

A) 첫 unit = 기술 검증 unit - 위 항목을 최소 구현으로 먼저 확인하고, 결과를 보고한 뒤 설계 · 요구사항을 재합의. 검증 코드는 이후 unit 의 기반 코드로 재사용

B) 별도 검증 없이 각 기능 unit 에서 만들면서 확인

X) Other (please describe after [Answer]: tag below)

**추천**: A (위험 수준 High, 폰트 · 다크 모드 결과에 따라 칼럼뷰 · 테마 설계가 바뀔 수 있어 먼저 확인해야 재작업이 적음)

[Answer]: A (사용자 "추천대로" 응답)

---

## AI 판단으로 정할 항목 (질문 없음, 이견 있으면 알려 주세요)

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 주소창 breadcrumb | 직접 구현 (Windows 에 공개 breadcrumb 컨트롤 없음) | FR-01 |
| 색인 검색 결과 표시 | Windows 검색 결과 셸 폴더를 만들어 기본 보기 호스트에 그대로 표시 | FR-05, Windows 기능 활용 |
| 창 간 설정 변경 반영 | 설정 저장 후 같은 앱의 다른 창 (프로세스) 에 알림 메시지를 보내 다시 읽게 함 | AC-24-1, AC-25-1 |
| 세션 파일 | 창 (프로세스) 마다 자기 세션 파일, 정상 종료 시 삭제. 시작 시 남아 있는 세션 파일 중 주인 프로세스가 없는 것 = 비정상 종료로 판단 | FR-16, NFR-09 |
| Ctrl+N | 새 창 = 새 프로세스 (Win+E 와 동일) | AC-26-1 |
