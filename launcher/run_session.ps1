[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$RootDir,
    [string]$ConsoleMode = "series-s",
    [Parameter(Mandatory = $true)]
    [string]$GameExe
)

$ErrorActionPreference = "Stop"

function Get-FileSizeOrZero([string]$Path) {
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        return (Get-Item -LiteralPath $Path).Length
    }
    return 0L
}

function Get-FileHashOrEmpty([string]$Path) {
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
    }
    return ""
}

$exePath = Join-Path $RootDir "kaixabank.exe"
if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    Write-Error "kaixabank.exe not found at $exePath"
    exit 1
}

$pipeDir = Join-Path $RootDir "cache\pipelines"
$knownPipelinesPath = Join-Path $pipeDir "known-pipelines.bin"
$knownShadersPath = Join-Path $pipeDir "known-shaders.bin"
$earlyPipelinesPath = Join-Path $pipeDir "early-pipelines.txt"
$logPath = Join-Path $RootDir "logs\last_run.log"

$preKnownPipelines = Get-FileSizeOrZero $knownPipelinesPath
$preKnownShaders = Get-FileSizeOrZero $knownShadersPath
$preEarlyHash = Get-FileHashOrEmpty $earlyPipelinesPath
$preLogWriteUtc = if (Test-Path -LiteralPath $logPath -PathType Leaf) {
    (Get-Item -LiteralPath $logPath).LastWriteTimeUtc
} else {
    [datetime]::MinValue
}

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $exePath
$psi.Arguments = ('run --console {0} "{1}" --execute' -f $ConsoleMode, $GameExe)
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
                        Write-Host "[kaixabank] Ctrl+C detectado — cerrando el juego limpiamente..." -ForegroundColor Yellow

                        $signaled = $false
                        for ($try = 0; $try -lt 10; $try++) {
                            try {
                                $ev = [System.Threading.EventWaitHandle]::OpenExisting($stopEventName)
                                try {
                                    [void]$ev.Set()
                                    $signaled = $true
                                    break
                                } finally {
                                    $ev.Dispose()
                                }
                            } catch {
                                Start-Sleep -Milliseconds 50
                            }
                        }

                        if (-not $proc.WaitForExit(5000)) {
                            Write-Host "[kaixabank] Tiempo agotado — cerrando ventana..." -ForegroundColor DarkYellow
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
        Write-Warning "Auto-Export Logs fallo: $_"
    }
}

$postKnownPipelines = Get-FileSizeOrZero $knownPipelinesPath
$postKnownShaders = Get-FileSizeOrZero $knownShadersPath
$postEarlyHash = Get-FileHashOrEmpty $earlyPipelinesPath

$reasons = New-Object System.Collections.Generic.List[string]
if ($postKnownPipelines -gt $preKnownPipelines) {
    $reasons.Add(("known-pipelines.bin +{0} B" -f ($postKnownPipelines - $preKnownPipelines)))
}
if ($postKnownShaders -gt $preKnownShaders) {
    $reasons.Add(("known-shaders.bin +{0} B" -f ($postKnownShaders - $preKnownShaders)))
}
if ($postEarlyHash -and $postEarlyHash -ne $preEarlyHash) {
    $reasons.Add("early-pipelines.txt actualizado")
}

if (Test-Path -LiteralPath $logPath -PathType Leaf) {
    $postLogWriteUtc = (Get-Item -LiteralPath $logPath).LastWriteTimeUtc
    if ($postLogWriteUtc -gt $preLogWriteUtc) {
        $tail = Get-Content -LiteralPath $logPath -Tail 400 -ErrorAction SilentlyContinue
        $madeMatch = $tail | Select-String -Pattern 'made=([1-9]\d*)' | Select-Object -Last 1
        if ($madeMatch) {
            $reasons.Add("made=$($madeMatch.Matches[0].Groups[1].Value)")
        } else {
            $writtenMatch = $tail | Select-String -Pattern 'title pipelines written down\s+pipelines=([1-9]\d*)' | Select-Object -Last 1
            if ($writtenMatch) {
                $reasons.Add("written=$($writtenMatch.Matches[0].Groups[1].Value)")
            }
        }
    }
}

$canWarm = (Test-Path -LiteralPath $earlyPipelinesPath -PathType Leaf) -and (Test-Path -LiteralPath $knownPipelinesPath -PathType Leaf)
if ($reasons.Count -gt 0 -and $canWarm) {
    $why = $reasons -join ", "
    Write-Host "[kaixabank] Nuevos shaders detectados ($why) — ejecutando auto-warm (--used --jobs 8)..." -ForegroundColor Yellow
    $env:VICTORY_CACHE_DIR = Join-Path $RootDir "cache"
    $env:VICTORY_DATA_DIR = Join-Path $RootDir "data"
    $env:VICTORY_SCALAR_SPLITS = "0"
    $env:VICTORY_SKIP_PIPELINES = "240cb516c1af0bc3"
    $env:VICTORY_LIBRARY = "1"
    $prevLogFile = $env:VICTORY_LOG_FILE
    Remove-Item Env:VICTORY_LOG_FILE -ErrorAction SilentlyContinue
    & $exePath warm --used --jobs 8
    $warmExit = $LASTEXITCODE
    if ($null -ne $prevLogFile) { $env:VICTORY_LOG_FILE = $prevLogFile }
    if ($warmExit -eq 0) {
        Write-Host "[kaixabank] Auto-warm completado." -ForegroundColor Green
    } else {
        Write-Warning "Auto-warm termino con codigo $warmExit"
    }
} elseif ($reasons.Count -gt 0) {
    Write-Host "[kaixabank] Nuevos pipelines detectados, esperando cache inicial antes del warm." -ForegroundColor DarkGray
} else {
    Write-Host "[kaixabank] Sin shaders nuevos — omitiendo auto-warm." -ForegroundColor DarkGray
}

if ($exitCode -ne 0 -and -not $ctrlCPressed) {
    Write-Warning "kaixabank.exe salio con codigo $exitCode."
    if ($canReadKeys) {
        [void](Read-Host "Pulsa Enter para continuar")
    }
}

exit 0
