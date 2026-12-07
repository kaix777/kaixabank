[CmdletBinding()]
param(
    [string]$Tag = "v1.3",
    [string]$Title = "",
    [string]$Repo = "kaix777/kaixabank",
    [string]$Branch = "main",
    [ValidateSet("all", "znver4", "generic")]
    [string]$Targets = "all",
    [switch]$SkipPush,
    [switch]$Prerelease
)

$ErrorActionPreference = "Stop"

$repoRoot = $PSScriptRoot
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Resolve-GhExe {
    $cmd = Get-Command gh -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        "C:\Program Files\GitHub CLI\gh.exe",
        "$env:LOCALAPPDATA\Programs\GitHub CLI\gh.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c -PathType Leaf) { return $c }
    }
    throw "GitHub CLI (gh.exe) not found. Install GitHub CLI and authenticate with 'gh auth login'."
}

function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw ("Command failed ({0}): {1} {2}" -f $LASTEXITCODE, $FilePath, ($Arguments -join " "))
    }
}

function Build-Launcher {
    param(
        [Parameter(Mandatory = $true)][string]$DistDir
    )

    $launcherManifest = Join-Path $repoRoot "launcher\app\Cargo.toml"
    if (-not (Test-Path -LiteralPath $launcherManifest -PathType Leaf)) {
        throw "Launcher manifest not found: $launcherManifest"
    }

    Write-Host "[Build] Compiling kaixabank-launcher.exe (portable x86-64 WebView2 GUI)..." -ForegroundColor Yellow
    $prevRustFlags = $env:RUSTFLAGS
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    try {
        Push-Location $repoRoot
        try {
            Invoke-Checked -FilePath "cargo" -Arguments @(
                "build", "--release", "--offline", "--locked", "--manifest-path", $launcherManifest
            )
        } finally {
            Pop-Location
        }
    } finally {
        if ($null -ne $prevRustFlags) {
            $env:RUSTFLAGS = $prevRustFlags
        }
    }

    $launcherTarget = if ($env:CARGO_TARGET_DIR) {
        Join-Path $env:CARGO_TARGET_DIR "release\kaixabank-launcher.exe"
    } else {
        Join-Path $repoRoot "launcher\app\target\release\kaixabank-launcher.exe"
    }
    if (-not (Test-Path -LiteralPath $launcherTarget -PathType Leaf)) {
        throw "Built launcher not found: $launcherTarget"
    }

    $stagedLauncher = Join-Path $DistDir "kaixabank-launcher.exe"
    Copy-Item -LiteralPath $launcherTarget -Destination $stagedLauncher -Force
    $launcherHash = (Get-FileHash -LiteralPath $stagedLauncher -Algorithm SHA256).Hash
    Write-Host ("[OK] Built kaixabank-launcher.exe (SHA-256: {0})" -f $launcherHash) -ForegroundColor Green
    return [PSCustomObject]@{
        Path = $stagedLauncher
        Hash = $launcherHash
    }
}

