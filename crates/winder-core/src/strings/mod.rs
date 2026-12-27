//! UI 문자열 표 (C-10 Strings, LC-21, BR-N-57 ~ 60, AC-27-4 · AC-27-5).
//!
//! - 사용자에게 보이는 문구는 [`StrKey`] 로만 꺼낸다. 문구 자체는 언어별 표 파일 (`ko.rs`, match 표만)
//!   에 있고 exe 에 포함된다 (외부 리소스 파일 없음, NFR-16)
//! - 표에 빠진 키 = 컴파일 오류 (match 전수, BR-N-57)
//! - 매개변수 자리 = `{0}`, `{1}` ([`text_with`], BR-N-58). 숫자 · 날짜 형식은 호출 측이 정한다
//! - 로그 문구 · 오류 진단 문맥 (`AppError` 의 `context`) · debug 검증 보고서는 UI 문자열이 아니라 표에
//!   넣지 않는다 (계획 결정 2)

mod ko;

/// `StrKey` 열거형 · 전체 목록 · 매개변수 수를 한 곳에서 정의한다 (목록과 열거형이 어긋나지 않게).
macro_rules! str_keys {
    ($( $(#[$doc:meta])* $name:ident = $args:literal, )*) => {
        /// UI 문자열 키 (BR-N-57).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum StrKey {
            $( $(#[$doc])* $name, )*
        }

        impl StrKey {
            /// 모든 키 (정의 순서).
            pub const ALL: &'static [StrKey] = &[ $( StrKey::$name, )* ];

            /// 이 문구가 받는 매개변수 수 (`{0}` ~ `{n-1}`, BR-N-58).
            pub const fn args(self) -> usize {
                match self {
                    $( StrKey::$name => $args, )*
                }
            }
        }
    };
}

str_keys! {
// ---------- 공통 위치 이름 ----------
/// 내 PC (U1 시작 위치).
ThisPc = 0,
/// 바탕 화면 (셸 최상위, BR-N-07 · 15).
Desktop = 0,

// ---------- 시작 · 종료 (U1 이관, BR-F-04 · 05 · 14) ----------
/// 지원하지 않는 OS (BR-F-04).
UnsupportedOs = 0,
/// 시작 실패: {0} = 단계 이름, {1} = 오류 요약 (BR-F-05).
StartupFailed = 2,
/// 시작 실패 안내의 로그 경로 줄: {0} = 로그 파일 경로.
StartupLogPath = 1,
/// UI 스레드 패닉으로 창을 닫는 안내 (BR-F-14).
PanicExit = 0,
/// 시작 단계 이름: 로그 초기화.
StageLogInit = 0,
/// 시작 단계 이름: OS 확인.
StageOsCheck = 0,
/// 시작 단계 이름: COM 초기화.
StageComInit = 0,
/// 시작 단계 이름: 설정 로드.
StageSettingsLoad = 0,
/// 시작 단계 이름: 세션 확인.
StageOrphanCheck = 0,
/// 시작 단계 이름: 창 생성.
StageWindowCreate = 0,
/// 시작 단계 이름: 기본 보기 생성.
StageBrowserCreate = 0,
/// 시작 단계 이름: 폴더 트리 생성.
StageTreeCreate = 0,
/// 시작 단계 이름: 첫 화면 표시.
StageFirstFrame = 0,

// ---------- 오류 종류 이름 (안내 요약, U1 이관) ----------
/// 입출력 오류.
ErrorIo = 0,
/// 셸 오류: {0} = HRESULT (`0x80004005` 모양).
ErrorShell = 1,
/// 내부 오류 (패닉).
ErrorPanic = 0,
/// 찾을 수 없음.
ErrorNotFound = 0,
/// 취소됨.
ErrorCancelled = 0,
/// 지원하지 않음.
ErrorUnsupported = 0,
/// 시작 단계 실패: {0} = 단계 이름.
ErrorStartup = 1,

// ---------- 이동 · 경로 (U1 이관 + U2, BR-N-04 · 13 · 48) ----------
/// 이동 실패: {0} = 오류 요약 (BR-N-13).
NavigationFailed = 1,
/// 명령줄 경로 해석 실패: {0} = 입력, {1} = 오류 종류 (BR-F-06 · 82).
OpenPathFailed = 2,
/// 주소창 경로 해석 실패: {0} = 입력 (BR-N-04, AC-01-3).
PathNotFound = 1,
/// 사라진 위치: {0} = 위치 이름 (BR-N-48).
LocationGone = 1,

// ---------- 검색 (BR-N-31 ~ 35) ----------
/// 색인되지 않은 범위 (BR-N-33).
NotIndexed = 0,
/// 검색 결과 위치를 만들지 못함: {0} = 오류 요약.
SearchFailed = 1,
/// 검색 결과 화면 이름 (주소창 마지막 구간 · 기록 목록): {0} = 검색어 (BR-N-14 · 35).
SearchResultsTitle = 1,

// ---------- 주소창 구간 메뉴 (BR-N-08) ----------
/// 구간 하위 폴더 메뉴: 결과 전.
CrumbMenuLoading = 0,
/// 구간 하위 폴더 메뉴: 실패.
CrumbMenuFailed = 0,

// ---------- 상태 표시줄 (BR-N-61) ----------
/// {0} = 항목 수.
StatusItems = 1,
/// {0} = 선택 수.
StatusSelected = 1,
/// {0} = 표시 수, {1} = 전체 수.
StatusFiltered = 2,
/// {0} = 검색 결과 수.
StatusSearchResults = 1,
/// 이름 검색 중: {0} = 찾은 수.
StatusScanning = 1,
/// 이름 검색 중지: {0} = 찾은 수.
StatusScanStopped = 1,
/// 이름 검색 상한: {0} = 보이는 수.
StatusScanLimited = 1,
/// 이름 검색 결과 화면이 빈 동안: 찾는 중.
ResultsSearching = 0,
/// 이름 검색 결과 없음.
ResultsEmpty = 0,
/// 새로 고침 직후 잠깐 (FR-62).
StatusRefreshed = 0,

// ---------- 보기 모드 · 정렬 · 그룹 · 표시 옵션 (BR-N-22 · 23 · 25) ----------
/// 아주 큰 아이콘 (256).
ViewExtraLargeIcons = 0,
/// 큰 아이콘 (96).
ViewLargeIcons = 0,
/// 보통 아이콘 (48).
ViewMediumIcons = 0,
/// 작은 아이콘 (16).
ViewSmallIcons = 0,
/// 표준이 아닌 아이콘 크기 (Ctrl+마우스 휠): {0} = 픽셀 수.
ViewCustomIcons = 1,
/// 목록.
ViewList = 0,
/// 자세히.
ViewDetails = 0,
/// 타일.
ViewTiles = 0,
/// 내용.
ViewContent = 0,
/// 정렬 · 그룹 기준: 이름.
SortName = 0,
/// 정렬 · 그룹 기준: 수정한 날짜.
SortDateModified = 0,
/// 정렬 · 그룹 기준: 유형.
SortType = 0,
/// 정렬 · 그룹 기준: 크기.
SortSize = 0,
/// 오름차순.
SortAscending = 0,
/// 내림차순.
SortDescending = 0,
/// 그룹 없음.
GroupNone = 0,
/// 표시 옵션: 숨긴 항목.
DisplayHidden = 0,
/// 표시 옵션: 파일 확장명.
DisplayExtensions = 0,

// ---------- 휴지통 (U1 이관, BR-F-50 ~ 52) ----------
/// 모두 복원: {0} = 항목 수.
RestoredAll = 1,
/// 일부 복원: {0} = 전체 수, {1} = 복원 수.
RestoredSome = 2,
/// 휴지통에서 찾지 못함 (BR-F-52).
RestoreNotFound = 0,
/// 복원 실패: {0} = 오류 요약.
RestoreFailed = 1,

// ---------- 실행 단축키 (U1 이관, BR-F-41 ~ 47, AC-20-4) ----------
/// 경로 불일치 배너: {0} = Run 값의 exe 경로 (BR-F-44).
HotkeyPathMismatch = 1,
/// 상태: 꺼짐.
HotkeyStatusOff = 0,
/// 상태: 정상.
HotkeyStatusOk = 0,
/// 상태: 다른 위치의 Winder: {0} = Run 값의 exe 경로.
HotkeyStatusPathMismatch = 1,
/// 상태: 다른 프로그램이 자동 시작 값을 바꿈: {0} = 지금 값.
HotkeyStatusChangedByOther = 1,
/// 상태: 다른 프로그램이 조합 사용 중: {0} = 조합.
HotkeyStatusTaken = 1,
/// 상태: 상주 프로세스 없음.
HotkeyStatusAgentNotRunning = 0,
/// 켜기 결과.
HotkeyEnabled = 0,
/// 끄기 결과.
HotkeyDisabled = 0,
/// 켜기 · 끄기 실패: {0} = 오류 요약.
HotkeyChangeFailed = 1,
/// 켜기 결과: 다른 프로그램이 조합 사용 중: {0} = 조합.
HotkeyTakenNotice = 1,
/// 켜기 · 끄기 결과: 다른 프로그램이 자동 시작 값을 바꿈: {0} = 지금 값.
HotkeyChangedByOtherNotice = 1,
/// 조합 오류: 키 없음.
ComboMissingKey = 0,
/// 조합 오류: 키 2개 이상.
ComboMultipleKeys = 0,
/// 조합 오류: 알 수 없는 이름: {0} = 그 이름.
ComboUnknownToken = 1,
/// 조합 오류: 허용 범위 밖 키.
ComboInvalidKey = 0,
/// 조합 오류: Windows 키 포함.
ComboWinKey = 0,
/// 조합 오류: 수정 키 2개 미만.
ComboTooFewModifiers = 0,
/// 문자열이 아닌 레지스트리 값 표기: {0} = 형식 이름, {1} = 바이트 수.
RegValueBytes = 2,

// ---------- 기술 검증 (debug 배너) ----------
/// 검증 완료: {0} = 코드, {1} = 제목, {2} = 판정.
VerificationDone = 3,
/// 검증 실행 실패: {0} = 코드, {1} = 오류 요약.
VerificationFailed = 2,

// ---------- 화면 입력 · 화면 문구 이관 (U2 Phase C: N19 · N20 · N21) ----------
/// 명령 모음: 보기 메뉴 단추.
CommandView = 0,
/// 명령 모음: 정렬 메뉴 단추.
CommandSort = 0,
/// 명령 모음: 그룹 메뉴 단추.
CommandGroup = 0,
/// 명령 모음: 표시 메뉴 단추 (숨긴 항목 · 파일 확장명).
CommandShow = 0,
/// 명령 모음 (debug): 검증 메뉴 단추.
CommandVerify = 0,
/// 검증 메뉴 (debug): 시험용 팔레트 전환 (TV-05).
VerifyTestPalette = 0,
/// 안내 배너: 닫기 단추.
BannerClose = 0,
/// 이동 버튼: 뒤로 (접근성 이름).
NavBack = 0,
/// 이동 버튼: 앞으로.
NavForward = 0,
/// 이동 버튼: 위로.
NavUp = 0,
/// 이동 버튼: 새로 고침.
NavRefresh = 0,
/// 이동 버튼: 중지 (대기 중, BR-N-46).
NavStop = 0,
/// 주소창 이름 (접근성).
AddressBarName = 0,
/// 검색창 안내 문구 (비어 있을 때).
SearchBoxCue = 0,
/// 주소창 구간 하위 폴더 메뉴: 하위 폴더 없음.
CrumbMenuEmpty = 0,
/// pane 대기 표시: 경로 확인 중: {0} = 입력 (BR-F-82 · 83).
StripResolving = 1,
/// pane 대기 표시: 폴더 여는 중 (BR-F-83).
StripNavigating = 0,
/// 상태 표시줄 (debug): 시작 시간: {0} = ms.
StatusStartup = 1,
/// 상태 표시줄 (debug): 준비 시간: {0} = ms.
StatusReady = 1,
/// 상태 표시줄 (debug): UI 최대 처리 시간: {0} = ms.
StatusUiMax = 1,
/// 상태 표시줄 (칼럼뷰): 읽는 중.
StatusReading = 0,
/// `--hotkey-off` 결과: {0} = 상태 이름 (BR-F-46).
HotkeyOffDone = 1,
/// `--hotkey-off` 실패: {0} = 오류 요약.
HotkeyOffFailed = 1,

// ---------- 파일 조작 (U3, BR-O-34 · 35 · 40 · 41) ----------
/// 명령 모음 버튼: 새 폴더 (이름 · 접근성 이름).
OpNewFolder = 0,
/// 명령 모음 버튼 도움말: 새 폴더.
OpNewFolderTip = 0,
/// 명령 모음 버튼: 잘라내기.
OpCut = 0,
/// 명령 모음 버튼 도움말: 잘라내기.
OpCutTip = 0,
/// 명령 모음 버튼: 복사.
OpCopy = 0,
/// 명령 모음 버튼 도움말: 복사.
OpCopyTip = 0,
/// 명령 모음 버튼: 붙여넣기.
OpPaste = 0,
/// 명령 모음 버튼 도움말: 붙여넣기.
OpPasteTip = 0,
/// 명령 모음 버튼: 이름 바꾸기.
OpRename = 0,
/// 명령 모음 버튼 도움말: 이름 바꾸기.
OpRenameTip = 0,
/// 명령 모음 버튼: 삭제 (휴지통).
OpDelete = 0,
/// 명령 모음 버튼 도움말: 삭제.
OpDeleteTip = 0,
/// 명령 모음 버튼: 속성.
OpProperties = 0,
/// 명령 모음 버튼 도움말: 속성.
OpPropertiesTip = 0,
/// 새 폴더 이름 (충돌 시 Windows 가 "(2)" 등을 붙임, BR-O-17).
NewFolderName = 0,
/// 이름 편집 상자 안내 풍선: 금지 문자: {0} = 금지 문자 목록 (BR-O-15 · 16).
NameForbidden = 1,
/// 작업 시작 전 실패 배너: {0} = 오류 요약 (BR-O-35).
OpNotStarted = 1,
/// 상태 표시줄: 진행 중인 Winder 파일 작업 수: {0} = 건수 (BR-O-34).
StatusFileOps = 1,

// ---------- 칼럼뷰 · 미리보기 · 세부 정보 (U4, BR-C-16 · 23 · 34 · 37 ~ 41 · 59) ----------
/// 보기 메뉴 9번째 (칼럼뷰, BR-C-16).
ViewColumn = 0,
/// 보기 메뉴: 아이콘 크기 4종을 묶은 줄.
ViewIcons = 0,
/// 표시 메뉴: 미리보기 창 (Alt+P, BR-C-38).
ShowPreviewPane = 0,
/// 표시 메뉴: 세부 정보 창 (Alt+Shift+P, BR-C-38).
ShowDetailsPane = 0,
/// 열 상태: 불러오는 중 (300 ms 뒤, BR-C-23).
ColumnStateLoading = 0,
/// 열 상태: 빈 폴더 (BR-C-23).
ColumnStateEmpty = 0,
/// 열 상태: 열 수 없음 (BR-C-23).
ColumnStateFailed = 0,
/// 미리보기: 처리기 실패 (BR-C-34).
PreviewUnavailable = 0,
/// 미리보기: 여러 항목 요약, {0} = 개수 (BR-C-37).
PreviewManyItems = 1,
/// 미리보기 창: 파일 1개가 아닐 때 (BR-C-39).
PreviewSelectFile = 0,
/// 세부 정보 창: 여러 항목, {0} = 개수 (BR-C-41).
DetailsManySelected = 1,

// ---------- 분할 (U5, BR-S-19) ----------
/// 명령 모음 [레이아웃] 메뉴 단추.
LayoutMenu = 0,
/// 레이아웃 메뉴: 1분할.
LayoutOne = 0,
/// 레이아웃 메뉴: 2분할 (좌우).
LayoutTwoColumns = 0,
/// 레이아웃 메뉴: 2분할 (상하).
LayoutTwoRows = 0,
/// 레이아웃 메뉴: 3분할.
LayoutThree = 0,
/// 레이아웃 메뉴: 4분할.
LayoutFour = 0,
/// pane 만들기 실패 (BR-S-09 · NFR Design), {0} = 오류 요약.
PaneCreateFailed = 1,
// ---------- 설정 · 세션 (U6) ----------
/// 명령 모음 [설정] 단추 · 설정 창 제목.
Settings = 0,
/// 시작 위치 절.
SettingsStartGroup = 0,
/// 시작 위치: 내 PC.
StartThisPc = 0,
/// 시작 위치: 사용자 폴더.
StartProfile = 0,
/// 시작 위치: 바탕화면.
StartDesktop = 0,
/// 시작 위치: 폴더 지정.
StartFolder = 0,
/// 폴더 찾아보기 단추.
SettingsBrowse = 0,
/// 폴더 선택 대화 제목.
StartFolderPick = 0,
/// 폴더 지정인데 비어 있음.
StartFolderEmpty = 0,
/// 실행 단축키 절.
LaunchGroup = 0,
/// 실행 단축키 사용 체크.
LaunchEnable = 0,
/// 조합 이름표.
LaunchCombo = 0,
/// 상태 문구 (상태).
LaunchStatus = 1,
/// 상태 다시 확인 단추.
LaunchRecheck = 0,
/// 단축키 절.
KeysGroup = 0,
/// 목록 열: 동작.
KeysColumnAction = 0,
/// 목록 열: 맥락.
KeysColumnContext = 0,
/// 목록 열: 키.
KeysColumnKey = 0,
/// 새 키 이름표.
KeysNew = 0,
/// 바꾸기 단추.
KeysReplace = 0,
/// 기본값으로 단추.
KeysDefault = 0,
/// 모두 기본값 단추.
KeysAllDefault = 0,
/// 키 충돌 확인 (키, 다른 동작).
KeysConflict = 2,
/// 충돌 교체 단추.
KeysConflictReplace = 0,
/// 받지 않는 키 안내.
KeysRejected = 0,
/// 키 없음 표시.
KeysNone = 0,
/// 저장 단추.
SettingsSave = 0,
/// 동작 이름: 사이드바 숨기기 · 보이기 (U9).
ActionToggleSidebar = 0,
/// 고정 단추 접근성 이름 (U9, 현재 폴더를 사이드바에 고정).
SidebarPin = 0,
/// 고정 해제 단추 접근성 이름 (U9).
SidebarUnpin = 0,
// ---------- 설정 화면 (U10) ----------
/// 설정 범주: 일반 (U10).
SettingsPageGeneral = 0,
/// 설정 범주: 보기.
SettingsPageView = 0,
/// 설정 범주: 탐색 창.
SettingsPageSidebar = 0,
/// 설정 범주: 단축키.
SettingsPageKeys = 0,
/// 설정 범주: 실행 단축키.
SettingsPageLaunch = 0,
/// 설정 범주: 정보.
SettingsPageAbout = 0,
/// 설정 검색 상자 안내.
SettingsSearch = 0,
/// 범주 기본값 단추.
SettingsResetPage = 0,
/// 복원 방식 이름표.
SettingsRestoreLabel = 0,
/// 복원 방식: 묻기.
RestorePolicyAsk = 0,
/// 복원 방식: 항상.
RestorePolicyAlways = 0,
/// 복원 방식: 안 함.
RestorePolicyNever = 0,
/// 레이아웃 기억 체크.
SettingsRememberLayout = 0,
/// 기본 보기 이름표.
SettingsDefaultView = 0,
/// 따라가기 체크.
SidebarFollowLabel = 0,
/// 숨기기 체크.
SidebarHiddenLabel = 0,
/// 너비 이름표.
SidebarWidthLabel = 0,
/// 너비 오류.
SidebarWidthInvalid = 0,
/// 고정 목록 이름표.
SidebarPinsLabel = 0,
/// 고정 위로.
PinMoveUp = 0,
/// 고정 아래로.
PinMoveDown = 0,
/// 고정 제거.
PinRemove = 0,
/// 키 잡기 안내.
KeysCaptureHint = 0,
/// 행 선택 안내.
KeysPickRow = 0,
/// Win 조합 거절.
KeysWinRejected = 0,
/// 실행 단축키 잡기 안내.
LaunchCaptureHint = 0,
/// 정보: 버전, {0} = 버전.
AboutVersion = 1,
/// 정보: 라이선스.
AboutLicense = 0,
/// 정보: 설정 폴더.
AboutOpenSettings = 0,
/// 정보: 로그 폴더.
AboutOpenLogs = 0,
/// 취소 단추.
SettingsCancel = 0,
/// 맥락: 전역.
ContextGlobal = 0,
/// 맥락: 기본 보기.
ContextView = 0,
/// 맥락: 칼럼뷰.
ContextColumn = 0,
/// 맥락: 트리.
ContextTree = 0,
/// 맥락: 주소 표시줄.
ContextAddressBar = 0,
/// 맥락: 주소 입력.
ContextAddressEdit = 0,
/// 맥락: 검색창.
ContextSearch = 0,
/// 맥락: 이름 편집.
ContextNameEdit = 0,
/// 맥락: 기타.
ContextOther = 0,
/// 동작 이름: 뒤로.
ActionBack = 0,
/// 앞으로.
ActionForward = 0,
/// 위로.
ActionUp = 0,
/// 주소창.
ActionFocusAddress = 0,
/// 검색.
ActionFocusSearch = 0,
/// 새로 고침.
ActionRefresh = 0,
/// 중지 · 닫기.
ActionCancel = 0,
/// 보기 모드 (모드 이름).
ActionViewMode = 1,
/// 새 창.
ActionNewWindow = 0,
/// 창 닫기.
ActionCloseWindow = 0,
/// 포커스 순환.
ActionCycleFocus = 0,
/// 포커스 역순환.
ActionCycleFocusReverse = 0,
/// 실행 취소.
ActionUndo = 0,
/// 다시 실행.
ActionRedo = 0,
/// 파일 조작 (조작 이름).
ActionFile = 1,
/// 복사.
FileCopy = 0,
/// 잘라내기.
FileCut = 0,
/// 붙여넣기.
FilePaste = 0,
/// 이름 바꾸기.
FileRename = 0,
/// 삭제.
FileDelete = 0,
/// 영구 삭제.
FileDeletePermanent = 0,
/// 새 폴더.
FileNewFolder = 0,
/// 속성.
FileProperties = 0,
/// 메뉴.
FileContextMenu = 0,
/// 미리보기 창.
ActionTogglePreview = 0,
/// 세부 정보 창.
ActionToggleDetails = 0,
/// 레이아웃 (레이아웃 이름).
ActionLayout = 1,
/// pane 포커스 (번호).
ActionFocusPane = 1,
/// 다음 pane.
ActionCyclePane = 0,
/// 이전 pane.
ActionCyclePaneReverse = 0,
/// 복원 제안 (창 수).
RestoreOffer = 1,
/// 복원 단추.
RestoreAccept = 0,
/// 버리기 단추.
RestoreDiscard = 0,
/// 업데이트 받음 (U20 FR-65): {0} = 새 버전.
UpdateReady = 1,
/// 업데이트 배너 동작 단추.
UpdateRestart = 0,
/// 설정: 자동 업데이트 확인란.
SettingsAutoUpdate = 0,
/// 설정: Win+E 로 Winder 열기 확인란 (U21 FR-71).
SettingsWinE = 0,
/// Win+E 켬 안내.
WinEOn = 0,
/// Win+E 끔 안내 (Windows 탐색기로 되돌림).
WinEOff = 0,
/// Win+E 바꾸기 실패 (오류).
WinEFailed = 1,
/// 일부 pane 위치 실패.
RestorePartial = 0,
/// 설정 항목 대체 (항목, 백업 파일).
SettingsReplaced = 2,
/// 시작 폴더 없음 (경로).
StartFolderMissing = 1,
/// 설정 저장 실패 (오류).
SettingsSaveFailed = 1,
// ---------- 3 사이클 (U12 ~ U16) ----------
/// 동작 이름: 빠른 이동 (U12 FR-46).
ActionQuickJump = 0,
/// 빠른 이동 입력 안내.
QuickJumpHint = 0,
JumpTab = 2,
JumpCommand = 1,
JumpFull = 0,
/// 빠른 이동 결과 없음.
QuickJumpEmpty = 0,
/// 빠른 이동: 없어진 폴더 (경로).
QuickJumpMissing = 1,
/// 빠른 이동: 지금 연결할 수 없는 폴더 (경로).
QuickJumpUnreachable = 1,
/// 동작 이름: 새 탭 (U15 FR-51).
ActionNewTab = 0,
/// 동작 이름: 탭 닫기.
ActionReopenTab = 0,
        ActionCopyPane = 0,
        ActionMovePane = 0,
        UnpinTab = 0,
PinTab = 0,
DuplicateTab = 0,
CopyToPane = 2,
MoveToPane = 2,
ActionCloseTab = 0,
/// 동작 이름: 다음 탭.
ActionNextTab = 0,
/// 동작 이름: 이전 탭.
ActionPrevTab = 0,
/// 동작 이름: n 번째 탭.
ActionSelectTab = 1,
/// 동작 이름: 마지막 탭.
ActionLastTab = 0,
/// 동작 이름: 선택 폴더를 새 탭으로.
ActionOpenInNewTab = 0,
/// 설정: 열린 폴더까지 펼치기 (U14 FR-55).
SidebarExpandLabel = 0,
/// 탭 줄 [+] 툴팁.
TabNew = 0,
/// 탭 닫기 단추 툴팁.
TabClose = 0,
/// 설정: 테마 (U13 FR-53).
ThemeLabel = 0,
/// 테마: 시스템 설정 따르기.
ThemeSystem = 0,
/// 테마: 라이트.
ThemeLight = 0,
/// 테마: 다크.
ThemeDark = 0,
}

/// 문구 (현재 언어 = 한국어).
pub const fn text(key: StrKey) -> &'static str {
    ko::ko(key)
}

/// 자리 표시 (`{0}`, `{1}`, ...) 를 `args` 로 채운 문구 (BR-N-58).
///
/// 인수가 모자란 자리는 그대로 두고, 남는 인수는 버린다 (debug 빌드는 인수 수가 [`StrKey::args`] 와
/// 다르면 패닉해 시험에서 드러나게 한다).
pub fn text_with(key: StrKey, args: &[&str]) -> String {
    debug_assert_eq!(args.len(), key.args(), "argument count of {key:?}");
    fill_placeholders(text(key), args)
}

/// 문자열의 자리 표시 번호 목록 (나온 순서, 중복 포함). `{` 뒤에 숫자 1개 이상과 `}` 가 오는 것만.
pub fn placeholders(template: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && after.as_bytes().get(digits) == Some(&b'}') {
            if let Ok(n) = after[..digits].parse() {
                found.push(n);
            }
            rest = &after[digits + 1..];
        } else {
            rest = after;
        }
    }
    found
}

fn fill_placeholders(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let arg = (digits > 0 && after.as_bytes().get(digits) == Some(&b'}'))
            .then(|| after[..digits].parse::<usize>().ok())
            .flatten()
            .and_then(|n| args.get(n));
        match arg {
            Some(value) => {
                out.push_str(value);
                rest = &after[digits + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_in_order_and_unknown_braces_stay() {
        assert_eq!(fill_placeholders("{1}-{0}-{1}", &["a", "b"]), "b-a-b");
        assert_eq!(fill_placeholders("{x} {} {2}", &["a"]), "{x} {} {2}");
        assert_eq!(placeholders("{0} ({1}) {x} {10}"), vec![0, 1, 10]);
    }
}
