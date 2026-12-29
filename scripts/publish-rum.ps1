param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Remote = "origin",
    [string]$Branch = "",
    [string]$DistDir = "",
    [switch]$SkipChecks,
    [switch]$SkipBuild,
    [switch]$Snapshot,
    [switch]$NoTag,
    [switch]$Release,
    [switch]$Yes
)

# Keep Continue so PowerShell 5.1 does not treat git/cargo stderr progress as fatal;
# every command is explicitly checked via $LASTEXITCODE.
$ErrorActionPreference = "Continue"

function Run-Cmd {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [string[]]$Args = @()
    )
    Write-Host ">> $Exe $($Args -join ' ')" -ForegroundColor DarkGray
    & $Exe @Args
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed ($LASTEXITCODE): $Exe $($Args -join ' ')"
    }
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $RepoRoot

# Normalize version ("v1.1.0" or "1.1.0" -> "1.1.0", tag "v1.1.0")
$CleanVersion = $Version.Trim().TrimStart('v', 'V')
if ($CleanVersion -notmatch '^\d+\.\d+\.\d+([\-+][0-9A-Za-z\.-]+)?$') {
    throw "Invalid version '$Version'. Expected SemVer like 1.1.0 or v1.1.0."
}
$TagName   = "v$CleanVersion"
$CommitMsg = "Rum $TagName source"

# 1. Git safety checks
if (-not (Test-Path ".git")) {
    throw "Not a git repository: $RepoRoot"
}
foreach ($inProgress in @(".git\CHERRY_PICK_HEAD", ".git\MERGE_HEAD", ".git\rebase-merge", ".git\rebase-apply")) {
    if (Test-Path $inProgress) {
        throw "Git operation in progress ($inProgress). Finish or abort it before publishing."
    }
}

$remoteUrl = (git remote get-url $Remote 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($remoteUrl)) {
    throw "Git remote '$Remote' not found. Add it with: git remote add origin <your-github-repo-url>"
}
if ($remoteUrl -match 'vodka-continued|ClemEsBot1') {
    throw "Refusing to push to '$remoteUrl' (looks like upstream vodka-continued, not your Rum repo)."
}

$currentBranch = (git rev-parse --abbrev-ref HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $currentBranch -eq "HEAD") {
    throw "Detached HEAD detected. Checkout a branch (e.g. main) before publishing."
}
if ([string]::IsNullOrWhiteSpace($Branch)) {
    $Branch = $currentBranch
}

# 2. Optional compile & test checks
if (-not $SkipChecks) {
    Write-Host "`n=== Step 1/4: Running workspace & launcher checks ===" -ForegroundColor Cyan
    Run-Cmd "cargo" @("check", "--workspace")
    Run-Cmd "cargo" @("test", "-p", "larp-gpu", "emptypages")
    Run-Cmd "cargo" @("test", "-p", "larp-gpu", "twelve_gb_cards_share_the_alias_pool")
    Run-Cmd "cargo" @("test", "-p", "larp-gpu", "either_switch_leaves_the_title_heap")
    Run-Cmd "cargo" @("test", "-p", "larp-shader", "every_program_of_the_shape_is_rewritten")
    Run-Cmd "cargo" @("test", "--manifest-path", "launcher\src-tauri\Cargo.toml")

    Push-Location (Join-Path $RepoRoot "launcher")
    try {
        Run-Cmd "pnpm" @("exec", "tsc", "--noEmit")
    } finally {
        Pop-Location
    }
}

# 3. Optional Rum build/package
if (-not $SkipBuild) {
    Write-Host "`n=== Step 2/4: Building Rum $TagName ===" -ForegroundColor Cyan
    $buildScript = Join-Path $RepoRoot "scripts\build-rum-pair.ps1"
    if (-not (Test-Path -LiteralPath $buildScript)) {
        throw "Build script not found: $buildScript (use -SkipBuild to push source only)."
    }
    & $buildScript -Version $CleanVersion
    if ($LASTEXITCODE -ne 0) {
        throw "build-rum-pair.ps1 failed with exit code $LASTEXITCODE."
    }
    if ($Release) {
        $pkgScript = Join-Path $RepoRoot "scripts\package-rum-release.ps1"
        if (Test-Path -LiteralPath $pkgScript) {
            & $pkgScript
            if ($LASTEXITCODE -ne 0) {
                throw "package-rum-release.ps1 failed with exit code $LASTEXITCODE."
            }
        }
    }
}

# 4. Stage source files and guard against conflict markers or scratch files
Write-Host "`n=== Step 3/4: Staging source files ===" -ForegroundColor Cyan
Run-Cmd "git" @("add", "-A")

# Unstage common local scratch files if they happen to sit inside the repo
foreach ($scratch in @("New Text Document.ps1", "tier1-diff.txt", "tier1-part2.txt", "road-diff.txt", "rum-vram-ui.txt")) {
    git reset -q -- $scratch 2>$null
}

$conflictHits = git grep -n "^<<<<<<< " -- "crates" "apps" "launcher" "scripts" "shaders" 2>$null
if ($conflictHits) {
    Write-Host $conflictHits -ForegroundColor Red
    throw "Unresolved merge conflict markers found above. Fix them before pushing."
}

