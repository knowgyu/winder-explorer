# 기술 스택 결정 - U2 navigation

- 출처: 계획 `aidlc-docs/construction/plans/navigation-nfr-requirements-plan.md` Q1 ~ Q9 (모두 A) · AI 판단 항목
- 기준 = U1 `aidlc-docs/construction/foundation/nfr-requirements/tech-stack-decisions.md`. 이 문서는 U1 대비 변경분만 적음 (적지 않은 항목은 U1 그대로)

## 1. 변경 없음 (U1 그대로)

| 항목 | 내용 |
| --- | --- |
| 언어 · 툴체인 · 대상 | Rust edition 2024, 1.95.0 고정 (`rust-toolchain.toml`), `x86_64-pc-windows-msvc` |
| 의존성 crate | `windows` `=0.101.0`, `windows-core` `=0.101.0`, (dev) `proptest` 1.12. 새 crate 없음 (Q8-A). 사용 위치만 확대: `proptest` 1.12 를 `winder-ui` dev-dependency 로도 사용 (같은 crate · 같은 버전, 새 다운로드 없음, 사용자 승인 2026-12-08T09:10:01Z) |
| 빌드 설정 | release `opt-level=3` · `lto="thin"` · `codegen-units=1` · `panic="unwind"`, CRT 정적 링크, 매니페스트 링커 포함, `/DEPENDENTLOADFLAG:0x800` |
| 품질 도구 | rustfmt, clippy `-D warnings`, workspace lints, `unsafe` 경계, GitHub Actions CI → `tools/check.ps1`, Release workflow |
| 비동기 · UI 프레임워크 | 쓰지 않음 (STA 작업 스레드 풀 + Windows 기본 컨트롤 직접 호스팅) |

## 2. `windows` feature 추가 · 사용 API (Q5-A, Code Generation 에서 확정)

새 다운로드 없음 (같은 `windows` crate 의 feature 만 켬). 모두 공개 문서화 API, 최소 지원 OS ≤ 22621 (NFR-12), 로컬 COM · 셸 호출만 (외부 통신 없음, NFR-13)

| crate | 추가 feature | 용도 |
| --- | --- | --- |
| `winder-shell` | `Win32_System_Search`, `Win32_System_Search_Common` | 검색어 해석 (`IQueryParserManager` · `IQueryParser` · `IQuerySolution` → `ICondition`), 색인 범위 확인 (`ISearchManager` → `ISearchCatalogManager` → `ISearchCrawlScopeManager::IncludedInCrawlScope`) |
| `winder-shell` · `winder-ui` | (기존 `Win32_UI_Shell` · `Win32_System_Com` · `Win32_System_Variant` 범위, 추가 없음 예상) | 아래 표의 셸 API |

