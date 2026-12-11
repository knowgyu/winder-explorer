#Requires -Version 7.0
<#
.SYNOPSIS
  Winder 시작 시간 측정 (TV-04, NFR-01): release exe 를 새 프로세스로 N회 (기본 10회) 실행해 첫 프레임 ·
  ready · 참고 지표 2개 (창 전체 첫 그리기, 항목 그리기 끝) · 메모리의 중앙값을 낸다.

.DESCRIPTION
  매회 `winder.exe --measure-startup --measure-out <csv>` 로 실행한다. 앱이 내 PC 를 연 뒤 참고 지표까지 재고
  CSV 1줄을 쓴 다음 스스로 창을 닫는다 (crates/winder-app/src/measure.rs). 각 회는 앞 프로세스가 끝난 뒤
  시작한다 (프로세스 완전 종료). OS 파일 캐시는 따뜻한 상태라 재부팅 직후 값은 아니다 (Build and Test).

  모든 시간은 프로세스 생성 시각 (GetProcessTimes) 기준. 판정: 첫 프레임 중앙값 <= 300 ms (NFR-01),
  -IdleSeconds 를 주면 마지막에 1회 더 실행해 유휴 뒤 개인 작업 집합 <= 100 MB (NFR-04).

  종료 코드: 0 = 판정 통과, 1 = 판정 실패, 2 = 측정 실패 (exe 없음 · 측정 줄 없음).

.PARAMETER Runs
  반복 횟수 (기본 10).

.PARAMETER Exe
  측정할 exe (기본 target\release\winder.exe).

.PARAMETER Build
  측정 전에 cargo build --release -p winder-app 실행.

.PARAMETER IdleSeconds
  0 보다 크면 반복 뒤 1회 더 실행해 이 시간 유휴 뒤 메모리를 잰다 (NFR-04 = 60).

.PARAMETER Out
  CSV 경로 (기본 %TEMP%\winder-startup-<UTC 시각>.csv). 이미 있으면 덧붙인다.

.PARAMETER PauseMs
  각 회 사이 쉬는 시간 (기본 1000 ms).

.EXAMPLE
  pwsh -NoProfile -File tools/measure-startup.ps1 -Build
  pwsh -NoProfile -File tools/measure-startup.ps1 -Runs 10 -IdleSeconds 60
#>
[CmdletBinding()]
param(
    [ValidateRange(1, 1000)][int]$Runs = 10,
    [string]$Exe = '',
    [switch]$Build,
    [ValidateRange(0, 3600)][int]$IdleSeconds = 0,
    [string]$Out = '',
    [ValidateRange(0, 60000)][int]$PauseMs = 1000
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $root 'target\release\winder.exe' }
if (-not $Out) {
    $stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssZ')
    $Out = Join-Path ([System.IO.Path]::GetTempPath()) "winder-startup-$stamp.csv"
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

# One measured run. Returns the exit code (-1 = timeout, killed).
function Invoke-MeasureRun {
    param([int]$Idle)
    $info = [System.Diagnostics.ProcessStartInfo]::new($Exe)
    $info.UseShellExecute = $false
    # ArgumentList quotes each value (paths with spaces / Korean).
    $info.ArgumentList.Add('--measure-startup')
    $info.ArgumentList.Add('--measure-out')
    $info.ArgumentList.Add($Out)
    if ($Idle -gt 0) {
        $info.ArgumentList.Add('--measure-idle')
        $info.ArgumentList.Add([string]$Idle)
    }
    $process = [System.Diagnostics.Process]::Start($info)
    try {
        if (-not $process.WaitForExit((90 + $Idle) * 1000)) {
            $process.Kill()
            $process.WaitForExit()
            return -1
        }
        return $process.ExitCode
    } finally {
        $process.Dispose()
    }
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
        ForEach-Object { [double]::Parse($_, [System.Globalization.CultureInfo]::InvariantCulture) })
}

$existing = 0
if (Test-Path -LiteralPath $Out) { $existing = @(Import-Csv -LiteralPath $Out).Count }

# 측정 환경 점검: 화면 합성 (DWM) 한 프레임 시간. 화면 잠김 · 원격 연결 · 절전에서는 수백 ms 로 느려져 첫 프레임
# (DwmFlush 포함) 이 코드와 무관하게 늘어난다 (3 사이클 K-C3-04 조사 결과).
Add-Type -Namespace WinderMeasure -Name Dwm -MemberDefinition '[DllImport("dwmapi.dll")] public static extern int DwmFlush();' -ErrorAction SilentlyContinue
$flush = foreach ($n in 1..10) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    [void][WinderMeasure.Dwm]::DwmFlush()
    $sw.Elapsed.TotalMilliseconds
}
$flushMedian = ($flush | Sort-Object)[5]
Write-Host ('== 화면 합성 한 프레임 (DwmFlush 중앙값): {0:N1} ms' -f $flushMedian)
if ($flushMedian -gt 40) {
    Write-Host '   경고: 화면 합성이 느림 (화면 잠김 · 원격 연결 · 절전 추정). 첫 프레임 값은 기준 판정에 쓰지 말 것' -ForegroundColor Yellow
}

