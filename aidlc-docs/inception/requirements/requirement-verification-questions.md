# 요구사항 확인 질문 (Requirements Clarification Questions)

요청 요지: Rust 로 만드는 Windows 11 네이티브 파일 탐색기. 기본 탐색기의 주요 기능 + 칼럼뷰 (Finder 방식) + 4분할 보기 (Q-Dir 방식), Win+E 실행, 폰트 변경, 라이트/다크 모드, 안정성 · 성능 최우선, Windows 11 기본 기능 최대 활용.

작성 방법
- 각 질문의 `[Answer]:` 뒤에 선택지 문자 기재 (복수 선택 질문은 `A, C` 형식)
- 맞는 선택지가 없으면 마지막 Other 선택 후 내용 기재
- 각 질문의 **추천** 은 참고용. 그대로 쓰려면 추천 문자를 기재

확인된 환경 (질문 불필요)
- Rust 1.95.0 (stable, x86_64-pc-windows-msvc) 설치됨
- OS: Windows 11 (build 26300)
- crate (Rust 패키지) 추가는 CLAUDE.md 규칙에 따라 Construction 단계에서 개별 확인 예정

---

## A. 목적 · 범위

## Question 1
이 탐색기의 1차 목표는 무엇입니까?

A) 일상 사용 (daily driver) - 기본 탐색기를 실제로 대체해 매일 사용

B) 학습 · 포트폴리오 - 핵심 기능 위주로 완성도 있게 구현, 기본 탐색기 대체는 부차적

C) 프로토타입 - 칼럼뷰 · 4분할 아이디어 검증이 우선

X) Other (please describe after [Answer]: tag below)

**추천**: A (안정성 · 성능 최우선, Win+E 대체 요구와 일치)

[Answer]: A

## Question 2
1차 릴리스 (MVP) 범위를 어떻게 잡습니까?

A) 단계적 - 1차: 기본 탐색 + 파일 조작 + 칼럼뷰 + 4분할 + Win+E + 테마 · 폰트, 2차: 탭 · 미리보기 등 부가 기능

B) 한 번에 - 아래 Question 5 에서 고른 기능 전부를 1차에 포함

C) 최소 - 1차: 탐색 + 칼럼뷰 + 4분할만, 파일 조작은 Windows 셸 컨텍스트 메뉴에 위임

X) Other (please describe after [Answer]: tag below)

**추천**: A (안정성 확보 후 기능 확장, 위험 분산)

[Answer]: A

## Question 3
지원 OS 범위는?

A) Windows 11 22H2 이상만 (Mica · 최신 셸 API 자유롭게 사용)

B) Windows 10 21H2 이상 + Windows 11 (Windows 11 전용 기능은 있으면 사용)

X) Other (please describe after [Answer]: tag below)

**추천**: A (요청이 Windows 11 기본 기능 활용, 호환 분기 제거로 안정성 유리)

[Answer]: A

---

## B. 기술 방향

## Question 4
UI 구현 방식은 무엇으로 합니까? (Windows 11 기본 기능 활용 정도가 가장 크게 달라지는 결정)

A) Win32 + Windows Shell COM API (windows-rs) - 상세 · 아이콘 보기는 Windows 기본 `IExplorerBrowser` 를 그대로 내장, 칼럼뷰는 Shell API 로 직접 구현. 셸 컨텍스트 메뉴 · 썸네일 · 드래그앤드롭 · 클라우드 상태 아이콘 등 기본 탐색기와 동일

B) Win32 + Shell API, 모든 보기를 직접 그림 (ListView 등 공용 컨트롤 사용) - 외형 통제 자유도 높음, 셸 기능은 개별 연동

C) Rust UI 프레임워크 (Slint / egui / iced) + Shell API 연동 - 개발 편의성 높음, Windows 네이티브 외형 · 셸 통합은 약함

D) WinUI 3 (Windows App SDK) - Windows 11 외형 최상, Rust 공식 지원이 미흡해 위험 큼

X) Other (please describe after [Answer]: tag below)

**추천**: A (네이티브 동작 · 안정성 · 성능 최우선, 기본 탐색기와 같은 셸 기능을 재구현 없이 확보)

[Answer]: A

---

## C. 기능 요구사항

