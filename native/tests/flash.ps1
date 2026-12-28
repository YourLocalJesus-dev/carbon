# Delay a dark HTTP response in an isolated private window. Sample one pixel
# only while the test window or one of its children covers that screen point.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = "Stop"
if (!("CarbonPaintProbe" -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class CarbonPaintProbe {
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Point p);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
  [DllImport("user32.dll")] static extern bool IsChild(IntPtr h, IntPtr child);
  [DllImport("gdi32.dll")] static extern int GetPixel(IntPtr dc,int x,int y);
  public static int Read(IntPtr h) {
    if(h==IntPtr.Zero) return -1;
    Point p=new Point(300,250);
    if(!ClientToScreen(h,ref p)) return -1;
    IntPtr owner=WindowFromPoint(p);
    if(owner!=h && !IsChild(h,owner)) return -2;
    var dc=GetDC(IntPtr.Zero);
    try {return GetPixel(dc,p.X,p.Y);} finally {ReleaseDC(IntPtr.Zero,dc);}
  }
}
'@
}
$server=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$server.Start()
$port=$server.LocalEndpoint.Port
$original=$env:LOCALAPPDATA
$proc=$null
$client=$null
try {
    $env:LOCALAPPDATA=(New-Item -ItemType Directory "$PSScriptRoot\..\..\.local\paint-$([guid]::NewGuid())").FullName
    $proc=Start-Process -FilePath $Exe -ArgumentList "--private","http://127.0.0.1:$port/" -PassThru
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $sent=$false
    $white=0
    $samples=0
    $dark=0
    $waiting=0
    $covered=0
    $replyAt=$null
    while ($timer.Elapsed.TotalSeconds -lt 30) {
        $proc.Refresh()
        if ($proc.HasExited) {throw "Test browser exited early"}
        if (!$client -and $server.Pending()) {
            $client=$server.AcceptTcpClient()
        }
        if ($client -and $samples -and !$replyAt) { $replyAt=$timer.ElapsedMilliseconds+2000 }
        if ($replyAt -and !$sent -and $timer.ElapsedMilliseconds -gt $replyAt) {
            $body='<title>Paint probe</title><body style="background:#202020">'
            $data=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/html`r`nConnection: close`r`nContent-Length: $($body.Length)`r`n`r`n$body")
            $client.GetStream().Write($data,0,$data.Length)
            $sent=$true
        }
        $pixel=[CarbonPaintProbe]::Read($proc.MainWindowHandle)
        if ($pixel -eq -2) { $covered++ }
        if ($pixel -ge 0) {
            $samples++
            if ($client -and !$sent) {$waiting++}
            if (($pixel -band 0xf0f0f0) -eq 0xf0f0f0) {$white++}
            if ($sent -and $pixel -eq 0x202020) {$dark++}
        }
        if ($dark -gt 15 -and $proc.MainWindowTitle -like '*Paint probe*') {break}
        Start-Sleep -Milliseconds 8
    }
    "Samples $samples, waiting $waiting, white $white, final dark $dark, occluded $covered, response sent $sent, title $($proc.MainWindowTitle)"
    if ($waiting -lt 8 -or $dark -lt 16) {throw "Insufficient visible frames or page did not paint"}
    if ($white) {throw "White pixels observed during launch/navigation"}
    "PASS delayed dark navigation"
} finally {
    $env:LOCALAPPDATA=$original
    if ($client) {$client.Dispose()}
    $server.Stop()
    if ($proc -and !$proc.HasExited) {
        [void]$proc.CloseMainWindow()
        if (!$proc.WaitForExit(20000)) {throw "Test window did not close"}
    }
}
