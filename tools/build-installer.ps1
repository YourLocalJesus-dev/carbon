param([string]$Compiler = 'ISCC.exe')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$iscc = (Get-Command $Compiler -CommandType Application).Source
$version = (Get-Content "$root/compatibility/Cargo.toml" | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
python "$PSScriptRoot/package-preview.py"
if ($LASTEXITCODE) { throw 'Windows preview build failed' }
Expand-Archive -LiteralPath "$root/dist/Carbon-Compatibility-windows-x64-preview.zip" -DestinationPath "$root/.local/installer/payload" -Force
& $iscc /Qp "/DVersion=$version" "$PSScriptRoot/installer.iss"
if ($LASTEXITCODE) { throw 'Installer compilation failed' }
$file = "$root/dist/Installer.exe"
$hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  Installer.exe" | Set-Content "$file.sha256" -Encoding ascii
Get-Item $file
