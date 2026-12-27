param([switch]$YouTube, [switch]$TechFoundry)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$setup = "$root\dist\native\Installer.exe"
$release = "$root\.local\upstream\target\release"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\CarbonNative.Desktop_is1"
if (Test-Path $key) { throw "Already installed. Skipping to protect your installation." }
if ((Get-FileHash $setup).Hash -ne ((Get-Content "$setup.sha256") -split ' ')[0]) {
    throw "Installer checksum mismatch"
}
$area = (New-Item -ItemType Directory -Path "$root\.local\setup-check-$([guid]::NewGuid())").FullName
$target = "$area\Carbon Native"
$exe = "$target\carbon-native.exe"
$flags = @("/VERYSILENT","/SUPPRESSMSGBOXES","/NORESTART")
function Invoke-CarbonSetup([string]$Program,[string[]]$Options) {
    $result = Start-Process -FilePath $Program -ArgumentList $Options -Wait -PassThru -WindowStyle Hidden
    if ($result.ExitCode -ne 0) { throw "Setup exit code $($result.ExitCode). Logs in $area" }
}
Invoke-CarbonSetup $setup ($flags + @("/NOICONS",'/TASKS=""',('/DIR="' + $target + '"'),('/LOG="' + $area + '\install.log"')))
try {
    if (!(Test-Path $key)) { throw "Uninstaller registration missing" }
    foreach ($name in @("carbon-native.exe","lists\easylist.txt","lists\easyprivacy.txt","notices\LICENSE",
            "notices\THIRD-PARTY-LICENSES.txt","notices\engine\servo-script\dom\svg\svgsvgelement.rs")) {
        if ((Get-FileHash "$target\$name").Hash -ne (Get-FileHash "$release\$name").Hash) {
            throw "Unexpected file content for $name"
        }
    }
    "PASS installed payload and registration"
    if ($TechFoundry) {
        node "$PSScriptRoot\techfoundry.mjs" $exe
        if ($LASTEXITCODE) { throw "TechFoundry rendering test failed" }
    }
    & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Start -Seconds 18
    & "$PSScriptRoot\browser.ps1" -Exe $exe -Case WebGL -Seconds 40
    if ($YouTube) {
        & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Home -Seconds 130
        & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Watch -Seconds 95
    }
} finally {
    Invoke-CarbonSetup "$target\unins000.exe" ($flags + @('/LOG="' + $area + '\uninstall.log"'))
    if ((Test-Path $exe) -or (Test-Path $key)) { throw "Uninstall verification failed" }
    "PASS uninstalled temporary copy"
}
