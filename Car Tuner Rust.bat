@echo off
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust and Cargo are required to build the Rust Car Tuner.
    pause
    exit /b 1
)

cargo build --manifest-path "rust\crcar\Cargo.toml" --bin crcar
if errorlevel 1 exit /b %errorlevel%

cargo run --manifest-path "rust\crgui\Cargo.toml" --bin cr-tuner
if errorlevel 1 pause