| 기능 | API | 위치 (crate · 스레드) | 근거 |
| --- | --- | --- | --- |
| 색인 검색 결과 위치 | `ISearchFolderItemFactory` (`SetScope` · `SetCondition` · `SetDisplayName` · `GetIDList`) | shell · 작업 스레드 (`check:worker-module`) | BR-N-31 · 32, Q5-A |
| 검색어 해석 (탐색기와 같은 고급 구문) | `IQueryParserManager::CreateLoadedParser` (시스템 언어, 카탈로그 `SystemIndex`) → `IQueryParser::Parse` → `IQuerySolution::GetQuery` | shell · 작업 스레드 | BR-N-31 |
| 색인 범위 · 서비스 상태 | `CSearchManager` 생성 (실패 = 서비스 꺼짐 = 색인 없음) → `ISearchCrawlScopeManager::IncludedInCrawlScope(범위 URL)` | shell · 작업 스레드 | BR-N-33 |
| 보기 모드 · 정렬 · 그룹 | `IFolderView2` (`SetViewModeAndIconSize` · `SetSortColumns` · `SetGroupBy` · 읽기), 기본 보기 옵션 = 보기 상태 저장 끔 (`EBO_NOPERSISTVIEWSTATE`) | ui · UI 스레드 | BR-N-19 ~ 22 |
| 이름 필터 | 기본 보기 항목 필터 (`IFolderFilter` · `IFolderFilterSite`), 판정 = core `name_matches` | ui · 호출 스레드는 실측 (NFR-03 필터 행) | BR-N-27 ~ 30, Q2-A |
| zip 기본 동작 가로채기 | 셸 보기 호스트 콜백 (`ICommDlgBrowser::OnDefaultCommand`) | ui · UI 스레드 (`guard_callback`) | BR-N-37 |
| 열거 완료 신호 (측정 · 상태 표시줄) | 셸 폴더 보기 자동화 이벤트 `DShellFolderViewEvents::EnumDone` (`IShellFolderViewDual` 연결점, `IDispatch` 수신 구현 `#[implement]`) | ui · UI 스레드 | NFR-02 측정 (Q1-A) |
| 표시 옵션 읽기 · 쓰기 | `SHGetSetSettings` (`SSF_SHOWALLOBJECTS` · `SSF_SHOWEXTENSIONS` · `SSF_SHOWSUPERHIDDEN` 읽기), 변경 알림 `WM_SETTINGCHANGE` | ui · UI 스레드 (짧은 호출) | BR-N-25 · 26 |
| 위치 사라짐 · 이름 변경 | `SHChangeNotifyRegister` (현재 폴더 삭제 · 이름 변경 · 장치 제거), `WM_DEVICECHANGE` | ui · UI 스레드 (알림 수신만, 상위 찾기는 작업 스레드) | BR-N-16 · 48 |
| 주소 해석 · 하위 폴더 열거 | `SHParseDisplayName` · `IShellFolder::ParseDisplayName` (기준 폴더) · `IShellFolder::EnumObjects` (U1 해석 · 열거 확장), 환경 변수 확장 | shell · 작업 스레드 | BR-N-02 · 08 · 09 |
| 표시 이름 · 파싱 이름 | `SHGetNameFromIDList` (`SIGDN_NORMALDISPLAY` · `SIGDN_DESKTOPABSOLUTEPARSING`) | shell · 작업 스레드 (`Describe`), Ctrl+N 만 UI 스레드 1회 (NFR-03 실측) | BR-N-06 · 54 |
| 트리 | `INameSpaceTreeControl` 열거 플래그 (폴더 · 숨김), 펼침 · `SetItemState` · `EnsureItemVisible` | ui · UI 스레드 (비동기 펼침) | BR-N-41 ~ 43 |
| 드라이브 종류 (자동 완성 네트워크 판정) | `GetDriveTypeW` (기존 `Win32_Storage_FileSystem`), 갱신 계기 `WM_DEVICECHANGE` | shell · 작업 스레드 (UI 는 결과 표만 읽음) | BR-N-62, NFR Design LC-22 |

## 3. 측정 도구 (Q1-A · Q2-A · Q3-A · Q4-A · Q6-A)