$statusLines = @(git status -s)
Write-Host "`n--- Publish Summary ---" -ForegroundColor Yellow
Write-Host "  Version : $TagName"
Write-Host "  Message : $CommitMsg"
Write-Host "  Remote  : $Remote ($remoteUrl)"
Write-Host "  Branch  : $currentBranch -> $Remote/$Branch"
Write-Host "  Mode    : $(if ($Snapshot) { 'Snapshot (rewrites history so EVERY row on GitHub shows this version)' } else { 'Normal commit (preserves history; changed folders show this version)' })"
Write-Host "  Tag     : $(if ($NoTag) { 'Disabled' } else { $TagName })"
Write-Host "  Release : $(if ($Release) { 'Upload dist\ artifacts to GitHub Release' } else { 'Source push only' })"
Write-Host "  Changes : $($statusLines.Count) file(s)"
if ($statusLines.Count -gt 0) {
    $statusLines | Select-Object -First 25 | ForEach-Object { Write-Host "    $_" }
    if ($statusLines.Count -gt 25) {
        Write-Host "    ... and $($statusLines.Count - 25) more"
    }
}

if (-not $Yes) {
    $ans = Read-Host "`nProceed with commit and push to GitHub? (y/N)"
    if ($ans -notmatch '^(y|yes)$') {
        Write-Host "Cancelled. Changes remain staged locally." -ForegroundColor Yellow
        exit 0
    }
}

# 5. Commit & push
Write-Host "`n=== Step 4/4: Committing & uploading to GitHub ===" -ForegroundColor Cyan
if ($Snapshot) {
    $tree = (git write-tree).Trim()
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($tree)) {
        throw "git write-tree failed."
    }
    $newCommit = (git commit-tree $tree -m $CommitMsg).Trim()
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($newCommit)) {
        throw "git commit-tree failed."
    }
    Run-Cmd "git" @("reset", "--soft", $newCommit)
    Run-Cmd "git" @("push", "--force-with-lease", $Remote, "HEAD:$Branch")
} else {
    git diff --cached --quiet
    if ($LASTEXITCODE -eq 0) {
        Write-Host "No staged source changes to commit; pushing existing HEAD." -ForegroundColor Yellow
    } else {
        Run-Cmd "git" @("commit", "-m", $CommitMsg)
    }
    Run-Cmd "git" @("push", $Remote, "HEAD:$Branch")
}

if (-not $NoTag) {
    Run-Cmd "git" @("tag", "-f", "-a", $TagName, "-m", $CommitMsg)
    Run-Cmd "git" @("push", "-f", $Remote, "refs/tags/$TagName")
}

function Get-RumChangelogNotes([string]$ChangelogPath, [string]$Ver) {
    if (-not (Test-Path -LiteralPath $ChangelogPath)) { return $null }
    $text = ([System.IO.File]::ReadAllText($ChangelogPath)) -replace "`r`n", "`n"
    $escaped = [regex]::Escape($Ver)
    $start = [regex]::Match($text, "(?m)^##[ \t]+(?:Rum[ \t]+)?v?$escaped(?:[ \t].*)?$")
    if (-not $start.Success) { return $null }
    $rest = $text.Substring($start.Index + $start.Length)
    $next = [regex]::Match($rest, "(?m)^##[ \t]+")
    $body = if ($next.Success) { $rest.Substring(0, $next.Index) } else { $rest }
    $trimmed = $body.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) { return $null }
    return $trimmed
}

# 6. Optional GitHub Release asset upload (requires GitHub CLI `gh`)
if ($Release) {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw "GitHub CLI ('gh') is not installed. Install it or run without -Release."
    }

    $distCandidates = if (-not [string]::IsNullOrWhiteSpace($DistDir)) {
        @($DistDir)
    } else {
        @("D:\rum-release-stage\dist", (Join-Path $RepoRoot "dist"))
    }

    $resolvedDist = $null
    $assets = @()
    foreach ($cand in $distCandidates) {
        if (Test-Path -LiteralPath $cand) {
            $found = @(Get-ChildItem -LiteralPath $cand -File | Where-Object {
                $_.Name -match '\.(zip|exe|7z|txt)$'
            } | Select-Object -ExpandProperty FullName)
            if ($found.Count -gt 0) {
                $resolvedDist = $cand
                $assets = $found
                break
            }
        }
    }
    if ($assets.Count -eq 0) {
        throw "No release artifacts (.zip/.exe/.7z/.txt) found in: $($distCandidates -join ', ')"
    }
    Write-Host "Using release artifacts from $resolvedDist ($($assets.Count) file(s))" -ForegroundColor Cyan

    $changelogPath = Join-Path $RepoRoot "CHANGELOG.md"
    $releaseNotes = Get-RumChangelogNotes $changelogPath $CleanVersion
    if (-not $releaseNotes) {
        Write-Host "No CHANGELOG.md section found for $CleanVersion; using default notes." -ForegroundColor Yellow
        $releaseNotes = $CommitMsg
    }

    $notesFile = [System.IO.Path]::GetTempFileName()
    try {
        [System.IO.File]::WriteAllText($notesFile, $releaseNotes, (New-Object System.Text.UTF8Encoding($false)))
        gh release view $TagName 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) {
            Run-Cmd "gh" @("release", "edit", $TagName, "--title", "Rum $TagName", "--notes-file", $notesFile)
            Run-Cmd "gh" (@("release", "upload", $TagName, "--clobber") + $assets)
        } else {
            Run-Cmd "gh" (@("release", "create", $TagName, "--title", "Rum $TagName", "--notes-file", $notesFile) + $assets)
        }
    } finally {
        Remove-Item -LiteralPath $notesFile -Force -ErrorAction SilentlyContinue
    }
}
Write-Host "`nDone! Uploaded $CommitMsg to $Remote/$Branch." -ForegroundColor Green