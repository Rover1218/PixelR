# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# Says what a release's program is, signed with the update key (see make-keys.ps1). The app
# refuses anything that doesn't match. Publishes nothing.
#
# package.ps1 does this for every release. By hand:
#   powershell -ExecutionPolicy Bypass -File scripts\sign-update.ps1 -File dist\pixelr.exe -Out dist\update.json
param(
    [Parameter(Mandatory)][string]$File,
    [Parameter(Mandatory)][string]$Out,
    # The program is for PCs with an ARM processor (then -Out is update-arm64.json).
    [switch]$Arm64,
    [string]$Keys
)
$ErrorActionPreference = 'Stop'
if (-not $Keys) { $Keys = Join-Path (Split-Path (Split-Path $PSScriptRoot)) 'PixelR-Keys' }
$root = Split-Path $PSScriptRoot
# A wrong number would offer an older program as a newer one, for ever.
$Version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
if ((Get-Item $File).LastWriteTime -lt (Get-Item "$root\Cargo.toml").LastWriteTime) { throw "$File is older than Cargo.toml: build it first." }
# Nor may one kind of PC get the other's program.
$s = [IO.File]::OpenRead((Resolve-Path $File)); $r = New-Object IO.BinaryReader $s
try { $s.Position = 0x3C; $s.Position = $r.ReadInt32() + 4; $machine = $r.ReadUInt16() } finally { $r.Close() }
if ($machine -ne $(if ($Arm64) { 0xAA64 } else { 0x8664 })) { throw "$File is for another kind of processor." }
$size = (Get-Item $File).Length
$hash = (Get-FileHash $File -Algorithm SHA256).Hash.ToLower()
$blob = [Convert]::FromBase64String([IO.File]::ReadAllText((Join-Path $Keys 'update-key.txt')))
$key = [Security.Cryptography.CngKey]::Import($blob, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
# With another key, every installed copy would refuse the update.
$public = ($key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)[8..71] | ForEach-Object { $_.ToString('x2') }) -join ''
if ($public -ne [IO.File]::ReadAllText((Join-Path (Split-Path $PSScriptRoot) 'res\update-key.txt')).Trim()) { throw "The key in $Keys isn't the one in res\update-key.txt" }
$ecdsa = New-Object Security.Cryptography.ECDsaCng($key)
$ecdsa.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
$kind = if ($Arm64) { 'PixelR arm64 update' } else { 'PixelR update' }
# The same words as `signed_text` in src/update.rs.
$text = [Text.Encoding]::UTF8.GetBytes("$kind`n$Version`n$size`n$hash")
$signature = ($ecdsa.SignData($text) | ForEach-Object { $_.ToString('x2') }) -join ''
[IO.File]::WriteAllText($Out, "{`"version`":`"$Version`",`"size`":$size,`"sha256`":`"$hash`",`"signature`":`"$signature`"}`n")
"$Out says what $File is: $Version, $size bytes."
