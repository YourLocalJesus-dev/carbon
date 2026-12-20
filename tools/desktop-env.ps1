$root = (Resolve-Path "$PSScriptRoot\..\.local").Path
$env:CARGO_HOME = "$root\cargo"
$env:RUSTUP_HOME = "$root\rustup"
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'
$vc = "$root\vs\VC\Tools\MSVC\14.44.35207"
$sdk = "$root\sdk"
$inc = "$sdk\Include\10.0.26100.0"
$env:INCLUDE = "$vc\include;$vc\atlmfc\include;$inc\ucrt;$inc\um;$inc\shared;$inc\winrt;$inc\cppwinrt"
$env:LIB = "$vc\lib\x64;$vc\atlmfc\lib\x64;$sdk\ucrt\x64;$sdk\um\x64"
$env:LIBCLANG_PATH = "$root\clang20\runtimes\win-x64\native"
$env:PATH = "$root\cargo\bin;$vc\bin\Hostx64\x64;$sdk\bin\10.0.26100.0\x64;$root\pytools\cmake\data\bin;$root\pytools\Scripts;$root\pytools\bin;$env:LIBCLANG_PATH;$env:PATH"
$env:CMAKE_GENERATOR = 'Ninja'
$env:CARGO_BUILD_JOBS = '5'
# Local GStreamer 1.28.10 MSVC runtime from the official Windows wheels.
$gstRoot = Join-Path $root 'gst'
$gstBin = Join-Path $gstRoot 'gstreamer_libs\bin'
$gstImports = Join-Path $gstRoot 'imports'
$env:PATH = "$gstBin;$gstRoot\gstreamer_plugins_libs\bin;$gstRoot\gstreamer_ext_runtime\bin;$env:PATH"
$env:GST_PLUGIN_SYSTEM_PATH_1_0 = "$gstRoot\gstreamer_plugins\lib\gstreamer-1.0;$gstRoot\gstreamer_libs\lib\gstreamer-1.0"
$env:GST_PLUGIN_SCANNER_1_0 = "$gstRoot\gstreamer_libs\libexec\gstreamer-1.0\gst-plugin-scanner.exe"
$env:GST_REGISTRY_1_0 = "$gstRoot\carbon-media-v2.bin"
$names = @{GLIB_2_0='glib-2.0';GOBJECT_2_0='gobject-2.0';GIO_2_0='gio-2.0';GSTREAMER_1_0='gstreamer-1.0'}
foreach ($component in 'app','audio','base','play','sdp','video','webrtc') {
    $names["GSTREAMER_$($component.ToUpperInvariant())_1_0"] = "gst$component-1.0"
}
foreach ($key in $names.Keys) {
    [Environment]::SetEnvironmentVariable("SYSTEM_DEPS_${key}_NO_PKG_CONFIG",'1','Process')
    [Environment]::SetEnvironmentVariable("SYSTEM_DEPS_${key}_LIB",$names[$key],'Process')
    [Environment]::SetEnvironmentVariable("SYSTEM_DEPS_${key}_SEARCH_NATIVE",$gstImports,'Process')
}
