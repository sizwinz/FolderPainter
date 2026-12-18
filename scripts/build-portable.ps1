param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $scriptDir
$srcTauriDir = Join-Path $repoRoot "src-tauri"
$pkgPath = Join-Path $repoRoot "package.json"
$pkg = Get-Content $pkgPath -Raw | ConvertFrom-Json
$version = [string]$pkg.version

if (-not $SkipBuild) {
    Write-Host "[portable] Building context menu bundle..."
    & npm run build:context-menu
    if ($LASTEXITCODE -ne 0) {
        throw "Failed building context menu extension"
    }

    Write-Host "[portable] Building frontend bundle..."
    & npm run build
    if ($LASTEXITCODE -ne 0) {
        throw "Failed building frontend bundle"
    }

    Write-Host "[portable] Building release binaries (folderpainter, folderpainter-cli)..."
    & cargo build --release --manifest-path (Join-Path $srcTauriDir "Cargo.toml") --features tauri/custom-protocol --bin folderpainter --bin folderpainter-cli
    if ($LASTEXITCODE -ne 0) {
        throw "Failed building release binaries"
    }
}

$targetDir = if ($env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR
} else {
    Join-Path $repoRoot "target"
}
$releaseDir = Join-Path $targetDir "release"
$guiExe = Join-Path $releaseDir "folderpainter.exe"
$cliExe = Join-Path $releaseDir "folderpainter-cli.exe"
if (-not (Test-Path $guiExe)) {
    throw "Missing release GUI executable at $guiExe. Run without -SkipBuild first."
}
$guiBytes = [System.IO.File]::ReadAllBytes($guiExe)
$guiAscii = [System.Text.Encoding]::ASCII.GetString($guiBytes)
if (-not $guiAscii.Contains("theme-init.js")) {
    throw "Release GUI executable at $guiExe does not contain embedded frontend assets (custom-protocol missing). Rebuild without -SkipBuild."
}

$bundleRoot = Join-Path $releaseDir "bundle\portable"
$stageName = "FolderPainter_${version}_x64-portable"
$stageDir = Join-Path $bundleRoot $stageName
$zipPath = Join-Path $bundleRoot "FolderPainter_${version}_x64-portable.zip"

if (Test-Path $stageDir) {
    Remove-Item -Path $stageDir -Recurse -Force
}
if (Test-Path $zipPath) {
    Remove-Item -Path $zipPath -Force
}
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null

Copy-Item -Path $guiExe -Destination (Join-Path $stageDir "FolderPainter.exe") -Force
if (Test-Path $cliExe) {
    Copy-Item -Path $cliExe -Destination (Join-Path $stageDir "folderpainter-cli.exe") -Force
}

$ctxBundle = Join-Path $srcTauriDir "resources\context_menu_bundle"
if (Test-Path $ctxBundle) {
    Copy-Item -Path $ctxBundle -Destination (Join-Path $stageDir "context_menu_bundle") -Recurse -Force
}

$iniContent = @"
; FolderPainter portable preferences
; Keeping this file next to FolderPainter.exe enables portable mode.

[Settings]
default_workspace=presets
disable_all_online_providers=true
hide_builtin_collections=false
hide_online_collections=false
community_catalog_url=
language=en
theme=light
auto_check_updates=false
confirm_before_destructive=true
default_import_recursive=false
default_skip_duplicates=true
reduced_motion=false
high_contrast_focus=false
hide_legacy_discovery_banner=false
"@
$utf8NoBom = New-Object System.Text.UTF8Encoding $false
[System.IO.File]::WriteAllText((Join-Path $stageDir "portable.ini"), $iniContent.Replace("`n", "`r`n"), $utf8NoBom)

$readmePortable = @"
FolderPainter v$version Portable
================================

- Keep portable.ini in the same folder as FolderPainter.exe to run in portable mode.
- Preferences are saved to portable.ini and app/library/WebView data is stored in .\data\ without touching %LocalAppData%.
- You can also force portable mode via: FolderPainter.exe --portable
"@
[System.IO.File]::WriteAllText((Join-Path $stageDir "README-PORTABLE.txt"), $readmePortable.Replace("`n", "`r`n"), $utf8NoBom)

Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -Force
Write-Host "[portable] Created portable archive: $zipPath"
