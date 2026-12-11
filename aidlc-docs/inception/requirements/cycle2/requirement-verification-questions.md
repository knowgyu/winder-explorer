# 요구사항 확인 질문 - 2 사이클 (Requirements Clarification Questions)

2 사이클 범위 = 사용자 피드백 이슈 (GitHub knowgyu/winder-explorer #1 ~ #6). 각 `[Answer]:` 뒤에 선택지 문자를 적는다. 질문마다 추천값을 표시했다. "모두 추천값" 으로 답해도 된다.

## 의도 분석 (Intent Analysis)

| 항목 | 판단 |
|---|---|
| 사용자 요청 | v0.1.0 사용 피드백 6건 반영 (버그 2, 개선 4) |
| 요청 유형 | Bug Fix (#1 칼럼뷰 열 내용, #5 주소창 UI) + Enhancement (#2 앱 아이콘, #3 디자인 정돈, #4 사이드바, #6 설정 화면) |
| 범위 | Multiple Components (winder-core 상태 · winder-ui 그리기 · 트리 · 설정 창, winder-app 리소스) |
| 복잡도 | Moderate (버그 = 원인 조사 필요, 개선 = 외형 기준 · 화면 구조 결정 필요) |
| 깊이 | Standard (기능 · 비기능 요구사항, 1 사이클 요구사항 변경분 표시) |
| 범위 제외 | 기본 탐색기 지정 (FR-25, 사용자 결정 2026-12-11), 설치 프로그램 · 자동 업데이트 · Store (FR-26) |

## Question 1
배포 단위를 어떻게 나눌까요?

A) 버그 2건 (#1, #5) 먼저 v0.1.1 로 배포, 개선 4건은 v0.2.0 으로 배포 (추천: 버그 수정본을 빨리 사용)

B) 6건 모두 끝낸 뒤 v0.2.0 한 번에 배포

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 2
#5 주소창 UI 가 이상해지는 조작은 어느 쪽입니까? (재현 조건 확인용)

A) 창 가장자리를 끌어 창 크기를 바꿀 때

B) 분할 보기의 pane 경계를 끌 때

C) 둘 다, 또는 잘 모르겠음 → 두 조작 모두 조사 (추천: 원인 후보 2개를 모두 확인)

X) Other (please describe after [Answer]: tag below)

[Answer]: C (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 3
화면 디자인 기준 (#3) 은 어느 방향으로 할까요?

A) Windows 11 Fluent 기준: Mica 배경, Segoe UI Variable, 아이콘 단추 + 마우스 올림 · 눌림 상태, 4 px 간격 단위, 둥근 모서리, 강조색 1개 + 회색 단계 (추천: Windows 11 탐색기 · 설정 앱과 어울림, 1 사이클 FR-18 과 일치)

B) macOS Finder 쪽 외형 (칼럼뷰와 통일, 사이드바 반투명 · 작은 회색 아이콘)

C) 지금 외형 유지, 간격 · 정렬 · 아이콘만 정리 (최소 변경)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 4
다크 모드는 이번 사이클에 넣을까요? (1 사이클 FR-29 = 2차 항목)

A) 넣지 않음. 라이트 1종 유지, 대신 팔레트 정리로 다음 사이클에 쉽게 추가 (추천: 디자인 정돈과 동시에 하면 범위가 2배)

B) 이번에 다크 모드까지 넣음 (Windows 설정 따라 전환)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 5
명령 모음 · 사이드바 아이콘은 무엇으로 그릴까요?

A) Windows 11 에 기본 설치된 Segoe Fluent Icons 글꼴 사용 (추천: 별도 이미지 파일 불필요, 배율 · 고대비에서 선명, Windows 11 과 같은 모양)

B) 직접 만든 SVG · PNG 아이콘 세트를 exe 에 포함

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 6
앱 아이콘 (#2) 은 어떻게 마련할까요?

A) AI 가 단순한 도형 아이콘 (폴더 + 열 3개 모양, 강조색) 을 직접 만들어 16 ~ 256 px 크기의 .ico 로 exe 에 포함 (추천). exe 에 아이콘을 넣으려면 빌드용 crate 1개 (`embed-resource` 또는 `winresource`) 추가가 필요하며, 이 답변을 패키지 추가 승인으로 봄

B) 사용자가 아이콘 이미지를 따로 줌 (받을 때까지 #2 보류)

C) crate 추가 없이 Windows SDK 의 `rc.exe` 를 빌드 스크립트에서 직접 호출

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 7
사이드바 (#4) 개선 범위는 어디까지 할까요?

A) 이슈 제안 1 · 2순위: 따라가기 완화, 너비 끌기 조절 · 숨기기 (Ctrl+B), 섹션 구성 (고정 · 드라이브), 고정 폴더 추가 · 해제 · 순서 변경. 컨트롤은 지금의 Windows 트리 컨트롤 유지 (추천: 불편함의 주원인 해결, 위험 낮음)

