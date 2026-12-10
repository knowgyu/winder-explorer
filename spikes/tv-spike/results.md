# tv-spike 결과 기록 (Phase S)

- 일회용 기술 검증 스파이크의 결과 원본. 본 코드 (`crates/`) 에서 참조하지 않음
- 계획: `aidlc-docs/construction/plans/foundation-code-generation-plan.md` 3절 (S1 ~ S7)
- 종합 · 판정은 S7 의 `aidlc-docs/construction/foundation/spike-report.md` 에서 정리
- 아래 절은 프로그램이 실행할 때마다 끝에 덧붙임 (최신이 아래). 화면 캡처 · 실행 로그 원본은 `results/` (git 제외)

## S1 골격 - 2026-12-07T11:58:28.872Z (debug, pid 18980)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 관찰 |
| 프로세스 생성 → main | 18.3 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 22.9 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 148.3 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (WM_PAINT + DwmFlush) | 192.2 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 (폴링) | 221.6 ms | 관찰 |
| 프로세스 생성 → 보기 항목 표시 (ready, 폴링) | 221.6 ms | 관찰 |
| PrivateWorkingSetSize | 6.6 MB | 관찰 |
| PrivateUsage (커밋) | 10.0 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-debug.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값). ready 는 10ms 타이머 폴링 (해상도 약 16ms)

## S1 골격 - 2026-12-07T11:59:36.705Z (release, pid 32328)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 관찰 |
| 프로세스 생성 → main | 19.1 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 23.1 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 87.5 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (WM_PAINT + DwmFlush) | 128.7 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 (폴링) | 154.5 ms | 관찰 |
| 프로세스 생성 → 보기 항목 표시 (ready, 폴링) | 154.5 ms | 관찰 |
| PrivateWorkingSetSize | 6.6 MB | 관찰 |
| PrivateUsage (커밋) | 10.0 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-release.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값). ready 는 10ms 타이머 폴링 (해상도 약 16ms)

## S2 TV-02 Win+E (status) - 2026-12-07T12:01:52.666Z (debug, pid 36608)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 현재 HKCU: 키 (CLSID / shell / opennewwindow / command) | 없음 / 없음 / 없음 / 없음 | 관찰 |
| 현재 HKCU: command (기본값) | (없음) | 관찰 |
| 현재 HKCU: command DelegateExecute | (없음) | 관찰 |
| 현재 HKCU: 스파이크를 가리킴 | false | 관찰 |
| HKLM 참고: command (기본값) | (없음) | 관찰 |
| HKLM 참고: command DelegateExecute | {52205fd8-5dfb-447d-801a-d0b52f2e83e1} | 관찰 |
| 백업 파일 (results/wine-backup.txt) | 없음 | 관찰 |

## S2 TV-02 Win+E (status) - 2026-12-07T12:35:16.651Z (debug, pid 12152)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 현재 HKCU: 키 (CLSID / shell / opennewwindow / command) | 없음 / 없음 / 없음 / 없음 | 관찰 |
| 현재 HKCU: command (기본값) | (없음) | 관찰 |
| 현재 HKCU: command DelegateExecute | (없음) | 관찰 |
| 현재 HKCU: 스파이크를 가리킴 | false | 관찰 |
| HKLM 참고: command (기본값) | (없음) | 관찰 |
| HKLM 참고: command DelegateExecute | {52205fd8-5dfb-447d-801a-d0b52f2e83e1} (REG_SZ) | 관찰 |
| 백업 파일 (results/wine-backup.txt) | 없음 | 관찰 |

## S1 골격 - 2026-12-07T12:41:45.634Z (debug, pid 7224)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 103 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 관찰 |
| 프로세스 생성 → main | 21.6 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 25.8 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 104.4 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 133.7 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 104.8 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 179.6 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 180.6 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 1.01 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 180.6 ms | 관찰 |
| PrivateWorkingSetSize | 6.5 MB | 관찰 |
| PrivateUsage (커밋) | 9.8 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-debug.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S1 골격 - 2026-12-07T12:41:47.482Z (debug, pid 14284)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 지연 (첫 프레임 후 보기 · 트리 생성) | 관찰 |
| 프로세스 생성 → main | 17.8 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 22.4 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 151.0 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 58.3 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 153.2 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 166.6 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 166.8 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 0.26 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 166.8 ms | 관찰 |
| PrivateWorkingSetSize | 6.6 MB | 관찰 |
| PrivateUsage (커밋) | 10.1 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-debug.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S1 골격 - 2026-12-07T12:41:49.383Z (release, pid 5244)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 관찰 |
| 프로세스 생성 → main | 27.4 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 32.4 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 91.1 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 128.8 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 91.5 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 136.1 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 136.2 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 0.17 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 136.2 ms | 관찰 |
| PrivateWorkingSetSize | 6.6 MB | 관찰 |
| PrivateUsage (커밋) | 9.9 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-release.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S1 골격 - 2026-12-07T12:41:51.214Z (release, pid 7344)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 생성 순서 | 지연 (첫 프레임 후 보기 · 트리 생성) | 관찰 |
| 프로세스 생성 → main | 16.5 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 20.9 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 128.4 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 66.0 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 128.9 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 181.8 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 182.7 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 0.91 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 182.7 ms | 관찰 |
| PrivateWorkingSetSize | 6.7 MB | 관찰 |
| PrivateUsage (커밋) | 10.2 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-release.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3 (windows-core 직접 의존성 승인 후)
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S1 골격 - 2026-12-07T12:42:30.107Z (debug, pid 24864)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 키보드 포커스 창 클래스 (기록 시점) | DirectUIHWND | 관찰 |
| 생성 순서 | 지연 (첫 프레임 후 보기 · 트리 생성) | 관찰 |
| 프로세스 생성 → main | 16.9 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 21.5 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 141.4 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 58.8 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 141.8 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 154.6 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 154.8 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 0.15 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 154.8 ms | 관찰 |
| PrivateWorkingSetSize | 6.5 MB | 관찰 |
| PrivateUsage (커밋) | 10.0 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-debug.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S1 골격 - 2026-12-07T12:42:32.005Z (release, pid 35536)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 매니페스트 포함 (RT_MANIFEST #1) | 1506 bytes | 통과 |
| 매니페스트: asInvoker | true | 통과 |
| 매니페스트: PerMonitorV2 | true | 통과 |
| 매니페스트: Common Controls 6.0 | true | 통과 |
| 매니페스트: supportedOS Windows 10/11 | true | 통과 |
| 매니페스트: activeCodePage 없음 | true | 통과 |
| DPI 인식 = PerMonitorV2 (스레드 컨텍스트) | true | 통과 |
| 창 DPI | 144 | 관찰 |
| comctl32 v6 로드 (경로에 _6.0.) | amd64_microsoft.windows.common-controls_6595b64144ccf1df_6.0.26100.9818_none_3e071914e3359bdd\comctl32.dll | 통과 |
| DependentLoadFlags (exe load config) | 0x0800 | 통과 |
| 로드된 모듈 수 | 102 | 관찰 |
| VCRUNTIME140.dll 로드 (정적 CRT 참고, 판정은 dumpbin) | false | 관찰 |
| Windows 폴더 밖 모듈 (타사 셸 확장 등) | 2 | 관찰 |
| Windows 앱 모드 (AppsUseLightTheme) | 다크 | 관찰 |
| 투명 효과 (EnableTransparency) | 꺼짐 | 관찰 |
| 제목 표시줄 강조색 (DWM ColorPrevalence) | 켜짐 (활성 제목 표시줄 = 강조색) | 관찰 |
| 고대비 | false | 관찰 |
| Mica 설정 (DWMWA_SYSTEMBACKDROP_TYPE = MAINWINDOW) | 성공 | 통과 |
| 라이트 제목 표시줄 (USE_IMMERSIVE_DARK_MODE = FALSE) | 성공 | 통과 |
| 시험 메뉴 항목 수 | 4 | 통과 |
| 기본 보기 (IExplorerBrowser) 이동 위치 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} | 통과 |
| 기본 보기 항목 수 (내 PC) | 1 | 통과 |
| 폴더 트리 (INameSpaceTreeControl) 루트 | 1개 (내 PC) | 통과 |
| 폴더 트리 루트 하위 항목 수 (펼침) | 1 | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수) | 0 | 관찰 |
| 키보드 포커스 창 클래스 (기록 시점) | DirectUIHWND | 관찰 |
| 생성 순서 | 설계 순서 (보기 · 트리 생성 후 첫 프레임) | 관찰 |
| 프로세스 생성 → main | 19.9 ms | 관찰 |
| 프로세스 생성 → 창 생성 | 24.1 ms | 관찰 |
| 프로세스 생성 → 보기 · 트리 생성 완료 | 85.8 ms | 관찰 |
| 프로세스 생성 → 첫 프레임 (부모 첫 WM_PAINT + DwmFlush, NFR-01 정의) | 112.5 ms | 관찰 |
| 프로세스 생성 → 보기 생성 확인 | 86.2 ms | 관찰 |
| 프로세스 생성 → 항목 0개 마지막 확인 | 146.8 ms | 관찰 |
| 프로세스 생성 → 항목 처음 확인 (ready, 모델 기준) | 147.7 ms | 관찰 |
| ready 감지 구간 폭 (마지막 0개 확인 → 처음 확인) | 0.90 ms | 관찰 |
| 프로세스 생성 → 항목이 화면에 나올 수 있는 시각 (max(ready, 첫 프레임)) | 147.7 ms | 관찰 |
| PrivateWorkingSetSize | 6.7 MB | 관찰 |
| PrivateUsage (커밋) | 10.1 MB | 관찰 |
| 창 캡처 (results/, git 제외) | s1-release.bmp | 관찰 |

