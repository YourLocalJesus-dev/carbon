@echo off
setlocal
cd /d "%~dp0"
set "CARBON=%CD%\desktop\target\debug\carbon.exe"
set "GST=%CD%\.local\gst"
if not exist "%CARBON%" (
  echo Carbon needs a build. Follow "Rebuild Carbon" in README.md.
  pause
  exit /b 1
)
if not exist "%GST%\gstreamer_libs\bin\gstreamer-1.0-0.dll" (
  echo The local video libraries are missing. See README.md.
  pause
  exit /b 1
)
set "PATH=%GST%\gstreamer_libs\bin;%GST%\gstreamer_plugins_libs\bin;%GST%\gstreamer_ext_runtime\bin;%PATH%"
set "GST_PLUGIN_SYSTEM_PATH_1_0=%GST%\gstreamer_plugins\lib\gstreamer-1.0;%GST%\gstreamer_libs\lib\gstreamer-1.0"
set "GST_PLUGIN_SCANNER_1_0=%GST%\gstreamer_libs\libexec\gstreamer-1.0\gst-plugin-scanner.exe"
set "GST_REGISTRY_1_0=%GST%\carbon-media-v2.bin"
start "" "%CARBON%"
