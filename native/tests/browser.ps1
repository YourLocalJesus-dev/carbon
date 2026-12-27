param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet("Home","Watch","Start","WebGL")][string]$Case = "Home",
    [int]$Seconds = 120
)
$ErrorActionPreference = "Stop"
$program = (Resolve-Path -LiteralPath $Exe).Path
$folder = Join-Path $PSScriptRoot "..\..\.local\native-smoke\$Case-$([guid]::NewGuid())"
$original = $env:LOCALAPPDATA
$folder = (New-Item -ItemType Directory -Path $folder).FullName
$env:LOCALAPPDATA = $folder
$stderr = Join-Path $folder "stderr.log"
$argsList = @()
if ($Case -eq "WebGL") { $argsList += ('"' + $PSScriptRoot + '\webgl.html"') }
if ($Case -eq "Home") { $argsList += "https://www.youtube.com/" }
if ($Case -eq "Watch") {
    $argsList += "--extension", ('"' + $PSScriptRoot + '\media"'), "https://www.youtube.com/watch?v=jNQXAC9IVRw"
}
$opts = @{FilePath=$program; PassThru=$true; RedirectStandardError=$stderr; RedirectStandardOutput=(Join-Path $folder "stdout.log")}
if ($argsList.Count) { $opts.ArgumentList=$argsList }
Write-Output "Test output in $folder"
$prior = @(Get-Process carbon-native -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
$timer = [Diagnostics.Stopwatch]::StartNew()
$seen = $false
$frames = @()
$proc = $null
$samples = @()
try {
    $proc = Start-Process @opts
    $unresponsive = 0
    while ($timer.Elapsed.TotalSeconds -lt $Seconds) {
        Start-Sleep -Seconds 2
        $proc.Refresh()
        if ($proc.HasExited) { throw "Browser exited with $($proc.ExitCode)" }
        $title = $proc.MainWindowTitle
        $elapsed = [math]::Round($timer.Elapsed.TotalSeconds,1)
        $group = @(Get-Process carbon-native -ErrorAction SilentlyContinue | Where-Object { $_.Id -notin $prior -and $_.Path -eq $program })
        if (!$group.Count) { throw "Could not sample Carbon processes" }
        $memory = [math]::Round(($group | Measure-Object WorkingSet64 -Sum).Sum / 1MB,1)
        $cpu = ($group | Measure-Object CPU -Sum).Sum
        $samples += [PSCustomObject]@{Seconds=$elapsed; Processes=$group.Count; WorkingSetMiB=$memory; CpuSeconds=$cpu; Title=$title}
        "$elapsed s  $title  $memory MiB across $($group.Count) processes"
        if ($title -match "page crashed|Reload it to try again") { throw "Page crashed" }
        if ($proc.Responding) { $unresponsive = 0 } else { $unresponsive++ }
        if ($unresponsive -ge 4) { throw "Window stopped responding" }
        if ($Case -eq "Home" -and $title -match "YouTube - Carbon Native") { $seen = $true }
        if ($Case -eq "Start" -and $title -match "New tab - Carbon Native") { $seen = $true }
        if ($Case -eq "WebGL" -and $title -match "PASS WebGL 1 and 2 - 91 frames") { $seen = $true }
        if ($Case -eq "Watch" -and $title -match 'time (\d+) width ([1-9]\d*) state [234] error 0') {
            $frames += [int]$Matches[1]
            if ($frames.Count -gt 1 -and $frames[-1] -gt ($frames[0]+3000)) { $seen = $true }
        }
    }
    if (!$seen) { throw "Missing expected page or video playback progress" }
    if (Select-String -Path $stderr -Pattern "panicked at|a page crashed|fatal runtime error" -Quiet) {
        throw "Engine error. See $stderr"
    }
    $peak = ($samples | Measure-Object WorkingSetMiB -Maximum).Maximum
    "PASS $Case peak $peak MiB, final $memory MiB, CPU seconds of surviving processes $cpu"
} finally {
    $env:LOCALAPPDATA = $original
    if ($samples.Count) { $samples | Export-Csv -Path "$folder\samples.csv" }
    if ($proc -and !$proc.HasExited) {
        [void]$proc.CloseMainWindow()
        if (!$proc.WaitForExit(30000)) { throw "Test window failed to close" }
    }
}
