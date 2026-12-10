#Requires -Version 7.0
<#
.SYNOPSIS
  Winder 파일 조작 측정 (U3, LC-33 OpsMetrics, NFR-03 · NFR-04 (2) · NFR-04 · 07 숨김, AC-12-2 · AC-33-2):
  시험 파일을 만들고 측정 모드 exe 를 시나리오마다 N회 (기본 10회) 새 프로세스로 실행해 중앙값 · 최소 · 최대를
  내고 판정한 뒤 시험 파일을 지운다.

.DESCRIPTION
  디스크 여유 확인: 시험 파일 + 복사 대상 최대치 + 여유 1GB 가 %TEMP% 드라이브에 없으면 아무것도 만들지 않고
  종료 코드 2 로 멈춘다 (전체 시나리오 기준 약 10.2GB: 원본 약 1.1GB + concurrent 복사 8GB + 여유 1GB).

  시험 파일 (%TEMP%\winder-measure\ops\, 끝나면 삭제, 사용자 파일은 건드리지 않음):
  - src\big\big-1gb.bin          1GB 파일 1개 (longcopy · concurrent · closewait)
  - src\small-10000\             1KB 파일 1만 개 (clipboard · longcopy)
  - src\zip-10000.zip            항목 1만 개 zip (longcopy: zip 내부 -> 로컬 복사)
  - src\drag\                    1KB 파일 10개 (drag)
  - out\                         복사 대상. 매회 비우고 다시 만든다 (concurrent = out\op-1 ~ op-8,
                                 drag = out\d1\d2\d3)
  - explorer\                    탐색기 비교 복사 대상 (기록만)

  앱 명령줄 (트랙 D, 계획 Step O19 와 공통 계약):
    winder.exe --measure-ops <clipboard | longcopy | concurrent | drag | closewait>
               --measure-src <폴더> [--measure-dst <폴더>] [--measure-via <button | paste>] --measure-out <csv>
  - --measure-src: 조작할 항목이 든 폴더 (zip 도 폴더로 취급). 앱은 이 폴더를 열고 항목을 모두 선택해 쓴다
  - --measure-dst: 붙여넣기 · 드롭 대상 폴더 (clipboard 는 넘기지 않음)
  - --measure-via: longcopy · closewait 에서 조작 경로. button = Winder 명령 모음 복사 · 붙여넣기,
    paste = 기본 보기 Ctrl+C · Ctrl+V. 생략 = button
  - 시나리오 내용 (앱이 실행):
    clipboard  = src 전체 선택 -> 복사 10회 · 잘라내기 10회 (clip_set_ms), 그에 따른 변경 알림 (clip_notify_ms)
    longcopy   = src 전체 -> dst 복사 1건, 끝날 때까지 대기
    concurrent = src 전체 -> dst\op-1 ~ dst\op-8 복사 8건을 연달아 제출, 모두 끝날 때까지 대기
    drag       = dst\d1\d2\d3 로 이동한 뒤 src 항목을 breadcrumb 로컬 구간 (d1 · d2 · d3) 위로 드래그 (구간 사이
                 이동 · 머무름) -> d1 에 드롭
    closewait  = src 전체 -> dst 복사 시작 -> 진행 중 창 닫기 요청 (Ctrl+W) -> 작업이 끝나면 CSV 1줄 -> 종료
  - 앱은 시나리오 끝에 CSV 1줄을 덧붙이고 (파일이 없으면 머리글 먼저) 스스로 종료한다

  CSV 열 (앱이 쓰는 이름, LC-33 측정 지점, 시간 = ms, 메모리 = MB, 없는 값 = 빈 칸, 그 밖 열은 무시):
  - scenario
  - clip_set_ms, clip_notify_ms: 클립보드 쓰기 · 변경 알림 처리의 UI 스레드 시간 최대값 (clipboard)
  - op_submit, op_done: 첫 조작 제출 · 마지막 조작 결과 도착 시각 (Unix epoch ms, UTC)
  - progress_shown_ms: 첫 조작 제출 -> 진행률 창이 처음 보인 때 (안 뜨면 빈 칸)
  - op_threads_before, op_threads_max, op_threads_after: Winder 조작 스레드 수 (시작 전 · 최대 · 모두 끝난 뒤)
  - ui_max_ms: UI 단일 작업 최대 (LC-06), probe_max_ms: ResponsivenessProbe 최장 무응답
  - pws_start_mb, pws_max_mb, pws_end_mb: 개인 작업 집합 (시작 · 최대 · 끝)
  - close_req, last_op_end: 닫기 요청 · 마지막 작업 끝 (Winder 조작 0 · 셸 참조 0) 시각 (Unix epoch ms, UTC,
    closewait)
  - 선택: profile (release | debug, 있으면 release 가 아닐 때 주의 표시)
  프로세스 종료 시각 (exit) · 프로세스 스레드 수 최대는 스크립트가 재서 <Out>-runs.csv 에 남긴다.

  판정 (release 기준, 처음 -WarmupRuns 회는 기록만 하고 판정에서 뺌):
  - 모든 시나리오 (NFR-03): ui_max_ms 최대 <= 50, probe_max_ms 최대 <= 50 (clipboard 는 값이 있을 때만)
  - clipboard (NFR-03 클립보드): clip_set_ms 최대 <= 50, clip_notify_ms 최대 <= 50
  - concurrent (NFR-03 동시): op_threads_after 최대 = 0
  - closewait (NFR-04 · 07 숨김): exit - last_op_end 최대 <= 2000
  - 기록만: 조작 시간 (op_done - op_submit) 과 탐색기 비교 복사 시간, progress_shown_ms, 조작 스레드 수,
    개인 작업 집합 (concurrent 는 조작 1건당 증가량)

  탐색기 비교 복사 (longcopy, 원본마다 1회, 기록만): 파일 시스템 원본은 Windows 셸 복사
  (Microsoft.VisualBasic FileSystem.CopyDirectory + 진행률 대화상자), zip 원본은 Shell.Application CopyHere 후
  항목 수가 찰 때까지 대기 (근사값).

  주의: clipboard 시나리오는 시스템 클립보드를 바꾼다. 실행 전 클립보드의 텍스트만 끝난 뒤 되돌린다.

  종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (디스크 여유 부족 · exe 없음 · 시험 파일 생성 실패 ·
  측정 줄 없음 · 판정에 쓰는 열 없음 · 시간 초과).

