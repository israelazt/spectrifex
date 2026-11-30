# Puts the FFmpeg build named in tools/ffmpeg.lock into vendor/ffmpeg: downloads it,
# checks its SHA-256 and unpacks it. Does nothing when that build is already there.
# Usage: powershell -File tools/get_ffmpeg.ps1
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue' # the progress bar makes the download many times slower
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = Split-Path $PSScriptRoot -Parent
$vendor = Join-Path $repo 'vendor'
$target = Join-Path $vendor 'ffmpeg'
# Written last, so a half unpacked folder never counts as installed.
$marker = Join-Path $target 'installed.sha256'

$lock = @{}
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'ffmpeg.lock')) {
    $key, $value = $line.Split('=', 2)
    if ($value) { $lock[$key.Trim()] = $value.Trim() }
}
if (-not $lock['url'] -or -not $lock['sha256']) { throw 'tools/ffmpeg.lock needs url= and sha256=' }

if ((Test-Path $marker) -and ((Get-Content $marker -Raw).Trim() -eq $lock['sha256'])) {
    Write-Output "FFmpeg is already in $target"
    exit 0
}
if (Test-Path $target) {
    throw "$target exists and is not the build of tools/ffmpeg.lock: delete it and run this again"
}

# A new, empty folder for what comes from the network.
$work = Join-Path $vendor ('download-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $work | Out-Null
try {
    $zip = Join-Path $work 'ffmpeg.zip'
    Write-Output "downloading $($lock['url'])"
    Invoke-WebRequest -Uri $lock['url'] -OutFile $zip -UseBasicParsing
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -ne $lock['sha256']) {
        throw "SHA-256 does not match: expected $($lock['sha256']), got $hash"
    }
    $unpacked = Join-Path $work 'unpacked'
    Expand-Archive -Path $zip -DestinationPath $unpacked
    # The zip has one folder at its root.
    $roots = @(Get-ChildItem $unpacked -Directory)
    if ($roots.Count -ne 1) { throw "expected one folder in the zip, found $($roots.Count)" }
    Move-Item $roots[0].FullName $target
    Set-Content -Path $marker -Value $lock['sha256'] -Encoding ascii
    Write-Output "FFmpeg is in $target"
} finally {
    Remove-Item -Recurse -Force $work
}
