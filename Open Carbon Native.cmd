@echo off
setlocal
cd /d "%~dp0"
for %%D in (release debug) do (
  if exist ".local\upstream\target\%%D\carbon-native.exe" (
    start "" ".local\upstream\target\%%D\carbon-native.exe" %*
    exit /b
  )
)
echo Building Carbon Native. The first build can take a long time.
echo Keep this window open. Carbon will start when the build finishes.
python -B -u native\prepare.py --debug
if errorlevel 1 goto failed
if not exist ".local\upstream\target\debug\carbon-native.exe" goto failed
start "" ".local\upstream\target\debug\carbon-native.exe" %*
exit /b 0
:failed
echo Carbon Native could not finish building. See the error above.
echo Double-click this launcher to retry. Completed steps are cached.
pause
exit /b 1
