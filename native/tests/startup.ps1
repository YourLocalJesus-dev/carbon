param(
    [string]$Exe = "$PSScriptRoot\..\..\.local\upstream\target\release\carbon-native.exe",
    [ValidateRange(1,20)][int]$Runs = 3
)
# Measures the main process with a fresh blank profile. This is not a disk-cold launch.
$ErrorActionPreference = "Stop"
$program = (Resolve-Path -LiteralPath $Exe).Path
$prior = $env:LOCALAPPDATA
$folder = (New-Item -ItemType Directory "$PSScriptRoot\..\..\.local\startup-$([guid]::NewGuid())").FullName
"Results in $folder"
for ($n = 1; $n -le $Runs; $n++) {
    $proc = $null
    try {
        $env:LOCALAPPDATA = (New-Item -ItemType Directory "$folder\run$n").FullName
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $proc = Start-Process -FilePath $program -PassThru -RedirectStandardError "$folder\run$n.log"
        do {
            Start-Sleep -Milliseconds 25
            $proc.Refresh()
            if ($proc.HasExited -or $timer.Elapsed.TotalSeconds -gt 30) { throw "Launch failed on run $n" }
        } until ($proc.MainWindowHandle -and $proc.MainWindowTitle -like 'New tab*Carbon Native*' -and $proc.Responding)
        $startup = $timer.ElapsedMilliseconds
        Start-Sleep -Seconds 3
        $proc.Refresh()
        $cpu = $proc.TotalProcessorTime
        $idle = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds 8
        $proc.Refresh()
        if ($proc.HasExited -or !$proc.Responding) { throw "Browser stopped responding" }
        $percent = 100 * ($proc.TotalProcessorTime - $cpu).TotalSeconds / $idle.Elapsed.TotalSeconds
        $sample = [pscustomobject]@{
            Run = $n
            WindowMs = $startup
            IdlePercentOfOneCore = [math]::Round($percent,2)
            WorkingSetMiB = [math]::Round($proc.WorkingSet64 / 1MB,1)
        }
        $sample | Export-Csv "$folder\startup.csv" -Append
        $sample
    } finally {
        $env:LOCALAPPDATA = $prior
        if ($proc -and !$proc.HasExited) {
            [void]$proc.CloseMainWindow()
            if (!$proc.WaitForExit(30000)) { throw "Test window did not close" }
        }
    }
}
