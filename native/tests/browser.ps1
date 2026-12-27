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
    $argsList += "https://www.youtube.com/watch?v=jNQXAC9IVRw"
}
$opts = @{FilePath=$program; PassThru=$true; RedirectStandardError=$stderr; RedirectStandardOutput=(Join-Path $folder "stdout.log")}
if ($argsList.Count) { $opts.ArgumentList=$argsList }
Write-Output "Test output in $folder"
$originalArgs = $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
$probe = $null
$webSeen = $false
$timer = [Diagnostics.Stopwatch]::StartNew()
$seen = $false
$proc = $null
$samples = @()
try {
    if ($Case -eq "Watch") {
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1"
    }
    $proc = Start-Process @opts
    if ($Case -eq "Watch") {
        $probe = Start-Process node -ArgumentList ('"' + $PSScriptRoot + '\youtube.mjs" ' + $Seconds) -WindowStyle Hidden -PassThru -RedirectStandardError "$folder\probe.log" -RedirectStandardOutput "$folder\video.log"
    }
    $unresponsive = 0
    while ($timer.Elapsed.TotalSeconds -lt $Seconds) {
        Start-Sleep -Seconds 2
        $proc.Refresh()
        if ($proc.HasExited) { throw "Browser exited with $($proc.ExitCode)" }
        $title = $proc.MainWindowTitle
        $elapsed = [math]::Round($timer.Elapsed.TotalSeconds,1)
        if ($probe -and $probe.HasExited -and $probe.ExitCode) { throw "Video probe failed. See $folder\probe.log" }
        # Follow the test process tree, excluding other WebView2 applications on this PC.
        $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "Name LIKE 'carbon-native%' OR Name LIKE 'msedgewebview2%'")
        $ids = @($proc.Id)
        do {
            $added = @($rows | Where-Object { $_.CreatingProcessID -in $ids -and $_.IDProcess -notin $ids } | Select-Object -ExpandProperty IDProcess)
            $ids += $added
        } while ($added.Count)
        $group = @($rows | Where-Object { $_.IDProcess -in $ids })
        if ($group.Name -like 'msedgewebview2*') { $webSeen = $true }
        if (!$group.Count) { throw "Could not sample Carbon processes" }
        $memory = [math]::Round(($group | Measure-Object WorkingSet -Sum).Sum / 1MB,1)
        $privateMiB = [math]::Round(($group | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB,1)
        $cpu = [math]::Round(($group | Measure-Object PercentProcessorTime -Sum).Sum / 1e7,2)
        $samples += [PSCustomObject]@{Seconds=$elapsed; Processes=$group.Count; WorkingSetMiB=$memory; PrivateMiB=$privateMiB; CpuSeconds=$cpu; Title=$title}
        "$elapsed s  $title  $memory MiB ($privateMiB private) across $($group.Count) processes"
        if ($title -match "page crashed|Reload it to try again") { throw "Page crashed" }
        if ($proc.Responding) { $unresponsive = 0 } else { $unresponsive++ }
        if ($unresponsive -ge 4) { throw "Window stopped responding" }
        if ($Case -eq "Home" -and $title -match "YouTube - Carbon Native") { $seen = $true }
        if ($Case -eq "Start" -and $title -match "New tab - Carbon Native") { $seen = $true }
        if ($Case -eq "WebGL" -and $title -match "PASS WebGL 1 and 2 - 91 frames") { $seen = $true }
        if ($Case -eq "Watch" -and (Select-String -Path "$folder\video.log" -Pattern '^PASS decoded video' -Quiet)) {
            $seen = $true
        }
    }
    if (!$seen) { throw "Missing expected page or video playback progress" }
    if ($Case -eq "Watch") {
        $video = @(Get-Content "$folder\video.log" | Where-Object { $_.StartsWith('{') } | ForEach-Object { $_ | ConvertFrom-Json })
        if ($video.Count -lt ($Seconds / 2) -or $video[-1].frames -le $video[-6].frames) {
            throw "Playback did not continue through the test"
        }
    }
    if ($Case -in "Home","Watch" -and !$webSeen) { throw "No WebView2 child process" }
    if (Select-String -Path $stderr -Pattern "panicked at|a page crashed|fatal runtime error" -Quiet) {
        throw "Engine error. See $stderr"
    }
    $peak = ($samples | Measure-Object WorkingSetMiB -Maximum).Maximum
    $privatePeak = ($samples | Measure-Object PrivateMiB -Maximum).Maximum
    "PASS $Case peak $peak MiB, peak private $privatePeak MiB, final $memory MiB, CPU seconds of surviving processes $cpu"
} finally {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $originalArgs
    if ($probe -and !$probe.HasExited) { $probe.Kill() }
    $env:LOCALAPPDATA = $original
    if ($samples.Count) { $samples | Export-Csv -Path "$folder\samples.csv" }
    if ($proc -and !$proc.HasExited) {
        [void]$proc.CloseMainWindow()
        if (!$proc.WaitForExit(30000)) { throw "Test window failed to close" }
    }
}
