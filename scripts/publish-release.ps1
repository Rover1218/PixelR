# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# Finishes a release that GitHub has built (.github/workflows/release.yml), on the PC that
# has the key for updates: fetches the draft, checks that it is what GitHub made from the
# tag, signs what installed copies look at, and adds that. See docs/releasing.md.
#
#   powershell -ExecutionPolicy Bypass -File scripts\publish-release.ps1 [-Publish] [-Keys folder]
#
# Without -Publish it stays a draft that only the maintainer sees.
param([switch]$Publish, [string]$Keys, [string]$Repo = 'Rover1218/PixelR')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
$tag = "v$version"

function Invoke-Gh { & gh @args; if ($LASTEXITCODE) { throw "gh $($args[0]) $($args[1]) failed." } }

$commit = & git -C $root rev-parse --verify --quiet "$tag^{commit}"
if ($LASTEXITCODE -or -not $commit) { throw "There is no tag $tag here." }
$release = Invoke-Gh release view $tag -R $Repo --json 'isDraft,assets' | ConvertFrom-Json
if (-not $release.isDraft) { throw "$tag is published already. Nobody changes files people have." }

# These and nothing else. The last two are ours, from an earlier try.
$programs = @('pixelr.exe', 'pixelr-arm64.exe'); $zips = @("PixelR-$version-x64-portable.zip", "PixelR-$version-arm64-portable.zip")
$ours = @('update.json', 'update-arm64.json')
$there = @($release.assets | ForEach-Object { $_.name })
foreach ($f in $programs + $zips + 'SHA256SUMS.txt') { if ($there -notcontains $f) { throw "The draft lacks $f." } }
foreach ($f in $there) { if (($programs + $zips + $ours + 'SHA256SUMS.txt') -notcontains $f) { throw "The draft has $f, which nobody asked for." } }

$dir = Join-Path $root "dist\$tag"
New-Item -ItemType Directory -Force $dir | Out-Null
Invoke-Gh release download $tag -R $Repo --dir $dir --clobber

$sums = @{}
Get-Content "$dir\SHA256SUMS.txt" | Where-Object { $_ } | ForEach-Object { $sum, $name = $_ -split '\s+', 2; $sums[$name] = $sum }
Add-Type -AssemblyName System.IO.Compression.FileSystem
foreach ($f in $programs + $zips) {
    if ((Get-FileHash "$dir\$f").Hash -ne $sums[$f]) { throw "$f isn't what SHA256SUMS.txt says." }
    # Made by that workflow, from that very source, on GitHub's own computers.
    Invoke-Gh attestation verify "$dir\$f" -R $Repo --signer-workflow "$Repo/.github/workflows/release.yml" --source-ref "refs/tags/$tag" --source-digest $commit --deny-self-hosted-runners | Out-Null
    "$f is what GitHub has built from $($commit.Substring(0, 7))."
}
foreach ($i in 0, 1) {
    # The ZIP has the same program in it.
    $z = [IO.Compression.ZipFile]::OpenRead("$dir\$($zips[$i])")
    try {
        $stream = $z.GetEntry('PixelR/pixelr.exe').Open(); $sha = [Security.Cryptography.SHA256]::Create()
        try { $inside = [BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-' } finally { $stream.Dispose(); $sha.Dispose() }
    } finally { $z.Dispose() }
    if ($inside -ne $sums[$programs[$i]]) { throw "$($zips[$i]) has another program in it than $($programs[$i])." }
    $about = (Get-Item "$dir\$($programs[$i])").VersionInfo
    if ($about.ProductVersion -ne $version) { throw "$($programs[$i]) says that it is $($about.ProductVersion)." }
    $signed = Get-AuthenticodeSignature "$dir\$($programs[$i])"
    "$($programs[$i]): $(if ($signed.Status -eq 'Valid') { "signed by $($signed.SignerCertificate.GetNameInfo('SimpleName', $false))" } else { "not signed by a certificate ($($signed.Status))" })"
}

# People's virus scanner is asked before they are.
$scanner = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
if (Test-Path $scanner) {
    foreach ($f in $programs) {
        & $scanner -Scan -ScanType 3 -File "$dir\$f" -DisableRemediation | Out-Null
        if ($LASTEXITCODE) { throw "Windows Defender doesn't like $f. Tell Microsoft first: https://www.microsoft.com/wdsi/filesubmission" }
    }
    'Windows Defender has nothing against them.'
}

$with = @{}; if ($Keys) { $with.Keys = $Keys }
& "$PSScriptRoot\sign-update.ps1" -File "$dir\pixelr.exe" -Out "$dir\update.json" @with
& "$PSScriptRoot\sign-update.ps1" -File "$dir\pixelr-arm64.exe" -Out "$dir\update-arm64.json" -Arm64 @with
Invoke-Gh release upload $tag -R $Repo --clobber "$dir\update.json" "$dir\update-arm64.json"
if ($Publish) {
    Invoke-Gh release edit $tag -R $Repo --draft=false --latest
    "PixelR $version is out."
} else {
    "All is ready, and still a draft. Look at it on GitHub; then the same with -Publish."
}
