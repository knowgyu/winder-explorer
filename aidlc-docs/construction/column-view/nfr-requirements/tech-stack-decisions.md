# 기술 스택 결정 - U4 column-view

- 출처: 계획 `aidlc-docs/construction/plans/column-view-nfr-requirements-plan.md` Q1 ~ Q6 (모두 A, 위임 승인 2026-12-08T15:17:44Z) · AI 판단 항목
- 기준 = U1 ~ U3 `tech-stack-decisions.md`. 이 문서는 U3 대비 변경분만 적음 (적지 않은 항목은 U1 ~ U3 그대로)

## 1. 변경 없음 (U1 ~ U3 그대로)

| 항목 | 내용 |
| --- | --- |
| 언어 · 툴체인 · 대상 | Rust edition 2024, 1.95.0 고정, `x86_64-pc-windows-msvc` |
| 의존성 crate | `windows` `=0.101.0`, `windows-core` `=0.101.0`, (dev) `proptest` 1.12 (`winder-core` · `winder-ui`). **새 crate 없음** (requirements 6절 · CLAUDE.md 2절, 위임 지시: 필요해 보이면 crate 없는 대안 + 아침 확인) |
| 빌드 설정 · 품질 도구 · CI | U1 그대로 (release 설정, rustfmt, clippy `-D warnings`, `unsafe` 경계, GitHub Actions → `tools/check.ps1`) |
| 비동기 · UI 프레임워크 | 쓰지 않음. U4 추가 = 창당 미리보기 STA 스레드 1개 (표준 라이브러리 스레드 + COM 초기화, 막히면 교체) |
| 이름 비교 · 정렬 | core 순수 함수 `logical_cmp` (crate · Windows API 없음, BR-C-21). `StrCmpLogicalW` 는 core 순수성 때문에 쓰지 않음 |

## 2. `windows` feature 추가 · 사용 API (Code Generation 에서 확정)

새 다운로드 없음 (같은 `windows` crate 의 feature 만 켬). 모두 공개 문서화 API, 최소 지원 OS ≤ 22621 (NFR-12), 로컬 호출만 (외부 통신 없음, NFR-13)

| crate | 추가 feature (예상) | 용도 |
| --- | --- | --- |
| `winder-ui` | `Win32_Graphics_Direct3D`, `Win32_Graphics_Direct3D11`, `Win32_Graphics_Dxgi` | 설계 Q8-C 작업 스레드 장치 준비 (Direct3D 11 장치 → Direct2D 장치 · 장치 컨텍스트, UI 스레드는 DXGI 스왑 체인만). U1 LC-09 의 "스왑 체인 교체 가능" 경로 |
| 나머지 | 기존 `Win32_UI_Shell` · `Win32_UI_Shell_PropertiesSystem` · `Win32_System_Com` · `Win32_Graphics_Imaging` · `Win32_Globalization` 범위 (추가 없음 예상) | 아래 표 |

