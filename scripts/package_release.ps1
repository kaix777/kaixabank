[CmdletBinding()]
param(
    [string]$Version = "2.0.2",
    [switch]$SkipBuild,
    [switch]$SkipZip
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$repoRoot = Split-Path -Parent $PSScriptRoot
$distBase = Join-Path $repoRoot "dist"
$releaseName = "Kaixabank-v$Version"
$stageDir = Join-Path $distBase $releaseName
$zipPath = Join-Path $distBase "$releaseName.zip"
$sumsPath = Join-Path $distBase "SHA256SUMS.txt"

function Ensure-Msvc {
    if (Get-Command link.exe -ErrorAction SilentlyContinue) { return }
    $vcvars = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
    if (-not (Test-Path -LiteralPath $vcvars -PathType Leaf)) {
        throw "vcvars64.bat not found and link.exe is not in PATH."
    }
    $dump = cmd /c "`"$vcvars`" >nul && set"
    foreach ($line in $dump) {
        if ($line -match '^([^=]+)=(.*)$') {
            [System.Environment]::SetEnvironmentVariable($Matches[1], $Matches[2], "Process")
        }
    }
}

Push-Location $repoRoot
try {
    if (-not $SkipBuild) {
        Ensure-Msvc
        $prevFlags = $env:RUSTFLAGS
        $env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
        try {
            Write-Host "[Kaixabank] Building release binaries (x86-64-v3, locked, offline)..." -ForegroundColor Cyan
            cargo build --release --offline --locked -p larp -p kaixabank-launcher
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build failed with exit code $LASTEXITCODE"
            }
        } finally {
            if ($null -eq $prevFlags) {
                Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
            } else {
                $env:RUSTFLAGS = $prevFlags
            }
        }
    }

    $targetRelease = Join-Path $repoRoot "target\release"
    $engineSrc = Join-Path $targetRelease "kaixabank.exe"
    $launcherSrc = Join-Path $targetRelease "kaixabank-launcher.exe"
    if (-not (Test-Path -LiteralPath $engineSrc -PathType Leaf)) {
        throw "Missing engine binary: $engineSrc"
    }
    if (-not (Test-Path -LiteralPath $launcherSrc -PathType Leaf)) {
        throw "Missing launcher binary: $launcherSrc"
    }

    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    function Populate-ReleaseTree {
        param([Parameter(Mandatory = $true)][string]$DestRoot, [bool]$CleanShaderReplace)

        New-Item -ItemType Directory -Path $DestRoot -Force | Out-Null
        $bDir = Join-Path $DestRoot "bin"
        New-Item -ItemType Directory -Path $bDir -Force | Out-Null
        foreach ($dirName in @("cache", "data", "logs")) {
            New-Item -ItemType Directory -Path (Join-Path $DestRoot $dirName) -Force | Out-Null
        }

        Copy-Item -LiteralPath $launcherSrc -Destination (Join-Path $DestRoot "Kaixabank Launcher.exe") -Force
        Copy-Item -LiteralPath (Join-Path $repoRoot "README.txt") -Destination (Join-Path $DestRoot "README.txt") -Force
        Copy-Item -LiteralPath (Join-Path $repoRoot "NOTICE") -Destination (Join-Path $DestRoot "NOTICE") -Force
        Copy-Item -LiteralPath (Join-Path $repoRoot "LICENSE") -Destination (Join-Path $DestRoot "LICENSE") -Force
        [System.IO.File]::WriteAllText((Join-Path $DestRoot "VERSION"), $Version, $utf8NoBom)

        Copy-Item -LiteralPath $engineSrc -Destination (Join-Path $bDir "kaixabank.exe") -Force
        Copy-Item -LiteralPath (Join-Path $repoRoot "bindings.ini") -Destination (Join-Path $bDir "bindings.ini") -Force

        $d3d12Src = Join-Path $targetRelease "D3D12"
        $d3d12Dst = Join-Path $bDir "D3D12"
        if (Test-Path -LiteralPath $d3d12Src -PathType Container) {
            New-Item -ItemType Directory -Path $d3d12Dst -Force | Out-Null
            foreach ($dll in @("D3D12Core.dll", "d3d12SDKLayers.dll")) {
                $p = Join-Path $d3d12Src $dll
                if (Test-Path -LiteralPath $p -PathType Leaf) {
                    Copy-Item -LiteralPath $p -Destination (Join-Path $d3d12Dst $dll) -Force
                }
            }
        }

        $priorBins = @($stageDir)
        $existingStages = Get-ChildItem -LiteralPath $distBase -Directory -Filter "Kaixabank-v*" -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending
        foreach ($d in $existingStages) {
            if ($d.FullName -ne $stageDir) { $priorBins += $d.FullName }
        }

        function Resolve-StagedBinFile {
            param([string]$RelPath)
            $relSrc = Join-Path $targetRelease $RelPath
            if (Test-Path -LiteralPath $relSrc -PathType Leaf) { return $relSrc }
            foreach ($base in $priorBins) {
                $candidate = Join-Path (Join-Path $base "bin") $RelPath
                if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
            }
            return $null
        }

        $sdlSrc = Resolve-StagedBinFile "SDL3.dll"
        if ($sdlSrc) {
            Copy-Item -LiteralPath $sdlSrc -Destination (Join-Path $bDir "SDL3.dll") -Force
        }

        $fsrCopied = $false
        foreach ($base in $priorBins) {
            $baseBin = Join-Path $base "bin"
            $fsrDlls = Get-ChildItem -LiteralPath $baseBin -Filter "amd_fidelityfx_*.dll" -File -ErrorAction SilentlyContinue
            if ($fsrDlls) {
                foreach ($fsrDll in $fsrDlls) {
                    $dstFsr = Join-Path $bDir $fsrDll.Name
                    if ($fsrDll.FullName -ne $dstFsr) {
                        Copy-Item -LiteralPath $fsrDll.FullName -Destination $dstFsr -Force
                    }
                }
                $fsrCopied = $true
                break
            }
        }

        $srSrc = Join-Path $repoRoot "target\shader-replace"
        $srDst = Join-Path $bDir "shader-replace"
        if (Test-Path -LiteralPath $srSrc -PathType Container) {
            if ($CleanShaderReplace -and (Test-Path -LiteralPath $srDst)) {
                Remove-Item -LiteralPath $srDst -Recurse -Force
            }
            New-Item -ItemType Directory -Path $srDst -Force | Out-Null
            Copy-Item -Path (Join-Path $srSrc "*") -Destination $srDst -Recurse -Force
        }
        $dxilCount = @(Get-ChildItem -LiteralPath $srDst -Filter "*.dxil" -File -ErrorAction SilentlyContinue).Count
        if ($dxilCount -lt 1) {
            throw "Missing compiled replacement shaders in $srDst"
        }
    }

    # Update live unpacked dist\Kaixabank-v<Version>\ in-place, preserving user SDKs, launcher.ini, cache, data, and logs.
    Populate-ReleaseTree -DestRoot $stageDir -CleanShaderReplace $false

    $sumFiles = New-Object System.Collections.Generic.List[string]
    foreach ($rel in @(
        "Kaixabank Launcher.exe",
        "bin\kaixabank.exe",
        "bin\bindings.ini",
        "bin\D3D12\D3D12Core.dll",
        "bin\D3D12\d3d12SDKLayers.dll",
        "bin\SDL3.dll"
    )) {
        $sumFiles.Add($rel)
    }
    foreach ($fsrDll in Get-ChildItem -LiteralPath (Join-Path $stageDir "bin") -Filter "amd_fidelityfx_*.dll" -File -ErrorAction SilentlyContinue | Sort-Object Name) {
        $sumFiles.Add("bin\$($fsrDll.Name)")
    }
    $sumLines = New-Object System.Collections.Generic.List[string]
    foreach ($rel in $sumFiles) {
        $full = Join-Path $stageDir $rel
        if (Test-Path -LiteralPath $full -PathType Leaf) {
            $h = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash
            $sumLines.Add("$h  $releaseName\$rel")
        }
    }

    if (-not $SkipZip) {
        if (Test-Path -LiteralPath $zipPath) {
            Remove-Item -LiteralPath $zipPath -Force
        }
        $zipStageBase = Join-Path $distBase ".zip-stage"
        $zipStageDir = Join-Path $zipStageBase $releaseName
        if (Test-Path -LiteralPath $zipStageBase) {
            Remove-Item -LiteralPath $zipStageBase -Recurse -Force
        }
        try {
            Populate-ReleaseTree -DestRoot $zipStageDir -CleanShaderReplace $true
            Write-Host "[Kaixabank] Creating $zipPath..." -ForegroundColor Cyan
            $tarExe = Join-Path $env:SystemRoot "System32\tar.exe"
            & $tarExe -a -c -f $zipPath -C $zipStageBase $releaseName
            if ($LASTEXITCODE -ne 0) {
                throw "tar archive creation failed with exit code $LASTEXITCODE"
            }
            $zipHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash
            $sumLines.Add("$zipHash  $releaseName.zip")
        } finally {
            if (Test-Path -LiteralPath $zipStageBase) {
                Remove-Item -LiteralPath $zipStageBase -Recurse -Force
            }
        }
    }

    [System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)
    Write-Host "[OK] Portable release ready at: $stageDir" -ForegroundColor Green
    if (-not $SkipZip) {
        Write-Host "[OK] Archive: $zipPath" -ForegroundColor Green
    }
    Write-Host "[OK] Checksums: $sumsPath" -ForegroundColor Green
} finally {
    Pop-Location
}
