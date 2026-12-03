[CmdletBinding()]
param(
    [string]$RunDir = "C:\GTA6\port\RAZDA4A-XEN-run"
)

$ErrorActionPreference = "Stop"

$repoRoot = $PSScriptRoot
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot "target" }
$srcExe = Join-Path $targetDir "release\victory.exe"
$destExe = Join-Path $RunDir "kaixabank.exe"

Write-Host "=== kaixabank Build & Sync (znver4) ===" -ForegroundColor Cyan
Write-Host "Repo   : $repoRoot"
Write-Host "Target : $destExe"

$prevRustFlags = $env:RUSTFLAGS
$env:RUSTFLAGS = "-C target-cpu=znver4"
try {
    Push-Location $repoRoot
    try {
        Write-Host "[1/4] Compiling victory (--release --locked, RUSTFLAGS='$env:RUSTFLAGS')..." -ForegroundColor Yellow
        & cargo build --release --locked -p victory
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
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

if (-not (Test-Path -LiteralPath $srcExe -PathType Leaf)) {
    throw "Built binary not found at: $srcExe"
}

Write-Host "[2/4] Checking for running kaixabank.exe processes..." -ForegroundColor Yellow
$running = @(Get-Process -Name "kaixabank", "RAZDA4A_XEN" -ErrorAction SilentlyContinue)
if ($running.Count -gt 0) {
    $pids = ($running | ForEach-Object { $_.Id }) -join ", "
    Write-Error "kaixabank.exe is currently running (PID: $pids). Close the game cleanly first, then re-run build_and_sync.ps1."
    exit 1
}

if (-not (Test-Path -LiteralPath $RunDir -PathType Container)) {
    throw "Run directory not found: $RunDir"
}

Write-Host "[3/4] Syncing $srcExe -> $destExe..." -ForegroundColor Yellow
Copy-Item -LiteralPath $srcExe -Destination $destExe -Force

$srcHash = (Get-FileHash -LiteralPath $srcExe -Algorithm SHA256).Hash
$destHash = (Get-FileHash -LiteralPath $destExe -Algorithm SHA256).Hash
if ($srcHash -ne $destHash) {
    throw "SHA-256 mismatch after copy ($srcHash vs $destHash)"
}

Write-Host "[4/4] Syncing presets/*.bat, launcher/*, and kaixabank-launcher.exe -> $RunDir..." -ForegroundColor Yellow
$runPresets = Join-Path $RunDir "presets"
if (-not (Test-Path -LiteralPath $runPresets -PathType Container)) {
    New-Item -ItemType Directory -Path $runPresets -Force | Out-Null
}
foreach ($pf in (Get-ChildItem -LiteralPath (Join-Path $repoRoot "presets") -Filter "*.bat" -File)) {
    Copy-Item -LiteralPath $pf.FullName -Destination (Join-Path $runPresets $pf.Name) -Force
}
foreach ($lf in (Get-ChildItem -LiteralPath (Join-Path $repoRoot "launcher") -File | Where-Object { $_.Extension -in ".bat", ".ps1" })) {
    Copy-Item -LiteralPath $lf.FullName -Destination (Join-Path $RunDir $lf.Name) -Force
}
$builtLauncher = Join-Path $repoRoot "launcher\app\target\release\kaixabank-launcher.exe"
if (Test-Path -LiteralPath $builtLauncher -PathType Leaf) {
    Copy-Item -LiteralPath $builtLauncher -Destination (Join-Path $RunDir "kaixabank-launcher.exe") -Force
}

$sizeMb = [math]::Round((Get-Item -LiteralPath $destExe).Length / 1MB, 2)
Write-Host ("[OK] Synced kaixabank.exe ({0} MB, SHA-256: {1}) + presets/launcher" -f $sizeMb, $destHash) -ForegroundColor Green
