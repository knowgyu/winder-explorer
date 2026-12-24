#Requires -Version 7.0
<#
.SYNOPSIS
  Winder 폴더 측정 (U2 · U4, NFR-02 ~ 06, AC-03-5 · AC-10-3 · AC-13-6 · AC-15-3 · AC-28-2 · AC-33-2): 시험 폴더 ·
  시험 파일을 만들고 측정 모드 exe 를 시나리오마다 N회 (기본 10회) 새 프로세스로 실행해 중앙값 · 최소 · 최대를
  내고 판정한다.

.DESCRIPTION
  시험 파일 (%TEMP%\winder-measure\, 끝나면 삭제, 사용자 파일은 건드리지 않음):
  - U2
    - files-10000\  빈 파일 1만 개 (navigate · filter)
    - files-1000\   빈 파일 1천 개 (idle)
    - dirs-1000\    빈 하위 폴더 1천 개 (complete: 로컬 폴더 자동 완성)
    - zip-10000.zip 항목 1만 개 zip, zip-1gb.zip 1GB 파일 1개 zip (zip). Windows 기본 압축 기능
      (System.IO.Compression.ZipFile) 으로 만든다. 디스크 여유 공간 약 2.5GB 필요
  - U4 칼럼뷰 (LC-45, 칼럼뷰 시나리오 모두 합쳐 디스크 여유 약 400 MB 필요)
    - cols-1000\               하위 폴더 dir-01 ~ dir-50 (각각 빈 파일 file-0001.txt ~ file-1000.txt) + 빈 파일
                               file-001.txt ~ file-950.txt (column)
    - col-large\files-10000\   빈 파일 1만 개 (column-large)
    - col-watch\files-10000\   빈 파일 1만 개 (column-watch, 변경 생성기가 gen-00001.txt ... 를 만들고 회마다 지움)
    - deep\d01\d02\...\d12\    깊이 12 경로, 단계마다 빈 파일 file-001.txt ~ file-100.txt (column-deep).
                               column-idle 이 있으면 d12\files-10000\ (빈 파일 1만 개 + image.png) 추가
    - preview\                 preview-1.txt (100 MB 텍스트), preview-2.pdf (100 MB PDF: 최소 PDF 구조 + 큰 내용
                               흐름, 쪽마다 약 256 KB, 또는 -PdfPath 복사본), preview-3.png (1024 x 768 PNG, 스크립트가
                               바이트를 직접 기록) (column-preview)

  매회 `winder.exe --measure-folder <경로> --measure-scenario <이름> --measure-out <csv>` 로 실행한다 (idle ·
  column-idle 은 `--measure-idle <초>` 추가). 앱이 시나리오를 실행하고 CSV 1줄을 쓴 뒤 스스로 창을 닫는다 (계획 N23 ·
  C18, crates/winder-app/src/measure/folder.rs). 각 회는 앞 프로세스가 끝난 뒤 시작한다.

  칼럼뷰 시나리오 계약 (앱 = 계획 C18, <경로> = --measure-folder 값, 입력 흉내 = 칼럼뷰 명령 직접 발행):
  - column          <경로> = cols-1000. 칼럼뷰 전환 (첫 전환) -> 첫 하위 폴더 dir-01 선택 1회 + ↓ 20회 (150 ms 간격)
                    -> ↓ 키 반복 30 ms 간격 50회 -> 기본 보기 전환 후 칼럼뷰 두 번째 전환
  - column-large    <경로> = col-large. 칼럼뷰 전환 -> 첫 열에서 files-10000 선택 -> 그 열 첫 항목 그려짐 · 마지막
                    묶음 반영 -> 그 열 끝까지 스크롤
  - column-deep     <경로> = deep. 칼럼뷰 전환 (뿌리 = <경로>) -> 주소 이동 <경로>\d01\d02\...\d12 (경로는 이름으로
                    만듦, 열거하지 않음)
  - column-preview  <경로> = preview. 칼럼뷰 + 미리보기 창 -> preview-1.txt · preview-2.pdf · preview-3.png 를 이름
                    순으로 선택 (표시까지), 로딩 중 다른 항목 선택 (취소) 1회, 미리보기 창 켠 기본 보기에서 같은 선택 1회
  - column-watch    <경로> = col-watch. 칼럼뷰 전환 -> files-10000 선택 -> 다시 열거가 1회 이상 반영된 뒤 변경
                    알림이 5초 없으면 끝 (상한 = 앱 측정 한도 60초). 스크립트는 프로세스 시작 -WatchDelayMs 뒤부터
                    초당 20개 · 30초 (600개) 파일을 그 폴더에 만들고 마지막 생성 UTC 를 기록한다
  - column-idle     <경로> = deep, --measure-idle <초>. 칼럼뷰 전환 -> 주소 이동 <경로>\d01\...\d12\files-10000 ->
                    image.png 선택 (썸네일 · 미리보기 표시) -> 유휴 뒤 메모리
  - split           <경로> = files-1000. U5 레이아웃 2 좌우 -> 4 -> 2 상하 -> 3 -> 1 -> 4 (0.5 s 간격) -> pane 2 · 3 ·
                    4 · 1 활성 (0.2 s 간격)
  - split-drag      <경로> = files-1000. 4분할 -> 경계 끌기 60번 (16 ms 간격)
  - split-idle      <경로> = files-1000, --measure-idle <초>. 4분할 (pane 마다 1천 항목 자세히 보기) -> 유휴 뒤 메모리
  - split-fault     <경로> = files-1000, debug exe (-FaultExe). pane 4 열거 멈춤 -> 4분할 -> 다른 pane 활성 ->
                    2 좌우 -> 4 -> 멈춤 끔 -> 1 (NFR-06 격리)

  - tabs            <경로> = files-10000. 새 탭 -> 상위 폴더 -> 두 탭 오가기 10번 (0.5 s 간격)
  - tabs-idle       <경로> = files-1000, --measure-idle <초>. 탭 8개 -> 유휴 뒤 메모리

  CSV 열 (앱이 쓰는 이름, 시간 = ms, 메모리 = MB, 없는 값 = 빈 칸):
  - 공통: utc, profile (release | debug), pid, scenario, folder, ui_max_ms (시나리오 동안 UI 단일 작업 최대값,
    LC-06), pws_mb, private_mb (시나리오 끝)
  - navigate · zip: items_painted_ms (기본 보기 이동 호출 -> 항목이 보이고 그릴 창이 남지 않은 첫 시점),
    enum_done_ms (이동 호출 -> 기본 보기 EnumDone), items_first_ms, nav_complete_ms (참고)
  - filter: filter_painted_ms (마지막 필터 입력 -> 결과 반영 후 그릴 창 없음, 지연 150 ms 포함),
    filter_applied_ms (참고)
  - complete: completion_shown_ms (마지막 입력 -> 완성 목록 표시, 지연 100 ms 포함)
  - idle · column-idle: idle_pws_mb, idle_private_mb (측정 뒤 --measure-idle 초 유휴 후)
  - 참고 열 (N23 · N26, 판정 없음): items (끝났을 때 보기 항목 수), timed_out (앱 한도 60초 초과 = 1),
    filter_step_painted_ms (글자 사이 200ms 입력의 마지막 입력 -> 결과 반영), filter_thread (보기 필터 판정 호출
    스레드 ui | other | both | none), filter_ui_calls · filter_other_calls, filter_ui_ms_max · filter_other_ms_max
    (필터 변경 1회당 판정 시간 최대, N26 대안 판단), scroll_painted_ms (zip: 끝까지 스크롤 -> 그리기 끝)
  - U4 칼럼뷰 열 (C11 · C18 공통 계약, U2 열 뒤에 이 순서로 덧붙임. ui_max_ms · pws_mb 는 U2 열을 그대로 씀):
    switch_painted_ms (첫 전환 명령 -> 첫 열 첫 항목 그려짐), switch2_painted_ms (같은 실행 두 번째 전환),
    graphics_ready_ms (장치 준비 시작 -> 완료), graphics_ui_ms (UI 스레드 단계: 장치 컨텍스트 · 스왑 체인),
    graphics_path (worker | fallback | none), next_col_painted_ms (선택 명령 -> 다음 열 첫 항목 그려짐, 선택 21회
    중앙값), next_col_painted_max_ms (같은 21회 최대), col_first_painted_ms · col_enum_done_ms ·
    scroll_end_painted_ms (column-large: 선택 명령 기준 1만 항목 열 첫 항목 · 마지막 묶음 반영, 스크롤 명령 기준 끝까지
    스크롤 그려짐), deep_target_painted_ms · deep_all_ready_ms (column-deep: 주소 이동 명령 기준 대상 열 첫 항목 ·
    모든 열 Ready), preview_shown_ms (머묾 끝 -> 처리기 표시, 마지막 표시 선택), preview_unload_ms (취소 때 이전
    처리기 해제 완료), rescan_count · rescan_busy_ms (column-watch: 다시 열거 횟수 · 작업 스레드 점유 합),
    rescan_last_applied_utc (마지막 다시 열거 반영 시각, utc 열과 같은 형식 yyyy-MM-ddTHH:mm:ss.fffZ),
    probe_max_ms (ResponsivenessProbe 최장 무응답, 시나리오 구간)
  - U5 분할 열 (S15, U4 열 뒤): layout_painted_ms · layout_painted_max_ms (레이아웃 명령 -> 그릴 창 없음, 명령마다
    중앙값 · 최대), pane_first_item_ms · pane_first_item_max_ms (레이아웃 명령 -> 새로 보인 pane 첫 항목), split_panes
    (끝 레이아웃 pane 수), fault_pane (열거를 멈춘 pane 번호)
  - 스크립트 열 (칼럼뷰 시나리오, <Out 이름>-script.csv 에 pid 로 연결해 기록): prevhost_pws_mb (측정 중 시작된
    prevhost.exe 개인 작업 집합 합, 앱 프로세스가 살아 있던 마지막 표본), prevhost_count, gen_count ·
    gen_last_utc (column-watch 생성 수 · 마지막 생성 UTC), watch_settled_ms (rescan_last_applied_utc -
    gen_last_utc), watch_missed (마지막 생성 뒤 반영 없음 = 1)

  판정 (release 기준, 처음 -WarmupRuns 회는 기록만 하고 판정에서 뺌, idle · column-idle 은 1회):
  - navigate (NFR-02, AC-03-5): items_painted_ms 중앙값 <= 200, enum_done_ms 중앙값 <= 1000
  - filter (NFR-03, AC-10-3): filter_painted_ms 중앙값 <= 350, items 최대 <= 1 (AC-10-1 회귀: 필터가 실제로 거름)
  - complete (NFR-03 입력 지연): completion_shown_ms 중앙값 <= 300
  - idle (NFR-04 (1)): idle_pws_mb <= 100
  - zip (NFR-06): 시간 · 메모리는 기록만
  - column (NFR-05, NFR-03 첫 그리기): next_col_painted_ms 중앙값 <= 200, switch_painted_ms 중앙값 <= 300,
    switch2_painted_ms 중앙값 <= 200
  - column-large (NFR-02 칼럼뷰): col_first_painted_ms 중앙값 <= 200, col_enum_done_ms 중앙값 <= 1000
  - column-deep (NFR-02 · 05 깊은 경로): deep_target_painted_ms 중앙값 <= 200
  - column-preview (NFR-03 미리보기, AC-15-3 · AC-28-2): 시간 · 대리 프로세스 메모리는 기록만
  - column-watch (NFR-03 자동 갱신, AC-16-4): watch_settled_ms 중앙값 <= 2000, watch_missed 최대 <= 0
  - column-idle (NFR-04 (2)): idle_pws_mb <= 100 (prevhost_pws_mb 는 기록만)
  - split (NFR-03, AC-17-1): layout_painted_max_ms 최대 <= 100, pane_first_item_max_ms 최대 <= 300
  - split-drag (NFR-03): ui_max_ms 최대 <= 50
  - split-idle (NFR-04 (3)): idle_pws_mb <= 150
  - tabs (NFR-03): pane_first_item_ms 중앙값 <= 100, ui_max_ms 최대 <= 50
  - tabs-idle (NFR-04): idle_pws_mb <= 100
  - split-fault (NFR-06, debug 값): ui_max_ms 최대 <= 50
  - 모든 시나리오 (NFR-03): ui_max_ms 최대값 <= 50, 칼럼뷰 시나리오는 probe_max_ms 최대값 <= 50 도

  종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 디스크 여유 부족 · 시험 파일 생성 실패 ·
  측정 줄 없음 · 판정에 쓰는 열 없음).

