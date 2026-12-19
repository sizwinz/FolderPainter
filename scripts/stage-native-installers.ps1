# A packaging rehearsal only: no installed profile, public feed, signature,
# install/uninstall or artifact upload. Work only on a clean Actions runner.
# Output version stays identical to the checkout; no made-up version bump.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REF -ne 'refs/heads/rewrite/gpui') {
    throw 'This dry run requires the rewrite branch on a GitHub-hosted Windows runner.'
}
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $root

# Unique target disables accidental packaging of an existing Tauri binary.
$work = Join-Path $env:RUNNER_TEMP ("fp-package-" + [guid]::NewGuid().ToString('N'))
$env:CARGO_TARGET_DIR = Join-Path $work 'target'
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$inspection = Join-Path $work 'inspect'
New-Item -Type Directory $inspection -Force | Out-Null
$version = [string](Get-Content package.json -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Unexpected MSI version: $version" }
if ((Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version -ne $version) {
    throw 'JS and Tauri versions disagree'
}

cargo build --locked --release -p folderpainter-native --no-default-features --features installed-shell --bin FolderPainter-GPUI
if ($LASTEXITCODE) { throw 'GPUI build failed' }
cargo build --locked --release -p folderpainter --no-default-features --features bundled-catalog --bin folderpainter-cli
if ($LASTEXITCODE) { throw 'Native CLI build failed' }

$gui = Join-Path $release 'FolderPainter-GPUI.exe'
$cli = Join-Path $release 'folderpainter-cli.exe'
# Reuse the portable rehearsal's subprocess approach: wait and drain stdout
# for both console and Windows GUI-subsystem binaries before checking JSON.
$versionProbe = Join-Path $work 'check-versions.py'
@'
import json
import subprocess
import sys

version, *binaries = sys.argv[1:]
expected = {"name": "FolderPainter", "version": version}
for exe in binaries:
    result = subprocess.run(
        [exe, "--version", "--json"], capture_output=True,
        text=True, encoding="utf-8", timeout=30, check=True,
    )
    if json.loads(result.stdout) != expected:
        raise SystemExit(f"Binary identity or version does not match package.json: {exe}")
'@ | Set-Content -LiteralPath $versionProbe -Encoding utf8NoBOM
python -B $versionProbe $version $gui $cli
if ($LASTEXITCODE) { throw 'Binary identity or version check failed' }
python -B native/tests/check_windows_icon.py $gui src-tauri/icons/icon.ico
if ($LASTEXITCODE) { throw 'GPUI executable resource check failed' }
Copy-Item -LiteralPath $gui -Destination (Join-Path $release 'folderpainter.exe')

# No signing inputs are provided by this contents:read workflow.
if (Test-Path -LiteralPath 'src-tauri/resources') { throw 'Expected a fresh checkout without generated resources' }
& ./src-tauri/scripts/build-context-menu.ps1
$resources = Join-Path $root 'src-tauri/resources'
$licenses = New-Item -Type Directory (Join-Path $resources 'licenses')
Copy-Item LICENSE (Join-Path $licenses 'FolderPainter-LICENSE')
Copy-Item public/catalog/licenses/Tabler-LICENSE,public/catalog/licenses/Lucide-LICENSE $licenses
# Bundle-only: the pinned Tauri CLI handles NSIS/WiX metadata and hooks, not
# the frontend. Do not rebuild the legacy GUI or patch the staged native PE.
$overlay = Join-Path $work 'bundle-config.json'
'# Tauri uses JSON Merge Patch: null drops the legacy bootstrapper-only option.
'{"bundle":{"createUpdaterArtifacts":false,"windows":{"webviewInstallMode":{"type":"skip","silent":null}}}}' |
    Set-Content -LiteralPath $overlay -Encoding utf8NoBOM
node ./node_modules/@tauri-apps/cli/tauri.js bundle --ci --no-sign --no-binary-patching --features tauri-shell --bundles nsis,msi --config $overlay
if ($LASTEXITCODE) { throw 'Packaging failed' }

$nsis = Join-Path $release ("bundle/nsis/FolderPainter_" + $version + "_x64-setup.exe")
$seven = Join-Path $env:ProgramFiles '7-Zip/7z.exe'
& $seven x -y "-o$(Join-Path $inspection 'nsis')" $nsis
if ($LASTEXITCODE) { throw 'Could not unpack NSIS without running it' }
$dark = Join-Path $env:LOCALAPPDATA 'tauri/WixTools314/dark.exe'
$packages = @($nsis)
foreach ($locale in @('en-US','zh-CN')) {
    $msi = Join-Path $release ("bundle/msi/FolderPainter_" + $version + "_x64_" + $locale + ".msi")
    $packages += $msi
    & $dark -nologo -x (Join-Path $inspection $locale) $msi (Join-Path $inspection "$locale.wxs")
    if ($LASTEXITCODE) { throw "Could not decompile $locale MSI" }
}
python -B scripts/verify_native_installer.py $release $resources $inspection $version
if ($LASTEXITCODE) { throw 'Packaged metadata or byte checks failed' }
Add-Content $env:GITHUB_STEP_SUMMARY ("Unsigned packaging dry run only. Version: " + $version + "; commit: " + $env:GITHUB_SHA)
foreach ($pkg in $packages) {
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $pkg).Hash
    Add-Content $env:GITHUB_STEP_SUMMARY ("- " + (Split-Path $pkg -Leaf) + ": " + $hash)
}
Add-Content $env:GITHUB_STEP_SUMMARY 'Payload checks passed; nothing installed, signed or published. This is not upgrade, rollback, or real Explorer evidence.'