## Question 5
기본 탐색기 기능 중 포함할 항목을 모두 고르십시오. (복수 선택)

A) 기본 탐색 - 주소창 (breadcrumb + 직접 입력), 뒤로 · 앞으로 · 위로, 탐색 창 (폴더 트리 · 즐겨찾기 · 드라이브)

B) 보기 모드 - 자세히 · 목록 · 아이콘 (크기별), 정렬 · 그룹화, 숨김 파일 · 확장자 표시 토글

C) 파일 조작 - 복사 · 이동 · 삭제 (휴지통) · 이름 바꾸기 · 새 폴더, 진행률 · 충돌 처리는 Windows 기본 대화상자 사용, 실행 취소

D) 셸 통합 - 우클릭 컨텍스트 메뉴 (Windows 11 메뉴 + 기존 확장 메뉴), 드래그앤드롭 (다른 앱과도), 속성 창, 연결 프로그램

E) 검색 - 현재 폴더 내 이름 필터 + Windows Search 색인 검색

F) 탭 - 창 안의 여러 탭 (Windows 11 탐색기 방식)

X) Other (please describe after [Answer]: tag below)

**추천**: A, B, C, D, E, F (Question 2 를 A 로 고르면 F 는 2차로 배치)

[Answer]: A,B,C,D,E,F

## Question 6
추가로 포함할 부가 기능을 모두 고르십시오. (복수 선택)

A) 미리보기 창 - Windows 기본 Preview Handler 사용 (이미지 · PDF · Office 등)

B) 세부 정보 창 - 선택 항목 메타데이터 표시

C) 세션 복원 - 재실행 시 마지막 창 · 분할 · 경로 · 보기 상태 복원

D) 키보드 중심 조작 - 단축키 사용자 정의, 분할 창 간 포커스 이동 단축키

E) 압축 파일 (zip) 을 폴더처럼 탐색 - Windows 기본 zip 지원 사용

F) 해당 없음 - 부가 기능은 1차에서 제외

X) Other (please describe after [Answer]: tag below)

**추천**: A, C, D (Finder 칼럼뷰의 마지막 미리보기 열과 연결, 일상 사용 편의)

[Answer]: A는 가능하면 좋고 B도 가능하면 좋고 C,D,E

## Question 7
칼럼뷰 (Finder 방식) 동작은 어떻게 합니까?

A) Finder 동일 - 폴더 선택 시 오른쪽에 하위 열 추가, 파일 선택 시 마지막 열에 미리보기 · 정보 표시, 가로 스크롤, 열 너비 조절

B) A 에서 미리보기 열 제외 - 열 탐색만

C) A + 열마다 정렬 기준 개별 지정

X) Other (please describe after [Answer]: tag below)

**추천**: A (요청한 Finder 경험 그대로, 미리보기는 Question 6-A 와 같은 Preview Handler 재사용)

[Answer]: A

## Question 8
분할 보기 (Q-Dir 방식) 동작은 어떻게 합니까?

A) 레이아웃 전환형 - 1 · 2 (좌우 / 상하) · 3 · 4 분할 중 선택, 각 창은 독립 경로 · 독립 보기 모드 (칼럼뷰 포함), 창 간 드래그앤드롭

B) 4분할 고정 - 항상 2x2, 각 창 독립 경로 · 보기 모드

C) A + 분할 레이아웃 · 경로 조합을 프리셋으로 저장 · 불러오기

X) Other (please describe after [Answer]: tag below)

**추천**: A (4분할 요구 충족 + 상황별 전환, 프리셋은 2차 후보)

[Answer]: A

## Question 9
Win+E 연동 방식은?

A) Win+E 만 이 앱으로 연결 (사용자 레지스트리 HKCU 설정, 앱 설정에서 켜기 · 끄기 및 원복 가능, 관리자 권한 불필요)

B) A + 폴더 열기 기본 프로그램도 이 앱으로 변경 (바탕화면 · 다른 앱에서 폴더 열 때도 이 앱 실행)

C) 상주 프로세스가 전역 단축키로 Win+E 가로채기 (항상 백그라운드 실행)

X) Other (please describe after [Answer]: tag below)

**추천**: A (상주 불필요, 원복 쉬움, 시스템 영향 최소. B 는 안정화 후 선택 기능으로 추가 가능)

