param(
    [string]$StageDir = "D:\rum-release-stage",
    [string]$OutDir = "D:\rum-release-stage\dist",
    [string]$ZipName = "rum-win64.zip"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$coreExe     = Join-Path $StageDir "rum.exe"
$launcherExe = Join-Path $StageDir "rum-launcher.exe"
$shaderDir   = Join-Path $StageDir "shader-replace"

foreach ($req in @($coreExe, $launcherExe, $shaderDir)) {
    if (-not (Test-Path -LiteralPath $req)) {
        throw "Missing required release item: $req"
    }
}

# 1. Verify rum.exe and rum-launcher.exe share the same valid release RUM-BUILD-ID
function Get-BuildId([string]$path) {
    $ascii = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($path))
    $m = [regex]::Match($ascii, 'RUM-BUILD-ID:([0-9a-f]{12}-\d{14});')
    if (-not $m.Success) { return $null }
    return $m.Groups[1].Value
}

$coreId = Get-BuildId $coreExe
if (-not $coreId) {
    throw "rum.exe has no valid release RUM-BUILD-ID (<12-hex>-<14-digits>). Run scripts\build-rum-pair.ps1 first."
}
$launcherAscii = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($launcherExe))
if (-not $launcherAscii.Contains($coreId)) {
    throw "Build ID mismatch: rum.exe is $coreId, but rum-launcher.exe does not contain that ID."
}
Write-Host "Verified paired RUM_BUILD_ID: $coreId" -ForegroundColor Green

# 2. Remove dev markers and retired shader files before zipping
foreach ($marker in @(".vodka-build", ".rum-build", ".shader-pack-version")) {
    $mPath = Join-Path $shaderDir $marker
    if (Test-Path -LiteralPath $mPath) {
        Remove-Item -LiteralPath $mPath -Recurse -Force
        Write-Host "Removed marker from stage: $marker" -ForegroundColor Yellow
    }
}

$retiredStems = @()
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$retiredFile = Join-Path $repoRoot "crates\larp-gpu\src\retired_shaders.rs"
if (Test-Path -LiteralPath $retiredFile) {
    $rRaw = [regex]::Replace([System.IO.File]::ReadAllText($retiredFile), '(?m)//.*$', '')
    if ($rRaw -match '(?s)const\s+RETIRED[^=]*=\s*&?\[(.*?)\];') {
        $retiredStems = [regex]::Matches($Matches[1], '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value }
        $pruned = 0
        foreach ($stem in $retiredStems) {
            Get-ChildItem -LiteralPath $shaderDir -Filter "$stem.*" -File -ErrorAction SilentlyContinue | ForEach-Object {
                Remove-Item -LiteralPath $_.FullName -Force
                Write-Host "Pruned retired shader from stage: $($_.Name)" -ForegroundColor Yellow
                $pruned++
            }
        }
        if ($pruned -gt 0) {
            Write-Host "Removed $pruned retired shader file(s) before packaging." -ForegroundColor Green
        }
    }
}

# 3. Create rum-win64.zip with forward-slash paths
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$zipPath = Join-Path $OutDir $ZipName
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}

$zip = [System.IO.Compression.ZipFile]::Open($zipPath, [System.IO.Compression.ZipArchiveMode]::Create)
$entryCount = 0
try {
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $coreExe, "rum.exe", [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $launcherExe, "rum-launcher.exe", [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
    $entryCount += 2

    $shaderRoot = (Resolve-Path -LiteralPath $shaderDir).Path.TrimEnd('\')
    Get-ChildItem -LiteralPath $shaderRoot -Recurse -File | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($shaderRoot.Length + 1).Replace('\', '/')
        $entryName = "shader-replace/$rel"
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entryName, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
        $entryCount++
    }
} finally {
    $zip.Dispose()
}

# 4. Verify zero retired shaders made it into the ZIP
if ($retiredStems.Count -gt 0) {
    $checkZip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $pattern = ($retiredStems | ForEach-Object { [regex]::Escape($_) }) -join '|'
        $bad = $checkZip.Entries | Where-Object { $_.FullName -match $pattern }
        if ($bad) {
            throw "Retired shader(s) found inside ZIP: $($bad.FullName -join ', ')"
        }
    } finally {
        $checkZip.Dispose()
    }
}

# 5. Write SHA256SUMS.txt in standard sha256sum format (required by Rum's updater)
$sha256 = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText($sumsPath, "$sha256  $ZipName`n", $utf8NoBom)

$sizeMb = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 2)
Write-Host "`nPackaged GitHub Release assets in ${OutDir}:" -ForegroundColor Green
Write-Host "  $ZipName ($sizeMb MB, $entryCount files)" -ForegroundColor Cyan
Write-Host "  SHA256SUMS.txt ($sha256)" -ForegroundColor Cyan