B) 1순위만 (따라가기 완화, 너비 · 숨기기)

C) A + 트리를 직접 그려 외형까지 Fluent 로 맞춤 (범위 큼, 접근성 · 키보드 동작을 다시 구현해야 함)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 8
사이드바가 현재 폴더를 따라가는 방식의 기본값은 무엇으로 할까요?

A) 현재 폴더를 선택만 하고, 따라가느라 자동으로 펼친 가지는 다른 폴더로 가면 다시 접음. 설정에서 끌 수 있음 (추천: 트리가 길어지지 않음)

B) 따라가지 않음 (사용자가 직접 펼친 상태만 유지)

C) 지금처럼 계속 펼치며 따라감

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 9
사이드바 "고정" 섹션의 폴더 목록은 어디에 저장할까요?

A) Winder 자체 목록 (`settings.toml`). Windows 빠른 액세스와 따로 관리 (추천: Windows 탐색기 고정 목록을 건드리지 않음, 순서 변경 자유)

B) Windows 빠른 액세스 고정 목록을 그대로 사용 · 변경 (Windows 탐색기와 공유)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 10
설정 화면 (#6) 은 이슈 명세 전체를 할까요?

A) 이슈 #6 명세 전체: 범주 구조 + 검색, 키를 눌러 잡는 단축키 입력, 줄 안 충돌 경고, 새 항목 (레이아웃 기억 · 복원 방식 · 기본 보기 · 칼럼뷰 기본값 · 트리 따라가기 · 사이드바 너비), 정보 범주 (추천)

B) 범주 구조와 키 잡기 입력만 (새 항목 제외)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 11
설정 값은 언제 적용할까요?

A) 바꾸는 즉시 적용 · 저장, [기본값으로] 단추 제공 (추천: Windows 11 설정 앱과 같은 방식)

B) [확인] 을 눌러야 적용, [취소] 는 모두 되돌림 (지금 방식)

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 12
공개 저장소 (winder-explorer) 배포 방식은 어떻게 할까요?

A) 강의 자료를 빼고 공개 저장소로 복사 · 커밋 · 태그하는 스크립트 (`tools/publish-public.ps1`) 를 만들어 매번 같은 방법으로 배포 (추천: 실명 이메일 · 강의 자료 유출 방지 검사 포함)

B) 지난번처럼 수동 복사

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 13
1 사이클 성능 · 안정성 기준 (NFR-01 ~ 18) 은 어떻게 다룰까요?

A) 모두 그대로 유지하고 회귀 측정. 새 기준 추가: 설정 창 열기 200 ms 이하, 사이드바 너비 끌기 중 UI 50 ms 이하 (추천)

B) 유지만 하고 새 기준 없음

X) Other (please describe after [Answer]: tag below)

[Answer]: A (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 14
보안 확장 (Security Baseline) 을 강제할까요?

A) 예 — 모든 SECURITY 규칙을 차단성 제약으로 강제 (운영 수준 애플리케이션에 권장)

B) 아니요 — 모든 SECURITY 규칙 건너뜀 (추천: 1 사이클과 같음. 외부 통신 없음, HKCU 만 사용하는 로컬 앱)

X) Other (please describe after [Answer]: tag below)

[Answer]: B (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 15
복원력 확장 (Resiliency Baseline) 을 적용할까요? 활성화하면 AWS Well-Architected Reliability 기반의 설계 단계 모범 사례를 방향 제시용으로 적용합니다. 운영 인증이나 가용성 보장은 아닙니다.

A) 예 — 복원력 기준을 방향 제시용 모범 사례 및 설계 단계 지침으로 적용

B) 아니오 — 복원력 기준 생략 (추천: 1 사이클과 같음. 서버 · 가용성 목표가 없는 데스크톱 앱)

X) Other (please describe after [Answer]: tag below)

[Answer]: B (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)

## Question 16
속성 기반 테스트 (PBT) 규칙을 강제할까요?

A) 예 — 모든 PBT 규칙을 차단성 제약으로 강제

B) 부분 — 순수 함수와 직렬화 왕복 (round-trip) 에만 PBT 규칙 강제 (추천: 1 사이클과 같음. 사이드바 고정 목록 · 새 설정 항목 직렬화, 칼럼뷰 열 상태에 적용)

C) 아니요 — 모든 PBT 규칙 건너뜀

X) Other (please describe after [Answer]: tag below)

[Answer]: B (사용자 '모두 추천대로' 2026-12-11T03:44:32Z)