| 도구 | 내용 | 기준 |
| --- | --- | --- |
| `winder-app` 측정 모드 `--measure-folder <경로>` (+ `--measure-scenario <이름>`, `--measure-out`, `--measure-idle`) | U1 `--measure-startup` 과 같은 구조 (관찰자 → CSV 1줄 → 창 닫기). 시나리오: `navigate` (1만 항목 10회), `idle` (1천 항목 자세히 1분), `filter` (10자 입력 2조건), `complete` (자동 완성), `zip` (2종) | release 판정, debug 는 참고 |
| `tools/measure-folder.ps1` | 시험 폴더 · zip 생성 (`%TEMP%\winder-measure\`, 끝나면 삭제) → 시나리오 실행 → 중앙값 · 최소 · 최대 → 종료 코드 0 · 1 · 2 (U1 `measure-startup.ps1` 과 같음). PowerShell 7, 추가 모듈 없음 | NFR-02 · 03 · 04 · 06 |
| 검증 메뉴 TV-07 확장 (debug) | 응답 없는 문서용 주소 (`192.0.2.0/24`) 로 교체 보기 4회 · 강제 해제. U1 `ResponsivenessProbe` 재사용 | NFR-04 (2) · 해제 비용, NFR-06 |
| UI 감시 (LC-06) | U1 그대로 (메시지마다 QPC, 50ms 초과 Warn, 최대값) | NFR-03 |

## 4. 검사 도구 변경 (Q9-A)

| 위치 | 추가 검사 | 근거 |
| --- | --- | --- |
| `cargo test` (CI 자동 포함) | 한글 문자열 리터럴 검사: `winder-core` 통합 시험이 4 crate `src` 를 표준 라이브러리로 읽어 문자열 리터럴 안 한글을 찾음. 허용 = 문자열 표 파일 · 시험 코드 · 로그 기록 호출 인수 · 주석 | BR-N-59, AC-27-5 |
| `cargo test` | 기본 단축키 표 맥락별 중복 없음 (`find_conflicts` 빈 목록), Ctrl+Shift+1 ~ 8 대응, 파일 조작 키 미포함 | BR-N-51 · 56 |
| `cargo test` | 문자열 표 전수 (모든 `StrKey` 비어 있지 않음, 자리 표시 수 = 호출 인수 수) | BR-N-57 · 58 |
| `tools/check.ps1` 소스 검사 | 작업 스레드 모듈 규칙 (`check:worker-module`) 대상 API 추가: `ISearchFolderItemFactory`, `IQueryParserManager`, `CSearchManager` · `ISearchManager`, `IShellFolder::ParseDisplayName` · `EnumObjects` 경유 해석 · 열거 함수. `winder-ui` · `winder-app` 에 0건 | AC-33-4, BR-F-82, NFR-03 |
| `tools/check.ps1` 소스 검사 | 레지스트리 쓰기 API (`RegSetValueExW` · `RegCreateKeyExW` · `RegDeleteValueW` · `RegDeleteKeyW` 등) 는 U1 실행 단축키 레지스트리 모듈에만 (표시 옵션은 `SHGetSetSettings` 만) | NFR-13, BR-N-25 |
| CI | 변경 없음 (`check.ps1` 이 위 검사를 포함). 성능 측정은 CI 에서 실행하지 않음 (러너 성능 편차) | Q9-A |

## 5. PBT 설정 (PBT-09 준수 확인)

| PBT-09 요구 | 충족 방법 | 판정 |
| --- | --- | --- |
| 주 언어에 맞는 프레임워크 선택 · 설정 | `proptest` 1.12 (Rust 권장 프레임워크, U1 Q2-A), U2 도 같은 설정 | 준수 |
| 도메인 타입용 사용자 정의 생성기 | U1 `crates/winder-core/tests/common/mod.rs` 에 추가: 항목 목록 (이름 · 파일 이름 · 폴더 여부, 한글 · 대소문자 · 특수 문자), SHITEMID 기반 PIDL (길이 0 · 최대 · 잘림), 이동 명령 순서 (요청 · 도착 · 실패 · 취소 · 기록 이동), 주소 입력 분류별 생성기 (정답 분류 포함), 교체 보기 목록. `BoxedStrategy` (debug 스택 한도) | 준수 |
| 실패 사례 자동 축소 | 축소 기본값 유지 (끄거나 우회하지 않음) | 준수 |
| seed 기반 재현 | 실패 seed = `proptest-regressions/<파일>.txt` (`FileFailurePersistence::Direct`, U1 설정), 저장소 커밋, CI 로그에 축소 입력 · seed 출력 | 준수 |
| 기존 시험 실행기와 통합 | `cargo test --workspace` (CI · `check.ps1` 포함). 속성 시험 파일 = `tests/<주제>_prop.rs` (PBT-10) | 준수 |

- 속성 위치: P-01 ~ P-09 = `winder-core` 시험. P-10 (`retire_plan`, `winder-ui` 의 순수 함수) = `winder-ui` 시험에서 `proptest` 를 dev-dependency 로 사용 (같은 crate · 같은 버전, `Cargo.lock` 에 이미 있어 새 다운로드 없음. U1 승인 crate 의 사용 위치 확대, 사용자 승인 2026-12-08T09:10:01Z)
- 사례 수: 기본 256 (`PROPTEST_CASES` 로 변경 가능), 작성 중 확인용 집중 실행은 U1 처럼 Code Generation 요약에 기록
- PBT-09 판정: 준수 (차단 사항 없음)

## 6. 쓰지 않기로 한 선택지

| 선택지 | 제외 사유 |
| --- | --- |
| `search-ms:` 문자열로 검색 위치 만들기 | 검색어 · 범위 escape 오류 위험, 구조화된 API 로 같은 결과 (Q5) |
| Windows Search OLE DB (SQL 질의) | 결과를 기본 보기에 표시할 수 없고 색인 없는 위치 검색 불가 (Q5, BR-N-32 · 33) |
| `unicode-normalization` | 의존성 최소 원칙, 필요해지면 Windows `NormalizeString` 으로 crate 없이 가능 (Q8, BR-N-27 한계 유지) |
| 셸 자동 완성 (`SHAutoComplete`) | 열거 스레드 · 취소 · 네트워크 경로 제외 (BR-N-62) 를 제어할 수 없음 → 작업 스레드 + core 후보 계산 (BR-N-09) |
| CI 성능 측정 | 러너 성능 편차로 판정 불가 (Q9) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T09:02:02Z | 작성 | navigation-nfr-requirements-plan.md Q1 ~ Q9 답변 (모두 A) · AI 판단 항목 |
| 2026-12-08T09:11:17Z | `winder-ui` 의 `proptest` dev-dependency 승인 반영 (1 · 5절), 드라이브 종류 API 행 추가, 자동 완성 = 로컬 경로만 (TV-07 확장 · 제외 선택지 문구) | 사용자 답변 2026-12-08T09:09:08Z (NFR Design Q1-X, `proptest` 승인) |
