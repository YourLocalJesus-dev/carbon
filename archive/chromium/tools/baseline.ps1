param(
    [string]$Root = 'C:\carbon-src',
    [ValidateSet('Check','Plan','Build','Trace')] [string]$Mode = 'Check',
    [ValidateSet('startup','idle','scroll','video','tabs')] [string]$Workload = 'startup'
)
$ErrorActionPreference = 'Stop'
$revision = 'd5259508ce2741a8a95a777bc5322901f84ffbf2'
$url = 'https://chromium.googlesource.com/chromium/src.git'
$Root = [IO.Path]::GetFullPath($Root)
if ($Root -notmatch '^[A-Za-z]:\\[A-Za-z0-9_.\\-]+$') { throw 'Use a local checkout path without spaces.' }
$src = Join-Path $Root src
$out = Join-Path $src 'out\CarbonBaseline'
$env:DEPOT_TOOLS_WIN_TOOLCHAIN = '0'
function Invoke-BuildStep($program, [string[]]$arguments) {
    Write-Host "$program $arguments"
    if ($Mode -eq 'Plan') { return }
    & $program @arguments
    if ($LASTEXITCODE -ne 0) { throw "$program failed with exit code $LASTEXITCODE" }
}
function Assert-StockSource {
    if ($Mode -eq 'Plan') { return }
    $head = git -C $src rev-parse HEAD
    if ($LASTEXITCODE -or $head -ne $revision) { throw 'Unexpected Chromium revision' }
    $changes = git -C $src status --porcelain --untracked-files=no
    if ($LASTEXITCODE -or $changes) { throw 'Expected clean tracked Chromium sources' }
}
if ($Mode -eq 'Trace') {
    Assert-StockSource
    $run = Join-Path $Root ("runs\$Workload-" + (Get-Date -Format yyyyMMdd-HHmmss))
    New-Item -ItemType Directory -Path $run | Out-Null
    Invoke-BuildStep "$out\chrome.exe" @("--user-data-dir=$run\profile",'--no-first-run','--no-default-browser-check','--trace-startup','--trace-startup-duration=60',"--trace-startup-file=$run\trace.pftrace",'about:blank')
    return
}
if ($Mode -eq 'Check' -or $Mode -eq 'Build') {
    $drive = [IO.DriveInfo]::new($Root.Substring(0,3))
    $ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    $finder = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = if (Test-Path $finder) { & $finder -products '*' -version '[18.0,19.0)' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 Microsoft.VisualStudio.Component.VC.ATLMFC -property installationPath }
    $kits = "${env:ProgramFiles(x86)}\Windows Kits\10"
    $dbg = Get-Item "$kits\Debuggers\x64\dbgeng.dll" -ErrorAction SilentlyContinue
    $checks = [ordered]@{
        AMD64 = $env:PROCESSOR_ARCHITECTURE -eq 'AMD64'
        RAM = $ram -ge 8GB
        NTFS = $drive.DriveFormat -eq 'NTFS'
        InitialSpace = ($drive.AvailableFreeSpace -ge 100GB)
        VS2026CppATL = [bool]$vs
        SDK28000 = Test-Path "$kits\Include\10.0.28000.*\um\Windows.h"
        DebugTools = ($dbg -and $dbg.VersionInfo.FileVersionRaw -ge [version]'10.0.26100.3323')
    }
    foreach ($tool in 'git','python','gclient','gn','autoninja') {
        $checks[$tool] = [bool](Get-Command $tool -ErrorAction SilentlyContinue)
    }
    Write-Host ("{0:N1} GiB RAM, {1:N1} GiB free" -f ($ram/1GB), ($drive.AvailableFreeSpace/1GB))
    foreach ($key in $checks.Keys) { Write-Host "$key = $($checks[$key])" }
    if ($checks.Values -contains $false) { exit 1 }
    if ($Mode -eq 'Check') { return }
    if (Test-Path $Root) { throw 'Choose a fresh checkout directory. Existing trees are never reset.' }
    New-Item -ItemType Directory -Path $Root | Out-Null
    Push-Location $Root
}
try {
    Invoke-BuildStep gclient @('config','--name=src',$url)
    Invoke-BuildStep gclient @('sync','--no-history','--revision',"src@$revision",'--nohooks')
    Assert-StockSource
    Invoke-BuildStep gclient @('runhooks')
    if ($Mode -eq 'Build') { Set-Location $src }
    Invoke-BuildStep gn @('gen','out/CarbonBaseline','--args=is_debug=false is_component_build=false symbol_level=0')
    Invoke-BuildStep autoninja @('-C','out/CarbonBaseline','-j','4','chrome')
    Assert-StockSource
    if ($Mode -eq 'Build') { Get-FileHash "$out\chrome.exe" }
} finally {
    if ($Mode -eq 'Build') { Pop-Location }
}
