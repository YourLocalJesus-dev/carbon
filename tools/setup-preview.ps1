$ErrorActionPreference = 'Stop'
$local = Join-Path $PSScriptRoot '..\.local'
New-Item -ItemType Directory -Force -Path $local | Out-Null
$zip = Join-Path $local servo.zip
$expected = '138a9150ede0c7a0fd14c0fb2ba51742c02939d1a14600763a4fe58046722c57'
if (!(Test-Path $zip) -or (Get-FileHash $zip).Hash -ne $expected) {
    Invoke-WebRequest 'https://github.com/servo/servo/releases/download/v0.9.0/servo-x86_64-windows-msvc.zip' -OutFile $zip
}
if ((Get-FileHash $zip).Hash -ne $expected) { throw 'Unexpected Servo download. Extraction stopped.' }
Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $local servo) -Force
Write-Host 'Ready. Double-click Open Carbon Preview.cmd.'
