# Functional Design 계획 - U6 settings-session

## 입력
- `aidlc-docs/inception/application-design/unit-of-work.md` (U6 정의: C-06 SettingsModel, C-07 SessionModel, C-19 AtomicFile, C-31 SettingsDialog, C-32 InstanceNotifier, C-08 Keymap 사용자 정의 · 충돌 검사, C-18 LaunchHotkey 설정 화면 연결 · 상태 표시)
- `aidlc-docs/inception/application-design/unit-of-work-story-map.md` (U6: US-20, US-22, US-23, US-26, US-27 / 부분 US-31 AC-31-3 세션 복원 제안, US-33 최종 회귀)
- `aidlc-docs/inception/user-stories/stories.md` (위 스토리 AC)
- `aidlc-docs/inception/requirements/requirements.md` (FR-13, FR-15, FR-16, FR-19, FR-20, FR-21, NFR-09, NFR-13, NFR-14, NFR-18)
- `aidlc-docs/inception/application-design/components.md` · `component-methods.md` (C-06 `default` · `validate` · `to_toml` · `from_toml`, C-07 `from_window_state`, C-19 `write_atomic` · `read_with_backup`, C-32 `broadcast_settings_changed`)
- U1 산출물: 실행 단축키 엔진 (`winder_core::hotkey`: 조합 검증 `HotkeyCombo::validate`, 상태 `HotkeyStatus::label`, 켜기 · 끄기 · 원복 절차, Run 값 백업), 문자열 표 (`strings`), 로그
- U2 산출물: 키 표 (`Keymap`, `find_conflicts`, 탐색기 키 겹침 검사 BR-N-56), 표시 옵션 (Windows 전역), 배너
- U5 산출물: `LayoutModel` (종류 · 비율), Ctrl+N `--layout` · `--ratios`, 숨긴 pane 보존

## unit 범위 요약
- 설정 파일 (사람이 편집 가능, 손상 · 누락 항목만 기본값, 원본 백업), 원자적 저장
- 시작 위치 (내 PC · 사용자 폴더 · 바탕화면 · 직접 지정, 없으면 내 PC + 안내), 마지막 레이아웃 · 보기 모드 기억 (AC-22-3)
- 단축키 사용자 정의 (즉시 적용, 충돌 경고 · 교체 확인), 다른 창 전파
- 실행 단축키 설정 화면 (켜기 · 끄기 · 조합 변경 · 상태)
- 세션 저장 (2초) · 비정상 종료 뒤 복원 제안 (창 여러 개)

## 이어받은 결정 (다시 묻지 않음)

| 항목 | 결정 | 출처 |
| --- | --- | --- |
| 실행 단축키 엔진 | 상주 프로세스 + RegisterHotKey, 기본 Ctrl+Alt+E, HKCU `Run` 값만, 켜기 전 상태 백업 · 원복 | S7 재합의, BR-F-47 ~ 49 · 80 ~ 83 |
| 허용 조합 | Ctrl · Alt · Shift 중 2개 이상 + 문자 · 숫자 · F1 ~ F24, Win 키 제외 | AC-20-4, `HotkeyCombo::validate` |
| 표시 옵션 | 숨긴 항목 · 확장명 = Windows 전역 (설정 파일에 두지 않음) | BR-N-18 |
| 테마 · 폰트 | 라이트 고정 (FR-17 제외, 테마 선택 = 2차 FR-29) | 2026-12-07 사용자 결정 |
| UI 문자열 | 문자열 표 (`winder_core::strings`) 에만, 검사 시험 | AC-27-5 (U1 부터) |
| 새 창 | Ctrl+N = 새 프로세스, 레이아웃 · 비율 전달 | U5 BR-S-24 |

## 실행 체크리스트

### Part 1 - Planning
- [x] unit 맥락 분석
- [x] 계획 · 질문 작성 (이 파일)
- [x] 질문 답변 수집 · 모호함 분석 (12개 모두 추천값, 사용자 일괄 위임 2026-12-10T14:48:49Z, 모호함 없음)

