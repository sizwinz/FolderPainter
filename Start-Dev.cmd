@echo off
setlocal
pushd "%~dp0" || exit /b 1

where /q node.exe
if errorlevel 1 goto missing_node
where /q npm.cmd
if errorlevel 1 goto missing_node

if exist ".toolchain.local\cargo\bin\cargo.exe" if exist ".toolchain.local\rustup\toolchains\" (
    set "CARGO_HOME=%~dp0.toolchain.local\cargo"
    set "RUSTUP_HOME=%~dp0.toolchain.local\rustup"
    set "PATH=%~dp0.toolchain.local\cargo\bin;%PATH%"
)

cargo.exe --version >nul 2>&1
if errorlevel 1 goto missing_rust

if not exist "node_modules\.bin\tauri.cmd" (
    echo Installing the project dependencies...
    call npm.cmd ci --no-audit --no-fund
    if errorlevel 1 goto dependency_error
)

set "FOLDERPAINTER_DEV_DATA_DIR=%~dp0src-tauri\target\dev-data\app"
set "WEBVIEW2_USER_DATA_FOLDER=%~dp0src-tauri\target\dev-data\webview"
rem Keep development build intermediates out of the project drive.
if not defined CARGO_TARGET_DIR if not defined CARGO_BUILD_TARGET_DIR if not defined CARGO_BUILD_BUILD_DIR set "CARGO_BUILD_BUILD_DIR=%LOCALAPPDATA%\FolderPainter\dev-build\{workspace-path-hash}"
if not defined CARGO_INCREMENTAL set "CARGO_INCREMENTAL=0"
if not defined CARGO_PROFILE_DEV_DEBUG set "CARGO_PROFILE_DEV_DEBUG=0"
echo Starting FolderPainter in development mode...
call npm.cmd run tauri dev
set "launch_status=%errorlevel%"
if not "%launch_status%"=="0" (
    echo.
    echo FolderPainter exited with error %launch_status%. See the log above.
    pause
)
popd
exit /b %launch_status%

:missing_node
echo Node.js and npm are required. Install a supported Node.js version and try again.
goto failed

:missing_rust
echo The Rust toolchain is unavailable. Install stable Rust for Windows MSVC and try again.
goto failed

:dependency_error
echo Installing dependencies failed. See the npm log above.

:failed
pause
popd
exit /b 1
