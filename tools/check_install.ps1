# Does what the Fexarium CLI will do with a release zip, without changing the system:
# checks its .sha256, unpacks it into a temporary folder whose path has a space and an
# accent, runs the check of fexarium.json and `spectrifex probe` from there, with no
# FFmpeg on the PATH, and removes the folder.
# Usage: powershell -File tools/check_install.ps1 [-Zip path] [-SkipProbe] [-Samples a,b]
#   -Zip        default: the zip in dist/ of the version of fexarium.json
#   -SkipProbe  leaves out `probe`, which needs the clips of bench/media
#   -Samples    default: every clip in bench/media except truncated.mp4
param(
    [string]$Zip,
    [switch]$SkipProbe,
    [string[]]$Samples
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent

if (-not $Zip) {
    $local = Get-Content (Join-Path $repo 'fexarium.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $asset = $local.targets.'windows-x86_64'.asset.Replace('{version}', $local.version)
    $Zip = Join-Path $repo "dist\$asset"
}
$Zip = (Resolve-Path $Zip).Path
$zipName = Split-Path $Zip -Leaf

$expected = "$((Get-FileHash $Zip -Algorithm SHA256).Hash.ToLowerInvariant())  $zipName"
$written = [IO.File]::ReadAllText("$Zip.sha256").TrimEnd("`n")
if ($written -cne $expected) { throw "the .sha256 says '$written' and the zip gives '$expected'" }
Write-Output "sha256  ok  $expected"

if (-not $SkipProbe -and -not $Samples) {
    $Samples = @(Get-ChildItem (Join-Path $repo 'bench\media') -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -ne 'truncated.mp4' -and $_.Name -notlike 'partial-*' } |
            ForEach-Object { $_.FullName })
    if ($Samples.Count -eq 0) { throw 'no clips in bench/media: run tools/make_media.ps1 or use -SkipProbe' }
}
# With `powershell -File`, a list "a,b" arrives as one text.
if ($Samples) { $Samples = @($Samples | ForEach-Object { $_.Split(',') } | ForEach-Object { (Resolve-Path $_).Path }) }

# The script file stays ASCII: Windows PowerShell would misread an accent written here.
$base = Join-Path ([IO.Path]::GetTempPath()) ('spectrifex-check-' + [Guid]::NewGuid().ToString('N'))
$install = Join-Path $base "Prueba instalaci$([char]0x00F3)n"
$oldPath = $env:PATH
New-Item -ItemType Directory -Force $install | Out-Null
try {
    Expand-Archive -Path $Zip -DestinationPath $install
    $manifest = Get-Content (Join-Path $install 'fexarium.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $entry = Join-Path $install $manifest.targets.'windows-x86_64'.entry
    foreach ($command in $manifest.commands) {
        if (-not (Test-Path (Join-Path $install $command.path))) { throw "the zip lacks $($command.path)" }
    }
    Write-Output "unpacked  $((Get-ChildItem $install).Name -join ', ')"

    # No folder with FFmpeg on the PATH: the program must find its DLLs next to itself.
    $env:PATH = ($oldPath.Split(';') | Where-Object {
            $_ -and -not (Test-Path (Join-Path $_ 'avcodec-*.dll'))
        }) -join ';'
    Set-Location $base

    $out = @(& $entry @($manifest.check.args))
    if ($LASTEXITCODE -ne 0) { throw "the check exited with $LASTEXITCODE" }
    $line = $out -join "`n"
    if (-not $line.StartsWith($manifest.check.expect_prefix, [StringComparison]::Ordinal)) {
        throw "the check wrote '$line', not something starting with '$($manifest.check.expect_prefix)'"
    }
    if ($line -cne "$($manifest.id) $($manifest.version)") {
        throw "the check wrote '$line' for version $($manifest.version)"
    }
    Write-Output "check  ok  $line"

    if ($SkipProbe) {
        Write-Output 'probe  skipped'
    } else {
        foreach ($sample in $Samples) {
            & $entry probe $sample | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "probe $(Split-Path $sample -Leaf) exited with $LASTEXITCODE" }
            Write-Output "probe  ok  $(Split-Path $sample -Leaf)"
        }
    }
    Write-Output 'the package installs and answers'
} finally {
    $env:PATH = $oldPath
    Set-Location $repo
    Remove-Item -Recurse -Force $base
}
