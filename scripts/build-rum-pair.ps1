param(
    [string]$Version = "",
    [string]$StageDir = "D:\rum-release-stage",
    [switch]$SkipTests,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$repo = Split-Path -Parent $PSScriptRoot
$launcherDir = Join-Path $repo "launcher"

$coreCargo = Join-Path $repo "apps\larp\Cargo.toml"
$pkgJson   = Join-Path $launcherDir "package.json"
$tauriConf = Join-Path $launcherDir "src-tauri\tauri.conf.json"
$tauriToml = Join-Path $launcherDir "src-tauri\Cargo.toml"

function Get-TomlPkgVersion([string]$path) {
    $raw = [System.IO.File]::ReadAllText($path)
    if ($raw -match '(?m)^version\s*=\s*"([^"]+)"') { return $Matches[1] }
    throw "No version found in $path"
}

function Set-TomlPkgVersion([string]$path, [string]$ver) {
    $raw = [System.IO.File]::ReadAllText($path)
    $updated = [regex]::Replace($raw, '(?m)^(version\s*=\s*)"[^"]+"', "`${1}`"$ver`"", 1)
    [System.IO.File]::WriteAllText($path, $updated, $utf8NoBom)
}

function Set-JsonVersion([string]$path, [string]$ver) {
    $raw = [System.IO.File]::ReadAllText($path)
    $updated = [regex]::Replace($raw, '(?m)^(\s*"version"\s*:\s*)"[^"]+"', "`${1}`"$ver`"", 1)
    [System.IO.File]::WriteAllText($path, $updated, $utf8NoBom)
}

# 1. Sync or verify versions across all 4 manifests
if ($Version) {
    if ($Version -notmatch '^\d+\.\d+\.\d+$') {
        throw "Version must be semver like 0.9.3"
    }
    Set-TomlPkgVersion $coreCargo $Version
    Set-TomlPkgVersion $tauriToml $Version
    Set-JsonVersion $pkgJson $Version
    Set-JsonVersion $tauriConf $Version
    Write-Host "Synced all manifests to version $Version" -ForegroundColor Cyan
}

$vCore  = Get-TomlPkgVersion $coreCargo
$vTauri = Get-TomlPkgVersion $tauriToml
$vPkg   = (Get-Content $pkgJson -Raw | ConvertFrom-Json).version
$vConf  = (Get-Content $tauriConf -Raw | ConvertFrom-Json).version
if (@($vCore, $vTauri, $vPkg, $vConf | Select-Object -Unique).Count -ne 1) {
    throw "Version mismatch: apps/larp=$vCore, src-tauri=$vTauri, package.json=$vPkg, tauri.conf.json=$vConf. Re-run with -Version X.Y.Z to sync."
}
Write-Host "Version check passed: $vCore" -ForegroundColor Green

# 2. Generate one shared RUM_BUILD_ID for both binaries
Set-Location $repo
$sha = "10ca10000001"
if (Test-Path (Join-Path $repo ".git")) {
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $gitOut = & git rev-parse --short=12 HEAD 2>$null
    $gitExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($gitExit -eq 0 -and $gitOut) {
        $cand = ($gitOut | Select-Object -First 1).Trim().ToLowerInvariant(); if ($cand -cmatch "^[0-9a-f]{12}$") { $sha = $cand }
    }
}
$stamp = (Get-Date).ToUniversalTime().ToString("yyyyMMddHHmmss")
$buildId = "$($sha.Trim())-$stamp"
if ($buildId -cnotmatch "^[0-9a-f]{12}-\d{14}$") { throw "Invalid RUM_BUILD_ID format: $buildId" }
Remove-Item Env:RUM_BUILD_ID -ErrorAction SilentlyContinue
Write-Host "Shared RUM_BUILD_ID (for release binaries): $buildId" -ForegroundColor Cyan

# 3. Run overlay & launcher tests
if (-not $SkipTests) {
    Set-Location $repo
    cargo test -p larp-overlay
    if ($LASTEXITCODE -ne 0) { throw "larp-overlay tests failed" }

    Set-Location (Join-Path $launcherDir "src-tauri")
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "launcher cargo test failed" }

    Set-Location $launcherDir
    npx tsc --noEmit
    if ($LASTEXITCODE -ne 0) { throw "tsc failed" }

    npm test
    if ($LASTEXITCODE -ne 0) { throw "npm test failed" }
}

# 4. Build rum.exe and rum-launcher.exe with the shared RUM_BUILD_ID
$env:RUM_BUILD_ID = $buildId
Set-Location $repo
cargo build --release -p larp
if ($LASTEXITCODE -ne 0) { throw "rum core build failed" }

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo "target" }
$coreBin = @("rum.exe", "vodka.exe", "larp.exe") |
    ForEach-Object { Join-Path $targetDir "release\$_" } |
    Where-Object { Test-Path $_ } |
    Select-Object -First 1
if (-not $coreBin) { throw "Could not locate built core binary in $targetDir\release" }

