@echo off
setlocal
cd /d "%~dp0"
if not exist ".local\servo\servo\servoshell.exe" (
  echo Servo is missing. See README.md for setup.
  pause
  exit /b 1
)
".local\servo\servo\servoshell.exe" "preview/index.html"
if errorlevel 1 pause