- Windows 폴더 밖 모듈: CoreSyncExtension\CoreSync_x64.dll
- Windows 폴더 밖 모듈: 26.212.1029.0006\FileSyncShell64.dll
- 트리 하위 항목 (앞 8개): 로컬 디스크 (C:)
- 트리 선택 → 보기 이동 연결과 COM 이벤트는 S3
- 시간은 1회 측정 참고값. 판정은 S4 (release, 10회 중앙값)
- ready = IFolderView::ItemCount > 0 을 처음 본 시각. 보기 · 트리 생성 직후 1회 + 메시지 처리마다 + 10ms 타이머로 확인하므로 실제 시각은 [마지막 0개 확인, ready] 구간 안. 탐색 완료 이벤트 (BR-F-02) 와는 같은 값이 아님 (S3 에서 이벤트 시각 추가)
- 첫 프레임은 승인된 NFR-01 정의 (부모 창 첫 WM_PAINT). 이 시점에는 트리 · 보기 자식 창이 아직 그려지기 전 (리뷰 MEAS-1, S4 · S7 에서 정의 재검토)

## S2 TV-02 Win+E (check 사전 시험: Win+E 아닌 직접 실행 창) - 2026-12-07T12:42:58.395Z (release, pid 29760)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 실행 중인 스파이크 프로세스 수 (이 exe, 자신 제외) | 3 | 통과 |
| pid 24848 | 생성 2026-12-07T12:42:53.725Z / release cmd="<spike>\target\release\tv-spike.exe"  | 관찰 |
| pid 18256 | 생성 2026-12-07T12:42:54.038Z / release cmd="<spike>\target\release\tv-spike.exe"  | 관찰 |
| pid 19572 | 생성 2026-12-07T12:42:54.364Z / release cmd="<spike>\target\release\tv-spike.exe"  | 관찰 |
| 강제 종료 (가장 최근 pid 19572) | true | 통과 |
| 강제 종료 1.5초 뒤 나머지 프로세스 유지 | 2 / 2 | 통과 |
| 나머지 정상 종료 (WM_CLOSE, 10초 안) | 2 / 2 | 통과 |

- 기대값: Win+E 3회 → 서로 다른 프로세스 3개 (NFR-07)

## S2 TV-02 Win+E (on) - 2026-12-07T12:49:16.599Z (release, pid 16288)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 켜기 전 HKCU: 키 (CLSID / shell / opennewwindow / command) | 없음 / 없음 / 없음 / 없음 | 관찰 |
| 켜기 전 HKCU: command (기본값) | (없음) | 관찰 |
| 켜기 전 HKCU: command DelegateExecute | (없음) | 관찰 |
| HKLM 참고: command (기본값) | (없음) | 관찰 |
| HKLM 참고: command DelegateExecute | {52205fd8-5dfb-447d-801a-d0b52f2e83e1} (REG_SZ) | 관찰 |
| 백업 파일 쓰기 (디스크 반영) + 재확인 | results/wine-backup.txt | 통과 |
| HKCU 쓰기 + 재확인 | "<spike>\target\release\tv-spike.exe" (REG_SZ) | 통과 |
| 셸 알림 (SHChangeNotify SHCNE_ASSOCCHANGED) | 보냄 | 관찰 |

- 이 상태에서 Win+E 를 누르면 스파이크가 새 프로세스로 떠야 함 (run-log 의 start 줄로 확인)

## S2 TV-02 Win+E (check) - 2026-12-07T12:58:50.791Z (release, pid 12920)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 실행 중인 스파이크 프로세스 수 (이 exe, 자신 제외) | 0 | 실패 |

- 기대값: Win+E 3회 → 서로 다른 프로세스 3개 (NFR-07)
- 프로세스가 없어 강제 종료 시험 생략. Win+E 가 기본 탐색기를 열었다면 연결 실패

## S2 TV-02 Win+E (수동 기록: 진단 시험) - 2026-12-07T12:59:09Z (release, PowerShell 스크립트)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| Win+E 대기 4분 (12:49:17 ~ 12:53:17, opennewwindow 재정의 상태) | 스파이크 실행 0, 새 탐색기 창 0 (눌렀다면 탐색기 창이 늘었어야 하므로 입력 없음으로 판단) | 관찰 |
| 합성 Win+E 1회 (keybd_event LWin+E), opennewwindow 재정의 상태 | 일반 탐색기 창 열림 ("홈 - 파일 탐색기"), 스파이크 0 | 실패 |
| 같은 동사 직접 실행 (Shell.Application.ShellExecute "shell:::{52205fd8-...}", 동사 opennewwindow) | 스파이크 실행 1, 명령줄 = "<spike>\target\release\tv-spike.exe" (인자 없음) | 통과 |
| explorer.exe 재시작 후 합성 Win+E 1회 | 일반 탐색기 창, 스파이크 0 | 실패 |
| open 동사도 재정의 (HKCU ...\shell\open\command, 실험 후 삭제) 후 합성 Win+E 1회 | 일반 탐색기 창, 스파이크 0 | 실패 |
| open + opennewwindow 재정의 + explorer.exe 재시작 후 합성 Win+E 1회 | 일반 탐색기 창, 스파이크 0 | 실패 |
| HKLM 의 {52205fd8} 동사 | open, OpenNewWindow (둘 다 DelegateExecute = {52205fd8-...}) | 관찰 |

