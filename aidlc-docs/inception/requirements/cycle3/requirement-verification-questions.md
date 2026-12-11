# 요구사항 확인 질문 - 3 사이클 (Requirement Verification Questions, Cycle 3)

사용자 일괄 위임 (2026-12-11T09:47:17Z, "머두 추천안으로해서 aidlc태워봐"): 모든 질문 = 추천값 (A), 리뷰 생략, v0.3.0 Release 까지.

## Question 1
탭 위치?

A) 제목 표시줄 아래 별도 탭 줄 (높이 36 DIP, 탭 1개여도 표시) (추천)
B) 제목 표시줄 안 (사용자 정의 제목 표시줄)
C) 탭 2개 이상일 때만 표시
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 2
새 탭 (Ctrl+T) 시작 위치?

A) 설정의 시작 위치 (일반 > 시작 위치) (추천)
B) 활성 pane 의 현재 폴더
C) 내 PC 고정
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 3
탭과 분할 보기의 관계?

A) 탭마다 독립 레이아웃 (1 ~ 4분할) · pane 위치 · 기록 · 보기 · 활성 pane (추천)
B) 레이아웃은 창 공통, 위치만 탭별
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 4
탭 단축키?

A) Ctrl+T 새 탭, Ctrl+W 탭 닫기 (마지막 탭이면 창 닫기), Ctrl+Tab · Ctrl+Shift+Tab 순환, Ctrl+1 ~ 8 해당 탭, Ctrl+9 마지막 탭, 가운데 클릭 닫기, Ctrl+Enter = 선택 폴더를 새 탭으로 (추천)
B) A 에서 Ctrl+W 는 창 닫기 유지, 탭 닫기는 Ctrl+F4
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 5
탭 세션 저장?

A) 레이아웃 기억이 켜져 있으면 모든 탭 (레이아웃 · pane 위치 · 보기 · 활성 탭) 저장 · 복원, 기록 (뒤로 · 앞으로) 은 저장 안 함 (추천)
B) 활성 탭만 저장
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 6
빠른 이동 (Ctrl+P) 후보?

A) 방문한 폴더 기록 (빈도 · 최근 점수, 최대 300개, 파일 저장) + 고정 폴더 + 알려진 폴더 + 드라이브 (추천)
B) 방문 기록만
C) 전체 디스크 색인 검색
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 7
빠른 이동 일치 방식?

A) 대소문자 무시 퍼지 (글자 순서 일치), 점수 = 이름 앞부분 > 이름 포함 > 경로 순서 일치, 같으면 빈도 · 최근 (추천)
B) 이름 포함만
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 8
칼럼뷰 열 제한?

A) 폴더 열 최대 4개 (미리보기 열 제외). 더 깊이 들어가면 맨 왼쪽 열을 버리고 뿌리를 한 단계 내림. 위로 (Alt+Up · 첫 열에서 왼쪽) 는 지금처럼 상위 열을 왼쪽에 다시 붙임 (추천)
B) 열 수 제한 없이 가로 스크롤만 (현재)
C) 열 수를 설정으로 (3 ~ 6)
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 9
테마?

A) 설정 > 일반 > 테마 = 시스템 (기본) / 라이트 / 다크. 바꾸면 다시 시작 없이 적용. 셸 컨트롤 (파일 목록 · 트리) 다크 모드는 Windows 다크 모드 테마 사용, 지원 안 되는 빌드에서는 밝게 유지 (추천)
B) 라이트만 (현재)
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 10
Mica 노출 범위?

A) 제목 표시줄 · 탭 줄 · 명령 모음까지 Mica 가 비침 (Windows 11 탐색기와 같은 상단). 파일 목록 · 사이드바 · 칼럼뷰는 불투명 표면 (추천)
B) 창 전체 (사이드바 포함)
C) Mica 없음 (현재처럼 흰색)
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 11
사이드바 구성?

A) 위 = 고정 영역 (사용자 고정 폴더 + 바탕 화면 · 다운로드 · 문서 · 사진 · 음악 · 동영상, 각 줄 오른쪽 핀 표시), 구분선, 아래 = 트리 (내 PC · 네트워크). 따라가기 기본값 = 펼치지 않고 보이는 노드만 선택, 고정 영역 항목이 현재 폴더면 강조 (추천)
B) 지금 트리 유지 + 섹션 머리만 추가
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 12
설정 창 · 명령 모음 정돈 범위?

A) 설정 창: 범주 목록 둥근 강조, 항목을 카드 (둥근 사각형 바탕) 로 묶음, 다크 테마 색. 명령 모음: 단추 묶음 (파일 조작 / 보기 메뉴 / 설정) 사이 구분선과 일정한 간격 (추천)
B) 설정 창만
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 13
성능 기준 (NFR)?

A) 기존 기준 유지 + 탭 전환 첫 프레임 <= 100 ms · 첫 항목 <= 300 ms, 빠른 이동 창 열기 <= 100 ms · 입력마다 결과 갱신 <= 16 ms (후보 2,000개), 테마 전환 <= 300 ms, 탭 10개 유휴 메모리 <= 150 MB (추천)
B) 새 기준 없음
X) Other (please describe after [Answer]: tag below)

[Answer]: A

## Question 14
Security Baseline 확장?

A) 사용
B) 사용 안 함 (1 · 2 사이클과 같음, 로컬 데스크톱 앱, 새 외부 통신 없음) (추천)
X) Other (please describe after [Answer]: tag below)

[Answer]: B

## Question 15
Resiliency Baseline 확장?

A) 사용
B) 사용 안 함 (1 · 2 사이클과 같음) (추천)
X) Other (please describe after [Answer]: tag below)

[Answer]: B

## Question 16
Property-Based Testing 확장?

A) 전부 강제
B) 부분 (PBT-02, 03, 07, 08, 09 강제, 1 · 2 사이클과 같음) (추천)
C) 사용 안 함
X) Other (please describe after [Answer]: tag below)

[Answer]: B
