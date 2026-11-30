@echo off
setlocal
cd /d "%~dp0"

if "%~1"=="" (
    echo Usage: "Stutter Summary Rust.bat" "path\to\perflog.csv"
    pause
    exit /b 2
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust and Cargo are required to build the Rust diagnostic tool.
    pause
    exit /b 1
)

cargo run --manifest-path "rust\crdiag\Cargo.toml" --bin crdiag -- stutter-summary "%~1"
if errorlevel 1 pause