- 결론: 이 PC (Windows 11 build 26300) 의 Win+E 는 {52205fd8} 의 셸 동사 (opennewwindow, open) 를 거치지 않음. HKCU 동사 재정의는 동사를 직접 실행하는 경로에만 적용됨
- 실험용 open 키는 삭제 확인. 시험 중 explorer.exe 2회 재시작 (진행 중 파일 작업 창 없음 확인 후)
- NFR-07 (창마다 별도 프로세스, 1개 강제 종료 시 나머지 유지) 은 Win+E 로는 확인 불가. 직접 실행 창 3개로 한 check-dry 결과 (통과) 를 참고 근거로 둠
- 계획 영향: TV-02 실패 → Win+E 연결 방식 대안 조사 후 S7 재합의 (FR-13 · FR-14, BR-F-40 ~ 46, NFR-14 검증 방법)

## S2 TV-02 Win+E (off) - 2026-12-07T12:59:12.243Z (release, pid 9432)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 끄기 전 HKCU: 키 (CLSID / shell / opennewwindow / command) | 있음 / 있음 / 있음 / 있음 | 관찰 |
| 끄기 전 HKCU: command (기본값) | "<spike>\target\release\tv-spike.exe" (REG_SZ) | 관찰 |
| 끄기 전 HKCU: command DelegateExecute | "" (빈 문자열, REG_SZ) | 관찰 |
| 셸 알림 (SHChangeNotify SHCNE_ASSOCCHANGED) | 보냄 | 관찰 |
| 원복 후 HKCU: 키 (CLSID / shell / opennewwindow / command) | 없음 / 없음 / 없음 / 없음 | 관찰 |
| 원복 후 HKCU: command (기본값) | (없음) | 관찰 |
| 원복 후 HKCU: command DelegateExecute | (없음) | 관찰 |
| 원복 후 상태 = 켜기 전 상태 (키 존재 + 두 값의 형식 · 바이트) | true | 통과 |

- 백업 파일 삭제. 이제 Win+E 는 기본 탐색기를 열어야 함 (사용자 확인)

## S2 TV-02 Win+E (status) - 2026-12-07T12:59:37.509Z (release, pid 2844)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 현재 HKCU: 키 (CLSID / shell / opennewwindow / command) | 없음 / 없음 / 없음 / 없음 | 관찰 |
| 현재 HKCU: command (기본값) | (없음) | 관찰 |
| 현재 HKCU: command DelegateExecute | (없음) | 관찰 |
| 현재 HKCU: 스파이크를 가리킴 | false | 관찰 |
| HKLM 참고: command (기본값) | (없음) | 관찰 |
| HKLM 참고: command DelegateExecute | {52205fd8-5dfb-447d-801a-d0b52f2e83e1} (REG_SZ) | 관찰 |
| 백업 파일 (results/wine-backup.txt) | 없음 | 관찰 |

## S2 TV-02 Win+E (수동 기록: 원복 후 확인) - 2026-12-07T12:59:37Z (release, PowerShell 스크립트)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 원복 (--wine off) 후 합성 Win+E 1회 | 일반 탐색기 창 열림, 스파이크 0 | 통과 |
| 시험이 연 "홈" 탐색기 창 정리, 사용자 폴더 창 3개 다시 열기 | 닫음 2, 다시 엶 3 (바탕 화면, AI Essential 3rd, 실습코드 1207) | 관찰 |

## S3 TV-01 · TV-03 - 2026-12-07T13:12:00.289Z (debug, pid 22208)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-debug.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 선택 → 선택 변경 이벤트 (OnSelectionChanged) | 0회 | 실패 |
| TV-03 트리 선택 → 기본 보기 이동 (C:\) | 5초 안에 이동 안 함 | 실패 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-22208 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-debug.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 518 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 209 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 261 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 363 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 203 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 2개

## S3 TV-01 · TV-03 - 2026-12-07T13:13:37.226Z (debug, pid 30764)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | false | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-debug.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.95 (라이트) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 578 ms | 통과 |
| TV-03 트리 클릭 → 보기 이동 | 루트 항목 위치를 찾지 못함 | 실패 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-30764 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-debug.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 515 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 209 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 229 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 362 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 210 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 1개

## S3 TV-01 · TV-03 - 2026-12-07T13:14:05.377Z (debug, pid 7376)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-debug.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 581 ms | 통과 |
| TV-03 트리 클릭 → 보기 이동 | 루트 항목 위치를 찾지 못함 | 실패 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-7376 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-debug.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 510 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 206 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 239 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 363 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 210 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 1개

## S3 TV-01 · TV-03 - 2026-12-07T13:14:39.149Z (debug, pid 4252)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-debug.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 542 ms | 통과 |
| TV-03 트리 클릭 (루트) → 선택 변경 · 기본 보기 이동 | 이벤트 0회, 5초 안에 이동 안 함 | 실패 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-4252 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-debug.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 507 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 211 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 226 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 365 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 206 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 1개

## S3 TV-01 · TV-03 - 2026-12-07T13:15:23.133Z (debug, pid 18136)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-debug.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 554 ms | 통과 |
| TV-03 트리 클릭을 게시 메시지로 흉내 (WM_LBUTTONDOWN/UP) → 선택 변경 | 이벤트 0회: 게시한 마우스 메시지로는 선택이 바뀌지 않음 (실제 커서 위치를 쓰는 것으로 보임) | 관찰 |
| TV-03 SetItemState(NSTCIS_SELECTED) 로 선택 → 선택 변경 이벤트 | 호출 성공, 이벤트 0회, GetSelectedItems = C:\ | 관찰 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-18136 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-debug.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 513 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 207 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 219 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 359 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 208 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 트리 → 보기 판정은 ↓ 키 (사용자 입력과 같은 선택 변경 이벤트 경로). 클릭 자동화는 실제 마우스 입력이 필요해 제외
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 0개

## S3 TV-01 · TV-03 - 2026-12-07T13:16:04.925Z (release, pid 36476)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-release.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 521 ms | 통과 |
| TV-03 트리 클릭을 게시 메시지로 흉내 (WM_LBUTTONDOWN/UP) → 선택 변경 | 이벤트 0회: 게시한 마우스 메시지로는 선택이 바뀌지 않음 (실제 커서 위치를 쓰는 것으로 보임) | 관찰 |
| TV-03 SetItemState(NSTCIS_SELECTED) 로 선택 → 선택 변경 이벤트 | 호출 성공, 이벤트 0회, GetSelectedItems = C:\ | 관찰 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-36476 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-release.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 509 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 201 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 222 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 363 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 205 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 트리 → 보기 판정은 ↓ 키 (사용자 입력과 같은 선택 변경 이벤트 경로). 클릭 자동화는 실제 마우스 입력이 필요해 제외
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 0개