[Answer]: A인데 B도 가능하면 좋겠으며 추후에는. 맞아. 그리고 A를 하되 Win+E했을 때 켜져있는 앱이 뜨는 게 아니라, 실제 탐색기처럼 하나 더 떠줘야함. 

## Question 10
폰트 변경 범위는?

A) 앱 전체 UI 폰트 (글꼴 · 크기) 1개 설정

B) 영역별 설정 - 파일 목록 · 탐색 창 · 주소창 각각 글꼴 · 크기

C) 파일 목록 폰트만 변경, 나머지는 Windows 기본 (Segoe UI Variable)

X) Other (please describe after [Answer]: tag below)

**추천**: A (단순 · 일관성. 단, Question 4 가 A 이면 내장 `IExplorerBrowser` 영역의 폰트 변경 가능 범위 제약을 설계 단계에서 확인 필요)

[Answer]: A

## Question 11
라이트 / 다크 모드는 어떻게 합니까?

A) 시스템 설정 따름 (기본) + 앱에서 라이트 · 다크 수동 지정, Windows 11 Mica 배경 · 강조색 사용

B) 시스템 설정만 따름 (수동 지정 없음)

C) 앱 자체 테마 (색상 사용자 정의 포함)

X) Other (please describe after [Answer]: tag below)

**추천**: A (요청한 모드 전환 + Windows 11 외형 활용)

[Answer]: A

## Question 12
UI 표시 언어는?

A) 한국어만

B) 한국어 + 영어 (Windows 표시 언어에 따라 전환)

X) Other (please describe after [Answer]: tag below)

**추천**: A (개인 사용. 문자열은 분리해 두어 이후 영어 추가 가능)

[Answer]: A

---

## D. 비기능 요구사항 (안정성 · 성능)

## Question 13
성능 목표 수준은?

A) 엄격 - 창 표시 300ms 이내 (콜드 스타트 기준), 1만 항목 폴더 첫 화면 표시 200ms · 전체 열거 1초 이내, UI 스레드 차단 50ms 이하 (모든 파일 I/O · 열거 비동기), 유휴 메모리 100MB 이하

B) 표준 - 창 표시 1초 이내, 1만 항목 폴더 2초 이내 표시, UI 멈춤 없음 (I/O 비동기), 메모리 목표 없음

C) 수치 목표 없음 - 체감상 기본 탐색기보다 느리지 않으면 됨

X) Other (please describe after [Answer]: tag below)

**추천**: A (성능 최우선 요구. 수치는 Build and Test 에서 측정 기준으로 사용)

[Answer]: A

## Question 14
안정성 요구 수준은? (복수 선택)

A) 느린 · 응답 없는 경로 (네트워크 드라이브, 분리된 USB, 클라우드 파일) 접근 시 해당 창만 대기 표시, 앱 전체는 멈추지 않음

B) 장애 시 복구 - 비정상 종료 후 재실행 시 직전 세션 복원 제안

C) 오류 로그 - 패닉 · 오류를 로컬 로그 파일에 기록 (%LOCALAPPDATA%)

D) 데이터 안전 - 삭제는 기본적으로 휴지통, 파일 조작은 Windows 기본 `IFileOperation` 사용 (자체 복사 로직 없음)

E) 외부 셸 확장 (타사 컨텍스트 메뉴 · 썸네일 처리기) 오류가 앱을 죽이지 않도록 격리 · 방어

X) Other (please describe after [Answer]: tag below)

**추천**: A, B, C, D, E (안정성 최우선. E 는 완전 격리 비용이 크므로 설계 단계에서 수준 결정)

[Answer]: A,B,C,D,E

## Question 15
설정 · 상태 저장 방식은?

A) 사용자 설정 파일 (%APPDATA% 아래 TOML 또는 JSON), 사람이 읽고 편집 가능

B) Windows 레지스트리 (HKCU)

X) Other (please describe after [Answer]: tag below)

**추천**: A (백업 · 이식 쉬움. Win+E 연동만 레지스트리 사용)

[Answer]: A

## Question 16
배포 · 설치 형태는?

A) 단일 실행 파일 (portable exe) - 설치 없이 실행, Win+E 연동은 앱 설정에서 켜기

B) 설치 프로그램 (MSI / MSIX) - 시작 메뉴 등록, 제거 시 Win+E 연동 자동 원복

