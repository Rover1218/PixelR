# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# How much PixelR needs: starts a copy of its own, lets it settle, and says
# what it takes. About 40 seconds. Results go into docs\footprint.md.
#
#   powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 [-Exe path] [-Args --count]
param([string]$Exe = "$PSScriptRoot\..\target\release\pixelr.exe", [string]$Arguments = '', [int]$Seconds = 25)
$ErrorActionPreference = 'Stop'
if (Get-Process pixelr -ErrorAction SilentlyContinue) { 'PixelR is running already: close it first.'; exit 1 }
$p = if ($Arguments) { Start-Process $Exe -ArgumentList $Arguments -PassThru } else { Start-Process $Exe -PassThru }
try {
    Start-Sleep 8
    $p.Refresh(); $before = $p.TotalProcessorTime; $t = Get-Date
    Start-Sleep $Seconds
    $p.Refresh(); $used = ($p.TotalProcessorTime - $before).TotalSeconds; $time = ((Get-Date) - $t).TotalSeconds
    $own = (Get-Counter "\Process(pixelr*)\Working Set - Private" -ErrorAction SilentlyContinue).CounterSamples | Select-Object -First 1
    '{0,-28} {1,8:N1} MB' -f 'Memory (as Task Manager)', ($own.CookedValue / 1MB)
    '{0,-28} {1,8:N1} MB' -f 'Private bytes', ($p.PrivateMemorySize64 / 1MB)
    '{0,-28} {1,8:N1} s' -f 'Processor to start', $before.TotalSeconds
    '{0,-28} {1,8:N2} % of all processors' -f 'Processor while running', ($used / $time / [Environment]::ProcessorCount * 100)
    '{0,-28} {1,8:N1} MB' -f 'Program', ((Get-Item $Exe).Length / 1MB)
} finally {
    # Asked to close, so it saves; only ever the copy started here.
    if (-not $p.CloseMainWindow()) { Stop-Process -Id $p.Id }
    [void]$p.WaitForExit(5000)
}