.PARAMETER Scenario
  실행할 시나리오 (기본 전체: clipboard, longcopy, concurrent, drag, closewait).

.PARAMETER Via
  longcopy · closewait 의 조작 경로 (기본 둘 다: button, paste).

.PARAMETER Runs
  시나리오 · 변형마다 반복 횟수 (기본 10).

.PARAMETER WarmupRuns
  시나리오 · 변형마다 판정에서 뺄 처음 회 수 (기본 1).

.PARAMETER Exe
  측정할 exe (기본 target\release\winder.exe).

.PARAMETER Build
  측정 전에 cargo build --release -p winder-app 실행.

.PARAMETER Out
  CSV 경로 (기본 %TEMP%\winder-ops-<UTC 시각>.csv, 시험 폴더 밖). 이미 있으면 덧붙인다.
  스크립트 기록은 같은 이름에 -runs 를 붙인 파일.

.PARAMETER PauseMs
  각 회 사이 쉬는 시간 (기본 1000 ms).

.PARAMETER SkipExplorerCompare
  탐색기 비교 복사를 건너뜀.

.PARAMETER KeepFiles
  끝난 뒤 시험 파일을 지우지 않음 (같은 파일로 다시 잴 때).

.PARAMETER CheckFixtures
  작은 시험 파일만 (1GB 파일 대신 1MB) 만들고 지운 뒤 끝냄. exe 를 실행하지 않고, 전체 측정에 필요한 디스크
  여유를 함께 보여 준다 (스크립트 · 디스크 확인용).

.EXAMPLE
  pwsh -NoProfile -File tools/measure-ops.ps1 -CheckFixtures
  pwsh -NoProfile -File tools/measure-ops.ps1 -Build
  pwsh -NoProfile -File tools/measure-ops.ps1 -Scenario clipboard,drag -Runs 10
  pwsh -NoProfile -File tools/measure-ops.ps1 -Scenario closewait -Via paste -Runs 3
