$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$srcTauriDir = Split-Path -Parent $scriptDir
$repoRoot = Split-Path -Parent $srcTauriDir
$shellExtManifest = Join-Path $srcTauriDir "shell-ext\Cargo.toml"
$shellExtTarget = Join-Path $srcTauriDir "shell-ext\target"
$msixSourceDir = Join-Path $srcTauriDir "msix"
$legacyOutDir = Join-Path $srcTauriDir "resources\context_menu"
if (Test-Path $legacyOutDir) {
    Remove-Item -Path $legacyOutDir -Recurse -Force
}
$outDir = Join-Path $srcTauriDir "resources\context_menu_bundle"
$packageJsonPath = Join-Path $repoRoot "package.json"

Write-Host "[context-menu] Building release COM extension DLL..."
& cargo build --release --manifest-path $shellExtManifest --target-dir $shellExtTarget
if ($LASTEXITCODE -ne 0) {
    throw "Failed to build folderpainter_shell_ext.dll"
}

$dllSource = Join-Path $shellExtTarget "release\folderpainter_shell_ext.dll"
if (-not (Test-Path $dllSource)) {
    throw "Expected compiled COM DLL at $dllSource"
}

if (Test-Path $outDir) {
    Remove-Item -Path $outDir -Recurse -Force
}
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $outDir "Assets") -Force | Out-Null

Copy-Item -Path $dllSource -Destination (Join-Path $outDir "folderpainter_shell_ext.dll") -Force

$appVersion = "0.2.4.0"
if (Test-Path $packageJsonPath) {
    $pkg = Get-Content $packageJsonPath -Raw | ConvertFrom-Json
    if ($pkg.version) {
        $baseVer = ($pkg.version -split '[-+]')[0]
        $parts = @($baseVer -split '\.') | Select-Object -First 3
        while ($parts.Count -lt 3) { $parts += "0" }
        $appVersion = "$($parts[0]).$($parts[1]).$($parts[2]).0"
    }
}

$manifestSrc = Join-Path $msixSourceDir "AppxManifest.xml"
$manifestDst = Join-Path $outDir "AppxManifest.xml"
$manifestRaw = Get-Content $manifestSrc -Raw
$identityRegex = [regex]'(<Identity\b[^>]*?\bVersion=")[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+(")'
$manifestUpdated = $identityRegex.Replace(
    $manifestRaw,
    "`${1}$appVersion`${2}",
    1
)
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText($manifestDst, $manifestUpdated, $utf8NoBom)

$assetsSrc = Join-Path $msixSourceDir "Assets"
$assetsDst = Join-Path $outDir "Assets"
if (Test-Path $assetsSrc) {
    Copy-Item -Path (Join-Path $assetsSrc "*") -Destination $assetsDst -Force
}

function Find-WinSdkTool([string]$toolName) {
    $cmd = Get-Command $toolName -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $kitsRoot = "C:\Program Files (x86)\Windows Kits\10\bin"
    if (Test-Path $kitsRoot) {
        $candidates = Get-ChildItem $kitsRoot -Directory |
            Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
            Sort-Object { [version]$_.Name } -Descending
        foreach ($verDir in $candidates) {
            $candidate = Join-Path $verDir.FullName "x64\$toolName"
            if (Test-Path $candidate) { return $candidate }
        }
    }
    return $null
}

$makeappx = Find-WinSdkTool "makeappx.exe"
if ($makeappx) {
    $sparseStage = Join-Path ([System.IO.Path]::GetTempPath()) ("folderpainter_sparse_" + [guid]::NewGuid().ToString("N"))
    try {
        New-Item -ItemType Directory -Path $sparseStage -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $sparseStage "Assets") -Force | Out-Null
        Copy-Item -Path $manifestDst -Destination (Join-Path $sparseStage "AppxManifest.xml") -Force
        Copy-Item -Path (Join-Path $assetsDst "*") -Destination (Join-Path $sparseStage "Assets") -Force

        $msixPath = Join-Path $outDir "FolderPainterShell.msix"
        Write-Host "[context-menu] Packing Sparse MSIX via $makeappx..."
        $packOut = & $makeappx pack /d $sparseStage /p $msixPath /o /nv 2>&1
        if ($LASTEXITCODE -ne 0) {
            Write-Host ($packOut | Out-String)
            throw "makeappx pack failed with exit code $LASTEXITCODE"
        }

        if ($env:FOLDERPAINTER_MSIX_PFX -and (Test-Path $env:FOLDERPAINTER_MSIX_PFX)) {
            $signtool = Find-WinSdkTool "signtool.exe"
            if (-not $signtool) {
                throw "FOLDERPAINTER_MSIX_PFX is set, but signtool.exe was not found."
            }
            Write-Host "[context-menu] Signing FolderPainterShell.msix..."
            $signArgs = @("sign", "/fd", "SHA256", "/f", $env:FOLDERPAINTER_MSIX_PFX)
            if ($env:FOLDERPAINTER_MSIX_PFX_PASSWORD) {
                $signArgs += @("/p", $env:FOLDERPAINTER_MSIX_PFX_PASSWORD)
            }
            $signArgs += $msixPath
            $signOut = & $signtool @signArgs 2>&1
            if ($LASTEXITCODE -ne 0) {
                Write-Host ($signOut | Out-String)
                throw "signtool sign failed with exit code $LASTEXITCODE"
            }
        }
    }
    finally {
        if (Test-Path $sparseStage) {
            Remove-Item -Path $sparseStage -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
} else {
    Write-Warning "[context-menu] makeappx.exe not found; skipping FolderPainterShell.msix generation."
}

Write-Host "[context-menu] Context menu resources staged at $outDir"