C) 1차는 A, 안정화 후 B 추가

X) Other (please describe after [Answer]: tag below)

**추천**: C (개발 중 반복 편의, 일상 사용 단계에서 설치 · 원복 자동화)

[Answer]: C

---

## E. 확장 (Extensions) 사용 여부

## Question: 보안 확장 (Security Extensions)
이 프로젝트에 보안 확장 규칙을 강제할까요?

A) 예 — 모든 SECURITY 규칙을 차단성 제약으로 강제 (운영 수준 애플리케이션에 권장)

B) 아니요 — 모든 SECURITY 규칙 건너뜀 (PoC, 프로토타입, 실험 프로젝트에 적합)

X) Other (please describe after [Answer]: tag below)

**추천**: B (로컬 단일 사용자 데스크톱 앱, 네트워크 · 인증 · 서버 없음. 휴지통 삭제 · 권한 상승 없음 등 필요한 보안 사항은 NFR 로 직접 기재)

[Answer]: B

## Question: 복원력 확장 (Resiliency Extensions)
이 프로젝트에 복원력 기준 (resiliency baseline) 을 적용할까요?

**이 확장이 하는 일.** 활성화하면 복원력 있는 시스템을 만들기 위한 **방향 제시용 · 설계 단계 모범 사례** 묶음을 적용합니다. 이 모범 사례는 **AWS Well-Architected Framework (Reliability Pillar)** 와 복원력 검토 지침에서 가져온 것입니다. 요구사항 · 설계 · 코드를 장애 허용 (fault tolerance), 고가용성, 관측 가능성 (observability), 복구 가능성 쪽으로 이끌며, 비즈니스 목표, 변경 관리, 관측 가능성, 고가용성, 재해 복구, 지속적 개선에 걸친 15개 실천 영역을 다룹니다.

**이 확장이 하지 않는 일.** 활성화해도 워크로드가 운영 환경에 바로 투입 가능한 상태 (production-ready) 가 되지는 **않으며**, 어떤 가용성 · RTO · RPO 목표도 인증하거나 보장하지 않습니다. 좋은 복원력 결정을 초기에 잡아 주는 **출발점**일 뿐이며, 완성된 시스템에 대한 정식 **AWS Well-Architected Review** 를 대신하지 않습니다.

결과물은 이후 보완 · 검증해 나갈, 근거 있는 **복원력 태세 초안**으로 다루십시오. 완성된 결과나 운영 인증을 받은 결과가 아닙니다.

A) 예 — 복원력 기준을 방향 제시용 모범 사례 및 설계 단계 지침으로 적용 (비즈니스 핵심 워크로드에 권장. 운영 개시 전에 검증 · 강화할 수 있는, 근거 있는 출발점)

B) 아니오 — 복원력 기준 생략 (신뢰성보다 빠른 반복이 중요한 PoC, 프로토타입, 실험 프로젝트에 적합)

X) Other (please describe after [Answer]: tag below)

**추천**: B (클라우드 서비스 기준 (고가용성 · 재해 복구) 이라 데스크톱 앱과 맞지 않음. 앱 안정성은 Question 14 로 NFR 에 직접 반영)

[Answer]: B

## Question: 속성 기반 테스트 확장 (Property-Based Testing Extension)
이 프로젝트에 속성 기반 테스트 (PBT) 규칙을 강제할까요?

A) 예 — 모든 PBT 규칙을 차단성 제약으로 강제 (비즈니스 로직, 데이터 변환, 직렬화, 상태를 가진 구성요소가 있는 프로젝트에 권장)

B) 부분 — 순수 함수와 직렬화 왕복 (round-trip) 에만 PBT 규칙 강제 (알고리즘 복잡도가 낮은 프로젝트에 적합)

C) 아니요 — 모든 PBT 규칙 건너뜀 (단순 CRUD 애플리케이션, UI 전용 프로젝트, 중요한 비즈니스 로직이 없는 얇은 통합 계층에 적합)

X) Other (please describe after [Answer]: tag below)

**추천**: B (경로 처리 · 정렬 · 칼럼뷰 열 상태 · 설정 직렬화 왕복에 효과적, UI · 셸 COM 부분은 대상 아님)

[Answer]: B