| 기능 | API | 위치 (crate · 스레드) | 근거 |
| --- | --- | --- | --- |
| 그래픽 장치 준비 | `D3D11CreateDevice` (`D3D11_CREATE_DEVICE_BGRA_SUPPORT`, 하드웨어 → 실패 시 WARP), `ID2D1Factory1` (다중 스레드) `CreateDevice` → `ID2D1Device::CreateDeviceContext` | ui · 작업 스레드 (창당 1회) | BR-C-55, Q5-A |
| 그리기 대상 | `IDXGIFactory2::CreateSwapChainForHwnd` (창 1개), 백 버퍼 → `ID2D1Bitmap1` 대상, `Present`. 장치 손실 = `DXGI_ERROR_DEVICE_REMOVED` · `D2DERR_RECREATE_TARGET` → 다시 준비 (BR-F-74) | ui · UI 스레드 | BR-C-56 · 57 |
| 대체 경로 | U1 `ID2D1HwndRenderTarget` (작업 스레드 준비 불가 판명 시, NFR-03 1회성 예외 상한 150 ms) | ui · UI 스레드 | nfr-requirements 1절 대체 조건 |
| 열 열거 · 정렬 값 | `IShellFolder::EnumObjects` (U1), `IShellFolder2::GetDetailsEx` 또는 `IShellItem2::GetUInt64` · `GetFileTime` (크기 · 수정 날짜), 유형 = `SHGetFileInfoW` (`SHGFI_TYPENAME` · `SHGFI_USEFILEATTRIBUTES`, 확장자별 캐시), `FolderCaps` = `IShellItem::GetAttributes` (U3) | shell · 작업 스레드 | BR-C-19 · 21 |
| 미리보기 처리기 | 처리기 CLSID = `AssocQueryStringW` (`ASSOCSTR_SHELLEXTENSION`, 미리보기 처리기 GUID), 생성 = `CoCreateInstance(CLSCTX_LOCAL_SERVER)` 만 (Windows 미리보기 대리 프로세스, Q2-A), 초기화 = `IInitializeWithStream` → `IInitializeWithItem` → `IInitializeWithFile` 순, 표시 = `IPreviewHandler::SetWindow` · `SetRect` · `DoPreview` · `Unload`, 배경 · 글꼴 = `IPreviewHandlerVisuals` (있으면, 팔레트) | shell · ui · 창당 미리보기 STA 스레드 | BR-C-36, Q2-A |
| 미리보기 시간 상한 | `CoEnableCallCancellation` (미리보기 스레드) + 감시 측 `CoCancelCall` (5초), 안 풀리면 스레드 버림 (창당 2개 초과 = 처리기 미리보기 끔) | shell · 미리보기 스레드 · 감시 타이머 (UI 스레드는 메시지만) | Q3-A |
| 썸네일 | `IShellItemImageFactory::GetImage` (`SIIGBF_THUMBNAILONLY`, 크기 = 미리보기 열 폭 × DPI, 최대 1024 px) → `HBITMAP` → WIC → Direct2D 비트맵 (UI 스레드 변환 1회) | shell · 작업 스레드 (`PreviewInfo`) | BR-C-34 |
| 세부 정보 | `IShellItem2::GetPropertyStore` (`GPS_DEFAULT`), 목록 = `PKEY_PropList_PreviewDetails` → `PSGetPropertyDescriptionListFromString`, 표시 문자열 = `PSFormatForDisplay` | shell · 작업 스레드 (`Details`) | BR-C-41 |
| 미리보기 열 정보 형식 | `StrFormatByteSizeEx` (크기), `GetDateFormatEx` · `GetTimeFormatEx` (사용자 지역) | shell · 작업 스레드 | BR-C-34 |
| 기본 동사 실행 | `ShellExecuteExW` (`SEE_MASK_INVOKEIDLIST`, 부모 = 주 창, 오류 UI = Windows) | shell · 작업 스레드 (`Open(n)`) | BR-C-29 |
| 열 감시 | `SHChangeNotifyRegister` (열 폴더마다, 하위 제외, `SHCNE_CREATE` · `DELETE` · `RENAMEITEM` · `MKDIR` · `RMDIR` · `RENAMEFOLDER` · `UPDATEDIR` · `UPDATEITEM`), U2 LC-19 감시기 확장 | ui · UI 스레드 (메시지 수신만) | BR-C-48 |
| 글자 배치 · 맞춤 폭 | DirectWrite `IDWriteTextLayout` (U1), 맞춤 폭 = 이름 길이 상위 64개만 측정 | ui · UI 스레드 | BR-C-25 |

## 3. 측정 도구

| 도구 | 내용 | 기준 |
| --- | --- | --- |
| `--measure-folder` 칼럼뷰 시나리오 (설계 Q1-A) | U2 `FolderRun` 상태 기계에 `column`, `column-large`, `column-deep`, `column-preview`, `column-watch`, `column-idle` 추가. 입력 흉내 = 칼럼뷰 명령 (`ColumnSelect` · `ColumnMove` · 보기 전환) 직접 발행 (U2 `AddressSubmitted` 방식). CSV 참고 열 추가: `next_col_painted_ms` (선택마다 중앙값 · 최대), `switch_painted_ms`, `graphics_ready_ms`, `preview_shown_ms`, `preview_unload_ms`, `rescan_count`, `rescan_busy_ms`, `watch_settled_ms`, `prevhost_pws_mb` | release 판정 |
| `tools/measure-folder.ps1` 확장 | 시험 폴더 생성 추가 (`cols-1000`, 깊이 12 경로, 100 MB 텍스트 · 100 MB PDF (최소 PDF 구조 + 큰 내용 흐름, 스크립트 텍스트 생성) · PNG 이미지 (.NET `System.Drawing` 없이 바이트 직접 기록)), `column-watch` 중 파일 생성기 (같은 스크립트의 백그라운드 작업), 칼럼뷰 판정 표 추가 | 종료 코드 0 / 1 / 2 |
| 대리 프로세스 메모리 | 미리보기 대리 프로세스 개인 작업 집합 = 측정 중 생긴 대리 프로세스 (시작 시각 비교) 의 `PrivateWorkingSetSize` (U1 방식) | 기록만 |
| 오류 주입 | debug `PreviewFault` (`Panic` · `ComError` · `Hang`), 검증 메뉴에서 켬 (U3 `OpsFault` 와 같은 방식, release 에 없음) | NFR-08 |
| UI 감시 · 응답 확인 | U1 LC-06 · `ResponsivenessProbe` 그대로 | NFR-03 |

## 4. 검사 도구 변경

