#Requires -Version 7.0
<#
.SYNOPSIS
  Winder 검사: cargo fmt -> clippy -> test -> 소스 검사. CI (.github/workflows/ci.yml) 와 같은 순서.

.DESCRIPTION
  종료 코드 0 = 모두 통과, 1 = 실패 단계 있음. 소스 검사 항목:
  - AC-34-4 / NFR-13 (5 사이클 변경): 네트워크 API (WinHttp, WinInet, WSAStartup, TcpStream, UdpSocket,
    TcpListener, windows 기능 Win32_Networking) 는 자동 업데이트 모듈 (winder-shell/src/updater.rs, 기능은
    winder-shell/Cargo.toml 의 Win32_Networking_WinHttp) 밖에서 0건
  - NFR-13: HKEY_LOCAL_MACHINE 0건 (읽기만 하는 줄은 'check:allow-hklm-read' 표시로 허용)
  - NFR-18: 키보드 훅 (WH_KEYBOARD, WH_KEYBOARD_LL, SetWindowsHookEx) 0건
  - 구조: winder-core 는 windows 계열 crate 에 의존하지 않음, winder-core · winder-app 은 #![forbid(unsafe_code)]
  - AC-25-2 / BR-F-63: 색 상수 (COLORREF(0x..), RGB(숫자), D2D1_COLOR_F { r: 숫자 }, Rgb::new(숫자),
    Rgb { r: 숫자 }) 는 crates/winder-core/src/theme* 밖에 없음
  - AC-33-4 / BR-F-82: 파일 열거 · 파일 조작 · 썸네일 · 미리보기 · 검색 · 경로 해석 API 는
    winder-ui · winder-app 에 없고, winder-shell 에서는 첫 15줄에 'check:worker-module' 이 있는
    작업 스레드 모듈에만 있음 (UI 스레드에서 꼭 필요한 줄은 'check:allow-ui-thread' + 이유 주석).
    U2 추가 대상: 검색 결과 위치 (ISearchFolderItemFactory), 검색어 해석 (IQueryParserManager),
    색인 관리자 (CSearchManager, ISearchManager), 셸 폴더 이름 해석 (ParseDisplayName).
    U4: 'check:preview-module' 표시만으로는 이 규칙에서 빠지지 않음 (미리보기 모듈도 'check:worker-module' 필요)
  - NFR-13 / BR-N-25: 레지스트리 쓰기 API (RegSetValueEx, RegCreateKeyEx, RegDeleteValue, RegDeleteKey,
    RegDeleteTree 등, SHSetValue · SHDeleteKey 계열) 는 crates/winder-shell/src/registry.rs 에만
    (표시 옵션은 SHGetSetSettings 만). 주석 줄은 보지 않음
  - AC-04-5 / BR-O-03 / NFR-11 (U3 NFR Design Q6-A): 파일 복사 · 이동 · 삭제 API (CopyFile*, MoveFile*,
    DeleteFile*, RemoveDirectory*, ReplaceFile*, SHFileOperation*, FileRenameInfo · FileDispositionInfo,
    std::fs::{copy, rename, remove_*, hard_link}) 는 모든 crate 에서 금지. 예외:
    - Winder 자체 파일 모듈 (crates/winder-shell/src/ 의 log · settings · session) 에서 줄 끝에
      'check:allow-own-file' 표시가 있는 줄 (다른 파일에서는 표시가 있어도 위반)
    - 경로 목록: 시험 (crates/*/tests/), debug 검증 도구 (crates/winder-app/src/verify/)
  - AC-04-5 / BR-O-03 (U3 NFR Design Q6-A): IFileOperation* · FileOperation (CLSID) · PerformOperations 는
    첫 15줄에 'check:fileop-module' 이 있는 crates/winder-shell/src/ 모듈에만
  - U4 NFR Design Q6-A / NFR-08 (LC-39): 미리보기 처리기 인터페이스 (IPreviewHandler*, IInitializeWith*) 는
    첫 15줄에 'check:preview-module' 이 있는 crates/winder-shell/src/ 모듈에만. 그 모듈에서 CLSCTX 값은
    CLSCTX_LOCAL_SERVER 만 (CLSCTX_INPROC_* · CLSCTX_ALL · CLSCTX_SERVER 등 다른 CLSCTX_* 와 CLSCTX(숫자) = 위반)
  - U4 NFR Design Q6-A / NFR-03 (LC-37): 그래픽 장치 · 팩터리 · 렌더 대상 생성 (D3D11CreateDevice*,
    D2D1CreateFactory, D2D1CreateDevice, CreateDevice, CreateHwndRenderTarget) 은 첫 15줄에
    'check:graphics-module' 이 있는 crates/winder-ui/src/ 모듈에만
  - 위 다섯 규칙 (레지스트리 쓰기 · 파일 API · IFileOperation · 미리보기 · 그래픽) 은 주석 줄 (//, ///, //!) 을
    보지 않음 (문서 주석의 API 이름 언급 허용)

.PARAMETER SkipTests
  cargo test 를 건너뜀 (빠른 확인용, CI 에서는 쓰지 않음)

.PARAMETER SelfTest
  소스 검사 규칙 자체를 시험하고 끝냄: 작은 가상 소스 조각 (위반 예 · 허용 예) 을 규칙에 넣어 잡힘 · 안 잡힘을
  확인한다. 저장소 소스를 읽지 않고 cargo 도 실행하지 않음. 종료 코드 0 = 모두 기대대로, 1 = 어긋난 사례 있음
#>
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

function Invoke-CheckStep {
    param([string]$Label, [string[]]$Command)
    Write-Host "== $Label" -ForegroundColor Cyan
    $exe = $Command[0]
    $rest = @()
    if ($Command.Length -gt 1) { $rest = $Command[1..($Command.Length - 1)] }
    # Out-Host: the tool's stdout must not become part of this function's return value
    # (an array with output lines is always true, which would hide a failed step).
    & $exe @rest | Out-Host
    $code = $LASTEXITCODE
    if ($code -ne 0) {
        Write-Host "실패: $Label (종료 코드 $code)" -ForegroundColor Red
        return $false
    }
    return $true
}

# A source = repository-relative path ('/' separators) + lines. Rules only see sources, so -SelfTest can
# feed synthetic ones.
function New-Source {
    param([string]$Path, [string[]]$Lines)
    return [pscustomobject]@{ Path = $Path; Lines = @($Lines) }
}

function Read-Source {
    param([System.IO.FileInfo[]]$Files)
    foreach ($file in $Files) {
        $relative = [System.IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
        New-Source -Path $relative -Lines @(Get-Content -LiteralPath $file.FullName -Encoding UTF8)
    }
}

function Get-RustFile {
    param([string]$Dir)
    if (-not (Test-Path -LiteralPath $Dir)) { return @() }
    return @(Get-ChildItem -LiteralPath $Dir -Recurse -File -Filter '*.rs' |
        Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' })
}

# Returns "path:line: rule: text" for each line that matches one of $Patterns and not $AllowMarker.
function Find-Violation {
    param(
        [object[]]$Sources,
        [string[]]$Patterns,
        [string]$Rule,
        [string]$AllowMarker = '',
        [switch]$SkipComments
    )
    $found = @()
    foreach ($source in $Sources) {
        $lines = $source.Lines
        for ($i = 0; $i -lt $lines.Count; $i++) {
            $line = $lines[$i]
            if ($AllowMarker -and $line.Contains($AllowMarker)) { continue }
            if ($SkipComments -and $line.TrimStart().StartsWith('//')) { continue }
            foreach ($pattern in $Patterns) {
                if ($line -match $pattern) {
                    $found += "$($source.Path):$($i + 1): ${Rule}: $($line.Trim())"
                    break
                }
            }
        }
    }
    return $found
}

function Test-HeaderMarker {
    param([object]$Source, [string]$Marker, [int]$Lines = 15)
    return [bool]($Source.Lines | Select-Object -First $Lines | Where-Object { $_.Contains($Marker) })
}

# All source rules. $Sources = every .rs under crates/, $Manifests = every Cargo.toml (workspace included).
function Test-SourceRule {
    param([object[]]$Sources, [object[]]$Manifests)
    $violations = @()
    $allRs = @($Sources)
    $appRs = @($allRs | Where-Object { $_.Path -match '/src/' })
    $under = { param([string]$Prefix) @($allRs | Where-Object { $_.Path.StartsWith($Prefix) }) }

    # AC-34-4 / NFR-13: no network
    $net = @('\bWinHttp', '\bWinInet\b', '\bInternetOpen', '\bWSAStartup\b', '\bTcpStream\b', '\bUdpSocket\b', '\bTcpListener\b')
    # Cycle 5 (U20): only the auto update module talks to the network (WinHTTP, feature in winder-shell only).
    $updaterModule = 'crates/winder-shell/src/updater.rs'
    $violations += Find-Violation -Sources @($allRs | Where-Object { $_.Path -ne $updaterModule }) -Patterns $net -Rule 'network API (AC-34-4)'
    $violations += Find-Violation -Sources $Manifests -Patterns @('^\s*(reqwest|ureq|hyper|curl)\s*=') -Rule 'network dependency (AC-34-4)'
    $violations += Find-Violation -Sources @($Manifests | Where-Object { $_.Path -ne 'crates/winder-shell/Cargo.toml' }) -Patterns @('Win32_Networking') -Rule 'network dependency (AC-34-4)'
    $violations += Find-Violation -Sources @($Manifests | Where-Object { $_.Path -eq 'crates/winder-shell/Cargo.toml' }) -Patterns @('Win32_Networking_(?!WinHttp\b)') -Rule 'network dependency (AC-34-4)'

    # NFR-13: HKCU only
    $violations += Find-Violation -Sources $allRs -Patterns @('HKEY_LOCAL_MACHINE') -Rule 'HKLM (NFR-13)' -AllowMarker 'check:allow-hklm-read'

    # NFR-18: the resident hotkey process uses RegisterHotKey only, no keyboard hook anywhere
    $violations += Find-Violation -Sources $allRs -Patterns @('\bWH_KEYBOARD(_LL)?\b', '\bSetWindowsHookEx') -Rule 'keyboard hook (NFR-18)'

    # Structure: winder-core is pure; core and app forbid unsafe
    $coreManifest = @($Manifests | Where-Object { $_.Path -eq 'crates/winder-core/Cargo.toml' })
    $violations += Find-Violation -Sources $coreManifest -Patterns @('^\s*windows(-core|-sys)?\s*=') -Rule 'winder-core depends on windows'
    $violations += Find-Violation -Sources (& $under 'crates/winder-core/src/') -Patterns @('\bwindows(_core|_sys)?::') -Rule 'winder-core uses windows'
    foreach ($entry in @('crates/winder-core/src/lib.rs', 'crates/winder-app/src/main.rs')) {
        $source = $allRs | Where-Object { $_.Path -eq $entry } | Select-Object -First 1
        if (-not $source -or -not ($source.Lines | Where-Object { $_.Contains('#![forbid(unsafe_code)]') })) {
            $violations += "${entry}: missing #![forbid(unsafe_code)]"
        }
    }

    # AC-25-2 / BR-F-63: colors only from Palette (crates/winder-core/src/theme*)
    $colorFiles = @($appRs | Where-Object { $_.Path -notmatch '^crates/winder-core/src/theme' })
    $color = @('COLORREF\s*\(\s*0x', '\bRGB\s*\(\s*\d', 'D2D1_COLOR_F\s*\{\s*r\s*:\s*[\d.]', '\bRgb::new\s*\(\s*\d', '\bRgb\s*\{\s*r\s*:\s*\d')
    $violations += Find-Violation -Sources $colorFiles -Patterns $color -Rule 'color constant outside Palette (AC-25-2)'

    # AC-33-4 / BR-F-82: no file enumeration / file I/O / thumbnails / previews / search / path parsing
    # on the UI thread. check:preview-module alone does not exempt a module (U4 contract 10: the shell
    # preview module carries check:worker-module too).
    $io = @('\bEnumObjects\b', '\bIEnumIDList\b', '\bFindFirstFile', '\bread_dir\s*\(', '\bIFileOperation\b',
        '\bSHFileOperation', '\bCopyFile', '\bMoveFile', '\bDeleteFile', '\bIShellItemImageFactory\b',
        '\bIThumbnailCache\b', '\bIPreviewHandler\b', '\bISearchFolderItemFactory\b', '\bSHParseDisplayName\b',
        '\bSHCreateItemFromParsingName\b',
        # U2 (N24): search result folders, query parsing, index manager, folder-relative name parsing
        '\bSearchFolderItemFactory\b', '\bIQueryParserManager\b', '\bQueryParserManager\b', '\bCSearchManager\b',
        '\bISearchManager\b', '\bParseDisplayName\b')
    $uiSide = @(& $under 'crates/winder-ui/src/') + @(& $under 'crates/winder-app/src/')
    $violations += Find-Violation -Sources $uiSide -Patterns $io -Rule 'file I/O on the UI side (AC-33-4)' -AllowMarker 'check:allow-ui-thread'
    $shellNonWorker = @(& $under 'crates/winder-shell/src/' | Where-Object { -not (Test-HeaderMarker $_ 'check:worker-module') })
    $violations += Find-Violation -Sources $shellNonWorker -Patterns $io -Rule 'file I/O outside a worker module (AC-33-4)' -AllowMarker 'check:allow-ui-thread'

    # NFR-13 / BR-N-25: registry writes only in the U1 registry module (display options use SHGetSetSettings)
    $registryModule = 'crates/winder-shell/src/registry.rs'
    $notRegistry = @($allRs | Where-Object { $_.Path -ne $registryModule })
    $regWrite = @('\bReg(SetValue|SetKeyValue|CreateKey|DeleteValue|DeleteKey|DeleteTree|CopyTree|RestoreKey|ReplaceKey|SaveKey|RenameKey|LoadKey|UnLoadKey)\w*',
        '\bSH(SetValue|DeleteKey|DeleteEmptyKey|DeleteValue|RegSetUSValue|RegWriteUSValue|CopyKey)\w*')
    $violations += Find-Violation -Sources $notRegistry -Patterns $regWrite -Rule "registry write outside $registryModule (NFR-13)" -SkipComments

    # AC-04-5 / BR-O-03 / NFR-11 (U3 NFR Design Q6-A): copy / move / delete only through IFileOperation.
    # Own files (log, later settings / session) need a per-line marker; tests and debug verify tools are exempt.
    $fileApi = @('\bSHFileOperation', '\bCopyFile', '\bMoveFile', '\bDeleteFile', '\bRemoveDirectory', '\bReplaceFile',
        '\bFileRenameInfo', '\bFileDispositionInfo', '\bFILE_RENAME_INFO', '\bFILE_DISPOSITION_INFO',
        '\bfs::(copy|rename|remove_\w+|hard_link)\b',
        '\bstd::fs::\{[^}]*\b(copy|rename|remove_\w+|hard_link)\b')
    $fileApiExempt = '^crates/[^/]+/tests/|^crates/winder-app/src/verify/'
    $ownFileModule = '^crates/winder-shell/src/(log|settings|session|updater)(\.rs$|/)'
    $fileApiScope = @($allRs | Where-Object { $_.Path -notmatch $fileApiExempt })
    $ownFiles = @($fileApiScope | Where-Object { $_.Path -match $ownFileModule })
    $otherFiles = @($fileApiScope | Where-Object { $_.Path -notmatch $ownFileModule })
    $violations += Find-Violation -Sources $ownFiles -Patterns $fileApi -Rule 'file copy/move/delete API without check:allow-own-file (AC-04-5)' -AllowMarker 'check:allow-own-file' -SkipComments
    $violations += Find-Violation -Sources $otherFiles -Patterns $fileApi -Rule 'file copy/move/delete API outside IFileOperation (AC-04-5)' -SkipComments

    # AC-04-5 / BR-O-03: IFileOperation only in winder-shell modules whose header carries check:fileop-module
    $fileOp = @('\bIFileOperation\w*', '\bFileOperation\b', '\bPerformOperations\b')
    $notFileOpModule = @($allRs | Where-Object {
            -not $_.Path.StartsWith('crates/winder-shell/src/') -or -not (Test-HeaderMarker $_ 'check:fileop-module')
        })
    $violations += Find-Violation -Sources $notFileOpModule -Patterns $fileOp -Rule 'IFileOperation outside a check:fileop-module module (AC-04-5)' -SkipComments

    # U4 NFR Design Q6-A / NFR-08 (LC-39): preview handlers only in winder-shell modules whose header carries
    # check:preview-module, and those modules create COM objects out of process only.
    $previewModules = @(& $under 'crates/winder-shell/src/' | Where-Object { Test-HeaderMarker $_ 'check:preview-module' })
    $previewPaths = @($previewModules | ForEach-Object { $_.Path })
    $notPreviewModule = @($allRs | Where-Object { $previewPaths -notcontains $_.Path })
    $previewApi = @('\bIPreviewHandler\w*', '\bIInitializeWith\w+')
    $violations += Find-Violation -Sources $notPreviewModule -Patterns $previewApi -Rule 'preview handler outside a check:preview-module module (U4 Q6-A)' -SkipComments
    $inProcess = @('\bCLSCTX_(?!LOCAL_SERVER\b)\w+', '\bCLSCTX\s*\(')
    $violations += Find-Violation -Sources $previewModules -Patterns $inProcess -Rule 'CLSCTX other than CLSCTX_LOCAL_SERVER in a preview module (NFR-08, U4 Q6-A)' -SkipComments

    # U4 NFR Design Q6-A / NFR-03 (LC-37): graphics devices, factories and render targets only in winder-ui
    # modules whose header carries check:graphics-module.
    $graphicsApi = @('\bD3D11CreateDevice\w*', '\bD2D1CreateFactory\b', '\bD2D1CreateDevice\b', '\bCreateDevice\b',
        '\bCreateHwndRenderTarget\b')
    $notGraphicsModule = @($allRs | Where-Object {
            -not $_.Path.StartsWith('crates/winder-ui/src/') -or -not (Test-HeaderMarker $_ 'check:graphics-module')
        })
    $violations += Find-Violation -Sources $notGraphicsModule -Patterns $graphicsApi -Rule 'graphics device creation outside a check:graphics-module module (U4 Q6-A)' -SkipComments

    return $violations
}

# -SelfTest: each case adds or replaces one synthetic source on top of a clean base and states the rule it
# must trip (Expect = part of the rule text) or $null (no violation for that path).
function Invoke-SelfTest {
    $base = @(
        New-Source 'crates/winder-core/src/lib.rs' @('#![forbid(unsafe_code)]', 'pub mod column;')
        New-Source 'crates/winder-app/src/main.rs' @('#![forbid(unsafe_code)]', 'fn main() {}')
    )
    $baseManifests = @(
        New-Source 'Cargo.toml' @('[workspace]', 'members = ["crates/*"]')
        New-Source 'crates/winder-core/Cargo.toml' @('[package]', 'name = "winder-core"', '[dependencies]')
    )
    $preview = @('//! check:preview-module - preview handlers (U4 BR-C-36).', '//! check:worker-module - preview thread only.')
    $previewOnly = @('//! check:preview-module - preview handlers (U4 BR-C-36).')
    $graphics = @('//! check:graphics-module - device creation (U4 LC-37).')
    $worker = @('//! check:worker-module - worker thread only.')
    $padding = @(1..15 | ForEach-Object { "// line $_" })

    $cases = @(
        # Preview rule: handler names only in check:preview-module shell modules
        @{ Name = 'preview module uses IPreviewHandler out of process'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('use windows::Win32::UI::Shell::{IInitializeWithStream, IPreviewHandler};',
                'let handler: IPreviewHandler = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }?;',
                'let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None) }?;'); Expect = $null }
        @{ Name = 'IPreviewHandler in an unmarked shell module'; Path = 'crates/winder-shell/src/details.rs'
            Lines = $worker + @('let handler: IPreviewHandler = create()?;'); Expect = 'preview handler outside' }
        @{ Name = 'IPreviewHandlerVisuals in an unmarked shell module'; Path = 'crates/winder-shell/src/details.rs'
            Lines = $worker + @('let visuals: IPreviewHandlerVisuals = handler.cast()?;'); Expect = 'preview handler outside' }
        @{ Name = 'IInitializeWithStream in an unmarked shell module'; Path = 'crates/winder-shell/src/preview_info.rs'
            Lines = $worker + @('let init: IInitializeWithStream = handler.cast()?;'); Expect = 'preview handler outside' }
        @{ Name = 'IInitializeWithItem in an unmarked shell module'; Path = 'crates/winder-shell/src/preview_info.rs'
            Lines = $worker + @('use windows::Win32::UI::Shell::IInitializeWithItem;'); Expect = 'preview handler outside' }
        @{ Name = 'IInitializeWithFile in core'; Path = 'crates/winder-core/src/preview.rs'
            Lines = @('pub struct IInitializeWithFile;'); Expect = 'preview handler outside' }
        @{ Name = 'check:preview-module header in winder-ui does not count'; Path = 'crates/winder-ui/src/win/preview_host.rs'
            Lines = $previewOnly + @('let handler: IPreviewHandler = create()?;'); Expect = 'preview handler outside' }
        @{ Name = 'check:preview-module after line 15 does not count'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $padding + $preview + @('let handler: IPreviewHandler = create()?;'); Expect = 'preview handler outside' }
        @{ Name = 'IPreviewHandler named in a doc comment'; Path = 'crates/winder-core/src/preview.rs'
            Lines = @('//! The shell preview module hosts IPreviewHandler (IInitializeWithStream first).'); Expect = $null }
        @{ Name = 'preview module CLSCTX_INPROC_SERVER'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('unsafe { CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER) }'); Expect = 'CLSCTX other than CLSCTX_LOCAL_SERVER' }
        @{ Name = 'preview module CLSCTX_INPROC_HANDLER'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('let ctx = CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_HANDLER;'); Expect = 'CLSCTX other than CLSCTX_LOCAL_SERVER' }
        @{ Name = 'preview module CLSCTX_ALL'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('unsafe { CoCreateInstance(&clsid, None, CLSCTX_ALL) }'); Expect = 'CLSCTX other than CLSCTX_LOCAL_SERVER' }
        @{ Name = 'preview module CLSCTX_SERVER'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('use windows::Win32::System::Com::{CLSCTX_SERVER, CoCreateInstance};'); Expect = 'CLSCTX other than CLSCTX_LOCAL_SERVER' }
        @{ Name = 'preview module raw CLSCTX value'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('unsafe { CoCreateInstance(&clsid, None, CLSCTX(1)) }'); Expect = 'CLSCTX other than CLSCTX_LOCAL_SERVER' }
        @{ Name = 'preview module mentions CLSCTX_INPROC_SERVER in a comment'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $preview + @('// never CLSCTX_INPROC_SERVER here', 'unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }'); Expect = $null }
        @{ Name = 'CLSCTX_INPROC_SERVER outside preview modules is not this rule'; Path = 'crates/winder-shell/src/search.rs'
            Lines = $worker + @('unsafe { CoCreateInstance(&ConditionFactory, None, CLSCTX_INPROC_SERVER) }'); Expect = $null }
        # AC-33-4 keeps applying to preview modules (no exemption for check:preview-module)
        @{ Name = 'preview module without check:worker-module uses SHCreateItemFromParsingName'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $previewOnly + @('let item: IShellItem = unsafe { SHCreateItemFromParsingName(&path, None) }?;'); Expect = 'outside a worker module (AC-33-4)' }
        @{ Name = 'preview module without check:worker-module uses IPreviewHandler'; Path = 'crates/winder-shell/src/preview.rs'
            Lines = $previewOnly + @('let handler: IPreviewHandler = create()?;'); Expect = 'outside a worker module (AC-33-4)' }

        # Graphics rule: device creation only in check:graphics-module ui modules
        @{ Name = 'graphics module creates devices'; Path = 'crates/winder-ui/src/win/column/graphics.rs'
            Lines = $graphics + @('unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, None, flags, None, D3D11_SDK_VERSION, Some(&mut device), None, None) }?;',
                'let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None) }?;',
                'let d2d = unsafe { factory.CreateDevice(&dxgi) }?;',
                'let target = unsafe { factory.CreateHwndRenderTarget(&props, &hwnd_props) }?;'); Expect = $null }
        @{ Name = 'D3D11CreateDevice in an unmarked ui module'; Path = 'crates/winder-ui/src/win/column/paint.rs'
            Lines = @('unsafe { D3D11CreateDevice(None, kind, None, flags, None, D3D11_SDK_VERSION, Some(&mut device), None, None) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'D3D11CreateDeviceAndSwapChain in an unmarked ui module'; Path = 'crates/winder-ui/src/win/column/paint.rs'
            Lines = @('unsafe { D3D11CreateDeviceAndSwapChain(None, kind, None, flags, None, 7, None, None, None, None, None) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'D2D1CreateFactory in an unmarked ui module'; Path = 'crates/winder-ui/src/win/app/column_ui.rs'
            Lines = @('let f: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'D2D1CreateDevice in an unmarked ui module'; Path = 'crates/winder-ui/src/win/app/column_ui.rs'
            Lines = @('let d = unsafe { D2D1CreateDevice(&dxgi, None) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'CreateDevice method in an unmarked ui module'; Path = 'crates/winder-ui/src/win/preview_host.rs'
            Lines = @('let device = unsafe { factory.CreateDevice(&dxgi) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'CreateHwndRenderTarget in an unmarked ui module'; Path = 'crates/winder-ui/src/win/side_panel.rs'
            Lines = @('let t = unsafe { factory.CreateHwndRenderTarget(&props, &hwnd_props) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'check:graphics-module header in winder-shell does not count'; Path = 'crates/winder-shell/src/graphics.rs'
            Lines = $graphics + @('unsafe { D3D11CreateDevice(None, kind, None, flags, None, 7, None, None, None) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'check:graphics-module after line 15 does not count'; Path = 'crates/winder-ui/src/win/column/graphics.rs'
            Lines = $padding + $graphics + @('let d = unsafe { factory.CreateDevice(&dxgi) }?;'); Expect = 'graphics device creation outside' }
        @{ Name = 'CreateDeviceContext is not device creation'; Path = 'crates/winder-ui/src/win/column/paint.rs'
            Lines = @('let dc = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;'); Expect = $null }
        @{ Name = 'D3D11CreateDevice named in a comment'; Path = 'crates/winder-ui/src/win/column/paint.rs'
            Lines = @('// The device comes from graphics.rs (D3D11CreateDevice on a worker thread).'); Expect = $null }

        # Earlier rules (one hit each, guards the shared plumbing)
        @{ Name = 'network API'; Path = 'crates/winder-shell/src/net.rs'; Lines = @('let s = TcpStream::connect(addr)?;'); Expect = 'network API (AC-34-4)' }
        @{ Name = 'network dependency'; Path = 'crates/winder-ui/Cargo.toml'; Manifest = $true
            Lines = @('[dependencies]', 'reqwest = "0.12"'); Expect = 'network dependency (AC-34-4)' }
        @{ Name = 'HKLM write'; Path = 'crates/winder-shell/src/hotkey.rs'; Lines = @('let key = HKEY_LOCAL_MACHINE;'); Expect = 'HKLM (NFR-13)' }
        @{ Name = 'HKLM read with marker'; Path = 'crates/winder-shell/src/hotkey.rs'; Lines = @('let key = HKEY_LOCAL_MACHINE; // check:allow-hklm-read'); Expect = $null }
        @{ Name = 'keyboard hook'; Path = 'crates/winder-ui/src/keys.rs'; Lines = @('SetWindowsHookExW(WH_KEYBOARD_LL, proc, None, 0)'); Expect = 'keyboard hook (NFR-18)' }
        @{ Name = 'core manifest depends on windows'; Path = 'crates/winder-core/Cargo.toml'; Manifest = $true
            Lines = @('[dependencies]', 'windows = "0.61"'); Expect = 'winder-core depends on windows' }
        @{ Name = 'core uses windows'; Path = 'crates/winder-core/src/view.rs'; Lines = @('use windows::Win32::Foundation::HWND;'); Expect = 'winder-core uses windows' }
        @{ Name = 'core without forbid(unsafe_code)'; Path = 'crates/winder-core/src/lib.rs'; Lines = @('pub mod column;'); Expect = 'missing #![forbid(unsafe_code)]' }
        @{ Name = 'color constant outside theme'; Path = 'crates/winder-ui/src/win/status.rs'; Lines = @('let c = COLORREF(0x00FF00);'); Expect = 'color constant outside Palette' }
        @{ Name = 'color constant in theme'; Path = 'crates/winder-core/src/theme.rs'; Lines = @('let c = Rgb::new(255, 0, 0);'); Expect = $null }
        @{ Name = 'file enumeration on the UI side'; Path = 'crates/winder-ui/src/win/column.rs'; Lines = @('for e in std::fs::read_dir(p)? {}'); Expect = 'file I/O on the UI side (AC-33-4)' }
        @{ Name = 'file enumeration on the UI side with marker'; Path = 'crates/winder-ui/src/win/column.rs'
            Lines = @('let n = parse.ParseDisplayName(); // check:allow-ui-thread: reason'); Expect = $null }
        @{ Name = 'file enumeration in an unmarked shell module'; Path = 'crates/winder-shell/src/boundary.rs'; Lines = @('folder.EnumObjects(hwnd, flags)'); Expect = 'outside a worker module (AC-33-4)' }
        @{ Name = 'registry write outside registry.rs'; Path = 'crates/winder-shell/src/settings.rs'; Lines = @('RegSetValueExW(key, name, 0, REG_SZ, data)'); Expect = 'registry write outside' }
        @{ Name = 'registry write in registry.rs'; Path = 'crates/winder-shell/src/registry.rs'; Lines = @('RegSetValueExW(key, name, 0, REG_SZ, data)'); Expect = $null }
        @{ Name = 'own file delete without marker'; Path = 'crates/winder-shell/src/log.rs'; Lines = @('std::fs::remove_file(&old)?;'); Expect = 'without check:allow-own-file' }
        @{ Name = 'own file delete with marker'; Path = 'crates/winder-shell/src/log.rs'; Lines = @('std::fs::remove_file(&old)?; // check:allow-own-file'); Expect = $null }
        @{ Name = 'file delete outside IFileOperation'; Path = 'crates/winder-ui/src/win/details.rs'; Lines = @('DeleteFileW(path)'); Expect = 'outside IFileOperation (AC-04-5)' }
        @{ Name = 'file delete in tests'; Path = 'crates/winder-shell/tests/fileop.rs'; Lines = @('std::fs::remove_file(&p).unwrap();'); Expect = $null }
        @{ Name = 'IFileOperation outside fileop module'; Path = 'crates/winder-shell/src/column_enum.rs'
            Lines = $worker + @('let op: IFileOperation = create()?;'); Expect = 'outside a check:fileop-module module' }
    )

    $failures = 0
    $clean = @(Test-SourceRule -Sources $base -Manifests $baseManifests)
    if ($clean.Count -gt 0) {
        $clean | ForEach-Object { Write-Host "기준 소스가 위반으로 잡힘: $_" -ForegroundColor Red }
        $failures++
    }
    foreach ($case in $cases) {
        $source = New-Source -Path $case.Path -Lines $case.Lines
        $sources = @($base | Where-Object { $_.Path -ne $case.Path })
        $manifests = @($baseManifests | Where-Object { $_.Path -ne $case.Path })
        if ($case.Manifest) { $manifests += $source } else { $sources += $source }
        $hits = @(Test-SourceRule -Sources $sources -Manifests $manifests | Where-Object { $_.StartsWith("$($case.Path):") })
        $expect = $case.Expect
        $ok = if ($null -eq $expect) { $hits.Count -eq 0 } else { [bool]($hits | Where-Object { $_.Contains($expect) }) }
        $kind = if ($null -eq $expect) { '안 잡힘' } else { "잡힘 '$expect'" }
        if ($ok) {
            Write-Host "통과: $($case.Name) ($kind)"
        } else {
            Write-Host "실패: $($case.Name) (기대 = $kind)" -ForegroundColor Red
            if ($hits.Count -eq 0) { Write-Host '   실제: 위반 없음' -ForegroundColor Red }
            $hits | ForEach-Object { Write-Host "   실제: $_" -ForegroundColor Red }
            $failures++
        }
    }
    Write-Host ("자체 시험 {0}건 중 실패 {1}건" -f $cases.Count, $failures)
    return $failures -eq 0
}

if ($SelfTest) {
    Write-Host '== 소스 검사 규칙 자체 시험' -ForegroundColor Cyan
    if (Invoke-SelfTest) {
        Write-Host '자체 시험 통과' -ForegroundColor Green
        exit 0
    }
    Write-Host '자체 시험 실패' -ForegroundColor Red
    exit 1
}

Push-Location -LiteralPath $root
$ok = $true
try {
    $ok = (Invoke-CheckStep 'cargo fmt --check' @('cargo', 'fmt', '--all', '--', '--check')) -and $ok
    $ok = (Invoke-CheckStep 'cargo clippy -D warnings' @('cargo', 'clippy', '--workspace', '--all-targets', '--', '-D', 'warnings')) -and $ok
    if (-not $SkipTests) {
        $ok = (Invoke-CheckStep 'cargo test' @('cargo', 'test', '--workspace', '--no-fail-fast')) -and $ok
    }
    Write-Host '== 소스 검사' -ForegroundColor Cyan
    $crates = Join-Path $root 'crates'
    $sources = @(Read-Source (Get-RustFile $crates))
    $manifestFiles = @(Get-ChildItem -LiteralPath $crates -Recurse -File -Filter 'Cargo.toml' |
            Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' }) + @(Get-Item -LiteralPath (Join-Path $root 'Cargo.toml'))
    $manifests = @(Read-Source $manifestFiles)
    $violations = @(Test-SourceRule -Sources $sources -Manifests $manifests)
    if ($violations.Count -gt 0) {
        $violations | ForEach-Object { Write-Host $_ -ForegroundColor Red }
        Write-Host "실패: 소스 검사 $($violations.Count)건" -ForegroundColor Red
        $ok = $false
    } else {
        Write-Host '소스 검사 통과'
    }
} finally {
    Pop-Location
}

if ($ok) {
    Write-Host '검사 통과' -ForegroundColor Green
    exit 0
}
Write-Host '검사 실패' -ForegroundColor Red
exit 1