#>
[CmdletBinding()]
param(
    [ValidateSet('clipboard', 'longcopy', 'concurrent', 'drag', 'closewait')]
    [string[]]$Scenario = @('clipboard', 'longcopy', 'concurrent', 'drag', 'closewait'),
    [ValidateSet('button', 'paste')]
    [string[]]$Via = @('button', 'paste'),
    [ValidateRange(1, 1000)][int]$Runs = 10,
    [ValidateRange(0, 100)][int]$WarmupRuns = 1,
    [string]$Exe = '',
    [switch]$Build,
    [string]$Out = '',
    [ValidateRange(0, 60000)][int]$PauseMs = 1000,
    [switch]$SkipExplorerCompare,
    [switch]$KeepFiles,
    [switch]$CheckFixtures
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$measureRoot = Join-Path ([System.IO.Path]::GetTempPath()) 'winder-measure'
$work = Join-Path $measureRoot 'ops'
if (-not $Exe) { $Exe = Join-Path $root 'target\release\winder.exe' }
if (-not $Out) {
    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssZ')
    $Out = Join-Path ([System.IO.Path]::GetTempPath()) "winder-ops-$stamp.csv"
}
$Out = [System.IO.Path]::GetFullPath($Out)
$runsOut = Join-Path (Split-Path -Parent $Out) ([System.IO.Path]::GetFileNameWithoutExtension($Out) + '-runs.csv')
$invariant = [System.Globalization.CultureInfo]::InvariantCulture

# 시험 파일 크기 (CheckFixtures 는 1GB 파일을 1MB 로 줄인다)
$smallCount = 10000
$smallBytes = 1KB
$dragCount = 10
$concurrentCount = 8
$bigBytes = if ($CheckFixtures) { 1MB } else { 1GB }

$fixtures = @{
    Big      = Join-Path $work 'src\big'
    Small    = Join-Path $work 'src\small-10000'
    Zip      = Join-Path $work 'src\zip-10000.zip'
    Drag     = Join-Path $work 'src\drag'
    Dst      = Join-Path $work 'out'
    Explorer = Join-Path $work 'explorer'
}

# 시나리오별 1회 시간 한도 (초). 넘으면 프로세스를 끝내고 측정 실패로 친다.
$timeoutSec = @{ clipboard = 180; longcopy = 1800; concurrent = 3600; drag = 180; closewait = 1800 }

# 파일 할당 단위 (작은 파일 1개가 디스크에서 차지하는 크기 추정)
$cluster = 4KB

# 선택한 시나리오에 필요한 바이트 수: 원본 + 복사 대상 최대치 (회마다 비우므로 한 번에 한 조작분) + 여유 1GB
function Get-RequiredByte {
    param([string[]]$Needed, [long]$Big)
    $smallDisk = [long]$smallCount * $cluster
    [long]$source = 0
    if ($Needed | Where-Object { $_ -in @('longcopy', 'concurrent', 'closewait') }) { $source += $Big }
    if ($Needed | Where-Object { $_ -in @('clipboard', 'longcopy') }) { $source += $smallDisk }
    if ($Needed -contains 'longcopy') { $source += [long]$smallCount * $smallBytes + $smallDisk / 4 }
    if ($Needed -contains 'drag') { $source += [long]$dragCount * $cluster }
    [long]$peak = 0
    if ($Needed -contains 'concurrent') { $peak = [Math]::Max($peak, [long]$concurrentCount * $Big) }
    if ($Needed | Where-Object { $_ -in @('longcopy', 'closewait') }) { $peak = [Math]::Max($peak, $Big) }
    if ($Needed -contains 'longcopy') { $peak = [Math]::Max($peak, $smallDisk) }
    return $source + $peak + 1GB
}

function Get-FreeByte {
    $drive = [System.IO.DriveInfo]::new([System.IO.Path]::GetPathRoot($measureRoot))
    return $drive.AvailableFreeSpace
}

# 여유가 부족하면 안내를 출력하고 거짓을 돌려준다
function Test-DiskSpace {
    param([string[]]$Needed, [long]$Big)
    $need = Get-RequiredByte -Needed $Needed -Big $Big
    $free = Get-FreeByte
    $line = '디스크 여유 {0:N1} GB, 필요 {1:N1} GB ({2})' -f ($free / 1GB), ($need / 1GB), [System.IO.Path]::GetPathRoot($measureRoot)
    if ($free -lt $need) {
        Write-Host "디스크 여유 부족: $line" -ForegroundColor Red
        Write-Host '   시험 파일을 만들지 않고 멈춤. 공간을 비우거나 -Scenario 로 범위를 줄여 다시 실행' -ForegroundColor Red
        return $false
    }
    Write-Host "   $line"
    return $true
}

function New-RandomFile {
    param([string]$Dir, [int]$Count, [int]$Bytes, [System.Random]$Random, [string]$Prefix = 'file')
    [System.IO.Directory]::CreateDirectory($Dir) | Out-Null
    $buffer = [byte[]]::new($Bytes)
    for ($i = 1; $i -le $Count; $i++) {
        $Random.NextBytes($buffer)
        [System.IO.File]::WriteAllBytes((Join-Path $Dir ('{0}-{1:D5}.bin' -f $Prefix, $i)), $buffer)
    }
}

function New-Fixture {
    param([string[]]$Needed)
    if (Test-Path -LiteralPath $work) { Remove-Fixture }
    [System.IO.Directory]::CreateDirectory($work) | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $random = [System.Random]::new(20261208)
    if ($Needed | Where-Object { $_ -in @('longcopy', 'concurrent', 'closewait') }) {
        # 1MB 의사 난수 블록 반복 (압축 · 중복 제거로 작아지지 않는 실제 큰 파일과 비슷하게)
        [System.IO.Directory]::CreateDirectory($fixtures.Big) | Out-Null
        $block = [byte[]]::new([Math]::Min($bigBytes, 1MB))
        $random.NextBytes($block)
        $stream = [System.IO.File]::Create((Join-Path $fixtures.Big 'big-1gb.bin'))
        try {
            for ([long]$written = 0; $written -lt $bigBytes; $written += $block.Length) {
                $stream.Write($block, 0, $block.Length)
            }
        } finally {
            $stream.Dispose()
        }
    }
    if ($Needed | Where-Object { $_ -in @('clipboard', 'longcopy') }) {
        New-RandomFile -Dir $fixtures.Small -Count $smallCount -Bytes $smallBytes -Random $random
    }
    if ($Needed -contains 'longcopy') {
        [System.IO.Compression.ZipFile]::CreateFromDirectory($fixtures.Small, $fixtures.Zip,
            [System.IO.Compression.CompressionLevel]::Fastest, $false)
    }
    if ($Needed -contains 'drag') {
        New-RandomFile -Dir $fixtures.Drag -Count $dragCount -Bytes $smallBytes -Random $random -Prefix 'drag'
    }
    [System.IO.Directory]::CreateDirectory($fixtures.Dst) | Out-Null
    Write-Host ('   시험 파일 생성 {0:N1} s: {1}' -f $timer.Elapsed.TotalSeconds, $work)
}

# 지우기 (다른 프로세스가 잠깐 잡고 있을 수 있어 몇 번 다시 시도)
function Remove-Tree {
    param([string]$Path)
    for ($i = 0; $i -lt 20; $i++) {
        try {
            if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Recurse -Force }
            return $true
        } catch {
            Start-Sleep -Milliseconds 250
        }
    }
    Write-Host "지우지 못함: $Path" -ForegroundColor Yellow
    return $false
}

