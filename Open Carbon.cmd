@echo off
setlocal
cd /d "%~dp0"
if not exist "desktop\target\debug\carbon-desktop.exe" (
  echo Carbon needs to be built first. See README.md.
  pause
  exit /b 1
)
start "" "desktop\target\debug\carbon-desktop.exe"
