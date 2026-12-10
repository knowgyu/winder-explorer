# 실행 계획 (Execution Plan)

## 상세 분석 요약

### 입력
- requirements.md (FR-01 ~ FR-28, NFR-01 ~ NFR-17, 11절 변경 이력 포함)
- requirement-verification-questions.md, requirement-clarification-questions.md (답변 포함)
- stories.md (Epic 8, 스토리 39), personas.md (P-01)

### 변경 영향 평가
- **사용자에게 보이는 변경**: Yes - 앱 전체가 새 UI (기본 보기, 칼럼뷰, 분할 보기, 설정)
- **구조 변경**: Yes - 신규 앱 아키텍처 (창 프로세스 모델, UI 스레드 / 작업 스레드 분리, 셸 COM 연동 계층)
- **데이터 모델 변경**: Yes - 신규 상태 모델 (pane 레이아웃, 칼럼뷰 열 상태, 탐색 기록, 설정, 세션)
- **API 변경**: No (외부 API 없음). 내부 모듈 경계와 Windows 셸 · 레지스트리 연동 인터페이스는 신규 정의
- **NFR 영향**: Yes - 성능 (NFR-01 ~ NFR-05) · 안정성 (NFR-06 ~ NFR-11) 이 설계를 좌우

### 위험 평가
- **위험 수준**: High
  - `IExplorerBrowser` 내장 영역의 폰트 · 테마 적용 한계 (requirements.md 9절) → 해소: 폰트 제외 · 1차 라이트만 (2026-12-07T11:03:47Z)
  - 기본 보기의 UI 스레드 동기 실행 (응답 없는 네트워크 경로), 기본 보기 안 조작과 실행 취소 충돌 (외부 리뷰 지적, U1 스파이크 TV-06 · TV-07)
  - 외부 셸 확장의 네이티브 오류는 같은 프로세스 안에서 완전히 막을 수 없음
  - Win+E 레지스트리 연결의 Windows 업데이트 의존성
  - Rust 에서 Win32 · COM 직접 사용 (unsafe 코드 비중, 스레드 apartment 모델)
- **롤백 복잡도**: Easy - 신규 portable exe, 시스템 변경은 HKCU Win+E 연결 1건이며 원복 기능 (US-20) 포함
- **테스트 복잡도**: Complex - UI · 셸 연동은 수동 확인 비중이 높고, 성능 수치 측정 필요

### 위험 대응 권고
- Application Design 에 "기술 검증 항목" 을 두고, 위 위험 4건을 가장 먼저 만드는 unit 에서 최소 구현으로 확인 (검증 결과에 따라 설계 · 요구사항 재합의)

## 워크플로우 시각화

```mermaid
flowchart TD
    Start(["사용자 요청"])

    subgraph INCEPTION["INCEPTION PHASE"]
        WD["Workspace Detection<br/><b>COMPLETED</b>"]
        RE["Reverse Engineering<br/><b>SKIP</b>"]
        RA["Requirements Analysis<br/><b>COMPLETED</b>"]
        US["User Stories<br/><b>COMPLETED</b>"]
        WP["Workflow Planning<br/><b>COMPLETED</b>"]
        AD["Application Design<br/><b>EXECUTE</b>"]
        UG["Units Generation<br/>(Planning + Generation)<br/><b>EXECUTE</b>"]
    end

    subgraph CONSTRUCTION["CONSTRUCTION PHASE (unit 별 반복)"]
        FD["Functional Design<br/><b>EXECUTE</b>"]
        NFRA["NFR Requirements<br/><b>EXECUTE</b>"]
        NFRD["NFR Design<br/><b>EXECUTE</b>"]
        ID["Infrastructure Design<br/><b>SKIP</b>"]
        CG["Code Generation<br/>(Planning + Generation)<br/><b>EXECUTE</b>"]
        BT["Build and Test<br/><b>EXECUTE</b>"]
    end

    subgraph OPERATIONS["OPERATIONS PHASE"]
        DPL["Deployment Pipeline<br/><b>EXECUTE</b>"]
        ENV["Environment Provisioning<br/><b>SKIP</b>"]
        DEX["Deployment Execution<br/><b>SKIP</b>"]
        OBS["Observability Setup<br/><b>SKIP</b>"]
        INC["Incident Response<br/><b>SKIP</b>"]
        PERF["Performance Validation<br/><b>SKIP</b>"]
        FBO["Feedback and Optimization<br/><b>SKIP</b>"]
    end

    Start --> WD
    WD -.-> RE
    WD --> RA
    RA --> US
    US --> WP
    WP --> AD
    AD --> UG
    UG --> FD
    FD --> NFRA
    NFRA --> NFRD
    NFRD -.-> ID
    NFRD --> CG
    CG --> BT
    BT --> DPL
    DPL --> End(["완료"])

    style WD fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style RA fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style US fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style WP fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style CG fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style BT fill:#4CAF50,stroke:#1B5E20,stroke-width:3px,color:#fff
    style AD fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style UG fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style FD fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style NFRA fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style NFRD fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style RE fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style ID fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style DPL fill:#FFA726,stroke:#E65100,stroke-width:3px,stroke-dasharray: 5 5,color:#000
    style ENV fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style DEX fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style OBS fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style INC fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style PERF fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style FBO fill:#BDBDBD,stroke:#424242,stroke-width:2px,stroke-dasharray: 5 5,color:#000
    style Start fill:#CE93D8,stroke:#6A1B9A,stroke-width:3px,color:#000
    style End fill:#CE93D8,stroke:#6A1B9A,stroke-width:3px,color:#000
    style INCEPTION fill:#BBDEFB
    style CONSTRUCTION fill:#C8E6C9
    style OPERATIONS fill:#FFF59D

    linkStyle default stroke:#333,stroke-width:2px
```

