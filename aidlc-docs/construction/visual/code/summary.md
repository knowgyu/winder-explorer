# U8 visual - Code 요약

| 파일 | 변경 |
| --- | --- |
| `tools/make-icon.ps1` (신규) | 앱 아이콘 .ico 생성 (BR-U8-01) |
| `crates/winder-app/res/winder.ico` (신규) | 생성된 아이콘 |
| `crates/winder-app/build.rs` | .ico → .res 를 직접 만들어 링커에 넘김 (rc.exe · 추가 crate 불필요, BR-U8-02). Q6-A 로 승인된 crate 추가는 쓰지 않음 |
| `crates/winder-ui/src/win/mod.rs` | `set_app_icon` (제목 표시줄 · 작업 표시줄 아이콘), `font_face_is` (아이콘 글꼴 설치 확인) |
| `crates/winder-ui/src/win/icon_button.rs` (신규) | 공통 아이콘 단추 그리기 · 마우스 올림 추적 (BR-U8-05 ~ 07) |
| `crates/winder-ui/src/win/toolbar.rs` | 모든 단추를 자체 그리기로, 메뉴 단추 아이콘 · 화살표, 바탕 = `surface` (BR-U8-06 · 08) |
| `crates/winder-ui/src/win/nav_buttons.rs` | 공통 아이콘 단추 사용 |
| `crates/winder-ui/src/layout.rs` | 메뉴 단추 폭 (96, 44) DIP |
| `crates/winder-core/src/theme.rs` | `tokens`, 팔레트 4색 추가 (BR-U8-03 · 04) |
| `crates/winder-core/tests/theme.rs` | 팔레트 12색 확인 |

## 확인
- `tools/check.ps1` 통과
- exe 아이콘 추출 확인, 창 아이콘 (`WM_GETICON` 큰 · 작은) 확인
- 창 캡처로 명령 모음 · 이동 단추 모양 확인 (1280 x 760, 좁은 폭 모드에서 메뉴 글자 생략)
- 수정 중 결함 1건: 아이콘 글꼴 캐시를 빌린 채 화살표 글꼴을 다시 찾아 패닉 → 빌림을 풀고 부르도록 수정