function Build-And-Package {
    param(
        [Parameter(Mandatory = $true)][string]$ArchLabel,
        [Parameter(Mandatory = $true)][string]$RustFlagsValue,
        [Parameter(Mandatory = $true)][string]$DistDir,
        [Parameter(Mandatory = $true)][string]$TargetDir,
        [Parameter(Mandatory = $true)]$LauncherInfo
    )

    $stageDir = Join-Path $DistDir ("stage-" + $ArchLabel)
    $zipPath = Join-Path $DistDir ("kaixabank-win64-" + $ArchLabel + ".zip")

    if (Test-Path -LiteralPath $stageDir) { Remove-Item -LiteralPath $stageDir -Recurse -Force }
    if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    New-Item -ItemType Directory -Path $stageDir -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $stageDir "presets") -Force | Out-Null

    Write-Host ("[Build] Compiling larp ({0}: RUSTFLAGS='{1}')..." -f $ArchLabel, $RustFlagsValue) -ForegroundColor Yellow
    $prevRustFlags = $env:RUSTFLAGS
    $env:RUSTFLAGS = $RustFlagsValue
    try {
        Push-Location $repoRoot
        try {
            Invoke-Checked -FilePath "cargo" -Arguments @("build", "--release", "--offline", "--locked", "-p", "larp")
        } finally {
            Pop-Location
        }
    } finally {
        if ($null -eq $prevRustFlags) {
            Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
        } else {
            $env:RUSTFLAGS = $prevRustFlags
        }
    }

    $builtExe = Join-Path $TargetDir "release\larp.exe"
    if (-not (Test-Path -LiteralPath $builtExe -PathType Leaf)) {
        throw "Built binary not found: $builtExe"
    }

    $destExe = Join-Path $stageDir "kaixabank.exe"
    Copy-Item -LiteralPath $builtExe -Destination $destExe -Force
    $exeHash = (Get-FileHash -LiteralPath $destExe -Algorithm SHA256).Hash

    Copy-Item -LiteralPath $LauncherInfo.Path -Destination (Join-Path $stageDir "kaixabank-launcher.exe") -Force

    # Strictly copy ONLY redistributable kaixabank files (no game files, data/, cache/, logs/, or DLLs).
    $launcherFiles = @(
        "kaixabank Launcher.bat",
        "kaixabank_launcher.ps1",
        "kaixabank.bat",
        "run_session.ps1",
        "export_logs.ps1",
        "warm_shaders.bat",
        "collect_logs.bat"
    )
    foreach ($lf in $launcherFiles) {
        $src = Join-Path $repoRoot ("launcher\" + $lf)
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
            throw "Missing launcher file: $src"
        }
        Copy-Item -LiteralPath $src -Destination (Join-Path $stageDir $lf) -Force
    }

    foreach ($pf in @("1_Xbox_Series_X.bat", "2_Xbox_Series_S.bat")) {
        $src = Join-Path $repoRoot ("presets\" + $pf)
        if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
            throw "Missing preset file: $src"
        }
        Copy-Item -LiteralPath $src -Destination (Join-Path $stageDir ("presets\" + $pf)) -Force
    }

    Copy-Item -LiteralPath (Join-Path $repoRoot "options.ini") -Destination (Join-Path $stageDir "options.ini") -Force
    Copy-Item -LiteralPath (Join-Path $repoRoot "bindings.ini") -Destination (Join-Path $stageDir "bindings.ini") -Force
    Copy-Item -LiteralPath (Join-Path $repoRoot "README.md") -Destination (Join-Path $stageDir "README.md") -Force
    Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination (Join-Path $stageDir "LICENSE") -Force

    # Safety guard: ensure zero forbidden extensions or runtime directories slipped in.
    $bad = Get-ChildItem -LiteralPath $stageDir -Recurse -File | Where-Object {
        $_.Extension -in @(".dll", ".pdb", ".log", ".bin", ".dds", ".dxbc", ".dxil", ".xvd", ".xvc")
    }
    if ($bad) {
        $names = ($bad | ForEach-Object { $_.FullName }) -join ", "
        throw "Forbidden files detected in release staging: $names"
    }

    Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal -Force
    $zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash
    Remove-Item -LiteralPath $stageDir -Recurse -Force

    Write-Host ("[OK] Packaged {0} (zip SHA-256: {1})" -f (Split-Path $zipPath -Leaf), $zipHash) -ForegroundColor Green
    return [PSCustomObject]@{
        Arch    = $ArchLabel
        ZipPath = $zipPath
        ZipName = (Split-Path $zipPath -Leaf)
        ZipHash = $zipHash
        ExeHash = $exeHash
    }
}

function Get-ReleaseNotes {
    param(
        [Parameter(Mandatory = $true)][string]$TagName,
        [Parameter(Mandatory = $true)]$Packages,
        [Parameter(Mandatory = $true)]$LauncherInfo
    )

    $changelogPath = Join-Path $repoRoot "CHANGELOG.md"
    $bodyLines = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $changelogPath -PathType Leaf) {
        $raw = Get-Content -LiteralPath $changelogPath -Encoding UTF8
        $capture = $false
        $headingPattern = '^## ' + [regex]::Escape($TagName) + '(\b|$)'
        foreach ($line in $raw) {
            if ($line -match $headingPattern) {
                $capture = $true
            } elseif ($capture -and ($line -match '^---$' -or $line -match '^## ')) {
                break
            }
            if ($capture) {
                $bodyLines.Add($line)
            }
        }
    }

    $sb = New-Object System.Text.StringBuilder
    [void]$sb.AppendLine("## kaixabank $TagName (AMD Edition)")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("### Packages")
    [void]$sb.AppendLine('- **`kaixabank-win64-znver4.zip`** - Includes `kaixabank-launcher.exe` (Edge WebView2 GUI), `kaixabank.exe` optimized for **AMD Ryzen 7000 / 9000 (`znver4` / AVX-512)**, `presets/`, `options.ini`, `bindings.ini`, and launcher scripts.')
    [void]$sb.AppendLine('- **`kaixabank-win64-generic.zip`** - Includes `kaixabank-launcher.exe` (Edge WebView2 GUI), portable **`x86-64-v3` (AVX2)** `kaixabank.exe` for Zen 2 / Zen 3 and Intel CPUs without AVX-512, `presets/`, `options.ini`, `bindings.ini`, and launcher scripts.')
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("> **Zero-Asset Policy:** These archives contain only `kaixabank-launcher.exe`, `kaixabank.exe`, `presets/`, launcher scripts, `options.ini`, `bindings.ini`, `README.md`, and `LICENSE`. No game files, caches, logs, or proprietary DLLs are included.")
    [void]$sb.AppendLine("")
    [void]$sb.AppendLine("### Checksums (SHA-256)")
    [void]$sb.AppendLine('```text')
    [void]$sb.AppendLine(("{0}  kaixabank-launcher.exe" -f $LauncherInfo.Hash))
    foreach ($p in $Packages) {
        [void]$sb.AppendLine(("{0}  {1}" -f $p.ZipHash, $p.ZipName))
        [void]$sb.AppendLine(("{0}  kaixabank.exe ({1})" -f $p.ExeHash, $p.Arch))
    }
    [void]$sb.AppendLine('```')
    if ($bodyLines.Count -gt 0) {
        [void]$sb.AppendLine("")
        foreach ($l in $bodyLines) {
            [void]$sb.AppendLine($l)
        }
    }
    return $sb.ToString()
}