function Remove-Fixture {
    Remove-Tree $work | Out-Null
    # measure-folder.ps1 과 같은 상위 폴더: 비어 있을 때만 지운다
    if ((Test-Path -LiteralPath $measureRoot) -and -not (Get-ChildItem -LiteralPath $measureRoot -Force | Select-Object -First 1)) {
        Remove-Item -LiteralPath $measureRoot -Force
    }
}

# 복사 대상을 비우고 시나리오에 맞는 하위 폴더를 만든다
function Reset-Destination {
    param([string]$Name)
    if (-not (Remove-Tree $fixtures.Dst)) { throw "복사 대상을 비우지 못함: $($fixtures.Dst)" }
    [System.IO.Directory]::CreateDirectory($fixtures.Dst) | Out-Null
    if ($Name -eq 'concurrent') {
        for ($i = 1; $i -le $concurrentCount; $i++) {
            [System.IO.Directory]::CreateDirectory((Join-Path $fixtures.Dst "op-$i")) | Out-Null
        }
    }
    if ($Name -eq 'drag') {
        [System.IO.Directory]::CreateDirectory((Join-Path $fixtures.Dst 'd1\d2\d3')) | Out-Null
    }
}

function ConvertTo-UnixMs {
    param([DateTime]$Time)
    return [DateTimeOffset]::new($Time.ToUniversalTime()).ToUnixTimeMilliseconds()
}

