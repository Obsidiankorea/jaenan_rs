# PC 앱(Tauri 'JaenanGisang') 윈도 설치 묶음 — 옛 저장소 build.py --rust 를 PowerShell 로 옮긴 것. docs/WINDOWS.md
#
#   pwsh deploy/windows/pack.ps1                 빌드 → dist/rust_pack → Velopack 설치파일(dist/설치파일_rust, 올리지 않음)
#   pwsh deploy/windows/pack.ps1 -Release        dist/릴리즈 에 만들고 공개 배포 저장소에 올린다(RELEASE_TOKEN 또는 gh 로그인)
#   pwsh deploy/windows/pack.ps1 -Release -Dry   dist/릴리즈 에 만들기만(올리지 않음 — GitHub Actions 시험 빌드)
#   pwsh deploy/windows/pack.ps1 -Release -Test  테스트판 — 채널 win-test 로 묶어 프리릴리즈 'test' 에 덮어 올린다
#                                                (설정 › 업데이트 '테스트판 미리 받기'를 켠 PC 만 받는다 · app/src/update.rs)
#
# 필요한 것: rustup(stable, MSVC) · VS Build Tools(C++) · .NET 8 SDK + vpk(dotnet tool install -g vpk --version 1.2.161) · git.
# ⚠️ 배포 저장소는 **공개** — 키(api_keys.txt) · 위키 비상 사본(wiki_seed.zip)은 묶음에서 빼고, 묶은 뒤 한 번 더 찾아본다.
[CmdletBinding()]
param(
    [switch]$Release,
    [switch]$Dry,
    [switch]$Test
)
$ErrorActionPreference = 'Stop'
# git 이 내는 한글(파일 이름 · 커밋 제목)을 바로 읽게 — 윈도 기본(cp949)이면 깨진다
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$Base = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $Base
$ReleaseRepo = 'Obsidiankorea/jaenan-report-release'   # app/src/update.rs RELEASE_REPO 와 같다
$Pack = Join-Path $Base 'dist\rust_pack'
$Out = Join-Path $Base ($(if ($Release) { 'dist\릴리즈' } else { 'dist\설치파일_rust' }))

# 판 이름 = 마지막 커밋 시각(KST) 'v2026.11.27.1245'(글자 순서가 곧 시간 순서) → Velopack semver 2026.11.271245.
# 늘 KST — 빌드 기계(CI 는 UTC) · 커밋한 PC 의 시간대와 상관없이 같은 커밋은 같은 판 이름.
# 테스트판(-Test)은 커밋 시각이 아니라 **빌드 시각**(KST) — 브랜치에 main 을 합친 커밋이 main 과 같은 분이어도 정식판보다 늘 새 판이 된다
$kst = [TimeSpan]::FromHours(9)
$ts = if ($Test) { [DateTimeOffset]::UtcNow } else { [DateTimeOffset]::FromUnixTimeSeconds([long](git log -1 --format=%ct).Trim()) }
$Ver = $ts.ToOffset($kst).ToString('\vyyyy.MM.dd.HHmm')
if (-not $Ver) { throw 'git log 로 판 이름을 못 얻었다' }
$y, $m, $d, $hm = $Ver.TrimStart('v').Split('.')
$SemVer = '{0}.{1}.{2}' -f [int]$y, [int]$m, ([int]$d * 10000 + [int]$hm)

if ($Release) {
    $dirty = git status --porcelain --untracked-files=no -- core reports hwp app webui template samples Cargo.toml Cargo.lock
    if ($dirty) { throw "커밋 안 된 변경이 있습니다 — 판 이름(커밋 시각)과 내용이 어긋나니 먼저 커밋하세요:`n$dirty" }
}

Write-Host "[빌드] cargo build --release --locked -p jaenan-app ($Ver)"
cargo build --release --locked -p jaenan-app
if ($LASTEXITCODE) { throw 'cargo 빌드 오류' }
$Target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Base 'target' }

Remove-Item -Recurse -Force $Pack -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Pack | Out-Null
Copy-Item (Join-Path $Target 'release\JaenanGisang.exe') (Join-Path $Pack '기상보고서.exe')

