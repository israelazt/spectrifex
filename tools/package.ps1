# Builds the release zip of Spectrifex that the install contract describes
# (fexarium.json): the files of tools/package_files.txt with no folder at the root,
# and next to it its .sha256. Both end up in dist/.
# Usage: powershell -File tools/package.ps1 [-Version x]
#   -Version  the version the package must have (the release checks its tag with it)
param([string]$Version)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$repo = (Get-Location).Path

$manifest = Get-Content fexarium.json -Raw -Encoding UTF8 | ConvertFrom-Json
$inTable = $false
$cargoVersion = $null
foreach ($line in Get-Content Cargo.toml) {
    if ($line.StartsWith('[')) { $inTable = $line.Trim() -eq '[workspace.package]' }
    elseif ($inTable -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $cargoVersion = $Matches[1] }
}
if ($manifest.version -ne $cargoVersion) {
    throw "fexarium.json says $($manifest.version) and Cargo.toml says $cargoVersion"
}
if ($Version -and $Version -ne $cargoVersion) {
    throw "asked for version $Version and the project is $cargoVersion"
}

cargo build --release -p spectrifex
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$dist = Join-Path $repo 'dist'
$stage = Join-Path $dist 'stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null

$files = Get-Content tools/package_files.txt | ForEach-Object { $_.Trim() } | Where-Object { $_ }
foreach ($file in $files) {
    $source = if ($file -like '*.exe') { Join-Path $repo "target\release\$file" }
    elseif ($file -like '*.dll') { Join-Path $repo "vendor\ffmpeg\bin\$file" }
    else { Join-Path $repo $file }
    if (-not (Test-Path $source -PathType Leaf)) { throw "$file is not there: $source" }
    Copy-Item $source (Join-Path $stage $file)
}

$name = $manifest.targets.'windows-x86_64'.asset.Replace('{version}', $cargoVersion)
$zip = Join-Path $dist $name
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal

# One line like sha256sum writes it: hash in lower case, two spaces, file name.
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$zip.sha256", "$hash  $name`n")
Write-Output ('{0}  {1:N0} bytes' -f $zip, (Get-Item $zip).Length)
Write-Output "$hash  $name"