# 측정 1회. 종료 코드 (-1 = 시간 초과로 끝냄), 종료 시각, 프로세스 스레드 수 최대를 돌려준다.
function Invoke-MeasureRun {
    param([string]$Name, [string]$Src, [string]$Dst, [string]$Path)
    $info = [System.Diagnostics.ProcessStartInfo]::new($Exe)
    $info.UseShellExecute = $false
    # ArgumentList 는 값마다 따옴표 처리 (공백 · 한글 경로)
    foreach ($arg in @('--measure-ops', $Name, '--measure-src', $Src)) { $info.ArgumentList.Add($arg) }
    if ($Dst) { $info.ArgumentList.Add('--measure-dst'); $info.ArgumentList.Add($Dst) }
    if ($Path) { $info.ArgumentList.Add('--measure-via'); $info.ArgumentList.Add($Path) }
    $info.ArgumentList.Add('--measure-out')
    $info.ArgumentList.Add($Out)
    $process = [System.Diagnostics.Process]::Start($info)
    try {
        $threadsMax = 0
        $limit = [DateTime]::UtcNow.AddSeconds($timeoutSec[$Name])
        while (-not $process.WaitForExit(200)) {
            try {
                $process.Refresh()
                $threadsMax = [Math]::Max($threadsMax, $process.Threads.Count)
            } catch {
                # 끝나는 중이면 스레드 수를 못 읽을 수 있음
                Write-Verbose "스레드 수 읽기 실패: $_"
            }
            if ([DateTime]::UtcNow -gt $limit) {
                $process.Kill()
                $process.WaitForExit()
                return [pscustomobject]@{ Code = -1; Exit = $null; ThreadsMax = $threadsMax }
            }
        }
        $process.WaitForExit()
        return [pscustomobject]@{ Code = $process.ExitCode; Exit = (ConvertTo-UnixMs $process.ExitTime); ThreadsMax = $threadsMax }
    } finally {
        $process.Dispose()
    }
}

function Get-RowCount {
    if (-not (Test-Path -LiteralPath $Out)) { return 0 }
    return @(Import-Csv -LiteralPath $Out).Count
}

function Get-Number {
    param($Text)
    if ($null -eq $Text -or $Text -eq '') { return $null }
    return [double]::Parse($Text, $invariant)
}

$script:failed = $false
$script:broken = $false
$script:records = [System.Collections.Generic.List[object]]::new()

