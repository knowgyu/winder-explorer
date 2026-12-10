# 기술 스택 결정 - U6 settings-session

## 1. 새 의존성

- 없음. `Cargo.toml` · `Cargo.lock` 변경 없음 (Q1-A)

## 2. TOML 부분 집합 (core `toml_lite`)

| 지원 | 내용 |
| --- | --- |
| 표 | `[start]`, `[launch_hotkey]`, `[last]` |
| 표 배열 | `[[keys]]` |
| 값 | 기본 문자열 `"..."` (escape `\\ \" \n \t \uXXXX`), 정수, 실수, `true` · `false`, 한 줄 배열 (`[ ... ]`, 문자열 · 실수) |
| 주석 | `#` 부터 줄 끝 (문자열 밖) |
| 지원 안 함 | 여러 줄 문자열, 리터럴 문자열 `'...'`, 인라인 표, 점 키, 날짜 → 그 줄 = 읽지 못한 항목 (BR-G-03) |

- 쓰기 = 같은 부분 집합만 사용, 키 순서 고정, 첫 줄 안내 주석
- 읽기 결과 = 표 → 키 → 값 (오류 줄 목록 포함), 항목 단위 해석은 `Settings::from_toml` 이 맡음

## 3. Windows API (winder-shell · ui, 기존 `windows` feature 안)

| 용도 | API | feature |
| --- | --- | --- |
| 원자 교체 | `MoveFileExW(MOVEFILE_REPLACE_EXISTING \| MOVEFILE_WRITE_THROUGH)` | `Win32_Storage_FileSystem` (기존) |
| 폴더 경로 | `SHGetKnownFolderPath` (`FOLDERID_RoamingAppData` · `LocalAppData` · `Profile` · `Desktop`) | `Win32_UI_Shell` (기존) |
| 폴더 선택 | `IFileOpenDialog` + `FOS_PICKFOLDERS` | `Win32_UI_Shell` (기존) |
| 확인 대화 | `TaskDialogIndirect` | `Win32_UI_Controls` (기존, 없으면 추가 = feature 만) |
| 전파 | `RegisterWindowMessageW`, `PostMessageW(HWND_BROADCAST)` | `Win32_UI_WindowsAndMessaging` (기존) |
| 주인 프로세스 판정 | `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `GetProcessTimes` | `Win32_System_Threading` (기존) |

## 4. 시험 · 측정

- `proptest` (U1 dev-dependency 그대로), 속성 시험 파일 `crates/winder-core/tests/settings_prop.rs`
- 측정 시나리오 `session` (U2 폴더 측정 관찰자), 검증 TV-09 (설정 · 세션)
