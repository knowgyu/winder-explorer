<#
.SYNOPSIS
앱 아이콘 생성 (FR-32): 둥근 사각형 (강조색) 위에 흰 폴더, 폴더 안에 열 구분선 2개 (칼럼뷰).
16 · 20 · 24 · 32 · 40 · 48 · 64 · 256 px PNG 를 담은 .ico 를 만든다.

.EXAMPLE
pwsh -File tools/make-icon.ps1 -Out crates/winder-app/res/winder.ico
#>
param([string]$Out = 'crates/winder-app/res/winder.ico')

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-RoundRect([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $d = [Math]::Max(0.5, $r * 2)
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

function New-IconPng([int]$s) {
    $bmp = [System.Drawing.Bitmap]::new($s, $s, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $u = $s / 16.0
    # 바탕: 강조색 둥근 사각형 (위 밝게, 아래 진하게).
    $bg = New-RoundRect (0.5 * $u) (0.5 * $u) (15 * $u) (15 * $u) (3.2 * $u)
    $top = [System.Drawing.Color]::FromArgb(255, 0x1F, 0x8A, 0xF0)
    $bottom = [System.Drawing.Color]::FromArgb(255, 0x00, 0x5A, 0xB8)
    $rect = [System.Drawing.RectangleF]::new(0, 0, $s, $s)
    $brush = [System.Drawing.Drawing2D.LinearGradientBrush]::new($rect, $top, $bottom, 90)
    $g.FillPath($brush, $bg)
    # 폴더: 탭 + 몸통 (흰색).
    $white = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::White)
    $tab = New-RoundRect (3 * $u) (3.6 * $u) (4.4 * $u) (2.4 * $u) (0.8 * $u)
    $g.FillPath($white, $tab)
    $body = New-RoundRect (3 * $u) (4.8 * $u) (10 * $u) (7.6 * $u) (1.1 * $u)
    $g.FillPath($white, $body)
    # 칼럼 구분선 2개 (강조색), 작은 크기에서도 보이게 최소 1 px.
    $lineWidth = [Math]::Max(1.0, 0.9 * $u)
    $pen = [System.Drawing.Pen]::new($bottom, $lineWidth)
    foreach ($x in 6.4, 9.6) {
        $g.DrawLine($pen, [float]($x * $u), [float](6.4 * $u), [float]($x * $u), [float](11.0 * $u))
    }
    $g.Dispose()
    $ms = [IO.MemoryStream]::new()
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    , $ms.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($s in $sizes) { , (New-IconPng $s) }
$stream = [IO.MemoryStream]::new()
$w = [IO.BinaryWriter]::new($stream)
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]; $data = $images[$i]
    $dim = if ($s -ge 256) { 0 } else { $s }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32)
    $w.Write([UInt32]$data.Length); $w.Write([UInt32]$offset)
    $offset += $data.Length
}
foreach ($data in $images) { $w.Write($data) }
$w.Flush()
$path = Join-Path (Get-Location) $Out
New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
[IO.File]::WriteAllBytes($path, $stream.ToArray())
"아이콘 생성: $Out ($($sizes -join ', ') px, $($stream.Length) 바이트)"
