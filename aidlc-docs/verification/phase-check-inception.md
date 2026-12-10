# Traceability Check 결과 — ① Inception (Inception → Construction)

- **점검 시각**: 2026-12-07T10:24:37Z
- **회차**: 2 (회차 1 = 2026-12-07T10:23:00Z, 통과 + 일관성 경고 4건 → 보완 후 재점검)
- **대상 결정**: 인자 `inception`
- **입력 파일**:
  - aidlc-docs/inception/requirements/requirements.md
  - aidlc-docs/inception/user-stories/stories.md
  - aidlc-docs/inception/application-design/components.md, component-methods.md, application-design.md (4절 스토리 ↔ 컴포넌트 배정표)
  - aidlc-docs/inception/application-design/unit-of-work.md, unit-of-work-story-map.md
  - aidlc-docs/inception/plans/execution-plan.md
  - aidlc-docs/audit.md, aidlc-docs/inception/requirements/*questions*.md, aidlc-docs/inception/plans/*questions*.md

## 1. 요약

| 항목 | 값 |
| --- | --- |
| 판정 | 통과 |
| 정방향 대상 수 | 174 (FR 28 · NFR 17 · AC 129) |
| OK | 164 |
| GAP | 0 |
| Deferred | 10 (FR-24 ~ FR-28, AC-35-1 ~ AC-39-1) |
| N/A | 0 |
| ORPHAN (역방향) | 0 |
| 커버리지 | ① 요구 → 스토리 28/28, AC → Unit 129/129 (1차 unit 124 + 2차 백로그 Deferred 5), NFR → 컴포넌트 17/17 |

## 2. 정방향 추적 (요구 → 하위 산출물)

### ① Inception (4고리) - FR

| ID | 내용 요약 | User Story · AC | 컴포넌트 | Unit | 상태 | 대상 · 사유 |
| --- | --- | --- | --- | --- | --- | --- |
| FR-01 | 주소창 · 이동 · 탐색 창 · 네트워크 드라이브 | US-01 (AC-01-1 ~ 5), US-02 (AC-02-1 ~ 4) | C-28, C-03, C-11, C-27 | U2 navigation (AC-02-4 는 U5) | OK | story map US-01, US-02 (회차 2 보완) |
| FR-02 | 보기 모드 · 정렬 · 그룹화 · 표시 토글 | US-03 (AC-03-1 ~ 5) | C-23, C-03 | U2 | OK | story map US-03 |
| FR-03 | 파일 조작 · 실행 취소 (창 단위 20건, 회차 2 상세화) | US-04 ~ US-07 (AC-04-1 ~ AC-07-2), US-16 | C-13, C-09, C-23, C-24 | U3 file-operations (U1 휴지통 검증, U4 칼럼뷰) | OK | story map US-04 ~ US-07, US-16 |
| FR-04 | 셸 컨텍스트 메뉴 · 드래그앤드롭 · 속성 | US-08, US-09, US-16 | C-14, C-15, C-11, C-12 | U3, U4 | OK | story map US-08, US-09, US-16 |
| FR-05 | 이름 필터 · 색인 검색 | US-10 (AC-10-1 ~ 4), US-11 (AC-11-1 ~ 3) | C-29, C-05, C-11 | U2 | OK | story map US-10, US-11 |
| FR-06 | zip 탐색 | US-12 (AC-12-1 ~ 3) | C-11, C-23 | U2 | OK | story map US-12 |
| FR-07 | 칼럼뷰 (Finder 스타일) | US-13 (AC-13-1 ~ 6) | C-24, C-04, C-34 | U4 column-view (U1 기초) | OK | story map US-13 |
| FR-08 | 칼럼뷰 미리보기 열 | US-15 (AC-15-1 ~ 4) | C-24, C-25 | U4 | OK | story map US-15 |
| FR-09 | 칼럼뷰 키보드 · 파일 조작 | US-14 (AC-14-1 ~ 4), US-16 (AC-16-1 ~ 4) | C-24, C-04, C-08, C-13 | U4 (AC-16-3 다른 pane 대상은 U5) | OK | story map US-14, US-16 (회차 2 보완) |
| FR-10 | 분할 레이아웃 | US-17 (AC-17-1 ~ 3) | C-02, C-21 | U5 split-view | OK | story map US-17 |
| FR-11 | pane 독립 상태 · UI 배치 | US-18 (AC-18-1 ~ 4) | C-03, C-22, C-28, C-29 | U5 | OK | story map US-18 |
| FR-12 | pane 간 드래그 · 활성 표시 | US-19 (AC-19-1 ~ 4) | C-15, C-22 | U5 | OK | story map US-19 |
| FR-13 | Win+E 연결 켜기 · 끄기 | US-20 (AC-20-1 ~ 4) | C-18, C-31 | U6 settings-session (U1 엔진) | OK | story map US-20 |
| FR-14 | Win+E 마다 새 프로세스 | US-21 (AC-21-1 ~ 3) | C-33 | U1 foundation | OK | story map US-21 |
| FR-15 | 새 창 시작 상태 | US-22 (AC-22-1 ~ 4) | C-01, C-06, C-17 | U6 | OK | story map US-22 |
| FR-16 | 세션 복원 | US-23 (AC-23-1 ~ 5) | C-07, C-19, C-17, C-33 | U6 | OK | story map US-23 |
| FR-17 | 앱 폰트 | US-24 (AC-24-1 ~ 3) | C-30, C-34, C-31 | U6 | OK | story map US-24 |
| FR-18 | 라이트 · 다크 · Mica | US-25 (AC-25-1 ~ 3) | C-30, C-21 | U6 (U1 감지) | OK | story map US-25 |
| FR-19 | 단축키 | US-01, US-14, US-19, US-26 (AC-26-1 ~ 3) | C-08, C-31 | U6 (U2 · U5 기본 키) | OK | story map US-26 |
| FR-20 | 설정 파일 | US-27 (AC-27-1 ~ 3) | C-06, C-19 | U6 | OK | story map US-27 |
| FR-21 | 한국어 UI · 문자열 분리 | US-27 (AC-27-4, AC-27-5) | C-10 | U6 (U2 문자열) | OK | story map US-27 |
| FR-22 | 미리보기 창 (P1-Should) | US-28 (AC-28-1, 2) | C-25, C-22 | U4 | OK | story map US-28 |
| FR-23 | 세부 정보 창 (P1-Should) | US-29 (AC-29-1) | C-26 | U4 | OK | story map US-29 |
| FR-24 | 탭 (P2) | US-35 (AC-35-1) | C-03, C-22 (확장 지점) | 2차 백로그 | Deferred | requirements.md 4.7 (P2), unit-of-work.md "2차 (P2) 백로그", audit.md 2026-12-07T09:36:44Z 확인 Q1-A |
| FR-25 | 폴더 열기 연결 (P2) | US-36 (AC-36-1) | C-18 (확장 지점) | 2차 백로그 | Deferred | requirements.md 4.7, Q9 답변 "추후" |
| FR-26 | 설치 프로그램 (P2) | US-37 (AC-37-1) | C-18, C-33 (확장 지점) | 2차 백로그 | Deferred | requirements.md 4.7, Q16-C |
| FR-27 | 분할 프리셋 (P2-후보) | US-38 (AC-38-1) | C-07, C-02 (확장 지점) | 2차 백로그 | Deferred | requirements.md 4.7 |
| FR-28 | 프로세스 모드 (P2-후보) | US-39 (AC-39-1) | C-33 (확장 지점) | 2차 백로그 | Deferred | requirements.md 4.7, 확인 Q3 추천 근거 |

### ① Inception (4고리) - NFR

| ID | 내용 요약 | User Story · AC | 컴포넌트 | Unit | 상태 | 대상 · 사유 |
| --- | --- | --- | --- | --- | --- | --- |
| NFR-01 | 창 표시 300ms | US-21 (AC-21-2), US-33 (AC-33-1) | C-33, C-16, C-34 | U1 (+ 전 unit 회귀) | OK | TV-04 |
| NFR-02 | 1만 항목 200ms · 1초 | US-03 (AC-03-5) | C-23, C-11, C-16 | U2 | OK | - |
| NFR-03 | UI 스레드 50ms | US-10, US-15, US-30, US-33 (AC-33-2, AC-33-4) | C-16, C-34 | U1 ~ U6 | OK | component-dependency.md 스레드 경계 |
| NFR-04 | 메모리 100MB | US-33 (AC-33-3) | C-33 | U1 (측정), Build and Test | OK | TV-04 |
| NFR-05 | 칼럼뷰 200ms | US-13 (AC-13-6) | C-24, C-16 | U4 | OK | - |
| NFR-06 | 느린 경로 격리 | US-30 (AC-30-1 ~ 4), US-02 (AC-02-3) | C-16, C-03, C-22 | U2 | OK | - |
| NFR-07 | 창마다 프로세스 | US-21 (AC-21-3), US-31 (AC-31-3) | C-33 | U1 (AC-31-3 세션 복원 부분은 U6) | OK | story map US-31 (회차 2 보완) |
| NFR-08 | 셸 확장 오류 방어 | US-31 (AC-31-1 ~ 3), AC-08-4, AC-15-4 | C-12 | U1 | OK | - |
| NFR-09 | 세션 2초 저장 · 원자성 | US-23 (AC-23-3, 4) | C-07, C-19 | U6 | OK | - |
| NFR-10 | 오류 로그 | US-32 (AC-32-1 ~ 3) | C-20 | U1 | OK | - |
| NFR-11 | 데이터 안전 | US-04 (AC-04-5), US-05 | C-13 | U3 | OK | - |
| NFR-12 | Windows 11 22H2+ | US-34 (AC-34-1, 2) | C-17, C-33 | U1 | OK | - |
| NFR-13 | 권한 · HKCU · 네트워크 통신 없음 | US-20 (AC-20-3), US-34 (AC-34-1, 4) | C-18, C-33 | U1, U6 | OK | - |
| NFR-14 | Win+E 원복 | US-20 (AC-20-2) | C-18 | U1 (엔진), U6 | OK | TV-02 |
| NFR-15 | Per-Monitor DPI | US-34 (AC-34-3) | C-21 | U1 | OK | - |
| NFR-16 | portable exe | US-34 (AC-34-1) | C-33 | U1 | OK | - |
| NFR-17 | 테스트 방침 (단위 · PBT) | 스토리 없음 (PBT 대상 AC-10-2, AC-13-2, AC-17-3, AC-23-5, AC-27-2) | C-01 ~ C-09 (core) | 전 unit (unit-of-work.md 코드 구성 · 테스트 구분 규칙) | OK | NFR 은 컴포넌트 · Unit 직접 연결 허용 |

### ① Inception (4고리) - AC → Unit

| 스토리 | AC | Unit | 상태 | 대상 · 사유 |
| --- | --- | --- | --- | --- |
| US-01 ~ US-03, US-10 ~ US-12, US-30 | AC-01-1 ~ AC-03-5, AC-10-1 ~ AC-12-3, AC-30-1 ~ 4 (31개) | U2 navigation (AC-02-4 는 U5 에서 완성) | OK | story map (회차 2 보완) |
| US-04 ~ US-09 | AC-04-1 ~ AC-09-3 (20개) | U3 file-operations | OK | story map |
| US-13 ~ US-16, US-28, US-29 | AC-13-1 ~ AC-16-4, AC-28-1 ~ AC-29-1 (21개) | U4 column-view (AC-16-3 다른 pane 대상은 U5) | OK | story map (회차 2 보완) |
| US-17 ~ US-19 | AC-17-1 ~ AC-19-4 (11개) | U5 split-view | OK | story map |
| US-20, US-22 ~ US-27 | AC-20-1 ~ 4, AC-22-1 ~ AC-27-5 (27개) | U6 settings-session | OK | story map |
| US-21, US-31 ~ US-34 | AC-21-1 ~ 3, AC-31-1 ~ AC-34-4 (17개) | U1 foundation (US-33 은 전 unit 회귀, AC-31-3 세션 복원 부분은 U6) | OK | story map (회차 2 보완) |
| US-35 ~ US-39 | AC-35-1 ~ AC-39-1 (5개) | 2차 백로그 | Deferred | unit-of-work-story-map.md "2차 백로그" |

- 정상 · 경계 · 오류 AC 모두 소속 스토리의 unit 으로 배정됨 (스토리 단위 배정, AC 개별 배정 누락 없음)

## 3. 역방향 추적 (근거 없는 항목)

| 항목 | 위치 | 상태 | 사유 |
| --- | --- | --- | --- |
| C-01 ~ C-34 컴포넌트 전체 | components.md | OK (ORPHAN 없음) | application-design.md 4절에서 모든 컴포넌트가 1개 이상 스토리에 연결됨 |
| C-34 RenderContext | components.md | OK | 설계 Q4-B (칼럼뷰 직접 구현) 에서 파생, US-13 · US-24 |
| C-12 ErrorBoundary `guard_callback` | component-methods.md | OK | NFR-08, AC-31-2 |
| ColumnModel · ItemModel `sort_items` | component-methods.md | OK | 칼럼뷰 열 표시 순서 (FR-07), 요구 Q7-C (열별 정렬 지정) 는 미선택이므로 기본 정렬 용도로 한정 |
| TV-01 ~ TV-06 | application-design.md 3절 | OK | execution-plan.md 위험 4건 + 설계 Q4-B · Q7-A 파생 |
| story map 행 | unit-of-work-story-map.md | OK | 모든 행이 stories.md 스토리 |

## 4. 일관성 경고

- 없음 (회차 1 경고 4건 해소 + 재점검 중 발견 1건 해소)

| 회차 1 경고 | 보완 내용 | 확인 위치 |
| --- | --- | --- |
| W-1 AC-02-4 확인 unit 불일치 | US-02 에 U5 부분 기여 추가 | unit-of-work-story-map.md U5 행, 스토리 → Unit 표, 변경 이력 |
| W-2 AC-16-3 확인 unit 불일치 | US-16 에 U5 부분 기여 추가 | 같은 파일 |
| W-3 칼럼뷰 접근성 범위 제외 미기재 | 8절 범위 제외에 추가 | requirements.md 8절, 11절 변경 이력 |
| W-4 실행 취소 상세 미반영 | FR-03 에 창 단위 20건 · 영구 삭제 제외 · 기록 비공유 추가 | requirements.md FR-03, 11절 변경 이력 |
| (회차 2 발견) AC-31-3 세션 복원 확인은 U6 이후 가능 | US-31 에 U6 부분 기여 추가 | unit-of-work-story-map.md U6 행, 변경 이력 |

- 회차 2 에서 AC 129건을 다시 훑어 "뒤 unit 기능이 있어야 확인 가능한 AC" 를 점검. 위 3건 (AC-02-4, AC-16-3, AC-31-3) 외에는 배정 unit 이 의존 unit 보다 뒤에 있어 문제 없음 (예: AC-18-1 칼럼뷰 = U5 > U4, AC-22-3 분할 = U6 > U5, AC-24-1 칼럼뷰 폰트 = U6 > U4)

## 5. 보완 제안

- 없음

## 6. 한계

- AI 가 문서를 대조한 결과이며 기계 검증 (2.x `traceability.json` + 검사 엔진) 이 아님
- AC → Unit 은 스토리 단위 배정을 상속해 판정함 (AC 별 개별 배정 표는 산출물에 없음)
- NFR-17 은 스토리 없이 컴포넌트 · unit 규칙으로 직접 연결해 OK 판정
- "뒤 unit 의존 AC" 점검은 AC 문장을 읽어 판단한 것으로, 구현 시 추가로 드러날 수 있음 (각 unit Code Generation 계획에서 재확인)

## 7. 사람 확인

- [ ] 점검 결과 검토 완료 (승인자: [ ], 시각: [ ])
