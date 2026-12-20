# Generate MSVC import libraries for the installed shared libraries. The runtime wheels
# contain the DLLs but omit the SDK. The Rust bindings already provide the declarations.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\desktop-env.ps1"
New-Item -ItemType Directory -Force $gstImports | Out-Null
foreach ($name in $names.Values) {
    $dll = "$name-0.dll"
    $symbols = dumpbin.exe /nologo /exports "$gstBin\$dll" | ForEach-Object {
        if ($_ -match '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(\S+)') { "    $($Matches[1])" }
    }
    if ($LASTEXITCODE -ne 0 -or !$symbols) { throw "Missing exports for $dll" }
    @("LIBRARY $dll",'EXPORTS') + $symbols | Set-Content "$gstImports\$name.def" -Encoding ascii
    lib.exe /nologo /machine:x64 "/def:$gstImports\$name.def" "/out:$gstImports\$name.lib"
    if ($LASTEXITCODE -ne 0) { throw "Cannot create import library for $dll" }
}
