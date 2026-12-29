# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# Builds PixelR and puts it into .\app, with a shortcut in the Start menu.
# What it keeps (.\app\data) stays.
#
#   powershell -ExecutionPolicy Bypass -File scripts\install.ps1 [-NoBuild]
#
# -Menu puts the shortcuts into another folder, to try this out.
param([switch]$NoBuild, [string]$Menu = [Environment]::GetFolderPath('Programs'))
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $NoBuild) {
    Push-Location $root
    try { cargo build --release; if ($LASTEXITCODE) { throw 'The build failed.' } } finally { Pop-Location }
}
$app = "$root\app"; $exe = "$app\pixelr.exe"
New-Item -ItemType Directory -Force $app | Out-Null
# All of the new program is there before the old one is touched.
$new = "$app\pixelr.new"
Copy-Item "$root\target\release\pixelr.exe" $new -Force
# A program that runs can't be written over, but it can be renamed.
$old = "$app\pixelr-$([guid]::NewGuid().ToString('N')).old"
$had = Test-Path $exe
if ($had) { Move-Item $exe $old }
try { Move-Item $new $exe } catch { if ($had) { Move-Item $old $exe }; throw }
# One that still runs is left for the next time.
Remove-Item "$app\pixelr-*.old" -ErrorAction SilentlyContinue
# One program, two entries: each can be pinned to the taskbar.
$made = Start-Process $exe "--links `"$Menu`"" -PassThru -Wait
if ($made.ExitCode) { throw "The Start menu entries weren't made." }
# Counting in the background, where it is switched on, goes on with the new one.
# (Not -Wait: that would also wait for the counter, which goes on for ever.)
$renewed = Start-Process $exe '--renew' -PassThru
if (-not $renewed.WaitForExit(20000)) { "Counting in the background goes on with the old version until the next sign-in." }
Remove-Item "$app\pixelr-*.old" -ErrorAction SilentlyContinue
"PixelR is in $exe. The Start menu has 'PixelR Files' and 'PixelR Task Manager'."
