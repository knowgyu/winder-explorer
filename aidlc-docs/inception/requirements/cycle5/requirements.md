# 5 사이클 요구사항 (Light) - 설치 파일 · 자동 업데이트

## 1. 의도
- 사용자 결정 (2026-12-12): GitHub 설치 파일 + portable exe 로 배포, 둘 다 자동 업데이트. Microsoft Store 는 나중
- 업데이트 동작: 새 버전이 있으면 알림, 자동으로 받아 두고, 다음 시작 (PC 재시작 · 창을 닫고 다시 실행) 때 새 버전으로 실행

## 2. 기능 요구사항

| ID | 요구 | 우선순위 |
| --- | --- | --- |
| FR-63 | 자동 업데이트 확인: 첫 프레임 뒤 작업 스레드에서 하루 1회, 공개 저장소 최신 Release 의 `winder-update.txt` 를 읽어 새 버전인지 판단. 설정 [일반] 의 확인란으로 끌 수 있음 (기본 켜짐). v0.4.3 변경: 첫 프레임 뒤 + 창이 열려 있는 동안 다시, 현지 08 ~ 18시 사이에만 2시간마다. 최신 태그는 `releases/latest` 리디렉션으로 읽고 (API 호출 한도 없음) 실패하면 GitHub API | 높음 |
| FR-64 | 받기: 새 버전 실행 파일을 `%LOCALAPPDATA%\Winder\update` 에 받고 SHA-256 이 정보 파일과 같을 때만 보관 (`pending.txt` 에 받은 exe 경로 기록) | 높음 |
| FR-65 | 알림: 받으면 배너 "Winder <버전> 을 받았습니다. 다음에 시작할 때 새 버전으로 바뀝니다." + [다시 시작] (지금 위치 · 레이아웃으로 새 창을 띄우고 이 창을 닫음) | 높음 |
| FR-66 | 적용: 시작 직후 (주 창 · 실행 단축키 상주 모드) 받아 둔 새 버전이 있고 같은 exe 경로면 지금 exe 를 `.old-<pid>` 로 이름을 바꾸고 새 파일을 그 자리에 쓴 뒤 같은 인수로 다시 실행. 실패하면 원래대로. 다음 시작에서 `.old-*` 정리 | 높음 |
| FR-67 | 설치 파일 (Inno Setup): 내 계정에만 설치 (`%LOCALAPPDATA%\Programs\Winder`, 관리자 권한 없음), 시작 메뉴 바로 가기, 바탕 화면 아이콘 (선택), "설치된 앱" 제거 항목 | 높음 |
| FR-68 | 설치 · 덮어쓰기 설치 때 설치 폴더의 실행 중인 Winder (창 · 상주 프로세스) 만 닫음 (다른 위치의 portable 은 그대로) | 중간 |
| FR-69 | 제거: 실행 단축키 끄기 (`--hotkey-off`, Run 값 정리), 프로그램 파일 삭제. 설정 · 세션 삭제는 대화형 제거에서 [예] 를 고른 때만 (조용한 제거는 지우지 않음) | 높음 |
| FR-70 | Release 작업: 설치 파일 · portable exe · 각 `.sha256` · `winder-update.txt` 를 첨부 | 높음 |

## 3. 비기능 요구사항 변경
- NFR-13 (외부 통신 없음) → "자동 업데이트의 버전 확인 · 내려받기 (HTTPS, github.com) 만 허용, 설정에서 끌 수 있음". 네트워크 API 는 `winder-shell/src/updater.rs` 한 곳에만 (tools/check.ps1 가 강제)
- 새 crate 없음 (windows 기능 `Win32_Networking_WinHttp` · `Win32_Security_Cryptography` 추가), 빌드 도구 Inno Setup 6 (CI 는 choco 로 설치)

## 4. 제외 · 한계
- 서명 없음: 설치 파일 · 새 exe 첫 실행 때 SmartScreen · Defender 검사는 그대로 (K-C3-06)
- 실행 단축키 상주 프로세스는 다음 로그인 (또는 다시 켤 때) 새 버전으로 바뀜
- "설치된 앱" 의 표시 버전은 설치 파일 버전 (자동 업데이트 뒤에는 갱신되지 않음, 다음 설치 파일 실행 때 맞춰짐)
- Microsoft Store (MSIX) 는 나중 사이클

## v0.4.4 추가 (사용 피드백)

| ID | 요구 | 우선순위 |
| --- | --- | --- |
| FR-71 | Win+E 로 Winder 열기: 설정 [일반] 확인란 (기본 꺼짐). 켜면 HKCU `Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command` = `"<winder.exe>"` + `DelegateExecute` (빈 값) | 중간 |
| FR-72 | 켜기 전 값이 있으면 `HKCU\Software\Winder\WinE` 에 백업, 끄면 명령이 이 exe 를 가리킬 때만 백업으로 되돌리거나 만든 키를 지움. 결과는 배너 안내 | 중간 |
| FR-73 | 제거: 명령이 설치 폴더의 winder.exe 를 가리키면 같은 규칙으로 되돌림 (설치 파일 [Code]) | 중간 |
| FR-74 | 칼럼뷰 열 폴더 자동 갱신: 셸 변경 알림의 폴더 PIDL 과 감시 등록 PIDL 의 바이트가 달라도 파싱 이름이 같으면 같은 폴더로 보고 다시 열거 | 높음 |
