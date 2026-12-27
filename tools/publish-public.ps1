<#
.SYNOPSIS
공개 저장소 배포 (FR-44): 개발 저장소 HEAD 에서 과정 자료를 뺀 파일을 공개 저장소 작업 폴더로 옮기고,
검사를 통과하면 공개용 작성자로 커밋 · 태그한다. push 는 -Push 를 줄 때만 한다.

.DESCRIPTION
- 과정 자료 = .aidlc-rule-details/, .claude/, CLAUDE.md, AGENTS.md, aidlc-docs/private/ (개발 저장소 전용 기록), 공개 저장소에 넣지 않음
- 검사 (하나라도 걸리면 중단, 커밋 없음):
  1. 과정 자료 경로가 남아 있음
  2. 개인 정보 문자열: 개발 저장소 커밋 작성자 이메일 (noreply 제외) + tools/publish-public.local.txt
     (git 이 무시하는 로컬 파일, 한 줄에 하나) 의 문자열
  3. 비밀값 모양: GitHub 토큰, AWS 키, 개인 키 블록, Anthropic 키
- 작업 폴더가 없으면 공개 저장소를 clone 한다 (gh 필요)

.EXAMPLE
pwsh -File tools/publish-public.ps1 -Tag v0.1.1 -WorkDir C:\work\winder-explorer
pwsh -File tools/publish-public.ps1 -Tag v0.1.1 -WorkDir C:\work\winder-explorer -Push
pwsh -File tools/publish-public.ps1 -SelfTest
#>
param(
    [string]$Tag,
    [string]$WorkDir,
    [string]$Repo = 'knowgyu/winder-explorer',
    [string]$AuthorName = 'knowgyu',
    [string]$AuthorEmail = '177282334+knowgyu@users.noreply.github.com',
    [switch]$Push,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$Excluded = @('.aidlc-rule-details', '.claude', 'CLAUDE.md', 'AGENTS.md', 'aidlc-docs/private')
$SecretPatterns = @(
    'ghp_[A-Za-z0-9]{30,}',
    'github_pat_[A-Za-z0-9_]{30,}',
    'AKIA[0-9A-Z]{16}',
    '-----BEGIN [A-Z ]*PRIVATE KEY-----',
    'sk-ant-[A-Za-z0-9_-]{20,}'
)

function Get-PrivatePatterns([string]$root) {
    $emails = git -C $root log --format='%ae' | Sort-Object -Unique |
        Where-Object { $_ -and $_ -notmatch 'noreply' }
    $local = Join-Path $root 'tools/publish-public.local.txt'
    $extra = if (Test-Path $local) {
        Get-Content $local | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') }
    } else { @() }
    @($emails) + @($extra) | Sort-Object -Unique
}

# 검사: 걸린 항목 목록 (빈 목록 = 통과).
function Find-Problems([string]$dir, [string[]]$private) {
    $problems = [System.Collections.Generic.List[string]]::new()
    foreach ($name in $Excluded) {
        if (Test-Path (Join-Path $dir $name)) { $problems.Add("과정 자료 경로: $name") }
    }
    $files = Get-ChildItem $dir -Recurse -File -Force | Where-Object { $_.FullName -notmatch '[\\/]\.git[\\/]' }
    foreach ($file in $files) {
        if ($file.Length -gt 20MB) { continue }
        $text = [IO.File]::ReadAllText($file.FullName)
        $rel = $file.FullName.Substring($dir.Length).TrimStart('\', '/')
        foreach ($p in $private) {
            if ($text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $problems.Add("개인 정보 문자열 ($($p.Length)자): $rel")
            }
        }
        foreach ($p in $SecretPatterns) {
            if ($text -match $p) { $problems.Add("비밀값 모양 ($p): $rel") }
        }
    }
    $problems
}

if ($SelfTest) {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "publish-selftest-$PID"
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        Set-Content (Join-Path $tmp 'ok.txt') 'hello'
        $clean = @(Find-Problems $tmp @('secret-name'))
        New-Item -ItemType Directory -Force (Join-Path $tmp '.claude') | Out-Null
        Set-Content (Join-Path $tmp 'bad.txt') 'by Secret-Name here'
        Set-Content (Join-Path $tmp 'key.txt') ('ghp_' + ('a' * 36))
        $dirty = @(Find-Problems $tmp @('secret-name'))
        $ok = ($clean.Count -eq 0) -and ($dirty.Count -eq 3)
        "자체 시험: 깨끗한 폴더 문제 $($clean.Count)건, 오염 폴더 문제 $($dirty.Count)건 (기대 0, 3)"
        if (-not $ok) { throw '자체 시험 실패' }
        '자체 시험 통과'
    } finally {
        Remove-Item -Recurse -Force $tmp
    }
    return
}

if (-not $Tag -or -not $WorkDir) { throw '-Tag 와 -WorkDir 가 필요합니다' }
if ($Tag -notmatch '^v\d+\.\d+\.\d+$') { throw "태그 형식이 아닙니다: $Tag" }
$root = (git rev-parse --show-toplevel).Trim()
if (git -C $root status --porcelain) { throw '개발 저장소에 커밋하지 않은 변경이 있습니다' }
$head = (git -C $root rev-parse --short HEAD).Trim()

if (-not (Test-Path (Join-Path $WorkDir '.git'))) {
    gh repo clone $Repo $WorkDir
    if ($LASTEXITCODE) { throw 'clone 실패' }
}
git -C $WorkDir fetch --quiet origin
git -C $WorkDir checkout --quiet main
git -C $WorkDir reset --quiet --hard origin/main
if (git -C $WorkDir tag --list $Tag) { throw "공개 저장소에 이미 태그가 있습니다: $Tag" }

# 공개 작업 폴더를 비우고 (.git 제외) HEAD 내용을 풀어 넣은 뒤 과정 자료를 뺀다.
Get-ChildItem $WorkDir -Force | Where-Object Name -ne '.git' | Remove-Item -Recurse -Force
$archive = Join-Path ([IO.Path]::GetTempPath()) "winder-publish-$PID.zip"
git -C $root archive --format=zip -o $archive HEAD
Expand-Archive $archive -DestinationPath $WorkDir -Force
Remove-Item $archive
foreach ($name in $Excluded) {
    $path = Join-Path $WorkDir $name
    if (Test-Path $path) { Remove-Item -Recurse -Force $path }
}

$problems = @(Find-Problems (Resolve-Path $WorkDir).Path (Get-PrivatePatterns $root))
if ($problems.Count) {
    $problems | ForEach-Object { "검사 걸림: $_" }
    git -C $WorkDir reset --quiet --hard origin/main
    git -C $WorkDir clean -fdq
    throw "검사 실패 ($($problems.Count)건), 공개 작업 폴더를 되돌렸습니다"
}
'검사 통과'

git -C $WorkDir add -A
git -C $WorkDir -c "user.name=$AuthorName" -c "user.email=$AuthorEmail" commit --quiet -m "Release $Tag"
if ($LASTEXITCODE) { throw '커밋 실패 (바뀐 내용이 없을 수 있음)' }
git -C $WorkDir -c "user.name=$AuthorName" -c "user.email=$AuthorEmail" tag -a $Tag -m "Winder $Tag"
"공개 저장소 커밋 $(git -C $WorkDir rev-parse --short HEAD) · 태그 $Tag (개발 저장소 $head)"
if ($Push) {
    git -C $WorkDir push --quiet origin main
    git -C $WorkDir push --quiet origin $Tag
    "push 완료: $Repo main, $Tag"
} else {
    "push 하지 않음. 확인 후: git -C `"$WorkDir`" push origin main; git -C `"$WorkDir`" push origin $Tag"
}
