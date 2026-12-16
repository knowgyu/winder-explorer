# U20 설치 파일 · 자동 업데이트 - 코드 요약 (5 사이클)

| 파일 | 내용 |
| --- | --- |
| `crates/winder-core/src/update.rs` | 버전 해석 · 비교, `winder-update.txt` 해석 (파일 이름 · SHA-256 형식 검사), `pending.txt`, 확인 주기 판정 (v0.4.3 부터 08 ~ 18시 · 2시간), 리디렉션 주소의 태그 해석 (순수) |
| `crates/winder-core/tests/update.rs` | 5개 시험 (버전 순서, 잘못된 정보 거부, 경로 문자 거부, 주기) |
| `crates/winder-shell/src/updater.rs` | WinHTTP GET (상태 200, 크기 상한), BCrypt SHA-256, 받기 · 보관 (`check_and_stage`), 시작 때 교체 (`apply_pending`), `.old-*` 정리. debug 빌드만 `WINDER_UPDATE_BASE` 로 시험 서버 지정 |
| `crates/winder-app/src/main.rs` | OS 확인 뒤 (`--hotkey-off` 제외) 교체 → 같은 인수로 다시 실행 |
| `crates/winder-ui/src/win/app.rs` | 첫 프레임 뒤 확인 시작, `Effect::RestartForUpdate` (새 창 + 이 창 닫기) |
| `crates/winder-core/src/state.rs` | `NoticeKind::UpdateReady`, `Command::UpdateReady`, 배너 동작 = 다시 시작 |
| `crates/winder-core/src/settings.rs` · `settings_dialog.rs` | `[general] auto_update` (기본 true), 설정 [일반] 확인란 |
| `installer/winder.iss` | Inno Setup 스크립트 (FR-67 ~ 69) |
| `.github/workflows/release.yml` | 설치 파일 빌드 · `winder-update.txt` 작성 · 첨부 (FR-70) |
| `tools/check.ps1` | 네트워크 API 는 updater.rs 에만 허용 (NFR-13 변경 반영) |

## 시험 (로컬)
- 시험 서버 (python http.server) + debug 복사본: 받기 · 해시 확인 · `pending.txt` ✅, 배너 표시 ✅, 다시 실행 때 exe 교체 (해시 일치) · `.old-*` 다음 시작에 정리 ✅, [다시 시작] 단추 → 이전 창 닫힘 · 새 버전 실행 ✅
- 설치 파일: 조용한 설치 (파일 · 시작 메뉴 · 제거 항목) ✅, 실행 중 덮어쓰기 설치 (설치 폴더 프로세스만 종료) ✅, 조용한 제거 (파일 · 바로 가기 · 제거 항목 정리) ✅
- 결함 수정: 첫 제거 시험에서 조용한 제거가 설정 · 세션 폴더를 지움 (MsgBox 가 억제되며 [예] 로 처리) → `UninstallSilent()` 면 지우지 않고 `SuppressibleMsgBox` 기본값 [아니요] 로 수정, 다시 시험해 보존 확인 ✅
- `tools/check.ps1` 통과

## v0.4.1 수정
- v0.4.0 게시 뒤 확인: `releases/latest/download/winder-update.txt` 가 GitHub 캐시 때문에 Accept 헤더 없는 요청 (WinHTTP) 에 이전 Release (v0.3.6) 로 리디렉션되어 404
- 수정: GitHub API (`/repos/.../releases/latest`) 로 최신 태그를 먼저 읽고 `releases/download/v<버전>/winder-update.txt` 를 직접 받음 (`tag_from_release_json`, 시험 추가)
- 실제 통신 시험 `crates/winder-shell/tests/updater_net.rs` (기본 건너뜀, `--ignored` 로 실행): API → 정보 파일 → 실행 파일 받기 · 해시 확인 통과

## v0.4.2 - 배너 닫은 뒤 화면 깨짐 수정

- 증상 (사용자 보고): 위쪽 배너를 닫으면 화면 일부가 깨져 보이고, 새로 고침으로는 안 고쳐지며 새 탭에서만 정상
- 원인: 배너 줄 수가 바뀌면 그 아래 자식 창 (명령 모음 · 셸 보기 · 트리) 이 위로 옮겨지는데, 주 창만 다시 그려 이전 위치의 그림 (예: 명령 모음 "보기" 조각) 이 이동 단추 위에 남음
- 수정: 배너 줄 수가 바뀌어 다시 배치할 때 자식 창까지 다시 그림 (`render` → `redraw_all`)
- 확인: v0.4.1 은 배너를 닫은 뒤 실제 화면 캡처에서 잔상 재현, 수정 빌드는 같은 조작에서 잔상 없음. check.ps1 통과

