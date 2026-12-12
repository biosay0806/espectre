@echo off
rem ESPectre Console - build script, NO background image version (ASCII only)
rem Output: ESPectreConsole-NoBG.exe  (no bg.bmp embedded, window 580x640)
setlocal
set RUSTUP_HOME=D:\RuView\rustup
set CARGO_HOME=D:\RuView\cargo
set RUSTC=%RUSTUP_HOME%\toolchains\stable-x86_64-pc-windows-gnu\bin\rustc.exe
if not exist "%RUSTC%" (
    echo [x] rustc not found: %RUSTC%
    exit /b 1
)
echo [*] compiling (no_bg)...
"%RUSTC%" --edition 2021 --cfg no_bg -C opt-level=s -C strip=symbols -C target-feature=+crt-static src\main.rs -o ESPectreConsole-NoBG.exe
if errorlevel 1 (
    echo [x] build failed
    exit /b 1
)
echo [OK] done: %~dp0ESPectreConsole-NoBG.exe
endlocal