.PARAMETER Scenario
  실행할 시나리오 (기본 전체: navigate, idle, filter, complete, zip, column, column-large, column-deep,
  column-preview, column-watch, column-idle, split, split-drag, split-idle, split-fault, tabs, tabs-idle).

.PARAMETER FaultExe
  split-fault 에 쓸 debug exe (기본 target\debug\winder.exe, 열거 멈춤 주입은 debug 빌드 전용).

.PARAMETER Runs
  시나리오마다 반복 횟수 (기본 10, idle · column-idle 제외).

.PARAMETER WarmupRuns
  시나리오마다 판정에서 뺄 처음 회 수 (기본 1, 캐시가 차가운 첫 회 = 기록만, NFR-02).

.PARAMETER IdleSeconds
  idle · column-idle 시나리오의 유휴 시간 (기본 60, NFR-04).

.PARAMETER Exe
  측정할 exe (기본 target\release\winder.exe).

.PARAMETER Build
  측정 전에 cargo build --release -p winder-app 실행.

.PARAMETER Out
  CSV 경로 (기본 %TEMP%\winder-folder-<UTC 시각>.csv, 시험 폴더 밖). 이미 있으면 덧붙인다. 스크립트 열은
  같은 폴더의 <이름>-script.csv.

.PARAMETER PauseMs
  각 회 사이 쉬는 시간 (기본 1000 ms).

.PARAMETER KeepFiles
  끝난 뒤 시험 파일을 지우지 않음 (같은 파일로 다시 잴 때).

.PARAMETER CheckFixtures
  작은 크기의 시험 파일만 만들어 구조를 확인하고 지운 뒤 끝냄 (exe 를 실행하지 않음, 잠긴 PC 에서도 가능).
  이름 · 폴더 구조는 측정과 같고 개수 · 크기만 줄임 (1만 개 -> 200개, 100 MB -> 1 MB, 1GB zip -> 1 MB, 깊이 12 는
  그대로). PDF 구조 · PNG 디코딩 · 변경 생성기 (1초) · 메모리 읽기도 확인한다.

.PARAMETER PdfPath
  column-preview 의 PDF 로 스크립트 생성 PDF 대신 쓸 파일 (복사해서 씀, 원본은 건드리지 않음). 생성 PDF 를
  미리보기 처리기가 거부할 때 실제 큰 PDF 로 다시 잰다 (계획 결정 7).

.PARAMETER WatchDelayMs
  column-watch 에서 프로세스 시작부터 변경 생성 시작까지 (기본 5000 ms, 앱이 files-10000 열을 연 뒤가 되도록).

.EXAMPLE
  pwsh -NoProfile -File tools/measure-folder.ps1 -Build
  pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario navigate,filter -Runs 10
  pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario idle -IdleSeconds 60
  pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario column,column-large,column-deep,column-preview
  pwsh -NoProfile -File tools/measure-folder.ps1 -Scenario column-preview -PdfPath D:\docs\big.pdf
  pwsh -NoProfile -File tools/measure-folder.ps1 -CheckFixtures
