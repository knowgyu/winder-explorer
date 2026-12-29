# Winder

Windows 11 용 파일 탐색기 (Rust, Win32 · COM 공개 API 만 사용). 설치 파일 또는 exe 1개 (portable) 로 실행하며, 실행할 때마다 새 프로세스 · 새 창으로 열립니다.

<p align="center">
<a href="docs/assets/Winder-intro.mp4?raw=true"><img src="docs/assets/winder-intro.webp" alt="Winder 소개 영상: 초성으로 폴더를 열고, 칼럼 보기와 네 칸 분할을 거쳐 고른 파일을 옆 칸으로 복사하는 모습"></a><br>
<sub>예시 폴더로 다시 그린 소개 영상입니다. 누르면 고화질 영상 (mp4, 22초, 소리 없음) 을 내려받습니다.</sub>
</p>

## 내려받기

[Releases](https://github.com/knowgyu/winder-explorer/releases/latest) (Windows 11 22H2 이상, x64)

| 파일 | 내용 |
| --- | --- |
| `winder-setup-<버전>-x64.exe` | 설치 파일 (추천). 내 계정에만 설치 (`%LOCALAPPDATA%\Programs\Winder`, 관리자 권한 없음), 시작 메뉴 등록, "설치된 앱" 에서 제거 |
| `winder-<버전>-x64.exe` | portable. 설치 없이 아무 폴더에서 실행 |

- 자동 업데이트 (v0.4.0 부터, 둘 다): 08 ~ 18시 사이에 창이 열려 있으면 2시간마다 (v0.4.3 부터, 이전은 하루 1회) 새 버전을 확인해 받아 두고 배너로 알림. 다음에 시작할 때 (또는 배너의 [다시 시작]) 새 버전으로 바뀜. 설정 [일반] 에서 끌 수 있음
- Win+E 로 Winder 열기 (v0.4.4 부터, 기본 꺼짐): 설정 [일반] 에서 켜면 내 계정의 Win+E 가 Winder 를 엽니다 (관리자 권한 없음). 최근 Windows 11 은 이 설정을 건너뛰고 탐색기를 열 수 있음 (그때는 실행 단축키 사용). 끄거나 제거하면 Windows 탐색기 (또는 켜기 전 값) 로 되돌립니다
- 서명하지 않은 파일이라 처음 실행할 때 "Windows의 PC 보호" 창이 뜰 수 있음: [추가 정보] → [실행]
- 함께 올린 `.sha256` 파일로 내려받은 파일의 SHA-256 을 확인할 수 있습니다

## 개발 기록

- 이 프로젝트는 AI-DLC (AI-Driven Development Life Cycle) 흐름으로 만들었고, 요구사항 · 설계 · 계획 · 검증 기록과 작업 기록 (`aidlc-docs/audit.md`) 을 `aidlc-docs/` 에 그대로 두었습니다
- AI-DLC 규칙 파일 · 도구 설정 (과정 자료) 은 이 저장소에 포함하지 않았습니다

## 라이선스

MIT (`LICENSE`)

## v1.0.6 · 방문 기록과 검색 결과 고침

- 숨긴 항목이나 파일 확장명 표시를 바꿔도 보던 폴더에 그대로 있습니다. 전에는 내 PC로 넘어갔습니다.
- 이름 검색 결과를 보는 동안 숨긴 항목 표시를 바꾸면 F5 없이 다시 찾습니다.
- 이름 검색 결과를 보는 동안 상위 폴더 이름을 바꿔도 안의 파일이 목록에 남습니다. 검색어에 맞지 않게 된 파일은 빠집니다.
- 빠른 이동 (Ctrl+P) 의 방문 기록이 사라지지 않습니다. 기록 파일을 잠시 읽지 못해도 덮어쓰지 않고, 저장하는 중에 창을 닫아도 마지막 방문까지 남깁니다. 이때 창이 닫히는 데 최대 3초 걸릴 수 있습니다.
- 아이콘 크기나 그룹만 바꿨을 때 다른 탭이나 검색 결과의 정렬이 저장되지 않습니다.

## v1.0.5 · 정렬 유지와 화면 정리

- 마지막에 고른 정렬이 새 탭 · 새 창 · 재시작 뒤에도 유지됩니다. 전에는 이름순으로 돌아갔습니다. 정렬은 모든 폴더에 같이 적용됩니다.
- 수정한 날짜나 크기를 고르면 최근 · 큰 항목이 먼저 나옵니다. 내림차순에서도 폴더가 맨 위에 옵니다 (휴지통 제외).
- 보기 메뉴에서 칼럼이 맨 위에 있고, 아이콘 크기는 한 줄로 묶었습니다 (크기는 Ctrl+휠). 메뉴에는 설정에서 바꾼 단축키가 표시됩니다.
- 실행 단축키로 Alt+E처럼 Alt와 문자 · 숫자 조합을 쓸 수 있습니다. 켜 두면 다른 프로그램은 그 조합을 받지 못합니다.
- 도구 모음과 칼럼 보기의 간격을 넓히고, 화면 문구를 쉬운 말로 다듬었습니다.
- 최근 Windows 11에서는 Win+E 설정을 켜도 탐색기가 열릴 수 있습니다. 그때는 실행 단축키를 쓰세요.
- 1.0.4 이하의 창을 함께 켜 두면 이전 버전이 설정을 저장하면서 정렬이 이름순으로 돌아갈 수 있습니다.

## v1.0.4 · 하위 폴더 검색과 안정성

- Windows 색인에 없는 폴더에서도 검색창에서 Enter를 누르면 하위 폴더까지 이름으로 바로 찾습니다. 파일을 열지 않고 폴더 목록만 읽으며, 찾는 대로 표시합니다. Esc로 멈출 수 있고 결과는 최대 10,000개입니다.
- 검색 결과에서 항목을 지우거나 이름을 바꾸면 목록에도 반영됩니다.
- 붙여넣기는 누른 순간의 클립보드 내용만 사용합니다. 준비하는 동안 클립보드가 바뀌면 멈추고 알립니다.
- 새 폴더 만들기나 빠른 이동 (Ctrl+P) 이 늦게 끝나도 다른 탭의 화면을 바꾸지 않습니다.
- 창을 바로 닫아도 마지막 방문 기록이 저장되고, 목록에서 뺀 사라진 폴더가 되살아나지 않습니다.
- 분할 화면마다 선택 정보를 따로 읽고, 파일이 바뀌면 미리보기 그림도 바뀝니다.
- 방문 기록이 많을 때 빠른 이동이 빨리 열리고, 칼럼 보기에서 많은 파일을 끌 때 덜 버벅입니다.
- 1.0.3 이하를 함께 켜 두면 이전 버전이 기록을 저장하면서 사라진 폴더가 다시 나타날 수 있습니다.

| 항목 (release, 중앙값) | 1.0.3 | 1.0.4 |
| --- | ---: | ---: |
| 1만 항목 필터 중 UI 단일 작업 최대 | 54.1 ms | 27.3 ms |
| 마지막 입력 → 필터 결과 표시 | 256.7 ms | 284.2 ms |

## v1.0.3 · 창 위치 기억

- 새 창이 마지막에 닫은 창의 모니터 · 위치 · 크기 · 최대화 상태로 열립니다. 전에는 늘 주 모니터 왼쪽 위에 기본 크기로 열렸습니다.
- 그 모니터가 없으면 기본 자리에서 열리고, 같은 자리에 Winder 창이 이미 있으면 조금 비켜서 열립니다.
- 처음 여는 창이 왼쪽이나 위에 둔 작업 표시줄에 가려지지 않습니다.
- 설정 파일의 `[last]` 에 `window` · `maximized` 가 더해집니다. 이전 설정 파일은 그대로 씁니다.

## v1.0.2 · 탭 전환과 깜빡임

- 다른 탭에 다녀와도 스크롤 위치와 선택이 그대로입니다. 최근 폴더 보기 12개를 살려 두고, 오래된 보기는 스크롤과 선택을 기억했다가 되살립니다.
- 폴더가 열리는 중에 탭을 바꿔도 원래 탭에서 열립니다. 전에는 지금 보는 탭에서 열렸습니다.
- 새 탭을 열거나 Ctrl+Tab을 누르고 있을 때 목록이 비어 보이지 않습니다. 탭 줄과 단추도 깜빡이지 않게 그립니다.
- 탭을 옮기거나 마우스를 올릴 때 짧게 움직입니다. Windows에서 애니메이션 효과를 끄면 바로 표시됩니다.
- 설정 파일 형식은 1.0.1과 같습니다.

| 항목 (release, 중앙값) | 1.0.1 | 1.0.2 |
| --- | ---: | ---: |
| 1만 항목 폴더 탭 전환 → 첫 항목 | 50.0 ms | 18.0 ms |
| 탭 전환 중 UI 단일 작업 최대 | 31.0 ms | 32.5 ms |
| 탭 전환 직후 첫 그리기, 회차 최대 | 1.0 ms | 30.9 ms |
| 시작 → 첫 화면 | 139 ms | 144 ms |
| 메모리 (탭 측정) | 10.8 MB | 12.9 MB |

- 분할 전환 · 경계 끌기 · 폴더 이동 · 칼럼 보기는 이번 버전에서 다시 재지 않았습니다.

## v1.0.1 · 분할 보기 성능

- 분할 경계를 끌거나 레이아웃을 바꿀 때 활성 패널만 즉시 다시 배치하고, 나머지 패널은 잠시 뒤 마지막 크기로 한 번만 맞춥니다.
- 새 패널 머리 줄에만 글꼴을 적용하고, 숨긴 이동 단추·검색창은 다시 보일 때까지 크기를 바꾸지 않습니다.
- 기능과 설정 파일 형식은 1.0.0과 같습니다.

| 항목 (release, 20회 중앙값) | 1.0.0 | 1.0.1 |
| --- | ---: | ---: |
| 경계 끌기 중 UI 단일 작업 최대 | 28.4 ms | 8.8 ms |
| 분할 전환 중 UI 단일 작업 최대 | 33.7 ms | 25.8 ms |

- 부하 측정에서도 50 ms를 넘는 UI 단일 작업이 없었습니다.
- 버전 계획: v0.7 (파일 관리: 폴더 비교 · 동기화 탐색 · 일괄 이름 변경) 과 v0.8 (개발 편의: Space 퀵룩 · 터미널 · VS Code · 경로 복사 · 개발 폴더 필터) 은 건너뛰고 v0.9 (화면 개선) · v1.0 (안정화) 을 먼저 진행했습니다. 두 항목은 다음 버전 후보로 남아 있습니다.

## v1.0.0 · 화면과 호환성

- 탭이 많으면 오른쪽 펼침 단추에서 모든 탭을 선택할 수 있습니다. 창을 좁혀도 활성 탭이 보이고 창 제어 단추와 겹치지 않습니다.
- 탭을 바꾸면 아래 강조선이 짧게 펼쳐집니다. Windows에서 애니메이션 효과를 끄면 바로 표시됩니다.
- 주소창·검색창은 입력 위치를 강조선으로 표시합니다. 사이드바와 칼럼뷰에서도 현재 폴더와 활성 열을 구분합니다.
- 빠른 이동 결과에 종류별 아이콘과 스크롤 위치가 표시됩니다. 고배율 화면에서는 모니터의 작업 영역에 맞춰 표시 줄 수를 줄입니다.
- 설정 파일 형식은 이전 버전과 같습니다. 기존 단축키 설정과 빠른 이동 기록을 계속 사용합니다.

### 빠른 이동

Ctrl+P를 누르고 이름이나 경로를 입력합니다. 입력하지 않으면 기존 최근 폴더와 고정 폴더 목록이 보입니다.

| 입력 예 | 동작 |
|---|---|
| `ㄷㅇㄹㄷ`, `다ㅇ로ㄷ` | 다운로드 폴더 또는 열린 탭 검색 |
| `wspwin` | workspace_window처럼 글자가 순서대로 들어간 이름 검색 |
| `@`, `@문서` | 현재 창의 탭만 표시. 같은 이름은 탭 번호와 경로로 구분 |
| `>`, `>새 탭`, `>ㅁㄹㅂㄱ` | 명령 목록, 새 탭 열기, 미리보기 창 전환. 현재 단축키도 함께 표시 |

↑·↓, Page Up·Down 또는 휠로 탐색하고 Enter로 선택합니다. Ctrl+Enter로 폴더를 새 탭에 열거나 선택한 탭을 복제합니다. Esc로 빠른 이동을 닫습니다.

### 탭과 분할 탐색

| 동작 | 사용법 |
| --- | --- |
| 닫은 탭 다시 열기 | Ctrl+Shift+T. 창이 열려 있는 동안 최근 10개를 역순으로 복구 |
| 탭 복제 | 탭 우클릭 → 탭 복제. 분할 배치와 각 패널의 위치도 복제 |
| 탭 고정 | 탭 우클릭 → 탭 고정. 왼쪽에 모이고 고정을 해제할 때까지 개별 닫기 방지. 창을 닫으면 고정 해제 |
| 탭 순서 변경 | 탭 제목을 다른 탭 위로 끌어 놓기. 고정 탭과 일반 탭은 각각 따로 정렬 |
| 다른 패널로 복사 · 이동 | 파일 선택 후 Ctrl+Alt+F5로 복사, Ctrl+Alt+F6으로 이동. 가능한 목적지가 하나면 즉시 실행하고 여러 개면 메뉴에서 선택. 칼럼뷰는 활성 열 기준 |
| 상위 폴더로 이동 | 기본 보기의 목록 배경 또는 칼럼뷰의 빈 행 더블클릭. Windows가 목록 배경을 식별하지 못하면 Alt+↑ 사용 |

## 이전 버전 - v0.4.5

U1 (기반) 위에 U2 (탐색: 주소창 · 이동 · 보기 · 필터 · 검색 · zip) 와 U3 (파일 조작: 명령 모음 단추 · 클립보드 · 실행 취소 · 드래그 · 드롭) 에 U4 (칼럼뷰 · 미리보기 창 · 세부 정보 창) , U5 (1 ~ 4분할), U6 (설정 화면 · 마지막 레이아웃 · 세션 복원), 탭 · 테마 (v0.3.x), 설치 파일 · 자동 업데이트 · Win+E (v0.4.x) 가 더해진 상태입니다.

| 구분 | 내용 |
| --- | --- |
| 있음 (U1) | 주 창 (라이트 테마, Mica 제목 표시줄), 기본 보기 (`IExplorerBrowser`, 자세히 보기), 클래식 전체 컨텍스트 메뉴, 오류 로그 |
| 있음 (U2) | pane 머리 줄 (이동 버튼 4개 · 주소창 · 검색창), 명령 모음 (보기 · 정렬 · 그룹 · 표시), 상태 표시줄, 폴더 트리 (자주 사용하는 폴더 + 내 PC, 지금 위치 따라가기), 주소창 입력 · 자동 완성, 이름 필터 · 색인 검색, zip 안 보기, 숨긴 항목 · 파일 확장명 토글, 기본 단축키, 새 창 (Ctrl+N), 보던 위치가 사라지거나 이름이 바뀌면 따라가기 |
| 있음 (U3) | 명령 모음 파일 조작 단추 7개, 파일 조작 키, Windows 셸 실행 취소 기록 사용 (Ctrl+Z · Ctrl+Y), 셸 클립보드 (탐색기와 서로 붙여넣기), 창을 닫아도 진행 중 작업은 끝까지, breadcrumb 구간으로 드롭, 상태 표시줄 작업 수. 복사 · 이동 · 삭제는 모두 Windows 셸 (`IFileOperation`) 이 하며 진행률 · 충돌 · 확인 창도 Windows 그대로 |
| 있음 (U4) | 칼럼뷰 (Ctrl+Shift+9, 여러 열 · 가로 스크롤 · 열 너비 · 입력 검색 · 미리보기 열), 오른쪽 미리보기 창 (Alt+P) · 세부 정보 창 (Alt+Shift+P), 칼럼뷰 열 폴더 자동 갱신. 미리보기 처리기는 Windows 미리보기 대리 프로세스에서만 실행 |
| 있음 (U5) | 분할 보기 1 · 2 (좌우 · 상하) · 3 · 4분할 ([레이아웃] 메뉴 · Ctrl+Alt+숫자), pane 마다 위치 · 기록 · 보기 따로, 경계 끌기, 활성 pane 테두리, Alt+숫자 · Ctrl+F6 pane 이동, 숨긴 pane 상태 보존, Ctrl+N 새 창이 같은 레이아웃 |
| 있음 (U6) | 설정 창 ([설정] · Ctrl+,): 시작 위치 · 실행 단축키 켜기 · 단축키 바꾸기, 창을 닫을 때 레이아웃 · 보기 기억, 비정상 종료 뒤 창 복원 제안 |
| 있음 (U1 엔진 + U6 화면) | 실행 단축키 (기본 Ctrl+Alt+E, 상주 프로세스 + HKCU `Run` 값) |
| 있음 (v0.4.4) | 칼럼뷰 열 폴더 자동 갱신 수정 (변경 알림의 폴더 식별자 바이트가 달라도 같은 경로면 다시 읽음), 설정 [일반] "Win+E 로 Winder 열기" (기본 꺼짐) |
| 있음 (v0.4.3) | 자동 업데이트 확인: 창이 열려 있는 동안 08 ~ 18시 2시간마다, 최신 버전은 `releases/latest` 리디렉션으로 읽음 (실패 때 GitHub API), 실패는 Warn 로그 |
| 있음 (v0.4.0 ~ v0.4.2) | 설치 파일 (Inno Setup, 내 계정에만 설치 · 제거), 자동 업데이트 (새 버전을 받아 SHA-256 확인 뒤 배너 알림, 다음 시작 때 교체) |
| 있음 (v0.3.6) | 칼럼뷰에서 빈 곳 · 이름 오른쪽을 끌어 여러 항목 선택 (Ctrl = 더하기), Ctrl+R 새로 고침 |
| 있음 (v0.3.5) | 탐색기처럼 탭이 제목 표시줄 자리에 (최소화 · 최대화 · 닫기 단추 포함, 탭 뒤 빈 곳을 끌어 창 옮기기 · 두 번 클릭 최대화) |
| 있음 (v0.3.4) | 사이드바 고정 영역 = 탐색기 빠른 액세스 고정 목록 (탐색기에서 고정 · 해제하면 바로 반영, 사이드바 줄의 핀을 누르면 바로 해제, Winder 핀 단추 · [고정 해제] 도 빠른 액세스에 반영) |
| 있음 (v0.3.0) | 탭 (Ctrl+T 새 탭 · Ctrl+W 닫기 · Ctrl+Tab · Ctrl+1 ~ 9, 탭마다 레이아웃 · 위치 따로), 빠른 이동 (Ctrl+P, 최근 · 고정 · 알려진 폴더 · 드라이브 검색, Ctrl+Enter = 새 탭), 테마 (시스템 · 라이트 · 다크), 탐색기형 사이드바 (위쪽 고정 영역 + 내 PC · 네트워크, 따라가기 = 펼치지 않음), 칼럼뷰 최대 4 열, 설정 창 테마 따름 |
| 있음 (debug 전용) | 기술 검증 실행기 (`--verify`, 명령 모음 "검증") |

## 요구 사항

| 항목 | 내용 |
| --- | --- |
| 실행 | Windows 11 22H2 (빌드 22621) 이상, x64. 관리자 권한 · 설치 · VC++ 재배포 패키지 불필요 (CRT 정적 링크) |
| 빌드 | Rust 1.95.0 (`rust-toolchain.toml` 고정: rustfmt · clippy · `x86_64-pc-windows-msvc`, 저장소 루트에서 `rustup toolchain install` 로 설치), MSVC 빌드 도구 (C++ 빌드 도구 + Windows SDK) |
| 도구 스크립트 | PowerShell 7 이상 (`pwsh`) |

## 빌드

```powershell
# debug (콘솔 하위 시스템, 검증 메뉴 · --verify 포함)
cargo build -p winder-app          # -> target\debug\winder.exe

# release (창 하위 시스템, 콘솔 없음)
cargo build --release -p winder-app  # -> target\release\winder.exe

# workspace 전체 (4 crate)
cargo build --workspace
```

- exe 이름 = `winder.exe` (실행 단축키 판정이 이 파일 이름을 씀, 바꾸지 말 것)
- 빌드 때 매니페스트를 exe 에 넣음 (`crates/winder-app/build.rs`): asInvoker (UAC 요청 없음), PerMonitorV2 DPI, Common Controls 6, 정적 의존 DLL 은 System32 에서만 찾음 (`/DEPENDENTLOADFLAG:0x800`)

## 실행

```powershell
target\release\winder.exe                 # 내 PC 에서 시작
target\release\winder.exe "D:\Projects"   # 그 폴더에서 시작
cargo run -p winder-app -- C:\Windows     # debug 빌드로 실행
```

- 첫 인수 = 시작 폴더 경로 (나머지 인수는 무시). 경로 해석은 작업 스레드에서 하며, 열 수 없으면 내 PC 에 머물고 안내 배너 "경로를 열지 못했습니다: ..." 표시
- 단일 인스턴스 검사 없음: 실행할 때마다 새 프로세스 · 새 창

### 명령줄 옵션

옵션 이름은 대소문자를 가리지 않습니다.

| 옵션 | 빌드 | 내용 |
| --- | --- | --- |
| `<폴더 경로>` | 모두 | 시작 폴더 |
| `--hotkey-off` | 모두 | 창 없이 실행 단축키를 끄고 종료 (아래 "실행 단축키") |
| `--measure-startup` | 모두 | 시작 시간 · 메모리 1회 측정 → CSV 1줄 기록 후 창을 닫음 (아래 "시작 시간 측정") |
| `--measure-folder <경로>` | 모두 | 폴더 측정 1회: 첫 폴더 표시 뒤 `<경로>` 로 시나리오 실행 → CSV 1줄 기록 후 창을 닫음 (아래 "폴더 측정"). `--measure-startup` 과 함께 주면 이쪽만 실행 |
| `--measure-scenario <이름>` | 모두 | `--measure-folder` 의 시나리오: `navigate` (기본) · `idle` · `filter` · `complete` · `zip`, U4 `column*`, U5 `split` · `split-drag` · `split-idle` · `split-fault`, 탭 `tabs` · `tabs-idle`. 모르는 이름이면 경고 로그 후 측정 없이 보통 창 (`--measure-folder` 의 경로는 시작 폴더로 쓰지 않음) |
| `--measure-ops <이름>` | 모두 | 파일 조작 측정 1회: `clipboard` · `longcopy` · `concurrent` · `drag` · `closewait` 실행 → CSV 1줄 기록 후 스스로 종료 (아래 "파일 조작 측정"). `--measure-folder` · `--measure-startup` 보다 우선 |
| `--measure-src <폴더>` | 모두 | `--measure-ops` 필수: 조작할 항목이 든 폴더 (zip 도 폴더로 취급, 앱이 열고 모두 선택) |
| `--measure-dst <폴더>` | 모두 | `--measure-ops` 의 붙여넣기 · 드롭 대상 폴더 (`clipboard` 밖 시나리오는 필수) |
| `--measure-via <경로>` | 모두 | `longcopy` · `closewait` 의 조작 경로: `button` (기본, 명령 모음 복사 · 붙여넣기) · `paste` (기본 보기 Ctrl+C · Ctrl+V) |
| `--measure-out <파일>` | 모두 | 측정 CSV 경로 (기본 `%LOCALAPPDATA%\Winder\verify\` 아래 `startup-runs.csv` · `folder-runs.csv` · `ops-runs.csv`) |
| `--measure-idle <초>` | 모두 | 측정 뒤 유휴 대기 후 메모리를 다시 읽음 (최대 3600) |
| `--verify <항목>` | debug | 기술 검증 자동 실행 후 창을 닫음 (아래 "debug 검증 실행기"). release 는 경고 로그만 남기고 무시 |
| `--layout <1\|2\|2v\|3\|4>` | 모두 | 시작 레이아웃 (Ctrl+N 이 넘기는 숨은 옵션, 2 = 좌우 · 2v = 상하). 모르는 값 = 경고 로그 후 1분할 |
| `--ratios <x>,<y>` | 모두 | 시작 경계 비율 (0 ~ 1 두 개, Ctrl+N 이 넘김). 잘못된 값 = 경고 로그 후 0.5,0.5 |
| `--hotkey-agent [조합]` | 모두 | 내부용: 실행 단축키 상주 실행 모드. Run 값 · 켜기 절차가 시작하므로 직접 쓸 일 없음 |

### 종료 코드

| 코드 | 경우 |
| --- | --- |
| 0 | 정상 종료, `--hotkey-off` 성공, 상주 실행 모드 종료 · 이미 실행 중 |
| 2 | 지원하지 않는 OS (빌드 22621 미만). 창 모드는 안내창 "Winder 는 Windows 11 22H2 이상에서만 실행됩니다" 표시 |
| 3 | 필수 시작 단계 (COM · 창 · 기본 보기 · 폴더 트리) 실패 (안내창: 단계 이름 · 오류 요약 · 로그 파일 경로), `--hotkey-off` 실패, 상주 실행 모드 시작 실패 |
| 4 | UI 스레드 패닉 (안내창 뒤 종료), 경계 밖 패닉 |

- release 는 창 하위 시스템이라 PowerShell 이 끝나기를 기다리지 않음. 종료 코드 확인 = `(Start-Process target\release\winder.exe -ArgumentList '--hotkey-off' -Wait -PassThru).ExitCode`

### 데이터 위치

| 위치 | 내용 |
| --- | --- |
| `%LOCALAPPDATA%\Winder\logs\winder.log` | 오류 로그 (10MB 마다 순환, `winder.1.log` ~ 최대 5개). release = Error · Warn + 시작 요약 · `ready` · `--hotkey-off` 결과 1줄씩 |
| `%APPDATA%\Winder\settings.toml` | 설정 (U6). 읽지 못한 항목이 있으면 원본을 `settings.toml.bak` (이미 있으면 `.bak-<시각>`) 으로 남기고 그 항목만 기본값 |
| `%LOCALAPPDATA%\Winder\sessions\<pid>-<시작 ms>.toml` | 열린 창 세션 (U6, 바뀌고 2초 뒤 저장, 정상 종료 때 삭제, 7일 지난 주인 없는 파일은 다음 시작 때 삭제) |
| `%LOCALAPPDATA%\Winder\update\` | 자동 업데이트: 마지막 확인 시각 (`last-check.txt`), 받아 둔 새 버전 `winder-<버전>.exe` (교체 뒤 삭제) |
| `%LOCALAPPDATA%\Winder\verify\` | 측정 CSV (`startup-runs.csv`, `folder-runs.csv`, `ops-runs.csv`), 검증 보고서 (`verification-log.md`) |
| `HKCU\Software\Winder` | 실행 단축키 백업 (`HotkeyBackup`), 닫은 경로 불일치 안내 (`HotkeyNoticeDismissed`), Win+E 켜기 전 값 백업 (`WinE` 키) |
| `HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow` | Win+E 를 켠 동안만 (명령 = Winder) |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 | 실행 단축키를 켠 동안만 (로그온 때 상주 프로세스 시작) |

HKLM 은 쓰지 않습니다. 숨긴 항목 · 파일 확장명 표시는 Winder 가 따로 저장하지 않고 Windows 설정을 그대로 씁니다 (아래 "표시 옵션").

## 탐색 (U2)

창 위쪽 pane 머리 줄 = 이동 버튼 (뒤로 · 앞으로 · 위로 · 새로 고침) → 주소창 → 검색창. 그 위 명령 모음 = [보기] [정렬] [그룹] [표시] (debug 빌드는 [검증] 추가).

### 주소창

- 표시 모드 = 경로 구간 (breadcrumb). 구간 클릭 = 그 위치로, `›` = 하위 폴더 메뉴 (zip 제외), 폭이 모자라면 앞 구간부터 `«` 로 접힘
- 편집 시작 = Ctrl+L · Alt+D · F4, 주소창 빈 곳 클릭, 표시 모드에서 Enter · Space (지금 경로 전체 선택)
- Enter = 이동, Esc = 자동 완성 목록 닫기 → 한 번 더 누르면 편집 취소
- 열 수 없는 입력 = 배너 "'...' 경로를 찾을 수 없습니다. 철자를 확인한 뒤 다시 시도하세요." + 입력 그대로 편집 유지

| 입력 형식 | 예 | 처리 |
| --- | --- | --- |
| 드라이브 경로 | `C:\Windows`, `C:/Windows`, `D:` | `/` → `\` 정리 뒤 해석 |
| UNC | `\\server\share\dir` | 해석 (자동 완성 없음) |
| 환경 변수 | `%USERPROFILE%\Downloads`, `%TEMP%` | 확장 뒤 해석. 정의되지 않은 변수는 글자 그대로 |
| `shell:` 이름 | `shell:Downloads`, `shell:AppData` | 셸 이름으로 해석 |
| `file:` URI | `file:///C:/Windows` | 셸 이름으로 해석 |
| 상대 경로 | `..`, `..\..`, `sub\dir`, `.` | 지금 위치 기준 (검색 결과 화면이면 검색 범위 기준, zip 안 · 가상 폴더 포함). 안 되면 입력 전체를 셸 이름으로 1회 더 (예: `::{GUID}`) |
| 그 밖의 스킴 | `https://...`, `ms-settings:` | 해석 · 실행 없이 거부 (위 배너) |

- 입력 앞뒤 공백, 전체를 감싼 큰따옴표 1쌍은 무시
- 주소창은 아무것도 실행하지 않음: 파일 경로를 넣으면 그 파일이 있는 폴더로 이동한 뒤 파일을 선택만 함
- 자동 완성 = 로컬 경로만 (고정 · 이동식 드라이브, 그 아래 상대 경로). UNC · 네트워크 드라이브 · 종류를 모르는 드라이브 · `shell:` · URI 입력에는 목록이 뜨지 않음 (네트워크 접근 없음)
  - 입력 100ms 뒤 상위 폴더의 하위 폴더 (zip 포함) 를 이름순 최대 50개
  - ↓ · ↑ = 후보 선택, Tab · 클릭 = 완성 + `\`, Enter = 선택한 후보로 이동

### 이름 필터 · 하위 폴더 검색 (검색창)

| 동작 | 내용 |
| --- | --- |
| 입력 (타이핑) | 150ms 뒤 지금 폴더의 이름 필터: 이름 (확장자 포함) 에 입력이 들어 있는 항목만 표시. 대소문자 무시, 와일드카드 · 정규식 없음 (`*` `?` 는 글자 그대로). 상태 표시줄 "필터: n개 표시 (전체 m개)" |
| 필터 해제 | 입력을 지우거나 Esc, 다른 폴더로 이동하면 자동 해제 |
| Enter (색인된 위치) | 지금 위치와 하위 폴더 범위, Windows Search 색인 사용 (검색어는 Windows 검색어 해석기로 해석, 해석 실패 = 이름 포함 검색). 결과는 기본 보기에 "검색 결과: <검색어>" 로 표시 |
| Enter (색인되지 않은 위치) | 하위 폴더의 목록만 읽어 이름으로 찾음 (파일을 열지 않음). 찾는 대로 표시하고 다 찾으면 정렬. 띄어 쓴 단어는 모두 포함, `"..."` = 띄어쓰기까지 그대로, `*` · `?` = 이름 전체와 비교. 최대 10,000개 (가까운 폴더부터), 숨긴 항목은 표시 설정을 따름. Windows Search 서비스가 꺼져 있어도 같음 |
| 색인되지 않은 위치에서 `kind:` 같은 조건 검색 | 배너 "색인되지 않은 위치라 검색이 느릴 수 있습니다" 후 Windows 검색으로 진행 |
| 결과를 보는 동안 항목을 지우거나 만들거나 이름을 바꿈 | 이름 검색 결과면 목록에도 반영 (상위 폴더 이름을 바꾸면 안의 항목은 새 위치로, 검색어에 맞지 않게 된 항목은 빠짐). F5 = 다시 찾기 |
| Esc | 이름을 찾는 중 = 멈춤 (찾은 결과는 남김), 검색 결과 화면 · 검색 준비 중 = 검색 닫기 (검색 전 폴더로), 입력이 있으면 비움 (필터 해제), 비어 있으면 기본 보기로 포커스 |

### zip

- 기본 보기에서 `.zip` 을 더블클릭 · Enter = Winder 안에서 zip 내부를 폴더처럼 엶 (다른 앱으로 열지 않음)
- 주소창에 zip 안 경로 (`C:\x\a.zip\dir`) 를 직접 입력해도 됨, 상대 경로 (`..` 포함) 도 zip 안 위치 기준으로 동작
- 폴더 트리 · 구간 메뉴에는 zip 이 나오지 않음, 주소창 자동 완성 후보에는 나옴

### 표시 옵션 (숨긴 항목 · 파일 확장명)

- 명령 모음 [표시] → "숨긴 항목" · "파일 확장명" 토글
- Windows 전역 설정 (탐색기 "보기 > 표시" 와 같은 값). Winder 에서 바꾸면 탐색기 · 파일 열기 대화상자도 함께 바뀌고, 탐색기에서 바꾸면 Winder 에도 반영
- 쓰기는 셸 API (`SHGetSetSettings`) 만 사용, Winder 가 레지스트리에 직접 쓰지 않음. 바뀌면 기본 보기 새로 고침 + 폴더 트리 다시 구성

### 기본 단축키

| 키 | 동작 | 동작하는 곳 |
| --- | --- | --- |
| Alt+← · Alt+→ | 뒤로 · 앞으로 | 모든 곳 |
| Alt+↑ | 위로 | 모든 곳 |
| Backspace | 뒤로 | 기본 보기 · 폴더 트리 (입력란에서는 글자 지우기) |
| 마우스 X1 · X2 단추 | 뒤로 · 앞으로 | 창 안 |
| Ctrl+L · Alt+D · F4 | 주소창 편집 시작 (전체 선택) | 모든 곳 |
| Ctrl+F · Ctrl+E · F3 | 검색창으로 (전체 선택) | 모든 곳 |
| F5 | 새로 고침 (이동 중에는 무시) | 모든 곳 |
| Esc | 이동 중 = 중지, 검색 결과 화면 = 검색 닫기 | 기본 보기 · 주소창 표시 모드 (주소창 편집 · 검색창은 위 각 절) |
| Ctrl+N | 새 창 (새 프로세스, 지금 위치에서 시작. 검색 결과 화면이면 검색 범위) | 모든 곳 |
| Ctrl+W | 창 닫기 | 모든 곳 |
| Ctrl+, | 설정 창 (U6) | 모든 곳 |
| F6 · Shift+F6 | 포커스 순환: 폴더 트리 → 주소창 → 검색창 → 기본 보기 (Shift = 반대) | 모든 곳 |
| Ctrl+Shift+1 ~ 8 | 보기: 아주 큰 아이콘 · 큰 아이콘 · 보통 아이콘 · 작은 아이콘 · 목록 · 자세히 · 타일 · 내용 | 모든 곳 |

- 표에 없는 키는 포커스가 있는 컨트롤이 처리: 기본 보기의 파일 조작 키 (Ctrl+C · X · V · Z · Y, F2, Delete, Shift+Delete, Alt+Enter, Enter 등) 는 기본 보기 그대로. U3 에서 바뀐 키 (Ctrl+Shift+N, 기본 보기 밖 Ctrl+Z · Y) 는 아래 "파일 조작 (U3)"
- 이동 버튼 우클릭 = 기록 메뉴 (최대 20개)
- 단축키 변경 = 설정 창 [단축키] (U6)

## 파일 조작 (U3)

복사 · 이동 · 삭제 · 이름 바꾸기 · 새 폴더는 모두 Windows 셸 (`IFileOperation`) 이 실행합니다. 진행률 창 · 이름 충돌 · 삭제 확인 대화상자는 Windows 기본 창 그대로이고, 조작은 작업마다 별도 스레드에서 돌아 진행 중에도 창을 계속 쓸 수 있습니다.

### 명령 모음 파일 단추

명령 모음 맨 앞 (보기 · 정렬 · 그룹 · 표시 앞) 의 아이콘 단추 7개, 순서는 Windows 11 탐색기와 같습니다. 대상 = 활성 pane 의 선택 항목 · 지금 폴더.

| 단추 (도구 설명) | 켜지는 조건 | 동작 |
| --- | --- | --- |
| 새 폴더 (Ctrl+Shift+N) | 지금 폴더가 파일 시스템 폴더 | "새 폴더" (있으면 "새 폴더 (2)" ...) 를 만들고 이름 편집 시작 |
| 잘라내기 (Ctrl+X) · 복사 (Ctrl+C) | 선택 1개 이상 | 셸 클립보드에 항목 기록 (잘라내기 = 붙여넣을 때 이동) |
| 붙여넣기 (Ctrl+V) | 클립보드에 파일 형식이 있고 지금 폴더가 붙여넣기를 받음 | 지금 폴더로 붙여넣기 (탐색기 붙여넣기와 같은 셸 처리) |
| 이름 바꾸기 (F2) | 선택 1개 이상 | 기본 보기 이름 편집 시작 (여러 개면 Windows 기본 여러 항목 이름 바꾸기) |
| 삭제 (Delete) | 선택 1개 이상 | 휴지통으로 삭제 |
| 속성 (Alt+Enter) | 항상 | 선택 항목 속성 창 (선택 없음 = 지금 폴더) |

- 선택 · 클립보드 · 폴더가 바뀔 때마다 단추 켜짐 · 꺼짐을 다시 계산
- 창이 좁으면 단추가 좁아지고, 그래도 모자라면 뒤에서부터 감춤 (최소 창 너비에서도 release 단추 11개 모두 보임)
- 진행 중 Winder 작업이 있으면 상태 표시줄에 "파일 작업 n건 진행 중"
- 안내 배너는 시작 전 실패 (원본 · 대상 폴더 없음, 클립보드에 파일 없음 등) 만 "파일 작업을 시작하지 못했습니다: ...". 진행 중 실패 · 취소 · 충돌은 Windows 대화상자가 알림, 완료 안내는 없음 (휴지통 삭제 포함)

### 파일 조작 키

| 키 | 기본 보기 | Winder 처리 |
| --- | --- | --- |
| Ctrl+C · Ctrl+X · Ctrl+V | 기본 보기 그대로 | - |
| Delete | 기본 보기 그대로 (휴지통으로) | - |
| Shift+Delete | 기본 보기 그대로 (영구 삭제, 항상 Windows 확인) | - |
| F2 · Alt+Enter | 기본 보기 그대로 | - |
| Ctrl+Shift+N | 기본 보기가 처리하지 않는 키라 Winder 가 새 폴더 (이름 편집 중에는 무시, 누른 채 반복 입력은 1회만) | - |
| Ctrl+Z · Ctrl+Y | 기본 보기 그대로 (셸 실행 취소 · 다시 실행) | 폴더 트리 · 주소창 표시 모드 · 명령 모음 등 기본 보기 밖 포커스 = Windows 셸 실행 취소 · 다시 실행 명령 실행. 주소창 편집 · 검색창 = 글자 편집 되돌리기 |

- 폴더 트리의 메뉴 · F2 · 드래그 · 드롭은 트리 컨트롤 기본 기능 그대로
- 칼럼뷰에서는 위 키를 모두 Winder 가 처리 (Ctrl+C · X · V, F2, Delete, Shift+Delete, Ctrl+Shift+N, Alt+Enter, 메뉴 키 · Shift+F10 = 셸 메뉴, Ctrl+Z · Y). 이름 편집 상자는 금지 문자 (`\ / : * ? " < > |`) 입력을 막고 안내 풍선 표시

### 실행 취소 · 다시 실행

- Winder 는 자체 실행 취소 기록을 두지 않고 Windows 셸 실행 취소 기록을 씀: Winder 의 복사 · 이동 · 이름 바꾸기 · 새 폴더 · 휴지통 삭제가 그 기록에 남고, Ctrl+Z 는 마지막 셸 조작부터 되돌림 (탐색기 · 다른 Winder 창의 조작과 같은 기록일 수 있음)
- 영구 삭제 (Shift+Delete) 는 기록에 남지 않음 (되돌릴 수 없음)
- 되돌릴 것이 없으면 아무 일도 하지 않음. 셸 명령 실패는 Warn 로그만 남기고 창은 계속 동작

### 삭제 확인

- 휴지통 삭제 확인 대화상자 표시 여부 = Windows 휴지통 속성의 "삭제 확인 대화 상자 표시" 설정 그대로 (Winder 별도 설정 없음)
- 영구 삭제는 설정과 상관없이 항상 Windows 확인

### 클립보드

- 셸 클립보드 형식 (탐색기와 같음) 이라 탐색기 · 파일 대화상자와 서로 잘라내기 · 복사 · 붙여넣기 가능
- Winder 가 복사한 내용은 창을 닫거나 프로세스가 끝나도 클립보드에 남음 (종료 전에 확정)

### 창을 닫아도 작업은 끝까지

- 복사 등 작업이 진행 중일 때 창을 닫으면 (Ctrl+W · 닫기 단추) 창만 숨기고, Winder 작업과 이 프로세스에 맡겨진 셸 작업 (붙여넣기 · 드롭 등) 이 모두 끝난 뒤 약 0.5초 확인 후 프로세스 종료
- 진행률 · 충돌 대화상자는 Windows 가 계속 보여 줌. 숨은 동안에도 새 Winder 창 (Ctrl+N · 실행 단축키) 은 새 프로세스로 열림
- 셸 작업 참조가 30분 넘게 남으면 Warn 로그 1회 (종료는 계속 기다림)

### 드래그 · 드롭

| 자리 | 동작 |
| --- | --- |
| 기본 보기 · 폴더 트리 | Windows 기본 드래그 · 드롭 그대로 (네트워크 위치 포함) |
| 주소창 breadcrumb 구간 | 구간 폴더로 드롭 (머무는 구간 강조). 효과 (복사 · 이동 · 바로 가기) 는 Windows 규칙 · 수정 키 그대로 |
| breadcrumb 제외 | 지금 위치가 로컬 드라이브 (고정 · 이동식) 가 아니면 드롭 안 됨: UNC (`\\server\share`) · 네트워크 드라이브 · 종류를 모르는 드라이브 · 가상 위치 (내 PC 등). 이 판정은 셸 · 네트워크 호출 없이 함 (응답 없는 네트워크 경로에 막히지 않음). 네트워크 위치로는 기본 보기에서 드래그 · 드롭 |
| 칼럼뷰 | 열 선택 항목을 끌어 다른 열 폴더 · 폴더 행 · 다른 창으로 드롭. 폴더 행 위에 1초 머물면 그 폴더 열이 열림 |

### 메뉴

- 기본 보기 우클릭 메뉴는 U1 그대로 Windows 클래식 전체 메뉴. "새 창에서 열기" · "파일 위치 열기" 는 셸이 직접 처리하므로 Windows 탐색기 창으로 열릴 수 있음
- 메뉴 확장 오류 · 패닉은 메뉴만 닫히고 앱은 유지 (Warn 로그)

## 칼럼뷰 · 미리보기 (U4)

[보기] 메뉴 "칼럼" 또는 Ctrl+Shift+9 로 활성 pane 을 칼럼뷰로 바꿉니다. 다른 보기 (자세히 등) 를 고르면 기본 보기로 돌아갑니다. 칼럼뷰 동안 [그룹] 은 비활성입니다.

### 칼럼뷰

- 열 = 폴더 1개. 폴더를 선택하면 오른쪽에 그 폴더 열이 열리고, 파일을 선택하면 미리보기 열 (큰 미리보기 · 썸네일 · 큰 아이콘 + 이름 · 크기 · 종류 · 수정한 날짜) 이 열림. 여러 항목 선택 = 개수 + 파일 합계 크기
- 현재 폴더 = 활성 열 (주소창 · 상태 표시줄 · 이름 필터 · 파일 조작 대상). 이름 필터는 활성 열에만 적용
- 열이 창보다 넓으면 가로 스크롤, 새 열이 열리면 그 열이 보이게 자동 스크롤
- 열 폴더가 다른 앱에서 바뀌면 자동으로 다시 읽음 (보이는 열부터 최대 64개 폴더 감시)
- 열거가 300ms 넘게 걸리면 열 안에 대기 문구, 빈 폴더 · 실패도 열 안에 표시

| 키 · 마우스 | 동작 |
| --- | --- |
| ↑ ↓ · Home · End · PageUp · PageDown | 활성 열 안 이동 (Shift = 범위 선택) |
| → · Enter | 폴더 = 오른쪽 열로 들어가 첫 항목 선택, 파일 · zip = 열기 (기본 동사) |
| ← | 왼쪽 열로 |
| Ctrl+A | 활성 열 전체 선택 |
| 글자 입력 | 입력 검색 (이름 앞부분이 맞는 항목으로 이동) |
| 클릭 · Ctrl+클릭 · Shift+클릭 · 빈 공간 클릭 | 선택 · 토글 · 범위 · 선택 해제 |
| 두 번 클릭 | 폴더 = 그 폴더로 이동, 파일 · zip = 열기 |
| 열 경계 끌기 | 열 너비 (Shift+끌기 = 모든 열 같은 너비), 경계 두 번 클릭 = 이름에 맞춤 |
| 휠 · Shift+휠 · 가로 휠 | 커서 아래 열 세로 스크롤 · 열 띠 가로 스크롤 |
| 우클릭 · 메뉴 키 · Shift+F10 | 셸 메뉴 (항목 = 열 선택 전체, 빈 공간 = 그 열 폴더) |

파일 조작 키 · 실행 취소 · 클립보드 · 드래그 · 드롭은 U3 와 같습니다 (파일 조작 절).

### 미리보기 창 · 세부 정보 창

| 창 | 켜기 · 끄기 | 내용 |
| --- | --- | --- |
| 미리보기 창 | [표시] "미리보기 창" · Alt+P | 선택 파일 1개의 미리보기 (처리기) → 없으면 썸네일 → 큰 아이콘 + 이름 · 유형 · 크기 · 수정한 날짜 |
| 세부 정보 창 | [표시] "세부 정보 창" · Alt+Shift+P | 선택 항목 속성 (여러 개 = 개수 · 합계 크기) |

- 두 창은 같은 오른쪽 자리를 씀 (하나만 보임). 경계를 끌어 폭 조절 (200 DIP ~ 창 폭 절반)
- 선택 뒤 150ms 머물면 미리보기 시작. 미리보기 처리기는 Windows 미리보기 대리 프로세스 (`prevhost.exe`) 에서만 실행 (프로세스 안 전용 처리기는 미리보기 없음 = 아이콘 · 정보만). 처리기가 죽거나 멈춰도 Winder 는 유지
- 5초 안에 표시되지 않으면 "미리 볼 수 없습니다", 시간 초과가 거듭되면 그 창 동안 처리기 미리보기를 끔 (Warn 로그)

## 분할 보기 (U5)

명령 모음 [레이아웃] 메뉴 또는 키로 pane 을 1 ~ 4개로 나눕니다. pane 마다 위치 · 뒤로 · 앞으로 기록 · 보기 (자세히 · 칼럼뷰 등) · 이름 필터가 따로입니다. 폴더 트리 · 상태 표시줄 · 오른쪽 미리보기 창은 활성 pane 을 따라갑니다.

| 키 | 동작 |
| --- | --- |
| Ctrl+Alt+1 | 1분할 |
| Ctrl+Alt+2 · Ctrl+Alt+Shift+2 | 2분할 좌우 · 상하 |
| Ctrl+Alt+3 | 3분할 (왼쪽 큰 pane + 오른쪽 위아래) |
| Ctrl+Alt+4 | 4분할 (2 x 2) |
| Alt+1 ~ Alt+4 | 그 번호 pane 으로 포커스 |
| Ctrl+F6 · Ctrl+Shift+F6 | 다음 · 이전 pane |

- pane 번호와 자리는 고정: 줄이면 뒤 번호 pane 이 숨겨지고 (위치 · 기록 · 보기는 보존, 셸 보기 · 폴더 감시는 해제), 다시 보이면 그 폴더를 다시 읽음. 활성 pane 이 숨겨지면 1번이 활성
- 처음 보이는 pane = 활성 pane 의 위치 · 보기로 시작
- 경계 끌기 = 비율로 유지 (창 크기를 바꿔도 같은 비율), pane 최소 240 x 160 DIP, 경계 두 번 클릭 = 균등 분할. 4분할은 가로 · 세로 경계와 교차점
- 보이는 pane 이 2개 이상이면 활성 pane 에 강조색 테두리. pane 을 누르거나 키 입력이 들어가면 그 pane 이 활성
- 다른 pane 으로 끌어 놓기 · 붙여넣기 = Windows 규칙 그대로 (같은 드라이브 = 이동, 다른 드라이브 = 복사), 놓은 뒤에도 활성 pane 은 그대로
- Ctrl+N 새 창 = 같은 레이아웃 · 경계 비율, 1번 pane = 지금 활성 pane 위치
- 창을 닫을 때 레이아웃 · pane 별 보기 모드를 설정에 기억 → 다음 새 창이 그 레이아웃으로 시작 (pane 위치 = 시작 위치, U6)

## 설정 · 세션 (U6)

명령 모음 [설정] 또는 Ctrl+, 로 설정 창을 엽니다. [저장] 하면 이 창과 열려 있는 다른 Winder 창에 바로 적용됩니다.

| 항목 | 내용 |
| --- | --- |
| 시작 위치 | 내 PC · 사용자 폴더 · 바탕화면 · 폴더 지정 ([찾아보기]). 지정 폴더가 없으면 내 PC 로 열고 배너로 알림. 명령줄 경로가 있으면 그 경로 |
| 실행 단축키 | [실행 단축키 사용] + 조합 (`Ctrl+Alt+E` 처럼 입력). 저장하면 U1 켜기 · 끄기 절차 그대로 (HKCU `Run` 값 · 상주 프로세스) |
| 단축키 | 목록에서 동작을 고르고 새 키 (`Ctrl+R` 처럼 입력) → [바꾸기]. 다른 동작과 겹치면 확인 뒤 그 동작의 키를 비움. [기본값으로] · [모두 기본값] |
| 자동 업데이트 | [일반] "새 버전 자동 업데이트" (기본 켜짐). 창이 열려 있는 동안 08 ~ 18시 (현지 시각) 2시간마다 확인, 받아 두고 배너 알림, 다음 시작 때 적용 |
| Win+E 로 Winder 열기 | [일반] 확인란 (기본 꺼짐). 켜면 HKCU 의 "파일 탐색기 새 창" 명령을 Winder 로 바꿈 (관리자 권한 없음). 켜기 전 다른 앱 값은 `HKCU\Software\Winder\WinE` 에 백업. 끄기 · 제거 = 명령이 이 Winder 를 가리킬 때만 백업으로 되돌리거나 키 삭제. 결과는 배너로 알림 |

- 마지막 레이아웃: 창을 닫을 때 레이아웃 · 경계 비율 · pane 별 보기 모드를 저장. 새 창 (실행 단축키 · 시작 메뉴) 이 그 레이아웃으로 시작
- 세션 복원: 창마다 위치 · 크기 · 레이아웃 · pane 위치 · 보기를 2초 지연으로 저장. 강제 종료 · 정전 뒤 다음 실행 때 배너 "직전에 비정상 종료된 창 n개를 복원할까요?" [복원] = 창마다 새 프로세스로 복원, [버리기] = 파일 삭제
- 설정 파일은 손으로 고쳐도 됨 (Winder 를 닫은 상태 권장). 읽지 못한 항목만 기본값으로 바꾸고 원본은 백업
- 측정 · 검증 모드 (`--measure-*`, `--verify`) 는 사용자 설정을 읽지도 쓰지도 않음. 숨은 옵션 `--config-dir <폴더>` 로 설정 · 세션 폴더를 바꿀 수 있음 (시험용)

## 검사

```powershell
pwsh -NoProfile -File tools/check.ps1             # 전체
pwsh -NoProfile -File tools/check.ps1 -SkipTests  # cargo test 생략 (빠른 확인)
```

순서: `cargo fmt --check` → `cargo clippy --workspace --all-targets -D warnings` → `cargo test --workspace` → 소스 검사. 종료 코드 0 = 통과, 1 = 실패.

| 소스 검사 | 기준 |
| --- | --- |
| 네트워크 API (`WinHttp` · `WinInet` · `WSAStartup` · `TcpStream` · `UdpSocket` · `TcpListener`, `Win32_Networking` 기능, HTTP crate) | `crates/winder-shell/src/updater.rs` (자동 업데이트, HTTPS github.com) 에만 (AC-34-4, 5 사이클 변경) |
| `HKEY_LOCAL_MACHINE` | 0건, 읽기 전용 줄만 `check:allow-hklm-read` 표시로 허용 (NFR-13) |
| 키보드 훅 (`WH_KEYBOARD` · `WH_KEYBOARD_LL` · `SetWindowsHookEx`) | 0건 (NFR-18) |
| 구조 | `winder-core` 의 `windows` 의존 없음, `winder-core` · `winder-app` 은 `#![forbid(unsafe_code)]` |
| 색 상수 | `crates/winder-core/src/theme*` 밖에 없음 (AC-25-2) |
| 파일 열거 · 파일 조작 · 썸네일 · 미리보기 · 검색 · 경로 해석 API (U2 추가: 검색 결과 위치 · 검색어 해석 · 색인 관리자 · `ParseDisplayName`) | `winder-ui` · `winder-app` 에 없음, `winder-shell` 은 `check:worker-module` 표시 모듈에만 (AC-33-4) |
| 레지스트리 쓰기 API (`RegSetValue*` · `RegCreateKey*` · `RegDelete*` · `SHSetValue*` 등) | `crates/winder-shell/src/registry.rs` 에만 (NFR-13, U2 추가). 주석 줄은 보지 않음. Win+E 쓰기도 이 파일의 전용 함수 (허용 키 목록 검사) |
| 파일 복사 · 이동 · 삭제 API (`CopyFile*` · `MoveFile*` · `DeleteFile*` · `RemoveDirectory*` · `SHFileOperation*` · `std::fs::{copy, rename, remove_*}` 등) | 모든 crate 에서 0건 (AC-04-5, U3 추가). 예외 = Winder 자체 파일 (`winder-shell` 의 log · settings · session) 줄 끝 `check:allow-own-file` 표시, 시험, debug 검증 도구 |
| `IFileOperation` · `PerformOperations` | 첫 15줄에 `check:fileop-module` 표시가 있는 `crates/winder-shell/src/` 모듈에만 (U3 추가: `fileop.rs` · `recycle.rs`) |

- `cargo test` 안의 검사 (U2 · U3): 기본 단축키 표 같은 맥락 중복 0건 (`winder-core` `tests/keymap.rs`), 사용자 문구 한글 리터럴은 문자열 표 (`winder-core/src/strings/`) 에만 (`tests/ui_strings.rs`, 로그 · 오류 문맥 · debug 검증 도구 제외)

CI = `.github/workflows/ci.yml`: push · pull request 마다 `windows-latest` 에서 rust-toolchain.toml 의 1.95.0 을 설치하고 같은 `tools/check.ps1` 실행 (제한 60분, cargo 캐시).

## 시작 시간 측정

```powershell
pwsh -NoProfile -File tools/measure-startup.ps1 -Build                  # release 빌드 후 10회
pwsh -NoProfile -File tools/measure-startup.ps1 -Runs 10 -IdleSeconds 60  # + 1분 유휴 메모리
```

- 매회 `winder.exe --measure-startup --measure-out <csv>` 를 새 프로세스로 실행 (앞 프로세스가 끝난 뒤 다음 회)
- 출력: 첫 프레임 · `ready` · 참고 지표 2개 (창 전체 첫 그리기, 항목 그리기 끝) · 단계별 시간 · 시작 직후 개인 작업 집합의 중앙값 · 최소 · 최대
- 판정: 첫 프레임 중앙값 300ms 이하 (NFR-01), `-IdleSeconds` 를 주면 1회 더 실행해 유휴 뒤 개인 작업 집합 100MB 이하 (NFR-04)
- 매개변수: `-Runs` (기본 10), `-Exe` (기본 `target\release\winder.exe`), `-Build`, `-IdleSeconds` (기본 0), `-Out` (기본 `%TEMP%\winder-startup-<UTC 시각>.csv`, 있으면 덧붙임), `-PauseMs` (기본 1000)
- 종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 측정 줄 없음)
- 시간 기준 = 프로세스 생성 시각. OS 파일 캐시가 따뜻한 상태의 값 (재부팅 직후 값 아님)

## 폴더 측정 (U2)

```powershell
pwsh -NoProfile -File tools/measure-folder.ps1 -Build                            # release 빌드 후 시나리오 전체
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario navigate,filter -Runs 10"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario idle -IdleSeconds 60
pwsh -NoProfile -File tools/measure-folder.ps1 -CheckFixtures                    # 시험 파일 생성 · 삭제만 (exe 실행 없음)
```

- 시험 파일을 `%TEMP%\winder-measure\` 에 만들고 끝나면 지움 (사용자 파일은 건드리지 않음, `-KeepFiles` = 남김). 디스크 여유 공간 약 2.5GB 필요 (1GB zip 포함)
- 매회 `winder.exe --measure-folder <경로> --measure-scenario <이름> --measure-out <csv>` (idle 은 `--measure-idle <초>` 추가) 를 새 프로세스로 실행. 앱이 시나리오를 마치면 CSV 1줄을 쓰고 스스로 창을 닫음 (앱 한도 60초, 스크립트 회당 한도 120초 + 유휴 초)

| 시나리오 | 시험 폴더 | 앱이 하는 일 | 판정 (release, 처음 `-WarmupRuns` 회 제외) |
| --- | --- | --- | --- |
| `navigate` | 빈 파일 1만 개 | 주소 제출 → 이동 · 항목 그리기 끝 · 전체 열거 | 첫 화면 `items_painted_ms` 중앙값 ≤ 200, 전체 열거 `enum_done_ms` 중앙값 ≤ 1000 (NFR-02) |
| `filter` | 빈 파일 1만 개 | 검색창에 `file-00999` 10자를 30ms 간격 → 결과 반영, 지운 뒤 200ms 간격 다시 | `filter_painted_ms` 중앙값 ≤ 350, 결과 항목 수 `items` ≤ 1 (NFR-03) |
| `complete` | 빈 하위 폴더 1천 개 | 주소창 편집 → `dir-0` 5자를 30ms 간격 → 완성 목록 표시 | `completion_shown_ms` 중앙값 ≤ 300 (NFR-03) |
| `zip` | 1만 항목 zip, 1GB 파일 1개 zip | `navigate` 와 같음 + 끝까지 스크롤 | 시간 · 메모리는 기록만 (NFR-06) |
| `idle` | 빈 파일 1천 개 (자세히 보기) | 이동 → `-IdleSeconds` 초 유휴 → 메모리 (1회) | `idle_pws_mb` ≤ 100 MB (NFR-04) |
| 모든 시나리오 | - | 첫 조작 ~ 끝 + 500ms 의 UI 스레드 단일 작업 최대 | `ui_max_ms` 최대 ≤ 50 (NFR-03) |

- 매개변수: `-Scenario` (기본 전체: navigate · idle · filter · complete · zip), `-Runs` (기본 10, idle 제외), `-WarmupRuns` (기본 1), `-IdleSeconds` (기본 60), `-Exe` (기본 `target\release\winder.exe`), `-Build`, `-Out` (기본 `%TEMP%\winder-folder-<UTC 시각>.csv`, 있으면 덧붙임), `-PauseMs` (기본 1000), `-KeepFiles`, `-CheckFixtures`
- 출력: 시나리오별 지표 표 (중앙값 · 최소 · 최대) + 판정 줄. CSV 열 설명 = `Get-Help tools/measure-folder.ps1 -Detailed`
- 종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 빌드 실패 · 시험 파일 생성 실패 · 측정 줄 없음 · 판정 열 없음)
- 스크립트 없이 1회만 잴 때 = `target\release\winder.exe --measure-folder <경로> --measure-scenario <이름>` (CSV 기본 `%LOCALAPPDATA%\Winder\verify\folder-runs.csv`)

## 칼럼뷰 측정 (U4)

`tools/measure-folder.ps1` 의 칼럼뷰 시나리오 6개 (매개변수 · 출력 · 종료 코드는 폴더 측정 (U2) 과 같음, 시험 파일 = `%TEMP%\winder-measure\` 약 400 MB, 끝나면 삭제):

```powershell
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario column,column-large,column-deep -Runs 10"
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario column-preview,column-watch -Runs 5"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario column-idle -IdleSeconds 60
```

| 시나리오 | 앱이 하는 일 | 판정 (release, 중앙값) |
| --- | --- | --- |
| `column` | 칼럼뷰 전환 → 하위 폴더 선택 → ↓ 20회 · 키 반복 50회 → 자세히 → 다시 칼럼뷰 | 다음 열 그리기 `next_col_painted_ms` ≤ 200, 첫 전환 `switch_painted_ms` ≤ 300, 두 번째 전환 `switch2_painted_ms` ≤ 200 (NFR-05 · 03) |
| `column-large` | 1만 파일 폴더 열 → 그 열 끝까지 | 첫 항목 `col_first_painted_ms` ≤ 200, 전체 열거 `col_enum_done_ms` ≤ 1000 (NFR-02) |
| `column-deep` | 깊이 12 경로로 주소 이동 | 대상 열 첫 항목 `deep_target_painted_ms` ≤ 200 |
| `column-preview` | 100 MB txt · pdf · png 미리보기, 로딩 중 취소 1회, 기본 보기 선택 미리보기 | 기록만 (대리 프로세스 메모리 포함) |
| `column-watch` | 1만 파일 열을 연 채 스크립트가 초당 20개 · 30초 파일 생성 | 반영 `watch_settled_ms` ≤ 2000, 놓친 변경 `watch_missed` 0 (NFR-03, AC-16-4) |
| `column-idle` | 깊은 경로 + 1만 파일 열 + 이미지 미리보기 → 유휴 | `idle_pws_mb` ≤ 100 (NFR-04) |
| 모든 칼럼뷰 시나리오 | - | `ui_max_ms` · `probe_max_ms` 최대 ≤ 50 (NFR-03) |

- `-PdfPath <파일>`: 스크립트가 만든 PDF 를 미리보기 처리기가 거부할 때 실제 PDF 사용 (복사본으로 측정)
- CSV 칼럼뷰 열 설명 = `Get-Help tools/measure-folder.ps1 -Detailed`

## 분할 측정 (U5)

`tools/measure-folder.ps1` 의 분할 시나리오 4개 (시험 폴더 = `files-1000`, 매개변수 · 출력 · 종료 코드는 폴더 측정과 같음):

```powershell
pwsh -NoProfile -Command "& ./tools/measure-folder.ps1 -Scenario split,split-drag -Runs 10"
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario split-idle -IdleSeconds 60
cargo build -p winder-app
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario split-fault -Runs 5
```

| 시나리오 | 앱이 하는 일 | 판정 (release) |
| --- | --- | --- |
| `split` | 2 좌우 → 4 → 2 상하 → 3 → 1 → 4 → pane 2 · 3 · 4 · 1 활성 | 전환 첫 프레임 `layout_painted_max_ms` ≤ 100, 새 pane 첫 항목 `pane_first_item_max_ms` ≤ 300, `ui_max_ms` ≤ 50 (NFR-03, AC-17-1) |
| `split-drag` | 4분할 → 경계 끌기 60번 (16 ms 간격) | `ui_max_ms` ≤ 50 |
| `split-idle` | 4분할 (pane 마다 1천 파일 자세히 보기) → 유휴 | `idle_pws_mb` ≤ 150 (NFR-04) |
| `split-fault` | debug exe (`-FaultExe`, 기본 `target\debug\winder.exe`): pane 4 칼럼뷰 열 다시 읽기를 멈춘 채 다른 pane 조작 | `ui_max_ms` ≤ 50 (NFR-06 pane 격리, debug 값) |

## 탭 측정

같은 `tools/measure-folder.ps1` 의 탭 시나리오 2개:

```powershell
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario tabs -Runs 10
pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario tabs-idle -IdleSeconds 60
```

| 시나리오 | 앱이 하는 일 | 판정 (release) |
| --- | --- | --- |
| `tabs` | 1만 항목 폴더에서 새 탭 → 상위 폴더 → 두 탭 오가기 10번 (0.5 초 간격) | `pane_first_item_ms` 중앙값 ≤ 100, `ui_max_ms` ≤ 50 |
| `tabs-idle` | 1천 항목 폴더 탭 8개 → 유휴 | `idle_pws_mb` ≤ 100 (NFR-04) |

## 파일 조작 측정 (U3)

```powershell
pwsh -NoProfile -File tools/measure-ops.ps1 -CheckFixtures                       # 작은 시험 파일 생성 · 삭제 + 필요한 디스크 여유 표시 (exe 실행 없음)
pwsh -NoProfile -File tools/measure-ops.ps1 -Build                               # release 빌드 후 시나리오 전체
pwsh -NoProfile -Command "& ./tools/measure-ops.ps1 -Scenario clipboard,drag -Runs 10"
pwsh -NoProfile -File tools/measure-ops.ps1 -Scenario closewait -Via paste -Runs 3
```

- 시험 파일을 `%TEMP%\winder-measure\ops\` 에 만들고 끝나면 지움 (`-KeepFiles` = 남김). 전체 시나리오에 디스크 여유 약 10.2GB 필요 (원본 약 1.1GB + `concurrent` 복사 8GB + 여유 1GB), 모자라면 아무것도 만들지 않고 종료 코드 2
- 실제 파일 조작이라 Winder 복사 · 이동이 Windows 셸 실행 취소 기록에 남음. `clipboard` 시나리오는 시스템 클립보드를 바꿈 (실행 전 텍스트만 끝난 뒤 되돌림)
- 매회 `winder.exe --measure-ops <이름> --measure-src <폴더> [--measure-dst <폴더>] [--measure-via button|paste] --measure-out <csv>` 를 새 프로세스로 실행. 앱이 시나리오를 마치면 CSV 1줄을 쓰고 스스로 종료 (실패 · 시간 초과 = 줄 없음)

| 시나리오 | 앱이 하는 일 | 판정 (release, 처음 `-WarmupRuns` 회 제외) |
| --- | --- | --- |
| `clipboard` | 1KB 파일 1만 개 전체 선택 → 명령 모음 잘라내기 10회 · 복사 10회 | `clip_set_ms` · `clip_notify_ms` 최대 ≤ 50 (NFR-03) |
| `longcopy` | 원본 (1GB 파일 · 1만 파일 · 1만 항목 zip) 전체 → 대상 복사 1건, `-Via` 경로별 (`button` · `paste`) | 조작 시간 · 탐색기 비교 복사 시간은 기록만 |
| `concurrent` | 1GB 파일 → `op-1` ~ `op-8` 복사 8건 동시 | `op_threads_after` = 0 (NFR-03) |
| `drag` | 대상 `d1\d2\d3` 로 이동 → 파일 10개를 breadcrumb 구간 위로 끌다가 `d1` 에 놓기 | 공통 판정만 |
| `closewait` | 복사 진행 중 창 닫기 (Ctrl+W) → 작업이 끝날 때 기록 → 종료 | 종료 시각 - 마지막 작업 끝 ≤ 2000ms (NFR-04 · 07) |
| 모든 시나리오 | 측정 구간의 UI 스레드 단일 작업 최대 · 응답 확인 최장 무응답 | `ui_max_ms` · `probe_max_ms` 최대 ≤ 50 (NFR-03) |

- 매개변수: `-Scenario` (기본 전체), `-Via` (기본 `button`, `paste` 둘 다), `-Runs` (기본 10), `-WarmupRuns` (기본 1), `-Exe` (기본 `target\release\winder.exe`), `-Build`, `-Out` (기본 `%TEMP%\winder-ops-<UTC 시각>.csv`, 있으면 덧붙임, 스크립트 기록 = 같은 이름 `-runs.csv`), `-PauseMs` (기본 1000), `-SkipExplorerCompare`, `-KeepFiles`, `-CheckFixtures`
- 종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (디스크 여유 부족 · exe 없음 · 시험 파일 생성 실패 · 측정 줄 없음 · 판정 열 없음 · 시간 초과). CSV 열 설명 = `Get-Help tools/measure-ops.ps1 -Detailed`
- 스크립트 없이 1회만 잴 때 = `target\release\winder.exe --measure-ops concurrent --measure-src <폴더> --measure-dst <폴더>` (CSV 기본 `%LOCALAPPDATA%\Winder\verify\ops-runs.csv`, `concurrent` 는 `<대상>\op-1` ~ `op-8` 을 미리 만들어 둘 것)

## debug 검증 실행기

debug 빌드에만 있는 기술 검증 (TV-01 ~ 08) 실행기입니다. 결과는 배너로 알리고 `%LOCALAPPDATA%\Winder\verify\verification-log.md` 에 덧붙입니다.

```powershell
cargo run -p winder-app -- --verify safe            # TV-01 · 03 · 04 · 05 · 08
cargo run -p winder-app -- --verify all             # 전체 (TV-02 는 Ctrl+N 부분만, TV-06 · 07 은 건너뜀 기록)
cargo run -p winder-app -- --verify "TV-01,TV-05"   # 목록 (tv01 · 1 형식도 받음)
```

- PowerShell 에서 쉼표 목록은 따옴표로 감쌀 것 (감싸지 않으면 인수가 나뉨)
- `--verify` = 첫 프레임 뒤 항목을 차례로 실행하고 창을 닫음. 명령 모음 "검증" 메뉴 = 항목 1개를 직접 시작 (+ "시험용 팔레트" 전환)
- `--measure-startup` · `--measure-folder` 와 함께 주면 자동 검증은 실행하지 않음 (측정이 우선)

| TV | `--verify` 자동 실행 | 검증 메뉴에서 직접 시작할 때만 |
| --- | --- | --- |
| TV-01 다크 모드 라이트 일관 · 제목 표시줄 | 설정 읽기 · 주 창 DWM 속성 | - |
| TV-02 실행 단축키 · 새 창 | (U2) Ctrl+N 부분: 새 창 명령 3회 → 새 프로세스 3개 · 같은 위치 · 1개 강제 종료 뒤 나머지 응답 → 시험 창 닫기 (새 창이 잠깐 보임) | Ctrl+N 부분 + 실행 단축키 부분: 실제 Run 값 켜기 · 끄기, 전역 단축키 등록, `SendInput` 합성 키 입력 3회, 새 창 3개 |
| TV-03 기본 보기 · 메뉴 · 콜백 패닉 격리 | 이동, 메뉴 만들기 (화면에 띄우지 않음), 콜백 의도적 패닉. (U2) 새 COM 콜백 · 연동 경계 11곳 의도적 패닉 (`%TEMP%` 시험 폴더, `C:\Windows` 아래 폴더로 이동 (읽기만), 기본 보기에 키 메시지 게시, 키보드식 메뉴 열고 닫기, 시험 폴더 삭제 알림, 검색 1회). (U3) 클립보드 변경 알림 · breadcrumb 드롭 대상 (들어옴 · 떠남, 놓기 없음) · 칼럼뷰 메뉴 경계 의도적 패닉 (시스템 클립보드 · 파일 변경 없음). (U4) 미리보기 오류 주입 (패닉 · COM 오류 · 응답 없음 3회, `%TEMP%` 시험 .txt 10개, 약 30초) | - |
| TV-04 콜드 스타트 · 메모리 | 새 프로세스 `--measure-startup` 10회 (창이 잠깐 보임), 이 창 1분 유휴 메모리 | - |
| TV-05 칼럼뷰 대용량 | 임시 폴더 1천 · 1만 파일을 칼럼뷰 열 1개로 열고 열 이동 명령 (PageDown · End · Home · ↓) 동안 UI 응답 판정 (시스템 입력 아님) | - |
| TV-08 분할 보기 | 레이아웃 5종 전환 · pane 마다 첫 항목, Alt+숫자 · Ctrl+F6 활성 pane, pane 4 칼럼뷰 열 다시 읽기 멈춤 주입 중 다른 pane 조작 (NFR-06). 끝나면 1분할 | - |
| TV-06 휴지통 삭제 · 복원 | 건너뜀 | 전부: 실제 휴지통 삭제 · 복원, 셸 실행 취소 기록. (U3) Winder 복사 중 진행 알림 의도적 패닉 (복사는 끝까지 · 실행 취소 기록에 남음) |
| TV-07 응답 없는 경로 | 건너뜀 | 전부: 응답 없는 네트워크 경로 (TEST-NET `\\192.0.2.x`) 해석 · 이동 · 메뉴. (U2) 해석 중 기본 보기 안 이동 · 응답 없는 이동 뒤 다른 폴더 이동 4회 (교체 보기 강제 해제 · 메모리). 약 5분 (최대 약 8분) 동안 SMB 연결 시도 (PC 가 버벅일 수 있음), 실행 중 창 조작 금지. (U3) 응답 없는 네트워크 경로로 Winder 복사 중 같은 창 이동 · 다른 복사 · 새 창 3개 (조작 스레드가 막혀도 응답 유지) |

- 사용자 환경을 바꾸거나 (휴지통, 실제 Run 값), 전역 단축키 · 합성 키 입력을 쓰거나, 네트워크 경로를 기다리는 시험은 자동 실행에서 빠짐
- 표시 옵션 쓰기 왕복 (Windows 전역 설정을 잠시 바꾸고 원래 값으로 복원) 은 검증 메뉴가 아니라 무시된 시험: `cargo test -p winder-shell --test display -- --ignored`
- TV-02 는 실행 단축키가 이미 켜져 있으면 사용자 설정 보호를 위해 시험하지 않음 (`--hotkey-off` 로 끈 뒤 다시 실행). 끝나면 끄고 Run 값 · 백업 · 상주 프로세스가 시작 전과 같은지 확인
- 판정 = 통과 · 실패 · 확인 필요 (눈으로 볼 항목이 남은 경우, 확인 목록을 보고서에 기록)

## 실행 단축키

전역 단축키를 누르면 Winder 새 창 (새 프로세스) 이 열립니다. 기존 창을 활성화하지 않습니다.

| 항목 | 내용 |
| --- | --- |
| 기본 조합 | Ctrl+Alt+E (Ctrl · Alt · Shift 중 2개 이상 + 문자 · 숫자 · F1 ~ F24, Win 키 조합 불가) |
| 상주 프로세스 | 같은 exe 를 `--hotkey-agent` 로 실행한 프로세스, 사용자 세션당 1개, 보이는 창 없음, `RegisterHotKey` 만 사용 (키보드 훅 없음) |
| 자동 시작 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 의 `Winder` 값 = `"<winder.exe 전체 경로>" --hotkey-agent` |
| 켜기 전 값 | 켜기 직전 `Winder` 값 상태를 `HKCU\Software\Winder` 의 `HotkeyBackup` 에 보관, 끄기 때 그 상태로 되돌림 |
| 켜는 방법 | 설정 창 [일반] "실행 단축키 사용" (U6). debug 검증 메뉴 TV-02 는 잠깐 켰다가 끔 |

Run 값에는 exe 의 절대 경로가 들어갑니다. 켜 둔 채 exe 를 옮기거나 지우면 로그온 때 상주 프로세스가 뜨지 않고, 옮긴 exe 를 실행하면 "실행 단축키가 다른 위치의 Winder 에 연결되어 있습니다" 배너가 나옵니다 (자동 수정 없음).

### 끄기: `--hotkey-off` (exe 를 옮기거나 지우기 전에)

```powershell
winder.exe --hotkey-off
```

- 창 없이 상주 프로세스 종료 (단축키 해제) → Run 의 `Winder` 값을 켜기 전 상태로 복원 (없었으면 삭제) → 백업 삭제 후 종료
- 다른 프로그램이 `Winder` 값을 바꿔 둔 경우 그 값은 건드리지 않고 백업만 삭제
- 결과: 종료 코드 0 (성공) · 3 (실패), 로그에 `--hotkey-off: 실행 단축키를 껐습니다 (상태: ...)` 1줄. debug 빌드는 콘솔에도 출력
- 다른 위치에 있는 `winder.exe` 로 실행해도 됨 (Run 값이 가리키는 파일 이름이 `winder.exe` 면 Winder 값으로 보고 되돌림)

### exe 없이 되돌리기

exe 를 이미 지웠다면 아래 순서로 직접 되돌립니다.

1. 자동 시작 값 삭제

   ```powershell
   reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Winder /f
   ```

2. 실행 중인 상주 프로세스 종료 (명령줄에 `--hotkey-agent` 가 있는 `winder.exe` 만)

   ```powershell
   Get-CimInstance Win32_Process -Filter "Name = 'winder.exe'" |
     Where-Object { $_.CommandLine -like '*--hotkey-agent*' } |
     ForEach-Object { taskkill /PID $_.ProcessId /F }
   ```

   - 열린 Winder 창이 없다면 `taskkill /IM winder.exe /F` 도 가능 (모든 Winder 프로세스 종료)
   - 로그아웃 · 재부팅으로도 끝남 (Run 값을 지웠으므로 다시 시작하지 않음)

3. (원할 때) Winder 설정 · 로그 삭제

   ```powershell
   reg delete "HKCU\Software\Winder" /f
   Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Winder"
   ```

- 직접 삭제는 켜기 전 상태를 복원하지 않음. 켜기 전에 다른 프로그램이 같은 이름 `Winder` 의 Run 값을 쓰고 있었다면 (드문 경우) 그 값은 `HotkeyBackup` 에만 남아 있으므로, 가능하면 `--hotkey-off` 사용

## 저장소 구조

| 경로 | 내용 |
| --- | --- |
| `crates/winder-core` | 순수 로직 (Windows 의존 · `unsafe` 없음): 상태 · 명령 · 작업 모델, 주소 입력 분류 · 자동 완성 범위, 이동 기록, 보기 상태, 이름 필터, 검색 단계, 단축키 표, 문자열 표, 실행 단축키 엔진, 로그 형식, 팔레트, 파일 조작 판정 (단추 활성 · 이름 검사 · 드롭 허용 · 실행 취소 경로) |
| `crates/winder-shell` | Win32 · COM 연동 (`unsafe` 격리): 오류 경계, Logger, TaskRunner, 경로 해석 · 하위 폴더 · 드라이브 종류, 색인 검색 준비, 이름 검색 (`scan.rs`), 표시 옵션, 새 창 실행, 레지스트리, 상주 프로세스, 휴지통, 메뉴, 파일 조작 (`IFileOperation`) · 클립보드 · 드래그 · 드롭 · 프로세스 참조, 자동 업데이트 (`updater.rs`), Win+E (`win_e.rs`) |
| `crates/winder-ui` | 창 · 렌더: 주 창, pane 머리 줄 (이동 버튼 · 주소창 · 검색창), 명령 모음, 기본 보기 · 폴더 트리 호스트, 키 처리, 위치 감시, 칼럼뷰 (Direct2D · 작업 스레드 그래픽 장치 준비 · 열 폴더 감시), 미리보기 · 세부 정보 창, 명령 모음 파일 단추 · 셸 실행 취소 명령 |
| `crates/winder-app` | 진입점 `winder.exe`: 시작 순서, 명령줄, 시작 측정 · 폴더 측정 · 파일 조작 측정, debug 검증 실행기, 매니페스트 |
| `tools/` | `check.ps1` (검사), `measure-startup.ps1` (시작 시간 측정), `measure-folder.ps1` (폴더 측정), `measure-ops.ps1` (파일 조작 측정), `make-icon.ps1` (아이콘), `publish-public.ps1` (공개 저장소 게시) |
| `installer/` · `.github/workflows/` | 설치 파일 스크립트 (`winder.iss`), CI (`ci.yml`) · 릴리스 빌드 (`release.yml`) |
| `aidlc-docs/` | 설계 · 계획 문서 (AI-DLC). crate 별 요약 = `aidlc-docs/construction/foundation/code/` (U1), `aidlc-docs/construction/navigation/code/` (U2), `aidlc-docs/construction/file-operations/code/` (U3) |
| `spikes/` | Phase S 기술 검증 스파이크 (일회용, workspace 밖) |