| 위치 | 추가 검사 | 근거 |
| --- | --- | --- |
| `tools/check.ps1` 소스 검사 | 미리보기 처리기 생성 = `CLSCTX_LOCAL_SERVER` 만: 미리보기 모듈의 `CoCreateInstance` 에 `CLSCTX_INPROC_SERVER` · `CLSCTX_ALL` · `CLSCTX_INPROC` 0건 | Q2-A, NFR-08 |
| `tools/check.ps1` 소스 검사 | `IPreviewHandler` 호출 · 처리기 생성은 `winder-shell` 미리보기 모듈에서만 (`winder-ui` UI 스레드 모듈 0건), 장치 생성 (`D3D11CreateDevice`) 은 장치 준비 모듈에서만 | BR-C-36 · 55, NFR-03 |
| `tools/check.ps1` 소스 검사 | U1 ~ U3 규칙 유지 (네트워크 API · HKLM · 키보드 훅 · 레지스트리 쓰기 위치 · 파일 API 금지 · 작업 스레드 모듈) | NFR-11, NFR-13 |
| `cargo test` | 열 상태 불변 조건 · 정렬 · 입력 검색 등 P-01 ~ P-09, 미리보기 시간 상한 상태 기계 예시, 키 표 중복 없음 (U4 추가분), 문자열 표 전수 | BR-C-03 · 21 · 30 · 59, Q3-A |
| CI | 변경 없음 (`check.ps1` 이 위 검사 포함). 성능 측정은 CI 밖 | U2 Q9-A |

## 5. PBT 설정 (PBT-09 준수 확인)

| PBT-09 요구 | 충족 방법 | 판정 |
| --- | --- | --- |
| 주 언어에 맞는 프레임워크 선택 · 설정 | `proptest` 1.12 (U1 Q2-A), U4 도 같은 설정 | 준수 |
| 도메인 타입용 사용자 정의 생성기 | `crates/winder-core/tests/common/mod.rs` 에 추가: 폴더 나무 (깊이 · 폭 · zip · 숫자 섞인 한글 · 영문 이름, `ItemId` 구간), 칼럼뷰 명령 순서 (선택 모드 · 이동 키 · 열기 · 입력 검색 · 열거 결과 (늦은 세대 포함) · 바깥 이동 · 위로 · 감시 변경 · 이름 변경), 정렬 기준 · 방향 × 항목 목록, 너비 조절 순서 · 보이는 폭. `BoxedStrategy` (debug 스택 한도) | 준수 |
| 실패 사례 자동 축소 | 축소 기본값 유지 | 준수 |
| seed 기반 재현 | 실패 seed = `proptest-regressions/<파일>.txt` (U1 설정), 저장소 커밋, CI 로그에 축소 입력 · seed 출력 | 준수 |
| 기존 시험 실행기와 통합 | `cargo test --workspace` (CI · `check.ps1` 포함). 속성 시험 파일 = `tests/<주제>_prop.rs` (PBT-10) | 준수 |

- 속성 위치: P-01 ~ P-08 = `winder-core` 시험 (순수 함수 · `reduce` 수준), P-09 (`ColumnLayout`) = `winder-ui` 시험 (U2 에서 `winder-ui` dev-dependency `proptest` 승인됨, 새 위치 확대 없음)
- 사례 수: 기본 256 (`PROPTEST_CASES` 로 변경 가능)
- PBT-09 판정: 준수 (차단 사항 없음)

## 6. 쓰지 않기로 한 선택지

| 선택지 | 제외 사유 |
| --- | --- |
| 미리보기 처리기 프로세스 안 생성 (대체 포함) | 타사 코드의 네이티브 비정상 종료 · 누수가 창을 죽임 (Q2-B · C) |
| 미리보기 시간 상한 없음 · 2초 | 막힌 처리기가 미리보기를 계속 막음 / 큰 파일 정상 로딩을 끊음 (Q3-B · C) |
| 첫 프레임 뒤 장치 미리 생성 | 칼럼뷰를 안 쓰는 창에 비용 (FD Q8-A) |
| 새 측정 도구 (`--measure-column`) · 수동 측정 | U2 구조 중복 / 반복 불가 (Q1-B · C) |
| 다시 열거 고정 간격 | 큰 · 느린 폴더에서 작업 스레드 점유 (Q6-B · C) |
| `StrCmpLogicalW` | core 순수성 (Windows 의존 없음) 과 PBT 오라클 불가 |
| 새 crate (이미지 · PDF 생성, 그래픽 래퍼, 자연 정렬) | `windows` · 표준 라이브러리 · PowerShell 로 같은 일 가능, 의존성 최소 원칙 |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-08T15:36:55Z | 작성 | column-view-nfr-requirements-plan.md Q1 ~ Q6 (위임 승인 2026-12-08T15:17:44Z, 추천값) · AI 판단 항목 |