### Part 2 - Generation
- [x] Step 1: domain-entities.md - `Settings` (시작 위치 · 키 재정의 · 실행 단축키 · 마지막 레이아웃), `SessionFile` (창 · pane), `LoadReport` (대체 항목 · 백업), `KeyOverride`, 파일 위치
- [x] Step 2: business-rules.md - 규칙 ID `BR-G-xx` (G = settinGs). 파일 형식 · 손상 · 원자 저장, 시작 위치, 마지막 레이아웃, 단축키 재정의 · 충돌, 전파, 실행 단축키 화면, 세션 저장 · 복원
- [x] Step 3: business-logic-model.md - 흐름: 시작 (설정 읽기 → 세션 확인 → 시작 상태), 설정 저장 · 전파, 단축키 변경, 실행 단축키 적용, 세션 2초 저장 · 정상 종료 · 비정상 종료 복원, `Command` → 효과
- [x] Step 4: frontend-components.md - 설정 창 (3절), 키 입력 상자, 복원 배너, 명령 모음 [설정], 사용자 상호작용 흐름
- [x] Step 5: 테스트 가능한 속성 (PBT-01) 식별 - 설정 왕복 (AC-27-2), 세션 왕복 (AC-23-5), 일부 손상 파일 = 읽을 수 있는 항목 보존 (AC-27-3), 재정의 적용 뒤 키 표 충돌 없음, 원자 저장 실패 = 이전 파일 그대로 (AC-23-4, 예시)
- [x] Step 6: U6 스토리 AC 반영 점검 (US-20, US-22, US-23, US-26, US-27 + 부분 US-31 AC-31-3, US-33)

---

## 질문

작성 방법: 각 `[Answer]:` 뒤에 선택지 문자 기재, **추천** 은 참고용. [중요] = 사용자 판단 중요. 이번 unit 은 사용자 일괄 위임 (2026-12-10T14:48:49Z, "끝까지 추천안대로") 으로 모두 추천값을 기록

## Question 1 [중요]
설정 파일 형식 · 위치는?

A) TOML, `%APPDATA%\Winder\settings.toml` (주석 · 사람이 쓴 순서는 다시 저장할 때 보존하지 않음, 파일 첫 줄에 안내 주석)
B) JSON, `%APPDATA%\Winder\settings.json`
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-27-1 "사람이 읽고 편집", 구조가 얕아 TOML 이 읽기 쉬움, components.md C-06 `to_toml`)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 2 [중요]
설정 화면 형태는?

A) 주 창이 소유한 모달 설정 창 1개, 위에서 아래로 3절 (시작 위치 · 실행 단축키 · 단축키 목록), [저장] [취소], 저장 = 그때 적용
B) 탭 3개 속성 시트 (일반 · 실행 단축키 · 단축키)
C) 바꿀 때마다 즉시 적용 (저장 단추 없음)
X) Other (please describe after [Answer]: tag below)

**추천**: A (항목 수가 적어 한 화면에 들어감, 실행 단축키 적용은 레지스트리를 바꾸므로 명시적 저장이 안전)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 3
단축키 사용자 정의 방식은?

A) 동작 목록 (동작 · 맥락 · 지금 키) 에서 1개 선택 → 키 입력 상자에 새 조합을 누름 → 같은 맥락의 다른 동작과 겹치면 경고 + [교체] (다른 동작의 키를 비움) / [취소], [기본값으로] 단추 (선택 1개 · 전체)
B) 설정 파일 직접 편집만 (화면 없음)
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-26-3 "겹치면 경고 후 저장 거부 또는 교체 확인")

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 4
설정 변경을 다른 Winder 창에 알리는 방법은?

A) 저장한 창이 등록 창 메시지 (`RegisterWindowMessage("Winder.SettingsChanged")`) 를 최상위 창에 broadcast → 받은 Winder 창이 설정 파일을 다시 읽어 키 표 · 시작 위치 반영 (열린 pane 은 그대로)
B) 다른 창은 다음 실행부터 반영
X) Other (please describe after [Answer]: tag below)

**추천**: A (US-26 "즉시 적용", C-32 InstanceNotifier)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 5 [중요]
세션 저장 단위 · 비정상 종료 판정은?