### 텍스트 대안

```
INCEPTION PHASE
- Workspace Detection (COMPLETED)
- Reverse Engineering (SKIP - Greenfield)
- Requirements Analysis (COMPLETED)
- User Stories (COMPLETED)
- Workflow Planning (COMPLETED)
- Application Design (EXECUTE)
- Units Generation (EXECUTE)

CONSTRUCTION PHASE (unit 마다 반복)
- Functional Design (EXECUTE)
- NFR Requirements (EXECUTE)
- NFR Design (EXECUTE)
- Infrastructure Design (SKIP)
- Code Generation (EXECUTE)
- Build and Test (EXECUTE, 모든 unit 완료 후 1회)

OPERATIONS PHASE
- Deployment Pipeline (EXECUTE - GitHub Actions 로 태그 push 시 portable exe 를 GitHub Release 에 업로드)
- 나머지 6개 stage SKIP (운영 서버 없음)
```

## 실행할 Phase

### INCEPTION PHASE
- [x] Workspace Detection (COMPLETED)
- [x] Reverse Engineering (SKIPPED)
  - **근거 (Rationale)**: Greenfield, 기존 코드 없음
- [x] Requirements Analysis (COMPLETED)
- [x] User Stories (COMPLETED)
- [x] Execution Plan (COMPLETED, 승인 대기)
- [ ] Application Design - EXECUTE
  - **근거 (Rationale)**: 신규 컴포넌트 다수 (창 · 프로세스 진입점, pane 관리, 기본 보기 호스트 (`IExplorerBrowser`), 칼럼뷰, 폴더 트리, 셸 연동 · 오류 방어 계층, 작업 스레드, 설정 · 세션 저장, Win+E 연결, 로그) 와 그 사이 책임 · 의존성 정의 필요. 위험 4건의 기술 검증 항목도 여기서 정의
- [ ] Units Generation - EXECUTE
  - **근거 (Rationale)**: 순수 로직 (상태 모델 · 설정 · 세션), Windows 셸 연동, UI 계층, 시스템 연동 (Win+E · 로그) 으로 나눠야 하며, 위험 검증 unit 을 먼저 진행하는 순서 결정 필요. Rust workspace 의 crate 분할과 연결

### CONSTRUCTION PHASE
- [ ] Functional Design - EXECUTE (unit 별)
  - **근거 (Rationale)**: 칼럼뷰 열 교체 규칙, pane 레이아웃 · 독립 기록, 세션 · 설정 데이터 구조, 시작 위치 대체 규칙 등 상태 모델 · 규칙 상세 설계 필요. PBT-01 (속성 식별) 산출물 작성 지점 (부분 적용 모드에서 권고)
- [ ] NFR Requirements - EXECUTE (unit 별)
  - **근거 (Rationale)**: 성능 · 안정성 수치 목표가 명확하고, crate 선택 (Win32 바인딩, 직렬화, PBT 프레임워크 = PBT-09 강제) 등 기술 스택 결정 필요. crate 추가는 사용자 확인 후 확정 (CLAUDE.md)