# 실을 파일 = 깃에 있는 template · samples. 파이썬 긴급 재현 저장본(template/samples)은 PC 앱이 쓰지 않고,
# 사례 녹화(samples/*.gz)는 처음 누를 때 클라우드(릴리즈 samples)에서 받는다 — index.json 만(app/src/sample.rs)
$files = (git -c core.quotepath=off ls-files -z template samples) -split "`0" | Where-Object { $_ }
foreach ($rel in $files) {
    if ($rel.StartsWith('template/samples/')) { continue }
    if ($rel.StartsWith('samples/') -and $rel.EndsWith('.gz')) { continue }
    $dst = Join-Path $Pack $rel
    New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
    Copy-Item -LiteralPath (Join-Path $Base $rel) -Destination $dst
}
# 업데이트 때 이 목록에 없는 것(설정 · 로그 …)만 넘겨받는다(app/src/update.rs)
$shipped = Get-ChildItem -Recurse -File $Pack | ForEach-Object { $_.FullName.Substring($Pack.Length + 1).Replace('\', '/') } | Sort-Object
[System.IO.File]::WriteAllText((Join-Path $Pack 'shipped.txt'), (($shipped -join "`n") + "`n"), [System.Text.UTF8Encoding]::new($false))
Write-Host "[묶음] $Pack — 파일 $($shipped.Count)개"

$vpk = (Get-Command vpk -ErrorAction SilentlyContinue).Source
if (-not $vpk) { $vpk = Join-Path $env:USERPROFILE '.dotnet\tools\vpk.exe' }
if (-not (Test-Path $vpk)) { throw 'vpk 가 없습니다 — dotnet tool install -g vpk --version 1.2.161' }
Remove-Item -Recurse -Force $Out -ErrorAction SilentlyContinue
$art = Join-Path $Base 'deploy\installer'
Write-Host "[설치파일] Velopack $SemVer → $Out"
# packId JaenanGisang · mainExe 기상보고서.exe 는 파이썬 설치판과 같다 — 파이썬 판도 다음 업데이트 때 이 판으로 넘어온다
$chan = @()
if ($Test) { $chan = @('--channel', 'win-test') }   # 정식판은 채널을 안 준다(기본 win — 깔린 PC 들이 기억한 채널)
& $vpk pack @chan --packId JaenanGisang --packVersion $SemVer --packDir $Pack `
    --mainExe '기상보고서.exe' --packTitle '기상재난관리' --packAuthors '경상남도' `
    --icon (Join-Path $art 'icon.ico') --splashImage (Join-Path $art 'splash.png') `
    --splashProgressColor '#2fa3dc' --shortcuts 'Desktop,StartMenuRoot' `
    --delta None --outputDir $Out --exclude '(^|[\\/])(api_keys\.txt|wiki_seed\.zip)$'
if ($LASTEXITCODE) { throw 'vpk pack 오류' }

# 공개 묶음 검사 — nupkg · zip 안 이름, Setup.exe 는 뒤에 붙은 묶음의 이름 바이트
Add-Type -AssemblyName System.IO.Compression.FileSystem
$bad = @('api_keys.txt', 'wiki_seed.zip')
$leak = @()
foreach ($f in Get-ChildItem -File $Out) {
    if ($f.Extension -in '.nupkg', '.zip') {
        $z = [System.IO.Compression.ZipFile]::OpenRead($f.FullName)
        try { $leak += $z.Entries | Where-Object { ($_.FullName -split '[\\/]')[-1] -in $bad } | ForEach-Object { "$($f.Name):$($_.FullName)" } }
        finally { $z.Dispose() }
    } elseif ($f.Extension -eq '.exe') {
        $text = [System.Text.Encoding]::Latin1.GetString([System.IO.File]::ReadAllBytes($f.FullName))
        $leak += $bad | Where-Object { $text.Contains($_) } | ForEach-Object { "$($f.Name):$_" }
    }
}
if ($leak) { throw "묶음에 빼야 할 파일이 들어 있습니다: $($leak -join ', ')" }
Write-Host '[검사] 묶음에 키 · 위키 사본 없음'

if (-not $Release -or $Dry) {
    Write-Host "[끝] 올리지 않음 — $Out"
    exit 0
}
$token = $env:RELEASE_TOKEN
if (-not $token) { $token = (gh auth token 2>$null) }
if (-not $token) { throw 'RELEASE_TOKEN(또는 gh 로그인)이 필요합니다' }
$title = (git log -1 --format=%s).Trim()
$name = "기상재난관리 $Ver — $title"
if ($Test) {
    # 테스트판 — 고정 태그 test 프리릴리즈를 지우고 새로(늘 하나만). 정식 '최신'(latest)에는 안 잡힌다
    $branch = (git rev-parse --abbrev-ref HEAD).Trim()
    $name = "테스트판 $Ver ($branch) — $title"
    if ($name.Length -gt 120) { $name = $name.Substring(0, 120) }
    $env:GH_TOKEN = $token
    Write-Host "[테스트판] $ReleaseRepo · test · $Ver"
    gh release delete test --repo $ReleaseRepo --yes --cleanup-tag 2>$null
    $files = Get-ChildItem -File $Out | ForEach-Object { $_.FullName }
    gh release create test @files --repo $ReleaseRepo --prerelease --title $name `
        --notes "설정 › 업데이트 › '테스트판 미리 받기'를 켠 PC 만 받습니다. 브랜치 $branch · $(git rev-parse --short HEAD)"
    if ($LASTEXITCODE) { throw '테스트판을 올리지 못했습니다' }
    Write-Host "[완료] https://github.com/$ReleaseRepo/releases/tag/test"
    exit 0
}
if ($name.Length -gt 120) { $name = $name.Substring(0, 120) }
Write-Host "[릴리즈] $ReleaseRepo · $Ver"
& $vpk upload github --outputDir $Out --repoUrl "https://github.com/$ReleaseRepo" --token $token `
    --tag $Ver --releaseName $name --publish
if ($LASTEXITCODE) { throw '릴리즈를 올리지 못했습니다(같은 판 이름이 이미 있는지 확인)' }
Write-Host "[완료] https://github.com/$ReleaseRepo/releases/tag/$Ver"