## S2 TV-02 Win+E (수동 기록: 원복 독립 확인 · 원인 근거) - 2026-12-07T13:17:46Z (PowerShell, 읽기 전용 + 동사 경로 대조)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 스파이크 밖 독립 확인: reg query HKCU\Software\Classes\CLSID\{52205fd8-...} /s | 키 없음 (reg 종료 코드 1) | 통과 |
| 원복 후 동사 경로 대조 (ShellExecute shell:::{52205fd8-...} opennewwindow) | 일반 탐색기 창 열림 ("홈"), 스파이크 0 (대조 창은 닫음) | 통과 |
| HKCU ...\Explorer\SessionInfo\<세션>\DirectLaunchHandlers | microsoft.windows.explorer = 창 핸들 값 (탐색기가 직접 실행 처리기를 등록) | 관찰 |

- 원인 근거 (재검증 workflow 의 절차 관점 리뷰): 이 빌드의 Win+E 는 실행 중인 탐색기의 DirectLaunch 처리기로 바로 창을 열고, 처리기가 살아 있는 동안 HKCU 동사 재정의를 읽지 않음. 인자 없는 explorer.exe 실행 · 동사 직접 실행은 동사 경로를 탐 (위 대조와 진단 결과와 일치)
- S2 판정 정리: Win+E 연결 = 실패 (DirectLaunch 우회), 연결 값 자체 = 유효 (동사 경로), 원복 (NFR-14) = 통과 (스파이크 비교 + 독립 reg query + 동사 경로 대조)