- [ ] NFR Design - EXECUTE (unit 별)
  - **근거 (Rationale)**: UI 스레드 / 작업 스레드 분리, 취소 가능한 비동기 열거, COM apartment 모델, 패닉 · COM 오류 경계, 원자적 파일 저장 등 NFR 패턴 반영 필요
- [ ] Infrastructure Design - SKIP
  - **근거 (Rationale)**: 클라우드 · 서버 · 배포 인프라 없음. 실행 환경 (Windows 11 x64, `%APPDATA%` · `%LOCALAPPDATA%` 경로, HKCU 레지스트리) 은 requirements.md 와 Functional Design 에서 정의
- [ ] Code Generation - EXECUTE (ALWAYS)
  - **근거 (Rationale)**: 구현 계획과 코드 생성 필요
- [ ] Build and Test - EXECUTE (ALWAYS)
  - **근거 (Rationale)**: 빌드, 단위 · 속성 기반 테스트, 수동 확인 목록, 성능 측정 (NFR-01 ~ NFR-05) 지침 필요

### OPERATIONS PHASE
- [ ] Deployment Pipeline - EXECUTE (2026-12-07T11:03:47Z 변경)
  - **근거 (Rationale)**: 배포 대상 확인 = GitHub private 저장소 `knowgyu/winder` 의 Release (NFR-16). 태그 push → 빌드 · 테스트 → portable exe 업로드 흐름과 롤백 (이전 Release 유지) 정의 필요. CI (push · PR 검사) 는 Build and Test 에서 구성
- [ ] Environment Provisioning - SKIP
  - **근거 (Rationale)**: 실행 환경 = 사용자 PC, 빌드 환경 = GitHub 호스팅 Windows runner (별도 준비 없음)
- [ ] Deployment Execution - SKIP
  - **근거 (Rationale)**: Release 업로드는 Deployment Pipeline 의 자동 흐름으로 충분, 사용자 PC 설치 단계 없음 (portable exe)
- [ ] Observability Setup - SKIP
  - **근거 (Rationale)**: 운영 서비스 아님. 로컬 오류 로그 (NFR-10) 는 Construction 에서 구현
- [ ] Incident Response - SKIP
  - **근거 (Rationale)**: 운영 서비스 아님. 비정상 종료 대응은 세션 복원 (FR-16) 으로 앱 안에서 처리
- [ ] Performance Validation - SKIP
  - **근거 (Rationale)**: 실사용 환경 = 개발 PC 와 동일하므로 Build and Test 성능 측정으로 충분
- [ ] Feedback & Optimization - SKIP
  - **근거 (Rationale)**: 운영 데이터 없음. 1차 사용 후 개선 과제는 다음 "Using AI-DLC" 요청 (2차) 의 입력으로 사용

## 예상 일정
- **남은 stage**: INCEPTION 2개 (Application Design, Units Generation) + CONSTRUCTION unit 별 4개 (Functional Design, NFR Requirements, NFR Design, Code Generation) x unit 수 + Build and Test 1개
- **unit 수**: Units Generation 에서 확정 (예상 4 ~ 6개)
- **예상 소요**: 사용자 승인 주기에 좌우됨. stage 당 질문 · 승인 1 ~ 2회 기준, unit 1개당 4회 이상 승인 필요

## 성공 기준
- **주 목표**: 기본 탐색기를 대체해 매일 쓸 수 있는 1차 릴리스 (P1-Must 스토리 32개 충족)
- **핵심 결과물**: Rust workspace 소스, 단위 · 속성 기반 테스트, portable exe, 빌드 · 테스트 · 성능 측정 지침
- **품질 게이트**:
  - P1-Must 스토리의 AC 전부 충족 (자동 = 테스트 통과, 수동 = 확인 목록 통과, 성능 = 측정값 기준 이내)
  - NFR-01 ~ NFR-05 측정값이 목표 이내 (미달 시 사용자 승인 하에 조정, requirements.md 9절)
  - PBT 부분 적용 규칙 (PBT-02, 03, 07, 08, 09) 준수
  - Win+E 연결 켜기 · 끄기 후 레지스트리 원복 확인 (AC-20-2)

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | Deployment Pipeline SKIP → EXECUTE (GitHub Release), CI 는 Build and Test 에 포함, U1 Code Generation 계획에 스파이크 (TV 선행) 추가 예정, 위험 목록 갱신 | 외부 리뷰 (Fable 5.2) 후속 사용자 결정 2026-12-07T10:58:54Z · 11:03:47Z |