#>
[CmdletBinding()]
param(
    [ValidateSet('navigate', 'idle', 'filter', 'complete', 'zip',
        'column', 'column-large', 'column-deep', 'column-preview', 'column-watch', 'column-idle',
        'split', 'split-drag', 'split-idle', 'split-fault', 'tabs', 'tabs-idle')]
    [string[]]$Scenario = @('navigate', 'idle', 'filter', 'complete', 'zip',
        'column', 'column-large', 'column-deep', 'column-preview', 'column-watch', 'column-idle',
        'split', 'split-drag', 'split-idle', 'split-fault', 'tabs', 'tabs-idle'),
    [string]$FaultExe = '',
    [ValidateRange(1, 1000)][int]$Runs = 10,
    [ValidateRange(0, 100)][int]$WarmupRuns = 1,
    [ValidateRange(1, 3600)][int]$IdleSeconds = 60,
    [string]$Exe = '',
    [switch]$Build,
    [string]$Out = '',
    [ValidateRange(0, 60000)][int]$PauseMs = 1000,
    [switch]$KeepFiles,
    [switch]$CheckFixtures,
    [string]$PdfPath = '',
    [ValidateRange(0, 30000)][int]$WatchDelayMs = 5000
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path ([System.IO.Path]::GetTempPath()) 'winder-measure'
if (-not $Exe) { $Exe = Join-Path $root 'target\release\winder.exe' }
if (-not $FaultExe) { $FaultExe = Join-Path $root 'target\debug\winder.exe' }
if (-not $Out) {
    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssZ')
    $Out = Join-Path ([System.IO.Path]::GetTempPath()) "winder-folder-$stamp.csv"
}
$scriptOut = Join-Path (Split-Path -Parent ([System.IO.Path]::GetFullPath($Out))) (
    [System.IO.Path]::GetFileNameWithoutExtension($Out) + '-script.csv')
$invariant = [System.Globalization.CultureInfo]::InvariantCulture
$columnScenarios = @('column', 'column-large', 'column-deep', 'column-preview', 'column-watch', 'column-idle')

# Fixture sizes: names and layout never change, -CheckFixtures only shrinks counts and sizes.
$scale = if ($CheckFixtures) {
    @{ Files10k = 200; Files1k = 50; Dirs1k = 20; ZipBigMB = 1; ColsDirs = 3; ColsDirFiles = 10; ColsFiles = 5
        DeepDepth = 12; DeepFiles = 3; TextMB = 1; PdfMB = 1; WatchSeconds = 1; WatchRate = 20 }
} else {
    @{ Files10k = 10000; Files1k = 1000; Dirs1k = 1000; ZipBigMB = 1024; ColsDirs = 50; ColsDirFiles = 1000
        ColsFiles = 950; DeepDepth = 12; DeepFiles = 100; TextMB = 100; PdfMB = 100; WatchSeconds = 30; WatchRate = 20 }
}

# Fixture paths per scenario. zip runs once per archive.
$fixtures = @{
    Files10k = Join-Path $work 'files-10000'
    Files1k  = Join-Path $work 'files-1000'
    Dirs1k   = Join-Path $work 'dirs-1000'
    Zip10k   = Join-Path $work 'zip-10000.zip'
    Zip1Gb   = Join-Path $work 'zip-1gb.zip'
    Cols1k   = Join-Path $work 'cols-1000'
    ColLarge = Join-Path $work 'col-large'
    ColWatch = Join-Path $work 'col-watch'
    Deep     = Join-Path $work 'deep'
    Preview  = Join-Path $work 'preview'
}
$deepRelative = (1..$scale.DeepDepth | ForEach-Object { 'd{0:D2}' -f $_ }) -join '\'
$deepTarget = Join-Path $fixtures.Deep $deepRelative
$watchDir = Join-Path $fixtures.ColWatch 'files-10000'

function New-EmptyFiles {
    param([string]$Dir, [int]$Count, [string]$Format = 'file-{0:D5}.txt')
    [System.IO.Directory]::CreateDirectory($Dir) | Out-Null
    for ($i = 1; $i -le $Count; $i++) {
        [System.IO.File]::Create((Join-Path $Dir ($Format -f $i))).Dispose()
    }
}

# Plain ASCII text, CRLF lines, exactly $Bytes long.
function New-TextFile {
    param([string]$Path, [long]$Bytes)
    $builder = [System.Text.StringBuilder]::new()
    $line = 0
    while ($builder.Length -lt 1MB) {
        $line++
        [void]$builder.AppendFormat($invariant, "{0:D6} Winder measure text. The quick brown fox jumps over the lazy dog 0123456789.`r`n", $line)
    }
    $block = [System.Text.Encoding]::ASCII.GetBytes($builder.ToString())
    $stream = [System.IO.FileStream]::new($Path, 'Create', 'Write', 'None', 1MB)
    try {
        for ([long]$left = $Bytes; $left -gt 0; $left -= $block.Length) {
            $stream.Write($block, 0, [int][Math]::Min($left, $block.Length))
        }
    } finally {
        $stream.Dispose()
    }
}

# Minimal PDF 1.4: catalog, page tree, one Type1 font, then one page per ~256 KB with an uncompressed content
# stream of text lines (the large content), classic xref table and trailer.
function New-PdfFile {
    param([string]$Path, [long]$Bytes)
    $ascii = [System.Text.Encoding]::ASCII
    $pageBytes = 256KB
    $pages = [int][Math]::Max(1, [Math]::Round($Bytes / $pageBytes))
    $builder = [System.Text.StringBuilder]::new()
    for ($n = 0; $builder.Length -lt $pageBytes - 256; $n++) {
        [void]$builder.AppendFormat($invariant, "BT /F1 7 Tf 36 {0} Td (Winder measure sample line {1:D5}: the quick brown fox jumps over the lazy dog) Tj ET`n",
            (750 - ($n % 92) * 8), $n)
    }
    $body = $ascii.GetBytes($builder.ToString())
    $objects = 3 + 2 * $pages
    $offsets = [long[]]::new($objects + 1)
    $stream = [System.IO.FileStream]::new($Path, 'Create', 'Write', 'None', 1MB)
    try {
        $put = {
            param([string]$Text)
            $bytes = $ascii.GetBytes($Text)
            $stream.Write($bytes, 0, $bytes.Length)
        }
        & $put "%PDF-1.4`n%"
        $stream.Write([byte[]](0xE2, 0xE3, 0xCF, 0xD3, 0x0A), 0, 5)
        $offsets[1] = $stream.Position
        & $put "1 0 obj`n<< /Type /Catalog /Pages 2 0 R >>`nendobj`n"
        $kids = (0..($pages - 1) | ForEach-Object { '{0} 0 R' -f (4 + 2 * $_) }) -join ' '
        $offsets[2] = $stream.Position
        & $put "2 0 obj`n<< /Type /Pages /Kids [$kids] /Count $pages >>`nendobj`n"
        $offsets[3] = $stream.Position
        & $put "3 0 obj`n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>`nendobj`n"
        for ($p = 0; $p -lt $pages; $p++) {
            $pageObj = 4 + 2 * $p
            $contentObj = $pageObj + 1
            $offsets[$pageObj] = $stream.Position
            & $put ("$pageObj 0 obj`n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] " +
                "/Resources << /Font << /F1 3 0 R >> >> /Contents $contentObj 0 R >>`nendobj`n")
            $head = $ascii.GetBytes("BT /F1 14 Tf 36 770 Td (Winder measure page $($p + 1) of $pages) Tj ET`n")
            $offsets[$contentObj] = $stream.Position
            & $put "$contentObj 0 obj`n<< /Length $($head.Length + $body.Length) >>`nstream`n"
            $stream.Write($head, 0, $head.Length)
            $stream.Write($body, 0, $body.Length)
            & $put "`nendstream`nendobj`n"
        }
        $xref = $stream.Position
        $table = [System.Text.StringBuilder]::new()
        [void]$table.Append("xref`n0 $($objects + 1)`n0000000000 65535 f`r`n")
        for ($i = 1; $i -le $objects; $i++) { [void]$table.AppendFormat($invariant, "{0:D10} 00000 n`r`n", $offsets[$i]) }
        [void]$table.Append("trailer`n<< /Size $($objects + 1) /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n")
        & $put $table.ToString()
    } finally {
        $stream.Dispose()
    }
}

$script:crcTable = $null
function Get-Crc32 {
    param([byte[]]$Bytes)
    if (-not $script:crcTable) {
        $script:crcTable = [uint32[]]::new(256)
        for ($n = 0; $n -lt 256; $n++) {
            [uint32]$c = $n
            for ($k = 0; $k -lt 8; $k++) {
                if ($c -band 1) { $c = [uint32]3988292384 -bxor ($c -shr 1) } else { $c = $c -shr 1 }
            }
            $script:crcTable[$n] = $c
        }
    }
    [uint32]$crc = [uint32]::MaxValue
    foreach ($b in $Bytes) { $crc = $script:crcTable[($crc -bxor $b) -band 0xFF] -bxor ($crc -shr 8) }
    return [uint32]($crc -bxor [uint32]::MaxValue)
}

function ConvertTo-BigEndian {
    param([uint32]$Value)
    return [byte[]]((($Value -shr 24) -band 0xFF), (($Value -shr 16) -band 0xFF), (($Value -shr 8) -band 0xFF), ($Value -band 0xFF))
}

# PNG written byte by byte: 8-bit RGB, every row uses filter 1 (Sub) so one template row is enough
# (R = x mod 256, G = y mod 256, B = 128).
function New-PngFile {
    param([string]$Path, [int]$Width = 1024, [int]$Height = 768)
    $row = [byte[]]::new(1 + 3 * $Width)
    $row[0] = 1
    $row[3] = 128
    for ($x = 1; $x -lt $Width; $x++) { $row[1 + 3 * $x] = 1 }
    $raw = [System.IO.MemoryStream]::new()
    $zlib = [System.IO.Compression.ZLibStream]::new($raw, [System.IO.Compression.CompressionLevel]::Optimal, $true)
    for ($y = 0; $y -lt $Height; $y++) {
        $row[2] = [byte]($y % 256)
        $zlib.Write($row, 0, $row.Length)
    }
    $zlib.Dispose()
    $ihdr = [byte[]]((ConvertTo-BigEndian $Width) + (ConvertTo-BigEndian $Height) + [byte[]](8, 2, 0, 0, 0))
    $file = [System.IO.MemoryStream]::new()
    $file.Write([byte[]](0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A), 0, 8)
    foreach ($chunk in @(@('IHDR', $ihdr), @('IDAT', $raw.ToArray()), @('IEND', [byte[]]::new(0)))) {
        $typed = [byte[]]([System.Text.Encoding]::ASCII.GetBytes($chunk[0]) + $chunk[1])
        $file.Write((ConvertTo-BigEndian $chunk[1].Length), 0, 4)
        $file.Write($typed, 0, $typed.Length)
        $file.Write((ConvertTo-BigEndian (Get-Crc32 $typed)), 0, 4)
    }
    [System.IO.File]::WriteAllBytes($Path, $file.ToArray())
}

# Bytes the fixtures need (files counted at 1 KB of file system overhead each) plus a 100 MB margin.
function Get-RequiredByte {
    param([string[]]$Needed)
    [long]$files = 0
    [long]$bytes = 100MB
    if ($Needed | Where-Object { $_ -in @('navigate', 'filter', 'zip', 'tabs') }) { $files += $scale.Files10k }
    if ($Needed | Where-Object { $_ -in @('idle', 'tabs-idle') -or $_ -like 'split*' }) { $files += $scale.Files1k }
    if ($Needed -contains 'complete') { $files += $scale.Dirs1k }
    if ($Needed -contains 'zip') { $bytes += 2 * $scale.ZipBigMB * 1MB }
    if ($Needed -contains 'column') { $files += $scale.ColsDirs * ($scale.ColsDirFiles + 1) + $scale.ColsFiles }
    if ($Needed -contains 'column-large') { $files += $scale.Files10k }
    if ($Needed -contains 'column-watch') { $files += $scale.Files10k + $scale.WatchSeconds * $scale.WatchRate }
    if ($Needed | Where-Object { $_ -in @('column-deep', 'column-idle') }) { $files += $scale.DeepDepth * ($scale.DeepFiles + 1) }
    if ($Needed -contains 'column-idle') { $files += $scale.Files10k + 1; $bytes += 1MB }
    if ($Needed -contains 'column-preview') {
        $pdf = if ($PdfPath -and -not $CheckFixtures) { (Get-Item -LiteralPath $PdfPath).Length } else { $scale.PdfMB * 1MB }
        $bytes += $scale.TextMB * 1MB + $pdf + 1MB
    }
    return $bytes + $files * 1KB
}

# Prints the free / needed space and returns false when the drive of the fixture folder is short.
function Test-DiskSpace {
    param([string[]]$Needed)
    $need = Get-RequiredByte -Needed $Needed
    $drive = [System.IO.DriveInfo]::new([System.IO.Path]::GetPathRoot($work))
    $free = $drive.AvailableFreeSpace
    $line = '디스크 여유 {0:N0} MB, 필요 {1:N0} MB ({2})' -f ($free / 1MB), ($need / 1MB), $drive.Name
    if ($free -lt $need) {
        Write-Host "디스크 여유 부족: $line" -ForegroundColor Red
        Write-Host '   시험 파일을 만들지 않고 멈춤. 공간을 비우거나 -Scenario 로 범위를 줄여 다시 실행' -ForegroundColor Red
        return $false
    }
    Write-Host "   $line"
    return $true
}

function New-Fixture {
    param([string[]]$Needed)
    if (Test-Path -LiteralPath $work) { Remove-Fixture }
    [System.IO.Directory]::CreateDirectory($work) | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    if ($Needed -contains 'navigate' -or $Needed -contains 'filter' -or $Needed -contains 'zip' -or $Needed -contains 'tabs') {
        New-EmptyFiles -Dir $fixtures.Files10k -Count $scale.Files10k
    }
    if ($Needed | Where-Object { $_ -in @('idle', 'tabs-idle') -or $_ -like 'split*' }) {
        New-EmptyFiles -Dir $fixtures.Files1k -Count $scale.Files1k
    }
    if ($Needed -contains 'complete') {
        [System.IO.Directory]::CreateDirectory($fixtures.Dirs1k) | Out-Null
        for ($i = 1; $i -le $scale.Dirs1k; $i++) {
            [System.IO.Directory]::CreateDirectory((Join-Path $fixtures.Dirs1k ('dir-{0:D4}' -f $i))) | Out-Null
        }
    }
    if ($Needed -contains 'zip') {
        [System.IO.Compression.ZipFile]::CreateFromDirectory($fixtures.Files10k, $fixtures.Zip10k,
            [System.IO.Compression.CompressionLevel]::Optimal, $false)
        # 1GB file: a 1 MB pseudo-random block repeated (farther apart than the 32 KB deflate window, so
        # the archive stays about 1 GB like a real large file).
        $bigDir = Join-Path $work 'big'
        [System.IO.Directory]::CreateDirectory($bigDir) | Out-Null
        $block = [byte[]]::new(1MB)
        [System.Random]::new(20261208).NextBytes($block)
        $stream = [System.IO.File]::Create((Join-Path $bigDir 'big-1gb.bin'))
        try {
            for ($i = 0; $i -lt $scale.ZipBigMB; $i++) { $stream.Write($block, 0, $block.Length) }
        } finally {
            $stream.Dispose()
        }
        [System.IO.Compression.ZipFile]::CreateFromDirectory($bigDir, $fixtures.Zip1Gb,
            [System.IO.Compression.CompressionLevel]::Fastest, $false)
        Remove-Item -LiteralPath $bigDir -Recurse -Force
    }
    if ($Needed -contains 'column') {
        for ($d = 1; $d -le $scale.ColsDirs; $d++) {
            New-EmptyFiles -Dir (Join-Path $fixtures.Cols1k ('dir-{0:D2}' -f $d)) -Count $scale.ColsDirFiles -Format 'file-{0:D4}.txt'
        }
        New-EmptyFiles -Dir $fixtures.Cols1k -Count $scale.ColsFiles -Format 'file-{0:D3}.txt'
    }
    if ($Needed -contains 'column-large') {
        New-EmptyFiles -Dir (Join-Path $fixtures.ColLarge 'files-10000') -Count $scale.Files10k
    }
    if ($Needed -contains 'column-watch') { New-EmptyFiles -Dir $watchDir -Count $scale.Files10k }
    if ($Needed | Where-Object { $_ -in @('column-deep', 'column-idle') }) {
        $dir = $fixtures.Deep
        for ($level = 1; $level -le $scale.DeepDepth; $level++) {
            $dir = Join-Path $dir ('d{0:D2}' -f $level)
            New-EmptyFiles -Dir $dir -Count $scale.DeepFiles -Format 'file-{0:D3}.txt'
        }
        if ($Needed -contains 'column-idle') {
            $big = Join-Path $deepTarget 'files-10000'
            New-EmptyFiles -Dir $big -Count $scale.Files10k
            New-PngFile -Path (Join-Path $big 'image.png')
        }
    }
    if ($Needed -contains 'column-preview') {
        [System.IO.Directory]::CreateDirectory($fixtures.Preview) | Out-Null
        New-TextFile -Path (Join-Path $fixtures.Preview 'preview-1.txt') -Bytes ($scale.TextMB * 1MB)
        $pdf = Join-Path $fixtures.Preview 'preview-2.pdf'
        if ($PdfPath -and -not $CheckFixtures) {
            Copy-Item -LiteralPath $PdfPath -Destination $pdf
        } else {
            New-PdfFile -Path $pdf -Bytes ($scale.PdfMB * 1MB)
        }
        New-PngFile -Path (Join-Path $fixtures.Preview 'preview-3.png')
    }
    Write-Host ('   시험 파일 생성 {0:N1} s: {1}' -f $timer.Elapsed.TotalSeconds, $work)
}

function Remove-Fixture {
    for ($i = 0; $i -lt 20; $i++) {
        try {
            if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
            return
        } catch {
            Start-Sleep -Milliseconds 250
        }
    }
    Write-Host "시험 파일을 지우지 못함: $work" -ForegroundColor Yellow
}

# PrivateWorkingSetSize (PROCESS_MEMORY_COUNTERS_EX2, the value the app writes as pws_mb), -1 if unreadable.
function Get-PrivateWorkingSet {
    param([int]$ProcessId)
    if (-not ('WinderMeasureMemory' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WinderMeasureMemory {
    [StructLayout(LayoutKind.Sequential)]
    private struct Counters {
        public uint cb; public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize; public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage; public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage; public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage; public UIntPtr PeakPagefileUsage;
        public UIntPtr PrivateUsage; public UIntPtr PrivateWorkingSetSize; public ulong SharedCommitUsage;
    }
    [DllImport("kernel32.dll", SetLastError = true)] private static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", EntryPoint = "K32GetProcessMemoryInfo")] private static extern bool GetProcessMemoryInfo(IntPtr process, ref Counters counters, uint cb);
    public static long PrivateWorkingSet(int pid) {
        IntPtr handle = OpenProcess(0x1000 | 0x0010, false, (uint)pid);
        if (handle == IntPtr.Zero) handle = OpenProcess(0x1000, false, (uint)pid);
        if (handle == IntPtr.Zero) return -1;
        try {
            var counters = new Counters();
            counters.cb = (uint)Marshal.SizeOf(typeof(Counters));
            return GetProcessMemoryInfo(handle, ref counters, counters.cb) ? (long)counters.PrivateWorkingSetSize.ToUInt64() : -1;
        } finally { CloseHandle(handle); }
    }
}
'@
    }
    return [WinderMeasureMemory]::PrivateWorkingSet($ProcessId)
}

# Preview surrogates started since $Since: summed private working set (MB) and count.
function Get-PrevhostSample {
    param([DateTime]$Since)
    $mb = 0.0
    $count = 0
    foreach ($process in @(Get-Process -Name 'prevhost' -ErrorAction SilentlyContinue)) {
        try {
            if ($process.StartTime -lt $Since) { continue }
            $bytes = Get-PrivateWorkingSet -ProcessId $process.Id
            if ($bytes -ge 0) { $mb += $bytes / 1MB; $count++ }
        } catch {
            continue
        } finally {
            $process.Dispose()
        }
    }
    return [pscustomobject]@{ Mb = $mb; Count = $count }
}

# column-watch change generator: Count files, one every IntervalMs, the first DelayMs after the loop starts.
function New-Generator {
    param([string]$Dir, [int]$DelayMs)
    return [pscustomobject]@{
        Dir = $Dir; DelayMs = $DelayMs; Count = $scale.WatchSeconds * $scale.WatchRate
        IntervalMs = 1000.0 / $scale.WatchRate; Created = 0; LastUtc = $null
    }
}

function Remove-Generated {
    param([string]$Dir)
    Get-ChildItem -LiteralPath $Dir -Filter 'gen-*.txt' -File | Remove-Item -Force
}

# Waits for $Process (or, without one, for the generator to finish) while stepping the generator and sampling
# preview surrogates once a second. Returns the timed-out flag and the last surrogate sample.
function Wait-Run {
    param([System.Diagnostics.Process]$Process, [object]$Generator, [int]$TimeoutMs, [object]$SampleSince)
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $nextSample = 0
    $sample = $null
    $timedOut = $false
    while ($true) {
        if ($Process) {
            if ($Process.HasExited) { break }
        } elseif (-not $Generator -or $Generator.Created -ge $Generator.Count) {
            break
        }
        $now = $clock.ElapsedMilliseconds
        if ($now -gt $TimeoutMs) {
            if ($Process) { $Process.Kill(); $Process.WaitForExit() }
            $timedOut = $true
            break
        }
        if ($Generator -and $Generator.Created -lt $Generator.Count -and
            $now -ge $Generator.DelayMs + $Generator.Created * $Generator.IntervalMs) {
            $Generator.Created++
            [System.IO.File]::Create((Join-Path $Generator.Dir ('gen-{0:D5}.txt' -f $Generator.Created))).Dispose()
            $Generator.LastUtc = [DateTime]::UtcNow
            continue
        }
        if ($null -ne $SampleSince -and $now -ge $nextSample) {
            $sample = Get-PrevhostSample -Since $SampleSince
            $nextSample = $now + 1000
        }
        Start-Sleep -Milliseconds 10
    }
    return [pscustomobject]@{ TimedOut = $timedOut; Sample = $sample }
}

# One measured run. ExitCode -1 = timeout, killed.
function Invoke-MeasureRun {
    param([string]$Folder, [string]$Name, [int]$Idle, [object]$Generator, [object]$SampleSince)
    $info = [System.Diagnostics.ProcessStartInfo]::new($Exe)
    $info.UseShellExecute = $false
    # ArgumentList quotes each value (paths with spaces / Korean).
    foreach ($arg in @('--measure-folder', $Folder, '--measure-scenario', $Name, '--measure-out', $Out)) {
        $info.ArgumentList.Add($arg)
    }
    if ($Idle -gt 0) {
        $info.ArgumentList.Add('--measure-idle')
        $info.ArgumentList.Add([string]$Idle)
    }
    $process = [System.Diagnostics.Process]::Start($info)
    try {
        $wait = Wait-Run -Process $process -Generator $Generator -TimeoutMs ((120 + $Idle) * 1000) -SampleSince $SampleSince
        $code = if ($wait.TimedOut) { -1 } else { $process.ExitCode }
        return [pscustomobject]@{ ExitCode = $code; Pid = $process.Id; Sample = $wait.Sample }
    } finally {
        $process.Dispose()
    }
}

function Get-RowCount {
    if (-not (Test-Path -LiteralPath $Out)) { return 0 }
    return @(Import-Csv -LiteralPath $Out).Count
}

function Format-Cell {
    param($Value)
    if ($null -eq $Value) { return '' }
    if ($Value -is [double]) { return $Value.ToString('0.0', $invariant) }
    return [string]$Value
}

# Runs one scenario on one folder $Count times and returns the new CSV rows. Column scenarios also record
# the script columns (preview surrogate memory, change generator) to $scriptOut and add them to the rows.
function Invoke-Scenario {
    param([string]$Name, [string]$Folder, [int]$Count, [int]$Idle)
    Write-Host "== $Name x $Count : $Folder" -ForegroundColor Cyan
    $column = $columnScenarios -contains $Name
    $since = if ($column) { [DateTime]::Now } else { $null }
    $before = Get-RowCount
    $extra = @{}
    for ($i = 1; $i -le $Count; $i++) {
        $generator = if ($Name -eq 'column-watch') { New-Generator -Dir $watchDir -DelayMs $WatchDelayMs } else { $null }
        $run = Invoke-MeasureRun -Folder $Folder -Name $Name -Idle $Idle -Generator $generator -SampleSince $since
        if ($run.ExitCode -ne 0) {
            Write-Host "   $i 회: 종료 코드 $($run.ExitCode)" -ForegroundColor Yellow
        } else {
            Write-Host "   $i 회: 완료"
        }
        if ($column) {
            $cells = [ordered]@{
                utc = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ', $invariant); scenario = $Name; run = $i
                pid = $run.Pid; exit_code = $run.ExitCode
                prevhost_pws_mb = if ($run.Sample -and $run.Sample.Count -gt 0) { $run.Sample.Mb } else { $null }
                prevhost_count = if ($run.Sample) { $run.Sample.Count } else { 0 }
                gen_count = $null; gen_last_utc = $null; watch_settled_ms = $null; watch_missed = $null
            }
            if ($generator) {
                $cells.gen_count = $generator.Created
                if ($generator.LastUtc) {
                    $cells.gen_last_utc = $generator.LastUtc.ToString('yyyy-MM-ddTHH:mm:ss.fffZ', $invariant)
                    $row = if (Test-Path -LiteralPath $Out) { Import-Csv -LiteralPath $Out | Where-Object { $_.pid -eq [string]$run.Pid } | Select-Object -Last 1 }
                    $applied = if ($row) { $row.rescan_last_applied_utc } else { $null }
                    if ($applied) {
                        $appliedUtc = [DateTime]::Parse($applied, $invariant, [System.Globalization.DateTimeStyles]'AdjustToUniversal, AssumeUniversal')
                        $settled = ($appliedUtc - $generator.LastUtc).TotalMilliseconds
                        if ($settled -ge 0) {
                            $cells.watch_settled_ms = $settled
                            $cells.watch_missed = 0
                        } else {
                            $cells.watch_missed = 1
                        }
                    } elseif ($row) {
                        $cells.watch_missed = 1
                    }
                }
                Remove-Generated -Dir $generator.Dir
            }
            $line = [pscustomobject]@{}
            foreach ($key in $cells.Keys) { $line | Add-Member -NotePropertyName $key -NotePropertyValue (Format-Cell $cells[$key]) }
            $line | Export-Csv -LiteralPath $scriptOut -Append -Encoding utf8
            $extra[[string]$run.Pid] = $line
        }
        Start-Sleep -Milliseconds $PauseMs
    }
    if (-not (Test-Path -LiteralPath $Out)) { return @() }
    $rows = @(Import-Csv -LiteralPath $Out | Select-Object -Skip $before)
    foreach ($row in $rows) {
        $line = $extra[[string]$row.pid]
        if (-not $line) { continue }
        foreach ($key in @('prevhost_pws_mb', 'prevhost_count', 'gen_count', 'gen_last_utc', 'watch_settled_ms', 'watch_missed')) {
            $row | Add-Member -NotePropertyName $key -NotePropertyValue $line.$key -Force
        }
    }
    return $rows
}

function Get-Median {
    param([double[]]$Values)
    if ($Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $mid = [int][Math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2
}

function Get-Column {
    param([object[]]$Rows, [string]$Name)
    return @($Rows | ForEach-Object { $_.$Name } | Where-Object { $_ -ne $null -and $_ -ne '' } |
        ForEach-Object { [double]::Parse($_, $invariant) })
}

function Format-Value {
    param($Value)
    if ($null -eq $Value) { return '-' }
    return '{0:N1}' -f $Value
}

# Prints median / min / max for the listed columns.
function Show-Table {
    param([object[]]$Rows, [object[]]$Metrics)
    $table = foreach ($m in $Metrics) {
        $values = Get-Column -Rows $Rows -Name $m[0]
        [pscustomobject]@{
            '지표'   = $m[1]
            '중앙값' = Format-Value (Get-Median $values)
            '최소'   = if ($values.Count) { Format-Value ($values | Measure-Object -Minimum).Minimum } else { '-' }
            '최대'   = if ($values.Count) { Format-Value ($values | Measure-Object -Maximum).Maximum } else { '-' }
            'n'      = $values.Count
        }
    }
    $table | Format-Table -AutoSize | Out-Host
}

$script:failed = $false
$script:broken = $false

# Judges one column: Kind = median | max, Limit in the column's unit.
function Test-Limit {
    param([object[]]$Rows, [string]$Column, [string]$Kind, [double]$Limit, [string]$Label)
    $values = Get-Column -Rows $Rows -Name $Column
    if ($values.Count -eq 0) {
        Write-Host "측정 실패: $Label ($Column 값 없음)" -ForegroundColor Red
        $script:broken = $true
        return
    }
    $value = if ($Kind -eq 'max') { ($values | Measure-Object -Maximum).Maximum } else { Get-Median $values }
    $line = '{0}: {1} {2:N1} (기준 <= {3})' -f $Label, $Kind, $value, $Limit
    if ($value -le $Limit) {
        Write-Host "통과 $line" -ForegroundColor Green
    } else {
        Write-Host "실패 $line" -ForegroundColor Red
        $script:failed = $true
    }
}

function Select-Judged {
    param([object[]]$Rows)
    if ($Rows.Count -le $WarmupRuns) { return @($Rows) }
    return @($Rows | Select-Object -Skip $WarmupRuns)
}

# NFR-03 for every column scenario: LC-06 maximum and the longest unresponsive span.
function Test-ColumnResponsive {
    param([object[]]$Rows, [string]$Name)
    Test-Limit $Rows 'ui_max_ms' 'max' 50 "NFR-03 UI 단일 작업 ($Name)"
    Test-Limit $Rows 'probe_max_ms' 'max' 50 "NFR-03 최장 무응답 ($Name)"
}

$timingMetrics = @(
    @('items_first_ms', '항목 처음 보임 (참고)'),
    @('items_painted_ms', '첫 화면: 항목 그리기 끝'),
    @('nav_complete_ms', '이동 완료 이벤트 (참고)'),
    @('enum_done_ms', '전체 열거 (EnumDone)'),
    @('ui_max_ms', 'UI 단일 작업 최대'),
    @('pws_mb', 'PrivateWorkingSetSize (MB)'),
    @('private_mb', 'PrivateUsage (MB)')
)
$responsiveMetrics = @(
    @('ui_max_ms', 'UI 단일 작업 최대'),
    @('probe_max_ms', '최장 무응답 (ResponsivenessProbe)'),
    @('pws_mb', 'PrivateWorkingSetSize (MB)')
)

# -CheckFixtures: structure checks on the small fixtures. Returns the problems found.
function Test-Fixture {
    param([string[]]$Needed)
    $problems = @()
    $countFiles = { param([string]$Dir) @(Get-ChildItem -LiteralPath $Dir -File).Count }
    if ($Needed -contains 'column') {
        $dirs = @(Get-ChildItem -LiteralPath $fixtures.Cols1k -Directory)
        if ($dirs.Count -ne $scale.ColsDirs) { $problems += "cols-1000 하위 폴더 $($dirs.Count)개 (기대 $($scale.ColsDirs))" }
        foreach ($dir in $dirs) {
            $n = & $countFiles $dir.FullName
            if ($n -ne $scale.ColsDirFiles) { $problems += "cols-1000\$($dir.Name) 파일 $n개 (기대 $($scale.ColsDirFiles))" }
        }
        $n = & $countFiles $fixtures.Cols1k
        if ($n -ne $scale.ColsFiles) { $problems += "cols-1000 파일 $n개 (기대 $($scale.ColsFiles))" }
    }
    if ($Needed -contains 'column-large') {
        $n = & $countFiles (Join-Path $fixtures.ColLarge 'files-10000')
        if ($n -ne $scale.Files10k) { $problems += "col-large\files-10000 파일 $n개 (기대 $($scale.Files10k))" }
    }
    if ($Needed | Where-Object { $_ -in @('column-deep', 'column-idle') }) {
        if (-not (Test-Path -LiteralPath $deepTarget -PathType Container)) { $problems += "깊이 12 경로 없음: $deepTarget" }
        $depth = ($deepRelative -split '\\').Count
        if ($depth -ne 12) { $problems += "깊이 $depth (기대 12)" }
    }
    if ($Needed -contains 'column-idle') {
        $big = Join-Path $deepTarget 'files-10000'
        $n = & $countFiles $big
        if ($n -ne $scale.Files10k + 1) { $problems += "deep\...\files-10000 파일 $n개 (기대 $($scale.Files10k + 1))" }
        $problems += Test-PngFile -Path (Join-Path $big 'image.png')
    }
    if ($Needed -contains 'column-preview') {
        $text = Get-Item -LiteralPath (Join-Path $fixtures.Preview 'preview-1.txt')
        if ($text.Length -ne $scale.TextMB * 1MB) { $problems += "preview-1.txt $($text.Length) 바이트 (기대 $($scale.TextMB * 1MB))" }
        $problems += Test-PdfFile -Path (Join-Path $fixtures.Preview 'preview-2.pdf')
        $problems += Test-PngFile -Path (Join-Path $fixtures.Preview 'preview-3.png')
        if ($PdfPath) {
            $head = [byte[]]::new(5)
            $stream = [System.IO.File]::OpenRead($PdfPath)
            try { $read = $stream.Read($head, 0, 5) } finally { $stream.Dispose() }
            if ($read -ne 5 -or [System.Text.Encoding]::ASCII.GetString($head) -ne '%PDF-') { $problems += "-PdfPath 가 PDF 가 아님: $PdfPath" }
        }
    }
    if ($Needed -contains 'column-watch') {
        $generator = New-Generator -Dir $watchDir -DelayMs 0
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        Wait-Run -Process $null -Generator $generator -TimeoutMs 10000 -SampleSince $null | Out-Null
        $elapsed = $clock.ElapsedMilliseconds
        $made = @(Get-ChildItem -LiteralPath $watchDir -Filter 'gen-*.txt' -File).Count
        Write-Host ('   변경 생성기: {0}개 {1} ms (초당 {2}개), 마지막 생성 {3:O}' -f $made, $elapsed, $scale.WatchRate, $generator.LastUtc)
        if ($made -ne $generator.Count -or -not $generator.LastUtc) { $problems += "변경 생성기 파일 $made개 (기대 $($generator.Count))" }
        if ($elapsed -lt ($generator.Count - 1) * $generator.IntervalMs) { $problems += "변경 생성기가 너무 빠름: $elapsed ms" }
        Remove-Generated -Dir $watchDir
        $n = & $countFiles $watchDir
        if ($n -ne $scale.Files10k) { $problems += "생성 파일 정리 뒤 col-watch\files-10000 파일 $n개 (기대 $($scale.Files10k))" }
    }
    if ($Needed | Where-Object { $_ -in $columnScenarios }) {
        $own = Get-PrivateWorkingSet -ProcessId $PID
        Write-Host ('   PrivateWorkingSetSize 읽기 (이 스크립트): {0:N1} MB' -f ($own / 1MB))
        if ($own -le 0) { $problems += 'PrivateWorkingSetSize 를 읽지 못함' }
        $sample = Get-PrevhostSample -Since ([DateTime]::Now)
        Write-Host "   prevhost 표본 읽기: $($sample.Count)개"
    }
    return $problems
}

# Checks the xref table of a PDF written by New-PdfFile (or any classic-xref PDF): every in-use entry points
# at "<n> 0 obj".
function Test-PdfFile {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $ascii = [System.Text.Encoding]::ASCII
    if ($ascii.GetString($bytes, 0, 5) -ne '%PDF-') { return @("PDF 머리 없음: $Path") }
    $tail = $ascii.GetString($bytes, [Math]::Max(0, $bytes.Length - 64), [Math]::Min(64, $bytes.Length))
    if ($tail -notmatch 'startxref\s+(\d+)\s+%%EOF\s*$') { return @("PDF startxref 없음: $Path") }
    $xref = [int]$Matches[1]
    $table = $ascii.GetString($bytes, $xref, [Math]::Min($bytes.Length - $xref, 1MB))
    if ($table -notmatch '^xref\s+0 (\d+)') { return @("PDF xref 위치 틀림: $Path") }
    $size = [int]$Matches[1]
    $entries = [regex]::Matches($table, '(\d{10}) (\d{5}) ([nf])\r\n')
    if ($entries.Count -ne $size) { return @("PDF xref 항목 $($entries.Count)개 (기대 $size): $Path") }
    for ($i = 1; $i -lt $size; $i++) {
        $offset = [int]$entries[$i].Groups[1].Value
        $head = "$i 0 obj"
        if ($ascii.GetString($bytes, $offset, $head.Length) -ne $head) { return @("PDF 객체 $i 위치 틀림: $Path") }
    }
    Write-Host ('   {0}: PDF 객체 {1}개, {2:N1} MB' -f (Split-Path -Leaf $Path), ($size - 1), ($bytes.Length / 1MB))
    return @()
}

# Decodes the PNG with the Windows imaging decoder (WPF) and checks chunk CRCs.
function Test-PngFile {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $at = 8
    while ($at -lt $bytes.Length) {
        $length = ([int]$bytes[$at] -shl 24) -bor ([int]$bytes[$at + 1] -shl 16) -bor ([int]$bytes[$at + 2] -shl 8) -bor $bytes[$at + 3]
        $typed = [byte[]]$bytes[($at + 4)..($at + 7 + $length)]
        $stored = ([uint32]$bytes[$at + 8 + $length] -shl 24) -bor ([uint32]$bytes[$at + 9 + $length] -shl 16) -bor
            ([uint32]$bytes[$at + 10 + $length] -shl 8) -bor [uint32]$bytes[$at + 11 + $length]
        if ((Get-Crc32 $typed) -ne $stored) { return @("PNG CRC 틀림 ($([System.Text.Encoding]::ASCII.GetString($typed, 0, 4))): $Path") }
        $at += 12 + $length
    }
    Add-Type -AssemblyName PresentationCore
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $decoder = [System.Windows.Media.Imaging.PngBitmapDecoder]::new($stream,
            [System.Windows.Media.Imaging.BitmapCreateOptions]::PreservePixelFormat, [System.Windows.Media.Imaging.BitmapCacheOption]::OnLoad)
        $frame = $decoder.Frames[0]
        Write-Host ('   {0}: PNG {1} x {2}, {3:N1} KB' -f (Split-Path -Leaf $Path), $frame.PixelWidth, $frame.PixelHeight, ($bytes.Length / 1KB))
    } catch {
        return @("PNG 디코딩 실패: $Path ($_)")
    } finally {
        $stream.Dispose()
    }
    return @()
}

if ($PdfPath -and -not (Test-Path -LiteralPath $PdfPath -PathType Leaf)) {
    Write-Host "-PdfPath 파일 없음: $PdfPath" -ForegroundColor Red
    exit 2
}

if ($CheckFixtures) {
    Write-Host "== 작은 시험 파일 생성 · 확인 · 삭제: $($Scenario -join ', ')" -ForegroundColor Cyan
    if (-not (Test-DiskSpace -Needed $Scenario)) { exit 2 }
    $problems = @()
    try {
        New-Fixture -Needed $Scenario
        Get-ChildItem -LiteralPath $work | ForEach-Object {
            if ($_.PSIsContainer) {
                $all = @(Get-ChildItem -LiteralPath $_.FullName -Recurse)
                $files = @($all | Where-Object { -not $_.PSIsContainer })
                '   {0}: 파일 {1}개, 폴더 {2}개, {3:N1} MB' -f $_.Name, $files.Count, ($all.Count - $files.Count),
                    (($files | Measure-Object -Property Length -Sum).Sum / 1MB)
            } else {
                '   {0}: {1:N1} MB' -f $_.Name, ($_.Length / 1MB)
            }
        } | Out-Host
        $problems = @(Test-Fixture -Needed $Scenario)
    } catch {
        Write-Host "시험 파일 생성 실패: $_" -ForegroundColor Red
        Remove-Fixture
        exit 2
    }
    Remove-Fixture
    $removed = -not (Test-Path -LiteralPath $work)
    Write-Host "삭제 확인: $removed"
    $problems | ForEach-Object { Write-Host "확인 실패: $_" -ForegroundColor Red }
    if ($problems.Count -gt 0 -or -not $removed) { exit 2 }
    Write-Host '시험 파일 확인 통과' -ForegroundColor Green
    exit 0
}

if ($Build) {
    Write-Host '== cargo build --release -p winder-app' -ForegroundColor Cyan
    Push-Location -LiteralPath $root
    try {
        & cargo build --release -p winder-app | Out-Host
        if ($LASTEXITCODE -ne 0) { Write-Host '빌드 실패' -ForegroundColor Red; exit 2 }
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "exe 없음: $Exe (-Build 로 빌드)" -ForegroundColor Red
    exit 2
}

Write-Host "== 폴더 측정: $Exe" -ForegroundColor Cyan
Write-Host "   CSV: $Out"
if (-not (Test-DiskSpace -Needed $Scenario)) { exit 2 }
try {
    try {
        New-Fixture -Needed $Scenario
    } catch {
        Write-Host "시험 파일 생성 실패: $_" -ForegroundColor Red
        exit 2
    }
    $profiles = @()

    if ($Scenario -contains 'navigate') {
        $rows = Invoke-Scenario -Name 'navigate' -Folder $fixtures.Files10k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics $timingMetrics
        $judged = Select-Judged $rows
        Test-Limit $judged 'items_painted_ms' 'median' 200 'NFR-02 첫 화면 (1만 항목)'
        Test-Limit $judged 'enum_done_ms' 'median' 1000 'NFR-02 전체 열거 (1만 항목)'
        Test-Limit $judged 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (navigate)'
    }

    if ($Scenario -contains 'filter') {
        $rows = Invoke-Scenario -Name 'filter' -Folder $fixtures.Files10k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('filter_applied_ms', '필터 적용 (참고)'),
            @('filter_painted_ms', '마지막 입력 -> 결과 반영'),
            @('filter_step_painted_ms', '글자마다 적용: 마지막 입력 -> 결과 반영 (참고)'),
            @('filter_ui_ms_max', '변경 1회당 UI 스레드 판정 시간 최대 (N26)'),
            @('filter_other_ms_max', '변경 1회당 다른 스레드 판정 시간 최대 (N26)'),
            @('ui_max_ms', 'UI 단일 작업 최대')
        )
        $threads = @($rows | ForEach-Object { $_.filter_thread } | Where-Object { $_ } | Select-Object -Unique)
        Write-Host "   필터 판정 호출 스레드: $($threads -join ', ')"
        $judged = Select-Judged $rows
        Test-Limit $judged 'filter_painted_ms' 'median' 350 'NFR-03 필터 입력 지연 (1만 항목)'
        # AC-10-1 회귀: 필터 'file-00999' 결과 = 1개 (필터가 실제로 거름, N26 에서 찾은 미동작 재발 방지)
        Test-Limit $rows 'items' 'max' 1 'AC-10-1 필터 결과 항목 수 (file-00999)'
        Test-Limit $judged 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (filter, AC-10-3)'
    }

    if ($Scenario -contains 'complete') {
        $rows = Invoke-Scenario -Name 'complete' -Folder $fixtures.Dirs1k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('completion_shown_ms', '마지막 입력 -> 완성 목록 표시'),
            @('ui_max_ms', 'UI 단일 작업 최대')
        )
        $judged = Select-Judged $rows
        Test-Limit $judged 'completion_shown_ms' 'median' 300 'NFR-03 자동 완성 입력 지연 (로컬)'
        Test-Limit $judged 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (complete)'
    }

    if ($Scenario -contains 'zip') {
        foreach ($zip in @($fixtures.Zip10k, $fixtures.Zip1Gb)) {
            $rows = Invoke-Scenario -Name 'zip' -Folder $zip -Count $Runs -Idle 0
            $profiles += @($rows | ForEach-Object { $_.profile })
            Show-Table -Rows $rows -Metrics ($timingMetrics + ,@('scroll_painted_ms', '끝까지 스크롤 -> 그리기 끝 (참고)'))
            Test-Limit (Select-Judged $rows) 'ui_max_ms' 'max' 50 "NFR-06 UI 단일 작업 ($(Split-Path -Leaf $zip))"
        }
    }

    if ($Scenario -contains 'idle') {
        $rows = Invoke-Scenario -Name 'idle' -Folder $fixtures.Files1k -Count 1 -Idle $IdleSeconds
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('idle_pws_mb', "$IdleSeconds 초 유휴 뒤 PrivateWorkingSetSize (MB)"),
            @('idle_private_mb', "$IdleSeconds 초 유휴 뒤 PrivateUsage (MB)"),
            @('ui_max_ms', 'UI 단일 작업 최대')
        )
        Test-Limit $rows 'idle_pws_mb' 'max' 100 'NFR-04 (1) 1천 항목 자세히 보기 유휴 메모리'
    }

    if ($Scenario -contains 'column') {
        $rows = Invoke-Scenario -Name 'column' -Folder $fixtures.Cols1k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics (@(
                @('switch_painted_ms', '첫 전환 -> 첫 열 첫 항목'),
                @('switch2_painted_ms', '두 번째 전환 -> 첫 열 첫 항목'),
                @('graphics_ready_ms', '그래픽 장치 준비 시작 -> 완료 (참고)'),
                @('graphics_ui_ms', '장치 준비 UI 스레드 단계 (참고)'),
                @('next_col_painted_ms', '선택 -> 다음 열 첫 항목 (21회 중앙값)'),
                @('next_col_painted_max_ms', '선택 -> 다음 열 첫 항목 (21회 최대, 참고)')
            ) + $responsiveMetrics)
        $paths = @($rows | ForEach-Object { $_.graphics_path } | Where-Object { $_ } | Select-Object -Unique)
        Write-Host "   그래픽 장치 경로: $($paths -join ', ')"
        $judged = Select-Judged $rows
        Test-Limit $judged 'next_col_painted_ms' 'median' 200 'NFR-05 다음 열 첫 항목 (1천 항목)'
        Test-Limit $judged 'switch_painted_ms' 'median' 300 'NFR-03 첫 그리기 (첫 전환)'
        Test-Limit $judged 'switch2_painted_ms' 'median' 200 'NFR-03 첫 그리기 (두 번째 전환)'
        Test-ColumnResponsive $judged 'column'
    }

    if ($Scenario -contains 'column-large') {
        $rows = Invoke-Scenario -Name 'column-large' -Folder $fixtures.ColLarge -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics (@(
                @('col_first_painted_ms', '1만 항목 열 첫 항목'),
                @('col_enum_done_ms', '1만 항목 열 마지막 묶음 반영'),
                @('scroll_end_painted_ms', '끝까지 스크롤 그려짐 (참고)')
            ) + $responsiveMetrics)
        $judged = Select-Judged $rows
        Test-Limit $judged 'col_first_painted_ms' 'median' 200 'NFR-02 칼럼뷰 첫 항목 (1만 항목)'
        Test-Limit $judged 'col_enum_done_ms' 'median' 1000 'NFR-02 칼럼뷰 전체 (1만 항목)'
        Test-ColumnResponsive $judged 'column-large'
    }

    if ($Scenario -contains 'column-deep') {
        $rows = Invoke-Scenario -Name 'column-deep' -Folder $fixtures.Deep -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics (@(
                @('deep_target_painted_ms', '깊이 12 대상 열 첫 항목'),
                @('deep_all_ready_ms', '모든 열 Ready (참고)')
            ) + $responsiveMetrics)
        $judged = Select-Judged $rows
        Test-Limit $judged 'deep_target_painted_ms' 'median' 200 'NFR-02 · 05 깊은 경로 대상 열 첫 항목'
        Test-ColumnResponsive $judged 'column-deep'
    }

    if ($Scenario -contains 'column-preview') {
        $rows = Invoke-Scenario -Name 'column-preview' -Folder $fixtures.Preview -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics (@(
                @('preview_shown_ms', '머묾 끝 -> 처리기 표시 (참고)'),
                @('preview_unload_ms', '취소 -> 이전 처리기 해제 (참고)'),
                @('prevhost_pws_mb', '미리보기 대리 프로세스 PrivateWorkingSetSize (MB, 참고)')
            ) + $responsiveMetrics)
        if ($PdfPath) { Write-Host "   PDF: $PdfPath (복사본)" }
        Test-ColumnResponsive (Select-Judged $rows) 'column-preview'
    }

    if ($Scenario -contains 'column-watch') {
        $rows = Invoke-Scenario -Name 'column-watch' -Folder $fixtures.ColWatch -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics (@(
                @('watch_settled_ms', '마지막 생성 -> 열 반영'),
                @('rescan_count', '다시 열거 횟수 (참고)'),
                @('rescan_busy_ms', '다시 열거 작업 스레드 점유 합 (참고)'),
                @('gen_count', '생성 파일 수 (참고)')
            ) + $responsiveMetrics)
        $judged = Select-Judged $rows
        Test-Limit $judged 'watch_settled_ms' 'median' 2000 'NFR-03 자동 갱신: 마지막 변경 -> 열 반영'
        Test-Limit $judged 'watch_missed' 'max' 0 'NFR-03 자동 갱신: 마지막 변경 반영 누락 회 수'
        Test-ColumnResponsive $judged 'column-watch'
    }

    if ($Scenario -contains 'column-idle') {
        $rows = Invoke-Scenario -Name 'column-idle' -Folder $fixtures.Deep -Count 1 -Idle $IdleSeconds
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('idle_pws_mb', "$IdleSeconds 초 유휴 뒤 PrivateWorkingSetSize (MB)"),
            @('idle_private_mb', "$IdleSeconds 초 유휴 뒤 PrivateUsage (MB)"),
            @('prevhost_pws_mb', '미리보기 대리 프로세스 PrivateWorkingSetSize (MB, 참고)'),
            @('ui_max_ms', 'UI 단일 작업 최대')
        )
        Test-Limit $rows 'idle_pws_mb' 'max' 100 'NFR-04 (2) 칼럼뷰 실사용 유휴 메모리'
    }

    $splitMetrics = @(
        @('layout_painted_ms', '레이아웃 명령 -> 그리기 끝 (실행 안 중앙값)'),
        @('layout_painted_max_ms', '레이아웃 명령 -> 그리기 끝 (실행 안 최대)'),
        @('pane_first_item_ms', '새 pane 첫 항목 (실행 안 중앙값)'),
        @('pane_first_item_max_ms', '새 pane 첫 항목 (실행 안 최대)'),
        @('ui_max_ms', 'UI 단일 작업 최대'),
        @('pws_mb', 'PrivateWorkingSetSize (MB)')
    )

    if ($Scenario -contains 'split') {
        $rows = Invoke-Scenario -Name 'split' -Folder $fixtures.Files1k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics $splitMetrics
        $judged = Select-Judged $rows
        Test-Limit $judged 'layout_painted_max_ms' 'max' 100 'NFR-03 레이아웃 전환 첫 프레임 (AC-17-1)'
        Test-Limit $judged 'pane_first_item_max_ms' 'max' 300 'NFR-03 새 pane 첫 항목'
        Test-Limit $judged 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (split)'
    }

    if ($Scenario -contains 'split-drag') {
        $rows = Invoke-Scenario -Name 'split-drag' -Folder $fixtures.Files1k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics $splitMetrics
        Test-Limit (Select-Judged $rows) 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (경계 끌기)'
    }

    if ($Scenario -contains 'split-idle') {
        $rows = Invoke-Scenario -Name 'split-idle' -Folder $fixtures.Files1k -Count 1 -Idle $IdleSeconds
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('idle_pws_mb', "$IdleSeconds 초 유휴 뒤 PrivateWorkingSetSize (MB)"),
            @('idle_private_mb', "$IdleSeconds 초 유휴 뒤 PrivateUsage (MB)"),
            @('split_panes', 'pane 수'),
            @('ui_max_ms', 'UI 단일 작업 최대')
        )
        Test-Limit $rows 'idle_pws_mb' 'max' 150 'NFR-04 (3) 4분할 유휴 메모리'
    }

    if ($Scenario -contains 'tabs') {
        $rows = Invoke-Scenario -Name 'tabs' -Folder $fixtures.Files10k -Count $Runs -Idle 0
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics $splitMetrics
        $judged = Select-Judged $rows
        Test-Limit $judged 'pane_first_item_ms' 'median' 100 'NFR-03 탭 전환 -> 항목 표시'
        Test-Limit $judged 'ui_max_ms' 'max' 50 'NFR-03 UI 단일 작업 (tabs)'
    }

    if ($Scenario -contains 'tabs-idle') {
        $rows = Invoke-Scenario -Name 'tabs-idle' -Folder $fixtures.Files1k -Count 1 -Idle $IdleSeconds
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('idle_pws_mb', "$IdleSeconds 초 유휴 뒤 PrivateWorkingSetSize (MB)"),
            @('idle_private_mb', "$IdleSeconds 초 유휴 뒤 PrivateUsage (MB)")
        )
        Test-Limit $rows 'idle_pws_mb' 'max' 100 'NFR-04 탭 8개 유휴 메모리'
    }

    if ($Scenario -contains 'split-fault') {
        if (Test-Path -LiteralPath $FaultExe) {
            $releaseExe = $Exe
            $Exe = $FaultExe
            try {
                $rows = Invoke-Scenario -Name 'split-fault' -Folder $fixtures.Files1k -Count $Runs -Idle 0
            } finally {
                $Exe = $releaseExe
            }
            Show-Table -Rows $rows -Metrics $splitMetrics
            Test-Limit (Select-Judged $rows) 'ui_max_ms' 'max' 50 'NFR-06 다른 pane 조작 UI 단일 작업 (pane 4 열거 멈춤, debug)'
            Test-Limit $rows 'fault_pane' 'max' 4 'split-fault 주입 확인 (fault_pane = 4)'
        } else {
            Write-Host "측정 실패: split-fault 는 debug exe 필요 ($FaultExe, cargo build -p winder-app)" -ForegroundColor Red
            $script:broken = $true
        }
    }

    $nonRelease = @($profiles | Where-Object { $_ -and $_ -ne 'release' } | Select-Object -Unique)
    if ($nonRelease.Count -gt 0) {
        Write-Host "주의: $($nonRelease -join ', ') 빌드 값 (판정은 release)" -ForegroundColor Yellow
    }
} finally {
    if ($KeepFiles) {
        Write-Host "시험 파일 유지: $work"
    } else {
        Remove-Fixture
    }
}

Write-Host ''
Write-Host "CSV: $Out"
if (Test-Path -LiteralPath $scriptOut) { Write-Host "스크립트 열 CSV: $scriptOut" }
if ($script:broken) { exit 2 }
if ($script:failed) { exit 1 }
exit 0
