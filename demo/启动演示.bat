@echo off
chcp 936 >nul
title ESPectre Demo Suite
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0demo.ps1" %*
set RC=%ERRORLEVEL%
if not "%RC%"=="0" (
  echo.
  echo Exit code: %RC%
  pause
)
