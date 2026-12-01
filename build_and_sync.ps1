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
        Write-Host "[1/3] Compiling victory (--release --locked, RUSTFLAGS='$env:RUSTFLAGS')..." -ForegroundColor Yellow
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

Write-Host "[2/3] Checking for running kaixabank.exe processes..." -ForegroundColor Yellow
$running = @(Get-Process -Name "kaixabank", "RAZDA4A_XEN" -ErrorAction SilentlyContinue)
if ($running.Count -gt 0) {
    $pids = ($running | ForEach-Object { $_.Id }) -join ", "
    Write-Error "kaixabank.exe is currently running (PID: $pids). Close the game cleanly first, then re-run build_and_sync.ps1."
    exit 1
}

if (-not (Test-Path -LiteralPath $RunDir -PathType Container)) {
    throw "Run directory not found: $RunDir"
}

Write-Host "[3/3] Syncing $srcExe -> $destExe..." -ForegroundColor Yellow
Copy-Item -LiteralPath $srcExe -Destination $destExe -Force

$srcHash = (Get-FileHash -LiteralPath $srcExe -Algorithm SHA256).Hash
$destHash = (Get-FileHash -LiteralPath $destExe -Algorithm SHA256).Hash
if ($srcHash -ne $destHash) {
    throw "SHA-256 mismatch after copy ($srcHash vs $destHash)"
}

$sizeMb = [math]::Round((Get-Item -LiteralPath $destExe).Length / 1MB, 2)
Write-Host ("[OK] Synced kaixabank.exe ({0} MB, SHA-256: {1})" -f $sizeMb, $destHash) -ForegroundColor Green