Write-Host "=== kaixabank Release Publisher ===" -ForegroundColor Cyan
$ghExe = Resolve-GhExe
Invoke-Checked -FilePath $ghExe -Arguments @("auth", "status")

Push-Location $repoRoot
try {
    Write-Host "[1/4] Verifying asset policy (cargo xtask policy)..." -ForegroundColor Yellow
    Invoke-Checked -FilePath "cargo" -Arguments @("xtask", "policy")

    if (-not $SkipPush) {
        $dirty = & git status --porcelain
        if ($dirty) {
            throw "Working tree has uncommitted changes. Commit cleanly before publishing a release."
        }
        Write-Host "[2/4] Pushing branch '$Branch' to origin..." -ForegroundColor Yellow
        Invoke-Checked -FilePath "git" -Arguments @("push", "origin", $Branch)
    } else {
        Write-Host "[2/4] Skipping git push (-SkipPush)." -ForegroundColor DarkGray
    }
} finally {
    Pop-Location
}

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot "target" }
$distDir = Join-Path $repoRoot "dist"
if (-not (Test-Path -LiteralPath $distDir)) {
    New-Item -ItemType Directory -Path $distDir -Force | Out-Null
}

Write-Host "[3/4] Building and packaging release archives..." -ForegroundColor Yellow
$launcherInfo = Build-Launcher -DistDir $distDir
$packages = New-Object System.Collections.Generic.List[object]
if ($Targets -in @("all", "znver4")) {
    $packages.Add((Build-And-Package -ArchLabel "znver4" -RustFlagsValue "-C target-cpu=znver4" -DistDir $distDir -TargetDir $targetDir -LauncherInfo $launcherInfo))
}
if ($Targets -in @("all", "generic")) {
    $packages.Add((Build-And-Package -ArchLabel "generic" -RustFlagsValue "-C target-cpu=x86-64-v3" -DistDir $distDir -TargetDir $targetDir -LauncherInfo $launcherInfo))
}

$sumsLines = @("{0}  kaixabank-launcher.exe" -f $launcherInfo.Hash) + @(foreach ($p in $packages) {
    "{0}  {1}" -f $p.ZipHash, $p.ZipName
    "{0}  kaixabank.exe ({1})" -f $p.ExeHash, $p.Arch
})
$sumsPath = Join-Path $distDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText($sumsPath, (($sumsLines -join "`r`n") + "`r`n"), $utf8NoBom)

$notesPath = Join-Path $distDir "RELEASE_NOTES.md"
$notesText = Get-ReleaseNotes -TagName $Tag -Packages $packages -LauncherInfo $launcherInfo
[System.IO.File]::WriteAllText($notesPath, $notesText, $utf8NoBom)

$releaseTitle = if ($Title) { $Title } else { "kaixabank $Tag" }
$assetArgs = @($packages | ForEach-Object { $_.ZipPath }) + @($sumsPath)

Write-Host "[4/4] Publishing GitHub Release '$Tag' to $Repo..." -ForegroundColor Yellow
$exists = $false
$prevErr = $ErrorActionPreference
$ErrorActionPreference = "Continue"
& $ghExe release view $Tag --repo $Repo *> $null
if ($LASTEXITCODE -eq 0) { $exists = $true }
$ErrorActionPreference = $prevErr

if ($exists) {
    Write-Host "Release '$Tag' already exists - updating notes and clobbering assets..." -ForegroundColor Yellow
    Invoke-Checked -FilePath $ghExe -Arguments (@("release", "edit", $Tag, "--repo", $Repo, "--title", $releaseTitle, "--notes-file", $notesPath))
    Invoke-Checked -FilePath $ghExe -Arguments (@("release", "upload", $Tag) + $assetArgs + @("--clobber", "--repo", $Repo))
} else {
    $createArgs = @("release", "create", $Tag) + $assetArgs + @("--repo", $Repo, "--target", $Branch, "--title", $releaseTitle, "--notes-file", $notesPath)
    if ($Prerelease) { $createArgs += "--prerelease" }
    Invoke-Checked -FilePath $ghExe -Arguments $createArgs
}

$releaseUrl = & $ghExe release view $Tag --repo $Repo --json url --jq ".url"
Write-Host ("[OK] Release published: {0}" -f $releaseUrl) -ForegroundColor Green
