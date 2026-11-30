@echo off
setlocal
cd /d "%~dp0"

if exist "%~dp0rust\crlaunch\target\debug\editor_launch.exe" (
    start "" "%~dp0rust\crlaunch\target\debug\editor_launch.exe"
    exit /b 0
)

where cargo >nul 2>nul
if not errorlevel 1 (
    cargo build --manifest-path "%~dp0rust\crlaunch\Cargo.toml" --bin editor_launch
    if not errorlevel 1 (
        start "" "%~dp0rust\crlaunch\target\debug\editor_launch.exe"
        exit /b 0
    )
)

rem Keep the existing direct launch available if Rust/Cargo is not installed.
if not defined CR_EDITOR_DIR set "CR_EDITOR_DIR=D:\Projects Overflow\City Racing Editor"
if exist "%CR_EDITOR_DIR%\game.exe" (
    start "" "%CR_EDITOR_DIR%\game.exe"
    exit /b 0
)

echo World Editor not found. Set CR_EDITOR_DIR, or install Rust/Cargo to use local.ini [paths] editor.
pause
exit /b 1
