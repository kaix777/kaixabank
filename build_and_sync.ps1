[CmdletBinding()]
param(
    [string]$RunDir = "C:\GTA6\port\RAZDA4A-XEN-run"
)

$ErrorActionPreference = "Stop"

$repoRoot = $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot "target" }
$srcExe = Join-Path $targetDir "release\larp.exe"
$dstExe = Join-Path $RunDir "kaixabank.exe"
$d3dSrc = Join-Path $targetDir "release\D3D12"
$srSrc = Join-Path $targetDir "shader-replace"

Write-Host "=== kaixabank Build & Sync (v1.1 AMD Edition) ===" -ForegroundColor Cyan
Write-Host "Repo:   $repoRoot"
Write-Host "Target: $RunDir"

if (-not (Test-Path -LiteralPath $RunDir)) {
    New-Item -ItemType Directory -Path $RunDir -Force | Out-Null
}

# 1. Build kaixabank core executable (larp) with Ryzen znver4 optimizations
Write-Host "[1/5] Building larp (release, znver4)..." -ForegroundColor Yellow
$prevRustFlags = $env:RUSTFLAGS
$env:RUSTFLAGS = "-C target-cpu=znver4"
try {
    Push-Location $repoRoot
    try {
        & cargo build --release --offline --locked -p larp
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build -p larp failed with exit code $LASTEXITCODE"
        }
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

if (-not (Test-Path -LiteralPath $srcExe)) {
    throw "Expected built binary not found at: $srcExe"
}

# 2. Build native Edge WebView2 GUI launcher (kaixabank-launcher.exe)
Write-Host "[2/5] Building kaixabank-launcher.exe (WebView2 GUI)..." -ForegroundColor Yellow
$appDir = Join-Path $repoRoot "launcher\app"
$appManifest = Join-Path $appDir "Cargo.toml"
$appTargetDir = Join-Path $appDir "target"
Push-Location $appDir
try {
    & cargo build --release --offline --locked --manifest-path $appManifest --target-dir $appTargetDir
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build kaixabank-launcher failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

$launcherSrcExe = Join-Path $appTargetDir "release\kaixabank-launcher.exe"
$launcherDstExe = Join-Path $RunDir "kaixabank-launcher.exe"
if (-not (Test-Path -LiteralPath $launcherSrcExe)) {
    throw "Expected kaixabank-launcher.exe not found at: $launcherSrcExe"
}

# 3. Check for running instances before overwriting binaries
$activeGame = Get-Process -Name "kaixabank" -ErrorAction SilentlyContinue
if ($activeGame) {
    $pids = ($activeGame | ForEach-Object { $_.Id }) -join ", "
    throw "Cannot sync $dstExe while kaixabank.exe is running (PID: $pids). Close it first."
}
$syncLauncher = $true
$activeLauncher = Get-Process -Name "kaixabank-launcher" -ErrorAction SilentlyContinue
if ($activeLauncher) {
    $pids = ($activeLauncher | ForEach-Object { $_.Id }) -join ", "
    Write-Warning "kaixabank-launcher.exe is running (PID: $pids); skipping launcher exe copy and syncing kaixabank.exe, shaders, presets, and options."
    $syncLauncher = $false
}

# 4. Sync binaries, D3D12 Agility SDK, and compiled replacement shaders
Write-Host "[3/5] Syncing binaries, D3D12Core.dll, and shader-replace..." -ForegroundColor Yellow
Copy-Item -LiteralPath $srcExe -Destination $dstExe -Force
if ($syncLauncher) {
    Copy-Item -LiteralPath $launcherSrcExe -Destination $launcherDstExe -Force
}

if (Test-Path -LiteralPath $d3dSrc -PathType Container) {
    $d3dDst = Join-Path $RunDir "D3D12"
    if (-not (Test-Path -LiteralPath $d3dDst)) { New-Item -ItemType Directory -Path $d3dDst -Force | Out-Null }
    Copy-Item -Path (Join-Path $d3dSrc "*") -Destination $d3dDst -Force
}
if (Test-Path -LiteralPath $srSrc -PathType Container) {
    $srDst = Join-Path $RunDir "shader-replace"
    if (-not (Test-Path -LiteralPath $srDst)) { New-Item -ItemType Directory -Path $srDst -Force | Out-Null }
    Copy-Item -Path (Join-Path $srSrc "*") -Destination $srDst -Recurse -Force
}

# 5. Sync presets, launcher scripts, and configuration files
Write-Host "[4/5] Syncing presets, launcher scripts, options.ini, and bindings.ini..." -ForegroundColor Yellow
$dstPresets = Join-Path $RunDir "presets"
if (-not (Test-Path -LiteralPath $dstPresets)) {
    New-Item -ItemType Directory -Path $dstPresets -Force | Out-Null
}
Copy-Item -Path (Join-Path $repoRoot "presets\*.bat") -Destination $dstPresets -Force
Copy-Item -Path (Join-Path $repoRoot "launcher\*.bat") -Destination $RunDir -Force
Copy-Item -Path (Join-Path $repoRoot "launcher\*.ps1") -Destination $RunDir -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "options.ini") -Destination (Join-Path $RunDir "options.ini") -Force
Copy-Item -LiteralPath (Join-Path $repoRoot "bindings.ini") -Destination (Join-Path $RunDir "bindings.ini") -Force

$exeHash = (Get-FileHash -LiteralPath $dstExe -Algorithm SHA256).Hash
Write-Host "[5/5] Done." -ForegroundColor Green
Write-Host ("  kaixabank.exe          SHA-256: {0}" -f $exeHash) -ForegroundColor Green
if ($syncLauncher -and (Test-Path -LiteralPath $launcherDstExe)) {
    $launcherHash = (Get-FileHash -LiteralPath $launcherDstExe -Algorithm SHA256).Hash
    Write-Host ("  kaixabank-launcher.exe SHA-256: {0}" -f $launcherHash) -ForegroundColor Green
} elseif (-not $syncLauncher) {
    Write-Host "  kaixabank-launcher.exe (skipped: running instance kept)" -ForegroundColor Yellow
}