## S4 TV-04 시작 시간 · 메모리 (묶음 s4-20261207T145938Z) - 2026-12-07T15:01:08.817Z (release, pid 6492)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 측정 횟수 (release) | 10 | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 첫 프레임 (NFR-01 정의) | 중앙값 110.6 ms (최소 94.9, 최대 126.6, n=10) | 통과 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 창 전체 첫 그리기 (참고) | 중앙값 119.2 ms (최소 104.4, 최대 139.8, n=10) | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 탐색 완료 이벤트 | 중앙값 73.2 ms (최소 70.5, 최대 97.9, n=10) | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 항목 처음 확인 (ready) | 중앙값 126.8 ms (최소 107.1, 최대 142.2, n=10) | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 항목 그리기 끝 | 중앙값 130.7 ms (최소 110.6, 최대 149.2, n=10) | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] ready 감지 구간 폭 | 중앙값 0.4 ms (최소 0.2, 최대 0.7, n=10) | 관찰 |
| [시작 · 설계 순서 (보기 · 트리 생성 후 첫 프레임)] 시작 직후 PrivateWorkingSetSize | 중앙값 6.2 MB (최소 5.9, 최대 6.6, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 측정 횟수 (release) | 10 | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 첫 프레임 (NFR-01 정의) | 중앙값 49.2 ms (최소 41.1, 최대 61.0, n=10) | 통과 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 창 전체 첫 그리기 (참고) | 중앙값 51.6 ms (최소 44.7, 최대 64.0, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 탐색 완료 이벤트 | 중앙값 117.2 ms (최소 105.7, 최대 136.6, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 항목 처음 확인 (ready) | 중앙값 140.6 ms (최소 128.7, 최대 186.9, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 항목 그리기 끝 | 중앙값 143.6 ms (최소 132.0, 최대 187.9, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] ready 감지 구간 폭 | 중앙값 0.2 ms (최소 0.1, 최대 1.0, n=10) | 관찰 |
| [시작 · 지연 생성 (첫 프레임 후 보기 · 트리)] 시작 직후 PrivateWorkingSetSize | 중앙값 6.3 MB (최소 5.8, 최대 6.5, n=10) | 관찰 |
| [보기 1개 · 60초 유휴] 측정 횟수 (release) | 1 | 관찰 |
| [보기 1개 · 60초 유휴] PrivateWorkingSetSize | 중앙값 6.5 MB (최소 6.5, 최대 6.5, n=1) | 통과 |
| [보기 1개 · 60초 유휴] PrivateUsage (커밋) | 중앙값 9.5 MB (최소 9.5, 최대 9.5, n=1) | 관찰 |
| [보기 4개 동시 (2 x 2, 트리 없음)] 측정 횟수 (release) | 1 | 관찰 |
| [보기 4개 동시 (2 x 2, 트리 없음)] PrivateWorkingSetSize | 중앙값 8.0 MB (최소 8.0, 최대 8.0, n=1) | 관찰 |
| [보기 4개 동시 (2 x 2, 트리 없음)] PrivateUsage (커밋) | 중앙값 11.6 MB (최소 11.6, 최대 11.6, n=1) | 관찰 |

- 판정: 첫 프레임 중앙값 300 ms 이하 (NFR-01), 보기 1개 60초 유휴 PrivateWorkingSetSize 100 MB 이하 (NFR-04). 나머지는 관찰
- 매회 새 프로세스로 시작 (release). OS 파일 캐시는 따뜻한 상태라 재부팅 직후의 완전한 콜드 스타트 값은 아님. 설계 순서와 지연 생성은 번갈아 실행
- 창 전체 첫 그리기 · 항목 그리기 끝 = 이 스레드에 그릴 창이 남지 않은 첫 시점 (GDI 그리기 완료, 화면 합성은 다음 프레임 안). 강제로 그리지 않고 관찰만 함
- 원본: results/s4-runs.csv (git 제외)

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:04:17.589Z (debug, pid 15588)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-15588 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 32 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete" 동사) → 원래 경로 · 내용 | 실패 (파일: x2.txt, x3.txt) | 실패 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (666 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (663 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 (없음) | 실패 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 (없음) | 실패 |
| T5 휴지통 삭제 | 항목 만들기 실패 | 실패 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 3 / 3 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 4개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:05:28.037Z (debug, pid 35304)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-35304 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 25 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete" 동사) → 원래 경로 · 내용 | 실패 (파일: x2.txt, x3.txt) | 실패 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (665 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (667 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 (없음) | 실패 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 (없음) | 실패 |
| T5 휴지통 삭제 | 항목 만들기 실패 | 실패 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 3 / 3 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 4개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:05:42.609Z (debug, pid 35880)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-35880 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 26 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: "이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다." })), undelete 명령 없음 (id 148개) (0x80070483) | 실패 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (658 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (661 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 24 ms | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 1 / 1 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 1개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:06:06.574Z (debug, pid 5208)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-5208 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 27 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: "이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다." })), undelete 명령 없음 (id 148개) (0x80070483) | 실패 |
| T1 진단: 휴지통 항목의 클래식 메뉴 (명령 · 동사) | 명령 34, 동사 [open, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, Edit, Print, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties], 전체 results/s5-bin-menu.txt | 관찰 |
| T1 정리: 이동으로 복원 | Ok(()) | 통과 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (660 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (663 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 21 ms | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 0 / 0 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 1개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:07:04.812Z (debug, pid 3488)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-3488 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 35 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: "이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다." })), undelete 명령 없음 (id 148개) (0x80070483) | 실패 |
| T1 진단: 휴지통 항목의 클래식 메뉴 (명령 · 동사) | 명령 34, 동사 [open, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, Edit, Print, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties], 전체 results/s5-bin-menu.txt | 관찰 |
| T1 정리: 이동으로 복원 | Ok(()) | 통과 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (660 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (662 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("이동 (undelete 실행 실패: 문자열 동사 실패 (Err(Error { code: HRESULT(0x80070483), message: \"이 작업을 하기 위해 지정된 파일로 아무 응용 프로그램도 연결되어 있지 않습니다.\" })), undelete 명령 없음 (id 149개) (0x80070483))") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 18 ms | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 0 / 0 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 1개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:07:22.115Z (debug, pid 28068)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-28068 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOFX_ADDUNDORECORD 없음): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 25 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | 문자열 동사, 114 ms | 통과 |
| T2 기록 없이 (FOFX_ADDUNDORECORD 없음) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (665 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T3 기록 추가 (FOFX_ADDUNDORECORD) 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (660 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("문자열 동사") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("문자열 동사") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 15 ms | 통과 |
| T5 이동 복원 뒤 휴지통 정보 파일 ($I) · 휴지통 목록 항목 | $I 남음 true, 목록 항목 남음 false | 실패 |
| T5 정리: 남은 $I 정보 파일 삭제 (시험 파일 것만) | true | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 0 / 0 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 1개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:08:09.525Z (debug, pid 24904)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-24904 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOF_ALLOWUNDO): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 29 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | 문자열 동사, 87 ms | 통과 |
| T2 FOF_ALLOWUNDO 만 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (661 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T2b 두 플래그 모두 없음 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원 안 됨 (대기 끝), 파일 x1.txt x3.txt → x3.txt | 관찰 |
| T2b 두 플래그 모두 없음 정리: 휴지통 항목으로 복원 | Ok("문자열 동사") | 통과 |
| T3 FOF_ALLOWUNDO + FOFX_ADDUNDORECORD 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (663 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("문자열 동사") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("문자열 동사") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 16 ms | 통과 |
| T5 이동 복원 뒤 휴지통 정보 파일 ($I) · 휴지통 목록 항목 | $I 남음 true, 목록 항목 남음 false | 관찰 |
| T5 정리: 남은 $I 정보 파일 삭제 (시험 파일 것만) | true | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 0 / 0 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 0개

## S5 TV-06 휴지통 삭제 · 복원 · 실행 취소 - 2026-12-07T15:08:28.092Z (release, pid 23672)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 폴더 (파일 3개) | %TEMP%\winder-tv-spike-s5-23672 | 관찰 |
| 기본 보기가 시험 폴더 표시 (항목 3개) | true | 통과 |
| T1 휴지통 삭제 (FOF_ALLOWUNDO): PostDeleteItem 휴지통 항목 | 받음, 원본 사라짐 true, 30 ms | 통과 |
| T1 그 휴지통 항목으로 복원 ("undelete") → 원래 경로 · 내용 | 문자열 동사, 79 ms | 통과 |
| T2 FOF_ALLOWUNDO 만 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (667 ms), 파일 x1.txt x3.txt → x1.txt x2.txt x3.txt | 관찰 |
| T2b 두 플래그 모두 없음 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원 안 됨 (대기 끝), 파일 x1.txt x3.txt → x3.txt | 관찰 |
| T2b 두 플래그 모두 없음 정리: 휴지통 항목으로 복원 | Ok("문자열 동사") | 통과 |
| T3 FOF_ALLOWUNDO + FOFX_ADDUNDORECORD 휴지통 삭제 → 기본 보기 Ctrl+Z | 복원됨 (658 ms), 파일 x3.txt → x2.txt x3.txt | 관찰 |
| T4 같은 경로 두 번 삭제 → 첫 번째 휴지통 항목 복원 = 첫 내용 (v1) | 내용 v1, 방법 Ok("문자열 동사") | 통과 |
| T4 두 번째 휴지통 항목 복원 = 둘째 내용 (v2) | 내용 v2, 방법 Ok("문자열 동사") | 통과 |
| T5 IFileOperation::MoveItem 으로 휴지통 항목을 원래 폴더 · 이름으로 이동 (복원 대안) | 16 ms | 통과 |
| T5 이동 복원 뒤 휴지통 정보 파일 ($I) · 휴지통 목록 항목 | $I 남음 true, 목록 항목 남음 false | 관찰 |
| T5 정리: 남은 $I 정보 파일 삭제 (시험 파일 것만) | true | 통과 |
| 정리: 휴지통에 남은 시험 파일 영구 삭제 | 0 / 0 | 통과 |
| 정리: 시험 폴더 삭제 | true | 통과 |

- 탐색기 (다른 프로세스) 의 Ctrl+Z 는 그 프로세스에 실제 키 입력이 필요해 자동 시험에서 제외
- 실패 행 0개

## S6 TV-07 응답 없는 네트워크 경로 - 2026-12-07T15:13:19.211Z (release, pid 35156)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 감시 스레드 시작 (WM_NULL 확인 250 ms 제한) | 확인 12회 | 관찰 |
| TV-07 작업 스레드 도달성 검사 (파일 속성 읽기, \\192.0.2.1) | 21056 ms, 결과 Some(Err("entity not found")), 그동안 UI 최대 응답 없음 0 ms (IsHungAppWindow false) | 관찰 |
| TV-07 작업 스레드 검사 중 UI 응답 유지 (NFR-03) | 0 ms | 통과 |
| TV-07 경로 해석 (SHCreateItemFromParsingName, \\192.0.2.2): UI 스레드 호출 시간 · 결과 | 42039 ms, Err(HRESULT(0x80070043)) | 관찰 |
| TV-07 경로 해석 (SHCreateItemFromParsingName, \\192.0.2.2): 최대 응답 없음 구간 (감시 스레드) · 응답 없음 표시 | 42069 ms, IsHungAppWindow true | 관찰 |
| TV-07 경로 해석 (SHCreateItemFromParsingName, \\192.0.2.2): NFR-03 (UI 작업 50 ms 이하) | 42069 ms | 실패 |
| TV-07 기본 보기 이동 (\\192.0.2.3): UI 스레드 호출 시간 · 결과 | 1 ms, BrowseToObject Ok(()), 끝 74822 ms (탐색 실패 이벤트) | 관찰 |
| TV-07 기본 보기 이동 (\\192.0.2.3): 최대 응답 없음 구간 (감시 스레드) · 응답 없음 표시 | 0 ms, IsHungAppWindow false | 관찰 |
| TV-07 기본 보기 이동 (\\192.0.2.3): NFR-03 (UI 작업 50 ms 이하) | 1 ms | 통과 |
| TV-07 트리 루트 추가 + 펼치기 (\\192.0.2.4): UI 스레드 호출 시간 · 결과 | 1 ms, Ok(()) | 관찰 |
| TV-07 트리 루트 추가 + 펼치기 (\\192.0.2.4): 최대 응답 없음 구간 (감시 스레드) · 응답 없음 표시 | 0 ms, IsHungAppWindow false | 관찰 |
| TV-07 트리 루트 추가 + 펼치기 (\\192.0.2.4): NFR-03 (UI 작업 50 ms 이하) | 1 ms | 통과 |
| TV-07 우클릭 메뉴 만들기 (\\192.0.2.5): UI 스레드 호출 시간 · 결과 | 462 ms, 명령 13 | 관찰 |
| TV-07 우클릭 메뉴 만들기 (\\192.0.2.5): 최대 응답 없음 구간 (감시 스레드) · 응답 없음 표시 | 408 ms, IsHungAppWindow false | 관찰 |
| TV-07 우클릭 메뉴 만들기 (\\192.0.2.5): NFR-03 (UI 작업 50 ms 이하) | 462 ms | 실패 |

- 끊긴 매핑 드라이브: 이 PC 에 매핑 드라이브가 없어 (net use 목록 없음) 시험 생략
- 응답 없는 구간은 감시 스레드의 WM_NULL 확인 (250 ms 제한, 50 ms 간격) 으로 잰 근사값. 호출 시간은 UI 스레드에서 직접 잰 값
- 실패 행 2개

## S3 TV-01 · TV-03 - 2026-12-07T15:14:41.611Z (release, pid 35460)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | true | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-release.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.37 (어두움) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-01 평균 밝기: 기본 보기 세로 스크롤 막대 (System32, 항목 많음) | 0.94 (라이트) | 통과 |
| TV-01 스크롤 막대 캡처 (results/, git 제외) | s3-window-scroll-release.bmp | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 513 ms | 통과 |
| TV-03 트리 클릭을 게시 메시지로 흉내 (WM_LBUTTONDOWN/UP) → 선택 변경 | 이벤트 0회: 게시한 마우스 메시지로는 선택이 바뀌지 않음 (실제 커서 위치를 쓰는 것으로 보임) | 관찰 |
| TV-03 SetItemState(NSTCIS_SELECTED) 로 선택 → 선택 변경 이벤트 | 호출 성공, 이벤트 0회, GetSelectedItems = C:\ | 관찰 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-35460 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-release.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 519 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 209 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 209 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 360 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 204 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 트리 → 보기 판정은 ↓ 키 (사용자 입력과 같은 선택 변경 이벤트 경로). 클릭 자동화는 실제 마우스 입력이 필요해 제외
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 0개

## S4 TV-04 시작 시간 · 메모리 (묶음 s4-nfr04-1000items-20261207T151538Z) - 2026-12-07T15:16:38.575Z (release, pid 36668)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| [보기 1개 · 60초 유휴] 측정 횟수 (release) | 1 | 관찰 |
| [보기 1개 · 60초 유휴] PrivateWorkingSetSize | 중앙값 7.6 MB (최소 7.6, 최대 7.6, n=1) | 통과 |
| [보기 1개 · 60초 유휴] PrivateUsage (커밋) | 중앙값 11.1 MB (최소 11.1, 최대 11.1, n=1) | 관찰 |

- 판정: 첫 프레임 중앙값 300 ms 이하 (NFR-01), 보기 1개 60초 유휴 PrivateWorkingSetSize 100 MB 이하 (NFR-04). 나머지는 관찰
- 매회 새 프로세스로 시작 (release). OS 파일 캐시는 따뜻한 상태라 재부팅 직후의 완전한 콜드 스타트 값은 아님. 설계 순서와 지연 생성은 번갈아 실행
- 창 전체 첫 그리기 · 항목 그리기 끝 = 이 스레드에 그릴 창이 남지 않은 첫 시점 (GDI 그리기 완료, 화면 합성은 다음 프레임 안). 강제로 그리지 않고 관찰만 함
- 원본: results/s4-runs.csv (git 제외)

## S4 TV-04 시작 시간 · 메모리 (묶음 s4-nfr04-1000items-20261207T151704Z) - 2026-12-07T15:18:04.876Z (release, pid 16064)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| [보기 1개 · 60초 유휴] 측정 횟수 (release) | 1 | 관찰 |
| [보기 1개 · 60초 유휴] PrivateWorkingSetSize | 중앙값 7.6 MB (최소 7.6, 최대 7.6, n=1) | 통과 |
| [보기 1개 · 60초 유휴] PrivateUsage (커밋) | 중앙값 11.3 MB (최소 11.3, 최대 11.3, n=1) | 관찰 |

- 판정: 첫 프레임 중앙값 300 ms 이하 (NFR-01), 보기 1개 60초 유휴 PrivateWorkingSetSize 100 MB 이하 (NFR-04). 나머지는 관찰
- 매회 새 프로세스로 시작 (release). OS 파일 캐시는 따뜻한 상태라 재부팅 직후의 완전한 콜드 스타트 값은 아님. 설계 순서와 지연 생성은 번갈아 실행
- 창 전체 첫 그리기 · 항목 그리기 끝 = 이 스레드에 그릴 창이 남지 않은 첫 시점 (GDI 그리기 완료, 화면 합성은 다음 프레임 안). 강제로 그리지 않고 관찰만 함
- 원본: results/s4-runs.csv (git 제외)

## S4 TV-04 시작 시간 · 메모리 (묶음 s4-nfr04-1000items-20261207T151857Z) - 2026-12-07T15:19:57.385Z (release, pid 36892)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| [보기 1개 · 60초 유휴] 측정 횟수 (release) | 1 | 관찰 |
| [보기 1개 · 60초 유휴] PrivateWorkingSetSize | 중앙값 8.8 MB (최소 8.8, 최대 8.8, n=1) | 통과 |
| [보기 1개 · 60초 유휴] PrivateUsage (커밋) | 중앙값 12.3 MB (최소 12.3, 최대 12.3, n=1) | 관찰 |

- 판정: 첫 프레임 중앙값 300 ms 이하 (NFR-01), 보기 1개 60초 유휴 PrivateWorkingSetSize 100 MB 이하 (NFR-04). 나머지는 관찰
- 매회 새 프로세스로 시작 (release). OS 파일 캐시는 따뜻한 상태라 재부팅 직후의 완전한 콜드 스타트 값은 아님. 설계 순서와 지연 생성은 번갈아 실행
- 창 전체 첫 그리기 · 항목 그리기 끝 = 이 스레드에 그릴 창이 남지 않은 첫 시점 (GDI 그리기 완료, 화면 합성은 다음 프레임 안). 강제로 그리지 않고 관찰만 함
- 원본: results/s4-runs.csv (git 제외)

## S3 TV-01 · TV-03 - 2026-12-07T15:20:11.760Z (release, pid 19580)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| TV-01 창 활성 상태 (캡처 시점) | false | 관찰 |
| TV-01 창 캡처 (results/, git 제외) | s3-window-release.bmp | 관찰 |
| TV-01 평균 밝기: 제목 표시줄 (버튼 왼쪽 띠) | 0.95 (라이트) | 관찰 |
| TV-01 평균 밝기: 폴더 트리 | 0.99 (라이트) | 통과 |
| TV-01 평균 밝기: 기본 보기 | 1.00 (라이트) | 통과 |
| TV-01 평균 밝기: 상태 표시줄 | 0.91 (라이트) | 관찰 |
| TV-01 평균 밝기: 기본 보기 세로 스크롤 막대 (System32, 항목 많음) | 0.94 (라이트) | 통과 |
| TV-01 스크롤 막대 캡처 (results/, git 제외) | s3-window-scroll-release.bmp | 관찰 |
| TV-03 트리 ↓ 키 → 선택 변경 이벤트 (OnSelectionChanged) | 1회 | 통과 |
| TV-03 트리 ↓ 키 → 기본 보기가 새 선택 폴더로 이동 | ::{20D04FE0-3AEA-1069-A2D8-08002B30309D} → C:\, 531 ms | 통과 |
| TV-03 트리 클릭을 게시 메시지로 흉내 (WM_LBUTTONDOWN/UP) → 선택 변경 | 이벤트 0회: 게시한 마우스 메시지로는 선택이 바뀌지 않음 (실제 커서 위치를 쓰는 것으로 보임) | 관찰 |
| TV-03 SetItemState(NSTCIS_SELECTED) 로 선택 → 선택 변경 이벤트 | 호출 성공, 이벤트 0회, GetSelectedItems = C:\ | 관찰 |
| 시험 폴더 (파일 2개) | %TEMP%\winder-tv-spike-s3-19580 | 관찰 |
| 시험 폴더로 보기 이동 (항목 2개 표시) | true | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 명령 · 하위 메뉴 · 구분선 | 36 · 5 · 6 | 통과 |
| TV-03 클래식 메뉴: 파일 (b.txt) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | Program Files\Windows Defender\shellext.dll, Program Files\Windows Defender\EppManifest.dll | 관찰 |
| TV-03 클래식 메뉴: 드라이브 (C:) 명령 · 하위 메뉴 · 구분선 | 12 · 1 · 5 | 통과 |
| TV-03 클래식 메뉴: 드라이브 (C:) 만들 때 새로 올라온 Windows 폴더 밖 모듈 | 없음 | 관찰 |
| TV-03 클래식 메뉴 화면 표시 + 캡처 (명령 실행 없이 닫음) | s3-menu-release.bmp | 통과 |
| TV-03 F2 이름 바꾸기 (편집 상자 → 입력 → Enter) | a.txt → a-renamed.txt, 515 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (이름 바꾸기) | 207 ms | 통과 |
| TV-03 Ctrl+C 복사 (클립보드에 파일 목록 CF_HDROP) | true | 통과 |
| TV-03 Ctrl+V 붙여넣기 (같은 폴더에 사본) | b - 복사본.txt, 205 ms | 통과 |
| TV-03 Del 삭제 (휴지통) | 360 ms | 통과 |
| TV-03 Ctrl+Z 실행 취소 (삭제 → 복원) | 207 ms | 통과 |
| NFR-08 OnNavigationComplete 의도적 패닉 → 포착 · E_FAIL 반환 | 1건 | 통과 |
| NFR-08 패닉 뒤 다음 탐색 정상 (프로세스 유지) | true | 통과 |
| 시험 폴더 삭제 | true | 통과 |
| 가속키 전달 (TranslateAcceleratorIO 처리 횟수, 시험 전체) | 17 | 관찰 |

- TV-01 밝기 = Rec.709 상대 휘도 평균 (0 검정 ~ 1 흰색). 트리 · 보기는 0.6 이상이면 라이트로 판정. 제목 표시줄은 사용자 강조색 설정을 따르므로 관찰만
- 트리 → 보기 판정은 ↓ 키 (사용자 입력과 같은 선택 변경 이벤트 경로). 클릭 자동화는 실제 마우스 입력이 필요해 제외
- 파일 (b.txt) 동사 (앞 20개): open, Edit, Print, {DB6BACB1-FC31-4B28-9C53-7240A4F98404}, {AA19E113-013C-134C-B0A1-1AC1BCEB38FE}, {CA6CC9F1-867A-481E-951E-A28C5E4F01EA}, pintohomefile, openas, copyaspath, Windows.ModernShare, PreviousVersions, cut, copy, link, delete, rename, properties
- 파일 (b.txt) 메뉴 전체 트리: results/s3-menu-file.txt (41줄)
- 드라이브 (C:) 동사 (앞 20개): open, Everything 검색..., pintohome, PreviousVersions, PinToStartScreen, format, copy, link, rename, properties
- 드라이브 (C:) 메뉴 전체 트리: results/s3-menu-drive.txt (13줄)
- 시험 중 클립보드 내용이 시험 파일 (b.txt) 로 바뀜
- 실패 행 0개

## S2b 실행 단축키 (시작 메뉴 바로 가기 키, Ctrl+Alt+E) - 2026-12-07T15:49:22.895Z (release, pid 23556)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 바로 가기 | C:\Users\knowgyu\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Winder TV Spike.lnk | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Alt+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+W | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+F | 비어 있음 (등록 가능) | 관찰 |
| 시험 조합 Ctrl+Alt+E 사용 가능 | 비어 있음 | 통과 |
| 바로 가기 만들기 (IShellLinkW::SetHotkey + IPersistFile::Save + SHChangeNotify) | 단축키 값 0x0645 | 통과 |
| 바로 가기 생성 → 탐색기가 조합 등록 (탐색기 재시작 없음) | 0 ms | 통과 |
| [기본 처리] 1회차: 새 프로세스 | 10 s 안에 없음 | 실패 |
| 바로 가기 삭제 → 조합 등록 해제 (탐색기 재시작 없음) | 0 ms | 통과 |
| 정리: 바로 가기 남음 | false | 통과 |
| 정리: 남은 시험 창 (닫음) | 0 | 관찰 |

- 전역 등록 상태는 RegisterHotKey 로 등록된 조합만 알 수 있음. 앱 안 단축키 (예: VS Code 의 Ctrl+Shift+E) 는 포함 안 됨
- 합성 입력 (SendInput) 은 조합이 등록된 것을 확인한 뒤에만 보냄: 등록돼 있으면 키가 단축키로 소비되어 다른 앱에 전달되지 않음

## S2b 실행 단축키 (시작 메뉴 바로 가기 키, Ctrl+Alt+E) - 2026-12-07T15:54:26.380Z (release, pid 9800)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 바로 가기 | C:\Users\knowgyu\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Winder TV Spike.lnk | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Alt+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+Shift+E | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+W | 비어 있음 (등록 가능) | 관찰 |
| 전역 등록 상태 (RegisterHotKey 확인): Ctrl+Alt+F | 비어 있음 (등록 가능) | 관찰 |
| 시험 조합 Ctrl+Alt+E 사용 가능 | 비어 있음 | 통과 |
| 바로 가기 만들기 (IShellLinkW::SetHotkey + IPersistFile::Save + SHChangeNotify) | 단축키 값 0x0645 | 통과 |
| 바로 가기 생성 → 탐색기가 조합 등록 (탐색기 재시작 없음) | 0 ms | 통과 |
| 시험 창을 앞으로 (일반 크기 창) | 앞으로=true, 알림 상태 5 (QUNS_ACCEPTS_NOTIFICATIONS) | 관찰 |
| [기본 처리] 1회차: 새 프로세스 | pid 35908 | 통과 |
| [기본 처리] 1회차: 입력 → 프로세스 생성 | 3012.6 ms (pid 35908) | 관찰 |
| [기본 처리] 1회차: 생성 → 첫 프레임 | 141.8 ms | 관찰 |
| [기본 처리] 1회차: 입력 → 첫 프레임 | 3154.4 ms | 관찰 |
| [기본 처리] 1회차: STARTUPINFO (STARTF_USEHOTKEY, 단축키 값) | startf=0x00000E01 usehotkey=true hotkey=0x0645 | 관찰 |
| [기본 처리] 1회차: WM_SETHOTKEY 수신 · 처리 | wParam=0x0645 처리=default 반환=1 | 관찰 |
| [기본 처리] 1회차: 새 창이 앞에 표시 (ready 시점 전경 창) | true | 관찰 |
| [기본 처리] 2회차 입력 직전 전경 창 | 1회차 창 | 관찰 |
| [기본 처리] 2회차 (1회차 창이 열려 있는 상태): 새 프로세스 | 없음 | 관찰 |
| [기본 처리] 2회차: 1회차 창이 WM_SYSCOMMAND SC_HOTKEY 받음 (기존 창 활성화) | false | 관찰 |
| [기본 처리] FR-14 (누를 때마다 새 프로세스, 기존 창 활성화 없음) | false | 관찰 |
| [기본 처리] 시험 창 정상 종료 | 1 | 관찰 |
| 인자만 바꿔 다시 저장한 직후 등록 유지 | true | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: 새 프로세스 | pid 9564 | 통과 |
| [WM_SETHOTKEY 무시] 1회차: 입력 → 프로세스 생성 | 3017.5 ms (pid 9564) | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: 생성 → 첫 프레임 | 94.5 ms | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: 입력 → 첫 프레임 | 3112.0 ms | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: STARTUPINFO (STARTF_USEHOTKEY, 단축키 값) | startf=0x00000E01 usehotkey=true hotkey=0x0645 | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: WM_SETHOTKEY 수신 · 처리 | wParam=0x0645 처리=swallow 반환=0 | 관찰 |
| [WM_SETHOTKEY 무시] 1회차: 새 창이 앞에 표시 (ready 시점 전경 창) | true | 관찰 |
| [WM_SETHOTKEY 무시] 2회차 입력 직전 전경 창 | 1회차 창 | 관찰 |
| [WM_SETHOTKEY 무시] 2회차 (1회차 창이 열려 있는 상태): 새 프로세스 | pid 18240 | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: 1회차 창이 WM_SYSCOMMAND SC_HOTKEY 받음 (기존 창 활성화) | false | 관찰 |
| [WM_SETHOTKEY 무시] FR-14 (누를 때마다 새 프로세스, 기존 창 활성화 없음) | true | 통과 |
| [WM_SETHOTKEY 무시] 2회차: 입력 → 프로세스 생성 | 3008.8 ms (pid 18240) | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: 생성 → 첫 프레임 | 95.0 ms | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: 입력 → 첫 프레임 | 3103.8 ms | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: STARTUPINFO (STARTF_USEHOTKEY, 단축키 값) | startf=0x00000E01 usehotkey=true hotkey=0x0645 | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: WM_SETHOTKEY 수신 · 처리 | wParam=0x0645 처리=swallow 반환=0 | 관찰 |
| [WM_SETHOTKEY 무시] 2회차: 새 창이 앞에 표시 (ready 시점 전경 창) | true | 관찰 |
| [WM_SETHOTKEY 무시] 시험 창 정상 종료 | 2 | 관찰 |
| 입력 → 프로세스 생성 (전체 실행) | 중앙값 3011.3 ms (최소 2999.2, 최대 3017.5, n=6) | 관찰 |
| 입력 → 첫 프레임 (NFR-01 기준 300 ms, 따뜻한 캐시) | 중앙값 3112.6 ms (최소 3103.8, 최대 3154.4, n=6) | 실패 |
| 바로 가기 삭제 → 조합 등록 해제 (탐색기 재시작 없음) | 0 ms | 통과 |
| 정리: 바로 가기 남음 | false | 통과 |
| 정리: 남은 시험 창 (닫음) | 0 | 관찰 |

- 전역 등록 상태는 RegisterHotKey 로 등록된 조합만 알 수 있음. 앱 안 단축키 (예: VS Code 의 Ctrl+Shift+E) 는 포함 안 됨
- 합성 입력 (SendInput) 은 조합이 등록된 것을 확인한 뒤에만 보냄: 등록돼 있으면 키가 단축키로 소비되어 다른 앱에 전달되지 않음

## S2b 실행 단축키 (상주 RegisterHotKey, Ctrl+Alt+E) - 2026-12-07T15:56:56.165Z (release, pid 20860)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 시험 조합 Ctrl+Alt+E 사용 가능 | 비어 있음 | 통과 |
| RegisterHotKey (상주 프로세스 역할) | 등록 | 통과 |
| 1회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 2.4 ms, → 프로세스 생성 2.8 ms, → 첫 프레임 151.4 ms, 새 창 앞에 표시 false | 관찰 |
| 2회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 2.9 ms, → 프로세스 생성 3.3 ms, → 첫 프레임 114.0 ms, 새 창 앞에 표시 true | 관찰 |
| 3회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 3.2 ms, → 프로세스 생성 3.6 ms, → 첫 프레임 105.7 ms, 새 창 앞에 표시 true | 관찰 |
| 4회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 2.3 ms, → 프로세스 생성 2.7 ms, → 첫 프레임 109.8 ms, 새 창 앞에 표시 true | 관찰 |
| 5회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 2.5 ms, → 프로세스 생성 2.9 ms, → 첫 프레임 105.9 ms, 새 창 앞에 표시 true | 관찰 |
| 6회차 (입력 시 알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) | 입력 → WM_HOTKEY 3.2 ms, → 프로세스 생성 3.6 ms, → 첫 프레임 107.9 ms, 새 창 앞에 표시 true | 관찰 |
| UnregisterHotKey 직후 조합 해제 | true | 관찰 |
| 입력 → WM_HOTKEY | 중앙값 2.7 ms (최소 2.3, 최대 3.2, n=6) | 관찰 |
| 입력 → 프로세스 생성 | 중앙값 3.1 ms (최소 2.7, 최대 3.6, n=6) | 관찰 |
| 입력 → 첫 프레임 (NFR-01 기준 300 ms, 따뜻한 캐시) | 중앙값 108.8 ms (최소 105.7, 최대 151.4, n=6) | 통과 |

- 이 프로세스가 상주 프로세스 역할: RegisterHotKey(MOD_NOREPEAT) → WM_HOTKEY → CreateProcess + AllowSetForegroundWindow. 키보드 훅 · 자동 시작 등록은 시험하지 않음

## S2b 바로 가기 키 - 전체 화면 창 앞 대조 (Ctrl+Alt+E) - 2026-12-07T15:58:19.047Z (release, pid 37348)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| 바로 가기 생성 → 등록 | true | 통과 |
| A. 전체 화면 창이 앞 (알림 상태 2 (QUNS_BUSY: 전체 화면 앱 또는 프레젠테이션)) 입력 → 8 s 안 실행 | 실행 안 됨 | 통과 |
| B. 일반 크기 시험 창이 앞 (앞으로=true, 알림 상태 5 (QUNS_ACCEPTS_NOTIFICATIONS)) 입력 → 실행 | 실행됨 pid 9264, 입력 → 생성 3016.5 ms | 통과 |
| 바로 가기 삭제 → 해제 | true | 통과 |

## S2b 상주 프로세스 메모리 (RegisterHotKey 만, Ctrl+Alt+Shift+F11) - 2026-12-07T15:59:33.343Z (release, pid 23656)

| 항목 | 값 | 판정 |
| --- | --- | --- |
| RegisterHotKey | true | 통과 |
| PrivateWorkingSetSize (등록 직후 → 10 s 유휴 뒤) | 1.1 MB → 1.1 MB (PrivateUsage 1.5 → 1.5 MB) | 통과 |

- 스파이크 exe 전체 (UI 코드 포함) 를 창 · COM 초기화 없이 실행한 상태. CoInitializeEx 는 main 에서 호출됨
