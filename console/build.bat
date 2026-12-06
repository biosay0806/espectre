@echo off
rem ESPectre Console - build script (ASCII only: cmd.exe uses GBK code page)
rem Requires the local Rust toolchain (windows-gnu). Output: single static exe.
setlocal
set RUSTUP_HOME=D:\RuView\rustup
set CARGO_HOME=D:\RuView\cargo
set RUSTC=%RUSTUP_HOME%\toolchains\stable-x86_64-pc-windows-gnu\bin\rustc.exe
if not exist "%RUSTC%" (
    echo [x] rustc not found: %RUSTC%
    exit /b 1
)
echo [*] compiling...
"%RUSTC%" --edition 2021 -C opt-level=s -C strip=symbols -C target-feature=+crt-static src\main.rs -o ESPectreConsole.exe
if errorlevel 1 (
    echo [x] build failed
    exit /b 1
)
echo [OK] done: %~dp0ESPectreConsole.exe
endlocal