Write-Host "== 측정 $Runs 회: $Exe" -ForegroundColor Cyan
Write-Host "   CSV: $Out"
$failedRuns = 0
for ($i = 1; $i -le $Runs; $i++) {
    $code = Invoke-MeasureRun -Idle 0
    if ($code -ne 0) {
        $failedRuns++
        Write-Host "   $i 회: 종료 코드 $code" -ForegroundColor Yellow
    } else {
        Write-Host "   $i 회: 완료"
    }
    Start-Sleep -Milliseconds $PauseMs
}

if (-not (Test-Path -LiteralPath $Out)) {
    Write-Host '측정 줄 없음' -ForegroundColor Red
    exit 2
}
$rows = @(Import-Csv -LiteralPath $Out | Select-Object -Skip $existing)
if ($rows.Count -eq 0) {
    Write-Host '측정 줄 없음' -ForegroundColor Red
    exit 2
}

$metrics = @(
    @('first_frame_ms', '첫 프레임 (NFR-01: 첫 WM_PAINT + DwmFlush)', 'ms'),
    @('process_to_main_ms', '  그중 main 진입 전', 'ms'),
    @('main_to_frame_ms', '  그중 main -> 첫 프레임', 'ms'),
    @('window_ms', '  단계: 창', 'ms'),
    @('browser_ms', '  단계: 기본 보기', 'ms'),
    @('tree_ms', '  단계: 폴더 트리', 'ms'),
    @('frame_ms', '  단계: 첫 프레임', 'ms'),
    @('ready_ms', '첫 폴더 표시 완료 (ready)', 'ms'),
    @('full_frame_ms', '참고: 창 전체 첫 그리기', 'ms'),
    @('items_shown_ms', '항목 처음 보임', 'ms'),
    @('content_frame_ms', '참고: 항목 그리기 끝', 'ms'),
    @('pws_mb', '시작 직후 PrivateWorkingSetSize', 'MB')
)
$table = foreach ($m in $metrics) {
    $values = Get-Column -Rows $rows -Name $m[0]
    $median = Get-Median $values
    [pscustomobject]@{
        '지표'   = $m[1]
        '중앙값' = if ($null -eq $median) { '-' } else { '{0:N1} {1}' -f $median, $m[2] }
        '최소'   = if ($values.Count) { '{0:N1}' -f ($values | Measure-Object -Minimum).Minimum } else { '-' }
        '최대'   = if ($values.Count) { '{0:N1}' -f ($values | Measure-Object -Maximum).Maximum } else { '-' }
        'n'      = $values.Count
    }
}
$buildProfile = ($rows | Select-Object -First 1).profile
Write-Host ''
Write-Host "== 결과 (빌드 $buildProfile, 측정 $($rows.Count)/$Runs 회, 실패 $failedRuns 회)" -ForegroundColor Cyan
$table | Format-Table -AutoSize | Out-Host

$ok = $true
$firstMedian = Get-Median (Get-Column -Rows $rows -Name 'first_frame_ms')
if ($null -eq $firstMedian) {
    Write-Host '첫 프레임 값 없음' -ForegroundColor Red
    exit 2
}
if ($firstMedian -le 300) {
    Write-Host ('NFR-01 통과: 첫 프레임 중앙값 {0:N1} ms <= 300 ms' -f $firstMedian) -ForegroundColor Green
} else {
    Write-Host ('NFR-01 실패: 첫 프레임 중앙값 {0:N1} ms > 300 ms' -f $firstMedian) -ForegroundColor Red
    $ok = $false
}
if ($buildProfile -ne 'release') {
    Write-Host "주의: $buildProfile 빌드 값 (NFR-01 판정은 release)" -ForegroundColor Yellow
}

if ($IdleSeconds -gt 0) {
    Write-Host ''
    Write-Host "== 유휴 메모리: 1회 더 실행, 측정 뒤 $IdleSeconds 초 유휴" -ForegroundColor Cyan
    $before = @(Import-Csv -LiteralPath $Out).Count
    $code = Invoke-MeasureRun -Idle $IdleSeconds
    $idleRow = @(Import-Csv -LiteralPath $Out | Select-Object -Skip $before) | Select-Object -First 1
    if ($code -ne 0 -or -not $idleRow -or -not $idleRow.idle_pws_mb) {
        Write-Host "유휴 측정 실패 (종료 코드 $code)" -ForegroundColor Red
        $ok = $false
    } else {
        $pws = [double]::Parse($idleRow.idle_pws_mb, [System.Globalization.CultureInfo]::InvariantCulture)
        $line = '{0} 초 유휴 PrivateWorkingSetSize {1:N1} MB (PrivateUsage {2} MB)' -f $IdleSeconds, $pws, $idleRow.idle_private_mb
        if ($pws -le 100) {
            Write-Host "NFR-04 통과: $line" -ForegroundColor Green
        } else {
            Write-Host "NFR-04 실패: $line" -ForegroundColor Red
            $ok = $false
        }
    }
}

Write-Host ''
Write-Host "CSV: $Out"
if ($ok) { exit 0 }
exit 1
