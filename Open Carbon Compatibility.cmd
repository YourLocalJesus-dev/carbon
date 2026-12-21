@echo off
setlocal
cd /d "%~dp0"
set "APP=%CD%\compatibility\target\debug\carbon-compat.exe"
if exist "%CD%\compatibility\target\release\carbon-compat.exe" set "APP=%CD%\compatibility\target\release\carbon-compat.exe"
if not exist "%APP%" (
  echo Carbon Compatibility needs a build. See Rebuild Carbon in README.md.
  pause
  exit /b 1
)
start "" "%APP%"
