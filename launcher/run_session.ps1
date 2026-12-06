[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$RootDir,
    [string]$ConsoleMode = "series-s",
    [Parameter(Mandatory = $true)]
    [string]$GameExe
)

$ErrorActionPreference = "Stop"

$exePath = Join-Path $RootDir "kaixabank.exe"
if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    Write-Error "kaixabank.exe not found at $exePath"
    exit 1
}

function Read-OptionsIni([string]$Path) {
    $map = @{}
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $map }
    foreach ($raw in Get-Content -LiteralPath $Path) {
        $line = $raw.Trim()
        if (-not $line -or $line.StartsWith(";") -or $line.StartsWith("#")) { continue }
        $idx = $line.IndexOf("=")
        if ($idx -lt 1) { continue }
        $k = $line.Substring(0, $idx).Trim().ToLowerInvariant()
        $v = $line.Substring($idx + 1).Trim()
        $map[$k] = $v
    }
    return $map
}

$opts = Read-OptionsIni (Join-Path $RootDir "options.ini")
$streamBudgetArg = ""

if ($opts.ContainsKey("frame_rate") -and $opts["frame_rate"] -ne "default") {
    $env:LARP_FRAME_RATE = $opts["frame_rate"]
}
if ($opts.ContainsKey("resolution") -and $opts["resolution"] -ne "default") {
    $env:LARP_RESOLUTION = $opts["resolution"]
}
if ($opts.ContainsKey("ray_tracing") -and $opts["ray_tracing"] -ne "default") {
    $rtVal = $opts["ray_tracing"].ToLowerInvariant()
    if ($rtVal -in @("0", "off", "false", "no")) {
        $env:LARP_RAY_TRACING = "0"
    } elseif ($rtVal -eq "reduced") {
        $env:LARP_RAY_TRACING = "reduced"
    } elseif ($rtVal -in @("1", "on", "true", "yes", "full")) {
        $env:LARP_RAY_TRACING = "full"
    }
}
if ($opts.ContainsKey("driving_camera") -and $opts["driving_camera"] -ne "default") {
    $dcVal = $opts["driving_camera"].ToLowerInvariant()
    if ($dcVal -in @("auto", "off", "on", "0", "1")) {
        $env:LARP_VEHICLE_AUTO_CENTER = $dcVal
    }
}
if ($opts.ContainsKey("stream_budget") -and $opts["stream_budget"] -ne "default") {
    if ($opts["stream_budget"] -match '^\d+$') {
        $streamBudgetArg = (' --stream-budget {0}' -f $opts["stream_budget"])
    }
}
if ($opts.ContainsKey("recording_threads") -and $opts["recording_threads"] -ne "default") {
    $env:LARP_SUBRENDER_WORKERS = $opts["recording_threads"]
}
if ($opts.ContainsKey("audio_gain") -and $opts["audio_gain"] -ne "default") {
    $env:LARP_DSP_GAIN = $opts["audio_gain"]
}
if ($opts.ContainsKey("audio_reverb")) {
    $rv = $opts["audio_reverb"].ToLowerInvariant()
    if ($rv -in @("0", "off", "false", "no")) {
        $env:LARP_DSP_CONVOLVE = "0"
    } elseif ($rv -in @("1", "on", "true", "yes")) {
        $env:LARP_DSP_CONVOLVE = "1"
    }
}
if ($opts.ContainsKey("keyboard")) {
    $kb = $opts["keyboard"].ToLowerInvariant()
    if ($kb -in @("0", "off", "false", "no")) {
        $env:LARP_KEYBOARD = "0"
    } elseif ($kb -in @("1", "on", "true", "yes")) {
        $env:LARP_KEYBOARD = "1"
    }
}
if ($opts.ContainsKey("mouse_sensitivity") -and $opts["mouse_sensitivity"] -ne "default") {
    $env:LARP_MOUSE_SENS = $opts["mouse_sensitivity"]
}
if ($opts.ContainsKey("shader_wait")) {
    if ($opts["shader_wait"].ToLowerInvariant() -eq "skip") {
        $env:LARP_PIPELINE_WAIT = "0"
    } elseif ($opts["shader_wait"].ToLowerInvariant() -eq "full") {
        $env:LARP_PIPELINE_WAIT = "1"
    }
}

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $exePath
$psi.Arguments = ('run --console {0}{1} "{2}" --execute' -f $ConsoleMode, $streamBudgetArg, $GameExe)
$psi.WorkingDirectory = $RootDir
$psi.UseShellExecute = $false

$ctrlCPressed = $false
$exitCode = 0
$canReadKeys = $false

try {
    $canReadKeys = -not [Console]::IsInputRedirected
} catch {
    $canReadKeys = $false
}

if ($canReadKeys) {
    try { [Console]::TreatControlCAsInput = $true } catch { $canReadKeys = $false }
}

$proc = $null
try {
    $proc = [System.Diagnostics.Process]::Start($psi)
    $stopEventName = "Local\KAIXABANK_STOP_$($proc.Id)"

    while (-not $proc.WaitForExit(100)) {
        if ($canReadKeys) {
            try {
                while ([Console]::KeyAvailable) {
                    $key = [Console]::ReadKey($true)
                    if (($key.Modifiers -band [ConsoleModifiers]::Control) -and ($key.Key -eq [ConsoleKey]::C)) {
                        $ctrlCPressed = $true
                        Write-Host ""
                        Write-Host "[kaixabank] Ctrl+C detected - shutting down cleanly..." -ForegroundColor Yellow

                        for ($try = 0; $try -lt 10; $try++) {
                            try {
                                $ev = [System.Threading.EventWaitHandle]::OpenExisting($stopEventName)
                                try {
                                    [void]$ev.Set()
                                    break
                                } finally {
                                    $ev.Dispose()
                                }
                            } catch {
                                Start-Sleep -Milliseconds 50
                            }
                        }

                        if (-not $proc.WaitForExit(5000)) {
                            Write-Host "[kaixabank] Shutdown timed out - closing window..." -ForegroundColor DarkYellow
                            try { [void]$proc.CloseMainWindow() } catch {}
                            if (-not $proc.WaitForExit(1000)) {
                                try { $proc.Kill() } catch {}
                                $proc.WaitForExit()
                            }
                        }
                        break
                    }
                }
            } catch {}
            if ($ctrlCPressed) { break }
        }
    }

    if (-not $proc.HasExited) {
        $proc.WaitForExit()
    }
    $exitCode = $proc.ExitCode
} finally {
    if ($null -ne $proc) {
        $proc.Dispose()
    }
    if ($canReadKeys) {
        try { [Console]::TreatControlCAsInput = $false } catch {}
    }
}

Write-Host ""
Write-Host "=== kaixabank: Post-Exit ===" -ForegroundColor Cyan

$exportScript = Join-Path $RootDir "export_logs.ps1"
if (Test-Path -LiteralPath $exportScript -PathType Leaf) {
    try {
        & $exportScript -RootDir $RootDir
    } catch {
        Write-Warning "Auto-Export Logs failed: $_"
    }
}

if ($exitCode -ne 0 -and -not $ctrlCPressed) {
    Write-Warning "kaixabank.exe exited with code $exitCode."
    if ($canReadKeys) {
        [void](Read-Host "Press Enter to continue")
    }
}

exit 0