## v0.4.3 - 확인 주기 · 최신 태그 확인 방식

- 주기: 창이 열려 있는 동안 10분 타이머 (`TIMER_UPDATE_CHECK`) 로 `updater::due` 를 다시 보고, 현지 08 ~ 18시 (`CHECK_HOURS`) 사이에 마지막 확인에서 2시간 (`CHECK_INTERVAL_SECS`) 지났으면 확인. 이전 = 창을 열 때 하루 1회라 창을 오래 열어 두면 다시 확인하지 않음
- 최신 태그: `github.com/<repo>/releases/latest` 를 리디렉션 없이 요청해 `Location` (`.../releases/tag/v<버전>`) 에서 읽음 (`tag_from_location`, `latest_version_by_redirect`). GitHub API 는 IP 당 시간 60회 한도가 있어 같은 IP 를 여럿이 쓰면 403 이 날 수 있음 → 리디렉션을 읽지 못할 때만 API
- 확인 실패 로그를 DEBUG → WARN 으로 올림
- 시험: 주기 · 시간대 (`check_is_due_every_two_hours_in_working_hours`, `check_waits_outside_8_to_18`), 리디렉션 주소 해석 (`tag_is_read_from_the_latest_redirect`), 실제 통신 (`reads_the_latest_tag_from_the_release_redirect`, `--ignored`) 통과. check.ps1 통과

## v0.4.4 - 칼럼뷰 자동 갱신 수정 · Win+E 로 Winder 열기

- 칼럼뷰 자동 갱신 (FR-74): 열 폴더 변경 알림은 오지만 알림의 폴더 PIDL (예 758 바이트) 과 감시 등록 때의 PIDL (790 바이트) 이 바이트 단위로 달라 "등록한 폴더 아님" 으로 버려짐. 시작 위치로 연 첫 열에서 재현 (파일 생성 · 삭제 3초 뒤에도 그대로). `column_ui.rs` 의 감시 항목에 파싱 이름 키 (`watch_key`, 소문자) 를 두고, 바이트가 같거나 파싱 이름이 같으면 같은 폴더로 봄. 같은 조건에서 3초 안에 반영 확인 (창 캡처)
- Win+E (FR-71 ~ 73): `winder-shell/src/win_e.rs` (상태 · 켜기 · 끄기, 다른 앱 값 백업 · 복원), 레지스트리 쓰기는 `registry.rs` 의 Win+E 전용 함수 (허용 대상 = 클래스 키 · 백업 키, NFR-13 검사 유지). 설정 `[general] win_e` (기본 false), 설정 [일반] 확인란, 저장 때 값이 바뀌면 `Effect::ApplyWinE` → 작업 스레드에서 적용 → 배너 안내. 설치 파일 제거 단계 `RestoreWinE`
- 자동 업데이트 설정 문구를 v0.4.3 동작 (08 ~ 18시 2시간마다) 에 맞춤
- 시험: `win_e` 단위 4개 (시험 키 아래 켜기 · 끄기 뒤 남는 것 없음, 다른 앱 명령 백업 · 복원, 명령 비교, 시험 키 제한), 설정 저장 효과 1개. check.ps1 통과, 설치 파일 스크립트 컴파일 (ISCC) 통과
- 확인 못 함: 실제 Win+E 키 입력으로 Winder 가 열리는지 (사용자 PC 의 Win+E 설정을 바꾸는 일이라 사용자가 켜서 확인)
- 릴리스: 2026-12-16 개발 · 공개 저장소 v0.4.4 Latest. 공개 exe SHA-256 `bab102a6...2a902a`, 파일 버전 0.4.4, `releases/latest` 리디렉션 = v0.4.4 확인

## v0.4.5 - 문서 정리

- 코드 변경 없음 (버전 번호만). README 를 v0.4.x 동작에 맞춤: 현재 상태 표 (v0.4.0 ~ v0.4.4), 설정 표 (자동 업데이트 · Win+E), 데이터 위치 (`update\` 폴더, Win+E 키), 소스 검사 표 (네트워크 API = `updater.rs` 에만, Win+E 레지스트리 쓰기), 실행 단축키 켜는 방법 (설정 창), 저장소 구조 (`updater.rs` · `win_e.rs` · `installer/` · 게시 스크립트), 중복된 SmartScreen 안내 1줄 삭제
