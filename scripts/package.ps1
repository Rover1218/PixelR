# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# Makes the files people download, in .\dist: for x64 and, with -Arm64, for ARM64
# the program that installs itself, and a ZIP that is only unpacked and used.
# It publishes nothing. An installed PixelR looks for pixelr.exe and update.json (and
# pixelr-arm64.exe and update-arm64.json) in the newest release: put them all there.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1 [-Arm64] [-NoBuild] [-Unsigned] [-MustBeSigned]
#
# The update key signs them (see sign-update.ps1); without it: -Unsigned. GitHub builds
# releases that way, and publish-release.ps1 signs them afterwards (docs/releasing.md).
# That is another thing than the certificate Windows looks for: -MustBeSigned stops when a
# program has none of SignPath Foundation's.
# ARM64 needs Visual Studio's ARM64 build tools, `rustup target add
# aarch64-pc-windows-msvc`, and clang on the PATH.
param([switch]$Arm64, [switch]$NoBuild, [switch]$Unsigned, [switch]$MustBeSigned)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; $dist = "$root\dist"
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$kinds = @(@{ Name = 'x64'; Args = @(); Exe = "$root\target\release\pixelr.exe"; Machine = 0x8664 })
if ($Arm64) { $kinds += @{ Name = 'arm64'; Args = @('--target', 'aarch64-pc-windows-msvc'); Exe = "$root\target\aarch64-pc-windows-msvc\release\pixelr.exe"; Machine = 0xAA64 } }

# What kind of processor a program is for, as it says itself.
function Get-Machine([string]$exe) {
    $s = [IO.File]::OpenRead($exe); $r = New-Object IO.BinaryReader $s
    try { $s.Position = 0x3C; $s.Position = $r.ReadInt32() + 4; $r.ReadUInt16() } finally { $r.Close() }
}

New-Item -ItemType Directory -Force $dist | Out-Null
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$sums = @()
foreach ($k in $kinds) {
    if (-not $NoBuild) {
        Push-Location $root
        try { cargo build --release --locked @($k.Args); if ($LASTEXITCODE) { throw "The build for $($k.Name) failed." } } finally { Pop-Location }
    }
    if ((Get-Machine $k.Exe) -ne $k.Machine) { throw "$($k.Exe) isn't for $($k.Name)." }
    # A program without them looks suspicious, and SignPath signs none.
    $about = (Get-Item $k.Exe).VersionInfo
    if ($about.ProductName -ne 'PixelR' -or $about.ProductVersion -ne $version) { throw "$($k.Exe) says that it is '$($about.ProductName)' '$($about.ProductVersion)', not PixelR $version." }
    $signed = Get-AuthenticodeSignature $k.Exe
    $isSigned = $signed.Status -eq 'Valid'
    if ($MustBeSigned -and -not ($isSigned -and $signed.SignerCertificate.Subject -match 'SignPath Foundation')) { throw "$($k.Exe) isn't signed by SignPath Foundation: $($signed.Status)." }
    $warns = if ($isSigned) { "PixelR is signed by SignPath Foundation. While it is new, Windows may warn you all`r`nthe same: More info, then Run anyway." } else { "PixelR isn't signed yet, so Windows warns you: More info, then Run anyway." }
    $end = if ($k.Name -eq 'x64') { '' } else { "-$($k.Name)" }
    $exe = "$dist\pixelr$end.exe"; $zip = "$dist\PixelR-$version-$($k.Name)-portable.zip"
    Copy-Item $k.Exe $exe -Force
    if (-not $Unsigned) { & "$PSScriptRoot\sign-update.ps1" -File $exe -Out "$dist\update$end.json" -Arm64:($k.Name -eq 'arm64') }
    Remove-Item $zip -ErrorAction SilentlyContinue
    $z = [IO.Compression.ZipFile]::Open($zip, 'Create')
    try {
        $add = { param($file, $as) [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $file, "PixelR/$as", 'Optimal') }
        & $add $k.Exe 'pixelr.exe'
        foreach ($f in 'LICENSE', 'NOTICE', 'THIRD-PARTY-LICENSES.txt') { & $add "$root\$f" $f }
        # With this it knows that it is used from this folder, and doesn't offer to install itself.
        $texts = @{
            'data/used here.txt' = "PixelR keeps its things in this folder.`r`n"
            'Read me first.txt'  = "PixelR $version, to be used without installing.`r`n`r`nUnpack the whole folder first, then start pixelr.exe. What it keeps goes into the`r`nfolder data beside it.`r`n`r`nBefore you delete or move the folder: switch off `"Open folders in PixelR`",`r`n`"Replace Task Manager`" and `"Open and save files in PixelR`" in its Settings.`r`n`r`n$warns`r`n`r`nhttps://github.com/Rover1218/PixelR`r`n"
        }
        foreach ($name in $texts.Keys) {
            $w = New-Object IO.StreamWriter ($z.CreateEntry("PixelR/$name").Open()), (New-Object Text.UTF8Encoding $false)
            try { $w.Write($texts[$name]) } finally { $w.Close() }
        }
    } finally { $z.Dispose() }
    foreach ($f in $exe, $zip) { $sums += "{0}  {1}" -f (Get-FileHash $f).Hash.ToLower(), (Split-Path $f -Leaf); "{0,-34} {1,6:N1} MB" -f (Split-Path $f -Leaf), ((Get-Item $f).Length / 1MB) }
}
# As `sha256sum -c` wants it: a line feed alone at each end.
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sums -join "`n") + "`n")
"They are in $dist. Nothing was published."