A) 창 (프로세스) 마다 세션 파일 1개 `%LOCALAPPDATA%\Winder\sessions\<pid>-<시작 시각>.toml`, 상태가 바뀌면 2초 뒤 저장 (그 사이 변경은 합침), 정상 종료 = 파일 삭제. 다음 실행 때 주인 프로세스가 없는 파일 = 비정상 종료 세션
B) 모든 창이 파일 1개를 함께 씀 (잠금 필요)
X) Other (please describe after [Answer]: tag below)

**추천**: A (창 = 프로세스, 잠금 없음, 강제 종료 · 재부팅에도 파일이 남아 판정 가능, NFR-09 2초)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 6
복원 제안 화면은?

A) 새로 연 첫 창 배너 "직전에 비정상 종료된 창 N개를 복원할까요? [복원] [버리기]" (모달 아님, 무시하면 다음 실행에 다시 제안). 복원 = 이 창이 첫 세션, 나머지는 새 프로세스로 열림 (`--restore <파일>`)
B) 모달 메시지 상자
X) Other (please describe after [Answer]: tag below)

**추천**: A (시작을 막지 않음, U2 배너 재사용)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 7
세션에 담는 범위는?

A) 창 위치 · 크기 · 최대화, 레이아웃 · 비율 · 활성 pane, pane 마다 위치 (경로 · 특수 폴더 이름) · 보기 모드. 뒤로 · 앞으로 기록 · 필터 · 검색 · 선택은 제외
B) A + pane 별 뒤로 · 앞으로 기록
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-23-1 "경로 · 분할 · 보기 모드", 기록은 다시 만들 수 없는 PIDL 이 섞여 손상 위험)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 8
새 창의 "마지막 레이아웃" (AC-22-3) 기준은?

A) 창을 정상으로 닫을 때 그 창의 레이아웃 · 비율 · pane 별 보기 모드를 설정 파일 `[last]` 에 기록 → 실행 단축키 · 바로 가기로 여는 새 창 = 그 레이아웃 · 보기 모드, 모든 pane 위치 = 시작 위치. Ctrl+N 은 U5 대로 지금 창 레이아웃 전달
B) 마지막으로 레이아웃을 바꾼 순간 기록
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-22-3 "직전 창을 2분할 · 칼럼뷰로 쓰다가 닫음")

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 9
시작 위치 선택지는?

A) 내 PC (기본) · 사용자 폴더 · 바탕화면 · 직접 지정 (폴더 선택 대화상자, Windows `IFileOpenDialog` 폴더 모드). 직접 지정 폴더가 없으면 내 PC 로 열고 배너 안내
B) A + "마지막 위치"
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-22-1 · 2 · 4 그대로, "마지막 위치" 는 세션 복원과 겹침)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 10
실행 단축키 설정 절의 동작은?

A) [실행 단축키 사용] 체크 + 조합 입력 상자 (키를 누르면 조합 표시, 허용 조합 아니면 바로 안내) + 상태 문구 (`HotkeyStatus::label`) + [상태 다시 확인]. [저장] 때만 켜기 · 끄기 · 조합 변경 절차 실행 (작업 스레드), 결과를 상태 문구로
B) 체크를 바꾸는 즉시 적용
X) Other (please describe after [Answer]: tag below)

**추천**: A (Q2-A 와 같은 저장 시점, 레지스트리 변경을 한 번에)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 11
손상 · 일부 누락 설정 파일 처리는?

A) 읽을 수 있는 항목은 쓰고 빠진 · 잘못된 항목만 기본값, 원본을 `settings.toml.bak` (이미 있으면 `.bak-<UTC 시각>`) 로 보존, 첫 창 배너 1회 안내 (대체한 항목 이름). 다시 저장할 때 정상 파일로 씀
B) 파일 전체를 기본값으로
X) Other (please describe after [Answer]: tag below)

**추천**: A (AC-27-3 그대로)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)

## Question 12
설정 화면 진입점은?

A) 명령 모음 [설정] 단추 (톱니 아이콘 대신 글자, 다른 메뉴 단추와 같은 모양) + 단축키 Ctrl+, (탐색기 키와 겹치지 않음)
B) 명령 모음 단추만
X) Other (please describe after [Answer]: tag below)

**추천**: A (키 사용자 정의 대상에도 포함)

[Answer]: A (사용자 일괄 위임 2026-12-10T14:48:49Z)
