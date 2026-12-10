# 기술 스택 결정 - U1 foundation

- 출처: 계획 `aidlc-docs/construction/plans/foundation-nfr-requirements-plan.md` Q1 ~ Q10 (모두 A, 2026-12-07T10:32:18Z)
- crate 버전은 Code Generation 시점에 `cargo add` 로 최신 호환 버전을 받고 `Cargo.lock` 으로 고정 (아래 버전은 기준 하한)

## 1. 언어 · 툴체인

| 항목 | 결정 | 근거 |
| --- | --- | --- |
| 언어 | Rust (edition 2024) | 요구사항 확정 언어. 메모리 안전 + 네이티브 성능 (NFR-01 ~ 04) |
| 툴체인 | 1.95.0 stable 고정 (`rust-toolchain.toml`, components = rustfmt, clippy) | Q4-A. 빌드 재현성 |
| 대상 | `x86_64-pc-windows-msvc` | NFR-12 (x64), MSVC 링커 = Windows SDK 연동 |

## 2. 의존성 (사용자 사전 승인 범위)

| crate | 종류 | 사용 위치 | 기준 버전 | 근거 |
| --- | --- | --- | --- | --- |
| `windows` | dependencies | `winder-shell`, `winder-ui`, `winder-app` (진입점의 최소 호출만) | 0.61 이상 | Q1-A. Microsoft 공식. COM 인터페이스 (`IExplorerBrowser`, `INameSpaceTreeControl`, `IFileOperation`, `IContextMenu`) · Direct2D · DirectWrite 를 타입 안전 래퍼로 제공, feature 단위로 필요한 API 만 빌드 |
| `windows-core` | dependencies | COM 인터페이스를 직접 구현하는 crate 만 (`winder-shell`, 필요 시 `winder-ui`), 스파이크 | `windows` 와 같은 버전 (현재 `=0.101.0`) | 2026-12-07T12:27:19Z 사용자 승인. `windows` 의 핵심 crate (이미 간접 의존, 새 다운로드 없음). `#[implement]` 로 COM 콜백 구현 (`IExplorerBrowserEvents`, `INameSpaceTreeControlEvents`, `IFileOperationProgressSink` 등). 생성 코드가 `windows_core` 를 직접 참조해 직접 의존성 필요 |
| `proptest` | dev-dependencies | `winder-core` (필요 시 `winder-shell` 테스트) | 1.x | Q2-A, PBT-09. 사용자 정의 strategy, 자동 축소, seed 재현 (`proptest-regressions/`), `cargo test` 통합 |

- `winder-core` = 외부 runtime 의존성 0 (순수 로직, Windows 의존 없음 유지)
- 직접 구현 (Q3-A): 로그 (`Logger`, 순환 · 전역 잠금), 오류 타입 (`AppError`), 작업 스레드 풀 (`std::thread` + `std::sync::mpsc` + `Mutex`/`Condvar` 우선순위 큐), UTC 시각 형식 (`SystemTime` → `YYYY-MM-DDTHH:MM:SS.mmmZ` 직접 계산)
- U6 에서 질문할 crate: TOML 처리 (예: `toml` + `serde`)

### `windows` feature 초안 (Code Generation 에서 확정)

| 영역 | feature |
| --- | --- |
| 기본 · COM | `Win32_Foundation`, `Win32_System_Com`, `Win32_System_Ole`, `Win32_System_Threading`, `Win32_System_SystemInformation`, `Win32_System_LibraryLoader` |
| 창 · 입력 · DPI | `Win32_UI_WindowsAndMessaging`, `Win32_UI_HiDpi`, `Win32_UI_Input_KeyboardAndMouse` (`RegisterHotKey`: 실행 단축키), `Win32_UI_Input_Ime`, `Win32_UI_Controls`, `Win32_UI_Accessibility` (고대비 감지) |
| 셸 | `Win32_UI_Shell`, `Win32_UI_Shell_Common`, `Win32_UI_Shell_PropertiesSystem` |
| 그래픽 | `Win32_Graphics_Gdi`, `Win32_Graphics_Dwm`, `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Dxgi_Common`, `Win32_Graphics_Imaging` (아이콘 비트맵) |
| 시스템 | `Win32_System_Registry`, `Win32_System_ProcessStatus` (메모리 측정), `Win32_Storage_FileSystem`, `Win32_System_Diagnostics_Debug` |

## 3. 빌드 설정 (Q5-A)