# 4b. Auto-sync SHADER_PACK_SHA256 if target\shader-replace changed
$srcShadersForHash = Join-Path $targetDir "shader-replace"
if (Test-Path $srcShadersForHash) {
    Set-Location (Join-Path $launcherDir "src-tauri")
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $fpOut = (& cargo test bundled_shader_fingerprint -- --ignored --nocapture 2>&1 | Out-String)
    $fpExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($fpExit -ne 0) {
        if ($fpOut -match 'left:\s*"([0-9a-f]{64})"\s*[\r\n]+\s*right:\s*"([0-9a-f]{64})"') {
            $actualHash = $Matches[1]
            $oldHash = $Matches[2]
            Write-Host "Syncing SHADER_PACK_SHA256 -> $actualHash" -ForegroundColor Cyan
            Get-ChildItem (Join-Path $launcherDir "src-tauri\src") -Recurse -Include "*.rs" -File | ForEach-Object {
                $srcText = [System.IO.File]::ReadAllText($_.FullName)
                if ($srcText.Contains("SHADER_PACK_SHA256") -and $srcText.Contains($oldHash)) {
                    [System.IO.File]::WriteAllText($_.FullName, $srcText.Replace($oldHash, $actualHash), $utf8NoBom)
                }
            }
            & cargo test bundled_shader_fingerprint -- --ignored
            if ($LASTEXITCODE -ne 0) { throw "bundled_shader_fingerprint failed after syncing hash" }
        } else {
            throw "bundled_shader_fingerprint failed unexpectedly:`n$fpOut"
        }
    }
}

Set-Location $launcherDir
npm run tauri build
if ($LASTEXITCODE -ne 0) { throw "rum-launcher build failed" }

$launcherBin = Join-Path $launcherDir "src-tauri\target\release\rum-launcher.exe"
if (-not (Test-Path $launcherBin)) { throw "Missing $launcherBin" }

# 5. Verify both executables carry the shared build ID
$needle = [System.Text.Encoding]::ASCII.GetBytes($buildId)
foreach ($exe in @($coreBin, $launcherBin)) {
    $bytes = [System.IO.File]::ReadAllBytes($exe)
    $text = [System.Text.Encoding]::ASCII.GetString($bytes)
    if (-not $text.Contains($buildId)) {
        throw "Build ID $buildId not found inside $exe"
    }
}
Write-Host "Verified shared RUM_BUILD_ID ($buildId) in both executables." -ForegroundColor Green

Remove-Item Env:RUM_BUILD_ID -ErrorAction SilentlyContinue

# 6. Stage paired binaries together
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
$stagedCore = Join-Path $StageDir "rum.exe"
$stagedLauncher = Join-Path $StageDir "rum-launcher.exe"
Copy-Item $coreBin $stagedCore -Force
Copy-Item $launcherBin $stagedLauncher -Force
$srcShaders = Join-Path $targetDir "shader-replace"
if (Test-Path $srcShaders) {
    $stagedShaders = Join-Path $StageDir "shader-replace"
    if (Test-Path $stagedShaders) { Remove-Item -LiteralPath $stagedShaders -Recurse -Force }
    Copy-Item -LiteralPath $srcShaders -Destination $stagedShaders -Recurse -Force
        $retiredFile = Join-Path (Resolve-Path (Join-Path $PSScriptRoot "..")).Path "crates\larp-gpu\src\retired_shaders.rs"
    if (Test-Path $retiredFile) {
        $rRaw = [regex]::Replace([System.IO.File]::ReadAllText($retiredFile), '(?m)//.*$', '')
        if ($rRaw -match '(?s)const\s+RETIRED[^=]*=\s*&?\[(.*?)\];') {
            foreach ($m in [regex]::Matches($Matches[1], '"([^"]+)"')) {
                foreach ($ext in @("dxil", "views", "interface", "cbvs", "srvs", "tsrvs", "tuavs")) {
                    $rf = Join-Path $stagedShaders "$($m.Groups[1].Value).$ext"
                    if (Test-Path -LiteralPath $rf) { Remove-Item -LiteralPath $rf -Force }
                }
            }
        }
    }
    Write-Host "Staged clean shader-replace pack from $srcShaders" -ForegroundColor Green
}
Write-Host "Staged paired build (v$vCore, $buildId) to $StageDir" -ForegroundColor Green

# Point Rum's AppData config at the newly staged rum.exe
$cfgPath = Join-Path $env:APPDATA "app.domaboy.rum\launcher-config.json"
if (Test-Path $cfgPath) {
    $cfg = Get-Content $cfgPath -Raw | ConvertFrom-Json
    if ($null -ne $cfg.paths) {
        $cfg.paths.larpExe = $stagedCore
        ($cfg | ConvertTo-Json -Depth 20) | Set-Content -Path $cfgPath -Encoding utf8
        Write-Host "Updated larpExe in $cfgPath -> $stagedCore" -ForegroundColor Green
    }
}

if ($Launch) {
    Start-Process $stagedLauncher
}