param([switch]$Preview8, [switch]$YouTube, [switch]$TechFoundry, [switch]$Stability, [ValidateRange(0,5)][int]$PlaybackRuns = 0)
$ErrorActionPreference = "Stop"
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$setup = "$root\dist\native\Installer.exe"
$release = "$root\.local\target\release"
$normal = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\CarbonNative.Desktop_is1"
$existing = (Get-ItemProperty -LiteralPath $normal -ErrorAction SilentlyContinue).UninstallString
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\CarbonNative.Desktop.SmokeTest_is1"
if (Test-Path $key) { throw "Existing test installation found. Skipping to protect it." }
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
Invoke-CarbonSetup $setup ($flags + @("/CARBONTEST=1","/NOICONS",'/TASKS=""',('/DIR="' + $target + '"'),('/LOG="' + $area + '\install.log"')))
try {
    if (!(Test-Path $key)) { throw "Uninstaller registration missing" }
    foreach ($name in @("carbon-native.exe","lists\easylist.txt","lists\easyprivacy.txt","notices\LICENSE",
            "notices\Carbon-AGPL-3.0.txt","notices\THIRD-PARTY-LICENSES.txt","notices\engine\servo-script\dom\svg\svgsvgelement.rs")) {
        if ((Get-FileHash "$target\$name").Hash -ne (Get-FileHash "$release\$name").Hash) {
            throw "Unexpected file content for $name"
        }
    }
    $version = (Get-ItemProperty -LiteralPath $key).DisplayVersion
    # Inno Setup pads the PE product-version field with spaces.
    if ($version -ne (Get-Item -LiteralPath $setup).VersionInfo.ProductVersion.Trim()) {
        throw "Installed version $version does not match setup metadata"
    }
    "PASS installed payload and registration $version"
    if ($Preview8) {
        foreach ($test in "preferences", "minimized", "servo_live") {
            python -B -u "$PSScriptRoot\$test.py" $exe
            if ($LASTEXITCODE) { throw "$test failed" }
        }
    }
    if ($TechFoundry) {
        node "$PSScriptRoot\techfoundry.mjs" $exe
        if ($LASTEXITCODE) { throw "TechFoundry rendering test failed" }
    }
    & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Start -Seconds 18
    & "$PSScriptRoot\browser.ps1" -Exe $exe -Case WebGL -Seconds 40
    if ($Stability) {
        foreach ($test in "tabs","recovery","private") {
            node "$PSScriptRoot\$test.mjs" $exe
            if ($LASTEXITCODE) { throw "$test failed" }
        }
    }
    if ($YouTube) {
        & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Home -Seconds 130
        if (!$PlaybackRuns) { $PlaybackRuns = 1 }
    }
    for ($i = 0; $i -lt $PlaybackRuns; $i++) {
        & "$PSScriptRoot\browser.ps1" -Exe $exe -Case Watch -Seconds 95
    }
} finally {
    Invoke-CarbonSetup "$target\unins000.exe" ($flags + @('/LOG="' + $area + '\uninstall.log"'))
    if ((Test-Path $exe) -or (Test-Path $key)) { throw "Uninstall verification failed" }
    if ((Get-ItemProperty -LiteralPath $normal -ErrorAction SilentlyContinue).UninstallString -ne $existing) {
        throw "Normal installation registration changed"
    }
    "PASS uninstalled temporary copy"
}