| 항목 | 값 | 근거 |
| --- | --- | --- |
| `[profile.release]` | `opt-level=3`, `lto="thin"`, `codegen-units=1`, `panic="unwind"`, `debug="line-tables-only"` (pdb 별도), `strip="none"` | NFR-01 · 04 성능, 오류 경계는 unwind 필요 (NFR-08), 패닉 위치 로그용 줄 정보 |
| `[profile.dev]` | 기본값 + `panic="unwind"` | 오류 경계 동작을 debug 에서도 동일하게 시험 |
| CRT | `.cargo/config.toml` 의 `x86_64-pc-windows-msvc` 대상 `rustflags = ["-C", "target-feature=+crt-static"]` | NFR-16 portable 단일 exe (VC++ 재배포 패키지 불필요) |
| 서브시스템 | `winder-app` 에 `#![windows_subsystem = "windows"]` (release), debug 는 콘솔 유지. 실행 단축키 상주 실행 모드 (BR-F-48) 도 같은 exe 를 실행 인자로 구분 (별도 exe 없음) | 콘솔 창 없음. 상주 프로세스도 release 에서 보이는 창 · 콘솔 없음 (NFR-18), portable 단일 exe 유지 (NFR-16) |
| 앱 매니페스트 | `winder-app/build.rs` 에서 링커 인자 `/MANIFEST:EMBED` + `/MANIFESTINPUT:<winder.manifest>` (`cargo:rustc-link-arg-bins`) | 추가 crate 없이 매니페스트 포함. 내용: asInvoker (NFR-13), PerMonitorV2 (NFR-15), Common Controls v6, `supportedOS` Windows 10/11. `activeCodePage` UTF-8 는 넣지 않음 (같은 프로세스에 올라오는 타사 셸 확장의 ANSI 코드 페이지 가정을 깨뜨릴 수 있음, 리뷰 M3) |
| DLL 로딩 | `build.rs` 링커 인자 `/DEPENDENTLOADFLAG:0x800` (정적 import DLL 도 System32 에서만 로드) . 런타임 `SetDefaultDllDirectories` 는 호출하지 않음, 앱이 직접 여는 DLL 은 System32 전체 경로로만 로드 | exe 폴더 (다운로드 폴더 등) 의 가짜 DLL 차단. 런타임 호출은 main 이전 로딩을 못 막고, 프로세스 전체 검색 경로를 바꿔 타사 셸 확장의 동반 DLL 로딩을 깨뜨릴 수 있음 (리뷰 M3). 효과는 TV-03 에서 확인 |

## 4. 품질 도구 (Q6-A · Q9-A)

| 도구 | 설정 |
| --- | --- |
| rustfmt | 기본 설정 (`rustfmt.toml` 없음), `cargo fmt --check` |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings`. workspace `[workspace.lints]` 에 `unsafe_op_in_unsafe_fn = "deny"`, `clippy::undocumented_unsafe_blocks = "deny"` |
| unsafe 제한 | `winder-core` · `winder-app` = `#![forbid(unsafe_code)]` |
| PBT | `proptest` 기본 256 사례, `ProptestConfig` 의 축소 기능 기본값 유지 (끄지 않음), 실패 seed 는 `proptest-regressions/*.txt` 에 자동 기록 · 저장소 보관 (PBT-08) |
| CI | `.github/workflows/ci.yml` (GitHub Actions, `windows-latest`, Rust 1.95.0): fmt → clippy → test → 소스 검사. 로컬 = 같은 순서의 `tools/check.ps1` |
| Release | `.github/workflows/release.yml`: `v*` 태그 push → release 빌드 → 테스트 → `winder.exe` + pdb + SHA256 을 GitHub Release 에 업로드 (Deployment Pipeline stage 에서 상세화) |
| 버전 관리 | Git, GitHub private 저장소 `knowgyu/winder` |

## 5. 쓰지 않기로 한 선택지

| 선택지 | 제외 사유 |
| --- | --- |
| `windows-sys` 단독 · `winapi` | COM 직접 vtable 호출로 unsafe 증가 · 유지보수 중단 (Q1) |
| `quickcheck` | 축소 · seed 재현 기능 약함 (Q2, PBT-08 · 09) |
| `log` · `tracing` · `thiserror` · `crossbeam-channel` · `chrono` | U1 필요 기능이 표준 라이브러리로 충분, 의존성 최소화 (Q3) |
| 비동기 runtime (`tokio` 등) | Application Design 결정: STA 스레드 + 작업 스레드 풀, 비동기 runtime 없음 |
| UI 프레임워크 (`winit`, `egui` 등) | Windows 기본 컨트롤 (`IExplorerBrowser` 등) 직접 호스팅 + 칼럼뷰 Direct2D 직접 구현 결정 |
| `embed-resource` · `winres` | 링커 인자로 매니페스트 포함 가능, 의존성 불필요 |
| 저수준 키보드 훅 (`SetWindowsHookEx` + `WH_KEYBOARD_LL`) 상주로 Win+E 가로채기 | 모든 키 입력 감시 (백신 오탐 우려) · 훅 시간 제한 · 알림 없는 훅 제거 위험. Win+E 는 Windows 11 build 26100.9278 이후 탐색기 내부 직접 실행 경로 (DirectLaunch) 가 먼저 처리해 HKCU 연결로 넘겨받을 수 없음 → 사용자 결정 (2026-12-07T15:37:05Z) 으로 Win+E 제외. 실행 단축키 = 상주 프로세스 + `RegisterHotKey` (BR-F-48, NFR-18) |
| 시작 메뉴 바로 가기의 "바로 가기 키" (실행 단축키 대안) | 입력 → 첫 프레임 약 3.1 s (탐색기 안 3.0 s 고정 대기, NFR-01 의 10배), 전체 화면 앱이 앞일 때 동작 안 함 (S2b 실측) |

## 변경 이력

| 시각 | 변경 | 근거 |
| --- | --- | --- |
| 2026-12-07T11:03:47Z | 매니페스트 UTF-8 코드 페이지 제거, DLL 로딩 링커 옵션 추가, CI · Release (GitHub Actions) · 저장소 추가 | 외부 리뷰 M3, 사용자 결정 (CI · release 위임) |
| 2026-12-07T12:27:19Z | 의존성에 `windows-core` 추가 | Code Generation Phase S 중 사용자 승인 (COM 콜백 구현) |
| 2026-12-07T16:03:26Z | 실행 단축키 반영 (Win+E 대체): `Win32_UI_Input_KeyboardAndMouse` 용도 (`RegisterHotKey`), 상주 실행 모드 = 같은 exe (서브시스템), 쓰지 않기로 한 선택지에 키보드 훅 · 바로 가기 키 추가. 의존성 변경 없음 | S7 재합의 (spike-report.md 3절, 사용자 승인 2026-12-07T16:03:26Z) |