# 한 시나리오 · 변형을 $Runs 회 실행하고 (앱 CSV 줄 + 스크립트 값) 목록을 돌려준다
function Invoke-Scenario {
    param([string]$Name, [string]$Variant, [string]$Src, [string]$Dst, [string]$Path)
    Write-Host "== $Name ($Variant) x $Runs" -ForegroundColor Cyan
    $rows = @()
    for ($i = 1; $i -le $Runs; $i++) {
        Reset-Destination $Name
        $before = Get-RowCount
        $run = Invoke-MeasureRun -Name $Name -Src $Src -Dst $Dst -Path $Path
        $new = @()
        if (Test-Path -LiteralPath $Out) { $new = @(Import-Csv -LiteralPath $Out | Select-Object -Skip $before) }
        $row = $new | Select-Object -Last 1
        $note = '완료'
        if ($run.Code -eq -1) {
            $note = "시간 초과 ($($timeoutSec[$Name]) s), 프로세스 종료"
            $script:broken = $true
        } elseif ($run.Code -ne 0) {
            $note = "종료 코드 $($run.Code)"
        }
        if ($null -eq $row) {
            $note += ', 측정 줄 없음'
            $script:broken = $true
        }
        Write-Host "   $i 회: $note" -ForegroundColor $(if ($note -eq '완료') { 'Gray' } else { 'Yellow' })
        $record = [ordered]@{
            scenario = $Name; variant = $Variant; run = $i; exit_code = $run.Code; exit = $run.Exit
            proc_threads_max = $run.ThreadsMax; op_ms = $null; exit_after_last_ms = $null
        }
        if ($row) {
            $submit = Get-Number $row.op_submit
            $done = Get-Number $row.op_done
            $lastEnd = Get-Number $row.last_op_end
            if ($null -ne $submit -and $null -ne $done) { $record.op_ms = $done - $submit }
            if ($null -ne $lastEnd -and $null -ne $run.Exit) { $record.exit_after_last_ms = $run.Exit - $lastEnd }
            foreach ($key in @('op_ms', 'exit_after_last_ms', 'proc_threads_max')) {
                $row | Add-Member -NotePropertyName $key -NotePropertyValue $record[$key] -Force
            }
            $row | Add-Member -NotePropertyName 'variant' -NotePropertyValue $Variant -Force
            $rows += $row
        }
        $script:records.Add([pscustomobject]$record)
        Start-Sleep -Milliseconds $PauseMs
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
    return @($Rows | ForEach-Object { $_.$Name } | Where-Object { $null -ne $_ -and $_ -ne '' } |
        ForEach-Object { if ($_ -is [string]) { [double]::Parse($_, $invariant) } else { [double]$_ } })
}

function Format-Value {
    param($Value)
    if ($null -eq $Value) { return '-' }
    return '{0:N1}' -f $Value
}

# 열마다 중앙값 · 최소 · 최대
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

# 열 하나 판정: Kind = median | max. -Optional 이면 값이 없을 때 건너뜀 (없으면 측정 실패가 기본)
function Test-Limit {
    param([object[]]$Rows, [string]$Column, [string]$Kind, [double]$Limit, [string]$Label, [switch]$Optional)
    $values = Get-Column -Rows $Rows -Name $Column
    if ($values.Count -eq 0) {
        if ($Optional) {
            Write-Host "건너뜀 ${Label}: $Column 값 없음" -ForegroundColor DarkGray
            return
        }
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

# 모든 시나리오 공통 판정 (NFR-03)
function Test-Responsive {
    param([object[]]$Rows, [string]$Label, [switch]$ProbeOptional)
    Test-Limit $Rows 'ui_max_ms' 'max' 50 "NFR-03 UI 단일 작업 ($Label)"
    Test-Limit $Rows 'probe_max_ms' 'max' 50 "NFR-03 최장 무응답 ($Label)" -Optional:$ProbeOptional
}

# 탐색기 비교 복사 1회 (기록만). 걸린 ms 또는 $null
function Measure-ExplorerCopy {
    param([string]$Src, [int]$Expected)
    if (-not (Remove-Tree $fixtures.Explorer)) { return $null }
    [System.IO.Directory]::CreateDirectory($fixtures.Explorer) | Out-Null
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        if ($Src -like '*.zip') {
            # zip 내부 -> 로컬: 셸 CopyHere 는 비동기라 대상 파일 수가 찰 때까지 기다린다 (근사값)
            $shell = New-Object -ComObject Shell.Application
            $shell.NameSpace($fixtures.Explorer).CopyHere($shell.NameSpace($Src).Items(), 16)
            $limit = [DateTime]::UtcNow.AddSeconds($timeoutSec.longcopy)
            while (@(Get-ChildItem -LiteralPath $fixtures.Explorer -File -Recurse).Count -lt $Expected) {
                if ([DateTime]::UtcNow -gt $limit) { throw '시간 초과' }
                Start-Sleep -Milliseconds 100
            }
        } else {
            Add-Type -AssemblyName Microsoft.VisualBasic
            [Microsoft.VisualBasic.FileIO.FileSystem]::CopyDirectory($Src, $fixtures.Explorer,
                [Microsoft.VisualBasic.FileIO.UIOption]::AllDialogs, [Microsoft.VisualBasic.FileIO.UICancelOption]::ThrowException)
        }
        return $timer.Elapsed.TotalMilliseconds
    } catch {
        Write-Host "   탐색기 비교 복사 실패 (기록 없음): $_" -ForegroundColor Yellow
        return $null
    } finally {
        Remove-Tree $fixtures.Explorer | Out-Null
    }
}

$opsMetrics = @(
    @('op_ms', '조작 시간 (op_done - op_submit)'),
    @('progress_shown_ms', '제출 -> 진행률 창 보임'),
    @('op_threads_before', '조작 스레드 수 (시작 전)'),
    @('op_threads_max', '조작 스레드 수 (최대)'),
    @('op_threads_after', '조작 스레드 수 (끝난 뒤)'),
    @('proc_threads_max', '프로세스 스레드 수 최대 (스크립트)'),
    @('ui_max_ms', 'UI 단일 작업 최대'),
    @('probe_max_ms', '최장 무응답 (ResponsivenessProbe)'),
    @('pws_start_mb', '개인 작업 집합 시작 (MB)'),
    @('pws_max_mb', '개인 작업 집합 최대 (MB)'),
    @('pws_end_mb', '개인 작업 집합 끝 (MB)')
)

if ($CheckFixtures) {
    Write-Host "== 시험 파일 생성 · 삭제 확인 (작은 파일만, 1GB 파일 = 1MB): $($Scenario -join ', ')" -ForegroundColor Cyan
    $full = Get-RequiredByte -Needed $Scenario -Big 1GB
    Write-Host ('   전체 측정에 필요한 여유 {0:N1} GB, 현재 여유 {1:N1} GB ({2})' -f ($full / 1GB), ((Get-FreeByte) / 1GB),
        $(if ((Get-FreeByte) -ge $full) { '충분' } else { '부족: 전체 측정은 종료 코드 2 로 멈춤' }))
    if (-not (Test-DiskSpace -Needed $Scenario -Big $bigBytes)) { exit 2 }
    try {
        New-Fixture -Needed $Scenario
        foreach ($name in @('concurrent', 'drag')) {
            if ($Scenario -contains $name) { Reset-Destination $name }
        }
        Get-ChildItem -LiteralPath (Join-Path $work 'src'), $fixtures.Dst | ForEach-Object {
            if ($_.PSIsContainer) {
                '   {0}: 항목 {1}개' -f $_.Name, @(Get-ChildItem -LiteralPath $_.FullName).Count
            } else {
                '   {0}: {1:N1} MB' -f $_.Name, ($_.Length / 1MB)
            }
        } | Out-Host
        if (Test-Path -LiteralPath $fixtures.Zip) {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $archive = [System.IO.Compression.ZipFile]::OpenRead($fixtures.Zip)
            try { Write-Host "   zip 항목 수: $($archive.Entries.Count)" } finally { $archive.Dispose() }
        }
    } catch {
        Write-Host "시험 파일 생성 실패: $_" -ForegroundColor Red
        Remove-Fixture
        exit 2
    }
    Remove-Fixture
    Write-Host "삭제 확인: $(-not (Test-Path -LiteralPath $work))"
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

Write-Host "== 조작 측정: $Exe" -ForegroundColor Cyan
Write-Host "   CSV: $Out"
if (-not (Test-DiskSpace -Needed $Scenario -Big $bigBytes)) { exit 2 }
$savedClipboard = $null
try {
    try {
        New-Fixture -Needed $Scenario
    } catch {
        Write-Host "시험 파일 생성 실패: $_" -ForegroundColor Red
        exit 2
    }
    $profiles = @()

    if ($Scenario -contains 'clipboard') {
        try { $savedClipboard = Get-Clipboard -Raw } catch { $savedClipboard = $null }
        $rows = Invoke-Scenario -Name 'clipboard' -Variant 'small-10000' -Src $fixtures.Small -Dst '' -Path ''
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics @(
            @('clip_set_ms', '복사 · 잘라내기 UI 스레드 최대'),
            @('clip_notify_ms', '변경 알림 처리 최대'),
            @('ui_max_ms', 'UI 단일 작업 최대'),
            @('pws_max_mb', '개인 작업 집합 최대 (MB)')
        )
        $judged = Select-Judged $rows
        Test-Limit $judged 'clip_set_ms' 'max' 50 'NFR-03 클립보드 쓰기 (1만 항목)'
        Test-Limit $judged 'clip_notify_ms' 'max' 50 'NFR-03 클립보드 변경 알림'
        Test-Responsive $judged 'clipboard' -ProbeOptional
    }

    if ($Scenario -contains 'longcopy') {
        $sources = @(
            @{ Name = 'big-1gb'; Path = $fixtures.Big; Files = 1 },
            @{ Name = 'small-10000'; Path = $fixtures.Small; Files = $smallCount },
            @{ Name = 'zip-10000'; Path = $fixtures.Zip; Files = $smallCount }
        )
        foreach ($source in $sources) {
            $appMs = @()
            foreach ($path in $Via) {
                $variant = "$($source.Name)/$path"
                $rows = Invoke-Scenario -Name 'longcopy' -Variant $variant -Src $source.Path -Dst $fixtures.Dst -Path $path
                $profiles += @($rows | ForEach-Object { $_.profile })
                Show-Table -Rows $rows -Metrics $opsMetrics
                $judged = Select-Judged $rows
                Test-Responsive $judged "longcopy $variant"
                $appMs += Get-Column -Rows $judged -Name 'op_ms'
            }
            if (-not $SkipExplorerCompare) {
                $explorerMs = Measure-ExplorerCopy -Src $source.Path -Expected $source.Files
                $median = Get-Median $appMs
                $ratio = if ($null -ne $explorerMs -and $null -ne $median -and $explorerMs -gt 0) { '{0:N2}' -f ($median / $explorerMs) } else { '-' }
                Write-Host ('   기록: {0} 탐색기 복사 {1} ms, Winder 중앙값 {2} ms, 비율 {3}' -f $source.Name,
                    (Format-Value $explorerMs), (Format-Value $median), $ratio)
                $script:records.Add([pscustomobject][ordered]@{
                        scenario = 'explorer'; variant = $source.Name; run = 1; exit_code = $null; exit = $null
                        proc_threads_max = $null; op_ms = $explorerMs; exit_after_last_ms = $null
                    })
            }
        }
    }

    if ($Scenario -contains 'concurrent') {
        $rows = Invoke-Scenario -Name 'concurrent' -Variant "big-1gb x $concurrentCount" -Src $fixtures.Big -Dst $fixtures.Dst -Path ''
        $profiles += @($rows | ForEach-Object { $_.profile })
        foreach ($row in $rows) {
            $start = Get-Number $row.pws_start_mb
            $max = Get-Number $row.pws_max_mb
            $perOp = if ($null -ne $start -and $null -ne $max) { ($max - $start) / $concurrentCount } else { $null }
            $row | Add-Member -NotePropertyName 'pws_per_op_mb' -NotePropertyValue $perOp -Force
        }
        Show-Table -Rows $rows -Metrics ($opsMetrics + , @('pws_per_op_mb', '조작 1건당 개인 작업 집합 증가 (MB)'))
        $judged = Select-Judged $rows
        Test-Responsive $judged 'concurrent'
        Test-Limit $judged 'op_threads_after' 'max' 0 'NFR-03 동시 조작: 끝난 뒤 조작 스레드 수'
    }

    if ($Scenario -contains 'drag') {
        $rows = Invoke-Scenario -Name 'drag' -Variant 'breadcrumb-local' -Src $fixtures.Drag -Dst $fixtures.Dst -Path ''
        $profiles += @($rows | ForEach-Object { $_.profile })
        Show-Table -Rows $rows -Metrics $opsMetrics
        Test-Responsive (Select-Judged $rows) 'drag'
    }

    if ($Scenario -contains 'closewait') {
        foreach ($path in $Via) {
            $variant = "big-1gb/$path"
            $rows = Invoke-Scenario -Name 'closewait' -Variant $variant -Src $fixtures.Big -Dst $fixtures.Dst -Path $path
            $profiles += @($rows | ForEach-Object { $_.profile })
            Show-Table -Rows $rows -Metrics ($opsMetrics + , @('exit_after_last_ms', '마지막 작업 끝 -> 프로세스 종료'))
            $judged = Select-Judged $rows
            Test-Responsive $judged "closewait $variant"
            Test-Limit $judged 'exit_after_last_ms' 'max' 2000 "NFR-04 · 07 숨김 프로세스 종료 ($variant)"
        }
    }

    $nonRelease = @($profiles | Where-Object { $_ -and $_ -ne 'release' } | Select-Object -Unique)
    if ($nonRelease.Count -gt 0) {
        Write-Host "주의: $($nonRelease -join ', ') 빌드 값 (판정은 release)" -ForegroundColor Yellow
    }
} finally {
    if ($Scenario -contains 'clipboard' -and $savedClipboard) {
        try { Set-Clipboard -Value $savedClipboard } catch { Write-Host "클립보드 텍스트 복원 실패: $_" -ForegroundColor Yellow }
    }
    if ($script:records.Count -gt 0) {
        $script:records | Export-Csv -LiteralPath $runsOut -Encoding utf8 -Append
    }
    if ($KeepFiles) {
        Write-Host "시험 파일 유지: $work"
    } else {
        Remove-Fixture
    }
}

Write-Host ''
Write-Host "CSV: $Out"
Write-Host "스크립트 기록: $runsOut"
if ($script:broken) { exit 2 }
if ($script:failed) { exit 1 }
exit 0
